//! One issue in one line of a list, and as a card of the board. The title comes first: what matters least goes first where there is no room (UI-32).
use super::{
    app::Shown,
    cells::{Cells, mark},
    draw::Theme,
    page::{clean, fit},
};
use crate::work::{By, Row};
use ratatui::text::Span;

/// What a title keeps before a row says where the issue stands, and before it says more than that.
const TITLE: usize = 16;
const ROOMY: usize = 24;
const LABELS: usize = 18;

fn wide(text: &str) -> usize {
    Span::raw(text).width()
}

/// How wide each column is, the same for all rows of a list. 0 leaves it out.
pub struct Columns {
    name: usize,
    labels: usize,
    progress: usize,
    due: usize,
    standing: usize,
}

impl Columns {
    pub fn of<'a>(shown: &Shown, rows: impl Iterator<Item = (&'a Row, &'a By)>, width: usize) -> Self {
        let mut most = Self { name: 0, labels: 0, progress: 0, due: 0, standing: 0 };
        for (row, by) in rows {
            let cells = Cells::of(shown, row, by);
            most.name = most.name.max(wide(&shown.tracker.name(row.issue.number)));
            most.labels = most.labels.max(wide(&cells.labels).min(LABELS));
            most.progress = most.progress.max(wide(&cells.progress));
            most.due = most.due.max(wide(&cells.due));
            most.standing = most.standing.max(wide(&cells.standing));
        }
        // After the name come its mark and a space.
        let mut room = width.saturating_sub(most.name + 2);
        let has_room = room.saturating_sub(TITLE + 2).min(width / 2);
        // A few letters of a longer text would say nothing.
        most.standing = if most.standing > has_room && has_room < 6 { 0 } else { most.standing.min(has_room) };
        room = room.saturating_sub(most.standing + 2);
        // A date that is over is worth more than the end of a title, and what comes after a column that has no room has none either.
        for (column, title) in [(&mut most.due, TITLE), (&mut most.progress, ROOMY), (&mut most.labels, ROOMY)] {
            if *column > 0 && room >= title + *column + 2 {
                room -= *column + 2;
            } else if *column > 0 {
                (*column, room) = (0, 0);
            }
        }
        most
    }

    /// The row without what marks it as chosen.
    pub fn line(&self, shown: &Shown, row: &Row, by: &By, theme: Theme, width: usize) -> Vec<Span<'static>> {
        let cells = Cells::of(shown, row, by);
        let late = if cells.is_late { theme.alarm() } else { theme.quiet() };
        let columns = [
            (self.labels, &cells.labels, theme.quiet()),
            (self.progress, &cells.progress, theme.quiet()),
            (self.due, &cells.due, late),
            (self.standing, &cells.standing, if cells.is_next { theme.good() } else { ratatui::style::Style::new() }),
        ];
        let right: Vec<Span> = columns
            .into_iter()
            .filter(|(width, ..)| *width > 0)
            .map(|(width, text, style)| Span::styled(format!("  {}{}", " ".repeat(width.saturating_sub(wide(text))), fit(text, width)), style))
            // A title may use the columns that its row leaves empty.
            .skip_while(|span| span.content.trim().is_empty())
            .collect();
        let name = shown.tracker.name(row.issue.number);
        let mut line = vec![Span::raw(format!("{name}{}", " ".repeat(self.name.saturating_sub(wide(&name)))))];
        line.push(Span::styled(mark(row.issue.priority).to_string(), if row.issue.priority == 1 { theme.alarm() } else { theme.title() }));
        let taken: usize = line.iter().chain(&right).map(Span::width).sum::<usize>() + 1;
        let title = fit(&clean(&row.issue.title), width.saturating_sub(taken));
        line.push(Span::raw(format!(" {title}{}", " ".repeat(width.saturating_sub(taken + wide(&title))))));
        line.extend(right);
        line
    }
}

/// A card of the board: the title in up to two lines, and below it where the issue stands with what else is worth knowing.
pub fn card(shown: &Shown, row: &Row, by: &By, width: usize) -> (Vec<String>, String) {
    const INDENT: usize = 4;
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
    let cells = Cells::of(shown, row, by);
    let parts = [cells.standing, cells.due, cells.progress, cells.labels].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>();
    (title, format!("{}{}", " ".repeat(INDENT), parts.join(" · ")))
}
