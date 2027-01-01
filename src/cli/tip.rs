//! What to advise for an option that does not exist. The parser compares letters only: for `--add-label` it advised `--not-label`, and whoever
//! followed that removed a label. Here the direction has to agree as well as the thing (CL-76).
use super::Arguments;
use clap::{
    CommandFactory,
    error::{ContextKind, ContextValue, ErrorKind},
};

const AWAY: [&str; 8] = ["not", "no", "remove", "rm", "del", "delete", "drop", "without"];
const TOWARD: [&str; 3] = ["add", "with", "append"];

/// The part of the parser's text that follows from the name of an option.
pub enum Tip {
    /// The parser has nothing better, and it does no harm.
    Theirs,
    /// Theirs would lead to something else.
    None,
    Ours(String),
}

pub fn tip(error: &clap::Error) -> Tip {
    let string = |kind| match error.get(kind) {
        Some(ContextValue::String(text)) => Some(text.as_str()),
        _ => None,
    };
    let Some(typed) = string(ContextKind::InvalidArg).filter(|typed| error.kind() == ErrorKind::UnknownArgument && typed.starts_with("--")) else {
        return Tip::Theirs;
    };
    let options = options(&error.to_string());
    let typed = Name::typed(typed, &options);
    if typed.adds.is_some() {
        // `--criterion` adds a point and `--criteria` replaces them all, so an option that names its direction comes first.
        let same =
            |known: &&(Name, String)| near(&known.0.thing, &typed.thing) && (known.0.adds == typed.adds || typed.adds == Some(true) && known.0.adds.is_none());
        let best = options.iter().filter(same).min_by_key(|(name, _)| (name.adds != typed.adds, distance(&name.thing, &typed.thing)));
        if let Some((_, shown)) = best {
            return Tip::Ours(format!("  tip: use '--{shown}'"));
        }
    }
    let Some(theirs) = string(ContextKind::SuggestedArg) else { return Tip::Theirs };
    let theirs = Name::known(theirs);
    let apart = distance(&typed.whole, &theirs.whole);
    let harmless = match (typed.adds, theirs.adds) {
        (Some(_), _) => apart <= 2 && typed.adds == theirs.adds,
        (None, Some(false)) => theirs.is_meant_by(&typed.whole, apart),
        (None, _) => true,
    };
    if harmless { Tip::Theirs } else { Tip::None }
}

/// Every name of an option of this command, also a hidden one, with the name that the help shows.
fn options(text: &str) -> Vec<(Name, String)> {
    let mut command = Arguments::command();
    let usage = text.lines().find_map(|line| line.strip_prefix("Usage: trk ")).unwrap_or_default();
    for word in usage.split(' ') {
        let Some(next) = command.find_subcommand(word) else { break };
        command = next.clone();
    }
    let names = command.get_arguments().filter(|option| !option.is_hide_set()).filter_map(|option| {
        let shown = option.get_long()?.to_owned();
        let all = option.get_all_aliases().unwrap_or_default().into_iter().map(str::to_owned).chain([shown.clone()]);
        Some(all.map(|name| (Name::known(&name), shown.clone())).collect::<Vec<_>>())
    });
    names.flatten().collect()
}

struct Name {
    whole: String,
    /// Unknown if no word of the name says so.
    adds: Option<bool>,
    thing: String,
}

impl Name {
    fn known(name: &str) -> Self {
        let whole = name.trim_start_matches('-').to_lowercase().replace('_', "-");
        let split = whole.split_once('-').and_then(|(verb, thing)| {
            // A long verb is still recognized with a mistake in it.
            let is = |known: &str| verb == known || known.len() > 3 && distance(verb, known) == 1;
            let adds = if AWAY.iter().any(|known| is(known)) { false } else { TOWARD.iter().any(|known| is(known)).then_some(true)? };
            Some((adds, thing.to_owned()))
        });
        let split = split.or_else(|| Some((false, whole.strip_prefix("un")?.to_owned())));
        let (adds, thing) = split.map_or_else(|| (None, whole.clone()), |(adds, thing)| (Some(adds), thing));
        Self { whole, adds, thing }
    }

    /// `--unblocks` means the opposite of an option, `--undr` is a mistake in one.
    fn typed(name: &str, options: &[(Self, String)]) -> Self {
        let name = Self::known(name);
        let invented = name.whole.starts_with("un") && !options.iter().any(|(known, _)| near(&known.thing, &name.thing));
        if invented { Self { adds: None, thing: name.whole.clone(), whole: name.whole } } else { name }
    }

    /// Whether a name without a direction is a mistake in this one, which takes something away.
    fn is_meant_by(&self, typed: &str, apart: usize) -> bool {
        let letters = |text: &str| text.replace('-', "");
        let (typed, whole, thing) = (letters(typed), letters(&self.whole), letters(&self.thing));
        match typed.strip_suffix(&thing) {
            Some(verb) => !verb.is_empty() && distance(verb, whole.strip_suffix(&thing).unwrap_or_default()) <= 1,
            None => apart <= distance(&typed, &thing),
        }
    }
}

/// Also one and several: criterion and criteria, label and labels.
fn near(a: &str, b: &str) -> bool {
    distance(a, b) <= a.len().max(b.len()) / 4
}

/// How many letters have to be added, removed or replaced.
fn distance(a: &str, b: &str) -> usize {
    let mut row: Vec<usize> = (0..=b.chars().count()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut before = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.chars().enumerate() {
            let replaced = before + usize::from(x != y);
            before = row[j + 1];
            row[j + 1] = replaced.min(before + 1).min(row[j] + 1);
        }
    }
    row[row.len() - 1]
}
