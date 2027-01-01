//! The tab with the figures.
use super::{
    look::{drawn, lines},
    *,
};
use trk::{
    tui::{Item, View, areas},
    work::{Figures, Speed, monday},
};

const DAY: u64 = 86_400;

/// Ten issues: one more finished on each of the last six days, one dropped and three open. Nobody can wait for real days.
fn project() -> World {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Refunds"]);
    for n in 1..=10 {
        anna.ok(&["new", &format!("Issue {n}"), "--state", "todo", "--milestone", "M1", "--description", if n > 7 { "Look at src/cart.rs" } else { "" }]);
    }
    for n in 1..=6 {
        anna.ok(&["set", &n.to_string(), "--state", "done", "--assignee", "anna"]);
    }
    anna.ok(&["set", "7", "--state", "canceled"]);
    anna.ok(&["set", "9", "--blocked-by", "8", "--priority", "high"]);
    claude.ok(&["next", "8"]);
    world
}

/// The same with the days that each issue began and ended before now.
fn older(path: &str, mut record: Value) -> Value {
    let Some(number) = path.strip_prefix("issues/").and_then(|name| name.parse::<u64>().ok()) else { return record };
    let back = |value: &mut Value, days: u64| {
        let at: Time = serde_json::from_value(value.clone()).unwrap();
        *value = json!(Time(at.0 - days * DAY));
    };
    back(&mut record["created"], 40);
    if number <= 6 {
        back(&mut record["completed"], number - 1);
    }
    for event in record["history"].as_array_mut().unwrap() {
        let days = if event["to"] == "done" { number - 1 } else { 40 };
        back(&mut event["at"], days);
    }
    record
}

fn figures(world: &World) -> Figures {
    aged(world, older, |desk, _| desk.figures())
}

/// UI-44: The numbers are those of the issues, and those of a period those of `trk stats`.
#[test]
fn ui_44_the_figures_count_what_the_issues_say() {
    let world = project();
    let figures = figures(&world);
    let [fortnight, month, quarter, all] = &figures.periods[..] else { panic!() };
    assert_eq!((fortnight.days.len(), month.days.len(), quarter.days.len(), all.days.len()), (14, 30, 41, 41), "no day before the first issue");
    assert_eq!((fortnight.created.len(), fortnight.finished.len(), all.created.len(), all.canceled.len()), (0, 6, 10, 1));
    assert_eq!((fortnight.stats.finished, all.stats.created), (6, 10));
    // Ten are open at first, one was dropped, and one after the other is finished.
    let open: Vec<usize> = fortnight.days.iter().map(|day| day.open).collect();
    assert_eq!((open[0], open[8], open[9], open[13]), (10, 9, 8, 3), "{open:?}");
    assert_eq!(all.days.last().map(|day| (day.created, day.finished, day.open)), Some((10, 6, 3)));
    assert_eq!(fortnight.weeks.iter().map(|(_, issues)| issues.len()).sum::<usize>(), 6);
    assert!(fortnight.weeks.iter().all(|(start, _)| *start == monday(*start)));
    assert_eq!(month.finished, [1, 2, 3, 4, 5, 6], "the last one first");
    assert_eq!(figures.states.iter().map(|(_, issues)| issues.len()).sum::<usize>(), 3);
    assert_eq!(figures.priorities.first(), Some(&(2, vec![9])));
    assert_eq!(figures.blocking, [(8, 1)]);
    assert_eq!(figures.files, [("src/cart.rs".to_owned(), vec![8, 9, 10])]);
    assert_eq!(month.people.iter().map(|one| (one.name.as_str(), one.finished.len(), one.working.len())).collect::<Vec<_>>(), [("anna", 6, 1)]);
    assert_eq!(figures.changes.iter().rev().take(6).filter(|count| **count > 0).count(), 6);
    // Six within four weeks and three to go.
    assert_eq!((figures.speeds[&1], figures.speeds[&1].until(3)), (Speed { finished: 6, days: 28 }, Some(14)));
    assert_eq!(Speed { finished: 2, days: 28 }.until(3), None, "two say nothing about a speed");
}

/// UI-44: Each number leads to its issues and back, and the time is chosen from a list.
#[test]
fn ui_44_a_figure_opens_the_issues_that_it_counts() {
    let mut board = Board::new(project());
    let message = aged(&board.world, older, |desk, now| loaded(desk, now, Vec::new()));
    board.app.update(message);
    board.press(keys![View(Figures)]);
    assert_eq!(board.app.view, View::Figures);
    let seen = board.seen();
    assert!(seen.contains("Created and finished, last 30 days") && seen.contains("about 14 days more: 6 finished in the last 28 days"), "{seen}");
    board.press(keys![Down]);
    assert!(chosen(&board.seen(), "✔ finished") || board.seen().contains("finished"), "{}", board.seen());
    board.press(keys![Open]);
    let page = board.seen();
    assert!(page.contains("Created and finished: finished") && page.contains("6 issues") && page.contains("✔ PAY-6"), "{page}");
    assert_eq!(board.app.links(), [1, 2, 3, 4, 5, 6]);
    board.press(keys![NextLink, Open]);
    assert_eq!(board.app.subject(), Some(Item::Issue(1)));
    board.press(keys![Back, Back]);
    assert_eq!((board.app.view, board.app.subject()), (View::Figures, Some(Item::Figure(1))));
    board.press(keys![Accept]);
    assert!(board.kept.is_empty() && board.seen().contains("this counts issues"), "{}", board.seen());
    // The list begins where one is.
    board.press(keys![Fields, Down, Enter]);
    let seen = board.seen();
    assert!(seen.contains("last 90 days") && !seen.contains("last 30 days"), "{seen}");
}

/// UI-44: Nothing is lost in a small window, and nothing is said by color alone.
#[test]
fn ui_44_all_areas_are_reached_in_every_size() {
    let mut board = Board::new(project());
    let message = aged(&board.world, older, |desk, now| loaded(desk, now, Vec::new()));
    board.app.update(message);
    board.press(keys![View(Figures)]);
    let desk_areas = desk(&board.world, |desk, now| {
        let trk::tui::Message::Loaded(Ok(shown)) = loaded(desk, now, Vec::new()) else { unreachable!() };
        areas(&shown, 1)
    });
    assert_eq!(desk_areas.len(), 12);
    for size in [(60, 15), (80, 24), (130, 40), (180, 50)] {
        board.press(keys![First]);
        let mut seen = String::new();
        for _ in 0..40 {
            let text = lines(&drawn(&mut board, size, false)).join("\n");
            assert_eq!(text, lines(&drawn(&mut board, size, true)).join("\n"));
            seen += &text;
            board.press(keys![Down]);
        }
        for area in &desk_areas {
            assert!(seen.contains(&area.title[..area.title.len().min(20)]), "{size:?} {}: {seen}", area.title);
        }
        assert!(seen.contains("Mon ") && seen.contains("Sun ") && seen.contains("█ is up to "), "{size:?}: {seen}");
    }
    // An empty project has no frames around nothing.
    let (world, _claude) = World::new("sqlite");
    let mut board = Board::new(world);
    board.press(keys![View(Figures)]);
    assert!(board.seen().contains("no issue yet"), "{}", board.seen());
}
