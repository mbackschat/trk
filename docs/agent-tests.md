# Tests with real agents

They answer what no other test can: does an agent find its way with `trk`, and what does that cost? They cost tokens themselves, about 50,000 of new context per run, so the order below keeps them few.

## When

| Occasion | Kind | Runs |
| --- | --- | --- |
| Instructions, help, replies or errors have changed noticeably | Fault search: does an agent get through without detours? | One per affected scenario, at most two |
| A change is to be called a saving, or two variants are both plausible | Comparison | Four pairs per scenario. Ask the owner first. |
| Everything else | None. An ordinary test or counting bytes is enough. | 0 |

## Procedure

[`scripts/agent-test.py`](../scripts/agent-test.py) does everything that needs no judgement.

1. Write down what you expect and what would change your mind, in the issue.
2. `scripts/check.sh` must have passed. Commit, so that the record names a version.
3. `scripts/agent-test.py new SCENARIO FOLDER` builds a throwaway project and prints the task. Use a fresh folder under the Claude scratchpad or under `target/scratch` for Codex. Finish and record the run before the next `scripts/check.sh` removes `target/scratch`. The client defaults to Codex when `CODEX_THREAD_ID` is set and Claude otherwise. Override with `--agent codex` or `--agent claude`. For a variant add `--trk` or `--instructions`.
4. Give exactly this text to a fresh MEDIUM agent. Two may run at once. Add no hints, and do not look into the folder's project while it works.
5. `scripts/agent-test.py report FOLDER --session FILE --save NAME` checks the result, counts and keeps the record. Supply the fresh agent's own JSONL file. Use the Claude Code transcript, the Codex session rollout or the [Codex exec JSON stream](https://developers.openai.com/codex/noninteractive/#make-output-machine-readable). Omit `--session` for a correctness check without token figures.
6. Inspect the authorized recording locally. The wrapper counts `trk` invocations, bytes, refusals and help without retaining arguments. Avoid invoking the wrapper yourself during the measurement.
7. Check each complaint of the agent against the calls and the program before acting on it.
8. Note the result in the task, delete the folder, and change [agent orientation](research/agent-orientation.md) if a conclusion has changed.

| Scenario | Covers |
| --- | --- |
| `start` | Claim, finish, a batch, a part that lacks information |
| `resume` | Taking over from a broken-off session, using an answer, turning a wish into issues |
| `rework` | Resuming a batch, an issue that came back from review |

Add a scenario only for a use case that none of them covers. Changing one makes older records of it incomparable, so give it a new name.

## Somebody who does not know the screen

Our tests prove that each key of `trk tui` does what it promises. They cannot say whether somebody finds it. So before a release that changes the screen noticeably, two fresh MEDIUM agents use it, one in a large and one in a small window. Two cost about 185,000 tokens and six minutes on 2027-01-01.

1. `scripts/screen_lab.sh one 110 32` and `scripts/screen_lab.sh two 80 24` open the screen in tmux, each with a small team's throwaway tracker, and print two commands: one shows the screen, one presses keys.
2. Each agent gets a role, these two commands and about twelve wishes in the words of a person ("a customer complained about umlauts, is there already something?"), never the name of a key or a view. It may run nothing else and read no file. Some wishes are the same for both, so that a stumble of one can be told from a fault.
3. Ask for what happened at each hesitation: the exact text on the screen, what was expected, and what was clear at once.
4. Walk through every view and dialog yourself as well: empty, in both sizes and with hundreds of issues. At each stop ask whether one sees what this is, what one can do and what has just happened.
5. Replay each serious complaint before you believe it, and end with `scripts/screen_lab.sh one end`.

The agents see text only, so colors and the real terminal stay with a person. So does the key that opens an editor.

## Comparison with Backlog.md

[`scripts/agent-compare.py`](../scripts/agent-compare.py) gives the same code, seven tasks and prompt to an agent with `trk` or with Backlog.md, each as its own `init` sets it up, and one check judges both. Four tasks can be done, one lacks a fact, one waits for that one, and one belongs to somebody else. `new trk FOLDER --program FILE` prints the prompt, and `report FOLDER --session FILE` checks and counts. `--program` for Backlog.md is the binary of its package, installed in a throwaway folder with `npm install --ignore-scripts`.

Expected before the first run on 2026-12-30: with `trk` fewer tool calls and fewer new tokens, because one call claims and shows an issue and no guide has to be read. Expected risk: Backlog.md words better how to work, so its agent may record more useful results. It would change our mind if both runs with Backlog.md are correct and need no more calls or tokens than those with `trk`. [What came of it](research/field-notes.md#seven-tasks-with-real-agents).

## Rules for conclusions

1. Correctness comes first. `report` checks the code and the issues itself, because agents report success too readily. A wrong run counts as a failure, however cheap.
2. Compare total tokens and agent tool calls together under the [design and review rules](specs/budgets.md#design-and-review). One tool call can launch several `trk` invocations. Internal Git processes add no tool calls. The wrapper's `read` estimates instruction and reply bytes. It omits command arguments, trailing newlines removed by the shell and separate stderr.
3. One run finds faults but proves no saving. For a saving, fix tasks, versions, model and measure beforehand, alternate the variants and compare pairs. Even with four pairs, a single miss of the provider's cache can decide the result.
4. Never drop a run because its result does not fit. Repeat it only if the test itself was broken. Record why in the issue. The optional `--note` appears only in the terminal.
5. Results hold for one model. Report Codex and Claude Code separately.
6. Subagents of Claude Code inherit the instructions of this repository and of the user. Variants can still be compared with each other, but the totals are too high.

## What is kept

| What | Where | Why |
| --- | --- | --- |
| Aggregate JSON per report, including opaque fixture and attempt IDs | `docs/research/agent-runs`, kept on the computer that ran them | Support offline comparisons without storing arguments, prompts or replies. Older records also contain synthetic `trk` commands. |
| Conclusions | [Agent orientation](research/agent-orientation.md) | |
| Recorded sessions | Nowhere. Claude Code deletes its own after 30 days by default. | Almost 0.5 MB each. They contain the user's private instructions and must never be committed. What we evaluated is in the record. |
| Test projects | Nowhere | The script builds them again |

Review anything to be shared for private information.

`new` counts uncached input including cache writes, `cached` counts cache reads and `output` counts output. Older Claude records without `agent` counted only cache writes as new input. Keep those comparisons separate. Only Claude reports include `requests` because a Codex turn can span several requests.

## Session budgets

For an authorized recorded comparison, establish limits for the same client, model, fixture and endpoint before looking at results. Pass `--max-tokens N` and `--max-tool-calls M` to `report` with `--session FILE`. Either limit can be used alone. Equality passes. With a limit, incorrect work, missing required evidence or excess cost gives a nonzero exit after reporting the result. The report keeps correctness separate from cost. A ceiling checks a session, while a comparative claim still needs paired trials.

`tool_calls` counts distinct observed tool IDs, including failed attempts. It covers Claude assistant tool-use blocks, Codex rollout function, custom tool, shell and web calls, and Codex exec command, MCP, web, file-change, collaboration and dynamic tool items. Repeated lifecycle events count once. No recognized attempts or missing IDs leave the count unknown. A filtered transcript or an unsupported event kind can hide calls. Check the recording's coverage before relying on a number. The harness does not infer a process count from shell text. For example, one tool can invoke several commands. The [Git guard](specs/budgets.md#checks) measures a separate local fixture.

## From first attempt through acceptance

`report` checks handover by default. After real acceptance, `report FOLDER --endpoint accepted --save NAME` requires Done for all expected Review issues and checks the other expected states, tests, behavior and clean checkout. It never accepts an issue for the reviewer. Use `--session FILE` if this check also records the last attempt.

`journey FIRST.log RESTART.log REVIEW.log --accepted ACCEPTED.log --max-tokens N --max-tool-calls M` combines all distinct attempts from one fixture, client and scenario. Include failed work and rework. Include the accepted report among the positional arguments too if it records a session. Only use one cumulative recording per resumed session. A Claude subagent has its own identity within its parent session. When no client ID is available the harness can only identify exact copies by file digest. Reports without a fixture ID cannot establish an accepted journey.

A journey reports the sum of each available usage metric only when every attempt has evidence. The wrapper's counts are cumulative across a fixture and must not be summed. Supply independently measured wall time with `--elapsed-seconds`. On a journey this measures the full interval through acceptance. The separate `attempt_elapsed_seconds` adds recorded attempt durations when complete. The harness cannot detect omitted sessions. Check the inventory before drawing conclusions.

For a recorded provider tool event, argument and result bytes use UTF-8 strings or compact JSON for structured bodies. Envelope bytes measure the remaining bytes of the selected call and response fields in compact JSON, including string quoting and escapes. They approximate visible framing, not exact transport or token costs. Missing bodies leave affected metrics unknown. A Codex exec display event can establish a call but cannot establish its exact body sizes. Offline analysis adds no model calls or prompts.

## Repository checks

[The offline checks](../scripts/test_agent_tools.py) run under [scripts/check.sh](../scripts/check.sh) with Python 3 and synthetic data. In Codex CLI, review and trust both [project hooks](../.codex/hooks.json) through [`/hooks`](https://learn.chatgpt.com/docs/hooks#review-and-trust-hooks) before relying on them.

| ID | Check |
| --- | --- |
| AT-01 | The root `AGENTS.md` links to [CLAUDE.md](../CLAUDE.md). The CLI template cannot shadow it on case-insensitive filesystems. |
| AT-02 | Resuming, compacting or forking a Codex session refreshes the tracker remote rule from the checkout, including when started in a subdirectory. |
| AT-03 | The [shared hook](../scripts/scratchpad-size.py) warns above 500 MB at most once a minute per session. Claude supplies its scratchpad. Codex checks only the checkout's `target/scratch`. |
| AT-04 | Count each Claude reply once, the last cumulative Codex rollout total or the sum of completed exec turns. Reject a recording without usable evidence for the selected client. |
| AT-05 | The setup and test agent use the same client identity. Codex test projects link `AGENTS.md` to `CLAUDE.md`. |
| AT-06 | Count tool attempts independently of requests, duplicate events, results and `trk` commands. An unidentifiable attempt makes the count unknown. |
| AT-07 | Enforce inclusive token and tool-call limits independently. Missing evidence cannot satisfy a requested limit. A cheap incorrect run cannot pass. |
| AT-08 | Count shell loops, handbacks, retries and mixed commands by provider ID. Separate body and envelope bytes, retain no private content and exclude internal Git work. |
| AT-09 | Verify acceptance independently. Combine failed, restarted and reviewed attempts once each. Refuse mixed fixtures, duplicate attempts and incomplete evidence for required budgets. |
