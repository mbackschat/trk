//! The rows of every tab and the board, and the words that stand in them.
use super::{ASKED, Theme, ago, doing, name, names, notes, sign, since, title, who, window};
use crate::{
    rules::{self, Action, Obstacle, Quiet, Reason, Waits, state},
    tracker::Standing,
    tui::{
        app::{App, Shown},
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
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};
use std::collections::BTreeSet;

/// The sections beside each other, with the same rows as the list. As many columns as can be read, around the chosen one.
pub(super) fn board(frame: &mut Frame, app: &App, shown: &Shown, theme: Theme, area: Rect) {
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

/// Each line with the row it belongs to.
pub(super) fn list(app: &App, shown: &Shown, theme: Theme, width: usize) -> Vec<(Option<usize>, Line<'static>)> {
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
