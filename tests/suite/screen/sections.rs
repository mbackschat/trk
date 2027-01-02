//! Lists by what belongs together, sections that are folded, and what is dragged or clicked there.
use super::{
    look::{drawn, find},
    *,
};
use crossterm::event::{MouseButton, MouseEventKind};
use ratatui::style::Modifier;
use trk::tui::{Sections, View};

const SIZE: (u16, u16) = (200, 40);

/// A parent with two parts in a milestone, one of them done, and others with labels and members.
fn planned() -> World {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Beta"]);
    anna.ok(&["label", "Backend", "Urgent work"]);
    anna.ok(&["new", "Refunds", "--state", "todo", "--milestone", "M1"]);
    anna.ok(&["new", "Round", "--state", "todo", "--milestone", "M1", "--parent", "1", "--label", "Backend", "--label", "Urgent work"]);
    anna.ok(&["new", "Table", "--state", "done", "--milestone", "M1", "--parent", "1", "--label", "Backend"]);
    anna.ok(&["new", "Icon", "--state", "todo", "--assignee", "anna"]);
    anna.ok(&["new", "Idea"]);
    world
}

impl Board {
    /// The names of the sections in the list, from the first to the last.
    fn sections(&mut self) -> Vec<String> {
        let left = |line: &str| line.chars().take(99).collect::<String>();
        let seen: Vec<String> = self.seen().lines().map(left).collect();
        seen.iter().filter(|line| line.trim_start_matches(['│', '┃']).starts_with('▾')).map(|line| line.trim_matches(['│', '┃', ' ']).to_owned()).collect()
    }
}

/// UI-48: The same issues in other sections, each with how much of it is done. One with two labels stands under both and is still one.
#[test]
fn ui_48_the_work_is_listed_by_what_belongs_together() {
    let mut board = Board::new(planned());
    board.press(keys![Sections]);
    assert!(board.seen().contains("only the list of 3 can be sectioned in another way"), "{}", board.seen());
    board.press(keys![View(Work)]);
    assert!(board.seen().contains(&format!("[{} 4]", tab(View::Work))) && board.seen().contains("List by: state ▾"), "{}", board.seen());
    let by = |board: &mut Board, name: &str| {
        board.press(keys![Sections, name, Enter]);
        let seen = board.seen();
        assert!(
            seen.contains(&format!("Work by {name}")) && seen.contains(&format!("List by: {name} ▾")) && seen.contains(&format!("[{} 4]", tab(View::Work))),
            "{seen}"
        );
        board.sections().iter().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()
    };
    assert_eq!(by(&mut board, "milestone"), ["▾ M1 Beta · 3 1/3 ███░░░░░░░", "▾ No milestone · 1 0/1 ░░░░░░░░░░"]);
    assert_eq!(by(&mut board, "label"), ["▾ Backend · 2 1/2 █████░░░░░", "▾ Urgent work · 1 0/1 ░░░░░░░░░░", "▾ No label · 2 0/2 ░░░░░░░░░░"]);
    assert_eq!(by(&mut board, "assignee"), ["▾ anna · 1 0/1 ░░░░░░░░░░", "▾ No assignee · 3 1/3 ███░░░░░░░"]);
    assert_eq!(by(&mut board, "parent"), ["▾ PAY-1 Refunds · 2 1/2 █████░░░░░", "▾ No parent · 2 0/2 ░░░░░░░░░░"]);
    // The chosen issue stays chosen, and the board keeps its columns.
    board.press(keys![First]);
    assert!(chosen(&board.seen(), "PAY-2"));
    board.press(keys![Sections, "state", Enter]);
    assert!(chosen(&board.seen(), "PAY-2") && !board.seen().contains("Work by"));
    board.press(keys![Sections, "label", Enter, View(Board)]);
    assert!(board.seen().contains("Todo · 3") && !board.seen().contains("Urgent work · 1"), "{}", board.seen());
}

/// UI-48: A folded section is one row that says so and shows its issues beside the list, and everything in it is there again.
#[test]
fn ui_48_a_section_is_folded_and_never_looks_empty() {
    let mut board = Board::new(planned());
    board.press(keys![View(Work)]);
    board.press(keys![Down, Fold]);
    let seen = board.seen();
    assert!(board.app.is_folded(&trk::work::By::State("todo".into())) && seen.contains("> ○ Todo · 3") && seen.contains("folded"), "{seen}");
    assert!(
        seen.contains("3 issues")
            && seen.contains("PAY-4  Icon")
            && seen.contains(&format!("{} open the section", sign(Act::Open)))
            && seen.contains(&format!("[{} 4]", tab(View::Work))),
        "{seen}"
    );
    // A key for an issue says why it does nothing, and the next row is that of the next section.
    board.press(keys![Priority]);
    assert!(board.seen().contains("this section is folded"), "{}", board.seen());
    board.press(keys![Close, Down]);
    assert!(chosen(&board.seen(), "PAY-3"));
    // A new look at the tracker, or another tab, changes nothing about it.
    board.reload();
    board.press(keys![View(Order), View(Work)]);
    assert!(board.seen().contains("▸ ○ Todo · 3") && chosen(&board.seen(), "PAY-3"), "{}", board.seen());
    board.press(keys![Up, Open]);
    assert!(chosen(&board.seen(), "PAY-1") && board.seen().contains("▾ ○ Todo · 3"), "{}", board.seen());
    // All at once, and back.
    board.press(keys![FoldAll]);
    let seen = board.seen();
    assert!(board.sections().is_empty() && seen.contains("> ○ Todo · 3") && seen.lines().filter(|line| line.contains('▸')).count() == 1, "{seen}");
    board.press(keys![FoldAll]);
    assert_eq!(board.sections().len(), 2);
    // With the mouse, and in the tab of the milestones, where the milestone is its own row.
    board.click("Done · 1");
    assert!(board.seen().contains("> ✔ Done · 1"), "{}", board.seen());
    board.click("Done · 1");
    board.press(keys![View(Milestones)]);
    board.click("> M1");
    let seen = board.seen();
    assert!(seen.contains("> M1  Beta  2 open, folded") && !seen.contains("  PAY-2  Round  "), "{seen}");
    board.press(keys![Fold]);
    assert!(board.seen().contains("> M1  Beta") && !board.seen().contains("folded"), "{}", board.seen());
}

/// UI-16: An issue is taken to its place, which a line shows before. It is the same decision as with the keys.
#[test]
fn ui_16_an_issue_is_dragged_to_its_place() {
    let (world, claude) = World::new("sqlite");
    for (title, priority) in [("One", "high"), ("Two", "high"), ("Three", "high"), ("Four", "low")] {
        claude.ok(&["new", title, "--state", "todo", "--priority", priority]);
    }
    let mut board = Board::new(world);
    board.press(keys![View(Order)]);
    let hold = |board: &mut Board, from: &str, to: &str| {
        let from = board.at(from);
        board.does(MouseEventKind::Down(MouseButton::Left), from);
        let to = board.at(to);
        board.does(MouseEventKind::Drag(MouseButton::Left), to);
        to
    };
    let order = |board: &mut Board| {
        let seen = board.seen();
        let mut words = ["One", "Two", "Three", "Four"];
        words.sort_by_key(|word| seen.find(&format!(" {word} ")));
        words.join(" ")
    };
    let to = hold(&mut board, "PAY-1↑", "PAY-3↑");
    assert_eq!(board.app.landing, Some((2, true)), "{:?}", board.app.message);
    assert!(board.seen().contains("let go: PAY-1 after PAY-3"), "{}", board.seen());
    let screen = drawn(&mut board, SIZE, false);
    let line = |words: &str| screen[find(&screen, words)].modifier.contains(Modifier::UNDERLINED);
    assert!(line("PAY-3") && !line("PAY-2"));
    board.does(MouseEventKind::Up(MouseButton::Left), to);
    assert_eq!(order(&mut board), "Two Three One Four");
    // From below it goes before the row, so that it can become the first one.
    let to = hold(&mut board, "PAY-1↑", "PAY-2↑");
    assert!(board.seen().contains("let go: PAY-1 before PAY-2"), "{}", board.seen());
    board.does(MouseEventKind::Up(MouseButton::Left), to);
    assert_eq!(order(&mut board), "One Two Three Four");
    assert!(board.kept.is_empty(), "{:?}", board.kept);
    // In another priority it has no place, and that is said before it is let go.
    let to = hold(&mut board, "PAY-1↑", "PAY-4↓");
    assert!(board.seen().contains("PAY-1, PAY-4 have different priorities"), "{}", board.seen());
    board.does(MouseEventKind::Up(MouseButton::Left), to);
    assert!(board.kept.is_empty() && board.seen().contains("have different priorities"), "{}", board.seen());
}

/// UI-42: Each number in the line of the project leads to what it counts.
#[test]
fn ui_42_the_numbers_of_the_project_lead_to_what_they_count() {
    for (words, view, filter) in [
        ("1/5 done", View::Work, "--state Done"),
        ("wait for you", View::You, ""),
        ("in progress", View::Agents, ""),
        ("2 ready", View::Work, "--ready"),
        ("M1  Beta 1/3", View::Milestones, ""),
    ] {
        let mut board = Board::new(planned());
        board.click(words);
        assert_eq!((board.app.view, board.app.filter.as_str()), (view, filter), "{words}");
        assert_eq!(board.app.by, Sections::State);
    }
}

/// A column was folded without a sign of it, and the choice was gone (TRK-340).
#[test]
fn ui_48_columns_of_the_board_are_not_folded() {
    let mut board = Board::new(planned());
    board.press(keys![View(Board)]);
    for keys in [keys![Fold], keys![FoldAll]] {
        board.press(keys);
        let seen = board.seen();
        assert!(seen.contains("> PAY-1  Refunds") && seen.contains("columns cannot be folded"), "{seen}");
    }
}

/// UI-48: the parts of an issue are folded with the key and with the mouse. They are counted (TRK-340).
#[test]
fn ui_48_the_parts_of_an_issue_are_folded_to_one_row() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["Parent", "Part", "Group", "Below it", "Alone"] {
        anna.ok(&["new", title, "--state", "todo", "--criterion", "One", "--criterion", "Two"]);
    }
    anna.ok(&["set", "2", "3", "--parent", "1"]);
    anna.ok(&["set", "4", "--parent", "3"]);
    let mut board = Board::new(world);
    board.press(keys![View(Work), First]);
    // The key folds the parts of the chosen issue, and below it those of a part.
    board.press(keys![Fold]);
    let seen = board.seen();
    assert!(chosen(&seen, "PAY-1") && seen.contains("▸ ◌ PAY-1  Parent · 3 folded") && !seen.contains("PAY-4"), "{seen}");
    board.press(keys![Down]);
    assert!(board.seen().lines().any(|line| line.contains(">") && line.contains("PAY-5  Alone")), "{}", board.seen());
    // A click on the sign opens them and chooses the issue, and one beside it only chooses.
    let at = board.at("▸ ◌ PAY-1");
    board.does(MouseEventKind::Down(MouseButton::Left), at);
    board.does(MouseEventKind::Up(MouseButton::Left), at);
    assert!(board.seen().contains("└ ▾ ◌ PAY-3  Group") && board.seen().contains("PAY-4  Below it"), "{}", board.seen());
    board.click("PAY-3  Group");
    assert!(board.seen().contains("PAY-4  Below it"));
    board.click("▾ ◌ PAY-3");
    assert!(board.seen().contains("└ ▸ ◌ PAY-3  Group · 1 folded"), "{}", board.seen());
    // The arrows fold what is around the chosen row, from the inside to the outside, and open it again. The last line says so (TRK-347).
    board.press(keys![Right]);
    assert!(board.seen().contains("└ ▾ ◌ PAY-3  Group"), "{}", board.seen());
    board.press(keys![Down]);
    assert!(board.seen().contains(&format!("{} these parts", label(Act::Left))), "{}", board.seen());
    board.press(keys![Left]);
    assert!(chosen(&board.seen(), "PAY-3") && board.seen().contains("▸ ◌ PAY-3  Group · 1 folded"), "{}", board.seen());
    board.press(keys![Left]);
    assert!(
        chosen(&board.seen(), "PAY-1")
            && board.seen().contains("PAY-1  Parent · 3 folded")
            && board.seen().contains(&format!("{} the section", label(Act::Left)))
    );
    board.press(keys![Left]);
    assert!(board.app.is_folded(&trk::work::By::State("todo".into())) && !board.seen().contains(&label(Act::Left)), "{}", board.seen());
    board.press(keys![Left]);
    assert!(board.seen().contains("this is folded already"), "{}", board.seen());
    board.press(keys![Right]);
    assert!(chosen(&board.seen(), "PAY-1") && board.seen().contains("PAY-1  Parent · 3 folded"), "{}", board.seen());
    board.press(keys![Right]);
    assert!(board.seen().contains("▾ ◌ PAY-1  Parent") && board.app.opened.is_empty(), "{}", board.seen());
    // A part without parts folds its section, as before.
    board.choose(2);
    board.press(keys![Fold]);
    assert!(board.app.is_folded(&trk::work::By::State("todo".into())), "{}", board.seen());
}
