mod compute;
mod jokes;
mod mail;
mod mem;
mod state;

use anyhow::{Context, Result, bail};
use chrono::{Local, NaiveDate};
use clap::{Parser, Subcommand};
use jokes::{Facts, Format};
use mem::gib;
use rand::SeedableRng;
use rand::rngs::StdRng;
use state::State;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;

const LOG_MAX_BYTES: u64 = 10 << 20;
const LOG_KEEP_LINES: usize = 50_000;
const LOG_HEADER: &str =
    "timestamp,total_bytes,used_bytes,available_bytes,available_pct,cpu_load_pct,gpu_pct";

/// Big Dale checks your idle RAM, CPU and GPU, and writes one email a day about it.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show what this machine is (not) doing.
    Status,
    /// Print the email Big Dale would send. Sends nothing, saves nothing.
    Preview {
        /// Preview even when available RAM is under the threshold.
        #[arg(long)]
        force: bool,
        /// Pretend this is letter number N (1-7 rookie, 8-21 comeback, 22-60 veteran, 61+ legal).
        #[arg(long)]
        day: Option<u32>,
        #[arg(long, value_enum, default_value = "letter")]
        format: Format,
    },
    /// Log a sample and send today's email if it's due. Run this every few minutes.
    Run,
    /// Summarize the sample log.
    Audit,
    /// Print a launchd (macOS), cron (Linux) or Task Scheduler (Windows) setup. Installs nothing.
    Schedule,
}

struct Config {
    to: Option<String>,
    from: Option<String>,
    from_name: Option<String>,
    greeting: String,
    threshold: u8,
    name_names: bool,
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

impl Config {
    fn load() -> Result<Config> {
        let threshold = match env("MEMORY_LANE_THRESHOLD") {
            None => 10,
            Some(v) => match v.trim().parse::<u8>() {
                Ok(n) if n <= 100 => n,
                _ => bail!("MEMORY_LANE_THRESHOLD must be a whole number from 0 to 100, got {v:?}"),
            },
        };
        let cfg = Config {
            to: env("MEMORY_LANE_TO"),
            from: env("MEMORY_LANE_FROM"),
            from_name: env("MEMORY_LANE_FROM_NAME"),
            greeting: env("MEMORY_LANE_GREETING").unwrap_or_else(|| "Sam".into()),
            threshold,
            name_names: env("MEMORY_LANE_NAME_NAMES").is_some_and(|v| v == "1"),
        };
        if let Some(to) = &cfg.to {
            mail::check_address("MEMORY_LANE_TO", to)?;
        }
        if let Some(from) = &cfg.from {
            mail::check_address("MEMORY_LANE_FROM", from)?;
        }
        if let Some(name) = &cfg.from_name {
            mail::check_header("MEMORY_LANE_FROM_NAME", name)?;
        }
        mail::check_header("MEMORY_LANE_GREETING", &cfg.greeting)?;
        Ok(cfg)
    }
}

fn today() -> Result<NaiveDate> {
    match env("MEMORY_LANE_TODAY") {
        Some(d) => d.parse().context("MEMORY_LANE_TODAY must be YYYY-MM-DD"),
        None => Ok(Local::now().date_naive()),
    }
}

fn rng() -> StdRng {
    match env("MEMORY_LANE_SEED").and_then(|s| s.parse().ok()) {
        Some(seed) => StdRng::seed_from_u64(seed),
        None => StdRng::from_os_rng(),
    }
}

fn print_status(m: &mem::MemSnapshot, cpu: &compute::Cpu, gpu: &Option<compute::Gpu>) {
    println!("RAM total:   {}", gib(m.total));
    println!("RAM used:    {}", gib(m.used()));
    println!(
        "Available:   {} ({:.1}%)",
        gib(m.available),
        m.available_pct()
    );
    println!("  Free:      {}", gib(m.free));
    println!("  Cache:     {}", gib(m.cache));
    println!(
        "CPU:         {} cores, {:.0}% load, {} idle",
        cpu.cores,
        cpu.load_pct,
        cpu.idle_cores()
    );
    match gpu {
        Some(g) => println!(
            "GPU:         {}, {}% busy, {}",
            g.name, g.util_pct, g.detail
        ),
        None => println!("GPU:         none found"),
    }
}

fn append_log(
    path: &Path,
    m: &mem::MemSnapshot,
    cpu: &compute::Cpu,
    gpu: &Option<compute::Gpu>,
) -> Result<()> {
    let new = !path.exists();
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    if new {
        writeln!(file, "{LOG_HEADER}")?;
    }
    writeln!(
        file,
        "{},{},{},{},{:.1},{:.1},{}",
        Local::now().format("%Y-%m-%dT%H:%M:%S%z"),
        m.total,
        m.used(),
        m.available,
        m.available_pct(),
        cpu.load_pct,
        gpu.as_ref()
            .map(|g| g.util_pct.to_string())
            .unwrap_or_default()
    )?;
    if file.metadata()?.len() > LOG_MAX_BYTES {
        let text = fs::read_to_string(path)?;
        let lines: Vec<&str> = text.lines().skip(1).collect();
        let keep = &lines[lines.len().saturating_sub(LOG_KEEP_LINES)..];
        let tmp = path.with_extension("csv.tmp");
        fs::write(&tmp, format!("{LOG_HEADER}\n{}\n", keep.join("\n")))?;
        fs::rename(tmp, path)?;
    }
    Ok(())
}

fn audit(path: &Path) -> Result<()> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("no samples yet at {}", path.display()))?;
    let (mut used, mut total, mut load, mut n) = (0f64, 0f64, 0f64, 0u64);
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let (Some(t), Some(u), Some(l)) = (f.get(1), f.get(2), f.get(5)) else {
            continue;
        };
        let (Ok(t), Ok(u), Ok(l)) = (t.parse::<f64>(), u.parse::<f64>(), l.parse::<f64>()) else {
            continue;
        };
        total += t;
        used += u;
        load += l;
        n += 1;
    }
    if n == 0 {
        bail!("no samples yet in {}", path.display());
    }
    println!("Samples:          {n}");
    println!(
        "RAM in use:       {:.1}% (the claim: maybe 5%)",
        used * 100.0 / total
    );
    println!("Average CPU load: {:.1}%", load / n as f64);
    Ok(())
}

fn schedule() -> Result<()> {
    let exe = std::env::current_exe()?.display().to_string();
    let vars: Vec<(&str, String)> = [
        "MEMORY_LANE_TO",
        "MEMORY_LANE_FROM",
        "MEMORY_LANE_FROM_NAME",
        "MEMORY_LANE_GREETING",
        "MEMORY_LANE_THRESHOLD",
        "MEMORY_LANE_NAME_NAMES",
    ]
    .into_iter()
    .filter_map(|k| env(k).map(|v| (k, v)))
    .collect();
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    if cfg!(target_os = "macos") {
        let env_xml: String = vars
            .iter()
            .map(|(k, v)| format!("        <key>{k}</key><string>{}</string>\n", escape(v)))
            .collect();
        let log = state::state_dir()?.join("launchd.log");
        println!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>local.memory-lane</string>
    <key>ProgramArguments</key>
    <array><string>{exe}</string><string>run</string></array>
    <key>StartInterval</key><integer>300</integer>
    <key>EnvironmentVariables</key>
    <dict>
        <key>PATH</key><string>/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin</string>
{env_xml}    </dict>
    <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>"#,
            exe = escape(&exe),
            log = escape(&log.display().to_string()),
        );
        eprintln!(
            "\nSave the XML above as ~/Library/LaunchAgents/local.memory-lane.plist, then run:"
        );
        eprintln!(
            "  launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/local.memory-lane.plist"
        );
        eprintln!("To stop:  launchctl bootout gui/$(id -u)/local.memory-lane");
    } else if cfg!(windows) {
        let task = std::env::current_exe()?.with_file_name("memory-lane-task.exe");
        for (k, v) in &vars {
            println!("setx {k} \"{v}\"");
        }
        println!(
            "schtasks /Create /SC MINUTE /MO 5 /TN memory-lane /TR \"\\\"{}\\\"\" /F",
            task.display()
        );
        eprintln!(
            "\nRun the lines above in a new Command Prompt. If you send through SMTP, also set"
        );
        eprintln!(
            "MEMORY_LANE_SMTP_HOST, MEMORY_LANE_SMTP_USER and MEMORY_LANE_SMTP_PASSWORD with setx."
        );
        eprintln!("Open a new terminal after setx so the task sees the values.");
        eprintln!("To stop:  schtasks /Delete /TN memory-lane /F");
    } else {
        for (k, v) in &vars {
            println!("{k}={v}");
        }
        println!("*/5 * * * * {exe} run");
        eprintln!("\nAdd the lines above with `crontab -e`.");
    }
    Ok(())
}

pub fn cli_main() {
    if let Err(e) = dispatch(Cli::parse().command) {
        eprintln!("memory-lane: {e:#}");
        std::process::exit(1);
    }
}

/// Entry point for the windowless scheduled task: there is no console, so the
/// outcome of each run goes to `last-run.txt` in the state directory.
pub fn task_main() {
    let result = dispatch(Cmd::Run);
    if let Ok(dir) = state::state_dir() {
        let line = match &result {
            Ok(()) => format!("{} ok\n", Local::now().to_rfc3339()),
            Err(e) => format!("{} error: {e:#}\n", Local::now().to_rfc3339()),
        };
        let _ = fs::create_dir_all(&dir).and_then(|_| fs::write(dir.join("last-run.txt"), line));
    }
    if result.is_err() {
        std::process::exit(1);
    }
}

fn dispatch(command: Cmd) -> Result<()> {
    let cfg = Config::load()?;
    let dir = state::state_dir()?;
    let state_path = dir.join("state.json");
    let log_path = dir.join("usage.csv");

    match command {
        Cmd::Status => {
            print_status(&mem::read()?, &compute::read_cpu(), &compute::read_gpu());
        }
        Cmd::Audit => audit(&log_path)?,
        Cmd::Schedule => schedule()?,
        Cmd::Preview { force, day, format } => {
            let m = mem::read()?;
            let (cpu, gpu) = (compute::read_cpu(), compute::read_gpu());
            print_status(&m, &cpu, &gpu);
            if !m.over_threshold(cfg.threshold) && !force {
                println!(
                    "\nNo email: available RAM is not above {}%. Use --force to see one anyway.",
                    cfg.threshold
                );
                return Ok(());
            }
            let mut state = State::load(&state_path)?;
            let facts = Facts {
                mem: m,
                cpu,
                gpu,
                top: if cfg.name_names {
                    compute::top_process()
                } else {
                    None
                },
                today: today()?,
                day: day.unwrap_or(state.letters_sent + 1).max(1),
                greeting: &cfg.greeting,
                from_name: cfg.from_name.as_deref(),
            };
            let (subject, body) = facts.compose(&mut state, &mut rng(), format);
            let envelope = mail::Envelope {
                to: cfg.to.as_deref().unwrap_or("recipient-not-set@example.com"),
                from: cfg.from.as_deref().unwrap_or("sender-not-set@example.com"),
                from_name: cfg.from_name.as_deref(),
            };
            println!(
                "\n{}",
                mail::render(&envelope, &subject, &body, &Local::now().to_rfc2822())
            );
        }
        Cmd::Run => {
            let to = cfg.to.as_deref().context("MEMORY_LANE_TO is not set")?;
            let from = cfg.from.as_deref().context("MEMORY_LANE_FROM is not set")?;
            fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;

            // Overlapping runs: the loser exits quietly instead of sending twice.
            let lock = File::create(dir.join("lock"))?;
            if lock.try_lock().is_err() {
                return Ok(());
            }

            let m = mem::read()?;
            let (cpu, gpu) = (compute::read_cpu(), compute::read_gpu());
            append_log(&log_path, &m, &cpu, &gpu)?;
            if !m.over_threshold(cfg.threshold) {
                return Ok(());
            }
            let today = today()?;
            let mut state = State::load(&state_path)?;
            if state.last_sent == Some(today) {
                return Ok(());
            }

            let mut rng = rng();
            let facts = Facts {
                mem: m,
                cpu,
                gpu,
                top: if cfg.name_names {
                    compute::top_process()
                } else {
                    None
                },
                today,
                day: state.letters_sent + 1,
                greeting: &cfg.greeting,
                from_name: cfg.from_name.as_deref(),
            };
            let format = Format::roll(&mut rng);
            let (subject, body) = facts.compose(&mut state, &mut rng, format);
            let envelope = mail::Envelope {
                to,
                from,
                from_name: cfg.from_name.as_deref(),
            };
            mail::send(
                &envelope,
                &mail::render(&envelope, &subject, &body, &Local::now().to_rfc2822()),
            )
            .context("email failed to send; will try again on the next run")?;

            // Recorded only after a successful send, so a failure gets retried.
            state.letters_sent += 1;
            state.last_sent = Some(today);
            state.save(&state_path)?;
        }
    }
    Ok(())
}
