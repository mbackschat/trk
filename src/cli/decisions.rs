//! From an answer to a document in the repository and back, `docs/specs/decisions.md`.
use super::{Exit, drafts, files, intent, markdown, questions::Queue, session::Session, show};
use crate::{
    rules::{self, Edit, Issue, Link, Tracker},
    tracker::Attempt,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

/// How far a chain of successors is followed.
const FAR: usize = 20;

/// How many issues one review shows, and how much of each text.
const MOST: usize = 30;
const LONG: usize = 160;

/// How a document names the answer it comes from. Whoever moves the document takes this along.
fn citation(tracker: &Tracker, issue: u64, question: usize, version: usize) -> String {
    format!("{}/Q{question} v{version}", tracker.name(issue))
}

fn cites(text: &str, citation: &str) -> bool {
    // Q1 v1 is also the beginning of Q1 v12.
    text.match_indices(citation).any(|(at, _)| !text[at + citation.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// From the root of the checkout, without `..`.
fn inside(root: &Path, given: &str) -> Result<String, Exit> {
    let wrong = |why: &str| Exit::usage(format!("{given}: {why}"));
    let root = root.canonicalize().map_err(|why| wrong(&why.to_string()))?;
    let here = std::env::current_dir().map_err(|why| wrong(&why.to_string()))?;
    let mut path = here.canonicalize().map_err(|why| wrong(&why.to_string()))?;
    for part in Path::new(given).components() {
        match part {
            Component::ParentDir => drop(path.pop()),
            Component::CurDir => {}
            other => path.push(other),
        }
    }
    // A link in between could lead out of the checkout.
    let mut existing = path.as_path();
    while !existing.exists() {
        existing = existing.parent().unwrap_or(Path::new("/"));
    }
    let real = existing.canonicalize().map_err(|why| wrong(&why.to_string()))?.join(path.strip_prefix(existing).unwrap_or(Path::new("")));
    let below = real.strip_prefix(&root).map_err(|_| wrong("a decision belongs into this checkout"))?;
    let hidden = below.components().any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."));
    if hidden || below.extension().is_none_or(|ending| ending != "md") {
        return Err(wrong("name a Markdown file outside hidden folders, such as docs/decisions/currency.md"));
    }
    below.to_str().map(str::to_owned).ok_or_else(|| wrong("its name has to be readable text"))
}

/// Connects an answer with a document, which is written if it does not exist. That changes no rule: the document says that it is proposed.
pub fn propose(id: &str, question: usize, version: Option<usize>, file: &str) -> Result<String, Exit> {
    proposing(id, question, version, file).map(|(out, attempt)| super::reply(&out, attempt))
}

/// The reply, and the attempt that is over once somebody has read it.
pub(super) fn proposing(id: &str, question: usize, version: Option<usize>, file: &str) -> Result<(String, Attempt), Exit> {
    let mut s = Session::open()?;
    let number = s.number(id)?;
    let path = inside(&s.project.root, file)?;
    let age = s.refresh_for(&[number], true)?;
    super::issues::current(&age)?;
    let (issue, tracker) = (s.issue(number)?, s.tracker()?);
    let name = tracker.name(number);
    let asked = issue.questions().get(question - 1).ok_or_else(|| format!("{name} has no Q{question}. See trk questions {name} --all"))?;
    let latest = asked.answers.len();
    let version = version.unwrap_or(latest);
    let Some(answer) = version.checked_sub(1).and_then(|at| asked.answers.get(at)) else {
        let why = if latest == 0 { "has no answer yet".into() } else { format!("has no v{version}, only v1 to v{latest}") };
        return Err(format!("{name}/Q{question} {why}").into());
    };
    let citation = citation(&tracker, number, question, version);
    let from = format!("From: {citation}, answered by {} on {}", markdown::inline(&answer.by), &answer.at.to_string()[..10]);
    let place = s.project.root.join(&path);
    let failed = |why: std::io::Error| Exit::from(format!("{path}: {why}"));
    let title: String = asked.text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default().trim().chars().take(100).collect();
    let text = format!(
        "# {}\n\nStatus: Proposed  \n{from}\n\n## Question\n\n{}\n## Decision\n\n{}",
        markdown::inline(&title),
        markdown::quote(&asked.text),
        markdown::block(&answer.text, 3)
    );
    if let Some(folder) = place.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    let mut out = if files::create(&place, text.as_bytes()).map_err(failed)? {
        format!("{path} proposes {citation}. Nothing is decided until the project accepts it\n")
    } else {
        let known = fs::read_to_string(&place).map_err(failed)?;
        let missing = if cites(&known, &citation) { String::new() } else { format!(". It does not name it yet, so add this line:\n{from}") };
        format!("{path} belongs to {citation}{missing}\n")
    };
    if version < latest {
        out += &format!("v{latest} is newer\n");
    }
    let mut link = Link::new(Link::DECISION, path.clone());
    link.other.insert(format!("Q{question}"), json!(version));
    let linked = issue.links.iter().any(|known| known.matches(&link.kind, &link.url) && known.other.get(&format!("Q{question}")) == Some(&json!(version)));
    let edit = Edit { links: vec![link], ..Edit::default() };
    let key = intent::set(&[number], &edit, &s.context.by());
    let attempt = if linked {
        // An earlier attempt whose reply was lost ends here too. Otherwise it would answer for the link after somebody has taken it off.
        s.attempt(&key)?
    } else {
        // The document stays if this fails, and the same command goes on from there.
        s.once(number, &key, |copy, context| rules::edit(copy, context, number, &edit), |_| format!("{name} {path}"))?.1
    };
    // Once the reply is out, the same words are a new wish: the link may have been taken off since.
    Ok((out, attempt))
}

/// What a document says about itself.
struct Found {
    /// Where it is now. `None` if it has gone.
    path: Option<String>,
    status: String,
    text: String,
    successor: Option<String>,
}

/// `Superseded by: [Two currencies](two-currencies.md)`, also with the path alone or in bold.
fn successor(path: &str, text: &str) -> Option<String> {
    let line = text.lines().find(|line| line.trim_start_matches(['*', '-', '>', ' ', '#']).to_lowercase().starts_with("superseded by"))?;
    let after = line.to_lowercase().find("superseded by").and_then(|at| line.get(at + "superseded by".len()..))?;
    let target = match after.split_once("](") {
        Some((_, rest)) => rest.split_once(')')?.0,
        // Templates say "none" here.
        None => Some(after.trim_matches([':', '*', ' ', '`', '.'])).filter(|target| target.split('#').next().is_some_and(|path| path.ends_with(".md")))?,
    };
    let target = target.split('#').next()?.trim();
    if target.is_empty() || target.contains("://") {
        return None;
    }
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            ".." => drop(parts.pop()),
            "." | "" => {}
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

fn status(text: &str) -> String {
    let lines = text.lines().take(40).filter_map(|line| line.trim_start_matches(['*', '-', ' ']).strip_prefix("Status"));
    let said = lines.filter_map(|rest| Some(rest.trim_start_matches('*').strip_prefix(':')?.trim_matches(['*', ' ', '.']).to_owned()));
    said.into_iter().find(|status| !status.is_empty()).unwrap_or_default().chars().take(60).collect()
}

fn read(root: &Path, path: &str) -> Option<String> {
    // The path comes from the tracker, so anybody could have written it.
    let safe = Path::new(path).components().all(|part| matches!(part, Component::Normal(_)));
    let place = root.join(path);
    let below = safe && place.canonicalize().ok()?.starts_with(root.canonicalize().ok()?);
    if below { fs::read_to_string(place).ok() } else { None }
}

/// The document, or the one that names the answer now, because a moved file takes its text along.
fn locate(root: &Path, path: &str, citation: &str) -> Found {
    let known = read(root, path).map(|text| (path.to_owned(), text));
    let (path, text) = match known.or_else(|| moved(root, citation)) {
        Some((path, text)) => (Some(path), text),
        None => (None, String::new()),
    };
    let successor = path.as_ref().and_then(|path| successor(path, &text));
    Found { status: status(&text), path, text, successor }
}

/// Its own line `From: PAY-1/Q1 v1`, and not a mention of the answer in the minutes of a meeting.
fn comes_from(text: &str, citation: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start_matches(['*', '-', '>', ' ']);
        line.get(..4).is_some_and(|word| word.eq_ignore_ascii_case("from")) && line[4..].starts_with([':', '*']) && cites(line, citation)
    })
}

fn moved(root: &Path, citation: &str) -> Option<(String, String)> {
    let output =
        Command::new(crate::project::git()).arg("-C").arg(root).args(["grep", "-l", "-z", "--untracked", "-F", "-e", citation, "--", "*.md"]).output().ok()?;
    let names = String::from_utf8(output.stdout).ok()?;
    names.split('\0').filter(|name| !name.is_empty()).find_map(|name| Some((name.to_owned(), read(root, name)?)).filter(|(_, text)| comes_from(text, citation)))
}

/// What somebody has to know about it, and whether there is something to do.
fn judged(root: &Path, link: &Link, citation: &str, newer: bool) -> (String, bool) {
    let found = locate(root, &link.url, citation);
    let Some(path) = found.path else {
        return (format!("{}: not in this checkout", link.url), true);
    };
    let mut said = if path == link.url { path.clone() } else { format!("{} moved to {path}", link.url) };
    let mut open = path != link.url;
    if !found.status.is_empty() {
        said += &format!(", {}", found.status);
        open |= found.status.to_lowercase().starts_with("proposed");
    }
    if let Some(next) = found.successor {
        let (mut seen, mut at) = (BTreeSet::from([path]), next);
        let end = loop {
            if !seen.insert(at.clone()) || seen.len() > FAR {
                break format!(", superseded in a loop: {}", seen.into_iter().collect::<Vec<_>>().join(", "));
            }
            match read(root, &at) {
                None => break format!(", superseded by {at}, which is not in this checkout"),
                Some(text) => match successor(&at, &text) {
                    Some(next) => at = next,
                    None => break format!(", superseded by {at}"),
                },
            }
        };
        open |= !end.starts_with(", superseded by ") || end.ends_with("checkout");
        // The advice has been replaced by a decision, so a newer answer is no news for this document.
        return (said + &end, open);
    }
    if !cites(&found.text, citation) {
        said += &format!(", does not name {citation}");
        open = true;
    }
    if newer {
        said += ". The answer has changed since";
        open = true;
    }
    (said, open)
}

/// Documents from answers that still say that they are only proposed, also those of closed issues (WT-01). Only where the link says: to
/// search for one that is not there takes a process each time, and with several repositories most are never there. `trk questions --review`
/// searches.
pub(super) fn proposed(s: &Session, tracker: &Tracker) -> Result<Vec<rules::Proposed>, Exit> {
    let (root, mut found) = (&s.project.root, Vec::new());
    if !tracker.has_questions() {
        return Ok(found);
    }
    for issue in s.copy_all()? {
        for (index, asked) in issue.questions().iter().enumerate() {
            let id = format!("Q{}", index + 1);
            for link in issue.links.iter().filter(|link| link.kind == Link::DECISION) {
                let version = link.other.get(&id).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
                let Some(answer) = version.and_then(|v| asked.answers.get(v.checked_sub(1)?)) else { continue };
                let Some(text) = read(root, &link.url) else { continue };
                // One that has a successor is decided, whatever its own line says.
                if status(&text).to_lowercase().starts_with("proposed") && successor(&link.url, &text).is_none() {
                    found.push(rules::Proposed { issue: issue.number, question: index + 1, path: link.url.clone(), at: answer.at });
                }
            }
        }
    }
    Ok(found)
}

/// `trk questions --review`: what is undecided, once for each issue, and the own drafts.
pub fn review(args: &Queue) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let number = args.id.as_deref().map(|id| s.number(id)).transpose()?;
    let age = s.refresh_for(number.as_slice(), args.fresh)?;
    if args.json {
        super::issues::current(&age)?;
    }
    let root: PathBuf = s.project.root.clone();
    let mut rows = Vec::new();
    let mut out = age;
    let mut more = 0;
    s.snapshot(|tracker| {
        let mut issues = match number {
            Some(n) => vec![s.known(n)?.ok_or_else(|| rules::missing(&tracker.name(n)))?],
            None if !tracker.has_questions() => Vec::new(),
            None => s.copy_all()?,
        };
        issues.sort_by_key(|issue| issue.number);
        for issue in issues.iter().filter(|issue| !issue.questions().is_empty()) {
            let (text, questions) = one(&tracker, &root, issue, args.all);
            if !questions.is_empty() && rows.len() == MOST {
                more += 1;
            } else if !questions.is_empty() {
                out += &format!("{}\n{text}", show::line(&tracker, issue));
                rows.push(
                    json!({"issue": tracker.name(issue.number), "title": issue.title, "state": tracker.state_name(&issue.state), "questions": questions}),
                );
            }
        }
        Ok(())
    })?;
    if args.json {
        return Ok(json!({"issues": rows, "more": more}).to_string());
    }
    if more > 0 {
        out += &format!("{more} more: name one, or decide these first\n");
    }
    if number.is_none() {
        out += &drafts::hint(&s);
    }
    Ok(if out.is_empty() { "nothing is undecided\n".into() } else { out })
}

/// Enough to recognize it. `trk questions ID --all` has the whole text.
fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= LONG { line } else { line.chars().take(LONG).chain("...".chars()).collect() }
}

fn one(tracker: &Tracker, root: &Path, issue: &Issue, all: bool) -> (String, Vec<Value>) {
    let (mut out, mut rows) = (String::new(), Vec::new());
    for (index, asked) in issue.questions().iter().enumerate() {
        let (id, latest) = (format!("Q{}", index + 1), asked.answers.len());
        let mut documents = Vec::new();
        for link in issue.links.iter().filter(|link| link.kind == Link::DECISION) {
            let Some(version) = link.other.get(&id).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok()) else { continue };
            let (said, open) = judged(root, link, &citation(tracker, issue.number, index + 1, version), version < latest);
            if open || all {
                documents.push((link.url.clone(), version, said));
            }
        }
        if !(all || latest == 0 || !documents.is_empty()) {
            continue;
        }
        out += &match asked.answers.last() {
            None => format!("  {id} {}no answer: {}\n", if asked.blocking { "blocking, " } else { "" }, short(&asked.text)),
            Some(answer) => format!("  {id} v{latest} {}: {}\n", answer.by, short(&answer.text)),
        };
        documents.iter().for_each(|(_, version, said)| out += &format!("    from v{version}: {said}\n"));
        let documents: Vec<_> = documents.into_iter().map(|(file, version, said)| json!({"file": file, "version": version, "state": said})).collect();
        let answer = asked.answers.last().map(|answer| json!({"version": latest, "by": answer.by, "text": short(&answer.text)}));
        rows.push(json!({"id": id, "blocking": asked.blocking, "text": short(&asked.text), "answer": answer, "documents": documents}));
    }
    (out, rows)
}

#[cfg(test)]
mod tests {
    use super::{cites, status, successor};

    /// DC-03
    #[test]
    fn what_a_document_says_about_itself() {
        for (text, wanted) in [
            ("Superseded by: [Two](two.md#why)", Some("docs/d/two.md")),
            ("**Superseded by** [Two](../two.md).", Some("docs/two.md")),
            ("> Superseded by `two.md`", Some("docs/d/two.md")),
            ("This was not superseded by anything", None),
            ("Superseded by [the web](https://example.invalid/a.md)", None),
            ("Superseded by: [broken](two.md", None),
            ("Superseded by: none", None),
        ] {
            assert_eq!(successor("docs/d/one.md", text).as_deref(), wanted, "{text}");
        }
        assert_eq!(status("# A\n\n**Status:** Accepted.\n"), "Accepted");
        assert_eq!(status("Status: Proposed  \nStatus: x"), "Proposed");
        assert!(cites("From: PAY-1/Q1 v1, by", "PAY-1/Q1 v1") && !cites("From: PAY-1/Q1 v12", "PAY-1/Q1 v1"));
    }
}
