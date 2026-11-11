<p align="center"><img src="assets/banner.png" alt="memory-lane: Big Dale checks your idle RAM, CPU and GPU" width="100%"></p>
# memory-lane

**Big Dale checks your idle RAM, CPU and GPU, then writes somebody one email a day about it.**

Runs on macOS, Linux and Windows.

On a recent podcast, the CEO of a large AI company said it was "quite terrible" for regular people to have the world's limited supply of DRAM "sitting in their own computer", where it gets used "maybe 5% of the time." He later said the remarks were taken out of context and that he wants you to have tons of memory.

Big Dale heard the first part.

Big Dale had one great season as a hard-throwing lefty closer. He ran in from the bullpen at a dead sprint every time, and he has been talking about it ever since. These days he's a substitute gym teacher, a self-described "free agent in the memory space," and the founder, president and sole employee of Big Dale's Memory Recovery LLC. He has a trucker hat, a gold chain, a Jet Ski he's still paying off and a lot of time. Every day your machine has spare RAM, he writes a letter about it. He also notices your idle CPU cores and your GPU doing nothing, because if we're talking about underutilized compute, we're talking about it.

<p align="center"><img src="assets/demo.gif" alt="Terminal demo of memory-lane preview" width="720"></p>

## An example letter

```text
Subject: Found your RAM. You're welcome.

Hey Sam,

I want you to know I'm not hoarding. I'm saving. There's a difference, and the
difference is I said so. Current count: 6.5 GiB of 24.0 GiB available. That's
27.2% of a machine that has never once been asked to do anything hard.

My CPU is averaging 4% across 10 cores. It hasn't broken a sweat since it left
the factory. Honestly? Same.

Your people are out there begging for GPUs, and I've got this Apple M5 doing
3%. It's like owning a sports car and only driving it to get the mail. Which,
to be fair, is what I'd do with a sports car.

For scale, 6.5 GiB is enough memory for about 1,709,876 Apollo Guidance
Computers. They went to the moon on 4 KB. I'm using 24.0 GiB to watch
highlights.

Talk soon, whether you like it or not,
Big Dale
Free Agent, Memory Division
```

The numbers are real. They come from your machine.

## How it works

Most runs don't send anything. memory-lane runs every five minutes, takes a reading, logs it, and only writes a letter when your free RAM is over the threshold and nothing has gone out yet today.

<p align="center"><img src="docs/diagrams/run-flow.png" alt="Flowchart of one run: take the lock, sample RAM, CPU and GPU, log the sample, check the threshold, check whether a letter already went out today, write the letter, send it, and save state only if the send worked" width="720"></p>

The code is split up the same way. `lib.rs` takes every command, `mem.rs` and `compute.rs` read the machine, and `jokes.rs` is where Big Dale writes. A letter isn't counted until `mail.rs` says the email actually went out, so if a send fails, the next run tries again.

<p align="center"><img src="docs/diagrams/architecture.png" alt="Architecture: the memory-lane CLI and the Windows task binary both call the command dispatcher in lib.rs, which uses the memory, CPU and GPU, Big Dale, saved state and mail modules" width="100%"></p>

Big Dale's attitude changes as the letters pile up. He starts out as a hopeful rookie, and by letter 61 he's sending formal notices from his own company.

<p align="center"><img src="docs/diagrams/letter-arc.png" alt="Timeline of Big Dale's four stages: rookie for letters 1 to 7, comeback tour for 8 to 21, bitter veteran for 22 to 60, and legal notices from letter 61 on" width="100%"></p>

## Features

- **Real memory accounting on macOS, Linux and Windows.**
  - macOS reads `vm_stat` and `hw.memsize`: available = free + inactive + speculative pages.
  - Linux reads `/proc/meminfo` `MemAvailable`, with a fallback for kernels older than 3.14.
  - Windows reads `GlobalMemoryStatusEx`.
- **CPU and GPU checks.** CPU is the load average across all cores on macOS and Linux, and a half-second busy sample on Windows. GPU utilization comes from:
  - Apple Silicon, through `ioreg` (no root needed).
  - NVIDIA, through `nvidia-smi`.
  - AMD on Linux, through sysfs.
  - Any GPU on Windows, through the same counters Task Manager uses.
- **A career arc.** Letters 1-7 are the rookie season. Letters 8-21 are the comeback tour. Letters 22-60 come from a bitter veteran. Letter 61 onward arrive as formal notices from Big Dale's Memory Recovery LLC.
- **No reruns.** Every line in a set gets used before any repeats, and the same subject never shows up two days in a row. About one letter in twenty arrives as a box score or a scouting report instead.
- **One email a day, max.** A failed send is retried on the next run and is never counted as sent.
- **A CSV log of every sample**, so you can audit yourself.
- **Header-injection-safe mail.** Line breaks in any address or name are refused.
- **PG-13, enforced by a test.** The build fails if any template picks up a word that would get it pulled off the air.

## Install

You need Rust 1.89 or newer.

```bash
git clone <this repo's URL> memory-lane
cd memory-lane
cargo install --path .
```

## Try it first (sends nothing)

```bash
memory-lane status                      # what this machine is (not) doing
memory-lane preview --force             # today's letter
memory-lane preview --force --day 75    # skip ahead to the legal department
memory-lane preview --force --format scouting
```

`preview` never sends mail and never changes saved state. It's the best way to enjoy this.

## Send for real

memory-lane sends one of two ways:

- **SMTP, built in (any OS, and the only option on Windows).** Set `MEMORY_LANE_SMTP_HOST` and `MEMORY_LANE_SMTP_PASSWORD`. For Gmail or Outlook, use an app password, not your real one. Port 587 uses STARTTLS and port 465 uses TLS. Plaintext is never used.
- **A mail command (macOS and Linux).** memory-lane tries `msmtp` first, then `sendmail`.
  - **macOS:** run `brew install msmtp` and set up `~/.msmtprc` with your provider's SMTP settings. The `sendmail` that ships with macOS usually accepts mail and then never delivers it.
  - **Linux:** a configured `msmtp`, `sendmail` or Postfix works.

| Variable | What it does | Default |
| --- | --- | --- |
| `MEMORY_LANE_TO` | Who gets the letters | required |
| `MEMORY_LANE_FROM` | A real address you can send from | required |
| `MEMORY_LANE_FROM_NAME` | Your name, shown as "typed up by" | none |
| `MEMORY_LANE_GREETING` | Who Big Dale is writing to | `Sam` |
| `MEMORY_LANE_THRESHOLD` | Send only when available RAM is above this percentage (0-100) | `10` |
| `MEMORY_LANE_NAME_NAMES` | Set to `1` to name your biggest RAM user in the letter | off |
| `MEMORY_LANE_SMTP_HOST` | SMTP server, such as `smtp.gmail.com` | none (use a mail command) |
| `MEMORY_LANE_SMTP_PORT` | 587 (STARTTLS) or 465 (TLS) | `587` |
| `MEMORY_LANE_SMTP_USER` | SMTP login | `MEMORY_LANE_FROM` |
| `MEMORY_LANE_SMTP_PASSWORD` | SMTP password or app password | required with `SMTP_HOST` |
| `MEMORY_LANE_STATE_DIR` | Where the state file and CSV log live | `~/Library/Application Support/memory-lane` (macOS), `~/.local/state/memory-lane` (Linux), `%LOCALAPPDATA%\memory-lane` (Windows) |

`MEMORY_LANE_NAME_NAMES` is off by default because process names say a lot about a computer. Turn it on only if you're fine with the recipient knowing what you run.

### Schedule it

`memory-lane run` samples once, and sends the day's letter if one is due. Run it every five minutes:

```bash
export MEMORY_LANE_TO=friend@example.com MEMORY_LANE_FROM=you@example.com
memory-lane schedule
```

- **macOS:** `schedule` prints a launchd agent with your settings, plus the `launchctl` commands to load and unload it.
- **Linux:** it prints crontab lines.
- **Windows:** it prints `setx` lines for your settings and a `schtasks` command. The task runs `memory-lane-task.exe`, which works like `memory-lane run` but never opens a console window. It writes the result of each run to `last-run.txt` in the state folder. Use a Command Prompt here, since `export` above is the macOS/Linux syntax (`set` in cmd, `$env:` in PowerShell).

On every system, it installs nothing itself.

### Audit yourself

```bash
memory-lane audit
```

This prints how much of your RAM was actually in use across every sample, next to the "maybe 5%" claim, and your average CPU load. Yes, the share of memory in use isn't the same as the share of time it's in use. Big Dale knows. Big Dale doesn't care.

## Be a good neighbor

One email a day from one person is a bit. Thousands of them is a denial-of-service attack with better jokes.

- **Use `preview`.** It costs nothing and has all the material.
- **Send to someone who's in on it,** like the friend who's been waiting for DDR5 prices to come down, or yourself.
- **Use your own real address.** No spoofing, and no running it across a fleet of servers.
- **If anyone asks you to stop, stop.** Every letter promises this in its footer. Big Dale respects a no.
- **This repo ships no one's email address.** Please don't add one.

## Development

```bash
cargo test      # unit tests plus end-to-end runs with simulated memory and a fake sendmail
cargo clippy --all-targets -- -D warnings
```

Every hardware reading can be swapped for a fixture through an environment variable, so the tests run the same way on any machine. See `tests/cli.rs`. The end-to-end tests use a shell-script sendmail, so they run on macOS and Linux. Unit tests run everywhere.

To build Windows binaries from macOS or Linux, install mingw-w64 (`brew install mingw-w64`) and run:

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

`design/` holds the Blender scene for the mascot (`mascot.py`) and the script that composites the banner, the social card and the demo GIF (`cards.sh`).

`docs/diagrams/` holds the three diagrams above. Each one is a self-contained HTML file with the SVG inline, and the `.svg` and `.png` next to it are exports of that file. If you change how a run works, update the HTML and export it again so the pictures don't drift from the code.

## Credits

This started with [ram-altman](https://github.com/IainKay/ram-altman) by Iain Kay (public domain). That's the original bash script, and the original bit is his. It reads `/proc/meminfo`, so it only runs on Linux, and I wanted it on my Mac. I rewrote it from scratch in Rust and kept adding to it. Big Dale took over the letters, the letters started picking on idle CPU cores and GPUs too, and after that it picked up Windows support. Windows users don't need Rust to try it either, because each [release](https://github.com/Dominic-Ferri/memory-lane/releases) has a zip with both `.exe` files.

I didn't write all of it myself. It's built on these Rust crates:

- [clap](https://crates.io/crates/clap) for the commands
- [lettre](https://crates.io/crates/lettre) for sending mail over SMTP
- [chrono](https://crates.io/crates/chrono) for dates and the one-letter-a-day rule
- [serde](https://crates.io/crates/serde) and [serde_json](https://crates.io/crates/serde_json) for the state file
- [rand](https://crates.io/crates/rand) for picking which joke comes next
- [dirs](https://crates.io/crates/dirs) for finding the state folder on each OS
- [anyhow](https://crates.io/crates/anyhow) for error messages
- [libc](https://crates.io/crates/libc) for the CPU load average on macOS and Linux
- [windows-sys](https://crates.io/crates/windows-sys) for reading memory, CPU and processes on Windows

Big Dale is a fictional character. Any resemblance to a real hard-throwing lefty who sprinted in from the bullpen, or to anybody who narrated his own audiobook from a Jet Ski, is a coincidence he'd be flattered by.

## License

MIT
