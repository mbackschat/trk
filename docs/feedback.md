# Feedback from using trk

What using our own tools has shown and nobody has decided yet. An entry has a situation that can be repeated or a number, and it leaves this page as soon as it is decided: what is worth doing becomes an issue, what holds from now on goes into the [questions for each change](architecture.md#questions-for-each-change), a specification or `CLAUDE.md`, and the rest is dropped. Earlier entries are in the history of this file. Do not copy private issue content, worker logs or credentials here.

## Deferred

Each waits for what would make it worth a change. Whoever meets one again adds the date, and does what is said there.

| Since | What happened | Reopen when |
| --- | --- | --- |
| 2026-12-29 | Work that was done along with another issue needs a claim before it can be handed over: one refused call and one more push. | It happens twice in a week. Then `trk finish` could claim what nobody holds. |
| 2027-01-01 | The tokens of a session count for the issue that it holds, also for other work meanwhile. [Said in the guide](../integrations/claude-code/README.md#what-an-issue-has-cost). | Somebody decides something by these figures. |
| 2027-01-01 | The tokens of sessions in Codex are unknown. | Codex gives a program its counts. |
| 2026-12-31 | Late in a session of many hours six requests were not recorded. Whether the [line beside each request](../integrations/claude-code/README.md#what-you-ask-for-is-recorded) helps there is not proven. | A long session has had it switched on. |
| 2027-01-01 | `trk next` with several IDs has no `--json`, so a program needs a second call to read them. | A program does that in practice. |
| 2027-01-02 | 56 issues waited for the owner, and the list of their numbers took three calls, because `--json` refuses more than 50 rows without `--limit`. The guard keeps a long list out of the context of an agent. | It happens on another day too. Then the refusal could say how many bytes the whole list has. |
| 2027-01-02 | The owner accepted 56 issues at once. One had an open part, so all were refused, and the call had to be repeated without it. To store a part of a request silently would be worse. | It happens again. Then the refusal could give the command without that issue. |

## Measured on ourselves

On 2027-01-02 we counted the calls and refusals in the transcripts of our own sessions since 2026-12-27, without trials in other folders.

| What | Figure | What follows |
| --- | --- | --- |
| Shell calls with `trk` in our project | 544 for about 300 finished or canceled issues | Fewer than two per issue. Requests for several issues do that: without them each issue needs at least a claim and a handover of its own. |
| Refused commands, all versions | about 90 | About 40 came from options, states and a local database that another version had, while we changed trk under our own feet. A released version does not do that. |
| The same wrong guess | the name of the list in `set-many` and `finish-many`, four times | TRK-281: the guess is understood. |
| A natural word refused | `trk ls --state all` | TRK-281: it means `--all`. |
| Runs without known tokens | 256 of 266 | Our own [counter](../integrations/claude-code/README.md) is not installed where we work, so we cannot say what an issue costs us. The owner decides. |

The workflow runner has given no feedback since it was set aside on 2026-12-30 and lives in a repository of its own. What its first version has taught is recorded there.
