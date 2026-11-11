//! Every word Big Dale says. Keep it PG-13: the `pg13` test enforces it.

use crate::compute::{Cpu, Gpu};
use crate::mem::{MemSnapshot, gib};
use crate::state::State;
use chrono::{Datelike, NaiveDate, Weekday};
use rand::Rng;

pub struct Facts<'a> {
    pub mem: MemSnapshot,
    pub cpu: Cpu,
    pub gpu: Option<Gpu>,
    pub top: Option<(String, u64)>,
    pub today: NaiveDate,
    /// Which letter this is, starting at 1. Drives the escalation.
    pub day: u32,
    pub greeting: &'a str,
    pub from_name: Option<&'a str>,
}

pub struct Tier {
    pub name: &'static str,
    pub salutation: &'static str,
    pub title: &'static str,
    pub subjects: &'static [&'static str],
    pub bodies: &'static [&'static str],
}

pub const TIERS: [Tier; 4] = [
    Tier {
        name: "rookie",
        salutation: "Hey {greeting},",
        title: "Free Agent, Memory Division",
        subjects: &[
            "Found your RAM. You're welcome.",
            "{avail} of premium RAM, unsigned and available",
            "Scouting report: my computer is loaded",
            "Big Dale here. We need to talk about my RAM.",
            "{pct}% of my memory is just standing around",
        ],
        bodies: &[
            "Name's Dale. Big Dale. I heard you think people shouldn't have RAM sitting in their computers. Well, I've got {avail} of it sitting right here out of {total}, and it's not going anywhere. It's like me in high school: tons of potential, zero responsibilities.",
            "I want you to know I'm not hoarding. I'm saving. There's a difference, and the difference is I said so. Current count: {avail} of {total} available. That's {pct}% of a machine that has never once been asked to do anything hard.",
            "Some guys peak in high school. My RAM peaked the day I bought it and has been coasting ever since. {avail} free out of {total}. Honestly, it's inspiring.",
            "Look, I'm not saying I'm the best computer owner in western Pennsylvania. Other people are saying it. Mostly my mom. Anyway, {avail} of my {total} is free, and I thought you should hear it from me first.",
            "Stat line for today: {total} installed, {avail} available, {pct}% doing absolutely nothing. If RAM had a contract year, mine would be getting cut.",
            "Quick intro for the people in the back: Big Dale. Lefty. Closer. Number 49. I used to run in from the bullpen at a dead sprint, because walking is for middle relievers. Today I'm sprinting in with {avail} of free RAM out of {total}.",
        ],
    },
    Tier {
        name: "comeback",
        salutation: "{greeting}, my guy,",
        title: "Comeback Player of the Year (Self-Nominated)",
        subjects: &[
            "Letter {day}: still got it",
            "The comeback tour continues ({avail} strong)",
            "You can't trade what you can't find",
            "Re: Re: Re: my RAM",
        ],
        bodies: &[
            "Letter number {day}. People said I'd stop writing. People were wrong. People are usually wrong, that's why I don't listen to them. {avail} of my {total} is free today, same as it ever was.",
            "I've been training. Not my body, my RAM. It can now sit idle at {pct}% of capacity, which coaches are calling elite and my wife is calling \"why are you still doing this.\"",
            "My buddy Gary says if you send a man the same email {day} times it's called spam. Gary has never been right about anything, including the Steelers. {avail} free. {total} total.",
            "You ever get the feeling somebody's not reading your emails? Me neither. Anyway, it's {avail} free out of {total}, and I'm running it back.",
            "I'm recording these letters for the audiobook of my life. I narrate it myself, on a Jet Ski, because that's where the acoustics are. Chapter {day}: {avail} of {total}, still free, still mine.",
            "I spent a winter pitching in Mexico. The fans gave me a nickname, I gave them three saves, and nobody's been able to explain it since. Point is, I've been counted out before. {avail} free today. Count that.",
        ],
    },
    Tier {
        name: "veteran",
        salutation: "{greeting}.",
        title: "Veteran Presence",
        subjects: &[
            "Letter {day}. I know you're getting these.",
            "{avail} of RAM and a grudge",
            "Not mad. Just reporting.",
            "I could've been a data center",
        ],
        bodies: &[
            "Letter {day}. I used to think you'd write back. Now I just think about how {avail} of my {total} is free and nobody, not you, not the cloud, not my own kids, has asked to use any of it.",
            "I'm not bitter. Bitter is what my dad called the beer at my wedding. I'm just a man with {avail} of available memory and a lot of time to type.",
            "I gave this RAM the best years of my life. I installed it myself. I touched the metal part first so I wouldn't shock it. And how does it repay me? By sitting at {pct}% available like a lineman on a bye week.",
            "They say the comeback is always stronger than the setback. They also say a lot of stuff on mugs. {avail} free of {total}. Letter {day}.",
            "These days I teach gym at the middle school. Substitute, but it's still teaching. The kids ask about my playing days and I tell them about my RAM: {avail} of {total}, free, letter {day}. They don't get it either.",
            "I got voted off an island on TV once. No food, no shelter, no dignity, and I still had more going on than my RAM does at {pct}% available.",
        ],
    },
    Tier {
        name: "notice",
        salutation: "Dear {greeting},",
        title: "Founder, President and Sole Employee, Big Dale's Memory Recovery LLC",
        subjects: &[
            "NOTICE #{day}: Unclaimed memory",
            "FINAL NOTICE (this is not the final notice)",
            "Big Dale's Memory Recovery LLC: Account Statement",
            "Re: Your RAM Situation (Ref. BD-{day})",
        ],
        bodies: &[
            "RE: UNCLAIMED MEMORY, NOTICE #{day}\n\nThis letter is to inform you that {avail} of Random Access Memory remains unallocated at the premises of one (1) concerned owner. Total memory on site: {total}. Big Dale's Memory Recovery LLC has made {day} documented attempts at contact and considers this matter extremely open.",
            "ACCOUNT STATEMENT\n\n  Memory on premises:   {total}\n  Memory unclaimed:     {avail} ({pct}%)\n  Notices sent:         {day}\n  Replies received:     0\n  Big Dale's patience:  technically infinite\n\nPlease remit nothing. Big Dale just wants you to know.",
            "Big Dale's Memory Recovery LLC is a fully registered business, in the sense that I said it out loud at a Sheetz. Our records show {avail} of idle RAM at this location as of today. This is notice #{day}. We will keep counting. Counting is the one thing we're good at.",
            "Big Dale's Memory Recovery LLC operates out of my brother's spare room, which counts as a corporate office once you put a plant in it. Notice #{day}: {avail} of {total} remains unclaimed. The plant is also doing nothing. We're looking into it.",
        ],
    },
];

const CPU_IDLE: &[&str] = &[
    "And while I've got you: the CPU. You said RAM gets used maybe 5% of the time. My processor is at {load}% right now. It's got {cores} cores, and {idle_cores} of them are basically on the bench eating sunflower seeds.",
    "Also, my CPU is running at {load}%. That's not a computer, that's a guy at the DMV. {idle_cores} of {cores} cores clocked in and immediately went on break.",
    "Compute report: {cores} cores, {load}% load. If a data center ran like this you'd fire the whole data center. I'm not firing mine. We're family.",
    "Bonus finding: {idle_cores} out of {cores} CPU cores are idle. You want underutilized compute? I've got underutilized compute. I've got it in bulk. I'm the Costco of not doing anything.",
    "My CPU is averaging {load}% across {cores} cores. It hasn't broken a sweat since it left the factory. Honestly? Same.",
];

const CPU_BUSY: &[&str] = &[
    "My CPU is at {load}% today, so for once somebody in this house is working. Don't get used to it.",
    "CPU's pulling {load}% across {cores} cores. Before you ask, no, it's not for you. It's doing important stuff. I think. I didn't check.",
];

const GPU_IDLE: &[&str] = &[
    "And the graphics card. I've got this {gpu} in here at {gpu_pct}% utilization. That's a GPU on a gap year. You could be training something on it. I'm using it to display a desktop background of a bass boat.",
    "Graphics department update: {gpu}, {gpu_pct}% busy. It's got {gpu_detail} and the work ethic of a substitute teacher on a Friday.",
    "Your people are out there begging for GPUs, and I've got this {gpu} doing {gpu_pct}%. It's like owning a sports car and only driving it to get the mail. Which, to be fair, is what I'd do with a sports car.",
    "My {gpu} is at {gpu_pct}%. The fans aren't even spinning. It's not a GPU anymore. It's a paperweight with RGB.",
];

const GPU_MID: &[&str] = &[
    "My {gpu} is cruising at {gpu_pct}%. Not idle, not working. Just vibing, like a guy on the clock at a gas station at 2 a.m.",
];

const GPU_BUSY: &[&str] = &[
    "The {gpu} is at {gpu_pct}% today. Before you get excited, that's my nephew playing video games. It's not for sale. Neither is he.",
];

const NO_GPU: &[&str] =
    &["No graphics card detected. Big Dale runs lean, like a quarterback with no offensive line."];

const CONVERSIONS: &[&str] = &[
    "For scale, {avail} is enough memory for about {agc} Apollo Guidance Computers. They went to the moon on 4 KB. I'm using {total} to watch highlights.",
    "That's roughly {gateways} 1995 family PCs' worth of RAM, at 8 MB a box. I could build a herd.",
    "That's room for about {tabs} more browser tabs, and believe me, I'm trying.",
    "That's {floppies} floppy disks' worth of RAM. My dad would have sold the house for this.",
];

const HOG: &[&str] = &[
    "Biggest RAM user on the roster today: {hog} at {hog_size}. And even the starter's only playing half the game.",
    "Leading scorer: {hog}, using {hog_size}. Somebody tell that guy he's making the rest of the team look lazy.",
];

const SIGNOFFS: &[&str] = &[
    "Stay hungry (for RAM),",
    "Keep chasing greatness,",
    "Your biggest fan and also your biggest problem,",
    "Respectfully, but not that respectfully,",
    "Talk soon, whether you like it or not,",
    "Stay humble (I won't),",
    "Running in from the bullpen,",
    "Narrated for the audiobook,",
];

const BOX_SCORE: &str = "BOX SCORE, LETTER #{day}

             INSTALLED     AVAILABLE
  RAM        {total:>10}    {avail:>10} ({pct}%)
  CPU        {cores} cores      {idle_cores} on the bench ({load}% load)
  GPU        {gpu_line}

  Player of the game: nobody. Nobody played.";

const SCOUTING: &str = "SCOUTING REPORT: one (1) home computer

  Strengths:   {total} of RAM. Shows up every day.
  Weaknesses:  {avail} of it won't get off the bench.
  Motor:       {cores} CPU cores running at about {load}%.
  Arm:         {gpu_line}
  Comparable:  a vending machine in a closed school.
  Projection:  will be emailing you again tomorrow.";

const FOOTER: &str = "--
One email a day, max, from one guy's computer.
Reply \"stop\" and it stops. Big Dale respects a no.";

pub fn tier_for(day: u32) -> &'static Tier {
    match day {
        0..=7 => &TIERS[0],
        8..=21 => &TIERS[1],
        22..=60 => &TIERS[2],
        _ => &TIERS[3],
    }
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn special_day(today: NaiveDate) -> Option<&'static str> {
    Some(match (today.month(), today.day()) {
        (1, 1) => "New year, same RAM. Some traditions you just keep.",
        (7, 4) => "Happy Fourth. My RAM is free, like America.",
        (10, 31) => {
            "Happy Halloween. My RAM's dressing up as \"unused\" again this year. Same costume every year. Classic."
        }
        (12, 25) => {
            "Merry Christmas. I didn't get you anything, but I'm also not giving you any RAM, so we're even."
        }
        _ => match today.weekday() {
            Weekday::Sat | Weekday::Sun => "It's the weekend, so the RAM's off too. Union rules.",
            _ => return None,
        },
    })
}

impl Facts<'_> {
    fn fill(&self, template: &str) -> String {
        let avail = self.mem.available;
        let gpu_line = match &self.gpu {
            Some(g) => format!("{}, {}% busy", g.name, g.util_pct),
            None => "none. Throws with his legs.".into(),
        };
        let mut out = template
            .replace("{total:>10}", &format!("{:>10}", gib(self.mem.total)))
            .replace("{avail:>10}", &format!("{:>10}", gib(avail)))
            .replace("{greeting}", self.greeting)
            .replace("{total}", &gib(self.mem.total))
            .replace("{avail}", &gib(avail))
            .replace("{pct}", &format!("{:.1}", self.mem.available_pct()))
            .replace("{day}", &self.day.to_string())
            .replace("{cores}", &self.cpu.cores.to_string())
            .replace("{idle_cores}", &self.cpu.idle_cores().to_string())
            .replace("{load}", &format!("{:.0}", self.cpu.load_pct))
            .replace("{gpu_line}", &gpu_line)
            .replace("{agc}", &thousands(avail / 4096))
            .replace("{gateways}", &thousands(avail / (8 << 20)))
            .replace("{tabs}", &thousands(avail / (150 << 20)))
            .replace("{floppies}", &thousands(avail / 1_474_560));
        if let Some(g) = &self.gpu {
            out = out
                .replace("{gpu}", &g.name)
                .replace("{gpu_pct}", &g.util_pct.to_string())
                .replace("{gpu_detail}", &g.detail);
        }
        if let Some((name, bytes)) = &self.top {
            out = out
                .replace("{hog}", name)
                .replace("{hog_size}", &gib(*bytes));
        }
        out
    }

    /// Builds (subject, body). Advances the shuffle bags in `state`; the caller
    /// saves `state` only if the email actually goes out.
    pub fn compose(
        &self,
        state: &mut State,
        rng: &mut impl Rng,
        format: Format,
    ) -> (String, String) {
        let tier = tier_for(self.day);
        let mut pick = |list: &str, items: &[&'static str]| -> &'static str {
            items[state.pick(&format!("{}_{list}", tier.name), items.len(), rng)]
        };
        let subject = self.fill(pick("subject", tier.subjects));

        let main = match format {
            Format::BoxScore => BOX_SCORE.to_string(),
            Format::Scouting => SCOUTING.to_string(),
            Format::Letter => {
                let mut paragraphs = vec![pick("body", tier.bodies).to_string()];
                let cpu = if self.cpu.load_pct >= 70.0 {
                    ("cpu_busy", CPU_BUSY)
                } else {
                    ("cpu", CPU_IDLE)
                };
                paragraphs.push(pick(cpu.0, cpu.1).into());
                let gpu = match &self.gpu {
                    None => ("no_gpu", NO_GPU),
                    Some(g) if g.util_pct >= 70 => ("gpu_busy", GPU_BUSY),
                    Some(g) if g.util_pct > 30 => ("gpu_mid", GPU_MID),
                    Some(_) => ("gpu", GPU_IDLE),
                };
                paragraphs.push(pick(gpu.0, gpu.1).into());
                paragraphs.push(pick("conversion", CONVERSIONS).into());
                if self.top.is_some() {
                    paragraphs.push(pick("hog", HOG).into());
                }
                if let Some(line) = special_day(self.today) {
                    paragraphs.push(line.into());
                }
                paragraphs.join("\n\n")
            }
        };

        let mut signature = format!("{}\nBig Dale\n{}", pick("signoff", SIGNOFFS), tier.title);
        if let Some(name) = self.from_name {
            signature.push_str(&format!("\n(typed up by {name})"));
        }
        let body = format!(
            "{}\n\n{}\n\n{}\n\n{}",
            self.fill(tier.salutation),
            self.fill(&main),
            signature,
            FOOTER
        );
        (subject, body)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, clap::ValueEnum)]
pub enum Format {
    Letter,
    BoxScore,
    Scouting,
}

impl Format {
    /// About one letter in twenty comes as a stat sheet instead.
    pub fn roll(rng: &mut impl Rng) -> Format {
        match rng.random_range(0..40) {
            0 => Format::BoxScore,
            1 => Format::Scouting,
            _ => Format::Letter,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn facts(day: u32, gpu: Option<Gpu>, load_pct: f64) -> Facts<'static> {
        Facts {
            mem: MemSnapshot {
                total: 16 << 30,
                available: 9 << 30,
                free: 1 << 30,
                cache: 8 << 30,
            },
            cpu: Cpu {
                cores: 10,
                load_pct,
            },
            gpu,
            top: Some(("Chrome".into(), 3 << 30)),
            today: NaiveDate::from_ymd_opt(2026, 11, 10).unwrap(),
            day,
            greeting: "Sam",
            from_name: Some("Pat"),
        }
    }

    fn all_text() -> Vec<&'static str> {
        let mut all: Vec<&str> = TIERS
            .iter()
            .flat_map(|t| {
                [t.salutation, t.title]
                    .into_iter()
                    .chain(t.subjects.iter().copied())
                    .chain(t.bodies.iter().copied())
            })
            .collect();
        for list in [
            CPU_IDLE,
            CPU_BUSY,
            GPU_IDLE,
            GPU_MID,
            GPU_BUSY,
            NO_GPU,
            CONVERSIONS,
            HOG,
            SIGNOFFS,
        ] {
            all.extend_from_slice(list);
        }
        all.extend([BOX_SCORE, SCOUTING, FOOTER]);
        for day in [
            "2026-01-01",
            "2026-07-04",
            "2026-10-31",
            "2026-12-25",
            "2026-11-14",
        ] {
            all.push(special_day(day.parse().unwrap()).unwrap());
        }
        all
    }

    fn rot13(s: &str) -> String {
        s.chars()
            .map(|c| match c {
                'a'..='m' => (c as u8 + 13) as char,
                'n'..='z' => (c as u8 - 13) as char,
                _ => c,
            })
            .collect()
    }

    #[test]
    fn pg13() {
        // Stored rot13 so the repo itself stays clean.
        let banned = [
            "shpx", "fuvg", "ovgpu", "phag", "qvpx", "pbpx", "chffl", "jubre", "fyhg", "avtt",
            "snt", "ergneq", "cbea", "frkl",
        ]
        .map(rot13);
        for text in all_text() {
            let lower = text.to_lowercase();
            for word in &banned {
                assert!(!lower.contains(word.as_str()), "banned word in: {text}");
            }
            assert!(text.is_ascii(), "non-ASCII template: {text}");
        }
    }

    #[test]
    fn escalation_tiers() {
        let mut rng = StdRng::seed_from_u64(3);
        for (day, title) in [
            (1, "Free Agent"),
            (10, "Comeback Player"),
            (30, "Veteran Presence"),
            (90, "Memory Recovery LLC"),
        ] {
            let (_, body) =
                facts(day, None, 5.0).compose(&mut State::default(), &mut rng, Format::Letter);
            assert!(body.contains(title), "day {day} missing {title}");
        }
    }

    #[test]
    fn no_placeholder_left_unfilled() {
        let gpus = [
            None,
            Some(Gpu {
                name: "Apple M5".into(),
                util_pct: 4,
                detail: "10 GPU cores".into(),
            }),
        ];
        let mut rng = StdRng::seed_from_u64(11);
        for gpu in gpus {
            for load in [5.0, 95.0] {
                for format in [Format::Letter, Format::BoxScore, Format::Scouting] {
                    let mut state = State::default();
                    for day in 1..=80 {
                        let (subject, body) =
                            facts(day, gpu.clone(), load).compose(&mut state, &mut rng, format);
                        assert!(
                            !subject.contains('{') && !body.contains('{'),
                            "unfilled: {subject}\n{body}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn numbers_are_real() {
        let (_, body) = facts(1, None, 5.0).compose(
            &mut State::default(),
            &mut StdRng::seed_from_u64(0),
            Format::BoxScore,
        );
        assert!(body.contains("16.0 GiB") && body.contains("9.0 GiB") && body.contains("56.2%"));
        assert_eq!(thousands(2_359_296), "2,359,296");
    }
}
