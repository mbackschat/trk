//! `trk repeat`, `docs/specs/creation.md#issues-that-come-again`.
use super::{
    Exit,
    issues::{READ, current, planning::today},
    session::Session,
};
use crate::rules::{self, Again, Issue, Repeat, RepeatEdit, Standing, Tracker};
use clap::Args;
use serde_json::json;

#[derive(Args)]
#[command(after_help = r#"Examples:
  trk repeat 17 --every week --due 2027-01-15    PAY-17 is the first one, due on that Friday
  trk new "Update dependencies" --state todo --every month --due 2027-01-31
  trk repeat                                     what repeats, and what comes next
  trk repeat R1 --like 23                        the next ones are like PAY-23 is now
  trk repeat R1 --end                            no more of them

trk next creates what is due. For people alone, run trk repeat --create once a day."#)]
pub struct Repeats {
    /// An issue that is to come again, or R1 for a repeat
    which: Option<String>,
    /// day, weekday, week, month or year, or a number of them such as "2 weeks"
    #[arg(long, value_name = "INTERVAL", requires = "which")]
    every: Option<String>,
    /// When the issue is due, or the next one of a repeat. The others are counted from there
    #[arg(long, value_name = "DATE", requires = "which")]
    due: Option<String>,
    /// Give the next ones the texts, labels and sub-issues that this issue has now
    #[arg(long, value_name = "ID", requires = "which")]
    like: Option<String>,
    /// Create no more. Issues that exist stay
    #[arg(long, requires = "which", conflicts_with_all = ["every", "due", "like"])]
    end: bool,
    /// Create the issues that are due and say which. At most one for each repeat, however often it runs
    #[arg(long, conflicts_with_all = ["which", "json", "all"])]
    create: bool,
    /// Also those that have ended
    #[arg(long)]
    all: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

impl Repeats {
    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        if self.create {
            s.refresh(READ)?;
            let (made, failed) = create(&mut s)?;
            let tracker = s.tracker()?;
            let line = |one: &Again| format!("{} from {}\n", super::show::line(&tracker, &one.issue), one.key);
            let out = made.iter().map(line).chain(failed.iter().map(|why| format!("{why}\n"))).collect::<String>();
            return if failed.is_empty() { Ok(if out.is_empty() { "nothing is due\n".into() } else { out }) } else { Err(out.into()) };
        }
        let changes = self.every.is_some() || self.due.is_some() || self.like.is_some() || self.end;
        let is_key = |text: &String| text.strip_prefix(['R', 'r']).is_some_and(|digits| digits.parse::<u64>().is_ok());
        if let Some(which) = self.which.as_ref().filter(|_| changes) {
            let (tracker, key) = if is_key(which) {
                let edit = RepeatEdit { every: self.every, due: self.due, like: self.like.map(|id| s.number(&id)).transpose()?, end: self.end };
                (s.change(|copy, context| rules::change_repeat(copy, context, which, &edit), |_| format!("{which} changed"))?, which.to_uppercase())
            } else {
                let Some(every) = self.every else { return Err(Exit::usage(format!("say how often: trk repeat {which} --every week"))) };
                if self.like.is_some() {
                    return Err(Exit::usage("--like changes a repeat such as R1. A new one is like its issue"));
                }
                let number = s.number(which)?;
                let name = s.issue_name(number);
                s.change(|copy, context| rules::start_repeat(copy, context, number, &every, self.due.as_deref()), |_| format!("{name} repeated"))?
            };
            return line(&s, &tracker, tracker.repeat(&key)?, &today(&s, &tracker)?);
        }
        let age = s.refresh(READ)?;
        let tracker = s.tracker()?;
        let one = match &self.which {
            Some(which) if is_key(which) => Some(tracker.repeat(which)?.key.clone()),
            Some(which) => {
                let number = s.number(which)?;
                let key = s.issue(number)?.repeat;
                Some(key.ok_or_else(|| Exit::usage(format!("{} does not repeat. Say how often: trk repeat {which} --every week", s.issue_name(number))))?)
            }
            None => None,
        };
        let shown: Vec<&Repeat> =
            tracker.repeats.iter().filter(|repeat| one.as_ref().map_or(self.all || repeat.ended.is_none(), |key| *key == repeat.key)).collect();
        if self.json {
            current(&age)?;
            let today = today(&s, &tracker)?;
            let object = |repeat: &&Repeat| {
                let next = match standing(&s, repeat, &today)?.1? {
                    Standing::Ended => None,
                    Standing::Open { next } | Standing::Early { next, .. } | Standing::Due { next, .. } => Some(next),
                };
                Ok(
                    json!({"key": repeat.key, "every": repeat.every, "issue": repeat.issue, "due": repeat.last, "next": next, "batch": repeat.batch, "definition": repeat.template}),
                )
            };
            return Ok(serde_json::Value::Array(shown.iter().map(object).collect::<Result<_, Exit>>()?).to_string());
        }
        if shown.is_empty() {
            return Ok(age + "nothing repeats. Let an issue come again: trk repeat ID --every week --due DATE\n");
        }
        let today = today(&s, &tracker)?;
        let mut out = age;
        for repeat in &shown {
            out += &line(&s, &tracker, repeat, &today)?;
        }
        if one.is_some() {
            let batch = if shown[0].batch { "as a batch " } else { "" };
            out += &format!("the next ones begin {batch}with {}\n", serde_json::to_string(&shown[0].template).expect("only texts and numbers"));
        }
        Ok(out)
    }
}

/// The last issue, and what the repeat waits for.
fn standing(s: &Session, repeat: &Repeat, today: &str) -> Result<(Option<Issue>, Result<Standing, String>), Exit> {
    let issue = repeat.issue.map(|number| rules::original(number, |number| s.known(number))).transpose()?.flatten();
    let open = issue.as_ref().is_some_and(Issue::is_open);
    Ok((issue, repeat.standing(open, today)))
}

fn line(s: &Session, tracker: &Tracker, repeat: &Repeat, today: &str) -> Result<String, Exit> {
    let (issue, standing) = standing(s, repeat, today)?;
    let title = &repeat.template.title();
    let last = issue.map(|issue| format!("{} {}", tracker.name(issue.number), tracker.state_name(&issue.state)));
    let due = repeat.last.as_ref().map(|date| rules::distance(date, true, today)).unwrap_or_default();
    let what = match standing {
        Err(why) => why,
        Ok(Standing::Ended) => "ended".into(),
        Ok(Standing::Open { next }) => format!("{} {due}. The next one is due {next} and waits until this one is closed", last.unwrap_or_default()),
        Ok(Standing::Early { from, next }) => format!("{}. The next one comes on {from}, due {next}", last.unwrap_or_else(|| "the last one is gone".into())),
        Ok(Standing::Due { next, .. }) => format!("the next one is due {next}. trk next creates it, or trk repeat --create"),
    };
    Ok(format!("{} every {}  {title}: {what}\n", repeat.key, repeat.every))
}

/// Creates what is due by the day of the tracker, and says which repeats could not. Without anything due it costs no publication.
pub(super) fn create(s: &mut Session) -> Result<(Vec<Again>, Vec<String>), Exit> {
    if s.tracker().is_err() {
        // The first command in a new clone.
        s.copy.sync(&*s.backend)?;
    }
    let tracker = s.tracker()?;
    // No place on earth is further ahead than 14 hours. Asking for the exact day can take a process.
    let latest = rules::Time(s.context.now.0 + 14 * 3600).to_string()[..10].to_owned();
    if !tracker.may_repeat(&latest) {
        return Ok((Vec::new(), Vec::new()));
    }
    let today = today(s, &tracker)?;
    let due = |s: &Session| -> Result<Vec<String>, Exit> {
        let mut keys = Vec::new();
        for repeat in &tracker.repeats {
            // One that is damaged is tried, so that somebody hears of it.
            if !matches!(standing(s, repeat, &today)?.1, Ok(Standing::Ended | Standing::Open { .. } | Standing::Early { .. })) {
                keys.push(repeat.key.clone());
            }
        }
        Ok(keys)
    };
    let keys = due(s)?;
    if keys.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let words = |made: &Vec<Again>| made.iter().map(|one| format!("{} again", one.key)).collect::<Vec<_>>().join(", ");
    if keys.len() > 1
        && let Ok(made) = s.change(|copy, context| rules::create_due(copy, context, &today, None), words)
    {
        return Ok((made, Vec::new()));
    }
    // One that is refused must not hold up the others.
    let (mut made, mut failed) = (Vec::new(), Vec::new());
    for key in keys {
        match s.change(|copy, context| rules::create_due(copy, context, &today, Some(&key)), words) {
            Ok(one) => made.extend(one),
            Err(why) => failed.push(format!("{key} could not create its issue: {}", Exit::from(why).reason)),
        }
    }
    Ok((made, failed))
}

/// For people, who may look without an agent that claims anything.
pub(super) fn hint(s: &Session, tracker: &Tracker, today: &str) -> Result<String, Exit> {
    let mut due = Vec::new();
    for repeat in &tracker.repeats {
        if matches!(standing(s, repeat, today)?.1, Ok(Standing::Due { .. })) {
            due.push(format!("{} {}", repeat.key, repeat.template.title()));
        }
    }
    Ok(if due.is_empty() { String::new() } else { format!("due again: {}. Create: trk repeat --create\n", due.join(", ")) })
}
