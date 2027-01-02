//! The list of all keys, by the place where they work. What does nothing now is dim and says why.
use super::{Theme, boxes::Asked, searched};
use crate::tui::{
    app::{KeyLine, Spot},
    decide::Dialog,
    keys::{KEYS, PLACES},
    page,
};
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use tui_input::Input;

const MOUSE: [(&str, &str); 7] = [
    ("click", "chooses, and once more on the same row opens it"),
    ("", "also tabs, keys, fields of the search, choices and facts of an issue"),
    ("Ctrl-click", "selects several. Alt where the terminal keeps Ctrl"),
    ("wheel", "goes on in what is under the pointer"),
    ("drag", "takes a card of the board into another column"),
    ("", "and scrolls with the bar in a frame"),
    ("Shift-drag", "selects text. In Terminal Fn, in iTerm Option"),
];

pub(super) fn help(dialog: &Dialog, (known, narrow, row): (&[KeyLine], &Input, usize), theme: Theme, width: usize) -> Asked {
    let wide = |text: &str| Span::raw(text).width();
    let widest = KEYS.iter().map(|binding| wide(binding.sign)).max().unwrap_or_default() + 2;
    let mut asked = Asked { title: searched("All keys", narrow.value()), ..Asked::default() };
    let searches = !narrow.value().trim().is_empty();
    let mut place = None;
    for (index, at) in dialog.visible().into_iter().enumerate() {
        let (line, sign) = (&known[at], KEYS[known[at].binding].sign);
        // What is found is in the order of the search.
        if !searches && place.replace(line.place) != Some(line.place) {
            let title = PLACES.iter().find(|(place, _)| *place == line.place).map_or("", |(_, title)| title);
            if index > 0 {
                asked.lines.push(Line::default());
            }
            asked.lines.push(Line::styled(title, theme.title()));
        }
        if index == row {
            asked.place = asked.lines.len();
        }
        let quiet = if line.why.is_some() { theme.quiet() } else { Style::new() };
        let words = line.words.strip_prefix(sign).unwrap_or(&line.words).trim_start().to_owned();
        let key = Span::styled(format!("{} {sign}{}", if index == row { ">" } else { " " }, " ".repeat(widest - wide(sign))), theme.heading().patch(quiet));
        let why = line.why.as_deref().filter(|_| searches || index == row || place == known.first().map(|first| first.place)).unwrap_or_default();
        // What the key does matters more than why it cannot.
        let room = width.saturating_sub(widest + wide(&words) + 4);
        let why = if room < 12 { String::new() } else { page::fit(why, room) };
        let text = Line::from(page::ends(vec![key, Span::styled(words, quiet)], vec![Span::styled(why, theme.quiet())], width));
        asked.spots.push((asked.lines.len(), 0, Spot::Choice(index)));
        asked.lines.push(if index == row { page::plain(&text, theme.chosen()) } else { text });
    }
    if asked.lines.is_empty() {
        asked.lines.push(Line::styled("  nothing contains that", theme.quiet()));
    }
    if !searches {
        asked.lines.extend([Line::default(), Line::styled("With the mouse", theme.title())]);
        let line = |(sign, words): (&'static str, &'static str)| {
            Line::from(vec![Span::styled(format!("  {sign}{}", " ".repeat(widest - wide(sign))), theme.heading()), Span::raw(words)])
        };
        asked.lines.extend(MOUSE.map(line));
        asked.lines.extend([Line::default(), Line::raw("Everything you can do here is a command too: trk --help")]);
    }
    asked
}
