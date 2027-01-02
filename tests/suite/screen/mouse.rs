//! Everything that is seen can be clicked, and does what its key does.
use super::{
    look::{drawn, find, lines},
    *,
};
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use trk::tui::{Effect, Message, Place as At};

const SIZE: (u16, u16) = (200, 40);

fn event(kind: MouseEventKind, (column, row): (u16, u16)) -> Message {
    Message::Mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE })
}

impl Board {
    pub(super) fn at(&mut self, words: &str) -> (u16, u16) {
        find(&drawn(self, SIZE, false), words)
    }

    pub(super) fn does(&mut self, kind: MouseEventKind, at: (u16, u16)) -> Vec<Effect> {
        let effects = self.app.update(event(kind, at));
        self.keep(&effects);
        effects
    }

    /// Presses the button and lets it go on the first letter of these words.
    pub(super) fn click(&mut self, words: &str) -> Vec<Effect> {
        let at = self.at(words);
        let mut effects = self.does(MouseEventKind::Down(MouseButton::Left), at);
        effects.extend(self.does(MouseEventKind::Up(MouseButton::Left), at));
        effects
    }

    pub(super) fn seen(&mut self) -> String {
        lines(&drawn(self, SIZE, false)).join("\n")
    }
}

/// UI-42: The owner saw another screen that could be used with the mouse alone, and wanted that here (2027-01-01).
#[test]
fn ui_42_tabs_rows_keys_and_boxes_are_used_with_the_mouse() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.click(&tab(View::Work));
    assert!(board.seen().contains(&format!("[{}", tab(View::Work))));
    // One click chooses, another one on the same row opens, and beside it is the way back.
    board.click("PAY-3  Receipt");
    assert!(chosen(&board.seen(), "PAY-3") && board.app.place() == At::List);
    board.click("PAY-2  Export");
    assert!(chosen(&board.seen(), "PAY-2") && board.app.place() == At::List);
    board.click("PAY-2  Export");
    assert_eq!(board.app.place(), At::Issue);
    board.click(&label(Act::Back));
    assert_eq!(board.app.place(), At::List);
    // A key in the last lines, a choice in a box, and the button that closes it.
    board.click(&label(Act::Sort));
    assert!(board.seen().contains("Where does PAY-2 go?"));
    board.click(&label(Act::Close));
    assert!(!board.seen().contains("Where does PAY-2 go?"));
    board.press(keys![Priority]);
    board.click("High");
    assert!(board.kept.len() == 1 && board.seen().contains("→ priority high"), "{}", board.seen());
    // A click beside it closes a box as well, and decides nothing.
    board.press(keys![Sort]);
    assert!(board.seen().contains("Where does PAY-2 go?"));
    board.does(MouseEventKind::Down(MouseButton::Left), (3, 35));
    assert!(!board.seen().contains("Where does PAY-2 go?") && board.kept.len() == 1);
    // What is under the pointer shows that it can be clicked.
    let tab = board.at(&tab(View::Board));
    let Message::Mouse(over) = event(MouseEventKind::Moved, tab) else { unreachable!() };
    assert!(board.app.feels(over) && !board.app.feels(over), "only entering it changes the picture");
    assert!(drawn(&mut board, SIZE, false)[tab].modifier.contains(ratatui::style::Modifier::UNDERLINED));
}

/// UI-42: The fields of the search open below their names.
#[test]
fn ui_42_a_filter_is_chosen_by_clicks_alone() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press(keys![View(Work)]);
    let name = board.at("State: all");
    board.click("State: all");
    let title = board.at("Show only these: State");
    assert!(title.1 > name.1 && title.1 - name.1 <= 2 && title.0.abs_diff(name.0) < 6, "{name:?} {title:?}\n{}", board.seen());
    board.click("○ Review");
    assert!(board.seen().contains("✔ Review"));
    let effects = {
        let mut effects = board.does(MouseEventKind::Down(MouseButton::Left), (100, 30));
        effects.extend(board.does(MouseEventKind::Up(MouseButton::Left), (100, 30)));
        effects
    };
    assert!(effects.iter().any(|effect| matches!(effect, Effect::Load { filter, .. } if filter == "--state Review")), "{effects:?}");
}

/// UI-42: The wheel goes on in what is under the pointer and opens nothing.
#[test]
fn ui_42_the_wheel_scrolls_what_is_under_the_pointer() {
    let (world, claude, _anna) = waiting("sqlite");
    let long = (0..80).map(|n| format!("Line {n}\n\n")).collect::<String>();
    claude.ok(&["new", "Long", "--state", "todo", "--description", &long]);
    let mut board = Board::new(world);
    board.press(keys![View(Work)]);
    board.choose(5);
    board.read(5);
    let text = board.at("Line 2");
    for _ in 0..4 {
        board.does(MouseEventKind::ScrollDown, text);
    }
    let seen = board.seen();
    assert!(!seen.contains("Line 2 ") && seen.contains("Line 10") && board.app.place() == At::List && chosen(&seen, "PAY-5"), "{seen}");
    let (before, list) = (board.app.row(), board.at("○ PAY-5"));
    board.does(MouseEventKind::ScrollDown, list);
    assert_eq!(board.app.row(), before + 1);
}

/// UI-42: A card is taken to another column, with the rules and questions of its key.
#[test]
fn ui_42_a_card_is_dragged_to_another_column() {
    let (world, claude, _anna) = waiting("sqlite");
    claude.ok(&["new", "Later", "--state", "todo"]);
    let mut board = Board::new(world);
    board.press(keys![View(Board)]);
    let card = board.at("PAY-5");
    let drag = |board: &mut Board, from, to| {
        board.does(MouseEventKind::Down(MouseButton::Left), from);
        let to = board.at(to);
        board.does(MouseEventKind::Drag(MouseButton::Left), (to.0, to.1 + 3));
        let seen = board.seen();
        (seen, board.does(MouseEventKind::Up(MouseButton::Left), (to.0, to.1 + 3)))
    };
    let (seen, _) = drag(&mut board, card, "· Backlog");
    assert!(seen.contains("let go: PAY-5 → Backlog"), "{seen}");
    assert_eq!(board.kept.iter().map(|one| one.decision.row["state"].clone()).collect::<Vec<_>>(), [json!("backlog")]);
    // Only work brings an issue there.
    let card = board.at("PAY-5");
    drag(&mut board, card, "In Progress");
    assert!(board.kept.len() == 1 && board.seen().contains("only work brings an issue into In Progress"), "{}", board.seen());
}

/// UI-42: The mouse belongs to the screen or to the terminal, as the person wants it, and always to the terminal afterwards.
#[test]
fn ui_42_the_mouse_can_be_left_to_the_terminal() {
    const ON: &[u8] = b"\x1b[?1000h";
    const OFF: &[u8] = b"\x1b[?1000l";
    let (_world, _claude, anna) = waiting("sqlite");
    let count = |screen: &terminal::Terminal, what: &[u8]| screen.bytes().windows(what.len()).filter(|part| *part == what).count();
    let mut screen = opened(&anna, (130, 40));
    assert_eq!(count(&screen, ON), 1);
    // As a terminal says it: the button, the column and the row, from 1 on.
    let text = screen.text();
    let at = text.lines().next().unwrap().find(&tab(View::Work)).unwrap() + 1;
    screen.sends(&format!("\u{1b}[<0;{at};1M\u{1b}[<0;{at};1m"));
    screen.shows(&format!("[{}", tab(View::Work)));
    screen.press(keys![Mouse]);
    screen.shows("the mouse selects text now");
    assert_eq!(count(&screen, OFF), 1);
    screen.press(keys![Mouse]);
    screen.shows("the mouse works here again");
    assert_eq!(count(&screen, ON), 2);
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
    assert_eq!(count(&screen, OFF), 2);
    let mut screen = terminal::Terminal::start(&anna, (130, 40), &[("SSH_CONNECTION", "test"), ("TRK_MOUSE", "off")]);
    screen.until("the tracker", is_open);
    assert_eq!(count(&screen, ON), 0);
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-42: A command, a number or a link is copied by the program that the desktop has, and over SSH by the terminal.
#[test]
fn ui_42_what_is_copied_is_chosen_and_reaches_the_clipboard() {
    use trk::tui::clipboards;
    let first = |system: &str, set: &[&str]| clipboards(system, |name| set.contains(&name)).iter().map(|program| program[0]).collect::<Vec<_>>();
    assert_eq!(first("macos", &[]), ["/usr/bin/pbcopy"]);
    assert_eq!(first("linux", &["WAYLAND_DISPLAY", "DISPLAY"]), ["wl-copy", "xclip", "xsel"]);
    assert_eq!(first("linux", &["DISPLAY"]), ["xclip", "xsel"]);
    for system in ["macos", "linux"] {
        assert!(first(system, &["SSH_CONNECTION", "DISPLAY", "WAYLAND_DISPLAY"]).is_empty());
    }
    assert!(first("linux", &[]).is_empty());
    let (world, _claude, anna) = waiting("sqlite");
    anna.ok(&["set", "2", "--link", "https://example.org/pull/7"]);
    let mut board = Board::new(world);
    board.choose(2);
    let copied = |effects: Vec<Effect>| effects.into_iter().find_map(|effect| if let Effect::Copy(text) = effect { Some(text) } else { None });
    assert_eq!(copied(board.press(keys![Copy, Enter])).as_deref(), Some("trk show 2"));
    assert_eq!(copied(board.press(keys![Copy, Down, Enter])).as_deref(), Some("PAY-2"));
    board.press(keys![Copy]);
    assert_eq!(copied(board.click("https://example.org/pull/7")).as_deref(), Some("https://example.org/pull/7"));
}
