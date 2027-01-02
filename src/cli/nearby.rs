//! Where there is no tracker: which ones this project has elsewhere, and the command that connects this clone (TR-18).

use super::practice::quoted;
use crate::{
    project::{self, Project},
    storage::{self, Place},
    tracker::{called, in_use_here},
};
use serde_json::{Map, Value};
use std::{collections::BTreeMap, path::Path};

/// More would only be a list of everything that somebody has on their computer.
const SHOWN: usize = 3;

/// Only said where a command fails anyway, so that the questions to Git cost nobody else time.
pub fn no_tracker(project: &Project) -> String {
    let mut found = Vec::new();
    if storage::common_folder(&project.root).is_some() {
        found = in_other_versions(&project.root);
        found.extend(beside(project));
    }
    let mut keys = std::collections::BTreeSet::new();
    found.retain(|one| keys.insert(one.key.clone()));
    found.truncate(SHOWN);
    if found.is_empty() {
        return project.active().err().unwrap_or_default();
    }
    let lines: String = found.iter().map(|one| format!("\n  {}  # {}", one.command, one.whose)).collect();
    format!("there is no tracker here yet. If this repository belongs to one of these projects, connect this clone:{lines}\nFor a new one: trk init --key KEY")
}

struct Found {
    key: String,
    command: String,
    whose: String,
}

impl Found {
    fn new(name: &str, first: Option<Vec<String>>, settings: &Map<String, Value>, whose: String) -> Option<Self> {
        let key = settings.get("key")?.as_str()?.to_owned();
        let mut command = first.map(|words| words.iter().map(quoted).collect::<Vec<_>>().join(" ") + " && ").unwrap_or_default();
        command += &format!("trk init {name} --key {key} --existing --local");
        for (setting, value) in settings.iter().filter(|(setting, _)| *setting != "key") {
            let option = setting.replace('_', "-");
            match value {
                Value::String(text) if setting == "backend" && text == storage::BACKENDS[0] => {}
                Value::String(text) => command += &format!(" --{option} {}", quoted(text)),
                other => command += &format!(" --{option}={other}"),
            }
        }
        Some(Self { key, command, whose })
    }
}

/// The configurations that the project has elsewhere in this clone.
fn in_other_versions(root: &Path) -> Vec<Found> {
    let named = |(place, content): (String, Vec<u8>)| {
        let (name, settings) = std::str::from_utf8(&content).ok().and_then(project::named_in)?;
        Found::new(&name, None, &settings, format!("as on {place}"))
    };
    storage::other_versions(root, ".trk/config.toml").into_iter().filter_map(named).collect()
}

/// The trackers of the repositories that lie in the same folder as this one, the one that most of them use first.
fn beside(project: &Project) -> Vec<Found> {
    let parent = |clone: &Path| clone.parent().and_then(Path::parent).map(Path::to_owned);
    let data = project::data_folder();
    let clone = project.clone_folder();
    let mut uses: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for (root, worktree, settings) in in_use_here(&data) {
        let key = settings.get("key").and_then(Value::as_str).map(str::to_owned);
        if let Some(key) = key.filter(|_| root != clone && parent(&root) == parent(&clone)) {
            uses.entry(key).or_default().push((root, worktree, settings));
        }
    }
    let mut uses: Vec<_> = uses.into_iter().collect();
    uses.sort_by_key(|(_, places)| std::cmp::Reverse(places.len()));
    let way = |(key, places): (String, Vec<_>)| {
        let (root, worktree, settings): (std::path::PathBuf, std::path::PathBuf, Map<String, Value>) = places.into_iter().next()?;
        let known = Project::find(&worktree).ok()?;
        let name = known.trackers.iter().find(|(_, entry)| entry.key == key)?.0;
        let there = Place { tracker: name.clone(), directory: worktree, data: data.clone() };
        let (first, settings) = storage::reached_from(&settings, &there, &project.root)?;
        Found::new(name, first, &settings, format!("as in {}", called(&root)))
    };
    uses.into_iter().filter_map(way).take(SHOWN).collect()
}
