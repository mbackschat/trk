//! Draws the state. Colors are the 16 of the terminal, so its own theme decides, and nothing is said by a color alone.
use super::{
    app::{App, Item, Over, Shown},
    decide::{self, Dialog},
    keys::{self, Act, Place},
    page::{self, Page},
};
use crate::{
    rules::{self, Action, Obstacle, Quiet, Reason, Time, Tracker, Waits, state},
    tracker::{Collected, Standing},
    work::{By, Claim, Progress, Row, Split},
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use std::collections::BTreeSet;

pub const SMALLEST: (u16, u16) = (60, 15);
/// From here on the issue has room beside the list.
const WIDE: u16 = 100;
const VIEWS: [(&str, &str); 4] = [("For you", "You"), ("Agents", "Agents"), ("Work", "Work"), ("Milestones", "Goals")];

/// With `NO_COLOR` only bold, dim and reversed are left, and every sign.
#[derive(Clone, Copy)]
pub struct Theme {
    pub color: bool,
}

impl Theme {
    fn colored(self, color: Color) -> Style {
        if self.color { Style::new().fg(color) } else { Style::new() }
    }
    pub fn title(self) -> Style {
        Style::new().add_modifier(Modifier::BOLD)
    }
    pub fn heading(self) -> Style {
        self.colored(Color::Cyan).add_modifier(Modifier::BOLD)
    }
    pub fn quiet(self) -> Style {
        Style::new().add_modifier(Modifier::DIM)
    }
    pub fn alarm(self) -> Style {
        self.colored(Color::Red).add_modifier(Modifier::BOLD)
    }
    pub fn good(self) -> Style {
        self.colored(Color::Green)
    }
    pub fn chosen(self) -> Style {
        Style::new().add_modifier(Modifier::REVERSED)
    }
}

pub fn draw(frame: &mut Frame, app: &mut App, theme: Theme) {
    let area = frame.area();
    if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
        let text =
            format!("trk tui needs {} x {} characters, and here are {} x {}. {} quits", SMALLEST.0, SMALLEST.1, area.width, area.height, keys::sign(Act::Quit));
        frame.render_widget(Paragraph::new(page::wrap(vec![Span::raw(text)], area.width.into())), area);
        return;
    }
    let feet = feet(theme, area);
    let [head, upper, body, lower, foot] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(1), Constraint::Length(1), Constraint::Length(feet as u16)])
            .areas(area);
    frame.render_widget(Paragraph::new(header(app, theme, area.width.into())), head);
    let rule = Paragraph::new("─".repeat(area.width.into())).style(theme.quiet());
    frame.render_widget(rule, upper);
    frame.render_widget(Paragraph::new(search(app, theme)), Rect { x: upper.x + 1, width: upper.width - 1, ..upper });
    frame.render_widget(Paragraph::new(outgoing(app, theme, area.width.into())), lower);
    frame.render_widget(Paragraph::new(footer(app, theme, area.width.into(), feet)), foot);
    (app.height, app.width) = (body.height.into(), area.width.into());
    if let Some((over, scroll)) = app.over {
        let lines = match over {
            Over::Help => help(theme),
            Over::Commands => commands(app, theme, area.width.into()),
        };
        text(frame, app, theme, body, lines, scroll);
        return;
    }
    // What is asked stands below the evidence, so that both can be read.
    let body = if let (Some(dialog), Some(shown)) = (&app.dialog, &app.shown) {
        let lines = asked(app, shown, dialog, theme, area.width.into());
        let most = usize::from(body.height) * 2 / 3;
        let [body, line, below] = Layout::vertical([Constraint::Min(1), Constraint::Length(1), Constraint::Length(lines.0.len().min(most) as u16)]).areas(body);
        frame.render_widget(Paragraph::new("─".repeat(line.width.into())).style(theme.quiet()), line);
        let height = usize::from(below.height);
        let from = (lines.1 + 1).saturating_sub(height).min(lines.0.len().saturating_sub(height));
        frame.render_widget(Paragraph::new(lines.0.into_iter().skip(from).take(height).collect::<Vec<_>>()), below);
        body
    } else {
        body
    };
    let Some(shown) = &app.shown else {
        let words = if app.message.is_none() {
            "reading the tracker".into()
        } else {
            format!("nothing can be shown. {} tries again, {} quits", keys::sign(Act::Refresh), keys::sign(Act::Quit))
        };
        frame.render_widget(Paragraph::new(words).style(theme.quiet()), body);
        return;
    };
    if app.on_board() {
        board(frame, app, shown, theme, body);
        return;
    }
    let opened = app.opened.last().map(|opened| (opened.scroll, opened.link));
    let beside = area.width >= WIDE;
    let (left, right) = if beside {
        let [left, line, right] = Layout::horizontal([Constraint::Percentage(50), Constraint::Length(2), Constraint::Min(1)]).areas(body);
        // Thick if the keys are for the issue.
        let (sign, style) = if opened.is_some() { ("┃", theme.heading()) } else { ("│", theme.quiet()) };
        frame.render_widget(Paragraph::new(vec![Line::from(sign); body.height.into()]).style(style), line);
        (Some(left), Some(right))
    } else if opened.is_some() {
        (None, Some(body))
    } else {
        (Some(body), None)
    };
    if let Some(left) = left {
        let lines = list(app, shown, theme, left.width.into());
        let style = if opened.is_some() { theme.quiet() } else { Style::new() };
        let (lines, hidden) = window(lines, app.row(), left.height.into());
        frame.render_widget(Paragraph::new(lines).style(style), left);
        more(frame, theme, left, hidden);
    }
    if let Some(right) = right {
        let (scroll, link) = opened.unwrap_or_default();
        let mut page = subject(app, shown, theme, link, right.width.into());
        if let Some(title) = page.lines.first_mut().filter(|_| opened.is_some()) {
            title.push_span(" ".repeat(usize::from(right.width).saturating_sub(title.width())));
            title.spans.iter_mut().for_each(|span| span.style = span.style.patch(theme.chosen()));
        }
        // The chosen link stays in sight.
        let height = usize::from(right.height);
        let scroll = page.chosen.map_or(scroll, |at| scroll.max((at + 2).saturating_sub(height)).min(at));
        if let Some(opened) = app.opened.last_mut() {
            opened.scroll = scroll;
        }
        text(frame, app, theme, right, page.lines, scroll);
    }
}

/// Whether there is something above and below what is seen, in the rule over it. A list that ends at the edge looks complete otherwise.
fn more(frame: &mut Frame, theme: Theme, area: Rect, hidden: (bool, bool)) {
    let words = match hidden {
        (false, false) => return,
        (true, false) => " ↑ more ",
        (false, true) => " ↓ more ",
        (true, true) => " ↑↓ more ",
    };
    let width = Span::raw(words).width() as u16;
    let place = Rect { x: area.right().saturating_sub(width + 1), y: area.y.saturating_sub(1), width, height: 1 };
    frame.render_widget(Paragraph::new(words).style(Style::reset().patch(theme.title())), place);
}

fn text(frame: &mut Frame, app: &mut App, theme: Theme, area: Rect, lines: Vec<Line<'static>>, scroll: usize) {
    app.length = lines.len();
    let last = lines.len().saturating_sub(area.height.into());
    more(frame, theme, area, (scroll.min(last) > 0, scroll < last));
    frame.render_widget(Paragraph::new(lines.into_iter().skip(scroll.min(last)).take(area.height.into()).collect::<Vec<_>>()), area);
}

/// The search, in the line below the views so that it takes none of its own. Nobody finds a key that only the help names.
fn search(app: &App, theme: Theme) -> Line<'static> {
    let active = app.view == 2 && !app.filter.is_empty();
    if app.opened.is_empty() && !active {
        return Line::from(vec![Span::styled(format!(" {} ", keys::sign(Act::Filter)), theme.chosen()), Span::styled(" search issues ", theme.title())]);
    }
    if !active {
        return Line::default();
    }
    // What is on the screen still belongs to the earlier search then.
    let is_read = app.shown.as_ref().is_some_and(|shown| shown.filter == app.filter);
    let found = app.page().map_or(0, |page| page.sections.iter().map(|section| section.rows.len()).sum::<usize>());
    let found = if is_read { format!("{found} found") } else { "searching …".into() };
    // In an opened issue the same key goes back to the list.
    let clear = if app.opened.is_empty() { format!(" · {} clears the search", keys::sign(Act::Clear)) } else { String::new() };
    Line::from(vec![Span::styled(format!(" {} ", keys::sign(Act::Filter)), theme.chosen()), Span::styled(format!(" {found}{clear} "), theme.title())])
}

fn header(app: &App, theme: Theme, width: usize) -> Line<'static> {
    let key = app.shown.as_ref().map_or("…", |shown| shown.tracker.key.as_str());
    let count = |view: usize| -> Option<usize> {
        let shown = app.shown.as_ref()?;
        let rows = |page: &crate::work::Page| page.sections.iter().map(|section| section.rows.len()).sum();
        Some(match view {
            0 => rows(&shown.decisions),
            1 => rows(&shown.claims),
            2 => rows(&shown.work),
            _ => shown.milestones.len(),
        })
    };
    let line = |short: bool| {
        let mut spans = vec![Span::styled(format!(" trk · {key} "), theme.title())];
        for (view, (long, brief)) in VIEWS.iter().enumerate() {
            let name = if short { brief } else { long };
            let count = count(view).map(|count| format!(" {count}")).unwrap_or_default();
            spans.push(Span::raw(if short { " " } else { "  " }));
            // The brackets say it as well where nothing can be shown reversed.
            let (words, style) = if view == app.view {
                (format!("[{} {name}{count}]", view + 1), theme.chosen())
            } else {
                (format!(" {} {name}{count} ", view + 1), Style::new())
            };
            spans.push(Span::styled(words, style));
        }
        if app.fetching {
            spans.push(Span::styled(if short { " …" } else { "  fetching …" }, theme.quiet()));
        }
        Line::from(spans)
    };
    Some(line(false)).filter(|line| line.width() <= width).unwrap_or_else(|| line(true))
}

/// The keys of a place in as many lines as they need, up to `most`. What does not fit then is under ?, and that one is always named.
fn signs(place: Place, theme: Theme, width: usize, most: usize, fits: impl Fn(Act) -> bool) -> Vec<Line<'static>> {
    let wanted: Vec<_> = keys::at(place).filter(|binding| binding.foot && fits(binding.act)).collect();
    // Kept free in the last line until it stands there.
    let mut help = wanted.iter().find(|binding| binding.act == Act::Help).map_or(0, |binding| binding.sign.len() + binding.words.len() + 4);
    let (mut lines, mut used) = (vec![Line::default()], 0);
    for binding in wanted {
        let part = [Span::styled(format!(" {}", binding.sign), theme.title()), Span::raw(format!(" {}  ", binding.words))];
        // The two spaces after the last one may stand beyond the edge.
        let more = part.iter().map(Span::width).sum::<usize>() - 2;
        let room = width.saturating_sub(if lines.len() == most && binding.act != Act::Help { help } else { 0 });
        if used + more > room {
            if lines.len() == most {
                continue;
            }
            lines.push(Line::default());
            used = 0;
        }
        used += more + 2;
        if binding.act == Act::Help {
            help = 0;
        }
        lines.last_mut().expect("it begins with one").spans.extend(part);
    }
    lines
}

/// How many lines the footer has. The same for a list and an opened issue, so that nothing jumps between them.
fn feet(theme: Theme, area: Rect) -> usize {
    const ROOMY: u16 = 20;
    let most = if area.height < ROOMY { 1 } else { 2 };
    [Place::List, Place::Issue].into_iter().map(|place| signs(place, theme, area.width.into(), most, |_| true).len()).max().unwrap_or(1)
}

fn footer(app: &App, theme: Theme, width: usize, height: usize) -> Vec<Line<'static>> {
    let promised = |act| !matches!(act, Act::NextLink | Act::Open) || app.place() != Place::Issue || !app.links().is_empty();
    let mut lines = signs(app.place(), theme, width, height, promised);
    let said = match &app.message {
        Some(message) => Line::styled(page::fit(&format!(" {}", message.lines().next().unwrap_or_default()), width), theme.title()),
        None if app.unused => Line::styled(page::fit(" Nothing is fetched while nobody is here. Any key goes on", width), theme.quiet()),
        None => return lines,
    };
    // In the last line, so that the keys above it stay where they are.
    lines.resize(height, Line::default());
    lines[height - 1] = said;
    lines
}

fn help(theme: Theme) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (place, title) in keys::PLACES {
        lines.push(Line::styled(title, theme.heading()));
        // What a board has in common with a list is said once.
        let known = |binding: &&keys::Binding| place == keys::Place::Board && binding.at.contains(&keys::Place::List);
        for binding in keys::at(place).filter(|binding| !known(binding)) {
            lines.push(Line::from(vec![Span::styled(format!("  {:<11}", binding.sign), theme.title()), Span::raw(binding.words)]));
        }
        lines.push(Line::default());
    }
    lines.push(Line::raw("Everything you can do here is a command too: trk --help"));
    lines
}

/// What has not been stored yet, in the line that is always there.
fn outgoing(app: &App, theme: Theme, width: usize) -> Line<'static> {
    let own = |one: &&Collected| one.screen == app.screen;
    let count = |fits: &dyn Fn(&&Collected) -> bool| app.collected().iter().filter(fits).count();
    let waiting = count(&|one| own(one) && one.standing == Standing::Waiting);
    let sent = count(&|one| one.standing == Standing::Sent);
    let mut words = Vec::new();
    if !app.selected.is_empty() {
        words.push(format!("{} selected", app.selected.len()));
    }
    if app.is_storing() {
        words.push("storing …".into());
    }
    if app.goes_next() {
        words.push("sending next …".into());
    }
    match (waiting, app.left, &app.problem) {
        (0, ..) if app.hold => words.push(format!("what you decide is held until {}", keys::sign(Act::SendNow))),
        (0, ..) => {}
        (n, ..) if app.hold => words.push(format!("{n} held, {} sends", keys::sign(Act::SendNow))),
        (n, Some(seconds), None) => words.push(format!("{n} not sent, {seconds} s")),
        (n, ..) => words.push(format!("{n} not sent")),
    }
    if sent > 0 {
        words.push(if app.sending { format!("sending {sent}") } else { format!("{sent} may have arrived") });
    }
    for (n, word) in [
        (count(&|one| matches!(one.standing, Standing::Refused(_))), "refused".into()),
        (count(&|one| !own(one) && one.standing == Standing::Waiting), format!("from another screen, {} sends", keys::sign(Act::SendNow))),
    ] {
        if n > 0 {
            words.push(format!("{n} {word}"));
        }
    }
    if words.is_empty() {
        return Line::styled("─".repeat(width), theme.quiet());
    }
    let words = page::fit(&format!(" {} ", words.join(" · ")), width.saturating_sub(4));
    let before = width.saturating_sub(Span::raw(words.as_str()).width() + 2);
    Line::from(vec![Span::styled("─".repeat(before), theme.quiet()), Span::styled(words, theme.title()), Span::styled("──", theme.quiet())])
}

/// The lines of a dialog, and which of them has to be seen.
fn asked(app: &App, shown: &Shown, dialog: &Dialog, theme: Theme, width: usize) -> (Vec<Line<'static>>, usize) {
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
            let at = |n: usize| input.value().char_indices().nth(n).map_or(input.value().len(), |(at, _)| at);
            let (before, rest) = input.value().split_at(at(input.cursor()));
            let under: String = rest.chars().take(1).filter(|c| *c != '\n').collect();
            let after = &rest[under.len()..];
            let under = if under.is_empty() { " ".to_owned() } else { under };
            let others = if app.replaces { theme.chosen() } else { Style::new() };
            let spans = vec![Span::styled(before.to_owned(), others), Span::styled(under, theme.chosen()), Span::raw(after.to_owned())];
            for line in page::wrap(spans, width.saturating_sub(1)) {
                if line.spans.iter().any(|span| span.style == theme.chosen()) {
                    place = lines.len();
                }
                lines.push(line);
            }
            if app.replaces {
                lines.push(Line::styled(page::fit("What you type replaces it. An arrow key goes on with it", width), theme.quiet()));
            }
            if let Some(why) = wrong {
                lines.extend(page::wrap(vec![Span::styled(why.clone(), theme.alarm())], width));
                place = lines.len() - 1;
            }
            // Below the title, before anything is stored.
            if *what == decide::What::Title && app.alike.0 == input.value() {
                let known = |number: &u64| shown.issues.iter().find(|one| one.number == *number);
                for (index, one) in app.alike.1.iter().filter_map(known).enumerate() {
                    if index == 0 {
                        lines.push(Line::styled("Perhaps it is there already:", theme.quiet()));
                    }
                    let closed = if one.open { "" } else { " (closed)" };
                    lines.push(row(false, &format!("{} {}{closed}", tracker.name(one.number), one.title)));
                }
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

fn searched(title: &str, typed: &str) -> String {
    if typed.is_empty() { title.to_owned() } else { format!("{title}  /{}", page::clean(typed)) }
}

/// The sections beside each other, with the same rows as the list. As many columns as can be read, around the chosen one.
fn board(frame: &mut Frame, app: &App, shown: &Shown, theme: Theme, area: Rect) {
    const COLUMN: u16 = 30;
    let Some(page) = app.page() else { return };
    let columns: Vec<_> = page.sections.iter().filter(|section| !section.rows.is_empty()).collect();
    let above = above(app, shown, theme, area.width.into());
    let [head, area] = Layout::vertical([Constraint::Length(above.len().min(5) as u16), Constraint::Min(1)]).areas(area);
    frame.render_widget(Paragraph::new(above), head);
    if columns.is_empty() {
        frame.render_widget(Paragraph::new(nothing()).style(theme.quiet()), area);
        return;
    }
    // The place of the first row of each column among all rows.
    let first: Vec<usize> = columns.iter().scan(0, |next, column| Some(std::mem::replace(next, *next + column.rows.len()))).collect();
    let chosen = app.row();
    let here = first.iter().rposition(|from| *from <= chosen).unwrap_or_default();
    let most = usize::from(area.width / COLUMN).clamp(1, columns.len());
    let from = (here + 1).saturating_sub(most);
    let areas = Layout::horizontal(vec![Constraint::Fill(1); most]).spacing(1).split(area);
    for (place, area) in (from..from + most).zip(areas.iter()) {
        let (width, column) = (usize::from(area.width), columns[place]);
        let left = if place == from && from > 0 { "‹ " } else { "" };
        let right = if place + 1 == from + most && place + 1 < columns.len() { " ›" } else { "" };
        let name = section(shown, &column.by).unwrap_or_default();
        let mut lines = Vec::new();
        for (index, one) in column.rows.iter().enumerate() {
            let row = first[place] + index;
            let style = if row == chosen { theme.chosen() } else { Style::new() };
            lines.push((Some(row), Line::styled(page::two(&format!("{}{}", sign(app, row == chosen, one), title(shown, one)), "", width), style)));
            let unsent = shown.collected.iter().find(|kept| kept.decision.issue == Some(one.issue.number));
            let (words, style) = unsent.map_or_else(
                || (standing(shown, one), theme.quiet()),
                |kept| (format!("→ {}", page::clean(&decide::words(&shown.tracker, &kept.decision))), theme.good()),
            );
            lines.push((Some(row), Line::styled(page::fit(&format!("    {words}"), width), style)));
        }
        let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(*area);
        let row = if place == here { chosen } else { first[place] };
        let (lines, (up, down)) = window(lines, row, body.height.into());
        let more = format!("{}{}{}", if up || down { " " } else { "" }, if up { "↑" } else { "" }, if down { "↓" } else { "" });
        let head_words = page::fit(&format!("{left}{} · {}{more}{right}", page::clean(&name), column.rows.len()), width);
        frame.render_widget(Paragraph::new(head_words).style(theme.heading()), head);
        frame.render_widget(Paragraph::new(lines), body);
    }
}

fn nothing() -> String {
    format!("nothing is planned, or nothing fits: {} changes what is shown", keys::sign(Act::Filter))
}

/// What the work is split by and selected by, and new issues. Those have no number yet, so they are in no section.
fn above(app: &App, shown: &Shown, theme: Theme, width: usize) -> Vec<Line<'static>> {
    let moving = format!("{} and {} move", keys::sign(Act::Raise), keys::sign(Act::Lower));
    let by = match app.split {
        Split::State => "by state".to_owned(),
        Split::Milestone => "by milestone".into(),
        Split::Sprint => "by sprint".into(),
        Split::Step => "by step: what waits for nothing comes first".into(),
        Split::Priority if shown.tracker.planning.placed => format!("by priority, in the order by hand that agents follow: {moving}"),
        Split::Priority => format!("by priority, in the order by hand: {moving}. Agents follow it after trk settings --priorities-in-order true"),
        Split::Hand => format!("in the order by hand: {moving}"),
    };
    let hidden = if shown.backlog == 0 { String::new() } else { format!(" · {} more in Backlog: search --state backlog", shown.backlog) };
    let filter = if app.filter.is_empty() { String::new() } else { format!(" · only {}", page::clean(&app.filter)) };
    let mut lines = vec![Line::styled(page::fit(&format!("{by}{filter}{hidden}"), width), theme.quiet())];
    for new in shown.collected.iter().filter(|one| one.decision.issue.is_none()) {
        let style = if matches!(new.standing, Standing::Refused(_)) { theme.alarm() } else { theme.good() };
        let words = page::clean(&decide::words(&shown.tracker, &new.decision));
        lines.push(Line::styled(page::two(&format!("  → {words}"), &decide::standing(new, &app.screen), width), style));
    }
    lines
}

/// What the rows below it have in common.
fn section(shown: &Shown, by: &By) -> Option<String> {
    Some(match by {
        By::Nothing => return None,
        By::State(key) => shown.tracker.state_name(key).to_owned(),
        By::Milestone(None) => "no milestone".into(),
        By::Milestone(Some(number)) => {
            let milestone = shown.tracker.milestones.iter().find(|m| m.number == *number)?;
            format!("{} {}", milestone.name(), milestone.title)
        }
        By::Sprint(None) => "no sprint".into(),
        By::Sprint(Some(number)) => decide::sprint(shown.tracker.sprints().iter().find(|sprint| sprint.number == *number)?, shown.now),
        By::Priority(priority) => {
            crate::rules::PRIORITIES.get(usize::from(*priority)).filter(|name| !name.is_empty()).map_or("no priority", |name| name).into()
        }
        By::Step(None) => "wait for each other, see trk doctor".into(),
        By::Step(Some(step)) => format!("step {step}"),
    })
}

/// Whether a row is the chosen one, and whether it is one of the selected.
fn sign(app: &App, chosen: bool, row: &Row) -> String {
    format!("{}{}", if chosen { '>' } else { ' ' }, if app.selected.contains(&row.issue.number) { '*' } else { ' ' })
}

/// The commands that do the same, for a script or to learn them.
fn commands(app: &App, theme: Theme, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let Some(shown) = &app.shown else { return lines };
    for (title, decisions) in [("Not stored yet", &shown.collected), ("Stored last from here", &app.stored)] {
        if decisions.is_empty() {
            continue;
        }
        lines.push(Line::styled(title, theme.heading()));
        for command in decisions.iter().flat_map(|one| decide::command(&shown.tracker, &one.decision)) {
            lines.extend(page::wrap(vec![Span::raw(command.split('\n').map(page::clean).collect::<Vec<_>>().join("\n"))], width));
        }
        lines.push(Line::default());
    }
    if lines.is_empty() {
        lines.push(Line::styled("nothing was decided here yet", theme.quiet()));
    }
    lines
}

/// The lines around the chosen row, which has as many lines as carry its place, and whether there are others above and below.
fn window(lines: Vec<(Option<usize>, Line<'static>)>, row: usize, height: usize) -> (Vec<Line<'static>>, (bool, bool)) {
    let first = lines.iter().position(|(at, _)| *at == Some(row)).unwrap_or_default();
    let last = lines.iter().rposition(|(at, _)| *at == Some(row)).unwrap_or_default();
    let middle = usize::midpoint(first, last);
    let from = middle.saturating_sub(height / 2).min(lines.len().saturating_sub(height));
    let hidden = (from > 0, from + height < lines.len());
    (lines.into_iter().skip(from).take(height).map(|(_, line)| line).collect(), hidden)
}

/// Each line with the row it belongs to.
fn list(app: &App, shown: &Shown, theme: Theme, width: usize) -> Vec<(Option<usize>, Line<'static>)> {
    let mut lines = Vec::new();
    let chosen = app.row();
    // The keys are for the opened issue then, and only one place is shown reversed.
    let here = if app.opened.is_empty() { theme.chosen() } else { theme.title() };
    let mut row = 0;
    let mut add = |lines: &mut Vec<_>, one: Option<&Row>, texts: Vec<(String, String, Style)>| {
        for (index, (left, right, style)) in texts.into_iter().enumerate() {
            let is_here = index == 0 && row == chosen;
            let sign = one.filter(|_| index == 0).map_or_else(|| if is_here { "> ".into() } else { "  ".into() }, |one| sign(app, is_here, one));
            let style = if is_here { here } else { style };
            lines.push((Some(row), Line::styled(page::two(&format!("{sign}{left}"), &right, width), style)));
        }
        row += 1;
    };
    let Some(page) = app.page() else {
        for (progress, rows) in shown.schedule() {
            add(&mut lines, None, milestone(shown, progress, theme));
            for one in rows {
                let mut texts = vec![(format!("  {}", title(shown, one)), standing(shown, one), Style::new())];
                texts.extend(kept(app, shown, one, theme));
                add(&mut lines, Some(one), texts);
            }
            if progress.open.len() > rows.len() {
                lines.push((None, Line::styled(format!("    {} more: open the milestone", progress.open.len() - rows.len()), theme.quiet())));
            }
        }
        if shown.loose > 0 {
            add(&mut lines, None, vec![("No milestone".into(), format!("{} open", shown.loose), theme.title())]);
        }
        let mut said = |words: String| lines.push((None, Line::styled(page::fit(&format!("  {words}"), width), theme.quiet())));
        let closed = shown.milestones.iter().filter(|progress| progress.milestone.closed.is_some()).count();
        match (closed, shown.milestones.len()) {
            (_, 0) => said("no milestones yet: trk milestone \"title\"".into()),
            (0, _) => {}
            (n, _) => said(format!("{n} closed: trk milestone --state closed")),
        }
        if !shown.tracker.planning.in_order && shown.schedule().count() > 1 {
            said("trk next goes by priority across all of them".into());
        }
        return lines;
    };
    if app.view == 2 {
        lines.extend(above(app, shown, theme, width).into_iter().map(|line| (None, line)));
        if page.sections.is_empty() {
            lines.push((None, Line::styled(nothing(), theme.quiet())));
        }
    }
    for section in &page.sections {
        if section.rows.is_empty() {
            let words = if app.view == 0 { "nothing waits for you" } else { "nobody works on anything" };
            lines.push((None, Line::styled(words, theme.quiet())));
        }
        if let Some(name) = self::section(shown, &section.by) {
            lines.push((None, Line::styled(page::fit(&format!("{} · {}", page::clean(&name), section.rows.len()), width), theme.heading())));
        }
        for one in &section.rows {
            let mut texts = match app.view {
                0 => decision(shown, one, theme),
                1 => claim(shown, one, theme),
                _ => vec![(title(shown, one), standing(shown, one), Style::new())],
            };
            texts.extend(kept(app, shown, one, theme));
            add(&mut lines, Some(one), texts);
        }
    }
    lines
}

/// What was decided about it and is not stored yet.
fn kept(app: &App, shown: &Shown, row: &Row, theme: Theme) -> Vec<(String, String, Style)> {
    let own = shown.collected.iter().filter(|kept| kept.decision.issue == Some(row.issue.number));
    own.map(|kept| {
        let style = if matches!(kept.standing, Standing::Refused(_)) { theme.alarm() } else { theme.good() };
        // Why it was refused is worth more than what was decided, which the row still says in short.
        match &kept.standing {
            Standing::Refused(why) => (format!("        → {}", page::clean(why)), "refused".into(), style),
            _ => (format!("        → {}", page::clean(&decide::words(&shown.tracker, &kept.decision))), decide::standing(kept, &app.screen), style),
        }
    })
    .collect()
}

fn title(shown: &Shown, row: &Row) -> String {
    format!("{}  {}", shown.tracker.name(row.issue.number), page::clean(&row.issue.title))
}

pub fn names(tracker: &Tracker, numbers: &[u64]) -> String {
    const MOST: usize = 3;
    let names = numbers.iter().take(MOST).map(|n| tracker.name(*n)).collect::<Vec<_>>().join(", ");
    if numbers.len() > MOST { format!("{names} and {} more", numbers.len() - MOST) } else { names }
}

fn decision(shown: &Shown, row: &Row, theme: Theme) -> Vec<(String, String, Style)> {
    let Some(asked) = &row.asks else { return vec![(title(shown, row), String::new(), Style::new())] };
    let word = match asked.kind {
        Waits::Stopped | Waits::Question => "answer",
        Waits::Review => "review",
        Waits::Document => "decide",
        Waits::Other => "sort",
    };
    let mut about = Vec::new();
    if asked.question.is_some() && asked.kind != Waits::Document {
        about.push(page::clean(&row.issue.title));
    }
    if asked.kind == Waits::Document {
        about.push(page::clean(&asked.name));
    }
    if asked.kind == Waits::Stopped {
        about.push("the work has stopped".into());
    }
    if let (open @ 1.., all) = asked.open_points {
        about.push(format!("{open} of {all} points open"));
    }
    if asked.without_summary {
        about.push("without a summary".into());
    }
    if !row.blocks.is_empty() {
        about.push(format!("{} {} for it", names(&shown.tracker, &row.blocks), if row.blocks.len() == 1 { "waits" } else { "wait" }));
    }
    let first = format!("{word:6}  {}  {}", shown.tracker.name(row.issue.number), page::clean(&asked.text));
    let mut lines = vec![(first, asked.seconds.map(ago).unwrap_or_default(), Style::new())];
    if !about.is_empty() {
        lines.push((format!("        {}", about.join(" · ")), String::new(), theme.quiet()));
    }
    lines
}

fn claim(shown: &Shown, row: &Row, theme: Theme) -> Vec<(String, String, Style)> {
    let Some(claim) = &row.claim else { return vec![(title(shown, row), String::new(), Style::new())] };
    let mut lines = vec![(title(shown, row), format!("{}, {}", who(claim), since(shown.now, claim.since)), Style::new())];
    lines.push((format!("  {}", doing(claim)), format!("last sign {}", since(shown.now, claim.last)), theme.quiet()));
    let note = claim.note.as_ref().map_or("no note yet".into(), |note| format!("note: {}", page::clean(note)));
    let here = if claim.unsent > 0 { format!("{} only here yet", notes(claim.unsent)) } else { String::new() };
    lines.push((format!("  {note}"), here, theme.quiet()));
    match &claim.tokens {
        Some(tokens) => lines.push((format!("  {tokens} tokens"), String::new(), theme.quiet())),
        // Whoever works by hand has none to report.
        None if claim.agent.is_none() => {}
        None => lines.push(("  tokens unknown".into(), String::new(), theme.quiet())),
    }
    let alarm = match claim.quiet {
        Some(Quiet::PastDeadline) => Some("past its deadline".to_owned()),
        Some(Quiet::Hours(hours)) => Some(format!("quiet for {}", ago(hours * 3600))),
        _ => None,
    };
    lines.extend(alarm.map(|words| (format!("  ! {words}. {} ends the claim", keys::sign(Act::Release)), String::new(), theme.alarm())));
    lines
}

fn who(claim: &Claim) -> String {
    page::clean(&claim.agent.as_ref().map_or_else(|| claim.member.clone(), |agent| format!("{} ({agent})", claim.member)))
}

fn doing(claim: &Claim) -> String {
    match &claim.doing {
        Some((step, done, all)) => format!("{}/{all} {}", done + 1, page::clean(step)),
        None if claim.next.is_empty() => "no step named".into(),
        None => format!("next: {}", page::clean(&claim.next)),
    }
}

fn notes(count: usize) -> String {
    format!("{count} note{}", if count == 1 { "" } else { "s" })
}

/// What ending a claim takes from whom, and what becomes of it.
pub fn held(shown: &Shown, row: &Row, claim: &Claim) -> String {
    let name = shown.tracker.name(row.issue.number);
    let (since, last) = (since(shown.now, claim.since), since(shown.now, claim.last));
    let mut words = format!("End the claim of {} on {name}? Held for {since} on {}, last sign {last} ago, {}. ", who(claim), claim.machine, doing(claim));
    if claim.unsent > 0 {
        words += &format!("{} only here will arrive as a comment. ", notes(claim.unsent));
    }
    words + "What it has written into the issue stays there, and anybody can claim it then. What it has not committed is only on that computer"
}

/// The date and how far it is, as the command says it.
pub fn due(shown: &Shown, progress: &Progress) -> Option<String> {
    let date = progress.milestone.due.as_deref()?;
    Some(shown.today.as_deref().map_or_else(|| format!("due {date}"), |today| rules::distance(date, progress.milestone.closed.is_none(), today)))
}

fn milestone(shown: &Shown, progress: &Progress, theme: Theme) -> Vec<(String, String, Style)> {
    let words = format!("{}  {}", progress.milestone.name(), page::clean(&progress.milestone.title));
    let bar = match progress.all {
        0 => "░".repeat(10),
        all => {
            let full = progress.done * 10 / all;
            format!("{}{}", "█".repeat(full), "░".repeat(10 - full))
        }
    };
    let waiting: BTreeSet<u64> = shown.decisions.sections.iter().flat_map(|section| &section.rows).map(|row| row.issue.number).collect();
    let asked: Vec<u64> = progress.open.iter().map(|row| row.issue.number).filter(|number| waiting.contains(number)).collect();
    let own: BTreeSet<u64> = progress.open.iter().map(|row| row.issue.number).collect();
    let others: BTreeSet<u64> = progress.open.iter().flat_map(|row| &row.waits_for).filter(|number| !own.contains(number)).copied().collect();
    let mut lines = vec![(words, format!("{}/{} {bar}", progress.done, progress.all), theme.title())];
    lines.extend(due(shown, progress).map(|due| (format!("  {due}"), String::new(), theme.quiet())));
    for (what, numbers) in [("waits for a person", asked), ("waits for others", others.into_iter().collect())] {
        if !numbers.is_empty() {
            lines.push((format!("  {what}: {}", names(&shown.tracker, &numbers)), String::new(), theme.quiet()));
        }
    }
    lines
}

/// Where a piece of work stands, in a few words at the end of its row.
pub fn standing(shown: &Shown, row: &Row) -> String {
    let tracker = &shown.tracker;
    if !row.issue.is_open() {
        return tracker.state_name(&row.issue.state).to_owned();
    }
    match row.can.get(&Action::Claim) {
        Some(Ok(())) => "ready".into(),
        Some(Err(Reason::Obstacle(obstacle))) => match obstacle {
            Obstacle::Held { member, .. } => format!("{member} works on it"),
            Obstacle::Question(_) => "question open".into(),
            Obstacle::PartOf(batch) => format!("in batch {}", tracker.name(*batch)),
            Obstacle::NotPlanned(now) if *now == state::REVIEW => "to review".into(),
            Obstacle::NotPlanned(now) if row.waits_for.is_empty() => tracker.state_name(now).to_owned(),
            Obstacle::NotPlanned(now) => format!("{}, waits for {}", tracker.state_name(now), names(tracker, &row.waits_for)),
            Obstacle::Assigned(member) => format!("for {member}"),
            Obstacle::Blocked(by) => format!("waits for {}", names(tracker, by)),
            Obstacle::PartBlocked { by, .. } => format!("waits for {}", names(tracker, by)),
            Obstacle::HasParts(parts) => format!("{} parts open", parts.len()),
        },
        _ => String::new(),
    }
}

fn subject(app: &App, shown: &Shown, theme: Theme, link: Option<usize>, width: usize) -> Page {
    match app.subject() {
        None => Page::default(),
        Some(Item::Milestone(number)) => match shown.milestones.iter().find(|progress| progress.milestone.number == number) {
            Some(progress) => page::milestone(shown, progress, theme, link, width),
            None => Page::default(),
        },
        Some(Item::Loose) => page::loose(shown, theme, width),
        Some(Item::Issue(number)) => match app.detail.as_ref().filter(|detail| detail.row.issue.number == number) {
            Some(detail) => page::issue(shown, detail, app.commits.as_ref(), &app.screen, theme, link, width),
            None => Page::of(Line::styled(format!("{} …", shown.tracker.name(number)), theme.quiet())),
        },
    }
}

pub fn since(now: Time, at: Time) -> String {
    ago(now.0.saturating_sub(at.0))
}

/// One unit is enough to see what has waited long.
pub fn ago(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3_600 => format!("{} m", seconds / 60),
        3_600..172_800 => format!("{} h", seconds / 3_600),
        _ => format!("{} d", seconds / 86_400),
    }
}
