//! Draws the state. Colors are the 16 of the terminal, so its own theme decides, and nothing is said by a color alone.
use super::{
    app::{App, Item, Over, Part, Shown},
    decide::{self, Dialog},
    keys::{self, Act, Place, View},
    page::{self, Page},
    row::{self, Columns},
};
use crate::{
    rules::{self, Action, Obstacle, Quiet, Reason, Time, Tracker, Waits, state},
    tracker::{Collected, Standing},
    work::{By, Claim, Progress, Row, Section},
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use std::collections::BTreeSet;
use tui_input::Input;

/// Below this not even one row could be read.
pub const SMALLEST: (u16, u16) = (20, 6);
/// From here on the issue has room beside the list.
const WIDE: u16 = 100;
/// Below this height only what is needed has a line.
const LOW: u16 = 10;
/// Below this width hints are said in short.
const NARROW: usize = 52;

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
    let mut searching = search(app, theme, area.width.into());
    // There a row is worth more than the hint. A search itself is always shown.
    if area.height < LOW && app.filter.is_empty() && typed(app).is_none() {
        searching.clear();
    }
    let [head, upper, body, lower, bar, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(searching.len().min(usize::from(area.height) / 3) as u16),
        Constraint::Length(feet as u16),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(app, theme, area.width.into())), head);
    frame.render_widget(Paragraph::new("─".repeat(area.width.into())).style(theme.quiet()), upper);
    frame.render_widget(Paragraph::new(outgoing(app, theme, area.width.into())), lower);
    frame.render_widget(Paragraph::new(searching), bar);
    frame.render_widget(Paragraph::new(footer(app, theme, area.width.into(), feet)), foot);
    (app.height, app.width) = (body.height.into(), area.width.into());
    if let Some((over, scroll)) = app.over {
        let lines = match over {
            Over::Help => help(theme, app.shown.as_ref().map_or("", |shown| &shown.editor)),
            Over::Commands => commands(app, theme, area.width.into()),
        };
        text(frame, app, theme, body, lines, scroll);
        return;
    }
    // What is asked stands below the evidence, so that both can be read.
    let body = if let (Some(dialog), Some(shown)) = (app.dialog.as_ref().filter(|_| typed(app).is_none()), &app.shown) {
        let lines = asked(app, shown, dialog, theme, area.width.into());
        // Nothing above helps with a new issue.
        let most = if app.part().is_some() { usize::from(body.height).saturating_sub(2) } else { usize::from(body.height) * 2 / 3 };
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
    if app.opened.is_empty() && app.view == View::Board {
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

/// The search has one place, the line above the keys: its name and key, what is typed, and what it has found (UI-25). Nobody finds a key that
/// only the help names. Where it cannot be used it takes no line.
fn search(app: &App, theme: Theme, width: usize) -> Vec<Line<'static>> {
    let label = Span::styled(" Search: ", theme.title());
    if let (Some(input), Some(Dialog::Write { wrong, .. })) = (typed(app), &app.dialog) {
        // The lists follow, and their number stands at the end, so that it does not move with each letter.
        let count = app.shown.as_ref().filter(|shown| shown.found.is_some()).map(|shown| format!("  {} ", found(app, shown))).unwrap_or_default();
        let room = width.saturating_sub(label.width() + 1 + Span::raw(count.as_str()).width());
        let typed = field(input, app.replaces, theme, room);
        let used = typed.iter().map(Span::width).sum::<usize>();
        let mut spans = vec![label.clone()];
        spans.extend(typed);
        spans.push(Span::styled(format!("{}{count}", " ".repeat((room + 1).saturating_sub(used))), theme.quiet()));
        // What can be typed stands in the free line below the keys, so that nothing moves when somebody begins (UI-25).
        let mut lines = vec![Line::from(spans)];
        if let Some(why) = wrong {
            lines.extend(page::wrap(vec![Span::styled(format!(" {why}"), theme.alarm())], width));
        }
        return lines;
    }
    if !matches!(app.place(), Place::List | Place::Board) {
        return Vec::new();
    }
    if app.filter.is_empty() {
        let (key, menu) = (keys::sign(Act::Filter), keys::sign(Act::Fields));
        let words = if width < NARROW { format!("{key} types, {menu} chooses") } else { format!("press {key} to type, {menu} to choose what to show") };
        return vec![Line::from(vec![label, Span::styled(words, theme.quiet())])];
    }
    // Over the whole width, because a short list that hides something must not look complete.
    let found = app.shown.as_ref().filter(|shown| shown.filter == app.filter).map_or_else(|| "searching …".into(), |shown| found(app, shown));
    let clear = keys::sign(Act::Clear);
    let after = if width < NARROW { format!(" {found} · {clear} ") } else { format!("   {found} · {clear} shows all ") };
    let words = page::fit(&page::clean(&app.filter), width.saturating_sub(label.width() + Span::raw(after.as_str()).width()));
    let used = label.width() + Span::raw(words.as_str()).width() + Span::raw(after.as_str()).width();
    vec![Line::from(vec![label, Span::raw(words), Span::raw(after), Span::raw(" ".repeat(width.saturating_sub(used)))]).style(theme.chosen())]
}

/// How much of this tab is shown.
fn found(app: &App, shown: &Shown) -> String {
    match shown.count(app.view) {
        (now, all) if now <= all && !shown.finds_closed() => format!("{now} of {all}"),
        // Closed ones are in no list otherwise.
        (now, _) => format!("{now} fit"),
    }
}

fn typed(app: &App) -> Option<&Input> {
    match &app.dialog {
        Some(Dialog::Write { what: decide::What::Filter, input, .. }) => Some(input),
        _ => None,
    }
}

/// A text of one line with its cursor, of which the part around the cursor is seen.
fn field(input: &Input, replaces: bool, theme: Theme, room: usize) -> Vec<Span<'static>> {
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

fn header(app: &App, theme: Theme, width: usize) -> Line<'static> {
    let key = app.shown.as_ref().map_or("…", |shown| shown.tracker.key.as_str());
    // During a search all of them say how much fits.
    let count = |view: View| -> Option<usize> {
        let shown = app.shown.as_ref()?;
        match view {
            _ if shown.found.is_some() => Some(shown.count(view).0),
            View::You | View::Agents | View::Work => Some(shown.count(view).0),
            View::Milestones => Some(shown.schedule().count()),
            View::Order | View::Board | View::Sprint => None,
        }
    };
    // From all that is worth knowing to the least that says where one is.
    const SMALL: usize = 5;
    let line = |size: usize| {
        let title = match size {
            0 => format!(" trk · {key}   "),
            1 => format!(" trk · {key}  "),
            _ => String::new(),
        };
        let mut spans = vec![Span::styled(title, theme.title())];
        for view in app.tabs() {
            let here = view == app.view;
            let name = if size == 0 || view != View::You { name(view) } else { "You" };
            let count = count(view).filter(|_| size < 3 || size < 4 && view == View::You).map(|count| format!(" {count}")).unwrap_or_default();
            let words = format!("{} {name}{count}", view as usize + 1);
            // The brackets say it as well where nothing can be shown reversed.
            spans.push(if here { Span::styled(format!("[{words}]"), theme.chosen()) } else { Span::raw(format!(" {words} ")) });
            if size == 0 {
                spans.push(Span::raw(" "));
            }
        }
        if app.fetching {
            spans.push(Span::styled(if size == 0 { " fetching …" } else { "…" }, theme.quiet()));
        }
        Line::from(spans)
    };
    (0..SMALL).map(line).find(|line| line.width() <= width).unwrap_or_else(|| strip(app, theme, width))
}

/// The chosen tab with as many of its neighbors as have room. The arrows say that there are others.
fn strip(app: &App, theme: Theme, width: usize) -> Line<'static> {
    let tabs: Vec<View> = app.tabs().collect();
    let words = |view: View| format!(" {} {} ", view as usize + 1, if view == View::You { "You" } else { name(view) });
    let here = tabs.iter().position(|view| *view == app.view).unwrap_or_default();
    let (mut from, mut to) = (here, here + 1);
    let fits = |from: usize, to: usize| tabs[from..to].iter().map(|view| Span::raw(words(*view)).width()).sum::<usize>() + 2 <= width;
    loop {
        if to < tabs.len() && fits(from, to + 1) {
            to += 1;
        } else if from > 0 && fits(from - 1, to) {
            from -= 1;
        } else {
            break;
        }
    }
    let mut spans = vec![Span::styled(if from > 0 { "‹" } else { " " }, theme.title())];
    for (at, view) in tabs.iter().enumerate().take(to).skip(from) {
        let words = words(*view);
        spans.push(if at == here { Span::styled(format!("[{}]", words.trim()), theme.chosen()) } else { Span::raw(words) });
    }
    spans.push(Span::styled(if to < tabs.len() { "›" } else { " " }, theme.title()));
    Line::from(spans)
}

fn name(view: View) -> &'static str {
    match view {
        View::You => "For you",
        View::Agents => "Agents",
        View::Work => "Work",
        View::Milestones => "Milestones",
        View::Order => "Order",
        View::Board => "Board",
        View::Sprint => "Sprint",
    }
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
        None if height > 1 && typed(app).is_some() => {
            let said = if app.replaces { "What you type replaces it. An arrow key goes on with it".into() } else { decide::What::Filter.title("") };
            Line::styled(page::fit(&format!(" {said}"), width), theme.quiet())
        }
        None if app.unused => Line::styled(page::fit(" Nothing is fetched while nobody is here. Any key goes on", width), theme.quiet()),
        None => return lines,
    };
    // In the last line, so that the keys above it stay where they are.
    lines.resize(height, Line::default());
    lines[height - 1] = said;
    lines
}

fn help(theme: Theme, editor: &str) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let words = |binding: &keys::Binding| match binding.act {
        Act::Editor if !editor.is_empty() => format!("{} in {}", binding.words, page::clean(editor)),
        _ => binding.words.to_owned(),
    };
    for (place, title) in keys::PLACES {
        lines.push(Line::styled(title, theme.heading()));
        // What a board has in common with a list is said once.
        let known = |binding: &&keys::Binding| place == keys::Place::Board && binding.at.contains(&keys::Place::List);
        for binding in keys::at(place).filter(|binding| !known(binding)) {
            lines.push(Line::from(vec![Span::styled(format!("  {:<11}", binding.sign), theme.title()), Span::raw(words(binding))]));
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
        let hidden = Some(app.out_of_sight()).filter(|count| *count > 0).map(|count| format!(", {count} of them not in sight")).unwrap_or_default();
        words.push(format!("{} selected{hidden}", app.selected.len()));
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
    let title = corrected.map_or_else(|| "A new issue".into(), |issue| format!("Title and description of {}", shown.tracker.name(issue.number)));
    let mut lines = vec![Line::styled(page::fit(&title, width), theme.heading())];
    if app.is_overtaken() {
        let words = "Somebody has changed it since you wrote this. Above is what it says now, and what you store takes its place";
        lines.extend(page::wrap(vec![Span::styled(words, theme.alarm())], width));
    }
    let mut place = 0;
    for (part, value) in app.form() {
        let name = |sign: &str, style| {
            Span::styled(format!("{:NAMES$}", format!("{sign} {}", if corrected.is_some() && part == Part::Why { "Description" } else { part.name() })), style)
        };
        if part != here {
            let value = if value.is_empty() { Span::styled(page::fit(part.hint(), room), theme.quiet()) } else { Span::raw(page::fit(&value, room)) };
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
                if part == Part::Title && corrected.is_none() && app.alike.0 == input.value() {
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
fn asked(app: &App, shown: &Shown, dialog: &Dialog, theme: Theme, width: usize) -> (Vec<Line<'static>>, usize) {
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

fn searched(title: &str, typed: &str) -> String {
    if typed.is_empty() { title.to_owned() } else { format!("{title}  /{}", page::clean(typed)) }
}

/// The sections beside each other, with the same rows as the list. As many columns as can be read, around the chosen one.
fn board(frame: &mut Frame, app: &App, shown: &Shown, theme: Theme, area: Rect) {
    const COLUMN: u16 = 24;
    let Some(page) = app.page() else { return };
    let columns: Vec<_> = page.sections.iter().filter(|section| !section.rows.is_empty()).collect();
    let above = above(app, shown, theme, area.width.into());
    let [head, area] = Layout::vertical([Constraint::Length(above.len().min(5) as u16), Constraint::Min(1)]).areas(area);
    frame.render_widget(Paragraph::new(above), head);
    if columns.is_empty() {
        frame.render_widget(Paragraph::new(nothing(app, shown)).style(theme.quiet()), area);
        return;
    }
    // The place of the first row of each column among all rows.
    let first: Vec<usize> = columns.iter().scan(0, |next, column| Some(std::mem::replace(next, *next + column.rows.len()))).collect();
    let chosen = app.row();
    let here = first.iter().rposition(|from| *from <= chosen).unwrap_or_default();
    let most = usize::from(area.width / COLUMN).clamp(1, columns.len());
    let from = (here + 1).saturating_sub(most);
    let named = |some: &[&Section]| {
        some.iter().map(|one| format!("{} {}", page::clean(&section(shown, &one.by).unwrap_or_default()), one.rows.len())).collect::<Vec<_>>()
    };
    let (before, after) = (named(&columns[..from]), named(&columns[from + most..]));
    // What is beside the window has a name, so that nobody has to go there to learn what it is.
    let beside = if before.is_empty() && after.is_empty() { 0 } else { 1 };
    let [line, area] = Layout::vertical([Constraint::Length(beside), Constraint::Min(1)]).areas(area);
    let left = if before.is_empty() { String::new() } else { format!("‹ {}", before.join(" · ")) };
    let right = if after.is_empty() { String::new() } else { format!("{} ›", after.join(" · ")) };
    frame.render_widget(Paragraph::new(edges(&left, &right, area.width.into())).style(theme.quiet()), line);
    let areas = Layout::horizontal(vec![Constraint::Fill(1); most]).spacing(1).split(area);
    for (place, area) in (from..from + most).zip(areas.iter()) {
        let (width, column) = (usize::from(area.width), columns[place]);
        let name = section(shown, &column.by).unwrap_or_default();
        let mut lines = Vec::new();
        let depths = row::depths(&column.rows);
        for (index, one) in column.rows.iter().enumerate() {
            let row = first[place] + index;
            let (title, more) = row::card(shown, one, &column.by, depths[index], width);
            for (at, text) in title.into_iter().enumerate() {
                let sign = if at == 0 { sign(app, row == chosen, one) } else { "  ".into() };
                let style = if row == chosen { theme.chosen() } else { Style::new() };
                lines.push((Some(row), Line::styled(page::two(&format!("{sign}{text}"), "", width), style)));
            }
            let unsent = shown.collected.iter().find(|kept| kept.decision.issue == Some(one.issue.number));
            let (words, style) = unsent
                .map_or_else(|| (more, theme.quiet()), |kept| (format!("    → {}", page::clean(&decide::words(&shown.tracker, &kept.decision))), theme.good()));
            if !words.trim().is_empty() {
                lines.push((Some(row), Line::styled(page::fit(&words, width), style)));
            }
        }
        let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(*area);
        let row = if place == here { chosen } else { first[place] };
        let (lines, (up, down)) = window(lines, row, body.height.into());
        let more = format!("{}{}{}", if up || down { " " } else { "" }, if up { "↑" } else { "" }, if down { "↓" } else { "" });
        let head_words = page::fit(&format!("{} · {}{more}", page::clean(&name), column.rows.len()), width);
        frame.render_widget(Paragraph::new(head_words).style(theme.heading()), head);
        frame.render_widget(Paragraph::new(lines), body);
    }
}

/// What is on the left and on the right of the visible columns, each at its edge.
fn edges(left: &str, right: &str, width: usize) -> String {
    let wide = |text: &str| Span::raw(text).width();
    let right = page::fit(right, if left.is_empty() { width } else { width / 2 });
    let left = page::fit(left, width.saturating_sub(wide(&right) + 2));
    format!("{left}{}{right}", " ".repeat(width.saturating_sub(wide(&left) + wide(&right))))
}

/// Why a list is empty, and what leads out of it.
fn nothing(app: &App, shown: &Shown) -> String {
    if shown.found.is_some() {
        return match (shown.filter == app.filter, shown.count(View::Work).0) {
            (false, _) => String::new(),
            (true, 0) => "nothing fits the search. Add --all to it for closed issues".into(),
            (true, _) => {
                // The board shows the same issues as the work.
                let others = app.tabs().filter(|view| *view != View::Board).map(|view| (view, shown.count(view).0));
                let others: Vec<_> =
                    others.filter(|(_, count)| *count > 0).map(|(view, count)| format!("{} {} ({count})", view as usize + 1, name(view))).collect();
                format!("nothing here fits the search. Look in {}", others.join(", "))
            }
        };
    }
    match app.view {
        View::You => "nothing waits for you".into(),
        View::Agents => "nobody works on anything".into(),
        View::Order => {
            format!("nothing is planned for agents. In {} the key {} puts an issue into Todo", keys::sign(Act::View(View::Work)), keys::sign(Act::Sort))
        }
        _ => format!("no open issue. {} writes one down", keys::sign(Act::New)),
    }
}

/// What is to be known about the whole list, and new issues. Those have no number yet, so they are in no section.
fn above(app: &App, shown: &Shown, theme: Theme, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let (up, down) = (keys::sign(Act::Raise), keys::sign(Act::Lower));
    match app.view {
        View::Order if !shown.rank.is_empty() && shown.found.is_some() => {
            lines.push(Line::styled(page::fit("Here it stays the order in which agents take the work", width), theme.quiet()));
        }
        View::Order if shown.tracker.planning.placed => {
            lines.extend(page::wrap(
                vec![Span::styled(format!("Agents take the first one that is ready. {up} and {down} move an issue"), theme.quiet())],
                width,
            ));
        }
        View::Order => {
            let words = format!(
                "Agents take the highest priority first, and within it the oldest. {up} and {down} move an issue, and agents follow that after trk settings --priorities-in-order true"
            );
            lines.extend(page::wrap(vec![Span::styled(words, theme.quiet())], width));
        }
        _ => {}
    }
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
        By::Closed => "Closed in the last seven days".into(),
        By::State(key) => shown.tracker.state_name(key).to_owned(),
        By::Sprint(None) => "no sprint".into(),
        By::Sprint(Some(number)) => decide::sprint(shown.tracker.sprints().iter().find(|sprint| sprint.number == *number)?, shown.now),
        By::Priority(priority) => {
            crate::rules::PRIORITIES.get(usize::from(*priority)).filter(|name| !name.is_empty()).map_or("no priority", |name| name).into()
        }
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
    // Its name is in the first line, and that one is always in sight.
    let from = middle.saturating_sub(height / 2).min(first).min(lines.len().saturating_sub(height));
    let hidden = (from > 0, from + height < lines.len());
    (lines.into_iter().skip(from).take(height).map(|(_, line)| line).collect(), hidden)
}

/// Each line with the row it belongs to.
fn list(app: &App, shown: &Shown, theme: Theme, width: usize) -> Vec<(Option<usize>, Line<'static>)> {
    let mut lines = Vec::new();
    let chosen = app.row();
    // The keys are for the opened issue then, and only one place is shown reversed.
    let here = if app.opened.is_empty() { theme.chosen() } else { theme.title() };
    let row = std::cell::Cell::new(0);
    let add = |lines: &mut Vec<_>, one: Option<&Row>, texts: Vec<(String, String, Style)>| {
        for (index, (left, right, style)) in texts.into_iter().enumerate() {
            let is_here = index == 0 && row.get() == chosen;
            let sign = one.filter(|_| index == 0).map_or_else(|| if is_here { "> ".into() } else { "  ".into() }, |one| sign(app, is_here, one));
            let style = if is_here { here } else { style };
            lines.push((Some(row.get()), Line::styled(page::two(&format!("{sign}{left}"), &right, width), style)));
        }
        row.set(row.get() + 1);
    };
    // One issue in one line, with the same columns in the whole list.
    let first = |one: &Row, by: &By, columns: &Columns, indent: usize| {
        let is_here = row.get() == chosen;
        let mut spans = vec![Span::raw(format!("{}{}", sign(app, is_here, one), " ".repeat(indent)))];
        spans.extend(columns.line(shown, one, by, theme, width.saturating_sub(indent + 2)));
        // What is chosen is reversed as a whole. Colors in it would be hard to read.
        let line = if is_here { Line::styled(spans.iter().map(|span| span.content.as_ref()).collect::<String>(), here) } else { Line::from(spans) };
        (Some(row.get()), line)
    };
    let below = |lines: &mut Vec<_>, one: &Row| {
        for (left, right, style) in kept(app, shown, one, theme) {
            lines.push((Some(row.get()), Line::styled(page::two(&format!("  {left}"), &right, width), style)));
        }
        row.set(row.get() + 1);
    };
    let Some(page) = app.page() else {
        let all = shown.schedule().flat_map(|(_, rows)| rows).chain(shown.loose()).map(|row| (row, &By::Nothing));
        let columns = Columns::of(shown, all, width.saturating_sub(4));
        for (progress, rows) in shown.schedule() {
            add(&mut lines, None, milestone(shown, progress, theme));
            for one in rows {
                lines.push(first(one, &By::Nothing, &columns, 2));
                below(&mut lines, one);
            }
            if progress.open.len() > rows.len() {
                lines.push((None, Line::styled(format!("    {} more: open the milestone", progress.open.len() - rows.len()), theme.quiet())));
            }
        }
        if !shown.loose().is_empty() {
            lines.push((None, Line::styled(page::two("  No milestone", &format!("{} open", shown.loose().len()), width), theme.title())));
        }
        for one in shown.loose() {
            lines.push(first(one, &By::Nothing, &columns, 2));
            below(&mut lines, one);
        }
        if shown.found.is_some() {
            if shown.count(View::Milestones).0 == 0 {
                lines.extend(page::wrap(vec![Span::styled(nothing(app, shown), theme.quiet())], width).into_iter().map(|line| (None, line)));
            }
            return lines;
        }
        let mut said = |words: String| lines.push((None, Line::styled(page::fit(&format!("  {words}"), width), theme.quiet())));
        if shown.milestones.is_empty() {
            said("no milestones yet: trk milestone \"title\"".into());
        }
        if !shown.tracker.planning.in_order && shown.schedule().count() > 1 {
            said("agents take the highest priority first, across all milestones".into());
        }
        for (index, progress) in shown.closed_milestones().enumerate() {
            if index == 0 {
                lines.push((None, Line::styled("Closed milestones", theme.heading())));
            }
            let words = format!("{}  {}", progress.milestone.name(), page::clean(&progress.milestone.title));
            add(&mut lines, None, vec![(words, format!("{}/{}", progress.done, progress.all), theme.quiet())]);
        }
        return lines;
    };
    lines.extend(above(app, shown, theme, width).into_iter().map(|line| (None, line)));
    if page.sections.iter().all(|section| section.rows.is_empty()) {
        lines.extend(page::wrap(vec![Span::styled(nothing(app, shown), theme.quiet())], width).into_iter().map(|line| (None, line)));
    }
    let columns = Columns::of(shown, page.sections.iter().flat_map(|section| section.rows.iter().map(|row| (row, &section.by))), width.saturating_sub(2));
    for section in &page.sections {
        if let Some(name) = self::section(shown, &section.by) {
            lines.push((None, Line::styled(page::fit(&format!("{} · {}", page::clean(&name), section.rows.len()), width), theme.heading())));
        }
        for (one, depth) in section.rows.iter().zip(row::depths(&section.rows)) {
            let mut texts = match app.view {
                View::You => decision(shown, one, theme),
                View::Agents => claim(shown, one, theme),
                _ => {
                    lines.push(first(one, &section.by, &columns, depth.min(2) * 2));
                    below(&mut lines, one);
                    continue;
                }
            };
            texts.extend(kept(app, shown, one, theme));
            add(&mut lines, Some(one), texts);
        }
    }
    if let Some(earlier) = shown.earlier(app.view) {
        add(&mut lines, None, vec![(format!("{earlier} closed earlier"), format!("{} lists all", keys::sign(Act::Open)), theme.quiet())]);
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
    // Only what somebody has said. A line for each thing that is not known would look like something to do (UI-14).
    let said: Vec<String> = [doing(claim), claim.note.as_ref().map(|note| format!("note: {}", page::clean(note)))].into_iter().flatten().collect();
    if !said.is_empty() {
        lines.push((format!("  {}", said.join(" · ")), format!("last sign {} ago", since(shown.now, claim.last)), theme.quiet()));
    }
    let alarm = match claim.quiet {
        Some(Quiet::PastDeadline) => Some("past its deadline".to_owned()),
        Some(Quiet::Hours(hours)) => Some(format!("nothing heard for {}", ago(hours * 3600))),
        _ => None,
    };
    lines.extend(alarm.map(|words| (format!("  ! {words}. If the agent is gone, {} frees the issue", keys::sign(Act::Release)), String::new(), theme.alarm())));
    lines
}

fn who(claim: &Claim) -> String {
    page::clean(&claim.agent.as_ref().map_or_else(|| claim.member.clone(), |agent| format!("{} ({agent})", claim.member)))
}

fn doing(claim: &Claim) -> Option<String> {
    match &claim.doing {
        Some((step, done, all)) => Some(format!("{}/{all} {}", done + 1, page::clean(step))),
        None if claim.next.is_empty() => None,
        None => Some(format!("next: {}", page::clean(&claim.next))),
    }
}

fn notes(count: usize) -> String {
    format!("{count} note{}", if count == 1 { "" } else { "s" })
}

/// What ending a claim takes from whom, and what becomes of it.
pub fn held(shown: &Shown, row: &Row, claim: &Claim) -> String {
    let name = shown.tracker.name(row.issue.number);
    let (since, last) = (since(shown.now, claim.since), since(shown.now, claim.last));
    let mut words = format!(
        "End the claim of {} on {name}? Held for {since} on {}, last sign {last} ago{}. ",
        who(claim),
        claim.machine,
        doing(claim).map(|step| format!(", {step}")).unwrap_or_default()
    );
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

pub const ASKED: &str = "question open";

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
            Obstacle::Question(_) => ASKED.into(),
            Obstacle::PartOf(batch) => format!("in batch {}", tracker.name(*batch)),
            Obstacle::NotPlanned(now) if *now == state::REVIEW => "to review".into(),
            Obstacle::NotPlanned(now) if row.waits_for.is_empty() => tracker.state_name(now).to_owned(),
            Obstacle::NotPlanned(now) => format!("{}, waits for {}", tracker.state_name(now), names(tracker, &row.waits_for)),
            Obstacle::Assigned(member) => format!("for {member}"),
            Obstacle::Blocked(by) => format!("waits for {}", names(tracker, by)),
            Obstacle::PartBlocked { by, .. } => format!("waits for {}", names(tracker, by)),
            Obstacle::HasParts(parts) => {
                if parts.len() == 1 {
                    "waits for a part".into()
                } else {
                    format!("waits for {} parts", parts.len())
                }
            }
        },
        _ => String::new(),
    }
}

fn subject(app: &App, shown: &Shown, theme: Theme, link: Option<usize>, width: usize) -> Page {
    match app.subject() {
        None => Page::default(),
        Some(Item::Earlier) => Page::of(Line::styled(format!("{} lists all closed issues", keys::sign(Act::Open)), theme.quiet())),
        Some(Item::Milestone(number)) => match shown.milestones.iter().find(|progress| progress.milestone.number == number) {
            Some(progress) => page::milestone(shown, progress, theme, link, width),
            None => Page::default(),
        },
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
