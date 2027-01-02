//! What nobody has planned yet, in a tab of its own.
use super::*;

/// UI-50: Ideas stood at the end of the work, could not be put in order, and made a long list longer (TRK-306).
#[test]
fn ui_50_what_is_not_planned_is_ranked_planned_and_dropped_in_its_own_tab() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, more) in [
        ("Export", &["--state", "todo"][..]),
        ("Dark colors", &["--label", "Web"]),
        ("Sound", &[]),
        ("Import", &["--priority", "high"]),
        ("Old idea", &["--milestone", "M1"]),
    ] {
        if title == "Dark colors" {
            anna.ok(&["label", "Web"]);
            anna.ok(&["milestone", "Beta"]);
        }
        anna.ok(&[&["new", title][..], more].concat());
    }
    let listed = |state: &str| -> Vec<u64> {
        let all: Vec<Value> = serde_json::from_str(&anna.ok(&["ls", "--state", state, "--json", "number"])).unwrap();
        all.iter().map(|one| one["number"].as_u64().unwrap()).collect()
    };
    let mut screen = opened(&anna, (130, 30));
    screen.press(keys![View(Work)]);
    let text = screen.until("the work", |text| text.contains(&format!("[{} 1]", tab(View::Work))) && text.contains(&format!("{} 4", tab(View::Backlog))));
    assert!(!text.contains("Dark colors"), "{text}");
    screen.press(keys![View(Backlog)]);
    let order = |text: &str| {
        let mut words = ["Import", "Dark colors", "Sound", "Old idea"];
        words.sort_by_key(|word| text.find(&format!("  {word}")));
        words
    };
    let text = screen.until("the backlog", |text| text.contains("Not planned yet") && text.contains("Nobody has planned these yet"));
    assert_eq!(order(&text), ["Import", "Dark colors", "Sound", "Old idea"], "{text}");
    assert!(text.contains("Web") && text.contains("no priority · 3"), "{text}");
    // The last one goes up by two places, and the command says the same order once the tracker follows it.
    screen.press(keys![Last, Raise, Raise]);
    screen.until("the new order", |text| order(text) == ["Import", "Old idea", "Dark colors", "Sound"]);
    screen.press(keys![SendNow]);
    screen.shows("1 decision stored");
    anna.ok(&["settings", "--priorities-in-order", "true"]);
    assert_eq!(listed("backlog"), [4, 5, 2, 3]);
    // Planned, and dropped with a reason. Both leave the list.
    screen.press(keys![First, Sort, "todo", Enter]);
    screen.shows("→ Todo");
    screen.press(keys![Last, Sort, "cancel", Enter, "No one asked for it", Enter, SendNow]);
    screen.until("both have left", |text| text.contains(&format!("[{} 2]", tab(View::Backlog))) && text.contains(&format!("{} 2", tab(View::Work))));
    assert_eq!((listed("todo"), listed("backlog")), (vec![4, 1], vec![5, 2]));
    // A search names the tab in which something fits, and the board keeps its column.
    screen.press(keys![View(Work), Filter, "dark", Enter]);
    screen.shows(&format!("Look in {} (1)", tab(View::Backlog)));
    screen.press(keys![Clear, View(Board)]);
    screen.until("the column", |text| text.contains("Backlog · 2") && text.contains("Dark colors"));
    // What comes to mind is written down here, and is chosen where it stands.
    screen.press(keys![View(Backlog), New, "Print it", Enter, SendNow]);
    screen.until("the new one", |text| chosen(text, "PAY-6  Print it"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-52: Eleven tabs have room in every window, and each of them can still be told from the others.
#[test]
fn ui_52_every_tab_is_in_sight_at_60_columns() {
    use ratatui::{Terminal, backend::TestBackend};
    let (world, _claude, anna) = waiting("sqlite");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    anna.ok(&["sprint", "--start", &Time(now - 86_400).to_string()[..10], "--weeks", "1", "--plan", "2"]);
    let mut board = Board::new(world);
    for width in [60, 80, 130] {
        let mut app = board.app.clone();
        for view in app.tabs().collect::<Vec<_>>() {
            deciding::press(&mut app, Keys(vec![Act::View(view).into()]));
            let mut terminal = Terminal::new(TestBackend::new(width, 15)).unwrap();
            terminal.draw(|frame| trk::tui::draw(frame, &mut app, trk::tui::Theme::None)).unwrap();
            let line: String = (0..width).map(|x| terminal.backend().buffer()[(x, 0)].symbol().to_owned()).collect();
            assert!(!line.contains(['‹', '›']), "{line}");
            let (whole, plain) = (tab(view), line.replace(' ', ""));
            assert!(plain.contains(&format!("[{}", whole.replace(' ', ""))), "{width}: {line}");
            for other in app.tabs() {
                let sign = sign(Act::View(other));
                let short: String = tab(other).trim_start_matches(sign).trim().chars().take(if width == 60 { 2 } else { 3 }).collect();
                assert!(plain.contains(&format!("{sign}{short}")), "{sign} {short} at {width}: {line}");
            }
        }
    }
    board.press(keys![View(Work)]);
}
