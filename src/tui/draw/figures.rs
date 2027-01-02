//! The tab with the figures: areas beside and below each other on one page, which scrolls with the chosen row.
use super::{
    Theme,
    chart::{Curve, calendar, curves},
    look::Stage,
    scrollbar::more,
};
use crate::{
    tui::{
        app::{App, Shown, Spot},
        figures::{Area, Entry, Picture, Sign, areas, time},
        page,
    },
    work::{Day, Period},
};
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};

type Lines = Vec<(Option<usize>, Line<'static>)>;

/// One area with its frame, and where it stands on the page.
struct Placed {
    column: usize,
    y: usize,
    lines: Lines,
}

pub(super) fn figures(frame: &mut Frame, app: &App, shown: &Shown, theme: Theme, place: Rect, (boxed, active): (bool, bool)) {
    /// An area needs so much for a title with its value.
    const COLUMN: usize = 56;
    let columns = if boxed { (usize::from(place.width) / COLUMN).clamp(1, 3) } else { 1 };
    let width = (usize::from(place.width) + 1) / columns - 1;
    let chosen = app.row();
    let is_active = active && app.opened.is_empty();
    // A curve with its rows is seen at once in the lowest window too.
    let tall = (usize::from(place.height) / 6).clamp(4, 9);
    let mut ends = vec![0; columns];
    let mut first = 0;
    let areas = areas(shown, app.period);
    if areas.is_empty() {
        frame.render_widget(Paragraph::new("no issue yet, so there is nothing to count").style(theme.quiet()), place);
        return;
    }
    let mut all: Vec<Placed> = Vec::new();
    for area in &areas {
        let lines = framed(area, shown, app.period, (theme, width, boxed), (first, tall), (chosen, is_active));
        first += area.entries.iter().filter(|entry| entry.item.is_some()).count();
        // The first of the shortest ones, so that the order is the one of reading.
        let column = (0..columns).min_by_key(|column| ends[*column]).unwrap_or_default();
        all.push(Placed { column, y: ends[column], lines });
        ends[column] += all.last().map_or(0, |placed| placed.lines.len());
    }
    let (height, end) = (usize::from(place.height), ends.into_iter().max().unwrap_or_default());
    // The whole area of the chosen row is in sight, because its picture belongs to it.
    let about = all.iter().find(|placed| placed.lines.iter().any(|(row, _)| *row == Some(chosen)));
    let mut tops = app.tops.borrow_mut();
    let top = tops.entry((app.view as usize, 0)).or_default();
    if let Some(about) = about {
        let at = about.y + about.lines.iter().position(|(row, _)| *row == Some(chosen)).unwrap_or_default();
        *top = (*top).max((about.y + about.lines.len()).saturating_sub(height)).min(about.y);
        *top = (*top).max((at + 1).saturating_sub(height));
    }
    *top = (*top).min(end.saturating_sub(height));
    for Placed { column, y, lines } in all {
        let x = place.x + (column * (width + 1)) as u16;
        for (at, (row, line)) in lines.into_iter().enumerate().filter(|(at, _)| (*top..*top + height).contains(&(y + at))) {
            let spot = Rect { x, y: place.y + (y + at - *top) as u16, width: width as u16, height: 1 };
            frame.render_widget(Paragraph::new(line), spot);
            if let Some(row) = row {
                app.spot(spot, Spot::Row(row));
            }
        }
    }
    let read = ((*top + height) * 100).checked_div(end).unwrap_or_default().min(100);
    // Above the page, because a number may stand at the end of its first line.
    more(
        frame,
        theme,
        (place.x + (columns * (width + 1)) as u16 - if boxed { 3 } else { 2 }, place.y - 1),
        (*top > 0, *top + height < end),
        &format!("{read} %"),
    );
}

/// Its lines with a frame around them, or below a rule where there is no room at the sides.
fn framed(
    area: &Area,
    shown: &Shown,
    period: usize,
    (theme, width, boxed): (Theme, usize, bool),
    (first, tall): (usize, usize),
    (chosen, is_active): (usize, bool),
) -> Lines {
    let room = width.saturating_sub(if boxed { 4 } else { 1 });
    let mut lines: Lines = picture(area.picture, shown, period, theme, (room, tall)).into_iter().map(|line| (None, line)).collect();
    let mut row = first;
    for entry in &area.entries {
        let line = entry_line(entry, theme, room);
        lines.push(match entry.item {
            Some(_) => (Some(row), if row == chosen { page::plain(&line, theme.chosen()) } else { line }),
            None => (None, line),
        });
        row += usize::from(entry.item.is_some());
    }
    let active = is_active && (first..row).contains(&chosen);
    let edge = if active { theme.accent() } else { theme.quiet() };
    // Where the time matters it is said, because the line with the choice has no room in a low window.
    let more = match area.picture {
        Picture::Flow => format!(", {}", time(period)),
        Picture::Calendar => format!(", █ is up to {} changes a day", shown.figures.changes.iter().max().unwrap_or(&0)),
        _ => String::new(),
    };
    let mut title = vec![Span::styled(area.title.clone(), if active { theme.heading() } else { theme.title() })];
    title.push(Span::styled(more, theme.quiet()));
    let mut upper = vec![Span::styled(if boxed { "╭─ " } else { "─ " }, edge)];
    upper.extend(page::cut(title, width.saturating_sub(6)));
    let used = upper.iter().map(Span::width).sum::<usize>() + 1 + usize::from(boxed);
    upper.extend([Span::raw(" "), Span::styled("─".repeat(width.saturating_sub(used)), edge)]);
    if !boxed {
        lines.insert(0, (None, Line::from(upper)));
        return lines;
    }
    upper.push(Span::styled("╮", edge));
    for (_, line) in &mut lines {
        let style = std::mem::take(&mut line.style);
        line.spans.iter_mut().for_each(|span| span.style = style.patch(span.style));
        let space = " ".repeat(room.saturating_sub(line.width()));
        line.spans.splice(0..0, [Span::styled("│", edge), Span::styled(" ", style)]);
        line.spans.extend([Span::styled(space, style), Span::styled(" ", style), Span::styled("│", edge)]);
    }
    lines.insert(0, (None, Line::from(upper)));
    lines.push((None, Line::styled(format!("╰{}╯", "─".repeat(width.saturating_sub(2))), edge)));
    lines
}

fn entry_line(entry: &Entry, theme: Theme, width: usize) -> Line<'static> {
    /// What stands before a bar.
    const NAME: usize = 19;
    let (sign, style) = match entry.sign {
        Sign::Nothing => (String::new(), if entry.item.is_some() { Style::new() } else { theme.quiet() }),
        Sign::Stage(stage) => (format!("{} ", stage.sign()), theme.stage(stage)),
        Sign::Priority(priority) => (format!("{} ", crate::tui::cells::mark(priority)), theme.priority(priority)),
    };
    let wide = |text: &str| Span::raw(text).width();
    let words = if sign.is_empty() { style } else { Style::new() };
    let right = vec![Span::styled(entry.value.clone(), if entry.item.is_some() { theme.title() } else { Style::new() })];
    let Some((count, most)) = entry.bar else {
        return Line::from(page::ends(vec![Span::styled(sign, style), Span::styled(entry.words.clone(), words)], right, width));
    };
    let name = page::fit(&entry.words, NAME - 3);
    let name = format!("{name}{}", " ".repeat(NAME.saturating_sub(wide(&sign) + wide(&name))));
    let room = width.saturating_sub(NAME + wide(&most.to_string()) + 2);
    // Even a single one is seen.
    let full = if count == 0 { 0 } else { (count * room).checked_div(most).unwrap_or_default().max(1) };
    Line::from(page::ends(vec![Span::styled(sign, style), Span::raw(name), Span::styled("█".repeat(full), style)], right, width))
}

fn picture(picture: Picture, shown: &Shown, period: usize, theme: Theme, (width, height): (usize, usize)) -> Vec<Line<'static>> {
    let Some(Period { days, .. }) = shown.figures.periods.get(period) else { return Vec::new() };
    let curve = |value: fn(&Day) -> usize, style: Style, filled: bool| Curve { values: days.iter().map(value).collect(), style, filled };
    let mut lines = match picture {
        Picture::Nothing => return Vec::new(),
        Picture::Calendar => {
            // 1970-01-01 was a Thursday.
            let weekday = (shown.now.0 / 86_400 + 3) % 7;
            return calendar(&shown.figures.changes, weekday as usize, theme, width);
        }
        Picture::Flow => {
            curves(&[curve(|day| day.finished, theme.good(), true), curve(|day| day.created, theme.stage(Stage::Ready), false)], theme, width, height)
        }
        Picture::Open => curves(&[curve(|day| day.open, theme.accent(), true)], theme, width, height),
    };
    if let (Some(from), Some(to)) = (days.first(), days.last()) {
        let day = |day: &Day| day.at.to_string()[..10].to_owned();
        lines.push(Line::styled(page::two(&format!("  {}", day(from)), &day(to), width), theme.quiet()));
    }
    lines
}
