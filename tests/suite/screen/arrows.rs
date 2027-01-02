//! The arrow keys reach whatever a list or a page shows.
use super::{
    look::{drawn, lines},
    *,
};
use trk::tui::Item;

/// Something in every list: three issues that wait for anna, two being worked on, closed ones, a parent with parts, a milestone that waits for
/// its end and one without issues, and ideas.
fn full() -> (World, crate::cli::Desk) {
    let (world, claude) = World::new("sqlite");
    let (ben, anna) = (world.joins(&claude, "ben", "codex"), world.joins(&claude, "anna", ""));
    anna.ok(&["milestone", "First"]);
    anna.ok(&["milestone", "Second"]);
    for n in 1..=12 {
        anna.ok(&["new", &format!("Closed {n}"), "--state", "todo", "--milestone", "M1"]);
    }
    anna.ok(&["set", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "--state", "done"]);
    for (title, more) in [
        ("Finished", &["--state", "todo"][..]),
        ("Measured", &["--state", "todo"]),
        ("Checked", &["--state", "todo", "--priority", "high"]),
        ("Running", &["--state", "todo", "--priority", "high"]),
        ("Walking", &["--state", "todo"]),
        ("Parent", &["--state", "todo"]),
        ("One part", &["--state", "todo", "--parent", "18"]),
        ("Other part", &["--state", "todo", "--parent", "18", "--blocked-by", "19"]),
        ("Alone", &["--state", "todo", "--milestone", "M2"]),
        ("Idea", &[]),
        ("Later", &[]),
    ] {
        anna.ok(&[&["new", title][..], more].concat());
    }
    ben.ok(&["next", "13", "14", "15"]);
    for number in ["13", "14", "15"] {
        ben.ok(&["finish", number, "Seen in a run"]);
    }
    ben.ok(&["next", "16", "17"]);
    ben.ok(&["milestone", "M1", "--propose", "All are done"]);
    (world, anna)
}

/// The issues that are named in a text.
fn named(text: &str) -> Vec<u64> {
    text.split("PAY-").skip(1).filter_map(|rest| rest.split(|one: char| !one.is_ascii_digit()).next()?.parse().ok()).collect()
}

/// As the program reads it, with what was closed.
fn board(world: World) -> Board {
    let mut board = Board::new(world);
    board.app.update(arrives(&board.world));
    board
}

fn arrives(world: &World) -> trk::tui::Message {
    desk(world, |desk, now| {
        let trk::tui::Message::Loaded(Ok(mut shown)) = loaded(desk, now, Vec::new()) else { unreachable!() };
        shown.work.sections.push(desk.closed(Time(0)).unwrap());
        trk::tui::Message::Loaded(Ok(shown))
    })
}

fn rows(board: &mut Board, size: (u16, u16)) -> String {
    let wide = size.0 >= 100 && board.app.view != View::Board;
    lines(&drawn(board, size, false)).iter().map(|line| if wide { left(line).to_owned() } else { line.clone() } + "\n").collect()
}

/// UI-60: The owner could not reach the two lower lists of the first tab, whose rows looked like all others (2027-01-02).
#[test]
fn ui_60_the_arrows_reach_each_issue_of_every_list() {
    let mut board = board(full().0);
    for size in [(80, 24), (130, 44), (180, 60)] {
        for view in board.app.tabs().collect::<Vec<_>>() {
            board.press(keys![View(view)]);
            board.press(keys![First]);
            let (mut shown, mut been, mut way) = (Vec::new(), Vec::new(), Vec::new());
            loop {
                let text = rows(&mut board, size);
                shown.extend(named(&text));
                let items = board.app.items();
                let Some(&item) = items.get(board.app.row()) else { break };
                if way.last() == Some(&item) {
                    break;
                }
                way.push(item);
                if let Item::Issue(number) = item.0 {
                    let screen = drawn(&mut board, size, false);
                    let is_marked = |y: u16| (0..size.0).any(|x| screen[(x, y)].modifier.contains(ratatui::style::Modifier::REVERSED));
                    assert!(
                        lines(&screen).iter().zip(0..).any(|(line, y)| named(line).contains(&number) && is_marked(y)),
                        "{number} in {view:?} at {size:?}\n{}",
                        lines(&screen).join("\n")
                    );
                    been.push(number);
                }
                board.press(keys![Down]);
            }
            assert_eq!(way.len(), board.app.items().len(), "{view:?} at {size:?} is gone through to its end");
            shown.retain(|number| !been.contains(number));
            assert!(shown.is_empty(), "{shown:?} of {view:?} at {size:?} cannot be reached\n{}", rows(&mut board, size));
            for item in way.iter().rev() {
                assert_eq!(Some(item), board.app.items().get(board.app.row()), "{view:?} at {size:?} back up");
                board.press(keys![Up]);
            }
        }
    }
}

/// UI-60: What waits, what is worked on and what was closed are one list, which is why they stand in one frame.
#[test]
fn ui_60_the_lists_of_the_first_tab_are_gone_through_as_one() {
    let (world, anna) = full();
    let mut board = board(world);
    let size = (130, 44);
    let text = rows(&mut board, size);
    assert!(text.contains("Being worked on · 2") && text.contains("Closed in the last seven days · 12"), "{text}");
    board.press(keys![Down, Down, Down]);
    assert!(chosen(&rows(&mut board, size), "close"), "{}", rows(&mut board, size));
    board.press(keys![Down]);
    assert!(chosen(&rows(&mut board, size), "PAY-16"), "{}", rows(&mut board, size));
    board.press(keys![Open]);
    assert_eq!(board.app.subject(), Some(Item::Issue(16)));
    board.press(keys![Back, Down, Down]);
    let first = board.app.subject();
    assert!(matches!(first, Some(Item::Issue(1..=12))));
    // Pages and the last row go across the lists as well.
    board.press(keys![Last]);
    let last = board.app.subject();
    assert!(matches!(last, Some(Item::Issue(1..=12))) && last != first);
    board.press(keys![First]);
    assert_eq!(board.app.row(), 0);
    // Whoever accepts something gets the next one that waits, and is not taken to where it stands now.
    let Some(Item::Issue(accepted)) = board.app.subject() else { panic!("{}", rows(&mut board, size)) };
    board.press(keys![Accept]);
    anna.ok(&["set", &accepted.to_string(), "--state", "done"]);
    board.kept.clear();
    let arrives = arrives(&board.world);
    board.app.update(arrives);
    assert!(board.app.row() == 0 && board.app.subject() != Some(Item::Issue(accepted)), "{}", rows(&mut board, size));
}

/// UI-60: A page that names issues is no end for the cursor either.
#[test]
fn ui_60_on_a_page_the_arrows_go_on_to_the_issues_named_there() {
    let mut board = board(full().0);
    board.press(keys![View(Milestones)]);
    board.press(keys![First]);
    assert_eq!(board.app.subject(), Some(Item::Milestone(1)));
    for (size, lines) in [((130, 60), 0), ((80, 16), 1)] {
        board.press(keys![Open]);
        drawn(&mut board, size, false);
        let mut links = Vec::new();
        for _ in 0..60 {
            board.press(keys![Down]);
            drawn(&mut board, size, false);
            links.extend(board.app.opened[0].link);
        }
        links.dedup();
        assert!(links.len() > 2 && links.last() == Some(&11), "{links:?} at {size:?}");
        assert!(lines == 0 || board.app.opened[0].scroll > 0);
        for _ in 0..60 {
            board.press(keys![Up]);
            drawn(&mut board, size, false);
        }
        assert_eq!(board.app.opened[0].scroll, 0);
        board.press(keys![Back]);
    }
}
