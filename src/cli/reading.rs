//! What a person at a terminal reads, in parts with a heading each, `docs/specs/cli.md#for-a-person-at-a-terminal`. An agent, a pipe or a file gets the short form of [`show`].
use super::{edit, markdown, show};
use crate::{
    rules::{self, Edge, Issue, Tracker},
    tui::{Theme, page},
    work,
};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

/// Longer lines are hard to read, however wide the window is.
const WIDEST: usize = 100;
const INDENT: &str = "  ";

pub struct Reader {
    theme: Theme,
    width: usize,
    /// Not in a terminal that shows such signs as text.
    styled: bool,
}

/// What is known about an issue besides itself.
pub struct Around<'a> {
    pub children: &'a [Issue],
    /// One of a batch, which has other common points.
    pub part: bool,
    /// Issues that have to do with it by their own record: words with a number, and the title.
    pub others: Vec<(String, String)>,
    /// Who works on it, or nothing.
    pub holder: String,
}

impl Reader {
    /// None if nobody reads this at a terminal.
    pub fn here() -> Option<Self> {
        if !edit::is_person(None) {
            return None;
        }
        // A mistake in the settings is no reason to keep back what was asked for.
        let theme = super::screen::colors().unwrap_or_default();
        let styled = std::env::var_os("TERM").is_some_and(|term| term != "dumb");
        Some(Self { theme, width: width(), styled })
    }

    pub fn issue(&self, tracker: &Tracker, issue: &Issue, around: &Around, history: bool, others: impl Fn(u64) -> Option<Issue>) -> String {
        let theme = self.theme;
        let mut lines = self.top(&format!("{}  {}", tracker.name(issue.number), issue.title), &markdown::facts(tracker, issue, show::Zone::Reader));
        if !issue.description.trim().is_empty() {
            self.heading(&mut lines, "Description");
            self.text(&mut lines, &issue.description);
        }
        let points = work::points(tracker, issue, around.part);
        if !points.is_empty() {
            self.heading(&mut lines, "Done when");
            for point in &points {
                let (sign, style) = if point.done { ("✔", theme.good()) } else { ("○", Style::new()) };
                let mut words = vec![Span::styled(page::clean(&point.text), style)];
                words.extend(point.exempt.as_ref().map(|why| Span::styled(format!("  (does not apply: {})", page::clean(why)), theme.quiet())));
                page::hanging(&mut lines, &format!("{INDENT}{sign} {}  ", point.mark), words, self.width);
            }
        }
        let progress = &issue.progress;
        if !progress.plan.is_empty() || !progress.next.is_empty() {
            self.heading(&mut lines, "Plan");
            for (index, step) in progress.plan.iter().enumerate() {
                self.entry(&mut lines, &format!("{INDENT}{} {}  ", if step.done { "✔" } else { "○" }, index + 1), &step.text, Style::new());
            }
            if !progress.next.is_empty() {
                self.entry(&mut lines, &format!("{INDENT}Next: "), &progress.next, Style::new());
            }
        }
        if !progress.notes.is_empty() {
            self.heading(&mut lines, "Notes");
            progress.notes.iter().for_each(|note| self.entry(&mut lines, &format!("{INDENT}- "), note, Style::new()));
        }
        if !around.holder.is_empty() {
            self.heading(&mut lines, "At work");
            self.entry(&mut lines, INDENT, &around.holder, Style::new());
        }
        let mut related = related(tracker, issue, others);
        related.extend_from_slice(&around.others);
        if !related.is_empty() {
            self.heading(&mut lines, "Relations");
            for (words, other) in &related {
                self.entry(&mut lines, &format!("{INDENT}{words}  "), other, Style::new());
            }
        }
        if !around.children.is_empty() {
            self.heading(&mut lines, "Sub-issues");
            for child in around.children {
                self.entry(&mut lines, &format!("{INDENT}{}  ", tracker.name(child.number)), &with_state(tracker, child), Style::new());
            }
        }
        for (index, question) in issue.questions().iter().enumerate() {
            let kind = if question.blocking { "stops the work" } else { "the work goes on" };
            self.heading(&mut lines, &format!("Question Q{} ({}, {kind})", index + 1, page::clean(&question.by)));
            self.asked(&mut lines, question, false);
        }
        let said = issue.said();
        if !said.is_empty() {
            self.heading(&mut lines, "Comments");
            for (index, comment) in said.iter().enumerate() {
                if index > 0 {
                    lines.push(Line::default());
                }
                self.comment(&mut lines, issue, comment);
            }
        }
        if history {
            self.heading(&mut lines, "History");
            issue.history.iter().for_each(|event| self.entry(&mut lines, &format!("{INDENT}- "), &show::event(event, show::Zone::Reader), Style::new()));
        }
        self.painted(&lines)
    }

    /// One discussion with all its texts, below the title of its issue.
    pub fn discussion(&self, tracker: &Tracker, issue: &Issue, comment: usize) -> String {
        let mut lines = self.top(&format!("{}  {}", tracker.name(issue.number), issue.title), &[("State", tracker.state_name(&issue.state).into())]);
        let said = issue.said();
        let thread = said.iter().find(|one| one.id == comment).map(|one| one.thread);
        for comment in said.iter().filter(|one| Some(one.thread) == thread) {
            lines.push(Line::default());
            self.comment(&mut lines, issue, comment);
            let texts = issue.texts_of(comment.id);
            for old in &texts[..texts.len() - 1] {
                self.entry(&mut lines, INDENT, &format!("Before, {}:", show::moment(old.at)), self.theme.quiet());
                self.text(&mut lines, &old.text);
            }
            if let Some(new) = issue.became.get(&format!("C{}", comment.id)) {
                self.entry(&mut lines, INDENT, &format!("Became {}", tracker.name(*new)), Style::new());
            }
        }
        self.painted(&lines)
    }

    /// A question with all its answers, below the issue it belongs to.
    pub fn question(&self, title: &str, about: &str, question: &rules::Question) -> String {
        let mut lines = Vec::new();
        self.entry(&mut lines, "", title, self.theme.title());
        self.entry(&mut lines, INDENT, about, self.theme.quiet());
        self.asked(&mut lines, question, true);
        lines.push(Line::default());
        self.painted(&lines)
    }

    /// A goal or a period: what is known, its text and lists with a heading each. Empty lists are left out.
    pub fn plan(&self, title: &str, facts: &[(&str, String)], text: (&str, &str), lists: &[(&str, Vec<(String, String)>)]) -> String {
        let mut lines = self.top(title, facts);
        if !text.1.trim().is_empty() {
            self.heading(&mut lines, text.0);
            self.text(&mut lines, text.1);
        }
        for (heading, rows) in lists.iter().filter(|(_, rows)| !rows.is_empty()) {
            self.heading(&mut lines, heading);
            let wide = rows.iter().map(|(name, _)| name.chars().count()).max().unwrap_or_default();
            for (name, text) in rows {
                let sign = if name.is_empty() { INDENT.to_owned() } else { format!("{INDENT}{name:wide$}  ") };
                self.entry(&mut lines, &sign, text, Style::new());
            }
        }
        self.painted(&lines)
    }

    fn top(&self, title: &str, facts: &[(&str, String)]) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        self.entry(&mut lines, "", title, self.theme.title());
        lines.push(Line::default());
        let wide = facts.iter().map(|(name, _)| name.len()).max().unwrap_or_default() + 3;
        for (name, value) in facts {
            let from = lines.len();
            self.entry(&mut lines, &format!("{:wide$}", capital(name) + ":"), value, Style::new());
            // The value is what is read.
            lines[from].spans[0].style = self.theme.quiet();
        }
        lines
    }

    fn comment(&self, lines: &mut Vec<Line<'static>>, issue: &Issue, comment: &rules::Said) {
        self.entry(lines, INDENT, &show::author(comment, show::Zone::Reader), self.theme.quiet());
        self.text(lines, comment.text);
        let given = show::reactions(issue, Some(comment.id));
        if !given.is_empty() {
            self.entry(lines, INDENT, &given, self.theme.quiet());
        }
    }

    fn asked(&self, lines: &mut Vec<Line<'static>>, question: &rules::Question, all: bool) {
        self.text(lines, &question.text);
        if question.answers.is_empty() {
            self.entry(lines, INDENT, "Nobody has answered yet", self.theme.alarm());
        }
        let first = if all { 0 } else { question.answers.len().saturating_sub(1) };
        for answer in &question.answers[first..] {
            self.entry(lines, INDENT, &format!("Answer of {}:", answer.by), self.theme.quiet());
            self.text(lines, &answer.text);
        }
    }

    fn heading(&self, lines: &mut Vec<Line<'static>>, text: &str) {
        lines.extend([Line::default(), Line::styled(format!("{text}:"), self.theme.heading())]);
    }

    /// A line that begins with `sign`. What does not fit goes on below the text.
    fn entry(&self, lines: &mut Vec<Line<'static>>, sign: &str, text: &str, style: Style) {
        page::hanging(lines, sign, vec![Span::styled(page::clean(text), style)], self.width);
    }

    fn text(&self, lines: &mut Vec<Line<'static>>, text: &str) {
        page::blocks(&work::blocks(text), lines, self.theme, self.width, INDENT);
    }

    fn painted(&self, lines: &[Line]) -> String {
        let mut out = String::new();
        for line in lines {
            let last = line.spans.len().saturating_sub(1);
            for (index, span) in line.spans.iter().enumerate() {
                // Where a line was broken a space is left, which would be copied along.
                let words = if index == last { span.content.trim_end() } else { &span.content };
                let codes = if self.styled { codes(line.style.patch(span.style)) } else { String::new() };
                if codes.is_empty() { out += words } else { out += &format!("\x1b[{codes}m{words}\x1b[0m") }
            }
            out.push('\n');
        }
        out
    }
}

/// An issue in a list for a person: its number, then title, state, priority and who works on it.
pub fn row(tracker: &Tracker, issue: &Issue) -> (String, String) {
    let priority = Some(show::priority_name(issue)).filter(|name| !name.is_empty());
    let known: Vec<_> = [Some(tracker.state_name(&issue.state)), priority, issue.assignee.as_deref()].into_iter().flatten().collect();
    (tracker.name(issue.number), format!("{}  ({})", issue.title, known.join(", ")))
}

fn capital(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// `2027-01-31, in 31 days`
pub fn due(date: &str, open: bool, today: &str) -> String {
    rules::distance(date, open, today).trim_start_matches("due ").to_owned()
}

/// How long a line for a person at this terminal can be.
pub fn width() -> usize {
    crossterm::terminal::size().map(|(columns, _)| usize::from(columns)).ok().filter(|columns| *columns > 0).unwrap_or(80).min(WIDEST)
}

fn codes(style: Style) -> String {
    let modifiers = [(Modifier::BOLD, "1"), (Modifier::DIM, "2"), (Modifier::ITALIC, "3"), (Modifier::UNDERLINED, "4"), (Modifier::CROSSED_OUT, "9")];
    let colors = [(Color::Red, "31"), (Color::Green, "32"), (Color::Cyan, "36")];
    let modifiers = modifiers.iter().filter(|(modifier, _)| style.add_modifier.contains(*modifier)).map(|(_, code)| (*code).to_owned());
    let color = match style.fg {
        Some(Color::Indexed(number)) => Some(format!("38;5;{number}")),
        other => colors.iter().find(|(color, _)| other == Some(*color)).map(|(_, code)| (*code).to_owned()),
    };
    modifiers.chain(color).collect::<Vec<_>>().join(";")
}

pub fn with_state(tracker: &Tracker, issue: &Issue) -> String {
    format!("{}  ({})", issue.title, tracker.state_name(&issue.state))
}

/// Each on a line of its own and with its title, because a number alone says nothing to a person.
fn related(tracker: &Tracker, issue: &Issue, others: impl Fn(u64) -> Option<Issue>) -> Vec<(String, String)> {
    let line = |words: &str, number: u64| {
        let other = others(number).map(|other| with_state(tracker, &other)).unwrap_or_default();
        (format!("{words} {}", tracker.name(number)), other)
    };
    let mut out: Vec<_> = issue.parent.iter().map(|n| line("part of", *n)).collect();
    out.extend(issue.blocked_by.iter().map(|n| {
        let over = others(*n).is_some_and(|other| !other.is_open());
        let (words, other) = line(if over { "was blocked by" } else { "blocked by" }, *n);
        (words, other + &show::named(tracker, issue, Edge::Waits, *n))
    }));
    out.extend(issue.related.iter().map(|n| {
        let words = tracker.edge_words(issue, Edge::Related, *n).join(" and ");
        line(if words.is_empty() { "related to" } else { &words }, *n)
    }));
    out.extend(issue.duplicate_of.iter().map(|n| line("duplicate of", *n)));
    out
}

/// Whether other common points apply, because the issue is a part of a batch.
pub fn is_part(issue: &Issue, others: impl Fn(u64) -> Option<Issue>) -> bool {
    issue.parent.and_then(others).is_some_and(|parent: rules::Issue| parent.batch)
}
