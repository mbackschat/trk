//! IDs refer to `docs/specs/issues.md` and `docs/specs/batches.md`. No storage takes part: the state is a map, the clock a number.

use serde_json::{Value, json};
use std::collections::BTreeMap;
use trk::{
    rules::{
        self, Claimed, Context, Decision, Description, Edit, End, Found, Handover, Issue, New, Note, NoteInput, RunRef, Time, Tracker, View, Waiting, Which,
        state,
    },
    storage::{Change, Result},
};

const START: Time = Time(1_800_000_000);

pub(super) struct Board {
    pub(super) records: BTreeMap<String, Value>,
    pub(super) now: Time,
    /// Pending notes, as the program keeps them on the machine.
    waiting: Vec<Waiting>,
}

/// FM-01/02. A complete example must still describe the writer, including omitted fields.
pub(super) fn format_example() -> Value {
    let source = include_str!("../../docs/specs/format.md");
    serde_json::from_str(source.split_once("```json\n").unwrap().1.split_once("\n```").unwrap().0).unwrap()
}

#[test]
fn fm_01_fm_02_the_current_format_example_is_a_real_pair_of_records() {
    let example = format_example();
    let mut board = Board::new();
    board.records.get_mut("tracker").unwrap()["members"] = json!(["anna"]);
    board
        .create(New {
            id: "00000000-0000-4000-8000-000000000001".into(),
            title: "Show currency".into(),
            edit: Edit {
                state: Some("todo".into()),
                priority: Some(2),
                criteria: Some(vec!["EUR is visible".into()]),
                add_labels: vec!["UI".into()],
                ..Edit::default()
            },
            ..New::default()
        })
        .unwrap();
    assert_eq!(example, json!(board.records), "{}", json!(board.records));
    let issue = &example["issues/1"];
    let (md, remaining) = trk::document::write(issue).unwrap();
    assert_eq!(trk::document::join(&md, remaining), Some(issue.clone()));
    let mut incompatible = example["tracker"].clone();
    assert!(rules::settings(incompatible.clone()).is_ok());
    incompatible["policy"]["unknown"] = json!(true);
    assert!(rules::settings(incompatible).is_err());
}
impl View for Board {
    fn record(&self, path: &str) -> Result<Option<Value>> {
        Ok(self.records.get(path).cloned())
    }
    fn all_issues(&self) -> Result<Vec<Value>> {
        Ok(self.issues(|_| true))
    }

    fn open_issues(&self) -> Result<Vec<Value>> {
        Ok(self.issues(|i| i["completed"].is_null() && i["canceled"].is_null()))
    }
    fn children(&self, parent: u64) -> Result<Vec<Value>> {
        Ok(self.issues(|i| i["parent"] == parent))
    }
    fn with_id(&self, id: &str) -> Result<Vec<Value>> {
        Ok(self.issues(|i| i["id"] == id))
    }
}

impl Board {
    pub(super) fn new() -> Self {
        let mut tracker = Tracker::new("PAY");
        tracker.labels = ["Backend".to_owned(), "UI".to_owned()].into();
        Self { records: BTreeMap::from([("tracker".into(), json!(tracker))]), now: START, waiting: vec![] }
    }

    fn issues(&self, keep: impl Fn(&Value) -> bool) -> Vec<Value> {
        self.records.iter().filter(|(p, r)| p.starts_with("issues/") && keep(r)).map(|(_, r)| r.clone()).collect()
    }

    /// Stores a decision like a backend would, and checks that repeating the same command afterwards changes nothing more.
    pub(super) fn apply<T: std::fmt::Debug>(&mut self, command: impl Fn(&dyn View) -> Result<Decision<T>>) -> std::result::Result<T, String> {
        let result = match command(self).unwrap() {
            Decision::Change(changes, result) => {
                for Change { path, record } in changes {
                    self.records.insert(path, record.unwrap());
                }
                // RP-06
                let repair = rules::repair(&self.records, &self.who("doctor"), &rules::Traces::default()).unwrap();
                assert!(matches!(&repair, Decision::Nothing(found) if *found == Found::default()), "{repair:?}");
                match command(self).unwrap() {
                    Decision::Change(changes, _) => panic!("repeating changed something again: {changes:?}"),
                    Decision::Refuse(reason) => panic!("repeating was refused: {reason}"),
                    Decision::Nothing(_) => {}
                }
                result
            }
            Decision::Nothing(result) => result,
            Decision::Refuse(refusal) => return Err(refusal.reason),
        };
        self.now = self.now.plus(60);
        Ok(result)
    }

    pub(super) fn who(&self, member: &str) -> Context {
        Context { now: self.now, member: member.into(), agent: None, machine: format!("{member}s-mac"), used: Default::default() }
    }

    fn create(&mut self, new: New) -> std::result::Result<u64, String> {
        let context = self.who("anna");
        self.apply(|v| rules::create(v, &context, &new)).map(|i| i.number)
    }

    /// An issue in Todo.
    fn todo(&mut self, title: &str) -> u64 {
        self.with(title, Edit::default())
    }

    pub(super) fn with(&mut self, title: &str, edit: Edit) -> u64 {
        let id = uuid::Uuid::new_v4().to_string();
        self.create(New { id, title: title.into(), edit: Edit { state: edit.state.clone().or(Some("todo".into())), ..edit }, ..New::default() }).unwrap()
    }

    /// A batch in Todo with this many sub-issues in Todo.
    fn batch(&mut self, count: usize) -> (u64, Vec<u64>) {
        let children: Vec<_> = (0..count).map(|i| self.todo(&format!("part {i}"))).collect();
        let edit = Edit { state: Some("todo".into()), ..Edit::default() };
        let id = uuid::Uuid::new_v4().to_string();
        (self.create(New { id, title: "batch".into(), children: children.clone(), batch: true, from: None, every: None, edit }).unwrap(), children)
    }

    pub(super) fn edit(&mut self, number: u64, edit: Edit) -> std::result::Result<Issue, String> {
        let context = self.who("anna");
        self.apply(|v| rules::edit(v, &context, number, &edit))
    }

    pub(super) fn state(&mut self, number: u64, state: &str) -> std::result::Result<Issue, String> {
        self.edit(number, Edit { state: Some(state.into()), ..Edit::default() })
    }

    fn claim(&mut self, member: &str, which: Which, run: &str) -> std::result::Result<Option<Claimed>, String> {
        let context = self.who(member);
        self.apply(|v| rules::claim(v, &context, which.clone(), run, None))
    }

    pub(super) fn take(&mut self, number: u64, run: &str) -> RunRef {
        assert_eq!(self.claim("anna", Which::Number(number), run).unwrap().unwrap().issue.number, number);
        RunRef { id: run.into(), issue: number }
    }

    fn note(&mut self, run: &RunRef, input: NoteInput) -> std::result::Result<Issue, String> {
        let (context, waiting) = (self.who("anna"), self.waiting.clone());
        let (note, issue) = self.apply(|v| rules::note(v, &context, run, &waiting, &input))?;
        self.waiting.push(Waiting { number: self.now.0, note });
        Ok(issue)
    }

    fn share(&mut self, run: &RunRef) -> std::result::Result<(), String> {
        let (context, waiting) = (self.who("anna"), self.waiting.clone());
        self.apply(|v| rules::share(v, &context, run, &waiting))
    }

    fn finish(&mut self, run: &RunRef, numbers: &[u64]) -> std::result::Result<Vec<Issue>, String> {
        let (context, waiting) = (self.who("anna"), self.waiting.clone());
        let descriptions = numbers
            .iter()
            .chain([&run.issue])
            .filter_map(|n| {
                let issue = self.records.get(&format!("issues/{n}"))?;
                Some((*n, issue["description"].as_str().unwrap_or_default().into()))
            })
            .collect();
        let handover = Handover {
            files: &rules::NO_FILES,
            summary: "summary",
            met: &[],
            seen: &BTreeMap::new(),
            descriptions: &descriptions,
            answers: &BTreeMap::new(),
            checking: false,
            pr: None,
        };
        self.apply(|v| rules::finish(v, &context, run, &waiting, numbers, handover))
    }

    fn stuck(&mut self, run: &RunRef, number: u64) -> std::result::Result<Issue, String> {
        let (context, waiting) = (self.who("anna"), self.waiting.clone());
        self.apply(|v| rules::stuck(v, &context, run, &waiting, number, "which currency?")).map(|left| left[0].clone())
    }

    /// Whether this run can still hand its issue over.
    pub(super) fn finish_in(&mut self, run: &RunRef, number: u64) -> bool {
        self.finish(run, &[number]).is_ok()
    }

    pub(super) fn claim_as(&mut self, member: &str, which: Which) -> Option<u64> {
        self.claim(member, which, "other").unwrap().map(|claimed| claimed.issue.number)
    }

    pub(super) fn get(&self, number: u64) -> Issue {
        serde_json::from_value(self.records[&format!("issues/{number}")].clone()).unwrap()
    }

    pub(super) fn tracker(&self) -> Tracker {
        serde_json::from_value(self.records["tracker"].clone()).unwrap()
    }

    pub(super) fn all(&self) -> Vec<Issue> {
        self.issues(|_| true).into_iter().map(|i| serde_json::from_value(i).unwrap()).collect()
    }

    pub(super) fn ready(&mut self) -> Vec<u64> {
        let context = self.who("anna");
        self.apply(|v| rules::ready(v, &context)).unwrap().iter().map(|i| i.number).collect()
    }
}

fn text(note: &str, issue: u64) -> NoteInput {
    NoteInput { issue, text: Some(note.into()), ..NoteInput::default() }
}

#[track_caller]
fn refused<T: std::fmt::Debug>(result: std::result::Result<T, String>, parts: &[&str]) {
    let reason = result.expect_err("should be refused");
    for part in parts {
        assert!(reason.contains(part), "\"{part}\" is missing in: {reason}");
    }
}

#[test]
fn times_are_written_as_utc_and_read_back() {
    for (seconds, text) in [
        (0, "1970-01-01T00:00:00Z"),
        (951_782_400, "2000-02-29T00:00:00Z"),
        (1_709_251_199, "2024-02-29T23:59:59Z"),
        (1_798_761_599, "2026-12-31T23:59:59Z"),
        (4_107_542_400, "2100-03-01T00:00:00Z"),
    ] {
        assert_eq!(Time(seconds).to_string(), text);
        assert_eq!(text.parse(), Ok(Time(seconds)));
    }
    for wrong in ["2026-02-30T00:00:00Z", "2026-12-27", "2026-12-27T19:20:00+01:00", "2026-13-01T00:00:00Z", ""] {
        assert!(wrong.parse::<Time>().is_err(), "{wrong}");
    }
}

#[test]
fn is_01_rp_13_creation_cannot_store_an_identity_that_repair_would_replace() {
    let mut board = Board::new();
    let context = board.who("anna");
    for id in ["invalid", "imported-1", "repaired-1", "00000000-0000-0000-0000-000000000000"] {
        let proposed = New { id: id.into(), title: "Refund".into(), ..New::default() };
        assert!(matches!(rules::create(&board, &context, &proposed), Ok(Decision::Refuse(_))), "{id}");
    }
    assert_eq!(board.todo("Valid"), 1);
}

#[test]
fn is_01_a_blank_title_uses_no_number() {
    let mut board = Board::new();
    let id = uuid::Uuid::new_v4().to_string();
    refused(board.create(New { id: uuid::Uuid::new_v4().to_string(), title: " \n ".into(), ..New::default() }), &["title"]);
    assert_eq!(board.create(New { id: id.clone(), title: " First \n line ".into(), ..New::default() }), Ok(1));
    let issue = board.get(1);
    assert_eq!((issue.title.as_str(), issue.state.as_str()), ("First line", "backlog"));
    assert_eq!(board.create(New { id, title: "again".into(), ..New::default() }), Ok(1), "the same ID is the same issue");
    assert_eq!(board.todo("second"), 2);
}

#[test]
fn is_03_a_second_claim_is_told_who_holds_the_issue() {
    let mut board = Board::new();
    let (one, two) = (board.todo("one"), board.todo("two"));
    let run = board.take(one, "r1");
    refused(board.claim("ben", Which::Number(one), "r2"), &["PAY-1", "anna", "annas-mac"]);
    assert_eq!(board.claim("ben", Which::Next, "r2").unwrap().unwrap().issue.number, two);
    assert_eq!(board.claim("carl", Which::Next, "r3").unwrap(), None);
    assert_eq!(board.claim("anna", Which::Next, "r1").unwrap().unwrap().issue.number, one, "the same run keeps its issue");
    let issue = board.get(one);
    assert_eq!((issue.state.as_str(), issue.assignee.as_deref()), (state::IN_PROGRESS, Some("anna")));
    board.finish(&run, &[]).unwrap();
    refused(board.claim("anna", Which::Next, "r1"), &["has ended"]);
}

#[test]
fn is_04_instants_follow_the_state() {
    let mut board = Board::new();
    let n = board.todo("one");
    let claimed_at = board.now;
    let run = board.take(n, "r1");
    board.finish(&run, &[]).unwrap();
    let issue = board.get(n);
    assert_eq!((issue.state.as_str(), issue.started, issue.completed), (state::REVIEW, Some(claimed_at), None));
    let done_at = board.now;
    board.state(n, "Done").unwrap();
    let issue = board.get(n);
    assert_eq!((issue.started, issue.completed, issue.updated), (Some(claimed_at), Some(done_at), done_at));
    board.state(n, "todo").unwrap();
    let issue = board.get(n);
    assert_eq!((issue.started, issue.completed, issue.is_open()), (None, None, true));
    let states: Vec<_> = issue.history.iter().filter(|e| e.field == "state").map(|e| e.to.as_str().unwrap()).collect();
    assert_eq!(states, ["in-progress", "review", "done", "todo"]);
}

#[test]
fn is_05_blockers_hold_back_until_closed() {
    let mut board = Board::new();
    let first = board.todo("first");
    let second = board.with("second", Edit { blocked_by: vec![first], priority: Some(1), ..Edit::default() });
    let third = board.with("third", Edit { blocks: vec![first], state: Some("backlog".into()), ..Edit::default() });
    assert_eq!(board.ready(), [0u64; 0]);
    refused(board.claim("anna", Which::Number(second), "r"), &["PAY-2 is blocked by PAY-1"]);
    refused(board.edit(third, Edit { blocked_by: vec![second], ..Edit::default() }), &["PAY-3 → PAY-2 → PAY-1 → PAY-3"]);
    refused(board.edit(first, Edit { blocks: vec![third], ..Edit::default() }), &["wait for each other"]);
    refused(board.edit(first, Edit { blocked_by: vec![first], ..Edit::default() }), &["itself"]);
    refused(board.edit(first, Edit { blocked_by: vec![77], ..Edit::default() }), &["PAY-77 does not exist"]);
    for (closing, ready) in [("canceled", first), ("done", second)] {
        let blocker = if closing == "canceled" { third } else { first };
        board.state(blocker, closing).unwrap();
        assert_eq!(board.ready(), [ready]);
    }
    // While the third is closed, the relation is harmless. Reopening would close the loop.
    board.edit(third, Edit { blocked_by: vec![second], ..Edit::default() }).unwrap();
    board.state(first, "todo").unwrap();
    refused(board.state(third, "todo"), &["wait for each other"]);
}

#[test]
fn a_loop_through_a_parent_or_a_batch_is_found() {
    let mut board = Board::new();
    let (batch, parts) = board.batch(2);
    let outside = board.with("outside", Edit { blocked_by: vec![batch], ..Edit::default() });
    refused(board.edit(parts[1], Edit { blocked_by: vec![outside], ..Edit::default() }), &["PAY-3", "PAY-4"]);
    refused(board.edit(parts[1], Edit { blocked_by: vec![batch], ..Edit::default() }), &["parent and sub-issue"]);
    board.edit(parts[1], Edit { blocked_by: vec![parts[0]], ..Edit::default() }).unwrap();
    refused(board.edit(parts[0], Edit { blocked_by: vec![parts[1]], ..Edit::default() }), &["PAY-1 → PAY-2 → PAY-1"]);

    let group = board.todo("group");
    let member = board.with("member", Edit { parent: Some(Some(group)), ..Edit::default() });
    let other = board.with("other", Edit { blocked_by: vec![group], ..Edit::default() });
    refused(board.edit(member, Edit { blocked_by: vec![other], ..Edit::default() }), &["wait for each other"]);
    refused(board.edit(group, Edit { parent: Some(Some(member)), ..Edit::default() }), &["loop"]);
}

#[test]
fn is_06_a_lost_run_changes_nothing() {
    let mut board = Board::new();
    let n = board.with("one", Edit { criteria: Some(vec!["works".into()]), ..Edit::default() });
    let run = board.take(n, "r1");
    let context = board.who("ben");
    board.apply(|v| rules::release(v, &context, n, None)).unwrap();
    assert_eq!((board.get(n).state.as_str(), board.get(n).assignee), (state::TODO, None));
    refused(board.note(&run, text("x", n)), &["no longer holds PAY-1", "Stop working"]);
    refused(board.finish(&run, &[]), &["took it back"]);
    board.claim("ben", Which::Next, "r2").unwrap();
    let before = board.records.clone();
    refused(board.stuck(&run, n), &["ben works on it"]);
    refused(board.finish(&run, &[n]), &["ben"]);
    assert_eq!(board.records, before);
}

/// IS-07, and ST-10 for clocks that differ by five minutes.
#[test]
fn is_07_a_vanished_run_ends_once_with_its_progress() {
    let mut board = Board::new();
    let (n, _) = (board.todo("one"), board.todo("two"));
    let context = board.who("anna");
    let deadline = board.now.plus(3600);
    board.apply(|v| rules::claim(v, &context, Which::Next, "r1", Some(deadline))).unwrap();
    let run = RunRef { id: "r1".into(), issue: n };
    board.note(&run, text("reproduced", n)).unwrap();
    board.share(&run).unwrap();
    board.now = deadline.plus(300);
    let context = board.who("ben");
    assert_eq!(board.apply(|v| rules::expire(v, &context)).unwrap(), [0u64; 0], "ben's clock may simply be ahead");
    board.now = deadline.plus(601);
    assert_eq!(board.claim("ben", Which::Next, "r2").unwrap().unwrap().issue.number, 2);
    let issue = board.get(n);
    assert_eq!((issue.state.as_str(), issue.runs[0].end), (state::NEEDS_ATTENTION, Some(End::Expired)));
    assert_eq!((issue.progress.notes, issue.comments.len()), (vec!["reproduced".to_owned()], 1));
    refused(board.finish(&run, &[]), &["passed its deadline"]);
}

#[test]
fn is_08_the_rules_hold_with_renamed_and_additional_states() {
    let mut board = Board::new();
    let tracker = board.records.get_mut("tracker").unwrap();
    for state in tracker["states"].as_array_mut().unwrap() {
        state["name"] = json!(format!("Zustand {}", state["key"].as_str().unwrap()));
    }
    tracker["states"].as_array_mut().unwrap().push(json!({"key": "qa", "name": "Abnahme", "category": "started", "actor": "person"}));
    let n = board.todo("one");
    let run = board.take(n, "r1");
    board.finish(&run, &[]).unwrap();
    refused(board.claim("anna", Which::Number(n), "r2"), &["Zustand review", "Zustand todo"]);
    refused(board.state(n, "Fertig"), &["Zustand done", "Abnahme"]);
    board.state(n, "abnahme").unwrap();
    let context = board.who("anna");
    assert_eq!(board.apply(|v| rules::waiting(v, &context)).unwrap()[0].number, n);
    assert!(board.state(n, "ZUSTAND DONE").unwrap().completed.is_some());
}

/// Two sessions of the same author correct from the same text, and only one has seen the other's.
#[test]
fn cl_56_two_corrections_of_one_text_do_not_replace_each_other() {
    let mut b = Board::new();
    let n = b.todo("one");
    let ctx = b.who("anna");
    let say = |b: &mut Board, text: &str, remark: &rules::Remark| {
        b.apply(|v| rules::comment_with(v, &ctx, n, text, remark, &rules::FileEdit::default())).map(|i| i.comments.len())
    };
    say(&mut b, "ten", &rules::Remark::default()).unwrap();
    let correction = |read| rules::Remark { to: Some(1), edit: true, read, ..Default::default() };
    assert_eq!(say(&mut b, "ten seconds", &correction(1)).unwrap(), 2);
    refused(say(&mut b, "ten minutes", &correction(1)), &["C1 was corrected meanwhile: ten seconds"]);
    assert_eq!(say(&mut b, "ten minutes", &correction(2)).unwrap(), 3);
}

#[test]
fn is_09_cl_07_replay_requires_a_handover_in_the_current_run_even_with_identical_comments() {
    #[derive(PartialEq)]
    enum History {
        OrdinaryBefore,
        OrdinaryAfter,
        Upgrade,
        Downgrade,
    }
    use History::*;
    for history in [OrdinaryBefore, OrdinaryAfter, Upgrade, Downgrade] {
        let mut b = Board::new();
        let (batch, parts) = b.batch(1);
        let part = parts[0];
        b.edit(part, Edit { add_criteria: vec!["Proof".into()], ..Edit::default() }).unwrap();
        let ordinary = |b: &mut Board| {
            let ctx = b.who("anna");
            b.apply(|v| rules::comment(v, &ctx, part, "Verified")).unwrap();
        };
        if history == OrdinaryBefore {
            ordinary(&mut b);
        }
        let run = b.take(batch, "current");
        let finish = |b: &mut Board, text: &str| {
            let ctx = b.who("anna");
            let descriptions = BTreeMap::from([(batch, String::new()), (part, String::new())]);
            let seen = BTreeMap::from([(part, vec!["Proof".into()])]);
            let handover = Handover {
                files: &rules::NO_FILES,
                summary: text,
                met: &[trk::rules::Mark::Own(1)],
                seen: &seen,
                descriptions: &descriptions,
                answers: &BTreeMap::new(),
                checking: false,
                pr: None,
            };
            b.apply(|v| rules::finish(v, &ctx, &run, &[], &[part], handover))
        };
        let summary = if history == OrdinaryBefore { "Verified" } else { "Delivered" };
        finish(&mut b, summary).unwrap();
        if history == Upgrade {
            // An earlier client stored an unmarked summary along with the transition to Review (IS-09).
            let issue = b.records.get_mut(&format!("issues/{part}")).unwrap();
            issue["comments"][0].as_object_mut().unwrap().remove("handover_run");
            finish(&mut b, "Revised").unwrap();
        } else if history == Downgrade {
            finish(&mut b, "Revised").unwrap();
            let issue = b.records.get_mut(&format!("issues/{part}")).unwrap();
            issue["comments"][1].as_object_mut().unwrap().remove("handover_run");
        } else if history == OrdinaryAfter {
            ordinary(&mut b);
        }
        b.edit(part, Edit { marks: vec![rules::Item::new("Proof".into(), false)], ..Edit::default() }).unwrap();
        let before = b.records.clone();
        if history == Downgrade {
            let why = finish(&mut b, "Revised").expect_err("a legacy comment after a marked handover is ambiguous");
            assert!(why.contains("older client") && why.contains("new summary") && why.len() <= 150, "{why}");
            assert_eq!(b.records, before);
            b.state(part, "todo").unwrap();
            refused(finish(&mut b, "Revised"), &["new summary"]);
            assert!(!b.get(part).criteria[0].done);
            continue;
        }
        finish(&mut b, summary).unwrap();
        assert!(!b.get(part).criteria[0].done, "a replay reapplied a mark");
        assert_eq!(b.records, before);
        if history != OrdinaryBefore {
            finish(&mut b, "Verified").unwrap();
            assert!(b.get(part).criteria[0].done);
        }
        b.state(part, "todo").unwrap();
        refused(finish(&mut b, summary), &["already", "new summary"]);
    }
}

#[test]
fn is_09_unmet_criteria_stop_finishing() {
    let mut board = Board::new();
    let criteria = Edit { criteria: Some(vec!["shows currency".into(), "covers JPY".into()]), ..Edit::default() };
    let n = board.with("one", criteria);
    let run = board.take(n, "r1");
    let mark = NoteInput { issue: n, seen: Some(rules::texts(&board.get(n))), ..NoteInput::default() };
    board.note(&run, NoteInput { met: vec![1], ..mark.clone() }).unwrap();
    refused(board.finish(&run, &[]), &["2 covers JPY", "--met", "trk stuck"]);
    assert_eq!(board.get(n).state, state::IN_PROGRESS);
    refused(board.note(&run, NoteInput { met: vec![3], ..mark.clone() }), &["no number 3", "number 3"]);
    board.note(&run, NoteInput { met: vec![2], ..mark.clone() }).unwrap();
    board.finish(&run, &[]).unwrap();
}

/// The agent has seen "covers JPY" as number 2. When a person puts another criterion there, that one must not count as met.
#[test]
fn a_met_criterion_is_recognized_by_its_text() {
    let mut board = Board::new();
    let n = board.with("one", Edit { criteria: Some(vec!["a".into(), "b".into()]), ..Edit::default() });
    let run = board.take(n, "r1");
    let mark = NoteInput { issue: n, seen: Some(rules::texts(&board.get(n))), ..NoteInput::default() };
    board.note(&run, NoteInput { met: vec![1, 2], ..mark.clone() }).unwrap();
    board.edit(n, Edit { criteria: Some(vec!["b".into(), "new".into()]), ..Edit::default() }).unwrap();
    board.share(&run).unwrap();
    assert_eq!(board.get(n).criteria.iter().map(|c| (c.text.as_str(), c.done)).collect::<Vec<_>>(), [("b", true), ("new", false)]);
    board.edit(n, Edit { criteria: Some(vec!["new".into(), "b".into()]), ..Edit::default() }).unwrap();
    assert!(board.get(n).criteria[1].done, "an unchanged criterion stays met");
}

#[test]
fn progress_grows_from_small_notes() {
    let mut board = Board::new();
    let n = board.todo("one");
    let run = board.take(n, "r1");
    let plan = NoteInput { issue: n, plan: Some(vec!["reproduce".into(), " fix ".into(), String::new()]), tick: vec![1], ..NoteInput::default() };
    let issue = board.note(&run, plan).unwrap();
    assert_eq!(issue.progress.plan.iter().map(|i| (i.text.as_str(), i.done)).collect::<Vec<_>>(), [("reproduce", true), ("fix", false)]);
    refused(board.note(&run, NoteInput { issue: n, tick: vec![3], ..NoteInput::default() }), &["no item 3", "item 3"]);
    refused(board.note(&run, NoteInput { issue: n, text: Some("  ".into()), ..NoteInput::default() }), &["nothing to note"]);
    for note in ["found it", "found it", "fixed"] {
        board.note(&run, NoteInput { next: Some("test".into()), ..text(note, n) }).unwrap();
    }
    assert!(board.get(n).progress.is_empty(), "nothing is shared yet");
    board.share(&run).unwrap();
    let progress = board.get(n).progress;
    assert_eq!((progress.notes, progress.next.as_str()), (vec!["found it".to_owned(), "fixed".to_owned()], "test"));
    board.stuck(&run, n).unwrap();
    let context = board.who("ben");
    board.apply(|v| rules::answer(v, &context, n, "EUR")).unwrap();
    let next = board.claim("anna", Which::Next, "r2").unwrap().unwrap().issue;
    assert_eq!((next.progress.plan.len(), next.comments.last().unwrap().text.as_str()), (2, "EUR"));
}

#[test]
fn nf_03_nf_04_same_number_and_reordered_senders_are_independent_even_after_a_lost_receipt() {
    let mut board = Board::new();
    let n = board.todo("one");
    let run = board.take(n, "original");
    board.note(&run, text("first", n)).unwrap();
    let first = board.waiting.pop().unwrap();
    board.note(&run, text("second", n)).unwrap();
    let mut second = board.waiting.pop().unwrap();
    second.number = first.number;
    board.waiting = vec![second.clone(), first.clone()];
    board.share(&run).unwrap();
    board.state(n, "todo").unwrap();
    board.waiting = vec![first, second];
    board.share(&run).unwrap();
    let issue = board.get(n);
    assert_eq!(issue.progress.notes, ["second", "first"]);
    assert!(issue.comments.is_empty());
}

#[test]
fn nf_04_a_late_clear_still_tells_the_successor_what_was_requested() {
    let mut board = Board::new();
    let n = board.todo("one");
    let run = board.take(n, "original");
    board.note(&run, NoteInput { issue: n, next: Some(String::new()), plan: Some(Vec::new()), ..NoteInput::default() }).unwrap();
    board.state(n, "todo").unwrap();
    board.share(&run).unwrap();
    let message = &board.get(n).comments[0].text;
    assert!(message.contains("clear plan") && message.contains("clear next step"), "{message}");
}

#[test]
fn nf_03_rp_14_a_conflicting_run_on_another_issue_cannot_deliver_a_note() {
    let mut board = Board::new();
    let n = board.todo("one");
    let other = board.todo("two");
    let run = board.take(n, "original");
    board.note(&run, text("work", n)).unwrap();
    board.take(other, "another");
    board.records.get_mut("issues/2").unwrap()["runs"][0]["id"] = json!("original");
    let result = rules::share(&board, &board.who("anna"), &run, &board.waiting).unwrap();
    assert!(matches!(result,Decision::Refuse(ref why) if why.reason.contains("more than once")), "{result:?}");
}

#[test]
fn nf_04_a_partial_restore_cannot_replay_or_hide_a_detached_parts_fallback() {
    let mut board = Board::new();
    let (parent, parts) = board.batch(2);
    let part = parts[0];
    let run = board.take(parent, "original");
    board.note(&run, text("looked up tax", part)).unwrap();
    let waiting = std::mem::take(&mut board.waiting);
    board.stuck(&run, part).unwrap();
    let before = board.records.clone();
    board.waiting.clone_from(&waiting);
    board.share(&run).unwrap();
    let after = board.records.clone();
    assert_eq!(board.get(part).comments.iter().filter(|c| c.text.contains("looked up tax")).count(), 1);
    for n in [parent, part] {
        board.records.clone_from(&after);
        let path = format!("issues/{n}");
        board.records.insert(path.clone(), before[&path].clone());
        let result = rules::share(&board, &board.who("anna"), &run, &board.waiting).unwrap();
        assert!(matches!(result,Decision::Refuse(ref reason) if reason.reason.contains("receipt")), "restored {path}: {result:?}");
    }

    let path = format!("issues/{part}");
    let fallback = after[&path]["comments"].as_array().unwrap().iter().position(|c| !c["progress_receipt"].is_null()).unwrap();
    assert_eq!(after[&path]["comments"][fallback]["text"], "Note for a former batch part: looked up tax");
    let replays = [("by", "ben"), ("text", "Note that arrived after the run had ended: looked up tax")].map(|(field, replacement)| {
        board.records.clone_from(&after);
        board.records.get_mut(&path).unwrap()["comments"][fallback][field] = json!(replacement);
        let restored = board.records.clone();
        let result = board.share(&run);
        assert_eq!(board.records, restored, "changed {field}");
        assert_eq!(board.waiting, waiting, "changed {field}");
        (field, result)
    });
    board.records.clone_from(&after);
    board.state(parent, "todo").unwrap();
    let ended = board.records.clone();
    board.share(&run).unwrap();
    assert_eq!(board.records, ended);
    assert!(replays.iter().all(|(_, result)| matches!(result, Err(reason) if reason.contains("receipt"))), "{replays:?}");
}

#[test]
fn nf_04_a_repeated_local_note_keeps_two_receipts_and_one_visible_late_comment() {
    let mut board = Board::new();
    let n = board.todo("one");
    let run = board.take(n, "original");
    board.note(&run, text("correction", n)).unwrap();
    board.note(&run, text("correction", n)).unwrap();
    board.state(n, "todo").unwrap();
    board.share(&run).unwrap();
    assert_eq!(board.get(n).comments.len(), 1);
    assert_eq!(board.records["issues/1"]["runs"][0]["progress_receipts"].as_object().unwrap().len(), 2);
    board.waiting.remove(0);
    board.share(&run).unwrap();
    assert_eq!(board.get(n).comments.len(), 1);
}

#[test]
fn nf_04_a_later_fallback_must_replay_independently_of_an_older_incomplete_comment() {
    let mut board = Board::new();
    let n = board.todo("one");
    let run = board.take(n, "original");
    board.note(&run, text("correction", n)).unwrap();
    board.note(&run, text("correction", n)).unwrap();
    let later = board.waiting.pop().unwrap();
    board.state(n, "todo").unwrap();
    board.share(&run).unwrap();
    let damaged = board.records.get_mut("issues/1").unwrap()["comments"][0].as_object_mut().unwrap();
    assert_eq!(damaged.remove("handover_run"), Some(json!(null)));
    board.waiting = vec![later];
    board.share(&run).unwrap();
    let after = board.records.clone();
    board.share(&run).unwrap();
    assert_eq!(board.records, after);
    assert_eq!(board.get(n).comments.len(), 2);
}

#[test]
fn nf_04_queued_plan_replacement_cannot_redirect_a_new_tick() {
    let mut board = Board::new();
    let n = board.todo("one");
    let run = board.take(n, "original");
    let plan = |name: &str| NoteInput { issue: n, plan: Some(vec![name.into()]), ..NoteInput::default() };
    board.note(&run, plan("Build")).unwrap();
    let mine = std::mem::take(&mut board.waiting);
    board.note(&run, plan("Deploy")).unwrap();
    board.share(&run).unwrap();
    board.waiting = mine;
    refused(board.note(&run, NoteInput { issue: n, tick: vec![1], ..NoteInput::default() }), &["plan", "Deploy"]);
    board.share(&run).unwrap();
    assert!(!board.get(n).progress.plan[0].done);
    assert!(board.get(n).comments[0].text.contains("Build"));
}

#[test]
fn notes_of_a_lost_run_become_a_comment() {
    let mut board = Board::new();
    let n = board.todo("one");
    let run = board.take(n, "r1");
    board.note(&run, NoteInput { next: Some("ask".into()), ..text("important", n) }).unwrap();
    board.state(n, "todo").unwrap();
    board.share(&run).unwrap();
    let issue = board.get(n);
    assert!(issue.progress.is_empty());
    assert!(issue.comments[0].text.contains("important; next: ask"), "{:?}", issue.comments);
}

#[test]
fn urgent_and_older_issues_come_first() {
    let mut board = Board::new();
    for (title, priority) in [("none", 0), ("low", 4), ("high", 2), ("urgent", 1), ("high too", 2)] {
        board.with(title, Edit { priority: Some(priority), ..Edit::default() });
    }
    assert_eq!(board.ready(), [4, 3, 5, 2, 1]);
    refused(board.edit(1, Edit { priority: Some(5), ..Edit::default() }), &["1 urgent"]);
}

#[test]
fn an_issue_of_somebody_else_is_not_offered() {
    let mut board = Board::new();
    let n = board.todo("one");
    refused(board.edit(n, Edit { assignee: Some(Some("ben".into())), ..Edit::default() }), &["unknown member \"ben\"", "Valid: anna"]);
    board.claim("ben", Which::Next, "r1").unwrap();
    board.state(n, "todo").unwrap();
    assert_eq!(board.ready(), [0u64; 0]);
    refused(board.claim("anna", Which::Number(n), "r2"), &["assigned to ben"]);
    board.edit(n, Edit { assignee: Some(None), ..Edit::default() }).unwrap();
    assert_eq!(board.ready(), [n]);
}

#[test]
fn ba_01_a_batch_is_claimed_as_a_whole() {
    let mut board = Board::new();
    let (batch, parts) = board.batch(2);
    refused(board.claim("ben", Which::Number(parts[0]), "r0"), &["part of batch PAY-3"]);
    let claimed = board.claim("anna", Which::Next, "r1").unwrap().unwrap();
    assert_eq!((claimed.issue.number, claimed.children.iter().map(|c| c.number).collect::<Vec<_>>()), (batch, parts.clone()));
    refused(board.claim("ben", Which::Number(parts[0]), "r2"), &["part of batch PAY-3"]);
    assert_eq!(board.claim("ben", Which::Next, "r2").unwrap(), None);
    // Joins the running batch without a change to anything else.
    let late = board.with("late", Edit { parent: Some(Some(batch)), ..Edit::default() });
    let run = RunRef { id: "r1".into(), issue: batch };
    assert_eq!(board.finish(&run, &[late]).unwrap()[0].state, state::REVIEW);
}

#[test]
fn ba_02_an_unfinished_sub_issue_stops_the_batch() {
    let mut board = Board::new();
    let (batch, parts) = board.batch(3);
    let run = board.take(batch, "r1");
    board.finish(&run, &[parts[0]]).unwrap();
    refused(board.finish(&run, &[]), &["PAY-4 still has open parts", "PAY-2, PAY-3"]);
    refused(board.finish(&run, &[parts[1], batch]), &["PAY-3"]);
    assert_eq!(board.get(parts[1]).state, state::TODO, "a refused command changes nothing");
    let done = board.finish(&run, &[batch, parts[1], parts[2]]).unwrap();
    assert!(done.iter().all(|i| i.state == state::REVIEW));
}

#[test]
fn ba_03_a_stuck_sub_issue_leaves_the_batch() {
    let mut board = Board::new();
    let (batch, parts) = board.batch(2);
    let run = board.take(batch, "r1");
    let issue = board.stuck(&run, parts[1]).unwrap();
    assert_eq!((issue.parent, issue.state.as_str(), issue.related.contains(&batch)), (None, state::NEEDS_ATTENTION, true));
    board.finish(&run, &[parts[0], batch]).unwrap();
    let context = board.who("anna");
    board.apply(|v| rules::answer(v, &context, parts[1], "EUR")).unwrap();
    assert_eq!(board.ready(), [parts[1]]);
}

/// The second part waits for the stuck one and the stuck one for the first, which stays. One part was finished although its blocker was not.
#[test]
fn ba_06_a_stuck_sub_issue_leaves_no_loop_behind() {
    let mut board = Board::new();
    let (batch, parts) = board.batch(4);
    let [first, stuck, waits, finished] = parts[..] else { panic!("{parts:?}") };
    for (number, blocker) in [(stuck, first), (waits, stuck), (finished, stuck)] {
        board.edit(number, Edit { blocked_by: vec![blocker], ..Edit::default() }).unwrap();
    }
    // An idea added later. It is not planned, but it waits like the others.
    let idea = board.with("idea", Edit { parent: Some(Some(batch)), blocked_by: vec![stuck], state: Some("backlog".into()), ..Edit::default() });
    let run = board.take(batch, "r1");
    board.finish(&run, &[finished]).unwrap();
    board.stuck(&run, stuck).unwrap();
    assert_eq!([first, stuck, waits, finished, idea].map(|n| board.get(n).parent), [Some(batch), None, None, Some(batch), None]);
    assert!(board.get(waits).blocked_by.contains(&stuck) && board.get(idea).blocked_by.contains(&stuck));
    assert_eq!(board.get(idea).state, "backlog");
    // Every change looks for loops, so one left behind would refuse these.
    for number in [batch, first, stuck, waits, finished, idea] {
        board.edit(number, Edit { add_labels: vec![], priority: Some(2), ..Edit::default() }).unwrap();
    }
    board.finish(&run, &[first, batch]).unwrap();
    board.state(batch, "todo").unwrap();
    assert_eq!(board.ready(), [batch], "a finished part holds up nothing");
    let context = board.who("anna");
    board.state(batch, "done").unwrap();
    board.apply(|v| rules::answer(v, &context, stuck, "EUR")).unwrap();
    assert_eq!(board.ready(), [stuck]);
    board.state(stuck, "done").unwrap();
    assert_eq!(board.ready(), [waits]);
}

#[test]
fn ba_04_a_done_batch_completes_finished_sub_issues_only() {
    let mut board = Board::new();
    let (batch, parts) = board.batch(4);
    let idea = board.with("idea", Edit { parent: Some(Some(batch)), state: Some("backlog".into()), ..Edit::default() });
    board.state(parts[2], "canceled").unwrap();
    let run = board.take(batch, "r1");
    board.finish(&run, &[parts[0], parts[1], parts[3], batch]).unwrap();
    board.state(parts[1], "todo").unwrap();
    board.state(batch, "done").unwrap();
    let states = |board: &Board| [parts[0], parts[1], parts[2], parts[3], idea].map(|n| board.get(n).state);
    assert_eq!(states(&board), ["done", "backlog", "canceled", "done", "backlog"]);
    // On its own now, once somebody plans it.
    board.state(idea, "todo").unwrap();
    assert_eq!(board.ready(), [idea]);
}

#[test]
fn ba_05_a_blocker_from_outside_holds_back_the_batch() {
    let mut board = Board::new();
    let (batch, parts) = board.batch(2);
    board.edit(parts[1], Edit { blocked_by: vec![parts[0]], ..Edit::default() }).unwrap();
    assert_eq!(board.ready(), [batch], "an order inside the batch is no obstacle");
    let outside = board.with("outside", Edit { state: Some("backlog".into()), blocks: vec![parts[1]], ..Edit::default() });
    assert_eq!(board.ready(), [0u64; 0]);
    refused(board.claim("anna", Which::Number(batch), "r"), &["PAY-2 in batch PAY-3 is blocked by PAY-4"]);
    board.state(outside, "done").unwrap();
    assert_eq!(board.ready(), [batch]);
}

#[test]
fn a_batch_has_one_level() {
    let mut board = Board::new();
    let (batch, parts) = board.batch(2);
    let (other, _) = board.batch(1);
    let parent = |n| Edit { parent: Some(Some(n)), ..Edit::default() };
    refused(board.edit(other, parent(batch)), &["cannot contain another"]);
    refused(board.edit(parts[0], Edit { batch: Some(true), ..Edit::default() }), &["cannot contain another"]);
    let n = board.todo("below");
    refused(board.edit(n, parent(parts[0])), &["sub-issues of its own"]);
    refused(
        board.create(New {
            id: uuid::Uuid::new_v4().to_string(),
            title: "x".into(),
            children: vec![parts[0]],
            batch: true,
            from: None,
            every: None,
            edit: Edit::default(),
        }),
        &["already in batch PAY-3"],
    );
    board.take(n, "r1");
    refused(board.edit(n, parent(batch)), &["being worked on"]);
}

#[test]
fn an_ordinary_parent_only_groups() {
    let mut board = Board::new();
    let group = board.todo("group");
    let part = board.with("part", Edit { parent: Some(Some(group)), ..Edit::default() });
    assert_eq!(board.ready(), [part]);
    refused(board.claim("anna", Which::Number(group), "r"), &["Claim one of PAY-2"]);
    board.state(part, "done").unwrap();
    assert_eq!(board.ready(), [group]);
}

#[test]
fn planning_a_batch_plans_its_sub_issues_but_later_ideas_wait() {
    let mut board = Board::new();
    let part = board.with("part", Edit { state: Some("backlog".into()), ..Edit::default() });
    let batch = board
        .create(New {
            id: uuid::Uuid::new_v4().to_string(),
            title: "batch".into(),
            children: vec![part],
            batch: true,
            from: None,
            every: None,
            edit: Edit::default(),
        })
        .unwrap();
    board.state(batch, "todo").unwrap();
    assert_eq!(board.get(part).state, state::TODO);
    let run = board.take(batch, "r1");
    let idea = board.with("idea", Edit { parent: Some(Some(batch)), state: Some("backlog".into()), ..Edit::default() });
    board.finish(&run, &[part, batch]).unwrap();
    let context = board.who("anna");
    board.apply(|v| rules::answer(v, &context, batch, "change this")).unwrap();
    assert_eq!(board.get(idea).state, state::BACKLOG);
}

#[test]
fn a_duplicate_points_to_the_original() {
    let mut board = Board::new();
    let (one, two) = (board.todo("one"), board.todo("two"));
    refused(board.state(two, "duplicate"), &["--duplicate-of"]);
    let issue = board.edit(two, Edit { duplicate_of: Some(one), ..Edit::default() }).unwrap();
    assert_eq!((issue.state.as_str(), issue.duplicate_of, issue.is_open()), (state::DUPLICATE, Some(one), false));
    assert_eq!(board.state(two, "todo").unwrap().duplicate_of, None);
    refused(board.edit(two, Edit { duplicate_of: Some(two), ..Edit::default() }), &["itself"]);
}

#[test]
fn relations_are_visible_from_both_sides_and_removable() {
    let mut board = Board::new();
    let (one, two) = (board.todo("one"), board.todo("two"));
    board.edit(one, Edit { relates: vec![two], ..Edit::default() }).unwrap();
    assert!(board.get(two).related.contains(&one));
    board.edit(two, Edit { not_relates: vec![one], blocks: vec![one], ..Edit::default() }).unwrap();
    assert!(board.get(one).related.is_empty() && board.get(one).blocked_by.contains(&two));
    board.edit(two, Edit { not_blocks: vec![one], ..Edit::default() }).unwrap();
    assert!(board.get(one).blocked_by.is_empty());
}

#[test]
fn a_description_is_not_overwritten_unseen() {
    let mut board = Board::new();
    let write = |text: &str, read: &str| Edit { description: Some(Description { text: text.into(), read: read.into() }), ..Edit::default() };
    let n = board.with("one", write("v1", ""));
    board.edit(n, write("v2", "v1")).unwrap();
    refused(board.edit(n, write("v3", "v1")), &["is not the one you have read", "repeat the command"]);
    assert_eq!(board.get(n).description, "v2");
}

#[test]
fn unknown_names_are_refused_with_the_valid_ones() {
    let mut board = Board::new();
    let n = board.todo("one");
    refused(board.state(n, "finished"), &["unknown state \"finished\"", "Needs Attention", "Done"]);
    refused(board.edit(n, Edit { add_labels: vec!["db".into()], ..Edit::default() }), &["unknown label", "Backend, UI"]);
    assert!(board.edit(n, Edit { add_labels: vec!["ui".into()], ..Edit::default() }).unwrap().labels.contains("UI"));
    assert!(board.edit(n, Edit { remove_labels: vec!["UI".into()], ..Edit::default() }).unwrap().labels.is_empty());
}

#[test]
fn a_person_can_stop_a_run_by_moving_the_issue() {
    let mut board = Board::new();
    let n = board.todo("one");
    let run = board.take(n, "r1");
    let context = board.who("anna");
    refused(board.apply(|v| rules::answer(v, &context, n, "hm")), &["being worked on", "trk release"]);
    board.state(n, "canceled").unwrap();
    assert_eq!(board.get(n).runs[0].end, Some(End::Released));
    refused(board.finish(&run, &[]), &["took it back"]);
    refused(board.apply(|v| rules::release(v, &context, n, None)), &["nobody works on PAY-1", "Canceled"]);
}

/// A newer version may add fields. This one must not remove them when it changes something else.
#[test]
fn unknown_fields_survive_a_change() {
    let mut board = Board::new();
    let n = board.todo("one");
    board.take(n, "r1");
    let issue = board.records.get_mut("issues/1").unwrap();
    issue["estimate"] = json!(3);
    issue["runs"][0]["tokens"] = json!(1200);
    board.edit(n, Edit { priority: Some(1), ..Edit::default() }).unwrap();
    let issue = &board.records["issues/1"];
    assert_eq!((&issue["estimate"], &issue["runs"][0]["tokens"]), (&json!(3), &json!(1200)));
    board.records.get_mut("tracker").unwrap()["format"] = json!(99);
    refused(board.state(n, "done"), &["another version of trk"]);
}

/// A note is stored as text on the machine, so an older one must stay readable.
#[test]
fn a_note_survives_being_written_down() {
    let note = Note { issue: 3, plan: Some(vec!["a".into()]), tick: vec![1], met: vec!["b".into()], text: Some("t".into()), next: None, ..Note::default() };
    assert_eq!(serde_json::from_value::<Note>(json!(note)).unwrap(), note);
    assert_eq!(serde_json::from_value::<Note>(json!({"issue": 3, "text": "t"})).unwrap(), Note { issue: 3, text: Some("t".into()), ..Note::default() });
}

/// 48 of our 192 runs looked given up, although their work had been accepted straight from In Progress (2027-01-01).
#[test]
fn bu_03_a_claim_that_ends_with_accepted_work_was_handed_over() {
    let mut board = Board::new();
    let start = board.now;
    let accepted = board.todo("accepted at once");
    board.take(accepted, "r1");
    board.state(accepted, "done").unwrap();
    // Taken up again later, which does not change how the first claim ended.
    board.state(accepted, "todo").unwrap();
    let canceled = board.todo("canceled");
    board.take(canceled, "r2");
    board.state(canceled, "canceled").unwrap();
    let returned = board.todo("given up");
    board.take(returned, "r3");
    let context = board.who("anna");
    board.apply(|v| rules::release(v, &context, returned, None)).unwrap();
    let found = rules::stats(&board.tracker(), &board.all(), start, board.now, |_| true);
    assert_eq!((found.handed_over, found.released), (1, 2));
    let reviewed = board.todo("moved to Review");
    board.take(reviewed, "r4");
    board.state(reviewed, "review").unwrap();
    // Two events of one second: somebody gives an issue up and somebody else closes it.
    let both = board.todo("given up and closed");
    board.take(both, "r5");
    let now = board.now;
    board.apply(|v| rules::release(v, &rules::Context { now, ..context.clone() }, both, None)).unwrap();
    board.apply(|v| rules::edit(v, &rules::Context { now, ..context.clone() }, both, &Edit { state: Some("done".into()), ..Edit::default() })).unwrap();
    let found = rules::stats(&board.tracker(), &board.all(), start, board.now.plus(60), |_| true);
    assert_eq!((found.handed_over, found.released), (2, 3));
}

/// BU-03 and the figures of `trk stats`. Every command of the board takes a minute.
#[test]
fn bu_03_figures_follow_from_the_history() {
    let mut board = Board::new();
    let start = board.now;
    let one = board.todo("one");
    let run = board.take(one, "r1");
    board.finish(&run, &[one]).unwrap();
    board.state(one, "todo").unwrap();
    let run = board.take(one, "r2");
    board.finish(&run, &[one]).unwrap();
    board.state(one, "done").unwrap();
    // A batch: its parts are the work, and the batch itself is not counted as an issue.
    let (batch, parts) = board.batch(2);
    let run = board.take(batch, "r3");
    board.finish(&run, &[parts[0], parts[1], batch]).unwrap();
    board.state(batch, "done").unwrap();
    let stuck = board.todo("stuck");
    let run = board.take(stuck, "r4");
    board.stuck(&run, stuck).unwrap();

    let (tracker, issues) = (board.tracker(), board.all());
    let all = rules::stats(&tracker, &issues, start, board.now, |_| true);
    assert_eq!((all.created, all.finished, all.open), (4, 3, 1));
    assert_eq!((all.handed_over, all.stuck, all.released, all.expired), (3, 1, 0, 0));
    assert_eq!((all.accepted, all.sent_back), (2, 1));
    // Two runs of a minute each for one issue, and one of a minute for two parts.
    assert_eq!(all.agent_time, Some(75));
    assert_eq!(all.runs_without_tokens, 4, "unknown, not zero");
    let single = rules::stats(&tracker, &issues, start, board.now, |i| i.number == one);
    assert_eq!((single.finished, single.agent_time, single.waiting_time, single.total_time), (1, Some(120), Some(120), Some(360)));
    // What happened before the period does not count, and what still is open does.
    let later = rules::stats(&tracker, &issues, board.now, board.now.plus(60), |_| true);
    assert_eq!((later.created, later.finished, later.open, later.agent_time), (0, 0, 1, None));
}

#[test]
fn reporting_usage_cannot_replace_the_run_or_its_evidence() {
    let mut board = Board::new();
    let n = board.todo("Index");
    board.take(n, "original");
    board.records.get_mut("issues/1").unwrap()["runs"][0]["future"] = json!({"note":2});
    let before = board.records.clone();
    let context = board.who("anna");
    let deadline = Some(context.now.plus(60));
    for name in ["id", "member", "machine", "agent", "started", "deadline", "end", "ended", "notes_through", "label_scope", "future"] {
        let facts = json!({"model":"unexpected",(name):"overwrite"});
        let decision = rules::record(&board, &context, n, "original", facts.as_object().unwrap(), deadline).unwrap();
        assert!(matches!(decision, Decision::Refuse(ref r) if r.reason.contains(name)), "{name}: {decision:?}");
    }
    for bad in [
        json!({"messages":-1}),
        json!({"tokens":{"input":1,"cached":0,"output":2,"extra":3}}),
        json!({"tokens":{"input":{"overflow":null},"cached":0,"output":1}}),
        json!({"tokens":{"partial":{"input":1,"cached":0,"output":2,"extra":3}}}),
        json!({"tokens":{"partial":{"input":1,"cached":0}}}),
        json!({"tokens":{"partial":null,"output":0}}),
        json!({"tokens":{"partial":"missing"}}),
        json!({"tokens":0}),
        json!({"sessions":1.5}),
        json!({"model":false}),
        json!({"effort":["high"]}),
    ] {
        let decision = rules::record(&board, &context, n, "original", bad.as_object().unwrap(), deadline).unwrap();
        assert!(matches!(decision, Decision::Refuse(_)), "{bad}: {decision:?}");
    }
    assert_eq!(board.records, before);
    let valid = json!({"model":"local","effort":null,"messages":3,"sessions":2,"tokens":{"input":10,"cached":5,"output":2}});
    board.apply(|v| rules::record(v, &context, n, "original", valid.as_object().unwrap(), deadline)).unwrap();
    let run = &board.records["issues/1"]["runs"][0];
    assert_eq!(run["future"], json!({"note":2}));
    assert_eq!(run["id"], "original");
    assert_eq!(run["deadline"], json!(deadline));
    assert_eq!(run["tokens"], valid["tokens"]);
    assert_eq!(run["messages"], 3);
    assert_eq!(board.claim("anna", Which::Next, "original").unwrap().unwrap().issue.number, n);
    let release = board.who("anna");
    board.apply(|v| rules::release(v, &release, n, None)).unwrap();
    let closed = board.get(n).runs[0].clone();
    let end = board.who("anna");
    let late = json!({"messages":4});
    board.apply(|v| rules::record(v, &end, n, "original", late.as_object().unwrap(), Some(end.now.plus(7200)))).unwrap();
    let saved = board.get(n).runs[0].clone();
    assert_eq!((saved.id, saved.ended, saved.deadline), (closed.id, closed.ended, closed.deadline));
    assert_eq!(saved.other["messages"], 4);
}

#[test]
fn bu_28_other_updates_preserve_earlier_token_evidence() {
    let mut board = Board::new();
    let n = board.todo("Usage");
    board.take(n, "working");
    let stored = json!({"input":12,"cached":4,"output":1,"versioned":{"reasoning":3}});
    board.records.get_mut("issues/1").unwrap()["runs"][0]["tokens"] = stored.clone();
    let context = board.who("anna");
    board.apply(|v| rules::record(v, &context, n, "working", json!({"messages":1}).as_object().unwrap(), None)).unwrap();
    assert_eq!(board.get(n).runs[0].other["tokens"], stored);
}

#[test]
fn is_07_bu_24_a_late_extension_settles_only_its_original_run() {
    for late in [600, 601] {
        let mut board = Board::new();
        let n = board.todo("Saved");
        let context = board.who("anna");
        let deadline = context.now.plus(60);
        board.apply(|v| rules::claim(v, &context, Which::Next, "saved", Some(deadline))).unwrap();
        board.now = deadline.plus(late);
        let context = board.who("anna");
        let until = context.now.plus(900);
        let facts = json!({"messages": 3});
        let record = |v: &dyn View| rules::record(v, &context, n, "saved", facts.as_object().unwrap(), Some(until));
        board.apply(record).unwrap();
        board.apply(record).unwrap();
        let issue = board.get(n);
        let old = &issue.runs[0];
        assert_eq!(old.other["messages"], 3);
        if late == 600 {
            assert_eq!(old.deadline, Some(until));
            assert!(issue.run().is_some() && issue.comments.is_empty());
            continue;
        }
        assert_eq!((old.deadline, old.end, issue.state.as_str(), issue.comments.len()), (Some(deadline), Some(End::Expired), state::NEEDS_ATTENTION, 1));
        assert!(issue.comments[0].text.contains("passed its deadline"));
    }
}

#[test]
fn bu_04_a_claim_without_a_deadline_is_never_taken_away_by_time() {
    let mut board = Board::new();
    let n = board.todo("Long work");
    board.take(n, "by-hand");
    board.now = board.now.plus(365 * 86400);
    let later = board.who("ben");
    assert_eq!(board.apply(|v| rules::expire(v, &later)).unwrap(), [0u64; 0]);
    assert!(board.get(n).run().is_some());
}

#[test]
fn is_07_a_late_report_cannot_renew_or_expire_a_replacement() {
    let mut board = Board::new();
    let n = board.todo("Reserved");
    let context = board.who("anna");
    board.apply(|v| rules::claim(v, &context, Which::Next, "first", Some(context.now.plus(60)))).unwrap();
    let context = board.who("anna");
    board.apply(|v| rules::release(v, &context, n, None)).unwrap();
    let replacement = board.who("ben");
    board.apply(|v| rules::claim(v, &replacement, Which::Next, "second", Some(replacement.now.plus(60)))).unwrap();
    board.now = replacement.now.plus(661);
    let late = board.who("anna");
    let before = board.get(n).run().unwrap().clone();
    board.apply(|v| rules::record(v, &late, n, "first", json!({"sessions":1}).as_object().unwrap(), Some(late.now.plus(3600)))).unwrap();
    let issue = board.get(n);
    assert!(issue.run() == Some(&before));
    assert_eq!(issue.runs[0].other["sessions"], 1);
    assert_eq!(issue.runs[0].end, Some(End::Released));
}

#[test]
fn claims_and_extensions_only_store_readable_instants() {
    let mut board = Board::new();
    let n = board.todo("Check time");
    let context = board.who("anna");
    let last: Time = "9999-12-31T23:59:59Z".parse().unwrap();
    assert_eq!(last, Time(253_402_300_799));
    assert_eq!("1970-01-01T00:00:00Z".parse(), Ok(Time(0)));
    let claim = |view: &dyn View, deadline| rules::claim(view, &context, Which::Next, "first", Some(deadline));
    assert!(matches!(claim(&board, last.plus(1)).unwrap(), Decision::Refuse(_)));
    board.apply(|v| claim(v, last)).unwrap();
    let empty = serde_json::Map::new();
    let update = |v: &dyn View, deadline| rules::record(v, &context, n, "first", &empty, Some(deadline));
    assert!(matches!(update(&board, Time(u64::MAX)).unwrap(), Decision::Refuse(_)));
    assert_eq!(board.get(n).run().unwrap().deadline, Some(last));
    board.apply(|v| update(v, Time(0))).unwrap();
    let issue = board.get(n);
    assert_eq!((issue.runs[0].deadline, issue.runs[0].end), (Some(Time(0)), Some(End::Expired)));
    assert_eq!(issue.comments.len(), 1);
}
