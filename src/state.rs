use anyhow::{Context, Result};
use chrono::NaiveDate;
use rand::Rng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub letters_sent: u32,
    pub last_sent: Option<NaiveDate>,
    /// Remaining shuffled indices per template list.
    pub bags: HashMap<String, Vec<usize>>,
    /// Last index dealt per list, so a new round never opens with a repeat.
    pub last: HashMap<String, usize>,
}

impl State {
    pub fn load(path: &Path) -> Result<State> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).with_context(|| {
                format!("{} is corrupt; move it aside to start over", path.display())
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    /// Write to a temp file, then rename, so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
    }

    /// Deals every index of a `count`-long list once, in random order, before any repeats.
    pub fn pick(&mut self, list: &str, count: usize, rng: &mut impl Rng) -> usize {
        let last = self.last.get(list).copied();
        let bag = self.bags.entry(list.to_string()).or_default();
        // A shortened template list can leave stale indices behind.
        bag.retain(|&i| i < count);
        if bag.is_empty() {
            *bag = (0..count).collect();
            bag.shuffle(rng);
            // Pop takes from the end; keep last round's final pick away from it.
            if count > 1 && bag.last().copied() == last {
                bag.swap(0, count - 1);
            }
        }
        let next = bag.pop().unwrap_or(0);
        self.last.insert(list.to_string(), next);
        next
    }
}

pub fn state_dir() -> Result<PathBuf> {
    if let Ok(dir) = std::env::var("MEMORY_LANE_STATE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    // Linux: ~/.local/state. macOS and Windows have no state dir, so
    // ~/Library/Application Support or %LOCALAPPDATA%.
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .map(|d| d.join("memory-lane"))
        .context("cannot find a home directory for state files")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn every_option_once_per_round_and_no_back_to_back() {
        let mut state = State::default();
        let mut rng = StdRng::seed_from_u64(7);
        let picks: Vec<usize> = (0..500).map(|_| state.pick("body", 5, &mut rng)).collect();
        for round in picks.chunks(5) {
            let mut sorted = round.to_vec();
            sorted.sort();
            assert_eq!(sorted, vec![0, 1, 2, 3, 4]);
        }
        assert!(picks.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn shrunk_list_drops_stale_indices() {
        let mut state = State::default();
        state.bags.insert("x".into(), vec![9, 8]);
        let mut rng = StdRng::seed_from_u64(1);
        assert!(state.pick("x", 3, &mut rng) < 3);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        assert_eq!(State::load(&path).unwrap().letters_sent, 0);
        let state = State {
            letters_sent: 4,
            ..State::default()
        };
        state.save(&path).unwrap();
        assert_eq!(State::load(&path).unwrap().letters_sent, 4);
    }
}
