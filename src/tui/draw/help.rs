//! All keys of the table, by the place where they work.
use super::Theme;
use crate::tui::{
    keys::{self, Act, Place},
    page,
};
use ratatui::text::{Line, Span};

const MOUSE: [(&str, &str); 6] = [
    ("click", "chooses, and once more on the same row opens it"),
    ("", "also tabs, keys, fields of the search, choices and facts of an issue"),
    ("Ctrl-click", "selects several. Alt where the terminal keeps Ctrl"),
    ("wheel", "goes on in what is under the pointer"),
    ("drag", "takes a card of the board into another column"),
    ("Shift-drag", "selects text. In Terminal Fn, in iTerm Option"),
];

pub(super) fn help(theme: Theme, editor: &str) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let words = |binding: &keys::Binding| match binding.act {
        Act::Editor if !editor.is_empty() => format!("{} in {}", binding.words, page::clean(editor)),
        _ => binding.words.to_owned(),
    };
    // What a board has in common with a list is said once.
    let of = |place: Place| keys::at(place).filter(move |binding| place != Place::Board || !binding.at.contains(&Place::List));
    let signs = keys::PLACES.iter().flat_map(|(place, _)| of(*place)).map(|binding| binding.sign).chain(MOUSE.map(|(sign, _)| sign));
    let widest = signs.map(|sign| Span::raw(sign).width()).max().unwrap_or_default();
    let line = |sign: &str, words: String| {
        let space = " ".repeat(widest + 2 - Span::raw(sign.to_owned()).width());
        Line::from(vec![Span::styled(format!("  {sign}{space}"), theme.heading()), Span::raw(words)])
    };
    for (place, title) in keys::PLACES {
        lines.push(Line::styled(title, theme.title()));
        lines.extend(of(place).map(|binding| line(binding.sign, words(binding))));
        lines.push(Line::default());
    }
    lines.push(Line::styled("With the mouse", theme.title()));
    lines.extend(MOUSE.map(|(sign, words)| line(sign, words.into())));
    lines.push(Line::default());
    lines.push(Line::raw("Everything you can do here is a command too: trk --help"));
    lines
}
