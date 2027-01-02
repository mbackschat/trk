//! What colors, signs and boxes mean.
use super::*;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Modifier};
use trk::tui::{Stage, Theme};

pub(super) fn drawn(board: &mut Board, (width, height): (u16, u16), color: bool) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| trk::tui::draw(frame, &mut board.app, if color { Theme::Terminal } else { Theme::None })).unwrap();
    terminal.backend().buffer().clone()
}

pub(super) fn lines(screen: &Buffer) -> Vec<String> {
    let area = screen.area;
    (0..area.height).map(|y| (0..area.width).map(|x| screen[(x, y)].symbol()).collect()).collect()
}

/// Where these words begin.
pub(super) fn find(screen: &Buffer, words: &str) -> (u16, u16) {
    let lines = lines(screen);
    let found = lines.iter().enumerate().find_map(|(y, line)| line.find(words).map(|at| (line[..at].chars().count() as u16, y as u16)));
    found.unwrap_or_else(|| panic!("{words} is not in\n{}", lines.join("\n")))
}

const STAGES: [Stage; 7] = [Stage::Idea, Stage::Held, Stage::Ready, Stage::Worked, Stage::Person, Stage::Done, Stage::Dropped];

/// UI-41: Where an issue stands is seen without reading, and also by whoever sees no colors.
#[test]
fn ui_41_each_stage_has_a_sign_and_a_color_says_nothing_alone() {
    let signs: std::collections::BTreeSet<_> = STAGES.iter().map(|stage| stage.sign()).collect();
    assert_eq!(signs.len(), STAGES.len());
    let (world, claude, anna) = waiting("sqlite");
    claude.ok(&["new", "Ready", "--state", "todo"]);
    claude.ok(&["new", "Waits", "--state", "todo", "--blocked-by", "5"]);
    claude.ok(&["new", "Worked on", "--state", "todo"]);
    claude.ok(&["next", "7"]);
    anna.ok(&["new", "Dropped", "--state", "canceled"]);
    anna.ok(&["new", "Done", "--state", "done"]);
    let mut board = Board::new(world);
    for size in [(60, 15), (80, 24), (130, 40), (180, 50)] {
        for tab in trk::tui::View::TABS {
            board.press(keys![View(tab)]);
            let (plain, colored) = (drawn(&mut board, size, false), drawn(&mut board, size, true));
            let inks = |screen: &Buffer| screen.content.iter().filter(|cell| cell.fg != ratatui::style::Color::Reset).count();
            assert_eq!(inks(&plain), 0);
            assert!(inks(&colored) > 0);
            // Nobody misses anything without colors. Only the frame that has the keys is drawn with thicker lines.
            let thin = |line: String| line.chars().map(|c| "┃━┏┓┗┛".find(c).map_or(c, |at| "│─╭╮╰╯".chars().nth(at / 3).unwrap())).collect::<String>();
            let same = |screen: &Buffer| lines(screen).into_iter().map(thin).collect::<Vec<_>>().join("\n");
            assert_eq!(same(&plain), same(&colored), "{size:?} {tab:?}");
        }
    }
    board.press(keys![View(Work)]);
    let text = lines(&drawn(&mut board, (130, 40), false)).join("\n");
    for row in ["◆ PAY-2", "○ PAY-5", "◌ PAY-6", "◐ PAY-7", "✘ PAY-8", "✔ PAY-9"] {
        assert!(text.contains(row), "{row}: {text}");
    }
}

/// UI-41: The first tab says how the project stands, also when nothing waits for the person.
#[test]
fn ui_41_the_first_tab_begins_with_the_project() {
    let (world, claude, anna) = waiting("sqlite");
    claude.ok(&["new", "Worked on", "--state", "todo"]);
    claude.ok(&["next", "5"]);
    anna.ok(&["new", "Before", "--state", "done"]);
    let mut board = Board::new(world);
    board.press(keys![View(You)]);
    let text = lines(&drawn(&mut board, (130, 40), false)).join("\n");
    for words in ["1/6 done", "4 wait for you", "1 in progress", "Being worked on · 1"] {
        assert!(text.contains(words), "{words}: {text}");
    }
    // A low window keeps its rows for what waits.
    let text = lines(&drawn(&mut board, (60, 9), false)).join("\n");
    assert!(!text.contains("in progress") && text.contains("PAY-1") && text.contains("PAY-3"), "{text}");
}

/// UI-41: A question stands in a box. What it is about can still be read, and the rest steps back.
#[test]
fn ui_41_a_box_stands_over_a_dim_screen_and_leaves_the_issue_readable() {
    let (world, _claude, anna) = waiting("sqlite");
    anna.ok(&["label", "Backend"]);
    let mut board = Board::new(world);
    board.choose(2);
    board.read(2);
    let screen = drawn(&mut board, (130, 40), false);
    let page = find(&screen, "One row each");
    assert!(page.0 > 64, "the handover stands beside the list: {page:?}");
    for (keys, words) in [(keys![SendBack], "What is missing"), (keys![Priority], "How urgent is"), (keys![Labels], "Labels of"), (keys![Sort], "Where does")] {
        board.press(keys.clone());
        let screen = drawn(&mut board, (130, 40), false);
        let text = lines(&screen).join("\n");
        assert!(text.contains(&label(Act::Close)), "{text}");
        let inside = find(&screen, words);
        let dim = [inside, page, (2, 0), (1, 30)].map(|place| screen[place].modifier.contains(Modifier::DIM));
        assert_eq!(dim, [false, false, true, true], "{keys}: {text}");
        // Above the evidence of a narrow window, and in a low one without a frame.
        for size in [(80, 24), (60, 15)] {
            let text = lines(&drawn(&mut board, size, false)).join("\n");
            assert!(text.contains(words) && text.contains("PAY-2") && text.contains("┏") == (size.1 > 20), "{size:?} {keys}: {text}");
        }
        board.press(keys![Close]);
    }
}
