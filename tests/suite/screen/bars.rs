//! The bar in the frame of what does not fit.
use super::{
    look::{drawn, find, lines},
    *,
};
use crossterm::event::{MouseButton, MouseEventKind as Kind};
use ratatui::{buffer::Buffer, style::Modifier};
use trk::tui::{Bar, Scrolls};

const WIDE: (u16, u16) = (200, 40);
const PRESS: Kind = Kind::Down(MouseButton::Left);
const DRAG: Kind = Kind::Drag(MouseButton::Left);
const LET_GO: Kind = Kind::Up(MouseButton::Left);

/// The lines of the bar in this column of the screen, the first and the last one. It is a background, because blocks above each other had gaps in
/// the Terminal of macOS (the owner, 2027-01-02).
fn bar(screen: &Buffer, x: u16) -> Option<(u16, u16)> {
    let found: Vec<u16> =
        (3..screen.area.height - 3).filter(|y| screen[(x, *y)].symbol() == " " && screen[(x, *y)].modifier.contains(Modifier::REVERSED)).collect();
    assert!(found.is_sorted_by(|one, next| one + 1 == *next), "{found:?}");
    Some((*found.first()?, *found.last()?))
}

/// A long text, and more issues than any window has lines.
fn much() -> Board {
    let (world, claude, _anna) = waiting("sqlite");
    let long = (0..80).map(|n| format!("Line {n}\n\n")).collect::<String>();
    claude.ok(&["new", "Long story", "--state", "todo", "--description", &long]);
    let plan: Vec<_> = (0..50).map(|n| json!({ "ref": format!("r{n}"), "title": format!("More {n}"), "state": "todo" })).collect();
    std::fs::write(claude.folder.join("plan.json"), json!({ "request": "many", "issues": plan }).to_string()).unwrap();
    claude.ok(&["create-many", "plan.json"]);
    Board::new(world)
}

/// UI-64: as long in proportion as what is seen, and at an end only if that is seen.
#[test]
fn ui_64_a_bar_has_the_right_length_and_place() {
    for height in 3..40 {
        for tall in [1, height, height * 2] {
            for all in (1..300).chain([5000]) {
                let stands = |from| Bar { scrolls: Scrolls::Page, from, tall, all, rows: [].into() }.stands(height);
                let last = all.saturating_sub(tall);
                if last == 0 {
                    assert_eq!(stands(0), None);
                    continue;
                }
                let mut before = 0;
                for from in 0..=last {
                    let (top, long) = stands(from).unwrap();
                    let wanted = (height * tall) as f64 / all as f64;
                    assert!(long >= 1 && (long as f64 - wanted).abs() <= 2.0, "{long} of {height} for {tall} of {all}");
                    assert_eq!((top == 0, top + long == height), (from == 0, from == last), "{from} of {last} in {height}");
                    assert!(top >= before);
                    before = top;
                }
            }
        }
    }
}

/// UI-64: The owner wanted to see how much there is, and only where something does not fit (2027-01-02).
#[test]
fn ui_64_a_frame_has_a_bar_only_if_something_does_not_fit() {
    let mut board = much();
    board.press(keys![View(Work)]);
    let screen = drawn(&mut board, WIDE, false);
    let text = lines(&screen).join("\n");
    let (list, page) = (find(&screen, "┓").0, WIDE.0 - 1);
    let first = bar(&screen, list).expect("a bar for the list");
    assert!(text.contains(" 1 of 54 ") && !text.contains("↓ 1 of"), "{text}");
    assert_eq!(bar(&screen, page), None, "a short issue: {text}");
    board.press(keys![Last]);
    let screen = drawn(&mut board, WIDE, false);
    let end = bar(&screen, list).unwrap();
    assert!(end.0 > first.0 && lines(&screen).join("\n").contains(" 54 of 54 "));
    // A page says it without a percent sign, and a window without frames as before.
    board.press(keys![First]);
    board.choose(5);
    board.read(5);
    board.press(keys![Open]);
    let screen = drawn(&mut board, WIDE, false);
    assert!(bar(&screen, page).is_some() && !lines(&screen).join("\n").contains(" %"));
    let narrow = lines(&drawn(&mut board, (80, 30), false)).join("\n");
    assert!(narrow.contains("↓ ") && narrow.contains(" %"), "{narrow}");
    // A column of the board, and a box.
    board.press(keys![Back, View(Board)]);
    let screen = drawn(&mut board, WIDE, false);
    let todo = (find(&screen, "Todo").0..WIDE.0).find(|x| ["╮", "┓"].contains(&screen[(*x, find(&screen, "Todo").1)].symbol())).unwrap();
    assert!(bar(&screen, todo).is_some(), "{}", lines(&screen).join("\n"));
    board.press(keys![Help]);
    let screen = drawn(&mut board, WIDE, false);
    let corner = find(&screen, "┓").0;
    assert!(bar(&screen, corner).is_some(), "{}", lines(&screen).join("\n"));
}

/// UI-64: whoever sees a bar tries to drag it.
#[test]
fn ui_64_a_bar_is_clicked_and_dragged() {
    let mut board = much();
    board.press(keys![View(Work)]);
    let screen = drawn(&mut board, WIDE, false);
    let list = find(&screen, "┓").0;
    let (top, end) = bar(&screen, list).unwrap();
    let bottom = find(&screen, "┛").1 - 1;
    // On the bar nothing jumps, and dragging to the end shows the last row, with the chosen one in sight.
    board.does(PRESS, (list, top));
    assert_eq!((bar(&drawn(&mut board, WIDE, false), list), board.app.row()), (Some((top, end)), 0));
    let mut before = top;
    for y in top + 1..=bottom {
        // The pointer may leave the line on the way.
        board.does(DRAG, (list + 7, y));
        let screen = drawn(&mut board, WIDE, false);
        let (now, to) = bar(&screen, list).unwrap();
        assert!(now >= before && (to == bottom || now.abs_diff(y) <= 1), "{now} under {y}");
        assert!(lines(&screen).iter().any(|line| line.contains("┃> ")), "{}", lines(&screen).join("\n"));
        before = now;
    }
    assert!(lines(&drawn(&mut board, WIDE, false)).join("\n").contains("PAY-55"));
    board.does(LET_GO, (list + 7, bottom));
    let there = board.app.row();
    board.does(DRAG, (list, top));
    assert_eq!(board.app.row(), there, "it was let go");
    // A click beside it goes there.
    board.does(PRESS, (list, top));
    board.does(LET_GO, (list, top));
    assert_eq!(bar(&drawn(&mut board, WIDE, false), list).unwrap().0, top);
    // The issue beside the list, without opening it, and the same after it has been opened.
    board.choose(5);
    board.read(5);
    for open in [keys![], keys![Open]] {
        board.press(open);
        let screen = drawn(&mut board, WIDE, false);
        let page = WIDE.0 - 1;
        let (top, _) = bar(&screen, page).unwrap();
        board.does(PRESS, (page, bottom));
        board.does(LET_GO, (page, bottom));
        let text = lines(&drawn(&mut board, WIDE, false)).join("\n");
        assert!(text.contains("Line 79") && text.contains("· PAY-5  Long story "), "{text}");
        board.does(PRESS, (page, top));
        board.does(LET_GO, (page, top));
        assert!(lines(&drawn(&mut board, WIDE, false)).join("\n").contains("Line 1 "));
    }
    // A box with choices.
    board.press(keys![Back, Help]);
    let screen = drawn(&mut board, WIDE, false);
    let (x, low) = (find(&screen, "┓").0, find(&screen, "┗").1 - 1);
    let (before, at_first) = (lines(&screen).join("\n"), bar(&screen, x));
    board.does(PRESS, (x, low));
    board.does(LET_GO, (x, low));
    let screen = drawn(&mut board, WIDE, false);
    assert!(board.app.dialog.is_some() && lines(&screen).join("\n") != before);
    assert_eq!(bar(&screen, x).unwrap().1, low);
    // What stands after the last choice was never seen in a window in which the help does not fit, also not with the keys.
    let end = "Everything you can do here is a command too";
    assert!(lines(&screen).join("\n").contains(end));
    board.press(keys![Close, Help]);
    assert!(!lines(&drawn(&mut board, WIDE, false)).join("\n").contains(end));
    for _ in 0..300 {
        board.press(keys![Down]);
    }
    assert!(lines(&drawn(&mut board, WIDE, false)).join("\n").contains(end));
    for _ in 0..300 {
        board.press(keys![Up]);
    }
    assert_eq!(bar(&drawn(&mut board, WIDE, false), x), at_first);
}
