//! The tracker as it will be once waiting notes or earlier handovers are stored, so that a rule can add to the same publication (BU-51, FM-01).
use super::{Tracker, View};
use crate::storage::{Change, Result};
use serde_json::Value;

/// Notes and handovers create and remove no issue and change no reference, identity or request. Questions about these go to the stored records, which can
/// answer them without reading every issue, also when one of them is damaged.
pub(crate) struct Overlay<'a> {
    pub view: &'a dyn View,
    /// Of waiting notes and handovers, nothing else.
    pub changes: &'a [Change],
}

impl Overlay<'_> {
    fn changed(&self, path: &str) -> Option<&Change> {
        self.changes.iter().rev().find(|c| c.path == path)
    }

    /// What was found in the stored records, with each changed issue judged by its new content.
    fn renewed(&self, mut found: Vec<Value>, fits: impl Fn(&Value) -> bool) -> Vec<Value> {
        found.retain(|i| i["number"].as_u64().is_none_or(|n| self.changed(&format!("issues/{n}")).is_none()));
        let issues = self.changes.iter().filter(|c| c.path.starts_with("issues/"));
        found.extend(issues.filter_map(|c| c.record.clone()).filter(fits));
        found
    }
}

impl View for Overlay<'_> {
    fn record(&self, path: &str) -> Result<Option<Value>> {
        self.changed(path).map_or_else(|| self.view.record(path), |change| Ok(change.record.clone()))
    }

    fn open_issues(&self) -> Result<Vec<Value>> {
        Ok(self.renewed(self.view.open_issues()?, |i| i["completed"].is_null() && i["canceled"].is_null()))
    }

    fn all_issues(&self) -> Result<Vec<Value>> {
        Ok(self.renewed(self.view.all_issues()?, |_| true))
    }

    fn with_run(&self, id: &str) -> Result<Vec<Value>> {
        Ok(self.renewed(self.view.with_run(id)?, |i| i["runs"].as_array().is_some_and(|runs| runs.iter().any(|r| r["id"] == id))))
    }

    fn children(&self, parent: u64) -> Result<Vec<Value>> {
        Ok(self.renewed(self.view.children(parent)?, |i| i["parent"] == parent))
    }

    fn with_id(&self, id: &str) -> Result<Vec<Value>> {
        Ok(self.renewed(self.view.with_id(id)?, |i| i["id"] == id))
    }

    fn highest_number(&self) -> Result<u64> {
        self.view.highest_number()
    }

    fn allocations_match(&self, tracker: &Tracker) -> Result<bool> {
        self.view.allocations_match(tracker)
    }

    fn missing_references(&self) -> Result<Vec<u64>> {
        self.view.missing_references()
    }

    fn creation_records(&self, key: &str, ids: &[String]) -> Result<Vec<Value>> {
        Ok(self.renewed(self.view.creation_records(key, ids)?, |i| {
            i["creation_plan"]["key"] == key || i["id"].as_str().is_some_and(|id| ids.iter().any(|known| known == id))
        }))
    }

    fn accepted_request(&self, request: &str) -> Result<Option<String>> {
        self.view.accepted_request(request)
    }

    fn identities_complete(&self, tracker: &Tracker) -> Result<bool> {
        self.view.identities_complete(tracker)
    }
}
