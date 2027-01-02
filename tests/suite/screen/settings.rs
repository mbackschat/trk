//! What holds for the whole project, changed on the screen.
use super::*;

/// UI-56: whoever wanted to rename a state had to leave the screen and find one of five commands (TRK-308).
#[test]
fn ui_56_settings_are_found_changed_and_seen_without_a_command() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    claude.ok(&["new", "First", "--state", "todo"]);
    let mut screen = opened(&anna, (130, 40));
    screen.press(keys![Settings]);
    screen.until("the lists and the rules", |text| {
        let inside = in_box(text);
        text.contains("Settings of PAY")
            && ["States: 9", "Labels: none", "Members: 1", "Finished work goes to: Review", "time zone: UTC"].iter().all(|part| inside.contains(part))
    });
    // A state: what changes is said before it is stored, and no is one step back to the words.
    screen.press(keys![Enter]);
    screen.until("the states", |text| text.contains("Todo  1 open issue") && text.contains("a new state"));
    screen.press(keys!["todo", Enter, Enter]);
    screen.until("the name", |text| text.contains("What is Todo called?"));
    screen.press(keys![WIPE, "Ready", Enter]);
    screen.shows("Store this for everybody: Todo is called Ready. 1 open");
    assert!(anna.ok(&["state"]).contains("Todo  unstarted"));
    screen.press(keys![Close]);
    screen.until("the words again", |text| text.contains("What is Todo called?") && text.contains("Ready"));
    screen.press(keys![Enter, Enter]);
    screen.until("stored, and the same list", |text| text.contains("stored: Todo is called Ready") && text.contains("The state Ready"));
    assert!(anna.ok(&["state"]).contains("Ready  unstarted"));
    // A name that is taken is refused by the rule of the command, where it was typed.
    screen.press(keys![Enter, WIPE, "Review", Enter, Enter]);
    screen.until("the reason", |text| text.contains("What is Ready called?") && text.contains("Review already means the state Review"));
    screen.press(keys![Close, Close]);
    screen.until("where it began", |text| text.contains("> Ready  1 open issue"));
    // A new one says what it is for in words and not in those of the commands.
    screen.press(keys!["a new state", Enter, "a check", Enter, "Testing", Enter]);
    screen.shows("Testing is a new state");
    screen.press(keys![Enter]);
    screen.until("the new one among the others", |text| text.contains("stored: Testing is a new state") && in_box(text).contains("Testing"));
    assert!(anna.ok(&["state"]).contains("Testing  started, waits for person"));
    // A rule has names for its values, and the one that holds is marked.
    screen.press(keys![Close, "sub-issue a parent", Enter]);
    screen.until("its values", |text| text.contains("> stays open  as it is now") && text.contains("  is closed"));
    screen.press(keys![Up, Enter]);
    screen.shows("is closed. Until now: stays open");
    screen.press(keys![Enter]);
    screen.until("all settings again", |text| text.contains("> After its last sub-issue a parent: is closed"));
    assert!(anna.ok(&["settings"]).contains("the last sub-issue closes its parent"));
    screen.press(keys![Close]);
    screen.until("the list", |text| !text.contains("Settings of PAY"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-56: labels, points and members, and that nothing of it is for an agent.
#[test]
fn ui_56_labels_points_and_members_are_changed_by_the_rules_of_the_commands() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let mut screen = opened(&anna, (60, 15));
    screen.press(keys![Settings, "labels", Enter, Enter, "api", Enter]);
    screen.shows("api is a new label");
    screen.press(keys![Enter]);
    screen.until("the label", |text| text.contains("stored: api is a new label") && text.contains("  a new label"));
    // Into a new label group, and only for what a person accepts.
    screen.press(keys!["api", Enter, "into", Enter, Enter, "Part", Enter]);
    screen.shows("Part is a new label group with");
    screen.press(keys![Enter]);
    screen.until("the label again", |text| text.contains("The label api") && !text.contains("into a label group"));
    screen.press(keys!["only a person", Enter, Enter]);
    screen.until("turned round", |text| text.contains("let anyone accept its issues"));
    let labels = anna.ok(&["label"]);
    assert!(labels.contains("Part (multi): api"), "{labels}");
    // A point for all, and one that is only for a label.
    screen.press(keys![Close, Close, "points that", Enter, Enter, "every", Enter, "The tests pass", Enter]);
    screen.shows("every issue has to meet: The tests");
    screen.press(keys![Enter]);
    screen.until("the first point", |text| text.contains("P1 The tests pass"));
    screen.press(keys!["another", Enter, "with api", Enter, "The page is changed", Enter, Enter]);
    screen.until("the second", |text| text.contains("P2 The page is changed  only with api"));
    screen.press(keys!["P2", Enter, "up", Enter, Enter]);
    screen.shows("stored: P2 stands before P1");
    assert!(anna.ok(&["points"]).starts_with("P2 The page is changed  (only api)\nP1 The tests pass\n"));
    // Nobody takes their own name away, and the reason is said.
    screen.press(keys![Close, Close, "members", Enter, "you", Enter, Enter, Enter]);
    screen.shows("your own name stays");
    screen.press(keys!["another", Enter, "ben", Enter, Enter]);
    screen.until("the member", |text| text.contains("stored: ben is a member"));
    assert!(anna.ok(&["settings"]).contains("ben"));
    screen.press(keys![Close, Close, Quit]);
    assert!(screen.ends().success());
}

/// UI-56: the review of 2027-01-02. A change that failed late took over the box in which somebody was typing something else.
#[test]
fn ui_56_a_late_refusal_disturbs_nobody_and_no_change_of_somebody_else_is_lost() {
    use trk::tui::{Dialog, Effect, Message, What};
    let (world, claude) = World::new("sqlite");
    let (anna, ben) = (world.joins(&claude, "anna", ""), world.joins(&claude, "ben", ""));
    anna.ok(&["label", "api"]);
    anna.ok(&["label", "api", "--description", "The old words"]);
    let mut board = Board::new(world);
    let says = |board: &Board| board.app.message.as_ref().map(|said| said.words.clone()).unwrap_or_default();
    let order = |effects: Vec<Effect>| effects.into_iter().find_map(|effect| if let Effect::Run(order) = effect { Some(order) } else { None }).unwrap();
    board.press(keys![Settings, "labels", Enter, "api", Enter, "another name", Enter, WIPE, "web", Enter]);
    let rename = order(board.press(keys![Enter]));
    // Whoever still looks at the list corrects it there.
    board.app.update(Message::Ran(rename.clone(), Err("no".into())));
    assert!(matches!(&board.app.dialog, Some(Dialog::Write { what: What::Setting(_), input, .. }) if input.value() == "web"), "{:?}", board.app.dialog);
    let rename = order(board.press(keys![Enter, Enter]));
    // Whoever is at something else is only told.
    board.press(keys![Close, Close, Close, New, "Receipt"]);
    let before = board.app.dialog.clone();
    board.app.update(Message::Ran(rename, Err("no".into())));
    assert_eq!(format!("{:?}", board.app.dialog), format!("{before:?}"));
    assert!(says(&board).contains("not stored: api is called web. no"), "{}", says(&board));
    // What somebody else has written in the meantime is shown before it is replaced.
    let mut screen = opened(&anna, (130, 40));
    screen.press(keys![Settings, "labels", Enter, "api", Enter, "what it", Enter]);
    screen.shows("The old words");
    screen.press(keys![WIPE, "Mine", Enter]);
    screen.shows("Store this for everybody: api stands for: Mine");
    ben.ok(&["label", "api", "--description", "Words of ben"]);
    screen.press(keys![Enter]);
    screen.until("the words of ben", |text| text.contains("somebody has changed it") && text.contains("Words of ben"));
    assert!(ben.ok(&["label", "api"]).contains("Words of ben"));
    // Until the new words have been read, it would be refused once more.
    std::thread::sleep(std::time::Duration::from_millis(600));
    screen.press(keys![Enter, Enter]);
    screen.shows("stored: api stands for: Mine");
    // A name that is there is no new one.
    screen.press(keys![Close, Close, "labels", Enter, "a new label", Enter, "API", Enter]);
    screen.shows("api is a label already");
    screen.press(keys![Close, Close, Close, Quit]);
}
