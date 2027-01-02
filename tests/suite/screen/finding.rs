//! Searching, filtering and sorting, and what stays in sight.
use super::*;
use trk::tui::View::{self, Agents, Milestones, Order, Work, You};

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
        screen.press(keys![View(Work)]);
        screen.until("the work", |text| is_on(text, View::Work) && text.contains("Search: press / to type, f to choose"));
        // One value takes f, the field and the value, each with Enter. The letters leave only what contains them.
        screen.press(keys![Fields]);
        let text = screen.shows("Show only issues by");
        assert!(text.contains("> State") && text.contains("  Priority") && !text.contains("Sprint"), "{text}");
        screen.press(keys!["prio", Enter]);
        screen.shows("Show only these: Priority");
        screen.press(keys!["high", Enter]);
        screen.until("one value", |text| text.contains("Search: --priority High") || text.contains("Search: --priority high"));
        // Several are ticked, a second field is added, and the menu says what holds.
        screen.press(keys![Fields]);
        screen.until("what holds", |text| text.contains("Priority   high"));
        screen.press(keys!["state", Enter]);
        screen.shows("Show only these: State");
        screen.press(keys!["todo", Confirm, "review", Confirm, Enter]);
        let both = screen.until("both", |text| text.contains("--priority high --state ") && text.contains(" · Esc shows all"));
        assert!(size.0 < 80 || both.contains("Todo") && both.contains("Review"), "{both}");
        // Esc goes one step back and changes nothing.
        screen.press(keys![Fields, "prio", Enter]);
        screen.shows("✔ high");
        screen.press(keys![Close]);
        screen.shows("Show only issues by");
        // Taking the tick away gives up only that.
        screen.press(keys!["prio", Enter]);
        screen.shows("✔ high");
        screen.press(keys![Confirm, Enter]);
        screen.until("without it", |text| text.contains("Search: --state ") && !text.contains("--priority"));
        screen.press(keys![Quit]);
        assert!(screen.ends().success());
    }
}

/// The first line says that something fits in this tab, in whatever form it has room for.
fn finds_one(text: &str, view: View) -> bool {
    let (line, name) = (text.replace(' ', ""), tab(view).replace(' ', ""));
    [&name[..4], &name].iter().any(|name| line.contains(&format!("{name}1")))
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
        let tabs = [Agents, Work, Milestones, Order, View::Board, You];
        for view in tabs {
            screen.press(keys![View(view)]);
            screen.until("the tab", |text| is_on(text, view));
            // The tab stands in the first line, and the rest may still be on its way.
            std::thread::sleep(std::time::Duration::from_millis(200));
            seen.push(list(&screen.text()));
        }
        for (view, before) in tabs.into_iter().zip(&seen) {
            screen.press(keys![View(view)]);
            screen.until("the same rows", |text| is_on(text, view) && list(text) == *before);
        }
        // A search narrows every tab in its place. The numbers of the tabs and a bar over the whole width say so until Esc (TRK-296).
        screen.press(keys![View(Work), Filter, "refund", Enter]);
        for (view, rows) in tabs.into_iter().zip(["0 of 0", "1 of 2", "1 of 3", "1 of 2", "1 of 3", "0 of 0"]) {
            screen.press(keys![View(view)]);
            let text = screen.until("what it has of them", |text| is_on(text, view) && text.contains(&format!("Search: refund   {rows} · Esc shows all")));
            assert_eq!((text.contains("PAY-2"), text.contains("PAY-1 ")), (!rows.starts_with('0'), false), "{text}");
            // On a narrow screen the line of the tabs has no room for the numbers, so the text has to say where to look.
            let text = text.replace('│', " ").split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(
                rows.starts_with('1')
                    || text.contains(&format!("nothing here fits the search. Look in {} (1), {} (1), {} (1)", tab(Work), tab(Milestones), tab(Order))),
                "{text}"
            );
            assert!(!text.contains(&format!("{} 0", tab(View::Figures))), "they count all issues: {text}");
            // From 80 columns on the numbers are there, and names are cut for them.
            let has_one = |view| finds_one(&text, view);
            assert!(size.0 < 80 || has_one(View::Work) && has_one(View::Order), "{text}");
        }
        // An order is that of all.
        screen.press(keys![View(Order)]);
        screen.until("the order", |text| is_on(text, Order) && text.contains("1 of 2"));
        screen.press(keys![Raise]);
        screen.shows("an order needs the whole list. Esc ends the search");
        // What was found stays chosen, so that it is seen among the others.
        screen.press(keys![View(Work)]);
        screen.until("the work", |text| is_on(text, View::Work) && chosen(text, "PAY-2"));
        screen.press(keys![Clear]);
        let text = screen.until("all", |text| {
            ["PAY-1", "PAY-2", "Search: press /"].iter().all(|part| text.contains(part)) && is_on(text, View::Work) && chosen(text, "PAY-2")
        });
        // Beginning to type moves nothing and leaves no empty line.
        screen.press(keys![Filter]);
        let typing = screen.until("the field", |text| text.contains(&format!("{} search", sign(Act::Enter))));
        let place = |text: &str| text.lines().position(|line| line.starts_with(" Search:"));
        assert_eq!(place(&text), place(&typing), "{typing}");
        assert!(size.1 == 15 || typing.lines().last().unwrap().contains("Words, or options"), "{typing}");
        screen.press(keys![Close]);
        screen.shows("Search: press /");
        screen.press(keys![Quit]);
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
    screen.press(keys![View(Board)]);
    let text = screen.until("the board", |text| text.contains("In Progress · 1") && text.contains("Todo · 1") && text.contains("waits for PAY-1"));
    let head = text.lines().find(|line| line.contains("Todo · 1")).unwrap();
    assert!(head.contains("In Progress · 1"), "beside each other: {text}");
    // From one column to the next, and into an issue and out again. What it waits for can be opened too.
    screen.press(keys![Open]);
    screen.shows("Waits for");
    screen.press(keys![NextLink, Open]);
    screen.until("what it waits for", |text| text.contains("│ PAY-1  Table") && text.contains("Waits for this one"));
    screen.press(keys![Back]);
    std::thread::sleep(std::time::Duration::from_millis(200));
    screen.press(keys![Clear]);
    screen.until("the board again", |text| chosen(text, "PAY-2") && text.contains("─ ○ Todo · 1") && !text.contains("Waits for this one"));
    // Moving a claimed issue would end the claim.
    screen.press(keys![Right, Sort]);
    screen.shows("anna works on PAY-1. trk release 1 would end that");
    screen.press(keys![Close]);
    screen.until("the board without the note", |text| !text.contains("trk release 1"));
    screen.press(keys![Filter]);
    screen.shows("Words, or options of trk ls");
    // The options come from the command, and their values from the tracker.
    screen.press(keys!["--lab", Forward, "b", Forward]);
    screen.shows("--label Backend");
    screen.press(keys![WIPE, "--no blockers --all", Enter]);
    let text = screen.until("the filter", |text| text.contains("Search: --no blockers --all   2 of 3 · Esc shows all"));
    assert!(text.contains("PAY-1") && text.contains("PAY-3"), "{text}");
    screen.press(keys![Filter, WIPE, "--lable x", Enter]);
    // It is corrected where it was typed.
    let text = screen.until("the reason", |text| text.contains("Search: --lable x") && text.contains("unexpected argument '--lable'"));
    assert!(text.contains(&format!("{} search", sign(Act::Enter))), "{text}");
    screen.press(keys![WIPE]);
    screen.until("nothing typed", |text| !text.contains("--lable x"));
    // The first one leaves the line with what was searched before, the second one that search.
    screen.press(keys![Close]);
    screen.until("the earlier search", |text| text.contains("Search: --no blockers --all   2 of 3 · Esc shows all"));
    screen.press(keys![Clear]);
    screen.until("the board again", |text| text.contains(&format!("[{}]", tab(View::Board))) && text.contains("Todo · 1") && !text.contains("2 of 3"));
    // The command for an agent, as over SSH by the terminal itself.
    screen.press(keys![Filter, "table", Enter]);
    screen.until("one", |text| text.contains("Search: table   1 of 3"));
    screen.press(keys![Copy]);
    screen.shows("> trk show 1");
    assert!(in_box(&screen.text()).contains("PAY-1 Table"), "{}", screen.text());
    screen.press(keys![Enter]);
    screen.shows("copied: trk show 1");
    let copied = b"\x1b]52;c;dHJrIHNob3cgMQ==\x07";
    assert!(screen.bytes().windows(copied.len()).any(|part| part == copied));
    screen.press(keys![Quit]);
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
        for view in [You, Agents, Work, Milestones] {
            screen.press(keys![View(view)]);
            screen.until("the tab", |text| is_on(text, view) && text.lines().any(|line| line.starts_with(" Search: press / ")));
        }
        // Words find what is in Backlog all the same. They are typed in the line that names the search (TRK-294).
        screen.press(keys![View(Board)]);
        screen.shows("Backlog · 1");
        screen.press(keys![Filter, "exp"]);
        let typing = screen.until("the words", |text| {
            text.lines().any(|line| line.starts_with(" Search: exp ") && line.trim_end().ends_with("2 of 3"))
                && text.contains(&format!("{} search", sign(Act::Enter)))
        });
        assert!(typing.matches("exp").count() == 1 && !typing.contains("new line"), "{typing}");
        // The list has followed already.
        assert!(typing.contains("PAY-1") && typing.contains("PAY-2") && !typing.contains("PAY-3"), "{typing}");
        screen.press(keys![Close]);
        screen.shows("Search: press /");
        screen.press(keys![Filter, "export", Enter]);
        let found = screen.until("both", |text| text.contains("Search: export   2 of 3 · Esc shows all"));
        assert!(found.contains("PAY-1") && found.contains("PAY-2") && !found.contains("PAY-3") && !found.contains("PAY-4"), "{found}");
        // The same key refines it or begins another one, and the key that is named ends it.
        screen.press(keys![Filter, Last, " later", Enter]);
        screen.until("one", |text| text.contains("Search: export later   1 of 3") && !text.contains("PAY-1 "));
        screen.press(keys![Filter, "refund", Enter]);
        screen.until("another", |text| text.contains("Search: refund   1 of 3") && text.contains("PAY-3"));
        screen.press(keys![Clear]);
        screen.until("all", |text| text.contains("PAY-3") && text.contains("Search: press /"));
        screen.press(keys![Quit]);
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
    assert!(text.contains(&format!("[{} You 0]", sign(Act::View(View::You)))) && text.contains("✔ PAY-2") && text.contains("✘ PAY-3"), "{text}");
    screen.press(keys![View(Work)]);
    let text = screen.until("the work", |text| is_on(text, View::Work) && text.contains("Closed in the last seven days · 2"));
    // They are one row until somebody opens it, because they are no work any more, and are not counted with it (TRK-340).
    assert!(text.contains("─ Work ─") && text.contains("Todo · 2") && text.contains("▸ ✔ Closed") && !text.contains("PAY-2"), "{text}");
    screen.press(keys![Last, Open]);
    let text = screen.until("what was closed", |text| text.contains("PAY-2") && text.contains("PAY-3"));
    assert!(text.find("PAY-4") < text.find("PAY-2") && text.contains("Done") && text.contains("Canceled") && !text.contains("closed earlier"), "{text}");
    screen.press(keys![First]);
    screen.until("the first one", |text| chosen(text, "PAY-1"));
    // Whoever accepts work stays where they are.
    screen.press(keys![Accept]);
    screen.until("kept or refused", |text| text.contains("PAY-1"));
    // The menu says which states open and closed stand for, which looked like two others beside them.
    screen.press(keys![Fields, "state", Enter]);
    let text = screen.until("the states", |text| text.contains("○ closed · 2"));
    let places =
        ["○ open · 2", "  ○ Backlog · 0", "  ○ Todo · 2", "  ○ Review · 0", "○ closed · 2", "  ○ Done · 1", "  ○ Canceled · 1"].map(|words| text.find(words));
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "{text}");
    screen.press(keys![Close, Close]);
    screen.press(keys![Filter, "--state closed", Enter]);
    let text = screen.shows("2 fit ·");
    assert!(text.contains("PAY-2") && text.contains("PAY-3") && !text.contains("PAY-1"), "{text}");
    screen.press(keys![Clear]);
    screen.shows("PAY-1");
    screen.press(keys![Quit]);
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
    deciding::press(&mut app, keys![View(Work), Down, Down, Down, Down]);
    assert!(app.items().last().is_some_and(|(item, _)| *item == trk::tui::Item::Earlier));
    deciding::press(&mut app, keys![Open]);
    assert_eq!(app.filter, "--state closed", "{:?} {:?}", app.subject(), app.message);
}

/// UI-30: If the results came while another tab was open, the found row was only shown as chosen, and Esc went back to an older one (2027-01-02).
#[test]
fn ui_30_what_a_search_shows_as_chosen_is_chosen_after_it() {
    let (world, claude) = World::new("sqlite");
    for title in ["Export", "Refund"] {
        claude.ok(&["new", title, "--state", "todo"]);
    }
    let read = |filter: &str| {
        let trk::tui::Message::Loaded(Ok(mut shown)) = seen(&world, Vec::new()) else { unreachable!() };
        shown.filter = filter.into();
        shown.fits = desk(&world, |desk, _| desk.issues(|issue| issue.title.to_lowercase().contains(filter), Split::State).unwrap());
        trk::tui::Message::Loaded(Ok(shown))
    };
    let mut app = trk::tui::App::of("here".into());
    app.update(read(""));
    deciding::press(&mut app, keys![View(Work)]);
    assert_eq!(app.subject(), Some(trk::tui::Item::Issue(1)));
    deciding::press(&mut app, keys![Filter, "refund", Enter, View(You)]);
    app.update(read("refund"));
    deciding::press(&mut app, keys![View(Work)]);
    assert_eq!(app.subject(), Some(trk::tui::Item::Issue(2)));
    deciding::press(&mut app, keys![Clear]);
    app.update(read(""));
    assert_eq!(app.subject(), Some(trk::tui::Item::Issue(2)));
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
    screen.press(keys![View(Work)]);
    let text = screen.shows("next up");
    let marked = text.lines().find(|line| line.contains("next up")).unwrap().to_owned();
    assert!(marked.contains("PAY-2") && text.matches("next up").count() == 1, "{text}");
    screen.press(keys![Filter, "export", Enter]);
    screen.shows("1 of 3 · Esc shows all");
    screen.press(keys![Mark]);
    screen.shows("1 selected");
    screen.press(keys![Filter, "cart", Enter]);
    screen.until("one more to select", |text| text.contains("1 selected, 1 of them not in sight") && chosen(text, "PAY-3") && text.contains("Esc shows all"));
    screen.press(keys![Mark]);
    screen.shows("2 selected, 1 of them not in sight");
    // Esc ends the search first, as its line says.
    screen.press(keys![Clear]);
    screen.until("both", |text| text.contains(" 2 selected ") && text.contains("PAY-2"));
    screen.press(keys![Priority]);
    screen.shows("How urgent is PAY-3, PAY-1?");
    screen.press(keys!["urg", Enter]);
    screen.shows("priority urgent");
    screen.press(keys![SendNow, Quit]);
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
        screen.press(keys![View(Work)]);
        screen.until("the tab", |text| is_on(text, View::Work) && order(text) == [1, 2, 3]);
        screen.press(keys![Down, Down, Filter]);
        screen.press(keys!["ex"]);
        screen.until("one while typing", |text| order(text) == [2] && text.contains("1 of 3"));
        // An option is not wrong before it is finished.
        screen.press(keys![RUB, RUB, "--pri"]);
        let text = screen.shows("Search: --pri");
        assert!(!text.contains("unexpected") && !text.contains("error"), "{text}");
        screen.press(keys!["ority high"]);
        screen.until("also in Backlog", |text| order(text) == [1] && text.contains("1 of 3") && (size.0 != 80 || finds_one(text, View::Backlog)));
        // Whoever stops typing is where they were.
        screen.press(keys![Close]);
        let text = screen.until("all again", |text| order(text) == [1, 2, 3] && text.contains("Search: press /"));
        assert!(chosen(&text, "PAY-3"), "{text}");
        // The menu says what each value would show.
        screen.press(keys![Fields, "prio", Enter]);
        let text = screen.shows("high · 2");
        assert!(text.contains("none · 2") || size.1 < 24, "{text}");
        screen.press(keys![Close]);
        screen.shows("Show only issues by");
        screen.press(keys!["sort", Enter]);
        screen.shows("newest first");
        screen.press(keys!["title", Enter]);
        let text = screen.until("sorted", |text| order(text) == [2, 3, 1]);
        assert!(text.contains("by title") && !text.contains("4 of 4"), "{text}");
        screen.press(keys![Fields, "sort", Enter, "due", Enter]);
        screen.until("by date", |text| order(text) == [2, 1, 3] && text.contains("due first"));
        // What agents take has an order of its own.
        screen.press(keys![View(Order)]);
        screen.until("their order", |text| order(text) == [1, 2, 3] && text.contains("Agents take"));
        // Its first choice is none.
        screen.press(keys![View(Work), Fields, "sort", Enter, Enter]);
        screen.until("as it was", |text| order(text) == [1, 2, 3] && text.contains("Search: press /"));
        screen.press(keys![Quit]);
        assert!(screen.ends().success());
    }
}
