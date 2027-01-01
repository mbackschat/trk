//! Priorities, milestones, sprints, the order and the board.
use super::*;

/// Everything about several issues in one push, and a loop is refused while the person still looks at it.
#[test]
fn ui_10_several_selected_issues_are_planned_in_one_push_and_a_loop_is_refused_at_once() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["settings", "--add-member", "ben"]);
    anna.ok(&["label", "Backend"]);
    anna.ok(&["label", "Old"]);
    anna.ok(&["milestone", "Cart"]);
    anna.ok(&["new", "Table", "--state", "todo", "--label", "Old"]);
    anna.ok(&["new", "Show it", "--state", "todo"]);
    anna.ok(&["new", "Draw it", "--state", "todo"]);
    // Every publication has one row there, whatever it changes.
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let pushes = || store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = pushes();
    let mut screen = opened(&anna, (140, 40));
    screen.press(keys![View(Work), Hold]);
    screen.shows(&format!("held until {}", sign(Act::SendNow)));
    screen.press(keys![Mark, Mark]);
    screen.until("two of them", |text| text.contains("2 selected") && text.contains(" *○ PAY-1  Table") && text.contains(" *○ PAY-2  Show it"));
    screen.press(keys![Priority, "high", Enter]);
    screen.until("the priority", |text| text.matches("→ priority high").count() == 2);
    // One label for both, and the other one is taken from the only issue that has it.
    screen.press(keys![Labels]);
    screen.until("the labels", |text| text.contains("Labels of PAY-1, PAY-2") && text.contains("– Old  (some of them)") && text.contains("○ Backend"));
    screen.press(keys!["back", Confirm, Enter]);
    screen.until("the label", |text| text.matches("→ +Backend").count() == 2 && !text.contains("-Old"));
    screen.press(keys![Milestone, "cart", Enter]);
    screen.until("the milestone", |text| text.matches("→ M1").count() == 2);
    screen.press(keys!["oben", Enter]);
    screen.until("who does it", |text| text.matches("→ for ben").count() == 2);
    screen.press(keys![Blockers]);
    screen.shows("What has to be done before PAY-1, PAY-2?");
    screen.press(keys!["draw", Confirm, Enter]);
    screen.until("the order", |text| text.matches("→ waits for PAY-3").count() == 2 && text.contains("10 held"));
    // PAY-3 cannot wait for one that waits for it, although nothing of this is stored.
    screen.press(keys![Clear]);
    screen.until("none selected", |text| !text.contains("selected"));
    screen.press(keys![Blockers]);
    screen.shows("What has to be done before PAY-3?");
    screen.press(keys!["table", Confirm, Enter]);
    let text = screen.shows("this was not kept");
    assert!(text.contains("10 held") && text.contains("PAY-1") && text.contains("PAY-3"), "{text}");
    assert_eq!(pushes(), before, "nothing has left yet");
    screen.press(keys![SendNow]);
    screen.shows("10 decisions stored");
    assert_eq!(pushes(), before + 1);
    let fields = "priority,labels,milestone,assignee,blocked_by";
    let read = |id: &str| serde_json::from_str::<Value>(&anna.ok(&["show", id, "--json", fields])).unwrap();
    for (id, labels) in [("1", json!(["Backend", "Old"])), ("2", json!(["Backend"]))] {
        assert_eq!(read(id), json!({"priority": 2, "labels": labels, "milestone": "M1", "assignee": "ben", "blocked_by": [3]}), "{id}");
    }
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-17. A batch moves as a whole, so selecting two of its parts must not make the second one look changed by somebody else.
#[test]
fn ui_17_a_person_plans_a_sprint_on_the_screen() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["One", "Two", "Three", "Four"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["batch", "Whole", "3", "4", "--state", "todo"]);
    let mut screen = opened(&anna, (120, 40));
    assert!(!screen.text().contains(&tab(View::Sprint)), "a tab that this project cannot use");
    screen.press(keys![View(Work), Hold, InSprint]);
    screen.shows("there are no sprints. Plan them with trk sprint --start");
    screen.press(keys![Close]);
    screen.until("the list", |text| !text.contains("there are no sprints"));
    screen.press(keys![View(Sprint)]);
    screen.until("how to begin", |text| text.contains(&format!("[{}", tab(View::Work))) && text.contains("there are no sprints"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    anna.ok(&["sprint", "--start", &Time(now - 86_400).to_string()[..10], "--weeks", "1", "--plan", "2", "--goal", "Refunds"]);
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let pushes = || store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = pushes();
    let mut screen = opened(&anna, (120, 40));
    screen.press(keys![View(Sprint), Hold]);
    screen.until("by sprint", |text| text.contains(&format!("[{}]", tab(View::Sprint))) && text.contains("no sprint"));
    // One, and both parts of the batch.
    screen.press(keys![Mark, Down, Mark, Mark, InSprint]);
    screen.until("the choice", |text| text.contains("In which sprint is PAY-1, PAY-3, PAY-4?") && text.contains(", current  Refunds"));
    screen.press(keys!["current", Enter]);
    screen.until("the plan", |text| text.matches("→ sprint S1").count() == 3);
    screen.press(keys![SendNow]);
    screen.shows("3 decisions stored");
    assert_eq!(pushes(), before + 1);
    let planned = || anna.ok(&["ls", "--fresh", "--sprint", "current", "--json", "number"]).matches("number").count();
    assert_eq!(planned(), 4, "the batch goes with its parts");
    screen.until("the section", |text| {
        let place = |word: &str| text.find(word).unwrap_or_default();
        text.contains("PAY-1  One") && place("PAY-5  Whole") < place("PAY-2  Two") && place(", current  Refunds") < place("PAY-1  One")
    });
    // And out of it again, which can be taken back.
    screen.press(keys![Clear]);
    screen.until("none selected", |text| !text.contains("selected"));
    screen.press(keys![Hold, InSprint, "no sprint", Enter]);
    screen.until("out of it", |text| text.contains("→ no sprint"));
    screen.press(keys![TakeBack]);
    screen.shows("taken back: ");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-16. The list shows the order as it will be, and the whole of it is stored in one push.
#[test]
fn ui_16_issues_are_moved_by_hand_in_the_order_that_the_list_shows() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, priority) in [("One", "high"), ("Two", "high"), ("Three", "high"), ("Four", "low"), ("Five", "high")] {
        anna.ok(&["new", title, "--state", "todo", "--priority", priority]);
    }
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let pushes = || store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = pushes();
    let order = |text: &str| -> String {
        let place = |word: &&str| text.find(&format!(" {word} "));
        let mut words = ["One", "Two", "Three", "Four", "Five"].into_iter().filter(|word| place(word).is_some()).collect::<Vec<_>>();
        words.sort_by_key(place);
        words.join(" ")
    };
    let mut screen = opened(&anna, (99, 40));
    screen.press(keys![View(Work), Hold, Raise]);
    screen.shows(&format!("{} shows the order, and {} and {} move an issue there", sign(Act::View(View::Order)), sign(Act::Raise), sign(Act::Lower)));
    screen.press(keys![View(Order)]);
    screen.until("by priority", |text| text.contains("Agents take the highest priority first") && order(text) == "One Two Three Five Four");
    // Pressed faster than anything can be kept.
    screen.press(keys![Down, Down, Raise, Raise]);
    screen.until("first of all", |text| order(text) == "Three One Two Five Four" && text.contains("→ before PAY-1") && text.contains("1 held"));
    screen.press(keys![Raise]);
    screen.shows(&format!("PAY-3 is the first of its priority already. {} changes the priority", sign(Act::Plan(Plan::Priority))));
    // Two as one block below the next one, with the moved one between them.
    screen.press(keys![Mark, Mark, Lower]);
    screen.until("a block", |text| order(text) == "Two Three One Five Four" && text.contains("2 held"));
    screen.press(keys![Clear]);
    screen.until("none selected", |text| !text.contains("selected"));
    // Another tab is another list, and this one is as it was left.
    screen.press(keys![View(Milestones)]);
    screen.until("the milestones", |text| text.contains(&format!("[{}", tab(View::Milestones))));
    screen.press(keys![View(Order)]);
    screen.until("the order", |text| text.contains(&format!("[{}]", tab(View::Order))) && order(text) == "Two Three One Five Four");
    assert_eq!(pushes(), before, "nothing has left yet");
    screen.press(keys![SendNow]);
    screen.shows("decisions stored");
    assert_eq!(pushes(), before + 1);
    let numbers = |options: &[&str]| -> Vec<u64> {
        let all: Vec<Value> = serde_json::from_str(&anna.ok(&[&["ls", "--fresh", "--json", "number"], options].concat())).unwrap();
        all.iter().map(|one| one["number"].as_u64().unwrap()).collect()
    };
    assert_eq!(numbers(&["--sort", "priority"]), [2, 3, 1, 5, 4]);
    assert_eq!(numbers(&["--sort", "manual"]), [1, 2, 3, 4, 5]);
    // To and fro is no decision, and what is taken back stands where it was.
    screen.press(keys![First, Hold, Lower]);
    screen.until("moved", |text| order(text) == "Three Two One Five Four" && text.contains("1 held"));
    screen.press(keys![Raise]);
    screen.until("back", |text| order(text) == "Two Three One Five Four" && !text.contains("→"));
    screen.press(keys![Lower]);
    screen.until("moved", |text| text.contains("→"));
    screen.press(keys![TakeBack]);
    screen.until("taken back", |text| text.contains("taken back: ") && order(text) == "Two Three One Five Four");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// What is chosen again replaces what was not sent, and choosing what is stored only takes that back.
#[test]
fn ui_10_planning_again_adds_nothing_twice_and_binds_only_what_is_changed() {
    let (world, claude) = World::new("sqlite");
    claude.ok(&["label", "Small", "Large", "--group", "Size", "--mode", "single"]);
    claude.ok(&["new", "Table", "--state", "todo", "--priority", "low", "--label", "Small"]);
    claude.ok(&["new", "Chair", "--state", "todo"]);
    let mut board = Board::new(world);
    board.press(keys![View(Work)]);
    board.choose(1);
    board.press(keys![Priority, "high", Enter]);
    assert_eq!(Value::Object(board.kept[0].decision.row.clone()), json!({"priority": "high", "was": {"priority": "low"}}));
    board.press(keys![Priority, "urgent", Enter]);
    assert_eq!((board.kept.len(), &board.kept[0].decision.row["priority"]), (1, &json!("urgent")));
    board.press(keys![Priority, "low", Enter]);
    assert!(board.kept.is_empty(), "{:?}", board.kept);
    // Of some labels an issue has only one.
    board.press(keys![Labels, "large", Confirm, Enter]);
    assert_eq!(Value::Object(board.kept[0].decision.row.clone()), json!({"add_labels": ["Large"], "remove_labels": ["Small"]}));
    // The list says what will be, and undoing it by hand leaves nothing.
    board.press(keys![Labels, "small", Confirm, Enter]);
    assert!(board.kept.is_empty(), "{:?}", board.kept);
    // A list that was only looked at decides nothing.
    board.press(keys![Labels, Enter]);
    assert!(board.kept.is_empty());
    // Nobody accepts several with one key if one of them has not been handed over.
    board.press(keys![Mark, Mark, Accept]);
    assert!(board.kept.is_empty() && board.app.message.as_ref().unwrap().contains("nobody has handed PAY-1 over yet"));
    // What has left the sight is not changed in passing.
    board.press(keys![View(You), View(Work)]);
    assert!(board.app.selected.is_empty());
}

/// UI-24: The owner could not get from the number of these issues to the issues, and the advice on the screen showed 1 of 30 (2027-01-01).
#[test]
fn ui_24_the_issues_without_a_milestone_stand_with_the_milestones() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Release"]);
    anna.ok(&["state", "Ready to ship", "--category", "started", "--next", "person"]);
    for (title, options) in [
        ("Planned", &["--milestone", "1", "--state", "todo"][..]),
        ("For later", &[]),
        ("Next", &["--state", "todo"]),
        ("Packed", &["--state", "Ready to ship"]),
        ("Over", &["--state", "canceled"]),
    ] {
        anna.ok(&["new", title].iter().chain(options).copied().collect::<Vec<_>>());
    }
    let mut screen = opened(&anna, (120, 30));
    screen.press(keys![View(Milestones)]);
    let list = screen.shows("No milestone");
    let list: String = list.lines().map(|line| left(line).to_owned() + "\n").collect();
    let below = list.split("No milestone").nth(1).unwrap();
    assert!(["PAY-2", "PAY-3", "PAY-4", "· 3"].iter().all(|name| below.contains(name)) && !below.contains("PAY-1 ") && !list.contains("PAY-5"), "{list}");
    // An entry before it is opened and left again without going anywhere else (TRK-295).
    screen.press(keys![Down, Down, Open]);
    screen.until("the issue", |text| text.contains(&label(Act::Back)));
    screen.press(keys![Back]);
    screen.until("the same list", |text| {
        text.contains(&format!("[{} 1]", tab(View::Milestones))) && text.contains("No milestone") && !text.contains(&label(Act::Back))
    });
    // They are planned there as everywhere, and then the heading has nothing left to show.
    screen.press(keys![Mark, Mark, Mark, Milestone]);
    screen.shows("Where does ");
    screen.press(keys!["Release", Enter]);
    screen.until("planned", |text| text.matches("→ Release").count() >= 3 || text.matches("→ M1").count() >= 3);
    screen.press(keys![SendNow]);
    screen.until("none left", |text| text.contains(&format!("[{} 1]", tab(View::Milestones))) && !text.contains("No milestone"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-27: A newcomer moved an issue and then made it urgent. The priority was refused, and only the move was stored (TRK-279, 2027-01-01).
#[test]
fn ui_27_a_new_priority_outlives_a_move_in_the_old_one() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["One", "Two", "Three", "Four"] {
        anna.ok(&["new", title, "--state", "todo", "--priority", "high"]);
    }
    let order = || serde_json::from_str::<Value>(&anna.ok(&["ls", "--sort", "priority", "--json", "number,priority"])).unwrap();
    let mut screen = opened(&anna, (120, 30));
    screen.press(keys![View(Order)]);
    screen.shows("Agents take the highest priority first");
    // The third goes up by one and the fourth behind it. Then the third becomes urgent, so it gives its place up, and the fourth keeps its own.
    screen.press(keys![Down, Down, Raise]);
    screen.shows("→ after PAY-1");
    screen.press(keys![Down, Down, Raise]);
    screen.until("both", |text| text.contains("→ after PAY-3"));
    screen.press(keys![Up, Priority, "Urgent", Enter]);
    let text = screen.until("the priority", |text| text.contains("→ priority urgent") && !text.contains("→ after PAY-3"));
    assert!(!text.contains("--within") && !text.contains("not kept") && text.contains("→ after PAY-1"), "{text}");
    // The other way round it is said before anything is decided.
    screen.press(keys![Raise]);
    screen.shows("PAY-3 gets another priority first");
    screen.press(keys![SendNow]);
    screen.shows("decisions stored");
    assert_eq!(order().as_array().unwrap().iter().map(|row| row["number"].as_u64().unwrap()).collect::<Vec<_>>(), [3, 1, 4, 2], "{}", order());
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-15: The milestones with their work are the schedule of `trk milestone --steps`, in its order and with its numbers.
#[test]
fn ui_15_the_schedule_is_that_of_the_command() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["settings", "--milestones-in-order", "true"]);
    for name in ["Later", "First", "Empty", "Over"] {
        anna.ok(&["milestone", name, "--due", "2020-01-31"]);
    }
    anna.ok(&["milestone", "2", "--before", "1"]);
    anna.ok(&["milestone", "4", "--close"]);
    for (title, options) in [
        ("Low", &["--milestone", "2", "--priority", "low"][..]),
        ("High", &["--milestone", "2", "--priority", "high"]),
        ("Second", &["--milestone", "2", "--priority", "urgent", "--blocked-by", "1"]),
        ("Far", &["--milestone", "1", "--blocked-by", "6"]),
        ("Done", &["--milestone", "1"]),
        ("Loose", &[]),
    ] {
        let words: Vec<&str> = ["new", title, "--state", "todo"].into_iter().chain(options.iter().copied().filter(|_| title != "Far")).collect();
        anna.ok(&words);
    }
    anna.ok(&["set", "4", "--milestone", "1", "--blocked-by", "6"]);
    anna.ok(&["set", "5", "--state", "done"]);
    // It is held and waits for an answer, and the next one is not planned yet and waits as well.
    claude.ok(&["next", "2"]);
    claude.ok(&["ask", "2", "Which rows?"]);
    anna.ok(&["set", "4", "--state", "backlog"]);
    let told = anna.ok(&["milestone", "--steps"]);
    let named = |text: &str| -> Vec<String> {
        text.split_whitespace()
            .filter(|word| word.starts_with("PAY-") || word.len() == 2 && word.starts_with('M'))
            .map(|word| word.trim_end_matches([')', ',', '!', '↑', '↓']).to_owned())
            .collect()
    };
    let mut screen = opened(&anna, (90, 40));
    screen.press(keys![View(Milestones)]);
    let shown = screen.shows("No milestone");
    let list: Vec<&str> = shown
        .lines()
        .skip(2)
        .take_while(|line| !line.contains("No milestone"))
        .filter(|line| !line.contains("waits for others:") && !line.contains("waits for a person:"))
        .collect();
    assert_eq!(named(&list.join("\n")), named(&told), "{told}\n{shown}");
    for part in
        ["1/2", "0/3", "0/0", "due 2020-01-31, ", "waits for others: PAY-6", "waits for a person: PAY-2", "Backlog, waits for PAY-6", "Closed milestones"]
    {
        assert!(shown.contains(part), "{part} is missing in:\n{shown}");
    }
    // UI-29: The number stands before the bar, so that all bars end at the edge, however long the numbers are.
    let bars: Vec<usize> = list.iter().filter_map(|line| line.chars().collect::<Vec<_>>().iter().rposition(|c| ['█', '░'].contains(c))).collect();
    assert_eq!(bars, [89; 3], "{shown}");
    // Issues are chosen and planned here as in the other lists.
    screen.press(keys![Down, Priority, "urgent", Enter]);
    screen.shows("→ priority urgent");
    screen.press(keys![TakeBack, Up, Open]);
    let page = screen.until("the milestone", |text| text.contains("Step 1") && text.contains("Step 2"));
    assert!(page.contains("0 of 3 done"), "{page}");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// The review of 2026-12-31: the key went to the row below when the chosen issue had left the list.
#[test]
fn ui_10_a_chosen_issue_that_leaves_the_list_gives_its_key_to_no_other() {
    let (world, claude, _anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    ben.ok(&["set", "3", "--criteria", "Seen"]);
    ben.ok(&["set", "3", "--met", "1"]);
    let mut board = Board::new(world);
    board.choose(2);
    board.press(keys![Mark]);
    ben.ok(&["set", "2", "--state", "done"]);
    board.reload();
    board.press(keys![Accept]);
    assert!(board.kept.is_empty() && board.app.dialog.is_none(), "{:?}", board.kept);
    let said = board.app.message.as_ref().map(|said| said.words.clone()).unwrap_or_default();
    assert!(said.contains("PAY-2") && said.contains("PAY-3"), "{said}");
}

/// The review of 2026-12-31: planning several issues dropped what one of them already had, because only some had it.
#[test]
fn ui_10_what_is_not_touched_keeps_what_was_decided_about_it() {
    let (world, claude, anna) = waiting("sqlite");
    anna.ok(&["label", "Crate", "Yard"]);
    claude.ok(&["new", "Paint", "--state", "todo"]);
    let mut board = Board::new(world);
    board.press(keys![View(Work)]);
    board.choose(2);
    board.press(keys![Labels, "crate", Confirm, Enter]);
    board.press(keys![Blockers]);
    board.press(keys!["paint", Confirm, Enter]);
    board.choose(2);
    board.press(keys![Mark]);
    board.choose(3);
    board.press(keys![Mark]);
    board.press(keys![Labels, "yard", Confirm, Enter]);
    board.press(keys![Blockers, "round", Confirm, Enter]);
    let of = |field: &str, number: u64| -> Vec<Value> {
        let own = board.kept.iter().filter(|one| one.decision.issue == Some(number));
        own.filter_map(|one| one.decision.row.get(field)?.as_array().cloned()).flatten().collect()
    };
    assert_eq!((of("add_labels", 2), of("add_labels", 3)), (vec![json!("Crate"), json!("Yard")], vec![json!("Yard")]));
    assert_eq!((of("blocked_by", 2), of("blocked_by", 3)), (vec![json!(5), json!(1)], vec![json!(1)]));
}

/// UI-39: A state needed a menu, and in a usual window nobody saw which columns there are (TRK-292, TRK-302).
#[test]
fn ui_39_cards_move_to_the_next_column_and_nothing_gets_there_that_work_has_to_bring() {
    const RIGHT: &str = "\u{1b}[1;2C";
    const LEFT: &str = "\u{1b}[1;2D";
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, state) in [("Invoice", "todo"), ("Idea", "backlog"), ("Receipt", "todo"), ("Total", "todo"), ("Tax", "todo"), ("Layout", "backlog")] {
        anna.ok(&["new", title, "--state", state]);
    }
    // The urgent part takes its parent along, and one in another column says where it belongs.
    anna.ok(&["set", "4", "6", "--parent", "1"]);
    anna.ok(&["set", "4", "--priority", "urgent"]);
    claude.ok(&["next", "5"]);
    claude.ok(&["finish", "5", "19 % everywhere"]);
    let state = |number: &str| serde_json::from_str::<Value>(&anna.ok(&["show", number, "--json", "state"])).unwrap()["state"].as_str().unwrap().to_owned();

    let mut screen = opened(&anna, (60, 20));
    screen.press(keys![View(Board)]);
    let text = screen.until("the columns beside", |text| text.contains("Backlog 2 ›"));
    let at = |name: &str| text.lines().position(|line| line.contains(name)).unwrap_or_else(|| panic!("{name} in {text}"));
    assert!(at("PAY-1  Invoice") < at("  PAY-4! Total") && at("PAY-4! Total") < at("PAY-3  Receipt"), "{text}");

    // Work is begun by whoever claims it.
    screen.sends(RIGHT);
    screen.shows(&format!("it gets to In Progress by work and not by hand. {} copies", sign(Act::Copy)));
    // Handed over goes to done as with the key for it, and the other way asks what is missing.
    screen.press(keys![Right, MoveRight]);
    screen.shows("→ Done");
    screen.sends(LEFT);
    screen.until("taken back", |text| !text.contains("→ Done"));
    screen.press(keys![MoveLeft]);
    screen.shows("What is missing in PAY-5?");
    screen.press(keys![Also(Close)]);

    // Two ideas together, also while a search hides the rest.
    screen.press(keys![Right, Mark, Down, Mark]);
    screen.shows("2 selected");
    screen.press(keys![MoveLeft]);
    screen.shows("this is the first column");
    screen.press(keys![Filter, "Idea", Enter]);
    screen.shows("Esc shows all");
    screen.sends(RIGHT);
    screen.shows("→ Todo");
    screen.press(keys![SendNow]);
    screen.shows("2 decisions stored");
    assert_eq!((state("2"), state("6"), state("5")), ("Todo".into(), "Todo".into(), "Review".into()));
}
