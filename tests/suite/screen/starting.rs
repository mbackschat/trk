//! Where the screen begins: at what was asked for, or else as it was left.
use super::*;

const SIZES: [(u16, u16); 3] = [(60, 15), (80, 24), (130, 40)];

fn begun(desk: &crate::cli::Desk, more: &[&str], size: (u16, u16)) -> terminal::Terminal {
    terminal::Terminal::with(desk, &[&["tui"], more].concat(), size, &[("SSH_CONNECTION", "test")])
}

fn project() -> (World, crate::cli::Desk) {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Release"]);
    for (title, more) in [
        ("Round cents", &["--state", "todo", "--priority", "high"][..]),
        ("Export rows", &["--state", "todo", "--milestone", "M1", "--description", "The office asks"]),
        ("Keep the cart", &["--state", "backlog"]),
        ("Another day", &["--state", "todo"]),
    ] {
        anna.ok(&[&["new", title], more].concat());
    }
    (world, anna)
}

/// UI-49: Whoever gets the number of an issue wants to see that issue, and not to look for it in the first tab.
#[test]
fn ui_49_it_begins_with_the_issue_the_tab_or_the_search_that_is_asked_for() {
    let (_world, anna) = project();
    for size in SIZES {
        let mut screen = begun(&anna, &["2"], size);
        screen.until("the issue", |text| text.contains("The office asks") && (size.0 > 100 || !text.contains("Open issues")));
        // Below it lies the list in which it stands.
        screen.press(keys![Back]);
        screen.until("its list", |text| text.contains(&format!("[{} ", sign(Act::View(View::Work)))) && chosen(text, "PAY-2"));
        screen.press(keys![Quit]);
        assert!(screen.ends().success());

        // In any order, and also with the options of trk ls.
        for words in [&["--tab", "board", "--priority", "high"][..], &["--priority", "high", "--tab=board"]] {
            let mut screen = begun(&anna, words, size);
            screen.until("the board", |text| {
                let rows = text.contains("Round cents") && !text.contains("Another day");
                text.contains(&format!("[{} ", sign(Act::View(View::Board)))) && text.contains("Search: --priority high") && rows
            });
            screen.press(keys![Quit]);
            assert!(screen.ends().success());
        }

        let mut screen = begun(&anna, &["m1"], size);
        screen.until("the milestone", |text| text.contains("Release") && text.contains("Export rows") && (size.0 > 100 || !text.contains("No milestone")));
        screen.press(keys![Back, Quit]);
        assert!(screen.ends().success());
    }
    // What cannot be shown is said in the terminal, and no screen opens. A word with a number is a word.
    for (words, why) in [
        (&["99"][..], "PAY-99"),
        (&["--tab", "nothing"], "The tabs are you, agents, work, milestones, order, board, stats, sprint"),
        (&["--tab", "sprint"], "sprint"),
        (&["--priority", "loud"], "loud"),
    ] {
        let (code, said) = anna.run(&[&["tui"], words].concat());
        assert!(code != 0 && said.contains(why) && !said.contains("needs a terminal"), "{words:?}: {said}");
    }
    assert!(anna.run(&["tui", "utf-8"]).1.contains("needs a terminal"));
}

/// UI-49: A search is over when the screen closes, because a list that hides something from the start looks complete.
#[test]
fn ui_49_tab_sorting_and_sections_are_remembered_and_a_search_is_not() {
    let (_world, anna) = project();
    for size in SIZES {
        let order = |text: &str| -> Vec<usize> {
            let list = text.lines().map(left).collect::<Vec<_>>().join("\n");
            ["Another day", "Export rows", "Round cents"].iter().filter_map(|title| list.find(title)).collect()
        };
        let sorted = |text: &str| order(text).len() == 3 && order(text).is_sorted() && text.contains("by title");
        let mut screen = begun(&anna, &["--tab", "work"], size);
        screen.shows("Round cents");
        screen.press(keys![Sections, "milestone", Enter]);
        screen.shows("No milestone");
        screen.press(keys![Sections, "state", Enter]);
        screen.until("by state", |text| !text.contains("No milestone"));
        screen.press(keys![Fields, "sort", Enter, "title", Enter]);
        screen.until("sorted", sorted);
        // It hides nothing, so nothing is announced as a search, and nothing that needs the whole list is refused.
        let text = screen.text();
        assert!(text.contains("press /") && !text.contains("shows all"), "{text}");
        screen.press(keys![View(Order), Last, Raise]);
        screen.until("moved", |text| text.contains("→ before PAY-") || text.contains("first of its priority"));
        screen.press(keys![TakeBack, View(Work), Filter, "export", Enter]);
        screen.until("one", |text| text.contains("Search: export") && !text.contains("Round cents"));
        // Nothing has to be closed in an orderly way.
        drop(screen);

        let mut screen = begun(&anna, &[], size);
        screen.until("as it was", |text| text.contains(&format!("[{} ", sign(Act::View(View::Work)))) && sorted(text));
        // The end of a search is not the end of the sorting.
        screen.press(keys![Filter, "o", Enter]);
        screen.shows("Search: o");
        screen.press(keys![Clear]);
        screen.until("still sorted", |text| sorted(text) && text.contains("press /"));
        screen.press(keys![Fields, "sort", Enter, Enter]);
        screen.until("as each tab has it", |text| !text.contains("by title") && text.contains("Another day"));
        screen.press(keys![Quit]);
        assert!(screen.ends().success());
    }
}
