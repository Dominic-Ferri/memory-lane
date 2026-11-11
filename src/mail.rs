use anyhow::{Context, Result, bail};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

pub struct Envelope<'a> {
    pub to: &'a str,
    pub from: &'a str,
    pub from_name: Option<&'a str>,
}

/// Rejects anything that could smuggle extra headers (Bcc:, etc.) into the message.
pub fn check_header(label: &str, value: &str) -> Result<()> {
    if value
        .chars()
        .any(|c| c == '\r' || c == '\n' || c.is_control())
    {
        bail!("{label} contains a line break or control character");
    }
    Ok(())
}

pub fn check_address(label: &str, value: &str) -> Result<()> {
    check_header(label, value)?;
    let ok = value.split_once('@').is_some_and(|(user, host)| {
        !user.is_empty() && host.contains('.') && !value.contains([' ', '<', '>', ',', ';'])
    });
    if !ok {
        bail!("{label} is not a plain email address: {value}");
    }
    Ok(())
}

pub fn render(env: &Envelope, subject: &str, body: &str, date: &str) -> String {
    let from = match env.from_name {
        Some(name) => format!("\"{}\" <{}>", name.replace(['"', '\\'], ""), env.from),
        None => env.from.to_string(),
    };
    format!(
        "From: {from}\nTo: {to}\nSubject: {subject}\nDate: {date}\nMIME-Version: 1.0\n\
         Content-Type: text/plain; charset=UTF-8\nContent-Transfer-Encoding: 8bit\n\
         Auto-Submitted: auto-generated\n\n{body}\n",
        to = env.to,
    )
}

/// Picks the mail command: `MEMORY_LANE_SENDMAIL`, then msmtp, then sendmail.
/// msmtp comes first because macOS ships a sendmail (Postfix) that usually
/// accepts the message and then never delivers it.
fn mailer() -> Result<(String, Vec<&'static str>)> {
    if let Ok(cmd) = std::env::var("MEMORY_LANE_SENDMAIL") {
        return Ok((cmd, vec!["-t", "-i"]));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let find = |name: &str| {
        let file = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        std::env::split_paths(&path)
            .chain(
                [
                    "/opt/homebrew/bin",
                    "/usr/local/bin",
                    "/usr/sbin",
                    "/usr/lib",
                ]
                .map(Into::into),
            )
            .map(|dir| dir.join(&file))
            .find(|p| Path::new(p).is_file())
    };
    if let Some(p) = find("msmtp") {
        return Ok((p.display().to_string(), vec!["-t"]));
    }
    if let Some(p) = find("sendmail") {
        return Ok((p.display().to_string(), vec!["-t", "-i"]));
    }
    bail!(
        "no mail route: set MEMORY_LANE_SMTP_HOST (works everywhere, required on Windows) \
         or install msmtp (on macOS: brew install msmtp)"
    )
}

struct Smtp {
    host: String,
    port: u16,
    user: String,
    password: String,
}

fn smtp_from_env(from: &str) -> Result<Option<Smtp>> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let Some(host) = var("MEMORY_LANE_SMTP_HOST") else {
        return Ok(None);
    };
    check_header("MEMORY_LANE_SMTP_HOST", &host)?;
    let port = match var("MEMORY_LANE_SMTP_PORT") {
        None => 587,
        Some(p) => p
            .parse()
            .context("MEMORY_LANE_SMTP_PORT must be a port number")?,
    };
    Ok(Some(Smtp {
        host,
        port,
        user: var("MEMORY_LANE_SMTP_USER").unwrap_or_else(|| from.to_string()),
        password: var("MEMORY_LANE_SMTP_PASSWORD")
            .context("MEMORY_LANE_SMTP_HOST is set but MEMORY_LANE_SMTP_PASSWORD is not")?,
    }))
}

/// Port 465 uses implicit TLS; anything else must upgrade with STARTTLS.
/// Plaintext SMTP is never used.
fn send_smtp(smtp: &Smtp, env: &Envelope, message: &str) -> Result<()> {
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::{SmtpTransport, Transport};
    let builder = if smtp.port == 465 {
        SmtpTransport::relay(&smtp.host)?
    } else {
        SmtpTransport::starttls_relay(&smtp.host)?
    };
    let transport = builder
        .port(smtp.port)
        .credentials(Credentials::new(smtp.user.clone(), smtp.password.clone()))
        .timeout(Some(std::time::Duration::from_secs(30)))
        .build();
    let envelope = lettre::address::Envelope::new(
        Some(env.from.parse().context("bad sender address")?),
        vec![env.to.parse().context("bad recipient address")?],
    )?;
    transport
        .send_raw(&envelope, message.replace('\n', "\r\n").as_bytes())
        .with_context(|| format!("SMTP send through {}:{} failed", smtp.host, smtp.port))?;
    Ok(())
}

pub fn send(env: &Envelope, message: &str) -> Result<()> {
    if let Some(smtp) = smtp_from_env(env.from)? {
        return send_smtp(&smtp, env, message);
    }
    let (cmd, args) = mailer()?;
    let mut child = Command::new(&cmd)
        .args(&args)
        .stdin(Stdio::piped())
        .spawn()
        .with_context(|| format!("cannot start {cmd}"))?;
    child
        .stdin
        .take()
        .context("no stdin")?
        .write_all(message.as_bytes())?;
    let status = child.wait()?;
    if !status.success() {
        bail!("{cmd} exited with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_injection_rejected() {
        assert!(check_header("name", "Dale\nBcc: everyone@example.com").is_err());
        assert!(check_header("name", "Dale\r").is_err());
        assert!(check_header("name", "Big Dale").is_ok());
    }

    #[test]
    fn addresses() {
        assert!(check_address("to", "pat@example.com").is_ok());
        for bad in [
            "pat",
            "@example.com",
            "pat@localhost",
            "a@b.com, c@d.com",
            "Pat <p@x.com>",
        ] {
            assert!(check_address("to", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn render_has_required_headers() {
        let env = Envelope {
            to: "t@example.com",
            from: "f@example.com",
            from_name: Some("Pat \"P\""),
        };
        let msg = render(&env, "Hi", "Body", "Tue, 10 Nov 2026 10:00:00 -0500");
        assert!(
            msg.starts_with("From: \"Pat P\" <f@example.com>\nTo: t@example.com\nSubject: Hi\n")
        );
        assert!(msg.contains("Auto-Submitted: auto-generated\n\nBody\n"));
    }
}
