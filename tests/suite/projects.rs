//! Goals that need several milestones, `docs/specs/projects.md`.
use crate::cli::{Desk, World};
use serde_json::{Value, json};

fn data(desk: &Desk, arguments: &[&str]) -> Value {
    serde_json::from_str(&desk.ok(arguments)).unwrap()
}

fn numbers(desk: &Desk, arguments: &[&str]) -> Vec<u64> {
    let list = data(desk, &[&["ls"], arguments, &["--sort", "number", "--json", "number"]].concat());
    list.as_array().unwrap().iter().map(|issue| issue["number"].as_u64().unwrap()).collect()
}

/// Two milestones and an issue without one in Checkout, one milestone in Search, and an issue in nothing.
fn start(kind: &'static str) -> (World, Desk, Desk) {
    let (world, claude) = World::new(kind);
    let anna = world.joins(&claude, "anna", "");
    for title in ["Cart", "Payment", "Index"] {
        anna.ok(&["milestone", title]);
    }
    anna.ok(&["project", "Checkout", "--description", "A guest can pay", "--lead", "anna", "--milestones", "M1,M2"]);
    anna.ok(&["project", "Search", "--description", "Everything is found", "--milestones", "M3"]);
    for (title, more) in
        [("Sum", ["--milestone", "M1"]), ("Card", ["--milestone", "M2"]), ("Words", ["--milestone", "M3"]), ("Terms", ["--project", "checkout"])]
    {
        anna.ok(&[&["new", title, "--state", "todo"][..], &more].concat());
    }
    anna.ok(&["new", "Loose", "--state", "todo"]);
    (world, claude, anna)
}

#[test]
fn pj_02_projects_are_created_changed_ordered_closed_and_removed() {
    let (world, claude, anna) = start("sqlite");
    // A wrong name creates nothing.
    anna.fails(1, &["project", "Chekout", "--due", "2027-03-01"], &["unknown project \"Chekout\"", "Checkout, Search", "--description"]);
    anna.fails(1, &["project", "search", "--rename", "CHECKOUT"], &["called that already"]);
    assert_eq!(numbers(&anna, &["--project", "Checkout"]), [1, 2, 4]);
    // A milestone takes its issues along, and an issue in one cannot leave alone in passing.
    anna.ok(&["milestone", "M2", "--project", "Search"]);
    assert_eq!((numbers(&anna, &["--project", "Checkout"]), numbers(&anna, &["--project", "Search"])), (vec![1, 4], vec![2, 3]));
    anna.fails(1, &["set", "1", "--project", "Search"], &["through M1", "trk milestone M1 --project \"Search\"", "--milestone none"]);
    anna.ok(&["set", "1", "--milestone", "none", "--project", "Search"]);
    assert_eq!(numbers(&anna, &["--project", "Search"]), [1, 2, 3]);
    // Without a milestone it stays in the project, with one it follows that.
    anna.ok(&["set", "2", "--milestone", "none"]);
    assert_eq!(data(&anna, &["show", "2", "--json", "project,milestone"]), json!({"project": "Search", "milestone": null}));
    anna.ok(&["set", "2", "--milestone", "M1"]);
    assert_eq!(data(&anna, &["show", "2", "--json", "project"]), json!({"project": "Checkout"}));
    anna.ok(&["undo", "2"]);
    assert_eq!(data(&anna, &["show", "2", "--json", "project,milestone"]), json!({"project": "Search", "milestone": null}));
    // A sub-issue begins where its parent is.
    claude.ok(&["new", "Part", "--parent", "4"]);
    assert_eq!(data(&anna, &["show", "6", "--json", "project"]), json!({"project": "Checkout"}));
    // Names, order, date and person.
    anna.ok(&["project", "Checkout", "--rename", "Till", "--due", "2099-01-31", "--lead", "none"]);
    anna.ok(&["project", "Search", "--before", "checkout"]);
    let list = anna.ok(&["project"]);
    assert!(list.starts_with("Search 0/3\nTill 0/2 (due 2099-01-31, in "), "{list}");
    // Nobody replaces a goal that they have not read.
    let ben = world.joins(&claude, "ben", "codex");
    ben.fails(1, &["project", "Search", "--description", "Fast"], &["Everything is found"]);
    ben.ok(&["project", "Search"]);
    ben.ok(&["project", "Search", "--description", "Everything is found fast"]);
    // Open issues keep it open, a closed one takes nothing, and reopening an issue opens it again.
    anna.fails(1, &["project", "Till", "--close"], &["PAY-4", "PAY-6"]);
    anna.ok(&["set", "4", "6", "--state", "canceled", "--comment", "Not needed"]);
    anna.ok(&["project", "Till", "--close"]);
    assert_eq!(anna.ok(&["project"]).lines().count(), 1);
    anna.fails(1, &["set", "5", "--project", "Till"], &["is closed", "--reopen"]);
    anna.fails(1, &["milestone", "M3", "--project", "Till"], &["is closed"]);
    anna.ok(&["set", "4", "--state", "todo"]);
    assert_eq!(anna.ok(&["project"]).lines().count(), 2);
    // Nothing disappears with a project.
    anna.fails(1, &["project", "Search", "--remove"], &["2 milestones and 2 single issues", "--issues clear"]);
    anna.ok(&["project", "Search", "--remove", "--issues", "Till"]);
    assert_eq!(numbers(&anna, &["--project", "Till"]), [1, 2, 3, 4]);
    anna.fails(1, &["project", "Search"], &["unknown project"]);
    anna.ok(&["project", "Till", "--remove", "--issues", "clear"]);
    assert_eq!(numbers(&anna, &["--project", "none"]), [1, 2, 3, 4, 5]);
    assert!(anna.ok(&["project"]).contains("no open projects"));
}

#[test]
fn pj_03_one_call_says_how_a_project_stands_and_what_holds_it_up() {
    let (_world, claude, anna) = start("sqlite");
    anna.ok(&["set", "2", "--blocked-by", "3,1"]);
    claude.ok(&["next", "1"]);
    claude.ok(&["finish", "1", "Adds up"]);
    anna.ok(&["set", "4", "--state", "done"]);
    anna.ok(&["new", "Dropped", "--milestone", "M1"]);
    anna.ok(&["set", "6", "--state", "canceled", "--comment", "No"]);
    let text = anna.ok(&["project", "Checkout"]);
    // Its own order is no obstacle, and what was dropped does not count.
    assert_eq!(text, "Checkout 1/3, anna\nA guest can pay\nM1 0/1  Cart\nM2 0/1  Payment\nwaits for a person: PAY-1\nPAY-2 waits for PAY-3\n");
    let all = data(&anna, &["project", "Checkout", "--json"]);
    assert_eq!((&all["done"], &all["issues"], &all["milestones"]), (&json!(1), &json!(3), &json!(["M1", "M2"])));
    assert_eq!((&all["waits_for_a_person"], &all["waits_for_others"]), (&json!(["PAY-1"]), &json!({"PAY-2": ["PAY-3"]})));
    // The issue says it in the line where its milestone is.
    assert!(anna.ok(&["show", "2"]).contains("milestone M2 Payment; project Checkout"));
    assert!(anna.ok(&["milestone"]).contains("M3 0/1  Index · Search"));
}

#[test]
fn pj_04_work_is_chosen_claimed_and_planned_by_project() {
    let (world, claude, anna) = start("server");
    // Only from the project, also after its milestones have changed where the claim is stored and not in this copy.
    let ben = world.joins(&claude, "ben", "codex");
    ben.ok(&["ls", "--project", "Search"]);
    anna.ok(&["milestone", "M3", "--project", "Checkout"]);
    assert!(ben.ok(&["next", "--project", "Search"]).contains("nothing is ready"));
    anna.ok(&["milestone", "M3", "--project", "Search"]);
    assert!(ben.ok(&["next", "--project", "search"]).contains("PAY-3"));
    claude.fails(2, &["next", "--project", "Search", "--milestone", "M1"], &["cannot be used with"]);
    claude.fails(1, &["next", "--project", "Serch"], &["unknown project", "Checkout, Search"]);
    // Its worker would have to stop.
    anna.fails(1, &["project", "Search", "--remove", "--issues", "clear"], &["the run of PAY-3 has selected its work by Search"]);
    // Leaving out, a view, and several edits in one request.
    assert_eq!(numbers(&anna, &["--not", "project=Checkout"]), [3, 5]);
    let config = anna.folder.join(".trk/config.toml");
    let text = std::fs::read_to_string(&config).unwrap() + "\n[views]\ntill = [\"--project\", \"Checkout\"]\n";
    std::fs::write(&config, text).unwrap();
    assert_eq!(numbers(&anna, &["--view", "till"]), [1, 2, 4]);
    let request = json!({"request": "sort", "issues": [{"ref": "a", "title": "New", "project": "Checkout"}], "edits": [
        {"id": 5, "project": "Search", "was": {"project": "none"}}, {"id": 4, "project": "none", "was": {"project": "Checkout"}},
    ]});
    std::fs::write(anna.folder.join("edits.json"), request.to_string()).unwrap();
    anna.ok(&["set-many", "edits.json"]);
    assert_eq!((numbers(&anna, &["--project", "Search", "--all"]), numbers(&anna, &["--project", "Checkout", "--all"])), (vec![3, 5], vec![1, 2, 6]));
    let wrong = json!({"request": "wrong", "edits": [{"id": 5, "project": "Serch"}, {"id": 4, "project": "Search", "was": {"project": "Checkout"}}]});
    std::fs::write(anna.folder.join("edits.json"), wrong.to_string()).unwrap();
    anna.fails(1, &["set-many", "edits.json"], &["PAY-5: unknown project \"Serch\"", "PAY-4: project is none now, not Checkout"]);
}

/// Nobody pays for projects who has none, and a program from before refuses a tracker with them.
#[test]
fn pj_01_a_tracker_without_projects_is_as_before() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Cart"]);
    anna.ok(&["new", "Sum", "--milestone", "M1", "--state", "todo"]);
    let replies =
        || [&["show", "1"][..], &["ls"], &["status"], &["milestone"], &["show", "1", "--json", "number,title,milestone"]].map(|arguments| anna.ok(arguments));
    let before = replies();
    let record = || {
        let file = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
        file.query_row("SELECT record FROM records WHERE path = 'tracker'", [], |row| row.get::<_, String>(0)).unwrap()
    };
    assert!(!record().contains("project"), "{}", record());
    assert!(!before[..4].concat().contains("roject"), "{before:#?}");
    anna.ok(&["project", "Checkout", "--description", "A guest can pay"]);
    // In the policy, whose members every program has to know: `deny_unknown_fields` refuses the tracker otherwise (FM-02).
    let stored: Value = serde_json::from_str(&record()).unwrap();
    assert_eq!(stored["policy"]["projects"][0]["key"], "checkout");
    assert_eq!(replies(), before, "what belongs to no project looks as before");
}

/// The review of 2026-12-31: the key of one project was the name of another, and a claim took work from the wrong one.
#[test]
fn pj_02_pj_04_a_name_never_leads_to_another_project() {
    let (_world, claude) = World::new("sqlite");
    claude.ok(&["project", "Search", "--description", "Find"]);
    claude.ok(&["project", "Search", "--rename", "Web-Shop"]);
    claude.ok(&["project", "Web Shop", "--description", "Sell"]);
    claude.ok(&["new", "Old", "--state", "todo", "--project", "Web-Shop"]);
    claude.ok(&["new", "New", "--state", "todo", "--project", "Web Shop"]);
    assert!(claude.ok(&["next", "--project", "web shop"]).starts_with("PAY-2 "));
    // The run is bound to it, also after both have other names.
    claude.ok(&["project", "Web-Shop", "--rename", "Portal"]);
    claude.ok(&["project", "Web Shop", "--rename", "Till"]);
    assert_eq!(numbers(&claude, &["--project", "Web-Shop"]), [1]);
    claude.ok(&["finish", "2", "Sold"]);
    assert!(claude.ok(&["next", "--project", "Portal"]).starts_with("PAY-1 "));
    assert!(claude.ok(&["project", "search"]).starts_with("Portal "));
}

#[test]
fn pj_02_a_removal_whose_reply_was_lost_is_known_and_a_later_project_of_that_name_is_another() {
    let (_world, claude) = World::new("sqlite");
    claude.ok(&["project", "Alpha", "--description", "One"]);
    crate::retry::unread(&claude, &["project", "Alpha", "--remove"]);
    assert!(claude.ok(&["project", "Alpha", "--remove"]).starts_with("project Alpha removed"));
    // The same if nobody has asked again before.
    claude.ok(&["project", "Alpha", "--description", "Two"]);
    crate::retry::unread(&claude, &["project", "Alpha", "--remove"]);
    claude.ok(&["project", "Alpha", "--description", "Three"]);
    claude.ok(&["new", "Work", "--state", "todo", "--project", "Alpha"]);
    claude.fails(1, &["project", "Alpha", "--remove"], &["1 single issue", "--issues clear"]);
}

/// Work in a closed project would be missing wherever somebody looks for what is to be done.
#[test]
fn pj_02_a_closed_project_has_no_open_issue_whatever_brings_it_there() {
    let (_world, claude) = World::new("sqlite");
    let claude = claude.person();
    let begin = || {
        claude.ok(&["project", "Till", "--description", "A guest can pay"]);
        claude.ok(&["project", "Search", "--description", "Found"]);
        claude.ok(&["milestone", "Cart", "--project", "Till"]);
        claude.ok(&["milestone", "Index", "--project", "Search"]);
        claude.ok(&["new", "Ready", "--state", "done", "--milestone", "M1"]);
        claude.ok(&["new", "Loose", "--state", "todo"]);
    };
    begin();
    let ways: [&[&[&str]]; 5] = [
        &[&["set", "2", "--milestone", "M1"]],
        &[&["new", "Idea", "--milestone", "M1"]],
        &[&["new", "Bug", "--parent", "1", "--state", "todo"]],
        &[&["new", "Elsewhere", "--state", "todo", "--milestone", "M2"], &["milestone", "M2", "--remove", "--issues", "M1"]],
        &[&["set", "1", "--state", "todo"]],
    ];
    let open = || data(&claude, &["project", "Till", "--json"])["closed"].is_null();
    for way in ways {
        for number in numbers(&claude, &["--project", "Till", "--all"]) {
            claude.ok(&["set", &number.to_string(), "--state", "done"]);
        }
        claude.ok(&["project", "Till", "--close"]);
        assert!(!open(), "{way:?}");
        for arguments in way {
            claude.ok(arguments);
        }
        assert!(open(), "{way:?} left it closed");
    }
    // Taken out, closed, and the last change undone: it is in it again.
    for number in numbers(&claude, &["--project", "Till", "--all"]) {
        claude.ok(&["set", &number.to_string(), "--state", "done"]);
    }
    claude.ok(&["new", "Direct", "--state", "todo", "--project", "Till"]);
    let direct = numbers(&claude, &["--project", "Till", "--all"]).pop().unwrap().to_string();
    claude.ok(&["set", &direct, "--project", "none"]);
    claude.ok(&["project", "Till", "--close"]);
    claude.ok(&["undo", &direct]);
    assert!(open());
}

#[test]
fn pj_02_a_sub_issue_begins_in_the_project_of_its_parent_also_without_its_milestone() {
    let (_world, claude) = World::new("sqlite");
    claude.ok(&["project", "Dock", "--description", "Ships land"]);
    claude.ok(&["milestone", "Pier", "--project", "Dock"]);
    claude.ok(&["new", "Built", "--state", "done", "--milestone", "M1"]);
    claude.ok(&["new", "Free", "--parent", "1", "--milestone", "none", "--state", "todo"]);
    assert!(claude.command(&["milestone", "M1", "--close"]).env("TRK_AGENT", "").status().unwrap().success());
    claude.ok(&["new", "Bug", "--parent", "1", "--state", "todo"]);
    claude.ok(&["new", "Not here", "--parent", "1", "--project", "none", "--state", "todo"]);
    assert_eq!(numbers(&claude, &["--project", "Dock"]), [2, 3]);
    // A batch of its issues is there too, or an agent that keeps to this goal would never get it.
    claude.ok(&["batch", "Both", "2", "3", "--state", "todo"]);
    assert!(claude.ok(&["next", "--project", "Dock"]).starts_with("PAY-5 "));
}

#[test]
fn pj_02_pj_05_a_goal_that_was_shown_in_a_refusal_counts_as_read() {
    let (world, claude) = World::new("sqlite");
    claude.ok(&["project", "Dock", "--description", "Ships land"]);
    let ben = world.joins(&claude, "ben", "codex");
    ben.fails(1, &["project", "Dock", "--description", "Ships land safely"], &["Ships land"]);
    ben.ok(&["project", "Dock", "--description", "Ships land safely"]);
}

/// The same for everybody who asks, and short also after years.
#[test]
fn pj_03_what_holds_a_project_up_does_not_depend_on_who_asks() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let ben = world.joins(&claude, "ben", "codex");
    anna.ok(&["settings", "--add-member", "ben"]);
    anna.ok(&["state", "Tasting", "--category", "started", "--next", "person"]);
    anna.ok(&["project", "Kitchen", "--description", "Dinner", "--lead", "ben"]);
    anna.ok(&["new", "Outside", "--state", "todo"]);
    anna.ok(&["new", "Soup", "--state", "todo", "--project", "Kitchen", "--assignee", "ben", "--blocked-by", "1"]);
    anna.ok(&["new", "Sauce", "--state", "Tasting", "--project", "Kitchen"]);
    let text = anna.ok(&["project", "Kitchen"]);
    assert_eq!(text, ben.ok(&["project", "Kitchen"]));
    assert!(text.contains("waits for a person: PAY-3\nPAY-2 waits for PAY-1\n"), "{text}");
    for n in 1..=12 {
        anna.ok(&["milestone", &format!("Week {n}"), "--project", "Kitchen"]);
        if n > 1 {
            anna.ok(&["milestone", &format!("M{n}"), "--close"]);
        }
    }
    let text = anna.ok(&["project", "Kitchen"]);
    assert!(text.contains("M1 0/0  Week 1\n11 closed milestones: trk milestone --state closed\n") && !text.contains("Week 5"), "{text}");
    // Who is in charge cannot leave unnoticed.
    anna.fails(1, &["settings", "--remove-member", "ben"], &["PAY-2 still names ben"]);
    anna.ok(&["set", "2", "--assignee", "none"]);
    anna.fails(1, &["settings", "--remove-member", "ben"], &["in charge of Kitchen", "--lead"]);
}

#[test]
fn pj_01_an_import_names_no_project_that_does_not_exist_and_an_export_names_them() {
    let (_world, claude) = World::new("sqlite");
    let file = claude.folder.join("in.json");
    std::fs::write(&file, json!({"milestones": [{"number": 1, "title": "Cart", "project": "nonsense"}], "issues": []}).to_string()).unwrap();
    claude.fails(1, &["import", "in.json"], &["M1", "nonsense"]);
    claude.ok(&["project", "Checkout", "--description", "A guest can pay"]);
    claude.ok(&["milestone", "Cart", "--project", "Checkout"]);
    claude.ok(&["new", "Sum", "--state", "todo", "--milestone", "M1"]);
    let exported = data(&claude, &["ls", "--export", "json"]);
    assert_eq!(exported["issues"][0]["project"], "Checkout", "{exported}");
}
