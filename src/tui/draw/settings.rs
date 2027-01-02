//! The tab with the settings: its rows, and the page about the chosen one with a sample of the colors.
use super::{
    Stage, Theme,
    lists::nothing,
    page::{self, Page, clean},
};
use crate::tui::{
    app::{App, Shown},
    keys::{self, Act},
    settings::{At, Go},
};
use ratatui::{
    style::Style,
    text::{Line, Span},
};

type Rows = Vec<(Option<usize>, Line<'static>)>;

pub(super) fn rows(app: &App, shown: &Shown, theme: Theme, width: usize) -> Rows {
    let groups = shown.settings(app.theme);
    let quiet = |words: &str| page::wrap(vec![Span::styled(words.to_owned(), theme.quiet())], width.saturating_sub(4).max(1));
    if groups.is_empty() {
        return quiet(&nothing(app, shown)).into_iter().map(|line| (None, line)).collect();
    }
    // Without a page beside it, the chosen one says here what it is for.
    let alone = !app.two_panes;
    let (chosen, mut row, mut lines) = (app.row(), 0, Rows::new());
    for group in groups {
        if !lines.is_empty() && !alone {
            lines.push((None, Line::default()));
        }
        lines.push((None, Line::styled(page::fit(&format!("  {}", clean(&group.title)), width), theme.heading())));
        for one in group.settings {
            let is_here = row == chosen;
            let mut words = vec![Span::raw(if is_here { "> " } else { "  " }), Span::raw(format!("{}: ", clean(&one.name)))];
            words.extend(page::mark(vec![Span::styled(clean(&one.now), theme.title())], &shown.words));
            let line = Line::from(page::ends(words, Vec::new(), width));
            lines.push((Some(row), if is_here { page::plain(&line, theme.chosen()) } else { line }));
            if is_here && alone {
                let about = quiet(one.about).into_iter().map(|mut line| {
                    line.spans.insert(0, Span::raw("    "));
                    (Some(row), line)
                });
                lines.extend(about);
            }
            row += 1;
        }
    }
    lines
}

/// What the chosen one is for, what can be chosen, what holds now and where that is stored.
pub(super) fn page(app: &App, shown: &Shown, place: usize, theme: Theme, width: usize) -> Page {
    let Some((group, one)) = shown.setting(app.theme, place) else { return Page::default() };
    let mut page = Page { title: vec![Span::styled("Setting", theme.heading())], name: one.name.clone(), ..Page::default() };
    page.say(&one.name, theme.title(), width);
    page.say(&group, theme.quiet(), width);
    // Over the whole width the box with the choices covers the end of the page, and what is tried has to be in sight.
    if app.previewed().is_some() && !app.two_panes {
        sample(&mut page, app, theme, width);
        return page;
    }
    page.lines.push(Line::default());
    page.say(one.about, Style::new(), width);
    let facts = shown.facts(app.theme);
    let choices = one.choices(&facts);
    if choices.is_empty() {
        page.heading(if matches!(one.go, Go::Edit(_)) { "What it is" } else { "Now" }, theme);
        page.say(&one.now, Style::new(), width);
    } else {
        page.heading(if choices.iter().any(|(_, now)| *now) { "To choose from" } else { "In it" }, theme);
        for (words, now) in choices {
            let (sign, style) = if now { ("✔ ", theme.good()) } else { ("  ", Style::new()) };
            let more = if now { "  now" } else { "" };
            page.say(&format!("{sign}{words}{more}"), style, width);
        }
    }
    if one.go == Go::Open(At::Colors) {
        sample(&mut page, app, theme, width);
    }
    page.heading("Where it is stored", theme);
    page.say(&one.stored, Style::new(), width);
    page.lines.push(Line::default());
    let does = if matches!(one.go, Go::Edit(_)) { "opens it in your editor" } else { "changes it" };
    page.say(&format!("{} {does}", keys::sign(Act::Open)), theme.quiet(), width);
    page
}

/// Every meaning that a color has, in the colors that are tried just now.
fn sample(page: &mut Page, app: &App, theme: Theme, width: usize) {
    page.heading("How it looks", theme);
    if app.plain {
        page.say("NO_COLOR is set in this terminal and wins, so nothing has a color here.", theme.title(), width);
    }
    let stages = [
        (Stage::Ready, "an issue that is ready"),
        (Stage::Worked, "one that somebody works on"),
        (Stage::Person, "one that waits for a person"),
        (Stage::Done, "one that is done"),
        (Stage::Held, "one that waits for something else"),
    ];
    for (stage, words) in stages {
        page.say(&format!("{} {words}", stage.sign()), theme.stage(stage), width);
    }
    page.say("↑ an urgent one, or a refusal", theme.alarm(), width);
    page.say("# a label, a milestone or a project", theme.place(), width);
    page.say("a name of a part, and every key", theme.heading(), width);
    page.say("what can wait, such as who and when", theme.quiet(), width);
    page.lines.push(Line::styled(page::fit("> the chosen row", width), theme.chosen()));
}
