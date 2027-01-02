# Tracker format 3

**Current shared data contract.** Read the integer `format` in the logical `tracker` record. Neither the binary version, a checkout's configuration, a private database version nor an issue's presentation determines this format. A snapshot is one consistent revision of the records described here. [Storage](storage.md) defines conditional publication, synchronization and recovery. Use the installed Tracker to read or change real work.

| Need | Section |
| --- | --- |
| See a complete tracker | [Executable example](#complete-logical-example) |
| Understand version, vocabulary, allocation or moves | [Tracker record](#tracker-record) |
| Read an issue or its evidence | [Issue record](#issue-record) and [nested records](#nested-records) |
| Interpret files and tables | [Backend representations](#backend-representations) |
| Upgrade safely | [Verifying a transition](#verifying-a-transition) and [historical formats](formats/README.md) |

## Complete logical example

The object keys below are record paths. They are the contents of a snapshot's `records` object. They do not form the CLI's import schema. The [format test](../../tests/suite/rules.rs) creates this tracker with a fixed clock, compares every JSON value and round-trips the issue through the Git codec. The [CLI test](../../tests/suite/upgrade.rs) compares it against a disposable SQLite tracker, allowing only the generated UUID and creation instant to vary. To reproduce it in an empty scratch project as member `anna` without an agent name, use the following commands.

```sh
trk init --key PAY --backend sqlite
trk label UI Backend
trk new "Show currency" --state todo --priority high --label UI --criterion "EUR is visible"
```

```json
{
  "tracker": {
    "format": 3,
    "key": "PAY",
    "next": 2,
    "policy": {"issued_numbers": [[1,1]]},
    "states": [
      {"actor":"nobody","category":"backlog","key":"backlog","name":"Backlog"},
      {"actor":"agent","category":"unstarted","key":"todo","name":"Todo"},
      {"actor":"agent","category":"started","key":"in-progress","name":"In Progress"},
      {"actor":"person","category":"started","key":"needs-attention","name":"Needs Attention"},
      {"actor":"person","category":"started","key":"review","name":"Review"},
      {"actor":"person","category":"started","key":"merging","name":"Merging"},
      {"actor":"nobody","category":"completed","key":"done","name":"Done"},
      {"actor":"nobody","category":"canceled","key":"canceled","name":"Canceled"},
      {"actor":"nobody","category":"duplicate","key":"duplicate","name":"Duplicate"}
    ],
    "finish_state": "review",
    "labels": ["Backend","UI"],
    "members": ["anna"]
  },
  "issues/1": {
    "id": "00000000-0000-4000-8000-000000000001",
    "number": 1,
    "title": "Show currency",
    "criteria": [{"text":"EUR is visible","done":false}],
    "state": "todo",
    "priority": 2,
    "labels": ["UI"],
    "history": [{"at":"2027-01-15T08:00:00Z","by":"anna","field":"created"}],
    "created": "2027-01-15T08:00:00Z",
    "updated": "2027-01-15T08:00:00Z"
  }
}
```

## Encoding and identities

- Records are UTF-8 JSON objects. Use distinct field names. Object order and insignificant whitespace carry no meaning. Preserve array order except for sets, which the writer emits sorted without duplicates. Optional values are omitted unless explicitly stated. Struct defaults used to diagnose damaged records do not make incomplete records valid.
- An instant is a [UTC string](../../src/time.rs) in whole seconds from `1970-01-01T00:00:00Z` through `9999-12-31T23:59:59Z`. No fractions or offsets. Revisions order writes. Clock time alone cannot prove identity or delivery.
- A number reference is a positive JSON integer within a tracker. Issue numbers are below `9223372036854775806`, allowing a following counter below the signed 64-bit maximum. Paths use canonical unsigned decimal numbers. The issue at `issues/17` must have `number: 17`. The string `PAY-17` is a display name. Store a milestone as a number, not the displayed `M3`.
- Standard records preserve additional JSON properties at their original nesting level across unrelated edits. Required writer behavior belongs in a recognized policy. Reject unsupported policy or format before any mutation, including retry, repair, move or restore. Ordinary writes require sound settings. Explicit [repair](repair.md) can recover damaged settings under RP-10. External [import](trackers.md#import) accepts its own named input fields and rejects unknown fields.

## Tracker record

| Field | Type, presence and constraints |
| --- | --- |
| `format`, `key` | Required integer 3 and tracker key string. A new key begins with an ASCII letter and contains only ASCII letters and digits. CLI creation normalizes the prefix. Address the same tracker throughout a retry. |
| `next` | Required positive integer. Starts at 1. Advances beyond the highest issued number. Never reuse a number because its record disappeared. |
| `policy` | Required strict object. Members below. |
| `states` | Required ordered array of objects. Each has a unique string `key`, displayed `name`, `category` and `actor`. Keep the nine built-in keys and categories shown in the example. Categories are `backlog`, `unstarted`, `started`, `completed`, `canceled` and `duplicate`. Actors are `nobody`, `agent` and `person`. Any other word, which an earlier version may have stored, reads as `person` and is written as such with the next change of the tracker record. See [state transitions](issues.md#states). |
| `finish_state` | Required state key `review` or `merging`. |
| `answers_at_terminal` | Optional boolean. If true, no agent records the answer of a person to a blocking question. Missing means false. |
| `families` | Optional object with the booleans `close_parents` and `close_children`. Missing means false. |
| `planning` | Optional object: `scale` (`off`, `linear`, `fibonacci`, `exponential` or `shirts`, missing for any whole number), booleans `larger` and `zero`, and `zone`, an IANA name, missing for UTC. The boolean `in_order` lets claims follow the order of the milestones, and `priorities_in_order` the order by hand within a priority. |
| `repeats` | Optional ordered array of [issues that come again](creation.md#issues-that-come-again): `key` (`R1`, never reused), `every` (such as `2 weeks`), the dates `first` and `last`, the number `issue` of the last one, `template` with the content and `ended`, an instant. |
| `labels`, `members` | String sets. The writer emits empty arrays for empty registries. A missing set reads as empty. |
| `milestones` | Optional ordered array. Each object has a unique positive `number`, string `title`, optional nonempty `description`, optional `closed`, `archived` and `removed` instants, optional calendar date `due` and optional `project`, the key of a [project](projects.md). An optional `history` has events like those of an issue with the `field` `proposed`, `closed`, `reopened`, `archived` or `removed` and the words in `to`. An archived or removed one is closed too. A removed one stays here, so that its number is not used again. The order is the one that people see. Counts never close one. |
| `moved_to` | Optional object on a closed source, with destination `name` string and `settings` object including the backend. Credentials stay outside the record. The destination omits the source marker. |
| `upgrades` | Optional array of approval tokens. A conversion from 2 adds its reviewed receipt. Never substitute a later tip for an unconfirmed earlier result. |

### Required policy

| Member | Stored form |
| --- | --- |
| `issued_numbers` | Required array of inclusive integer pairs `[first,last]`. Empty on a new tracker. Each range is positive, ordered and nonempty. Ranges increase, never overlap or touch, and stay below `next`. Merge adjacent ranges. Sparse imports leave gaps. An issued number remains issued after deletion. |
| `label_groups` | Omit when empty. Object keyed by label group name. Each value has only `mode` (either `single` or `multi`) and `labels` (a set of child names in the flat registry). One level, at most 250 children. A label group is a filter, only a child is assignable. Enforce [label invariants](labels.md). |
| `label_info` | Omit when empty. Object keyed by the stored name of a label or the name of a label group. Optional `name` (shown instead), `description`, `former` (set of earlier names), `accepted_by_person` (boolean), `archived`, `merged_into` (stored name of the successor) and `deleted`. The last two only for labels that are not in `labels` any more. No name, current, stored or earlier, stands for two of them. |
| `common_points` | Omit when empty. Array in the order that people see. Each has a unique positive `number`, `text`, and optional `label` (its stored name), `retired` instant and `replaced_by` number. Retired ones stay, so that confirmations keep their meaning and no number is used twice. |
| `templates` | Omit when empty. Object keyed by name. Each [template](creation.md#templates) has a `version` from 1 and optional `issue`, `require`, `questions` and `sub_issues`. |
| `attachments` | `true` once a file has been attached. A program that does not know it has to refuse the tracker, because it would move the records without the contents. |
| `relation_names` | Omit when empty. Object keyed by the first name of each [named relation](issues.md#named-relations), with optional `name`, `inverse`, `blocks`, `former` (earlier names, `true` for one of the inverse) and `removed`. A key is never given to another relation. |
| `states` | Omit when empty. Object keyed by the key of a [state](states.md), with optional `description`, `former` (set of earlier names), `color` (`#rrggbb`), `archived` and `deciders` (members in turn). A usual state is never archived. |
| `sprints` | Omit when there is no calendar. Object with `weeks`, `pause` (omitted if 0), `issued`, the highest number given out, and `list`, the [sprints](sprints.md) in order: `number`, the dates `first` and `last`, the instants `starts` and `ends` (the first one that does not belong to it) and an optional `goal`. |
| `projects` | Omit when empty. Ordered array of [projects](projects.md): unique `key`, which is never given to another one, `name`, `description`, and optional `former` (earlier names), `lead`, `due`, `closed` and `removed`. |
| `arrivals` | Omit when new issues begin in Backlog. Object with `state`, the key of an open backlog or unstarted state, and optional `from`, an array of members or `agents`. |
| `questions` | Optional boolean, omitted when false. Enable in the same revision as the first journal. Once enabled, enforce [blocking and decision evidence](issues.md#questions-and-decisions) on all paths. |

## Issue record

[Issue behavior](issues.md) governs validation and transitions. Names below are persisted keys. Omitted empty sets and arrays read as empty. Missing optional references mean there is no target.

| Field | Type, presence and constraints |
| --- | --- |
| `id`, `number` | Required immutable identity and number. Native identity is a canonical, non-nil hyphenated UUID string. `imported-N` identifies an import only at number N. `repaired-N` is a placeholder and cannot authorize a replay. |
| `title`, `description` | Nonblank title required. Optional Markdown description, omitted when empty. |
| `state`, `priority` | Required state key string and integer 0 through 4. None is 0, urgent through low are 1 through 4. |
| `snoozed` | Optional instant until which a [decision](states.md#decide-about-incoming-work) is put off. Removed by a comment and by another state. |
| `estimate`, `due` | Optional whole number and optional calendar date `YYYY-MM-DD`. A missing estimate is unknown, 0 is nothing. A number outside the scale is valid here. |
| `lead` | Optional member name, also in imported issues |
| `attachments` | Optional array of [files](issues.md#attachments): `id` (`A` and a number from 1, never reused), `name`, `type`, `size`, `sha256`, `at`, `by`, and optionally `from` (`17/A1` on a duplicate) and `removed` (a time). The contents are not part of any record. |
| `confirmed` | Optional object keyed by the name of a [common point](issues.md#common-points) such as `P1`, each with `by`, `at` and, for an exemption, `exempt` with its reason. |
| `template` | Optional object with the `name` and `version` of the [template](creation.md#templates) the issue came from. It is never looked up again. |
| `repeat` | Optional key of the [repeat](creation.md#issues-that-come-again) that the issue began or came from |
| `criteria`, `labels` | Optional ordered array of checklist items and set of label strings. Criterion order controls displayed positions. |
| `assignee`, `milestone` | Optional member string and milestone number. |
| `project` | Optional key of a [project](projects.md), only without a milestone |
| `sprint` | Optional number of the [sprint](sprints.md) somebody has put the issue into. It stays when the sprint ends. In which one the issue is then follows from the dates. |
| `places` | Optional object with [positions](issues.md#an-order-by-hand) under `manual`, `priority` and `parent`. Each is a string with a decimal number such as `3.5`, of any length and compared by its value. A missing one means the number of the issue. |
| `parent`, `batch` | Optional parent issue number. No cycles. Boolean `batch` is omitted when false. A [batch](batches.md) affects the claim and delivery of its planned children. |
| `blocked_by`, `related`, `duplicate_of` | Prerequisite number set, symmetric related number set and optional original number. Derive inverse blocks and children. Validate [relations](issues.md#relations) in the same revision. |
| `named` | Optional array for [named relations](issues.md#named-relations): `relation` (the key), `to` (the other issue) and `inverse` if this end has the inverse name. Both issues have an entry. The edge itself is in `related` or `blocked_by`. An entry without its edge means nothing. |
| `taken` | Optional array on an original, one object per [merged duplicate](issues.md#merging-duplicates): its `number` and the `links`, `related`, `blocks`, `files` (digests) and `named` that came from it. |
| `links` | Optional array of objects with string `kind` and `url` fields. Native links use `pr`, `other`, `changed` or `decision`. A [decision](decisions.md) has a path in the repository as its `url`, and a member such as `Q1` with the integer version of the answer. `source: true` marks the link by which a repeated [import](imports.md) knows an issue. Preserve unfamiliar [imported](../../src/rules/import.rs) kinds. |
| `progress`, `comments`, `runs` | Optional progress object, ordered comments and ordered runs. |
| `became`, `reactions` | Optional objects for [comments](discussions.md). `became` maps the name of a comment such as `C3` to the number of the issue made from it. `reactions` maps `C3`, or `issue` for the whole, to signs, each with its authors and the instant. |
| `history`, `created`, `updated` | Ordered array of events and two required instants. Omitted event values have the meaning below. |
| `started`, `completed`, `canceled` | Optional lifecycle instants. Duplicate uses `canceled`. Reopening removes the terminal timestamp. |
| `tracker_questions`, `creation_plan` | Optional journal and creation receipt. See below. |

## Nested records

| Object | Stored fields |
| --- | --- |
| Checklist item | `text` string and `done` boolean, default false. Native writers emit both. |
| Progress | Optional `plan` item array, `notes` string array and `next` string. Omit empty fields. Local pending input has a separate lifetime. |
| Comment | `at` instant, `by` string and `text` string. A new part handover stores its run ID in `handover_run`. Other native comments use explicit null. Imported and older comments can omit the marker. Absence is distinct from null. A delayed-note fallback also carries `progress_receipt`, one delivery digest string or an ordered array of digest strings when consecutive identical comments coalesce. Each digest refers to a separate run receipt. A stuck part can also carry a `departure` object with the run ID in `run` and the ordered, nonempty `parts` array of `[number, id]` pairs beginning with that part. Preserve these original identities when links change. A comment that [refers to another](discussions.md) carries positions counted from 1, always of an earlier comment: `thread` is the first comment of the discussion that it belongs to, `edits` the one whose text it replaces. `open` is true if it opened the discussion and false if it settled it, `on` is the passage it is about. Ignore a position that names no earlier comment. Older comments without this field establish only the named part. |
| History event | `at` instant, `by` string and `field` string. Optional `from` and `to` are JSON values, omitted for null. A creation event has neither. A description event can carry the nonempty previous text. A `criteria` event carries in `to` an object with the nonempty arrays `removed`, `added` and `marked`, each of `text` and `done`. A changed text is one removed and one added point, and a marked point has its new state. A new order alone, and every event of an older writer, has the field only. No event is completed afterwards. An event of [several edits](edits.md) carries the strings `request` and `edits`, digests of 16 hexadecimal digits. A change in the same second as the previous one of this issue has `again`, counting from 1. An undo names the `at` of the change it takes back in `undoes`, and its `again` in `undoes_again`. |
| Run | Required string `id`, `member`, `machine` and `started` instant. Optional string `agent` and optional `deadline`, `ended` instants. `end` when present is `finished`, `stuck`, `released` or `expired`. Only the last unended run can hold the claim. A batch part derives its claim from the parent. |
| Run selection and usage | Optional `label_scope` is `"unlabeled"`, a one-key `all` or `any` object containing a name set, `mixed` with an object of the sets `all`, `any` and `without`, `within` with an object of `milestone`, a text such as `m2`, and `labels`, one of the other forms or `"unrestricted"`, or `project` with an object of `project`, its key, and the same `labels`. Absence means unrestricted. Optional `model`, `effort` strings, `sessions`, `messages` unsigned counts and `tokens` use the [usage contract](budgets.md#what-is-recorded). Unknown differs from zero. |
| Run delivery | The legacy `notes_through` unsigned integer defaults to zero. A larger value cannot confirm another clone's notes. Internal `progress_receipts` maps an exact delivery digest to an object with the target `issue` number, optional `plan` and `criteria` integer pairs (done, total), and optional `skipped` reason. A skipped change also needs `fallback` with value `ended`, `detached` or `changed` for checking the fallback comment. An incomplete pair cannot confirm delivery. Store it with the effects under [NF-03/04](storage.md#delivery-evidence). |
| Question journal | Under `policy.questions`, an object with `entries` in issue order and `resume` boolean. A nonempty entry has `text`, `by`, `command` strings, `at` instant, `blocking` boolean and an `answers` array even when empty. Each answer has `text`, `by`, `command` and `at`. `by` is `member`, `member (agent)` or `member (told agent)` for [what the member said](issues.md#questions-and-decisions) and the agent recorded. The same text by a person after that confirms it. The journal, entry and answer reject unknown keys. Question and revision numbers are one-based positions. Without the policy, preserve the property as opaque. |
| Plan receipt | [Creation plans](creation.md) store `version` 1, `key` and `digest` strings, zero-based integer `position`, integer `count` and local reference string `local`. Scope the request to its origin. Recheck every member, including closed issues, before replay. |

A display author may be a member or `member (agent)`. Keep author text intact. Do not infer identity or authority by parsing this text. Generated names, the displayed state, a resolved label group, inverse edges and readiness are projections. The command receipt, run, issue and revision are distinct identities.

## Backend representations

| Store | Physical representation |
| --- | --- |
| [Git](git-backend.md) | `tracker.json`. Issue N lives under `issues/NNNN/` where the directory is floor(N / 100) padded to at least four digits. For 17 use `issues/0000/17.md` together with `issues/0000/17.json` or one complete JSON object without the split marker. A conditional commit publishes the full change. |
| [SQLite](sqlite-backend.md) | `records(path,record,n)` stores a complete JSON text per path or SQL NULL for deletion. `commands(n,tag,id,summary,at)` records accepted commands. The revision distinguishes different histories with the same count. |
| [Server](server-backend.md) | The service owns the SQLite store and serves logical records. Authorization belongs to the service. No project credential is part of an issue. |

The [Git codec](../../src/document.rs) renders a readable Markdown subset, parses it back and writes the unrepresented or unequal values into the JSON remainder. Its `$markdown` array names fields that the parser inferred but the original did not contain. Read the Markdown, remove those inferences and overlay the remaining JSON. Keep both files together. Refuse a missing or inconsistent half. The generated issue view in the checkout is a separate projection. Never reconstruct authoritative data from it.

Private copy indexes, pending input, attempts, read receipts, workflow state and the project registry are outside this shared schema. Keep unsent changes and outstanding commands with the original checkout until settled. A snapshot of the shared records alone cannot recover them.

## Verifying a transition

Before version 1.0 the supported path is the current format and one direct migration from its immediate predecessor. Today that is [2 → 3](formats/format-2.md). Keep [earlier contracts](formats/README.md) for interpretation. An old document is not a promise of direct conversion. Never downgrade a live store.

1. Pause writers in every participating checkout. Settle claims, pending notes, recovery state and outstanding replies. Inspect the complete source revision and [explicit mapping](trackers.md#classifying-an-existing-tracker). Preserve unknown fields. Account for all missing numbers.
2. Approve only that source and mapping. Verify the private backup before conditional publication. It contains `revision` and `records`. The digest is SHA-256 over compact UTF-8 JSON with recursively sorted object keys using the [canonical writer](../../src/tracker.rs). Do not compare the digest with unsorted bytes. On a lost reply repeat the original request with the same backup.
3. Independently compare every issue and the counter, relationships, histories, milestones, labels, claims, readiness and any requested mapping on a fresh read. Restore a backup only into an isolated location. Do not overwrite newer work.

The project's 2026-12-29 conversion retained 127 distinct issue IDs, the complete range 1–127, next number 128, all 61 closed issues, five flat labels, five milestones, one member and ten eligible issues in the same order. No labels were remapped. The first new Component label group was added after verification. Both fresh issue projections contained 316,359 bytes and their canonical digests matched, as did status, label and readiness projections. Private records, revision, token and backup stay out of the documentation.

## Checks

| ID | Observable requirement |
| --- | --- |
| FM-01 | Compare the complete example with ordinary issue creation at a fixed clock and against a freshly initialized SQLite tracker. Round-trip the issue through the split codec without losing any value. |
| FM-02 | The example opens as a sound tracker. An unknown required policy member refuses. [Storage checks](storage.md#checks) and [upgrade checks](trackers.md#checks) cover nested extensions, a missing issue, stale approval, replay and restoration. |
