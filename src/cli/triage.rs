//! Sends incoming work where the rules of the project say, `docs/specs/triage.md`.
use super::{
    Exit, Failure, issues,
    issues::Conditions,
    issues::READ,
    session::{self, Session},
};
use crate::{
    rules::{self, Decision, Issue, Tracker},
    toml,
};
use clap::Args;
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, fmt::Write, fs, path::Path, time::Duration};

#[derive(Args)]
#[command(after_help = r#"The first rule that fits an issue decides. Example of .trk/triage.toml:
  version = 1

  [[rule]]
  name = "web"
  from = "Triage"
  if = ["--label", "web", "--not", "priority=none"]
  set = { state = "Todo", lead = "anna" }

if: --label, --any-label, --unlabeled, --not, --priority, --milestone, --project, --parent, --under, --has, --no as in trk ls.
set: state, which has to be another one, and priority, milestone, lead if there is none yet, add_labels, remove_labels.
What fits no rule waits for a person."#)]
pub struct Triage {
    /// Say what would happen, and why, without storing anything
    #[arg(long)]
    check: bool,
    /// For programs
    #[arg(long)]
    json: bool,
}

const FILE: &str = ".trk/triage.toml";
/// Properties that somebody has set. No words of a text, because whoever writes an issue must not choose its way (TG-03).
const CONDITIONS: [&str; 11] =
    ["--label", "--any-label", "--unlabeled", "--not", "--priority", "--milestone", "--project", "--parent", "--under", "--has", "--no"];
const EFFECTS: [&str; 6] = ["state", "priority", "add_labels", "remove_labels", "milestone", "lead"];
/// As many edits as one request takes.
const MOST: usize = 50;

struct Rule {
    name: String,
    from: String,
    fits: issues::List,
    set: Map<String, Value>,
}

/// Where an issue goes and why.
struct Route {
    number: u64,
    /// The states it passes, from the first to the last.
    path: Vec<String>,
    rules: Vec<String>,
    /// Rules that fit as well and come later in the file.
    also: Vec<String>,
    edit: Map<String, Value>,
}

enum Way {
    Goes(Route),
    /// A rule fits, but the issue cannot go there. A person decides.
    Stays(String),
    Unmatched,
}

/// What one look at all arrivals has found.
#[derive(Default)]
struct Found {
    routes: Vec<Route>,
    /// With the reason of each.
    stays: Vec<(u64, String)>,
    /// How many wait although no rule fits them any more.
    waiting: usize,
    /// How many have arrived for other repositories, and the name of the queue here.
    outside: Option<(usize, String)>,
}

pub fn route(args: &Triage) -> Result<String, Exit> {
    let root = session::here()?.root;
    let mut s = Session::open()?;
    // A route is a decision, so it needs what is there now, not what this clone knew half a minute ago.
    s.refresh(if args.check { READ } else { Duration::ZERO })?;
    let mut done = Vec::new();
    // Somebody may decide about one of them meanwhile. Then all are looked at again.
    for last in [false, false, true] {
        let (rules, tracker) = (read(&s, &root)?, s.tracker()?);
        let queue = s.queue(false)?;
        let found = look(&s, &tracker, &rules, queue.as_ref())?;
        let mut refused = None;
        if !args.check {
            for some in found.routes.chunks(MOST) {
                match store(&mut s, some) {
                    Ok(()) => done.extend(some.iter().map(|route| said(&tracker, route))),
                    Err(Failure::Refused(refusal)) => refused = Some(refusal),
                    Err(other) => return Err(after(&done, &tracker, other.into())),
                }
            }
        }
        match refused {
            Some(refusal) if last => return Err(after(&done, &tracker, s.refusal(refusal))),
            Some(_) => continue,
            None => {}
        }
        let routed = if args.check { found.routes.iter().map(|route| said(&tracker, route)).collect() } else { done };
        return Ok(reply(args, &tracker, &routed, &found));
    }
    unreachable!("the last look ends")
}

/// What was stored before something went wrong has happened all the same.
fn after(done: &[Value], tracker: &Tracker, mut exit: Exit) -> Exit {
    if !done.is_empty() {
        exit.reason = format!("{}the others are not routed: {}", lines(done, &Found::default(), tracker), exit.reason);
    }
    exit
}

fn store(s: &mut Session, routes: &[Route]) -> Result<(), Failure> {
    let edits = request(routes.iter().map(|route| &route.edit));
    let id = uuid::Uuid::new_v4().to_string();
    s.confirm(&id, |copy, context| rules::set_many(copy, context, &edits, true), |found| format!("{} issues routed", found.issues.len())).map(|_| ())
}

fn request<'a>(edits: impl Iterator<Item = &'a Map<String, Value>>) -> rules::Edits {
    let text = json!({"request": format!("triage-{}", uuid::Uuid::new_v4()), "edits": edits.collect::<Vec<_>>()}).to_string();
    let mut edits = rules::Edits::read(&text).expect("between 1 and 50 edits");
    edits.by_rule = true;
    edits
}

fn said(tracker: &Tracker, route: &Route) -> Value {
    let path: Vec<_> = route.path.iter().map(|key| tracker.state_name(key)).collect();
    json!({"name": tracker.name(route.number), "path": path, "rules": route.rules, "also": route.also})
}

fn reply(args: &Triage, tracker: &Tracker, routed: &[Value], found: &Found) -> String {
    if args.json {
        let Found { stays, waiting, outside, .. } = found;
        let stays: Vec<_> = stays.iter().map(|(number, why)| json!({"name": tracker.name(*number), "why": why})).collect();
        return json!({"routed": routed, "stays": stays, "waiting": waiting, "outside": outside.as_ref().map_or(0, |(count, _)| *count)}).to_string() + "\n";
    }
    let mut out = lines(routed, found, tracker);
    if out.is_empty() {
        out.push_str("nothing has arrived\n");
    } else if args.check {
        out.push_str("Nothing stored\n");
    }
    out
}

fn lines(routed: &[Value], Found { stays, waiting, outside, .. }: &Found, tracker: &Tracker) -> String {
    let words = |value: &Value, between: &str| value.as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(between);
    let mut out = String::new();
    for route in routed {
        let also = words(&route["also"], ", ");
        let also = if also.is_empty() { also } else { format!(". Later rules that fit too: {also}") };
        writeln!(out, "{} {} by {}{also}", route["name"].as_str().unwrap_or_default(), words(&route["path"], " → "), words(&route["rules"], ", ")).unwrap();
    }
    for (number, why) in stays {
        writeln!(out, "{} stays: {why}", tracker.name(*number)).unwrap();
    }
    if *waiting > 0 {
        writeln!(out, "{waiting} more wait for a person: no rule fits, or somebody has decided about them").unwrap();
    }
    if let Some((count, queue)) = outside {
        writeln!(out, "{count} more are not in the queue \"{queue}\" of this repository").unwrap();
    }
    out
}

/// What happens to everything that waits in a queue of these rules, also how many of them no rule touches.
fn look(s: &Session, tracker: &Tracker, rules: &[Rule], queue: Option<&rules::Queue>) -> Result<Found, Exit> {
    let rules = rules.iter().map(|rule| Ok((rule, Conditions::of(s, tracker, &rule.fits)?))).collect::<Result<Vec<_>, Exit>>()?;
    let mut found = Found::default();
    // What is put off waits for its time and not for a rule.
    let open = s.copy_open()?;
    let batches: BTreeSet<u64> = open.iter().filter(|issue| issue.batch).map(|issue| issue.number).collect();
    // Whoever has grouped issues has planned them, and a batch would take parts along that no rule fits.
    let single = |issue: &Issue| !issue.batch && issue.parent.is_none_or(|parent| !batches.contains(&parent));
    let scope = queue.map(|queue| queue.scope.resolve(tracker)).transpose()?;
    let mut arrived = open;
    arrived.retain(|issue| rules.iter().any(|(rule, _)| rule.from == issue.state) && issue.snoozed.is_none_or(|until| until <= s.context.now));
    // Another repository has rules of its own.
    let all = arrived.len();
    arrived.retain(|issue| scope.as_ref().is_none_or(|scope| scope.matches(issue)));
    found.outside = queue.map(|queue| (all - arrived.len(), queue.name.clone())).filter(|(count, _)| *count > 0);
    arrived.sort_by_key(|issue| issue.number);
    for issue in arrived {
        // Once decided, by a rule or a person, it is not decided again (TG-04).
        match if rules::undecided(&issue) && single(&issue) { follow(s, tracker, &rules, &issue)? } else { Way::Unmatched } {
            Way::Goes(route) => found.routes.push(route),
            Way::Stays(why) => found.stays.push((issue.number, why)),
            Way::Unmatched => found.waiting += 1,
        }
    }
    Ok(found)
}

/// Follows one issue through the queues. Each step is judged on the issue as the ones before it leave it, and no queue comes twice.
fn follow(s: &Session, tracker: &Tracker, rules: &[(&Rule, Conditions)], issue: &Issue) -> Result<Way, Exit> {
    let mut route = Route { number: issue.number, path: vec![issue.state.clone()], rules: Vec::new(), also: Vec::new(), edit: Map::new() };
    route.edit.insert("id".into(), issue.number.into());
    route.edit.insert("was".into(), json!({"revision": rules::revision(issue)}));
    let mut now = issue.clone();
    // What somebody has chosen stays. A lead whose turn it was in the queue has not been chosen.
    let turn = |lead: &String| tracker.state_info(&issue.state).is_some_and(|info| info.deciders.contains(lead));
    let chosen: Vec<_> =
        [("priority", issue.priority != 0), ("milestone", issue.milestone.is_some()), ("lead", issue.lead.as_ref().is_some_and(|lead| !turn(lead)))]
            .into_iter()
            .filter_map(|(field, given)| given.then_some(field))
            .collect();
    let mut changes = false;
    loop {
        let mut fitting = rules.iter().filter(|(rule, conditions)| rule.from == now.state && conditions.fits(&now)).map(|(rule, _)| rule);
        let Some(rule) = fitting.next() else { break };
        route.also.extend(fitting.map(|rule| rule.name.clone()));
        route.rules.push(rule.name.clone());
        join(&mut route.edit, &rule.set, &chosen);
        let found = match rules::set_many(&s.copy, &s.context, &request(std::iter::once(&route.edit)), true)? {
            Decision::Refuse(refusal) => return Ok(Way::Stays(format!("{} cannot be applied. {}", rule.name, refusal.reason.replace('\n', " ")))),
            Decision::Nothing(found) => found,
            Decision::Change(_, found) => {
                changes = true;
                found
            }
        };
        now = found.issues.into_iter().next().expect("the one that was asked for");
        let circle = route.path.contains(&now.state);
        route.path.push(now.state.clone());
        if circle {
            let path: Vec<_> = route.path.iter().map(|key| tracker.state_name(key)).collect();
            return Ok(Way::Stays(format!("{} send it in a circle, {}", route.rules.join(", "), path.join(" → "))));
        }
    }
    Ok(if changes { Way::Goes(route) } else { Way::Unmatched })
}

/// A later rule replaces what an earlier one has set, but not what somebody has chosen, and labels add up.
fn join(edit: &mut Map<String, Value>, set: &Map<String, Value>, chosen: &[&str]) {
    let names = |value: Option<&Value>| value.and_then(Value::as_array).cloned().unwrap_or_default();
    let (added, removed) = (names(set.get("add_labels")), names(set.get("remove_labels")));
    for (field, more, less) in [("add_labels", &added, &removed), ("remove_labels", &removed, &added)] {
        let mut all = names(edit.get(field));
        all.retain(|name| !less.contains(name) && !more.contains(name));
        all.extend(more.iter().cloned());
        if all.is_empty() {
            edit.remove(field)
        } else {
            edit.insert(field.into(), all.into())
        };
    }
    edit.extend(
        set.iter().filter(|(field, _)| !field.ends_with("_labels") && !chosen.contains(&field.as_str())).map(|(field, value)| (field.clone(), value.clone())),
    );
}

/// Reads all rules before the first is applied, and names every mistake at once.
fn read(s: &Session, root: &Path) -> Result<Vec<Rule>, Exit> {
    let file = root.join(FILE);
    let content = match fs::read(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(format!("this project has no {FILE}. trk triage --help shows one").into()),
        content => content.map_err(|e| format!("{FILE}: {e}"))?,
    };
    let values = toml::parse(&content).map_err(|problem| format!("{FILE}: {problem}"))?;
    let tracker = s.tracker()?;
    let mut problems = Vec::new();
    if values.get("version") != Some(&json!(1)) {
        problems.push("version must be 1".to_owned());
    }
    problems.extend(values.keys().filter(|key| !["version", "rule"].contains(&key.as_str())).map(|key| format!("unknown key {key:?}")));
    let (mut found, mut names) = (Vec::new(), BTreeSet::new());
    let given = values.get("rule").and_then(Value::as_array).cloned().unwrap_or_default();
    if given.is_empty() {
        problems.push("give at least one [[rule]]".into());
    }
    for (index, value) in given.iter().enumerate() {
        let name = value["name"].as_str().unwrap_or_default().trim().to_owned();
        let place = if name.is_empty() { format!("rule {}", index + 1) } else { format!("rule {name:?}") };
        if name.is_empty() || !names.insert(name.clone()) {
            problems.push(format!("{place}: needs a name of its own"));
        }
        match rule(s, &tracker, name, value) {
            Ok(rule) => found.push(rule),
            Err(wrong) => problems.extend(wrong.into_iter().map(|problem| format!("{place}: {problem}"))),
        }
    }
    if problems.is_empty() { Ok(found) } else { Err(format!("nothing routed. {FILE} cannot be used\n{}", problems.join("\n")).into()) }
}

fn rule(s: &Session, tracker: &Tracker, name: String, value: &Value) -> Result<Rule, Vec<String>> {
    let mut problems: Vec<String> = Vec::new();
    let keys = value.as_object().into_iter().flat_map(Map::keys);
    problems.extend(keys.filter(|key| !["name", "from", "if", "set"].contains(&key.as_str())).map(|key| format!("unknown key {key:?}")));
    let from =
        value["from"].as_str().ok_or_else(|| "from must name the state in which the work arrives".to_owned()).and_then(|from| rules::begins(tracker, from));
    let from = from.unwrap_or_else(|problem| {
        problems.push(problem);
        String::new()
    });
    let none = Vec::new();
    let words = if value["if"].is_null() { Some(Vec::new()) } else { texts(&value["if"]) };
    let words = words.unwrap_or_else(|| {
        problems.push("if must be a list of options such as [\"--label\", \"web\"]".into());
        none
    });
    let fits = conditions(s, tracker, &words).map_err(|problem| problems.push(problem)).ok();
    let set = value["set"].as_object().cloned().unwrap_or_default();
    // Moving is what makes a rule apply once. One that leaves the issue where it is would decide again each time.
    match set.get("state").and_then(Value::as_str) {
        Some(state) if rules::state_key(tracker, state).is_ok_and(|key| key == from) => problems.push("state in set must be another one than from".into()),
        None => problems.push("set must have a state to which the issue goes".into()),
        Some(_) => {}
    }
    problems.extend(effects(s, tracker, &set));
    match fits.filter(|_| problems.is_empty()) {
        Some(fits) => Ok(Rule { name, from, fits, set }),
        None => Err(problems),
    }
}

fn texts(value: &Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(|word| word.as_str().map(str::to_owned)).collect()
}

fn conditions(s: &Session, tracker: &Tracker, words: &[String]) -> Result<issues::List, String> {
    let options = words.iter().filter(|word| word.starts_with("--")).map(|word| word.split('=').next().unwrap_or_default());
    if let Some(other) = options.filter(|option| !CONDITIONS.contains(option)).collect::<Vec<_>>().first() {
        return Err(format!("{other} is no condition of a rule. Valid: {}", CONDITIONS.join(", ")));
    }
    if words.iter().any(|word| word.rsplit(['=', ',']).next().is_some_and(|name| name.trim().eq_ignore_ascii_case("me"))) {
        return Err("name the member instead of me, because the rules are the same for everybody".into());
    }
    let list = super::parsed_list(&[&["ls".to_owned()], words].concat()).map_err(|exit| exit.reason)?;
    if list.searches() {
        return Err("a rule looks at properties and not at words, because whoever writes an issue must not choose its way".into());
    }
    Conditions::of(s, tracker, &list).map_err(|exit| exit.reason)?;
    Ok(list)
}

/// Everything that a rule names has to exist before the first issue arrives.
fn effects(s: &Session, tracker: &Tracker, set: &Map<String, Value>) -> Vec<String> {
    let mut problems = Vec::new();
    for (field, value) in set {
        let single = |option: &str| value.as_str().map(|text| vec![option.to_owned(), text.to_owned()]);
        let words = match field.as_str() {
            "state" => {
                problems.extend(value.as_str().and_then(|name| rules::begins(tracker, name).err()));
                continue;
            }
            "priority" => single("--priority"),
            "milestone" => single("--milestone"),
            "lead" => single("--lead"),
            "add_labels" | "remove_labels" => texts(value).map(|labels| labels.into_iter().flat_map(|label| ["--label".to_owned(), label]).collect()),
            _ => {
                problems.push(format!("unknown field {field:?} in set. Valid: {}", EFFECTS.join(", ")));
                continue;
            }
        };
        let checked = words.ok_or_else(|| format!("{field} has the wrong form")).and_then(|words| {
            if words.get(1).is_some_and(|name| field == "lead" && name.eq_ignore_ascii_case("me")) {
                return Err("lead must be a name, because the rules are the same for everybody".into());
            }
            let list = super::parsed_list(&[&["ls".to_owned()], &words[..]].concat()).map_err(|exit| exit.reason)?;
            Conditions::of(s, tracker, &list).map(|_| ()).map_err(|exit| exit.reason)
        });
        problems.extend(checked.err());
    }
    problems
}
