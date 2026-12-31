//! Periods of a team, `docs/specs/sprints.md`. The rules get their clock from the test, so a sprint ends whenever that is needed.

use crate::cli::World;
use crate::rules::Board;
use serde_json::{Value, json};
use trk::rules::{self, Decision, Edit, Sprint, SprintEdit, SprintReport, Time, Which};

fn at(moment: &str) -> Time {
    moment.parse().unwrap()
}

fn plan(board: &mut Board, edit: SprintEdit) -> Result<Vec<Sprint>, String> {
    let mut edit = SprintEdit { today: board.now.to_string()[..10].to_owned(), ..edit };
    edit.midnights = rules::sprint_days(&board.tracker(), &edit, board.now).into_iter().map(|day| (day.clone(), at(&format!("{day}T00:00:00Z")))).collect();
    store(board, &edit)
}

/// In a zone that is so many hours ahead of UTC, or behind it.
fn plan_in(board: &mut Board, hours: i64, edit: SprintEdit) -> Result<Vec<Sprint>, String> {
    let shifted = |time: Time, hours: i64| Time(time.0.checked_add_signed(hours * 3600).unwrap());
    let mut edit = SprintEdit { today: shifted(board.now, hours).to_string()[..10].to_owned(), ..edit };
    let days = rules::sprint_days(&board.tracker(), &edit, board.now);
    edit.midnights = days.into_iter().map(|day| (day.clone(), shifted(at(&format!("{day}T00:00:00Z")), -hours))).collect();
    store(board, &edit)
}

fn store(board: &mut Board, edit: &SprintEdit) -> Result<Vec<Sprint>, String> {
    let context = board.who("anna");
    board.apply(|view| rules::edit_sprints(view, &context, edit)).map(|tracker| tracker.sprints().to_vec())
}

fn start(day: &str, weeks: u32) -> SprintEdit {
    SprintEdit { start: Some(day.into()), weeks: Some(weeks), plan: Some(4), ..SprintEdit::default() }
}

fn put(board: &mut Board, number: u64, sprint: &str) -> Result<(), String> {
    let sprint = Some(Some(sprint.to_owned()).filter(|name| name != "none"));
    board.edit(number, Edit { sprint, ..Edit::default() }).map(|_| ())
}

/// By name, as in `S2`.
fn of(board: &Board, number: u64) -> Option<String> {
    board.tracker().sprint_of(&board.get(number), board.now).map(Sprint::name)
}

fn report(board: &Board, name: &str) -> SprintReport {
    let tracker = board.tracker();
    rules::sprint_report(&tracker, &board.all(), tracker.find_sprint(name, board.now).unwrap(), board.now, |_| true)
}

fn dates(list: &[Sprint]) -> Vec<String> {
    list.iter().map(|sprint| format!("{} {} {}", sprint.name(), &sprint.first[5..], &sprint.last[5..])).collect()
}

#[test]
fn sp_01_without_a_calendar_nothing_is_stored_or_said() {
    let mut board = Board::new();
    let number = board.with("Work", Edit::default());
    assert!(!json!(board.records).to_string().contains("sprint"));
    assert_eq!(of(&board, number), None);
    assert!(put(&mut board, number, "current").unwrap_err().contains("trk sprint --start"));
}

#[test]
fn sp_02_the_calendar_changes_only_what_has_not_ended() {
    let mut board = Board::new();
    board.now = at("2027-01-01T09:00:00Z");
    assert!(plan(&mut board, SprintEdit { plan: Some(3), ..SprintEdit::default() }).unwrap_err().contains("say when the first sprint begins"));
    let list = plan(&mut board, start("2027-01-04", 2)).unwrap();
    assert_eq!(dates(&list), ["S1 01-04 01-17", "S2 01-18 01-31", "S3 02-01 02-14", "S4 02-15 02-28"]);
    assert_eq!((list[0].starts, list[0].ends), (at("2027-01-04T00:00:00Z"), at("2027-01-18T00:00:00Z")));
    let number = board.with("Work", Edit { sprint: Some(Some("S3".into())), ..Edit::default() });
    // During the first one: the others get another length, a pause, their numbers and what is in them.
    board.now = at("2027-01-08T09:00:00Z");
    let list = plan(&mut board, SprintEdit { weeks: Some(1), pause: Some(1), ..SprintEdit::default() }).unwrap();
    assert_eq!(dates(&list), ["S1 01-04 01-17", "S2 01-18 01-24", "S3 02-01 02-07", "S4 02-15 02-21"]);
    assert_eq!(of(&board, number), Some("S3".into()));
    // Two more days shorten the next one, and the others stay.
    let list = plan(&mut board, SprintEdit { last: Some("2027-01-19".into()), ..SprintEdit::default() }).unwrap();
    assert_eq!(dates(&list)[..3], ["S1 01-04 01-19", "S2 01-20 01-24", "S3 02-01 02-07"]);
    assert_eq!(list[0].ends, list[1].starts);
    for (which, last, why) in
        [(None, "2027-01-24", "nothing would be left of S2"), (Some("S3"), "2027-01-31", "cannot be before"), (None, "2027-01-07", "cannot be before today")]
    {
        let edit = SprintEdit { which: which.map(str::to_owned), last: Some(last.into()), ..SprintEdit::default() };
        assert!(plan(&mut board, edit).unwrap_err().contains(why), "{last}");
    }
    // The next one begins today, although the first one was longer.
    let early = SprintEdit { start: Some("2027-01-08".into()), pause: Some(0), weeks: Some(2), ..SprintEdit::default() };
    let list = plan(&mut board, early).unwrap();
    assert_eq!(dates(&list)[..3], ["S1 01-04 01-07", "S2 01-08 01-21", "S3 01-22 02-04"]);
    // What has ended stays.
    assert!(plan(&mut board, start("2027-01-06", 2)).unwrap_err().contains("S2 began on 2027-01-08"));
    let edit = SprintEdit { which: Some("S1".into()), goal: Some("Better".into()), ..SprintEdit::default() };
    assert!(plan(&mut board, edit).unwrap_err().contains("S1 has ended on 2027-01-07"));
    // The end of it all, but not while something would be lost.
    let stop = SprintEdit { plan: Some(0), ..SprintEdit::default() };
    assert!(plan(&mut board, stop.clone()).unwrap_err().contains("trk set PAY-1 --sprint none"));
    put(&mut board, number, "none").unwrap();
    assert_eq!(dates(&plan(&mut board, stop).unwrap()), ["S1 01-04 01-07", "S2 01-08 01-21"]);
    // A number is never given to another one.
    let list = plan(&mut board, SprintEdit { plan: Some(1), ..SprintEdit::default() }).unwrap();
    assert_eq!(dates(&list).last().unwrap(), "S6 01-22 02-04", "S5 was planned with the early beginning");
}

/// Whoever could not read the calendar any more could not repair it with trk either.
#[test]
fn sp_02_another_time_zone_never_makes_sprints_overlap() {
    for (hours, edits) in [
        (1, [SprintEdit { start: Some("2027-01-18".into()), ..SprintEdit::default() }, SprintEdit { plan: Some(5), ..SprintEdit::default() }]),
        (
            -5,
            [
                SprintEdit { last: Some("2027-01-17".into()), ..SprintEdit::default() },
                SprintEdit { which: Some("next".into()), last: Some("2027-02-02".into()), ..SprintEdit::default() },
            ],
        ),
        (13, [SprintEdit { weeks: Some(1), ..SprintEdit::default() }, SprintEdit { start: Some("2027-01-10".into()), ..SprintEdit::default() }]),
    ] {
        for edit in edits {
            let mut board = Board::new();
            board.now = at("2027-01-08T09:00:00Z");
            plan(&mut board, start("2027-01-04", 2)).unwrap();
            let list = plan_in(&mut board, hours, edit.clone()).unwrap_or_else(|why| panic!("{hours} {edit:?}: {why}"));
            assert!(list.windows(2).all(|two| two[0].ends <= two[1].starts), "{hours}: {list:?}");
            let running = list[0].ends;
            assert_eq!(running.0 % 86_400, (86_400 - hours * 3600).rem_euclid(86_400).cast_unsigned(), "the midnight of the new zone");
            assert!(list[1..].iter().all(|sprint| (sprint.starts.0.cast_signed() + hours * 3600) % 86_400 == 0), "{hours}: {list:?}");
            // It is still read, and changed again.
            plan_in(&mut board, hours, SprintEdit { plan: Some(2), ..SprintEdit::default() }).unwrap();
        }
    }
    // An hour in which the sprint has ended in one zone and not in the other. What has happened stays.
    let mut board = Board::new();
    board.now = at("2027-01-17T20:00:00Z");
    plan(&mut board, start("2027-01-04", 2)).unwrap();
    let list = plan_in(&mut board, 9, SprintEdit { plan: Some(3), ..SprintEdit::default() }).unwrap();
    assert_eq!((list[0].ends, list[1].starts), (at("2027-01-18T00:00:00Z"), at("2027-01-18T00:00:00Z")));
}

#[test]
fn sp_02_no_sprint_is_planned_that_has_ended() {
    let mut board = Board::new();
    board.now = at("2027-01-20T09:00:00Z");
    assert!(plan(&mut board, start("2026-01-20", 2)).unwrap_err().contains("would have ended"), "a mistyped year");
    // It began before trk knew about it.
    assert_eq!(dates(&plan(&mut board, start("2027-01-18", 1)).unwrap())[0], "S1 01-18 01-24");
    plan(&mut board, SprintEdit { plan: Some(0), ..SprintEdit::default() }).unwrap();
    board.now = at("2027-03-20T09:00:00Z");
    let why = plan(&mut board, SprintEdit { plan: Some(12), ..SprintEdit::default() }).unwrap_err();
    assert!(why.contains("trk sprint --start 2027-03-20"), "{why}");
    assert_eq!(dates(&plan(&mut board, start("2027-03-22", 1)).unwrap())[1], "S6 03-22 03-28");
}

#[test]
fn sp_02_a_number_names_a_sprint_and_a_goal_goes_with_the_one_that_is_planned() {
    let mut board = Board::new();
    board.now = at("2027-01-04T09:00:00Z");
    let goal = |edit: SprintEdit| SprintEdit { goal: Some("Refunds".into()), ..edit };
    let list = plan(&mut board, goal(start("2027-01-04", 1))).unwrap();
    assert_eq!(list[0].goal, "Refunds", "the first one of all");
    let list = plan(&mut board, SprintEdit { which: Some("2".into()), last: Some("2027-01-18".into()), ..SprintEdit::default() }).unwrap();
    assert_eq!(dates(&list)[1], "S2 01-11 01-18");
    plan(&mut board, SprintEdit { goal: Some(String::new()), ..SprintEdit::default() }).unwrap();
    board.now = at("2027-01-07T09:00:00Z");
    let list = plan(&mut board, goal(SprintEdit { start: Some("2027-01-07".into()), ..SprintEdit::default() })).unwrap();
    assert_eq!((list[0].goal.as_str(), list[1].goal.as_str(), list[1].first.as_str()), ("", "Refunds", "2027-01-07"));
    // In a pause it says what comes next.
    plan(&mut board, SprintEdit { start: Some("2027-01-20".into()), ..SprintEdit::default() }).unwrap();
    board.now = at("2027-01-15T09:00:00Z");
    let why = plan(&mut board, SprintEdit { last: Some("2027-01-20".into()), ..SprintEdit::default() }).unwrap_err();
    assert!(why.contains("no sprint is running. The next one, S3, begins on"), "{why}");
}

#[test]
fn sp_03_unfinished_work_goes_on_without_a_change_and_finished_work_stays() {
    let mut board = Board::new();
    board.now = at("2027-01-04T09:00:00Z");
    let calendar = SprintEdit { pause: Some(1), ..start("2027-01-04", 1) };
    plan(&mut board, calendar).unwrap();
    let [open, done, late, claimed] = ["open", "done", "late", "claimed"].map(|title| board.with(title, Edit::default()));
    for number in [open, done, late, claimed] {
        put(&mut board, number, "current").unwrap();
    }
    let run = board.take(claimed, "r1");
    board.state(done, "done").unwrap();
    let before = board.records.clone();
    // In the pause, S2 is still ahead.
    board.now = at("2027-01-13T09:00:00Z");
    assert_eq!([open, done, claimed].map(|n| of(&board, n).unwrap()), ["S2", "S1", "S2"]);
    board.state(late, "done").unwrap();
    assert_eq!(of(&board, late), Some("S1".into()));
    assert_eq!(report(&board, "S1").afterwards, [late]);
    assert!(board.finish_in(&run, claimed), "the claim is still there");
    assert_eq!(before["tracker"], board.records["tracker"]);
    // Nobody has looked for weeks.
    board.now = at("2027-02-03T09:00:00Z");
    assert_eq!([open, done, late].map(|n| of(&board, n).unwrap()), ["S3", "S1", "S1"]);
    board.state(done, "todo").unwrap();
    assert_eq!(of(&board, done), Some("S3".into()), "opened again");
    // After the last one it is nowhere else.
    board.now = at("2027-06-01T09:00:00Z");
    assert_eq!(of(&board, open), Some("S5".into()), "four after the one that began on the first day");
    assert!(put(&mut board, open, "S2").unwrap_err().contains("PAY-1 is still open"));
}

#[test]
fn sp_04_the_report_of_an_ended_sprint_does_not_change() {
    let mut board = Board::new();
    board.now = at("2027-01-03T09:00:00Z");
    plan(&mut board, start("2027-01-04", 1)).unwrap();
    let new = |board: &mut Board, title: &str| board.with(title, Edit { estimate: Some("3".into()), ..Edit::default() });
    let [kept, gone, unfinished] = ["kept", "gone", "unfinished"].map(|title| new(&mut board, title));
    put(&mut board, kept, "S1").unwrap();
    put(&mut board, gone, "S1").unwrap();
    // Teams plan on the first day.
    board.now = at("2027-01-04T10:00:00Z");
    put(&mut board, unfinished, "S1").unwrap();
    board.now = at("2027-01-06T10:00:00Z");
    let [late, outside] = ["late", "outside"].map(|title| new(&mut board, title));
    put(&mut board, late, "current").unwrap();
    put(&mut board, gone, "S2").unwrap();
    board.state(kept, "done").unwrap();
    board.state(late, "canceled").unwrap();
    board.state(outside, "done").unwrap();
    board.now = at("2027-01-11T00:00:00Z");
    let then = report(&board, "S1");
    assert_eq!((&then.planned[..], &then.later[..], &then.taken_out[..]), (&[kept, gone, unfinished][..], &[late][..], &[gone][..]));
    assert_eq!((&then.done[..], &then.canceled[..], &then.open[..], &then.outside[..]), (&[kept][..], &[late][..], &[unfinished][..], &[outside][..]));
    assert_eq!((then.finished.issues, then.finished.points, then.total.issues, then.total.points), (1, 3, 2, 6));
    // The next one knows where its work came from.
    let next = report(&board, "S2");
    assert_eq!((&next.planned[..], &next.carried_in[..]), (&[gone, unfinished][..], &[unfinished][..]));
    board.state(kept, "todo").unwrap();
    board.edit(unfinished, Edit { estimate: Some("8".into()), ..Edit::default() }).unwrap();
    put(&mut board, unfinished, "none").unwrap();
    board.state(late, "todo").unwrap();
    put(&mut board, late, "S3").unwrap();
    assert_eq!(report(&board, "S1"), then);
    // Somebody says afterwards where finished work belongs. It is named, but was not planned.
    put(&mut board, outside, "S1").unwrap();
    let now = report(&board, "S1");
    assert_eq!(now.afterwards, [outside]);
    assert_eq!(SprintReport { afterwards: Vec::new(), ..now }, then);
}

/// Finished work counts where it was finished, and somebody can still say otherwise.
#[test]
fn sp_03_finished_work_is_counted_when_it_was_finished_unless_somebody_says_where() {
    let mut board = Board::new();
    board.now = at("2027-01-04T09:00:00Z");
    plan(&mut board, start("2027-01-04", 1)).unwrap();
    let [early, forgotten, both] = ["early", "forgotten", "both"].map(|title| board.with(title, Edit::default()));
    put(&mut board, early, "next").unwrap();
    put(&mut board, forgotten, "current").unwrap();
    put(&mut board, both, "current").unwrap();
    board.now = at("2027-01-06T09:00:00Z");
    board.state(early, "done").unwrap();
    assert_eq!((of(&board, early), report(&board, "S1").done), (Some("S1".into()), vec![early]));
    assert!(put(&mut board, early, "S3").unwrap_err().contains("has not begun"));
    // The later ones go, and what was finished stays in a report.
    plan(&mut board, SprintEdit { plan: Some(0), ..SprintEdit::default() }).unwrap();
    assert_eq!((of(&board, early), report(&board, "S1").done), (Some("S1".into()), vec![early]));
    plan(&mut board, SprintEdit { plan: Some(3), ..SprintEdit::default() }).unwrap();
    // It was done in time, but nobody has said so before the next one. Both commands can fall into the same second.
    board.now = at("2027-01-13T09:00:00Z");
    let then = report(&board, "S1");
    board.state(forgotten, "done").unwrap();
    assert_eq!(of(&board, forgotten).unwrap(), "S6");
    board.now = at("2027-01-13T09:00:00Z");
    put(&mut board, forgotten, "previous").unwrap();
    let edit = Edit { state: Some("done".into()), sprint: Some(Some("previous".into())), ..Edit::default() };
    board.edit(both, edit).unwrap();
    assert_eq!([forgotten, both].map(|n| of(&board, n).unwrap()), ["S1", "S1"]);
    let now = report(&board, "S1");
    assert_eq!(now.afterwards, [forgotten, both]);
    assert_eq!(SprintReport { afterwards: Vec::new(), ..now }, then);
}

/// The team that did the work keeps it in its report, whatever the issue is called later.
#[test]
fn sp_04_a_report_reads_the_labels_of_that_time() {
    let mut board = Board::new();
    board.now = at("2027-01-04T09:00:00Z");
    plan(&mut board, start("2027-01-04", 1)).unwrap();
    let context = board.who("anna");
    board.apply(|view| rules::define_labels(view, &context, None, None, &["api".into()])).unwrap();
    let key = board.tracker().label("api").unwrap();
    let edit = Edit { add_labels: vec!["api".into()], sprint: Some(Some("current".into())), ..Edit::default() };
    let number = board.with("Work", edit);
    board.state(number, "done").unwrap();
    board.now = at("2027-01-12T09:00:00Z");
    board.edit(number, Edit { remove_labels: vec!["api".into()], ..Edit::default() }).unwrap();
    let tracker = board.tracker();
    let of_team = |name: &str| {
        let sprint = tracker.find_sprint(name, board.now).unwrap();
        rules::sprint_report(&tracker, &board.all(), sprint, board.now, |issue| issue.labels.contains(&key))
    };
    assert_eq!((of_team("S1").done, of_team("S2").capacity.unwrap().amount.issues), (vec![number], 1));
}

#[test]
fn sp_03_an_undo_brings_back_a_sprint_that_has_ended() {
    let mut board = Board::new();
    board.now = at("2027-01-04T09:00:00Z");
    plan(&mut board, start("2027-01-04", 1)).unwrap();
    let number = board.with("Work", Edit { sprint: Some(Some("current".into())), ..Edit::default() });
    for (wanted, day) in [("next", "12"), ("none", "13")] {
        board.now = at(&format!("2027-01-{day}T09:00:00Z"));
        put(&mut board, number, wanted).unwrap();
        board.now = at(&format!("2027-01-{day}T09:00:09Z"));
        let context = board.who("anna");
        // Repeating it would take back the change before.
        let Decision::Change(changes, _) = rules::undo(&board, &context, &[number], &[], None).unwrap() else { panic!("{wanted}") };
        board.records.extend(changes.into_iter().map(|change| (change.path, change.record.unwrap())));
        assert_eq!((of(&board, number).unwrap(), board.get(number).sprint), ("S2".into(), Some(1)), "carried over as before");
    }
}

/// A batch is claimed as a whole, so it is also planned as one.
#[test]
fn sp_06_a_batch_and_its_parts_are_in_the_same_sprint() {
    let mut board = Board::new();
    board.now = at("2027-01-04T09:00:00Z");
    plan(&mut board, start("2027-01-04", 1)).unwrap();
    let whole = board.with("Whole", Edit { batch: Some(true), ..Edit::default() });
    let [one, two] = ["one", "two"].map(|title| board.with(title, Edit { parent: Some(Some(whole)), ..Edit::default() }));
    let high = board.with("High", Edit { priority: Some(2), ..Edit::default() });
    for (number, sprint) in [(whole, "current"), (one, "next"), (two, "current")] {
        put(&mut board, number, sprint).unwrap();
        let all = [whole, one, two].map(|n| of(&board, n).unwrap());
        assert!(all.iter().all(|name| *name == all[0]), "{number}: {all:?}");
    }
    assert_eq!(board.ready()[..2], [whole, high]);
    assert_eq!(report(&board, "current").planned, [one, two]);
    put(&mut board, one, "none").unwrap();
    assert_eq!([whole, one, two].map(|n| of(&board, n)), [None, None, None]);
}

#[test]
fn sp_05_capacity_comes_from_ended_sprints_and_their_length() {
    let mut board = Board::new();
    board.now = at("2027-01-04T09:00:00Z");
    plan(&mut board, start("2027-01-04", 1)).unwrap();
    assert_eq!(report(&board, "current").capacity, None);
    for (day, count) in [("2027-01-05", 4), ("2027-01-12", 2)] {
        board.now = at(&format!("{day}T09:00:00Z"));
        for n in 0..count {
            let estimate = (n > 0).then(|| "2".into());
            let number = board.with("Work", Edit { estimate, sprint: Some(Some("current".into())), ..Edit::default() });
            board.state(number, "done").unwrap();
        }
    }
    board.now = at("2027-01-18T09:00:00Z");
    // 6 issues in 14 days are 3 in these 7, and 6 in one that is twice as long.
    let capacity = report(&board, "current").capacity.unwrap();
    assert_eq!((capacity.amount.issues, capacity.amount.points, capacity.amount.without, capacity.of), (3, 4, 1, vec!["S1".into(), "S2".into()]));
    plan(&mut board, SprintEdit { weeks: Some(2), ..SprintEdit::default() }).unwrap();
    let longer = report(&board, "S4").capacity.unwrap();
    assert_eq!((longer.amount.issues, longer.amount.points, longer.amount.without), (6, 8, 2));
}

#[test]
fn sp_06_a_claim_takes_the_current_sprint_after_urgent_work() {
    let mut board = Board::new();
    board.now = at("2027-01-04T09:00:00Z");
    plan(&mut board, start("2027-01-04", 1)).unwrap();
    let priority = |n| Edit { priority: Some(n), ..Edit::default() };
    let [high, low, next, urgent] = [2, 4, 3, 1].map(|n| board.with("Work", priority(n)));
    put(&mut board, low, "current").unwrap();
    put(&mut board, next, "next").unwrap();
    assert_eq!(board.ready(), [urgent, low, high, next]);
    board.now = at("2027-01-11T00:00:00Z");
    assert_eq!(board.ready(), [urgent, next, low, high]);
    assert_eq!(board.claim_as("ben", Which::Next).unwrap(), urgent);
    // A part begins where its whole is.
    let part = board.with("Part", Edit { parent: Some(Some(low)), ..Edit::default() });
    assert_eq!(of(&board, part), Some("S2".into()));
}

#[test]
fn bu_79_one_call_shows_how_it_stands_and_midnight_is_that_of_the_tracker() {
    let (_world, desk) = World::new("sqlite");
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["settings", "--time-zone", "Europe/Berlin"]);
    desk.fails(1, &["sprint"], &["there are no sprints", "--start"]);
    // The clocks change on 2037-03-29.
    let reply = desk.ok(&["sprint", "--start", "2037-03-23", "--weeks", "1", "--plan", "3"]);
    assert!(
        reply.starts_with("S1 2037-03-23 to 2037-03-29, begins in ") && reply.ends_with("(3 in all, up to S3 on 2037-04-12: trk sprint --all)\n"),
        "{reply}"
    );
    let first: Value = serde_json::from_str(&desk.ok(&["sprint", "S1", "--json"])).unwrap();
    assert_eq!((&first["starts"], &first["ends"]), (&json!("2037-03-22T23:00:00Z"), &json!("2037-03-29T22:00:00Z")));
    let calendar = desk.ok(&["sprint", "--ics"]);
    assert!(calendar.contains("DTSTART;VALUE=DATE:20370323\r\nDTEND;VALUE=DATE:20370330\r\nSUMMARY:PAY S1\r\n"), "{calendar}");
    // The same calendar, but it began a few days ago.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let day = |seconds: u64| Time(seconds).to_string()[..10].to_owned();
    desk.ok(&["sprint", "--start", &day(now - 3 * 86_400), "--weeks", "2", "--plan", "2"]);
    desk.ok(&["sprint", "--goal", "Refunds; and more"]);
    for n in 1..=12 {
        desk.ok(&["new", &format!("Work number {n} of this sprint"), "--state", "todo", "--sprint", "current"]);
    }
    desk.ok(&["new", "Later", "--state", "todo", "--priority", "high"]);
    let reply = desk.ok(&["sprint"]);
    assert!(reply.len() <= 1_200 && reply.contains("days left  Refunds; and more\nfinished 0 of 12; planned 0, 12 added later\n"), "{} {reply}", reply.len());
    assert!(reply.contains("capacity: unknown until a sprint has ended\n") && reply.contains("(2 more: trk ls --sprint S1)"), "{reply}");
    assert!(desk.ok(&["next"]).starts_with("PAY-1 In Progress"));
    assert!(desk.ok(&["show", "1"]).contains("sprint S1"));
    let numbers = |options: &[&str]| serde_json::from_str::<Vec<Value>>(&desk.ok(&[&["ls", "--json", "number"], options].concat())).unwrap().len();
    assert_eq!((numbers(&["--sprint", "S1"]), numbers(&["--no", "sprint"]), numbers(&["--not", "sprint=current"])), (12, 1, 1));
    std::fs::write(desk.folder.join("e.json"), r#"{"request":"move","edits":[{"id":2,"sprint":"next"},{"id":3,"sprint":"none"}]}"#).unwrap();
    desk.ok(&["set-many", "e.json"]);
    assert_eq!((numbers(&["--sprint", "S1"]), numbers(&["--sprint", "next"])), (10, 1));
    assert!(desk.ok(&["undo", "2"]).contains("sprint") && numbers(&["--sprint", "S1"]) == 11);
    desk.fails(1, &["set", "2", "--sprint", "S9"], &["no sprint", "S1 to S3"]);
    // Another time zone, with the midnights of the system.
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["settings", "--time-zone", "Asia/Tokyo"]);
    desk.ok(&["sprint", "current", "--last", &day(now + 5 * 86_400)]);
    assert_eq!(numbers(&["--sprint", "S1"]), 11, "the tracker can still be read");
    // Also for programs, and only if it is still where somebody has seen it.
    let changed: Value = serde_json::from_str(&desk.ok(&["sprint", "S1", "--goal", "Refunds", "--json"])).unwrap();
    assert_eq!((&changed["name"], &changed["goal"]), (&json!("S1"), &json!("Refunds")));
    desk.fails(1, &["set", "2", "--sprint", "none", "--was", "sprint=S2"], &["S1"]);
    desk.ok(&["set", "2", "--sprint", "next", "--was", "sprint=current"]);
    assert!(desk.ok(&["ls", "2", "--export", "json"]).contains("\"sprint\": \"S2\"") && desk.ok(&["ls", "2", "--export", "csv"]).contains(",S2,"));
}
