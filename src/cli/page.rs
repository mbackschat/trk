//! `--export status.html`, `docs/specs/export.md#page`: one page for people without the tracker. The texts in it come from anybody, so each one is
//! escaped where it enters, and the browser is told to run and fetch nothing.

use super::show::{self, Zone};
use crate::{
    rules::{self, Attachment, Issue, Item, Sprint, Time, Tracker},
    work::{self, Block, Span},
};
use std::collections::BTreeSet;

/// A page is a file for others, so its times are UTC, whoever makes it.
fn utc(at: Time) -> String {
    Zone::Utc.moment(at)
}

pub(super) const START: &str = "<!DOCTYPE html>\n<!-- trk-export-1 -->\n";
const HEAD: &str = "<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">
<meta name=\"viewport\" content=\"width=device-width\">
<meta name=\"robots\" content=\"noindex, nofollow\">
<meta name=\"referrer\" content=\"no-referrer\">
";
/// The colors are those of the system, so that light, dark and high contrast work by themselves.
const STYLE: &str = "<style>
:root { color-scheme: light dark; }
body { font: 1rem/1.5 system-ui, sans-serif; max-width: 60rem; margin: 2rem auto; padding: 0 1rem; overflow-wrap: anywhere; }
h1, h2, h3, h4 { line-height: 1.25; }
h2 { margin-top: 3rem; }
article { border-top: 1px solid GrayText; margin-top: 2rem; }
table { border-collapse: collapse; }
section > table { width: 100%; }
caption { text-align: left; font-weight: bold; }
th, td { text-align: left; vertical-align: top; padding: .25rem .75rem .25rem 0; border-bottom: 1px solid GrayText; }
/* A word of a table breaks only in the title, so that a narrow column stays readable. */
th, td { overflow-wrap: break-word; }
section > table td:nth-child(2) { overflow-wrap: anywhere; }
section > table td:first-child { white-space: nowrap; }
header p { margin: .25rem 0; }
dl { display: grid; grid-template-columns: max-content 1fr; gap: .1rem 1rem; }
dd { margin: 0; }
pre { white-space: pre-wrap; border-left: 3px solid GrayText; padding-left: .75rem; }
blockquote { margin: .5rem 0; border-left: 3px solid GrayText; padding-left: .75rem; }
progress { width: 10rem; margin-right: .5rem; }
@media print { h2, h3 { break-after: avoid; } }
</style>
";

pub(super) struct Page<'a> {
    pub tracker: &'a Tracker,
    /// Every issue of the tracker, only to count them.
    pub all: &'a [Issue],
    pub issues: &'a [Issue],
    /// If only its issues were asked for.
    pub sprint: Option<&'a Sprint>,
    pub questions: bool,
    pub history: bool,
    /// What the reader should know about the selection, each a sentence.
    pub remarks: Vec<String>,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' | '\t' => out.push(character),
            // They have no meaning in a page, and some are forbidden there.
            _ if character.is_control() => out.push('\u{fffd}'),
            _ => out.push(character),
        }
    }
    out
}

/// Only what leads to another page or a mail. Anything else is shown, because it would act here or lead nowhere.
fn target(url: &str) -> Option<&str> {
    let known = |scheme: &str| url.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme));
    ["https://", "http://", "mailto:"].into_iter().any(known).then_some(url)
}

fn link(url: &str, words: &str) -> String {
    match target(url) {
        Some(url) => format!("<a href=\"{}\">{words}</a>", escape(url)),
        None if words == escape(url) => words.into(),
        None => format!("{words} ({})", escape(url)),
    }
}

fn spans(spans: &[Span]) -> String {
    let one = |span: &Span| {
        let mut out = escape(&span.text).replace('\n', "<br>\n");
        for (wanted, tag) in [(span.style.code, "code"), (span.style.struck, "del"), (span.style.emphasis, "em"), (span.style.strong, "strong")] {
            if wanted {
                out = format!("<{tag}>{out}</{tag}>");
            }
        }
        span.link.as_ref().map_or_else(|| out.clone(), |url| link(url, &out))
    };
    spans.iter().map(one).collect()
}

fn highest(blocks: &[Block]) -> u8 {
    let of = |block: &Block| match block {
        Block::Heading(level, _) => *level,
        Block::Quote(inside) => highest(inside),
        Block::List(_, entries) => entries.iter().map(|entry| highest(&entry.blocks)).min().unwrap_or(6),
        _ => 6,
    };
    blocks.iter().map(of).min().unwrap_or(6)
}

/// A text of several lines below a heading of level `above`.
fn text(text: &str, above: u8) -> String {
    let blocks = work::blocks(text);
    let (top, mut last) = (highest(&blocks), above);
    render(&blocks, above, top, &mut last)
}

/// `last` is the level of the heading before, because one more than that is the most that a reader of headings can follow.
fn render(blocks: &[Block], above: u8, top: u8, last: &mut u8) -> String {
    let mut out = String::new();
    for block in blocks {
        out += &match block {
            Block::Heading(level, words) => {
                *last = (above + 1 + level.saturating_sub(top)).min(*last + 1).min(6);
                format!("<h{last}>{}</h{last}>\n", spans(words))
            }
            Block::Paragraph(words) => format!("<p>{}</p>\n", spans(words)),
            Block::Code(_, text) => format!("<pre><code>{}</code></pre>\n", escape(text)),
            Block::Rule => "<hr>\n".into(),
            Block::Quote(inside) => format!("<blockquote>\n{}</blockquote>\n", render(inside, above, top, last)),
            Block::List(first, entries) => {
                let mut list = String::new();
                for entry in entries {
                    let inside = match entry.blocks.as_slice() {
                        [Block::Paragraph(words), rest @ ..] => format!("{}{}", spans(words), render(rest, above, top, last)),
                        blocks => render(blocks, above, top, last),
                    };
                    list += &format!("<li>{}{inside}</li>\n", entry.done.map_or("", done));
                }
                match first {
                    Some(first) => format!("<ol start=\"{first}\">\n{list}</ol>\n"),
                    None => format!("<ul>\n{list}</ul>\n"),
                }
            }
            Block::Table(rows) => {
                let row = |cells: &Vec<Vec<Span>>, open: &str, close: &str| {
                    let cells: String = cells.iter().map(|cell| format!("<{open}>{}</{close}>", spans(cell))).collect();
                    format!("<tr>{cells}</tr>\n")
                };
                let head = rows.first().map(|cells| row(cells, "th scope=\"col\"", "th")).unwrap_or_default();
                let body: String = rows.iter().skip(1).map(|cells| row(cells, "td", "td")).collect();
                format!("<table>\n<thead>\n{head}</thead>\n<tbody>\n{body}</tbody>\n</table>\n")
            }
        };
    }
    out
}

/// In words, because not every screen reader says a sign.
fn done(done: bool) -> &'static str {
    if done { "<b>Done:</b> " } else { "<b>Open:</b> " }
}

fn list(entries: impl Iterator<Item = String>) -> String {
    let entries: String = entries.map(|entry| format!("<li>{entry}</li>\n")).collect();
    if entries.is_empty() { entries } else { format!("<ul>\n{entries}</ul>\n") }
}

fn checklist(items: &[Item]) -> String {
    list(items.iter().map(|item| format!("{}{}", done(item.done), escape(&item.text).replace('\n', "<br>\n"))))
}

fn quote(author: &str, words: &str) -> String {
    format!("<p>{}</p>\n<blockquote>\n{}</blockquote>\n", escape(author), text(words, 4))
}

/// A path as part of an address.
fn path(text: &str) -> String {
    let one = |byte: u8| {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") }
    };
    text.bytes().map(one).collect()
}

impl Page<'_> {
    pub(super) fn write(&self, place: impl Fn(&Issue, &Attachment) -> Option<String>) -> String {
        let title = format!("{} of {}", super::count(self.issues.len(), "issue"), escape(&self.tracker.key));
        let newest = self.issues.iter().map(|issue| issue.updated).max().map(utc).unwrap_or_default();
        let mut out =
            format!("{START}{HEAD}<title>{title}</title>\n{STYLE}</head>\n<body>\n<header>\n<h1>{title}</h1>\n<p>Last changed {newest}. Times are UTC.</p>\n");
        out.extend(self.remarks.iter().map(|remark| format!("<p>{}</p>\n", escape(remark))));
        out += "</header>\n<main>\n";
        if let Some(sprint) = self.sprint {
            let goal = if sprint.goal.is_empty() { String::new() } else { text(&sprint.goal, 2) };
            out += &format!("<section>\n<h2>Sprint {}</h2>\n<p>{} to {}</p>\n{goal}</section>\n", sprint.name(), escape(&sprint.first), escape(&sprint.last));
        }
        out += &self.progress();
        out += &self.table();
        out += "<section>\n<h2>Details</h2>\n";
        out.extend(self.issues.iter().map(|issue| self.issue(issue, &place)));
        out + "</section>\n</main>\n</body>\n</html>\n"
    }

    /// Of everything that belongs to a project or milestone, because the selection says nothing about how far it is.
    fn progress(&self) -> String {
        let line = |name: &str, (done, count): (usize, usize)| {
            let name = escape(name);
            format!("<tr><th scope=\"row\">{name}</th><td><progress value=\"{done}\" max=\"{}\"></progress>{done} of {count} done</td></tr>\n", count.max(1))
        };
        let keys: BTreeSet<_> = self.issues.iter().filter_map(|issue| self.tracker.project_of(issue)).map(|project| project.key.as_str()).collect();
        let numbers: BTreeSet<_> = self.issues.iter().filter_map(|issue| issue.milestone).collect();
        let projects = self.tracker.projects().filter(|project| keys.contains(project.key.as_str()));
        let milestones = self.tracker.milestones.iter().filter(|milestone| numbers.contains(&milestone.number));
        let mut rows: String = projects.map(|project| line(&project.name, rules::project_progress(self.tracker, self.all, &project.key))).collect();
        rows.extend(
            milestones.map(|milestone| {
                line(&format!("{} {}", milestone.name(), milestone.title), rules::milestone_progress(self.tracker, self.all, milestone.number))
            }),
        );
        if rows.is_empty() {
            return rows;
        }
        format!(
            "<section>\n<h2>Progress</h2>\n<table>\n<caption>All issues of each, also those that are not on this page</caption>\n<thead>\n<tr><th scope=\"col\">Name</th><th scope=\"col\">Progress</th></tr>\n</thead>\n<tbody>\n{rows}</tbody>\n</table>\n</section>\n"
        )
    }

    fn table(&self) -> String {
        type Cell = fn(&Issue) -> &str;
        let columns: [(&str, Cell); 3] = [
            ("Priority", show::priority_name),
            ("Assignee", |issue| issue.assignee.as_deref().unwrap_or_default()),
            ("Due", |issue| issue.due.as_deref().unwrap_or_default()),
        ];
        // One that is empty everywhere only takes the space of the titles.
        let columns: Vec<_> = columns.into_iter().filter(|(_, cell)| self.issues.iter().any(|issue| !cell(issue).is_empty())).collect();
        let head: String = columns.iter().map(|(name, _)| format!("<th scope=\"col\">{name}</th>")).collect();
        let mut out = format!(
            "<section>\n<h2>Issues</h2>\n<table>\n<caption>By state</caption>\n<thead>\n<tr><th scope=\"col\">Issue</th><th scope=\"col\">Title</th>{head}</tr>\n</thead>\n"
        );
        for state in &self.tracker.states {
            let found: Vec<_> = self.issues.iter().filter(|issue| issue.state == state.key).collect();
            if found.is_empty() {
                continue;
            }
            let width = columns.len() + 2;
            out += &format!("<tbody>\n<tr><th scope=\"rowgroup\" colspan=\"{width}\">{} ({})</th></tr>\n", escape(&state.name), found.len());
            for issue in found {
                let cells: String = columns.iter().map(|(_, cell)| format!("<td>{}</td>", escape(cell(issue)))).collect();
                out += &format!("<tr><td>{}</td><td>{}</td>{cells}</tr>\n", self.name(issue.number), escape(&issue.title));
            }
            out += "</tbody>\n";
        }
        out + "</table>\n</section>\n"
    }

    /// As a link if the issue is on this page.
    fn name(&self, number: u64) -> String {
        let name = escape(&self.tracker.name(number));
        if self.issues.iter().any(|issue| issue.number == number) { format!("<a href=\"#{name}\">{name}</a>") } else { name }
    }

    /// The same words as elsewhere, with links to the issues on this page.
    fn relations(&self, issue: &Issue) -> String {
        let words = show::relations(self.tracker, issue, |n| self.issues.iter().find(|other| other.number == n).cloned()).join("; ");
        let others = [issue.parent, issue.duplicate_of].into_iter().flatten().chain(issue.blocked_by.iter().copied()).chain(issue.related.iter().copied());
        let known: BTreeSet<_> = others.map(|n| (self.tracker.name(n), n)).collect();
        let parts = words.split_inclusive(' ').map(|word| {
            let name = word.trim_end_matches([' ', ',', ';']);
            match known.iter().find(|(known, _)| known == name) {
                Some((_, number)) => self.name(*number) + &word[name.len()..],
                None => escape(word),
            }
        });
        parts.collect()
    }

    fn issue(&self, issue: &Issue, place: impl Fn(&Issue, &Attachment) -> Option<String>) -> String {
        let tracker = self.tracker;
        let files = issue.files().map(|file| {
            let name = escape(&format!("{} {}", file.id, file.name));
            match place(issue, file) {
                // Saved and not opened, because it could be a page that acts.
                Some(place) => format!("<a href=\"{}\" download=\"\">{name}</a>", path(&place)),
                None => format!("{name} (not included)"),
            }
        });
        let links = issue.links.iter().map(|to| {
            let kind = if to.kind == "other" { String::new() } else { format!("{}: ", escape(&to.kind)) };
            kind + &link(&to.url, &escape(to.title().unwrap_or(&to.url)))
        });
        let some = |text: &Option<String>| text.as_deref().map(escape).unwrap_or_default();
        let facts: String = [
            ("State", escape(tracker.state_name(&issue.state))),
            ("Priority", show::priority_name(issue).into()),
            ("Lead", some(&issue.lead)),
            ("Assignee", some(&issue.assignee)),
            ("Estimate", issue.estimate.map(|n| escape(&tracker.planning.show(n))).unwrap_or_default()),
            ("Due", some(&issue.due)),
            ("Labels", escape(&tracker.label_names(&issue.labels).into_iter().collect::<Vec<_>>().join(", "))),
            ("Project", tracker.project_of(issue).map(|project| escape(&project.name)).unwrap_or_default()),
            ("Milestone", some(&show::milestone(tracker, issue))),
            ("Sprint", some(&show::sprint(tracker, issue))),
            ("Relations", self.relations(issue)),
            ("Attachments", files.collect::<Vec<_>>().join(", ")),
            ("Links", links.collect::<Vec<_>>().join(", ")),
            ("Created", utc(issue.created)),
            ("Changed", utc(issue.updated)),
            ("Closed", issue.completed.or(issue.canceled).map(utc).unwrap_or_default()),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| format!("<dt>{name}</dt><dd>{value}</dd>\n"))
        .collect();
        let name = escape(&tracker.name(issue.number));
        let mut out = format!("<article>\n<h3 id=\"{name}\">{name} {}</h3>\n<dl>\n{facts}</dl>\n{}", escape(&issue.title), text(&issue.description, 3));
        let part = |other: &Issue| format!("{} {}, {}", self.name(other.number), escape(tracker.state_name(&other.state)), escape(&other.title));
        let progress = &issue.progress;
        let next = if progress.next.is_empty() { String::new() } else { format!("<p>Next step: {}</p>\n", escape(&progress.next)) };
        let asked = issue.questions().iter().enumerate().filter(|_| self.questions);
        let questions = asked.map(|(i, question)| {
            let kind = if question.blocking { "blocking" } else { "advisory" };
            let asked = quote(&format!("Q{} {kind}, {} {}", i + 1, utc(question.at), question.by), &question.text);
            let answer = question.answers.last().map(|a| quote(&format!("Answer to Q{}, {} {}", i + 1, utc(a.at), a.by), &a.text));
            asked + &answer.unwrap_or_default()
        });
        let events = issue.history.iter().filter(|_| self.history).map(|event| escape(&show::event(event, Zone::Utc)));
        for (name, text) in [
            ("Done when", checklist(&issue.criteria)),
            ("Parts", list(self.issues.iter().filter(|other| other.parent == Some(issue.number)).map(part))),
            ("Plan", checklist(&progress.plan) + &next),
            ("Notes", list(progress.notes.iter().map(|note| text(note, 4)))),
            ("Questions", questions.collect()),
            ("Comments", issue.said().iter().map(|said| quote(&show::author(said, Zone::Utc), said.text)).collect()),
            ("History", list(events)),
        ] {
            if !text.is_empty() {
                out += &format!("<h4>{name}</h4>\n{text}");
            }
        }
        out + "</article>\n"
    }
}
