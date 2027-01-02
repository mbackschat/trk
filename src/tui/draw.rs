//! Draws the state.

mod boxes;
mod chart;
mod documents;
mod figures;
mod help;
mod lists;
mod look;
mod notice;
mod scrollbar;
mod settings;

use super::{
    app::{App, Bar, Field, Item, Scrolls, Shown, Spot, Tone},
    decide::{self, Dialog, Pick, Ticks},
    figures::{behind as figures_behind, time},
    keys::{self, Act, Binding, Place, View},
    page::{self, Page},
};
use crate::{
    rules::{Time, Tracker},
    tracker::{Collected, Standing},
    work::{Claim, Row},
};
use boxes::{asked, field};

pub use lists::{FOLDED, OPENED, due, held, standing};
use lists::{board, list, section};
pub use look::{Stage, Theme, pie};
use look::{padded, pane, pulse};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
};
use tui_input::Input;

/// Below this not even one row could be read.
pub const SMALLEST: (u16, u16) = (20, 6);
/// From here on the issue has room beside the list.
const WIDE: u16 = 100;
/// Below this height only what is needed has a line.
const LOW: u16 = 10;
/// From here on a box has a frame.
const FRAMED: u16 = 20;
/// From here on the fields of the search have a line.
const TALL: u16 = 24;
/// Below this width hints are said in short.
const NARROW: usize = 52;

pub fn draw(frame: &mut Frame, app: &mut App, theme: Theme) {
    app.no_spots();
    let area = frame.area();
    if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
        let text =
            format!("trk tui needs {} x {} characters, and here are {} x {}. {} quits", SMALLEST.0, SMALLEST.1, area.width, area.height, keys::sign(Act::Quit));
        frame.render_widget(Paragraph::new(page::wrap(vec![Span::raw(text)], area.width.into())), area);
        return;
    }
    let feet = feet(theme, area);
    let boxed = area.width >= WIDE;
    let has_bar = boxed && area.height >= TALL;
    let mut searching = search(app, theme, area.width.into(), has_bar);
    // There a row is worth more than the hint. A search itself is always shown.
    if area.height < LOW && app.filter.is_empty() && typed(app).is_none() {
        searching.clear();
    }
    let counts = app.view == View::Figures && (app.opened.is_empty() || boxed);
    let papers = app.view == View::Documents && app.opened.is_empty();
    let sets = app.view == View::Settings && app.opened.is_empty();
    let menus = if has_bar && !counts && !papers && !sets { fields(app, theme, area.width.into()) } else { Vec::new() };
    let [head, search, bar, upper, body, lower, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(searching.len().min(usize::from(area.height) / 3) as u16),
        Constraint::Length(u16::from(!menus.is_empty() || has_bar && (counts || papers || sets))),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(feet as u16),
    ])
    .areas(area);
    let (line, tabs) = header(app, theme, area.width.into());
    frame.render_widget(Paragraph::new(line), head);
    // The name of the project, if there is room for it.
    if let Some((_, from, _)) = tabs.first().filter(|(_, from, _)| *from > 2) {
        app.spot(Rect { x: 1, width: from - 2, ..head }, Spot::Key(Act::Projects));
    }
    for (view, from, width) in tabs {
        app.spot(Rect { x: from, width, ..head }, Spot::Tab(view));
    }
    frame.render_widget(Paragraph::new(searching), search);
    if typed(app).is_none() {
        app.spot(search, Spot::Key(Act::Filter));
        if !app.filter.is_empty() {
            // The words at its end.
            app.spot(Rect { x: search.right().saturating_sub(search.width / 4), width: search.width / 4, ..search }, Spot::Key(Act::Clear));
        }
    }
    if counts {
        let spans = [
            Span::styled(" Time: ", theme.quiet()),
            Span::styled(time(app.period), theme.heading()),
            Span::styled(" ▾", theme.accent()),
            Span::styled(if app.filter.is_empty() { "" } else { "   counts all issues, also those that the search hides" }, theme.quiet()),
        ];
        if app.opened.is_empty() {
            app.spot(Rect { width: bar.width.min(36), ..bar }, Spot::Key(Act::Fields));
        }
        frame.render_widget(Paragraph::new(Line::from(spans.to_vec())), bar);
    }
    if let Some(shown) = app.shown.as_ref().filter(|_| papers) {
        frame.render_widget(Paragraph::new(Line::from(documents::counted(shown, theme))), bar);
    }
    if sets {
        let words =
            format!(" Each row says what holds now. {} changes it, and what is for everybody is stored only after one more question", keys::sign(Act::Open));
        frame.render_widget(Paragraph::new(page::fit(&words, bar.width.into())).style(theme.quiet()), bar);
    }
    let mut x = bar.x;
    for (field, spans) in &menus {
        let width = spans.iter().map(Span::width).sum::<usize>() as u16;
        app.spot(Rect { x, width: width.saturating_sub(1), ..bar }, Spot::Menu(*field));
        x += width;
    }
    // It chooses nothing and stands only where there are sections.
    let section = if menus.is_empty() || app.view != View::Work { Vec::new() } else { menu("List by", app.by.name().to_lowercase(), Style::new(), theme) };
    let wide = section.iter().map(Span::width).sum::<usize>() as u16;
    let section = if x + wide > bar.right() { Vec::new() } else { section };
    if !section.is_empty() {
        app.spot(Rect { x, width: wide - 1, ..bar }, Spot::Key(Act::Sections));
    }
    frame.render_widget(Paragraph::new(menus.iter().flat_map(|(_, spans)| spans.clone()).chain(section.clone()).collect::<Line>()), bar);
    (app.height, app.width) = (body.height.into(), usize::from(area.width).saturating_sub(if boxed { 4 } else { 0 }));
    app.two_panes = boxed;
    if !boxed {
        frame.render_widget(Paragraph::new("─".repeat(area.width.into())).style(theme.quiet()), lower);
    }
    let middle = Rect { y: upper.y, height: 1 + body.height + u16::from(boxed), ..area };
    // These two are about no issue in particular.
    let whole = app.over.is_some() || matches!(app.dialog, Some(Dialog::Keys { .. }));
    let asks = app.over.is_some() || app.dialog.is_some() && typed(app).is_none() && app.shown.is_some();
    let floats = asks && (boxed || area.height >= FRAMED);
    if !asks {
        behind(frame, app, theme, middle, boxed, (true, 0));
    } else if let Some(field) = choosing(app) {
        behind(frame, app, theme, middle, boxed, (false, 0));
        dim(frame, &[bar, search, foot]);
        // Below the name that it belongs to, as a menu opens everywhere.
        let before = menus.iter().take_while(|(one, _)| Some(*one) != field).flat_map(|(_, spans)| spans).map(Span::width).sum::<usize>();
        let is_section = matches!(app.dialog, Some(Dialog::Choose { what: Pick::Sections, .. })) && !section.is_empty();
        let before = if is_section || field.is_some_and(|field| menus.iter().any(|(one, _)| *one == field)) { before as u16 } else { 0 };
        popover(frame, app, theme, middle, Stands::Below(before), floats);
    } else if boxed {
        // Over a window the question stands below it, and how high it is shows only once it is drawn.
        let in_window = !whole && app.part().is_none() && has_window(app);
        // The last line stays free, because it says there what is not stored yet.
        let below = Rect { y: middle.y + middle.height / 3, height: (middle.height - middle.height / 3).saturating_sub(1), ..middle };
        let question = if in_window { popover(frame, app, theme, below, Stands::Bottom, floats) + 1 } else { 0 };
        let (left, right) = behind(frame, app, theme, middle, boxed, (false, question));
        // What it is about stays as it is. A new issue is about nothing that stands there.
        let evidence = right.filter(|_| !whole && app.part().is_none());
        // Colors are tried on everything.
        if app.previewed().is_none() {
            dim(frame, &[foot, evidence.unwrap_or_default()]);
        }
        let place = evidence.and(left).map_or(middle, |left| Rect { width: left.width, ..middle });
        let (place, stands) = match evidence.filter(|_| app.chooses_setting().is_some()) {
            Some(page) => (page, Stands::Page),
            None if in_window => (below, Stands::Bottom),
            None => (place, Stands::Middle),
        };
        popover(frame, app, theme, place, stands, floats);
    } else if whole {
        popover(frame, app, theme, middle, Stands::Middle, floats);
    } else {
        // What is asked stands below the evidence, so that both can be read.
        let all = middle.height;
        // Nothing above helps with a new issue, and in a low window both would be too short.
        let most = match () {
            () if all < LOW => all,
            () if app.part().is_some() => all - 2,
            () => all * 2 / 3,
        };
        let below = Rect { y: middle.bottom() - most, height: most, ..middle };
        let used = popover(frame, app, theme, below, Stands::Bottom, floats);
        let above = Rect { height: (all - used).saturating_sub(u16::from(floats)), ..middle };
        let (_, evidence) = behind(frame, app, theme, above, boxed, (false, 0));
        // Without a place beside each other it is the same: only what is asked and what it is about keep their light.
        if app.previewed().is_none() {
            dim(frame, &[foot, Rect { y: middle.bottom() - used, height: used, ..middle }, evidence.unwrap_or_default()]);
        }
    }
    let (lines, spots) = footer(app, theme, area.width.into(), feet, !floats);
    let above = lines.len().saturating_sub(foot.height.into()) as u16;
    tell(app, foot, spots);
    // A box over everything has the sign there that it goes on.
    let mut free = if boxed && !matches!(app.view, View::Board | View::Figures) { area.width / 2 } else { area.width }.saturating_sub(2);
    if let Some(words) = outgoing(app, theme, area.width.into()).filter(|_| !whole) {
        let width = words.width() as u16;
        let from = area.right().saturating_sub(width + 2);
        free = free.min(from - area.x);
        frame.render_widget(Paragraph::new(words), Rect { x: from, width, ..lower });
    }
    notice::notice(frame, app, theme, Rect { x: area.x + 2, width: free.saturating_sub(2), ..lower }, asks);
    let foot = Rect { y: foot.y - above, height: foot.height + above, ..foot };
    frame.render_widget(Clear, foot);
    frame.render_widget(Paragraph::new(lines), foot);
    if let Some(place) = app.pointed_at() {
        let buffer = frame.buffer_mut();
        for at in place.intersection(buffer.area).positions() {
            if buffer[at].symbol() != " " {
                buffer[at].modifier.insert(Modifier::UNDERLINED);
            }
        }
    }
}

/// Where keys stand that were drawn in this place.
fn tell(app: &App, place: Rect, spots: Vec<(usize, u16, u16, Act)>) {
    for (line, x, width, act) in spots.into_iter().filter(|(line, ..)| *line < usize::from(place.height)) {
        app.spot(Rect { x: place.x + x, y: place.y + line as u16, width, height: 1 }.intersection(place), Spot::Key(act));
    }
}

/// Takes the light from everything but these, so that one look finds what is asked.
fn dim(frame: &mut Frame, except: &[Rect]) {
    let (area, buffer) = (frame.area(), frame.buffer_mut());
    for place in area.positions().filter(|place| !except.iter().any(|rect| rect.contains(*place))) {
        buffer[place].modifier.insert(Modifier::DIM);
    }
}

/// Whether an opened issue stands in a window over a tab that fills the whole width. Beside a list it has a place of its own.
fn has_window(app: &App) -> bool {
    !app.opened.is_empty() && matches!(app.view, View::Board | View::Figures)
}

/// The menu of the search that is open, and for which field. None inside if it is the one with all fields.
fn choosing(app: &App) -> Option<Option<Field>> {
    match app.dialog.as_ref().filter(|_| app.over.is_none())? {
        Dialog::Choose { what: Pick::Field | Pick::Period | Pick::Sections | Pick::Elsewhere, .. } => Some(None),
        Dialog::Choose { what: Pick::Value(field), .. } | Dialog::Check { what: Ticks::Shown(field), .. } => Some(Some(*field)),
        _ => None,
    }
}

/// Where a box stands in the place that it is given.
#[derive(Clone, Copy)]
enum Stands {
    Middle,
    Bottom,
    /// Under the line above, from this column on.
    Below(u16),
    /// In all of it, in place of the page that has named the choices.
    Page,
}

/// A dialog or the help in a box over the rest, with its keys in the lower edge and the one that closes it in the upper. Returns its height. In a
/// low window every line is needed, so there it has a rule above and its keys in the footer.
fn popover(frame: &mut Frame, app: &mut App, theme: Theme, place: Rect, stands: Stands, floats: bool) -> u16 {
    /// Texts are read best up to here.
    const MOST: u16 = 92;
    /// The keys have room in its lower edge, also beside the sign that there is more.
    const LEAST: u16 = 54;
    let room = if floats && place.width >= LEAST + 8 { place.width - 4 } else { place.width };
    let sides = if floats { 4 } else { 0 };
    let is_page = matches!(stands, Stands::Page);
    let mut width = if is_page { place.width } else { room.min(MOST) };
    let at = app.place();
    let close = leaves(at).map(|(words, _)| words).unwrap_or_default();
    let inner = |width: u16| usize::from(width.saturating_sub(sides));
    let mut spots = Vec::new();
    let (title, mut lines, mut seen) = if let Some(scroll) = app.over {
        ("The same as commands".to_owned(), commands(app, theme, inner(width)), scroll)
    } else {
        let (Some(dialog), Some(shown)) = (&app.dialog, &app.shown) else { return 0 };
        // A menu is as wide as its words.
        if floats && matches!(stands, Stands::Below(_)) {
            let asked = asked(app, shown, dialog, theme, inner(width));
            let widest = asked.lines.iter().map(|line| Span::raw(line.to_string().trim_end()).width()).max().unwrap_or_default();
            width = (widest as u16 + sides + 1).max(LEAST).min(width);
        }
        let mut asked = asked(app, shown, dialog, theme, inner(width));
        if is_page {
            asked = settings::choosing(app, shown, theme, asked, inner(width));
        }
        spots = asked.spots;
        (asked.title, asked.lines, asked.place)
    };
    let name = format!("{title} {}", lines.len());
    // A text begins with room for some lines.
    if floats && app.part().is_none() && matches!(app.dialog, Some(Dialog::Write { .. })) && app.over.is_none() {
        lines.resize(lines.len().max(3), Line::default());
    }
    // A question that is longer than the edge stands in the box.
    let title = if floats && Span::raw(title.as_str()).width() + close.len() + 8 > width.into() {
        let words = page::wrap(vec![Span::styled(title, theme.heading())], inner(width));
        spots.iter_mut().for_each(|(line, ..)| *line += words.len());
        seen += words.len();
        lines.splice(0..0, words);
        Vec::new()
    } else if title.is_empty() {
        Vec::new()
    } else {
        vec![Span::styled(title, theme.heading())]
    };
    let edges = if floats { 2 } else { 1 };
    let height = if is_page { place.height } else { (lines.len() as u16).saturating_add(edges).min(place.height) };
    let (x, y) = match stands {
        Stands::Middle => ((place.width - width) / 2, (place.height - height) / 3),
        Stands::Bottom => ((place.width - width) / 2, place.height - height),
        Stands::Below(x) => (x.min(place.width - width), 0),
        Stands::Page => (0, 0),
    };
    let area = Rect { x: place.x + x, y: place.y + y, width, height };
    app.spot(frame.area(), Spot::Behind);
    app.spot(area, Spot::Inside);
    // A page has its own frame beside it.
    look::clear(frame, area, if is_page || !floats { area } else { place });
    let inside = pane(frame, theme, area, title, true, floats);
    let inside = padded(inside, floats);
    app.width = inside.width.into();
    let tall = usize::from(inside.height);
    let from = if app.over.is_some() {
        (app.length, app.height) = (lines.len(), tall);
        seen.min(lines.len().saturating_sub(tall))
    } else {
        let (above, below) = (spots.iter().all(|(line, ..)| *line >= seen), !spots.is_empty() && spots.iter().all(|(line, ..)| *line <= seen));
        if app.box_top.0 != name {
            // A page has been read before, so it begins with what can be chosen.
            let first = spots.iter().map(|(line, ..)| *line).min().filter(|_| is_page).unwrap_or_default();
            app.box_top = (name, first.saturating_sub(1));
        }
        // What stands before the first and after the last choice is reached with the keys as well.
        let top = match app.box_top.1 {
            _ if above && !is_page && !app.by_mouse => 0,
            _ if below && !is_page && !app.by_mouse => lines.len(),
            top => top,
        };
        let from = top.min(seen).max((seen + 1).saturating_sub(tall)).min(lines.len().saturating_sub(tall));
        app.box_top.1 = from;
        from
    };
    let mut rows = vec![None; lines.len()];
    for (line, _, spot) in &spots {
        if let (Some(row), Spot::Choice(at) | Spot::Point(at) | Spot::Letters(at, _)) = (rows.get_mut(*line), spot) {
            *row = Some(*at);
        }
    }
    let part = Bar { scrolls: Scrolls::Box, from, tall, all: lines.len(), rows: rows.into() };
    for (line, x, spot) in spots.into_iter().filter(|(line, ..)| (from..from + tall).contains(line)) {
        let x = (x as u16).min(inside.width);
        app.spot(Rect { x: inside.x + x, y: inside.y + (line - from) as u16, width: inside.width - x, height: 1 }, spot);
    }
    frame.render_widget(Paragraph::new(lines.into_iter().skip(from).take(tall).collect::<Vec<_>>()), inside);
    if !floats {
        scrollbar::more(frame, theme, (inside.right() - 1, area.y), part.hidden(), scrollbar::MORE);
        return height;
    }
    way_out(frame, app, theme, area);
    let lower = Rect { x: area.x + 1, y: area.bottom() - 1, width: area.width.saturating_sub(12), height: 1 };
    let (mut keys, spots) = signs(at, theme, lower.width.into(), 1, |binding| (!matches!(binding.act, Act::Close | Act::Back)).then(|| app.does(binding)));
    let keys = keys.remove(0);
    let width = (keys.width() as u16).saturating_sub(1).min(lower.width);
    if width > 2 {
        frame.render_widget(Clear, Rect { width, ..lower });
        frame.render_widget(Paragraph::new(keys), Rect { width, ..lower });
        tell(app, lower, spots);
    }
    let hidden = part.hidden();
    if !scrollbar::bar(frame, app, theme, area, part, true) {
        scrollbar::more(frame, theme, (area.right() - 1, lower.y), hidden, scrollbar::MORE);
    }
    height
}

/// The key that closes what has the keys, as it stands in the edge.
fn leaves(at: Place) -> Option<(String, Act)> {
    keys::at(at).find(|key| matches!(key.act, Act::Close | Act::Back)).map(|key| (format!(" {} {} ", key.sign, key.words), key.act))
}

/// That key at the right end of the upper edge, where it can be clicked.
fn way_out(frame: &mut Frame, app: &App, theme: Theme, area: Rect) {
    let Some((words, act)) = leaves(app.place()) else { return };
    let width = Span::raw(words.as_str()).width() as u16;
    let corner = Rect { x: area.right().saturating_sub(width + 2), y: area.y, width, height: 1 };
    frame.render_widget(Paragraph::new(words).style(Style::reset().patch(theme.tab())), corner);
    app.spot(corner, Spot::Key(act));
}

/// The list and the issue beside it, each in its frame, or the issue in a window over what fills the whole width. Returns where they are. They
/// are active or leave the last lines to a question.
fn behind(frame: &mut Frame, app: &mut App, theme: Theme, area: Rect, boxed: bool, (active, question): (bool, u16)) -> (Option<Rect>, Option<Rect>) {
    if area.height < 2 {
        return (None, None);
    }
    let mut height_of_page = None;
    let Some(shown) = &app.shown else {
        let words = if app.message.is_none() {
            "reading the tracker".into()
        } else {
            format!("nothing can be shown. {} tries again, {} quits", keys::sign(Act::Refresh), keys::sign(Act::Quit))
        };
        let inside = padded(pane(frame, theme, area, Vec::new(), false, boxed), boxed);
        frame.render_widget(Paragraph::new(words).style(theme.quiet()), inside);
        return (None, None);
    };
    let opened = app.opened.last().map(|opened| (opened.scroll, opened.link));
    let in_window = boxed && has_window(app);
    if matches!(app.view, View::Board | View::Figures) && (opened.is_none() || in_window) {
        if app.view == View::Board {
            board(frame, app, shown, theme, area, (boxed, active));
        } else {
            figures::figures(frame, app, shown, theme, area, (boxed, active));
        }
        if !in_window {
            return (None, None);
        }
        for place in area.positions() {
            frame.buffer_mut()[place].modifier.insert(Modifier::DIM);
        }
        app.spot(area, Spot::Behind);
    }
    // The project comes first, but not before what somebody has come for.
    let has_room = area.height >= if boxed { 14 } else { 10 };
    let area = if app.view == View::You && !shown.searched && has_room && (boxed || opened.is_none()) {
        let [line, rest] = Layout::vertical([Constraint::Length(if boxed { 3 } else { 1 }), Constraint::Min(1)]).areas(area);
        let inside = if boxed { pane(frame, theme, line, vec![Span::styled("Project", theme.heading())], false, true) } else { line };
        let (words, places) = pulse(shown, theme, inside.width.into());
        frame.render_widget(Paragraph::new(words), inside);
        for (from, width, spot) in places {
            app.spot(Rect { x: inside.x + from, width, height: 1, ..inside }, spot);
        }
        rest
    } else {
        area
    };
    let (left, right) = if in_window {
        let place = look::over(area, question);
        look::clear(frame, place, area);
        (None, Some(place))
    } else if boxed {
        let [left, right] = Layout::horizontal([Constraint::Percentage(50), Constraint::Min(1)]).areas(area);
        (Some(left), Some(right))
    } else if opened.is_some() || app.previewed().is_some() {
        (None, Some(area))
    } else {
        (Some(area), None)
    };
    if let Some(left) = left {
        // One for the air beside the lines of its frame, which the sign of the chosen row has on the other side.
        let (lines, heads) = list(app, shown, theme, usize::from(left.width).saturating_sub(if boxed { 3 } else { 0 }));
        let inside = pane(frame, theme, left, look::title(app, theme), opened.is_none() && active, boxed);
        let style = if opened.is_some() { theme.quiet() } else { Style::new() };
        app.spot(left, Spot::List);
        let (part, place) = window(frame, app, lines, (app.row(), 0), &heads, inside, style);
        where_in(frame, app, theme, left, (part, &place), (boxed, opened.is_none() && active));
    }
    if let Some(right) = right {
        let (scroll, link) = opened.unwrap_or_else(|| (app.scrolled(), None));
        let width = usize::from(right.width).saturating_sub(if boxed { 4 } else { 0 });
        let mut page = subject(app, shown, theme, link, width);
        let title_of_page: String = if page.facts.is_empty() { String::new() } else { page.title.iter().map(|span| span.content.as_ref()).collect() };
        // The chosen link stays in sight.
        let height = usize::from(right.height).saturating_sub(if boxed { 2 } else { 1 });
        let sought = page.found.filter(|_| app.opened.last().is_some_and(|opened| opened.seeks));
        let scroll = sought.map_or(scroll, |at| at.saturating_sub(2));
        let scroll = page.chosen.map_or(scroll, |at| scroll.max((at + 2).saturating_sub(height)).min(at));
        let last = page.lines.len().saturating_sub(height);
        // What it is about stays in sight as well, in the frame as soon as its own line is not any more.
        let mut title = std::mem::take(&mut page.title);
        if scroll.min(last) > 0 {
            title.extend([Span::styled(" · ", theme.quiet()), Span::styled(std::mem::take(&mut page.name), theme.title())]);
        }
        let inside = padded(pane(frame, theme, right, title, opened.is_some() && active, boxed), boxed);
        if let Some(title) = page.lines.first_mut().filter(|_| opened.is_some()) {
            title.push_span(" ".repeat(width.saturating_sub(title.width())));
            title.spans.iter_mut().for_each(|span| span.style = span.style.patch(theme.chosen()));
        }
        if let Some(opened) = app.opened.last_mut() {
            (opened.scroll, opened.seeks) = (scroll, false);
        }
        app.spot(right, Spot::Page);
        let first = scroll.min(last);
        let seen = |line: usize| (first..first + height).contains(&line).then(|| Rect { y: inside.y + (line - first) as u16, height: 1, ..inside });
        for (index, line) in page.links.iter().enumerate() {
            app.spot(seen(*line).unwrap_or_default(), Spot::Link(index));
        }
        // What is planned stands in the first lines and is changed there.
        app.spot(
            Rect { x: right.x + 3, y: right.y, width: if boxed && !title_of_page.is_empty() { title_of_page.chars().count() as u16 } else { 0 }, height: 1 },
            Spot::Key(Act::Sort),
        );
        for (words, act) in page.facts.iter().filter(|(words, _)| !words.is_empty()) {
            let found = page.lines.iter().enumerate().take(8).skip(1).find_map(|(at, line)| {
                let text = line.to_string();
                text.find(words.as_str()).map(|from| (at, Span::raw(text[..from].to_owned()).width()))
            });
            if let Some((place, from)) = found.and_then(|(at, from)| Some((seen(at)?, from as u16))) {
                app.spot(Rect { x: place.x + from, width: Span::raw(words.as_str()).width() as u16, ..place }, Spot::Key(*act));
            }
        }
        height_of_page = Some(height);
        (app.length, app.named) = (page.lines.len(), page.links);
        let read = ((first + height) * 100).checked_div(page.lines.len()).unwrap_or_default().min(100);
        let edge = if in_window { right.bottom() - 1 } else { right.y };
        let part = Bar { scrolls: Scrolls::Page, from: first, tall: height, all: page.lines.len(), rows: [].into() };
        let hidden = part.hidden();
        if !boxed || !scrollbar::bar(frame, app, theme, right, part, opened.is_some() && active) {
            scrollbar::more(frame, theme, (inside.right() - 1, edge), hidden, &format!("{read} %"));
        }
        frame.render_widget(Paragraph::new(page.lines.into_iter().skip(scroll.min(last)).take(height).collect::<Vec<_>>()), inside);
        // A question over it has the keys, and names the one that closes it.
        if in_window && active {
            way_out(frame, app, theme, right);
        }
    }
    if let Some(height) = height_of_page {
        app.height = height;
    }
    (left, right)
}

/// What the lists can be narrowed by, each with what holds now. Those without room are in the menu.
fn fields(app: &App, theme: Theme, width: usize) -> Vec<(Field, Vec<Span<'static>>)> {
    /// A longer value is read in the search itself.
    const VALUE: usize = 20;
    let Some(shown) = &app.shown else { return Vec::new() };
    let filter = typed(app).map_or_else(|| app.query(), |input| input.value().to_owned());
    let mut room = width;
    let one = |field: Field| {
        let now = field.now(shown, &filter)?;
        let (value, style) = match now.as_str() {
            "" if field == Field::Sort => ("as it is".into(), theme.quiet()),
            "" => ("all".into(), Style::new()),
            _ => (page::fit(&page::clean(&now), VALUE), theme.heading()),
        };
        Some((field, menu(field.name(), value, style, theme)))
    };
    let fits = |spans: &[Span]| {
        let used = spans.iter().map(Span::width).sum::<usize>();
        let fits = used <= room;
        room = room.saturating_sub(used);
        fits
    };
    let mut fits = fits;
    Field::ALL.into_iter().filter_map(one).take_while(|(_, spans)| fits(spans)).collect()
}

fn menu(name: &str, value: String, style: Style, theme: Theme) -> Vec<Span<'static>> {
    vec![Span::styled(format!(" {name}: "), theme.quiet()), Span::styled(value, style), Span::styled(" ▾ ", theme.accent()), Span::raw(" ")]
}

/// The search has one place, the line below the tabs: its name and key, what is typed, and what it has found (UI-25). Nobody finds a key that
/// only the help names. Where it cannot be used it takes no line.
fn search(app: &App, theme: Theme, width: usize, has_bar: bool) -> Vec<Line<'static>> {
    let label = Span::styled(" Search: ", theme.title());
    if let (Some(input), Some(Dialog::Write { wrong, .. })) = (typed(app), &app.dialog) {
        // The lists follow, and their number stands at the end, so that it does not move with each letter.
        let count = app.shown.as_ref().filter(|shown| shown.searched).map(|shown| format!("  {} ", found(app, shown))).unwrap_or_default();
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
    // An opened page that hides the list needs its line.
    if width < WIDE.into() && !app.opened.is_empty() {
        return Vec::new();
    }
    if app.filter.is_empty() {
        let (key, menu) = (keys::sign(Act::Filter), keys::sign(Act::Fields));
        let what = if app.view == View::Figures && app.opened.is_empty() { "the time" } else { "what to show" };
        // Those have no fields to choose by.
        let only_words = matches!(app.view, View::Documents | View::Settings);
        let words = if only_words {
            format!("press {key} to type")
        } else if width < NARROW {
            format!("{key} types, {menu} chooses")
        } else {
            format!("press {key} to type, {menu} to choose {what}")
        };
        let sorted = app.shown.as_ref().filter(|_| !has_bar).and_then(|shown| Field::Sort.now(shown, &app.query())).filter(|sort| !sort.is_empty());
        let sorted = sorted.map(|sort| format!(" · {}", page::clean(&sort))).unwrap_or_default();
        // Where no menu says it. It is no search, so it is not highlighted.
        let room = width.saturating_sub(label.width() + Span::raw(sorted.as_str()).width());
        return vec![Line::from(vec![label, Span::styled(page::fit(&words, room), theme.quiet()), Span::styled(sorted, theme.heading())])];
    }
    // Over the whole width, because a short list that hides something must not look complete.
    let found = app.shown.as_ref().filter(|shown| shown.filter == app.query()).map_or_else(|| "searching …".into(), |shown| found(app, shown));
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

/// A line with tabs, and where each of them stands.
type Tabs = (Line<'static>, Vec<(View, u16, u16)>);

fn header(app: &App, theme: Theme, width: usize) -> Tabs {
    let key = app.shown.as_ref().map_or("…", |shown| shown.tracker.key.as_str());
    // During a search all of them say how much fits.
    let count = |view: View| -> Option<usize> {
        let shown = app.shown.as_ref()?;
        match view {
            // They count all issues, also those that a search hides.
            View::Figures => None,
            // Options of a search are about issues.
            View::Settings if shown.words.is_empty() => None,
            // Until they have been read, nobody knows.
            _ if shown.searched => (view != View::Documents || shown.documents.is_some()).then(|| shown.count(view).0),
            View::Documents => None,
            View::You | View::Agents | View::Work | View::Backlog => Some(shown.count(view).0),
            View::Milestones => Some(shown.schedule().count()),
            View::Order | View::Board | View::Sprint | View::Settings => None,
        }
    };
    // From all that is worth knowing to the least that says where one is.
    let forms = [
        Form { title: 3, count: Count::All, longest: None, air: 3 },
        Form { title: 2, count: Count::All, longest: None, air: 2 },
        Form { title: 0, count: Count::All, longest: None, air: 2 },
        Form { title: 0, count: Count::You, longest: None, air: 2 },
        Form { title: 0, count: Count::You, longest: None, air: 1 },
        Form { title: 0, count: Count::You, longest: Some(4), air: 1 },
        Form { title: 0, count: Count::You, longest: Some(4), air: 0 },
        Form { title: 0, count: Count::You, longest: Some(3), air: 0 },
        Form { title: 0, count: Count::You, longest: Some(2), air: 0 },
    ];
    // What tells where a search has found something is worth more than whole names.
    let searched = app.shown.as_ref().is_some_and(|shown| shown.searched);
    let short = [1, 0].map(|air| Form { title: 0, count: Count::All, longest: Some(4), air });
    let forms = forms[..3].iter().chain(short.iter().filter(|_| searched)).chain(&forms[3..]);
    let line = |form: &Form| {
        let mut spans = Vec::new();
        if form.title > 0 {
            spans.push(Span::styled(format!(" trk · {key}"), theme.title()));
            let others = app.projects.iter().any(|one| !one.is_here);
            spans.extend(others.then(|| Span::styled(" ▾", theme.accent())));
            spans.push(Span::raw(" ".repeat(form.title)));
        }
        let wide = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>() as u16;
        let mut places = Vec::new();
        for view in app.tabs() {
            let (from, here) = (wide(&spans), view == app.view);
            let whole = if form.title == 3 || view != View::You { name(view) } else { "You" };
            // One that is that short stays whole, and so does the chosen one. Of the others three letters are enough, or two.
            let name: String = match form.longest {
                Some(longest) if !here && view != View::You && whole.len() > longest => whole.chars().take(longest.min(3)).collect(),
                _ => whole.into(),
            };
            let counts = form.count == Count::All || view == View::You;
            let count = count(view).filter(|_| counts).map(|count| format!(" {count}")).unwrap_or_default();
            let (sign, gap) = (keys::sign(Act::View(view)), if form.air == 0 { "" } else { " " });
            // The brackets say it as well where nothing can be shown reversed.
            if here {
                spans.push(Span::styled(format!("[{sign}{gap}{name}{count}]"), theme.tab()));
            } else {
                let waits = if view == View::You && count != " 0" { theme.stage(Stage::Person).patch(theme.title()) } else { Style::new() };
                spans.push(Span::styled(format!(" {sign}"), theme.heading()));
                spans.extend([Span::raw(format!("{gap}{name}")), Span::styled(count, waits), Span::raw(if form.air > 1 { " " } else { "" })]);
            }
            places.push((view, from, wide(&spans) - from));
            if form.air == 3 {
                spans.push(Span::raw(" "));
            }
        }
        (Line::from(spans), places)
    };
    let Some((mut line, places)) = forms.map(line).find(|(line, _)| line.width() <= width) else {
        return strip(app, theme, width, count(View::You));
    };
    // In the room that is left, so that the tabs do not change for it.
    let says = [" fetching …", "…"].into_iter().find(|words| app.fetching && line.width() + Span::raw(*words).width() <= width);
    line.spans.extend(says.map(|words| Span::styled(words, theme.quiet())));
    (line, places)
}

#[derive(PartialEq)]
enum Count {
    All,
    You,
}

/// How much of each tab the first line has room for.
struct Form {
    /// The spaces after the name of the project, or nought without it.
    title: usize,
    count: Count,
    /// A name with more letters is cut, except for the chosen one.
    longest: Option<usize>,
    /// The space between the tabs, and without any none after the key either.
    air: usize,
}

/// The chosen tab with as many of its neighbors as have room, first those before it, because what waits for somebody is the first of all. The
/// arrows say that there are others.
fn strip(app: &App, theme: Theme, width: usize, waiting: Option<usize>) -> Tabs {
    let tabs: Vec<View> = app.tabs().collect();
    let words = |view: View| match waiting {
        Some(waiting) if view == View::You => format!(" {} You {waiting} ", keys::sign(Act::View(view))),
        _ => format!(" {} {} ", keys::sign(Act::View(view)), if view == View::You { "You" } else { name(view) }),
    };
    let here = tabs.iter().position(|view| *view == app.view).unwrap_or_default();
    let (mut from, mut to) = (here, here + 1);
    // The last one has a place of its own at the end, because no number leads to it.
    let end = format!(" {}Set", keys::sign(Act::View(View::Settings)));
    let fits = |from: usize, to: usize| {
        let more = if to < tabs.len() { end.len() } else { 0 };
        tabs[from..to].iter().map(|view| Span::raw(words(*view)).width()).sum::<usize>() + 3 + more <= width
    };
    loop {
        if from > 0 && fits(from - 1, to) {
            from -= 1;
        } else if to < tabs.len() && fits(from, to + 1) {
            to += 1;
        } else {
            break;
        }
    }
    let mut spans = vec![Span::styled(if from > 0 { "‹" } else { " " }, theme.title())];
    let (mut places, mut x) = (Vec::new(), 1);
    for (at, view) in tabs.iter().enumerate().take(to).skip(from) {
        let words = words(*view);
        places.push((*view, x, words.len() as u16));
        x += words.len() as u16;
        spans.push(if at == here { Span::styled(format!("[{}]", words.trim()), theme.tab()) } else { Span::raw(words) });
    }
    spans.push(Span::styled(if to < tabs.len() { "›" } else { " " }, theme.title()));
    if to < tabs.len() && usize::from(x) + 1 + end.len() <= width {
        places.push((View::Settings, x + 1, end.len() as u16));
        spans.push(Span::styled(end, theme.heading()));
    }
    spans.extend((app.fetching || app.shown.is_none()).then(|| Span::styled("…", theme.quiet())));
    (Line::from(spans), places)
}

fn name(view: View) -> &'static str {
    match view {
        View::You => "For you",
        View::Agents => "Agents",
        View::Work => "Work",
        View::Backlog => "Backlog",
        View::Milestones => "Milestones",
        View::Order => "Order",
        View::Board => "Board",
        View::Documents => "Docs",
        View::Figures => "Stats",
        View::Sprint => "Sprint",
        View::Settings => "Settings",
    }
}

/// Lines with keys, and where each of them stands: its line, its first column and its width.
type Signs = (Vec<Line<'static>>, Vec<(usize, u16, u16, Act)>);

/// The keys of a place in as many lines as they need, up to `most`. What does not fit then is under ?, and that one is always named.
fn signs(place: Place, theme: Theme, width: usize, most: usize, says: impl Fn(&Binding) -> Option<&'static str>) -> Signs {
    let wanted: Vec<_> = keys::at(place).filter(|binding| binding.foot).filter_map(|binding| Some((binding, says(binding)?))).collect();
    // Kept free in the last line until it stands there.
    let mut help = wanted.iter().find(|(binding, _)| binding.act == Act::Help).map_or(0, |(binding, words)| binding.sign.len() + words.len() + 4);
    let (mut lines, mut used, mut spots) = (vec![Line::default()], 0, Vec::new());
    for (binding, words) in wanted {
        let part = [Span::styled(format!(" {}", binding.sign), theme.heading()), Span::raw(format!(" {words}  "))];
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
        spots.push((lines.len() - 1, used as u16, more as u16 + 1, binding.act));
        used += more + 2;
        if binding.act == Act::Help {
            help = 0;
        }
        lines.last_mut().expect("it begins with one").spans.extend(part);
    }
    (lines, spots)
}

/// How many lines the footer has. The same everywhere, so that nothing jumps when another row or tab offers other keys.
fn feet(theme: Theme, area: Rect) -> usize {
    const ROOMY: u16 = 20;
    let most = if area.height < ROOMY { 1 } else { 2 };
    [Place::List, Place::Issue].into_iter().map(|place| signs(place, theme, area.width.into(), most, |binding| Some(binding.words)).0.len()).max().unwrap_or(1)
}

fn footer(app: &App, theme: Theme, width: usize, height: usize, has_keys: bool) -> Signs {
    let offered = |binding: &Binding| app.offers(binding.act).then(|| app.does(binding));
    // A box names its own.
    let (mut lines, mut spots) = if has_keys { signs(app.place(), theme, width, height, offered) } else { Signs::default() };
    let quiet = |words: &str| vec![Line::styled(page::fit(&format!(" {words}"), width), theme.quiet())];
    let said = match &app.message {
        Some(message) => {
            let style = match message.tone {
                Tone::Done => theme.good(),
                Tone::No => theme.stage(Stage::Person),
                Tone::Failed => theme.alarm(),
                Tone::Told => theme.quiet(),
            };
            let words = message.lines().next().unwrap_or_default();
            // The advice often stands at the end, so it gets a second line before it is cut.
            let rows = page::laid(words, width.saturating_sub(3));
            let letters: Vec<char> = words.chars().collect();
            let text = |from: usize, to: usize| letters[from..to].iter().collect::<String>();
            let first = rows.first().map_or(0, |row| row.end);
            let mut said = vec![Line::from(vec![Span::styled(format!(" {} ", message.tone.sign()), style), Span::styled(text(0, first), theme.title())])];
            if let Some(second) = rows.get(1) {
                said.push(Line::styled(page::fit(&format!("   {}", text(second.start, letters.len())), width), theme.title()));
            }
            said
        }
        None if height > 1 && typed(app).is_some() => {
            quiet(&if app.replaces { "What you type replaces it. An arrow key goes on with it".into() } else { decide::What::Filter.title("") })
        }
        None if app.unused => quiet("Nothing is fetched while nobody is here. Any key goes on"),
        None => return (lines, spots),
    };
    // It ends in the last line, so that the keys above it stay where they are. In a low window the line above the keys makes room for it.
    lines.resize(height.max(said.len()), Line::default());
    let from = lines.len() - said.len();
    lines.splice(from.., said);
    spots.retain(|(line, ..)| *line < from);
    (lines, spots)
}

/// What has not been stored yet, in the line that is always there.
fn outgoing(app: &App, theme: Theme, width: usize) -> Option<Line<'static>> {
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
        words.push("storing next …".into());
    }
    let (back, now) = (keys::sign(Act::TakeBack), keys::sign(Act::SendNow));
    // The same from all that has to be known to the least, for a narrow window.
    let held = match (waiting, app.left, &app.problem) {
        (0, ..) if app.hold => vec![format!("what you decide is held until {now}")],
        (0, ..) => Vec::new(),
        (n, ..) if app.hold => vec![format!("{n} held · {back} takes it back · {now} stores it"), format!("{n} held, {now} stores")],
        (n, Some(seconds), None) => vec![
            format!("{n} not stored yet · by itself in {seconds} s · {back} takes it back · {now} stores it now"),
            format!("{n} not stored yet · by itself in {seconds} s · {back} back · {now} now"),
            format!("{n} not stored yet, {seconds} s"),
        ],
        (n, ..) => vec![format!("{n} not stored yet · {back} takes it back · {now} stores it now"), format!("{n} not stored yet")],
    };
    if sent > 0 {
        words.push(if app.sending { format!("storing {sent} …") } else { format!("{sent} may have arrived") });
    }
    for (n, word) in [
        (count(&|one| matches!(one.standing, Standing::Refused(_))), "refused".into()),
        (count(&|one| !own(one) && one.standing == Standing::Waiting), format!("from another screen, {now} stores")),
    ] {
        if n > 0 {
            words.push(format!("{n} {word}"));
        }
    }
    let room = width.saturating_sub(4);
    let line = |held: Option<&String>| format!(" {} ", words.iter().chain(held).map(String::as_str).collect::<Vec<_>>().join(" · "));
    if words.is_empty() && held.is_empty() {
        // Until the next decision, because the message about it is gone with the next key.
        let count = app.stored.len();
        let last = if count == 1 { "your last decision".into() } else { format!("your last {count} decisions") };
        return (count > 0).then(|| Line::styled(page::fit(&format!(" ✔ everybody has {last} "), room), theme.good()));
    }
    let text = held.iter().map(|held| line(Some(held))).find(|text| Span::raw(text.as_str()).width() <= room).unwrap_or_else(|| line(held.last()));
    Some(Line::styled(page::fit(&text, room), theme.stage(Stage::Person).patch(theme.title())))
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

/// Draws the lines around the chosen row, which has as many lines as carry its place. They stand still as long as it is in sight, and whoever
/// uses the keys sees what comes next. Returns whether there are others above and below. `list` tells the columns of the board apart.
fn window(
    frame: &mut Frame,
    app: &App,
    lines: Vec<(Option<usize>, Line<'static>)>,
    (row, list): (usize, usize),
    heads: &[lists::Head],
    area: Rect,
    style: Style,
) -> (Bar, String) {
    let height = usize::from(area.height);
    let first = lines.iter().position(|(at, _)| *at == Some(row)).unwrap_or_default();
    let last = lines.iter().rposition(|(at, _)| *at == Some(row)).unwrap_or_default();
    // What is not to be done here is counted by itself: what others work on, and what was closed a short time ago.
    let apart = [crate::work::By::Worked, crate::work::By::Closed].map(Spot::Fold);
    let part = |line: usize| heads.iter().filter(|(head, spot, _)| *head <= line && apart.contains(spot)).count();
    let own = part(first);
    let rows = || lines.iter().enumerate().filter(|(line, _)| part(*line) == own).filter_map(|(_, (at, _))| *at);
    let place = rows().min().zip(rows().max()).map(|(from, to)| format!("{} of {}", row.saturating_sub(from) + 1, to - from + 1)).unwrap_or_default();
    let margin = if app.by_mouse { 0 } else { (height / 4).min(2) };
    let mut tops = app.tops.borrow_mut();
    let top = tops.entry((app.view as usize, list)).or_default();
    let after = (*top).max((last + margin + 1).saturating_sub(height));
    // Its name is in the first line, and that one is always in sight.
    *top = after.min(first.saturating_sub(margin)).min(lines.len().saturating_sub(height));
    let from = *top;
    let part = Bar { scrolls: Scrolls::List(list), from, tall: height, all: lines.len(), rows: lines.iter().map(|(at, _)| *at).collect() };
    for (y, (index, (at, line))) in (area.y..area.bottom()).zip(lines.into_iter().enumerate().skip(from)) {
        let place = Rect { y, height: 1, ..area };
        frame.render_widget(Paragraph::new(line).style(style), place);
        if let Some(row) = at {
            app.spot(place, Spot::Row(row));
        }
        if let Some((_, spot, sign)) = heads.iter().find(|(line, ..)| *line == index) {
            let place = sign.map_or(place, |from| Rect { x: place.x + from, width: 2, ..place }.intersection(place));
            app.spot(place, spot.clone());
        }
    }
    (part, place)
}

/// How much of a list is seen, and which of its rows is chosen. A bar cannot say that, so it stands in words beside it.
fn where_in(frame: &mut Frame, app: &App, theme: Theme, area: Rect, (part, place): (Bar, &str), (boxed, active): (bool, bool)) {
    let hidden = part.hidden();
    let end = (area.right() - u16::from(boxed), area.y);
    if boxed && scrollbar::bar(frame, app, theme, area, part, active) {
        scrollbar::say(frame, theme, (end.0 - 1, end.1), place);
    } else {
        scrollbar::more(frame, theme, (end.0 - 1, end.1), hidden, place);
    }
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
        Some(Item::Figure(place)) => figures_behind(shown, app.period, place)
            .map_or_else(Page::default, |(title, issues)| page::several(shown, "Figure", &title, &issues, theme, link, width)),
        Some(Item::Document(place)) => shown.document(place).map_or_else(Page::default, |one| documents::page(shown, one, theme, link, width)),
        Some(Item::Setting(place)) => settings::page(app, shown, place, theme, width),
        Some(Item::Folded(_)) if app.view == View::Documents => documents::folded(app, shown, theme, width),
        Some(item @ Item::Folded(_)) => {
            let Some((by, issues)) = app.within(item) else { return Page::default() };
            page::several(shown, "Folded", &section(shown, &by).map(|name| page::clean(&name)).unwrap_or_default(), &issues, theme, link, width)
        }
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
