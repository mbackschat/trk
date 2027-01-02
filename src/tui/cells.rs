//! What a list says about an issue, in words for any kind of screen: `docs/specs/screen.md#one-layer-below-all-screens`.
use super::{
    app::Shown,
    draw::{ASKED, Stage, pie, standing},
    page::clean,
};
use crate::{
    rules::{self, Action, Obstacle, Reason},
    work::{By, Row},
};

/// Urgent, high and low. Most issues are medium, and saying that of each would say nothing.
pub fn mark(priority: u8) -> char {
    match priority {
        1 => '!',
        2 => '↑',
        4 => '↓',
        _ => ' ',
    }
}

/// What a row says besides its name and title. Knows no widths and nothing of a terminal, so that a page can use it too.
pub struct Cells {
    pub labels: String,
    pub progress: String,
    pub is_complete: bool,
    /// What finishing it sets free.
    pub awaited: String,
    pub due: String,
    pub is_late: bool,
    /// An agent that asks for work gets this one.
    pub is_next: bool,
    pub standing: String,
    pub stage: Stage,
}

impl Cells {
    /// Below the name of its state a row does not say that state again.
    pub fn of(shown: &Shown, row: &Row, by: &By) -> Self {
        let is_next = shown.next == Some(row.issue.number);
        let mut standing = if is_next { "next up".into() } else { standing(shown, row) };
        // What is listed by priority and not planned is the Backlog, and only another state is worth a word there.
        let is_backlog = matches!(by, By::Priority(_)) && row.issue.state == rules::state::BACKLOG;
        // Below In Progress it is said already that somebody works on it, and who that is leaves room for how far it is.
        if let (By::State(key), Some(Err(Reason::Obstacle(Obstacle::Held { member, .. })))) = (by, row.can.get(&Action::Claim))
            && Stage::of_state(&shown.tracker, key) == Stage::Worked
        {
            standing.clone_from(member);
        }
        let name = shown.tracker.state_name(&row.issue.state);
        let is_said = (is_backlog || matches!(by, By::State(_))) && standing == name;
        if let Some(more) = standing.strip_prefix(&format!("{name}, ")).filter(|_| is_backlog) {
            standing = more.to_owned();
        }
        let today = shown.today.as_deref();
        let due = row.issue.due.as_deref().filter(|_| row.issue.is_open());
        Self {
            labels: clean(&shown.tracker.label_names(&row.issue.labels).into_iter().collect::<Vec<_>>().join(", ")),
            progress: progress(row, &standing),
            is_complete: [row.points, row.parts].iter().all(|(done, all)| done == all) && row.questions == 0,
            awaited: awaited(row),
            due: due.map(|date| until(date, today)).unwrap_or_default(),
            is_late: today.is_some_and(|today| rules::overdue(&row.issue, today)),
            is_next,
            standing: if is_said { String::new() } else { standing },
            stage: Stage::of_row(&shown.tracker, row),
        }
    }
}

/// A parent waits for its parts as well, but that each of them belongs to it is no news.
fn awaited(row: &Row) -> String {
    match row.blocks.iter().filter(|number| row.issue.parent != Some(**number)).count() {
        0 => String::new(),
        n => format!("blocks {n}"),
    }
}

/// Open questions, and how much is done: of its parts if it has any, and otherwise of its points as soon as one is or somebody is at it.
fn progress(row: &Row, standing: &str) -> String {
    if !row.issue.is_open() {
        return String::new();
    }
    let asked = match row.questions {
        0 => String::new(),
        // Where it stands says so already.
        1 if standing == ASKED => String::new(),
        1 => "1 question".into(),
        n => format!("{n} questions"),
    };
    let done = match (row.parts, row.points) {
        ((done, all @ 1..), _) => format!("{} {done}/{all} parts", pie(done, all)),
        (_, (done, all @ 1..)) if done > 0 || row.claim.is_some() => format!("{} {done}/{all}", pie(done, all)),
        _ => String::new(),
    };
    [asked, done].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("  ")
}

/// A day that is near is said by how far it is, because nobody counts.
fn until(date: &str, today: Option<&str>) -> String {
    const NEAR: i64 = 14;
    match today.and_then(|today| rules::days_until(date, today)) {
        Some(days @ ..0) => format!("{} d late", -days),
        Some(0) => "due today".into(),
        Some(days @ 1..=NEAR) => format!("due in {days} d"),
        _ => format!("due {date}"),
    }
}
