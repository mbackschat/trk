//! Whether there is more than what is seen: as a bar in the frame, and in words where there is no frame.
use super::Theme;
use crate::tui::app::{App, Bar, Spot};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Span,
    widgets::Paragraph,
};

/// Where nobody has a place in it.
pub(super) const MORE: &str = "more";

/// In the right line of this frame, as long in proportion as what is seen. Returns whether there is one.
pub(super) fn bar(frame: &mut Frame, app: &App, theme: Theme, area: Rect, bar: Bar, active: bool) -> bool {
    let line = Rect { x: area.right().saturating_sub(1), y: area.y + 1, width: 1, height: area.height.saturating_sub(2) };
    let Some((top, long)) = bar.stands(line.height.into()) else { return false };
    let style = if active { theme.accent() } else { theme.quiet() };
    for place in (Rect { y: line.y + top as u16, height: long as u16, ..line }).positions() {
        // The Terminal of macOS leaves gaps between blocks that stand above each other, but fills the background of a cell (UI-64).
        frame.buffer_mut()[place].set_symbol(" ").set_style(style.add_modifier(Modifier::REVERSED));
    }
    app.spot(line, Spot::Bar(bar));
    true
}

/// Whether there is something above and below what is seen, and where one is, in the edge that ends here. A list that ends at the edge looks
/// complete otherwise.
pub(super) fn more(frame: &mut Frame, theme: Theme, end: (u16, u16), hidden: (bool, bool), place: &str) {
    let arrows = match hidden {
        (false, false) => return,
        (true, false) => "↑",
        (false, true) => "↓",
        (true, true) => "↑↓",
    };
    say(frame, theme, end, format!("{arrows} {place}").trim_end());
}

/// Words in the edge that ends here.
pub(super) fn say(frame: &mut Frame, theme: Theme, (right, y): (u16, u16), words: &str) {
    if words.is_empty() {
        return;
    }
    let words = format!(" {words} ");
    let width = Span::raw(words.as_str()).width() as u16;
    let place = Rect { x: right.saturating_sub(width), y, width, height: 1 };
    frame.render_widget(Paragraph::new(words).style(Style::reset().patch(theme.title())), place);
}
