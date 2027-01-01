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
    screen.press("4");
    screen.shows("no milestones yet. N plans the first one");
    // One line and two keys are enough.
    screen.press("N");
    screen.until("the form", |text| {
        text.contains("A new milestone") && in_box(text).contains("Goal") && in_box(text).contains("Due") && !in_box(text).contains("Priority")
    });
    screen.press("Alpha\r");
    screen.until("the first", |text| text.contains("M1 Alpha is stored") && text.contains("> M1  Alpha"));
    // What is missing is asked for where it belongs, and nothing that was typed is lost.
    screen.press("N\t\tsoon\r");
    screen.shows("It needs a title");
    screen.press("Beta\r");
    screen.shows("It needs a date such as 2027-01-31, or nothing");
    screen.press("\u{15}2027-03-01\r");
    screen.until("the second", |text| text.contains("M2 Beta is stored") && text.contains("> M2  Beta"));
    assert_eq!(stored(&anna)[1]["due"], "2027-03-01");
    // Its place is the order in which the work is listed.
    screen.press("K");
    let text = screen.until("the new order", |text| text.contains("M2 Beta has its new place") && text.find("  Beta") < text.find("  Alpha"));
    assert!(text.contains("> M2"), "{text}");
    screen.press("K");
    screen.shows("M2 is the first already");
    // A new issue on a milestone is meant for it.
    screen.press("nFirst step\r");
    screen.until("the issue", |text| text.contains("PAY-1") && text.contains("First step"));
    screen.press("S");
    screen.until("stored", |text| !text.contains("not stored yet") && text.contains("PAY-1"));
    assert!(anna.ok(&["show", "1"]).contains("M2"));
    // With open issues it cannot end, and the way out is said.
    screen.press("\u{1b}[H");
    // The last line offers what a milestone takes, and on an issue what that takes.
    screen.until("the milestone again", |text| text.contains("> M2") && text.contains("v view only its milestone") && !text.contains("a accept"));
    screen.press("j");
    screen.until("the issue", |text| text.contains("p priority") && !text.contains("v view"));
    screen.press("ks");
    screen.until("why not", |text| text.contains("M2 has 1 open issue, so it cannot be closed yet"));
    screen.press("\r");
    // One key shows only its issues, in every tab, and another one all.
    screen.press("v");
    screen.until("only this one", |text| text.contains("Search: --milestone M2   1 of 1") && !text.contains("Alpha"));
    screen.press("v");
    screen.shows("only M2 is shown already. Esc shows all");
    screen.press("\u{1b}");
    screen.until("all", |text| text.contains("Alpha") && text.contains("Search: press /"));
    anna.ok(&["set", "1", "--state", "done", "--despite", "a test"]);
    screen.until("it is done", |text| text.contains("1/1") || text.contains("1 of 1"));
    screen.press("\u{1b}[Hs");
    screen.until("the ends", |text| text.contains("What becomes of this milestone?") && text.contains("closed: it stays") && text.contains("archived: closed"));
    screen.press("\r");
    screen.until("closed", |text| text.contains("M2 Beta is closed") && text.contains("Closed milestones"));
    screen.press("\u{1b}[F");
    screen.until("the closed one", |text| text.contains("> M2"));
    screen.press("s\r");
    screen.until("open again", |text| text.contains("M2 Beta is open again") && !text.contains("Closed milestones"));
    screen.press("sarch\r");
    screen.until("archived", |text| text.contains("M2 Beta is archived. trk milestone M2 --restore brings it back") && !text.contains("> M2"));
    screen.press("q");
    assert!(screen.ends().success());
}

/// Whoever corrects it replaces only what they have read.
#[test]
fn ui_40_a_goal_that_somebody_else_has_changed_is_not_overwritten_unseen() {
    let (world, claude) = World::new("sqlite");
    let (anna, ben) = (world.joins(&claude, "anna", ""), world.joins(&claude, "ben", ""));
    anna.ok(&["milestone", "Alpha", "--description", "Half of it"]);
    let mut screen = opened(&anna, (120, 30));
    screen.press("4");
    screen.shows("> M1  Alpha");
    screen.press("e");
    screen.until("what is there", |text| text.contains("Title, goal and date of M1") && text.contains("Half of it"));
    screen.press("\t and more");
    ben.ok(&["milestone", "M1"]);
    ben.ok(&["milestone", "M1", "--description", "All of it", "--title", "Alpha One"]);
    screen.until("the warning", |text| text.contains("Somebody has changed it since you wrote this"));
    // It stands above the form, so whoever goes on has seen it. The title, which nobody has touched here, stays as it is now.
    screen.press("\r");
    screen.shows("M1 Alpha One is changed");
    assert_eq!((&stored(&anna)[0]["description"], &stored(&anna)[0]["title"]), (&json!("Half of it and more"), &json!("Alpha One")));
    // A text that is not finished is there again.
    screen.until("it is read again", |text| text.contains("Half of it and more"));
    screen.press("e\t!");
    screen.shows("and more!");
    std::thread::sleep(std::time::Duration::from_millis(200));
    screen.press("\u{1b}");
    screen.until("the list", |text| !text.contains("Title, goal"));
    screen.press("e\t");
    screen.shows("and more!");
    screen.press("\u{7f}\r");
    screen.shows("nothing has changed");
    screen.press("p");
    screen.shows("that key is for issues. On a milestone e edits it, s closes it and v shows only its issues");
    screen.press("\rq");
    assert!(screen.ends().success());
}
