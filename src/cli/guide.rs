//! Version-matched help without opening a project (CL-36).

use super::Exit;
use clap::Args;

const GUIDES: &[(&str, &str)] = &[
    ("tour", include_str!("../../docs/walkthrough.md")),
    ("team", include_str!("../../docs/guides/team.md")),
    ("screen", include_str!("../../docs/guides/screen.md")),
    ("trackers", include_str!("../../docs/multiple-trackers.md")),
    ("plans", include_str!("../../docs/guides/plans.md")),
    ("scripts", include_str!("../../docs/scripts.md")),
    ("cookbook", include_str!("../../docs/cookbook.md")),
    ("settings", include_str!("../../docs/settings.md")),
    // Made for the repository, `instructions::text`.
    (AGENTS, ""),
];
const AGENTS: &str = "agents";

#[derive(Args)]
pub(super) struct Guide {
    /// Omit for a list of topics
    topic: Option<String>,
    /// List section IDs without the guide text
    #[arg(long, requires = "topic", conflicts_with = "section")]
    sections: bool,
    /// Read one section, e.g. trk guide cookbook --section docker
    #[arg(long, requires = "topic", value_name = "ID")]
    section: Option<String>,
    /// Only for agents: whether this file has the lines as they are now
    #[arg(long, requires = "topic", value_name = "FILE", conflicts_with_all = ["sections", "section"])]
    check: Option<String>,
}

impl Guide {
    pub(super) fn read(self) -> Result<String, Exit> {
        let Some(topic) = self.topic else {
            let mut list = String::new();
            for (name, body) in GUIDES {
                let title = if *name == AGENTS { "Lines for CLAUDE.md or AGENTS.md" } else { body.lines().next().unwrap_or_default().trim_start_matches("# ") };
                list.push_str(&format!("{name:10}{title}\n"));
            }
            return Ok(list + "trk guide TOPIC [--sections | --section ID]\nExample: trk guide cookbook --section docker");
        };
        let Some(&(_, body)) = GUIDES.iter().find(|(name, _)| *name == topic) else {
            let topics = GUIDES.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
            return Err(Exit::usage(format!("unknown guide. Choose a topic for trk guide: {topics}")));
        };
        let lines = if topic == AGENTS { super::instructions::text() } else { String::new() };
        let body = if topic == AGENTS { lines.as_str() } else { body };
        if let Some(file) = &self.check {
            return if topic == AGENTS { super::instructions::check(file) } else { Err(Exit::usage("--check goes with trk guide agents")) };
        }
        if !self.sections && self.section.is_none() {
            return Ok(body.to_owned());
        }
        let entries = sections(body);
        let names = || entries.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>();
        let Some(id) = self.section else { return Ok(names().join("\n")) };
        let Some(i) = entries.iter().position(|(name, _)| name == &id) else {
            let choices = names().join(", ");
            return Err(Exit::usage(format!("unknown section. Choose an ID for trk guide {topic} --section: {choices}")));
        };
        let end = entries.get(i + 1).map_or(body.len(), |(_, start)| *start);
        Ok(body[entries[i].1..end].to_owned())
    }
}

/// The guides use top-level ATX headings. An example can itself contain Markdown.
fn sections(body: &str) -> Vec<(String, usize)> {
    let mut entries = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut start = 0;
    for line in body.split_inclusive('\n') {
        let offset = start;
        start += line.len();
        let text = line.trim_start_matches(' ');
        if line.len() - text.len() > 3 {
            continue;
        }
        if let Some((marker, width)) = fence {
            let rest = text.trim_start_matches(marker);
            if text.len() - rest.len() >= width && rest.trim().is_empty() {
                fence = None;
            }
        } else if let Some(marker @ ('`' | '~')) = text.chars().next() {
            let width = text.len() - text.trim_start_matches(marker).len();
            if width >= 3 {
                fence = Some((marker, width));
            }
        } else if let Some(title) = text.strip_prefix("## ") {
            let id: String = title.trim().chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).collect();
            entries.push((id.to_lowercase().replace(' ', "-"), offset));
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page has every key above the tables, of a tracker, of a person and of `trk settings`, and no other.
    #[test]
    fn ai_04_the_page_of_settings_is_complete_and_invents_nothing() {
        use crate::{project, storage};
        let page = include_str!("../../docs/settings.md");
        let rows: Vec<_> = page.lines().filter_map(|line| line.strip_prefix("| `")?.split_once("` | ")).collect();
        let sorted = |mut keys: Vec<String>| {
            keys.sort();
            keys.dedup();
            keys
        };
        let listed: Vec<_> = rows.iter().map(|(key, _)| (*key).to_owned()).collect();
        let mut read: Vec<String> = project::TOP.iter().filter(|key| !["trackers", "views"].contains(key)).map(|key| (*key).into()).collect();
        read.extend(["key", "backend", "queue"].map(|key| format!("trackers.NAME.{key}")));
        read.extend(storage::settings().iter().map(|setting| format!("trackers.NAME.{}", setting.name.replace('-', "_"))));
        read.push("views.NAME".into());
        read.extend(project::PERSONAL.iter().map(|key| (*key).into()));
        let source = include_str!("../project.rs");
        read.extend(source.split('"').filter(|word| word.starts_with("TRK_") && !word.contains(' ')).map(str::to_owned));
        let program = <super::super::Arguments as clap::CommandFactory>::command();
        read.extend(program.find_subcommand("settings").unwrap().get_arguments().filter_map(|option| option.get_long()).map(|name| format!("--{name}")));
        assert_eq!(sorted(listed), sorted(read));
        let shown = |key: &str| rows.iter().find(|(name, _)| *name == key).and_then(|(_, rest)| rest.split(" | ").next()).unwrap();
        let tracker = crate::rules::Tracker::new("PAY");
        assert_eq!(shown("--close-parents"), tracker.families.close_parents.to_string());
        assert_eq!(shown("--close-children"), tracker.families.close_children.to_string());
        assert_eq!(shown("--exceptions"), (!tracker.families.strict).to_string());
        assert_eq!(shown("--estimates"), tracker.planning.scale());
        assert_eq!(shown("--time-zone"), tracker.planning.zone.as_deref().unwrap_or("UTC"));
    }

    #[test]
    fn cl_36_examples_are_never_sections() {
        let text = "# Read\n## One\n````md\n## ignore\n```\n## still inside\n````\n  ~~~\n## skip\n  ~~~\n    ## indented\n## Two words?\n";
        let entries = sections(text);
        assert_eq!(entries, [("one".into(), 7), ("two-words".into(), text.find("## Two").unwrap())]);
    }
}
