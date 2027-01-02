//! Long lists and texts, and what a search has found in them.
use super::{
    look::{drawn, find, lines},
    *,
};
use ratatui::{
    buffer::Buffer,
    style::{Color, Modifier},
};

/// Which letters of the screen have this style, as one text.
fn with(screen: &Buffer, modifier: Modifier) -> String {
    screen.content.iter().map(|cell| if cell.modifier.contains(modifier) { cell.symbol() } else { " " }).collect()
}

/// UI-43: Whoever has scrolled still sees what it is about and how much is left.
#[test]
fn ui_43_a_long_list_and_a_long_page_say_what_and_where() {
    let (world, claude, _anna) = waiting("sqlite");
    let long = (0..80).map(|n| format!("Line {n}\n\n")).collect::<String>();
    claude.ok(&["new", "Long story", "--state", "todo", "--description", &long]);
    for n in 0..30 {
        claude.ok(&["new", &format!("More {n}"), "--state", "todo"]);
    }
    let mut board = Board::new(world);
    board.press(keys![View(Work)]);
    board.choose(5);
    board.read(5);
    for size in [(130, 30), (70, 20)] {
        let text = lines(&drawn(&mut board, size, false)).join("\n");
        // In words only where no frame has a bar (UI-64).
        assert!(text.contains(if size.0 < 100 { "↓ 1 of 34" } else { " 1 of 34 " }), "{text}");
    }
    board.press(keys![Open]);
    for size in [(130, 30), (70, 20)] {
        board.press(keys![First]);
        let top = lines(&drawn(&mut board, size, false)).join("\n");
        let in_words = size.0 < 100;
        assert_eq!((top.contains("↓ "), top.contains(" %")), (in_words, in_words), "{top}");
        for _ in 0..10 {
            board.press(keys![Down]);
        }
        let text = lines(&drawn(&mut board, size, false)).join("\n");
        assert!(!text.contains("Line 1 ") && text.contains("Todo · PAY-5  Long story"), "{text}");
        assert_eq!(text.contains("↑↓ "), in_words, "{text}");
        board.press(keys![Last]);
        let end = lines(&drawn(&mut board, size, false)).join("\n");
        assert!(end.contains("Line 79") && end.contains("↑ 100 %") == in_words, "{end}");
    }
}

/// UI-43: A row or card with several lines is one thing, also to the eye.
#[test]
fn ui_43_all_lines_of_the_chosen_one_stand_out() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    for tab in [keys![View(You)], keys![View(Board)]] {
        board.press(tab.clone());
        board.choose(3);
        let text = lines(&drawn(&mut board, (130, 40), false)).join("\n");
        let rows = drawn(&mut board, (130, 40), false);
        let at = find(&rows, "PAY-3  Receipt");
        for line in 0..2 {
            assert!(rows[(at.0, at.1 + line)].modifier.contains(Modifier::REVERSED), "{tab}: {text}");
        }
    }
}

/// UI-43: What was searched is seen at once, and a row whose title does not say it says why it is there.
#[test]
fn ui_43_what_a_search_has_found_is_underlined() {
    let (world, claude, _anna) = waiting("sqlite");
    claude.ok(&["new", "Round Refunds", "--state", "todo"]);
    claude.ok(&["new", "Something else", "--state", "todo", "--description", "About a **ref**und of cents"]);
    let mut board = Board::new(world);
    board.press(keys![View(Work), Filter, "refund", Enter]);
    let message = desk(&board.world, |desk, now| {
        let trk::tui::Message::Loaded(Ok(mut shown)) = loaded(desk, now, Vec::new()) else { unreachable!() };
        shown.filter = "refund".into();
        shown.words = vec!["refund".into()];
        shown.fits = desk.issues(|issue| issue.number > 4, Split::State).unwrap();
        trk::tui::Message::Loaded(Ok(shown))
    });
    board.app.update(message);
    board.choose(6);
    board.read(6);
    let screen = drawn(&mut board, (150, 30), false);
    let text = lines(&screen).join("\n");
    assert_eq!(with(&screen, Modifier::UNDERLINED).split_whitespace().collect::<Vec<_>>(), ["Refund", "refund"], "{text}");
    assert!(text.contains("Something else · in the text") && text.matches("in the text").count() == 1, "{text}");
    for size in [(60, 15), (80, 24)] {
        let text = lines(&drawn(&mut board, size, false)).join("\n");
        assert!(text.contains("in the text"), "{text}");
    }
    board.press(keys![View(Board)]);
    let text = lines(&drawn(&mut board, (150, 30), false)).join("\n");
    assert!(text.contains("in the text"), "{text}");
}

/// UI-43: Tables and code are read as such, and what is finished does not ask for attention.
#[test]
fn ui_43_tables_code_and_finished_parts_are_told_apart() {
    let (world, claude, _anna) = waiting("sqlite");
    let text = "| Name | What it says |\n| --- | --- |\n| a | one |\n| longer | a cell with many words that need a second line in a narrow page |\n\n```sh\ntrk next\n```\n";
    claude.ok(&["new", "Parent", "--state", "todo", "--description", text]);
    claude.ok(&["new", "Finished part", "--parent", "5", "--state", "done"]);
    claude.ok(&["new", "Open part", "--parent", "5", "--state", "todo"]);
    claude.ok(&["new", "Depends", "--state", "todo", "--blocked-by", "7"]);
    let mut board = Board::new(world);
    board.press(keys![View(Work)]);
    board.choose(5);
    board.read(5);
    let screen = drawn(&mut board, (130, 40), false);
    let text = lines(&screen).join("\n");
    let (head, cell) = (find(&screen, "What it says"), find(&screen, "a cell with"));
    assert_eq!((head.0, find(&screen, "second line").0 < cell.0 + 40), (cell.0, true), "{text}");
    assert!(screen[head].modifier.contains(Modifier::BOLD) && !screen[cell].modifier.contains(Modifier::BOLD), "{text}");
    assert!(text.contains("▏ trk next"), "{text}");
    let page = |words: &str| {
        let line = lines(&screen).iter().position(|line| line.chars().skip(66).collect::<String>().contains(words)).unwrap();
        let from = lines(&screen)[line].chars().collect::<Vec<_>>().windows(words.len()).rposition(|part| part.iter().collect::<String>() == words).unwrap();
        screen[(from as u16, line as u16)].modifier.contains(Modifier::DIM)
    };
    assert_eq!((page("Finished part"), page("Open part")), (true, false), "{text}");
    // Only what somebody else waits for is news, not that a parent needs its parts.
    let wide = lines(&drawn(&mut board, (170, 40), false)).join("\n");
    assert!(wide.contains("blocks 1") && wide.matches("blocks ").count() == 1, "{wide}");
    // Too many columns for a narrow page still have all their words.
    let narrow = lines(&drawn(&mut board, (40, 30), false)).join("\n");
    assert!(!narrow.contains("…\n…"), "{narrow}");
    assert!(screen.content.iter().all(|cell| cell.fg == Color::Reset));
}

/// UI-43: A tab of the terminal says what waits while somebody looks at another one, and has its own title back afterwards.
#[test]
fn ui_43_the_window_says_how_much_waits() {
    let (_world, _claude, anna) = waiting("sqlite");
    let mut screen = opened(&anna, (80, 24));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
    let bytes = String::from_utf8_lossy(&screen.bytes()).into_owned();
    let (kept, named) = (bytes.find("\u{1b}[22;0t").unwrap(), bytes.find("\u{1b}]0;trk PAY · ").unwrap());
    assert!(kept < named && bytes[named..].contains(" for you\u{1b}\\"), "{}", &bytes[named..named + 40]);
    assert!(bytes.rfind("\u{1b}]0;\u{1b}\\").unwrap() < bytes.rfind("\u{1b}[23;0t").unwrap(), "emptied, and then as it was");
}

/// UI-08: No key runs into its words.
#[test]
fn ui_08_keys_with_long_names_stand_apart_from_their_words() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press(keys![Help]);
    let mut seen = String::new();
    for _ in 0..12 {
        seen += &lines(&drawn(&mut board, (130, 40), false)).join("\n");
        board.press(keys![Down]);
    }
    for binding in trk::tui::KEYS.iter().filter(|binding| binding.sign.chars().count() > 8) {
        assert!(seen.contains(&format!("{}  ", binding.sign)) || !seen.contains(binding.sign), "{}: {seen}", binding.sign);
    }
}
