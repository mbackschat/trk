//! Issues and lists as documents for people, `docs/specs/cli.md#markdown-for-people`. The texts in them come from anybody, so none may change
//! the structure around it.

use super::show;
use crate::rules::{Issue, Item, Milestone, Tracker};

/// A text within a line or a table cell.
pub fn inline(text: &str) -> String {
    let (mut out, mut code) = (String::new(), false);
    for character in text.chars() {
        match character {
            '`' => code = !code,
            // `<T>` would vanish, because it looks like HTML. Within code it is shown as it is.
            '<' if !code => out.push('\\'),
            // Ends a table cell even within code.
            '|' => out.push('\\'),
            '\n' => {
                out.push(' ');
                continue;
            }
            _ => {}
        }
        out.push(character);
    }
    out
}

/// A command or another literal text.
pub fn code(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or_default();
    let mark = "`".repeat(longest + 1);
    if longest > 0 { format!("{mark} {text} {mark}") } else { format!("{mark}{text}{mark}") }
}

/// A text of several lines below a heading. Its own headings move below that one, and what it leaves open is closed.
pub fn block(text: &str, level: usize) -> String {
    let mut lines: Vec<(String, usize)> = Vec::new();
    let (mut fence, mut comment): (Option<String>, bool) = (None, false);
    for line in text.trim_end().lines() {
        let content = line.trim_start_matches(' ');
        let indented = line.len() - content.len() > 3;
        let marks = |c: char| content.len() - content.trim_start_matches(c).len();
        if let Some(open) = &fence {
            let mark = open.chars().next().unwrap_or('`');
            if !indented && marks(mark) >= open.len() && content.trim_matches(mark).trim().is_empty() {
                fence = None;
            }
            lines.push((line.into(), 0));
            continue;
        }
        if let Some(mark) = ['`', '~'].into_iter().find(|m| !indented && marks(*m) >= 3) {
            fence = Some(mark.to_string().repeat(marks(mark)));
            lines.push((line.into(), 0));
            continue;
        }
        if let Some(start) = line.rfind("<!--") {
            comment = !line[start..].contains("-->");
        } else if line.contains("-->") {
            comment = false;
        }
        let hashes = marks('#');
        if !indented && (1..=6).contains(&hashes) && matches!(content.as_bytes().get(hashes), None | Some(b' ')) {
            lines.push((content[hashes..].trim().into(), hashes));
            continue;
        }
        // A heading can also be underlined.
        let underline = ['=', '-'].iter().position(|m| marks(*m) > 0 && content.trim_end().trim_matches(*m).is_empty());
        let above = lines
            .last_mut()
            .filter(|(above, depth)| *depth == 0 && !above.trim().is_empty() && !above.trim_start().starts_with(['-', '*', '+', '>', '|', '`', '~']));
        match (underline, above) {
            (Some(kind), Some(above)) if !indented => above.1 = kind + 1,
            _ => lines.push((line.into(), 0)),
        }
    }
    let highest = lines.iter().map(|(_, depth)| *depth).filter(|depth| *depth > 0).min().unwrap_or(1);
    let mut out: String = lines
        .into_iter()
        .map(|(line, depth)| if depth == 0 { line + "\n" } else { format!("{} {}\n", "#".repeat((level + depth - highest).min(6)), line.trim()) })
        .collect();
    if let Some(open) = fence {
        out += &format!("{open}\n");
    }
    if comment {
        out += "-->\n";
    }
    out
}

/// A quotation ends everything a text leaves open.
pub fn quote(text: &str) -> String {
    text.trim_end().lines().map(|line| format!("> {line}").trim_end().to_owned() + "\n").collect()
}

fn entry(text: &str) -> String {
    format!("- {}\n", text.trim_end().replace('\n', "\n  "))
}

fn checklist(items: &[Item]) -> String {
    items.iter().map(|i| format!("- [{}] {}\n", if i.done { 'x' } else { ' ' }, inline(&i.text))).collect()
}

pub fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let row = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
    let mut out = row(head.iter().map(|h| (*h).to_owned()).collect()) + &row(vec!["---".into(); head.len()]);
    out.extend(rows.iter().map(|cells| row(cells.iter().map(|c| inline(c)).collect())));
    out
}

pub fn list(tracker: &Tracker, issues: &[Issue]) -> String {
    let rows: Vec<_> = issues
        .iter()
        .map(|i| {
            let part = i.parent.map(|p| format!(" (part of {})", tracker.name(p))).unwrap_or_default();
            let state = tracker.state_name(&i.state).to_owned();
            vec![tracker.name(i.number), state, show::priority_name(i).into(), i.assignee.clone().unwrap_or_default(), i.title.clone() + &part]
        })
        .collect();
    table(&["Issue", "State", "Priority", "Assignee", "Title"], &rows)
}

/// What is known about it in a word or two, without what does not apply.
pub fn facts(tracker: &Tracker, issue: &Issue, zone: show::Zone) -> Vec<(&'static str, String)> {
    let moment = |at| zone.moment(at);
    let mut facts = vec![("State", tracker.state_name(&issue.state).to_owned()), ("Priority", show::priority_name(issue).to_owned())];
    facts.push(("Lead", issue.lead.clone().unwrap_or_default()));
    facts.push(("Assignee", issue.assignee.clone().unwrap_or_default()));
    facts.push(("Estimate", issue.estimate.map(|n| tracker.planning.show(n)).unwrap_or_default()));
    facts.push(("Due", issue.due.clone().unwrap_or_default()));
    facts.push(("Labels", tracker.label_names(&issue.labels).into_iter().collect::<Vec<_>>().join(", ")));
    facts.push(("Milestone", show::milestone(tracker, issue).unwrap_or_default()));
    facts.push(("Project", tracker.project_of(issue).map(|project| project.name.clone()).unwrap_or_default()));
    facts.push(("Sprint", show::sprint(tracker, issue).unwrap_or_default()));
    facts.push(("Repeats", issue.repeat.clone().unwrap_or_default()));
    facts.push(("Put off until", issue.snoozed.map(moment).unwrap_or_default()));
    let files = issue.files().map(|file| format!("{} {}", file.id, file.name)).collect::<Vec<_>>();
    facts.push(("Attachments", files.join(", ")));
    facts.push(("Links", issue.links.iter().map(|l| format!("{} {}", l.kind, l.text())).collect::<Vec<_>>().join(", ")));
    facts.push(("Reactions", show::reactions(issue, None)));
    facts.push(("Created", moment(issue.created)));
    facts.push(("Changed", moment(issue.updated)));
    facts.push(("Closed", issue.completed.or(issue.canceled).map(moment).unwrap_or_default()));
    facts.retain(|(_, value)| !value.is_empty());
    facts
}

/// The whole issue. `history` is long and rarely wanted, so it is a choice.
pub fn issue(tracker: &Tracker, issue: &Issue, children: &[Issue], history: bool, questions: bool, others: impl Fn(u64) -> Option<Issue>) -> String {
    let mut facts = facts(tracker, issue, show::Zone::Utc);
    let relations = show::relations(tracker, issue, others).join("; ");
    if !relations.is_empty() {
        // Where the reader looks for it: before the files, links and dates.
        let place = facts.iter().position(|(name, _)| ["Attachments", "Links", "Reactions", "Created"].contains(name)).unwrap_or(facts.len());
        facts.insert(place, ("Relations", relations));
    }
    let facts: Vec<_> = facts.into_iter().map(|(name, value)| vec![name.into(), value]).collect();
    let progress = &issue.progress;
    let next = if progress.next.is_empty() { String::new() } else { format!("Next step: {}\n", inline(&progress.next)) };
    let plan = [checklist(&progress.plan), next].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    let comments: Vec<_> = issue
        .said()
        .iter()
        .map(|c| {
            format!(
                "{}\n\n{}",
                inline(&show::author(c, show::Zone::Utc)).replacen(&inline(&c.comment.by), &format!("**{}**", inline(&c.comment.by)), 1),
                quote(c.text)
            )
        })
        .collect();
    let events = if history { issue.history.iter().map(|e| entry(&inline(&show::event(e, show::Zone::Utc)))).collect() } else { String::new() };
    let mut out = format!("# {} {}\n\n{}", tracker.name(issue.number), inline(&issue.title), table(&["Field", "Value"], &facts));
    for (name, text) in [
        ("Description", block(&issue.description, 3)),
        ("Done when", checklist(&issue.criteria)),
        ("Parts", if children.is_empty() { String::new() } else { list(tracker, children) }),
        ("Plan", plan),
        ("Notes", progress.notes.iter().map(|n| entry(n)).collect()),
        (
            "Questions",
            issue
                .questions()
                .iter()
                .enumerate()
                .filter(|_| questions)
                .map(|(i, q)| {
                    let kind = if q.blocking { "blocking" } else { "advisory" };
                    let mut item = format!("**{}/Q{}** {kind}, {}\n\n{}", tracker.name(issue.number), i + 1, inline(&q.by), quote(&q.text));
                    if let Some(a) = q.answers.last() {
                        item += &format!("\n**v{}** {}\n\n{}", q.answers.len(), inline(&a.by), quote(&a.text));
                    }
                    item
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        ("Comments", comments.join("\n")),
        ("History", events),
    ] {
        if !text.is_empty() {
            out += &format!("\n## {name}\n\n{text}");
        }
    }
    out
}

pub fn milestone(tracker: &Tracker, milestone: &Milestone, progress: &str, open: &[Issue]) -> String {
    let mut out = format!("# {} {}\n\nDone: {progress}\n", milestone.name(), inline(&milestone.title));
    if !milestone.description.is_empty() {
        out += &format!("\n{}", block(&milestone.description, 2));
    }
    if open.is_empty() { out } else { format!("{out}\n## Open issues\n\n{}", list(tracker, open)) }
}
