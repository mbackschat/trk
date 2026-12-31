# Checkpoint delivery and solo tracking

2026-12-29. Evidence for two proposals. Unless marked otherwise, baseline probes used the installed release build at `e07a801`, synthetic issues, temporary directories and local bare Git remotes on macOS with Apple Git 2.54.0. No production tracker was migrated. The installed client measured here predates any changes proposed below.

## Pending notes

[Linear's offline guidance](https://linear.app/docs/get-the-app#real-time-sync-and-offline) describes automatic retry after reconnection and warns that later uploads can overwrite another person's edits. It gives no CLI checkpoint contract. trk can retain automatic delivery while checking claims, preserving late work and distinguishing an unconfirmed note from a stored one. [Current storage rules](../specs/storage.md#confirmed-and-pending) allow local acknowledgement only for notes. A fresh read cannot prove that the local queue reached the backend.

**Tried.** Two runs in one clone queued three notes. A second clone checked visibility using `show --fresh --notes`. The first note remained invisible across `ls --fresh`. A separate comment caused all three notes to appear. The comment made three commits and three pushes, one per pending run and one for the comment. The initial sender iterated runs. Its caller could succeed without proving delivery of every pending note. An unrelated edit is therefore a poor checkpoint.

| Observed command | Invocations | Argument / reply bytes | Estimated argument / reply tokens | Elapsed including Git |
| --- | ---: | ---: | ---: | --- |
| `trk note 1 first` | 1 | 16 / 12 | 5 / 5 | 93 ms, 3 ms Git |
| `trk ls --fresh --json number` | 1 | 28 / 29 | 7 / 11 | 131 ms, 26 ms Git, one fetch |
| Two notes on PAY-2 | 2 | 33 / 24 | 10 / 10 | 90 and 91 ms, 3 ms Git each |
| `trk comment 2 separate` | 1 | 22 / 20 | 5 / 6 | 722 ms, 241 ms Git including 178 ms pushing |

**Independent HIGH review, reproduced in two clones.** The earlier client exhibited three delivery hazards. The [delivery guarantees](../specs/storage.md#delivery-evidence) answer each of them.

| Sequence observed through the CLI | Why it matters |
| --- | --- |
| Resume the same explicit `next 1 --run resume` in A and B. A saves one note, B saves another, B publishes first and A sends later. Only B's note appears. | [Locally assigned numbers](../../src/tracker/pending.rs) are not a shared sequence. The earlier delivery check skipped numbers below the greatest received for the run, even from a different queue. |
| Queue only `--met 1`. A person replaces that criterion from the second clone. After delivery, the replacement stays unchecked and neither the notes nor comments preserve the old mark. | Matching the old wording avoids a wrong check but can lose the work being reported. The agent's attempt to replace the criterion was refused as intended. A simulated human change reproduced the loss. |
| Publish a plan, queue `--tick 1`, release the claim elsewhere, then claim and publish a new plan. Deliver the old note. Its late comment names the successor's first step. | Position is meaningful only in the original plan. Preserve the old wording even when the new item happens to have the same number. |

The review also challenged a broad retry after a single-run failure. A new queue entry could change the retry's effects. Recovery must keep the original selection, author and result across automatic delivery. On a refusal, a restricted worker cannot publish other runs as a side effect. An explicit checkpoint needs separate interrupted-reply tests.

**Development build, 2026-12-29.** Repeated all three sequences on disposable Git clones using [exact delivery evidence](../specs/storage.md#delivery-evidence). Both texts appeared when the second clone sent first. The removed criterion survived as an attributed comment and its replacement remained unchecked. The late tick named the original step. Four local notes took 102–108 ms each, including 3–5 ms of Git. The first text reply remained 12 bytes. The four unrelated comment calls took 606–967 ms including 176–290 ms of Git. A [two-run test](../../tests/suite/pending.rs) showed one additional delivery commit for the two runs together. This eliminates one publication in that case, with no change in tool calls or text for the agent. A separate [same-number test](../../tests/suite/rules.rs) replays both notes after the claim ends.

Damaged local data exposed two other cases. A changed run ID made a note disappear from its original queue. Removing delivery metadata could cause a new empty table to take its place. The tests now require an explicit refusal with the original evidence intact. These private queue checks impose no new shared format version.

**Second review, 2026-12-29.** I reproduced a plan replacement followed by a queued tick marking the other writer's step. Showing a local fallback also counted as seeing the next shared comment. [Delivery checks](../specs/storage.md#delivery-evidence) now preserve both writers' progress and require matching evidence across a partial restore of a batch. A stale local read can no longer recreate a forgotten claim or reduce a newer comment count. These are offline [rule](../../tests/suite/rules.rs), [two-reader](../../tests/suite/copy.rs) and [two-clone tests](../../tests/suite/pending.rs).

The first successful handover with a pending note made one push and then fetched again to discover its own receipt. A [Git trace guard](../../tests/suite/efficiency.rs) checks both `finish` and `stuck`. Removing that fetch changes no agent calls or command text. A no-change decision still cannot acknowledge notes on its own.

**Cost comparison.** Today's CLI has no direct equivalent for confirmed delivery during an active run without another action. Proposed `trk note 1 first --flush` takes one invocation and 24 input bytes versus two invocations and 25 input bytes for the proposed split commands. Either could fit one shell tool attempt. Prefer doing neither when normal handover suffices. For NF-04, a short saved-but-unconfirmed response followed by one retry should take ≤48 input bytes and ≤160 combined reply bytes. Count both output streams. [Current Git startup](../../src/storage/git.rs) already runs Git, so the empty case must settle from local evidence alone. [Project lookup](../../src/project.rs) can identify a clone without a Git process. A truly fresh remote comparison still costs a read.

## Working branches

**Read and checked.** A MEDIUM review compared Backlog.md v2.1.1 with the [existing Git options](git-placement.md). Its [configuration](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/ADVANCED-CONFIG.md#detailed-notes) leaves committing to the developer by default. [Branch visibility](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#branch-visibility-and-concurrent-edits) can combine tasks from other branches and worktrees. That view differs from an ordinary Git merge. [Sequential number allocation](https://github.com/MrLesk/Backlog.md/blob/cd360817b3eb9723381f042d07e3610e43bac855/src/core/record-ids.ts#L166-L222) and [the upstream collision discussion](https://github.com/MrLesk/Backlog.md/issues/711) illustrate the risk when writers see different sets. We did not run Backlog.md. [Linear links a branch to an issue](https://linear.app/docs/github#branch-name) by its identifier. It does not describe making each branch an independent task authority.

**Tried.** A synthetic bare Git repository had two sibling commits adding `2-alpha.md` and `2-beta.md` with the same PAY-2 and distinct identities. `git merge-tree --write-tree` succeeded in 14 ms and the result contained both. Repeating with both new paths named `2.md` gave an add/add conflict in 15 ms. A third branch completed PAY-1 while a sibling still read Todo. [Git merges paths](https://git-scm.com/docs/git-merge#_true_merge) and [branch switches can carry local changes](https://git-scm.com/docs/git-switch#_description). A stable filename improves conflict detection but cannot protect prior claims or prevent resurrection after migration.

**Design choice.** A fixed writable branch would exclude ordinary feature branches. Independent writable histories would need reconciliation before even a solo user could trust a claim. Use one current tracker revision that can travel with normal code commits. The [folder backend](../specs/folder-backend.md#branches) keeps older versions readable. A HIGH review identified cache reuse immediately after switching, restoring obsolete write authority, retargeting a remote after preview and recovering after configuration replacement. The [checks FB-01 to FB-05](../specs/folder-backend.md#checks) cover each. Existing pending-note semantics keep backend replies comparable. Two HIGH reviews of the finished backend on 2026-12-30 found twenty concrete sequences that went wrong, most of them around a restored or copied `.git`. Everything that could lose, repeat or hide a change is fixed, each with a test.

#### Branch switching cost

The proposed name `git-folder` signals the Git checkout requirement. A generic `folder` could also describe an arbitrary directory outside a repository. The name [`main` in the current CLI](../../src/cli/setup.rs) is a default for an omitted tracker name. The examples use `solo` to distinguish that choice from a Git branch.

A second HIGH review traced a claim before branch creation. Switching with unsettled work would require returning to the original branch, releasing the claim and claiming again on the intended branch. That is at least two extra Tracker invocations plus the Git steps. Even a settled feature can leave a sibling hotfix branch behind. A refusal adds one failed call, and bringing the whole tracker across without the corresponding code could misrepresent readiness. Measure through a correct handover on the intended branch. Counting only the refusal understates the cost.

Measured on 2026-12-30 with 300 issues on the owner's machine, median of five: a list takes 20 ms, a change 86 ms and a new issue 137 ms, compared with 16, 38 and 67 ms in SQLite. On an older branch the list takes 142 ms, a refusal 27 ms and 340 bytes, and the comparison with `main` 197 ms. None of them starts Git except the comparison.

| Alternative | Result for two branches |
| --- | --- |
| One writable tracker history, as proposed | Simple prevention of a duplicate claim. Even an unrelated hotfix on an old base can be blocked. |
| Shared numbers with otherwise independent branches | Two new tasks get different numbers. PAY-17 can still be claimed again on a sibling after completion. A new blocker there can go unseen. Discovering that on migration comes too late. |
| Allow independent work selectively | **Open.** Before a claim, check the task, new blockers, children and batch membership, including changes visible only from another branch. Migration must account for unique comments even on a deleted branch. |
| One local tracker with versioned snapshots | Branch switches leave the current list available, as in [SQLite](../specs/sqlite-backend.md). The files now represent historical snapshots. A clone alone cannot recover uncommitted current work. |

These are design traces. The [Git experiments](#working-branches) tested path collisions and divergent states. No implementation or measurements of the proposed command paths exist.

## Solo baseline

Two temporary runs used `trk init --key PAY --backend sqlite` with an isolated absolute `XDG_DATA_HOME`. Both produced `$XDG_DATA_HOME/trk/pay.db`. Without that override the [data folder](../../src/project.rs) is `~/.local/share/trk`. The [SQLite backend](../../src/storage/sqlite.rs) lowercases the key and honors an explicit path.

| Existing journey | Invocations | Argument / reply bytes | Estimated argument / reply tokens | CLI elapsed |
| --- | ---: | ---: | ---: | --- |
| `new Test --state todo`, `next 1`, `note 1 first`, `finish 1 Checked` | 4 | 71 / 71 | 20 / 26 | 236–281 ms for the journey, zero Git processes |
| `trk move main team --backend git --remote origin` | 1 | 48 / 252 | 10 / 59 | 428–520 ms, 135–169 ms Git |
| First read, `trk use team`, retry in a fresh clone | 3 | 64 / 221 | 19 / 71 | 5 + 5 + 206 ms, one recovery trial |

In both trials, after committing and sharing the generated configuration, a new clone had no active tracker. The [replacement rule](../../src/project.rs) carried the machine-local selection forward without supplying a project default. The first run ended there. In the second, selecting `team` restored access to the issue in Review with its note and handover. The failure text appeared on both streams. A folder move must preserve the shared default where it exists and preview the result. Never override an unrelated active tracker.

**Proposed budgets.** Use this one-issue fixture for FB-01 and FB-03. Four Tracker calls end at Review. A switchable snapshot also requires staging and committing, potentially in the same Git invocations as a code change. The proposed move adds one preview to the existing one-call move so a person can check the source and destination before disclosure. Target two calls, ≤200 argument bytes with a 64-character approval and ≤512 reply bytes. A new clone should need one read with no selection call in the default case. Count configuration staging, commit, push and clone separately when measuring that endpoint. They were fixture setup here.

### Switching branches with SQLite

In a disposable checkout on 2026-12-29, `trk init solo --key PAY --backend sqlite` recorded the name `solo` in the local configuration. After creating PAY-1 on `main`, I switched to `feature`, claimed it and handed it over. Back on `main`, `trk show 1 --json name,state` still reported Review and `trk next 1` refused a second claim. The five Tracker invocations after setup took 262 ms combined, 94 argument bytes, 157 reply bytes and an estimated 76 tokens total. They launched no Git processes. The two explicit Git switches cost separate commands outside that measure. The same issue is current on both branches. A historical code checkout does not recover the earlier list.

A separate offline check of [initialization](../../src/cli/setup.rs) confirmed that a second registration of `PAY` in one project failed even with a different name and path or with `--existing`. Reusing the name with a different key also failed. In another repository sharing the same user data directory, the default path collided. The refused creation left the database byte-for-byte unchanged. An explicit separate path started empty. A third checkout using `--existing` with the original key found PAY-1. A mismatched key failed. Each refusal took one invocation and 7–11 ms on this fixture. Use different keys for independent trackers when possible, so issue references remain unambiguous.

A third fixture put `team` (PAY, local Git) and `solo` (EXP, SQLite) in one repository. Registering the second tracker left the first selected. After `trk use solo`, `TRK_TRACKER=team trk ls --json name` returned only PAY-1 in 79 ms including 4 ms Git. The next plain `trk ls --json name` returned only EXP-1 in 25 ms. Each reply was 19 bytes. Both showing PAY-1 from `solo` and using it as a blocker failed with the owning and active tracker names. The [selection rules](../specs/trackers.md#which-one-is-active) avoid a switch and a switch back when a single read concerns another tracker.

In a local bare Git fixture, the [notebook guide](../multiple-trackers.md) used three Tracker invocations to save, list and annotate a personal observation. They took 145 ms combined, 216 argument bytes, 108 reply bytes and about 92 tokens, including the shell overrides. None started Git or advanced the team branch. Creating a separate team issue took one invocation, 112 argument bytes and 73 reply bytes in 430 ms including 138 ms Git. Its description and comments contained no personal material. The explicit test of a cross-tracker blocker failed in 75 ms with a 46-byte reply naming both trackers.

### Measurement limits

The tables count invocations, including failed attempts, and UTF-8 bytes for command arguments rendered with spaces and visible replies. Token estimates use the [offline method](bulk-creation.md#installed-client-and-token-estimates) with `o200k_base`. Total provider tool attempts, model requests, new and cached input, output and token savings remain unknown. Commands sharing one shell tool invocation would count once. Timing includes process launch through exit. No sampled Git-backed call exceeded the [one-second investigation threshold](../specs/budgets.md#design-and-review). Local bare remotes do not predict hosted latency.
