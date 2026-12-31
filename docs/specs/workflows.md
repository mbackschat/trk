# Workflows

How people and agents use the tracker together. Start at step 1 and add the next step only when its reason appears. Nothing here needs a setting that an earlier step did not have.

## Growing step by step

| Step | How you work | Move on when |
| --- | --- | --- |
| 1. By hand | You talk to one agent. It uses `trk next`, `note` and `finish`. You review and merge. | You trust the issues to be clear enough to run without you |
| 2. Batches | The same, with small related issues in batches | You start sessions only to say "next" |
| 3. Several sessions | Two or three agents at once, each with its own issue or batch. You only write issues and review. | Several developers want the same |
| 4. Team | Everybody on the shared tracker, each with their own agents | Reviews are the bottleneck and most need no change |
| 5. Merging without review | `finish_state` is Merging | Only with tests you would trust to stop a bad change |

## Use cases

**Keep notes for yourself.** Add a [personal SQLite tracker beside the shared queue](../multiple-trackers.md). A progress note on a team issue is intended for team delivery.

**Turn an idea into issues.** Discuss the idea with an agent. It creates issues in Backlog with `trk new`, each small enough for one session, with blockers where the order matters. You read them and move the good ones to Todo. This is the cheapest moment to correct a misunderstanding.

**Do one issue.** Claim, reproduce or understand, change, test, finish. A small issue needs no written plan. One that spans several steps gets a checklist, so that a later session can resume.

**Clear small fixes.** Collect them in Backlog. When several touch the same code, make a [batch](batches.md) and move it to Todo.

**Fix a bug.** The issue says what happens and what should happen. The agent first makes it fail in a test, then fixes it. If it cannot reproduce the bug, it reports stuck with what it tried instead of guessing.

**Find something out.** Some issues end with an answer and no code. The agent finishes with the answer as the summary.

**Notice something on the way.** The agent creates a Backlog issue and stays with its issue. It does not widen its own scope.

**Agree on the plan first.** For risky or unclear work, write "plan first" into the issue. The agent reads the code, records its plan and stops with `trk stuck` and its questions. You correct the plan while it is still a few lines, then `trk answer`. This costs a second session, so use it where a wrong direction would cost more.

**Get stuck.** The agent uses `trk stuck` and names the exact decision or access it needs. `trk answer` replies and returns the issue to Todo.

**Review.** `trk ls --waiting` lists what needs a person: Review and Needs Attention. Approve, or comment and move it back to Todo. If several points must each be settled, write each as [an open discussion](discussions.md). The next run gets your comment first and continues on the same branch. If the whole approach was wrong, cancel the issue and write a better one; that is cheaper than arguing with an old session.

## One issue from the idea to its acceptance

| Step | Who | What stays true |
| --- | --- | --- |
| `trk new "Receipt lost" --draft`, later `trk draft D1 --publish` | Whoever noticed it | Nobody else sees the [draft](drafts.md). Publishing makes one issue, also after a lost reply. |
| `trk set 17 --state todo --lead ivo --label Database` | A person who decides what comes in | Ivo stays responsible, whoever works on it. Naming them starts nothing. |
| `trk next --label Database --not label=Security` | An agent | One of several gets it. |
| `trk ask 17 "…"`, `trk answer 17 --question Q1 "…"`, `… --decision docs/decisions/x.md` | The agent, then a person | Each version of an answer can still be cited. The [proposal](decisions.md) is a document of the project and changes no state. |
| `trk set 17 --was priority=medium --priority low` | Two people at once | The later one is told what has changed, and nothing was changed. |
| `trk finish 17 "…" --met 1,2` | The agent | A requirement or an answer that has changed since is shown first. What was refused is not recorded as evidence. |
| `trk release 17`, then `trk next 17` by somebody else. In the same clone `trk next 17 --take-over` is enough. | A person, then another agent | It gets the note and the next step. The first one can no longer hand over. |
| `trk set 17 --state merging`, taken back or failed: `trk set 17 --state todo --comment "why"` | A person | An approval that was withdrawn and a merge that failed are not in the [release notes](commits.md#release-notes). Every stay in a state is kept. |

| Check | Observable result |
| --- | --- |
| LC-01 | After all these steps, in a new project and in an upgraded one, every member reads the same story, also one who joins only then: states with times, runs with their ends, all versions of an answer, points, comments, links and files. The issue is found by number and by link at each step. |
| LC-02 | A refused edit, a changed requirement, a lost reply, a change of worker, a withdrawn approval and a failed merge leave nothing half done, no second issue or handover, and no evidence for what was refused. |
| LC-03 | The agents of this story need at most 9 calls and 2,000 bytes of replies, including two refusals, a change of worker and a second round. |

## Where an issue belongs

| Question | Use | Not |
| --- | --- | --- |
| What does it change? | A [label group](labels.md) such as Component with several values. The issue is in both queues and counts once. | One issue per component |
| What has to ship together? | A [milestone](issues.md#milestones) with its proof | A parent that only collects |
| Is it a part of something? | A parent. What must come first is a blocker, and what only helps to understand is a relation. | A blocker for the order you like |
| Should one agent do it together? | A [batch](batches.md), or `trk next 3 8 12` | The same label or parent, which gives nobody a claim |
| Who answers for it? | `--lead`, which stays when a run ends | The assignee, who is the one working now |
| Who sees it, and whose history is it? | [One tracker](../multiple-trackers.md) as long as access and reviews are shared | A tracker per component |

An idea needs none of this. Only a [template](creation.md#templates) that a project defines can require a classification, because an idea that was not written down costs more than an incomplete board. `trk ls --waiting --not label=Component` lists what nobody has classified, also if it has other labels.

| Check | Observable result |
| --- | --- |
| OR-01 | An idea without any classification is accepted. Whoever uses a form with requirements learns everything that is missing in one refusal. A given value counts more than a default, and nothing else is assumed, such as an assignee or a date. |
| OR-02 | An issue without a value of a label group is found although it has other labels. One with two values is listed once. An unknown name is refused and is no empty queue. |
| OR-03 | A label that is excluded keeps an issue out of a claim, and only one of two specialists gets it. |
| OR-04 | After a label group is renamed, lists and claims select the same issues under both names. |

## A good issue

```markdown
Refund receipts omit the currency.

Done when
1. receipts for refunds show the currency like payment receipts
2. a test covers a EUR and a JPY refund

Hint: payment receipts are built in receipt.rs
```

"Done when" matters most: it tells the agent when to stop and you what to check. The points are stored as [criteria](issues.md#criteria), and the issue cannot be finished before each is met. Hints save searching. Leave out how to do it unless that matters to you.

## Learned from Backlog.md

[Backlog.md](https://github.com/MrLesk/Backlog.md) manages tasks as Markdown files in the code branch (compared at version 2.1.0, 2026-12-27). Trying it out confirmed some of our choices and gave us ideas, which are credited here. More on [readiness and claiming](../research/issue-relationships.md#backlogmd).

| In Backlog.md | In trk |
| --- | --- |
| Acceptance criteria that block closing an issue | [Criteria](issues.md#criteria) |
| Review three times: issues, plan, code. Mistakes are cheapest to correct early. | Backlog, "plan first" and Review |
| One place for everything that waits for a person | `trk ls --waiting`, `trk answer` |
| What can be started now | `trk ls --ready` |
| Project-wide checklist for every issue | [Points that hold for every issue](issues.md#common-points) |
| Documents and decisions in the tool | Left out. They belong to the code. |
| Issue files travel with the code branch and can be read without a tool | Left out on purpose: a claim must be visible to everybody at once, not after a merge. What we lose is reading issues in an editor or a pull request. |
