# Budgets

Correctness comes first. Then minimize **total tokens and agent tool calls per correctly completed use case**. Count the whole journey, including failed attempts, help, retries, restarts, verification, review and rework. A handover awaiting review is a different endpoint from accepted delivery. Report failures alongside successful outcomes.

## Design and review

Every implementation design and every review, including delegated work, must answer the following. Record the answers in the design or review itself. For a change with no effect on a user journey, give the reason in one line.

| Question | Required evidence |
| --- | --- |
| What must the agent accomplish? | Name the starting information, correct endpoint, safety constraints and representative failure or recovery path. Compare the same outcome before and after. |
| Can we remove a round trip? | Aim for one invocation per common operation. Return sufficient context, confirmation or a corrective action in that reply. Prefer direct selection, combined changes and safe bulk operations over list-then-show, polling or per-item loops. Preserve human decisions, atomic claims and checks. |
| How many times does the agent act? | Count distinct provider tool attempts, including retries, across the entire use case. Count a shell call running several commands once, even when it combines trk, Git and tests. Count model requests and CLI invocations separately. Report missing evidence as unknown. |
| What does the model read and write? | Include instructions, prompts, tool arguments, replies, repeated context and output. Report new input, cached input and output separately where available. Bound fixture bytes offline. Mark estimates, unknowns and measured counts distinctly. |
| How do we detect regressions? | Give a check ID and test the shortest correct path and its outcome. Cover recovery and bulk use where applicable. Compare call and byte ceilings before and after. Reviewers verify the evidence and challenge any additional calls, expanded context or weaker oracle. |

An avoidable extra call or token increase blocks acceptance. If fewer calls need a larger reply, compare the complete journey, justify the tradeoff and record what would change the decision. Never raise a ceiling just to pass a test. Keep optional detail out of common replies and make it discoverable. No amount of saved work justifies losing a change, skipping verification or reporting an unconfirmed outcome.

**Offline evidence.** The [use-case tests](../../tests/suite/efficiency.rs) run in the normal check. They count invocations and visible reply bytes on fixed synthetic inputs. Fixture preparation and independent assertions are outside the measured path. [CLI checks](cli.md#checks) also cover guidance, help, errors and output size. BU-08 checks publication on a warm local bare remote with no rival writer.

**System performance.** Measure elapsed time from CLI launch to exit including Git, transport and retries. Record the workload, environment, outcomes, sample count and spread. Time the entire use case separately. Investigate Git-backed `trk` commands over **1 s** (owner, 2026-12-28). This threshold flags a delay for analysis and never cancels work. Reduce redundant Git calls even below it when safe. Use [traces](../research/tracker-review.md#elapsed-time) and CPU, memory, disk or network measurements to explain a cost. No subprocess count determines agent efficiency. An internal retry adds agent cost only through visible output or further agent action.

**Session evidence.** Use the [agent harness](../agent-tests.md) for actual provider usage. Sum new input, cached input and output exactly once for a total token ceiling. Report the split because cache costs differ. Include costs of unsuccessful attempts in the numerator when comparing cost per success. Report no rate if none succeeded. An invocation, subprocess, byte, tool call and model request are distinct units. An absent measurement is unknown. A passing proxy check alone demonstrates no token savings.

## Limits

The tracker sets no limits of its own. A [program that claims](issues.md#claims-by-a-program) can give a run a deadline. `trk show ID --json runs` includes the start of the active claim. `trk release` frees a forgotten one.

## What is recorded

Each run records the agent, model, effort, member, start, end, outcome, session and message counts, and tokens split into input, cached input and output. Whatever nobody has reported stays empty. A missing measurement differs from zero.

The [program that started the agent](issues.md#claims-by-a-program) adds what only it knows. Only model, effort, session count, message count, token totals and [changed files](#changed-files) are writable through `trk record --facts`. The two text fields accept strings, the counts are unsigned and token totals contain unsigned `input`, `cached` and `output` counts or an `overflow` marker in an affected field. For an incomplete report, `tokens` contains just `partial`, holding the known counters or `null` if there is no usable report. Null leaves an allowed field unchanged. Reject unknown fields inside token counts as well as at the top level. Refuse a malformed report as a unit, including any associated extension of the deadline. Keep other stored fields intact. Only the dedicated time option can move the deadline on a live run. A claim or extension must produce a UTC timestamp through year 9999.

### Tokens of a session

`trk spent --input N --cached N --output N` is for a program that sees the requests of a session, such as the [mod for Claude Code](../../integrations/claude-code/README.md#what-an-issue-has-cost). It says what the session in `TRK_SESSION` has used since the last report. `trk codex tokens` takes the same from the event of a [hook of Codex CLI](../../integrations/codex/README.md), which comes after each request. The [add-on for OpenCode](../../integrations/opencode/README.md) reports with `trk spent` too. `trk` keeps the sum on this computer, divided equally among the claims the session holds at that moment, and writes it into the run when it ends. A run whose session was not yet counted at the claim stays unknown, because its sum would be too small. Numbers from `trk record` take precedence.

### Changed files

`changes` says which files a run has changed, as far as its program has compared them. `trk show ID --json runs` returns it.

| Field | Content |
| --- | --- |
| `since` | The commit from which the run began |
| `added`, `edited`, `deleted` | Paths in the project. Empty lists are left out. |
| `renamed` | Pairs of the old and the new path |
| `left_out` | How many more there are than are listed |
| `merged` | There are merge commits since the start, so changes of others can be among these. |
| `unknown` | Alone, with the reason: the files could not be compared. |

A run without `changes` was not observed. A batch has them on the batch, not on its parts. [Finding by file](finding.md#words) reads all runs of an issue.

### Figures

`trk stats` covers the last 30 days, or the period given with `--since`:

| Figure | Counts |
| --- | --- |
| Created, finished, canceled, open now | Issues. A batch is no issue of its own, its parts are. |
| Runs | Those that ended: handed over, stuck, released or expired. Work that somebody moves from In Progress to Review, Merging or Done was handed over. |
| Reviews | Accepted, or sent back to be worked on again. A batch counts once. |
| With the agent | From claim to handover, all runs of an issue together. The time of a batch is shared among its finished parts, so that batches can be compared with single issues. |
| Waiting for a person | In Review, Needs Attention or another state where a person has to act |
| From new to done | Everything, including Backlog |
| Tokens | Count reported new input, cached input and output separately. An incomplete or missing report counts as unknown for the run, including in results by member or label and in Markdown. Show the sum of complete reports and the number of unmeasured runs. Keep partial evidence in the individual run. A total beyond the unsigned 64-bit range is `overflow` in that field, including in JSON, and remains so through further addition. Other fields and independent label groups retain their values. |

Times are medians, because an issue claimed by hand and forgotten overnight would distort an average. `--by member`, `agent`, `label`, `milestone`, `week` or `batch` prints one line for each, `--markdown` a table and `--json` seconds.

## Proving savings

A shorter output is not proof. A change counts as a saving when fresh agent sessions on the same issues finish correctly with fewer total tokens.

[Tests with real agents](../agent-tests.md) says how to compare.

First comparisons, in this order:

| Question | Variants |
| --- | --- |
| Do batches save tokens? | Five small related issues as one batch and as five issues |
| Is resuming cheaper? | Continuing a session against a new one with `trk show` |

The first comparison was another one: [the same tasks with Backlog.md](../research/field-notes.md#seven-tasks-with-real-agents), two pairs on 2026-12-30.

## Checks

| ID | Check |
| --- | --- |
| BU-03 | Missing token counts appear as unknown in `trk stats`. |
| BU-04 | An issue claimed by hand is never moved because of elapsed time. |
| BU-05 | Claim with description and criterion, then finish with evidence in two invocations and at most 160 reply bytes. Verify stored Review and criterion. |
| BU-06 | Resume with feedback and prior context, recover from an unmet criterion and hand over in three invocations and at most 384 reply bytes without help. |
| BU-07 | Change priority on three issues in one invocation within 120 reply bytes. Read the selected fields in one invocation within 100 bytes regardless of the fixture's long descriptions. |
| BU-08 | In the uncontested warm Git fixture, claim and handover each attempt publication exactly once, with at most one object check for a known base. A second clone observes Review. A fresh projected title read stays within one invocation and 32 reply bytes, including after a change by another clone. |
| BU-09 | A change of description and criteria on one issue takes a claim, one actionable refusal and one revised handover within 288 reply bytes. A batch with two changed parts fits in 768 bytes and three calls, plus one note when proof must be recorded on a part. Neither requires a lookup. A plain progress note after interrupted output takes one call. An uncertain numbered note shows the missing order and empty description together within 160 bytes on the fixture. |
| BU-10 | Select the High backlog item within 50 reply bytes or the High ready number within 24 bytes. Each takes one list invocation without any issue lookup. |
| BU-11 | A child creation includes inherited priority and milestone without a parent lookup by the agent. One invocation and at most 112 reply bytes even when another writer changed the parent. |
| BU-12 | A 61-issue overview takes one invocation within 360 reply bytes for text or 1,280 for JSON without descriptions. A duplicate definition stops the report in one response of at most 192 bytes. |
| BU-13 | Explain four distinct downstream issues and actual unlocks in one invocation within 192 text or 280 JSON bytes, regardless of unrelated issue text. |
| BU-14 | Eight operations interrupted across an upgrade each take one retry without another agent lookup. Each recovery reply in the fixed fixture fits in 128 bytes. Recover a retained boundary comment in one retry within 128 bytes. Refuse an ambiguous old comment or answer, or warn about a move, in one reply within 192 bytes per stream. |
| BU-15 | From a partial handover attempt through Review, one refusal and one corrected handover fit in 150 reply bytes, or 210 after renumbering. Correct a multi-issue handover with a note on one part in three calls and 300 bytes. A first unseen order takes one refusal within 150 bytes and one corrected retry. On the reviewed part fixture the repeated handover fits 32 bytes even after an agent name change. A single projected comment fits 128 without internal replay data. An ambiguous legacy repeat or a combined handover naming a returned part needs one refusal within 150 bytes across both pipes. |
| BU-16 | Select ten issues from twelve in one call. Stay within 768 reply bytes for numbers and criteria or 256 for summaries in the fixed fixture. Keep a rejected selection under 192 bytes with no partial result. A projected claim followed by handover with one advisory comment stays within two invocations and 128 reply bytes on the fixed fixture. In a shared terminal checkout a member reads two issues and marks the intended criterion in two invocations within 300 reply bytes. A takeover warning after an older read or a handover correction after an unseen removal takes one refusal within 256 bytes. A corrected retry needs no intervening lookup. Repeating an expired claim directly takes one refusal within 128 bytes. |
| BU-18 | One upgrade preview of the two-issue fixture takes one invocation and at most 320 reply bytes for text or 560 for JSON. Details are opt-in. The summary and blockers omit private content. |
| BU-19 | A repeated criterion in a replacement receives the two positions and corrective action in one refusal within 192 bytes. Replace and mark in two calls within 128 reply bytes on the fixed fixture. |
| BU-20 | Importing one high number, previewing and creating the next native issue take one invocation each within 128, 560 and 80 reply bytes on the fixed fixture. Refuse reuse or an unproven late fill within 192 bytes in one call. A conflict with a surviving reference names the missing issue in that reply. Restoring a two-link chain, two independent losses, or a sparse legacy issue from Git takes one call within 192 bytes. Combined settings and issue recovery fits 256 bytes. A resumed move with conflicting allocation evidence or an issue under the wrong number names the problem and the source’s state within 192 bytes. On the cached-claim and incremental deletion fixtures, an inspection, a refused repair and a successful retry after the underlying fault is removed each fit 192 bytes in one call. When a newer revision displaced the only readable version, include approval in the first refusal. Restore it in one more call. |
| BU-21 | Four independent issues with two links, existing targets and inheritance fit one [plan](creation.md) invocation and 96 reply bytes. A plan with five bad fields and its correction fit two invocations and 640 reply bytes. Compare the same outcome to four or six individual commands bundled in one or two shell calls. Include request bytes and verify one ordinary plan publication. One selected reply for two issues, including history, stays below 660 bytes. Eight invalid choices fit 630 bytes, each vocabulary shown once. A lost reply, changed retry and corrected replay together fit 512 command and input bytes and 256 visible reply bytes. |
| BU-23 | In the fixed [comment fixtures](../../tests/suite/comment_delivery.rs) a claim, progress note carrying one new comment and handover fit three worker invocations and 448 reply bytes. A reviewed part's late feedback reaches the next note once. The note and handover fit 160 bytes together. When an answered issue enters a batch, include the answer once in the claim. Claim and first note fit 448 bytes together. For a lost stuck reply, four commands including the retry fit 544 visible bytes on the three-comment fixture. Claiming a related issue before reading a part also takes four commands and at most 448 bytes. With both claims active, the lost reply names the right batch in at most 192 bytes. |
| BU-24 | Usage reporting keeps the normal 15-byte fixture reply with no agent round trip. A collision or invalid duration gets one actionable refusal of at most 128 bytes. Count both streams for the nested token field refusal under the same limit. The next valid report and repeated claim preserve the same run. |
| BU-25 | A [specialist](selection.md) can claim with context in one call and hand over in a second within 300 command and reply bytes for the migration fixture. No-match JSON costs at most 104 reply bytes. A lost claim takes one equivalent retry. |
| BU-26 | Discover the free tag and two label groups in one call within 256 JSON reply bytes on the label fixture. Creating or editing one assignment shows all resulting values within 100 bytes per reply. A conflicting change to two issues and its correction take two calls and at most 310 reply bytes together. Report all four contested choices in two label groups on two issues and accept the correction within 200 bytes together. Retry a lost edit once without reversing a subsequent choice. A confirmed editor replay uses at most 200 bytes. Diagnose two exclusive label groups in one row and accept its correction in two invocations within 310 reply bytes. |
| BU-27 | Keep an exact maximum count numeric in JSON. Detect overflow across models, sessions and completed runs, including after saving and reading a session. Count unknown reports separately. One `stats` invocation returns the answer in at most 320 JSON or 340 text bytes on the three-run fixture. |
| BU-28 | Use independent sessions, cumulative snapshots, a resumed process, a missing or contradictory result and a helper. Never turn a missing counter into zero. Keep the report after interruption, even if the run has since expired or another member took over. Preserve a later report and do not charge its successor. One read fits 240 summary bytes or 340 JSON bytes with `--by` on the affected-run fixture. |
| BU-29 | From an explicit mapping and a quiescent two-issue tracker, one preview supplies the approval token and one submission confirms storage. Text preview fits 240 bytes, JSON 640, confirmation 160. One further invocation recovers a lost reply. Refusals identify the next action without printing issue content. |
| BU-30 | One pending lookup over two blockers, one advisory request and long unrelated comments. At most 320 text bytes or 760 JSON bytes. Answer each in one invocation with at most 160 reply bytes. Claim and finish in two calls. A racing answer needs at most one corrected submission, with question, answer and retry in the refusal within 280 bytes. In one fake-worker launch, ask and hand over a part with its batch within 160 visible reply bytes. Asking, losing a stale handover reply, retrying and correcting it fits 384 visible bytes. Include waiting progress in the same uncontested write when a blocking request ends a claim. A repeat that originally needed no change recovers the original question number in one retry. A worker recovers a blocking request on a detached part in one retry within 96 reply bytes. If a failed save and restart interrupt a correction, include it together with the failed check in the first retry within 512 bytes. If a successor takes over while the correction is in flight, stop after one original worker turn. A reclaimed two-issue batch shows an earlier decision on its reviewed part within 490 bytes and needs no lookup before finish. See the [measurements](../research/components-and-workflows.md#question-delivery-checks). An unprefixed question number and a missing revision need one correction or a projected lookup within 104 and 74 bytes respectively on one output stream. |
| BU-32 | A positional input instead of a named object produces a location within 160 bytes and no writing or approval. Correct a plan or import in one further call, with at most 160 reply bytes. Use singular counts for one issue or milestone, including a retry. |
| BU-33 | A bad label, a missing link and an independent two-row loop take one refusal and one correction within 360 reply bytes. An independent label error alongside a wait through a child, or three loops sharing four vertices, fits the same two-call limit and 360 bytes. Fourteen different unknown references and their successful correction fit two ordinary invocations within 1,540 bytes. A missing request key, unknown label and invalid parent fit one 340-byte diagnostic with a valid shape and one corrected submission. Keep collected refusals within 2,048 UTF-8 bytes by default, including the omitted count and recovery flag. Verify the key and previous links survive a refusal. |
| BU-34 | One ordinary text note in the PAY-1 fixture, at most 16 reply bytes without news, no immediate publication. One unrelated confirmed change delivers notes across two authorized runs in its own publication (BU-51). Keep delivery evidence out of projected runs and comments. A successful uncontested `finish` or `stuck` that carries the waiting notes needs no second fetch to confirm them. |
| BU-36 | One brief five-issue selection and no detail fetch for the choice. Bound the fixed five-row fixture to 600 reply bytes. Beat 265 estimated argument and reply tokens on the [observed selection](../research/field-notes.md#what-a-short-read-cost) and measure the follow-up separately. |
| BU-37 | One combined note and confirmation, or one flush for three pending rows across two runs, each ≤48 reply bytes without news or skipped effects. At most one uncontested publication. An empty flush takes one invocation, ≤24 reply bytes, no Git process or backend contact. After a lost reply one retry recovers the original selection. |
| BU-38 | A known recovery section needs one call and at most 650 reply bytes. Discovering the section and reading it needs at most two calls and 720 reply bytes. A mistyped section in `plans` names valid IDs within 150 bytes and adds only one call. Keep the topic list within 480 bytes and short help within 20 lines and 1,294 bytes. No mandatory guide lookup on the ordinary path. |
| BU-39 | Six user commands for the SQLite introduction including setup, one deliberate refusal, its correction and independent review discovery. Keep the sum within 2,050 reply bytes, counting standard output once. It was 1,700 until the instructions that `init` prints said how to start work that is wanted now, which saves a refused call for each (2027-01-01), and 1,850 until they said where a decision and a rule belong (2027-01-02). No guide or status lookup to correct the refusal. |
| BU-40 | One exact reverse lookup with a three-ID projection fits 48 reply bytes. A known parent, reference and two direct children take one detail call under 384 bytes on the fixed fixture. The project reconciliation uses a single fresh projection across decisions. |
| BU-41 | An invalid three-issue duplicate cycle takes one refusal of at most 220 bytes with a concrete path. One corrected submission suffices. Repeat an already satisfied mark without publishing again. Require the same bound on a refused custom duplicate state. A resumed move with a cycle fits 220 refusal bytes and restoring a misaddressed target fits 192. |
| BU-42 | Convert a valid Backlog.md snapshot with one local script invocation and no `trk` calls. An ambiguous reference on the short fixture returns no JSON and one actionable diagnostic within 320 bytes. A corrected source needs one retry. |
| BU-44 | A plan refused for a lost identity or an unexplained number names the issue and a way on in one reply of at most 224 bytes. Only a lost identity needs one `trk doctor` call more, because it says what a person has to check first. |
| BU-45 | Resuming three known issues of an ended session takes one call and at most 40 reply bytes, instead of three calls and three issue texts. A refusal names every issue in the way within 224 bytes for three issues. Claims of more than one other session cost one more call, because one of them may still be at work. |
| BU-56 | Claiming three named issues takes one call and one publication, and handing them over afterwards needs no further read. |
| BU-58 | `trk label` gives names, meanings and rules in one call and adds nothing for labels without them. A new name, meaning and archiving are one change of one record, however many issues have the label. |
| BU-59 | Removing a milestone moves or clears all its issues in one call and one publication. Ordinary replies about milestones have the same bytes as before. |
| BU-60 | A session gets the wording of the common points once. Later claims name only their numbers, and they are confirmed in the handover itself, without another call. |
| BU-61 | An issue from a template with a required label group, properties, answers and sub-issues is one call and one publication. A first attempt without them costs one refusal below 200 bytes that names all of them. |
| BU-62 | Issues by lead and worker take one read. The lead adds one short fact to an issue that has one and nothing to any other. |
| BU-63 | Six files are attached with the issue in one call and one push, and all are fetched with one call. The issue shows them in one line under 180 bytes and no content. |
| BU-67 | Naming relations to several issues is one change, and issues without names cost nothing more to read or change. |
| BU-68 | A new issue that resembles another one says so in its own reply with one line below 200 bytes, and any other reply stays as it was. Without it, finding out takes a search with the right words. |
| BU-69 | One local call shows the work of a member in six perspectives, with states, reasons and news, in fewer bytes than the separate lists that would answer it. It starts no publication. |
| BU-70 | The order of nine dependent issues, their prerequisites elsewhere and where to start take one call with at most four fifths of the bytes of reading the issues one by one. |
| BU-71 | A settled discussion of ten comments makes an issue at least a quarter shorter than an open one, and an open one shows at most its first comment and the last five replies. |
| BU-72 | Confirming the points of a parent and its parts, each with evidence of its own, and accepting them takes one call and one publication, also for claimed issues. |
| BU-73 | Routing up to 50 arrivals takes one call and at most one publication, with one line for each and one for all that wait. |
| BU-74 | Going on with the next issue takes no call and no push of its own: handover and claim are one publication with one reply. |
| BU-75 | The whole schedule, with the order and the prerequisites of every open milestone, takes one call and fewer bytes than the milestones and their steps one by one. |
| BU-80 | A session whose tokens are counted from before a claim hands them over with it, without a call of the agent or a publication of its own. Several claims share them, and one that has ended takes no share. A claim that was not counted from its beginning stays unknown. |
| BU-81 | Work that a person asks for now is recorded and claimed with one call and one publication instead of two each. The reply is at most 130 bytes with one common point. |
| BU-82 | Going on with a certain issue takes no call and no push of its own either, and the reply has at most 130 bytes. |
| BU-83 | Work that waits for a time takes one call of at most 120 reply bytes, without a second issue as a blocker, and nobody has to bring it back. |
| BU-84 | A decision from the conversation is recorded with one call and one publication, as question and answer together, with at most 90 reply bytes. The handover of the same session is not refused to show it again, and a confirmation costs no run a call. |
| BU-85 | The lines for agents, read in every session, have at most 1,540 bytes, and a queue and a second tracker add at most 300. |
| BU-86 | The end of a milestone takes an agent one call and one publication, with at most 120 reply bytes beside the title, and the person one. Nobody reads the issues of the milestone to find out what was carried where. |
| BU-87 | A session that adds points to an issue whose points it knows, with `trk set` or `trk set-many`, hands it over with one call and no second look. |
| BU-88 | What a session still holds costs at most 80 bytes in the reply to `trk next`, and nothing if it holds nothing else. An agent that has lost its memory needs no list to find its work again. |
| BU-79 | Work of the current sprint reaches an agent with the ordinary claim. How a sprint stands takes one call and at most 1,200 bytes with ten open issues shown. Its end takes no call and no publication. |
| BU-78 | A recurring issue takes one call to set up. `trk repeat` tells the next date in at most 200 bytes for each, however many issues it has made. A claim costs no more publications and no more processes unless an issue is due. |
| BU-77 | Moving an issue takes one call with at most 100 reply bytes, which name its neighbors, so nobody reads the list again. Bringing twelve issues into a new order takes one call and one publication. |
| BU-76 | Twelve decisions of different kinds, with answers, returned and accepted work and two new issues, take one call, one publication and at most 200 reply bytes, less than half of single commands. |
| BU-65 | Release notes of a milestone are one call with less than a quarter of the bytes of reading its completed issues one by one. |
| BU-50 | A command answered from the local copy starts no Git process in an ordinary clone. A fresh read starts at most one and a publication at most three, not counting those that Git starts itself. |
| BU-52 | The third single `new`, `set` or `finish` of a session within a minute adds one hint of at most 180 bytes to standard error, which names the command for several issues. It appears once per streak, never to people, and never in the reply. |
| BU-53 | Handing over three claims with separate evidence takes one call, one publication and at most 16 reply bytes per issue. |
| BU-54 | Checking for a duplicate with two words takes one call instead of one per word and a look at closed issues. A wider search adds one passage of at most 200 bytes per issue. |
| BU-51 | A change of any issue takes all notes along that wait in the clone, in one publication. Notes that cannot be stored do not stop it. |
| BU-49 | An exact count by state takes one call and 70 reply bytes, one page one call without repeating earlier ones. A list without these options costs what it did. |
| BU-48 | An issue with all its "done when" points, state and prerequisites takes one call. So does adding several points later. |
| BU-47 | Three different edits take one call, one publication and at most 32 reply bytes. Twenty-eight take one of each, including the repetition after a lost reply, which publishes nothing. |
| BU-46 | A reviewer sees in one call which "done when" points were weakened: `trk show ID --json criteria,history`. Replies of `show`, `next` and `finish` stay as long as before, and an event names only the points that changed. |
