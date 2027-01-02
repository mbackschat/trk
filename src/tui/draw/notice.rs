//! What has just arrived, in the line of the frame that is drawn anyway, so that it costs no line (UI-65).
use super::{Theme, page};
use crate::tui::app::App;
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
};

/// In this part of the line. With a box over the screen only if that leaves it free.
pub(super) fn notice(frame: &mut Frame, app: &mut App, theme: Theme, place: Rect, is_covered: bool) {
    /// Less says nothing.
    const LEAST: u16 = 16;
    let words = fitting(&app.notices.now(), usize::from(place.width).saturating_sub(4));
    if words.is_empty() || place.width < LEAST {
        return;
    }
    let line = Line::from(vec![Span::styled(" · ", theme.accent()), Span::styled(words, theme.heading()), Span::raw(" ")]);
    let place = Rect { width: (line.width() as u16).min(place.width), ..place };
    if is_covered && !place.positions().all(|at| matches!(frame.buffer_mut()[at].symbol(), "─" | "━")) {
        return;
    }
    frame.render_widget(ratatui::widgets::Clear, place);
    frame.render_widget(Paragraph::new(line), place);
    app.notices.is_drawn = true;
}

/// As many as have room, and how many there are besides.
fn fitting(parts: &[&str], width: usize) -> String {
    let wide = |text: &str| Span::raw(text).width();
    let with = |count: usize| {
        let rest = parts.len() - count;
        let words = page::clean(&parts[..count].join(" · "));
        if rest == 0 { words } else { format!("{words} · {rest} more") }
    };
    let fits = (1..=parts.len()).rev().map(with).find(|words| wide(words) <= width);
    fits.or_else(|| parts.first().map(|first| page::fit(&page::clean(first), width))).unwrap_or_default()
}
