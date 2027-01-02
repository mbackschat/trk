//! What is written on the screen: new issues, corrections, questions and the practice of the guide.
use super::*;

/// The window closes in the middle of a sentence.
#[test]
fn ui_11_a_new_issue_shows_similar_ones_and_its_text_survives_a_closed_window() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Export refunds for the tax office", "--state", "todo"]);
    let mut screen = opened(&anna, (110, 30));
    screen.press(keys![New]);
    let text = screen.shows("A new issue");
    assert!(["> Title", "  For", "  Priority", "  Why", "  Done when", "  Due"].iter().all(|field| text.contains(field)), "{text}");
    screen.press(keys!["Export the refunds"]);
    screen.until("a similar one", |text| text.contains("Perhaps it is there already:") && text.contains("PAY-1 Export refunds for the tax office"));
    screen.press(keys![" of a year", Forward, Forward, Forward]);
    screen.shows("> Why");
    screen.press(keys!["The office asks every spring"]);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    screen.signal(signal_hook::consts::SIGHUP);
    screen.ends();
    assert_eq!(serde_json::from_str::<Value>(&anna.ok(&["ls", "--all", "--json", "number"])).unwrap(), json!([{"number": 1}]));
    let mut screen = opened(&anna, (110, 30));
    screen.shows("an unfinished text is kept for a new issue");
    screen.press(keys![Hold]);
    screen.shows(&format!("held until {}", sign(Act::SendNow)));
    screen.press(keys![New]);
    screen.until("both texts", |text| text.contains("Export the refunds of a year") && text.contains("The office asks every spring"));
    screen.press(keys![Forward, Forward, Forward, Forward]);
    screen.shows("> Done when");
    screen.press(keys!["Every refund has a row", NewLine, "The year is in the name", Enter]);
    screen.until("collected", |text| text.contains("1 held"));
    screen.press(keys![Commands]);
    screen.shows("trk new 'Export the refunds of a year' --description 'The office asks every spring'");
    screen.press(keys![Back]);
    screen.until("the list", |text| !text.contains("Not stored yet"));
    screen.press(keys![SendNow]);
    screen.shows("1 decision stored, new: PAY-2");
    screen.press(keys![Commands]);
    screen.until("its command", |text| text.contains("Stored last") && text.contains("trk new 'Export the refunds of a year'"));
    screen.press(keys![Back]);
    screen.until("the list", |text| !text.contains("Stored last"));
    screen.press(keys![TakeBack]);
    screen.shows("a new issue cannot be taken back");
    let made: Value = serde_json::from_str(&anna.ok(&["show", "2", "--json", "title,description,criteria"])).unwrap();
    assert_eq!((&made["title"], &made["description"]), (&json!("Export the refunds of a year"), &json!("The office asks every spring")));
    assert_eq!(made["criteria"].as_array().unwrap().len(), 2, "{made}");
    // The next one begins empty.
    screen.press(keys![New]);
    let text = screen.shows("> Title");
    assert!(!text.contains("refunds of a year\n") || !text.contains("Perhaps"), "{text}");
    screen.press(keys![Also(Close), Quit]);
    assert!(screen.ends().success());
}

/// The review of 2026-12-31: a new issue that was refused at once took its text along.
#[test]
fn ui_11_a_text_is_forgotten_only_when_its_decision_is_kept() {
    use trk::tui::{Dialog, Message};
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let typed = |board: &Board| match &board.app.dialog {
        Some(Dialog::Write { input, .. }) => input.value().to_owned(),
        other => panic!("{other:?}"),
    };
    deciding::press(&mut board.app, keys![New, "export", Forward, "now", Forward, Forward, "every spring", Forward, "one", Enter]);
    board.app.update(Message::Collected(Err("same criterion".into())));
    let said = board.app.message.as_ref().map(|said| said.words.clone()).unwrap_or_default();
    assert!(said.contains("same criterion") && said.contains("same key"), "{said}");
    deciding::press(&mut board.app, keys![New]);
    assert_eq!(typed(&board), "export");
    assert!(board.app.form().iter().any(|(_, value)| value == "now: Todo"), "{:?}", board.app.form());
    deciding::press(&mut board.app, keys![Forward, Forward, Forward]);
    assert_eq!(typed(&board), "every spring");
    deciding::press(&mut board.app, keys![Forward]);
    assert_eq!(typed(&board), "one");
    // Kept as a decision, it is not offered again.
    deciding::press(&mut board.app, keys![Enter]);
    board.app.update(Message::Collected(Ok(Vec::new())));
    deciding::press(&mut board.app, keys![New]);
    assert_eq!(typed(&board), "");
}

/// Back and forth between title, reason and points, which Enter alone cannot do.
#[test]
fn ui_11_tab_goes_through_the_steps_of_a_new_issue() {
    use trk::tui::Dialog;
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let typed = |board: &Board| match &board.app.dialog {
        Some(Dialog::Write { input, wrong, .. }) => (input.value().to_owned(), wrong.is_some()),
        other => panic!("{other:?}"),
    };
    // Nothing is missing before somebody stores it, and then it is asked for where it belongs.
    deciding::press(&mut board.app, keys![New, Forward, Enter]);
    assert_eq!(typed(&board), (String::new(), true), "a title is needed");
    assert_eq!(board.app.part(), Some(trk::tui::Part::Title));
    // One letter answers for when it is and how urgent.
    deciding::press(&mut board.app, keys!["export", Forward, "n", Forward, "h", Forward, "spring", Forward, "one"]);
    assert_eq!(typed(&board).0, "one");
    deciding::press(&mut board.app, keys![Backward]);
    assert_eq!(typed(&board).0, "spring");
    // Round, and nothing is stored by it.
    deciding::press(&mut board.app, keys![Backward, Backward, Backward]);
    assert_eq!(typed(&board).0, "export");
    deciding::press(&mut board.app, keys![Backward, "soon", Enter]);
    assert_eq!(typed(&board), ("soon".into(), true), "no date");
    // Everything is still there after Esc, and Enter stores it from any field.
    deciding::press(&mut board.app, keys![Close]);
    assert!(board.app.dialog.is_none());
    deciding::press(&mut board.app, keys![New, Backward]);
    for _ in 0..4 {
        board.app.update(trk::tui::Message::Key(crossterm::event::KeyCode::Backspace.into()));
    }
    let kept = deciding::press(&mut board.app, keys!["2031-02-01", Forward, Forward, Enter]);
    let decided = kept.iter().find_map(|effect| if let trk::tui::Effect::Decide { decided, .. } = effect { decided.first() } else { None }).unwrap();
    assert_eq!(
        Value::Object(decided.row.clone()),
        json!({"title": "export", "description": "spring", "criteria": ["one"], "state": "todo", "priority": "high", "due": "2031-02-01"})
    );
}

/// The commands and the keys are taken from the page, so it cannot promise something else.
#[test]
fn ui_20_the_practice_in_the_guide_can_be_followed() {
    let page = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/guides/screen.md")).unwrap();
    let part = page.split_once("\n## Practice\n").unwrap().1.split_once("\n## ").unwrap().0;
    let setup = part.split_once("```sh\n").unwrap().1.split_once("trk tui\n```").unwrap().0;
    let (world, desk) = World::new("sqlite");
    let mut anna = desk.person();
    // Outside the checkout of the test, which has a tracker already.
    let home = world.root.0.join("practice");
    std::fs::create_dir(&home).unwrap();
    let programs = std::path::Path::new(env!("CARGO_BIN_EXE_trk")).parent().unwrap();
    let path = format!("{}:{}", programs.display(), std::env::var("PATH").unwrap());
    let out = std::process::Command::new("sh")
        .args(["-e", "-c", setup])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", &path)
        .env("TRK_MEMBER", "anna")
        // As somebody has it who works in another tracker.
        .env("TRK_TRACKER", "other")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    anna.folder = home.join("trk-practice");
    let data = home.join(".local/share").display().to_string();
    let mut screen = terminal::Terminal::start(&anna, (124, 30), &[("SSH_CONNECTION", "test"), ("XDG_DATA_HOME", &data), ("HOME", home.to_str().unwrap())]);
    screen.until("the question", |text| text.contains("Up or down?"));
    let quoted = |cell: &str| cell.split('`').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>();
    let steps: Vec<Vec<&str>> = part
        .lines()
        .filter(|line| line.starts_with("| ") && !line.starts_with("| To |") && !line.starts_with("| ---"))
        .map(|line| line.trim_matches('|').split(" | ").collect())
        .collect();
    assert!(steps.len() > 15);
    for step in steps {
        for key in quoted(step[1]) {
            // A person presses what the page says, so these are really the keys.
            let keys = match key.as_str() {
                "Enter" => "\r",
                "Tab" => "\t",
                "Esc" => "\u{1b}",
                "Space" => " ",
                "Ctrl-U" => "\u{15}",
                other => other,
            };
            screen.sends(keys);
            // An escape directly before another key would be read as Alt.
            std::thread::sleep(std::time::Duration::from_millis(if keys == "\u{1b}" { 150 } else { 20 }));
        }
        let wanted = step.get(2).map(|cell| quoted(cell)).unwrap_or_default();
        screen.until(&format!("{step:?}"), |text| wanted.iter().all(|part| text.contains(part.as_str())));
    }
    assert!(screen.ends().success());

    // TR-17: the command in the reply leaves nothing of it.
    let reply = String::from_utf8(out.stdout).unwrap();
    let remove = reply.lines().last().unwrap().strip_prefix("remove it: ").unwrap();
    assert!(std::process::Command::new("sh").args(["-e", "-c", remove]).status().unwrap().success(), "{remove}");
    let left = |folder: &std::path::Path| std::fs::read_dir(folder).unwrap().count();
    assert_eq!((anna.folder.exists(), left(&home.join(".local/share/trk/copies"))), (false, 0), "{reply}");
}

/// The review of 2026-12-31: a text that was closed and left at once was still on its way to the file when the program ended.
#[test]
fn ui_11_leaving_waits_until_a_closed_text_is_kept() {
    use trk::tui::{Effect, Message};
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let effects = board.press(keys![New, "idea", Close, Quit]);
    assert!(effects.iter().any(|effect| matches!(effect, Effect::Keep { text, .. } if text == "idea")) && !effects.contains(&Effect::Quit), "{effects:?}");
    assert!(board.app.update(Message::TextKept).contains(&Effect::Quit));
}

/// UI-36: A new issue went to Backlog without a word, and a newcomer took it for lost (TRK-287).
#[test]
fn ui_36_a_new_issue_is_written_in_one_form_and_chosen_afterwards() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["label", "Api", "Web"]);
    anna.ok(&["milestone", "Release"]);
    for title in ["Export", "Refund", "Receipt"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    for (number, size) in [(4, (60, 15)), (5, (80, 24)), (6, (130, 40))] {
        let mut screen = opened(&anna, size);
        screen.press(keys![View(Work)]);
        screen.shows("PAY-3");
        // An idea takes its title and one key.
        screen.press(keys![New, "Round cents"]);
        let text = screen.until("the form", |text| text.contains("> Title       Round cents"));
        assert!(["For", "later: Backlog", "Priority", "Labels", "Milestone", "Due"].iter().all(|word| text.contains(word)), "{text}");
        screen.press(keys![Forward, "n", Forward, "u", Forward, Forward, Forward, "web", Confirm, Forward, "M1", Enter]);
        screen.until("on its way", |text| {
            text.contains("→ Todo, new: Round cents, priority urgent, M1, Web") || size.0 < 80 && text.contains("→ Todo, new: Round cents")
        });
        screen.press(keys![SendNow]);
        let text = screen.until("chosen", |text| chosen(text, &format!("PAY-{number}! Round cents")));
        assert!(text.contains(&format!("new: PAY-{number}")), "{text}");
        // Where a tab does not have it, or a search hides it, that is said.
        if size.0 == 80 {
            screen.press(keys![View(You), New, "Later", Enter]);
            screen.shows("new: Later");
            screen.press(keys![SendNow]);
            screen.shows(&format!("PAY-6 is stored and chosen in {}", sign(Act::View(View::Backlog))));
            screen.press(keys![View(Backlog)]);
            screen.until("in Backlog", |text| chosen(text, "PAY-6  Later"));
            anna.ok(&["set", "6", "--state", "canceled"]);
            break;
        }
        screen.press(keys![Quit]);
        assert!(screen.ends().success());
    }
    let made: Value = serde_json::from_str(&anna.ok(&["show", "4", "--json", "state,priority,labels,milestone"])).unwrap();
    assert_eq!((&made["labels"], &made["priority"]), (&json!(["Web"]), &json!(1)), "{made}");
}

/// UI-37: One word needed the editor, which nobody expects behind a key of a screen (TRK-291).
#[test]
fn ui_37_title_and_description_are_corrected_in_place_and_nobody_is_overwritten() {
    let (world, claude) = World::new("sqlite");
    let (anna, ben) = (world.joins(&claude, "anna", ""), world.joins(&claude, "ben", ""));
    let text = "The first line.\n\nThe second one is long enough that it takes two rows in a narrow window of sixty columns.";
    anna.ok(&["new", "Exprt", "--state", "todo", "--description", text]);
    let told = |fields: &str| serde_json::from_str::<Value>(&anna.ok(&["show", "1", "--json", fields])).unwrap();

    let mut screen = opened(&anna, (60, 15));
    screen.press(keys![View(Work), Edit]);
    screen.until("both texts", |text| text.contains("> Title       Exprt") && text.contains("  Description The first line."));
    // Through the rows of a long text with the arrow keys, and only from its edge to the other field.
    screen.press(keys![RUB, RUB, RUB, "port", Forward]);
    screen.shows("> Description");
    screen.press(keys![Up, Up, Up]);
    screen.press(keys!["No "]);
    screen.until("in the first row", |text| text.lines().any(|line| line.contains("> Description No ")));
    screen.press(keys![RUB, RUB, RUB, Up]);
    screen.shows("> Title       Export");
    screen.press(keys![Forward, " Really.", Enter]);
    screen.shows("title: Export");
    screen.press(keys![SendNow]);
    screen.shows("1 decision stored");
    assert_eq!(told("title,description"), json!({"title": "Export", "description": format!("{text} Really.")}));

    // Somebody else was faster. Theirs stays, and the own text is there again with a word about it.
    screen.press(keys!["He of refunds", Enter]);
    screen.shows("title: Export of refunds");
    ben.ok(&["set", "1", "--title", "Export of everything"]);
    screen.press(keys![SendNow]);
    screen.shows("refused");
    assert_eq!(told("title"), json!({"title": "Export of everything"}));
    screen.press(keys![Edit]);
    screen.until("both", |text| text.contains("> Title       Export of refunds") && text.contains("Somebody has changed it"));
    screen.press(keys![Enter]);
    screen.until("bound to the present words", |text| text.contains("title: Export of refunds") && !text.contains("refused"));
    screen.press(keys![SendNow]);
    screen.shows("1 decision stored");
    assert_eq!(told("title"), json!({"title": "Export of refunds"}));
    screen.until("the chosen one", |text| chosen(text, "PAY-1  Export of refunds"));

    // The arrows end at the edge of the form. What was only begun is compared as well, also days later.
    screen.press(keys![Edit, " now", Down, Down, Down, Down]);
    screen.shows("> Description");
    std::thread::sleep(std::time::Duration::from_millis(50));
    screen.press(keys![Close]);
    screen.until("closed", |text| !text.contains("> Description"));
    ben.ok(&["set", "1", "--title", "Export again"]);
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
    let mut screen = opened(&anna, (80, 24));
    screen.press(keys![View(Work)]);
    screen.shows("PAY-1  Export again");
    screen.press(keys![Edit]);
    screen.until("the old draft", |text| text.contains("Export of refunds now") && text.contains("Somebody has changed it"));
}

/// UI-38: What people know from the command was missing on the page (TRK-301).
#[test]
fn ui_38_the_page_of_an_issue_shows_everything_and_a_person_can_ask_there() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Refunds work"]);
    for title in ["Money back", "Form", "Button", "Receipt", "Bank", "Contract"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    let edits = json!({"request": "r", "edits": [
        {"id": 4, "state": "done"},
        {"id": 1, "milestone": "M1", "blocked_by": [5]},
        {"id": 5, "blocked_by": [6]},
    ]});
    std::fs::write(anna.folder.join("edits.json"), edits.to_string()).unwrap();
    anna.ok(&["set-many", "edits.json"]);
    anna.ok(&["set", "2", "4", "--parent", "1"]);
    anna.ok(&["set", "3", "--parent", "2"]);
    anna.ok(&["set", "1", "--link", "https://example.com/form"]);
    anna.ok(&["ask", "1", "Which currency?"]);
    anna.ok(&["answer", "1", "--question", "Q1", "EUR"]);
    anna.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "EUR and CHF"]);

    let mut screen = opened(&anna, (130, 40));
    screen.press(keys![Filter, "Money", Enter]);
    screen.shows("Esc shows all");
    screen.press(keys![View(Work), Open]);
    let text = screen.until("the page", |text| text.contains("Money back") && text.contains("EUR and CHF"));
    let wanted = ["M1 Refunds work", "created", "by anna", "answered before that", "- https://example.com/form", "Parts · 1 of 2 done", "0 of 1 done · Todo"];
    for words in wanted {
        assert!(text.contains(words), "{words} in {text}");
    }
    let indent = |name: &str| text.lines().filter_map(|line| line.rfind(name)).max().unwrap_or_else(|| panic!("{name} in {text}"));
    assert!(indent("PAY-3  Button") > indent("PAY-2  Form") && indent("PAY-6  Contract") > indent("PAY-5  Bank"), "{text}");

    // Without words nothing is asked, and afterwards it is there without a key.
    screen.press(keys![Ask, Enter]);
    screen.shows("It needs some words");
    screen.press(keys!["By when?", Enter]);
    screen.until("asked", |text| text.contains("Question 2 from anna") && text.contains("By when?"));
    // It is for whoever works on it next, and no decision for the one who asks.
    assert!(!anna.ok(&["mine"]).contains("waits for a person") && claude.ok(&["next", "6"]).contains("Contract"));
    assert!(claude.ok(&["status"]).contains("1 question"), "the others can answer it");
    screen.press(keys![Ask]);
    let text = screen.shows("What do you ask about PAY-1?");
    assert!(!text.lines().last().unwrap().contains("By when?") && text.matches("By when?").count() == 1, "the text is not offered again: {text}");
}
