# What is mine

A person returns to several kinds of work: what they do, what they answer for, what they have asked for and what they only watch. `trk mine` shows all of it in one call, and `trk follow` keeps a private list.

```text
$ trk mine
you work on
  PAY-4 In Progress High anna  Refund lacks currency  (2 wait for it)
assigned to you (5 of 7)
  PAY-9 Todo anna  Export invoices  (due 2027-01-03, 2 days over)
  …
you follow: Release
  PAY-12 Done ben  Sign the packages  (new: state, 1 comment)
  view backend: 4: 3 Todo, 1 In Progress
you changed last: PAY-3 Done, PAY-7 Review
```

| Heading | Issues |
| --- | --- |
| you work on | Open and claimed by you or an agent of yours |
| assigned to you | Other open issues with you as assignee |
| you answer for | Other open issues with you as [lead](issues.md#who-answers-and-who-works) |
| you have filed | Other open issues that you or your agent have created, also by an import |
| you said | What an agent has [recorded as your answer](issues.md#questions-and-decisions), until you confirm or correct it |
| you follow | What you have put there, in your order, also closed issues |
| you changed last | Up to five others, the latest first |

1. Each issue stands under the first of the upper four headings that fits. The order is overdue, urgent, what most others wait for, begun, priority, then longest unchanged. The words in parentheses give the reason. `--limit` changes the five for each heading, and `--json` returns the same as data.
2. `trk mine` changes, claims and assigns nothing, and it sends nothing. It works without a connection from the local copy and says how old that is.

## Follow

| To do | Command |
| --- | --- |
| Follow issues, in this order | `trk follow 17 9 --list Release` |
| Put one first in its list | `trk follow 9 --first` |
| Follow a [view](finding.md#views) of the project | `trk follow --view backend --list Release` |
| Rename a list | `trk follow --list Release --rename "Release 2"` |
| Stop, for issues or a whole list | `trk follow 17 --stop`, `trk follow --list Release --stop` |
| Use it as a filter | `trk ls --followed --steps` shows prerequisites and where to start, `trk ls --followed --all` also closed ones |

1. The list lies in the data folder of this computer, separate for each member and clone. Nobody else sees it, it is not in the repository, and it does not come along to another computer. A [view](finding.md#views) is the opposite: it belongs to the project, and everybody who has the repository can read it. Renaming a view for the project does not change your list. The entry then says that the view cannot be shown, until you take it off.
2. *new* names the fields that others have changed and the comments they have written since you last ran `trk mine` yourself, also those that arrived late, and *no longer blocked* once when the last open prerequisite has gone. Your own changes are not new. What an agent reads for you, and `--json`, leave it new. `trk mine --since 1d` shows it again, for example after a lost reply.
3. A followed issue is a fixed choice. A view is a question that is answered each time, so the number beside it follows the project. Neither is an assignment, and `trk next` ignores both.
4. The list keeps the number of an issue, so it survives [`trk move`](trackers.md). An issue that is gone is shown as such instead of disappearing.

There are no issues shared with single people in trk, because whoever can read the tracker can read all of it.

## What waits for a person

An agent stops, or goes on with a guess, if nobody notices that a person is needed. `trk status --problems` lists everything that waits, after what is overdue and in the order in which it is worth looking at:

```text
waiting for a person: 4
  PAY-2/Q1 2h, stops the work, 2 issues wait  Which time zone?
  PAY-1 1 day, Review  Return the currency
  docs/decisions/currency.md 3 days, Proposed, from PAY-1/Q1  Return the currency
  PAY-3/Q1 4 days  Is the ISO code enough?
```

1. The list has finished work, stopped agents, open questions also of issues in Backlog, except for a person those that they have asked themselves and that stop nothing, documents that came from an answer and still say Proposed, also of closed issues, and for the person who gave them, [answers that an agent has recorded](issues.md#questions-and-decisions). At its end stand the milestones that an agent [proposes to close](issues.md#the-end-of-a-milestone). A document that is not where its link says is not searched for here, but by `trk questions --review`. An issue that was stopped by its question appears once, as the question. What was [put off](states.md) stays out with its questions until its time comes.
2. **Order:** what has stopped work, then what most other open issues wait for, then the oldest. The time is that of the question, the state or the answer. A name such as `PAY-2/Q1` works with `trk answer`.
3. `trk mine` and `trk status` say in one line that something waits: `waits for a person: 1 stopped, 2 questions, 1 review, 1 document (trk status --problems)`. `trk status` says it instead of its number of waiting issues.
4. It is the whole tracker, not only what is yours: a question has no addressee, and with a guess some would belong to nobody. `trk mine` keeps your own issues under its headings.

A command that waits for an answer is left out, because a blocking question ends the run and its answer returns the issue to the queue.

## Checks

| ID | Check |
| --- | --- |
| CL-52 | Each open issue of a member stands once under the first heading that fits, in the documented order with its reason, also what an agent has done for them. |
| CL-53 | Two members of one clone have separate lists with their own names and order. Following, renaming, removing and following again change no issue and no shared file, on every backend. |
| CL-54 | News are what others have changed since the last look of a person, and an issue that became free. A look by an agent or as data leaves them new. A missing issue or an outdated view is named and hides nothing else. |
| WT-01 | Every open question, also in Backlog, every issue whose next step is a person's and every proposed document at its place is in the list exactly once, except what was put off and a question of the person who looks at it. An answer or decision removes it. |
| WT-02 | Stopped work comes first, then what most open issues wait for, then the oldest. |
| WT-03 | The line in `trk mine` and `trk status` has at most 100 bytes and counts the same as the list. Without anything waiting, both replies are the same as before. |
