//! What has just arrived, in the line of the frame that is drawn anyway.
use super::{
    look::{drawn, lines},
    *,
};
use std::time::{Duration, Instant};
use trk::tui::Message;

const SIZE: (u16, u16) = (160, 30);

fn text(board: &mut Board) -> Vec<String> {
    lines(&drawn(board, SIZE, false))
}

/// The line with the notice, which is the lowest one of the frame.
fn edge(board: &mut Board) -> String {
    text(board).into_iter().rfind(|line| line.contains('╰') || line.contains('┗')).unwrap()
}

/// UI-65: An idea of the owner, who wants no line for it (2027-01-02).
#[test]
fn ui_65_what_others_have_done_is_named_for_five_seconds_without_a_row_less() {
    let (world, claude, anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press(keys![View(Work), Down]);
    let before = edge(&mut board);
    assert!(!before.contains('·'), "what was there before is no news: {before}");
    // What the person does is no news for them.
    anna.ok(&["new", "By hand", "--state", "todo"]);
    board.reload();
    assert_eq!(edge(&mut board), before);
    claude.ok(&["new", "Round up", "--state", "todo"]);
    claude.ok(&["next", "5"]);
    claude.ok(&["comment", "2", "Half a cent is left"]);
    let chosen = board.app.subject();
    board.press(keys![Priority]);
    let start = Instant::now();
    board.reload();
    // With a box open as well, and it stays.
    let seen = text(&mut board);
    let line = edge(&mut board);
    assert!(line.contains(" · claude: PAY-5 ") && line.contains(" · claude: PAY-6 is new") && line.contains("comment on PAY-2"), "{line}");
    assert!(board.app.dialog.is_some() && board.app.subject() == chosen && board.app.message.is_none());
    assert!(!board.app.notice_ends(start) && !board.app.notice_ends(start + Duration::from_millis(4_900)));
    assert!(board.app.notice_ends(start + Duration::from_secs(5)) && !board.app.notice_ends(start + Duration::from_secs(60)));
    let after = text(&mut board);
    assert!(!edge(&mut board).contains("claude"), "{after:#?}");
    let differ = seen.iter().zip(&after).filter(|(seen, after)| seen != after).count();
    assert_eq!((seen.len(), differ), (after.len(), 1), "only that line: {seen:#?}");
    // What the bell names is not said twice.
    board.press(keys![Close]);
    claude.ok(&["finish", "5", "Rounded"]);
    board.reload();
    assert_eq!(edge(&mut board), before);
    assert!(board.app.calls(Instant::now() + Duration::from_secs(60)));
    assert!(text(&mut board).join("\n").contains("new for you: PAY-5"));
}

/// UI-65: several at once are one line in every width, and it waits for whoever is away.
#[test]
fn ui_65_many_changes_are_one_line() {
    let (world, claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press(keys![View(Work)]);
    board.app.update(Message::Unused);
    for n in 0..4 {
        claude.ok(&["new", &format!("More {n}"), "--state", "todo"]);
        board.reload();
    }
    claude.ok(&["next", "5"]);
    board.reload();
    for (width, least) in [(160, 2), (100, 1), (60, 2), (40, 1)] {
        let screen = lines(&drawn(&mut board, (width, 20), false));
        let line = screen.iter().find(|line| line.contains("claude: PAY-5")).unwrap_or_else(|| panic!("{width}: {screen:#?}"));
        assert!(line.matches("PAY-").count() >= least && line.chars().count() <= width.into(), "{line}");
        assert!(line.contains(" more"), "{line}");
    }
    let late = Instant::now() + Duration::from_secs(600);
    assert!(!board.app.notice_ends(late) && !board.app.notice_ends(late + Duration::from_secs(600)), "nobody was there");
    board.press(keys![Down]);
    edge(&mut board);
    assert!(!board.app.notice_ends(late) && board.app.notice_ends(late + Duration::from_secs(5)));
}

/// UI-65: what is not about issues, each once.
#[test]
fn ui_65_a_lost_connection_and_another_trk_are_said_once() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let over = |board: &mut Board| {
        edge(board);
        let now = Instant::now();
        board.app.notice_ends(now);
        board.app.notice_ends(now + Duration::from_secs(5))
    };
    board.app.update(Message::CutOff("no route to the host".into()));
    let line = edge(&mut board);
    assert!(line.contains("the tracker is not reached, so this can be old"), "{line}");
    assert!(board.app.message.is_none() && over(&mut board));
    board.app.update(Message::CutOff("no route to the host".into()));
    assert!(!edge(&mut board).contains("not reached") && !over(&mut board), "not again each minute");
    // Whoever asks is told why, and that stays.
    board.press(keys![Refresh]);
    board.app.update(Message::CutOff("no route to the host".into()));
    assert!(text(&mut board).join("\n").contains("no route to the host"));
    // Two at once come one after the other.
    board.app.update(Message::Replaced);
    board.app.update(Message::Fetched(Ok(String::new())));
    assert!(edge(&mut board).contains("the tracker is reached again") && over(&mut board));
    assert!(edge(&mut board).contains("another trk is installed now") && over(&mut board));
    assert!(!over(&mut board));
}
