//! `Tab` in the filter, as in a shell: it finishes the option or value before the cursor, or shows what is possible.
use std::collections::BTreeMap;

/// The options that choose issues, with the values that are known for each. None takes no value, and an empty list has values that nobody can list.
pub type Known = BTreeMap<String, Option<Vec<String>>>;

/// What people sort by most, as `--sort` takes it, and how a screen says it.
pub const SORTS: [(&str, &str); 6] = [
    ("created:desc", "newest first"),
    ("updated:desc", "last changed first"),
    ("due", "due first"),
    ("priority", "most urgent first"),
    ("title", "by title"),
    ("closed:desc", "last closed first"),
];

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

/// The words of a line as a shell reads them, each with its place.
fn words(line: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let (mut found, mut quote, mut is_open) = (Vec::<(std::ops::Range<usize>, String)>::new(), None, false);
    for (at, c) in line.char_indices() {
        if quote.is_none() && c.is_whitespace() {
            is_open = false;
            continue;
        }
        if !is_open {
            found.push((at..at, String::new()));
            is_open = true;
        }
        let (place, word) = found.last_mut().expect("added above");
        place.end = at + c.len_utf8();
        match quote {
            Some(end) if c == end => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            _ => word.push(c),
        }
    }
    found
}

/// The places of these options with their values.
fn given(line: &str, options: &[&str]) -> (Vec<std::ops::Range<usize>>, Vec<String>) {
    let words = words(line);
    let (mut places, mut values, mut at) = (Vec::new(), Vec::new(), 0);
    while let Some((place, word)) = words.get(at) {
        at += 1;
        let value = if options.contains(&word.as_str()) {
            at += 1;
            words.get(at - 1).map(|(end, value)| (end.end, value.as_str()))
        } else {
            word.split_once('=').filter(|(name, _)| options.contains(name)).map(|(_, value)| (place.end, value))
        };
        if let Some((end, value)) = value {
            places.push(place.start..end);
            values.extend(value.split(',').map(str::trim).filter(|one| !one.is_empty()).map(str::to_owned));
        }
    }
    (places, values)
}

/// What a search says with these options.
pub fn values(line: &str, options: &[&str]) -> Vec<String> {
    given(line, options).1
}

/// The search with these values for the first of the options instead of what it said with them. The rest stays as it was written.
pub fn with(line: &str, options: &[&str], values: &[String]) -> String {
    let (mut kept, mut from) = (Vec::new(), 0);
    for place in given(line, options).0 {
        kept.push(line[from..place.start].trim().to_owned());
        from = place.end;
    }
    kept.push(line[from..].trim().to_owned());
    if !values.is_empty() {
        kept.push(format!("{} {}", options[0], quoted(&values.join(","))));
    }
    kept.retain(|part| !part.is_empty());
    kept.join(" ")
}

/// Words of a shell as one line, from which [`words`] gets the same ones.
pub fn joined(words: &[String]) -> String {
    words.iter().map(|word| quoted(word)).collect::<Vec<_>>().join(" ")
}

fn quoted(word: &str) -> String {
    if !word.contains([' ', '\t', '"', '\'']) {
        return word.to_owned();
    }
    let mark = if word.contains('\'') { '"' } else { '\'' };
    format!("{mark}{word}{mark}")
}
