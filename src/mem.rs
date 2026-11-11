use anyhow::{Context, Result, bail};
#[cfg(not(windows))]
use std::process::Command;

/// Memory figures in bytes. `available` is what programs could claim without swapping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemSnapshot {
    pub total: u64,
    pub available: u64,
    pub free: u64,
    pub cache: u64,
}

impl MemSnapshot {
    pub fn used(&self) -> u64 {
        self.total - self.available
    }

    pub fn available_pct(&self) -> f64 {
        self.available as f64 * 100.0 / self.total as f64
    }

    /// Strictly above: exactly `threshold`% does not count.
    pub fn over_threshold(&self, threshold: u8) -> bool {
        self.available as u128 * 100 > threshold as u128 * self.total as u128
    }
}

/// Parses Linux `/proc/meminfo`. Kernels before 3.14 lack `MemAvailable`,
/// so it falls back to free + reclaimable cache.
pub fn parse_meminfo(text: &str) -> Result<MemSnapshot> {
    let mut total = None;
    let (mut free, mut available, mut buffers, mut cached, mut slab, mut shmem) =
        (0u64, None, 0u64, 0u64, 0u64, 0u64);
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(key), Some(value)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Ok(kb) = value.parse::<u64>() else {
            continue;
        };
        // Exact key match, so "SwapCached:" is never read as "Cached:".
        match key {
            "MemTotal:" => total = Some(kb),
            "MemFree:" => free = kb,
            "MemAvailable:" => available = Some(kb),
            "Buffers:" => buffers = kb,
            "Cached:" => cached = kb,
            "SReclaimable:" => slab = kb,
            "Shmem:" => shmem = kb,
            _ => {}
        }
    }
    let total = match total {
        Some(t) if t > 0 => t,
        _ => bail!("no MemTotal in meminfo"),
    };
    let cache = (buffers + cached + slab).saturating_sub(shmem);
    let available = available.unwrap_or(free + cache).min(total);
    Ok(MemSnapshot {
        total: total * 1024,
        available: available * 1024,
        free: free * 1024,
        cache: cache * 1024,
    })
}

/// Parses macOS `vm_stat` output. Available = free + inactive + speculative pages,
/// the pages the kernel can hand out without compressing or swapping.
pub fn parse_vm_stat(text: &str, total: u64) -> Result<MemSnapshot> {
    let page_size = text
        .lines()
        .next()
        .and_then(|l| l.split("page size of ").nth(1))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse::<u64>().ok())
        .context("vm_stat output has no page size")?;
    let pages = |name: &str| -> u64 {
        text.lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|rest| rest.trim().trim_end_matches('.').parse().ok())
            .unwrap_or(0)
    };
    if total == 0 {
        bail!("total memory is zero");
    }
    let free = pages("Pages free:") * page_size;
    let available =
        (pages("Pages free:") + pages("Pages inactive:") + pages("Pages speculative:")) * page_size;
    let cache = pages("File-backed pages:") * page_size;
    Ok(MemSnapshot {
        total,
        available: available.min(total),
        free: free.min(total),
        cache: cache.min(total),
    })
}

#[cfg(not(windows))]
fn run(cmd: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(cmd)
        .args(args)
        .output()
        .with_context(|| format!("cannot run {cmd}"))?;
    if !out.status.success() {
        bail!("{cmd} exited with {}", out.status);
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Reads the live machine, or fixture files named by `MEMORY_LANE_MEMINFO`
/// or `MEMORY_LANE_VMSTAT` (+ `MEMORY_LANE_TOTAL_BYTES`).
pub fn read() -> Result<MemSnapshot> {
    if let Ok(path) = std::env::var("MEMORY_LANE_MEMINFO") {
        let text = std::fs::read_to_string(&path).with_context(|| format!("cannot read {path}"))?;
        return parse_meminfo(&text);
    }
    if let Ok(path) = std::env::var("MEMORY_LANE_VMSTAT") {
        let text = std::fs::read_to_string(&path).with_context(|| format!("cannot read {path}"))?;
        let total = std::env::var("MEMORY_LANE_TOTAL_BYTES")
            .context("MEMORY_LANE_VMSTAT needs MEMORY_LANE_TOTAL_BYTES")?
            .parse()
            .context("MEMORY_LANE_TOTAL_BYTES is not a number")?;
        return parse_vm_stat(&text, total);
    }
    #[cfg(windows)]
    return read_windows();
    #[cfg(not(windows))]
    if cfg!(target_os = "macos") {
        let total = run("/usr/sbin/sysctl", &["-n", "hw.memsize"])?
            .trim()
            .parse()
            .context("bad hw.memsize")?;
        parse_vm_stat(&run("/usr/bin/vm_stat", &[])?, total)
    } else {
        let text = std::fs::read_to_string("/proc/meminfo")
            .context("cannot read /proc/meminfo (needs Linux, macOS or Windows)")?;
        parse_meminfo(&text)
    }
}

/// Windows "available" is standby (cache) plus free and zeroed pages, the same
/// idea as Linux MemAvailable. Cache is the system file cache.
#[cfg(windows)]
fn read_windows() -> Result<MemSnapshot> {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetPerformanceInfo, PERFORMANCE_INFORMATION,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    // SAFETY: both structs are plain data; each call gets its size and a valid pointer.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        bail!("GlobalMemoryStatusEx failed");
    }
    let mut perf: PERFORMANCE_INFORMATION = unsafe { std::mem::zeroed() };
    let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
    let cache = if unsafe { K32GetPerformanceInfo(&mut perf, size) } != 0 {
        perf.SystemCache as u64 * perf.PageSize as u64
    } else {
        0
    };
    let total = status.ullTotalPhys;
    if total == 0 {
        bail!("total memory is zero");
    }
    let available = status.ullAvailPhys.min(total);
    Ok(MemSnapshot {
        total,
        available,
        free: available.saturating_sub(cache),
        cache: cache.min(total),
    })
}

pub fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / 1_073_741_824.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEMINFO: &str = "MemTotal:       16000000 kB
MemFree:          300000 kB
MemAvailable:    9000000 kB
Buffers:          200000 kB
Cached:          8000000 kB
SwapCached:       999999 kB
SReclaimable:     500000 kB
Shmem:            100000 kB
";

    #[test]
    fn meminfo_uses_mem_available() {
        let m = parse_meminfo(MEMINFO).unwrap();
        assert_eq!(m.total, 16_000_000 * 1024);
        assert_eq!(m.available, 9_000_000 * 1024);
        assert_eq!(m.used(), 7_000_000 * 1024);
        assert_eq!(m.cache, 8_600_000 * 1024);
    }

    #[test]
    fn meminfo_fallback_ignores_swapcached() {
        let text = "MemTotal: 16000000 kB\nMemFree: 1000000 kB\nBuffers: 200000 kB\n\
                    Cached: 3000000 kB\nSwapCached: 999999 kB\nSReclaimable: 500000 kB\nShmem: 700000 kB\n";
        let m = parse_meminfo(text).unwrap();
        assert_eq!(m.available, 4_000_000 * 1024);
        assert_eq!(gib(m.available), "3.8 GiB");
    }

    #[test]
    fn meminfo_without_total_fails() {
        assert!(parse_meminfo("MemFree: 5 kB\n").is_err());
    }

    #[test]
    fn available_clamped_to_total() {
        let m = parse_meminfo("MemTotal: 100 kB\nMemAvailable: 500 kB\n").unwrap();
        assert_eq!(m.available, m.total);
    }

    #[test]
    fn threshold_is_strict() {
        let at = |avail| MemSnapshot {
            total: 1000,
            available: avail,
            free: 0,
            cache: 0,
        };
        assert!(!at(100).over_threshold(10));
        assert!(at(101).over_threshold(10));
    }

    #[test]
    fn vm_stat_fixture() {
        let text = include_str!("../tests/fixtures/vm_stat_m5.txt");
        let m = parse_vm_stat(text, 25_769_803_776).unwrap();
        // free 9641 + inactive 426888 + speculative 1313 pages of 16 KiB
        assert_eq!(m.available, (9_641 + 426_888 + 1_313) * 16_384);
        assert_eq!(m.free, 9_641 * 16_384);
        assert_eq!(m.cache, 283_711 * 16_384);
    }

    #[test]
    fn vm_stat_without_page_size_fails() {
        assert!(parse_vm_stat("Pages free: 5.\n", 100).is_err());
    }
}
