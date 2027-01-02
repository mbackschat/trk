//! Decisions from the key until they are stored, also beside agents and other screens.
use super::*;

#[test]
fn ui_05_the_work_of_an_agent_in_the_same_checkout_is_visible_without_git() {
    let (world, claude) = World::new("git");
    claude.ok(&["new", "Export", "--state", "todo", "--criterion", "It works"]);
    claude.ok(&["new", "Import", "--state", "todo", "--blocked-by", "1"]);
    claude.ok(&["new", "Format", "--state", "todo"]);
    let trace = world.root.0.join("trace");
    let person = claude.at(claude.folder.clone(), claude.home.clone()).person();
    // Without a configured name, opening a tracker asks Git for it.
    let mut screen = terminal::Terminal::start(&person, (120, 30), &[("GIT_TRACE2_EVENT", trace.to_str().unwrap()), ("TRK_MEMBER", "")]);
    // The dots stand for the first fetch. After it the tracker is opened once more, and then nothing is asked of Git.
    screen.press(keys![View(Work)]);
    screen.until("the end of the first fetch", |text| text.contains("PAY-3  Format") && !text.lines().next().unwrap().contains('…'));
    let mut before = 0;
    while std::fs::read(&trace).unwrap().len() > before {
        before = std::fs::read(&trace).unwrap().len();
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    screen.press(keys![Down]);
    screen.until("the chosen one", |text| chosen(text, "PAY-2  Import"));
    claude.ok(&["next", "1"]);
    let text = screen.until("the claim", |text| text.contains("In Progress · 1"));
    assert!(chosen(&text, "PAY-2  Import"), "the choice follows its issue: {text}");
    screen.press(keys![View(Agents)]);
    let text = screen.until("the claim", |text| text.contains(&format!("[{} 1]", tab(View::Agents))) && text.contains("PAY-1  Export"));
    assert!(!text.contains("last sign"), "nothing was said yet: {text}");
    claude.ok(&["note", "1", "--plan", "Read the format", "--plan", "Write a row", "--tick", "1"]);
    let text = screen.shows("Write a row");
    assert!(text.contains("2/2 Write a row") && text.contains("last sign") && text.contains("Agents 1"), "{text}");
    // What is chosen on a page stays chosen when something comes before it.
    screen.press(keys![Open, NextLink]);
    claude.ok(&["finish", "1", "One row each", "--met", "1"]);
    screen.shows("One row each");
    claude.ok(&["set", "1", "--blocked-by", "3"]);
    screen.until("the blocker", |text| text.contains("PAY-3") && text.contains("PAY-2"));
    screen.press(keys![Open]);
    screen.until("the page of the chosen issue", |text| text.contains("PAY-2  Import") && !text.contains("One row each"));
    // Finished work is shown with its commits, which are read once for each handover, by one process for all and one for what is only on other branches. The tracker itself asks nothing of Git.
    let more = String::from_utf8(std::fs::read(&trace).unwrap()[before..].to_vec()).unwrap();
    let started: Vec<&str> = more.lines().filter(|line| line.contains(r#""event":"start""#)).collect();
    assert!(started.len() <= 2 && started.iter().all(|line| line.contains(r#""log","--format"#)), "looking has started Git: {started:#?}");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

#[test]
fn ui_05_it_fetches_once_a_minute_and_not_while_nobody_is_there() {
    use std::time::{Duration, Instant};
    use trk::tui::{App, Due, Message, Pace};
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    let mut pace = Pace::new(start);
    assert_eq!([pace.due(after(59)), pace.due(after(60))], [Due::No, Due::Fetch]);
    pace.fetched(after(60));
    pace.used(after(70));
    assert_eq!([pace.due(after(119)), pace.due(after(120))], [Due::No, Due::Fetch]);
    pace.fetched(after(369));
    // Five minutes after the last key it stops, and a key starts it again at once.
    assert_eq!([pace.due(after(429)), pace.due(after(4_000))], [Due::Unused, Due::Unused]);
    pace.used(after(4_000));
    assert_eq!(pace.due(after(4_000)), Due::Fetch);

    let mut app = App::default();
    app.update(Message::Fetched(Ok(String::new())));
    assert!(app.update(Message::Unused).is_empty() && app.unused, "no question to anybody");
    deciding::press(&mut app, keys![Down]);
    assert!(!app.unused);
}

/// The whole way in a terminal. The storage tells how many publications it took.
#[test]
fn ui_02_a_question_reviews_and_an_arrival_are_decided_in_the_list_and_stored_in_one_push() {
    let (world, claude, anna) = waiting("git");
    let pushes = || crate::kit::git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<usize>().unwrap();
    let before = pushes();
    let mut screen = terminal::Terminal::start(&anna, (140, 40), &[]);
    screen.until("the list", |text| text.contains("> answer  PAY-1  Up or down?") && !text.lines().next().unwrap().contains('…'));
    screen.press(keys![Hold]);
    screen.shows(&format!("held until {}", sign(Act::SendNow)));
    screen.press(keys![Answer, "Down, as the law says", Enter]);
    // The next one has the evidence beside it: points with who confirmed them, the handover and the commit.
    let text = screen.until("the review", |text| text.contains("→ Q1: Down") && text.contains("> review  PAY-2") && text.contains("feat: export refunds"));
    assert!(text.contains("One row each") && text.contains("✔ 1 Every refund has a row  anna (claude)") && text.contains("1 held"), "{text}");
    screen.press(keys![Accept]);
    screen.until("the third", |text| text.contains("→ Done") && text.contains("> review  PAY-3"));
    // An open point is confirmed or needs a reason.
    screen.press(keys![Accept]);
    screen.shows("○ 2 Measured");
    screen.press(keys![Open]);
    screen.shows("Why is PAY-3 accepted with open points?");
    screen.press(keys!["Next week", Enter]);
    screen.until("the arrival", |text| text.contains("→ Done, despite: Next week") && text.contains("> sort    PAY-4"));
    screen.press(keys![Sort]);
    screen.shows("Where does PAY-4 go?");
    screen.press(keys!["todo", Enter]);
    screen.until("all four", |text| text.contains("→ Todo") && text.contains("4 held"));
    assert_eq!(pushes(), before, "nothing has left yet");
    screen.press(keys![SendNow]);
    let text = screen.until("the end", |text| text.contains("4 decisions stored") && text.contains("nothing waits for you"));
    assert!(!text.contains("held") && !text.contains("not stored yet"), "{text}");
    assert_eq!(pushes(), before + 1);
    screen.press(keys![Commands]);
    let text = screen.shows("trk answer PAY-1 --question Q1 'Down, as the law says'");
    for command in ["trk set PAY-2 --state done", "trk set PAY-3 --state done --despite 'Next week'", "trk set PAY-4 --state todo"] {
        assert!(text.contains(command), "{command} is missing in:\n{text}");
    }
    screen.press(keys![Back]);
    let states = claude.ok(&["ls", "--all", "--sort", "number", "--fresh", "--json", "state"]);
    let states: Value = serde_json::from_str(&states).unwrap();
    assert_eq!(states, json!([{"state": "Todo"}, {"state": "Done"}, {"state": "Done"}, {"state": "Todo"}]));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// What somebody else has decided meanwhile is not overwritten, and the rest can still go.
#[test]
fn ui_03_a_decision_about_a_changed_issue_is_refused_with_both_values_and_the_others_can_go() {
    let (world, _claude, anna) = waiting("sqlite");
    let ben = world.joins(&anna, "ben", "");
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[]);
    screen.until("the list", |text| text.contains("> answer  PAY-1") && !text.lines().next().unwrap().contains('…'));
    screen.press(keys![Hold]);
    screen.shows(&format!("held until {}", sign(Act::SendNow)));
    screen.press(keys![Answer, "Down", Enter]);
    screen.until("the second", |text| text.contains("→ Q1: Down") && text.contains("> review  PAY-2"));
    screen.press(keys![Accept]);
    screen.until("both", |text| text.contains("2 held"));
    ben.ok(&["set", "2", "--state", "todo", "--comment", "The header is missing"]);
    screen.press(keys![SendNow]);
    screen.shows("nothing was stored: state is Todo now, not Review");
    // It waits for nobody any more, but the decision does.
    screen.until("one refused", |text| text.contains("1 refused · 1 held") && text.contains("→ state is Todo now, not Review"));
    screen.press(keys![SendNow]);
    screen.until("the other one stored", |text| text.contains("1 decision stored") && !text.contains("held"));
    let list: serde_json::Value = serde_json::from_str(&ben.ok(&["ls", "--all", "--sort", "number", "--fresh", "--json", "state"])).unwrap();
    assert_eq!([&list[0]["state"], &list[1]["state"]], ["Todo", "Todo"]);
    // It is still there after the screen has gone, and another one can take it back.
    screen.press(keys![Quit]);
    screen.shows(&format!("{} again", sign(Act::Quit)));
    screen.press(keys![Quit]);
    assert!(screen.ends().success() && screen.text().contains("1 decision is not stored yet"), "{}", screen.text());
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[]);
    screen.shows("1 refused");
    screen.press(keys![View(Work)]);
    screen.shows("PAY-2  Export");
    screen.press(keys![TakeBack]);
    screen.until("it is gone", |text| !text.contains("refused") && text.contains("taken back"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success() && !screen.text().contains("not stored yet"));
}

/// UI-46: "1 not sent, 5 s" told two newcomers neither whether they had to do something nor whether others see it (TRK-286).
#[test]
fn ui_46_it_is_always_said_whether_others_have_a_decision() {
    let (_world, _claude, anna) = waiting("sqlite");
    let mut screen = opened(&anna, (130, 40));
    screen.press(keys![View(Work), Priority, "low", Enter]);
    screen.until("when and how", |text| {
        text.contains("1 not stored yet · by itself in ")
            && text.contains(&format!(" s · {} takes it back · {} stores it now", sign(Act::TakeBack), sign(Act::SendNow)))
    });
    screen.press(keys![SendNow]);
    screen.shows("1 decision stored");
    // The message goes with the next key, and this stays until the next decision.
    screen.press(keys![Down]);
    screen.until("it stays", |text| !text.contains("1 decision stored") && text.contains("✔ everybody has your last decision"));
    screen.press(keys![Priority, "high", Enter]);
    screen.until("the next one", |text| !text.contains("everybody has") && text.contains("1 not stored yet"));
    // Leaving stores it, and the terminal says so.
    screen.press(keys![Quit]);
    assert!(screen.ends().success() && screen.text().contains("Stored before this closed: PAY-2 → priority high"), "{}", screen.text());
    // A small window has the same in fewer words.
    let mut screen = opened(&anna, (60, 15));
    screen.press(keys![View(Work), Priority, "med", Enter]);
    screen.until("in short", |text| {
        text.contains("1 not stored yet · by itself in ") && text.contains(&format!(" s · {} back · {} now", sign(Act::TakeBack), sign(Act::SendNow)))
    });
    screen.press(keys![TakeBack]);
    screen.shows("✔ taken back");
}

/// The review of 2026-12-31: a point that somebody had replaced was confirmed by whoever still saw the old one.
#[test]
fn ui_03_a_dialog_decides_about_what_was_there_when_it_was_opened() {
    let (world, claude, _anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    let mut board = Board::new(world);
    board.choose(3);
    board.press(keys![Accept, Confirm]);
    ben.ok(&["show", "3"]);
    ben.ok(&["set", "3", "--criteria", "Seen\nLedger closes to the cent"]);
    board.reload();
    board.press(keys![Enter]);
    assert_eq!(board.kept[0].decision.row["was"]["criteria"], json!(["Seen", "Measured"]));
    // Sent back by somebody else meanwhile, so that it is not in the list any more.
    board.choose(2);
    board.press(keys![SendBack]);
    ben.ok(&["set", "2", "--state", "todo", "--comment", "The law has changed"]);
    board.reload();
    board.press(keys!["Rounding", Enter]);
    assert_eq!((board.kept.len(), &board.kept[1].decision.row["was"]["state"]), (2, &json!("Review")));
}

/// A key that was meant for the row before must not decide about the one that has taken its place.
#[test]
fn ui_03_a_key_does_not_decide_about_an_issue_that_has_just_moved_there() {
    let (world, claude, _anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    let mut board = Board::new(world);
    board.choose(2);
    ben.ok(&["set", "2", "--state", "done"]);
    board.reload();
    board.press(keys![Accept]);
    assert!(board.kept.is_empty() && board.app.dialog.is_none());
    let said = board.app.message.clone().unwrap().words;
    assert!(said.contains("PAY-2") && said.contains("PAY-3"), "{said}");
    board.press(keys![Accept]);
    assert!(board.app.dialog.is_some(), "now it is meant");
}

/// What was read before the confirmation arrived later, and "stored" was "on its way" again for half a second (2027-01-01).
#[test]
fn ui_04_what_is_stored_does_not_come_back_from_an_older_reading() {
    use trk::tui::{Delivery, Effect, Message};
    let (world, _claude, anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(2);
    board.press(keys![SendBack, "Rounding", Enter]);
    board.kept[0].standing = Standing::Sent;
    let older = seen(&board.world, board.kept.clone());
    anna.ok(&["set", "2", "--state", "todo", "--comment", "Rounding"]);
    board.app.update(Message::Sent(Ok(Some(Delivery { sent: trk::tracker::Sent::Stored(Vec::new()), decisions: std::mem::take(&mut board.kept) }))));
    board.app.update(older);
    assert!(board.app.shown.as_ref().unwrap().collected.is_empty());
    assert_eq!(board.press(keys![TakeBack]), [Effect::Undoable(vec![2])], "{:?}", board.app.message);
}

/// The second review of 2026-12-31: a dialog in between, or a decision of one's own long ago, used the warning up.
#[test]
fn ui_03_the_warning_about_a_moved_row_survives_a_dialog_and_earlier_decisions() {
    use trk::tui::{Delivery, Message};
    let (world, claude, _anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    let mut board = Board::new(world);
    // Sent back from here, stored, and handed over again.
    board.choose(2);
    board.press(keys![SendBack, "Rounding", Enter]);
    let stored = std::mem::take(&mut board.kept);
    ben.ok(&["set", "2", "--state", "todo", "--comment", "Rounding"]);
    board.app.update(Message::Sent(Ok(Some(Delivery { sent: trk::tracker::Sent::Stored(Vec::new()), decisions: stored }))));
    board.reload();
    claude.ok(&["next", "2"]);
    claude.ok(&["finish", "2", "Rounded", "--met", "1"]);
    board.reload();
    board.choose(2);
    board.press(keys![SendBack]);
    ben.ok(&["set", "2", "--state", "done"]);
    board.reload();
    board.press(keys![Close, Accept]);
    assert!(board.kept.is_empty() && board.app.message.as_ref().unwrap().contains("PAY-2 has just left"), "{:?}", board.app.message);
}

#[test]
fn ui_03_deciding_again_replaces_only_what_was_about_the_same() {
    let (world, claude, _anna) = waiting("sqlite");
    claude.ok(&["ask", "2", "Which color?"]);
    let mut board = Board::new(world);
    board.choose(2);
    board.press(keys![Answer, "Down, as the law says", Enter]);
    board.kept[0].standing = Standing::Refused("it was answered".into());
    board.reload();
    board.choose(2);
    board.press(keys![Sort, Enter]);
    assert_eq!(board.kept.len(), 2, "the typed answer is still there");
    board.choose(2);
    board.press(keys![Answer, "Up", Enter]);
    let left: Vec<_> = board.kept.iter().map(|one| one.decision.row.contains_key("answers")).collect();
    assert_eq!(left, [false, true], "another answer takes its place");
}

#[test]
fn ui_04_what_is_held_or_still_being_decided_does_not_leave_after_a_slow_fetch() {
    use trk::tui::{Effect, Message};
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press(keys![Refresh]);
    board.choose(2);
    board.press(keys![Accept]);
    let start = std::time::Instant::now();
    let after = |seconds: u64| start + std::time::Duration::from_secs(seconds);
    assert!(board.app.tick(after(0)).is_empty() && board.app.tick(after(9)).is_empty(), "the network is busy");
    board.press(keys![Hold]);
    board.app.update(Message::Fetched(Ok(String::new())));
    assert!(board.app.tick(after(10)).is_empty() && board.app.tick(after(20)).is_empty(), "held meanwhile");
    // Asked for by hand, it goes as soon as it can.
    board.press(keys![Refresh]);
    assert!(board.press(keys![SendNow]).is_empty());
    assert!(board.app.tick(after(21)).is_empty());
    board.app.update(Message::Fetched(Ok(String::new())));
    assert_eq!(board.app.tick(after(22)), [Effect::Send { all: true }]);
}

#[test]
fn ui_04_pressing_s_twice_does_not_send_what_a_refusal_holds() {
    use trk::tui::{Delivery, Effect, Message};
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    let start = std::time::Instant::now();
    let after = |seconds: u64| start + std::time::Duration::from_secs(seconds);
    board.choose(2);
    board.press(keys![Accept]);
    assert_eq!(board.press(keys![SendNow]), [Effect::Send { all: true }]);
    board.press(keys![SendNow]);
    board.app.update(Message::Sent(Ok(Some(Delivery { sent: trk::tracker::Sent::Refused("state is Todo now".into(), Vec::new()), decisions: Vec::new() }))));
    assert!(board.app.tick(after(0)).is_empty() && board.app.tick(after(9)).is_empty());
    assert!(board.app.message.as_ref().unwrap().contains("nothing was stored"));
    // After a success there is nothing left to say or to send.
    board.press(keys![SendNow]);
    board.press(keys![SendNow]);
    let stored = std::mem::take(&mut board.kept);
    board.app.update(Message::Sent(Ok(Some(Delivery { sent: trk::tracker::Sent::Stored(Vec::new()), decisions: stored }))));
    assert!(board.app.tick(after(20)).is_empty() && board.app.message.as_ref().unwrap().contains("1 decision stored"));
    // What is decided after S has its own five seconds, also if S had to wait for the network.
    board.press(keys![Refresh]);
    board.choose(2);
    board.press(keys![Accept]);
    board.press(keys![SendNow]);
    board.choose(4);
    board.press(keys![Sort, Enter]);
    board.app.update(Message::Fetched(Ok(String::new())));
    assert!(board.app.tick(after(30)).is_empty() && board.app.tick(after(34)).is_empty());
    assert_eq!(board.app.tick(after(35)), [Effect::Send { all: true }]);
}

#[test]
fn ui_04_taken_back_is_said_only_when_it_is_so() {
    use trk::tui::Message;
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(2);
    board.press(keys![Accept]);
    // It has just left, which the screen does not know yet.
    board.kept[0].standing = Standing::Sent;
    board.choose(2);
    board.press(keys![TakeBack]);
    let said = board.app.message.clone().unwrap().words;
    assert!(said.contains("on its way") && !said.contains("taken back:"), "{said}");
    // Nothing is decided on the state from before it.
    board.press(keys![SendBack]);
    assert!(matches!(&board.app.dialog, Some(trk::tui::Dialog::Note(why)) if why.contains("on its way")), "{:?}", board.app.dialog);
    board.press(keys![Close]);
    board.kept[0].standing = Standing::Waiting;
    board.app.update(Message::Collected(Ok(board.kept.clone())));
    board.press(keys![TakeBack]);
    assert!(board.kept.is_empty() && board.app.message.as_ref().unwrap().starts_with("taken back: PAY-2"));
}

#[test]
fn ui_04_another_screen_that_sends_delays_a_decision_by_seconds_and_does_not_forget_q() {
    use trk::tui::{Effect, Message};
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(2);
    board.press(keys![Accept]);
    assert_eq!(deciding::sends(&mut board.app, 5), [Effect::Send { all: false }]);
    board.app.update(Message::Sent(Ok(None)));
    assert_eq!(deciding::sends(&mut board.app, 5), [Effect::Send { all: false }]);
    board.press(keys![Quit]);
    let effects = board.app.update(Message::Sent(Ok(None)));
    assert!(!effects.contains(&Effect::Quit) && board.app.message.as_ref().unwrap().contains(&format!("{} again", sign(Act::Quit))), "{:?}", board.app.message);
    // The other screen has stored it.
    board.kept.clear();
    let shown = seen(&board.world, Vec::new());
    assert!(board.app.update(shown).contains(&Effect::Quit));
}

/// Nobody has pressed a key in the editor, but the person was not looking at the decision either.
#[test]
fn ui_04_the_time_in_the_editor_is_no_time_to_think_again() {
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(2);
    board.press(keys![Accept]);
    let start = std::time::Instant::now();
    assert!(board.app.tick(start).is_empty());
    board.app.update(trk::tui::Message::Edited(Ok("nothing changed".into())));
    let later = start + std::time::Duration::from_secs(600);
    assert!(board.app.tick(later).is_empty());
    assert_eq!(board.app.tick(later + std::time::Duration::from_secs(5)).len(), 1);
}

/// "In seven days" is said on the day on which it is decided, also if it is sent later.
#[test]
fn ui_03_a_pause_counts_from_the_decision() {
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(4);
    let later = board.press(keys![Sort]).len();
    assert_eq!(later, 0);
    board.press(keys!["later", Enter]);
    board.press(keys![Enter]);
    let snooze = board.kept[0].decision.row["snooze"].as_str().unwrap().to_owned();
    let today = Time(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
    let away = today.until(&snooze).unwrap().unwrap().0 - today.0;
    assert!(snooze.ends_with('Z') && (7 * 86_400 - 60..=7 * 86_400).contains(&away), "{snooze}");
}

#[test]
fn ui_04_the_screen_sends_five_seconds_after_the_last_key_and_never_what_is_held() {
    use deciding::{press, sends};
    use trk::{
        tracker::Sent,
        tui::{App, Delivery, Effect, Message},
    };
    let (world, ..) = waiting("sqlite");
    let mut app = App::of("here".into());
    app.update(Message::Fetched(Ok(String::new())));
    app.update(seen(&world, Vec::new()));
    // Plays the file that keeps decisions.
    let mut kept: Vec<Collected> = Vec::new();
    let mut keep = |app: &mut App, effects: Vec<Effect>| {
        for effect in effects {
            if let Effect::Decide { instead_of, decided, .. } = effect {
                kept.retain(|one| !instead_of.contains(&one.number));
                for decision in decided {
                    let number = kept.iter().map(|one| one.number).max().unwrap_or_default() + 1;
                    kept.push(Collected { number, screen: "here".into(), at: Time(1), decision, standing: Standing::Waiting });
                }
                assert!(sends(app, 60).is_empty(), "it is not safe on this computer yet");
                app.update(Message::Collected(Ok(kept.clone())));
            }
        }
    };
    assert!(sends(&mut app, 60).is_empty(), "nothing was decided");
    // What was typed is there again, and an empty answer is none.
    press(&mut app, keys![Answer, "Up", Close, Answer]);
    app.update(Message::TextKept);
    let effects = press(&mut app, keys![Enter]);
    keep(&mut app, effects);
    assert_eq!(app.collected()[0].decision.row["answers"], json!({"Q1": "Up"}));
    assert_eq!(sends(&mut app, 4), []);
    // While a dialog is open nothing leaves. An open point can also be confirmed here.
    press(&mut app, keys![Down, Accept]);
    assert!(sends(&mut app, 60).is_empty(), "somebody is still deciding");
    let effects = press(&mut app, keys![Confirm, Enter]);
    keep(&mut app, effects);
    assert_eq!(app.collected()[1].decision.row["met"], json!([2]));
    assert_eq!(app.collected()[1].decision.row["was"]["criteria"], json!(["Seen", "Measured"]));
    // Another decision about the same state takes the place of the first.
    press(&mut app, keys![Up]);
    let place = app.items().iter().position(|(item, _)| *item == trk::tui::Item::Issue(3)).unwrap();
    while app.row() != place {
        let key = if app.row() < place { keys![Down] } else { keys![Up] };
        press(&mut app, key);
    }
    let effects = press(&mut app, keys![SendBack, "The currency", Enter]);
    keep(&mut app, effects);
    assert_eq!((app.collected().len(), &app.collected()[1].decision.row["comment"]), (2, &json!("The currency")));
    // Held, released, and taken back.
    press(&mut app, keys![Hold]);
    assert!(sends(&mut app, 3_600).is_empty());
    press(&mut app, keys![Hold]);
    assert_eq!(sends(&mut app, 5), [Effect::Send { all: false }]);
    assert!(app.tick(std::time::Instant::now()).is_empty(), "only once");
    // Without a connection it is tried again after a minute, and a quit is asked about.
    app.update(Message::Sent(Ok(Some(Delivery { sent: Sent::NotSent("no network".into()), decisions: Vec::new() }))));
    assert_eq!(sends(&mut app, 59), []);
    assert_eq!(press(&mut app, keys![Quit]), []);
    assert!(app.message.as_ref().unwrap().contains(&format!("{} again", sign(Act::Quit))), "{:?}", app.message);
    assert_eq!(press(&mut app, keys![Quit]), [Effect::Quit]);
    // Otherwise quitting sends first.
    press(&mut app, keys![Fold]);
    app.update(Message::Sent(Ok(Some(Delivery { sent: Sent::Stored(Vec::new()), decisions: Vec::new() }))));
    assert_eq!(press(&mut app, keys![Quit]), [Effect::Send { all: false }]);
    let stored = app.collected().to_vec();
    let effects = app.update(Message::Sent(Ok(Some(Delivery { sent: Sent::Stored(Vec::new()), decisions: stored }))));
    assert_eq!((effects[0].clone(), app.leaves().decisions), (Effect::Quit, 0));
}

#[test]
fn ui_09_what_comes_to_wait_for_the_person_rings_once() {
    let (world, claude) = World::new("sqlite");
    let anna = claude.at(claude.folder.clone(), claude.home.clone()).person();
    let ben = world.joins(&claude, "ben", "codex");
    for title in ["Old", "Refund", "Export", "Receipt", "Of Ben", "By hand", "Put off", "Later"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    for number in ["1", "2", "3", "4", "7", "8"] {
        claude.ok(&["next", number]);
    }
    claude.ok(&["finish", "1", "There before"]);
    claude.ok(&["finish", "7", "To be put off"]);
    anna.ok(&["set", "7", "--snooze", "7d"]);
    let mut screen = terminal::Terminal::start(&anna, (100, 30), &[]);
    let mut silent = terminal::Terminal::with(&anna, &["tui", "--silent"], (100, 30), &[]);
    for one in [&screen, &silent] {
        one.until("what was there before", |text| text.contains("review  PAY-1") && !text.lines().next().unwrap().contains('…'));
    }
    let rung = |screen: &terminal::Terminal| screen.bytes().iter().filter(|byte| **byte == 7).count();
    // Work of somebody else, what this person does, and what was put off.
    ben.ok(&["next", "5"]);
    ben.ok(&["finish", "5", "One row each"]);
    anna.ok(&["set", "6", "--state", "review"]);
    screen.press(keys![Refresh]);
    screen.until("both", |text| text.contains("review  PAY-5") && text.contains("review  PAY-6") && !text.contains("PAY-7"));
    assert_eq!(rung(&screen), 0, "{}", screen.text());
    // Three at once, as if agents had finished within the same moment.
    std::thread::scope(|scope| {
        for arguments in [&["ask", "2", "Up or down?", "--blocking"][..], &["ask", "3", "Which color?"], &["finish", "4", "It has a currency"]] {
            let claude = &claude;
            scope.spawn(move || claude.ok(arguments));
        }
    });
    let all = |text: &str| text.contains("PAY-2  Up or down?") && text.contains("PAY-3  Which color?") && text.contains("review  PAY-4");
    screen.until("all three", |text| all(text) && text.contains("new for you: PAY-"));
    assert_eq!(rung(&screen), 1, "{}", screen.text());
    silent.until("the same without a sound", |text| all(text) && text.contains("new for you: PAY-"));
    assert_eq!(rung(&silent), 0);
    for one in [&mut screen, &mut silent] {
        one.press(keys![Quit]);
        assert!(one.ends().success());
    }
}

#[test]
fn ui_13_what_is_stored_can_be_taken_back_and_unfinished_work_is_closed_with_a_reason() {
    let (world, claude, anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    anna.ok(&["set", "4", "--state", "todo"]);
    let mut screen = opened(&anna, (130, 40));
    // Nobody has handed it over.
    screen.press(keys![View(Work), Filter, "crash", Enter]);
    screen.until("one", |text| text.contains("Search: crash   1 of 4") && chosen(text, "PAY-4"));
    screen.press(keys![Sort, "done", Enter]);
    screen.shows("Nobody has handed PAY-4 over. Why is it done?");
    screen.press(keys!["It was the cable", Enter, SendNow]);
    screen.shows("1 decision stored");
    let state = |id: &str| serde_json::from_str::<Value>(&anna.ok(&["show", id, "--json", "state"])).unwrap()["state"].clone();
    assert_eq!(state("4"), "Done");
    screen.press(keys![TakeBack]);
    screen.shows("Take back your last change of PAY-4: ");
    screen.press(keys![Open]);
    screen.until("it is there again", |text| text.contains("taken back:") && chosen(text, "PAY-4"));
    assert_eq!(state("4"), "Todo");
    // Somebody has gone on from there.
    screen.press(keys![Priority, "urg", Enter]);
    screen.shows("→ priority urgent");
    screen.press(keys![SendNow]);
    screen.shows("1 decision stored");
    ben.ok(&["set", "4", "--priority", "low"]);
    screen.press(keys![Refresh]);
    std::thread::sleep(std::time::Duration::from_millis(700));
    screen.press(keys![TakeBack]);
    let text = screen.until("why not", |text| text.lines().last().unwrap().contains("ben"));
    assert!(!text.contains("Take back your last change"), "{text}");
    // An answer becomes a proposed decision once it is stored.
    screen.press(keys![Back]);
    screen.shows("Search: press /");
    screen.press(keys![View(You)]);
    screen.until("the question", |text| text.contains("PAY-1  Up or down?"));
    screen.press(keys![Answer, "Down", Enter]);
    screen.shows("→ Q1: Down");
    screen.press(keys![SendNow]);
    screen.shows("1 decision stored");
    screen.press(keys![View(Work), Filter, "round", Enter]);
    screen.until("one", |text| text.contains("Search: round   1 of ") && chosen(text, "PAY-1"));
    screen.press(keys![Document]);
    screen.shows("docs/decisions/up-or-down.md");
    screen.press(keys![Enter]);
    screen.shows("proposes PAY-1/Q1 v1");
    let document = std::fs::read_to_string(anna.folder.join("docs/decisions/up-or-down.md")).unwrap();
    assert!(document.contains("Status: Proposed") && document.contains("Down"), "{document}");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-14: Each claim says what is known about it, and ending one is asked first and means only that claim.
#[test]
fn ui_14_a_claim_shows_what_is_known_and_is_ended_only_after_a_question() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let ben = world.joins(&claude, "ben", "claude");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["new", "Import", "--state", "todo"]);
    ben.ok(&["next", "1", "--run", "night"]);
    ben.ok(&["note", "1", "Half of the rows", "--plan", "Read the format", "--plan", "Write a row", "--tick", "1"]);
    ben.ok(&["record", "1", "--run", "night", "--facts", r#"{"tokens":{"input":20256,"cached":259663,"output":2014}}"#, "--minutes-left", "30"]);
    let mut screen = opened(&anna, (150, 40));
    screen.press(keys![View(Agents)]);
    screen.until("the claim", |text| {
        ["ben (claude)", "2/2 Write a row", "last sign", "note: Half of the rows", "20k input, 260k cached input, 2k output tokens"]
            .iter()
            .all(|part| text.contains(part))
    });
    // Nobody holds the other one.
    screen.press(keys![View(Work)]);
    screen.shows("PAY-2  Import");
    screen.press(keys![Filter, "import", Enter]);
    screen.until("one", |text| text.contains("Search: import   1 of 2") && chosen(text, "PAY-2  Import"));
    screen.press(keys![Release]);
    screen.shows("nobody works on PAY-2");
    screen.press(keys![Close]);
    screen.shows("Search: press /");
    screen.press(keys![View(Agents)]);
    screen.shows("Half of the rows");
    screen.press(keys![Release]);
    let asked = screen.shows("End the claim of ben (claude) on PAY-1?");
    assert!(asked.contains("2/2 Write a row") && asked.contains("Held for"), "{asked}");
    screen.press(keys![Close]);
    screen.until("closed", |text| !text.contains("End the claim"));
    assert!(claude.ok(&["show", "1"]).contains("In Progress"));
    // While the question is there, the claim ends and another begins. That one was not meant.
    screen.press(keys![Release]);
    screen.shows("End the claim of ben");
    ben.ok(&["release", "1"]);
    ben.ok(&["next", "1", "--run", "morning"]);
    screen.press(keys![Enter]);
    screen.shows("this run no longer holds PAY-1");
    assert!(claude.ok(&["show", "1"]).contains("In Progress"));
    // Nothing is said about what nobody has said, because it would look like something to do.
    screen.until("the new claim", |text| text.contains("ben (claude)") && !text.contains("20k input"));
    assert!(!["unknown", "no note", "no step"].iter().any(|word| screen.text().contains(word)), "{}", screen.text());
    screen.press(keys![Release]);
    screen.shows("End the claim of ben");
    screen.press(keys![Enter]);
    screen.shows("nobody works on anything");
    let left = claude.ok(&["show", "1"]);
    assert!(left.contains("Todo") && left.contains("Half of the rows"), "{left}");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-28: Of two issues that got a priority with one key, taking back after the push returned one and was silent about the other (TRK-279).
#[test]
fn ui_28_what_was_decided_together_is_taken_back_together() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["One", "Two", "Three"] {
        anna.ok(&["new", title, "--state", "todo", "--priority", "low"]);
    }
    const HIGH: u64 = 2;
    const MEDIUM: u64 = 3;
    const LOW: u64 = 4;
    let priorities = || -> Vec<u64> {
        let rows: Value = serde_json::from_str(&anna.ok(&["ls", "--json", "number,priority"])).unwrap();
        let mut rows: Vec<_> = rows.as_array().unwrap().iter().map(|row| (row["number"].as_u64(), row["priority"].as_u64().unwrap())).collect();
        rows.sort();
        rows.into_iter().map(|(_, priority)| priority).collect()
    };
    let mut screen = opened(&anna, (120, 30));
    // Before it is sent.
    screen.press(keys![View(Work), Mark, Mark, Priority, "High", Enter]);
    screen.until("both", |text| text.matches("→ priority high").count() >= 2);
    screen.press(keys![TakeBack]);
    screen.until("neither", |text| text.contains("taken back: PAY-1, PAY-2 → priority high") && !text.contains("not stored yet"));
    // After it.
    screen.press(keys![Priority, "High", Enter, SendNow]);
    screen.shows("2 decisions stored");
    assert_eq!(priorities(), [HIGH, HIGH, LOW]);
    screen.press(keys![Clear]);
    screen.until("nothing selected", |text| !text.contains(" selected"));
    screen.press(keys![TakeBack]);
    screen.shows("Take back your last change of PAY-1, PAY-2: priority of ");
    screen.press(keys![Open]);
    screen.until("taken back", |text| text.contains("taken back: priority"));
    assert_eq!(priorities(), [LOW, LOW, LOW]);
    // What somebody has changed since is named and stays.
    screen.press(keys![First]);
    screen.until("the first, as it is stored now", |text| chosen(text, "PAY-1") && text.contains("─ ○ Todo ─") && text.contains("│ low"));
    screen.press(keys![Mark, Mark, Priority, "Urgent", Enter, SendNow]);
    screen.shows("2 decisions stored");
    world.joins(&claude, "ben", "").ok(&["set", "1", "--priority", "medium"]);
    screen.press(keys![Back]);
    screen.until("nothing selected", |text| !text.contains(" selected"));
    screen.press(keys![TakeBack]);
    let text = screen.shows("Take back your last change of PAY-2: priority");
    assert!(text.contains("was changed again by ben"), "{text}");
    screen.press(keys![Open]);
    screen.until("taken back", |text| text.contains("taken back: priority"));
    assert_eq!(priorities(), [MEDIUM, LOW, LOW]);
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// The review of 2026-12-31: a claim could not be ended, and the screen had closed without a word.
#[test]
fn ui_14_leaving_waits_for_what_is_stored_at_once_and_says_that_it_failed() {
    use trk::tui::{Dialog, Effect, Message, Order};
    let (world, claude, anna) = waiting("sqlite");
    claude.ok(&["new", "Paint", "--state", "todo"]);
    claude.ok(&["next", "5"]);
    let ben = world.joins(&claude, "ben", "claude");
    anna.ok(&["new", "Wash", "--state", "todo"]);
    ben.ok(&["next", "6"]);
    let mut board = Board::new(world);
    board.press(keys![View(Agents)]);
    // The chosen one is meant, not the row to which the mark has moved on.
    board.choose(5);
    board.press(keys![Mark, Release]);
    let order = match &board.app.dialog {
        Some(Dialog::Sure { order, .. }) => order.clone(),
        other => panic!("{other:?}"),
    };
    assert!(matches!(order, Order::Release { issue: 5, .. }), "{order:?}");
    let effects = board.press(keys![Enter, Quit]);
    assert!(effects.contains(&Effect::Run(order.clone())) && !effects.contains(&Effect::Quit), "{effects:?}");
    let effects = board.app.update(Message::Ran(order, Err("this run no longer holds PAY-5".into())));
    let said = board.app.message.as_ref().map(|said| said.words.clone()).unwrap_or_default();
    assert!(!effects.contains(&Effect::Quit) && said.contains("no longer holds"), "{effects:?} {said}");
    assert!(board.press(keys![Quit]).contains(&Effect::Quit));
    let mut board = Board::new(board.world);
    board.press(keys![View(Agents)]);
    board.press(keys![Mark, Mark, Release]);
    assert!(
        board.app.dialog.is_none() && board.app.message.as_ref().map(|said| said.words.clone()).unwrap_or_default().contains("one"),
        "{:?}",
        board.app.message
    );
}

/// The review of 2026-12-31: pressed at once, `u` offered to take back older work that was stored.
#[test]
fn ui_13_a_decision_that_is_still_being_kept_is_not_mistaken_for_a_stored_one() {
    use trk::tui::Effect;
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press(keys![View(Work)]);
    board.choose(2);
    let effects = board.press(keys![Priority, "high", Enter, TakeBack]);
    assert!(!effects.iter().any(|effect| matches!(effect, Effect::Undoable(_))), "{effects:?}");
    board.press(keys![TakeBack]);
    assert!(board.kept.is_empty(), "{:?}", board.kept);
}

/// The review of 2026-12-31: another change came between the question and the answer, and that one was taken back.
#[test]
fn ui_13_only_the_change_that_was_named_is_taken_back() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["set", "1", "--priority", "high"]);
    let mut screen = opened(&anna, (120, 40));
    screen.press(keys![View(Work), TakeBack]);
    screen.shows("Take back your last change of PAY-1: priority");
    anna.ok(&["set", "1", "--title", "Export the refunds"]);
    screen.press(keys![Open]);
    screen.shows(&format!("press {} again", sign(Act::TakeBack)));
    let now: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "title,priority"])).unwrap();
    assert_eq!(now, json!({"title": "Export the refunds", "priority": 2}));
    screen.press(keys![TakeBack]);
    screen.shows("Take back your last change of PAY-1: title");
    screen.press(keys![Back]);
    screen.until("closed", |text| !text.contains("Take back"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}
