//! The rows of every tab and the board, and the words that stand in them.
use super::{
    ASKED, Stage, Theme, ago, doing,
    look::{bar, pane, pie},
    more, name, names, notes, sign, since, title, who, window,
};
use crate::{
    rules::{self, Action, Obstacle, Quiet, Reason, Waits, state},
    tracker::Standing,
    tui::{
        app::{App, Kin, Shown, Spot},
        decide,
        keys::{self, Act, View},
        page,
        row::{self, Columns},
    },
    work::{By, Claim, Progress, Row, Section},
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use std::collections::BTreeSet;

/// From here on an edge has room for more than an arrow beside its name.
pub(super) const SMALL: u16 = 40;

/// The sections beside each other, with the same rows as the list. As many columns as can be read, around the chosen one.
pub(super) fn board(frame: &mut Frame, app: &App, shown: &Shown, theme: Theme, whole: Rect, boxed: bool) {
    // A frame takes two of it and the space beside it.
    let column = if boxed { 28 } else { 24 };
    let Some(page) = app.page() else { return };
    let mut columns: Vec<_> = page.sections.iter().filter(|section| !section.rows.is_empty()).collect();
    let above = above(app, shown, theme, whole.width.into());
    let area = Rect { y: whole.y + 1, height: whole.height - 1, ..whole };
    let [head, area] = Layout::vertical([Constraint::Length(above.len().min(5) as u16), Constraint::Min(1)]).areas(area);
    let is_free = above.is_empty();
    frame.render_widget(Paragraph::new(above), head);
    if columns.is_empty() {
        frame.render_widget(Paragraph::new(nothing(app, shown)).style(theme.quiet()), area);
        return;
    }
    // Where there is room, a state without issues shows that there are none, and a card can be dragged there.
    let empty = if shown.searched { Vec::new() } else { empty(shown, &columns, usize::from(area.width / column).saturating_sub(columns.len())) };
    for one in &empty {
        let place = columns.iter().position(|other| rank(shown, &other.by) > rank(shown, &one.by)).unwrap_or(columns.len());
        columns.insert(place, one);
    }
    // The place of the first row of each column among all rows.
    let first: Vec<usize> = columns.iter().scan(0, |next, column| Some(std::mem::replace(next, *next + column.rows.len()))).collect();
    let chosen = app.row();
    let here = first.iter().rposition(|from| *from <= chosen).unwrap_or_default();
    let most = usize::from(area.width / column).clamp(1, columns.len());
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
    // The frames take the place of the rule if nothing stands between.
    let area = if boxed && is_free && beside == 0 {
        whole
    } else {
        pane(frame, theme, whole, Vec::new(), false, false);
        area
    };
    let areas = Layout::horizontal(vec![Constraint::Fill(1); most]).spacing(1).split(area);
    for (place, area) in (from..from + most).zip(areas.iter()) {
        let column = columns[place];
        let mut title = heading(shown, &column.by, column.rows.len(), theme);
        let body = if boxed {
            pane(frame, theme, *area, title, place == here, true)
        } else {
            let [line, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(*area);
            title = page::cut(title, usize::from(area.width).saturating_sub(3));
            frame.render_widget(Paragraph::new(Line::from(title)), line);
            body
        };
        let width = usize::from(body.width);
        let mut lines = Vec::new();
        let leads = row::leads(&row::depths(column.rows.iter()));
        for (index, one) in column.rows.iter().enumerate() {
            let row = first[place] + index;
            let (title, more) = row::card(shown, one, &column.by, &leads[index], theme, width);
            for (at, mut text) in title.into_iter().enumerate() {
                text.spans.insert(0, Span::raw(if at == 0 { sign(app, row == chosen, one) } else { "  ".into() }));
                let text = Line::from(page::ends(page::mark(text.spans, &shown.words), Vec::new(), width));
                lines.push((Some(row), if row == chosen { page::plain(&text, theme.chosen()) } else { text }));
            }
            let unsent = shown.collected.iter().find(|kept| kept.decision.issue == Some(one.issue.number));
            let unsent = unsent.map(|kept| Line::styled(format!("    → {}", page::clean(&decide::words(&shown.tracker, &kept.decision))), theme.good()));
            let more = unsent.unwrap_or(more);
            if !more.spans.is_empty() {
                let line = Line::from(page::ends(more.spans, Vec::new(), width)).style(more.style);
                lines.push((Some(row), if row == chosen { page::plain(&line, theme.chosen()) } else { line }));
            }
        }
        // Cards with air between them are read faster, if all of them still have room.
        if boxed && lines.len() + column.rows.len() <= usize::from(body.height) {
            let mut before = None;
            let mut airy = Vec::new();
            for (at, line) in lines {
                if let Some(before) = before.filter(|before| *before != at) {
                    airy.push((before, Line::default()));
                }
                before = Some(at);
                airy.push((at, line));
            }
            lines = airy;
        }
        let row = if place == here { chosen } else { first[place] };
        let key = |by: &By| if let By::State(key) = by { Some(key.clone()) } else { None };
        if matches!(column.by, By::State(_) | By::Closed) {
            app.spot(*area, Spot::Column(first[place], column.rows.len(), key(&column.by)));
        }
        let (hidden, place) = window(frame, app, lines, (row, place + 1), &[], body, Style::new());
        // A narrow column needs its edge for its name.
        let place = if area.width < SMALL { "" } else { &place };
        self::more(frame, theme, (area.right() - u16::from(boxed), area.y), hidden, place);
    }
}

/// So many open states that nothing is in, in their order.
fn empty(shown: &Shown, columns: &[&Section], most: usize) -> Vec<Section> {
    let states = shown.tracker.states.iter().filter(|state| !matches!(Stage::of_state(&shown.tracker, &state.key), Stage::Done | Stage::Dropped));
    let mut all: Vec<Section> = states.map(|state| Section { by: By::State(state.key.clone()), rows: Vec::new() }).collect();
    all.retain(|one| columns.iter().all(|column| column.by != one.by));
    all.sort_by_key(|one| rank(shown, &one.by));
    all.truncate(most);
    all
}

/// Backlog comes after all that is planned, and only what is closed after that, as in the list.
fn rank(shown: &Shown, by: &By) -> usize {
    match by {
        By::State(key) if key == crate::rules::state::BACKLOG => usize::MAX - 1,
        By::State(key) => shown.tracker.states.iter().position(|state| state.key == *key).unwrap_or_default(),
        _ => usize::MAX,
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
pub(super) fn nothing(app: &App, shown: &Shown) -> String {
    if shown.searched {
        // The board shows the same issues as two others.
        let finds = |view: &View| *view != View::Board && (*view != View::Settings || !shown.words.is_empty());
        let others = app.tabs().filter(finds).map(|view| (view, shown.count(view).0));
        let others: Vec<_> =
            others.filter(|(_, count)| *count > 0).map(|(view, count)| format!("{} {} ({count})", keys::sign(Act::View(view)), name(view))).collect();
        return match (shown.filter == app.query(), others.is_empty()) {
            (false, _) => String::new(),
            (true, true) => "nothing fits the search. Add --all to it for closed issues".into(),
            (true, false) => format!("nothing here fits the search. Look in {}", others.join(", ")),
        };
    }
    match app.view {
        View::You => "nothing waits for you".into(),
        View::Agents => "nobody works on anything".into(),
        View::Order => {
            format!("nothing is planned for agents. In {} the key {} puts an issue into Todo", keys::sign(Act::View(View::Backlog)), keys::sign(Act::Sort))
        }
        View::Backlog => format!("everything is planned. {} writes down what comes to mind", keys::sign(Act::New)),
        View::Documents => "this checkout has no Markdown documents".into(),
        View::Work if shown.count(View::Backlog).1 > 0 => {
            format!("nothing is planned. In {} the key {} plans an issue", keys::sign(Act::View(View::Backlog)), keys::sign(Act::Sort))
        }
        _ => format!("no open issue. {} writes one down", keys::sign(Act::New)),
    }
}

/// What is to be known about the whole list, and new issues. Those have no number yet, so they are in no section.
fn above(app: &App, shown: &Shown, theme: Theme, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let (up, down) = (keys::sign(Act::Raise), keys::sign(Act::Lower));
    match app.view {
        View::Order if !shown.rank.is_empty() && shown.searched => {
            lines.push(Line::styled(page::fit("Here it stays the order in which agents take the work", width), theme.quiet()));
        }
        View::Backlog if !shown.rank.is_empty() && shown.searched => {
            lines.push(Line::styled(page::fit("Here it stays the order that people have given it", width), theme.quiet()));
        }
        View::Backlog if shown.count(View::Backlog).0 > 0 => {
            let words = format!("Nobody has planned these yet. {} plans or drops one, {up} and {down} move it", keys::sign(Act::Sort));
            lines.extend(page::wrap(vec![Span::styled(words, theme.quiet())], width));
        }
        View::Order if shown.tracker.planning.placed => {
            lines.extend(page::wrap(
                vec![Span::styled(format!("Agents take the first one that is ready. {up} and {down} move an issue"), theme.quiet())],
                width,
            ));
        }
        View::Order => {
            let words = format!(
                "Agents take the highest priority first, and within it the oldest. {up} and {down} move an issue, and agents follow that once the settings say so: {}",
                keys::sign(Act::View(View::Settings))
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
pub(super) fn section(shown: &Shown, by: &By) -> Option<String> {
    Some(match by {
        By::Nothing => return None,
        By::Closed => "Closed in the last seven days".into(),
        By::Milestone(None) => "No milestone".into(),
        By::Milestone(Some(number)) => {
            shown.tracker.milestones.iter().find(|one| one.number == *number).map(|one| format!("{}  {}", one.name(), one.title)).unwrap_or_default()
        }
        By::Label(key) => key.as_ref().map_or("No label", |key| shown.tracker.label_name(key)).into(),
        By::Assignee(name) => name.as_deref().unwrap_or("No assignee").into(),
        By::Parent(None) => "No parent".into(),
        By::Parent(Some(number)) => {
            let title = shown.issues.iter().find(|one| one.number == *number).map(|one| one.title.as_str()).unwrap_or_default();
            format!("{}  {title}", shown.tracker.name(*number))
        }
        By::State(key) => shown.tracker.state_name(key).to_owned(),
        By::Status(status) => status.clone(),
        By::Folder(folder) if folder.is_empty() => "The main folder".into(),
        By::Folder(folder) => folder.clone(),
        By::Sprint(None) => "no sprint".into(),
        By::Sprint(Some(number)) => decide::sprint(shown.tracker.sprints().iter().find(|sprint| sprint.number == *number)?, shown.now),
        By::Priority(priority) => {
            crate::rules::PRIORITIES.get(usize::from(*priority)).filter(|name| !name.is_empty()).map_or("no priority", |name| name).into()
        }
    })
}

/// The name of a section with its number of issues, in the color of those.
pub(super) fn heading(shown: &Shown, by: &By, count: usize, theme: Theme) -> Vec<Span<'static>> {
    let words = format!("{} · {count}", page::clean(&section(shown, by).unwrap_or_default()));
    let stage = match by {
        By::State(key) => Stage::of_state(&shown.tracker, key),
        By::Closed => Stage::Done,
        By::Status(status) if crate::tui::app::stage_of_status(status).is_some() => crate::tui::app::stage_of_status(status).expect("just asked"),
        By::Milestone(_) | By::Label(_) => return vec![Span::styled(words, theme.place().patch(theme.title()))],
        _ => return vec![Span::styled(words, theme.heading())],
    };
    vec![Span::styled(format!("{} {words}", stage.sign()), theme.stage(stage).patch(theme.title()))]
}

type Ends = (Vec<Span<'static>>, Vec<Span<'static>>);

/// What a section says at its end: that it is folded, and how much of it is done.
fn end_of_section(shown: &Shown, by: &By, folded: bool, theme: Theme) -> Vec<Span<'static>> {
    let mut right = Vec::new();
    if folded {
        right.push(Span::styled("folded", theme.quiet()));
    }
    if let Some((done, all)) = shown.progress(by) {
        right.push(Span::raw(format!("{}{done}/{all} ", if folded { "  " } else { "" })));
        right.extend(bar(done, all, 10, theme));
    }
    right
}

pub const OPENED: &str = "▾ ";
pub const FOLDED: &str = "▸ ";

/// What folds something: in which line it stands, what a click does, and where the sign is for that. None if the whole line is.
pub(super) type Head = (usize, Spot, Option<u16>);

/// The list of a tab, each line with the row it belongs to.
pub(super) fn list(app: &App, shown: &Shown, theme: Theme, width: usize) -> (Vec<(Option<usize>, Line<'static>)>, Vec<Head>) {
    let mut heads = Vec::new();
    let mut lines = lines(app, shown, theme, width, &mut heads);
    // A line under the row that the held one would stand below. Nothing moves for it, so what is under the pointer stays there.
    if let Some((row, after)) = app.landing {
        let of = |line: &(Option<usize>, Line)| line.0 == Some(row);
        let at = if after { lines.iter().rposition(of) } else { lines.iter().position(of).and_then(|at| at.checked_sub(1)) };
        if let Some((_, line)) = at.and_then(|at| lines.get_mut(at)) {
            line.push_span(" ".repeat(width.saturating_sub(line.width())));
            line.spans.iter_mut().for_each(|span| span.style = theme.heading().add_modifier(Modifier::UNDERLINED));
        }
    }
    (lines, heads)
}

fn lines(app: &App, shown: &Shown, theme: Theme, width: usize, heads: &mut Vec<Head>) -> Vec<(Option<usize>, Line<'static>)> {
    let mut lines = Vec::new();
    let chosen = app.row();
    // The keys are for the opened issue then, and only one place is shown reversed.
    let here = if app.opened.is_empty() { theme.chosen() } else { theme.title() };
    let row = std::cell::Cell::new(0);
    let add = |lines: &mut Vec<_>, one: Option<&Row>, mark: &'static str, texts: Vec<Ends>| {
        for (index, (mut left, right)) in texts.into_iter().enumerate() {
            let is_here = row.get() == chosen;
            let sign = match one {
                _ if index > 0 => "  ".into(),
                None if is_here => "> ".into(),
                None => mark.into(),
                Some(one) => sign(app, is_here, one),
            };
            left.insert(0, Span::raw(sign));
            let line = Line::from(page::ends(left, right, width));
            lines.push((Some(row.get()), if is_here { page::plain(&line, here) } else { line }));
        }
        row.set(row.get() + 1);
    };
    // One issue in one line, with the same columns in the whole list.
    let first = |(one, folded): (&Row, usize), by: &By, columns: &Columns, lead: &str| {
        let is_here = row.get() == chosen;
        let mut spans = vec![Span::raw(sign(app, is_here, one)), Span::styled(lead.to_owned(), theme.quiet())];
        spans.extend(columns.line(shown, (one, folded), by, theme, width.saturating_sub(Span::raw(lead).width() + 2)));
        let line = Line::from(spans);
        (Some(row.get()), if is_here { page::plain(&line, here) } else { line })
    };
    let below = |lines: &mut Vec<_>, one: &Row| {
        for (mut left, right) in kept(app, shown, one, theme) {
            left.insert(0, Span::raw("  "));
            let line = Line::from(page::ends(left, right, width));
            lines.push((Some(row.get()), if row.get() == chosen { page::plain(&line, here) } else { line }));
        }
        row.set(row.get() + 1);
    };
    if app.view == View::Documents {
        return super::documents::rows(app, shown, theme, width, heads);
    }
    if app.view == View::Settings {
        return super::settings::rows(app, shown, theme, width);
    }
    let Some(page) = app.page() else {
        let all = shown.schedule().flat_map(|(_, rows)| rows).chain(shown.loose()).map(|row| (row, &By::Nothing));
        let columns = Columns::of(shown, all, width.saturating_sub(4));
        for (progress, rows) in shown.schedule() {
            let by = By::Milestone(Some(progress.milestone.number));
            let is_folded = app.is_folded(&by) && !rows.is_empty();
            let mut words = milestone(shown, progress, theme);
            if is_folded {
                words[0].0.push(Span::styled(format!("  {} open, folded", progress.open.len()), theme.quiet()));
            }
            if !rows.is_empty() {
                heads.push((lines.len(), Spot::Fold(by), Some(0)));
            }
            add(
                &mut lines,
                None,
                if rows.is_empty() {
                    "  "
                } else if is_folded {
                    FOLDED
                } else {
                    OPENED
                },
                words,
            );
            if is_folded {
                continue;
            }
            for one in rows {
                lines.push(first((one, 0), &By::Nothing, &columns, "  "));
                below(&mut lines, one);
            }
            if progress.open.len() > rows.len() {
                lines.push((None, Line::styled(format!("    {} more: open the milestone", progress.open.len() - rows.len()), theme.quiet())));
            }
        }
        let (by, is_folded) = (By::Milestone(None), app.is_folded(&By::Milestone(None)));
        if !shown.loose().is_empty() {
            heads.push((lines.len(), Spot::Fold(by.clone()), None));
            let (name, right) = (heading(shown, &by, shown.loose().len(), theme), end_of_section(shown, &by, is_folded, theme));
            if is_folded {
                add(&mut lines, None, FOLDED, vec![(name, right)]);
            } else {
                lines.push((None, head(OPENED, name, right, theme, width)));
            }
        }
        for one in shown.loose().iter().filter(|_| !is_folded) {
            lines.push(first((one, 0), &By::Nothing, &columns, "  "));
            below(&mut lines, one);
        }
        if shown.searched {
            if shown.count(View::Milestones).0 == 0 {
                lines.extend(page::wrap(vec![Span::styled(nothing(app, shown), theme.quiet())], width).into_iter().map(|line| (None, line)));
            }
            return lines;
        }
        let mut said = |words: String| lines.push((None, Line::styled(page::fit(&format!("  {words}"), width), theme.quiet())));
        if shown.milestones.is_empty() {
            said(format!("no milestones yet. {} plans the first one", keys::sign(Act::NewMilestone)));
        }
        if !shown.tracker.planning.in_order && shown.schedule().count() > 1 {
            said("agents take the highest priority first, across all milestones".into());
        }
        for (index, progress) in shown.closed_milestones().enumerate() {
            if index == 0 {
                lines.push((None, Line::styled("Closed milestones", theme.heading())));
            }
            let words = format!("{}  {}", progress.milestone.name(), page::clean(&progress.milestone.title));
            add(&mut lines, None, "  ", vec![quiet_ends(words, format!("{}/{}", progress.done, progress.all), theme)]);
        }
        return lines;
    };
    lines.extend(above(app, shown, theme, width).into_iter().map(|line| (None, line)));
    let ending: Vec<_> = shown.ending().filter(|_| app.view == View::You).collect();
    if ending.is_empty() && page.sections.iter().all(|section| section.rows.is_empty()) {
        lines.extend(page::wrap(vec![Span::styled(nothing(app, shown), theme.quiet())], width).into_iter().map(|line| (None, line)));
    }
    let families: Vec<_> = page.sections.iter().map(|section| app.family(&section.rows.iter().collect::<Vec<_>>())).collect();
    // One without parts leaves the place of the sign free, so that all signs and names stand below each other.
    let in_sight = page.sections.iter().zip(&families).filter(|(section, _)| !app.is_folded(&section.by)).flat_map(|(_, family)| family);
    let has_families = in_sight.into_iter().any(|kin| kin.depth > 0 || kin.folded.is_some());
    let all = page.sections.iter().flat_map(|section| section.rows.iter().map(|row| (row, &section.by)));
    let columns = Columns::of(shown, all, width.saturating_sub(if has_families { 4 } else { 2 }));
    for (section, family) in page.sections.iter().zip(families) {
        if section.by != By::Nothing {
            let is_folded = app.is_folded(&section.by) && !section.rows.is_empty();
            let (name, right) = (heading(shown, &section.by, section.rows.len(), theme), end_of_section(shown, &section.by, is_folded, theme));
            heads.push((lines.len(), Spot::Fold(section.by.clone()), None));
            if is_folded {
                add(&mut lines, None, FOLDED, vec![(name, right)]);
                continue;
            }
            lines.push((None, head(OPENED, name, right, theme, width)));
        }
        let leads = row::leads(&family.iter().map(|kin| kin.depth).collect::<Vec<_>>());
        for (Kin { row: one, folded, parts, .. }, (lead, _)) in family.into_iter().zip(leads) {
            let mut texts = match app.view {
                View::You => decision(shown, one, theme),
                View::Agents => claim(shown, one, theme),
                _ => {
                    if folded.is_some() {
                        // Behind the sign of the chosen row, which is as wide.
                        heads.push((lines.len(), Spot::Family(row.get()), Some(Span::raw(lead.as_str()).width() as u16 + 2)));
                    }
                    let lead = if has_families { row::opener(&lead, folded) } else { lead };
                    lines.push(first((one, if folded == Some(true) { parts } else { 0 }), &section.by, &columns, &lead));
                    below(&mut lines, one);
                    continue;
                }
            };
            texts.extend(kept(app, shown, one, theme));
            add(&mut lines, Some(one), "", texts);
        }
    }
    for (progress, event) in ending {
        let mut words = vec![Span::styled(format!("{:7} ", "close"), theme.stage(Stage::Person))];
        words.push(Span::raw(format!("{}  {}", progress.milestone.name(), page::clean(&progress.milestone.title))));
        let since = vec![Span::styled(since(shown.now, event.at), theme.quiet())];
        let evidence = format!("        {}: {}", page::clean(&event.by), page::clean(event.to.as_str().unwrap_or_default()));
        add(&mut lines, None, "  ", vec![(words, since), (vec![Span::styled(evidence, theme.quiet())], Vec::new())]);
    }
    if let Some(earlier) = shown.earlier(app.view) {
        add(&mut lines, None, "  ", vec![quiet_ends(format!("{earlier} closed earlier"), format!("{} lists all", keys::sign(Act::Open)), theme)]);
    }
    lines
}

/// The line above the rows of a section.
pub(super) fn head(mark: &'static str, mut name: Vec<Span<'static>>, right: Vec<Span<'static>>, theme: Theme, width: usize) -> Line<'static> {
    name.insert(0, Span::styled(mark, theme.accent()));
    Line::from(page::ends(name, right, width))
}

fn quiet_ends(left: String, right: String, theme: Theme) -> Ends {
    (vec![Span::styled(left, theme.quiet())], vec![Span::styled(right, theme.quiet())])
}

/// What was decided about it and is not stored yet.
fn kept(app: &App, shown: &Shown, row: &Row, theme: Theme) -> Vec<Ends> {
    let own = shown.collected.iter().filter(|kept| kept.decision.issue == Some(row.issue.number));
    own.map(|kept| {
        // Why it was refused is worth more than what was decided, which the row still says in short.
        let (words, right, style) = match &kept.standing {
            Standing::Refused(why) => (page::clean(why), "refused".into(), theme.alarm()),
            _ => (page::clean(&decide::words(&shown.tracker, &kept.decision)), decide::standing(kept, &app.screen), theme.good()),
        };
        (vec![Span::styled(format!("        → {words}"), style)], vec![Span::styled(right, style)])
    })
    .collect()
}

fn decision(shown: &Shown, row: &Row, theme: Theme) -> Vec<Ends> {
    let Some(asked) = &row.asks else { return vec![(vec![Span::raw(title(shown, row))], Vec::new())] };
    let word = match asked.kind {
        Waits::Stopped | Waits::Question => "answer",
        Waits::Review => "review",
        Waits::Document => "decide",
        Waits::Told => "confirm",
        Waits::Other => "sort",
    };
    let mut about = Vec::new();
    if asked.question.is_some() && asked.kind != Waits::Document {
        about.extend(
            page::mark(vec![Span::styled(page::clean(&row.issue.title), theme.quiet())], &shown.words)
                .into_iter()
                .map(|span| (span.content.into_owned(), span.style)),
        );
    }
    if asked.kind == Waits::Told {
        about.push(("you said so to an agent".into(), theme.stage(Stage::Person)));
    }
    if asked.kind == Waits::Document {
        about.push((page::clean(&asked.name), theme.quiet()));
    }
    if asked.kind == Waits::Stopped {
        about.push(("the work has stopped".into(), theme.urgent()));
    }
    if let (open @ 1.., all) = asked.open_points {
        about.push((format!("{open} of {all} points open"), theme.stage(Stage::Person)));
    }
    if asked.without_summary {
        about.push(("without a summary".into(), theme.stage(Stage::Person)));
    }
    about.extend(row::beyond(shown, row).map(|words| (words.into(), theme.quiet())));
    if !row.blocks.is_empty() {
        about.push((format!("{} {} for it", names(&shown.tracker, &row.blocks), if row.blocks.len() == 1 { "waits" } else { "wait" }), theme.quiet()));
    }
    let mut first = vec![Span::styled(format!("{word:7} "), theme.stage(Stage::Person))];
    first.extend(page::mark(vec![Span::raw(format!("{}  {}", shown.tracker.name(row.issue.number), page::clean(&asked.text)))], &shown.words));
    let mut lines = vec![(first, vec![Span::styled(asked.seconds.map(ago).unwrap_or_default(), theme.quiet())])];
    if !about.is_empty() {
        let mut spans = Vec::new();
        for (index, (words, style)) in about.into_iter().enumerate() {
            spans.extend([Span::styled(if index == 0 { "        " } else { " · " }, theme.quiet()), Span::styled(words, style)]);
        }
        lines.push((spans, Vec::new()));
    }
    lines
}

/// A title and its lines, each with the issue it is about.
type Glance = (Vec<Span<'static>>, Vec<(u64, Line<'static>)>);

/// What is worked on and what was closed a short time ago, with their titles, for a look at the first tab.
pub(super) fn glance(shown: &Shown, theme: Theme, width: usize) -> Vec<Glance> {
    let line = |number: u64, (left, right): Ends| (number, Line::from(page::ends(left, right, width)));
    let named = |words: String| vec![Span::styled(words, theme.heading())];
    let claims: Vec<&Row> = shown.claims.sections.iter().flat_map(|section| &section.rows).collect();
    let closed = shown.work.sections.iter().filter(|section| section.by == By::Closed).flat_map(|section| &section.rows);
    let closed: Vec<(u64, Line)> = closed
        .map(|row| {
            let stage = Stage::of_row(&shown.tracker, row);
            let at = row.issue.completed.or(row.issue.canceled);
            let when = at.map(|at| format!("{} ago", since(shown.now, at))).unwrap_or_default();
            let left = vec![Span::styled(format!("{} ", stage.sign()), theme.stage(stage)), Span::raw(title(shown, row))];
            line(row.issue.number, (left, vec![Span::styled(when, theme.quiet())]))
        })
        .collect();
    let all = [
        (
            format!("Being worked on · {}", claims.len()),
            claims.into_iter().flat_map(|row| claim(shown, row, theme).into_iter().map(|ends| line(row.issue.number, ends))).collect::<Vec<_>>(),
        ),
        (format!("Closed in the last seven days · {}", closed.len()), closed),
    ];
    all.into_iter().filter(|(_, rows)| !rows.is_empty()).map(|(title, rows)| (named(title), rows)).collect()
}

fn claim(shown: &Shown, row: &Row, theme: Theme) -> Vec<Ends> {
    let Some(claim) = &row.claim else { return vec![(vec![Span::raw(title(shown, row))], Vec::new())] };
    let worked = theme.stage(Stage::Worked);
    let mut first = vec![Span::styled(format!("{} ", Stage::Worked.sign()), worked)];
    first.extend(page::mark(vec![Span::raw(title(shown, row))], &shown.words));
    first.extend(row::beyond(shown, row).map(|words| Span::styled(format!(" · {words}"), theme.quiet())));
    let who = vec![Span::styled(who(claim), worked), Span::styled(format!(", {}", since(shown.now, claim.since)), theme.quiet())];
    let mut lines = vec![(first, who)];
    // Only what somebody has said. A line for each thing that is not known would look like something to do (UI-14).
    let step = claim.doing.as_ref().map(|(_, done, all)| format!("{} ", pie(*done, *all)));
    let said: Vec<String> = [doing(claim), claim.note.as_ref().map(|note| format!("note: {}", page::clean(note)))].into_iter().flatten().collect();
    if !said.is_empty() {
        let words = vec![Span::raw("    "), Span::styled(step.unwrap_or_default(), worked), Span::styled(said.join(" · "), theme.quiet())];
        lines.push((words, vec![Span::styled(format!("last sign {} ago", since(shown.now, claim.last)), theme.quiet())]));
    }
    let alarm = match claim.quiet {
        Some(Quiet::PastDeadline) => Some("past its deadline".to_owned()),
        Some(Quiet::Hours(hours)) => Some(format!("nothing heard for {}", ago(hours * 3600))),
        _ => None,
    };
    let advice = |words| format!("    ! {words}. If the agent is gone, {} frees the issue", keys::sign(Act::Release));
    lines.extend(alarm.map(|words| (vec![Span::styled(advice(words), theme.alarm())], Vec::new())));
    lines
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

fn milestone(shown: &Shown, progress: &Progress, theme: Theme) -> Vec<Ends> {
    let name = vec![
        Span::styled(format!("{}  ", progress.milestone.name()), theme.place().patch(theme.title())),
        Span::styled(page::clean(&progress.milestone.title), theme.title()),
    ];
    let waiting: BTreeSet<u64> = shown.decisions.sections.iter().flat_map(|section| &section.rows).map(|row| row.issue.number).collect();
    let asked: Vec<u64> = progress.open.iter().map(|row| row.issue.number).filter(|number| waiting.contains(number)).collect();
    let own: BTreeSet<u64> = progress.open.iter().map(|row| row.issue.number).collect();
    let others: BTreeSet<u64> = progress.open.iter().flat_map(|row| &row.waits_for).filter(|number| !own.contains(number)).copied().collect();
    let mut counted = vec![Span::raw(format!("{}/{} ", progress.done, progress.all))];
    counted.extend(bar(progress.done, progress.all, 10, theme));
    let mut lines = vec![(name, counted)];
    let is_late = || rules::days_until(progress.milestone.due.as_deref()?, shown.today.as_deref()?).map(|days| days < 0);
    let style = if is_late() == Some(true) { theme.alarm() } else { theme.quiet() };
    lines.extend(due(shown, progress).map(|due| (vec![Span::styled(format!("  {due}"), style)], Vec::new())));
    let proposed = progress.proposed.as_ref().map(|event| format!("  {} says that its goal is reached. Close it?", page::clean(&event.by)));
    lines.extend(proposed.map(|words| (vec![Span::styled(words, theme.stage(Stage::Person))], Vec::new())));
    for (what, numbers, style) in [("waits for a person", asked, theme.stage(Stage::Person)), ("waits for others", others.into_iter().collect(), theme.quiet())]
    {
        if !numbers.is_empty() {
            lines.push((vec![Span::styled(format!("  {what}: {}", names(&shown.tracker, &numbers)), style)], Vec::new()));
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
            Obstacle::Question(_) => ASKED.into(),
            Obstacle::PartOf(batch) => format!("in batch {}", tracker.name(*batch)),
            Obstacle::NotPlanned(now) if *now == state::REVIEW => "to review".into(),
            Obstacle::NotPlanned(now) if row.waits_for.is_empty() => tracker.state_name(now).to_owned(),
            Obstacle::NotPlanned(now) => format!("{}, waits for {}", tracker.state_name(now), names(tracker, &row.waits_for)),
            Obstacle::Assigned(member) => format!("for {member}"),
            Obstacle::Until(time, _) => format!("waits until {}", time.local()),
            Obstacle::Blocked(by) => format!("waits for {}", names(tracker, by)),
            Obstacle::PartBlocked { by, .. } => format!("waits for {}", names(tracker, by)),
            Obstacle::HasParts(parts, _) => {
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
