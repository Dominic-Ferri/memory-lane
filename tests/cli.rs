//! End-to-end runs of the binary with simulated memory and a fake sendmail.
//! The fake sendmail is a shell script, so these run on Unix only.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Sandbox {
    dir: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Sandbox {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("sendmail");
        fs::write(
            &fake,
            format!(
                "#!/bin/sh\n[ -e '{d}/fail' ] && exit 75\ncat >> '{d}/outbox'\necho '=====END=====' >> '{d}/outbox'\n",
                d = dir.path().display()
            ),
        )
        .unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        fs::create_dir(dir.path().join("state")).unwrap();
        Sandbox { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// total free available buffers cached slab shmem (kB); empty available = old kernel
    #[allow(clippy::too_many_arguments)]
    fn mem(
        &self,
        total: u64,
        free: u64,
        available: Option<u64>,
        buffers: u64,
        cached: u64,
        slab: u64,
        shmem: u64,
    ) {
        let avail = available
            .map(|a| format!("MemAvailable: {a} kB\n"))
            .unwrap_or_default();
        fs::write(
            self.path("meminfo"),
            format!(
                "MemTotal: {total} kB\nMemFree: {free} kB\n{avail}Buffers: {buffers} kB\nCached: {cached} kB\n\
                 SwapCached: 999999 kB\nSReclaimable: {slab} kB\nShmem: {shmem} kB\n"
            ),
        )
        .unwrap();
    }

    fn cmd(&self, args: &[&str], today: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_memory-lane"));
        c.args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("MEMORY_LANE_TO", "to@example.com")
            .env("MEMORY_LANE_FROM", "from@example.com")
            .env("MEMORY_LANE_STATE_DIR", self.path("state"))
            .env("MEMORY_LANE_MEMINFO", self.path("meminfo"))
            .env("MEMORY_LANE_SENDMAIL", self.path("sendmail"))
            .env("MEMORY_LANE_LOADAVG", "0.4")
            .env("MEMORY_LANE_CPUS", "8")
            .env("MEMORY_LANE_GPU", "Test GPU;3;8.0 GiB of VRAM")
            .env("MEMORY_LANE_TODAY", today);
        c
    }

    fn run(&self, today: &str) -> Output {
        self.cmd(&["run"], today).output().unwrap()
    }

    fn sent(&self) -> usize {
        fs::read_to_string(self.path("outbox"))
            .map(|s| s.matches("=====END=====").count())
            .unwrap_or(0)
    }

    fn mails(&self) -> Vec<String> {
        fs::read_to_string(self.path("outbox"))
            .unwrap_or_default()
            .split("=====END=====\n")
            .filter(|m| !m.trim().is_empty())
            .map(str::to_string)
            .collect()
    }
}

fn plenty(s: &Sandbox) {
    s.mem(
        16_000_000,
        300_000,
        Some(9_000_000),
        200_000,
        8_000_000,
        500_000,
        100_000,
    );
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn one_email_per_day_and_csv_log() {
    let s = Sandbox::new();
    plenty(&s);
    assert!(s.run("2026-03-02").status.success());
    assert_eq!(s.sent(), 1, "cache counts as available");
    s.run("2026-03-02");
    s.run("2026-03-02");
    assert_eq!(s.sent(), 1, "same day sends nothing more");

    let log = fs::read_to_string(s.path("state/usage.csv")).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 4, "header + three samples");
    assert_eq!(
        lines[3].split(',').nth(2),
        Some((7_000_000u64 * 1024).to_string().as_str())
    );

    s.run("2026-03-03");
    assert_eq!(s.sent(), 2, "next day sends again");
    let mail = &s.mails()[0];
    assert!(mail.starts_with("From: from@example.com\nTo: to@example.com\nSubject: "));
    assert!(mail.contains("Auto-Submitted: auto-generated"));
    assert!(mail.contains("Test GPU") || mail.contains("BOX SCORE") || mail.contains("SCOUTING"));
}

#[test]
fn threshold_edges() {
    let s = Sandbox::new();
    s.mem(
        16_000_000,
        300_000,
        Some(1_000_000),
        100_000,
        800_000,
        100_000,
        100_000,
    );
    s.run("2026-03-02");
    assert_eq!(s.sent(), 0, "6.2% available: no email");
    s.mem(
        16_000_000,
        300_000,
        Some(1_600_000),
        100_000,
        800_000,
        100_000,
        100_000,
    );
    s.run("2026-03-02");
    assert_eq!(s.sent(), 0, "exactly 10%: no email");
    s.mem(
        16_000_000,
        300_000,
        Some(1_600_001),
        100_000,
        800_000,
        100_000,
        100_000,
    );
    s.run("2026-03-02");
    assert_eq!(s.sent(), 1, "just over 10%: email");
}

#[test]
fn failed_send_is_retried_and_not_recorded() {
    let s = Sandbox::new();
    plenty(&s);
    fs::write(s.path("fail"), "").unwrap();
    let out = s.run("2026-03-02");
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("will try again"));
    assert!(!s.path("state/state.json").exists(), "failure not recorded");
    fs::remove_file(s.path("fail")).unwrap();
    assert!(s.run("2026-03-02").status.success());
    assert_eq!(s.sent(), 1, "retry succeeds");
}

#[test]
fn escalates_and_never_repeats_back_to_back() {
    let s = Sandbox::new();
    plenty(&s);
    let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    for i in 0..70 {
        let day = (start + chrono::Days::new(i)).to_string();
        assert!(s.run(&day).status.success());
    }
    let mails = s.mails();
    assert_eq!(mails.len(), 70);
    assert!(mails[0].contains("Free Agent, Memory Division"));
    assert!(mails[9].contains("Comeback Player"));
    assert!(mails[29].contains("Veteran Presence"));
    assert!(mails[69].contains("Memory Recovery LLC"));
    let subjects: Vec<&str> = mails.iter().map(|m| m.lines().nth(2).unwrap()).collect();
    assert!(
        subjects.windows(2).all(|w| w[0] != w[1]),
        "back-to-back subject repeat"
    );
}

#[test]
fn old_kernel_fallback_estimate() {
    let s = Sandbox::new();
    s.mem(
        16_000_000, 1_000_000, None, 200_000, 3_000_000, 500_000, 700_000,
    );
    let out = stdout(&s.cmd(&["status"], "2026-03-02").output().unwrap());
    assert!(out.contains("Available:   3.8 GiB"), "{out}");
}

#[test]
fn macos_vm_stat_fixture() {
    let s = Sandbox::new();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vm_stat_m5.txt");
    let out = s
        .cmd(&["status"], "2026-03-02")
        .env_remove("MEMORY_LANE_MEMINFO")
        .env("MEMORY_LANE_VMSTAT", fixture)
        .env("MEMORY_LANE_TOTAL_BYTES", "25769803776")
        .output()
        .unwrap();
    let text = stdout(&out);
    assert!(
        text.contains("RAM total:   24.0 GiB") && text.contains("Available:   6.7 GiB"),
        "{text}"
    );
}

#[test]
fn preview_sends_and_saves_nothing() {
    let s = Sandbox::new();
    s.mem(
        16_000_000,
        300_000,
        Some(1_000_000),
        100_000,
        800_000,
        100_000,
        100_000,
    );
    let low = stdout(&s.cmd(&["preview"], "2026-03-02").output().unwrap());
    assert!(low.contains("No email") && low.contains("--force"));
    let forced = stdout(
        &s.cmd(&["preview", "--force", "--day", "90"], "2026-03-02")
            .output()
            .unwrap(),
    );
    assert!(forced.contains("Memory Recovery LLC") && forced.contains("Subject: "));
    assert_eq!(s.sent(), 0);
    assert!(!s.path("state/state.json").exists());
}

#[test]
fn config_errors_refused() {
    let s = Sandbox::new();
    plenty(&s);
    let cases: [(&str, &str); 4] = [
        ("MEMORY_LANE_TO", ""),
        ("MEMORY_LANE_THRESHOLD", "10.5"),
        ("MEMORY_LANE_FROM_NAME", "Dale\nBcc: everyone@example.com"),
        ("MEMORY_LANE_TO", "a@example.com, b@example.com"),
    ];
    for (key, value) in cases {
        let out = s
            .cmd(&["run"], "2026-03-02")
            .env(key, value)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{key}={value:?} accepted");
    }
    assert_eq!(s.sent(), 0);
}

#[test]
fn names_the_ram_hog_only_when_asked() {
    let s = Sandbox::new();
    plenty(&s);
    let quiet = stdout(
        &s.cmd(&["preview", "--day", "1"], "2026-03-02")
            .env("MEMORY_LANE_TOP", "Chrome;3221225472")
            .output()
            .unwrap(),
    );
    assert!(!quiet.contains("Chrome"));
    let named = stdout(
        &s.cmd(&["preview", "--day", "1"], "2026-03-02")
            .env("MEMORY_LANE_TOP", "Chrome;3221225472")
            .env("MEMORY_LANE_NAME_NAMES", "1")
            .output()
            .unwrap(),
    );
    assert!(
        named.contains("Chrome") && named.contains("3.0 GiB"),
        "{named}"
    );
}
