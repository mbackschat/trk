# Specifications

These documents define trk and are the contract for this repository. The [research](../README.md) behind them is descriptive.

**Goal** — Minimize total tokens and tool calls per correctly completed use case. Apply the [design and review checks](budgets.md#design-and-review) to every change.

## Read only what the issue needs

| When working on… | Read |
| --- | --- |
| How agents work and people decide, step by step, and the agent prompt | [Workflows](workflows.md) |
| Fields, states, questions, numbering, relations, claims | [Issues](issues.md) |
| Project vocabulary, components, single and multiple choices | [Project labels](labels.md) |
| Goals that need several milestones | [Projects](projects.md) |
| Periods in which a team wants to finish certain issues | [Sprints](sprints.md) |
| Specialist queues, label filters and atomic claims | [Selecting work](selection.md) |
| [Comments and discussions](discussions.md) | Replies, passages, corrections, settling and what a claim shows of it |
| Searching, combining filters, relations and named views | [Finding issues](finding.md) |
| [What is mine](mine.md) | Personal overview, private list of followed issues and views |
| `trk tui`, and what every screen shows | [What a screen shows](screen.md) |
| Creating several linked issues independently | [Creation plans](creation.md) |
| An answer that becomes a decision of the project | [Decisions](decisions.md) |
| Importing from GitHub, Linear or a table | [Imports](imports.md) |
| Giving issues to people outside, as JSON, CSV, a document or a page for the browser | [Export](export.md) |
| Finding issues in commits, or release notes | [Commits and release notes](commits.md) |
| Editing several issues differently in one change | [Different edits](edits.md) |
| Several small issues done by one agent | [Batches](batches.md) |
| Commands, output, errors, help | [CLI](cli.md) |
| Embedded guides and section selectors | [Offline guides](cli.md#offline-guides) |
| Verifying examples, excerpts and recordings | [Verified examples](examples.md) |
| Manuals and package qualification | [Distribution](distribution.md) |
| Several trackers in one repository, choosing the active one | [Trackers](trackers.md) |
| What trk stores and how a version changes | [Format 3](format.md) and [archives](formats/README.md) |
| Saving and sharing data, or a new backend | [Storage](storage.md) |
| Sharing via a dedicated branch in the project or a separate Git repository | [Git backend](git-backend.md) |
| Sharing between machines through our own server | [Server backend](server-backend.md) |
| A tracker on one machine | [SQLite backend](sqlite-backend.md) |
| An issue that only its author sees, or a text that was refused | [Drafts](drafts.md) |
| States of a project, where new issues begin, a queue for decisions | [States](states.md) |
| Rules that send incoming work somewhere by its properties | [Rules for incoming work](triage.md) |
| Issues as files that are committed with the code | [Folder backend](folder-backend.md) |
| Data that somebody broke without `trk` | [Repair](repair.md) |
| What agent work costs, and proving that we save tokens | [Budgets](budgets.md) |

## Terms

The [glossary](../../README.md#glossary) explains the words. Each thing has one, in commands, replies, errors and documents:

- **Issue**, not task, ticket or work item. Exceptions are the name "task tracker", the tasks of other tools and the place where somebody coming from one looks for the word.
- **Label group**, always in full, and the short word for nothing else. Issues for one agent are a batch, and what somebody follows is a list.
- **Stage** is how far an issue is. A milestone is a milestone, also as part of a schedule.

## Conventions

- Statements are requirements unless marked **Open** or **Later**. *Open* names an unproven assumption and what would settle it. *Later* is out of scope for now and listed with `trk ls --state backlog --label postponed`.
- Checks have IDs such as `IS-03`. A test names the check it covers. Claim only checks that pass. For a check still awaiting evidence, start the proof with **Open** and the delivery issue in parentheses.
- Numbers marked *initial* are starting values without measurements behind them.
- Change a specification together with the code that needs the change. Each rule has one owner document; link to it instead of repeating it.
