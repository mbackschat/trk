# Projects

A project is a goal that needs several milestones, with somebody in charge. Whoever pursues only one goal at a time needs none, and sees nothing of them.

## Which one to use

| Question | Use | Example |
| --- | --- | --- |
| What do we want to reach, over months and several steps? | Project | "Guests can pay without an account" |
| What is the next step that can be proven? | [Milestone](issues.md#milestones) | "Refunds in two currencies" |
| Which team, component or kind of work is it? It never ends. | [Label group](labels.md) | Team, Component, Risk |

Two teams that work on one goal share a project, and one team can work on several. So a team is a label and not a project.

## Commands

| Command | Effect |
| --- | --- |
| `trk project` | The open projects in their order: finished issues and all that count, who is in charge, the date. `--all` also shows closed ones. |
| `trk project "Checkout" --description "goal"` | Create one. **A new name without a goal is refused**, so a typing error creates nothing. Repeating the command creates no second one. |
| `trk project Checkout` | How it stands: goal, open milestones with their progress and how many are closed, open issues without a milestone, what waits for a person and what waits for work outside the project |
| `--rename`, `--description`, `--lead`, `--due`, `--before` | Change it. An earlier name still finds it. `--before Search` puts it before another one, and `none` last. |
| `--milestones M3,M4` | These belong to it from now on, with all their issues. `trk milestone M3 --project NAME` does the same for one, and `none` takes it out. |
| `--close`, `--reopen` | As with a milestone, none of its issues may be open. Whatever brings an open one there later opens it again: a state, a milestone, a parent or an undo. |
| `--remove --issues clear` | Take it out for good. Its milestones and issues stay, in no project or in the one that is named instead of `clear`. |

## Rules

1. **An issue is in one project at most.** With a milestone it is in the project of that milestone. Without one it can name a project itself: `trk set 17 --project Checkout`. So nothing counts twice, and moving a milestone needs no change of its issues.
2. An issue with a milestone cannot be put into another project alone. The refusal names both ways out: move the milestone, or take the issue out of it.
3. An issue that leaves its milestone stays in the project until somebody says otherwise. A new sub-issue begins in the project of its parent, also if it does not belong to the parent's milestone. A batch begins in the milestone and the project that all its parts share, or an agent that keeps to one of them would never get it.
4. Progress counts as with a [milestone](issues.md#milestones). What holds a project up is the same for everybody who asks: what a person has to [decide](mine.md#what-waits-for-a-person) and open issues that wait for work outside. What waits for another issue of the same project is no obstacle, because that is its order.
5. `--project NAME` works in [`trk ls`](finding.md), `trk next`, [views and queues](selection.md), figures, problem reports and [rules for incoming work](triage.md), `--not project=NAME` leaves one out, and [plans](creation.md) and [edits](edits.md) have a field `project`. A claim is checked against the projects at the moment when it is stored. While a run has selected its work by a project, that cannot be removed.
6. A goal is replaced only by somebody who has read it, as with an issue. Otherwise the refusal shows it, and the same command can be repeated. Whoever is in charge of an open project cannot be removed as a member.
7. A project does not change what `trk next` gives without `--project`. Priorities, relations and the [order of the milestones](issues.md#milestones) do that.
8. Projects are stored in the [policy](format.md#tracker-record), so a program that does not know them refuses the tracker and says how to update. A tracker without projects needs no conversion and stays readable for it.

Several trackers in one repository are something else: each has its own numbers and members, see [trackers](trackers.md).

## Checks

| Check | Observable result |
| --- | --- |
| PJ-01 | Without projects, the stored record and all replies are the same as before. With one, issues and milestones outside it look the same. |
| PJ-02 | Create, rename, order, date, put somebody in charge, close, reopen and remove, with milestones and single issues. An unknown name creates nothing, moving a milestone takes its issues along, removing loses none, and no goal is replaced unread. |
| PJ-03 | One call shows progress over all milestones, who is in charge, what waits for a person and what waits for work outside. No issue counts twice. |
| PJ-04 | A name, an earlier name or a stored key never leads to another project. Lists, claims, views, plans and edits select by a project. A claim counts the projects where it is stored, not those of an older copy. |
| PJ-05 | An agent that keeps to one goal needs one call for its next issue, and one for how the goal stands, whatever the number of milestones. |
