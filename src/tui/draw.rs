//! Draws the state. Colors are the 16 of the terminal, so its own theme decides, and nothing is said by a color alone.

mod boxes;
mod lists;

use super::{
    app::{App, Item, Over, Shown},
    decide::{self, Dialog},
    keys::{self, Act, Place, View},
    page::{self, Page},
};
use crate::{
    rules::{Time, Tracker},
    tracker::{Collected, Standing},
    work::{Claim, Row},
};
use boxes::{asked, field};
use lists::{board, list};
pub use lists::{due, held, standing};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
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
    // On a milestone the keys of an issue give way to its own.
    let on_milestone = matches!(app.subject(), Some(Item::Milestone(_)));
    let promised = |act| match act {
        Act::Accept | Act::SendBack | Act::Answer => !on_milestone,
        Act::Only => on_milestone,
        Act::NextLink | Act::Open => app.place() != Place::Issue || !app.links().is_empty(),
        Act::NewMilestone => app.view == View::Milestones,
        _ => true,
    };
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

fn searched(title: &str, typed: &str) -> String {
    if typed.is_empty() { title.to_owned() } else { format!("{title}  /{}", page::clean(typed)) }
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

fn title(shown: &Shown, row: &Row) -> String {
    format!("{}  {}", shown.tracker.name(row.issue.number), page::clean(&row.issue.title))
}

pub fn names(tracker: &Tracker, numbers: &[u64]) -> String {
    const MOST: usize = 3;
    let names = numbers.iter().take(MOST).map(|n| tracker.name(*n)).collect::<Vec<_>>().join(", ");
    if numbers.len() > MOST { format!("{names} and {} more", numbers.len() - MOST) } else { names }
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

pub const ASKED: &str = "question open";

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
