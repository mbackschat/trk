//! Milestones, planned on the screen.
use super::*;

fn stored(desk: &crate::cli::Desk) -> Vec<Value> {
    serde_json::from_str(&desk.ok(&["milestone", "--all", "--json"])).unwrap()
}

/// From the first milestone to its end, with what the command would say about each step.
#[test]
fn ui_40_milestones_are_planned_corrected_ordered_and_ended_where_they_are_shown() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let mut screen = opened(&anna, (120, 30));
    screen.press(keys![View(Milestones)]);
    screen.shows("no milestones yet. N plans the first one");
    // One line and two keys are enough.
    screen.press(keys![NewMilestone]);
    screen.until("the form", |text| {
        text.contains("A new milestone") && in_box(text).contains("Goal") && in_box(text).contains("Due") && !in_box(text).contains("Priority")
    });
    screen.press(keys!["Alpha", Enter]);
    screen.until("the first", |text| text.contains("M1 Alpha is stored") && text.contains("> M1  Alpha"));
    // What is missing is asked for where it belongs, and nothing that was typed is lost.
    screen.press(keys![NewMilestone, Forward, Forward, "soon", Enter]);
    screen.shows("It needs a title");
    screen.press(keys!["Beta", Enter]);
    screen.shows("It needs a date such as 2027-01-31, or nothing");
    screen.press(keys![WIPE, "2027-03-01", Enter]);
    screen.until("the second", |text| text.contains("M2 Beta is stored") && text.contains("> M2  Beta"));
    assert_eq!(stored(&anna)[1]["due"], "2027-03-01");
    // Its place is the order in which the work is listed.
    screen.press(keys![Raise]);
    let text = screen.until("the new order", |text| text.contains("M2 Beta has its new place") && text.find("  Beta") < text.find("  Alpha"));
    assert!(text.contains("> M2"), "{text}");
    screen.press(keys![Raise]);
    screen.shows("M2 is the first already");
    // A new issue on a milestone is meant for it.
    screen.press(keys![New, "First step", Enter]);
    screen.until("the issue", |text| text.contains("PAY-1") && text.contains("First step"));
    screen.press(keys![SendNow]);
    screen.until("stored", |text| !text.contains("not stored yet") && text.contains("PAY-1"));
    assert!(anna.ok(&["show", "1"]).contains("M2"));
    // With open issues it cannot end, and the way out is said.
    screen.press(keys![First]);
    // The last line offers what a milestone takes, and on an issue what that takes.
    screen.until("the milestone again", |text| text.contains("> M2") && text.contains(&label(Act::Only)) && !text.contains(&label(Act::Accept)));
    screen.press(keys![Down]);
    screen.until("the issue", |text| text.contains(&label(Act::Plan(Plan::Priority))) && !text.contains(&label(Act::Only)));
    screen.press(keys![Up, Sort]);
    screen.until("why not", |text| text.contains("M2 has 1 open issue, so it cannot be closed yet"));
    screen.press(keys![Enter]);
    // One key shows only its issues, in every tab, and another one all.
    screen.press(keys![Only]);
    screen.until("only this one", |text| text.contains("Search: --milestone M2   1 of 1") && !text.contains("Alpha"));
    screen.press(keys![Only]);
    screen.shows("only M2 is shown already. Esc shows all");
    screen.press(keys![Clear]);
    screen.until("all", |text| text.contains("Alpha") && text.contains("Search: press /"));
    anna.ok(&["set", "1", "--state", "done", "--despite", "a test"]);
    screen.until("it is done", |text| text.contains("1/1") || text.contains("1 of 1"));
    screen.press(keys![First, Sort]);
    screen.until("the ends", |text| text.contains("What becomes of this milestone?") && text.contains("closed: it stays") && text.contains("archived: closed"));
    screen.press(keys![Enter]);
    screen.until("closed", |text| text.contains("M2 Beta is closed") && text.contains("Closed milestones"));
    screen.press(keys![Last]);
    screen.until("the closed one", |text| text.contains("> M2"));
    screen.press(keys![Sort, Enter]);
    screen.until("open again", |text| text.contains("M2 Beta is open again") && !text.contains("Closed milestones"));
    screen.press(keys![Sort, "arch", Enter]);
    screen.until("archived", |text| text.contains("M2 Beta is archived. trk milestone M2 --restore brings it back") && !text.contains("> M2"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// Whoever corrects it replaces only what they have read.
#[test]
fn ui_40_a_goal_that_somebody_else_has_changed_is_not_overwritten_unseen() {
    let (world, claude) = World::new("sqlite");
    let (anna, ben) = (world.joins(&claude, "anna", ""), world.joins(&claude, "ben", ""));
    anna.ok(&["milestone", "Alpha", "--description", "Half of it"]);
    let mut screen = opened(&anna, (120, 30));
    screen.press(keys![View(Milestones)]);
    screen.shows("> M1  Alpha");
    screen.press(keys![Edit]);
    screen.until("what is there", |text| text.contains("Title, goal and date of M1") && text.contains("Half of it"));
    screen.press(keys![Forward, " and more"]);
    ben.ok(&["milestone", "M1"]);
    ben.ok(&["milestone", "M1", "--description", "All of it", "--title", "Alpha One"]);
    screen.until("the warning", |text| text.contains("Somebody has changed it since you wrote this"));
    // It stands above the form, so whoever goes on has seen it. The title, which nobody has touched here, stays as it is now.
    screen.press(keys![Enter]);
    screen.shows("M1 Alpha One is changed");
    assert_eq!((&stored(&anna)[0]["description"], &stored(&anna)[0]["title"]), (&json!("Half of it and more"), &json!("Alpha One")));
    // A text that is not finished is there again.
    screen.until("it is read again", |text| text.contains("Half of it and more"));
    screen.press(keys![Edit, Forward, "!"]);
    screen.shows("and more!");
    std::thread::sleep(std::time::Duration::from_millis(200));
    screen.press(keys![Close]);
    screen.until("the list", |text| !text.contains("Title, goal"));
    screen.press(keys![Edit, Forward]);
    screen.shows("and more!");
    screen.press(keys![RUB, Enter]);
    screen.shows("nothing has changed");
    screen.press(keys![Priority]);
    let [edits, closes, only] = [Act::Edit, Act::Sort, Act::Only].map(sign);
    screen.shows(&format!("that key is for issues. On a milestone {edits} edits it, {closes} closes it and {only} shows only its issues"));
    screen.press(keys![Enter, Quit]);
    assert!(screen.ends().success());
}

/// UI-55: that an agent had reached the goal was nowhere on the screen (TRK-324).
#[test]
fn ui_55_a_proposed_end_is_seen_at_once_and_closed_with_its_evidence_in_sight() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for name in ["Alpha", "Beta"] {
        claude.ok(&["milestone", name]);
    }
    claude.ok(&["new", "First", "--state", "done", "--milestone", "M1"]);
    claude.ok(&["new", "Second", "--state", "todo", "--milestone", "M2"]);
    claude.ok(&["milestone", "M1", "--propose", "All twelve passed"]);
    let mut screen = opened(&anna, (130, 30));
    screen.until("a row of its own", |text| {
        text.contains(&format!("[{} 1]", tab(View::You)))
            && text.contains("> close   M1  Alpha")
            && text.contains("anna (claude): All twelve passed")
            && text.contains("1 waits for you")
    });
    // Its page says the same, and so does the schedule.
    screen.press(keys![View(Milestones), First]);
    screen.until("the evidence", |text| text.contains("anna (claude) says that its goal is reached. Close it?") && text.contains("All twelve passed"));
    screen.press(keys![View(You)]);
    // So does what was done for it, here and in a search for it, which would be empty without the closed ones.
    screen.until("the row again", |text| text.contains("> close   M1") && text.contains("Closed") && text.contains("PAY-1  First"));
    screen.press(keys![Only]);
    screen.until("its issues", |text| text.contains("--all --milestone M1") && text.contains("nothing here fits the search. Look in"));
    screen.press(keys![View(Work)]);
    screen.shows("PAY-1  First");
    screen.press(keys![View(You), Clear]);
    screen.until("the row after the search", |text| text.contains("> close   M1"));
    screen.press(keys![Sort, Enter]);
    screen.until("the next one", |text| {
        text.contains("M1 Alpha is closed") && text.contains(&format!("[{} 0]", tab(View::You))) && text.contains("nothing waits for you")
    });
    assert!(anna.ok(&["milestone", "M1"]).contains(" by anna\n"));
    screen.press(keys![Quit]);
}
