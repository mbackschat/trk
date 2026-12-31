# Upgrade safety and client compatibility

Evidence and decisions for [keeping existing work](../continuity.md#preserve-this-projects-work-as-trk-evolves), 2026-12-28. This is about the product across all supported backends. No project tracker or code history was migrated.

## Lessons from Linear

Linear's [import guide](https://linear.app/docs/import-issues) separates review and mapping from import. Reimporting from the same source into the same team skips previously imported issues. The guide describes a limited window to delete an import and acknowledges that unmappable concepts may be lost. [Workspace exports](https://linear.app/docs/exporting-data) list issue fields and allow private teams to be omitted. Neither document promises an internal rollback or a backup of local in-flight commands. No workspace was accessed.

trk adopts a read-only preview, explicit mapping, a clear destination and repeatable application. A data upgrade has stronger obligations than importing another tool's issues. It must preserve existing identity, local recovery and concurrent changes. A projected list or Markdown export cannot do that.

## Independent review of the upgrade

The author requested an independent design review before implementation. The reviewer read commit `0d19069` and ran no commands against trackers. The following table separates observed code paths from proposed safeguards. The observations refer to that revision unless qualified.

| Failure sequence | Evidence and decision |
| --- | --- |
| Upgrade the program after a stored command loses its reply. A new unused Rust field can change a debug string and the repeat looks new. | [Issue commands](../../src/cli/issues.rs), [edit](../../src/cli/edit.rs), [milestones](../../src/cli/milestones.rs) and [attempt keys](../../src/tracker/attempt.rs) used debug output. Freeze stable, versioned semantic input. Keep a bridge for recognized earlier attempts, including the original actor and session rules. A warning after a duplicate would be too late. |
| A writer changes an assignment after preview. Ordinary write retries could reapply the plan to different records. | [Tracker retries](../../src/tracker.rs) intentionally re-evaluate stale operations. Pin an upgrade to the exact preview, mapping and source. Recognize an already-applied result before deciding that its preview is stale. An intervening ordinary write requires another preview. |
| A claim crosses the upgrade. An old client acts before it encounters the format refusal. | Check shared claims in the same revision as the transition. [Moving a tracker](../../src/rules/people.rs) previously checked only claims. No process can enumerate all offline clones. Preserve pending notes and retry markers, document operator coordination, and refuse incompatible submissions upon reconnection. |
| Rewind to an earlier backup after new issues or handovers. Their numbers or eligibility could be reused. | Preserve every raw record of the previewed revision in a separately verified file before the one conditional write. Open a copy in isolation and correct forward. A record snapshot omits backend command history and machine-local state. The [repair procedures](../specs/repair.md) have different purposes and retention. |
| After converting labels, repair restores an issue from before the restriction. | [Repair](../../src/rules/repair.rs) may draw earlier fields from history or a cached copy. Require a clean preview. Validate the proposed repair under the current format before accepting it. Refuse ambiguous assignments and preserve the original evidence. |
| Put a new number at the top of a Markdown issue. A previous client reads it as text, then an unrelated change rewrites its type. | [The reader](../../src/document.rs) defaults an unknown header to text. In format 2, additive fields must be safe in the JSON remainder and have semantics an old writer can ignore. [Tracker, Issue and Run](../../src/rules/records.rs) flattened extras in the baseline. Earlier clients can still lose nested data. An incompatible invariant requires a format boundary even if the stored bytes still parse. |
| A stale move closes a newer tracker, or compaction discards its accessible history. | [Close](../../src/rules/people.rs) deserialized settings directly. [Compact](../../src/cli/setup.rs) delegated to a backend whose [Git check](../../src/storage/git.rs) checked file existence at each candidate tip. Also check [restore](../../src/cli/doctor.rs) before publishing a local copy. Bind any destructive operation to the revision whose version was checked. Previously installed clients do not gain these fixes retroactively. |

The review also noted the duplicate RP-10 check number. The identity guard became [RP-13](../specs/repair.md#checks) in the intervening work.

## Acceptance and cost

A client that understands both formats opens existing data without rewriting it. A feature explicitly changes format when its guarantees demand it. Preserve an integer `format` in the tracker record so legacy readers can detect incompatibility before interpreting new data. An old agent should get a short refusal with a next action, without retrying a forbidden change. Installing a binary alone must not migrate a project.

A person previews once and applies once. Use a short summary with the first conflicts, a remaining count and a way to inspect details. A stale preview costs a fresh read. Normal compatible operations should require no additional agent invocation or reply text. Measure elapsed time and Git subprocesses separately, including backup verification. Tests use disposable Git, SQLite and server fixtures with synthetic data. A real tracker conversion requires separate authorization.

## Recovering interrupted commands across upgrades

On 2026-12-28 the installed client and the pre-change candidate produced the same six unversioned keys. An added optional field would change derived Rust debug text even in requests that omit it. The [CLI](../../src/cli/intent.rs) now identifies a request by supplied values and keeps the previous spelling solely for lookup. The [storage contract](../specs/storage.md#running-a-command) fixes the encoding. [CL-31 and ST-12](../../tests/suite/retry.rs) check independently derived versioned vectors and the keys recorded from the installed executable. An edit that explicitly clears an assignee cannot consume a pending title-only change. An omitted priority and explicit none can have different effects.

A disposable local Git remote received each operation with stdout closed. A second process repeated the same CLI arguments from the same clone. Both installed-to-new and new-to-new retries found the original issue, change or claim. The retry used its existing evidence even when the earlier marker contained just the tracker name. No additional read or flag was needed. A settled request frees its key for a new intention. Claims also distinguish sessions. The retry window remains one day. A downgrade, a different clone or removal of the local attempts directory loses this protection. An old binary cannot discover a new key.

| Command | Ordinary reply bytes, both | Installed / new ordinary ms | Installed-to-new retry ms | New-to-new retry ms | Retry bytes, both |
| --- | ---: | ---: | ---: | ---: | ---: |
| Create | 45 | 575 / 492 | 325 | 262 | 45 |
| Mark a criterion | 50 | 367 / 308 | 243 | 253 | 92 |
| Replace a passage | 51 | 327 / 344 | 255 | 255 | 92 |
| Rename a milestone | 16 | 330 / 450 | 234 | 252 | 16 |
| Group an existing issue | 39 | 360 / 380 | 225 | 214 | 39 |
| Claim | 66 | 344 / 350 | 241 | 244 | 66 |

Each ordinary action took one invocation. A lost reply took two including recovery. These are elapsed samples including Git, with Trace2 on the ordinary path. The first untraced installed create with a lost reply reached 1,200 ms during a full check. Repeating it on an isolated local remote took 455 ms. The traced ordinary create took 13 top-level Git processes and 175 ms inside Git on the installed client, 13 and 148 ms on the candidate. Subsequent measured operations used nine each. The initial outlier is unexplained. No hard latency bound, provider token saving or live-host claim follows from these samples.

## When an old key cannot separate author and text

On 2026-12-29, in isolated SQLite projects, the earlier executable stored `Ready` as Bob Smith with output closed. The installed client at `f745f84` reported success to Smith for `Ready Bob` even though only Bob Smith’s comment existed. Both spellings had the same old input, with the text and actor joined by a space. The old comment key was `10ca25fa090cc3fd` and the answer key was `bdcb66370d9c4203`. Both [regressions](../../tests/suite/retry.rs) check the records, exit status, recovery command and retained marker for either caller.

A disambiguating read cannot establish which earlier request a marker represented, especially after later edits. A matching unframed key with more than one possible boundary now stops before any submission, leaving the marker for its original retry window. Confirm the result with `trk show ID --comments --fresh` before deciding on a new change. The same guard uses history for a supplied release identifier. The versioned representation already separates these fields.

The failing retries took 108 ms for a comment and 79 ms for an answer. After the change the resubmissions took 74 and 45 ms respectively. Each refused in 136 bytes and required one inspection, 77 bytes in 14 or 11 ms. A subsequent distinct request completed in one invocation (35 or 37 ms). These are single process-through-exit observations. The six unambiguous journeys retain their one-retry budget.

## Older read evidence

An older CLI wrote some fields as seen without delivering them. On an isolated Git remote, an old `next 1 --json name` hid a nonempty description. A finish with the same binary accepted the work anyway. A separate numbered edit wrote the new order after the output pipe closed. Asking to remove the original first point then removed the other point. Both outcomes were incorrect.

The new client leaves claims and pending notes in place. It keeps older observed claim IDs for take-over checks, distrusts old descriptions and treats older lists as unconfirmed until the user sees the current order. A newer read can supersede this uncertainty. Another old-client update invalidates that read. These checks protect the newer client. They cannot change what an old binary accepts. See [the upgrade and interruption tests](../../tests/suite/cli.rs) and [the selection rules](tracker-review.md#ordering-reads-and-acknowledgments).

| Local bare Git journey on 2026-12-29 | Old CLI | Old then current CLI | Longest upgraded call |
| --- | --- | --- | ---: |
| Projected claim and handover | 2 invocations, 74 bytes, 1,538 ms, hidden text accepted | 3 invocations, 117 bytes, 1,490 ms, requested confirmation | 579 ms |
| Remove a point after a lost change to numbering | 1 invocation, 42 bytes, 762 ms, wrong removal | 2 invocations, 134 bytes, 860 ms, verified removal | 483 ms |

An earlier run concurrent with tests took 1,619 and 934 ms for the old client. The upgraded journeys took 4,320 ms including 1,378 ms in Git and 3,111 ms including 953 ms in Git. Individual commands reached 1,719 and 1,871 ms. The longest single Git processes were 388 and 365 ms. The isolated rerun above measured 327 and 191 ms in Git for those upgraded journeys. The corrected claim reply also stopped repeating 44 unnecessary bytes. The sample does not isolate a cause for the original latency. No provider ran.

### Interrupted reads across releases

A review identified a third generation of read evidence worth checking. SQL from `92d6ce5` could replace an interrupted reply with a partial read and leave neither description nor open marker. The missing value could then be mistaken for an intentionally empty description. The [named-session fixtures](../../tests/suite/cli.rs) reproduce an unseen deletion during migration, after the intermediate client already opened the database, and when the previous client is still used alongside the new one. All three incorrectly accepted handover before the change.

The local store marks pre-existing missing text as uncertain once. A trigger preserves the same warning on later superseded replies. A genuinely unknown previous read can cost one conservative refusal. An explicitly confirmed full description, including an empty one, is sufficient even when the client that printed it cannot clear the new flag. The correction stays within [BU-16](../specs/budgets.md#checks). No new Git access or preview command is required.

## Testing the format boundary

On 2026-12-29 MEDIUM reviews identified write paths outside ordinary issue changes and checked how nested fields and local work survive recovery. The [maintenance fixtures](../../tests/suite/repair.rs) and [transition fixtures](../../tests/suite/upgrade.rs) use synthetic tasks on disposable stores. No live conversion ran.

| Observed before the change | Check and decision |
| --- | --- |
| A title edit or milestone rename discarded extension values in states, milestones, criteria, comments, links and history. | The same SQLite probe retained all six objects including their arrays and booleans. Moving a criterion kept the extension with its text. A repeated URL kept one link. Refuse unknown import fields even when empty. |
| A pending note from an incompatible client could be skipped, then cleared by the following delivery. A local database tagged with a newer version still accepted a comment and delivered pending work. | Validate pending data before advancing the delivery count and before opening an unsupported pending store for ordinary commands. Preview opens it read-only. In the regression, a compatible client can still deliver once. |
| Compaction raced a newer format and replaced its accessible history. An older copy could republish an incompatible tracker after deletion. Repair could search past incompatible settings for an earlier readable version. | Check the exact revision used by each publication. A racing Git writer leaves the newer tip and history intact. Stop at a version boundary even if an earlier record could be read. Use the same rule for registration, moving a tracker and recovery. |
| An early review suggested `show --versions` bypassed compatibility. | The existing command checks settings before returning the versions. A SQLite probe against synthetic format 99 refused in 17 ms. No second check was needed. |

### Interruption, evidence and recovery

The [preview](../specs/trackers.md#checking-an-upgrade) inventories one fresh shared revision. A settings-only rehearsal advances to invented format 99 with an explicit policy object. The approval digest binds the complete source including the revision, the target version and the policy. A different mapping or a new revision requires a new decision. An existing backup must match and be private. A broken or unrelated file remains intact. A failed request retains the backup. A lost response is checked against an enduring receipt in the same commit, including after another edit or history compaction.

The nine-issue fixture spans the standard states, unset and explicit priorities, punctuation in labels, a batch, a dependency, related work, criteria, history, notes, a prior run and two milestones. The original, separately restored and upgraded records compare by full value except for the declared settings changes. A fresh reader of the restored tracker returns issues 2 and 8 in that order. A format-2 client refuses the upgraded tracker. The test retains a newer title when retrying from the saved copy. A second writer obtaining a claim during the transition wins the race and the format stays unchanged.

This is a logical record backup. It cannot restore another clone’s drafts, pending work, command history or workspaces. Clients predating the maintenance checks must be replaced or taken out of service before a real transition. A project with unreachable participating clones cannot infer their readiness from one successful preview.

### Gaps left by imports

A MEDIUM review compared [TR-07](../specs/trackers.md#checks), the [import fixture](../../tests/suite/cli.rs), [repair](../../src/rules/repair.rs) and [identity validation](../../src/tracker/copy.rs). An import can legitimately leave gaps below the high-water mark. Native creation issues the next number. The fixture creates 1, imports 9, 116 and 117, fills 8 and allocates 118 next. An interrupted create with its UUID present can recover that exact issue. In format 2, an unpublished create with no match cannot prove absence when the allocator has gaps.

[Two SQLite cases](../../tests/suite/repair.rs) import issue 9, with or without a lost issue 1. A previously observed record or history can prove that 1 existed. Silence after compaction, restore or on a fresh machine cannot prove that 1 was unused. The identity `imported-9` proves nothing about 1. A preview should name the first unexplained number and direct the operator to compare evidence. Guessing would risk redirecting references. Reads remain available.

### Evidence for number allocation

[Linear’s issue guide](https://linear.app/docs/creating-issues) describes team-local, consecutive numbering. [Moving an issue](https://linear.app/docs/creating-issues) preserves resolution of the old identifier even though the destination gives the issue a new one. The [import guide](https://linear.app/docs/import-issues) offers mapping and a confirmation step. The public guides do not promise arbitrary late filling of sparse imported numbers or specify how to recover a missing local record. trk’s [import contract](../specs/trackers.md#import) explicitly preserves source numbers. An issue reference must never silently change target.

Range evidence belongs with shared settings. Recording issued numbers positively allows an import of 999,999,999 to save one range and lets repair find that exact missing number without scanning the preceding space. Storing only the highest number loses the distinction. A cache alone would leave a fresh clone unable to make the same decision. Keeping the evidence only on the issue would lose it on deletion. Update the ranges in the same transaction as the issues and compare both the count and range membership during recovery. Counting by itself cannot detect a substituted issue.

An earlier compatible writer would preserve arbitrary new settings yet ignore the allocation rule. Require a format boundary for this evidence. An existing tracker remains usable in its earlier format. The narrower refusal on an old unexplained gap trades an extra operator decision for protecting a potential earlier reference. A full rollback of all records and settings still requires independent evidence.

**Open** — A format-2 import with unresolved gaps may require an explicit operator decision. A [creation retry](bulk-creation.md#recovery-and-compatibility) checks surviving UUIDs and request stamps. An incomplete allocation inventory blocks recreation. If a rollback removed all three forms of evidence, reconcile the original backup.

### Checks on allocation evidence

On 2026-12-29 the [isolated cases](../../tests/suite/upgrade.rs) and [command fixtures](../../tests/suite/repair.rs) reproduced two different errors. Retrying an unpublished creation on a valid sparse tracker stopped at a gap. Import was willing to substitute a new record for a lost one. Without another copy, repair could even discard a reference to a missing blocker. Recovery now preserves the reference. An issued number with no surviving record requires a trusted copy. A damaged counter behind the last recorded number cannot make it available again. A counter ahead of the evidence needs reconciliation.

A HIGH review of the format-99 rehearsal distinguished old-reader refusal from a compatible reader's behavior after a change. The additional fixtures compare the same nine records in supported formats 2 and 3, including the ordered eligible issues, assignee, completion, run history, punctuation and an unclosed milestone containing only completed work. Both allocate 10 next. A separate clone sees a single recovered note and handover after an interruption. A racing claim invalidates the transition. These tests use independent fixtures. TRK-95 owns comparing the result of an actual label mapping and its collisions.

The old reader was the installed release build at `634f883`. The candidate used a debug build and Git with a local bare remote. These are individual process wall times through exit, with tracing. Each row used one invocation. No real project data was converted.

| Scenario | ms | Reply bytes | Result |
| --- | ---: | ---: | --- |
| Candidate imports 999,999,999 and 9 into format 3 | 543 | 35 | One publication |
| Candidate previews the new tracker in JSON | 332 | 245 | No blocked entries |
| Old writer creates, repairs or compacts on format 3, each separately | 680 / 648 / 312 | 112 each | Refused, same revision |
| Candidate fills 8 | 521 | 35 | No renumbering |
| Candidate creates the next native issue | 479 | 29 | PAY-1000000000 |
| Candidate writes to a format-2 tracker | 374 | 19 | PAY-2 |
| Candidate previews the old tracker in JSON | 297 | 236 | Still format 2 |
| Old writer resumes after candidate | 365 | 21 | PAY-3 |

On the configured project remote a 14-issue dependency read and a nine-issue criteria read took 1,047 and 1,021 ms with fetches of 776 and 753 ms. A warm five-issue verification took 319 ms. Claiming TRK-109 took 1,907 ms including a 1,491 ms push. Five criteria updates and four handover or state writes took 1,906–2,244 ms each, with pushes of 1,492–1,731 ms. The transport dominates these over-one-second commands. The combined read and shared state change amortize the transport. Independently issued writes still need a confirmed publication. No provider token count was measured.

### Measurements

Elapsed time covers startup through exit. Git figures sum the elapsed times of root Git commands from Trace2, including their children once. The figures below are individual local samples on 2026-12-29 comparing installed and debug executables. They verify compatibility and output budgets. They cannot establish a speedup.

| Local Git workload | Invocations per attempt | Reply bytes | Elapsed ms | Git ms |
| --- | ---: | ---: | ---: | ---: |
| Compatible two-issue read, installed `92d6ce5` | 1 | 115 | 110, 153 | 4, 4 |
| Same selection interleaved with the new client | 1 | 115 | 172, 183 | 3, 5 |
| Fresh compatibility preview | 1 | 180 | 410, 486 | 66, 78 |
| Fresh JSON preview with digest | 1 | 236 | 290, 381 | 57, 85 |
| Retry a claim on an incompatible store, earlier executable | 1 | 49 | 825 | 198 |
| Same refusal, preserving the original attempt | 1 | 112 | 460 | 114 |
| Refuse unsafe compaction | 1 | 112 | 203 | 35 |
| Refuse unsafe restoration | 1 | 112 | 142 | 28 |

Before the final wording change, two previews took 292 and 346 ms for 181 bytes each. The corresponding JSON replies took 257 and 421 ms. The warm reads ran three Git commands each and the fresh preview ran seven. Both binaries could read the tracker in alternation. All four selections and four inspections left the same shared tip. The new refusal adds 63 bytes to say how to keep pending work safe. The earlier failed-claim path made 27 Git calls, including a redundant attempt after discarding its marker. It now makes 15 in this case. Earlier untraced probes of the incorrect claim retry and restore took 2,336 and 1,349 ms. The repeated traced examples took 825 and 490 ms on the earlier path. The original breakdown is unknown.

### Old command identities

The old release key could not distinguish an absent run guard from an empty one. After the first release lost its reply, a second claim followed by `release 1 --run ""` consumed that receipt. Retrying the original release then ended the new claim. The fixed SQLite probe rejected the empty guard in 11 ms and 25 bytes with exit 2. The real retry confirmed the old result in 21 ms and 99 bytes. The new claim remained active. Both cases used the preceding executable to write the first request.

The extra fields on links must not change the identity of an interrupted command. The real older client’s `new --link` and `set --pr` lost replies after 99 and 60 ms on SQLite. Retrying with a compatible reader took 111 and 22 ms with 23 and 125 reply bytes. The [fixed vectors](../../tests/suite/retry.rs) now cover eight operations. A caller still needs one retry and no preliminary lookup when the old form is unambiguous. Token effects remain unmeasured.

### Partial restoration and interrupted moves

A 2026-12-29 review of TRK-109 reproduced two failures with stale but individually valid settings. Restoring settings from after issue 1 while issue 3 still referenced the missing issue 2 allowed another issue to inherit number 2. A high imported number could conceal the same disagreement below it. Compare the surviving paths with the ranges before allocating, including imports. This reads the local projection without fetching issue bodies. A missing record inside a known range still reserves its number. Without a surviving contradiction or historical evidence the settings alone cannot prove that part of a restore is missing.

The [repair fixtures](../../tests/suite/repair.rs) also exercise settings damage and loss of a record together. Read deletion history when settings need reconstruction, even before the missing list can be computed. One repair can recover both. The [move tests](../../tests/suite/upgrade.rs) keep the same counter and surviving issue IDs on two stores. Dropping the reservation for PAY-1 must keep both stores and the local selection unchanged. A destination that has assigned more numbers remains valid. Compare intervals without enumerating the gaps. Both paths use one command without a preliminary lookup. Shared allocation evidence alone cannot prove ancestry between arbitrary stores.

### Recovering all evidence in one repair

On 2026-12-29 HIGH review and MEDIUM [recovery fixtures](../../tests/suite/repair.rs) exposed further losses. The comparison with [Linear](#lessons-from-linear) concerns stable identifiers and behavior. The recovery rules are local decisions. The following cases ran on disposable stores.

| Evidence | Failure reproduced | Decision |
| --- | --- | --- |
| An active claim on 2 and a link from 1 to 3, with old settings and both targets deleted | Only 3 returned. The old run ID could then be used on another task. | Include every absent record supported by deletion history. Follow its own dependencies. Recover settings, issues and reservations together. |
| A reference to a lost issue after restoring old settings | Removing the link made the number and run look unused. | Check removed relationships against the original records before saving an edit. A refusal names the missing record in both supported formats. |
| Imported 9 referenced missing 2. A second store also had an imported 9. | Matching IDs and settings after an interrupted move allowed a redirect without 2. | Check source records before closure and after an interruption. Check the destination independently before replacing the local selection. Preserve the existing closure on refusal. |
| A merge recorded the next reservation with a broken finish state, followed by unreadable settings | Looking only at entirely valid settings skipped the newer reservation. | Repair the nearest identifiable settings without borrowing older allocation policy. Without a trusted record for a positive reservation, stop. |
| A legacy import at 100001 followed by deletion | The first 100000 potential gaps filled the diagnostic limit. | Count unproven gaps separately from actual losses. Use deletion evidence before displaying the bounded sample of gaps. |

An additional test starts from a new clone when only deletion history remains. In a separate warm-copy probe, a fresh read had already synchronized the loss. The previous healthy-looking settings covered just one issue. The diagnostic took 420 ms including 126 ms in Git and named the second issue. A single repair call took 716 ms including 242 ms in Git, with two fetches and one push. The reply used 61 bytes. The issue ID, fields and original claim matched. An unrelated creation received number 3. No model calls were required.

History can supply evidence only while it exists. This recovery check is part of `doctor`. An ordinary new command does not scan all earlier commits. If records, references and reservations were all rolled back, inspect the original history before allocating, compacting or moving. No local rule can reconstruct a missing identity after all evidence is gone.

### Cost of an unchanged Git revision

The 2026-12-29 [warm read fixture](../../tests/suite/efficiency.rs) found that even an unchanged fetched tip caused an object existence check, an ancestry query, a tree comparison and an empty object read. An empty deletion history could start another empty object read. Equal commit IDs prove the tree did not change. Keep the remote fetch, skip the redundant work and verify the next external change appears. The recovery diagnostic still compares the ordinary copy with a complete one.

| One invocation on local Git | Commands before / after | Wall ms before / after | Git ms before / after | Reply bytes both |
| --- | ---: | ---: | ---: | ---: |
| Fresh read of one title | 9 / 5 | 287 / 123 | 50 / 25 | 17 |
| Healthy doctor check | 15 / 10 | 465 / 273 | 92 / 52 | 24 |

Each sample is a single debug-client observation. The reduction in Git work is independent of model cost. The number of agent calls, arguments and returned bytes stayed the same.

### When the last copy is at risk

On 2026-12-29 a HIGH review identified three different failures. MEDIUM supplied the [repair regressions](../../tests/suite/repair.rs). The failures reproduced along with the [move regression](../../tests/suite/upgrade.rs).

| Case | What failed | Guard and decision |
| --- | --- | --- |
| Direct SQLite deletion plus a reference to another absent issue | Reloading the local copy before publishing a repair discarded the only trace of a claim when the repair was refused. | Plan from the fresh snapshot. The normal accepted change updates the cache with every difference. A second attempt after correcting the unrelated reference or removing a write refusal can still recover the issue and run. |
| Damage, then Git deletion and an older settings file | Filtering deletion parents for readable objects could hide a deletion or restore an older unclaimed copy. | Keep evidence of the latest deletion. Consult both files at each revision, stopping at an earlier absence. If the last readable version is available, warn of possible loss of newer changes. A different known identity, unreadable recreated data or exhausted history cannot justify restoring a previous occupant. |
| Interrupted move with a misplaced issue | The retry accepted a record found solely at another number's path, including an issue added after copying. | Require canonical paths on both sides before changing the clone configuration. A refusal preserves the source closure and existing destination. |

An isolated Git probe used a task with text and a live claim, invalid Markdown in a separate commit and deletion of both files with older settings restored. The installed release at `27f9fcc` reported a clean tracker in 315 ms (65 ms Git) and nothing to repair in 385 ms (89 ms Git). The original harness then rejected the no-op's third fetch. The debug candidate identified the deleted number in 366 ms (79 ms Git, 158 bytes per error stream) and restored it in 669 ms (191 ms Git, 100 bytes, two fetches). The ID, full text and complete run matched and the next task used a different number. Each command took one invocation. The earlier journey could not complete correctly. These are single observations on a local bare remote. A failed manual repair can cost another command. The new behavior keeps that retry possible. No provider savings are claimed.

### Named fields in external inputs

A malformed JSON test on 2026-12-29 reproduced the same error in three paths. The derived Rust reader accepted a positional array in declaration order. `[[]]` produced an upgrade approval. A positional creation request stored one issue. An import accepted the outer document or an individual issue in array form. The existing per-row reader for linked creation already rejected this input. Reject arrays in place of objects at the reader boundary and keep checking duplicate fields. This also keeps external data independent of changes to the order of Rust fields. Ordinary arrays of issues, labels and range endpoints remain valid.

In an isolated local Git fixture, a malformed creation request failed in 9 ms and the corrected request took 343 ms, including 92 ms in Git. Malformed import took 7 ms, then 317 ms including 95 ms in Git. Neither refusal called Git. Two invocations in each case included the correction without a separate lookup. Responses used 126 and 163 bytes respectively. Correcting singular issue and milestone counts reduced the import total to 162 bytes. On a fresh local Git fixture the two import calls took 6 and 374 ms, including 109 ms in Git. For pre-existing files, the estimated totals for command text and replies were 43 tokens for the creation correction and 47 for import, excluding authoring and tool framing. An earlier successful reply to a malformed request cannot serve as a correct baseline. See [BC-08](../specs/creation.md), [TR-14](../specs/trackers.md) and [BU-32](../specs/budgets.md).

### Safe scope of the first label mapping

On 2026-12-29 a MEDIUM reading and a follow-up check compared the [upgrade inventory](../../src/rules/upgrade.rs), [allocation evidence](../../src/rules/allocation.rs), [repair rules](../../src/rules/repair.rs), [EW-08](../continuity.md#preserve-this-projects-work-as-trk-evolves) and the [public Linear label contract](components-and-workflows.md#label-behavior-and-compatibility). An explicit settings mapping can place the exact legacy label keys into groups. Preserving the keys leaves issue records and their unknown fields, historical arrays and filters intact. A typed list can diagnose a repeated mapping before a dictionary could silently discard one. Case-equivalent names are ambiguous. A literal colon is just punctuation. Count each single-choice collision on closed as well as open issues.

A version-2 snapshot containing only imported number 9 is compatible with two histories. In one, 1 was never allocated. In the other, 1 was issued and its record disappeared. Git history can be incomplete. The SQLite and server contracts cannot reconstruct all earlier issue values. A lack of deletion evidence therefore cannot justify filling a gap. A surviving relation or a prior issue contradicts such a decision. A speculative transition that bypasses one inventory check still meets the independent repair check. Never fill gaps from the counter alone. A current allocation table can prove sparse numbers. Preserve its ranges without scanning from 1 to an arbitrary maximum.

Bind the entire mapping and original revision to the verified backup and one conditional publication. Look for its receipt before testing whether the current records have moved on. A competing claim or repair can invalidate the first preview. A retry of an accepted mapping must coexist with newer changes. Compare a fresh supported reader against the original eligible order, milestone closure, history, owner, issue identities and next creation. A synthetic unknown-format writer test alone cannot check those properties.

### Two issues, one approved conversion

On 2026-12-29 a disposable local Git tracker created by the earlier format-2 client held two issues with three flat labels. A pre-existing mapping assigned two of them to one multi-select group. Inventory and explicit approval are separate decisions. The old client could not complete this journey. Producing the mapping and checking for work on other machines are outside these numbers. No real tracker was converted.

| Command with the same map | Invocations | Reply bytes | Estimated argument and reply tokens | Elapsed | In Git |
| --- | ---: | ---: | ---: | ---: | ---: |
| Preview | 1 | 213 | 100 | 225 ms | 36 ms |
| Approve and back up | 1 | 20 | 64 | 569 ms | 149 ms |
| Recover after another issue was created | 1 | 28 | 65 | 182 ms | 30 ms |

The first preview draft used 299 bytes. The short form preserves the full approval token and offers the full revision via JSON or details. Replaying both text layouts offline with the same identifiers reduced estimated preview reply tokens from 121 to 87. The measured first two commands used 146 argument bytes and 233 reply bytes, an estimated 164 tokens in total. The timing includes process startup and Git subprocesses, which are separate from agent calls. These are single debug-build observations with the [offline estimator](../specs/budgets.md#proving-savings), excluding provider framing, tool scheduling and repeated context. Provider savings remain open.

Verified the earlier format-2 client and the earlier format-3 client without groups against that tracker. Both refused creation, editing, repair and compaction. The shared revision stayed unchanged after every refusal. The current reader preserved IDs, assignments and state, recovered the receipt over later work and used the next number. The integration fixtures also check restored records, stale repair, interrupted publication, abandoned approvals, missing or conflicting records in a second clone, eligibility and claims across Git, SQLite and the server. An undeclared legacy label that matches a proposed group, case differences and repeated values can silently change the meaning of an assignment. The preview refuses them before issuing a token.

## What can contradict an approved gap

2026-12-29. A HIGH review of `3cd29b5..e07a801` found three ways a prior task could be lost or changed during a conversion. Six [upgrade checks](../../tests/suite/upgrade.rs) reproduced all three. A further [repair case](../../tests/suite/repair.rs) demonstrated the same allocation problem on ordinary creation after a counter reset.

| Failure reproduced | Decision |
| --- | --- |
| A full read on SQLite and the server omits a deleted row. A new clone could classify its number as unused. Even after a valid preview, a restored deletion marker alone did not prevent publication. | [Storage](../specs/storage.md#the-contract) reports the retained path independently. No former content is needed to block approval. A marker with no content cannot displace a surviving copy during repair. |
| Remove PAY-1 as a blocker of PAY-2, lose the first record and all deletion evidence, then inspect from a fresh clone. The history still names 1. Its replacement would inherit that reference. A removed parent allowed the same error on a reset counter. | Recognize both ends of a recorded relationship, including on closed issues. Check parent, duplicate, blockers and related issues. Ignore mentions in prose and values such as priority or milestone numbers. Retain the operator's proof requirement for cases with no surviving evidence. |
| Change an issue's title directly without advancing the stored revision. One copy can contain the prior title even though the backup and approval contain the new one. A later comment can restore the old title. | Block a local disagreement at an identical revision. During an accepted transition make unchanged records visible again to incremental readers on mutable stores. An earlier client can therefore see the approved contents through normal synchronization. Git already binds the contents to the revision. |

The serving process needs both extensions. In a disposable loopback test against the earlier server at `e07a801`, the release that wrote format 2 created one issue, a new reader saw it and an upgrade request received HTTP 400 in 16 ms. The command used 30 argument bytes and 88 reply bytes, about 25 visible tokens. An ordinary read still worked. A failed evidence check blocks the operation and names the version to check. The client never interprets refusal as an empty history. Ordinary reads and writes keep their existing backend calls. Inspection with a mapping and `doctor` now request deletion evidence. An upgrade on a mutable store causes a one-time refresh of the record set for older copies. The extra transfer prevents a stale write without asking an agent to refresh every task.

**Cost.** The same two-issue Git fixture still took two invocations, 146 argument bytes and 233 reply bytes. A debug run took 202 ms for preview including 34 ms Git and 528 ms for application including 140 ms Git. Retry over a new issue returned 28 bytes in 195 ms including 32 ms Git. The earlier clients again refused all eight writes. Identifiers differed between runs, so unchanged bytes and calls are the comparison. The estimated 156 argument and reply tokens on this run do not establish savings. The new refusals need no diagnostic lookup to learn the next action.

### When a refresh carries only a deletion

HIGH review of `4cee50e` identified a difference between two kinds of loss. If a newer command changed the row and its stored body subsequently disappeared, an incremental refresh could remove the only readable local version. Both `doctor` and an ordinary read before inspection reproduced this on disposable SQLite and loopback server fixtures. The old treatment of a silent edit also called a cached version the last known backend version without evidence.

The [repair contract](../specs/repair.md#while-something-is-broken) preserves that evidence separately from current issues. A repair can use a copy that still agrees with the revision with a warning. A newer revision that displaced the issue requires explicit approval of the older copy. Four existing blocker tests caught an initial fix that would have restored prior versions silently. A different revision, different contents, replacement record or replacement history invalidates approval. With no readable candidate the operator must still restore a trusted copy. Tests cover a rejected publication followed by a successful retry. No evidence can recreate changes no client or store retained.

**Agent cost.** With a one-issue SQLite fixture the installed `ade9f7f` refused in 22 ms with 101 reply bytes and had no way to recover the earlier version. The debug candidate's refusal included an approval in 173 bytes and 26 ms. The approved repair took 50 ms and 100 reply bytes. The two calls used 115 argument bytes and an estimated 140 combined command and reply tokens. This buys a verified recovery path. It makes no savings claim against a failed attempt. The [estimate](bulk-creation.md#installed-client-and-token-estimates) excludes fixture changes, verification and provider overhead. No Git processes were used by these calls. The successful replay of the issue read matched the earlier ID, title, state and description.
