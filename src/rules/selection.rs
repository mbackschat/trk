//! Label matching for discovery, atomic claims and later checks on the work actually claimed.
use super::{Actor, Issue, Rule, Run, Tracker, work::Work};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const SELECTION: &str = "label_scope";

/// A normalized request survives a restart. Matching uses the vocabulary of each revision.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelScope {
    #[default]
    Unrestricted,
    All(BTreeSet<String>),
    Any(BTreeSet<String>),
    Unlabeled,
    /// Several of these conditions at once.
    Mixed {
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        all: BTreeSet<String>,
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        any: BTreeSet<String>,
        without: BTreeSet<String>,
    },
    /// Only from this milestone. A kind of its own, so that an earlier version of trk refuses it instead of overlooking the milestone.
    Within {
        milestone: String,
        labels: Box<LabelScope>,
    },
    /// Only from this project, whatever the milestone.
    Project {
        project: String,
        labels: Box<LabelScope>,
    },
}

impl LabelScope {
    /// All of the first, at least one of the second, none of the third. A group stands for each of its labels.
    pub fn new(all: &[String], any: &[String], without: &[String], milestone: Option<&str>, project: Option<&str>) -> std::result::Result<Self, String> {
        let part = |names: &[String]| if names.is_empty() { Ok(BTreeSet::new()) } else { Self::named(names, false).map(|s| s.names().cloned().collect()) };
        let (mut all, mut any, without) = (part(all)?, part(any)?, part(without)?);
        // One alternative is a requirement.
        if any.len() == 1 {
            all.append(&mut any);
        }
        let labels = match (all.is_empty(), any.is_empty(), without.is_empty()) {
            (true, true, true) => Self::Unrestricted,
            (false, true, true) => Self::All(all),
            (true, false, true) => Self::Any(any),
            _ => Self::Mixed { all, any, without },
        };
        if let Some(project) = project.map(|name| name.trim().to_lowercase()) {
            if project.is_empty() || milestone.is_some() {
                return Err("give a project by its name, or a milestone. A milestone belongs to one project with all its issues".into());
            }
            return Ok(Self::Project { project, labels: Box::new(labels) });
        }
        let Some(milestone) = milestone.map(|name| name.trim().to_lowercase()) else { return Ok(labels) };
        if milestone.is_empty() {
            return Err("give the milestone by its number, such as M2, or by its title".into());
        }
        // One form for a number, so that "2" and "M2" are the same request. With a title behind it, both are compared at the claim.
        let number = super::milestones::named(&milestone).filter(|_| !milestone.contains(char::is_whitespace));
        Ok(Self::Within { milestone: number.map_or(milestone, |number| format!("m{number}")), labels: Box::new(labels) })
    }

    /// With the number of the milestone instead of its title, which can change while a run has this selection. Only a title of the revision
    /// at hand is right: another milestone may have had it before.
    pub fn settled(&self, tracker: &Tracker) -> std::result::Result<Self, String> {
        Ok(match self {
            Self::Within { milestone, labels } => {
                Self::Within { milestone: format!("m{}", super::milestones::milestone_number(tracker, milestone)?), labels: labels.clone() }
            }
            Self::Project { project, labels } => Self::Project { project: tracker.find_project(project)?.key.clone(), labels: labels.clone() },
            other => other.clone(),
        })
    }

    /// Whether it depends on what the titles of milestones are now.
    pub fn by_title(&self) -> bool {
        match self {
            Self::Within { milestone, .. } => milestone.contains(char::is_whitespace) || self.milestone().is_none(),
            Self::Project { .. } => true,
            _ => false,
        }
    }

    /// The key of the project, once it is settled.
    pub(super) fn project(&self) -> Option<&str> {
        match self {
            Self::Project { project, .. } => Some(project),
            _ => None,
        }
    }

    /// The number of the milestone, once it is settled.
    pub(super) fn milestone(&self) -> Option<u64> {
        match self {
            Self::Within { milestone, .. } => super::milestones::named(milestone),
            _ => None,
        }
    }

    pub fn named(names: &[String], any: bool) -> std::result::Result<Self, String> {
        let names = names.iter().map(|name| name.trim().to_lowercase()).collect::<BTreeSet<_>>();
        if names.is_empty() || names.iter().any(|name| name.is_empty() || name.contains(',')) {
            return Err("give a nonempty label name for each position".into());
        }
        Ok(if any && names.len() > 1 { Self::Any(names) } else { Self::All(names) })
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &String> {
        let sets = match self {
            Self::All(names) | Self::Any(names) => vec![names],
            Self::Mixed { all, any, without } => vec![all, any, without],
            Self::Within { labels, .. } | Self::Project { labels, .. } => return labels.names().collect::<Vec<_>>().into_iter(),
            _ => Vec::new(),
        };
        sets.into_iter().flatten().collect::<Vec<_>>().into_iter()
    }

    /// The names of which an issue must have all or one.
    fn required(&self) -> impl Iterator<Item = &String> {
        let sets = match self {
            Self::All(names) | Self::Any(names) => vec![names],
            Self::Mixed { all, any, .. } => vec![all, any],
            Self::Within { labels, .. } | Self::Project { labels, .. } => return labels.required().collect::<Vec<_>>().into_iter(),
            _ => Vec::new(),
        };
        sets.into_iter().flatten().collect::<Vec<_>>().into_iter()
    }

    pub fn restricted(&self) -> bool {
        !matches!(self, Self::Unrestricted)
    }

    pub(crate) fn canonical(&self) -> bool {
        match self {
            Self::All(names) | Self::Any(names) => {
                let input = names.iter().cloned().collect::<Vec<_>>();
                Self::named(&input, matches!(self, Self::Any(_))).as_ref() == Ok(self)
            }
            Self::Within { milestone, labels } => {
                let known = !milestone.is_empty() && *milestone == milestone.trim().to_lowercase();
                known && !matches!(**labels, Self::Within { .. } | Self::Project { .. }) && labels.canonical()
            }
            Self::Project { project, labels } => {
                let known = !project.is_empty() && *project == project.trim().to_lowercase();
                known && !matches!(**labels, Self::Within { .. } | Self::Project { .. }) && labels.canonical()
            }
            Self::Mixed { all, any, without } => {
                let list = |names: &BTreeSet<String>| names.iter().cloned().collect::<Vec<_>>();
                Self::new(&list(all), &list(any), &list(without), None, None).as_ref() == Ok(self)
            }
            _ => true,
        }
    }

    pub fn resolve(&self, tracker: &Tracker) -> std::result::Result<Resolved, String> {
        let values = |names: &BTreeSet<String>| {
            if names.is_empty() {
                return Err("give a nonempty set of labels".into());
            }
            names
                .iter()
                .map(|n| {
                    if let Some((_, g)) = tracker.group(n) {
                        return Ok(g.labels.clone());
                    }
                    tracker.label(n).map(|l| BTreeSet::from([l]))
                })
                .collect::<std::result::Result<_, String>>()
        };
        Ok(match self {
            Self::All(names) => Resolved::All(values(names)?),
            Self::Any(names) => Resolved::Any(values(names)?),
            Self::Unlabeled => Resolved::Unlabeled,
            Self::Within { milestone, labels } => {
                Resolved::Within { milestone: super::milestones::milestone_number(tracker, milestone)?, labels: Box::new(labels.resolve(tracker)?) }
            }
            Self::Project { project, labels } => {
                let key = &tracker.find_project(project)?.key;
                let milestones = tracker.milestones.iter().filter(|milestone| milestone.project.as_ref() == Some(key)).map(|milestone| milestone.number);
                Resolved::Project { project: key.clone(), milestones: milestones.collect(), labels: Box::new(labels.resolve(tracker)?) }
            }
            Self::Mixed { all, any, without } => {
                let some = |names: &BTreeSet<String>| if names.is_empty() { Ok(Vec::new()) } else { values(names) };
                Resolved::Mixed { all: some(all)?, any: some(any)?, without: some(without)? }
            }
            Self::Unrestricted => Resolved::Unrestricted,
        })
    }

    pub(super) fn record(&self, run: &mut Run) {
        if self.restricted() {
            run.other.insert(SELECTION.into(), serde_json::json!(self));
        }
    }

    pub(super) fn of(run: &Run) -> Rule<Self> {
        match run.other.get(SELECTION) {
            None => Ok(Self::Unrestricted),
            Some(value) => serde_json::from_value::<Self>(value.clone())
                .ok()
                .filter(|s| s.canonical() && s.restricted())
                .ok_or_else(|| super::damaged("the run's label selection").into()),
        }
    }
}

/// The part of a shared tracker that one repository works on. It says what this repository takes and lands. A run is not bound to it later,
/// so neither another label nor a tracker out of reach stops an agent (MR-01).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Queue {
    /// Of the view that describes it.
    pub name: String,
    pub scope: LabelScope,
}

impl Queue {
    /// Why this repository does not take an issue that somebody has named.
    pub(super) fn refusal(&self, work: &mut Work, number: u64) -> Rule<Option<String>> {
        work.load_open()?;
        let Some(outside) = self.scope.resolve(&work.tracker)?.outside(work, number)? else { return Ok(None) };
        let part = if outside == number { String::new() } else { format!(", part of {},", work.name(number)) };
        Ok(Some(format!("{}{part} is outside the queue \"{}\" of this repository. To take it here anyway, add --view none", work.name(outside), self.name)))
    }

    pub fn has(&self, tracker: &Tracker, issue: &Issue) -> std::result::Result<bool, String> {
        Ok(self.scope.resolve(tracker)?.matches(issue))
    }

    /// Of issues outside this queue, those that no repository takes as far as this one can tell. `None` if the labels of this queue are in
    /// no group: what the others take cannot be known here then.
    pub fn left<'a>(&self, tracker: &Tracker, issues: &'a [Issue]) -> Option<Left<'a>> {
        let wanted: Vec<_> = self.scope.required().filter_map(|name| tracker.label(name).ok()).collect();
        let groups: Vec<_> = tracker.groups().filter(|(_, group)| wanted.iter().any(|label| group.labels.contains(label))).collect();
        let names = groups.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(" or ");
        let ours = |issue: &&Issue| groups.iter().any(|(_, group)| wanted.iter().any(|label| group.labels.contains(label) && issue.labels.contains(label)));
        let free = |issue: &&Issue| groups.iter().all(|(_, group)| issue.labels.is_disjoint(&group.labels));
        (!groups.is_empty()).then(|| Left { groups: names, free: issues.iter().filter(free).collect(), ours: issues.iter().filter(ours).collect() })
    }
}

/// Work that no repository takes.
pub struct Left<'a> {
    /// Whose labels tell the repositories apart.
    pub groups: String,
    /// Without any label of these groups.
    pub free: Vec<&'a Issue>,
    /// With the label of this repository, but another condition of its queue keeps them out.
    pub ours: Vec<&'a Issue>,
}

/// Each requested name can stand for one or more labels. Resolve once per revision, preserving the original request in the claim.
pub enum Resolved {
    Unrestricted,
    Unlabeled,
    All(Vec<BTreeSet<String>>),
    Any(Vec<BTreeSet<String>>),
    Mixed { all: Vec<BTreeSet<String>>, any: Vec<BTreeSet<String>>, without: Vec<BTreeSet<String>> },
    Within { milestone: u64, labels: Box<Resolved> },
    Project { project: String, milestones: BTreeSet<u64>, labels: Box<Resolved> },
}

impl Resolved {
    pub fn matches(&self, issue: &Issue) -> bool {
        let assigned = |labels: &BTreeSet<String>| !issue.labels.is_disjoint(labels);
        match self {
            Self::Unrestricted => true,
            Self::Unlabeled => issue.labels.is_empty(),
            Self::All(groups) => groups.iter().all(assigned),
            Self::Any(groups) => groups.iter().any(assigned),
            Self::Mixed { all, any, without } => all.iter().all(assigned) && (any.is_empty() || any.iter().any(assigned)) && !without.iter().any(assigned),
            Self::Within { milestone, labels } => issue.milestone == Some(*milestone) && labels.matches(issue),
            Self::Project { project, milestones, labels } => {
                let inside = issue.milestone.map_or_else(|| issue.project.as_ref() == Some(project), |number| milestones.contains(&number));
                inside && labels.matches(issue)
            }
        }
    }

    /// The caller loads open records first, as for obstacle. A claim takes all unfinished parts or none (SC-02).
    pub(super) fn outside(&self, work: &mut Work, number: u64) -> Rule<Option<u64>> {
        if matches!(self, Self::Unrestricted) {
            return Ok(None);
        }
        let issue = work.issue(number)?;
        if !self.matches(issue) {
            return Ok(Some(number));
        }
        if issue.batch {
            for n in work.open_children(number) {
                if work.actor(n) == Actor::Agent && !self.matches(work.issue(n)?) {
                    return Ok(Some(n));
                }
            }
        }
        Ok(None)
    }
}
