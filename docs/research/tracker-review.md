# Tracker feedback and backlog review

Assessment on 2026-12-28. [Issue capabilities](issue-capabilities.md) describes what trk can do. This review records the backlog and costs before the owner's decision.

The owner accepted the recommendations on 2026-12-28. TRK-69 covers the [design and review requirements](../specs/budgets.md#design-and-review). TRK-70 through TRK-84 and the updated existing issues carry the feature work. Basic priority selection has its own High priority issue, TRK-71, so it can ship before saved views. The shared tracker owns current priorities and acceptance criteria. The counts below describe the earlier snapshot.

## What using Tracker costs

**The common path is short.** In this project I can acquire an eligible task and its instructions in one call. Finishing with the criteria in the same command returns the new state. Releasing work, asking for review and accepting delivery are separate decisions. I would keep that separation even if combining them could remove a call.

**Planning is where I needed extra operations.** Recording the earlier 15 recommendations took one update to TRK-51 and fourteen creates. The subsequent cancellation and comment were separate. A single assistant tool call can drive several commands, but each tracker write still uses [its own commit](../specs/git-backend.md#rules). A failed sequence can leave the first few tasks published. Neither [import](../specs/trackers.md#import) with preassigned issue numbers nor a [batch](../specs/batches.md) with one worker is the same as creating related independent work.

The fresh backlog had 35 items, including six High. I had to select those six outside Tracker. The [list implementation](../../src/cli/issues.rs) can filter by state, assignee, label, parent and milestone. It cannot filter by priority. Similarly, a status report currently requires joining task and milestone information. TRK-54 already describes that problem. Use compact text for scanning and request just the JSON fields needed for calculation. In this environment an unpiped `trk` command also avoids permission problems seen with compound shell commands.

### What we actually know about tokens

The project's `trk stats --json` reported five handovers, five runs without usage and a null token total. This cannot tell us how many tokens interactive work in this repository has cost. The [stored agent runs](agent-orientation.md#how-short-the-instructions-may-be) provide different evidence. The two automatically checked sessions used the SQLite fixture in [the harness](../../scripts/agent-test.py) at tracker revision `0b42181`.

| Successful session | Model requests | Tracker invocations | Help / refused | Tracker bytes read | New input | Cached input | Output |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Start and batch | 16 | 9 | 0 / 0 | 1,862 | 44,073 | 577,211 | 8,772 |
| Resume and plan | 16 | 18 | 0 / 0 | 3,810 | 48,412 | 608,081 | 11,531 |

These token totals cover whole sessions with different work and inherited instructions. The byte counts include 798 instruction bytes in each session and the CLI replies. They exclude command arguments, tool envelopes and other tools. The resume log has nine searches, four creates, one show, two claims and two finishes. Some searches check for existing issues before creating new ones. Removing those checks would risk duplicates.

### Agent tool calls

On 2026-12-28 I matched both Claude Code subagent transcripts to the synthetic fixtures, command logs, cached input and output totals above. I counted distinct tool-use IDs with [the harness](../../scripts/agent-test.py) and checked which shell calls contained Tracker and direct Git commands, including loops. Only the aggregate results belong in this repository.

| Session | All tool calls | Shell | Final handback | Shell with Tracker | Shell with explicit Git | Both in one shell | Tracker invocations |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Start and batch | 16 | 15 | 1 | 7 | 6 | 3 | 9 |
| Resume and plan | 17 | 16 | 1 | 10 | 8 | 3 | 18 |

The Tracker and explicit Git subsets overlap. For example, one shell invocation searched five terms. Some commits shared a shell invocation with handover. The older log format omits uncached input. Recounting adds 32 new input tokens to each session, giving 44,105 and 48,444 respectively. No total token saving follows from comparing different tasks.

Under the [offline harness](../agent-tests.md#from-first-attempt-through-acceptance) the same two recordings give the following UTF-8 byte estimates. These describe selected tool events, not complete prompts, provider framing or invoiced tokens.

| Session | Arguments | Results | Envelope |
| --- | ---: | ---: | ---: |
| Start and batch | 10,114 | 5,988 | 3,076 |
| Resume and plan | 10,335 | 6,893 | 3,247 |

The two client identities need care. A Claude subagent shares the parent session ID with siblings. Grouping by that alone would discard independent attempts. Similarly, matching a client and scenario alone would accept a success from an unrelated test project. The harness now distinguishes subagents and requires a common fixture for accepted journeys. These checks involve no new paid calls.

### Elapsed time

Measure from starting the CLI through its exit, including transport and retries. On 2026-12-28 the installed Tracker used a small synthetic project, a local bare remote, two clones and Apple Git 2.54.0. Each row gives three untraced samples per operation, excluding preparation and independent verification. The rival clone stored one unrelated issue before each timed command in the second row.

| Case | Claim median (range) | Handover median (range) |
| --- | ---: | ---: |
| Warm | 340 ms (329–361) | 312 ms (299–474) |
| Intervening write | 697 ms (627–709) | 646 ms (601–700) |
| Warm, 2026-12-30 | 152 ms (152–152) | 140 ms (139–148) |
| Intervening write, 2026-12-30 | 303 ms (291–322) | 302 ms (289–308) |

The rows of 2026-12-30 repeat the same workload with the installed release build of `63078e8`, also three samples each. A warm list took 8 ms (7–8) and a fresh one 32 ms (31–54). An intervening write still costs a refused push, a fetch and a second push, because another writer's change has to be read before the rules can decide again. On the project's GitHub remote the push alone stays above the 1 s threshold, so only fewer publications help there.

A separate Trace2 observation on this project's GitHub-backed tracker took 1.189 s for a show that fetched, 0.961 s for an explicit fresh show and 1.792 s for an approved task update. Git reported 1.509 s inside push. Other root Git commands together reported 44 ms. The remainder includes startup, orchestration and work outside Git timers. These individual measurements include tracing and concurrent development activity. They identify an opportunity under the [performance rule](../specs/budgets.md#design-and-review), without establishing a normal network time.

Two authorized updates to the private tracker on 2026-12-28 took 2.320 s and 1.962 s from CLI start through exit with Git Trace2 enabled. Each used ten top-level Git commands. The single push took 1.915 s and 1.668 s respectively. The other nine combined took 64 ms and 42 ms. The two claims used one shell tool call. Neither included a fetch. The remaining elapsed time includes application work, process startup, local state and file projection. Two observations cannot establish a typical network latency, but both exceeded the one-second investigation threshold even for transport alone.

### Finding and choosing work in one reply

Measured on 2026-12-28 with the installed client and a debug candidate against separate disposable local Git remotes. Each contained seven small issues, one milestone, a diamond dependency and a two-issue backlog. These single observations include process startup and CLI exit. The caller could combine any baseline commands in one shell tool call. All candidate rows require one such call and one Tracker invocation. Neither tool use by a fresh agent nor provider tokens were measured here.

| Question | Earlier input and reply | Candidate input and reply | Elapsed, earlier → candidate |
| --- | --- | --- | --- |
| Which Backlog issues are High? | One list of names and priorities, 63 bytes plus local filtering | `trk ls --state backlog --priority high --json name`, 19 bytes | 86 → 83 ms |
| What is the overall state? | Two commands, milestone list and full issue data for counting, 574 bytes plus local interpretation | `trk status`, 89 bytes including actual readiness and blocked counts | 171 → 75 ms |
| What depends on the schema and what would unlock? | One full list, 636 bytes plus computing the graph and eligibility | `trk impact 1`, 88 bytes | 89 → 84 ms |
| Create a High child of an already known High parent | One create with 40 command characters, 69 reply bytes | One create with 24 characters, 69 reply bytes | 399 → 1,390 ms |

The first child creation exceeded the one-second investigation threshold. A repeat on the same fixture shape with Git Trace2 took 363 ms. Its nine top-level Git processes occupied 118 ms combined, including 82 ms pushing locally. There was no parent fetch. The untraced outlier has no defensible attribution. The [offline guards](../../tests/suite/efficiency.rs) also cover 61 records, alternative names and unrelated long descriptions. The [time policy](../specs/budgets.md#design-and-review) treats elapsed time separately from invocation and token cost.

### Reading exactly the tasks under review

On 2026-12-29, reviewing ten specific tasks exposed a gap. A shell search of the generated Markdown used one tool call, returned a truncated result and could not establish the revision. The installed `trk ls --state in-progress --assignee me --json number,criteria` took one invocation and 915 ms, including 724 ms for the fetch. It returned 12 rows and 9,527 bytes including unrelated criteria. Exact selection was already planned under TRK-73. The project now uses Tracker for task reads as well as writes.

Linear offers [one-off issue views](https://linear.app/docs/custom-views#share-a-one-off-list-of-issues) with comma-separated identifiers. Its pinned [ID comparator](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L15424-L15435) accepts UUIDs or full identifiers and drops unresolved matches. The [list query](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L34069-L34105) pages 50 by default, excludes archived issues by default and orders by creation time. The [single lookup](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L33769-L33777) fails for an inaccessible or missing issue. GraphQL aliases can group lookups, but clients must still [check errors](https://linear.app/developers/graphql#error-handling). MEDIUM independently checked these sources. No live workspace was queried. We found no guarantee that a view preserves request order or reports every omission.

trk accepts project numbers as well as qualified names. A review of known tasks needs every requested item in order, even after closure. [CL-33](../specs/cli.md#checks) rejects duplicate aliases and unavailable tasks before printing anything. One command can replace ten separate `show` invocations. A shell loop could already fit in one tool call. [BU-16](../specs/budgets.md#checks) measures CLI calls and bytes independently of provider tokens.

Before the delivery fixes below, a warm selection of ten tasks out of twelve on an isolated local bare Git remote used the following resources on 2026-12-29. One sample per journey, including process startup and exit. Each task had one criterion and a long description. The exact JSON matched ten single-issue objects in the requested order. The array adds two bytes across the complete reply.

| Read | CLI invocations | Reply bytes | Elapsed | Git processes | Git time |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ten installed single reads | 10 | 584 | 957 ms | 30 | 45 ms |
| Ten candidate single reads | 10 | 584 | 969 ms | 30 | 40 ms |
| All twelve with installed `ls` | 1 | 715 | 79 ms | 3 | 4 ms |
| Selected numbers and criteria | 1 | 586 | 112 ms | 3 | 4 ms |
| The same with `--fresh` | 1 | 586 | 274 ms | 9 | 49 ms |
| Selected summaries | 1 | 224 | 79 ms | 3 | 3 ms |
| Missing middle ID | 1 | 61 | 251 ms | 9 | 43 ms |

A separate failure emerged when trying the broader list. After `ls --json name,criteria` returned USD, EUR, a concurrent reorder to EUR, USD made a subsequent removal of point 1 delete EUR. CL-33 verifies that list and exact selections both remember the delivered order, and that unrelated fields, output loss and rejected selections leave that evidence untouched.

The ten original individual reads each took at most 116 ms. The initial single-transaction design left a gap between output and confirmation. Explicit selection saves the extra records of the broader query and the repeated command arguments of separate reads. The broader list was faster in this small sample. No provider session ran. On the project's private remote, three planning updates for TRK-73 took 1.668–2.074 s each. The push alone took 1.465–1.662 s. The warm inventory took 47 ms.

### Ordering reads and acknowledgments

HIGH review and local reproductions exposed four failures. A miss while offline could masquerade as an absent issue. A pending note could disappear from the read as another process shared it. A failed local write could leave the old numbering in use after printing a newer order. A lost output pipe could still count as a read. [The command](../../src/cli/issues.rs) refreshes a missing ID before lookup and pins pending notes before the shared snapshot. A failed reservation produces no selection. A failed confirmation requires a new read.

An overlap test let a second reply reach the same session while the first was printing. Its numbering replaced the first reply's evidence. [Pending](../../src/tracker/pending.rs) now reserves all selected fields together, writes the reply without holding a database writer, then confirms the complete selection together. A temporary lock distinguishes a live reply from an interrupted one. An overlapping reply about the same issue for the same session waits for a retry. Other sessions can still proceed. A confirmed closed pipe keeps the preceding delivered evidence. A caller's own input needs only one transaction.

A projected claim could incorrectly repeat a long task as a new batch part at handover and suppress a colleague's comment. BU-16 checks the real comment arrives without the task body. Another reproduction used a refused `next 1` to learn who held the issue, then replaced the holder from a second session. A take-over displaced that newer session. The refusal now carries the exact claim observation through delivery just like impact.

After these changes the same ten projected issues took 172 ms and 586 bytes in one warm invocation, including 4 ms in three Git processes. The previous installed client took 1,589 ms over ten calls, at most 221 ms each. Ten candidate reads took 2,190 ms, at most 305 ms each. A full twelve-row list took 197 ms and 715 bytes on the candidate. A forced refresh took 453 ms including 59 ms in Git. Summaries took 142 ms and 224 bytes. A missing middle ID took 445 ms, including 63 ms in Git, with a 61-byte diagnostic and no data. Every individual call was under one second. These samples cover invocation costs and output size. A shell could group all ten calls, so agent round trips depend on the caller.

### Installed client and real selections

On 2026-12-29 the installed client at `f745f84` answered the original ten-ID request including a closed task in one invocation. It returned 7,645 bytes in 1,481 ms, including 791 ms fetching and 29 ms in other Git work. Two separate single-task reads took 2,016 and 1,789 ms, including fetches of 1,240 and 1,069 ms. The remainder includes client startup and local work and is not isolated by the trace. Adding the two restart and delivery checks to the backlog took 2,443 and 1,701 ms, with 2,098 and 1,438 ms in the pushes.

For the comparison on active work, one `trk ls --state in-progress --assignee me --json number,criteria` returned twelve rows and 10,092 bytes in 96 ms. One `trk show 54 57 87 88 89 101 103 104 106 73 --json number,criteria` returned the matching ten rows in request order and 8,211 bytes in 107 ms. All fields agreed. Both warm requests used a single tool call each. Exact selection saved 1,881 reply bytes (18.6%) before accounting for longer arguments. Neither comparison establishes a provider token saving.

### First reads and uncertain delivery

[CLI tests](../../tests/suite/cli.rs) reproduced two ways the displayed and stored lists diverged. With no delivered order, numbers were resolved against a live list that could grow after a lost refusal. A new batch part printed by a note advanced the comment cursor even on a broken pipe and failed to establish the part’s criteria on success.

A writer now needs a supplied or delivered order. A numbered refusal includes the current order for a direct, checked retry. A delivered batch announcement covers the displayed description, criteria and comments. A closed pipe preserves previous evidence. A missing acknowledgment leaves a durable indication of uncertainty. A later fresh read or a delivered correction resolves it. This adds no call to a successful handover with a known order. An unseen order costs a refusal of at most 150 bytes in the fixture and one retry. A delayed acknowledgment can require an explicit read. A numbered command in a new clone that never saw the task also requires confirmation.

### Sharing a checkout at a terminal

In a disposable SQLite project, Anna read USD then EUR. Ben replaced the list with EUR then USD. Both terminal members lacked an explicit session, so their read histories had the same empty key. Anna’s `--met 1` marked EUR. The [terminal regression](../../tests/suite/cli.rs) now checks the mark on USD and guards descriptions in both directions. The read key falls back to the member when no session is available. This changes neither who owns the claim nor the terminal’s permission to work with it. Separate agents should keep using distinct session IDs.

On 2026-12-29 Anna’s two-command journey took 40 ms to read (145 bytes) and 84 ms to mark (50 bytes). Ben’s intervening change took 62 ms. A terminal read with the pre-receipt executable or with `f745f84` invalidated the per-member order because the shared key cannot identify that reader. Both trials got a 92-byte correction in 44 or 51 ms and completed in one 50-byte retry in 76 or 73 ms. Agent sessions were unaffected in [the fixture](../../tests/suite/cli.rs). The two planning updates for these cases on the private Git remote took 1,840 and 1,740 ms, including 1,519 and 1,511 ms in the pushes.

### Saved marks in correction replies

A diagnostic for an invalid position used to rebuild every checkbox as empty, including a confirmed mark in a pending note. The same bug affected plan steps. [Two reproductions](../../tests/suite/cli.rs) verify the marks without a second lookup. Ordinary and corrective lists share the formatter. After a failed handover with provisional marks, only the order can be reported reliably. This keeps the original response length for ordinary numbering errors and avoids presenting a refused update as stored.

### Recovery after an allocator reset

HIGH found a counterexample to RP-13. After loss of the creation reply for PAY-1, damage to its ID and a reset of the next number to 1 made the retry see an empty identity range. It created PAY-2. The Git fixture now tries a malformed UUID and a numeric ID, repairs each from history and verifies the retry recovers PAY-1. The proof covers every issue path, including those outside the allocator range. Views limited to point reads cannot prove absence. Only unresolved retries need that check, so ordinary creation uses the same invocation, reply and Git operations.

### When only a link survives

On 2026-12-29 a HIGH review identified a case that a path check could miss. Restore the settings from after PAY-1 and remove PAY-2, leaving PAY-1 blocked by PAY-2. The old counter agreed with every remaining path. The next idea took PAY-2 and an explicit retry of its lost run could instead claim PAY-1. The same problem occurred inside a gap between 1 and 9. [SQLite and Git fixtures](../../tests/suite/repair.rs) from MEDIUM reproduced the missing blocker and the failure to repair from a fresh clone. Additional tests cover all four relationships, closed issues, legacy settings and reassignment of a saved run. An imported link needs no separate history entry, so requiring edit history as proof would lose valid links.

An old settings record makes a valid dependency indistinguishable from an accidental reference to an unused number. Keep both until an original record is available. The [repair rules](../specs/repair.md) recover linked records and number reservations together. The original conflict test now checks the refusal for PAY-77 and the separate automatic repair for a self-reference. A second Git reproduction replaced a split issue with corrected whole JSON and then removed it. Looking up the last deletion of each path separately mixed revisions. Batch the parent revisions in one object read so only complete versions qualify.

A disposable local Git run of the debug client refused a conflicting creation in 280 ms with 109 bytes and 40 ms inside Git. One repair returned 61 bytes in 575 ms including 148 ms in Git. A projection confirmed the exact IDs and dependency, a separate check found no problems, and the next new task received PAY-3. Previously repair fetched the same snapshot a third time because it confused historical deletions with a divergent local copy. Removing the extra fetch changed 25 top-level Git processes to 21, from 716 ms including 168 ms inside Git on the preceding run. These are individual observations. The recovery path takes the same agent calls with no confirmed provider token difference. The old behavior of assigning the wrong task has no successful cost baseline.

### Invalid inherited priorities

A HIGH review found that an unsigned byte outside 0–4 could reach a child even though explicit input and import both reject it. A disposable Git fixture with a parent priority of 5 reproduced the leak. An omitted priority now refuses creation in the same call and points to doctor. An explicit value, including none, still wins. Doctor can restore the old priority. No new call or bytes on valid creation.

### Reconciling status totals

HIGH found that an issue in an unknown state counted toward the total but disappeared from every state row. With the state changed to `doing`, the SQLite fixture reproduced a total of one and no rows. Both text and JSON now refuse with the issue, state and doctor command. After repair the sum of all states matches the total. The valid path keeps the one-call BU-12 limits.

A second reproduction duplicated a state key or milestone number in a disposable tracker. One issue could contribute to two rows. A reference does not identify which definition should survive. Both status formats and repair now refuse the ambiguous settings without rewriting either row. The [fixed cases](../../tests/suite/repair.rs) bound the one-call diagnostic at 192 bytes.

### What blocks a batch

With one prerequisite on the wrapper, two planned parts sharing an external prerequisite and one edge inside the batch, impact showed only the wrapper's blocker. The review fixture now checks all three distinct external prerequisites in another milestone, including when a blocker is removed. Claim selection and reporting share the same rule for excluding siblings. BU-13 keeps this to one call and applies the same byte ceilings to the new fixture. An active claim shown by impact now carries its identity through delivery, so an intervening replacement cannot be taken over silently.

### Rechecking interrupted reads and claims

Two HIGH reviews of `92d6ce5` supplied concrete sequences for the following checks before they ended. The author reproduced all five locally. The [CLI](../../tests/suite/cli.rs), [pending store](../../tests/suite/copy.rs) and [repair](../../tests/suite/repair.rs) tests use isolated projects.

| Sequence | Observed failure and decision |
| --- | --- |
| Interrupt delivery of a changed description, remove it, then read only runs or criteria. | A partial response erased the distinction between an unknown change and an originally empty description. Preserve uncertainty across the partial read. A refusal shows the removal. One assessed retry completes without an intervening lookup. An unchanged or omitted field in the interrupted reply must not revoke a known value. |
| A terminal member has seen a different holder. Another session takes over. A legacy client reads a partial result. | The old terminal key invalidated the member’s view of the claim as well as the description. Retain the need to check the holder. A replacement warning must arrive before take-over. Both paths above have a 256-byte cap for the refusal. |
| A claim loses its reply, someone releases and closes that issue, and another issue becomes eligible. | A search among open issues alone reused the old run ID on the second issue. Resolve an interrupted or supplied ID against all recorded runs. A new automatic claim may start under a new ID only after retirement is established. A newly generated ID needs no history scan. Doctor names a repeated ID without guessing which issue to change. |
| A release without a guard loses its reply. A caller supplies an empty guard. | The earlier key collided with an unguarded release. Refuse an empty ID before attempt lookup. [The executable probe](upgrade-safety.md#old-command-identities) also checked that the genuine retry preserves a newer claim. |

### Tracker costs on the private remote

On 2026-12-29 a warm, selected read of eleven issues and their criteria took 409 ms with 7 ms inside Git. A separate read including descriptions took 61 ms with 7 ms inside Git. One earlier interrupted handover attempt required a read of the requirements. Its refusal took 1,020 ms including a 763 ms fetch. After checking the shared evidence, four handovers took 1,667–1,829 ms each, with 1,477–1,551 ms in each push. One shared state change then accepted all four issues in 1,901 ms including a 1,648 ms push. Grouping that last operation avoided three separate publications.

Some cold reads exceeded the 1 s investigation threshold. A High priority selection took 6,908 ms with 6,226 ms fetching, compared with a 97 ms warm read including 9 ms inside Git. A nine-issue request during other work took 7,645 ms including 4,115 ms fetching and 259 ms reading objects. The Git totals explain only part of that delay. Five updates recording the review cases took 1,484–1,720 ms each with 1,337–1,492 ms inside each push. Searching for sparse imports took 1,192 ms including an 853 ms fetch. Creating TRK-109 took 1,962 ms including a 1,546 ms push. These are elapsed times from launch to exit. Internal Git calls do not add agent tool calls. No provider token comparison was made.

On 2026-12-29 one installed `trk show` retrieving ten specific issues with state and criteria took 1,032 ms. Git accounted for 800 ms including a 771 ms fetch. Planning and claiming TRK-56 took 1,855 and 2,038 ms with 1,546 and 1,653 ms in the pushes. Creating, claiming and updating TRK-110 took 1,750–1,995 ms with 1,511–1,595 ms in each push. Three updates from the follow-up review took 1,676–1,808 ms each with 1,494–1,649 ms in the pushes. Each measurement was one invocation. Ten Git processes inside each invocation add elapsed time, with no separate model replies.

### What one tracker invocation does in Git

I ran a small functional probe with the installed `trk`, Apple Git 2.54.0, a temporary repository, a separate local bare remote, a fixed member and session, and no global Git configuration. Git Trace2 recorded command names per invocation. Root sessions count Git commands started by Tracker. Nested sessions include Git helpers and local remote processes. Setup, explicit code Git commands and verification are excluded. These figures describe this sequence on one machine, with no competing writer, retries, hosted latency or real agent.

| Operation in order | Tracker invocations | Root Git commands | Nested Git commands | Fetch / push | Reply bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Create first Todo with one criterion | 1 | 13 | 9 | 1 / 1 | 53 |
| List ready from current copy | 1 | 3 | 0 | 0 / 0 | 33 |
| List ready with `--fresh` | 1 | 9 | 2 | 1 / 0 | 33 |
| Claim using `next` | 1 | 9 | 7 | 0 / 1 | 76 |
| Hand over using `finish --met 1` | 1 | 9 | 7 | 0 / 1 | 13 |
| Show the issue in Review | 1 | 3 | 0 | 0 / 0 | 120 |
| Accept as Done | 1 | 9 | 7 | 0 / 1 | 39 |
| Create three independent backlog issues | 3 | 27 | 21 | 0 / 3 | 78 |
| Change priority on all three with one `set` | 1 | 9 | 7 | 0 / 1 | 84 |

The warm claim and handover together took two tracker invocations, 18 root Git commands, 14 nested commands and two pushes. Their replies totaled 89 bytes. Each warm write used `rev-parse`, `check-ref-format`, `remote`, two `cat-file` calls, `var`, `fast-import`, `push` and `update-ref`. A cached read used the first three. These operations primarily cost process and transport time. They consume model context only to the extent that their results, errors or follow-up calls reach the model. Git configuration, remote transport and freshness can change these counts.

Three listings of the same three tasks returned 84 bytes as text, 91 for number and title in JSON, and 232 with priority, state and blockers added. A fresh read confirmed three Medium backlog tasks and one Done issue. The two ready listings above were for comparison. An ordinary worker can call `next` directly when it wants the next eligible task.

**Measurement separation.** TRK-90 measures actual agent attempts and token cost. TRK-47 covers authorized paired comparisons. TRK-91 investigates elapsed time and avoidable Git work. Count a backend retry as an agent attempt only if the agent actually makes another tool call. Use aggregate measurements and the [paired protocol](../agent-tests.md#rules-for-conclusions).

### Reusing verified Git information

On 2026-12-29 a full integration run on this Mac took 1,418.65 s for 697 tests. It exposed a retry bug and missing test discovery. A process sample confirmed two test workers in disposable repositories. This prompted a second look at local overhead. The tests never write project issues.

[Git revision syntax](https://git-scm.com/docs/gitrevisions) supports both a commit selector and a path. A single `cat-file -e <id>^{commit}:tracker.json` verifies a known base. A miss still distinguishes an unavailable commit from a code branch. The [clone option](https://git-scm.com/docs/git-clone) `--config` lets test helpers set both disposable identities while cloning. The initial seed passes both settings to its one commit. No configuration on a developer's machine changes.

The installed optimized binary and the development candidate each ran the following sequence three times with Trace2, alternating which ran first. Each trial used two disposable clones, a local bare remote, a fixed session, no user Git configuration and one issue with one criterion. After the other clone read the original title, the first claimed and handed over the issue. The second submitted an advisory comment from the older revision. The first then confirmed both comments in order, the mark and Review. Each row took one CLI invocation per variant. Elapsed time covers launch to exit.

| Step | Root processes before → after | Elapsed before in ms | Elapsed after in ms | Reply bytes, either |
| --- | ---: | ---: | ---: | ---: |
| Warm projected title | 3 → 3 | 69–75 | 72–75 | 19 |
| Fresh, unchanged | 5 → 5 | 133–161 | 135–160 | 19 |
| Claim | 9 → 8 | 320–350 | 305–353 | 62 |
| Handover | 9 → 8 | 309–359 | 311–485 | 13 |
| Intervening write and retry | 20 → 18 | 598–722 | 571–731 | 20 |

The claim and handover still require two invocations, 75 reply bytes and two publications. These are shorter example inputs than in the earlier probe. Each competing write needs two conditional pushes and one refresh. Combined user and system CPU time for that write ranged from 370 to 474 ms before and 407 to 470 ms after. Build modes differ and elapsed ranges overlap. The evidence supports fewer processes with no extra agent actions. It leaves wall-time and token savings open. Two separate real claims exceeded one second at 1,658 and 1,553 ms, with 1,449 and 1,385 ms in the remote push. Keeping the claim exclusive rules out reporting success before that push.

## Load from Git processes

On 2026-12-29 the owner reported heavy load from the many Git processes. A throwaway clone with a local bare remote gave these counts, including the processes that Git starts itself. A local remote also runs the receiving side of a push here, about five of them. CPU is the mean of 20 calls, or 5 for the last two rows, on the owner's Mac. The earlier figures are from the installed release build, the later ones from a development build, so the gain is not overstated.

| Command | Processes before | Now | CPU before | Now |
| --- | ---: | ---: | ---: | ---: |
| `trk ls`, from the local copy | 3 | 0 | 45.2 ms | 7.0 ms |
| `trk note` | 3 | 0 | not measured | not measured |
| `trk set` while a note waits | 27 | 10 | not measured | not measured |
| `trk ls --fresh` | 7 | 3 | 91.2 ms | 27.8 ms |
| `trk new` | 15 | 10 | 66.3 ms | 21.7 ms |

| Cause | Consequence |
| --- | --- |
| macOS starts `/usr/bin/git` as a launcher for the real one, 13.0 instead of 6.9 ms CPU for `rev-parse` | Start the real one directly, unless PATH or `DEVELOPER_DIR` chooses another. |
| Every session asked Git for its directory, the branch name and the remotes | Look at an ordinary clone and its configuration directly, and at the remote only before an exchange. Worktrees, subfolders and a remote from an included file still ask. |
| Waiting notes had a publication of their own before a change | They are stored in the same one, before the change, because it may end their run. `trk doctor --repair` is the exception: it writes records from its own reading and would overwrite them. |
| Every write checked its base commit again | Remember the last commit found to hold a tracker. Our own reference cannot prove that, since it follows a branch that may hold code (GB-07). |
| Tests forced writes to disk and tidied repositories that live for seconds | Off in `scripts/check.sh`. |
| The build folder exceeded its limit after nearly every run and was compiled again | Do not count the build for `cargo install`, and allow 3 GB, since 1.5 GB was still exceeded by every check. |

What remains for a write is the author, the new commit and the push. A library instead of the program would need its own handling of credentials, SSH and proxies, so it is not worth it for three short processes.

One full check started 64,594 Git processes: 30,520 by Git itself, mostly for both sides of a fetch or push, 25,527 by `trk` and 5,619 by the test code. Asking for the remotes was 4,951 of them, and automatic maintenance 2,428, although the environment had switched it off, because Git does not hand such settings to the receiving side.

After most tests had moved to SQLite and the server, a full check of 1,035 tests started 38,526 (2026-12-30, `22487b1`, 983 s while another program used the machine). 443 tests use Git, and the 100 largest of them cause half of it. Three upgrade tests and three others have left Git since then. A test that kills a push or reads a branch cannot.

## Independent review

Findings on 2026-12-28 at `c93601f`, including corrections after challenges. Evidence came from disposable Git and SQLite fixtures, source inspection and official Linear materials. The review did not exercise a live Linear workspace or a server migration. Record research by actor, object, operation and event, including inbound references. Check both the docs index and pinned schema. Verify a sample independently and map outcomes all the way to tests or specific criteria.

| Finding | Evidence and decision |
| --- | --- |
| Upgrade order and compatibility (F1–F3) | Among 50 items, only the CLI split had an enforced prerequisite. If all High tasks became eligible together, migration came eighth. An old writer discarded extra nested comment, criterion, link and milestone fields. A new top-level blocking field survived but the old client still claimed work. Both semantics and representation require [compatibility checks](../continuity.md#preserve-this-projects-work-as-trk-evolves). Permit compatible work independently. |
| Coverage and delegation (F4–F5) | Scenario references alone overstated task coverage. Linear sessions are an incoming relationship. trk separates designation from execution. |
| Stale handover (F6) | The reviewer changed a description after claim and handed over without notice. A new criterion was refused. An ordinary comment arrived in the success reply. Protect material changes before publication and at final handover, preserving a single ordinary finish call. Ordinary discussion should stay advisory. |
| Priorities and measurement (F8–F10) | Keep dependency explanations separate from aggregate counts. Split offline measurement from paid trials. Protect task selection, caller permissions and migration compatibility. Compare agent tools using transcripts and system performance using elapsed time. |
| Retry identity (F11, corrected) | The original duplicate-create hypothesis overlooked [store_new](../../src/cli/issues.rs) and [create](../../src/rules/people.rs). The attempt ID becomes an immutable issue ID that survives compaction. A recovered create can still mark intervening edits as seen without showing them. A separate risk affects [once_on](../../src/cli/session.rs), where forgotten command IDs can permit replay of a release against a later holder. Check both with lost-response fixtures. |

### Follow-up on the revised backlog

Two reviews examined `959547c` against a refreshed tracker. The reviewer independently checked all 87 scenarios and their criterion references. The first revises the [linked creation proposal](bulk-creation.md#independent-review). The second supports the cost separation and messaging decision, with these corrections.

| Evidence | Disposition |
| --- | --- |
| Converting labels to groups depended on the group definition that it was meant to unblock. Changing an existing group to single selection can also invalidate assignments. | TRK-70 provides compatibility, TRK-55 defines groups and refuses conflicting conversions with a count, then TRK-95 migrates existing labels. TRK-96 owns lifecycle operations. |
| The reviewer removed all command IDs in an isolated repository. Repeated creation still produced one issue. A repeated release removed a subsequent claim and a repeated comment appeared twice. | Preserve creation identity and correct what a replay counts as read in TRK-88. TRK-101 guards replay without retained history. Linked creation needs its own durable request identity. |
| The reviewer raced opposite parent edits five times. Each race admitted one change. The earlier index instead pointed at validation inside a new plan. | TRK-103 adds the missing race guard and separates the [Linear priority default](https://linear.app/docs/parent-and-sub-issues) from assignee inheritance. A child created without an explicit priority should inherit its parent's priority once. An explicit none still wins. |
| The original comparison could imply that bulk creation always reduces agent calls. | Compare one shell call with one bulk call as well as separate commands. Include corrections after bad input, partial visibility, elapsed time and lost replies. |

### What we reproduced after review

On 2026-12-28 the [lost-reply fixtures](../../tests/suite/retry.rs) closed the CLI's output pipe, stored a release, let a second clone claim, then pushed the receipt past the 500-command boundary. The original implementation released the second holder. With an intervening comment, the same mechanism duplicated a comment. A second compaction still left ordinary and batch creation deduplicated by issue ID. A prefix of an ID and a subject line resembling a receipt could also give a false positive. [ST-11](../specs/storage.md#checks) checks exact receipts, lost history and a delayed original racing the retry. Existing attempts without a recorded base recover a known receipt but cannot prove a miss in truncated history.

The [create and milestone fixtures](../../tests/suite/edit.rs) showed a different risk. A terse replay returned the current record and implicitly acknowledged someone else's description or numbered criteria. The next edit could overwrite an unread change. The same happened on [milestone replay](../../tests/suite/milestones.rs). A repeated create after manual damage also allocated another issue, and with duplicate IDs it silently selected the higher number. [RP-13](../specs/repair.md#checks) checks damage, deletion, duplicate IDs and unrelated work.

In two local Git trials with fresh synthetic projects, the installed CLI recovered a lost release in 279–294 ms and a lost comment in 241–266 ms. The development build took 179–195 ms and 177–210 ms respectively with identical 92 and 94 byte replies. Ordinary creation and claim still took one invocation each, with 17 and 29 reply bytes. A compacted-away receipt now cost one refusal of 115 bytes in 225–239 ms and requires inspection. Previously one trial returned success because consecutive identical comments collapse. With an intervening comment, the installed version stored the duplicate in 465 ms and the candidate preserved one copy. These are command timings through exit on Apple Git 2.54.0 using local file transport, with different build profiles and no hosted network. No provider savings can be inferred.

The [bulk-creation review](bulk-creation.md#independent-review) records two later reviews separately.

A second HIGH review of `03bb159`, `8cd9f6f` and `0d19069` led to the following offline reproductions on 2026-12-28.

| Failure | Evidence and consequence |
| --- | --- |
| A release needed no change and the reply was lost | The next claim was released by retry. All three stores also reapplied a command that lost a write race and was already satisfied on refresh. The [contract](../../tests/suite/contract.rs) now requires a local completion record without a shared write. |
| A database was restored with records but without receipts | SQLite let the old release end a newer claim. The [restore fixture](../../tests/suite/repair.rs) covers SQLite and server. An incremental sync on a missing receipt checks the original history only when the base differs from the synchronized state. |
| Another identity hid the original one | Overwriting the first ID with the second allowed a third allocation. [RP-13](../specs/repair.md#checks) requires distinct IDs across the issued range on an unresolved retry. A deliberate replacement with a different, unique, valid identity cannot be distinguished from intact data by this check alone. |
| A hidden value became editable | Repeating a milestone title, losing a conflict on both output pipes or losing a read on stdout all allowed an unseen description to be overwritten. The [retry tests](../../tests/suite/retry.rs) check delivery before acknowledgment. |

### Changed requirements during handover

[Linear](components-and-workflows.md#changing-requirements-during-a-run) informed TRK-87. In [the two-clone case](../../tests/suite/efficiency.rs), the original worker submitted the previous description and reached Review after a conflicting edit. The same transition affected multiple parts. The implementation now returns the changed descriptions in the refusal. A revised summary and criterion evidence reach Review in one retry. A later reviewer answer remains visible on the next claim.

On 2026-12-28 a synthetic local Git trial timed each process through exit on the same host, with separate sessions and a file remote. The ordinary claim and finish produced 82 reply bytes in two Tracker invocations on both builds. Installed times were 317 and 329 ms. The candidate took 322 and 313 ms. For the conflicting edit, the installed build silently accepted the outdated result in 324 ms. The candidate took 314 ms to claim, 240 ms to refuse and 306 ms to finish after correction, 226 reply bytes in three invocations including a new advisory comment. Setup, competing writes and independent verification were outside the agent journey. These are individual samples across build profiles. Provider calls, tokens and hosted latency were not measured.

### What the last delivery hop changes

The independent reviews of `f8010ec` led to the following offline cases on 2026-12-28. These are additional to the earlier reviews. They require no live credentials or provider sessions.

| Reproduction | Outcome and guard |
| --- | --- |
| A reviewer clears a point on a handed-over batch part. Repeat its lost finish reply with the old `--met`. | The checkbox was set again. The [part retry](../../tests/suite/cli.rs) now checks the previous handover before applying points. |
| Another clone reverses two criteria. Lose the reply to a numbered change and repeat for its short receipt. | Deleting the original first criterion deleted the other one. Evidence now advances on actual delivery of the new order. A count or receipt carries no order. |
| Replace one stored UUID with arbitrary text or remove its issue number after an interrupted creation. | The retry issued a second number or confirmed issue zero. [Repair](../../tests/suite/repair.rs) distinguishes canonical IDs, imported identities and repair placeholders. Duplicate or malformed identities cannot authorize another allocation. A valid unique UUID deliberately substituted by hand still needs independent history to detect. |

## Reconciliation for the owner

The active backlog snapshot has six High, four Medium, four Low and 21 unset priorities. A priority changes selection among eligible tasks. It does not promote work from Backlog. The recommendations below preserve all accepted items and avoid a second copy of the same task.

### Proposed changes with immediate value

| Proposal | Suggested priority | Why and how to tell it works |
| --- | --- | --- |
| New · Upgrade existing trackers safely | High | [EW-07 through EW-11](../continuity.md#preserve-this-projects-work-as-trk-evolves) go beyond the command rename in TRK-52. Rehearse on old fixtures before introducing incompatible rules. Preserve IDs, claims, pending work, historical classifications and closure. An old writer cannot bypass a new constraint. |
| Extend TRK-55 · Group behavior throughout editing | High, unchanged | Add rename, archive, group conversion, conflict detection and simultaneous single-choice edits. Preserve old free labels and independent concurrent tag edits. A mixed group conversion must preview conflicts without losing assignments. |
| Extend TRK-56 · Shared selection semantics | High, unchanged | Check selection and claim together. A specialist with no match must get no work. Keep named views optional so TRK-56 can precede TRK-63. |
| Extend TRK-63 · Filter by priority and label group | High for basic selection, keep saved views Medium | Select High backlog items directly, combine with readiness or component, distinguish unset priority and preserve default ordering. A saved group view follows new members and never broadens silently. |
| Promote TRK-54 and TRK-53 · Status and milestone filtering | High for status, Medium for milestone filters | Answer recurring status questions from one snapshot. Preserve the difference between complete progress and explicit closure. Keep the two existing issues distinct. |
| New · Create linked independent issues in one operation | Medium | Preview several issues with criteria, local references and priorities. Allocate numbers at commit, detect invalid links before writing, commit all or none and return the assigned numbers. Retrying an uncertain operation must not duplicate work. |
| Extend TRK-47 · Measure actual work | Medium for instrumentation | Separate the costs above and identify missing measurements. Keep the full set of paid comparisons conditional on an explicit decision. |

**Suggested first slice.** Agree on compatibility and test old project fixtures alongside TRK-55, then verify TRK-56 under contention. Use the same selection rules for small queries. Keep dependency explanations (TRK-57) and feedback (TRK-58) at High. The other sequencing suggestions are design advice.

## Acceptance criteria and their history

Evidence from 2026-12-28. A MEDIUM review compared the primary public documentation. The author verified the relevant sections, inspected the issue rules and measured both Tracker binaries. Only trk ran in these probes.

[Backlog.md v2.1.1](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#task-management) groups check, uncheck and remove operations on numbered acceptance criteria in one edit. It distinguishes per-task criteria from the [project Definition of Done](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/README.md#definition-of-done-defaults). Finishing checks both lists after that edit. Its [workflow history](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#workflow-history) groups ticks by command and keeps the numbers as saved. Insertions, removals and changed wording are absent. A number can mean something else after a later edit.

[Linear's editor](https://linear.app/docs/editor#lists) supports checking and unchecking nested lists. Linear [documents drag reordering](https://linear.app/changelog/2024-04-24-editor-improvements#fixes) and [restoring earlier descriptions](https://linear.app/docs/creating-issues#revertrestore-issue-description). Its [November 2021 release notes](https://linear.app/changelog/2021-11-08-linear-preview-new-filters#fixes-and-improvements) say checking an item stopped adding a generic description-change event. These sources do not establish an audit trail for each item or a mandatory completion rule.

trk already treats the Markdown “Done when” list as structured, per-issue acceptance criteria. The current [history comparison](../../src/rules/work.rs) checks only ordered texts. A change to wording leaves a field name and no text. A mark alone leaves no event. A reviewer cannot tell whether “works offline on iPad and iPhone” became “works offline” before the task passed. [Issue history](../specs/issues.md) records the actor and time for each emitted event. The actor is a client assertion.

The review recommends one event per affected issue and command. Keep only the changed points with exact text and checked state. Record old texts and new texts rather than pairing unrelated removals and additions by position. A mark can record just its new value and text. A pure reorder needs only the field name. Provide a count summary in `show --history` and an exact delta in `show --json history`. Never manufacture content for past events. Existing `Event.from` and `Event.to` accept JSON. Verify compatibility by round-tripping an older writer, which may display the raw values. No additional event for a no-op, replay or rejected handover. Keep ordinary replies and the default Markdown projection unchanged.

| Action on a four-criterion fixture | Tracker invocations | Reply bytes | Installed / candidate elapsed ms |
| --- | ---: | ---: | ---: |
| Add two with repeated `set --criterion` | 1 | 19 | 486 / 287 |
| Claim with the numbered list | 1 | 117 | 624 / 317 |
| Save progress with `note --met 1,3` | 1 | 20 | 160 / 99 |
| Finish with the other two verified | 1 | 13 | 585 / 342 |
| Reopen two with `set --not-met 1,3` | 1 | 112 | 334 / 487 |
| Remove one with `set --not-criterion` | 1 | 94 | 425 / 408 |
| Replace the list with `set --criteria` | 1 | 26 | 391 / 430 |

These are single observations on a disposable local Git remote. They include Git and exclude model time. A straightforward claim and handover takes two invocations without an intermediate note. Caller tool counts depend on packaging. No provider token saving follows from byte counts. The list replacement kept the unchanged checked text. A session using a removed number got an actionable refusal.

Both tested clients had an avoidable retry. After saving 1 and 3, `finish --met 2` returned a 130-byte refusal recommending `--met 4`. Applying it gave a 132-byte refusal recommending `--met 2`. A rejected handover stores none of its marks. Only `--met 2,4` worked after verifying both. Preserve atomicity and suggest the complete, session-correct retry without encouraging an unverified mark.

### When two criteria have the same wording

On 2026-12-29 a disposable issue accepted `A`, `  A  ` and `B` as a replacement in 56 ms. Marking point 2 checked point 1 in 62 ms. Reordering to `B`, `A`, `A` checked both in 61 ms. The two replies took 52 and 18 bytes. The old rule looked up text when marking and collected met texts when reordering. Both operations required one match per normalized text.

[Linear’s editor](https://linear.app/docs/editor#lists) supports inline checklist changes. Its [description history](https://linear.app/docs/creating-issues) can restore prior content. [Backlog.md’s command reference](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#task-management) documents numbered edits. Neither documents a rule for transferring evidence between identical texts after reordering. The [trk criterion rule](../specs/issues.md#criteria) keeps repeated appends safe, refuses ambiguous replacements and preserves unambiguous marks on a corrected list. It keeps existing work readable and leaves a queued statement visible when it cannot identify one checkbox. [Offline cases](../../tests/suite/edit.rs) cover failure positions, repeated appends, import, editor drafts and a two-call correction.

On a local Git fixture, the bad replacement returned both positions and a correction in 146 bytes and 413 ms including 97 ms in Git. The replacement and mark used two invocations, 80 reply bytes and 406 and 451 ms respectively. The three calls plus fixture assertions took 1,296 ms. A normal claim and handover then took 376 and 452 ms with 89 reply bytes together. Recording and claiming the regression on the project remote took 1,907 and 1,704 ms, with 1,553 and 1,463 ms in the pushes. No correct before-and-after token comparison is available because the earlier commands marked the wrong points.

### Following a handover correction

On 2026-12-29 a HIGH review identified a race after the original correction fix. A Git regression stopped a queued note at publication after the refusal named EUR. Another writer replaced EUR with JPY. Retrying the printed mark numbers then completed JPY. With a lost refusal, an unseen appended criterion was also acknowledged by number. An independent server fixture found that a plan error with the same text as reordered criteria could acknowledge that order. All three failed before the change.

Corrections now carry the exact fields from the deciding snapshot through delivery, including description conflicts for issues and milestones. The CLI no longer infers them from a diagnostic suffix or a later copy. A refusal for a number beyond a previously delivered list shows the new numbering and costs one deliberate confirmation, even for an append. A former test that expected an unseen new number to be accepted now verifies the correction and retry, as well as an existing number remaining valid. This is the cost of protecting a different task requirement from a mistaken check. The ordinary two-call handover and the existing BU-15 correction budget apply unchanged.

On 2026-12-29 I ran the same four-point task with the installed client and the candidate on independent local Git fixtures with Trace2. Both first saved 1 and 3. From the first refused handover to Review, following the original advice once and then correcting it took three invocations, 254 reply bytes and 1,003 ms. Individual times were 470, 224 and 309 ms. The candidate named 4 as remaining and supplied `--met 2,4` for after verification. The two invocations took 470 and 327 ms, 797 ms total and 123 reply bytes. Both stored the four marks and one summary. Claim and note replies were identical at 84 and 20 bytes. A caller issuing one tool per invocation avoids one tool attempt. Actual model tokens and costs remain unknown.

[CL-32 and BU-15](../../tests/suite/efficiency.rs) also exercise delivery after reordering, a later part in a multi-issue handover and the following second failure. A first correction showed the newly added EUR test as point 2. A later edit replaced it with JPY. The old retry accepted JPY despite the agent having verified EUR. A complete correction now refreshes changed numbering, including appended points. A lost correction cannot change that session's numbering. A batch retry names a note on the affected issue because a multi-issue `finish` cannot accept numbered marks.

## Handover and delivery follow-up

A read-only review of `92d6ce5..634f883` on 2026-12-29 identified seven cases. The review used the committed code and two small SQL examples. The implementation checks below reproduce the outcomes in disposable trackers. The review found no example of a mark landing on a different point or two simultaneous runs on one issue.

### Claim recovery

- TRK-101. The [local copy](../../src/tracker/copy.rs) asked SQLite to interpret individual strings in a damaged list as JSON. A closed issue could therefore stop all claims with a misleading local error. Check object entries for a matching ID and leave other values to [doctor](../specs/repair.md). The [regression](../../tests/suite/repair.rs) tries a string, null, number and Boolean. An explicit claim still takes one call and a compact reply, without another fetch.

### Comments delivered with the issue

TRK-87. A MEDIUM agent prepared the [local Git fixture](../../tests/suite/comment_delivery.rs). A reviewer's comment lands after the claim, then a pending note on another issue refreshes the local copy. Counting comments from that newer copy hid the unseen comment. A second case showed that displaying only a reviewed part's title could also hide feedback. Count comments from the records used for the reply, keep prior observations for summary rows and advance the counts only on successful delivery. Both fixtures failed before the change. The Git case now needs three worker invocations through handover, including a useful progress note, and no poll. An ordinary claim and handover still need two. The change removes repeated local reads. No extra shared publication is needed.

### Reopened points and interrupted reads

- TRK-106. A reviewer cleared a point on a batch part in Review. A different summary and a handover of the parent both used to succeed. The [two paths](../../tests/suite/cli.rs) now refuse with the missing point and the exact way to record proof. A replay of the original part summary still preserves the reviewer's decision. The parent reuses the children already loaded to find unfinished work.
- When a person changed both the description and checklist, `finish` returned them one refusal at a time. The [cost fixtures](../../tests/suite/efficiency.rs) require three worker invocations instead of four on one issue. For two parts with different changes, a fourth invocation records the verified marks on the affected part. Neither needs a separate lookup. Only delivered corrections count. The ordinary two-call path has unchanged output.
- A plain progress note used to require a fresh read and a retry after an interrupted reply. It now takes one call. Numbered marks still need evidence. If that reply was interrupted, the correction includes the current description, even when empty, and the current numbered points. A live concurrent reply remains protected. See [older-client compatibility](upgrade-safety.md) for the corresponding local upgrade case.

On 2026-12-29 a disposable local Git run of the debug client with both requirements changed took 754 ms to claim, 520 ms to return the correction and 810 ms to finish. Top-level Git time was 317, 80 and 320 ms respectively. The three logical replies occupied 226 bytes in total. With separate output pipes the CLI also sends the 149-byte refusal to standard error under [CL-14](../specs/cli.md#checks). An adapter that includes both copies in model input would present 375 bytes. These measurements exclude the independent edit and establish neither provider calls nor token savings.

A second TRK-106 check exercised a reordered list without a description change and a handover whose verification no longer matched. Both corrections previously showed positions alone. Render earlier saved points as checked and the rejected marks as open. Preserve the two-invocation [BU-15 budget](../specs/budgets.md#checks). The common success reply is unchanged.

### Expiry on a refused retry

A retry discarded its proposed expiry with the refusal, so the claim stayed active. A direct `next` with that ID reproduced the disagreement between the reply and the stored state. Commit the matching expiry separately on this failure path. The [CLI test](../../tests/suite/cli.rs) reads the persisted result after each refusal. A fresh explicit claim on a disposable Git tracker took 320 ms wall time including 95 ms in top-level Git processes and returned 28 bytes. The local identity scan adds no agent call. Additional synchronization is limited to saving an overdue claim.

### Review decisions on batch parts

On 2026-12-29 a HIGH review reproduced three ways to lose information. A worker could see a projection, an older writer could print a full reply and stop before confirmation, and a second projection could then appear to prove that the worker had seen an empty description. Preserve uncertainty when an older writer replaces an outstanding ticket directly, even if the first reader requested no text. A modern writer first verifies that the earlier reply has stopped and retires it inside the same transaction. The [overlap tests](../../tests/suite/copy.rs) caught an unnecessary correction when both readers could prove they had shown only a list or run ID. The [compatibility cases](../../tests/suite/cli.rs) replay the earlier SQL. A confirmed full read still suffices. Where two partial reads cannot be distinguished from an interrupted full read, prefer one explicit correction.

A standalone task could receive a review answer and then enter a batch. Its claim counted that answer as delivered while omitting it from the text. Reuse the standalone presentation for full parts. A [comment test](../../tests/suite/comment_delivery.rs) checks the answer appears once. A local Git run returned 379 bytes on the claim in 347 ms and 12 on the note in 86 ms, including 96 and 3 ms in Git respectively. No extra lookup is needed. This is a correctness improvement over the shorter incomplete reply.

A handover could also match an ordinary comment verbatim. Deduplication then hid proof of the handover, allowing a replay to reapply a checkbox a reviewer had cleared. Record the batch run with the actual handover. Preserve earlier unmarked evidence across a client upgrade. Omitting that internal ID from a requested comment avoids an extra 54 bytes per UUID in the fixture. The original and repeated handovers each returned 13 bytes in the local Git run, taking 508 and 265 ms including 138 and 42 ms in Git. The disposable tests measure calls and bytes. Model token effects remain open.

Two [follow-up cases](../../tests/suite/rules.rs) failed on 2026-12-29. A marked summary followed by an unmarked correction from an older client was treated as new work on replay. A [resumed session](../../tests/suite/cli.rs) with a different agent name added a second copy of the summary and checked a point the reviewer had cleared. The run ID proves the modern handover even if the display name changes. An ordinary part comment now carries an explicit null marker. When a downgrade leaves the comment type uncertain, preserve the marks and ask for fresh evidence. An exact replay still takes one call within 32 reply bytes. A refusal needs at most 150 bytes in the fixture. The stricter interrupted-note check also verifies that the correction shows an empty description within 160 bytes.

Three further HIGH findings were reproduced by the MEDIUM [CLI fixtures](../../tests/suite/cli.rs) on 2026-12-29. A legacy writer could enter Review while reusing an explicitly ordinary comment. A matching Review transition without a corresponding marked handover now makes the text ambiguous. A second fixture attached a standalone task after the batch claim. Its earlier ordinary comment had acquired the meaning of a handover, so a genuine correction with the same words was lost. Record the comment type before attachment. Finally, a finished parent could make a combined retry return success while the requested part was back in Todo. Check the named parts before confirming replay.

The local Git fixture returned 26 bytes each for an initial combined handover and its valid replay. The candidate took 421 and 169 ms including 107 and 29 ms in Git. After a reviewer returned the part, the old client took 231 ms and reported Todo and Review with success. The candidate refused in 198 ms including 29 ms in Git, with the part ID and the reviewer's recovery action. That takes one call, 68 bytes on one stream and 136 if a tool displays both. Neither issue changed. A separate refusal preserves the marks when the legacy history is ambiguous.

### Independent handovers

On 2026-12-29 six independent handovers and their joint acceptance ran in one shell tool submission. The seven Tracker invocations took 12,079 ms in total. Git took 10,702 ms, including 10,404 ms in seven pushes. Those pushes explain why each invocation crossed one second. They add elapsed time without adding agent tool calls. Each handover needed its own summary and numbered evidence. Sharing one set of marks across different issues would be unsafe. TRK-113 covers a single publication with separate evidence. The [creation plan](bulk-creation.md) covers a different operation.

### Time at a retry

A HIGH review on 2026-12-29 identified a command-wide clock sample. In the [three-backend test](../../tests/suite/contract.rs), a writer evaluates a renewal at exactly 600 seconds after its deadline. A different writer wins the revision. The retry occurs at 601 seconds. The earlier implementation extended the expired claim on Git, SQLite and the server. Sampling the clock for each decision inside its snapshot fixes the renewal, the usage extension and a new claim made alongside overdue work. The actor remains fixed. No additional read or agent action is needed.

In a local bare Git fixture with an overdue claim, a usage report with an extension took 277 ms including 87 ms in Git. Its retry took 142 ms including 27 ms in Git. Each reply was 15 bytes. One explanation and the original run ID survived both commands. This is a single debug-client observation.

### Preserving a retry at the boundary

On 2026-12-29 [two interruption tests](../../tests/suite/retry.rs) reproduced separate failures. An interrupted comment followed by a move lost its marker before the caller received the warning. Closing both pipes then retrying could repeat the comment after an intervening reply. The marker now remains locked through delivery. The caller gets the same inspection command on retry. Only a deliberate repeat after delivery starts a new operation.

A Git compaction retained 500 commits’ worth of receipts. In a disposable bare repository, one commit carrying 499 later IDs followed by 499 manual commits displaced the 500th ID. The installed client returned an inconclusive 115-byte reply and required inspection. The candidate kept the last 500 distinct command IDs. One retry acknowledged the comment in 94 bytes, with one stored copy. This removes at least one separate inspection invocation on that path. The observation measured 704 ms for compaction including 336 ms in Git and 356 ms for the retry including 97 ms in Git. These debug times include concurrent test activity. Exact boundary and beyond-boundary cases also cover a lost release with a replacement holder.
