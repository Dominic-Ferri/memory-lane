use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct Cpu {
    pub cores: u32,
    /// Unix: one-minute load average divided by cores, as a percentage (may pass 100).
    /// Windows: busy share of all cores over a half-second sample.
    pub load_pct: f64,
}

impl Cpu {
    pub fn idle_cores(&self) -> u32 {
        let busy = (self.load_pct / 100.0 * self.cores as f64).ceil() as u32;
        self.cores.saturating_sub(busy)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    pub name: String,
    pub util_pct: u32,
    /// "10 GPU cores" or "12.0 GiB of VRAM"
    pub detail: String,
}

/// Overrides for tests: `MEMORY_LANE_LOADAVG`, `MEMORY_LANE_CPUS`.
pub fn read_cpu() -> Cpu {
    let cores = std::env::var("MEMORY_LANE_CPUS")
        .ok()
        .and_then(|v| v.parse().ok())
        .or_else(|| {
            std::thread::available_parallelism()
                .ok()
                .map(|n| n.get() as u32)
        })
        .unwrap_or(1)
        .max(1);
    let load_pct = match std::env::var("MEMORY_LANE_LOADAVG")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
    {
        Some(load) => load / cores as f64 * 100.0,
        None => live_load_pct(cores),
    };
    Cpu { cores, load_pct }
}

#[cfg(unix)]
fn live_load_pct(cores: u32) -> f64 {
    let mut avg = [0f64; 1];
    // SAFETY: getloadavg writes at most `nelem` doubles into the buffer.
    let n = unsafe { libc::getloadavg(avg.as_mut_ptr(), 1) };
    if n == 1 {
        avg[0] / cores as f64 * 100.0
    } else {
        0.0
    }
}

/// Windows has no load average, so sample idle vs. total CPU time twice.
#[cfg(windows)]
fn live_load_pct(_cores: u32) -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    fn sample() -> Option<(u64, u64)> {
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut idle, mut kernel, mut user) = (zero, zero, zero);
        // SAFETY: three valid out-pointers to FILETIME.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        let ticks = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        // Kernel time already includes idle time.
        Some((ticks(idle), ticks(kernel) + ticks(user)))
    }
    let Some((idle1, total1)) = sample() else {
        return 0.0;
    };
    std::thread::sleep(std::time::Duration::from_millis(500));
    let Some((idle2, total2)) = sample() else {
        return 0.0;
    };
    let total = total2.saturating_sub(total1);
    if total == 0 {
        return 0.0;
    }
    total.saturating_sub(idle2.saturating_sub(idle1)) as f64 * 100.0 / total as f64
}

/// Parses `ioreg -r -d 1 -c IOAccelerator` (Apple GPUs, no root needed).
pub fn parse_ioreg(text: &str) -> Option<Gpu> {
    let quoted = |key: &str| {
        let rest = text.split(&format!("\"{key}\" = \"")).nth(1)?;
        rest.split('"').next().map(str::to_string)
    };
    let number = |key: &str| -> Option<u32> {
        let rest = text.split(&format!("\"{key}\"")).nth(1)?;
        let rest = rest.trim_start_matches([' ', '=']);
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    };
    let name = quoted("model")?;
    let util_pct = number("Device Utilization %")?;
    let detail = number("gpu-core-count")
        .map(|c| format!("{c} GPU cores"))
        .unwrap_or_else(|| "integrated graphics".into());
    Some(Gpu {
        name,
        util_pct,
        detail,
    })
}

/// Parses `nvidia-smi --query-gpu=name,utilization.gpu,memory.total
/// --format=csv,noheader,nounits` (first GPU only).
pub fn parse_nvidia_smi(text: &str) -> Option<Gpu> {
    let mut fields = text.lines().next()?.split(',').map(str::trim);
    let name = fields.next()?.to_string();
    let util_pct = fields.next()?.parse().ok()?;
    let vram_mib: f64 = fields.next()?.parse().ok()?;
    Some(Gpu {
        name,
        util_pct,
        detail: format!("{:.1} GiB of VRAM", vram_mib / 1024.0),
    })
}

/// Parses the `name;percent` line from `WINDOWS_GPU_SCRIPT`.
pub fn parse_windows_gpu(text: &str) -> Option<Gpu> {
    let (name, util) = text.trim().rsplit_once(';')?;
    Some(Gpu {
        name: name.trim().to_string(),
        util_pct: util.trim().parse().ok()?,
        detail: "Windows drivers".into(),
    })
}

/// Any GPU vendor on Windows 10 or 11: the adapter name, plus the summed 3D
/// engine utilization counters (the same numbers Task Manager shows).
const WINDOWS_GPU_SCRIPT: &str = "$n=(Get-CimInstance Win32_VideoController | Select-Object -First 1).Name; \
$s=(Get-Counter '\\GPU Engine(*engtype_3D)\\Utilization Percentage' -ErrorAction SilentlyContinue).CounterSamples; \
$u=0; if ($s) { $u=($s | Measure-Object -Property CookedValue -Sum).Sum }; \
\"$n;$([math]::Round([math]::Min($u,100)))\"";

/// Parses `tasklist /fo csv /nh`: "name.exe","pid","session","#","12,345 K".
/// The memory column's separators vary by locale, so only its digits are kept.
pub fn parse_tasklist(text: &str) -> Option<(String, u64)> {
    text.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.trim().trim_matches('"').split("\",\"").collect();
            let kb: u64 = fields
                .get(4)?
                .chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .ok()?;
            let name = fields[0]
                .strip_suffix(".exe")
                .unwrap_or(fields[0])
                .to_string();
            Some((name, kb * 1024))
        })
        .max_by_key(|(_, bytes)| *bytes)
}

fn output(cmd: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(cmd);
    command.args(args);
    // Keep child consoles from flashing up when the windowless task runs.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let out = command.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Override for tests: `MEMORY_LANE_GPU="name;util;detail"` or `none`.
pub fn read_gpu() -> Option<Gpu> {
    if let Ok(v) = std::env::var("MEMORY_LANE_GPU") {
        let mut p = v.splitn(3, ';');
        return Some(Gpu {
            name: p.next()?.to_string(),
            util_pct: p.next()?.parse().ok()?,
            detail: p.next()?.to_string(),
        });
    }
    if cfg!(target_os = "macos") {
        return parse_ioreg(&output(
            "/usr/sbin/ioreg",
            &["-r", "-d", "1", "-c", "IOAccelerator"],
        )?);
    }
    if let Some(gpu) = output(
        "nvidia-smi",
        &[
            "--query-gpu=name,utilization.gpu,memory.total",
            "--format=csv,noheader,nounits",
        ],
    )
    .and_then(|t| parse_nvidia_smi(&t))
    {
        return Some(gpu);
    }
    if cfg!(windows) {
        let script = WINDOWS_GPU_SCRIPT;
        return output(
            "powershell.exe",
            &["-NoProfile", "-NonInteractive", "-Command", script],
        )
        .and_then(|t| parse_windows_gpu(&t));
    }
    // AMD exposes a plain busy percentage in sysfs.
    let dir = std::fs::read_dir("/sys/class/drm").ok()?;
    for entry in dir.flatten() {
        let busy = entry.path().join("device/gpu_busy_percent");
        if let Some(util) = std::fs::read_to_string(busy)
            .ok()
            .and_then(|s| s.trim().parse().ok())
        {
            return Some(Gpu {
                name: "AMD Radeon GPU".into(),
                util_pct: util,
                detail: "a Radeon".into(),
            });
        }
    }
    None
}

/// Biggest resident process as (name, bytes). Override: `MEMORY_LANE_TOP="name;bytes"`.
pub fn top_process() -> Option<(String, u64)> {
    if let Ok(v) = std::env::var("MEMORY_LANE_TOP") {
        let (name, bytes) = v.split_once(';')?;
        return Some((name.to_string(), bytes.parse().ok()?));
    }
    if cfg!(windows) {
        return parse_tasklist(&output("tasklist", &["/fo", "csv", "/nh"])?);
    }
    parse_ps(&output("ps", &["-A", "-o", "rss=", "-o", "comm="])?)
}

pub fn parse_ps(text: &str) -> Option<(String, u64)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (rss, comm) = l.split_once(char::is_whitespace)?;
            let kb: u64 = rss.parse().ok()?;
            let name = comm.trim().rsplit('/').next()?.to_string();
            Some((name, kb * 1024))
        })
        .max_by_key(|(_, bytes)| *bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioreg_fixture() {
        let gpu = parse_ioreg(include_str!("../tests/fixtures/ioreg_m5.txt")).unwrap();
        assert_eq!(gpu.name, "Apple M5");
        assert_eq!(gpu.util_pct, 0);
        assert_eq!(gpu.detail, "10 GPU cores");
    }

    #[test]
    fn ioreg_without_gpu() {
        assert_eq!(parse_ioreg(""), None);
    }

    #[test]
    fn nvidia_smi_line() {
        let gpu = parse_nvidia_smi("NVIDIA GeForce RTX 4070 SUPER, 3, 12282\n").unwrap();
        assert_eq!(gpu.util_pct, 3);
        assert_eq!(gpu.detail, "12.0 GiB of VRAM");
        assert_eq!(parse_nvidia_smi("garbage"), None);
    }

    #[test]
    fn idle_cores_rounds_busy_up() {
        let cpu = Cpu {
            cores: 10,
            load_pct: 12.0,
        };
        assert_eq!(cpu.idle_cores(), 8);
        let pegged = Cpu {
            cores: 4,
            load_pct: 250.0,
        };
        assert_eq!(pegged.idle_cores(), 0);
    }

    #[test]
    fn tasklist_csv_any_locale() {
        let text = "\"System Idle Process\",\"0\",\"Services\",\"0\",\"8 K\"\r\n\
                    \"chrome.exe\",\"4412\",\"Console\",\"1\",\"812,344 K\"\r\n\
                    \"explorer.exe\",\"5100\",\"Console\",\"1\",\"201.112 K\"\r\n";
        assert_eq!(
            parse_tasklist(text),
            Some(("chrome".into(), 812_344 * 1024))
        );
        assert_eq!(parse_tasklist("garbage"), None);
    }

    #[test]
    fn windows_gpu_line() {
        let gpu = parse_windows_gpu("NVIDIA GeForce RTX 3060; 7\r\n").unwrap();
        assert_eq!(
            (gpu.name.as_str(), gpu.util_pct),
            ("NVIDIA GeForce RTX 3060", 7)
        );
        assert_eq!(parse_windows_gpu("Microsoft Basic Display Adapter;"), None);
    }

    #[test]
    fn ps_picks_biggest_and_strips_path() {
        let text = "  1200 /usr/bin/zsh\n741632 /Applications/Big App.app/Contents/MacOS/Big App\n 50 launchd\n";
        assert_eq!(parse_ps(text), Some(("Big App".into(), 741_632 * 1024)));
    }
}
