# Repository guidelines

This repository builds `trk`, the project task tracker for coding agents. Use the installed `trk` for project work. Edit this canonical file and preserve `AGENTS.md` as the relative symlink `CLAUDE.md`, so Claude Code and Codex CLI read the same instructions. Global instructions remain applicable. Without access to the tracker of the maintainer leave out all steps with `trk`: they and the numbers `TRK-…` are for work on trk by its maintainer.

## Start here

Find the current issue in [`trk`](#issues), then read what the table names for it, before the first design decision and not after it.

| When | Read |
| --- | --- |
| Any design or review | The [agent cost checks](docs/specs/budgets.md#design-and-review), this section only |
| Any issue | The one specification it needs, from the [specification index](docs/specs/README.md) |
| A module boundary or a technical decision | [Architecture](docs/architecture.md) |
| A command, output, help or error | [CLI](docs/specs/cli.md) |
| Anything that people see on the screen | The [design rules](docs/specs/screen.md#how-the-screen-is-designed), before the first design decision. Then go the way of the person in a [real terminal](docs/agent-tests.md#somebody-who-does-not-know-the-screen) before handing it over. |
| A new or changed issue capability | [Goals](docs/PRODUCT.md), and the rows of [issue capabilities](docs/research/issue-capabilities.md) |
| A proposal | [Proposal workflow](docs/proposals/README.md#from-discussion-to-retirement) |
| Friction with our own tools | The [feedback log](docs/feedback.md). It holds only what is undecided: an entry becomes an issue, a rule or is dropped |

Our own specifications govern this project, not the behavior of other tools. Postponed scope is in `trk ls --state backlog --label postponed`, with reopening conditions. Hooks and scripts for both clients exist once: `.claude/hooks` links to `scripts/`, and `.codex/hooks.json` calls the same files.

## Priorities

When goals conflict, decide in this order:

1. Correct results: no lost change, no issue worked on twice, no success reported before it is stored.
2. Minimize total tokens and agent tool calls per correctly completed use case, including retries, restarts and review.
3. Little to install and operate.
4. Common terms and simple imports, so that people from other trackers feel at home and bring their issues along.
5. Everything else, including presentation for people.

Priority 2 also applies to agents that work on this repository. Read only the lines a decision needs, combine an edit with its check in one call, run only the affected tests and avoid full runs, and delegate only when the report is much shorter than the work. Say in each issue what becomes better for an agent by the [goal of the product](docs/PRODUCT.md#goal).

## Specifications

We own the specifications and change them when we learn something. Change the owning document in the same change as the code. Keep each rule in one place, mark unproven assumptions as **Open**, and add a check with an ID for each new guarantee. Name the check ID in the test that covers it, and claim only checks that pass.

Every implementation design and every review, including delegated reviews, must apply the [agent cost checks](docs/specs/budgets.md#design-and-review). State the use case, before and after costs, verification and any tradeoff, or explain why there is no agent impact. Add or update an offline budget test for each changed agent path. Flag avoidable calls and token growth as regressions. Measure elapsed time separately and investigate Git-backed calls over 1 s.

For each feature, start from the need of the user: the complete action, its failure and its recovery. Then learn from public documentation how others solve it, decide for ourselves and credit an idea that came from there. Record findings, limits, our decisions and measurements in the owning docs. Update the research, [feedback log](docs/feedback.md) and [proposal](docs/proposals/README.md) where applicable. Check existing issue titles and criteria before creating work. Extend the owning issue for the same outcome. Treat token savings as open until [measured](docs/specs/budgets.md#proving-savings).

## Development and verification

The language is Rust.

- `scripts/check.sh commit [filter]...`: formatting, linter, manuals and about 100 tests that [fit the changes](scripts/affected.py): the changed ones, those of the checks whose line you have changed, all that read documents if one has changed, and then the modules that usually change together with your files. Run it before every commit that touches code or documents. Related tests that had no room wait on this computer, come first among the less certain ones in the next checks and are counted at its end. Name as a filter what matters at once, and the backend or recovery tests if storage or claims are involved.
- `scripts/check.sh waiting`: the tests that still wait. Run it once before a push, and do not push while it fails.
- `scripts/check.sh`: everything including the tour, on two cores, about 13 minutes and tens of thousands of processes on the owner's machine. It puts a high load on that machine, so targeted tests are the rule, also for several issues. For a release it runs [on GitHub](docs/packaging.md#making-a-release). Run it here only at a checkpoint that needs all of it, and once: after a failure repeat only the failed and affected tests, not the whole.
- Name single checks or a small module as a filter, never `cli::` or another wide one: that alone is almost 200 tests, many with Git processes. Build the release programs once, directly before a release.
- **One run at a time, with at most four test threads**, also when a request or a hook asks for speed: most of these tests start Git processes, and two parts side by side with eight threads brought the load of a Mac with 8 cores to 203 (2027-01-01). Check `uptime` first and wait while the load is above 20, because other projects run their checks on the same machine. This holds for subagents too: while one builds its copy, nobody else compiles.
- **Few builds.** Write the whole change with its tests, then compile once with `scripts/check.sh <filter>`, without a separate `cargo check`, `cargo build` or linter run before it: each of them compiles trk again in its own way. After a failure repeat only the failed tests. The commit check runs once for each set of related issues, and a filter names only what the check does not choose by itself.
- A file has at most 1,000 [lines of code](docs/architecture.md#decisions), a test file 2,000. When the check names one from 600 or 1,000 on, put the next topic into a file beside it, as `src/cli/issues/` and `tests/suite/screen/` do. It needs `brew install mbackschat/tap/locmetry`.
- Implement related issues together if they change the same code, and commit after each set of related issues.
- `scripts/walkthrough.sh record`: after an intended change of a reply, updates the [tour](docs/walkthrough.md) and the [script examples](docs/scripts.md), which `check.sh` compares with real replies using mdrun. Review its diff.
- `scripts/check.sh <filter>`: only matching tests, for example `scripts/check.sh contract::sqlite`. Use this while working.

**Name actions, not keys.** A key of the screen is written once, in the table `src/tui/keys.rs`. Code and messages take it from there with `sign(Act::Sort)`, tests press `keys![View(Work), Filter, "refund", Enter]` and expect `label(Act::Sort)` or `tab(View::Work)` from `tests/suite/screen/pressing.rs`. `literally(…)` is only for tests about the keys themselves. After a change of a key, UI-21 names the lines of the documents to correct.

Keep checks light: a test uses `sqlite`, or `server` if several people take part, and `git` only if it is about pushes, commits, the remote, waiting notes or recovery ([why](docs/architecture.md#decisions)). Two or three writers in a test, no performance or load tests and no runs that break the code on purpose unless the owner asks ([why](docs/architecture.md#decisions)).

Keep temporary data small. Throwaway builds go into `target/scratch`, which `scripts/check.sh` deletes, never into the session's scratchpad. Finish with the script after using Cargo directly, run Cargo commands one after another, and delete downloads and prototypes once their result is recorded. New integration tests are modules of `tests/suite`.

Before a change is done, go through the [questions for each change](docs/architecture.md#questions-for-each-change).

Use red/green TDD: define the observable invariant and its oracle, show the focused guard failing, then implement. Keep ordinary tests offline, with synthetic data, a controllable clock and a fake agent. Tests with real agents cost tokens: run them only on request, with MEDIUM agents, as described in [tests with real agents](docs/agent-tests.md). Git tests use throwaway local repositories, never a real remote. Never send local credentials or issue content to an external service.

Issue rules live only in the `rules` module; commands must not repeat them. Nothing outside the git backend may depend on how data is stored.

Add dependencies only for demonstrated needs, and use stable, non-yanked releases at least 14 days old. Adopt verified security fixes promptly with a recorded review. Check the complete lockfile before compiling new dependency code.

## Issues

All planned work is in `trk` under the key `TRK`. Use the installed `trk` for issue reads and writes. The generated Markdown view is for people. When a gap in `trk` makes an agent use extra calls or read unrelated issues, capture the case and fix it with a budget test. After the check for the commit passes, `cargo install --path . --locked` updates the installed CLI.

- Review specific issues in one call with `trk show 8 3 12 --json number,criteria`. To recover your current work, use `trk ls --state in-progress --assignee me --json number,title`.
- Start: `trk next` claims the next issue and shows it, `trk next ID` a certain one and `trk next 3 8 12` several related ones in one push. If your earlier session broke off: `trk next ID --take-over`.
- End: commit with the footer `Refs TRK-17`, so that `trk commits 17` finds it, then `trk finish ID "what changed and how you checked it" --met 1,2` hands it over for review. `--met` names the "done when" points you have checked, and `--next` claims the next issue in the same push.
- A decision or access is missing: `trk stuck ID "what is needed and what you advise"`. Then stop working on it.
- You have to stop midway: `trk note ID "what a successor must know" --next "next step"`.
- Search with `trk ls "text"`, and for the same in other words with `trk ls --like "title"`. Record one idea with `trk new "title" --description "why" --criterion "done when"`, several with [`trk create-many plan.json`](docs/specs/creation.md).

For this project also:

- `trk milestone` lists the milestones, `trk milestone 2` shows one with its proof. Create planned issues only for the current milestone.
- Turn each request of the owner into an issue, or a "done when" point of one, before you work on it, several in one call, and one that you begin at once with `trk new "title" --claim`. A session can end at any time, and the owner sees what became of it.
- Give every open check or known fault an issue or a "done when" point as soon as it is found. This needs no approval: `trk new "title" --state todo …`.
- Finished work waits in Review for the owner, who accepts it with `trk set ID --state done`. If the owner has asked for work without waiting, do that yourself once every point is met and checked, for several issues with their evidence in one [`trk set-many`](docs/specs/edits.md#different-edits-in-one-request).
- What the owner decides in the conversation about an issue: `trk ask ID "question" --told "answer"`, or `trk answer ID/Q1 "answer" --told` for a question that is stored. They confirm it in `trk tui`. It is never an acceptance.
- After `trk stuck`, continue with other work. `trk ls --state needs-attention` lists what waits for the owner.
- Postpone an idea: `trk new "title" --label postponed --description "Reopen when: …"`. All of them: `trk ls --state backlog --label postponed`.
- Decisions, specifications and guides belong in `docs/`, not into issues.
- **Tracker remote** — The issues are on the branch `trk` of the private remote `private` on GitHub, and confirmed changes are stored there. `origin` is public: never push that branch, `refs/trk-files` or the old history to it. [Progress notes](docs/specs/storage.md#confirmed-and-pending) can wait locally for delivery. Never delete, rebase or check out that branch. Code is pushed only when the owner asks. Every change of the tracker is a push to GitHub, so use as few as possible: one call for several issues (`trk set 8 3 …`, `trk set-many -`, `trk create-many -`), all changes of an issue in one `trk set`, never a loop. Never use GitHub for tests, measurements or trials. They use throwaway local repositories only.

## Documentation

Use one paragraph per physical line and regular Markdown links. Keep indexes as compact tables. Documents say what is true; what is left to do belongs in `trk`.

Use what we build. After the gate has passed, install the new `trk` and do the next issue with the new capability instead of the old way. Record what got in the way and what it cost in the [feedback log](docs/feedback.md), unless it is fixed or an issue at once, and empty the log at each milestone. Before version 1.0, maintain the [current format](docs/specs/format.md) and a direct migration from its immediate predecessor. Archive the superseded contract in [formats](docs/specs/formats/README.md) on a version change.

Follow the [proposal workflow](docs/proposals/README.md#from-discussion-to-retirement). On owner approval, link one ordinary delivery issue back to its decision and use independent sub-issues for the parts. Check both directions with `python3 -B scripts/check_proposals.py` after planning and before and after retirement. Preserve the revision, decision, delivery issue, checks and permanent documentation.

## Delegation

The owner authorizes HIGH and MEDIUM subagents, which are the strongest and the middle model of the client. Use the global tier mappings with fresh agents; do not duplicate the mappings here. Delegate when the work is independent and its result is much shorter than the work itself.

| Work | Who | Why | How |
| --- | --- | --- | --- |
| Decisions, specifications, the issue rules, integration, commits | Main agent | They depend on the whole context, and a handover loses part of it | – |
| Review of a finished step where a mistake loses data or starts work twice | HIGH | The author overlooks their own assumptions | Name the commits and the specification, not your own opinion. Read-only. Every finding needs a concrete sequence that goes wrong. |
| Research in long documents or other tools | MEDIUM | Keeps the reading out of the main context | Give the question, the decision that depends on it and the preferred sources. The report separates what was tried from what was read. |
| Implementation with a finished specification and check IDs, in files nobody else touches | MEDIUM | Saves time through parallel work | Name the files it may change and the checks that must pass. It does not commit. |
| Lookups with a few calls, running checks, small edits | Main agent | Explaining takes longer than doing | – |

- Only one agent at a time runs Cargo here. The others read, or build a copy in their own folder.
- Verify a finding or claim before acting on it. Reviewers can be wrong with confidence.
- Note in the issue what was delegated, to which tier, and what came of it. Change this table when the notes show that a route does not pay.

## Working agreements

Ask the owner for decisions with the question tool of the client (`AskUserQuestion` in Claude Code), not in a paragraph of a report. Give each question its context, so that it can be understood alone, and a recommendation whose facts you have checked just before.

Commit only after `scripts/check.sh commit` has passed. Chain the two, so that a failure stops the commit.

Before handback inspect `git status --short` and `git diff --check`, and distinguish configured checks from checks that ran. Do not push or create worktrees without explicit instructions.
