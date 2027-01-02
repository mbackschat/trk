//! An opened issue over a tab that fills the whole width.
use super::{
    look::{drawn, find, lines},
    *,
};
use crossterm::event::{MouseButton, MouseEventKind};
use ratatui::style::Modifier;

/// UI-61: The board turned into a list as soon as a card was opened, which confused the owner (2027-01-02).
#[test]
fn ui_61_a_card_opens_in_a_window_over_the_board() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let size = (160, 44);
    board.press(keys![View(Board)]);
    board.choose(2);
    board.read(2);
    let before = drawn(&mut board, size, false);
    let heading = find(&before, "Review ·");
    board.press(keys![Open]);
    let screen = drawn(&mut board, size, false);
    let text = lines(&screen).join("\n");
    // The columns have kept their place, and only the window and the tabs have their light.
    assert_eq!(find(&screen, "Review ·"), heading, "{text}");
    let page = find(&screen, "One row each");
    let tabs = find(&screen, &tab(View::Work));
    assert_eq!([heading, page, tabs].map(|place| screen[place].modifier.contains(Modifier::DIM)), [true, false, false], "{text}");
    assert!(text.contains(&label(Act::Back)) && text.contains("PAY-2  Export"), "{text}");
    // A question about it stands below, and both can be read.
    board.press(keys![SendBack]);
    let screen = drawn(&mut board, size, false);
    let text = lines(&screen).join("\n");
    assert!(find(&screen, "One row each").1 < find(&screen, "What is missing").1 && text.contains("PAY-2  Export"), "{text}");
    assert!(text.contains(&label(Act::Close)) && !text.contains(&format!(" {} ", label(Act::Back))), "{text}");
    board.press(keys![Close]);
    // A click in it changes nothing, and one beside it goes back to the same card.
    let click = |board: &mut Board, at| {
        drawn(board, size, false);
        board.does(MouseEventKind::Down(MouseButton::Left), at);
        board.does(MouseEventKind::Up(MouseButton::Left), at);
    };
    click(&mut board, (page.0 + 1, 40));
    assert_eq!(board.app.opened.len(), 1);
    click(&mut board, (1, 30));
    assert!(board.app.opened.is_empty() && board.app.subject() == Some(trk::tui::Item::Issue(2)));
    assert_eq!(drawn(&mut board, size, false), before);
    // A narrow window has no room for both.
    board.press(keys![Open]);
    let text = lines(&drawn(&mut board, (90, 30), false)).join("\n");
    assert!(text.contains("One row each") && !text.contains("Review ·"), "{text}");
    board.press(keys![Back]);
    assert!(board.app.opened.is_empty());
}

/// UI-61: Stats lost its pictures in the same way.
#[test]
fn ui_61_what_is_behind_a_figure_opens_over_the_figures() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    for size in [(100, 24), (100, 16), (180, 50)] {
        board.press(keys![View(Figures), First]);
        // Without the last lines, which may still say something about the key before.
        let figures = |board: &mut Board| lines(&drawn(board, size, false))[..usize::from(size.1) - 3].to_vec();
        let before = figures(&mut board);
        board.press(keys![Open]);
        let text = lines(&drawn(&mut board, size, false)).join("\n");
        assert!(text.contains(&label(Act::Back)) && text.contains("Figure"), "{size:?} {text}");
        assert!(size.1 < 24 || text.contains("Time: "), "{size:?} {text}");
        board.press(keys![Back]);
        assert_eq!(figures(&mut board), before, "{size:?}");
    }
}
