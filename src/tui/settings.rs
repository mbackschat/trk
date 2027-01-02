//! The settings of the project as lists to choose from: what each says now, where it leads and what a change means in words. Whether a change is
//! possible is for the rules to say, so nothing here repeats them.
use super::{
    decide::{Choice, Means},
    draw::Theme,
};
use crate::rules::{self, Actor, Category, CommonEdit, Issue, LabelEdit, LabelMode, SCALES, Settings, StateEdit, Tracker, state};

/// One of the lists. Each knows the one before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    All,
    States,
    State(String),
    /// What a new state is for.
    Kinds,
    Labels,
    Label(String),
    /// Into which label group a label comes.
    Into(String),
    Group(String),
    Points,
    Point(u64),
    /// Which issues a new point is for.
    Scopes,
    Members,
    Member(String),
    Rule(Rule),
    Colors,
}

/// Something with a few values for the whole project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Finish,
    Parents,
    Children,
    Exceptions,
    Told,
    Milestones,
    Priorities,
    Estimates,
    Larger,
    Zero,
}

/// What has to be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    NewState(Category, Actor),
    StateName(String),
    StateText(String),
    Deciders(String),
    NewLabel,
    LabelName(String),
    LabelText(String),
    /// A new label group that begins with this label.
    NewGroup(String),
    NewPoint(Option<String>),
    PointText(u64),
    NewMember,
    Zone,
}

/// What is stored, in the terms of the commands.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    State(String, StateEdit),
    /// New labels, or labels for this label group.
    Labels(Option<String>, Option<LabelMode>, Vec<String>),
    Label(String, LabelEdit),
    Points(CommonEdit),
    Settings(Settings),
    Finish(&'static str),
}

impl Change {
    /// What it takes the place of, as it is now. None if nothing is lost by it, as with a new name or a choice between a few values.
    pub fn replaces(&self, tracker: &Tracker) -> Option<String> {
        let ask = match self {
            Self::State(key, edit) if edit.rename.is_some() => Ask::StateName(key.clone()),
            Self::State(key, edit) if edit.description.is_some() => Ask::StateText(key.clone()),
            Self::State(key, edit) if edit.deciders.is_some() => Ask::Deciders(key.clone()),
            Self::Label(name, edit) if edit.rename.is_some() => {
                let key = tracker.group(name).map(|(group, _)| group.clone()).or_else(|| tracker.label(name).ok());
                return key.map(|key| tracker.label_name(&key).to_owned());
            }
            Self::Label(name, edit) if edit.description.is_some() => Ask::LabelText(name.clone()),
            Self::Points(edit) if !edit.order.is_empty() => {
                return Some(tracker.common_points().map(|point| format!("P{}", point.number)).collect::<Vec<_>>().join(", "));
            }
            Self::Points(CommonEdit { replace, .. }) if !replace.is_empty() => Ask::PointText(replace[0].0),
            Self::Settings(wanted) if wanted.zone.is_some() => Ask::Zone,
            _ => return None,
        };
        Some(ask.present(tracker))
    }
}

/// Where a choice leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Go {
    Open(At),
    Ask(Ask),
    /// Only for this person, so nobody has to be asked.
    Colors(Theme),
    /// The change, what it is in one sentence, and what else there is to know about it before.
    Sure(Change, String, String),
}

/// What a list is made from.
pub struct Facts<'a> {
    pub tracker: &'a Tracker,
    pub open: Vec<&'a Issue>,
    /// Who looks at it.
    pub member: &'a str,
    /// The colors they have chosen.
    pub colors: Theme,
}

const RULES: [Rule; 8] = [Rule::Finish, Rule::Parents, Rule::Children, Rule::Exceptions, Rule::Told, Rule::Milestones, Rule::Priorities, Rule::Estimates];
const SCALED: [Rule; 2] = [Rule::Larger, Rule::Zero];

fn go(words: impl Into<String>, go: Go) -> Choice {
    Choice { words: words.into(), means: Means::Setting(Box::new(go)) }
}

fn open(words: impl Into<String>, at: At) -> Choice {
    go(words, Go::Open(at))
}

fn ask(words: impl Into<String>, what: Ask) -> Choice {
    go(words, Go::Ask(what))
}

fn sure(words: impl Into<String>, change: Change, said: impl Into<String>, more: impl Into<String>) -> Choice {
    go(words, Go::Sure(change, said.into(), more.into()))
}

fn issues(count: usize) -> String {
    format!("{count} open issue{}", if count == 1 { "" } else { "s" })
}

fn stay(count: usize) -> String {
    format!("{} stay{} in it", issues(count), if count == 1 { "s" } else { "" })
}

/// Words behind a name, each after a comma.
fn with(name: &str, more: impl IntoIterator<Item = Option<String>>) -> String {
    let more: Vec<String> = more.into_iter().flatten().filter(|one| !one.is_empty()).collect();
    if more.is_empty() { name.to_owned() } else { format!("{name}  {}", more.join(", ")) }
}

impl At {
    /// Where Esc leads. None if that closes the settings.
    pub fn back(&self) -> Option<Self> {
        Some(match self {
            Self::All => return None,
            Self::States | Self::Labels | Self::Points | Self::Members | Self::Rule(_) | Self::Colors => Self::All,
            Self::State(_) | Self::Kinds => Self::States,
            Self::Label(_) | Self::Group(_) => Self::Labels,
            Self::Into(label) => Self::Label(label.clone()),
            Self::Point(_) | Self::Scopes => Self::Points,
            Self::Member(_) => Self::Members,
        })
    }

    pub fn title(&self, tracker: &Tracker) -> String {
        match self {
            Self::All => format!("Settings of {}", tracker.key),
            Self::States => "States, in the order of the lists".into(),
            Self::State(key) => format!("The state {}", tracker.state_name(key)),
            Self::Kinds => "What is the new state for?".into(),
            Self::Labels => "Labels".into(),
            Self::Label(key) => format!("The label {}", tracker.label_name(key)),
            Self::Into(key) => format!("Into which label group does {} come?", tracker.label_name(key)),
            Self::Group(name) => format!("The label group {name}"),
            Self::Points => "What every issue has to meet".into(),
            Self::Point(number) => format!("P{number} {}", point(tracker, *number)),
            Self::Scopes => "Which issues get a new point? Its words come next".into(),
            Self::Members => "Members".into(),
            Self::Member(name) => name.clone(),
            Self::Rule(rule) => format!("{} …", rule.name()),
            Self::Colors => "Colors, only for you and in all projects".into(),
        }
    }

    /// Whether it still is there. Somebody else can have changed it.
    pub fn is_known(&self, tracker: &Tracker) -> bool {
        match self {
            Self::State(key) => tracker.state(key).is_some(),
            Self::Label(key) | Self::Into(key) => tracker.labels.contains(key),
            Self::Group(name) => tracker.groups().any(|(group, _)| group == name),
            Self::Point(number) => tracker.common_points().any(|point| point.number == *number),
            Self::Member(name) => tracker.members.contains(name),
            _ => true,
        }
    }

    pub fn choices(&self, facts: &Facts) -> Vec<Choice> {
        let tracker = facts.tracker;
        match self {
            Self::All => all(tracker).into_iter().chain([open(format!("Colors, only for you: {}", colors(facts.colors)), Self::Colors)]).collect(),
            Self::Colors => {
                let line = |one: Theme| go(format!("{}{}", colors(one), if one == facts.colors { "  as it is now" } else { "" }), Go::Colors(one));
                Theme::ALL.into_iter().map(line).collect()
            }
            Self::States => {
                let line = |state: &rules::State| {
                    let info = tracker.state_info(&state.key).cloned().unwrap_or_default();
                    let more = [
                        (facts.in_state(&state.key) > 0).then(|| issues(facts.in_state(&state.key))),
                        begins(tracker, &state.key),
                        info.archived.then(|| "archived".into()),
                        Some(info.description),
                    ];
                    open(with(&state.name, more), Self::State(state.key.clone()))
                };
                tracker.states.iter().map(line).chain([open("a new state", Self::Kinds)]).collect()
            }
            Self::State(key) => facts.state(key),
            Self::Kinds => kinds(),
            Self::Labels => facts.labels(),
            Self::Label(key) => label(tracker, key),
            Self::Into(key) => {
                let name = tracker.label_name(key);
                let into = |group: &String| {
                    sure(group, Change::Labels(Some(group.clone()), None, vec![name.into()]), format!("{name} is in the label group {group}"), "It stays there")
                };
                tracker.groups().map(|(group, _)| into(group)).chain([ask("a new label group", Ask::NewGroup(key.clone()))]).collect()
            }
            Self::Group(name) => group(tracker, name),
            Self::Points => {
                let line = |one: &rules::CommonPoint| {
                    let only = one.label.as_deref().map(|key| format!("only with {}", tracker.label_name(key)));
                    open(with(&format!("{} {}", one.name(), one.text), [only]), Self::Point(one.number))
                };
                // Without labels there is nothing to choose.
                let new = if tracker.labels.is_empty() { ask("another point", Ask::NewPoint(None)) } else { open("another point", Self::Scopes) };
                tracker.common_points().map(line).chain([new]).collect()
            }
            Self::Point(number) => one_point(tracker, *number),
            Self::Scopes => {
                let only = |key: &String| ask(format!("only those with {}", tracker.label_name(key)), Ask::NewPoint(Some(tracker.label_name(key).into())));
                [ask("every issue", Ask::NewPoint(None))].into_iter().chain(tracker.labels.iter().map(only)).collect()
            }
            Self::Members => {
                let line = |name: &String| open(with(name, [(name == facts.member).then(|| "you".into())]), Self::Member(name.clone()));
                tracker.members.iter().map(line).chain([ask("another member", Ask::NewMember)]).collect()
            }
            Self::Member(name) => {
                let change = Settings { remove_members: vec![name.clone()], ..Settings::default() };
                vec![sure(
                    "no member any more",
                    Change::Settings(change),
                    format!("{name} is no member any more"),
                    "What they have done stays under their name",
                )]
            }
            Self::Rule(rule) => rule.choices(tracker),
        }
    }
}

fn colors(theme: Theme) -> &'static str {
    match theme {
        Theme::Terminal => "those of the terminal",
        Theme::Dark => "for a dark background",
        Theme::Light => "for a light background",
        Theme::None => "none",
    }
}

fn all(tracker: &Tracker) -> Vec<Choice> {
    let count = |count: usize| if count == 0 { "none".to_owned() } else { count.to_string() };
    let scaled = SCALED.iter().filter(|_| !matches!(tracker.planning.scale(), "numbers" | "off"));
    let rule = |rule: &Rule| open(format!("{}: {}", rule.name(), rule.now(tracker)), At::Rule(*rule));
    let lists = [
        open(format!("States: {}", tracker.usable_states().count()), At::States),
        open(format!("Labels: {}", count(tracker.labels.len())), At::Labels),
        open(format!("Points that every issue has to meet: {}", count(tracker.common_points().count())), At::Points),
        open(format!("Members: {}", tracker.members.len()), At::Members),
    ];
    let zone = ask(format!("A day ends in the time zone: {}", zone(tracker)), Ask::Zone);
    lists.into_iter().chain(RULES.iter().chain(scaled).map(rule)).chain([zone]).collect()
}

fn zone(tracker: &Tracker) -> &str {
    tracker.planning.zone.as_deref().unwrap_or("UTC")
}

fn point(tracker: &Tracker, number: u64) -> String {
    tracker.common_points().find(|point| point.number == number).map(|point| point.text.clone()).unwrap_or_default()
}

fn begins(tracker: &Tracker, key: &str) -> Option<String> {
    let arrivals = tracker.arrivals();
    let here = arrivals.map_or(key == state::BACKLOG, |arrivals| arrivals.state == key);
    let whose = arrivals.map(|arrivals| arrivals.from.join(" and ")).filter(|names| !names.is_empty());
    here.then(|| whose.map_or_else(|| "new issues begin here".into(), |names| format!("new issues of {names} begin here")))
}

/// Each with what it is for, because the words of the commands say that only to whoever knows them.
fn kinds() -> Vec<Choice> {
    let kinds = [
        ("ideas that nobody has planned", Category::Backlog, Actor::Nobody),
        ("new issues that a person has to sort first", Category::Backlog, Actor::Person),
        ("planned work that agents can take", Category::Unstarted, Actor::Agent),
        ("planned work that waits for a person first", Category::Unstarted, Actor::Person),
        ("begun work that waits for a person, such as a check", Category::Started, Actor::Person),
        ("begun work that waits for something else, such as a release", Category::Started, Actor::Nobody),
        ("finished work", Category::Completed, Actor::Nobody),
        ("work that is not done after all", Category::Canceled, Actor::Nobody),
    ];
    kinds.into_iter().map(|(words, category, actor)| ask(words, Ask::NewState(category, actor))).collect()
}

fn archive(archived: bool) -> LabelEdit {
    LabelEdit { archived: Some(archived), ..LabelEdit::default() }
}

fn ending(tracker: &Tracker, key: &str, name: &str) -> Choice {
    if tracker.label_info(key).is_some_and(|info| info.archived) {
        sure("use it again", Change::Label(name.into(), archive(false)), format!("{name} can be given to issues again"), "")
    } else {
        sure("archive it", Change::Label(name.into(), archive(true)), format!("{name} is archived"), "No further issue gets it. Those that have it keep it")
    }
}

fn label(tracker: &Tracker, key: &str) -> Vec<Choice> {
    let name = tracker.label_name(key);
    let info = tracker.label_info(key).cloned().unwrap_or_default();
    let by = |person: bool| Change::Label(name.into(), LabelEdit { accepted_by_person: Some(person), ..LabelEdit::default() });
    let mut choices = vec![
        ask("another name", Ask::LabelName(name.into())),
        ask(format!("what it stands for: {}", if info.description.is_empty() { "not said" } else { &info.description }), Ask::LabelText(name.into())),
        if info.accepted_by_person {
            sure("let anyone accept its issues", by(false), format!("issues with {name} can be accepted by anyone"), "")
        } else {
            sure("let only a person accept its issues", by(true), format!("issues with {name} are accepted only by a person"), "")
        },
    ];
    if !tracker.groups().any(|(_, group)| group.labels.contains(key)) {
        choices.push(open("into a label group", At::Into(key.into())));
    }
    choices.push(ending(tracker, key, name));
    choices
}

fn group(tracker: &Tracker, name: &str) -> Vec<Choice> {
    let Some((_, group)) = tracker.groups().find(|(group, _)| *group == name) else { return Vec::new() };
    let text = tracker.label_info(name).map(|info| info.description.clone()).unwrap_or_default();
    let mode = |mode| Change::Labels(Some(name.into()), Some(mode), Vec::new());
    vec![
        ask("another name", Ask::LabelName(name.into())),
        ask(format!("what it stands for: {}", if text.is_empty() { "not said" } else { &text }), Ask::LabelText(name.into())),
        if group.mode == LabelMode::Single {
            sure("an issue can have several of its labels", mode(LabelMode::Multi), format!("an issue can have several labels of {name}"), "")
        } else {
            sure("an issue has only one of its labels", mode(LabelMode::Single), format!("an issue has only one label of {name}"), "")
        },
        ending(tracker, name, name),
    ]
}

fn one_point(tracker: &Tracker, number: u64) -> Vec<Choice> {
    let numbers: Vec<u64> = tracker.common_points().map(|point| point.number).collect();
    let Some(place) = numbers.iter().position(|other| *other == number) else { return Vec::new() };
    let moved = |to: usize| {
        let mut order = numbers.clone();
        order.swap(place, to);
        Change::Points(CommonEdit { order, ..CommonEdit::default() })
    };
    let mut choices = vec![ask("other words", Ask::PointText(number))];
    if place > 0 {
        choices.push(sure("one place up", moved(place - 1), format!("P{number} stands before P{}", numbers[place - 1]), ""));
    }
    if let Some(next) = numbers.get(place + 1) {
        choices.push(sure("one place down", moved(place + 1), format!("P{number} stands behind P{next}"), ""));
    }
    let gone = Change::Points(CommonEdit { remove: vec![number], ..CommonEdit::default() });
    choices.push(sure(
        "remove it",
        gone,
        format!("no issue has to meet P{number} any more"),
        "If it is wanted again, it is a new point and every issue has to be checked for it",
    ));
    choices
}

impl Facts<'_> {
    fn in_state(&self, key: &str) -> usize {
        self.open.iter().filter(|issue| issue.state == key).count()
    }

    fn state(&self, key: &str) -> Vec<Choice> {
        let tracker = self.tracker;
        let Some(here) = tracker.state(key) else { return Vec::new() };
        let info = tracker.state_info(key).cloned().unwrap_or_default();
        let name = &here.name;
        let change = |edit| Change::State(key.into(), edit);
        let mut choices = vec![
            ask("another name", Ask::StateName(key.into())),
            ask(format!("what it stands for: {}", if info.description.is_empty() { "not said" } else { &info.description }), Ask::StateText(key.into())),
        ];
        if here.actor == Actor::Person {
            let who = if info.deciders.is_empty() { "nobody in particular".into() } else { info.deciders.join(", ") };
            choices.push(ask(format!("who decides here: {who}"), Ask::Deciders(key.into())));
        }
        if matches!(here.category, Category::Backlog | Category::Unstarted) && !info.archived {
            let now = tracker.arrivals().map_or((state::BACKLOG, [].as_slice()), |arrivals| (arrivals.state.as_str(), arrivals.from.as_slice()));
            let begin = |from: Vec<String>| change(StateEdit { arrivals: Some(from), ..StateEdit::default() });
            if now != (key, &[]) {
                choices.push(sure(
                    "new issues begin here",
                    begin(Vec::new()),
                    format!("new issues begin in {name}"),
                    "Whoever names another state still gets that",
                ));
            }
            if key != state::BACKLOG && !(now.0 == key && now.1 == ["agents"]) {
                let others = tracker.state_name(state::BACKLOG);
                choices.push(sure(
                    "new issues of agents begin here",
                    begin(vec!["agents".into()]),
                    format!("new issues of agents begin in {name}"),
                    format!("Those of people begin in {others}"),
                ));
            }
        }
        let beside: Vec<&rules::State> = tracker.states.iter().filter(|state| state.category == here.category).collect();
        let place = beside.iter().position(|state| state.key == key).unwrap_or_default();
        let after = |other: &str| change(StateEdit { after: Some(other.into()), ..StateEdit::default() });
        if place > 0 {
            let before = place.checked_sub(2).map_or("", |at| beside[at].key.as_str());
            choices.push(sure("one place up", after(before), format!("{name} stands before {}", beside[place - 1].name), ""));
        }
        if let Some(next) = beside.get(place + 1) {
            choices.push(sure("one place down", after(&next.key), format!("{name} stands behind {}", next.name), ""));
        }
        let archived = |archived| change(StateEdit { archived: Some(archived), ..StateEdit::default() });
        if info.archived {
            choices.push(sure("use it again", archived(false), format!("issues can go into {name} again"), ""));
        } else if !Tracker::is_usual_state(key) {
            let stay = match self.in_state(key) {
                0 => "Nothing is in it".to_owned(),
                count => format!("{} until somebody moves them", stay(count)),
            };
            choices.push(sure("archive it", archived(true), format!("nothing goes into {name} any more"), stay));
        }
        choices
    }

    fn labels(&self) -> Vec<Choice> {
        let tracker = self.tracker;
        let archived = |key: &str| tracker.label_info(key).is_some_and(|info| info.archived).then(|| "archived".to_owned());
        let text = |key: &str| tracker.label_info(key).map(|info| info.description.clone());
        let group = |(name, group): (&String, &rules::LabelGroup)| {
            let labels = tracker.label_names(&group.labels).into_iter().collect::<Vec<_>>().join(", ");
            let how = if group.mode == LabelMode::Single { "one of" } else { "any of" };
            open(with(name, [Some(format!("label group, {how} {labels}")), archived(name), text(name)]), At::Group(name.clone()))
        };
        let label = |key: &String| {
            let count = self.open.iter().filter(|issue| issue.labels.contains(key)).count();
            let person = tracker.label_info(key).is_some_and(|info| info.accepted_by_person).then(|| "accepted only by a person".to_owned());
            let more = [(count > 0).then(|| issues(count)), archived(key), person, text(key)];
            open(with(tracker.label_name(key), more), At::Label(key.clone()))
        };
        tracker.labels.iter().map(label).chain(tracker.groups().map(group)).chain([ask("a new label", Ask::NewLabel)]).collect()
    }
}

impl Rule {
    fn name(self) -> &'static str {
        match self {
            Self::Finish => "Finished work goes to",
            Self::Parents => "After its last sub-issue a parent",
            Self::Children => "After a parent its open sub-issues",
            Self::Exceptions => "Work with open points",
            Self::Told => "An answer told to an agent",
            Self::Milestones => "Agents take the first open milestone first",
            Self::Priorities => "Agents follow the order within a priority",
            Self::Estimates => "Estimates",
            Self::Larger => "Estimates have two larger steps",
            Self::Zero => "Estimates have 0 too",
        }
    }

    /// Each value in words, whether it holds now, and what sets it.
    fn values(self, tracker: &Tracker) -> Vec<(String, bool, Change)> {
        let (families, planning) = (&tracker.families, &tracker.planning);
        let two = |words: [&str; 2], now: bool, set: fn(bool) -> Settings| {
            [true, false].into_iter().zip(words).map(|(on, words)| (words.to_owned(), on == now, Change::Settings(set(on)))).collect()
        };
        match self {
            Self::Finish => [state::REVIEW, state::MERGING]
                .into_iter()
                .map(|key| (tracker.state_name(key).to_owned(), tracker.finish_state == key, Change::Finish(key)))
                .collect(),
            Self::Parents => two(["is closed", "stays open"], families.close_parents, |on| Settings { close_parents: Some(on), ..Settings::default() }),
            Self::Children => two(["are closed", "stay open"], families.close_children, |on| Settings { close_children: Some(on), ..Settings::default() }),
            Self::Exceptions => {
                two(["can be accepted with a reason", "cannot be accepted"], !families.strict, |on| Settings { exceptions: Some(on), ..Settings::default() })
            }
            Self::Told => {
                let words = ["counts until corrected", "does not answer a question that stops the work"];
                two(words, !tracker.answers_at_terminal, |on| Settings { told_answers: Some(on), ..Settings::default() })
            }
            Self::Milestones => two(["yes", "no"], planning.in_order, |on| Settings { in_order: Some(on), ..Settings::default() }),
            Self::Priorities => two(["yes", "no"], planning.placed, |on| Settings { placed: Some(on), ..Settings::default() }),
            Self::Larger => two(["yes", "no"], planning.larger, |on| Settings { larger: Some(on), ..Settings::default() }),
            Self::Zero => two(["yes", "no"], planning.zero, |on| Settings { zero: Some(on), ..Settings::default() }),
            Self::Estimates => {
                let words = |scale: &str| match scale {
                    "off" => "none",
                    "linear" => "1-2-3-4-5",
                    "fibonacci" => "1-2-3-5-8",
                    "exponential" => "1-2-4-8-16",
                    "shirts" => "XS to XL",
                    _ => "any number",
                };
                let set = |scale: &str| Change::Settings(Settings { estimates: Some(scale.into()), ..Settings::default() });
                SCALES.into_iter().map(|scale| (words(scale).to_owned(), planning.scale() == scale, set(scale))).collect()
            }
        }
    }

    fn now(self, tracker: &Tracker) -> String {
        self.values(tracker).into_iter().find(|(_, now, _)| *now).map(|(words, ..)| words).unwrap_or_default()
    }

    fn choices(self, tracker: &Tracker) -> Vec<Choice> {
        let now = self.now(tracker);
        let line = |(words, is_now, change): (String, bool, Change)| {
            let said = format!("{}: {words}", self.name());
            sure(if is_now { format!("{words}  as it is now") } else { words }, change, said, format!("Until now: {now}"))
        };
        self.values(tracker).into_iter().map(line).collect()
    }
}

impl Ask {
    pub fn title(&self, tracker: &Tracker) -> String {
        let state = |key: &str| tracker.state_name(key).to_owned();
        match self {
            Self::NewState(..) => "What is the new state called?".into(),
            Self::StateName(key) => format!("What is {} called?", state(key)),
            Self::StateText(key) => format!("What does {} stand for? Agents read it too", state(key)),
            Self::Deciders(key) => format!("Who decides in {}? Members with commas, in turn, or nothing", state(key)),
            Self::NewLabel => "What is the new label called?".into(),
            Self::LabelName(name) => format!("What is {name} called?"),
            Self::LabelText(name) => format!("What does {name} stand for? Agents read it too"),
            Self::NewGroup(key) => format!("What is the label group called that {} comes into?", tracker.label_name(key)),
            Self::NewPoint(None) => "What does every issue have to meet?".into(),
            Self::NewPoint(Some(label)) => format!("What does every issue with {label} have to meet?"),
            Self::PointText(number) => format!("What does P{number} say?"),
            Self::NewMember => "What is the new member called in trk?".into(),
            Self::Zone => "In which time zone does a day end? For example Europe/Berlin".into(),
        }
    }

    /// What is there to be corrected.
    pub fn present(&self, tracker: &Tracker) -> String {
        match self {
            Self::StateName(key) => tracker.state_name(key).into(),
            Self::StateText(key) => tracker.state_info(key).map(|info| info.description.clone()).unwrap_or_default(),
            Self::Deciders(key) => tracker.state_info(key).map(|info| info.deciders.join(", ")).unwrap_or_default(),
            Self::LabelName(name) => name.clone(),
            Self::LabelText(name) => {
                let key = tracker.group(name).map(|(group, _)| group.clone()).or_else(|| tracker.label(name).ok());
                key.and_then(|key| tracker.label_info(&key)).map(|info| info.description.clone()).unwrap_or_default()
            }
            Self::PointText(number) => point(tracker, *number),
            Self::Zone => zone(tracker).into(),
            Self::NewState(..) | Self::NewLabel | Self::NewGroup(_) | Self::NewPoint(_) | Self::NewMember => String::new(),
        }
    }

    /// None if nothing would change.
    pub fn goes(&self, facts: &Facts, text: &str) -> Result<Option<Go>, String> {
        let tracker = facts.tracker;
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let can_be_empty = matches!(self, Self::StateText(_) | Self::LabelText(_) | Self::Deciders(_));
        if text.is_empty() && !can_be_empty {
            return Err("It needs some words".into());
        }
        if text == self.present(tracker) {
            return Ok(None);
        }
        let taken = |what: &str, name: &str| {
            Err(if name.to_lowercase() == text.to_lowercase() {
                format!("{name} is a {what} already")
            } else {
                format!("{text} already means the {what} {name}")
            })
        };
        match self {
            Self::NewState(..) if let Some(state) = tracker.find_state(&text) => return taken("state", tracker.state_name(&state.key)),
            Self::NewLabel if let Ok(key) = tracker.label(&text) => return taken("label", tracker.label_name(&key)),
            Self::NewMember if let Some(name) = tracker.members.iter().find(|name| name.to_lowercase() == text.to_lowercase()) => return taken("member", name),
            _ => {}
        }
        let stands = |name: &str| if text.is_empty() { format!("{name} has no explanation any more") } else { format!("{name} stands for: {text}") };
        let (change, said, more) = match self {
            Self::NewState(category, actor) => {
                let edit = StateEdit { category: Some(*category), actor: Some(*actor), ..StateEdit::default() };
                let more = "What it is for cannot be changed later. It can be archived";
                (Change::State(text.clone(), edit), format!("{text} is a new state"), more.to_owned())
            }
            Self::StateName(key) => {
                let old = tracker.state_name(key);
                let edit = StateEdit { rename: Some(text.clone()), ..StateEdit::default() };
                let more = match facts.in_state(key) {
                    0 => format!("{old} still finds it"),
                    count => format!("{}, and {old} still finds it", stay(count)),
                };
                (Change::State(key.clone(), edit), format!("{old} is called {text}"), more)
            }
            Self::StateText(key) => {
                let edit = StateEdit { description: Some(text.clone()), ..StateEdit::default() };
                (Change::State(key.clone(), edit), stands(tracker.state_name(key)), String::new())
            }
            Self::Deciders(key) => {
                let names: Vec<String> = text.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
                let state = tracker.state_name(key);
                let said = match names.as_slice() {
                    [] => format!("nobody in particular decides in {state}"),
                    [one] => format!("{one} decides in {state}"),
                    several => format!("{} decide in {state} in turn", several.join(" and ")),
                };
                (Change::State(key.clone(), StateEdit { deciders: Some(names), ..StateEdit::default() }), said, String::new())
            }
            Self::NewLabel => (Change::Labels(None, None, vec![text.clone()]), format!("{text} is a new label"), String::new()),
            Self::LabelName(name) => {
                let edit = LabelEdit { rename: Some(text.clone()), ..LabelEdit::default() };
                (Change::Label(name.clone(), edit), format!("{name} is called {text}"), format!("Its issues keep it, and {name} still finds it"))
            }
            Self::LabelText(name) => {
                let edit = LabelEdit { description: Some(text.clone()), ..LabelEdit::default() };
                (Change::Label(name.clone(), edit), stands(name), String::new())
            }
            Self::NewGroup(key) => {
                let name = tracker.label_name(key);
                let change = Change::Labels(Some(text.clone()), None, vec![name.into()]);
                let said = match tracker.group(&text) {
                    Some((group, _)) => format!("{name} comes into the label group {}", tracker.label_name(group)),
                    None => format!("{text} is a new label group with {name}"),
                };
                (change, said, format!("{name} stays in it"))
            }
            Self::NewPoint(label) => {
                let who = label.as_ref().map_or_else(|| "every issue".into(), |label| format!("every issue with {label}"));
                let edit = CommonEdit { add: vec![text.clone()], label: label.clone(), ..CommonEdit::default() };
                (Change::Points(edit), format!("{who} has to meet: {text}"), "This holds for open ones too, before they are accepted".into())
            }
            Self::PointText(number) => {
                let edit = CommonEdit { replace: vec![(*number, text.clone())], ..CommonEdit::default() };
                (
                    Change::Points(edit),
                    format!("P{number} says: {text}"),
                    "It gets a new number, and what was confirmed for the old words does not count for it".into(),
                )
            }
            Self::NewMember => {
                let change = Settings { add_members: vec![text.clone()], ..Settings::default() };
                (Change::Settings(change), format!("{text} is a member"), "Work can be given to them before they have written anything".into())
            }
            Self::Zone => {
                let more = format!("Due dates and sprints follow it. Until now: {}", zone(tracker));
                (Change::Settings(Settings { zone: Some(text.clone()), ..Settings::default() }), format!("a day ends in {text}"), more)
            }
        };
        Ok(Some(Go::Sure(change, said, more)))
    }
}
