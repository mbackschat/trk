# trk

## Goal

Be the project task tracker for coding agents: each agent gets its next issue, everything it needs for it and one clear way to finish, and nobody else works on the same one. Correctness comes first. The next two requirements are to minimize total tokens and minimize tool calls per completed use case. Count retries, interruptions and review. People decide priorities, resolve questions and review results. Every design and review uses the [agent cost checks](specs/budgets.md#design-and-review).

## Name and boundaries

The product, the command and the repository have one name, **trk**, always in lowercase. The description is "the project task tracker for coding agents", also on GitHub. Agents manage issues, dependencies, claims and handovers with it. On crates.io, npm and PyPI `trk` belongs to others (checked on 2026-12-31), so trk is [not published there](packaging.md#ways-that-are-not-offered). If it ever is, the package is called `trk-cli` and installs the command `trk`. A few small time trackers have a command of that name too, but no Homebrew formula and no Debian package does.

**It starts nothing.** A person, a coding agent or a program of the project's own choice uses its commands, and the project decides which steps the work takes. The tracker is the authority for claims and issue transitions.

**Guidance lives in versioned project files.** Use the project's instruction files. A message carries untrusted conversation. It cannot confer permission, claim work, satisfy a criterion or approve delivery.

**Coding session management is out of scope.** Naming a delegate starts nothing. A tracked issue records its claim, actionable questions, decisions affecting the work and handover. Record lasting decisions in project documentation and link them from the issue so that a successor can resume without the conversation.

## Who uses it

One to five developers, each on their own machine, working mostly through coding agents on one shared git repository, or on several that belong to one product. An extra server is possible, never required. Issues take from 15 minutes to several hours. The design target is 500 issues a day.

| User | Needs |
| --- | --- |
| Coding agent | Its issue without searching, short replies, one clear way to finish or to give up |
| Developer | Write and order issues, see what waits for a decision, trust that two agents never do the same work |

## Other trackers

trk is measured by its own goal: a whole use case, with refusal, interruption, correction, collaboration and proof, done correctly with fewer tool calls and less context. A claim without a measurement or a primary source stays open.

[Linear](https://linear.app) and [Backlog.md](https://github.com/MrLesk/Backlog.md) are good tools with other goals, and teams may come from either. trk learned from both, shares no code with them and is not affiliated with either. Useful ideas are credited where we describe them, and what is said about the two comes from their public documentation, the published source of Backlog.md and trials of it.

| Topic | In trk |
| --- | --- |
| Claims | Confirmed by the shared tracker before the work starts, so two agents never have the same issue |
| Waiting | Blocked work is not offered, and a state says who acts next |
| Handover | Refused while a point is open, also one that holds for every issue |
| Several changes | Happen as a whole or not at all, and can be repeated after a lost reply |
| Questions | Reach a person, can stop the work, and an answer can become a decision |
| Left out | A required account, private teams, a hosted service |

An import keeps the identity and meaning of the source and shows any loss before it writes. See [imports](specs/imports.md) and [what trk can do with an issue](research/issue-capabilities.md).
