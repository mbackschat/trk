//! `Tab` in the filter, as in a shell: it finishes the option or value before the cursor, or shows what is possible.
use std::collections::BTreeMap;

/// The options that choose issues, with the values that are known for each. None takes no value, and an empty list has values that nobody can list.
pub type Known = BTreeMap<String, Option<Vec<String>>>;

/// The text before the cursor as it is now, and what could follow if that is more than one.
pub fn complete(before: &str, known: &Known) -> (String, Vec<String>) {
    let (mut start, mut quote, mut last, mut words) = (0, None, ' ', Vec::new());
    for (at, c) in before.char_indices() {
        match quote {
            Some(end) if c == end => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c.is_whitespace() => {
                if !last.is_whitespace() {
                    words.push(&before[start..at]);
                }
                start = at + c.len_utf8();
            }
            _ => {}
        }
        last = c;
    }
    let mut word = &before[start..];
    let mut option = words.last().copied().unwrap_or_default();
    if let Some((name, value)) = word.split_once('=').filter(|(name, _)| known.contains_key(*name)) {
        (option, word, start) = (name, value, start + name.len() + 1);
    }
    let options: Vec<String>;
    let found: &[String] = match known.get(option) {
        Some(Some(values)) if !word.starts_with("--") => {
            // Several values stand side by side, and only the last one is unfinished.
            if let Some(at) = word.rfind(',') {
                (word, start) = (&word[at + 1..], start + at + 1);
            }
            values
        }
        _ if word.is_empty() || word.starts_with('-') => {
            options = known.keys().cloned().collect();
            &options
        }
        _ => &[],
    };
    let typed = word.trim_start_matches(['"', '\'']).to_lowercase();
    let fits: Vec<&String> = found.iter().filter(|one| one.to_lowercase().starts_with(&typed)).collect();
    let kept = &before[..start];
    match fits.as_slice() {
        [] => (before.to_owned(), Vec::new()),
        [one] => (format!("{kept}{} ", quoted(one)), Vec::new()),
        [first, rest @ ..] => {
            let same = |(at, c): &(usize, char)| rest.iter().all(|other| other.chars().nth(*at).is_some_and(|o| o.to_lowercase().eq(c.to_lowercase())));
            let common: String = first.chars().enumerate().take_while(same).map(|(_, c)| c).collect();
            let longer = common.chars().count() > typed.chars().count() && !common.contains(char::is_whitespace);
            let text = if longer { format!("{kept}{common}") } else { before.to_owned() };
            (text, fits.into_iter().cloned().collect())
        }
    }
}

fn quoted(word: &str) -> String {
    if !word.contains([' ', '\t', '"', '\'']) {
        return word.to_owned();
    }
    let mark = if word.contains('\'') { '"' } else { '\'' };
    format!("{mark}{word}{mark}")
}
