//! Which issues may be about the same (CL-51). Only words that are rare in this tracker count, so the reason can be shown and no service is asked.
use super::Issue;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub struct Alike {
    pub number: u64,
    /// Shared words, the rarest first, as the asker has written them.
    pub words: Vec<String>,
    /// How much of both titles is the same, from 0 to 1.
    pub titles: f64,
    /// How much of what was asked about occurs there at all.
    covered: f64,
}

impl Alike {
    /// Enough to say so without having been asked. In 185 issues of this project no two titles share more than 0.38, and none are duplicates
    /// (2026-12-30).
    pub fn is_striking(&self) -> bool {
        self.titles >= 0.5 && self.words.len() > 1
    }
}

/// The most similar first. `about` is a title or a few words.
pub fn alike(issues: &[Issue], about: &str, except: Option<u64>) -> Vec<Alike> {
    let texts: Vec<_> = issues.iter().map(|i| (i, words(&i.title), words(&format!("{} {}", i.title, i.description)))).collect();
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for word in texts.iter().flat_map(|(_, _, all)| all.keys()) {
        *uses.entry(word).or_default() += 1;
    }
    let weight = |word: &str| ((issues.len() + 1) as f64 / uses.get(word).copied().unwrap_or(1) as f64).ln();
    let sum = |words: &BTreeSet<&str>| words.iter().map(|word| weight(word)).sum::<f64>();
    let asked = words(about);
    let wanted: BTreeSet<&str> = asked.keys().map(String::as_str).collect();
    // What every fourth issue says is no reason. A small tracker has too few issues to know.
    let tells = |word: &&str| issues.len() < 12 || uses.get(word).is_none_or(|n| n * 4 < issues.len());
    let mut found = Vec::new();
    for (issue, title, all) in texts.iter().filter(|(issue, ..)| Some(issue.number) != except) {
        let title: BTreeSet<&str> = title.keys().map(String::as_str).collect();
        let mut shared: Vec<&str> = wanted.iter().copied().filter(|word| all.contains_key(*word)).collect();
        shared.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
        let part = |some: f64, whole: f64| if whole > 0.0 { some / whole } else { 0.0 };
        let titles = part(sum(&(&wanted & &title)), sum(&(&wanted | &title)));
        let covered = part(sum(&shared.iter().copied().collect()), sum(&wanted));
        if titles >= 0.25 || covered >= 0.5 {
            found.push(Alike { number: issue.number, words: shared.into_iter().filter(tells).map(|word| asked[word].clone()).collect(), titles, covered });
        }
    }
    found.sort_by(|a, b| (b.titles + b.covered).total_cmp(&(a.titles + a.covered)));
    found
}

/// By their beginnings, so that "exports" and "exporting" are the same word. Two letters say nothing.
fn words(text: &str) -> BTreeMap<String, String> {
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() > 2);
    let same = |word: &str| -> String { word.strip_suffix('s').filter(|word| word.chars().count() > 2).unwrap_or(word).chars().take(6).collect() };
    words.map(str::to_lowercase).map(|word| (same(&word), word)).collect()
}
