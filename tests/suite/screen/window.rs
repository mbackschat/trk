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

/// UI-62: The box for the colors lay in the middle of the list, as bright as the rows around it, and was overlooked (2027-01-02).
#[test]
fn ui_62_a_setting_is_chosen_on_the_page_beside_the_list() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let size = (130, 44);
    board.press(keys![View(Settings)]);
    let rows = |board: &mut Board| lines(&drawn(board, size, false)).iter().map(|line| line.chars().skip(1).take(62).collect()).collect::<Vec<String>>();
    let before = rows(&mut board);
    let named = |board: &mut Board| find(&drawn(board, size, false), "for a light background");
    let place = named(&mut board);
    board.press(keys![Open]);
    // The last lines name the keys, which are others now.
    assert_eq!(rows(&mut board)[4..38], before[4..38]);
    let text = lines(&drawn(&mut board, size, false)).join("\n");
    assert!(named(&mut board) == place && text.contains(&label(Act::Close)) && text.contains("How it looks"), "{text}");
    board.press(keys![Down]);
    assert_eq!(board.app.theme(), trk::tui::Theme::Dark);
    board.press(keys![Close]);
    assert_eq!((board.app.theme(), rows(&mut board)[4..38].to_vec()), (trk::tui::Theme::Terminal, before[4..38].to_vec()));
    // A longer way: the states, one of them, and the question about its name.
    board.press(keys![Down, Down, Open]);
    assert!(lines(&drawn(&mut board, size, false)).iter().any(|line| line.contains("> Backlog") || line.contains("> Todo")));
    board.press(keys![Enter]);
    assert!(find(&drawn(&mut board, size, false), "The state ").0 > 64);
    board.press(keys![Close, Close]);
    assert!(board.app.dialog.is_none());
}

/// UI-63: The owner asked where else a box is overlooked. So each one is opened here, in every tab that has it.
#[test]
fn ui_63_every_box_stands_apart_from_what_is_behind_it() {
    let (world, _claude, anna) = waiting("sqlite");
    anna.ok(&["label", "Backend"]);
    anna.ok(&["milestone", "First"]);
    let mut board = Board::new(world);
    let all = [keys![View(You)], keys![View(Work)], keys![View(Board)], keys![View(Milestones)], keys![View(Figures)], keys![View(Settings)]];
    let few = [keys![View(Work)], keys![View(Settings)]];
    let mut seen = 0;
    for (size, tab) in all.iter().map(|tab| ((140, 40), tab)).chain(few.iter().map(|tab| ((84, 34), tab))) {
        for (open, window) in [(keys![], false), (keys![Open], true)] {
            // The colors are tried on everything.
            if window && board.app.view == View::Settings {
                continue;
            }
            for (at, act) in KEYS.iter().map(|key| key.act).enumerate() {
                let is_known = KEYS[..at].iter().any(|key| key.act == act);
                if is_known || matches!(act, Act::Quit | Act::Leave | Act::Suspend | Act::SendNow | Act::Open) {
                    continue;
                }
                (board.app.dialog, board.app.over) = (None, None);
                board.app.opened.clear();
                board.press(tab.clone());
                board.press(keys![First]);
                board.press(open.clone());
                let Some(key) = trk::tui::event(board.app.place(), act) else { continue };
                board.app.update(trk::tui::Message::Key(key));
                let screen = drawn(&mut board, size, false);
                let text = lines(&screen).join("\n");
                let is_box = board.app.dialog.is_some() || board.app.over.is_some();
                // The line of the search is typed in its own place, and a setting is chosen on its page (UI-62). Neither is a box.
                let has_edge = |line: &str| line.contains('┏') && line.contains(" Esc ");
                if is_box && board.app.chooses_setting().is_none() && text.lines().any(has_edge) {
                    seen += 1;
                    let (from, to) = (find(&screen, "┏"), find(&screen, "┗"));
                    // In a narrow window the box stands below the rows, which step back for it too.
                    if size.0 < 100 && !window {
                        let is_dim = |x, y| screen[(x, y)].symbol() == " " || screen[(x, y)].modifier.contains(Modifier::DIM);
                        assert!((3..from.1).all(|y| (0..size.0).all(|x| is_dim(x, y))), "{act:?} {tab}\n{text}");
                    }
                    let end = (from.0..size.0).find(|x| screen[(*x, from.1)].symbol() == "┓").unwrap();
                    for y in from.1..=to.1 {
                        for x in [from.0.checked_sub(1), Some(end + 1).filter(|x| *x < size.0)].into_iter().flatten() {
                            assert_eq!(screen[(x, y)].symbol(), " ", "{act:?} {tab} {window} at {x}, {y}\n{text}");
                        }
                        let is_dim = |x: u16| screen[(x, y)].symbol() == " " || screen[(x, y)].modifier.contains(Modifier::DIM);
                        assert!((0..from.0).all(is_dim), "{act:?} {tab} {window} in line {y}\n{text}");
                    }
                }
            }
        }
    }
    assert!(seen > 60, "only {seen} boxes were opened");
}
