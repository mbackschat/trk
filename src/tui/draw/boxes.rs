//! What is asked and written: the boxes below the evidence, the form and the line that is typed.
use super::{Theme, searched};
use crate::tui::{
    app::{About, App, Part, Shown},
    decide::Dialog,
    page,
};
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use tui_input::Input;

/// A text of one line with its cursor, of which the part around the cursor is seen.
pub(super) fn field(input: &Input, replaces: bool, theme: Theme, room: usize) -> Vec<Span<'static>> {
    let width = |text: &str| Span::raw(text).width();
    let at = input.value().char_indices().nth(input.cursor()).map_or(input.value().len(), |(at, _)| at);
    let (before, rest) = input.value().split_at(at);
    let under: String = rest.chars().next().map_or_else(|| " ".into(), String::from);
    let mut start = 0;
    while width(&before[start..]) + width(&under) > room && start < before.len() {
        start += before[start..].chars().next().map_or(1, char::len_utf8);
    }
    let left = room.saturating_sub(width(&before[start..]) + width(&under));
    let after = page::fit(rest.get(under.len()..).unwrap_or_default(), left);
    let others = if replaces { theme.chosen() } else { Style::new() };
    vec![Span::styled(before[start..].to_owned(), others), Span::styled(under, theme.chosen()), Span::raw(after)]
}

/// A text with its cursor, and the line in which that is.
fn writing(input: &Input, theme: Theme, width: usize) -> (Vec<Line<'static>>, usize) {
    let letters: Vec<char> = input.value().chars().collect();
    let rows = page::laid(input.value(), width.saturating_sub(1));
    let here = rows.iter().rposition(|row| row.start <= input.cursor()).unwrap_or_default();
    let text = |from: usize, to: usize| letters[from..to.max(from)].iter().collect::<String>();
    let line = |(index, row): (usize, &std::ops::Range<usize>)| {
        if index != here {
            return Line::raw(text(row.start, row.end));
        }
        let at = input.cursor().min(row.end);
        let under = if at < row.end { text(at, at + 1) } else { " ".into() };
        Line::from(vec![Span::raw(text(row.start, at)), Span::styled(under, theme.chosen()), Span::raw(text((at + 1).min(row.end), row.end))])
    };
    (rows.iter().enumerate().map(line).collect(), here)
}

/// All fields of a new issue below each other. The one that has the keys shows its whole text or its choices.
fn form(app: &App, shown: &Shown, dialog: &Dialog, here: Part, theme: Theme, width: usize) -> (Vec<Line<'static>>, usize) {
    const NAMES: usize = Part::ROOM;
    let room = width.saturating_sub(NAMES);
    let corrected = app.corrects();
    let indent = || Span::raw(" ".repeat(NAMES));
    let title = match (app.form_about, corrected) {
        (About::Milestone(None), _) => "A new milestone".into(),
        (About::Milestone(Some(number)), _) => format!("Title, goal and date of M{number}"),
        (About::Issue, None) => "A new issue".into(),
        (About::Issue, Some(issue)) => format!("Title and description of {}", shown.tracker.name(issue.number)),
    };
    let called = |part: Part| match (app.form_about, part) {
        (About::Milestone(_), Part::Why) => "Goal",
        (_, Part::Why) if corrected.is_some() => "Description",
        _ => part.name(),
    };
    let hint = |part: Part| if app.form_about != About::Issue && part == Part::Why { "what is reached with it, and how that is proven" } else { part.hint() };
    let mut lines = vec![Line::styled(page::fit(&title, width), theme.heading())];
    if app.is_overtaken() {
        let words = "Somebody has changed it since you wrote this. Above is what it says now, and what you store takes its place";
        lines.extend(page::wrap(vec![Span::styled(words, theme.alarm())], width));
    }
    let mut place = 0;
    for (part, value) in app.form() {
        let name = |sign: &str, style| Span::styled(format!("{:NAMES$}", format!("{sign} {}", called(part))), style);
        if part != here {
            let value = if value.is_empty() { Span::styled(page::fit(hint(part), room), theme.quiet()) } else { Span::raw(page::fit(&value, room)) };
            lines.push(Line::from(vec![name(" ", theme.quiet()), value]));
            continue;
        }
        place = lines.len();
        match dialog {
            Dialog::Write { input, wrong, .. } => {
                let (text, cursor) = writing(input, theme, room);
                for (index, mut line) in text.into_iter().enumerate() {
                    line.spans.insert(0, if index == 0 { name(">", theme.title()) } else { indent() });
                    lines.push(line);
                }
                place += cursor;
                if let Some(why) = wrong {
                    lines.push(Line::from(vec![indent(), Span::styled(page::fit(why, room), theme.alarm())]));
                    place = lines.len() - 1;
                }
                // Below the title, before anything is stored.
                if part == Part::Title && corrected.is_none() && app.form_about == About::Issue && app.alike.0 == input.value() {
                    let known = |number: &u64| shown.issues.iter().find(|one| one.number == *number);
                    for (index, one) in app.alike.1.iter().filter_map(known).enumerate() {
                        if index == 0 {
                            lines.push(Line::from(vec![indent(), Span::styled(page::fit("Perhaps it is there already:", room), theme.quiet())]));
                        }
                        let closed = if one.open { "" } else { " (closed)" };
                        let words = format!("{} {}{closed}", shown.tracker.name(one.number), page::clean(&one.title));
                        lines.push(Line::from(vec![indent(), Span::raw(page::fit(&words, room))]));
                    }
                }
            }
            Dialog::Choose { narrow, row, .. } | Dialog::Check { narrow, row, .. } => {
                let words = |at: usize| match dialog {
                    Dialog::Choose { choices, .. } => choices[at].words.clone(),
                    Dialog::Check { checks, .. } => format!("{} {}", if checks[at].now == Some(true) { "✔" } else { "○" }, checks[at].words),
                    _ => String::new(),
                };
                let found = dialog.visible();
                let typed = if narrow.value().is_empty() { String::new() } else { format!("  ({})", page::clean(narrow.value())) };
                let none = if found.is_empty() { "nothing contains that" } else { "" };
                for (index, at) in found.into_iter().enumerate() {
                    let sign = if index == 0 { name(">", theme.title()) } else { indent() };
                    let chosen = index == *row;
                    let more = if index == 0 { typed.as_str() } else { "" };
                    if chosen {
                        place = lines.len();
                    }
                    lines.push(Line::from(vec![
                        sign,
                        Span::styled(page::fit(&page::clean(&words(at)), room), if chosen { theme.chosen() } else { Style::new() }),
                        Span::styled(more.to_owned(), theme.quiet()),
                    ]));
                }
                if !none.is_empty() {
                    lines.push(Line::from(vec![name(">", theme.title()), Span::styled(format!("{none}{typed}"), theme.quiet())]));
                }
            }
            _ => {}
        }
    }
    (lines, place)
}

/// The lines of a dialog, and which of them has to be seen.
pub(super) fn asked(app: &App, shown: &Shown, dialog: &Dialog, theme: Theme, width: usize) -> (Vec<Line<'static>>, usize) {
    if let Some(part) = app.part() {
        return form(app, shown, dialog, part, theme, width);
    }
    let (tracker, name) = (&shown.tracker, app.asked_names());
    let mut lines = Vec::new();
    let mut place = 0;
    let row = |chosen: bool, text: &str| {
        let sign = if chosen { "> " } else { "  " };
        Line::styled(page::fit(&format!("{sign}{}", page::clean(text)), width), if chosen { theme.chosen() } else { Style::new() })
    };
    match dialog {
        Dialog::Write { what, input, wrong } => {
            lines.push(Line::styled(page::fit(&what.title(&name), width), theme.heading()));
            let (text, cursor) = writing(input, theme, width);
            place = lines.len() + cursor;
            lines.extend(text);
            if let Some(why) = wrong {
                lines.extend(page::wrap(vec![Span::styled(why.clone(), theme.alarm())], width));
                place = lines.len() - 1;
            }
        }
        Dialog::Points { own, parts, row: chosen } => {
            let title = format!("Not confirmed yet in {name}. What stays open needs a reason");
            lines.push(Line::styled(page::fit(&title, width), theme.heading()));
            for (index, (mark, text, checked)) in own.iter().enumerate() {
                if index == *chosen {
                    place = lines.len();
                }
                lines.push(row(index == *chosen, &format!("{} {mark} {text}", if *checked { "✔" } else { "○" })));
            }
            for (part, points) in parts {
                for (mark, text) in points {
                    lines.push(row(false, &format!("○ {} {mark} {text}", tracker.name(*part))));
                }
            }
        }
        Dialog::Choose { what, choices, narrow, row: chosen } => {
            lines.push(Line::styled(page::fit(&searched(&what.title(&name), narrow.value()), width), theme.heading()));
            for (index, at) in dialog.visible().into_iter().enumerate() {
                if index == *chosen {
                    place = lines.len();
                }
                lines.push(row(index == *chosen, &choices[at].words));
            }
        }
        Dialog::Check { what, checks, narrow, row: chosen } => {
            lines.push(Line::styled(page::fit(&searched(&what.title(&name), narrow.value()), width), theme.heading()));
            for (index, at) in dialog.visible().into_iter().enumerate() {
                if index == *chosen {
                    place = lines.len();
                }
                let sign = match checks[at].now {
                    Some(true) => "✔",
                    Some(false) => "○",
                    None => "–",
                };
                let some = if checks[at].now.is_none() { "  (some of them)" } else { "" };
                lines.push(row(index == *chosen, &format!("{sign} {}{some}", checks[at].words)));
            }
        }
        Dialog::Sure { words, .. } | Dialog::Note(words) => lines.extend(page::wrap(vec![Span::styled(page::clean(words), theme.heading())], width)),
    }
    if lines.len() == 1 && matches!(dialog, Dialog::Choose { .. } | Dialog::Check { .. }) {
        lines.push(Line::styled("  nothing contains that", theme.quiet()));
    }
    (lines, place)
}
