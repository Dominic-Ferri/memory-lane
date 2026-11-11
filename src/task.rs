// No console window on Windows, so Task Scheduler runs it silently every few minutes.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    memory_lane::task_main();
}
