//! What to advise for an option that does not exist. The parser compares letters only: for `--add-label` it advised `--not-label`, and whoever
//! followed that removed a label. Its guesses for options are never passed on. Here a name has to be misspelled or shortened, or mean the same
//! thing in the same direction (CL-76).
use super::Arguments;
use clap::{
    CommandFactory,
    error::{ContextKind, ContextValue, ErrorKind},
};

const AWAY: [&str; 11] = ["not", "no", "remove", "rm", "del", "delete", "drop", "without", "unset", "clear", "detach"];
const TOWARD: [&str; 3] = ["add", "with", "append"];

/// The part of the parser's text that follows from the name of an option.
pub enum Tip {
    /// It is not about the name of an option, or the parser has no advice.
    Theirs,
    /// Theirs is only a guess.
    None,
    Ours(String),
}

pub fn tip(error: &clap::Error) -> Tip {
    let typed = match error.get(ContextKind::InvalidArg) {
        Some(ContextValue::String(typed)) if error.kind() == ErrorKind::UnknownArgument && typed.starts_with("--") => typed,
        _ => return Tip::Theirs,
    };
    let text = error.to_string();
    let usage = text.lines().find_map(|line| line.strip_prefix("Usage: trk ")).unwrap_or_default();
    let mut command = Arguments::command();
    for word in usage.split(' ') {
        let Some(next) = command.find_subcommand(word) else { break };
        command = next.clone();
    }
    let options = options(&command);
    match advice(typed, &options) {
        Some(shown) => Tip::Ours(format!("  tip: use '--{shown}'")),
        None if error.get(ContextKind::SuggestedArg).is_some() => Tip::None,
        None => Tip::Theirs,
    }
}

fn advice<'a>(typed: &str, options: &'a [(Name, String)]) -> Option<&'a str> {
    let typed = Name::of(typed, |verb| options.iter().any(|(name, _)| name.whole.split('-').next() == Some(verb)));
    let (whole, thing) = (typed.whole.as_str(), typed.thing.as_str());
    let misspelled = options.iter().filter_map(|(name, shown)| {
        let (apart, length) = (distance(whole, &name.whole), whole.len().max(name.whole.len()));
        // `--nomilestone` is no mistake in `--milestone`, nor `--set-blocks` one in `--not-blocks`.
        let refuses = whole.strip_suffix(name.whole.as_str()).is_some_and(|verb| ["un", "de", "de-"].contains(&verb) || AWAY.contains(&verb));
        let most = if typed.adds == name.adds { (length / 5).max(1) } else { 1 };
        let is_open = typed.adds == name.adds || typed.adds.is_none() || name.adds.is_none();
        (length > 3 && apart <= most && is_open && !refuses).then_some((apart, shown))
    });
    // `--criterion` adds a point and `--criteria` replaces them all, so an option that names its direction comes first.
    let same = options.iter().filter_map(|(name, shown)| {
        let adds = typed.adds? && name.adds.is_none() && name.thing != "file";
        (near(thing, &name.thing) && (name.adds == typed.adds || adds)).then_some(((name.adds != typed.adds, distance(thing, &name.thing)), shown))
    });
    // What `--file` reads is a text. A file is attached.
    let attached = options.iter().filter(|(name, _)| typed.adds == Some(true) && ["file", "attachment"].contains(&thing) && name.whole == "attach");
    // Only if it fits one: `--remove` could mean several. An exact beginning says more than a similar name, as `--not-blocked` and `--not-blocks`.
    let begun = || options.iter().filter(|(name, _)| whole.len() > 2 && name.whole.starts_with(whole));
    let shortest = begun().min_by_key(|(name, _)| name.whole.len());
    let shortened = shortest.filter(|(short, _)| begun().all(|(name, _)| name.whole.starts_with(&short.whole))).map(|(_, shown)| shown);
    let extended = options.iter().filter(|(name, _)| {
        let more = whole.strip_prefix(name.whole.as_str()).and_then(|rest| rest.strip_prefix('-'));
        // `trk next --not` takes issues, so `--not-take-over` does not mean it. `trk draft --discard` takes nothing, so it is complete as it is.
        let is_start = name.takes_value && !AWAY.contains(&name.whole.as_str());
        is_start && more.is_some_and(|rest| !rest.split('-').any(|word| AWAY.contains(&word)))
    });
    // `--ureact` is as near to `--react` as to `--unreact`, and a guess could be the opposite.
    let misspelled: Vec<_> = misspelled.collect();
    let least = misspelled.iter().map(|(apart, _)| *apart).min();
    let mut equal = misspelled.iter().filter(|(apart, _)| Some(*apart) == least).map(|(_, shown)| *shown);
    let nearest = equal.next().filter(|first| equal.all(|other| other == *first));
    shortened
        .or(nearest)
        .or_else(|| same.min_by_key(|(rank, _)| *rank).map(|(_, shown)| shown))
        .or_else(|| attached.map(|(_, shown)| shown).next())
        .or_else(|| extended.max_by_key(|(name, _)| name.whole.len()).map(|(_, shown)| shown))
        .map(String::as_str)
}

/// Every name of an option of this command, also a hidden one, with the name that the help shows.
fn options(command: &clap::Command) -> Vec<(Name, String)> {
    let names = command.get_arguments().filter(|option| !option.is_hide_set()).filter_map(|option| {
        let shown = option.get_long()?.to_owned();
        let all = option.get_all_aliases().unwrap_or_default().into_iter().map(str::to_owned).chain([shown.clone()]);
        let takes_value = option.get_action().takes_values();
        Some(all.map(|name| (Name { takes_value, ..Name::of(&name, |_| true) }, shown.clone())).collect::<Vec<_>>())
    });
    // The parser adds it later.
    names.flatten().chain([(Name::of("help", |_| true), "help".into())]).collect()
}

struct Name {
    whole: String,
    /// Unknown if no word of the name says so.
    adds: Option<bool>,
    thing: String,
    takes_value: bool,
}

impl Name {
    /// A long verb is recognized with a mistake in it, except if it is a word of its own, as in `--remote-url`.
    fn of(name: &str, is_word: impl Fn(&str) -> bool) -> Self {
        let whole = name.trim_start_matches('-').to_lowercase().replace('_', "-");
        let split = whole.split_once('-').and_then(|(verb, thing)| {
            let is = |known: &&str| verb == *known || known.len() > 3 && distance(verb, known) == 1 && !is_word(verb);
            let adds = if AWAY.iter().any(is) { Some(false) } else { TOWARD.iter().any(is).then_some(true) };
            Some((adds?, thing.to_owned()))
        });
        let split = split.or_else(|| Some((false, whole.strip_prefix("un")?.to_owned())));
        let (adds, thing) = split.map_or_else(|| (None, whole.clone()), |(adds, thing)| (Some(adds), thing));
        Self { whole, adds, thing, takes_value: false }
    }
}

/// Also one and several: criterion and criteria, label and labels.
fn near(a: &str, b: &str) -> bool {
    distance(a, b) <= a.len().max(b.len()) / 4
}

/// How many letters have to be added, removed, replaced or swapped with their neighbor.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<_>, Vec<_>) = (a.chars().collect(), b.chars().collect());
    let mut table = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            table[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let changed = table[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
                let best = changed.min(table[i - 1][j] + 1).min(table[i][j - 1] + 1);
                let is_swapped = i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1];
                if is_swapped { best.min(table[i - 2][j - 2] + 1) } else { best }
            };
        }
    }
    table[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two reviews and a trial found opposite tips one by one (2027-01-01), so this asks for all options of all commands.
    #[test]
    fn cl_76_no_name_that_takes_away_leads_to_an_option_that_does_not() {
        let mut asked = 0;
        for command in Arguments::command().get_subcommands() {
            let options = options(command);
            for (name, _) in options.iter().filter(|(name, _)| name.adds != Some(false)) {
                for verb in ["un", "no", "not", "rm", "del", "clear", "remove", "no-", "not-", "rm-", "clear-", "detach-", "without-", "remov-"] {
                    let typed = format!("--{verb}{}", name.whole);
                    if options.iter().any(|(known, _)| typed[2..] == known.whole) {
                        continue;
                    }
                    asked += 1;
                    let takes_away = |shown: &str| Name::of(shown, |_| true).adds == Some(false) || shown.starts_with("remove");
                    assert!(advice(&typed, &options).is_none_or(takes_away), "{} {typed}: {:?}", command.get_name(), advice(&typed, &options));
                }
                let set = format!("--set-{}", name.whole);
                assert!(advice(&set, &options).is_none_or(|shown| !shown.starts_with("not-")), "{} {set}", command.get_name());
            }
        }
        assert!(asked > 1000, "{asked}");
    }

    #[test]
    fn cl_76_a_slip_of_one_letter_leads_to_the_option_itself_and_never_to_its_opposite() {
        let mut lost = Vec::new();
        for command in Arguments::command().get_subcommands() {
            let options = options(command);
            for (name, shown) in options.iter().filter(|(name, _)| name.whole.len() > 3) {
                let (whole, last) = (&name.whole, name.whole.len());
                let dropped = (0..last).map(|i| format!("{}{}", &whole[..i], &whole[i + 1..]));
                let swapped = (1..last).map(|i| format!("{}{}{}{}", &whole[..i - 1], &whole[i..=i], &whole[i - 1..i], &whole[i + 1..]));
                for typed in dropped.chain(swapped).filter(|typed| options.iter().all(|(known, _)| known.whole != *typed)) {
                    match advice(&typed, &options) {
                        Some(found) if found == shown => {}
                        Some(found) => {
                            let takes_away = |name: &str| Name::of(name, |_| true).adds == Some(false);
                            assert_eq!(takes_away(found), takes_away(shown), "{} --{typed}: {found}, not {shown}", command.get_name());
                        }
                        None => lost.push(format!("{} --{typed}", command.get_name())),
                    }
                }
            }
        }
        // Where two options are equally near.
        assert!(lost.len() < 40, "{} {lost:?}", lost.len());
    }
}
