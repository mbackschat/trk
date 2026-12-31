# Proposals

A proposal records a design under discussion. The [specifications](../specs/README.md) describe supported behavior. Use `trk` for priorities, implementation status and acceptance.

## From discussion to retirement

1. **Propose.** Save the user problem, required behavior, optional and excluded scope, examples, tradeoffs, open questions and measurable checks in `docs/proposals/`. Link the evidence and index the proposal here. Keep the proposal as versioned Markdown in this repository. Cite the path and the approved revision. Never store a proposal as an issue attachment. Keep discussion separate from authorization.
2. **Plan on approval.** Preserve the approved revision in Git. Map each requirement to an issue in `trk` and a check, including recovery and [agent cost](../specs/budgets.md#design-and-review). Make the [two-way association](#associate-tasks) before treating the plan as complete. One approval can cover a related set of tasks. Update the scope if the owner changes the decision.
3. **Deliver and verify.** Put the contract in its owning specification and the usage in the guide. Record tests, independent review where required, measurements and remaining limits. Track any unresolved requirement in `trk`. Keep the proposal available until every approved requirement is accounted for.
4. **Retire.** After verifying delivery, replace the proposal link here with the lasting guide or specification, keep the original revision and task IDs, update inbound links and remove the superseded draft. Check that the original can still be read from Git and every current link resolves. Keep the original anchor and the delivery link when moving the row to Retired designs. Check the associations before and after the move. Record the outcome with the tasks. A declined or withdrawn proposal can retire with its reason and no implementation tasks.

## Under discussion

| Proposal | Question |
| --- | --- |
| [See and steer the work in the browser](browser-view.md) | Postponed, direction approved. What does a browser add to the terminal view, and how do we begin? |
| [Use the tracker from other programs](tracker-sdk.md) | Should frontends and scripts use the tracker through a typed interface below the command line? |

## Associate tasks

Use one delivery issue per approved design. Use that issue directly for a single task. For independent pieces, make it an ordinary parent. Its acceptance criteria cover integration, evidence and retirement. Keep the sub-issues in `trk`. A shared prerequisite, a related proposal and adoption work keep their own identity. Link them with `--blocked-by` or `--relates` as appropriate.

| When | Action |
| --- | --- |
| Approving a design | Preserve the original revision. Give the decision row a permanent [anchor](https://docs.github.com/en/get-started/writing-on-github/getting-started-with-writing-and-formatting-on-github/basic-writing-and-formatting-syntax#custom-anchors) named after the original filename without `.md`, such as `<a name="note-flush"></a>`. Link the draft back to the row. |
| Creating work | Put `--link 'docs/proposals/README.md#note-flush'` on the delivery issue. Use `--parent 139` on new children, or `trk set 119 120 --parent 139` after checking existing membership. Keep the dependency between siblings. For a [linked creation plan](../specs/creation.md), use a local parent reference and give the parent's row the one delivery link in `links`. |
| Navigating from a decision | `trk show 139` shows the link, acceptance criteria and direct children. `trk ls --all --parent 139 --json number,state` includes closed and Backlog children. |
| Navigating from a task | `trk show 120` gives the parent. Open that issue to reach the register. If only a document reference is known, `trk ls --all --link 'docs/proposals/README.md#note-flush'` finds the delivery issue. |
| Checking the association | Run `python3 -B scripts/check_proposals.py` after planning, after changing membership and before and after retirement. Resolve mismatches. The checker reads the register, the private Git history and one fresh projection of the tracker, so only the maintainer can run it. The offline suite uses synthetic data. |

Open children keep an ordinary parent out of the [claim queue](../specs/issues.md#claiming). Use a [batch](../specs/batches.md) only to give one worker the parts together. A manual state change can close a parent early. Verify the approved scope and acceptance of all descendants, then close the delivery issue and retire the design. Reconcile any canceled scope with the owner before changing membership. Keep original IDs in history.

## Decisions

Approval ends discussion of the accepted scope. The draft stays linked until its behavior, verification and usage have permanent homes. Use `trk` for current status.

### Approved designs

| Design | Original | Delivery issue | Checks | Draft |
| --- | --- | --- | --- | --- |
| <a name="interactive-views"></a>A person decides, plans and watches agents in the terminal, and several decisions are one push. The browser is [kept for later](browser-view.md). [See and steer the work on one screen](interactive-views.md) | `fcfe6e9` | TRK-214 | UI-01–08 | To come in the [specifications](../specs/README.md) and a guide |

### Retired designs

| Design | Original | Delivery issue | Checks | Lasting references |
| --- | --- | --- | --- | --- |
| <a name="page-for-readers"></a>Export issues as one page that every browser shows, for people without the tracker. A board and filters were not approved. | `9256b45` | TRK-240 | PG-01–04 | [Page](../specs/export.md#page) and [example](../scripts.md#refresh-a-page-for-others) |
| <a name="finished-elsewhere"></a>A claim says when a blocker is finished but its code is on another branch. It is a remark and refuses nothing. | `10d6a80` | TRK-230 | FE-01–02 | [Finished, but not in this branch](../specs/commits.md#finished-but-not-in-this-branch) |
| <a name="issues-above-the-prompt"></a>Show the issues of a session above the prompt in Claude Code. The list there and the one of Claude Code stay separate. | `b1357ae` | TRK-208 | CT-01–05 | [Strip for Claude Code](../../integrations/claude-code/README.md) and [lists for a display](../specs/finding.md#for-a-display) |
| <a name="instructions-for-agents"></a>Advise an agent when it matters, and explain every setting in one place. A skill waits for a trial that shows a need. | `1ceb2af` | TRK-203 | AI-01–04 | [Instructions for agents](../specs/cli.md#instructions-for-agents), [good issues](../guides/plans.md#good-issues) and [settings](../settings.md) |
| <a name="what-waits-for-you"></a>Show what waits for a person, in one call. A command that waits for an answer was not approved. | `1ceb2af` | TRK-200 | WT-01–03 | [What waits for a person](../specs/mine.md#what-waits-for-a-person) |
| <a name="several-repositories"></a>Give each repository its own queue. Reading several trackers at once was not approved and is an idea in TRK-66. | `1ceb2af` | TRK-196 | MR-01, MR-02, MR-05 | [Queue of a repository](../specs/selection.md#a-queue-for-each-repository) and [guide](../multiple-trackers.md#one-product-in-several-repositories) |
| <a name="issue-organization"></a>Organize issues and queues | `1da07ec` | TRK-123 | OR-01–04 | [Where an issue belongs](../specs/workflows.md#where-an-issue-belongs), [selection](../specs/selection.md) and [guide](../cookbook.md#one-issue) |
| <a name="issue-lifecycle"></a>Carry an idea to delivered work | `51e8ef6` | TRK-170 | LC-01–03 | [One issue from the idea to its acceptance](../specs/workflows.md#one-issue-from-the-idea-to-its-acceptance), [guide](../cookbook.md#one-issue) and [what the journey cost](../research/field-notes.md#a-whole-journey) |
| <a name="terminal-recording"></a>Show one handover in a recording | `59097e4` | TRK-172 | EX-03–04 | [Recording](../specs/examples.md#recording) and [tour](../walkthrough.md#finish) |
| <a name="folder-backend"></a>Store solo work in the checkout | `6fbdad9` | TRK-140 | FB-01–05 | [Folder backend](../specs/folder-backend.md), [move to a team](../specs/folder-backend.md#moving-to-a-team) and [storage and migration research](../research/local-tracking.md) |
| <a name="executable-examples"></a>Check the documented examples | `59097e4` | TRK-171 | EX-01–02 | [Checked examples](../specs/examples.md) and [tour](../walkthrough.md) |
| <a name="note-flush"></a>Confirm pending notes | `6fbdad9` | TRK-139 | NF-01–04 | [Checkpoints and their guarantees](../specs/storage.md#confirmed-and-pending) and [delivery evidence](../specs/storage.md#delivery-evidence) |
| <a name="different-edits"></a>Apply different edits together | `1da07ec` | TRK-125 | BE-01–04 | [Different edits](../specs/edits.md) and [measurements](../research/field-notes.md#one-request-instead-of-a-loop) |
| <a name="short-read"></a>Read progress without acknowledging hidden work | `1da07ec` | TRK-124 | BR-01–03 | [Brief selection](../specs/cli.md#choosing-an-issue-to-reopen) and [measurements](../research/field-notes.md#what-a-short-read-cost) |

The [field notes](../research/field-notes.md) record the product decisions. TRK-127 covers adoption and the [feedback log](../feedback.md). For different edits, TRK-100 owns selection safety and TRK-113 retains a separate handover contract. For verifier feedback, the tracked and standalone examples exercise the same recovery contract.

The revisions in the tables belong to the private history from before publication, where the maintainer can recover a draft. The public history begins with version 0.1.0. [Local tracking research](../research/local-tracking.md) records the storage decisions.
