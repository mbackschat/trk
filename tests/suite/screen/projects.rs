//! From one project of this computer to another.
use super::*;
use std::fs;

/// UI-53: Whoever has two projects left the screen, changed the folder and started it again (TRK-309).
#[test]
fn ui_53_another_project_is_opened_without_leaving_the_screen() {
    for size in [(60, 15), (80, 24), (130, 40)] {
        let (world, claude) = World::new("sqlite");
        let anna = world.joins(&claude, "anna", "");
        let another = |name: &str, key: &str| {
            let folder = world.root.0.join(name);
            fs::create_dir(&folder).unwrap();
            let desk = anna.at(folder, anna.home.clone());
            desk.ok(&["init", "--key", key, "--backend", "sqlite"]);
            desk
        };
        anna.ok(&["new", "Refund", "--state", "todo"]);
        let mut screen = opened(&anna, size);
        screen.press(keys![Projects]);
        screen.shows("trk has been used in no other project on this computer");
        screen.press(keys![Close, Quit]);
        assert!(screen.ends().success());

        let (shop, old) = (another("shop", "SHOP"), another("attic", "OLD"));
        shop.ok(&["new", "Window", "--state", "todo"]);
        old.ok(&["new", "Dust"]);
        let mut screen = opened(&anna, size);
        screen.press(keys![View(Work), Hold, Priority, "high", Enter]);
        screen.until("held", |text| text.contains("→ priority high"));
        screen.press(keys![New, "Half an id", Close]);
        // One that is gone by the time it is chosen. The reason is said, and nothing has happened.
        fs::remove_dir_all(old.folder.join(".trk")).unwrap();
        screen.press(keys![Projects]);
        let text = screen.shows("Which project?");
        assert!(["PAY   work", ", current", "SHOP  shop", "OLD   attic"].iter().all(|one| text.contains(one)), "{text}");
        assert!(size.0 < 130 || text.contains("trk · PAY ▾"), "{text}");
        screen.press(keys!["old", Enter]);
        screen.shows("OLD cannot be opened");
        screen.press(keys![Close]);
        screen.until("still here", |text| text.contains("→ priority high") && is_on(text, View::Work));
        // What is held is not stored by going, and that is said first.
        screen.press(keys![Projects, "shop", Enter]);
        screen.shows(&format!("{} opens SHOP", sign(Act::Quit)));
        screen.press(keys![Quit]);
        screen.shows("SHOP is open. PAY: 1 decision not stored yet, kept there");
        screen.press(keys![View(Work)]);
        screen.until("the other work", |text| text.contains("SHOP-1  Window") && !text.contains("PAY-"));
        // And back, where everything is as before.
        screen.press(keys![Projects, "pay", Enter]);
        screen.until("as it was left", |text| text.contains("→ priority high") && is_on(text, View::Work));
        screen.press(keys![New]);
        screen.shows("Half an id");
        screen.press(keys![Close, SendNow]);
        screen.shows("1 decision stored");
        screen.press(keys![Quit]);
        assert!(screen.ends().success());
        assert!(anna.ok(&["show", "1"]).contains("High"));
        // The shell gets its lines back, once.
        let bytes = String::from_utf8_lossy(&screen.bytes()).into_owned();
        assert_eq!((bytes.matches("\u{1b}[?1049h").count(), bytes.matches("\u{1b}[?1049l").count()), (1, 1));
    }
}
