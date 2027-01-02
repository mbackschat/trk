# Field notes from using trk

2026-12-29. I used the installed Tracker for this project's planning and handovers. No extra paid session was required. The owner approved [four proposals](../proposals/README.md#decisions) after this comparison.

## What the tracker could tell me

At 13:52 UTC one installed `trk ls --all --limit 250 --json number,name,state,labels,priority,milestone,parent` returned all 122 records in 810 ms including a 746 ms fetch. Sixty were Done and one Canceled. Among 61 open issues, 52 were in Backlog, two Todo, five In Progress and two in Review. All 14 open High items were in M5, including seven still in Backlog. High priority and immediate eligibility answer different questions.

| Question | Observation | Implication |
| --- | --- | --- |
| Which components are affected? | 34 open issues had no labels. The other 27 had only `postponed`. None had a Component. | The missing classification is partly my own planning practice. The current [group model](../specs/labels.md) already supports multiple components. A test for missing Component must also find labeled but unclassified work. |
| Which issues form one deliverable? | No open issue had a parent. Fifteen had M5, one M3 and 45 no milestone. | Link work when a shared outcome needs decomposition. Splitting a project into a batch merely to group it changes execution rights. |
| Where should I resume? | Five claims assigned to me had 21 criteria, zero recorded marks, no progress plans, notes or next steps in the shared list and no questions. | I claimed work ahead of execution. A status summary cannot invent a checkpoint. Start a claim when work starts and leave a next step when switching. A list reads shared records. [Showing a held issue](../../src/cli/issues.rs) can also include local notes. |
| Who remains responsible? | The [release rule](../../src/rules/people.rs) clears the assignee. | A lasting owner cannot be reconstructed from current execution. Keep the delegate and current claim independent. |

[Linear label groups](https://linear.app/changelog/2022-11-10-label-groups) give a component example. trk supports multiple affected areas. [Assignment and delegation](https://linear.app/docs/assigning-issues), [sub-issues](https://linear.app/docs/parent-and-sub-issues), [nested filters](https://linear.app/docs/filters) and [shared views](https://linear.app/docs/custom-views) motivate the [organization proposal](../proposals/README.md#issue-organization). No issue was classified, moved or assigned as part of this comparison.

## What a short read cost

The question was which of my active issues to reopen, using number, title, update time, met and total counts, unanswered count and next step. The installed read at `3f355a6` took 803 ms including 690 ms fetching. All five next steps were empty. I retained the same selected rows and evaluated a local `jq` projection and a proposed rendering against them. They produced byte-identical summary lines. Each can fit one shell call. Only the original Tracker request ran against the project.

| Command shape | Argument bytes | Reply bytes | Estimated argument and reply tokens |
| --- | ---: | ---: | ---: |
| `trk ls --state in-progress --assignee me --json number,title,criteria,progress,questions,updated` | 96 | 6,127 | 22 + 1,255 |
| Same selection piped to a `jq` summary | 318 | 520 | 95 + 170 |
| [`--brief` design](../specs/cli.md#choosing-an-issue-to-reopen) | 48 | 520 | 12 + 170 |

The first sample used `Q0` and took 260 and 177 tokens respectively for the two summaries. Spelling the count as `0 open` avoids a collision with question IDs and costs one additional estimated token per row. The [offline encoding method](bulk-creation.md#installed-client-and-token-estimates) omits provider framing, repeated context and cache effects. This comparison values a short decision. It does not show a saving when the caller must read every criterion. A shell filter also receives the full input. [Reading a projection](../../src/cli/issues.rs) can acknowledge delivered criteria and answers that a downstream formatter drops. A native summary can avoid acknowledgement altogether.

### Measured brief read

The [five-task fixture](../../tests/suite/brief.rs) has one pending question and a confirmed next step. On 2026-12-29 a development build ran both choices on the same local SQLite tracker, then opened the selected task. Each row below is one command. No Git operations occurred.

| Read | Argument / reply bytes | Estimated argument + reply tokens | Elapsed |
| --- | ---: | ---: | ---: |
| Shared collections for five tasks | 96 / 1,120 | 22 + 328 | 41 ms |
| [Brief rows](../specs/cli.md#choosing-an-issue-to-reopen) | 48 / 314 | 12 + 137 | 11 ms |
| Chosen issue with `trk show 1` | 10 / 213 | 4 + 64 | 43 ms |

The complete two-call choice and read took 217 estimated tokens with the summary or 418 with the collections. This comparison uses the same follow-up for both to recover the full description. Opening an already known issue directly cost 68. The sample is synthetic and shorter than the five project rows above. Timings are individual observations.

### Adoption on the project

On 2026-12-29 I replayed the five original titles and criterion counts in a disposable SQLite tracker, with synthetic criteria. I restored the original numbers and timestamps in the rendered rows. The [native renderer](../../src/cli/issues/brief.rs) reproduced 520 reply bytes. With arguments it took 182 estimated tokens, 83 fewer than the local filter in the same one tool call. Neither count includes opening a task.

I then used the installed command against the project after the format upgrade. The live selection now had six issues, two with a next step. Each row below is one invocation. The durations include Git.

| Read | Argument / reply bytes | Estimated argument + reply tokens | Elapsed / Git |
| --- | ---: | ---: | ---: |
| `trk ls --state in-progress --assignee me --brief` | 48 / 818 | 12 + 237 | 1,223 / 812 ms |
| Open TRK-119 to check its requirements | 12 / 1,375 | 4 + 262 | 48 / 6 ms |
| Same selection with the six JSON fields above | 96 / 7,991 | 22 + 1,608 | 37 / 7 ms |

The complete two-call choice and read cost 515 estimated tokens with the summary or 1,896 with the collections. The first call fetched for 801 ms. The two warm reads reused the copy, so these timings cannot establish a speed advantage. A later selection by 14 IDs took 1,167 ms including an 895 ms fetch. Check freshness once per selection. Avoid a fetch per row.

The review also found two ways a summary could mislead. A title containing `→ check EUR (1 pending)` could look exactly like a real checkpoint. The renderer now quotes ambiguous values within the same byte limit. A full projected read whose final receipt fails must leave the decision unread. The [tests](../../tests/suite/brief.rs) exercise both.

## Where a single call still does too much work

A sample of 166 timed project Tracker invocations through 13:47 UTC spanned several development builds. It included 58 successful `set` operations and 26 successful handovers. Four invocations exited nonzero. The count excludes untraced work. The invocation record cannot recover distinct provider tool attempts. One outer call sometimes contained several commands. The [earlier complete traces](tracker-review.md#agent-tool-calls) counted 16 and 17 actual tool calls, of which seven and ten contained Tracker.

| Real usage | Agent and system cost |
| --- | --- |
| Create the six tasks for the two approved proposals and their guides | One `create-many` invocation, two prerequisite links and one publication in 2,032 ms. The full [four-row comparison](bulk-creation.md#installed-client-and-token-estimates) shows why three fewer calls need not mean fewer text tokens. |
| Hand over three independent issues and accept them together | One outer tool call included three `finish` invocations and one shared `set`. Their durations summed to 7,893 ms including 6,496 ms pushing. TRK-113 can cut handover publications from three to one here. An agent already bundling its calls would save no outer call. |
| Update several different issues after review | `trk set` shares one amendment across issues, and [`trk set-many`](../specs/edits.md) stores different ones together. The 58 commands include later decisions and shared updates and cannot all be combined. |

The 118 successful invocations with a traced slow push took 1,484–2,489 ms, median 1,762 ms. The push alone took 1,337–2,306 ms, median 1,511.5 ms. All exceeded the [one-second investigation threshold](../specs/budgets.md#design-and-review). Reducing redundant local Git work is worthwhile (TRK-91). Avoiding a whole publication matters more in this sample. An internal Git process is never an extra model call.

### Closing ten finished issues

On 30 December 2026 three parents and their seven claimed parts were closed in a throwaway local repository, each with its points and one sentence of evidence. Bytes are those of commands, requests and replies.

| Way | Calls | Pushes | Bytes |
| --- | ---: | ---: | ---: |
| `finish-many` for the parts, `set --state done` for them, `set --met` for each parent | 5 | 5 | 1,391 |
| One `set-many` with `met`, `state` and `comment` | 1 | 1 | 1,031 |

The same work on this project's tracker had taken seven pushes for 25 issues that day. Planning took one `create-many` before and after. What is new is that its reply names the parts that an order between parents does not hold up. Before, one more call of `ls --steps` gave no hint either.

### Twenty-eight different corrections

On 29 December 2026 the issue audit added one different criterion to each of 28 existing tasks. One outer tool request dispatched 28 command-tool requests and 28 installed `trk set` invocations in sequence. All succeeded. A fresh projection found the intended text exactly once on each task. The first publication could have survived an interruption before the last. A shell loop can also package the calls without making the changes atomic.

| Quantity | Observed |
| --- | ---: |
| Sum of CLI elapsed times, including startup | 49,178 ms |
| CLI range, all over the 1 s investigation point | 1,531–2,316 ms |
| Root Git processes and summed time | 280 in 45,887 ms |
| Pushes and summed time | 28 in 44,680 ms |

The private remote push dominates. This is one real work sequence, without controlled network conditions. Times exclude agent deliberation and the later read. The 280 Git processes add no agent calls. The outer request and nested command requests are separate observations. Provider billing and any token savings from a future command remain unknown.

[Different edits](../specs/edits.md) now go together (TRK-125), [measured below](#one-request-instead-of-a-loop). The comparison was planned as follows. Replay the shape with synthetic records offline. Compare separately issued calls, a bundled shell and the proposed command, including input preparation, a rejected final row and a lost reply. Check all records afterward. One submission should require one uncontested publication. The benefit in the bundled case is primarily atomicity, recovery and fewer publications. Measure the actual context before claiming savings.

### One request instead of a loop

On 29 December 2026 the installed `trk` ran the same work on synthetic records with a local remote, once as single commands and once as one request. Publications are commits on the shared branch, and each is a push. Bytes include the arguments and the JSON. Times cover the processes only. On the private remote each saved push also saves about 1.6 s, as measured above.

| Work | Way | Calls | Publications | Bytes sent | Reply bytes | Time |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 3 different edits | `set` each | 3 | 3 | 138 | 204 | 0.32 s |
| | `set-many` | 1 | 1 | 221 | 28 | 0.11 s |
| 28 different edits | `set` each | 28 | 28 | 1,325 | 741 | 3.11 s |
| | `set-many` | 1 | 1 | 1,758 | 222 | 0.25 s |
| 3 handovers | `finish` each | 3 | 3 | 129 | 146 | 0.39 s |
| | `finish-many` | 1 | 1 | 223 | 39 | 0.18 s |
| 10 handovers | `finish` each | 10 | 10 | 431 | 238 | 1.39 s |
| | `finish-many` | 1 | 1 | 679 | 131 | 0.23 s |

An identical repetition publishes nothing and takes 0.05 s. A wrong last row of 28 publishes nothing and answers in 98 bytes. A flush of notes from two runs takes 0.14 s and one publication, and one without waiting notes 0.01 s and none. For three short edits the request is longer than the commands, so the bytes are about even. The gain is in calls, publications and that nothing is left half done. A shell loop also takes one agent call, but keeps the 28 publications. Provider tokens were not measured.

## Feedback on detached parts

On 29 December 2026 the full check caught a part handover repeating its own summary after losing a reply. Two people can send the same text in the same second. The [regression](../../tests/suite/comment_delivery.rs) places identical reviewer comments on both sides of the handover and requires both on retry. Only the exact stored summary from that run can be omitted. Review decisions on checked points survive the retry.

Independent review also reproduced a part losing one of three unread comments after a worker claimed a related task. A lost `stuck` reply omitted a dependent altogether. A second probe combined both conditions and the reply directed the worker to the unrelated claim. One active batch holds the parts. The confirmed departure records their ordered identities while the dependencies can still change. A retry resolves that receipt, checks the identities and suppresses only its own outgoing comment.

The original 204-byte batch instructions pushed the two corrected journeys beyond [BU-23](../specs/budgets.md#checks). Retain both commands, the instruction to do each part and the batch last, and the effect of detaching a part. The [tour](../walkthrough.md) demonstrates the shorter reply. A one-part SQLite claim with `trk next 3` took 265 → 175 reply bytes and 77 → 52 [estimated reply tokens](bulk-creation.md#installed-client-and-token-estimates) on identical inputs. The command took four estimated tokens in both runs. The installed and development builds took 72 and 79 ms respectively in one observation each. The two corrected journeys each take four worker invocations, including a lost reply when applicable. Provider totals are unknown.

[Progress delivery](../../tests/suite/pending.rs) also exposed a customer comment that disappeared behind two local previews. A claimed issue now shows unread comments even beyond the ordinary summary limit. This spends the bytes needed for actual messages and avoids a second read. The [rules checks](../../tests/suite/rules.rs) reject a substituted fallback author or text even with an intact delivery ID. Confirming the exact original wording adds a cause to the stored receipt with no new fields in the regular reply.

## Correcting an answer

On 29 December 2026 a single SQLite fixture asked `Currency?` on a Backlog issue, recorded EUR, then tried `--question 1`, `--question Q1 ... --revise`, stale version 2 and finally `--revise 1`. The [guard](../../tests/suite/questions.rs) checks that the issue stays in Backlog with both answers attributed. Each attempt uses one Tracker invocation and one shell call if sent separately. The correct path still needs only the last invocation when the version is known.

| Attempt | Reply bytes, installed → candidate | Estimated reply tokens | Milliseconds |
| --- | ---: | ---: | ---: |
| Missing Q | 77 → 66 | 24 → 21 | 4.9 → 8.2 |
| Missing version | 74 → 64 | 18 → 19 | 4.4 → 6.7 |
| Stale version | 82 → 82 | 30 → 30 | 40.6 → 45.7 |
| Valid correction | 30 → 30 | 12 → 12 | 34.1 → 46.8 |

Commands cost 49 [estimated tokens](bulk-creation.md#installed-client-and-token-estimates) across the four attempts. Count one output stream because the same error reaches both streams. One extra estimated token on the missing version buys the exact projected read for an unknown revision. A stale answer already supplies the current revision. Never guess one to avoid a call. These are single elapsed observations on different build profiles, with no Git or live worker. Provider totals and the rate of retries avoided are unknown.

## A whole journey

The [journey test](../../tests/suite/journey.rs) takes one issue from a private draft to its acceptance, with two people, two agents, two refusals, a change of worker, a withdrawn approval, a failed landing and a reopening. On 30 December 2026 it counted the commands of the two agents. A reviewer replayed the same steps by hand with a debug build and a bare Git repository on the same disk.

| | Agent calls | Bytes of replies | Estimated tokens of replies | Elapsed |
| --- | ---: | ---: | ---: | ---: |
| Test, with the texts of the refusals | 9 | 1,758 | 440 | – |
| Replay by hand, with shorter texts | 9 | 1,131 | 280 | 1.7 s together, 0.3 s at most for one |

Tokens are estimated as a quarter of the bytes. The limit in the test is 9 calls and 2,000 bytes ([LC-03](../specs/workflows.md#one-issue-from-the-idea-to-its-acceptance)). None of these figures contains the way to a real server or a model. How many tokens an agent uses for the whole task stays open until [a comparison with real agents](../agent-tests.md).

The proposal also had wishes that trk leaves out. Files and issues have no access rights of their own, because whoever has a copy of the tracker has read everything in it ([why](../specs/drafts.md)). Suggestions, connections to other services and automatic rules stay out until somebody needs them, and each would need a permission of its own.

## Seven tasks with real agents

On 2026-12-30 two agents (Sonnet, effort `xhigh`) worked with `trk` at `81e0804`, each in a fresh local project with the same code, seven tasks and prompt ([procedure](../agent-tests.md#comparison-with-backlogmd)). Four tasks could be done, one lacked a fact, one waited for it and one belonged to somebody else.

| For each run | First | Second |
| --- | --- | --- |
| Correct | yes | yes |
| Tool calls of the agent | 14 | 15 |
| Calls of `trk` | 13 | 14 |
| New input tokens | 46,592 | 34,738 |
| Cached input tokens | 541,989 | 597,736 |
| Output tokens | 10,434 | 9,348 |
| Replies of all tools, bytes | 6,722 | 8,660 |

**What changed.** Both agents lost calls at the same places. A claim now says what waits for the issue, a list what an issue waits for, and a claim that finds nothing names the issues and the reason ([CL-60](../specs/finding.md#checks)). The hint after the third handover names a way that fits work on one issue after the other. Both agents named only what was missing, without advice, so the instructions now ask for a recommendation with `trk stuck`. These changes are not measured again.

**Limits.** Two runs on one model with small tasks prove no saving in general, by our [own rules](../agent-tests.md#rules-for-conclusions). Work of several people, a restart and larger tasks were not tried.

## A line beside each request

On 2026-12-31 six sessions (Sonnet, effort `xhigh`, Claude Code 2.1.358) worked in fresh local projects with the lines of `trk guide agents`, three with the [line beside each request](../../integrations/claude-code/README.md#what-you-ask-for-is-recorded) and three without. Each had three messages: do an issue, do the next one with two more wishes in the same sentence, and a question about the code.

| | With the line | Without |
| --- | ---: | ---: |
| Wishes recorded, as a point or an issue | 6 of 6 | 6 of 6 |
| Questions that became issues by mistake | 0 of 3 | 0 of 3 |
| New input, tokens | 115,204 | 114,703 |
| Output, tokens | 45,507 | 47,998 |
| Cost | 2.49 USD | 2.53 USD |

In sessions this short the instructions alone are enough, and the line costs nothing that can be measured. The case it was made for is another one: in a session of many hours six requests went unrecorded although the same rules were there. A trial of that length was not made, so its benefit is **Open**. Since 2027-01-01 it is off unless a person switches it on: nobody sees it, and a benefit that is not proven is no reason to change how somebody's agent works. The line was given by a hook with the same words, not by the mod itself, which [CT-08](../../integrations/claude-code/README.md#checks) covers.

## One issue with a subagent and one without

On 2027-01-01 a session of Claude Code did two small issues in the same checkout (TRK-268): local time for people (TRK-262) with one MEDIUM subagent, and the practice tracker (TRK-266) alone. They are two issues of different kinds and no proof, only our first figures from real work.

| | TRK-262, subagent | TRK-262, session | TRK-266, session alone |
| --- | --- | --- | --- |
| New input | 268k | 76k | 40k |
| Cached input | 9.1M | 3.0M | 1.6M |
| Output | 87k | 26k | 18k |
| Requests to the model | 49 | 18 | 7 |
| Tool calls | 65 | 19 | 7 |
| Changed lines | 254 added, 44 removed | none | 131 added, 23 removed |
| Time | 21 minutes | 9 more, 30 in all | 11 minutes |
| Pushes of the tracker | none | 2: claim, handover | 3: to Todo, claim, handover |
| Corrections | none after the handback | | one, after the check for the [architecture](../architecture.md) |

The session did not only work on TRK-262 in its half hour. It also prepared corrections for other issues and answered the owner, so its share is too high.

What we learned:

- **The subagent was careful and not cheap.** Compared with TRK-266 it used five to seven times the tokens for twice the lines. In return it found two places with times that the brief had missed, and its work needed no correction. For a small issue whose files the session knows already, doing it directly is shorter.
- **The brief is the work.** It named the decisions, the callers and the traps. The session had to read the code for that, which is most of what it would have read to make the change.
- **The review paid off most.** A HIGH agent that got the commits and no opinion found two of four issues incomplete, and after the first correction again. Its cases became [one test over all options of all commands](../specs/cli.md#checks).
- **Nobody else can use the checkout meanwhile.** The session wrote its other changes as scripts outside of it and applied them afterwards, because a build or a check would have mixed both. Nothing enforces that, only the instructions do.
