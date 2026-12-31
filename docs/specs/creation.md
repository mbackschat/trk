# Creating linked issues

Use `trk create-many plan.json` or `trk create-many -` for standard input. Each issue has its own lifecycle. Use a [batch](batches.md) to assign several parts to one worker. Use [import](trackers.md#import) to keep preassigned numbers.

## One request

```json
{
  "request": "refund-plan-1",
  "issues": [
    {"ref":"plan","title":"Refunds show the currency","priority":"high"},
    {"ref":"api","title":"Return the currency","parent":"@plan","criteria":["EUR is returned"]},
    {"ref":"cli","title":"Print the currency","parent":"@plan","blocked_by":["@api"]}
  ]
}
```

When many long diagnostics are likely, pass `--all-errors` on the first submission to avoid a call for hidden causes. Keep a file so corrections change just the affected fields. See the [executable examples](../scripts.md#create-linked-issues-together).

Use a JSON object with named fields for the request and each issue. Give a nonempty single-line `request` key, chosen before submission, and 1–50 issue objects. Each `ref` is unique within this file, case sensitive and contains no whitespace or control characters. Keep the leading `@` for references to another row. The `title` must contain text. Options follow [ordinary issue creation](issues.md#fields).

| Field | Value |
| --- | --- |
| `description` | Text. Trailing whitespace is trimmed. |
| `criteria`, `labels` | Arrays of strings. Give each criterion a distinct nonempty text. |
| `state`, `assignee`, `lead` | Names. The default state is Backlog. `me` refers to the submitting member. |
| `priority`, `milestone` | Name or number. Omit to inherit priority and an open milestone from the parent. Use `none` to suppress inheritance. |
| `sprint` | `current`, `next` or a name such as `S4` of a [sprint](sprints.md). Omit to inherit it from an open parent. |
| `project` | Name of a [project](projects.md), for an issue without a milestone. Omit to inherit it from the parent. |
| `estimate`, `due` | [Size and last day](issues.md#estimates-and-due-dates), such as `5` and `"2026-12-31"`. Never inherited. |
| `parent` | A local reference such as `@plan`, or an existing issue number or name. |
| `blocked_by`, `related` | Arrays using the same references. They may point forward or back. What a parent waits for does not hold up its parts, and the reply says so. |
| `template`, `answers` | Name of a [template](#templates), and an object with an answer for each question |
| `links` | Array of [references](cli.md#issue-links) such as a URL, a path or `[Title](reference)`. |

Every explicit number must already exist in the tracker at the revision being changed. Order the input as desired. Created issue numbers follow input order. Inheritance follows parent order. Evaluate relationships on the whole plan. Store every link, including the other end of a related pair, and every counter change in one conditional publication. A competing write causes a fresh evaluation.

## Check and correct

Optional `--check` validates against a fresh snapshot and reports the count. It reserves no numbers, binds no key and grants no rights. Submission checks again. Neither a preview nor a refusal publishes waiting notes. A malformed document gives a location. Otherwise correct the collected causes together. A missing request key shows the minimal shape along with independent problems on readable rows. The collected diagnostic fits 2,048 UTF-8 bytes by default. Keep complete causes and indicate exactly how many are omitted. Use `--all-errors` to see every cause and list of valid choices. A field error can coexist with a loop among other uniquely named rows. Report concrete local parent loops and open waits even on that first failure. Include waits through ordinary parents. Cover every local blocker in a loop, including overlapping paths, without enumerating every possible route. Never guess an edge from an ambiguous or missing reference. Malformed input, corrections that change the graph and constraints involving existing work may require a further pass. A rejected request leaves its key available for correction.

Success returns one line per issue in input order, for example `PAY-41 Backlog api`. With `--json number,priority` each row contains its ref alongside the [selected fields](cli.md#output).

```json
{"replayed":false,"issues":[{"ref":"api","number":41,"priority":2}]}
```

## Templates

A template is a form with a name, stored with the tracker so that all clones use the same one. It sets fields, asks for what must be given and can bring sub-issues.

```json
{
  "issue": {"labels":["Bug"],"criteria":["A test fails without the fix"],"priority":"medium"},
  "require": ["Component","estimate"],
  "questions": [
    {"name":"Steps","required":true},
    {"name":"Browser","kind":"choice","options":["Chrome","Safari"]}
  ],
  "sub_issues": [{"title":"Write the release note"}]
}
```

| Command | Effect |
| --- | --- |
| `trk template bug --define bug.json` | Store or replace it after checking the whole definition. The version counts up only if something is different. |
| `trk template`, `trk template bug` | List them, or show what one sets and asks for. `--json` prints the definition for a change. |
| `trk new "Export fails" --template bug --label Desktop --estimate 3 --answer "Steps=Open it twice"` | Create an issue from it |
| `trk template bug --remove` | Remove it. A template that is defined again under the name begins with version 1. |

`issue` and `sub_issues` take the [fields of a row](#one-request) except for those that belong to one certain issue: `ref`, `parent`, `blocked_by`, `related` and `due`. `require` names [label groups](labels.md) and the properties priority, estimate, due, milestone, lead, assignee and description. A question is a `text`, `choice`, `checkbox` (yes or no) or `date`.

1. **When it applies.** Only when somebody names it, in `trk new` or in a row of a plan. There is no default template, neither for agents nor for people, so plain creation asks for nothing and stays valid.
2. **What counts.** A given value counts more than the template, and the template more than the parent. Labels, criteria and links are joined. In a label group with a single choice the given label replaces the one of the template. A given description takes the place of the one in the template, and the answers follow it as sections.
3. **Leaving out.** `none` clears a property, `--label none` and `--criterion none` leave out all labels or points of the template. In a plan these are empty arrays.
4. **What is required.** It must be given in the call or set by the template. A value that would only come from the parent does not count, because nobody has decided it for this issue.
5. **One refusal** names everything that is missing or wrong, with the valid choices. Nothing is created, not even a sub-issue.
6. **Afterwards.** The answers are in the issue itself. Changing or removing the template touches no issue, and `trk show 17 --json template` tells the name and version it came from. The template is applied only at creation, so `trk undo` never has labels of a template to take back.
7. **Sub-issues** are ordinary issues. They take the state from their own row, but wait in Backlog if their parent does.

Labels are found by an earlier name too. If one has been deleted or merged, using the template is refused with the reason until the definition is corrected.

## Issues that come again

Some work is never over: updating dependencies every month, a report every Friday. A **repeat** creates the next issue when its time has come.

| Command | Effect |
| --- | --- |
| `trk new "Update dependencies" --state todo --every month --due 2027-01-31` | A new issue that comes again, also with `--template` |
| `trk repeat 17 --every week --due 2027-01-15` | Let an existing issue come again. If it is closed, it is the model and the first new one is due then. |
| `trk repeat`, `trk repeat R1` | What repeats, the last issue and what comes next. `R1` also shows with what the next ones begin. `--json` for programs, `--all` with those that have ended. |
| `trk repeat R1 --every "2 weeks" --due 2027-02-01` | Other dates from the next issue on. With a new interval alone they are counted from the last date. |
| `trk repeat R1 --like 23` | The next ones begin with what PAY-23 has now |
| `trk repeat R1 --end` | No more of them. Issues that exist stay. |
| `trk repeat --create` | Create what is due, for people without agents or a daily job |

```
R1 every month  Update dependencies: PAY-17 Todo due 2027-01-31, in 12 days. The next one is due 2027-02-28 and waits until this one is closed
```

1. **When.** The next issue comes on the day after the last date, from midnight in the [time zone of the tracker](issues.md#estimates-and-due-dates), and is due on the next date. An interval is `day`, `weekday` (Monday to Friday), `week`, `month` or `year`, or a number of them. A month without the 31st takes its last day, and the month after it the 31st again.
2. **Who creates it.** trk has no program that waits for midnight. `trk next` and `trk finish ID --next` create what is due before they look for work, so agents find it without a scheduler. This costs a publication only when something is due. If nothing is ready, they look once more with the current state of the tracker. Where only people work, `trk mine` says what is due, and a daily job can run `trk repeat --create`.
3. **One at a time.** While the last issue is open, no next one is created. If it is a duplicate, its original counts. Otherwise two agents could do the same work, and what nobody gets to would pile up. After a pause there is one issue for the present date, and a comment in it names the dates without one.
4. **No second one.** The definition remembers the last date and is stored together with the issue. A repetition, a restart, two callers at the same time and a move of the tracker therefore create nothing twice.
5. **What it begins with.** Title, description, criteria, labels, priority, estimate, project, lead and sub-issues, as they were when the repeat was made. A batch comes again as a batch. Sub-issues of sub-issues are refused. An issue begins in Backlog only if the first one was there and none has been finished since, so nobody has to plan each one. An assignee counts only if nobody had claimed the issue yet. A milestone, a parent, relations, comments and files belong to one issue and are not repeated. Later changes of an issue or a template do not reach the repeat, and a change of the repeat reaches no issue.
6. **What does not exist any more**, such as a label that was removed or a project that is closed, is left out, and a comment in the new issue says so. If an issue cannot be created at all, `trk next` says why on standard error and goes on with other work.

A program from before this feature keeps the definitions and creates nothing. [Linear](https://linear.app/docs/creating-issues#create-recurring-issues) creates the next issue on the day after the due date too, which gave the idea for the first rule.

## Copy existing issues

`trk show 5 --as-plan` prints an issue as such a plan, several IDs give several rows, and `--tree` adds all sub-issues that were not canceled or closed as duplicates. Copy with `trk show 5 --as-plan --tree | trk create-many -`, or save the plan, change it and submit that. A plan kept in the repository can be used again with a new `request`. For a form with required values use a [template](#templates).

The plan holds what describes the work: title, description, criteria, labels, priority, an open milestone, the parent, and the blockers and related issues inside the selection. The parent of a single sub-issue stays the same. What tells how the original went stays there: state, assignee, claim, batch, notes, comments, answers, links and met criteria. Relations to issues outside the selection are left out. Every print has a new request key, so only a saved plan protects against a second copy after a lost reply. Sub-issues have no order of their own: use blockers where the order matters.

## Recover a lost reply

Keep the original input available. Repeat it with the same key if the result is unknown. A stored request returns the same mapping with **current** states and an `already created` line or `"replayed":true`. Field order in an object, whitespace outside values and output options can change. Array order, field presence, types and values belong to the original intent. Defaults from the tracker do not. Changing that intent conflicts and lists the existing mapping. Use a new key only for deliberately separate work.

Requests belong to the tracker across members, aliases, moves and machines. Replaying a mapping cannot authorize an edit to work that has since left Backlog. A creation reply confirms submitted requirements. A replay confirms only explicitly requested and delivered fields.

A lost or damaged record can conceal an earlier submission. Refuse uncertain recreation and name the issue and the remedy: [`trk doctor`](repair.md) for a [lost original ID](issues.md#fields), [repair](repair.md) for a missing record, the [reviewed upgrade](trackers.md#import) for unexplained numbers of an older import. A lost ID comes back from any earlier version that `trk doctor --repair` finds. If no copy has it, a person checks for issues created twice and accepts the loss with `trk doctor --accept-lost PAY-2`. A repetition of the plan that created the issue stays refused. `trk new` works in the meantime, because a person or agent has then looked for the titles. Restoring an entire tracker to a time before a request can remove all evidence of the request. Reconcile the original backup first. See the [design evidence](../research/bulk-creation.md).

## Checks

| Check | Observable result |
| --- | --- |
| BC-01 | For 1–50 valid entries commit all issue records, links and numbers once. Recompute on contention. Return ordered mapping lines such as `PAY-41 Backlog api` or selected JSON fields. Test forward references, nested inheritance and refusal of guessed future numbers. The first selected update time and creation history must match the committed records. |
| BC-02 | For zero, 51 or invalid entries change nothing, including counters and existing links. Report syntax location for malformed input. Collect independent field and reference errors first, including each disputed label group within a single label list. Name the ref or a one-based row when missing or repeated. Collect equal causes and give valid choices once. Use a byte limit and count omitted causes with a way to see them. Identify omitted choices separately. Check full relationship constraints before storing. Avoid echoing descriptions. |
| BC-03 | Retrying the same authorized request and normalized input returns the original mapping and current states with an explicit replay notice, even after edits, simultaneous submission, lost reply, history compaction or tracker move. Reusing the key for changed content, even renamed refs, conflicts. Check all 50 possible positions, even on a shorter retry. Refuse incomplete, conflicting, unrecognized or duplicate identities. If none match and an unreadable or missing record could hide a prior entry, refuse with a repair action. Rejected input may be corrected under the same unused key. A deliberate new key is distinct. |
| BC-04 | Apply the same restrictions before preview, commit and replay. Scope requests to the tracker, independent of author aliases or machine. Revalidate after stale writes. Unknown outcomes name the key and instruct the caller to repeat identical input. A new key cannot identify an old request. Preserve a plan file across restarts. |
| BC-05 | Exercise a parent, two children, independent issues, existing targets and multiple bad rows. An ordinary plan takes one `trk` invocation with no mandatory preview, and the independent faults in this fixture take one refusal and one corrected submission. Compare tool attempts and input plus output tokens against equivalent individual creation, including a bundled shell call and its repair path. Time Git separately through confirmed publication. |
| BC-07 | The author can correct submitted text directly. Replaying a request cannot mark someone else's intervening edits as seen (TRK-88). Test a lost reply and a subsequent attempted replacement or numbered edit. |
| BC-08 | Refuse positional arrays in place of named objects. Give a location, leave the request key available and verify a single corrected submission. |
| BC-09 | Include an independent local loop with field and reference problems. Name the affected rows in one refusal, including cycles through open children and shared vertices. Distinguish an open loop from a closed dependency, and avoid guessing the identity of a duplicate ref. Show how to request every independent cause before submitting a large plan. |
| BC-10 | One pipe copies a family with its inner links in one publication. The copy has no claim, state, assignee, met criterion, note, comment, answer or link of the original, and the original does not change. Priority and milestone are those of the original, not of the parent. More than 50 issues are refused. |
| RC-01 | At most one issue for each date and one open issue for each repeat: with a repeated command, two callers at the same time, a restart and a moved tracker. After a pause only the present date gets one, which names the others. |
| RC-02 | Dates are days in the time zone of the tracker. They keep their day through short months, leap years and changes of the clock. |
| RC-03 | A repeat is made in one call from an existing issue, a closed one, a new one or a template. Its content, dates and end change without touching an issue, and changes of issues or templates do not touch it. |
| RC-04 | `trk next` finds an issue that is due without another command, also if another repeat cannot create its own. What has gone from the tracker is left out and named. |
| TP-01 | Given values count more than a template, lists are joined, a given label of a single label group replaces the one of the template, and none leaves out. Without a template nothing is asked or set. |
| TP-02 | One refusal names all missing and invalid values with their choices, in `trk new` and together with the other faults of a plan. No issue and no sub-issue is stored. |
| TP-03 | Changing or removing a template leaves every issue as it is, with the name and version it came from. The repetition after a lost reply finds the first issue even if the template has changed since. |
| TP-04 | A definition is checked as a whole before it is stored. It follows renamed labels and label groups, and the printed definition can be stored again. |
