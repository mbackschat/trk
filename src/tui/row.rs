//! One issue in one line of a list, and as a card of the board. The title comes first: what matters least goes first where there is no room (UI-32).
use super::{
    app::Shown,
    cells::{Cells, mark},
    draw::{FOLDED, OPENED, Theme},
    page::{self, clean, fit},
};
use crate::work::{By, Row};
use ratatui::{
    style::Style,
    text::{Line, Span},
};

/// What a title keeps before a row says where the issue stands, and before it says more than that.
const TITLE: usize = 16;
const ROOMY: usize = 20;
const LABELS: usize = 18;
/// From here on a row begins with the sign of its stage.
const SIGNS: usize = 56;

fn wide(text: &str) -> usize {
    Span::raw(text).width()
}

/// How deep each row stands below its parent. 0 if that is not directly above it, as in a list with an order of its own.
pub fn depths<'a>(rows: impl Iterator<Item = &'a Row>) -> Vec<usize> {
    let mut above: Vec<u64> = Vec::new();
    let depth = |row: &Row| {
        while above.last().is_some_and(|last| row.issue.parent != Some(*last)) {
            above.pop();
        }
        above.push(row.issue.number);
        above.len() - 1
    };
    rows.map(depth).collect()
}

/// The lines that lead from a parent to its parts, for each row: one for its first line and one for what wraps below it. From the third level
/// on they stay where they are, because a title needs the room.
pub fn leads(depths: &[usize]) -> Vec<(String, String)> {
    const DEEPEST: usize = 2;
    // Whether another part of the same parent follows.
    let goes_on = |at: usize, level: usize| depths[at + 1..].iter().map(|depth| (*depth).min(DEEPEST)).find(|depth| *depth <= level) == Some(level);
    let lines = |(at, depth): (usize, &usize)| {
        let own = (*depth).min(DEEPEST);
        let before: String = (1..own).map(|level| if goes_on(at, level) { "│ " } else { "  " }).collect();
        match (own, own > 0 && goes_on(at, own)) {
            (0, _) => (String::new(), String::new()),
            (_, true) => (format!("{before}├ "), format!("{before}│ ")),
            (_, false) => (format!("{before}└ "), format!("{before}  ")),
        }
    };
    depths.iter().enumerate().map(lines).collect()
}

/// What stands before a row of a list with families: the line to it, and the sign that folds and opens its parts if it has any. Those parts stand
/// below that sign.
pub fn opener(lead: &str, folded: Option<bool>) -> String {
    match folded {
        Some(folded) => format!("{lead}{}", if folded { FOLDED } else { OPENED }),
        None if lead.is_empty() => "  ".into(),
        None => format!("{}── ", lead.trim_end()),
    }
}

/// How wide each column is, the same for all rows of a list. 0 leaves it out.
pub struct Columns {
    sign: usize,
    name: usize,
    labels: usize,
    awaited: usize,
    progress: usize,
    due: usize,
    standing: usize,
}

/// Why a row is among those found if its title does not say it. Whoever searches a number sees that.
pub fn beyond(shown: &Shown, row: &Row) -> Option<&'static str> {
    const WORDS: &str = "in the text";
    let (title, name) = (clean(&row.issue.title).to_lowercase(), shown.tracker.name(row.issue.number).to_lowercase());
    let says = |word: &String| title.contains(word) || name.ends_with(word.as_str());
    (!shown.words.is_empty() && !shown.words.iter().any(says)).then_some(WORDS)
}

impl Columns {
    pub fn of<'a>(shown: &Shown, rows: impl Iterator<Item = (&'a Row, &'a By)>, width: usize) -> Self {
        let mut most = Self { sign: if width < SIGNS { 0 } else { 2 }, name: 0, labels: 0, awaited: 0, progress: 0, due: 0, standing: 0 };
        for (row, by) in rows {
            let cells = Cells::of(shown, row, by);
            most.name = most.name.max(wide(&shown.tracker.name(row.issue.number)));
            most.labels = most.labels.max(wide(&cells.labels).min(LABELS));
            most.awaited = most.awaited.max(wide(&cells.awaited));
            most.progress = most.progress.max(wide(&cells.progress));
            most.due = most.due.max(wide(&cells.due));
            most.standing = most.standing.max(wide(&cells.standing));
        }
        // After the name come its mark and a space.
        let mut room = width.saturating_sub(most.sign + most.name + 2);
        let has_room = room.saturating_sub(TITLE + 2).min(width / 2);
        // A few letters of a longer text would say nothing.
        most.standing = if most.standing > has_room && has_room < 6 { 0 } else { most.standing.min(has_room) };
        room = room.saturating_sub(most.standing + 2);
        // A date that is over is worth more than the end of a title, and what comes after a column that has no room has none either.
        for (column, title) in [(&mut most.due, TITLE), (&mut most.progress, TITLE), (&mut most.awaited, ROOMY), (&mut most.labels, ROOMY)] {
            if *column > 0 && room >= title + *column + 2 {
                room -= *column + 2;
            } else if *column > 0 {
                (*column, room) = (0, 0);
            }
        }
        most
    }

    /// The row without what marks it as chosen, and how many of its parts are folded.
    pub fn line(&self, shown: &Shown, (row, folded): (&Row, usize), by: &By, theme: Theme, width: usize) -> Vec<Span<'static>> {
        let cells = Cells::of(shown, row, by);
        let late = if cells.is_late { theme.alarm() } else { theme.quiet() };
        let standing = theme.stage(cells.stage);
        let columns = [
            (self.labels, &cells.labels, theme.place()),
            (self.awaited, &cells.awaited, theme.quiet()),
            (self.progress, &cells.progress, if cells.is_complete { theme.good() } else { Style::new() }),
            (self.due, &cells.due, late),
            (self.standing, &cells.standing, if cells.is_next { standing.patch(theme.title()) } else { standing }),
        ];
        let mut right: Vec<Span> = columns
            .into_iter()
            .filter(|(width, ..)| *width > 0)
            .map(|(width, text, style)| Span::styled(format!("  {}{}", " ".repeat(width.saturating_sub(wide(text))), fit(text, width)), style))
            // A title may use the columns that its row leaves empty.
            .skip_while(|span| span.content.trim().is_empty())
            .collect();
        // That holds for the space before a short word too.
        if let Some(first) = right.first_mut() {
            first.content = format!("  {}", first.content.trim_start()).into();
        }
        let name = shown.tracker.name(row.issue.number);
        let mut line = if self.sign == 0 { Vec::new() } else { vec![Span::styled(format!("{} ", cells.stage.sign()), standing)] };
        line.push(Span::raw(format!("{name}{}", " ".repeat(self.name.saturating_sub(wide(&name))))));
        line.push(Span::styled(mark(row.issue.priority).to_string(), theme.priority(row.issue.priority)));
        let taken: usize = line.iter().chain(&right).map(Span::width).sum::<usize>() + 1;
        let room = width.saturating_sub(taken);
        let folded = (folded > 0).then(|| format!("{folded} folded"));
        let more: String = beyond(shown, row).map(str::to_owned).into_iter().chain(folded).map(|words| format!(" · {words}")).collect();
        let title = clean(&row.issue.title);
        let beyond = if room >= wide(&title).min(TITLE) + wide(&more) { more } else { String::new() };
        let title = fit(&title, room - wide(&beyond));
        let space = " ".repeat(room - wide(&beyond) - wide(&title));
        line.push(Span::raw(" "));
        line.extend(page::mark(vec![Span::raw(title)], &shown.words));
        line.extend([Span::styled(beyond, theme.quiet()), Span::raw(space)]);
        line.extend(right);
        line
    }
}

/// A card of the board: the title in up to two lines, and below it where the issue stands with what else is worth knowing.
pub fn card(shown: &Shown, row: &Row, by: &By, (lead, below): &(String, String), theme: Theme, width: usize) -> (Vec<Line<'static>>, Line<'static>) {
    const INDENT: usize = 4;
    let width = width.saturating_sub(wide(lead));
    let words = format!("{}{} {}", shown.tracker.name(row.issue.number), mark(row.issue.priority), clean(&row.issue.title));
    let mut title = Vec::new();
    // Two characters are for the sign of the chosen card.
    let first = width.saturating_sub(2);
    if wide(&words) <= first {
        title.push(words);
    } else {
        let mut used = 0;
        let cut = words.char_indices().find(|(_, c)| {
            used += wide(c.encode_utf8(&mut [0; 4]));
            used > first
        });
        let cut = cut.map_or(words.len(), |(at, _)| at);
        // Between words, if that leaves something of the title in the first line.
        let name = words.find(' ').unwrap_or_default();
        let cut = words[..cut].rfind(' ').filter(|at| *at > name + 2).unwrap_or(cut);
        title.push(words[..cut].trim_end().to_owned());
        title.push(format!("{}{}", " ".repeat(INDENT - 2), fit(words[cut..].trim_start(), width.saturating_sub(INDENT))));
    }
    let name = shown.tracker.name(row.issue.number).len();
    let title = title.into_iter().enumerate().map(|(index, text)| {
        // The mark is one character behind the name, unless there was no room even for that.
        let end = text.char_indices().nth(name + 1).map(|(at, _)| at).filter(|_| index == 0);
        let start = Span::styled(if index == 0 { lead } else { below }.clone(), theme.quiet());
        let Some(end) = end else { return Line::from(vec![start, Span::raw(text)]) };
        let mark = Span::styled(text[name..end].to_owned(), theme.priority(row.issue.priority));
        Line::from(vec![start, Span::raw(text[..name].to_owned()), mark, Span::raw(text[end..].to_owned())])
    });
    let cells = Cells::of(shown, row, by);
    let parent = row.issue.parent.filter(|_| lead.is_empty()).map(|parent| format!("part of {}", shown.tracker.name(parent))).unwrap_or_default();
    let quiet = theme.quiet();
    let beyond = beyond(shown, row).unwrap_or_default().to_owned();
    let mut parts = [
        (beyond, quiet),
        (cells.standing, theme.stage(cells.stage)),
        (cells.due, if cells.is_late { theme.alarm() } else { quiet }),
        (cells.progress, if cells.is_complete { theme.good() } else { Style::new() }),
        (cells.awaited, quiet),
        (parent, quiet),
        (cells.labels, theme.place()),
    ];
    // The column says already who has to do something.
    if cells.is_late {
        parts.swap(1, 2);
    }
    let mut more = Line::default();
    for (words, style) in parts.into_iter().filter(|(words, _)| !words.is_empty()) {
        let before = if more.spans.is_empty() { format!("{below}{}", " ".repeat(INDENT)) } else { " · ".into() };
        // Half a word says nothing.
        if !more.spans.is_empty() && more.width() + wide(&before) + wide(&words) > width + wide(lead) {
            continue;
        }
        more.spans.extend([Span::styled(before, quiet), Span::styled(words, style)]);
    }
    (title.collect(), more)
}
