//! Curves and a calendar out of letters. A curve has two points beside and four above each other in every letter.
use super::Theme;
use ratatui::{
    style::Style,
    text::{Line, Span},
};

pub struct Curve {
    pub values: Vec<usize>,
    pub style: Style,
    /// Down to the bottom, so that two of them can be told apart without colors.
    pub filled: bool,
}

/// The highest value and 0 stand at the left. All curves have the same scale, and a later one is drawn over those before it.
pub fn curves(curves: &[Curve], theme: Theme, width: usize, height: usize) -> Vec<Line<'static>> {
    let most = curves.iter().flat_map(|curve| &curve.values).copied().max().unwrap_or_default().max(1);
    let label = most.to_string().len();
    let (wide, tall) = (width.saturating_sub(label + 1).max(1), height * 4);
    let mut cells = vec![vec![(0_u32, Style::new()); wide]; height];
    for curve in curves.iter().filter(|curve| !curve.values.is_empty()) {
        let last = curve.values.len() - 1;
        // Of several days in one point the last one counts. Between two days it is a straight line.
        let level = |x: usize| {
            let (at, points) = (x * last, (wide * 2 - 1).max(1));
            let (day, rest) = (at / points, at % points);
            let (from, to) = (curve.values[day], curve.values[(day + 1).min(last)]);
            (from * (points - rest) + to * rest) * (tall - 1) / (most * points)
        };
        for x in 0..wide * 2 {
            let (now, before) = (level(x), level(x.saturating_sub(1)));
            // A steep part is drawn as a line, or the curve would fall apart.
            let (low, high) = if curve.filled { (0, now) } else { (now.min(before + usize::from(now > before)), now.max(before.saturating_sub(1))) };
            // None at all is no area, and a line of it would look like some.
            for y in (low..=high).filter(|_| !curve.filled || now > 0) {
                let down = tall - 1 - y;
                let cell = &mut cells[down / 4][x / 2];
                let dot = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]][down % 4][x % 2];
                *cell = (cell.0 | dot, curve.style);
            }
        }
    }
    let line = |(y, row): (usize, Vec<(u32, Style)>)| {
        let name = if y == 0 { most.to_string() } else { String::from(if y + 1 == height { "0" } else { "" }) };
        let mut spans = vec![Span::styled(format!("{name:>label$} "), theme.quiet())];
        let sign = |dots: u32| if dots == 0 { ' ' } else { char::from_u32(0x2800 + dots).unwrap_or(' ') };
        spans.extend(row.into_iter().map(|(dots, style)| Span::styled(sign(dots).to_string(), style)));
        Line::from(spans)
    };
    cells.into_iter().enumerate().map(line).collect()
}

/// Seven rows from Monday to Sunday, the present week at the right. `weekday` is today, 0 for Monday.
pub fn calendar(days: &[usize], weekday: usize, theme: Theme, width: usize) -> Vec<Line<'static>> {
    const SHADES: [&str; 4] = ["░", "▒", "▓", "█"];
    let weeks = (width.saturating_sub(4) / 2).min(days.len() / 7);
    let most = days.iter().copied().max().unwrap_or_default();
    let row = |day: usize| {
        let name = ["Mon", "", "Wed", "", "Fri", "", "Sun"][day];
        let mut spans = vec![Span::styled(format!("{name:4}"), theme.quiet())];
        for week in (0..weeks).rev() {
            // The rest of this week is still to come.
            let count = (week * 7 + weekday).checked_sub(day).and_then(|ago| days.len().checked_sub(ago + 1)).map(|at| days[at]);
            spans.push(match count {
                None => Span::raw("  "),
                Some(0) => Span::styled("· ", theme.quiet()),
                Some(count) => Span::styled(format!("{} ", SHADES[(count * 4).div_ceil(most).clamp(1, 4) - 1]), theme.accent()),
            });
        }
        Line::from(spans)
    };
    (0..7).map(row).collect()
}
