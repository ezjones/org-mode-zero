//! Candidate order: history (recency, then frequency), score, or as given.

use crate::orderless::Match;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const RECENT_CAP: usize = 100;
pub const RECENT_FIRST: usize = 5;
pub const FREQ_CAP: usize = 500;
pub const PROMPTS_CAP: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct History {
    /// Most recent first.
    pub recent: Vec<String>,
    pub freq: BTreeMap<String, u32>,
}

impl History {
    pub fn record(&mut self, s: &str) {
        self.freq.retain(|_, v| {
            *v = *v * 9 / 10;
            *v > 0
        });
        *self.freq.entry(s.to_string()).or_insert(0) += 100;
        self.recent.retain(|r| r != s);
        self.recent.insert(0, s.to_string());
        self.cap();
    }

    fn cap(&mut self) {
        self.recent.truncate(RECENT_CAP);
        if self.freq.len() > FREQ_CAP {
            let mut by: Vec<(&String, &u32)> = self.freq.iter().collect();
            // Smallest value first; among equals the later key first.
            by.sort_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)));
            let drop: Vec<String> = by
                .iter()
                .take(self.freq.len() - FREQ_CAP)
                .map(|(k, _)| (*k).clone())
                .collect();
            for k in drop {
                self.freq.remove(&k);
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    #[serde(default)]
    prompts: BTreeMap<String, History>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Histories {
    pub prompts: BTreeMap<String, History>,
}

impl Histories {
    pub fn get(&self, key: &str) -> Option<&History> {
        self.prompts.get(key)
    }

    pub fn record(&mut self, key: &str, s: &str) {
        self.prompts.entry(key.to_string()).or_default().record(s);
    }

    pub fn to_json(&self) -> String {
        let file = File {
            version: 1,
            prompts: self.prompts.clone(),
        };
        serde_json::to_string(&file).unwrap_or_default()
    }

    /// Bad JSON or another version reads as empty; the caps are applied.
    pub fn from_json(s: &str) -> Histories {
        let Ok(mut file) = serde_json::from_str::<File>(s) else {
            return Histories::default();
        };
        if file.version != 1 {
            return Histories::default();
        }
        for h in file.prompts.values_mut() {
            h.cap();
        }
        if file.prompts.len() > PROMPTS_CAP {
            let mut keys: Vec<(usize, String)> = file
                .prompts
                .iter()
                .map(|(k, h)| (h.recent.len(), k.clone()))
                .collect();
            // Most recent entries first, then key order.
            keys.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (_, k) in keys.into_iter().skip(PROMPTS_CAP) {
                file.prompts.remove(&k);
            }
        }
        Histories {
            prompts: file.prompts,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    History,
    Score,
    Keep,
}

pub fn sort(matches: &mut Vec<Match>, texts: &[&str], h: Option<&History>, mode: SortMode) {
    let text = |m: &Match| texts[m.index as usize];
    let len = |m: &Match| text(m).chars().count();
    match mode {
        SortMode::Keep => matches.sort_by_key(|m| m.index),
        SortMode::Score => matches.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then(len(a).cmp(&len(b)))
                .then(a.index.cmp(&b.index))
        }),
        SortMode::History => {
            let recent = h
                .map(|h| &h.recent[..h.recent.len().min(RECENT_FIRST)])
                .unwrap_or(&[]);
            matches.sort_by_cached_key(|m| {
                let t = text(m);
                let pos = recent.iter().position(|r| r == t);
                let freq = h.and_then(|h| h.freq.get(t)).copied();
                (
                    pos.unwrap_or(usize::MAX),
                    std::cmp::Reverse(freq.map(|f| f as i64).unwrap_or(-1)),
                    len(m),
                    t.to_string(),
                )
            });
        }
    }
}
