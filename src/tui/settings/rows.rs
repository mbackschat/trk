//! The rows of the tab with the settings, by whom each holds for, and what the page beside them says about each.
use super::{Ask, At, Facts, Go, RULES, Rule, SCALED, colors, zone};
use crate::rules::Tracker;

/// Who reads a file with settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// One person, in all projects.
    Person,
    /// Everybody who works on the project.
    Everybody,
    /// One clone with all its worktrees.
    Clone,
    /// One checkout.
    Checkout,
}

/// A file with settings, by the path as a person reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub whose: Whose,
    pub path: String,
    pub is_there: bool,
}

#[derive(Clone, Debug)]
pub struct Setting {
    /// Its place among all of them, which a search does not change.
    pub place: usize,
    pub name: String,
    pub now: String,
    pub about: &'static str,
    /// Where it is stored, and how else it can be changed.
    pub stored: String,
    pub go: Go,
}

/// Those that hold for the same people.
#[derive(Clone, Debug)]
pub struct Group {
    pub title: String,
    pub settings: Vec<Setting>,
}

impl Setting {
    /// What can be chosen or is in the list behind it, and whether it holds now.
    pub fn choices(&self, facts: &Facts) -> Vec<(String, bool)> {
        let Go::Open(at) = &self.go else { return Vec::new() };
        let split = |words: String| words.strip_suffix(super::NOW).map(|words| (words.to_owned(), true)).unwrap_or((words, false));
        at.choices(facts).into_iter().map(|choice| split(choice.words)).collect()
    }

    /// Whether all these small words are in what is said about it, also in the names behind it.
    fn has(&self, facts: &Facts, words: &[String]) -> bool {
        let behind = self.choices(facts).into_iter().map(|(words, _)| words);
        let text = [self.name.clone(), self.about.into(), self.now.clone()].into_iter().chain(behind).collect::<Vec<_>>().join("\n").to_lowercase();
        words.iter().all(|word| text.contains(word.as_str()))
    }
}

/// All settings that have these words, and all without any.
pub fn groups(facts: &Facts, files: &[File], words: &[String]) -> Vec<Group> {
    let of = |whose: fn(Whose) -> bool| files.iter().filter(move |file| whose(file.whose)).map(file);
    let own = colored(facts);
    let mut place = 0;
    let mut group = |title: String, settings: Vec<Setting>| {
        let mut settings = settings;
        for setting in &mut settings {
            setting.place = place;
            place += 1;
        }
        settings.retain(|setting| words.is_empty() || setting.has(facts, words));
        Group { title, settings }
    };
    let all = vec![
        group("Only for you, in all projects".into(), std::iter::once(own).chain(of(|whose| whose == Whose::Person)).collect()),
        group(format!("For everybody who uses {}", facts.tracker.key), shared(facts.tracker)),
        group("Files of this checkout".into(), of(|whose| whose != Whose::Person).collect()),
    ];
    all.into_iter().filter(|group| !group.settings.is_empty()).collect()
}

fn setting(name: impl Into<String>, now: impl Into<String>, go: Go, about: &'static str, stored: String) -> Setting {
    Setting { place: 0, name: name.into(), now: now.into(), about, stored, go }
}

fn colored(facts: &Facts) -> Setting {
    let about = "What trk tui and trk show are written in. The background always stays that of your terminal. Take fixed colors if those of your \
                 terminal, or its dim text, are hard to read.";
    setting("Colors", colors(facts.colors), Go::Open(At::Colors), about, "In your own file, as colors".into())
}

fn file(file: &File) -> Setting {
    let (now, about) = match file.whose {
        Whose::Person => {
            ("your name, tokens and colors", "Your name in the trackers, the tokens for servers, and your colors. Show it to nobody if it has tokens.")
        }
        Whose::Everybody => (
            "for everybody, versioned",
            "Which tracker this project uses and where its issues are, searches that have a name, and whether issues lie as files in the checkout. It is \
             versioned with the code, so commit a change of it.",
        ),
        Whose::Clone => ("only on this computer", "The same for this clone with all its worktrees. It wins over the file of the project."),
        Whose::Checkout => ("only this checkout", "The same settings for this checkout alone. They win over the file of the project."),
    };
    let now = if file.is_there { now.to_owned() } else { "none yet".into() };
    setting(file.path.clone(), now, Go::Edit(file.whose), about, "All its settings are in docs/settings.md of trk. An unknown one is refused".into())
}

fn shared(tracker: &Tracker) -> Vec<Setting> {
    let count = |count: usize| if count == 0 { "none".to_owned() } else { count.to_string() };
    let command = |command: &str| format!("With the issues. The same as a command: {command}");
    let lists = [
        setting(
            "States",
            tracker.usable_states().count().to_string(),
            Go::Open(At::States),
            "The steps of an issue, and who has to do something at each: an agent, a person or nobody. Their names, what they stand for, who decides and \
             their order can be changed.",
            command("trk state"),
        ),
        setting(
            "Labels",
            count(tracker.labels.len()),
            Go::Open(At::Labels),
            "Words by which issues are found and chosen, alone or in label groups. Agents read what each stands for.",
            command("trk label"),
        ),
        setting(
            "Points that every issue has to meet",
            count(tracker.common_points().count()),
            Go::Open(At::Points),
            "They come on top of the points of its own, for every issue or only for those with a label. Whoever finishes one confirms them.",
            command("trk points"),
        ),
        setting(
            "Members",
            tracker.members.len().to_string(),
            Go::Open(At::Members),
            "Who can be named for an issue. Whoever has written something is one already, and others can be added before that.",
            command("trk settings --add-member NAME"),
        ),
    ];
    let scaled = SCALED.iter().filter(|_| !matches!(tracker.planning.scale(), "numbers" | "off"));
    let rule = |rule: &Rule| {
        let (about, option) = rule.explained();
        setting(rule.name(), rule.now(tracker), Go::Open(At::Rule(*rule)), about, command(option))
    };
    let day = "Until when something due on a day is in time. A name such as Europe/Berlin follows summer and winter time.";
    let zone = setting("A day ends in the time zone", zone(tracker), Go::Ask(Ask::Zone), day, command("trk settings --time-zone NAME"));
    lists.into_iter().chain(RULES.iter().chain(scaled).map(rule)).chain([zone]).collect()
}

impl Rule {
    /// What it decides, and the command that does the same.
    fn explained(self) -> (&'static str, &'static str) {
        match self {
            Self::Finish => ("Where an issue goes when an agent hands it over: to a person who reviews it, or straight to being merged.", "trk finish-state"),
            Self::Parents => ("What becomes of an issue when the last of its sub-issues is done.", "trk settings --close-parents"),
            Self::Children => ("What becomes of the open sub-issues when somebody sets their parent to Done.", "trk settings --close-children"),
            Self::Exceptions => (
                "Whether a person can accept work although points of it are open. The reason and the open points become a comment. An agent never can.",
                "trk settings --exceptions",
            ),
            Self::Told => {
                ("Whether an agent can write down what a person has said to it as the answer to a question that stops the work.", "trk settings --told-answers")
            }
            Self::Milestones => ("Whether agents finish the first open milestone before they take work of another one.", "trk settings --milestones-in-order"),
            Self::Priorities => (
                "Whether agents follow the order that people have made by hand within a priority. Otherwise they take the oldest first.",
                "trk settings --priorities-in-order",
            ),
            Self::Estimates => ("In what people estimate how large an issue is.", "trk settings --estimates"),
            Self::Larger => ("Whether the two next larger steps of the scale can be used too.", "trk settings --larger-estimates"),
            Self::Zero => ("Whether an issue can be estimated as nothing at all.", "trk settings --zero-estimates"),
        }
    }
}
