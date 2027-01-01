# Storage

The rules for issues must not depend on where data is stored. A backend can be replaced without changing commands, output or rules. **Teams on several machines are the normal case**, so the contract assumes that the shared state is far away, slow and sometimes unreachable. One machine is the easy special case.

## The contract

A backend holds the shared state: whole records under a path, and a revision for every accepted change. It offers:

| Operation | Result |
| --- | --- |
| `sync(since)` | The newest revision and the records changed or deleted since the given one. All records if `since` is empty or no longer known. |
| `commit(base, changes, command_id)` | `Accepted(revision)`, `Stale`, `Denied(reason)`, `Unreachable` or `Unknown` |
| `find(command_id)` | A retained receipt, or none. A miss alone is inconclusive when old receipts can expire. |
| `lookup(command_id, since, at)` | Stored, absent through the synchronized revision `at`, or uncertain when the history since first submission is incomplete. |
| `create()` | Sets up empty storage. Refuses if there is something already. |
| `earlier(path)` | Older versions of a record, the newest first, as far as the backend has them. For [repairs](repair.md). |
| `removed()` | Paths with evidence of deletion and their last known values where available. A marker alone can contradict a gap claim. |
| `republish(base, changes, command_id)` | Same conditional write as `commit`. Make every record at the new revision visible even to readers whose earlier copy missed a direct storage edit. |
| `compact()` | Cleans up, or reports that this backend does not need it |
| `put_files(files, now)` | Stores contents under their SHA-256. Unless `now` is set, a backend may publish them only with the next accepted `commit`. |
| `get_files(names)`, `missing_files(names)` | The contents by name, and which of them the shared storage lacks. Neither changes anything. |
| `keep_files(base, names)` | Deletes all other contents, only if the shared state still is at `base` |

Every operation can also return `Unreachable` or `Denied`, for example for missing rights or a protected branch.

`changes` lists records to write or delete. The backend accepts all of them or none, and **only if nobody else has changed the shared state since `base`**. Otherwise it returns `Stale`. That one guarantee is what makes claims and consecutive numbers safe across machines.

`trk` keeps a local copy of the records, updates it with `sync` and reads only from it. A backend therefore never answers queries, which keeps it small.

## Does it fit other team backends?

| Backend | `sync` | `commit` | Contract change needed |
| --- | --- | --- | --- |
| Git branch | Fetch and compare two commits | Push | None |
| [Shared server](server-backend.md) | One request | One request, checked in a transaction | None |
| Hosted Postgres | Read rows newer than a revision | Transaction | None |
| Several copies that accept writes independently and merge later | Works | **Cannot promise `Stale`** | Does not fit, on purpose |

The last kind has no single place that decides who was first. Two developers could both claim an issue or both create `PAY-18` and find out later. No adapter can repair that; it would take different rules, such as random issue IDs and claims that can be lost. A replicated database fits if writes go through one leader.

What a server could do better, as later additions that leave existing backends untouched:

- Announce changes at once. Until then, `trk` calls `sync` at intervals.
- Accept unrelated changes at the same time by comparing only the records a command has read. The contract compares the whole state because the rules of one issue can depend on others.
- Check who the user is and enforce a minimum compatible writer version. Today clients enforce the rules and [refuse incompatible formats and policies](../../src/rules/work.rs). There is no separate minimum writer field. A format bump needs the [upgrade checks](../continuity.md#preserve-this-projects-work-as-trk-evolves) before installation.

The table is a claim until the contract suite passes; git, server and SQLite are implemented for that reason.

## Running a command

```text
state = local copy
loop:
    changes = rules(command, state, now)        # pure: no clock, network or files
    if refused on an old state: sync once, try again
    if refused: report the reason
    commit(state.revision, changes, command_id)
        Accepted    → update the local copy, report the result
        Stale       → sync, wait a short random time, repeat
        Unknown     → sync and check the receipt before applying the rules again
        Denied      → exit code 1 with the reason
        Unreachable → exit code 3, nothing changed
```

Repeating means applying the command again to the newer state, never merging files. Two people changing different fields both succeed. For the same field, the later command wins and history shows both. Replacing a description is the exception: if it is not the text that this agent session was shown last, the command is refused and prints the current one. Repeating the command then replaces it.

For commands that cannot safely be applied twice, retain the original revision with the attempt before sending a change. Check for an exact receipt after an uncertain reply and on restart. A receipt proves storage. A miss permits a retry only if history covers the original revision through the state the rules see. Check again if another process advances the local copy or the write loses a race. If the history is inconclusive, stop without publishing, give an inspection command and keep the attempt. A restored SQLite or server database has a new history even when it contains identical records. After a negative receipt lookup, prove that the original revision still belongs to the history. Record an already fulfilled command locally before replying, including one that needed no change after losing a race. These checks add no backend calls to a first successful submission.

[Numbered requests](cli.md#questions-and-answers) use `ask` with number, exact text, blocking flag and optional delegated origin, or `answer-question` with number, one-based question position, revision or null, and exact text. Keep the claim binding separate from the retry key. For a request already present, preserve the matched question number with the local no-change result. It can later be answered and the same words used for another request. A no-change receipt cannot acknowledge pending progress.

The local attempt key uses `v1-` followed by the first 16 bytes of SHA-256 in lowercase hex over compact UTF-8 JSON `[1, actor, operation]` with sorted object keys. Each operation is an array starting with its verb. Mutations name their targets in order and carry only supplied changes, including explicit null, false and empty replacements. The input excludes generated IDs, display options and evidence subsequently read from the cache. [Fixed vectors](../../tests/suite/retry.rs) protect the ordering and field names. A recognized previous key is a lookup alias only. A matching legacy spelling that could split the text and actor in more than one way cannot prove intent. Keep that marker, refuse the retry and name the inspection command. The client locks and retains the original attempt until delivery. A new option requires an explicit decision about legacy representability. Never drop a supplied option to find an older attempt.

The order of events is the order of revisions, never the time on a machine, because clocks differ. Only deadlines compare clocks, and they allow ten minutes of difference. The actor stays the same through a retry. Sample time inside each decision snapshot, after synchronization. Recalculate relative limits at that time.

A command gives up after 60 seconds (*initial*) with exit code 3.

### Recovery across clones

For [creation plans](creation.md#recover-a-lost-reply), each issue carries a versioned digest of the submitted rows, the request scope and key digest, the row count, position and local ref. The scope, key and position determine its UUID. A retry checks every possible position and surviving stamp before allocating. A missing request requires a complete identity inventory. The digest excludes inherited values, local settings, output choices and the active session. It survives moves, compaction and ordinary edits. BC-03 covers the evidence and its limits.

## Upgrades across clients

Format is a positive integer in the tracker record. New trackers use format 3. Opening format 2 leaves its format and identity unchanged. Format 3 stores the issued issue numbers as disjoint, ordered inclusive ranges under `policy.issued_numbers`. Adjacent ranges coalesce. Keep this evidence in the same commit as the issues. In format 3, refuse unrecognized policy fields before changing or repairing a tracker. A field named `policy` in format 2 is opaque legacy metadata and cannot be overwritten by a mapping. A field that can alter correctness belongs behind this compatibility check. When [label groups](labels.md) exist, `policy.label_groups` maps each label group name to its mode and set of child names. The flat label registry continues to contain each child. A client that cannot enforce this policy must refuse to write.

A writer must check compatibility in the revision it is changing, including on every retry of a move, repair or compaction and before publishing a restored copy. A retained successful reply can confirm an earlier operation. Incompatibility by itself cannot retire an attempt, remove a claim or discard a pending note. The compatible writer preserves additional JSON fields on tracker settings, states, milestones, move records, issues, criteria, plan items, links, comments, progress, history and runs during unrelated changes. An unreadable pending note or incompatible local pending store blocks publication without advancing the delivery count. An ignored rule or an older writer that can discard data still requires a format boundary. External imports reject unknown fields.

[Upgrade inspection](trackers.md#checking-an-upgrade) binds a complete set of logical records, their revision, the requested format and exact settings extension. Preparing a transition can only add the declared settings, update format and append a durable receipt. The project identity and every issue record remain unchanged. The [format-2 conversion](trackers.md#classifying-an-existing-tracker) adds verified issued ranges and, if requested, label groups of existing labels. A recognized mapping must not reuse a reserved name already holding opaque metadata. The transition republishes the verified snapshot through one conditional commit. A store that can change without advancing its revision must also announce unchanged paths again on incremental reads. Immutable histories already identify their contents. No ordinary rebase or retry on a new revision is allowed. Check the stored receipt first even after a later write or truncated command history. A missing receipt with a changed base requires inspection and a new preview.

Before the write, create a private snapshot without replacing any existing file. Reopen it and verify it against the captured source. An existing snapshot is usable only if it matches. A missing, partial or unreadable snapshot cannot authorize a transition. A verified snapshot can initialize an isolated empty tracker. Rewinding an active one would lose work.

On format 3, store the first question and the required `policy.questions` marker together. Writers that cannot enforce [blocking and decision delivery](issues.md#questions-and-decisions) must refuse. Preserve earlier trackers and unrelated metadata. Never enable the rule by reading a tracker. A session's existing evidence survives the addition of local answer receipts. Reuse the issue and session receipt transaction for answer delivery. Fingerprint each actual question and latest answer, including the immutable issue identity. Record only the decisions in a delivered reply. Changing an unrelated question cannot validate one omitted from that reply. Preserve typed question data separately from an older issue extension named `questions`. Refuse to enable the journal over earlier use of its reserved storage name `tracker_questions`.

## Confirmed and pending

| Kind | Commands | When success is reported |
| --- | --- | --- |
| Confirmed | Everything except ordinary local notes, including `flush` and `note --flush` | After the shared state has accepted it |
| Pending | `trk note` without `--flush` | After it is saved on this machine. `trk` keeps these notes itself, the same way for every backend. |

The next confirmed change can carry pending notes. A sender can also try after a refusal. A command ending a run includes its pending progress in that decision or leaves it for later delivery. A fresh read does not prove delivery. See the [pending-note study](../research/local-tracking.md#pending-notes).

### Delivery evidence

- An explicit [checkpoint](cli.md#confirming-progress-before-handoff) selects pending prefixes in one local transaction, together with a new note if supplied. Keep the selected rows, origin and intent until a successful reply. Match a standalone retry by tracker, checkout and delegation. A combined retry must also match the initiating member, agent and supplied input. A terminal session change alone cannot retarget those notes. Interruption after automatic delivery or local acknowledgement must still yield the original confirmed outcome. A later arrival never changes that selection. Never re-enqueue the same input against a successor run.
- Publish all of them with one conditional change. Recheck on contention. A rejected selection publishes none of the remaining notes. Existing confirmed effects stand. For remote Git confirm acceptance on the tracker branch. For local storage confirm acceptance on this machine. A verified empty local selection with no outstanding checkpoint requires no backend contact. Distinguish an unreadable queue, a missing proof and an unknown result from an empty queue.
- Save validated progress and the local claim together. Bind its original author, tracker and issue identities, run and start, target part, order, original plan wording and input to a unique delivery identity. Local order does not establish order across clones. Confirm the exact content and stored outcome on the original run in the same revision as its effects. Shared receipts are internal additive data preserved by compatible format 2 and 3 writers. Never advance or trust a legacy high-water mark to confirm new work.
- Deliver authorized prefixes in order in one conditional change. Retry against the current revision. A prior receipt prevents a second application even after a later edit or takeover. The run ID must identify exactly one run across all issues. For a skipped change, require both the receipt on the original run and exactly one matching fallback on the target. Reproduce its entire text from the saved cause, skipped change and original note. Verify the original author and explicit non-handover marker. A comment carrying the right identifier alone is insufficient. A partial restore of either side stops delivery. Delete only matching local rows after confirmation. Refuse missing evidence, unsupported data or identity conflicts without publishing a part of them. Keep the queue on failure. Restrict earlier local clients while protected progress waits.
- On the same claim, apply unambiguous marks by original wording. Keep valid criteria when another criterion disappears. Do not overwrite another plan or next step from an older basis. If the run ended, the part left its batch or progress can no longer be applied, preserve the affected work with its original wording in an attributed comment on the original issue. When a queued plan would no longer be delivered as written, refuse new numbered ticks against that plan and show the current steps. Consecutive identical fallback comments by the same author share one visible entry but keep each receipt. Never change a successor's progress. An old queue lacking the evidence for safe delivery stays on its original machine for reconciliation.

There is no offline mode for confirmed commands. Reading still works offline and says how old the data is.

## Freshness of reads

`trk show`, `trk ls` and `trk questions` use the local copy if it is at most 30 seconds old (*initial*), otherwise they refresh first. `--fresh` always refreshes. Claims need no fresh read, because a stale one is caught on commit.

## Backends

| Backend | Real use | Status |
| --- | --- | --- |
| [Git branch](git-backend.md) | A team without a machine to host anything | Milestone 1, the default |
| [Server](server-backend.md) | A team with one machine that is always reachable. The best choice when available. | Milestone 1 |
| [SQLite file](sqlite-backend.md) | One machine, also offline and without a git remote | Milestone 1 |
| [Files in the checkout](folder-backend.md) | One person whose issues are committed with the code | Added 2026-12-30 |
| Hosted Postgres | A team that wants a hosted database | *Later* |

**Why three from the start.** A contract with one implementation takes the shape of that implementation. The first draft, written with git in mind, already assumed that every backend has a full copy to read from. The three differ in what matters: git compares commits, the server answers requests, SQLite uses transactions. They also check each other: the same commands must give the same replies, and a difference is a bug in one of them. Most tests run on SQLite, because it is the fastest.

Failures are hard to produce on demand. A test wrapper around any backend therefore returns `Stale`, `Denied`, `Unreachable` and `Unknown` on demand, with and without the change having been stored.

**Rules for the adapter:**

- Outside a backend's own module, nothing asks which backend is in use, and nothing mentions branches, commits, tables or files.
- Settings of a backend are read and checked by the backend. The rest of `trk` passes them on unread.
- A new backend needs its module, one entry in the list of backends, and a passing contract suite. If it needs more, the contract is wrong.

**When to switch from git to the server:** as soon as a machine is available. At the latest when claims regularly take more than five seconds, or people need to see changes within a second.

## Local copy

All processes of a clone share the local copy. With healthy backend data, deleting the copy loses nothing. Pending notes live separately. If shared records are damaged, keep the copy. A refresh can remove a missing issue from ordinary reads while retaining its earlier version for [explicit repair](repair.md#while-something-is-broken). A new record there or a replacement of the shared history invalidates this recovery evidence.

It lies in the user's data folder, `~/.local/share/trk/`, in a subfolder per clone and tracker, not in the clone's git directory. Codex protects the git directory against writing by default, so a tracker without git could otherwise not be used inside its sandbox ([research](../research/agent-sandboxes.md#where-to-store-data)). It is kept per clone and not per remote, because a revision of the git backend is known only to the clone that fetched it. The subfolder is named after the tracker's key, so notes that wait still arrive after the tracker has [moved](trackers.md#creating-and-moving).

It is an SQLite file for every backend, because commands need only open issues and single records. With 100,000 issues, reading the 300 open ones takes 4 ms and one issue less than 0.1 ms (2026-12-27). Reading 12,500 issues whole took 290 ms.

## Several repositories on one computer

An issue often needs changes in several repositories. Those that use the same tracker share what an agent needs to go on in any of them, without a setting.

- **Shared:** claims, notes that wait, what a session has been shown, and interrupted commands with the texts of `trk edit`. So a session claims in one repository, and notes, finishes or repeats a command in another. Everything that protects a claim within one clone, such as the session it belongs to, holds across them in the same way.
- **Each its own:** the local copy, because a revision is known only to the clone that fetched it, [private drafts](drafts.md), what was collected on the screen, and the queue.
- **The same tracker** has the same key and the same address: the repository and branch for Git, the address of the server, or the file. `git@host:team/x.git` and `https://host/team/x` are one address, also with the port and the path `/scm/` of a Bitbucket server. What the trackers contain does not count, because a copy for trials looks the same. A tracker in the files of a checkout is never shared, because each checkout has a state of its own.
- **Where it lies:** a repository alone keeps everything in its own folder. With the second one, all of it moves to a folder that belongs to the address and to no repository, `~/.local/share/trk/shared/`. The command that notices this brings every repository there that no other command uses at that moment.
- **Joining:** claims and waiting notes of a repository that has worked alone come along. An interrupted command is bound to its folder, except in the first repository, which brings all it has. Another one with such a command joins as soon as it has been repeated, and until then a refusal names it and the way out.
- **Another address:** state belongs to its address, and nothing ever leaves there. A repository that is pointed elsewhere uses the folder of the new address and finds everything again when it comes back. If it was alone until then, its state gets the folder of the former address first. If the new address has no folder yet, it starts as a copy, because a tracker that has moved and a copy of it for a trial look the same: after a move everything has come along, also what others add to the old folder before they follow, and after a trial the original is untouched. Copied claims that the new tracker does not know are left out. If something waits for the former address that did not come along, `trk flush` and each refusal say so. An address that has changed and cannot be read ends the command, because its notes could go to the wrong tracker.
- **Cost:** a repository alone on its computer reads two small files and one list of folders. Git is asked for the address at the first use and after each change of `.git/config`, which takes two or three short processes, and otherwise never.

## Checks

The same suite runs against every backend, directly and through the wrapper that injects failures.

Machines are simulated on one computer: for git by separate clones of one local repository, for the server by several clients of one local process. This proves the order of changes and that none is lost. It does not prove behavior on slow networks, with real git hosts, with other git versions or on other systems.

| ID | Check |
| --- | --- |
| ST-01 | Of several commits with the same base, exactly one is accepted. |
| ST-02 | A rejected commit leaves no trace in the shared state. |
| ST-03 | If the reply to an accepted commit is lost, repeating the command changes nothing further. |
| ST-04 | Simultaneous writers lose no acknowledged change. For backends that share between machines, each runs in its own clone. |
| ST-05 | Pending notes survive a crash and arrive once. |
| ST-06 | All records copied to another backend give the same output for every read command, and the next issue number continues. |
| ST-07 | After deleting the local copy, every read gives the same result and pending notes still arrive. |
| ST-08 | A long random sequence of commands, with fixed time and IDs, gives identical replies on every backend. |
| ST-09 | A test fails if code outside a backend's module refers to that backend, apart from the list of backends. |
| ST-10 | Machines whose clocks differ by five minutes agree on the order of events and take over no running claim. |
| ST-11 | A receipt matches the entire ID. Manual commits never displace a retained command ID. A late original after a negative lookup wins only once. A lost no-op reply, restoration without receipts or compaction that discarded evidence cannot turn a release or comment into a new mutation. An attempt's first revision does not prove which revision its last proposal used. |
| ST-12 | Unambiguous old keys and versioned keys for the same request recover the original ID. A lossy text and actor boundary cannot acknowledge another request. The versioned digest is independent of incidental formatting and of future omitted options. |
| ST-13 | Preserve nested extension values and types during unrelated changes. External import rejects unknown nested fields. Keep unsupported local notes and pending state intact. When upgrading or alternating compatible clients, keep uncertainty from interrupted reads without invalidating a later confirmed description. A projection with no description followed by an older client's interrupted full read cannot establish that an empty description was seen. |
| NF-01 | A combined checkpoint saves first and confirms only the original run in one invocation. Verify visibility, recovery guidance, ratios and news on each backend. |
| NF-02 | A known empty selection needs no Git process or backend request. A confirmed prefix needs no further push. Uncertain delivery must check evidence. |
| NF-03 | Save progress and local claim together. Protect automatic and explicit delivery against equal or reversed sequence numbers in different clones, malformed data, incompatible queues, changed identity, unauthorized runs and concurrent arrivals. |
| NF-04 | Apply an exact note once across retries and intervening changes. Preserve original author and evidence after takeover, plan changes, ambiguous criteria and detached parts. Check partial restores, repeated fallbacks and changes before a second tick. Verify ordinary note, finish and refusal paths. |
| ST-14 | Bind a settings extension to the complete revision, preserve the original in a verified private file and apply once. A warm reader must observe every approved path before a later write can change it. Repeating after a lost reply, competing changes or compaction cannot overwrite later work. |
| ST-15 | Preserve a compatible earlier format during ordinary writes. Refuse malformed allocation records and unknown policy. A repair cannot fall back to settings that predate the current policy, including when a later merge recorded a valid allocation alongside a damaged unrelated field. |
| ST-17 | Contents of files are kept apart from the records under their digest. No synchronization carries them. They arrive with the command that names them or not at all, repeating stores nothing twice, one that is missing holds up no other, and cleaning up deletes only what no record needs at the checked revision. A cleanup that has deleted something makes every older decision stale. |
