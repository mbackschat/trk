//! The tab with the settings.
use super::*;

/// Chooses the row of a setting by its words, as somebody does who does not know where it is, and opens it.
fn setting(screen: &mut terminal::Terminal, words: &str, name: &str) {
    screen.press(keys![View(Settings), Filter, WIPE, words, Enter]);
    screen.until("the setting", |text| text.contains(&format!("> {name}: ")) && text.contains("shows all"));
    screen.press(keys![Open]);
}

/// UI-58: The owner asked where the settings are, while one key that nothing named had them in a box over another tab (2027-01-02).
#[test]
fn ui_58_the_settings_are_a_tab_that_says_for_whom_each_holds() {
    let (world, _claude, anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.click(&tab(View::Settings));
    let text = board.seen();
    let order = ["Only for you, in all projects", "> Colors: those", "~/.config/trk/config.toml: ", "For everybody who uses PAY", "States: ", "time zone: UTC"];
    let places: Vec<_> = order
        .iter()
        .chain(&["Files of this checkout", "  .trk/config.toml: "])
        .map(|words| text.find(words).unwrap_or_else(|| panic!("{words}: {text}")))
        .collect();
    assert!(places.is_sorted(), "{text}");
    assert!(!text.contains("to choose what to show"), "{text}");
    // The page beside it says what else there is and where it is stored.
    for (name, about) in [("Colors", "In your own file"), ("States", "The same as a command: trk state"), ("After its last sub-issue", "✔ stays open  now")] {
        board.click(&format!("  {name}").replace("  Colors", "> Colors"));
        if board.app.dialog.is_some() {
            board.press(keys![Close]);
        }
        assert!(board.seen().contains(about), "{name}: {}", board.seen());
    }
    board.click(".trk/config.toml: ");
    let effects = board.press(keys![Open]);
    assert!(matches!(effects.as_slice(), [trk::tui::Effect::EditSettings(trk::tui::Whose::Everybody)]), "{effects:?}");
    // In a small window the sample comes first, above the box with the choices.
    let mut screen = opened(&anna, (80, 24));
    screen.press(keys![View(Settings)]);
    screen.until("the rows", |text| text.contains("> Colors: "));
    screen.press(keys![Open, Down]);
    screen.until("the sample", |text| text.contains("> for a dark background") && text.contains("one that waits for a person"));
    // Where the page has no room, the chosen row explains itself, and the first line still has a way here.
    let mut screen = opened(&anna, (60, 15));
    screen.press(keys![View(Settings)]);
    screen.until("what it is for", |text| text.contains("> Colors: ") && text.contains("What trk tui and trk show are written in"));
    let screen = terminal::Terminal::start(&anna, (40, 12), &[]);
    screen.until("its key at the end", |text| {
        text.lines().next().is_some_and(|tabs| tabs.trim_end().ends_with(&format!("› {}Set", sign(Act::View(View::Settings)))))
    });
}

/// UI-58: a file is opened in the editor, also one that is not there yet, and what it says about colors holds at once.
#[test]
fn ui_58_a_file_is_edited_from_its_row() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let file = anna.home.join("config/trk/config.toml");
    let own = std::fs::read_to_string(&file).unwrap_or_default();
    let mut screen = terminal::Terminal::start(
        &anna,
        (130, 40),
        &[("EDITOR", "sh -c 'echo \"colors = \\\"dark\\\"\" > \"$1\".new; cat \"$1\" >> \"$1\".new; mv \"$1\".new \"$1\"' sh")],
    );
    screen.until("the tracker", |text| text.contains(&tab(View::Settings)));
    screen.press(keys![View(Settings)]);
    screen.until("the rows", |text| text.contains("States: "));
    screen.press(keys![Down, Open]);
    screen.until("changed", |text| text.contains("Colors: for a dark background"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("colors = \"dark\"\n{own}"));
}

/// UI-59: in the Terminal of macOS the lines of a frame had gaps (2027-01-02).
#[test]
fn ui_59_frames_have_no_gaps_in_the_terminal_of_macos() {
    let (_world, _claude, anna) = waiting("sqlite");
    let mut screen = terminal::Terminal::start(&anna, (130, 40), &[("TERM_PROGRAM", "Apple_Terminal")]);
    screen.until("a frame", |text| text.contains("PAY-2"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
    let bytes = String::from_utf8_lossy(&screen.bytes()).into_owned();
    assert!(bytes.contains("\x1b(0") && !bytes.contains(['│', '─', '╭']), "{bytes:?}");
}

/// UI-57: one choice for all projects, seen at once and kept. Everything else in the file of the person stays as it was (TRK-348).
#[test]
fn ui_57_a_person_chooses_their_colors() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Round", "--state", "todo", "--description", "Words"]);
    let file = anna.home.join("config/trk/config.toml");
    let before = "# mine\nmember = \"anna\"\n\n[tokens]\n\"https://trk.example.invalid\" = \"trk_1\"\n";
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, before).unwrap();
    let mut screen = opened(&anna, (130, 40));
    screen.press(keys![View(Settings), Open]);
    screen.until("the choices", |text| text.contains("> those of the terminal  as it is now") && text.contains("for a dark background"));
    // Going through them shows each, and Esc brings the earlier ones back.
    let drawn = |screen: &terminal::Terminal| String::from_utf8_lossy(&screen.bytes()).into_owned();
    assert!(!drawn(&screen).contains("38;5;80"));
    screen.press(keys!["dark"]);
    screen.until("a sample", |text| text.contains("> for a dark background") && text.contains("one that waits for a person"));
    assert!(drawn(&screen).contains("38;5;80"), "not seen before it was taken");
    screen.press(keys![Close]);
    screen.until("as before", |text| text.contains("> Colors: those of the terminal"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    screen.press(keys![Open, "dark", Enter]);
    screen.until("kept", |text| text.contains("> Colors: for a dark background"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
    let after = std::fs::read_to_string(&file).unwrap();
    assert_eq!(after, before.replace("\n\n[", "\ncolors = \"dark\"\n\n["));
    std::fs::write(&file, after.replace("dark", "blue")).unwrap();
    let mut screen = terminal::Terminal::start(&anna, (130, 40), &[]);
    assert!(!screen.ends().success());
    let said = String::from_utf8_lossy(&screen.bytes()).into_owned();
    assert!(said.contains("Use one of: terminal, dark, light, none"), "{said}");
}

/// UI-57: what the fixed colors say can be read, also on the backgrounds that people like, with at least 4.5 to 1 (WCAG 2, AA).
#[test]
fn ui_57_fixed_colors_are_readable() {
    use ratatui::style::{Color, Modifier};
    use trk::tui::{Stage, Theme};
    type Rgb = [f64; 3];
    let of = |index: u8| -> Rgb {
        let step = |n: u8| [0.0, 95.0, 135.0, 175.0, 215.0, 255.0][usize::from(n)];
        if index >= 232 { [8.0 + 10.0 * f64::from(index - 232); 3] } else { [step((index - 16) / 36), step((index - 16) / 6 % 6), step((index - 16) % 6)] }
    };
    let light = |color: Rgb| {
        let [red, green, blue] = color.map(|part| if part / 255.0 <= 0.03928 { part / 255.0 / 12.92 } else { ((part / 255.0 + 0.055) / 1.055).powf(2.4) });
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    };
    // Black, the gray of editors, Solarized and a dark blue. White and both light ones of Solarized.
    let dark = [[0.0; 3], [30.0; 3], [0.0, 43.0, 54.0], [10.0, 30.0, 70.0]];
    let bright = [[255.0; 3], [253.0, 246.0, 227.0], [238.0, 232.0, 213.0]];
    for (theme, grounds) in [(Theme::Dark, &dark[..]), (Theme::Light, &bright[..])] {
        let stages = [Stage::Idea, Stage::Held, Stage::Ready, Stage::Worked, Stage::Person, Stage::Done, Stage::Dropped].map(|stage| theme.stage(stage));
        let others = [theme.accent(), theme.heading(), theme.quiet(), theme.alarm(), theme.urgent(), theme.good(), theme.place(), theme.dimmed(theme.good())];
        for style in stages.into_iter().chain(others).chain((1..=4).map(|priority| theme.priority(priority))) {
            let Some(Color::Indexed(index)) = style.fg else { panic!("{theme:?} leaves {style:?} to the terminal") };
            assert!(!style.add_modifier.contains(Modifier::DIM), "{theme:?} {style:?}");
            for ground in grounds {
                let (one, other) = (light(of(index)), light(*ground));
                let contrast = (one.max(other) + 0.05) / (one.min(other) + 0.05);
                assert!(contrast >= 4.5, "{theme:?}: {index} on {ground:?} has {contrast:.1}");
            }
        }
    }
}

/// UI-56: whoever wanted to rename a state had to leave the screen and find one of five commands (TRK-308).
#[test]
fn ui_56_settings_are_found_changed_and_seen_without_a_command() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    claude.ok(&["new", "First", "--state", "todo"]);
    let mut screen = opened(&anna, (130, 40));
    screen.press(keys![View(Settings)]);
    screen.until("the lists and the rules", |text| {
        ["States: 9", "Labels: none", "Members: 1", "Finished work goes to: Review", "time zone: UTC"].iter().all(|part| text.contains(part))
    });
    // A state: what changes is said before it is stored, and no is one step back to the words.
    setting(&mut screen, "steps of an issue", "States");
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
    screen.press(keys![Close]);
    setting(&mut screen, "sub-issue a parent", "After its last sub-issue a parent");
    screen.until("its values", |text| text.contains("> stays open  as it is now") && text.contains("  is closed"));
    screen.press(keys![Up, Enter]);
    screen.shows("is closed. Until now: stays open");
    screen.press(keys![Enter]);
    screen.until("all settings again", |text| text.contains("> After its last sub-issue a parent: is closed"));
    assert!(anna.ok(&["settings"]).contains("the last sub-issue closes its parent"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// UI-56: labels, points and members, and that nothing of it is for an agent.
#[test]
fn ui_56_labels_points_and_members_are_changed_by_the_rules_of_the_commands() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let mut screen = opened(&anna, (60, 15));
    setting(&mut screen, "label groups", "Labels");
    screen.press(keys![Enter, "api", Enter]);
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
    screen.press(keys![Close, Close]);
    setting(&mut screen, "points that", "Points that every issue has to meet");
    screen.press(keys![Enter, "every", Enter, "The tests pass", Enter]);
    screen.shows("every issue has to meet: The tests");
    screen.press(keys![Enter]);
    screen.until("the first point", |text| text.contains("P1 The tests pass"));
    screen.press(keys!["another", Enter, "with api", Enter, "The page is changed", Enter, Enter]);
    screen.until("the second", |text| text.contains("P2 The page is changed  only with api"));
    screen.press(keys!["P2", Enter, "up", Enter, Enter]);
    screen.shows("stored: P2 stands before P1");
    assert!(anna.ok(&["points"]).starts_with("P2 The page is changed  (only api)\nP1 The tests pass\n"));
    // Nobody takes their own name away, and the reason is said.
    screen.press(keys![Close, Close]);
    setting(&mut screen, "can be named", "Members");
    screen.press(keys!["you", Enter, Enter, Enter]);
    screen.shows("your own name stays");
    screen.press(keys!["another", Enter, "ben", Enter, Enter]);
    screen.until("the member", |text| text.contains("stored: ben is a member"));
    assert!(anna.ok(&["settings"]).contains("ben"));
    screen.press(keys![Close, Quit]);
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
    // Below the colors, the own file and the states.
    board.press(keys![View(Settings), Down, Down, Down, Open, "api", Enter, "another name", Enter, WIPE, "web", Enter]);
    let rename = order(board.press(keys![Enter]));
    // Whoever still looks at the list corrects it there.
    board.app.update(Message::Ran(rename.clone(), Err("no".into())));
    assert!(matches!(&board.app.dialog, Some(Dialog::Write { what: What::Setting(_), input, .. }) if input.value() == "web"), "{:?}", board.app.dialog);
    let rename = order(board.press(keys![Enter, Enter]));
    // Whoever is at something else is only told.
    board.press(keys![Close, Close, New, "Receipt"]);
    let before = board.app.dialog.clone();
    board.app.update(Message::Ran(rename, Err("no".into())));
    assert_eq!(format!("{:?}", board.app.dialog), format!("{before:?}"));
    assert!(says(&board).contains("not stored: api is called web. no"), "{}", says(&board));
    // What somebody else has written in the meantime is shown before it is replaced.
    let mut screen = opened(&anna, (130, 40));
    setting(&mut screen, "label groups", "Labels");
    screen.press(keys!["api", Enter, "what it", Enter]);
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
    screen.press(keys![Close, "a new label", Enter, "API", Enter]);
    screen.shows("api is a label already");
    screen.press(keys![Close, Close, Quit]);
}
