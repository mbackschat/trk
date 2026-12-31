//! Which issues a text names. Nothing is stored, so a mention ends with the words, and naming an issue changes nothing there (CL-48).
use super::Issue;
use std::collections::BTreeSet;

/// The numbers that description, criteria and comments name, such as `PAY-17`. Code and addresses name nobody.
pub fn mentions(issue: &Issue, key: &str) -> BTreeSet<u64> {
    let texts = std::iter::once(&issue.description).chain(issue.criteria.iter().map(|c| &c.text));
    let said = issue.said();
    let texts = texts.map(String::as_str).chain(said.iter().map(|c| c.text));
    let mut found: BTreeSet<u64> = texts.flat_map(|text| named(text, key)).collect();
    found.remove(&issue.number);
    found
}

fn named(text: &str, key: &str) -> BTreeSet<u64> {
    let mut found = BTreeSet::new();
    let mut fence = None;
    for line in text.lines() {
        let mark = ["```", "~~~"].into_iter().find(|mark| line.trim_start().starts_with(mark));
        match (fence, mark) {
            (None, Some(mark)) => fence = Some(mark),
            (Some(open), Some(mark)) if open == mark => fence = None,
            (None, None) => found.extend(prose(line).into_iter().filter_map(|word| number(word, key))),
            _ => {}
        }
    }
    found
}

/// The words of a line without what stands between backticks and without addresses and paths.
fn prose(line: &str) -> Vec<&str> {
    let parts: Vec<_> = line.split('`').collect();
    // The last one of an odd number of backticks opens nothing.
    let open = parts.len().is_multiple_of(2).then(|| parts.len() - 1);
    let outside = parts.iter().enumerate().filter(|(index, _)| index % 2 == 0 || Some(*index) == open).map(|(_, part)| *part);
    let words = outside.flat_map(|part| part.split(|c: char| c.is_whitespace() || "()[]<>\"".contains(c)));
    let plain = words.filter(|word| !word.contains("://"));
    plain.flat_map(|word| word.split(|c: char| !(c.is_alphanumeric() || "-_/.#@".contains(c)))).map(|word| word.trim_matches('.')).collect()
}

fn number(word: &str, key: &str) -> Option<u64> {
    let (before, digits) = word.rsplit_once('-')?;
    let plain = !digits.starts_with('0') && digits.chars().all(|c| c.is_ascii_digit());
    (plain && before.eq_ignore_ascii_case(key)).then(|| digits.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    #[test]
    fn cl_48_only_plain_words_name_an_issue() {
        let text = "See PAY-4, pay-5's reply and (PAY-6). PAY-4 again.\n`PAY-7` and https://example.invalid/PAY-8 and docs/PAY-9.md\n\
                    ```\nPAY-10\n```\n[PAY-11](https://example.invalid/x) REPAY-12 PAY-013 WEB-14 PAY-15x `PAY-16";
        assert_eq!(super::named(text, "PAY").into_iter().collect::<Vec<_>>(), [4, 5, 6, 11, 16]);
        assert!(super::named("~~~\nPAY-1\n```\nPAY-2", "PAY").is_empty(), "an open block goes on to the end");
    }
}
