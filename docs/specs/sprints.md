# Sprints

A sprint is a period in which a team wants to finish certain issues, usually one to four weeks. A tracker has one calendar of sprints for all its teams. Without a calendar nothing about it is visible.

## Which one to use

| Question | Use |
| --- | --- |
| What do we want to finish until the end of next week? | Sprint |
| What is the next step that can be proven, whenever that is? | [Milestone](issues.md#milestones) |
| What do several milestones lead to? | [Project](projects.md) |

They do not depend on each other. An issue can be in a milestone and in a sprint, and a sprint can end while its milestones are open.

## Commands

| Command | Effect |
| --- | --- |
| `trk sprint --start 2027-01-04 --weeks 2` | Plan twelve sprints of two weeks from that day on. `--pause 1` leaves a week between them, `--plan 6` plans six. |
| `trk set 17 18 --sprint current` | Put issues into a sprint: `current`, `next`, `previous`, `S4` or `none`. Also for `trk new`, and as the field `sprint` in [plans](creation.md) and [edits](edits.md). |
| `trk sprint` | How the current one stands: days left, finished and planned, what came later, what was carried over, what is open, and how much the last three have achieved |
| `trk sprint previous` | The same for another one. After its end this is its report. |
| `trk sprint --label api` | Only the issues of one team, by its label |
| `trk sprint --all` | One line for each |
| `trk sprint next --goal "Refunds in two currencies"` | What it is about. Together with `--start` it is the goal of the one that begins then. |
| `trk sprint current --last 2027-01-19` | Another last day. The next one begins later if they would overlap, and the others stay. |
| `trk sprint --start 2027-01-20` | The sprints that have not begun follow from this day on, with their numbers and issues. A current one ends the day before. `--weeks` and `--pause` change their length. None can be planned that would have ended already, so after the last one has ended this names a new beginning. |
| `trk sprint --plan 0` | No further ones after the current one. Reports stay. |
| `trk sprint --ics` | All of them as iCalendar, for the calendar of a team |

`--sprint` also selects in [`trk ls`](finding.md), `--was sprint=S4` makes a change [depend on it](issues.md#changing-what-was-read), and `--not sprint=S4`, `--has sprint` and `--no sprint` work as with other fields.

## Rules

1. **Nothing has to run when a sprint ends.** Which sprint an issue is in follows from the dates and its history. So the result is the same whoever asks, and whenever.
2. An open issue whose sprint has ended is in the current one, or during a pause in the next. No change is stored for that, and its report says that it was carried over. If no further sprint is planned, it stays in the last one, and the reply says how to go on.
3. An issue that is closed stays in the sprint in which it was closed, also if it was planned for a later one. Closed during a pause, it stays in the one before, whose report names it as finished after the end.
4. **A sprint that has ended does not change.** Its dates cannot be changed, and no open issue can be put into it. Later changes of an issue, such as reopening it or another label, do not alter the report. A closed issue can still be put into it, also in the same call that closes it, for example if somebody forgot, and is named separately.
5. *Planned* is what is in the sprint at the end of its first day, because teams plan on that day. What comes later was *added later*, and what has left was *taken out*. Issues finished in this time without a sprint are counted separately, so no work is overlooked, and none is put into a sprint that nobody has planned.
6. *Capacity* is what was finished per day in the last three sprints that have ended, for the days of this one. The reply names these sprints. Before the first one has ended it says that nothing is known. With estimates it also counts points, and says how many issues have none.
7. A sprint begins and ends at midnight in the [time zone](issues.md#estimates-and-due-dates) of the tracker. Both instants are stored when it is planned, so another time zone moves nothing by itself. The next change of the calendar calculates all of them again that have not begun or ended. A calendar in which sprints overlap is never stored.
8. `trk next` takes issues of the current sprint first, after urgent ones and before the order of the [milestones](issues.md#milestones). Whoever has a claim keeps it when a sprint ends. Being in a sprint claims nothing.
9. A new sub-issue begins in the sprint of its open parent, and a batch and its open parts are always in the same one, because they are claimed as a whole: putting one of them into a sprint moves all, and what joins goes with the others into the earliest that one of them is in. Copies, templates and issues that come again begin without one.
10. The calendar is stored in the [policy](format.md#tracker-record), so a program that does not know sprints refuses the tracker and says how to update. A tracker without one needs no conversion.

Teams that need different calendars use different [trackers](trackers.md).

## Checks

| Check | Observable result |
| --- | --- |
| SP-01 | Without a calendar, the stored record and all replies are the same as before. |
| SP-02 | Plan, change the length, begin early, end later, leave a pause and stop. Numbers and issues stay, sprints never overlap, also after a change of the time zone, none is planned that has ended, and one that has ended keeps its dates. Midnight is right when the clocks change. |
| SP-03 | Unfinished work is in the next sprint without a stored change, also after a pause and after several missed ones. A claim continues. Finished work stays where it was finished, unless somebody says otherwise, and an undo brings back what was there. |
| SP-04 | The report of an ended sprint is the same after its issues were reopened, moved, estimated differently or closed later. It tells planned, later, taken out, carried over and finished after the end apart. |
| SP-05 | Capacity comes from ended sprints, names them, respects a different length, and claims nothing if there is none. |
| SP-06 | `trk next` takes the current sprint after urgent work and otherwise as before. A batch and its parts are planned as one. |

The idea of carrying unfinished work over and of counting capacity from the last three periods is common to sprint planning. That nothing has to run at the end is our own decision, because `trk` has no program that waits.
