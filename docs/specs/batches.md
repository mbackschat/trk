# Batches

A batch is a parent issue marked `batch`. One agent works through its sub-issues in one session, on one branch, with one review. Starting a session costs tokens for the prompt and for understanding the code; a batch pays that once for several small issues.

```text
PAY-40  Clean up payment error messages     ← claimed as one
  PAY-41  Refund errors
  PAY-42  Timeout errors
  PAY-43  Currency errors
```

## When to use one

Put together about 3 to 8 small issues that touch the same code. Keep anything over an hour, risky or unrelated as its own issue. `trk` warns above 8 open sub-issues and does not refuse. These numbers are *initial*.

## Rules

- Sub-issues of a batch are never claimed on their own. The batch is eligible only when none of its open sub-issues is blocked by an open issue outside the batch.
- Claiming the batch covers all its planned sub-issues. A [specialist](selection.md) must match both the batch and each planned part. The run is recorded on the batch only. Sub-issues keep their own state, so progress stays visible.
- Moving a batch from Backlog or from a closed state to Todo also plans the sub-issues in it. Sub-issues still in Backlog are ideas: the agent does not get them, and they hold nothing up.
- The agent works in sub-issue order, unless one is blocked by another, which its entry says, and reports each one with `trk finish PAY-41`, which moves it to Review. It takes several numbers at once, and [`trk finish-many`](edits.md#several-handovers) hands over all parts and the batch in one request, each with its own evidence. The claim names that way from three parts on. If a reviewer sends one of those parts back after the batch run ended, repeating the combined handover must name the returned part and explain who can return the batch.
- `trk finish PAY-40` finishes the batch. It lists unfinished parts and refuses to finish while any remain. A reopened criterion on a part in Review also blocks handover. Verify the work and record proof on that part with `trk note PAY-41 --met 2` before retrying. Repeating an earlier part summary leaves the reviewer's choice intact. A part handover belongs to the batch run, even across a change of agent name. Current clients distinguish ordinary comments from handovers, even when the issue was still standalone at the time. An older client can enter Review without adding a summary if it would repeat its last comment. Where a matching Review transition lacks a handover record, preserve the marks and request a different summary. Earlier clients left only comments and state history. Before the first marked handover, a matching summary by the same author since the run began can still indicate a replay if the part entered Review. A different author or an unmarked match after a marked handover leaves the outcome uncertain. Tracker preserves the marks and asks for a new summary after checking the work.
- A stuck sub-issue must not hold up the others. `trk stuck PAY-43 "reason"` takes it out of the batch: it becomes an issue of its own in Needs Attention, related to the batch. Sub-issues that wait for it leave with it, ideas in Backlog included, because this run cannot do them either. One that is finished already stays and no longer counts as blocked by it. The agent first undoes its unfinished changes for that sub-issue, then continues with the rest.
- When the batch reaches Done, its sub-issues in Review become Done with it. Canceled ones stay canceled. When the batch is sent back to Todo, the reviewer can send back single sub-issues; the others stay finished.
- An open sub-issue is never completed as a side effect, and finishing the last sub-issue never finishes the batch. Linear offers both as options; here they could mark unfinished work as done or skip a review.
- While a batch is claimed, a sub-issue can leave it through `trk stuck` or a [blocking question](issues.md#questions-and-decisions) from that run. Editing it out would let somebody else claim it while the batch's agent goes on.
- A sub-issue added while a run is active joins that run. `trk` mentions it in the reply to the agent's next command.
- When a batch is closed, sub-issues left in Todo move to Backlog. Otherwise agents would claim them one by one without anybody deciding it. Open sub-issues of a closed batch can be claimed on their own.
- A batch has one level: it contains no other batch, and its sub-issues have none of their own.

An ordinary parent, without the mark, only holds its sub-issues together. Its sub-issues are claimed one by one.

*Later:* several agents on one batch, because it also needs a shared integration branch.

## Checks

| ID | Check |
| --- | --- |
| BA-01 | While a batch is claimed, none of its sub-issues can be claimed separately, on any machine. |
| BA-02 | Finishing the batch with an unfinished sub-issue is refused and names it. |
| BA-03 | A stuck sub-issue leaves the batch; the batch can then finish. |
| BA-04 | Accepting the batch completes finished sub-issues only. |
| BA-05 | A batch whose sub-issue is blocked from outside is not eligible. |
| BA-06 | A stuck sub-issue and those that wait for it leave no loop behind. |
