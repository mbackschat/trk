//! A table of Markdown in a width: each column is as wide as it needs, and where there is no room the widest give way first.
use super::{
    draw::Theme,
    page::{spans, wrap},
};
use crate::work::Span as Words;
use ratatui::{
    style::Style,
    text::{Line, Span},
};

const GAP: usize = 2;
/// A narrower column would be a stack of syllables.
const LEAST: usize = 8;

fn wide(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

/// The first row is the head. None if the columns have no room beside each other.
pub fn table(rows: &[Vec<Vec<Words>>], theme: Theme, width: usize) -> Option<Vec<Line<'static>>> {
    let style = |row: usize| if row == 0 { theme.title() } else { Style::new() };
    let rows: Vec<Vec<Vec<Span>>> = rows.iter().enumerate().map(|(at, row)| row.iter().map(|cell| spans(cell, style(at))).collect()).collect();
    let columns = rows.iter().map(Vec::len).max().filter(|columns| *columns > 0)?;
    let room = width.checked_sub(GAP * (columns - 1))?;
    let needs = |column: usize| rows.iter().filter_map(|row| row.get(column)).map(|cell| wide(cell)).max().unwrap_or_default();
    let mut widths: Vec<usize> = (0..columns).map(|column| needs(column).clamp(1, room.max(1))).collect();
    while widths.iter().sum::<usize>() > room {
        let widest = widths.iter_mut().max().filter(|widest| **widest > LEAST)?;
        *widest -= 1;
    }
    let mut lines = Vec::new();
    for (at, row) in rows.into_iter().enumerate() {
        let mut cells: Vec<_> = row.into_iter().zip(&widths).map(|(cell, width)| wrap(cell, *width).into_iter()).collect();
        for _ in 0..cells.iter().map(ExactSizeIterator::len).max().unwrap_or_default() {
            let mut line = Vec::new();
            let mut space = 0;
            for (cell, width) in cells.iter_mut().zip(&widths) {
                let words = cell.next().unwrap_or_default().spans;
                line.push(Span::raw(" ".repeat(space)));
                space = (width + GAP).saturating_sub(wide(&words));
                line.extend(words);
            }
            lines.push(Line::from(line));
        }
        if at == 0 {
            let rule: Vec<String> = widths.iter().map(|width| "─".repeat(*width)).collect();
            lines.push(Line::styled(rule.join(&" ".repeat(GAP)), theme.quiet()));
        }
    }
    Some(lines)
}
