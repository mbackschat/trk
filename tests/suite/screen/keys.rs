//! Every key, the terminal around it, and what the documents promise about both.
use super::*;

#[test]
fn ui_07_the_screen_opens_shows_the_work_and_leaves_the_terminal_as_it_was() {
    let (_world, anna) = small();
    let before = terminal::Terminal::fresh();
    // The smallest size, and without colors.
    let mut screen = terminal::Terminal::start(&anna, (60, 15), &[("NO_COLOR", "1")]);
    let text = screen.shows("review  PAY-1  Export for the tax office");
    assert!(text.contains("PAY-2 waits for it") && text.contains(&format!("[{} You 1]", sign(Act::View(View::You)))), "{text}");
    screen.press(keys![View(Work)]);
    let text = screen.shows("waits for PAY-1");
    assert!(text.contains("Blink  [5m and turn"), "{text}");
    screen.press(keys![Open]);
    screen.shows("Some bold words");
    screen.press(keys![NextLink, Open]);
    screen.shows("One row for each refund");
    screen.press(keys![Help]);
    screen.shows("On an opened page");
    screen.press(keys![Help, Close]);
    screen.shows("Some bold words");
    let bytes = String::from_utf8_lossy(&screen.bytes()).into_owned();
    assert!(bytes.contains("\u{1b}[7m") && !bytes.contains("\u{1b}[38;") && !bytes.contains("\u{1b}[;m") && !bytes.contains("\u{1b}[5m"), "{bytes:?}");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
    assert!(screen.is_as_before(before), "{}", screen.text());
}

#[test]
fn ui_07_every_way_to_end_or_leave_it_restores_the_terminal() {
    use std::os::unix::process::ExitStatusExt;
    let (_world, anna) = small();
    let before = terminal::Terminal::fresh();
    let open = |more: &[(&str, &str)]| {
        let screen = terminal::Terminal::start(&anna, (110, 24), more);
        // Both at once: the list, and the issue beside it.
        screen.until("list and issue", |text| text.contains("review  PAY-1") && text.contains("Every refund has a row"));
        screen
    };
    // A signal from outside.
    let mut screen = open(&[]);
    screen.signal(libc::SIGTERM);
    assert_eq!(screen.ends().signal(), Some(libc::SIGTERM));
    assert!(screen.is_as_before(before));

    // Paused with the key, brought back, and quit with Ctrl-C.
    let mut screen = open(&[]);
    screen.press(keys![Suspend]);
    let start = std::time::Instant::now();
    while !screen.is_stopped() {
        assert!(start.elapsed().as_secs() < 20, "it did not pause");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(screen.is_as_before(before));
    screen.signal(libc::SIGCONT);
    screen.shows("review  PAY-1");
    screen.press(keys![Leave]);
    assert!(screen.ends().success() && screen.is_as_before(before));

    // The editor has the terminal as it was, and its change is there afterwards.
    let editor = anna.folder.join("editor");
    crate::kit::program(
        &editor,
        "#!/bin/sh\nstty -a | grep -q ' icanon' && stty -a | grep -q ' echo ' || exit 9\nsed -i.old 's/Export for the tax office/Export for the bank/' \"$1\"\n",
    );
    let mut screen = open(&[("VISUAL", editor.to_str().unwrap())]);
    screen.press(keys![Editor]);
    screen.shows("review  PAY-1  Export for the bank");
    screen.press(keys![Quit]);
    assert!(screen.ends().success() && screen.is_as_before(before));

    // What the system sends when a window is closed.
    let mut screen = open(&[]);
    screen.signal(libc::SIGHUP);
    assert_eq!(screen.ends().code(), Some(128 + libc::SIGHUP));
}

#[test]
fn ui_06_an_agent_and_a_pipe_are_sent_to_the_commands() {
    let (_world, claude) = World::new("sqlite");
    claude.fails(2, &["tui"], &["trk tui is a screen for people", "trk next", "trk mine", "trk status --problems"]);
    claude.person().fails(1, &["tui"], &["needs a terminal", "trk mine"]);
}

#[test]
fn ui_08_footer_help_and_behavior_come_from_one_table() {
    use ratatui::{Terminal, backend::TestBackend};
    use trk::tui::{KEYS, PLACES, Place, Theme, act, at, draw};
    for (place, _) in PLACES {
        let mut taken = std::collections::BTreeSet::new();
        for binding in at(place) {
            for key in binding.events() {
                assert!(taken.insert(format!("{key:?}")), "{key:?} means two things in {place:?}");
                assert_eq!(act(place, key), Some(binding.act));
            }
        }
        assert!(at(place).any(|binding| binding.foot), "{place:?} has no footer");
    }
    // Where somebody writes, no letter does anything else.
    for (place, letter) in
        [Place::Write, Place::Search, Place::Choose, Place::Check].into_iter().flat_map(|place| ('a'..='z').map(move |letter| (place, letter)))
    {
        let key = crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Char(letter));
        assert_eq!(act(place, key), None, "{letter:?} in {place:?}");
    }
    // The list has room for all of them, and a tracker has to be there.
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press(keys![Help]);
    let mut terminal = Terminal::new(TestBackend::new(120, 220)).unwrap();
    terminal.draw(|frame| draw(frame, &mut board.app, Theme { color: true })).unwrap();
    let help = terminal.backend().to_string();
    for binding in KEYS {
        assert!(help.contains(binding.sign) && help.contains(binding.words), "{} {} is missing in:\n{help}", binding.sign, binding.words);
    }
}

/// UI-45: What a key would say is known before it is pressed, and the list runs what it shows.
#[test]
fn ui_45_the_list_of_keys_says_why_one_does_nothing_and_runs_the_others() {
    use trk::tui::Dialog;
    let (world, claude, anna) = waiting("sqlite");
    claude.ok(&["new", "Nobody works on it", "--state", "todo"]);
    let mut board = Board::new(world);
    // In each tab and on an opened page the list says the same as the key.
    for way in [
        keys![View(You)],
        keys![View(Work)],
        keys![View(Work), Clear],
        keys![View(Milestones)],
        keys![View(Board)],
        keys![View(Figures)],
        keys![View(Work), Open],
    ] {
        board.press(way.clone());
        let place = board.app.place();
        board.press(keys![Help]);
        let Some(Dialog::Keys { lines, .. }) = board.app.dialog.clone() else { panic!("{way:?}") };
        board.press(keys![Close]);
        assert!(lines.iter().filter(|line| line.place == place).count() > 20);
        for line in lines.iter().filter(|line| line.place == place) {
            let act = trk::tui::KEYS[line.binding].act;
            if act == trk::tui::Act::Help {
                continue;
            }
            let mut app = board.app.clone();
            app.update(trk::tui::Message::Key(trk::tui::event(place, act).unwrap()));
            let refused = match (&app.dialog, &app.message) {
                (Some(Dialog::Note(why)), _) => Some(why.clone()),
                (None, Some(said)) if said.tone == trk::tui::Tone::No => Some(said.words.clone()),
                _ => None,
            };
            assert_eq!(line.why, refused, "{way:?} {}", line.words);
            // The last lines promise nothing that would be refused. At the edge of a board an arrow says so.
            let goes = matches!(act, trk::tui::Act::Left | trk::tui::Act::Right);
            if !goes && trk::tui::KEYS[line.binding].foot && board.app.offers(act) {
                assert!(refused.is_none(), "{way:?} {}: {refused:?}", line.words);
            }
        }
        board.press(if place == trk::tui::Place::Issue { keys![Back] } else { keys![Clear] });
    }
    // Found by its words, and run.
    board.press(keys![View(Work), Help, "state", Enter]);
    assert!(matches!(board.app.dialog, Some(Dialog::Choose { what: trk::tui::Pick::State, .. })), "{:?}", board.app.dialog);
    board.press(keys![Close, Help, "what comes", Enter]);
    assert!(matches!(board.app.dialog, Some(Dialog::Keys { .. })), "nothing contains that, so the list stays");
    board.press(keys![Close, View(You), Help, "end the claim", Enter]);
    assert!(board.app.dialog.is_some() && board.app.message.as_ref().is_some_and(|said| said.contains("works on")), "{:?}", board.app.message);
    board.press(keys![Close]);
    assert!(board.app.dialog.is_none());
    drop(anna);
}

/// UI-47: The advice often stands at the end of a sentence, and a small window cut it off (TRK-288).
#[test]
fn ui_47_what_is_said_has_a_sign_and_two_lines() {
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press(keys![View(Milestones)]);
    board.app.message =
        Some(trk::tui::Said::no("nobody has handed anything over that could be accepted here, so choose another issue with the arrows first".into()));
    for size in [(60, 15), (80, 24)] {
        let text = look::lines(&look::drawn(&mut board, size, false));
        let [.., first, last] = text.as_slice() else { panic!() };
        assert!(first.starts_with(" ! nobody has") && last.starts_with("   ") && last.trim_end().ends_with("arrows first"), "{text:?}");
    }
}

/// The views stand at the top like tabs, so people try Tab first.
#[test]
fn ui_08_tab_goes_round_the_views() {
    let mut app = trk::tui::App::default();
    use trk::tui::View::*;
    for (key, views) in [
        (keys![NextView], [Agents, Work, Backlog, Milestones, Order, Board, Documents, Figures, You]),
        (keys![PreviousView], [Figures, Documents, Board, Order, Milestones, Backlog, Work, Agents, You]),
    ] {
        for view in views {
            deciding::press(&mut app, key.clone());
            assert_eq!(app.view, view, "{key:?}");
        }
    }
    // It does not leave a text, and on the board it does the same as in a list.
    deciding::press(&mut app, keys![New, Forward]);
    assert_eq!(app.view, trk::tui::View::You);
    let key = crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Tab);
    assert_eq!(trk::tui::act(trk::tui::Place::Board, key), trk::tui::act(trk::tui::Place::List, key));
}

/// A Git that hangs, as with a dead network, must not outlive the screen that has started it.
#[test]
fn ui_07_no_git_stays_behind_when_the_screen_ends() {
    let (world, claude) = World::new("git");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    let real = crate::kit::git(&anna.folder, &["--exec-path"]);
    let (tools, mark) = (world.root.0.join("tools"), world.root.0.join("hanging"));
    std::fs::create_dir(&tools).unwrap();
    let hang = format!("#!/bin/sh\ncase \" $* \" in *' fetch '*) echo $$ > '{}'; sleep 60;; esac\nexec '{}/git' \"$@\"\n", mark.display(), real.trim());
    crate::kit::program(&tools.join("git"), &hang);
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
    for how in ["quit", "closed"] {
        let mut screen = terminal::Terminal::start(&anna, (80, 24), &[("PATH", &path)]);
        // What this computer knows is there while Git still hangs.
        screen.press(keys![View(Work)]);
        screen.shows("PAY-1  Export");
        let start = std::time::Instant::now();
        let process = loop {
            match std::fs::read_to_string(&mark) {
                Ok(id) if id.ends_with('\n') => break id.trim().to_owned(),
                _ => assert!(start.elapsed().as_secs() < 20, "no fetch"),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        match how {
            "quit" => screen.press(keys![Quit]),
            _ => screen.signal(libc::SIGHUP),
        }
        screen.ends();
        let left = std::process::Command::new("pgrep").args(["-g", &process]).output().unwrap();
        assert!(left.stdout.is_empty(), "{how}: {}", String::from_utf8_lossy(&left.stdout));
        std::fs::remove_file(&mark).unwrap();
    }
}

#[test]
fn ui_07_a_question_points_and_a_choice_fit_into_the_smallest_screen() {
    let (_world, _claude, anna) = waiting("sqlite");
    let mut screen = terminal::Terminal::start(&anna, (60, 15), &[("NO_COLOR", "1")]);
    screen.until("the list", |text| text.contains("> answer  PAY-1") && !text.lines().next().unwrap().contains('…'));
    screen.press(keys![Hold]);
    screen.shows(&format!("held until {}", sign(Act::SendNow)));
    // Several lines, one of them pasted with signs that would steer the terminal, and more than there is room for.
    screen.press(keys![Answer]);
    screen.sends(
        "\u{1b}[200~First line\rSecond\u{1b}[5m line\u{1b}[201~\u{1b}\rThird, which is much longer than the sixty columns that this terminal has for it",
    );
    let text = screen.shows("for it");
    assert!(text.contains("Your answer to question 1 of PAY-1") && text.contains("Second[5m line") && text.contains("> answer  PAY-1"), "{text}");
    screen.press(keys![Close]);
    screen.until("the list again", |text| !text.contains("Third"));
    screen.press(keys![Down, Down, Accept]);
    screen.until("the way out", |text| text.contains("Not confirmed yet in PAY-3") && text.contains(&label(Act::Close)));
    screen.press(keys![Close]);
    screen.until("the list again", |text| !text.contains("Not confirmed"));
    screen.press(keys![Sort]);
    let text = screen.shows("Where does PAY-3 go?");
    assert!(text.contains("the same as another issue") && text.contains("PAY-3"), "{text}");
    screen.press(keys![Also(Close)]);
    screen.until("the list again", |text| !text.contains("Where does"));
    screen.press(keys![Answer]);
    screen.shows("A comment on PAY-3");
    screen.press(keys![Also(Close)]);
    screen.until("the list again", |text| !text.contains("A comment on"));
    screen.press(keys![Leave]);
    assert!(screen.ends().success());
}

/// UI-26: A newcomer wanted to comment on a review. The key was refused, and "a good idea, but" accepted the work (TRK-279, 2027-01-01).
#[test]
fn ui_26_a_sentence_after_a_refused_key_decides_nothing() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["Finished", "Running", "Planned"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    claude.ok(&["next", "1"]);
    claude.ok(&["finish", "1", "Look at the receipt"]);
    claude.ok(&["next", "2"]);
    let mut screen = opened(&anna, (100, 30));
    // Without a question the key for an answer takes a comment, also on what an agent works on.
    screen.press(keys![Answer]);
    screen.shows("A comment on PAY-1. It changes nothing else");
    screen.press(keys!["a good idea, but", Enter]);
    screen.shows("comment: a good idea, but");
    screen.press(keys![SendNow]);
    screen.shows("1 decision stored");
    screen.press(keys![View(Agents), Answer]);
    screen.shows("A comment on PAY-2");
    screen.press(keys!["Mind the cents", Enter, SendNow]);
    screen.until("the second one", |text| text.contains("1 decision stored") && !text.contains("not stored yet"));
    let issue = |number: &str| serde_json::from_str::<Value>(&anna.ok(&["show", number, "--json", "state,comments,assignee"])).unwrap();
    let (first, second) = (issue("1"), issue("2"));
    assert!(first["state"] == "Review" && first.to_string().contains("a good idea, but"), "{first}");
    assert!(second["state"] == "In Progress" && second.to_string().contains("Mind the cents"), "{second}");
    // A key that has nothing to ask says so in a box of its own. Letters do nothing there, and arrows go on.
    for (key, why) in [(keys![SendBack], "nobody has handed PAY-3 over yet"), (keys![Document], "PAY-3 has no open question"), (keys![InSprint], "no sprint")] {
        screen.press(keys![View(Work)]);
        screen.press(key);
        screen.shows(why);
        screen.press(keys!["a sad plan, please"]);
        screen.until(why, |text| text.contains(why) && text.contains(&label(Act::Close)));
        screen.press(keys![Close]);
        screen.until("the list", |text| !text.contains(why) && text.contains("all keys"));
    }
    screen.press(keys![SendBack]);
    screen.shows("nobody has handed PAY-3 over yet");
    screen.press(keys![Down]);
    screen.until("the next row", |text| chosen(text, "PAY-2") && !text.contains("nobody has handed"));
    assert!(screen.text().contains("PAY-1") && !screen.text().contains("not stored yet"), "{}", screen.text());
    assert_eq!((issue("3")["state"].as_str(), issue("3")["assignee"].as_str()), (Some("Todo"), None));
    screen.press(literally("q"));
    assert!(screen.ends().success());
}

/// After the first trial of the owner: Enter on an issue that already stood beside the list changed nothing that could be seen.
#[test]
fn ui_18_it_is_visible_which_side_has_the_keys() {
    use ratatui::{Terminal, backend::TestBackend, style::Modifier};
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    // Without colors, so that the signs have to be enough.
    let look = |board: &mut Board, width: u16| {
        let mut terminal = Terminal::new(TestBackend::new(width, 30)).unwrap();
        terminal.draw(|frame| trk::tui::draw(frame, &mut board.app, trk::tui::Theme { color: false })).unwrap();
        let screen = terminal.backend().buffer().clone();
        // Above are the views, the search, its fields and the project, below an edge and the keys.
        let of = |columns: std::ops::Range<u16>, sign: Modifier| {
            (2..26).flat_map(|y| columns.clone().map(move |x| (x, y))).filter(|at| screen[*at].modifier.contains(sign) && screen[*at].symbol() != " ").count()
        };
        let half = if width > 100 { width / 2 } else { 0 };
        (
            of(0..half, Modifier::REVERSED) > 0,
            of(half..width, Modifier::REVERSED) > 0,
            of(0..half, Modifier::DIM) > of(0..half, Modifier::empty()) / 2,
            screen[(half, 12)].symbol() == "┃",
        )
    };
    deciding::press(&mut board.app, keys![View(You)]);
    let list = look(&mut board, 130);
    assert_eq!(list, (true, false, false, false));
    deciding::press(&mut board.app, keys![Open]);
    assert_eq!(look(&mut board, 130), (false, true, true, true));
    // Where the issue covers the list, its title says the same.
    assert!(look(&mut board, 80).1);
    deciding::press(&mut board.app, keys![Back]);
    assert_eq!(look(&mut board, 130), list);
}

/// The owner after the first trial: feedback that can be seen matters. A key that changes nothing and says nothing looks broken.
#[test]
fn ui_19_every_key_has_a_visible_answer() {
    use ratatui::{Terminal, backend::TestBackend};
    use trk::tui::{App, Effect, Message, at};
    let (world, claude, _anna) = waiting("sqlite");
    claude.ok(&["new", "Next", "--state", "todo"]);
    claude.ok(&["next", "5"]);
    let picture = |app: &mut App, width: u16| {
        let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
        terminal.draw(|frame| trk::tui::draw(frame, app, trk::tui::Theme { color: false })).unwrap();
        terminal.backend().buffer().clone()
    };
    let silent = desk(&world, |desk, now| {
        let shown = |way: &Keys, known: bool| {
            let mut app = App::of("here".into());
            app.update(Message::Fetched(Ok(String::new())));
            app.update(loaded(desk, now, Vec::new()));
            for stroke in &way.0 {
                deciding::press(&mut app, Keys(vec![stroke.clone()]));
                if let Some(trk::tui::Item::Issue(number)) = app.subject().filter(|_| known) {
                    app.update(Message::Issue(number, Ok(desk.issue(number).unwrap().map(Box::new))));
                }
            }
            app
        };
        let mut silent = Vec::new();
        // On a wide and a small screen, and also while an issue is still being read.
        for (width, known) in [(80, true), (130, true), (130, false)] {
            let asks = [keys![Sort], keys![Priority], keys![Milestone], keys![Labels], keys![Blockers], keys![Owner], keys![Only], keys![Open]];
            let ways = [
                keys![View(You)],
                keys![View(Agents)],
                keys![View(Work)],
                keys![View(Backlog)],
                keys![View(Milestones)],
                keys![View(Documents)],
                keys![View(You), Open],
                keys![View(Agents), Open],
                keys![Help],
                keys![Commands],
                keys![New],
                keys![Filter],
                keys![View(You), Answer],
                keys![View(You), Down, Accept],
                keys![View(Agents), Release],
            ];
            for way in ways.into_iter().chain(asks.map(|ask| Keys([keys![View(Work)].0, ask.0].concat()))) {
                let mut app = shown(&way, known);
                let (place, before) = (app.place(), picture(&mut app, width));
                for binding in at(place) {
                    let mut app = shown(&way, known);
                    let effects = app.update(Message::Key(binding.events().next().unwrap()));
                    // They leave the screen, which is an answer as well.
                    let leaves = effects.iter().any(|effect| matches!(effect, Effect::Quit | Effect::Suspend | Effect::Edit(_) | Effect::EditDocument(_)));
                    if !leaves && app.message.is_none() && picture(&mut app, width) == before {
                        silent.push(format!("{width} {way:?} {place:?}: {} {}", binding.sign, binding.words));
                    }
                }
            }
        }
        silent
    });
    assert!(silent.is_empty(), "{}:\n{}", silent.len(), silent.join("\n"));
}

/// What takes time is seen until its end, and what does not fit is announced.
#[test]
fn ui_19_waiting_holding_and_hidden_lines_are_visible() {
    use ratatui::{Terminal, backend::TestBackend};
    use trk::tui::Message;
    let (world, _claude, anna) = waiting("sqlite");
    for n in 0..12 {
        anna.ok(&["new", &format!("More {n}"), "--state", "todo"]);
    }
    let mut board = Board::new(world);
    let text = |board: &mut Board| {
        let mut terminal = Terminal::new(TestBackend::new(110, 15)).unwrap();
        terminal.draw(|frame| trk::tui::draw(frame, &mut board.app, trk::tui::Theme { color: false })).unwrap();
        terminal.backend().to_string()
    };
    deciding::press(&mut board.app, keys![Refresh]);
    // In words where the first line has room for them, and the tabs stay where they are.
    let first = |text: &str| text.lines().next().unwrap().trim_matches(['"', ' ']).to_owned();
    let fetches = first(&text(&mut board));
    assert!(fetches.ends_with('…'), "{fetches}");
    board.app.update(Message::Fetched(Ok(String::new())));
    let after = text(&mut board);
    assert!(fetches.starts_with(&first(&after)) && !first(&after).contains('…') && after.contains("this is the newest state"), "{after}");
    // One that was not asked for says nothing.
    deciding::press(&mut board.app, keys![View(Work)]);
    board.app.update(Message::Fetched(Ok(String::new())));
    let list = text(&mut board);
    assert!(!list.contains("newest state") && list.contains("↓ 1 of 15") && !list.contains("↑"), "{list}");
    for _ in 0..20 {
        deciding::press(&mut board.app, keys![Down]);
    }
    let end = text(&mut board);
    assert!(end.contains("↑ 15 of 15") && end.contains("this is the end"), "{end}");
    deciding::press(&mut board.app, keys![Hold, Down]);
    assert!(text(&mut board).contains(&format!("held until {}", sign(Act::SendNow))));
    deciding::press(&mut board.app, literally("W"));
    assert!(text(&mut board).contains("W does nothing here. ? shows all keys"));
    // Whoever writes is not disturbed.
    deciding::press(&mut board.app, keys![New, "z"]);
    assert_eq!(board.app.message, None);
}

/// The footer had left out Tab on an opened issue, because it did not fit, and nobody could know of it.
#[test]
fn ui_08_the_footer_takes_a_second_line_before_it_leaves_a_key_out() {
    use ratatui::{Terminal, backend::TestBackend};
    use trk::tui::{Message, Place, at};
    let (world, claude, _anna) = waiting("sqlite");
    claude.ok(&["new", "Later", "--state", "todo", "--blocked-by", "1"]);
    desk(&world, |desk, now| {
        let mut app = trk::tui::App::of("here".into());
        app.update(Message::Fetched(Ok(String::new())));
        app.update(loaded(desk, now, Vec::new()));
        let foot = |app: &mut trk::tui::App, size: (u16, u16)| {
            let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
            terminal.draw(|frame| trk::tui::draw(frame, app, trk::tui::Theme { color: false })).unwrap();
            let text = terminal.backend().to_string();
            let lines: Vec<&str> = text.lines().map(|line| line.trim_matches('"').trim_end()).collect();
            // Everything below the last edge.
            let below = &lines[lines.iter().rposition(|line| line.starts_with(['─', '╰', '┗'])).unwrap() + 1..];
            below.iter().map(|line| (*line).to_owned()).collect::<Vec<_>>()
        };
        for (keys, place) in [(keys![], Place::List), (keys![Open], Place::Issue)] {
            deciding::press(&mut app, keys);
            app.update(Message::Issue(1, Ok(desk.issue(1).unwrap().map(Box::new))));
            for width in [100, 120, 320] {
                let shown = foot(&mut app, (width, 30));
                assert_eq!(shown.len(), if width == 320 { 1 } else { 2 }, "{width} {shown:?}");
                // All that this row can take, and nothing that it refuses (UI-45).
                for key in at(place).filter(|key| key.foot) {
                    let is_there = shown.join(" ").contains(&format!(" {} {}", key.sign, app.does(key)));
                    assert_eq!(is_there, app.offers(key.act), "{} at {width}: {shown:?}", key.sign);
                }
            }
            let small = foot(&mut app, (80, 15));
            assert!(small.len() == 1 && small[0].contains("? all keys"), "{small:?}");
        }
        // What nobody can go to is not promised.
        deciding::press(&mut app, keys![Back, View(Work), Open]);
        let alone = app.items().iter().find_map(|(item, _)| if let trk::tui::Item::Issue(n) = item { Some(*n).filter(|n| *n == 3) } else { None }).unwrap();
        app.opened.last_mut().unwrap().item = trk::tui::Item::Issue(alone);
        app.update(Message::Issue(alone, Ok(desk.issue(alone).unwrap().map(Box::new))));
        let shown = foot(&mut app, (120, 30)).join(" ");
        assert!(!shown.contains(" Tab ") && !shown.contains("Enter") && shown.contains("Esc back"), "{shown}");
    });
}

/// What the documents promise about each key. If this fails, first correct the lines that it names, then this list.
const PROMISED: &[(&str, &[trk::tui::Act])] = {
    use trk::tui::{Act::*, Plan as Of, View::*};
    &[
        ("a", &[Accept]),
        ("b", &[SendBack]),
        ("r", &[Answer]),
        ("s", &[Sort]),
        ("<", &[MoveLeft]),
        ("←", &[Left]),
        ("→", &[Right]),
        ("Shift-→", &[MoveRight]),
        ("Shift-←", &[MoveLeft]),
        ("p", &[Plan(Of::Priority)]),
        ("l", &[Plan(Of::Labels)]),
        ("m", &[Plan(Of::Milestone)]),
        ("t", &[Plan(Of::Sprint)]),
        ("o", &[Plan(Of::Owner)]),
        ("w", &[Plan(Of::Blockers)]),
        ("K", &[Raise]),
        ("J", &[Lower]),
        ("n", &[New]),
        ("N", &[NewMilestone]),
        ("g", &[Sections]),
        ("z", &[Fold]),
        ("Z", &[FoldAll]),
        ("v", &[Only]),
        ("y", &[Copy]),
        ("d", &[Document]),
        ("x", &[Release]),
        ("/", &[Filter]),
        ("f", &[Fields]),
        ("e", &[Edit]),
        ("E", &[Editor]),
        ("Q", &[Ask]),
        ("u", &[TakeBack]),
        ("S", &[SendNow]),
        ("H", &[Hold]),
        ("c", &[Commands]),
        ("R", &[Refresh]),
        ("P", &[Projects]),
        (",", &[Settings]),
        ("M", &[Mouse]),
        ("Ctrl-D", &[PageDown]),
        ("Ctrl-U", &[PageUp]),
        ("?", &[Help]),
        ("q", &[Quit]),
        ("j", &[Down]),
        ("1", &[View(You)]),
        ("2", &[View(Agents)]),
        ("3", &[View(Work)]),
        ("4", &[View(Backlog)]),
        ("5", &[View(Milestones)]),
        ("6", &[View(Order)]),
        ("7", &[View(Board)]),
        ("8", &[View(Documents)]),
        ("9", &[View(Figures)]),
        ("0", &[View(Sprint)]),
        ("Space", &[Mark, Confirm]),
        ("Enter", &[Open, Enter]),
        ("Alt-Enter", &[NewLine]),
        ("Esc", &[Back, Close, Clear]),
        ("Tab", &[NextView, NextLink, Forward, Down]),
        ("Shift-Tab", &[PreviousView, PreviousLink, Backward, Up]),
        ("Ctrl-Z", &[Suspend]),
        ("Ctrl-C", &[Leave]),
    ]
};

/// The guide would go stale unnoticed if a key got another meaning.
#[test]
fn ui_21_documents_and_messages_name_the_keys_of_the_table() {
    use std::{fs, path::Path};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let known = |sign: &str| PROMISED.iter().find(|(key, _)| *key == sign);
    // A single sign in code, or one with a name. In a text Ctrl-U belongs to the field, and > also marks the chosen row. It does the same as Shift-→.
    let is_stage = |code: &str| ["·", "◌", "○", "◐", "◆", "✔", "✘", "!"].contains(&code);
    let is_key = |code: &str| {
        (code.chars().count() == 1 || known(code).is_some() || ["Ctrl-", "Alt-", "Shift-"].iter().any(|held| code.starts_with(held)))
            && code != ">"
            && !is_stage(code)
    };
    let keys = |line: &str| line.split('`').skip(1).step_by(2).filter(|code| is_key(code)).map(str::to_owned).collect::<Vec<_>>();
    let holds = |key: &str, act| trk::tui::KEYS.iter().any(|binding| binding.act == act && binding.sign.split(' ').any(|sign| sign == key));
    let stale = |line: &str, promised: &[(&str, &[trk::tui::Act])]| -> Vec<String> {
        let mut found = Vec::new();
        for key in keys(line) {
            match promised.iter().find(|(sign, _)| *sign == key) {
                None => found.push(format!("nothing is promised about {key}")),
                Some((_, acts)) => found.extend(acts.iter().filter(|act| !holds(&key, **act)).map(|act| format!("{key} is not the key for {act:?} any more"))),
            }
        }
        found
    };
    // What it says once r is not the key for accepting, and about a key that nobody knows.
    assert_eq!(stale("Press `r`", &[("r", &[trk::tui::Act::Accept])]), ["r is not the key for Accept any more"]);
    assert_eq!(stale("Press `W`", PROMISED), ["nothing is promised about W"]);
    let mut wrong = Vec::new();
    let mut named = std::collections::BTreeSet::new();
    for file in ["docs/guides/screen.md", "docs/specs/screen.md"] {
        for (at, line) in fs::read_to_string(root.join(file)).unwrap().lines().enumerate() {
            wrong.extend(stale(line, PROMISED).iter().map(|what| format!("{file}:{}: {what}", at + 1)));
            named.extend(keys(line));
        }
    }
    let unused: Vec<_> = PROMISED.iter().filter(|(key, _)| !named.contains(*key)).map(|(key, _)| key).collect();
    assert!(unused.is_empty(), "no document names {unused:?}");
    // Every other page leads to the guide, also one that is written later. Research, proposals and the log of feedback tell what was true on a day.
    let mut folders = vec![root.to_path_buf()];
    let mut pages = 0;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().display().to_string();
            if path.is_dir() {
                let skipped = name.starts_with('.') || ["target", "dist", "node_modules", "docs/research", "docs/proposals"].contains(&name.as_str());
                folders.extend((!skipped).then_some(path));
            } else if name.ends_with(".md") && !["docs/guides/screen.md", "docs/specs/screen.md", "docs/feedback.md"].contains(&name.as_str()) {
                pages += 1;
                let text = fs::read_to_string(&path).unwrap();
                let about = |line: &str| {
                    line.contains("trk tui") || line.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|word| ["press", "presses", "keys"].contains(&word))
                };
                let lines = text.lines().enumerate().filter(|(_, line)| about(line) && !keys(line).is_empty());
                wrong.extend(lines.map(|(at, _)| format!("{name}:{}: link to the guide instead of naming keys", at + 1)));
            }
        }
    }
    assert!(pages > 20, "only {pages} pages were read");
    // Messages of the program. The letters a and x and the digits are words and numbers as well, so only the review sees them. An arrow also leads from one value to the next.
    for file in
        rust(&root.join("src/tui")).into_iter().chain([root.join("src/tui.rs"), root.join("src/cli/screen.rs")]).filter(|file| !file.ends_with("keys.rs"))
    {
        let file = file.strip_prefix(root).unwrap().display().to_string();
        for (at, line) in
            fs::read_to_string(root.join(&file)).unwrap().lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//") && !line.contains("'\"'"))
        {
            for text in line.split('"').skip(1).step_by(2).filter(|text| text.contains(' ')) {
                let words: Vec<&str> = text.split(' ').collect();
                for (n, word) in words.iter().enumerate() {
                    let key = word.trim_matches(['.', ',', ':', '(', ')']);
                    // Directly after a value it is a unit, as in "5 s".
                    let is_unit = n > 0 && words[n - 1].ends_with('}');
                    if known(key).is_some() && !is_unit && !["a", "x", "0", "1", "2", "3", "4", "/", "→"].contains(&key) {
                        wrong.push(format!("{file}:{}: {key} is written by hand, take it from the table", at + 1));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// All files of a folder and those below it.
fn rust(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let paths = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    paths.flat_map(|path| if path.is_dir() { rust(&path) } else { vec![path] }).filter(|path| path.extension().is_some_and(|end| end == "rs")).collect()
}

/// A key has its one place in the table. 527 tests pressed letters such as 3/refund until the owner asked who would find them after a change
/// (TRK-332).
#[test]
fn ui_21_code_and_tests_name_what_a_key_does() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    // The table, the strokes made from it, and the tests about keys as such.
    let own = ["src/tui/keys.rs", "tests/suite/screen/pressing.rs", "tests/suite/screen/keys.rs"];
    // Not the end of another word, as in "the later reply" or "PAY-4 Backlog".
    let says = |line: &str, label: &str| line.match_indices(label).any(|(at, _)| !line[..at].ends_with(|c: char| c.is_alphanumeric() || c == '-'));
    let wrong = |line: &str| {
        let typed = line.split("keys![\"").skip(1).any(|rest| rest.split('"').next().is_some_and(|text| text.chars().count() == 1));
        let by_hand = ["KeyCode::Char('", "literally(\"", "event(KeyCode::"].iter().any(|code| line.contains(code));
        let sent = line.split("sends(\"").skip(1).any(|rest| !rest.starts_with("\\u{1b}"));
        // A text that is expected: what the last lines say of a key, and a tab with its number.
        let named = trk::tui::KEYS.iter().filter(|binding| binding.words.len() > 3).any(|binding| says(line, &format!("{} {}", binding.sign, binding.words)));
        let tabs = trk::tui::View::TABS.iter().any(|view| says(line, &tab(*view)));
        typed || by_hand || sent || line.contains('"') && (named || tabs)
    };
    assert!(wrong("screen.press(keys![\"q\"]);") && wrong("screen.press(literally(\"3p\"));") && wrong("screen.sends(\"3p\");"));
    for seen in [label(Act::Sort), format!("[{} 5]", tab(View::Work))] {
        assert!(wrong(&format!("text.contains(\"{seen}\")")), "{seen}");
    }
    assert!(!wrong("screen.press(keys![View(Work), Filter, \"refund\", Enter]);"));
    let files = ["src", "tests"].iter().flat_map(|folder| rust(&root.join(folder)));
    let mut found = Vec::new();
    for file in files {
        let name = file.strip_prefix(root).unwrap().display().to_string();
        let text = std::fs::read_to_string(&file).unwrap();
        let lines = text.lines().enumerate().filter(|(_, line)| !own.contains(&name.as_str()) && wrong(line));
        found.extend(lines.map(|(at, line)| format!("{name}:{}: {}", at + 1, line.trim())));
    }
    assert!(
        found.is_empty(),
        "name the action, not its key, as in keys![View(Work), Filter, \"refund\", Enter], label(Act::Sort) and tab(View::Work):\n{}",
        found.join("\n")
    );
}

/// What a dialog offers is reached with Tab as well, and a text that has no other step stays as it is.
#[test]
fn ui_08_tab_moves_in_every_dialog() {
    use trk::tui::Dialog;
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let row = |board: &Board| match &board.app.dialog {
        Some(Dialog::Choose { row, .. } | Dialog::Check { row, .. } | Dialog::Points { row, .. }) => *row,
        other => panic!("{other:?}"),
    };
    for key in [keys![View(Work), Priority], keys![Blockers]] {
        deciding::press(&mut board.app, key.clone());
        deciding::press(&mut board.app, keys![Also(Down), Also(Down), Also(Up)]);
        assert_eq!(row(&board), 1, "{key:?}");
        deciding::press(&mut board.app, keys![Close]);
    }
    deciding::press(&mut board.app, keys![View(You), Down, SendBack, "no"]);
    deciding::press(&mut board.app, literally("\t"));
    deciding::press(&mut board.app, keys!["t"]);
    assert!(matches!(&board.app.dialog, Some(Dialog::Write { input, .. }) if input.value() == "not"), "{:?}", board.app.dialog);
}
