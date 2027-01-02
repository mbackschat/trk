//! What a person said to an agent, which has recorded it.
use super::*;

/// UI-54: decisions from a conversation were nowhere to be seen (TRK-326).
#[test]
fn ui_54_what_an_agent_has_recorded_for_me_is_confirmed_or_corrected_with_one_key() {
    let (world, claude) = World::new("sqlite");
    let ben = world.joins(&claude, "ben", "");
    for title in ["Export", "Import", "Print"] {
        claude.ok(&["new", title, "--state", "todo"]);
    }
    claude.ok(&["ask", "1", "Which currency?", "--told", "EUR only"]);
    claude.ok(&["ask", "2", "Which zone?", "--told", "UTC"]);
    claude.ok(&["ask", "3", "Which paper?", "--told", "A4"]);
    let answers = |number: &str| -> Vec<(String, String)> {
        let record: Value = serde_json::from_str(&ben.ok(&["show", number, "--fresh", "--json", "questions"])).unwrap();
        let answers = record["questions"][0]["answers"].as_array().unwrap().clone();
        answers.iter().map(|one| (one["text"].as_str().unwrap().to_owned(), one["by"].as_str().unwrap().to_owned())).collect()
    };
    let other = opened(&ben, (100, 30));
    let text = other.until("nothing for somebody else", |text| text.contains("ready"));
    assert!(!text.contains("EUR only"), "{text}");
    drop(other);
    let anna = claude.person();
    let mut screen = opened(&anna, (100, 30));
    let text = screen.shows("confirm PAY-1  Which currency? — EUR");
    assert!(text.contains("you said so to an agent") && text.contains("confirm it ") && text.contains("correct it "), "{text}");
    // Two at once, and the third with other words.
    screen.press(keys![Mark, Mark, Accept]);
    screen.shows("Q1 confirmed");
    screen.press(keys![Clear, Last, Answer]);
    screen.until("the words to correct", |text| text.contains("Your answer to question 1 of PAY-3") && text.contains("A4"));
    screen.press(keys![" and A5", Enter, SendNow]);
    screen.until("all stored", |text| !text.contains("confirm PAY-") && text.contains("stored"));
    screen.press(keys![Quit]);
    let told = |text: &str| (text.to_owned(), "anna (told claude)".to_owned());
    let own = |text: &str| (text.to_owned(), "anna".to_owned());
    assert_eq!(answers("1"), [told("EUR only"), own("EUR only")]);
    assert_eq!(answers("2"), [told("UTC"), own("UTC")]);
    assert_eq!(answers("3"), [told("A4"), own("A4 and A5")]);
}
