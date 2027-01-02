//! The Markdown files of a checkout: what each of them says about itself, and accepting one of them, `docs/specs/decisions.md#all-documents`.
use super::{Exit, decisions, edit, session::here};
use crate::{
    project,
    tui::{Document, Documents},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    ops::Range,
    path::Path,
    process::Command,
};

/// So many are read. A checkout with more has copies of something else in it.
const MOST: usize = 2_000;
/// More of one document is opened in an editor.
const LONG: usize = 400_000;
/// All of them stay in memory as long as the screen is open.
const ALL: usize = 40_000_000;
/// So far down a document says how far it is.
const HEAD: usize = 40;
const STATUS: &str = "status";

/// Where `part` stands in the text that it was cut from.
fn place(text: &str, part: &str) -> Range<usize> {
    let from = part.as_ptr() as usize - text.as_ptr() as usize;
    from..from + part.len()
}

/// The lines between two `---` at its beginning, which other programs read.
fn front(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n"))?;
    Some(&rest[..rest.find("\n---")? + 1])
}

/// What a document says after `Status:`, in the three forms that are common for decisions: in the lines for programs at its beginning, in a line
/// of its own, and below a heading.
fn said(text: &str) -> Option<&str> {
    let named = |line: &str| line.get(..STATUS.len()).is_some_and(|word| word.eq_ignore_ascii_case(STATUS));
    let in_front = front(text).into_iter().flat_map(str::lines).filter(|line| named(line)).find_map(|line| line.split_once(':'));
    if let Some(value) = in_front.map(|(_, value)| value.trim_matches([' ', '"', '\''])).filter(|value| !value.is_empty()) {
        return Some(value);
    }
    let mut lines = text.lines().take(HEAD);
    while let Some(line) = lines.next() {
        let bare = line.trim_start_matches(['*', '-', ' ']);
        let after = bare.strip_prefix("Status").and_then(|rest| rest.trim_start_matches('*').strip_prefix(':'));
        let value = match after {
            Some(rest) => rest,
            None if line.starts_with('#') && line.trim_matches(['#', ' ', ':']).eq_ignore_ascii_case(STATUS) => {
                lines.by_ref().find(|line| !line.trim().is_empty()).filter(|line| !line.starts_with('#')).unwrap_or_default()
            }
            None => continue,
        };
        let value = value.trim_matches(['*', ' ', '.']);
        if !value.is_empty() {
            return Some(value);
        }
    }
    None
}

/// The same for somebody who reads it.
pub(super) fn status(text: &str) -> String {
    said(text).unwrap_or_default().chars().take(60).collect()
}

/// Only how far it is: `Accepted` of `Accepted on 2026-12-30`, and `under discussion` of a whole sentence that begins so.
fn word(said: &str) -> &str {
    const WORDS: usize = 3;
    let mut end = 0;
    for (count, part) in said.split(' ').enumerate() {
        let bare = part.trim_end_matches([',', '.', ';', ':']);
        if count == WORDS
            || bare.is_empty()
            || !bare.chars().all(|c| c.is_alphabetic() || c == '-')
            || count > 0 && matches!(bare, "by" | "on" | "since" | "in")
        {
            break;
        }
        end = place(said, bare).end;
        if bare.len() < part.len() {
            break;
        }
    }
    &said[..end]
}

/// The text with another status. What else stands in its line stays if it is a remark, and goes if it is the day or the name of the old one.
fn with(text: &str, to: &str) -> Option<String> {
    let said = said(text)?;
    let (at, old) = (place(text, said), word(said));
    let is_small = old.chars().next().is_some_and(char::is_lowercase);
    let new = if is_small { to.to_lowercase() } else { to.to_owned() };
    let rest = &said[old.len()..];
    let remark = if rest.starts_with([',', '.', ';', ':']) && rest.contains(char::is_alphabetic) { rest } else { "" };
    Some(format!("{}{new}{remark}{}", &text[..at.start], &text[at.end..]))
}

fn title(path: &str, text: &str) -> String {
    let body = front(text).map_or(text, |front| &text[place(text, front).end..]);
    let heading = body.lines().find_map(|line| line.strip_prefix("# ")).map(|line| line.trim_matches(['#', ' ']).replace(['`', '*'], ""));
    heading.filter(|title| !title.is_empty()).unwrap_or_else(|| path.rsplit('/').next().unwrap_or_default().to_owned())
}

/// The issues that a text names, in its order and each once.
fn names(text: &str, key: &str) -> Vec<u64> {
    let (start, mut seen) = (format!("{key}-"), BTreeSet::new());
    let numbers = text.match_indices(&start).filter(|(at, _)| !text[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '-')).filter_map(|(at, _)| {
        let digits = &text[at + start.len()..];
        digits[..digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len())].parse().ok()
    });
    numbers.filter(|number| seen.insert(*number)).collect()
}

/// `docs/adr/0012-currency.md` is number 12 in its folder, and `2026-12-30-meeting.md` has none.
fn numbered(path: &str) -> Option<(&str, String, u64, &str)> {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    // A translation has the same number, and that is right.
    let name = name.split('.').next()?;
    let from = name.find(|c: char| c.is_ascii_digit())?;
    let digits = name[from..].find(|c: char| !c.is_ascii_digit()).map_or(&name[from..], |end| &name[from..from + end]);
    let rest = &name[from + digits.len()..];
    let is_day = digits.len() == 4 && rest.strip_prefix('-').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    (!is_day).then_some(())?;
    Some((folder, name[..from].to_lowercase(), digits.parse().ok()?, rest))
}

/// Decisions with the number of another one in the same folder, as two people create them at the same time.
fn twins(documents: &[Document]) -> BTreeMap<String, Vec<String>> {
    let decides = |one: &&Document| {
        let folder = one.path.rsplit_once('/').map_or("", |(folder, _)| folder).rsplit('/').next().unwrap_or_default().to_lowercase();
        !one.status.is_empty() || folder.contains("adr") || folder.contains("decision")
    };
    let mut all: BTreeMap<_, Vec<(&str, &str)>> = BTreeMap::new();
    for one in documents.iter().filter(decides) {
        if let Some((folder, kind, number, rest)) = numbered(&one.path) {
            all.entry((folder, kind, number)).or_default().push((rest, &one.path));
        }
    }
    let mut found = BTreeMap::new();
    for several in all.values() {
        for (rest, path) in several {
            let others: Vec<String> = several.iter().filter(|(other, _)| other != rest).map(|(_, path)| (*path).to_owned()).collect();
            if !others.is_empty() {
                found.insert((*path).to_owned(), others);
            }
        }
    }
    found
}

/// None without Git.
fn listed(root: &Path, args: &[&str]) -> Option<Vec<String>> {
    let output = Command::new(project::git()).arg("-C").arg(root).args(args).args(["--", "*.md"]).output().ok().filter(|output| output.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).split('\0').filter(|name| !name.is_empty()).map(str::to_owned).collect())
}

/// Where there is no Git, everything below the folder of the project.
fn below(root: &Path) -> Vec<String> {
    let (mut found, mut folders) = (Vec::new(), vec![root.to_owned()]);
    while let Some(folder) = folders.pop().filter(|_| found.len() <= MOST) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let (path, kind) = (entry.path(), entry.file_type());
            let is_hidden = entry.file_name().as_encoded_bytes().starts_with(b".") || entry.file_name() == "node_modules";
            if is_hidden {
                continue;
            }
            if kind.is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else if path.extension().is_some_and(|ending| ending == "md") {
                found.extend(path.strip_prefix(root).ok().and_then(Path::to_str).map(str::to_owned));
            }
        }
    }
    found
}

/// All that Git knows or would know, outside hidden folders.
pub(super) fn all(root: &Path, key: &str) -> Documents {
    let known = listed(root, &["ls-files", "-z", "-t", "--cached", "--others", "--exclude-standard"]);
    // Before its first commit a checkout has nothing to compare with.
    let changed = known.as_ref().and_then(|_| listed(root, &["diff", "--name-only", "--relative", "-z", "HEAD"])).unwrap_or_default();
    let changed: BTreeSet<String> = changed.into_iter().collect();
    let found: BTreeMap<String, bool> = match known {
        Some(known) => known.iter().filter_map(|line| line.split_once(' ')).map(|(mark, path)| (path.to_owned(), mark == "?")).collect(),
        None => below(root).into_iter().map(|path| (path, false)).collect(),
    };
    let found: Vec<_> = found.into_iter().filter(|(path, _)| !path.split('/').any(|part| part.starts_with('.'))).collect();
    let (mut all, mut left, mut size) = (Vec::new(), 0, 0);
    for (path, is_new) in found {
        if all.len() == MOST || size > ALL {
            left += 1;
            continue;
        }
        // A link such as AGENTS.md for CLAUDE.md is the same document once more.
        if root.join(&path).is_symlink() {
            continue;
        }
        let Some(mut text) = decisions::read(root, &path) else { continue };
        let word = word(said(&text).unwrap_or_default());
        let mut letters = word.chars();
        let status: String = letters.next().iter().flat_map(|first| first.to_uppercase()).chain(letters).collect();
        let is_cut = text.len() > LONG;
        if is_cut {
            text.truncate((0..=LONG).rev().find(|at| text.is_char_boundary(*at)).unwrap_or_default());
        }
        size += text.len();
        all.push(Document {
            title: title(&path, &text),
            successor: decisions::successor(&path, &text),
            issues: names(&text, key),
            body: front(&text).map_or(0, |front| place(&text, front).end + "---".len()),
            small: text.to_lowercase(),
            uncommitted: is_new || changed.contains(&path),
            path,
            status,
            text,
            is_cut,
            twins: Vec::new(),
            place: 0,
        });
    }
    let mut twins = twins(&all);
    all.iter_mut().for_each(|one| one.twins = twins.remove(&one.path).unwrap_or_default());
    Documents { all, left }
}

/// Two decisions with one number, in words for `trk doctor`.
pub(super) fn same_numbers(root: &Path, key: &str) -> Vec<String> {
    let all = all(root, key).all;
    let mut said = BTreeSet::new();
    let mut lines = Vec::new();
    for one in all.iter().filter(|one| !one.twins.is_empty()) {
        let Some((folder, kind, number, _)) = numbered(&one.path) else { continue };
        if !said.insert((folder, kind.clone(), number)) {
            continue;
        }
        let beside = all.iter().filter_map(|one| numbered(&one.path)).filter(|other| (other.0, &other.1) == (folder, &kind));
        let free = beside.map(|(_, _, number, _)| number).max().unwrap_or_default() + 1;
        let last = one.twins.len() - 1;
        let others = one.twins.iter().enumerate().map(|(at, path)| format!("{}{path}", if at == last { " and " } else { ", " })).collect::<String>();
        lines.push(format!("{}{others} have the same number. Give one of them {free}, which is free, and correct what names it", one.path));
    }
    lines
}

/// Changes what a document says about how far it is. `was` is what the person has seen.
pub(super) fn decide(path: &str, was: &str, to: &str) -> Result<String, Exit> {
    let root = here()?.root;
    let text = decisions::read(&root, path).ok_or_else(|| format!("{path} is not in this checkout any more"))?;
    let now = word(said(&text).unwrap_or_default());
    if !now.eq_ignore_ascii_case(was) {
        return Err(format!("{path} says {now} by now and not {was}, so nothing was changed").into());
    }
    let new = with(&text, to).ok_or_else(|| format!("{path} has no line Status"))?;
    fs::write(root.join(path), new).map_err(|why| format!("{path}: {why}"))?;
    Ok(format!("{path} says {to} now. It is a file like others, so commit it"))
}

/// Gives a document to the editor of the person.
pub(super) fn open(path: &str) -> Result<String, Exit> {
    let root = here()?.root;
    let before = decisions::read(&root, path).ok_or_else(|| format!("{path} is not in this checkout any more"))?;
    edit::launch(&project::editor(), &root.join(path))?;
    let is_same = decisions::read(&root, path).is_some_and(|now| now == before);
    Ok(if is_same { format!("{path} not changed") } else { format!("{path} changed. Commit it with your other files") })
}

#[cfg(test)]
mod tests {
    use super::{names, numbered, status, title, with, word};

    /// DC-05
    #[test]
    fn a_status_is_found_and_changed_in_each_common_form_and_the_rest_stays() {
        for (before, now, after) in [
            ("# A\n\nStatus: Proposed  \nFrom: PAY-1/Q1 v1\n", "Proposed", "# A\n\nStatus: Accepted  \nFrom: PAY-1/Q1 v1\n"),
            ("# A\n\n- **Status:** Proposed.\n", "Proposed", "# A\n\n- **Status:** Accepted.\n"),
            ("# A\n\n## Status\n\nProposed (2026-12-30)\n\n## Why\n", "Proposed", "# A\n\n## Status\n\nAccepted\n\n## Why\n"),
            ("---\nstatus: \"proposed\"\ndate: 2026-12-30\n---\n# A\n", "proposed", "---\nstatus: \"accepted\"\ndate: 2026-12-30\n---\n# A\n"),
            ("Status: under discussion, an idea of anna. Maybe.\n", "under discussion", "Status: accepted, an idea of anna. Maybe.\n"),
            ("Status: Proposed by bob\r\nx\r\n", "Proposed", "Status: Accepted\r\nx\r\n"),
        ] {
            assert_eq!((word(&status(before)), with(before, "Accepted").as_deref()), (now, Some(after)), "{before}");
        }
        for none in ["# A\n\nThe Status: of it\n", "## Status\n\n## Why\n", "Status:\n", ""] {
            assert_eq!(with(none, "Accepted"), None, "{none}");
        }
        assert_eq!((word("12 of 40 done"), word("Superseded by [two](two.md)")), ("", "Superseded"));
    }

    /// DC-05, DC-06
    #[test]
    fn a_document_has_a_title_a_number_and_the_issues_that_it_names() {
        assert_eq!((title("docs/a.md", "---\n# x\n---\n# The `one`\n"), title("docs/a.md", "text")), ("The one".into(), "a.md".into()));
        assert_eq!(names("PAY-7/Q1 v2, XPAY-3, PAY-12 and PAY-7, PAY-x", "PAY"), [7, 12]);
        let number = |path| numbered(path).map(|(folder, kind, number, _)| (folder.to_owned(), kind, number));
        assert_eq!(number("docs/adr/0012-currency.de.md"), Some(("docs/adr".into(), String::new(), 12)));
        assert_eq!(number("ADR-7.md"), Some((String::new(), "adr-".into(), 7)));
        assert_eq!((number("docs/2026-12-30-meeting.md"), number("README.md")), (None, None));
    }
}
