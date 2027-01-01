//! One issue or milestone as lines of text, and how words are fitted into a width.
use super::{
    app::Shown,
    decide,
    draw::{Theme, names, since, standing},
    worker::Evidence,
};
use crate::{
    rules::{self, Action, state},
    tracker::Standing,
    work::{Block, Detail, Progress, Relation, Span as Words},
};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Page {
    pub lines: Vec<Line<'static>>,
    /// The line of the chosen link.
    pub chosen: Option<usize>,
}

impl Page {
    pub fn of(line: Line<'static>) -> Self {
        Self { lines: vec![line], chosen: None }
    }

    fn say(&mut self, text: &str, style: Style, width: usize) {
        self.lines.extend(wrap(vec![Span::styled(clean(text), style)], width));
    }

    fn heading(&mut self, text: &str, theme: Theme) {
        self.lines.push(Line::default());
        self.lines.push(Line::styled(text.to_owned(), theme.heading()));
    }

    fn link(&mut self, text: &str, right: &str, index: usize, chosen: Option<usize>, theme: Theme, width: usize) {
        let here = chosen == Some(index);
        if here {
            self.chosen = Some(self.lines.len());
        }
        let (sign, style) = if here { ("> ", theme.chosen()) } else { ("  ", Style::new()) };
        self.lines.push(Line::styled(two(&format!("{sign}{text}"), right, width), style));
    }
}

/// `screen` tells what was decided here from what was decided on another one.
pub fn issue(shown: &Shown, detail: &Detail, evidence: Option<&Evidence>, screen: &str, theme: Theme, link: Option<usize>, width: usize) -> Page {
    let (tracker, issue, row) = (&shown.tracker, &detail.row.issue, &detail.row);
    let mut page = Page::default();
    page.say(&format!("{}  {}", tracker.name(issue.number), issue.title), theme.title(), width);
    let priority = ["", "urgent", "high", "medium", "low"].get(usize::from(issue.priority)).copied().unwrap_or_default();
    let mut facts = vec![tracker.state_name(&issue.state).to_owned(), priority.into()];
    facts.extend(issue.assignee.as_ref().map(|name| format!("by {name}")));
    facts.extend(issue.lead.as_ref().map(|name| format!("lead {name}")));
    facts.extend(issue.milestone.map(|number| tracker.milestone(number).map_or(format!("M{number}"), |one| format!("{} {}", one.name(), clean(&one.title)))));
    facts.extend(tracker.project_of(issue).map(|project| format!("project {}", clean(&project.name))));
    facts.extend(shown.tracker.sprint_of(issue, shown.now).map(|sprint| format!("sprint {}", sprint.name())));
    facts.extend(rules::estimated(tracker, issue));
    facts.extend(issue.due.as_ref().map(|due| format!("due {due}")));
    facts.push(tracker.label_names(&issue.labels).into_iter().collect::<Vec<_>>().join(", "));
    page.say(&facts.into_iter().filter(|fact| !fact.is_empty()).collect::<Vec<_>>().join(" · "), theme.quiet(), width);
    let by = |event: Option<&rules::Event>| event.map(|event| format!(" by {}", clean(&event.by))).unwrap_or_default();
    let mut times = vec![format!("created {} ago{}", since(shown.now, issue.created), by(issue.history.first()))];
    if issue.updated > issue.created {
        times.push(format!("changed {} ago{}", since(shown.now, issue.updated), by(issue.history.last().filter(|event| event.at == issue.updated))));
    }
    page.say(&times.join(" · "), theme.quiet(), width);
    for one in shown.collected.iter().filter(|one| one.decision.issue == Some(issue.number)) {
        let style = if matches!(one.standing, Standing::Refused(_)) { theme.alarm() } else { theme.good() };
        page.say(&format!("→ {} · {}", decide::words(tracker, &one.decision), decide::standing(one, screen)), style, width);
    }
    let standing = standing(shown, row);
    if standing != tracker.state_name(&issue.state) {
        page.say(&standing, Style::new(), width);
    }
    for (one, other) in detail.delivered().filter_map(|other| Some((evidence?.elsewhere.get(&other.number)?, other))) {
        page.say(&format!("{} is {}, but {}", tracker.name(other.number), tracker.state_name(&other.state), clean(one)), theme.alarm(), width);
    }
    let begun = shown.begun();
    for one in
        evidence.map(|evidence| rules::overlaps(&[issue], &BTreeSet::new(), &begun, &evidence.unmerged)).into_iter().flatten().filter(|_| issue.is_open())
    {
        if let Some(other) = begun.iter().find(|other| other.number == one.number) {
            page.say(&clean(&one.words(tracker, other)), theme.alarm(), width);
        }
    }
    let mut said = issue.said();
    let say = |page: &mut Page, what: &str, one: &rules::Said| {
        let mut words = format!("{what}{}, {} ago", clean(&one.comment.by), since(shown.now, one.comment.at));
        if one.thread != one.id {
            words += &format!(", to C{}", one.thread);
        }
        words += match one.open() {
            Some(false) => ", settled",
            Some(true) => ", still open",
            None => "",
        };
        if one.edited.is_some() {
            words += ", corrected";
        }
        page.heading(&words, theme);
        if let Some(passage) = one.on() {
            hanging(&mut page.lines, "│ ", vec![Span::styled(clean(passage), theme.quiet())], width);
        }
        blocks(&crate::work::blocks(one.text), &mut page.lines, theme, width, "");
    };
    // What was handed over, or why it has stopped, is what somebody has come to read.
    if !issue.is_open() || row.may(Action::SendBack) || issue.state == state::NEEDS_ATTENTION {
        let handed_over = said.iter().rposition(|one| one.comment.is_part_handover());
        match handed_over {
            Some(place) => say(&mut page, "Handed over by ", &said.remove(place)),
            None => said.pop().into_iter().for_each(|last| say(&mut page, "", &last)),
        }
    }
    if !issue.description.trim().is_empty() {
        page.lines.push(Line::default());
        blocks(&detail.description, &mut page.lines, theme, width, "");
    }
    if !detail.points.is_empty() {
        page.heading("Done when", theme);
        for point in &detail.points {
            let (sign, style) = if point.done { ("✔", theme.good()) } else { ("○", Style::new()) };
            let mut words = vec![Span::styled(clean(&point.text), style)];
            if let Some((name, at)) = &point.by {
                let why = point.exempt.as_ref().map(|why| format!("does not apply: {}, ", clean(why))).unwrap_or_default();
                words.push(Span::styled(format!("  {why}{}, {} ago", clean(name), since(shown.now, *at)), theme.quiet()));
            }
            hanging(&mut page.lines, &format!("{sign} {} ", point.mark), words, width);
        }
    }
    let commits = evidence.and_then(|evidence| evidence.commits.get(&issue.number)).map_or(&[][..], Vec::as_slice);
    if !commits.is_empty() {
        const MOST: usize = 10;
        page.heading(&format!("Commits · {}", commits.len()), theme);
        for commit in commits.iter().take(MOST) {
            let reverted = commit.reverted_by.as_ref().map(|by| format!(" (reverted by {by})")).unwrap_or_default();
            let words = format!("{}{reverted}", clean(&commit.subject));
            let place = commit.repository.as_ref().map(|name| format!("{}  ", clean(name))).unwrap_or_default();
            let mut words = vec![Span::raw(words)];
            if commit.unpushed {
                words.push(Span::styled("  not pushed", theme.quiet()));
            }
            hanging(&mut page.lines, &format!("{} {}  {place}", commit.hash.get(..8).unwrap_or(&commit.hash), commit.day), words, width);
        }
        if commits.len() > MOST {
            page.say(&format!("and {} more: trk commits {}", commits.len() - MOST, issue.number), theme.quiet(), width);
        }
    }
    if issue.is_open() && !detail.unlocks.is_empty() {
        page.lines.push(Line::default());
        page.say(&format!("Once it is done, {} can start", names(tracker, &detail.unlocks)), Style::new(), width);
    }
    let plan = &issue.progress.plan;
    let tokens = detail.row.claim.as_ref().and_then(|claim| claim.tokens.as_ref());
    if !plan.is_empty() || !issue.progress.next.is_empty() || !issue.progress.notes.is_empty() || tokens.is_some() {
        page.heading("Progress", theme);
        for step in plan {
            hanging(&mut page.lines, if step.done { "✔ " } else { "○ " }, vec![Span::raw(clean(&step.text))], width);
        }
        if !issue.progress.next.is_empty() {
            hanging(&mut page.lines, "next: ", vec![Span::raw(clean(&issue.progress.next))], width);
        }
        for note in &issue.progress.notes {
            hanging(&mut page.lines, "- ", vec![Span::raw(clean(note))], width);
        }
        if let Some(tokens) = tokens {
            page.say(&format!("{tokens} tokens"), theme.quiet(), width);
        }
    }
    for (index, question) in issue.questions().iter().enumerate() {
        page.heading(&format!("Question {} from {}, {} ago", index + 1, clean(&question.by), since(shown.now, question.at)), theme);
        blocks(&crate::work::blocks(&question.text), &mut page.lines, theme, width, "");
        // The last one counts, and the earlier ones say how it came to that.
        for (index, answer) in question.answers.iter().enumerate().rev() {
            let again = if index + 1 == question.answers.len() { "" } else { " before that" };
            page.say(&format!("{} answered{again}, {} ago:", clean(&answer.by), since(shown.now, answer.at)), theme.quiet(), width);
            blocks(&crate::work::blocks(&answer.text), &mut page.lines, theme, width, "  ");
        }
        if question.answers.is_empty() {
            page.say(if question.blocking { "Nobody has answered, and the work has stopped" } else { "Nobody has answered yet" }, theme.alarm(), width);
        }
    }
    let (changed, links): (Vec<_>, Vec<_>) = issue.links.iter().partition(|link| link.kind == rules::Link::CHANGED);
    if !links.is_empty() {
        page.heading("Links", theme);
        for link in links {
            let kind = if link.kind == "other" { String::new() } else { format!("{}: ", clean(&link.kind)) };
            let title = link.title().map(|title| format!("{}  ", clean(title))).unwrap_or_default();
            hanging(&mut page.lines, "- ", vec![Span::raw(format!("{kind}{title}{}", clean(&link.url)))], width);
        }
    }
    if !changed.is_empty() {
        page.heading(&format!("Changed files · {}", changed.len()), theme);
        for link in changed {
            hanging(&mut page.lines, "- ", vec![Span::raw(clean(&link.url))], width);
        }
    }
    let mut files = issue.files().peekable();
    if files.peek().is_some() {
        page.heading("Attachments", theme);
        for file in files {
            hanging(&mut page.lines, &format!("{} ", file.id), vec![Span::raw(format!("{}, from {}", clean(&file.name), clean(&file.by)))], width);
        }
    }
    let known: Vec<_> = detail.relations.iter().filter_map(|one| Some((one, one.issue.as_ref()?))).collect();
    let mut before = None;
    for (index, (one, other)) in known.into_iter().enumerate() {
        let relation = &one.relation;
        if before != Some(relation) {
            let parts = format!("Parts · {} of {} done", row.parts.0, row.parts.1);
            let words = match relation {
                Relation::PartOf => "Part of",
                Relation::Part => &parts,
                Relation::WaitsFor => "Waits for",
                Relation::Blocks => "Waits for this one",
                Relation::Related => "Related",
                Relation::DuplicateOf => "The same as",
                Relation::Duplicate => "Filed again as",
            };
            page.heading(words, theme);
            before = Some(relation);
        }
        let state = tracker.state_name(&other.state);
        let parts = if one.parts.1 > 0 && matches!(relation, Relation::Part | Relation::PartOf) {
            format!("{} of {} done · {state}", one.parts.0, one.parts.1)
        } else {
            state.to_owned()
        };
        page.link(&format!("{}{}  {}", "  ".repeat(one.depth), tracker.name(one.number), clean(&other.title)), &parts, index, link, theme, width);
    }
    for comment in said.into_iter().rev() {
        say(&mut page, &format!("C{} ", comment.id), &comment);
    }
    page
}

pub fn milestone(shown: &Shown, progress: &Progress, theme: Theme, link: Option<usize>, width: usize) -> Page {
    let mut page = Page::default();
    page.say(&format!("{}  {}", progress.milestone.name(), progress.milestone.title), theme.title(), width);
    let due = super::draw::due(shown, progress).map(|due| format!(" · {due}")).unwrap_or_default();
    page.say(&format!("{} of {} done{due}", progress.done, progress.all), theme.quiet(), width);
    if !progress.milestone.description.trim().is_empty() {
        page.lines.push(Line::default());
        blocks(&crate::work::blocks(&progress.milestone.description), &mut page.lines, theme, width, "");
    }
    let mut before = None;
    for (index, row) in progress.open.iter().enumerate() {
        if before != Some(row.step) {
            page.heading(&row.step.map_or("Wait for each other".into(), |step| format!("Step {step}")), theme);
            before = Some(row.step);
        }
        page.link(&format!("{}  {}", shown.tracker.name(row.issue.number), clean(&row.issue.title)), &standing(shown, row), index, link, theme, width);
    }
    page
}

/// Where each row of a text begins and ends in letters, if it is drawn in this width. A line break belongs to no row.
pub fn laid(text: &str, width: usize) -> Vec<std::ops::Range<usize>> {
    let wide = |c: char| Span::raw(c.to_string()).width();
    let letters: Vec<char> = text.chars().collect();
    let (mut rows, mut start, mut used, mut space) = (Vec::new(), 0, 0, None);
    for (at, c) in letters.iter().copied().enumerate() {
        if c == '\n' {
            rows.push(start..at);
            (start, used, space) = (at + 1, 0, None);
            continue;
        }
        // A space may stand beyond the edge, where nobody misses it.
        if c != ' ' && at > start && used + wide(c) > width {
            let end = space.unwrap_or(at);
            rows.push(start..end);
            (start, used, space) = (end, letters[end..at].iter().copied().map(wide).sum(), None);
        }
        used += wide(c);
        if c == ' ' {
            space = Some(at + 1);
        }
    }
    rows.push(start..letters.len());
    rows
}

pub fn blocks(blocks: &[Block], lines: &mut Vec<Line<'static>>, theme: Theme, width: usize, indent: &str) {
    for (index, block) in blocks.iter().enumerate() {
        // Lists stand close together, everything else has air around it.
        if index > 0 && !(indent.len() > 2 && matches!(block, Block::List(..))) {
            lines.push(Line::default());
        }
        match block {
            Block::Heading(_, words) => hanging(lines, indent, spans(words, theme.title()), width),
            Block::Paragraph(words) => hanging(lines, indent, spans(words, Style::new()), width),
            Block::Code(_, text) => lines.extend(text.lines().map(|line| Line::styled(fit(&format!("{indent}  {}", clean(line)), width), theme.quiet()))),
            Block::Rule => lines.push(Line::styled(format!("{indent}---"), theme.quiet())),
            Block::Quote(inside) => self::blocks(inside, lines, theme, width, &format!("{indent}│ ")),
            Block::Table(rows) => {
                for row in rows {
                    let cells = row.iter().map(|cell| cell.iter().map(|span| clean(&span.text)).collect::<String>()).collect::<Vec<_>>().join(" | ");
                    hanging(lines, indent, vec![Span::raw(cells)], width);
                }
            }
            Block::List(first, entries) => {
                for (index, entry) in entries.iter().enumerate() {
                    let sign = match (entry.done, first) {
                        (Some(true), _) => "✔ ".to_owned(),
                        (Some(false), _) => "○ ".into(),
                        (None, Some(first)) => format!("{}. ", first + index as u64),
                        (None, None) => "- ".into(),
                    };
                    let from = lines.len();
                    let space = format!("{indent}{}", " ".repeat(sign.chars().count()));
                    self::blocks(&entry.blocks, lines, theme, width, &space);
                    // The sign takes the place of the indent of its first line.
                    match lines.get_mut(from).and_then(|line| line.spans.first_mut()) {
                        Some(span) if span.content.starts_with(&space) => span.content = format!("{indent}{sign}{}", &span.content[space.len()..]).into(),
                        _ => lines.push(Line::raw(format!("{indent}{sign}"))),
                    }
                }
            }
        }
    }
}

fn spans(words: &[Words], base: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for word in words {
        let mut style = base;
        for (is, modifier) in [
            (word.style.strong, Modifier::BOLD),
            (word.style.emphasis, Modifier::ITALIC),
            (word.style.struck, Modifier::CROSSED_OUT),
            (word.style.code, Modifier::BOLD),
            (word.link.is_some(), Modifier::UNDERLINED),
        ] {
            if is {
                style = style.add_modifier(modifier);
            }
        }
        // Line breaks inside a paragraph are the author's.
        spans.push(Span::styled(word.text.split('\n').map(clean).collect::<Vec<_>>().join("\n"), style));
        if let Some(target) = word.link.as_ref().filter(|target| **target != word.text) {
            spans.push(Span::raw(format!(" ({})", clean(target))));
        }
    }
    spans
}

/// Text from others can hold signs that steer a terminal or turn the direction of reading. They are shown as a space or left out.
pub fn clean(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    text.chars().filter(|c| !turns(*c)).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// Cut to a width in columns, with a sign that something is missing.
pub fn fit(text: &str, width: usize) -> String {
    if Span::raw(text).width() <= width {
        return text.to_owned();
    }
    let (mut out, mut used) = (String::new(), 0);
    for c in text.chars() {
        let wide = Span::raw(c.to_string()).width();
        if used + wide + 1 > width {
            break;
        }
        out.push(c);
        used += wide;
    }
    out + "…"
}

/// One text at each end. The right one is short and stays whole unless it would take more than half.
pub fn two(left: &str, right: &str, width: usize) -> String {
    let right = fit(right, width / 2);
    let taken = Span::raw(right.as_str()).width();
    let left = fit(left, if taken == 0 { width } else { width.saturating_sub(taken + 2) });
    let gap = width.saturating_sub(Span::raw(left.as_str()).width() + taken);
    format!("{left}{}{right}", " ".repeat(gap))
}

/// The first line begins with `sign`, the others below its text.
pub fn hanging(lines: &mut Vec<Line<'static>>, sign: &str, spans: Vec<Span<'static>>, width: usize) {
    let taken = Span::raw(sign).width();
    let quote = sign.contains('│');
    for (index, mut line) in wrap(spans, width.saturating_sub(taken).max(10)).into_iter().enumerate() {
        let before = if index == 0 || quote { sign.to_owned() } else { " ".repeat(taken) };
        if !before.is_empty() {
            line.spans.insert(0, Span::raw(before));
        }
        lines.push(line);
    }
}

/// Breaks between words, and inside one only if it is longer than a line.
pub fn wrap(spans: Vec<Span<'static>>, width: usize) -> Vec<Line<'static>> {
    let width = width.max(1);
    let (mut lines, mut line, mut used) = (Vec::new(), Line::default(), 0);
    for span in spans {
        for (index, part) in span.content.split('\n').enumerate() {
            if index > 0 {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            for word in part.split_inclusive(' ') {
                let wide = Span::raw(word.trim_end().to_owned()).width();
                if used > 0 && used + wide > width {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }
                let mut rest = word.to_owned();
                while Span::raw(rest.trim_end().to_owned()).width() > width {
                    let (mut head, mut taken) = (String::new(), 0);
                    for c in rest.chars() {
                        taken += Span::raw(c.to_string()).width();
                        if taken > width && !head.is_empty() {
                            break;
                        }
                        head.push(c);
                    }
                    rest = rest.split_off(head.len());
                    lines.push(Line::from(Span::styled(head, span.style)));
                }
                used += Span::raw(rest.clone()).width();
                match line.spans.last_mut().filter(|last| last.style == span.style) {
                    Some(last) => last.content.to_mut().push_str(&rest),
                    None => line.spans.push(Span::styled(rest, span.style)),
                }
            }
        }
    }
    if !line.spans.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}
