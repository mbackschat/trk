//! Searching, filtering and sorting, and what stays in sight.
use super::*;

/// In the filter as in a shell.
#[test]
fn ui_12_tab_completes_the_options_of_the_filter() {
    let values = |words: &[&str]| Some(words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>());
    let known = [
        ("--all", None),
        ("--label", values(&["Backend", "Backlog tool", "Web"])),
        ("--lead", values(&["me"])),
        ("--since", values(&[])),
        ("--state", values(&["Todo", "In Progress", "Ben's"])),
    ];
    let known = known.map(|(name, values)| (name.to_owned(), values)).into_iter().collect();
    for (before, after, offers) in [
        ("", "--", "--all --label --lead --since --state"),
        ("--a", "--all ", ""),
        ("words --l", "words --l", "--label --lead"),
        ("--s", "--s", "--since --state"),
        ("--st", "--state ", ""),
        ("--label ", "--label ", "Backend Backlog tool Web"),
        ("--label b", "--label Back", "Backend Backlog tool"),
        ("--label Web,backe", "--label Web,Backend ", ""),
        ("--label=w", "--label=Web ", ""),
        ("--state in", "--state 'In Progress' ", ""),
        ("--state 'in pro", "--state 'In Progress' ", ""),
        ("--state be", "--state \"Ben's\" ", ""),
        ("--since ", "--since ", ""),
        ("--all --s", "--all --s", "--since --state"),
        ("refund", "refund", ""),
        ("--x", "--x", ""),
    ] {
        let (now, found) = trk::tui::complete(before, &known);
        assert_eq!((now.as_str(), found.join(" ").as_str()), (after, offers), "{before:?}");
    }
}

/// The menu and the typed options are one thing, so the menu must understand and keep what was typed (TRK-298).
#[test]
fn ui_31_a_value_is_replaced_in_the_search_and_the_rest_stays_as_written() {
    let label = ["--any-label", "--label"];
    for (line, options, found, new, after) in [
        ("", &label[..], vec![], vec!["Backend"], "--any-label Backend"),
        ("cart --state 'In Progress',Todo", &["--state"], vec!["In Progress", "Todo"], vec!["Todo"], "cart --state Todo"),
        ("--label=api  \"two words\" --any-label a,b", &label, vec!["api", "a", "b"], vec!["a b", "c"], "\"two words\" --any-label 'a b,c'"),
        ("--state todo round", &["--state"], vec!["todo"], vec![], "round"),
        ("round --state", &["--state"], vec![], vec!["Todo"], "round --state --state Todo"),
    ] {
        assert_eq!(trk::tui::values(line, options), found, "{line}");
        let new: Vec<String> = new.into_iter().map(str::to_owned).collect();
        assert_eq!(trk::tui::with(line, options, &new), after, "{line}");
    }
}

#[test]
fn ui_31_a_filter_is_chosen_without_knowing_an_option() {
    let (_world, _claude, anna) = waiting("sqlite");
    for size in [(60, 15), (130, 40)] {
        let mut screen = opened(&anna, size);
        screen.press("3");
        screen.until("the work", |text| text.contains("[3 ") && text.contains("Search: press / to type, f to choose"));
        // One value takes f, the field and the value, each with Enter. The letters leave only what contains them.
        screen.press("f");
        let text = screen.shows("Show only issues by");
        assert!(text.contains("> State") && text.contains("  Priority") && !text.contains("Sprint"), "{text}");
        screen.press("prio\r");
        screen.shows("Show only these: Priority");
        screen.press("high\r");
        screen.until("one value", |text| text.contains("Search: --priority High") || text.contains("Search: --priority high"));
        // Several are ticked, a second field is added, and the menu says what holds.
        screen.press("f");
        screen.until("what holds", |text| text.contains("Priority   high"));
        screen.press("state\r");
        screen.shows("Show only these: State");
        screen.press("todo review \r");
        let both = screen.until("both", |text| text.contains("--priority high --state ") && text.contains(" · Esc shows all"));
        assert!(size.0 < 80 || both.contains("Todo") && both.contains("Review"), "{both}");
        // Esc goes one step back and changes nothing.
        screen.press("fprio\r");
        screen.shows("✔ high");
        screen.press("\u{1b}");
        screen.shows("Show only issues by");
        // Taking the tick away gives up only that.
        screen.press("prio\r");
        screen.shows("✔ high");
        screen.press(" \r");
        screen.until("without it", |text| text.contains("Search: --state ") && !text.contains("--priority"));
        screen.press("q");
        assert!(screen.ends().success());
    }
}

/// UI-30: The owner pressed Enter on a row, was in another tab in another mode, and the list was gone (TRK-295, 2027-01-01).
#[test]
fn ui_30_a_tab_always_shows_the_same_list_and_esc_goes_back_to_it() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Release"]);
    for (title, state) in [("Export", "todo"), ("Refund", "todo"), ("Later", "backlog")] {
        anna.ok(&["new", title, "--state", state]);
    }
    for size in [(60, 15), (80, 24), (130, 40)] {
        let mut screen = opened(&anna, size);
        // Without what was wiped at the end, which the terminal still has as spaces.
        let list = |text: &str| text.trim_end().lines().skip(1).map(|line| left(line).trim_end().to_owned()).collect::<Vec<_>>();
        let mut seen: Vec<Vec<String>> = Vec::new();
        // The first one comes last, because it says so if somebody is there already.
        for tab in ["2", "3", "4", "5", "6", "1"] {
            screen.press(tab);
            screen.until(tab, |text| text.contains(&format!("[{tab} ")));
            // The tab stands in the first line, and the rest may still be on its way.
            std::thread::sleep(std::time::Duration::from_millis(200));
            seen.push(list(&screen.text()));
        }
        for (tab, before) in ["2", "3", "4", "5", "6", "1"].into_iter().zip(&seen) {
            screen.press(tab);
            screen.until(tab, |text| text.contains(&format!("[{tab} ")) && list(text) == *before);
        }
        // A search narrows every tab in its place. The numbers of the tabs and a bar over the whole width say so until Esc (TRK-296).
        screen.press("3/refund\r");
        for (tab, rows) in [("3", "1 of 3"), ("1", "0 of 0"), ("2", "0 of 0"), ("4", "1 of 3"), ("5", "1 of 2"), ("6", "1 of 3")] {
            screen.press(tab);
            let text = screen.until(tab, |text| text.contains(&format!("[{tab} ")) && text.contains(&format!("Search: refund   {rows} · Esc shows all")));
            assert_eq!((text.contains("PAY-2"), text.contains("PAY-1 ")), (!rows.starts_with('0'), false), "{text}");
            // On a narrow screen the line of the tabs has no room for the numbers, so the text has to say where to look.
            let text = text.replace('│', " ").split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(rows.starts_with('1') || text.contains("nothing here fits the search. Look in 3 Work (1), 4 Milestones (1), 5 Order (1)"), "{text}");
            assert!(size.0 < 80 || text.contains("3 Work 1") && text.contains("5 Order 1"), "{text}");
        }
        // An order is that of all.
        screen.press("5");
        screen.until("the order", |text| text.contains("[5 ") && text.contains("1 of 2"));
        screen.press("K");
        screen.shows("an order needs the whole list. Esc ends the search");
        // What was found stays chosen, so that it is seen among the others.
        screen.press("3");
        screen.until("the work", |text| text.contains("[3 ") && chosen(text, "PAY-2"));
        screen.press("\u{1b}");
        let text = screen.until("all", |text| ["[3 ", "PAY-1", "PAY-3", "Search: press /"].iter().all(|part| text.contains(part)) && chosen(text, "PAY-2"));
        // Beginning to type moves nothing and leaves no empty line.
        screen.press("/");
        let typing = screen.until("the field", |text| text.contains("Enter search"));
        let place = |text: &str| text.lines().position(|line| line.starts_with(" Search:"));
        assert_eq!(place(&text), place(&typing), "{typing}");
        assert!(size.1 == 15 || typing.lines().last().unwrap().contains("Words, or options"), "{typing}");
        screen.press("\u{1b}");
        screen.shows("Search: press /");
        screen.press("q");
        assert!(screen.ends().success());
    }
}

/// The board is the list in columns, and the filter is that of `trk ls`.
#[test]
fn ui_12_the_board_shows_the_sections_of_the_list_and_the_filter_is_that_of_the_command() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["label", "Backend"]);
    for (title, more) in [("Table", &["--state", "todo", "--label", "Backend"][..]), ("Show it", &["--state", "todo", "--blocked-by", "1"]), ("Idea", &[])] {
        anna.ok(&[&["new", title][..], more].concat());
    }
    claude.ok(&["next", "1"]);
    let mut screen = opened(&anna, (130, 30));
    screen.press("6");
    let text = screen.until("the board", |text| text.contains("In Progress · 1") && text.contains("Todo · 1") && text.contains("waits for PAY-1"));
    let head = text.lines().find(|line| line.contains("Todo · 1")).unwrap();
    assert!(head.contains("In Progress · 1"), "beside each other: {text}");
    // From one column to the next, and into an issue and out again. What it waits for can be opened too.
    screen.press("\r");
    screen.shows("Waits for");
    screen.press("\t\r");
    screen.until("what it waits for", |text| text.contains("│ PAY-1  Table") && text.contains("Waits for this one"));
    screen.press("\u{1b}");
    std::thread::sleep(std::time::Duration::from_millis(200));
    screen.press("\u{1b}");
    screen.until("the board again", |text| chosen(text, "PAY-2") && text.contains("─ ○ Todo · 1") && !text.contains("Open issues"));
    // Moving a claimed issue would end the claim.
    screen.press("\u{1b}[Cs");
    screen.shows("anna works on PAY-1. trk release 1 would end that");
    screen.press("\u{1b}");
    screen.until("the board without the note", |text| !text.contains("trk release 1"));
    screen.press("/");
    screen.shows("Words, or options of trk ls");
    // The options come from the command, and their values from the tracker.
    screen.press("--lab\tb\t");
    screen.shows("--label Backend");
    screen.press("\u{15}--no blockers --all\r");
    let text = screen.until("the filter", |text| text.contains("Search: --no blockers --all   2 of 3 · Esc shows all"));
    assert!(text.contains("PAY-1") && text.contains("PAY-3"), "{text}");
    screen.press("/\u{15}--lable x\r");
    // It is corrected where it was typed.
    let text = screen.until("the reason", |text| text.contains("Search: --lable x") && text.contains("unexpected argument '--lable'"));
    assert!(text.contains("Enter search"), "{text}");
    screen.press("\u{15}");
    screen.until("nothing typed", |text| !text.contains("--lable x"));
    // The first one leaves the line with what was searched before, the second one that search.
    screen.press("\u{1b}");
    screen.until("the earlier search", |text| text.contains("Search: --no blockers --all   2 of 3 · Esc shows all"));
    screen.press("\u{1b}");
    screen.until("the board again", |text| text.contains("[6 Board]") && text.contains("Todo · 1") && !text.contains("2 of 3"));
    // The command for an agent, as over SSH by the terminal itself.
    screen.press("/table\r");
    screen.until("one", |text| text.contains("Search: table   1 of 3"));
    screen.press("y");
    screen.shows("> trk show 1");
    assert!(in_box(&screen.text()).contains("PAY-1 Table"), "{}", screen.text());
    screen.press("\r");
    screen.shows("copied: trk show 1");
    let copied = b"\x1b]52;c;dHJrIHNob3cgMQ==\x07";
    assert!(screen.bytes().windows(copied.len()).any(|part| part == copied));
    screen.press("q");
    assert!(screen.ends().success());
}

/// UI-25: The owner had used the screen for days and never found out how to search (2027-01-01).
#[test]
fn ui_25_the_search_is_visible_from_the_start() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, state) in [("Export rows", "todo"), ("Export later", "backlog"), ("Refund", "todo"), ("Export before", "canceled")] {
        anna.ok(&["new", title, "--state", state]);
    }
    for size in [(60, 15), (120, 30)] {
        let mut screen = opened(&anna, size);
        for view in ["1", "2", "3", "4"] {
            screen.press(view);
            screen.until(view, |text| text.contains(&format!("[{view} ")) && text.lines().any(|line| line.starts_with(" Search: press / ")));
        }
        // Backlog is in the list, and words find it all the same. They are typed in the line that names the search (TRK-294).
        screen.press("3");
        screen.shows("Backlog · 1");
        screen.press("/exp");
        let typing = screen.until("the words", |text| {
            text.lines().any(|line| line.starts_with(" Search: exp ") && line.trim_end().ends_with("2 of 3")) && text.contains("Enter search")
        });
        assert!(typing.matches("exp").count() == 1 && !typing.contains("new line"), "{typing}");
        // The list has followed already.
        assert!(typing.contains("PAY-1") && typing.contains("PAY-2") && !typing.contains("PAY-3"), "{typing}");
        screen.press("\u{1b}");
        screen.shows("Search: press /");
        screen.press("/export\r");
        let found = screen.until("both", |text| text.contains("Search: export   2 of 3 · Esc shows all"));
        assert!(found.contains("PAY-1") && found.contains("PAY-2") && !found.contains("PAY-3") && !found.contains("PAY-4"), "{found}");
        // The same key refines it or begins another one, and the key that is named ends it.
        screen.press("/\u{1b}[F later\r");
        screen.until("one", |text| text.contains("Search: export later   1 of 3") && !text.contains("PAY-1 "));
        screen.press("/refund\r");
        screen.until("another", |text| text.contains("Search: refund   1 of 3") && text.contains("PAY-3"));
        screen.press("\u{1b}");
        screen.until("all", |text| text.contains("PAY-3") && text.contains("Search: press /"));
        screen.press("q");
        assert!(screen.ends().success());
    }
}

/// UI-33: What is done was nowhere on the screen, and a line named an option instead of leading there (TRK-289).
#[test]
fn ui_33_closed_issues_stay_in_sight_for_a_week_and_enter_leads_to_all() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["Export", "Refund", "Receipt", "Cart"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["set", "2", "--state", "done"]);
    anna.ok(&["set", "3", "--state", "canceled"]);
    let mut screen = opened(&anna, (80, 24));
    // The first tab has them where its list leaves room.
    let text = screen.shows("Closed in the last seven days · 2");
    assert!(text.contains("[1 You 0]") && text.contains("✔ PAY-2") && text.contains("✘ PAY-3"), "{text}");
    screen.press("3");
    let text = screen.until("the work", |text| text.contains("[3 Work 2]") && text.contains("Closed in the last seven days · 2"));
    assert!(text.contains("[3 Work 2]") && text.find("PAY-4") < text.find("PAY-2"), "{text}");
    assert!(text.contains("PAY-2") && text.contains("Done") && text.contains("Canceled") && !text.contains("closed earlier"), "{text}");
    // Whoever accepts work stays where they are.
    screen.press("a");
    screen.until("kept or refused", |text| text.contains("PAY-1"));
    screen.press("/--state closed\r");
    let text = screen.shows("2 fit ·");
    assert!(text.contains("PAY-2") && text.contains("PAY-3") && !text.contains("PAY-1"), "{text}");
    screen.press("\u{1b}");
    screen.shows("PAY-1");
    screen.press("q");
    assert!(screen.ends().success());
    // Long ago: one row leads to them, and Enter lists them.
    let month = 30 * 24 * 3600;
    let mut app = trk::tui::App::of("here".into());
    desk(&world, |desk, _| {
        assert_eq!(desk.closed(Time(0)).unwrap().rows.len(), 2);
        let later = Time(desk.issue(2).unwrap().unwrap().row.issue.completed.unwrap().0 + month);
        assert!(desk.closed(later).unwrap().rows.is_empty());
        let trk::tui::Message::Loaded(Ok(mut shown)) = loaded(desk, later, Vec::new()) else { unreachable!() };
        shown.work = desk.issues(Issue::is_open, Split::State).unwrap();
        app.update(trk::tui::Message::Loaded(Ok(shown)));
    });
    deciding::press(&mut app, "3↓↓↓↓");
    assert!(app.items().last().is_some_and(|(item, _)| *item == trk::tui::Item::Earlier));
    deciding::press(&mut app, "\n");
    assert_eq!(app.filter, "--state closed", "{:?} {:?}", app.subject(), app.message);
}

/// UI-34: The same rule as the command, and the selection of several searches together (TRK-290).
#[test]
fn ui_34_the_next_issue_is_marked_and_a_selection_outlives_a_search() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, priority) in [("Export refunds", "low"), ("Round cents", "high"), ("Keep the cart", "high")] {
        anna.ok(&["new", title, "--state", "todo", "--priority", priority]);
    }
    let mut screen = opened(&anna, (80, 24));
    screen.press("3");
    let text = screen.shows("next up");
    let marked = text.lines().find(|line| line.contains("next up")).unwrap().to_owned();
    assert!(marked.contains("PAY-2") && text.matches("next up").count() == 1, "{text}");
    screen.press("/export\r");
    screen.shows("1 of 3 · Esc shows all");
    screen.press(" ");
    screen.shows("1 selected");
    screen.press("/cart\r");
    screen.until("one more to select", |text| text.contains("1 selected, 1 of them not in sight") && chosen(text, "PAY-3") && text.contains("Esc shows all"));
    screen.press(" ");
    screen.shows("2 selected, 1 of them not in sight");
    // Esc ends the search first, as its line says.
    screen.press("\u{1b}");
    screen.until("both", |text| text.contains(" 2 selected ") && text.contains("PAY-2"));
    screen.press("p");
    screen.shows("How urgent is PAY-3, PAY-1?");
    screen.press("urg\r");
    screen.shows("priority urgent");
    screen.press("Sq");
    assert!(screen.ends().success());
    assert!(claude.ok(&["next"]).contains("PAY-1"), "the one that is urgent now");
}

/// UI-35: Results came only after Enter, no list could be sorted, and a filter hid Backlog without a word (TRK-300).
#[test]
fn ui_35_the_lists_follow_what_is_typed_and_are_sorted_in_the_same_line() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, more) in [
        ("Round cents", &["--state", "todo", "--priority", "high", "--due", "2031-05-01"][..]),
        ("Export rows", &["--state", "todo", "--due", "2030-01-01"]),
        ("Keep the cart", &["--state", "todo"]),
        ("Another day", &["--state", "backlog", "--priority", "high"]),
    ] {
        anna.ok(&[&["new", title], more].concat());
    }
    let order = |text: &str| -> Vec<u32> {
        let rows = text.lines().filter_map(|line| line.split_once("PAY-").filter(|(before, _)| before.chars().count() == 4)?.1.chars().next()?.to_digit(10));
        rows.collect()
    };
    for size in [(60, 15), (80, 24), (99, 40)] {
        let mut screen = opened(&anna, size);
        screen.press("3");
        screen.until("the tab", |text| text.contains("[3 ") && order(text) == [1, 2, 3, 4]);
        screen.press("jj/");
        screen.press("ex");
        screen.until("one while typing", |text| order(text) == [2] && text.contains("1 of 4"));
        // An option is not wrong before it is finished.
        screen.press("\u{7f}\u{7f}--pri");
        let text = screen.shows("Search: --pri");
        assert!(!text.contains("unexpected") && !text.contains("error"), "{text}");
        screen.press("ority high");
        screen.until("also in Backlog", |text| order(text) == [1, 4] && text.contains("2 of 4"));
        // Whoever stops typing is where they were.
        screen.press("\u{1b}");
        let text = screen.until("all again", |text| order(text) == [1, 2, 3, 4] && text.contains("Search: press /"));
        assert!(chosen(&text, "PAY-3"), "{text}");
        // The menu says what each value would show.
        screen.press("fprio\r");
        let text = screen.shows("high · 2");
        assert!(text.contains("none · 2") || size.1 < 24, "{text}");
        screen.press("\u{1b}");
        screen.shows("Show only issues by");
        screen.press("sort\r");
        screen.shows("newest first");
        screen.press("title\r");
        let text = screen.until("sorted", |text| order(text) == [2, 3, 1, 4]);
        assert!(text.contains("--sort title") && text.contains("4 of 4"), "{text}");
        screen.press("fsort\rdue\r");
        screen.until("by date", |text| order(text) == [2, 1, 3, 4] && text.contains("--sort due"));
        // What agents take has an order of its own.
        screen.press("5");
        screen.until("their order", |text| order(text) == [1, 2, 3] && text.contains("the order in which agents"));
        screen.press("3\u{1b}");
        screen.until("as it was", |text| order(text) == [1, 2, 3, 4] && text.contains("Search: press /"));
        screen.press("q");
        assert!(screen.ends().success());
    }
}
