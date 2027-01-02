//! `trk mine` and `trk follow`, `docs/specs/mine.md`.
use super::{
    Exit, drafts,
    issues::{self, READ, current},
    overview::{for_a_person, to_decide},
    repeats,
    session::Session,
    show,
};
use crate::{
    rules::{self, Issue, Tracker},
    tracker::{Focus, Seen},
};
use clap::Args;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, time::Duration};

const VIEW: &str = "view:";

#[derive(Args)]
#[command(after_help = "Order: overdue, urgent, what most others wait for, begun, priority, then longest unchanged.")]
pub struct Mine {
    /// Print at most this many under each heading
    #[arg(long, default_value_t = 5)]
    limit: usize,
    /// What is new since then instead of since you looked last: 12h, 7d or a date
    #[arg(long, value_name = "PERIOD")]
    since: Option<String>,
    /// Ask the server first
    #[arg(long)]
    fresh: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
#[command(after_help = "Examples:\n  trk follow 17 9 --list Release\n  trk follow --view backend\n  trk follow 17 --stop")]
pub struct Follow {
    /// The issues, for example 17 9
    #[arg(value_name = "ID")]
    ids: Vec<String>,
    /// Also a view of the project. Can be repeated
    #[arg(long, value_name = "NAME")]
    view: Vec<String>,
    /// Put them at the end of this list of yours, in this order
    #[arg(long, value_name = "NAME")]
    list: Option<String>,
    /// Before all others
    #[arg(long, conflicts_with = "stop")]
    first: bool,
    /// Another name for the list
    #[arg(long, value_name = "NAME", requires = "list", conflicts_with_all = ["ids", "view", "first", "stop"])]
    rename: Option<String>,
    /// Follow these, or the whole list, no longer
    #[arg(long)]
    stop: bool,
}

impl Mine {
    pub fn run(&self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let since = self.since.as_ref().map(|text| s.since(text)).transpose()?;
        let age = s.refresh(if self.fresh { Duration::ZERO } else { READ })?;
        if self.json {
            current(&age)?;
        }
        let focus = Focus::open(&s.own, &s.context.member)?;
        let (tracker, all, mine, totals, today) = s.snapshot(|tracker| {
            let today = issues::planning::today(&s, &tracker)?;
            let totals = to_decide(&s, &tracker)?;
            Ok((tracker, s.copy_all()?, rules::mine(&s.copy, &s.context, &today)?, totals, today))
        })?;
        let known: BTreeMap<u64, &Issue> = all.iter().map(|issue| (issue.number, issue)).collect();
        let (mut out, mut object) = (age, serde_json::Map::new());
        for (key, rows) in &mine.groups {
            let title = match *key {
                "working" => "you work on",
                "assigned" => "assigned to you",
                "lead" => "you answer for",
                _ => "you have filed",
            };
            let row = |row: &rules::Concern| json!({"number": row.issue.number, "state": tracker.state_name(&row.issue.state), "title": row.issue.title, "why": row.why});
            object.insert((*key).into(), json!({"count": rows.len(), "issues": rows.iter().take(self.limit).map(row).collect::<Vec<_>>()}));
            if rows.is_empty() {
                continue;
            }
            let _ = writeln!(out, "{title}{}", if rows.len() > self.limit { format!(" ({} of {})", self.limit, rows.len()) } else { String::new() });
            for row in rows.iter().take(self.limit) {
                let why = if row.why.is_empty() { String::new() } else { format!("  ({})", row.why.join(", ")) };
                let _ = writeln!(out, "  {}{why}", show::line(&tracker, &row.issue));
            }
        }
        let told = mine.told.iter().map(|one| json!({"question": one.name, "version": one.version, "text": one.question, "answer": one.answer}));
        if !mine.told.is_empty() {
            object.insert("told".into(), told.collect());
            let _ = writeln!(out, "you said, as an agent has recorded it (trk answer {} --confirm {}, or --revise)", mine.told[0].name, mine.told[0].version);
        }
        for one in mine.told.iter().take(self.limit) {
            let _ = writeln!(out, "  {} v{} {} — {}", one.name, one.version, one.question, one.answer);
        }
        let (mut seen, mut followed, mut list) = (Vec::new(), Vec::new(), None);
        for item in focus.list()? {
            if list.as_ref() != Some(&item.list) {
                let _ = writeln!(out, "{}", if item.list.is_empty() { "you follow".into() } else { format!("you follow: {}", item.list) });
                list = Some(item.list.clone());
            }
            if let Some(view) = item.what.strip_prefix(VIEW) {
                let count = issues::count_view(view).unwrap_or_else(|why| format!("cannot be shown: {}", why.reason));
                // How old everything here is stands at the top.
                let count = count.lines().last().unwrap_or_default();
                let _ = writeln!(out, "  view {view}: {}", count.trim_end());
                followed.push(json!({"list": item.list, "view": view, "count": count.trim_end()}));
                continue;
            }
            let number: u64 = item.what.parse().unwrap_or_default();
            let Some(issue) = known.get(&number) else {
                let _ = writeln!(out, "  {} cannot be found", tracker.name(number));
                followed.push(json!({"list": item.list, "number": number, "state": Value::Null}));
                continue;
            };
            let waits = mine.waiting.contains(&number);
            let mut news = rules::news(issue, since.map_or(item.read, rules::Read::Since), &s.context);
            if item.waiting && !waits && issue.is_open() {
                news.push("no longer blocked".into());
            }
            let new = if news.is_empty() { String::new() } else { format!("  (new: {})", news.join(", ")) };
            let _ = writeln!(out, "  {}{new}", show::line(&tracker, issue));
            followed.push(json!({"list": item.list, "number": number, "state": tracker.state_name(&issue.state), "title": issue.title, "new": news}));
            seen.push(Seen { what: item.what, events: length(&issue.history), comments: length(&issue.comments), waiting: waits });
        }
        object.insert("followed".into(), json!(followed));
        let recent: Vec<_> = mine.recent.iter().take(self.limit).collect();
        object.insert("recent".into(), recent.iter().map(|i| json!({"number": i.number, "state": tracker.state_name(&i.state)})).collect());
        if !recent.is_empty() {
            let names: Vec<_> = recent.iter().map(|i| format!("{} {}", tracker.name(i.number), tracker.state_name(&i.state))).collect();
            let _ = writeln!(out, "you changed last: {}", names.join(", "));
        }
        // Only a person has read it then. What an agent looks up for them stays new.
        if s.context.agent.is_none() && !self.json {
            focus.looked(&seen)?;
        }
        if self.json {
            if totals.all() > 0 {
                object.insert("waits_for_person".into(), json!(totals.all()));
            }
            return Ok(Value::Object(object).to_string());
        }
        out += &for_a_person(&totals);
        out += &repeats::hint(&s, &tracker, &today)?;
        out += &drafts::hint(&s);
        Ok(if out.is_empty() { "nothing is yours yet. trk ls lists the open issues, and trk follow ID keeps one in view\n".into() } else { out })
    }
}

impl Follow {
    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let focus = Focus::open(&s.own, &s.context.member)?;
        let list = self.list.as_deref().map(str::trim);
        if [list, self.rename.as_deref().map(str::trim)].into_iter().flatten().any(|name| name.is_empty() || name.contains(['\n', '\r'])) {
            return Err(Exit::usage("a list needs a name of one line"));
        }
        if let (Some(list), Some(to)) = (list, &self.rename) {
            return match focus.rename(list, to.trim())? {
                0 => Err(format!("you have no list {list:?}. See trk mine").into()),
                n => Ok(format!("{} has {n} entries. Nobody else sees them\n", to.trim())),
            };
        }
        if self.ids.is_empty() && self.view.is_empty() && !(self.stop && list.is_some()) {
            return Err(Exit::usage("name issues or --view NAME. trk mine shows what you follow"));
        }
        let mut items: Vec<Seen> = Vec::new();
        for id in &self.ids {
            let number = s.number(id)?;
            // One that has gone can still be taken off.
            if !self.stop {
                s.refresh_for(&[number], false)?;
                s.issue(number)?;
            }
            let mut item = Seen { what: number.to_string(), events: 0, comments: 0, waiting: false };
            if let Some(issue) = s.known(number)? {
                let open = |n: &u64| s.known(*n).ok().flatten().is_some_and(|other| other.is_open());
                (item.events, item.comments, item.waiting) = (length(&issue.history), length(&issue.comments), issue.blocked_by.iter().any(open));
            }
            items.push(item);
        }
        for view in &self.view {
            if !self.stop {
                issues::count_view(view)?;
            }
            items.push(Seen { what: format!("{VIEW}{view}"), events: 0, comments: 0, waiting: false });
        }
        if self.stop {
            let gone = focus.stop(&items.into_iter().map(|item| item.what).collect::<Vec<_>>(), list)?;
            return Ok(format!("{gone} no longer followed\n"));
        }
        focus.follow(&items, list, self.first)?;
        let names = |tracker: &Tracker| {
            let name = |what: &String| what.strip_prefix(VIEW).map_or_else(|| tracker.name(what.parse().unwrap_or_default()), |view| format!("view {view}"));
            items.iter().map(|item| &item.what).map(name).collect::<Vec<_>>().join(", ")
        };
        let place = list.map(|name| format!(" in {name}")).unwrap_or_default();
        Ok(format!("you follow {}{place}. trk mine shows what is new. Nobody else sees this\n", names(&s.tracker()?)))
    }
}

fn length<T>(list: &[T]) -> u32 {
    u32::try_from(list.len()).unwrap_or(u32::MAX)
}

/// The issues for `trk ls --followed`.
pub(super) fn followed(s: &Session) -> Result<Vec<u64>, Exit> {
    Ok(Focus::open(&s.own, &s.context.member)?.list()?.iter().filter_map(|item| item.what.parse().ok()).collect())
}
