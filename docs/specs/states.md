# States of a project

The [usual states](issues.md#states) always exist, because the commands move issues to them. A project can give them other names and add states of its own, for example for a test by hand or for a decision about incoming work.

| Command | Effect |
| --- | --- |
| `trk state` | All states in order, with their category, who has to act, how many open issues are in them and where new issues begin |
| `trk state "In QA" --category started --next person --after Review` | Add a state. Without `--next`, the usual one of the category is meant. |
| `trk state Review --rename "Code Review"` | Another name. No issue changes, and `Review` still finds it. |
| `trk state "In QA" --description "Somebody tries it by hand"` | Say what it stands for |
| `trk state "In QA" --after ''` | Its place in lists, here the first of its category |
| `trk state "In QA" --archive`, `--restore` | Nothing further goes into it. What is in it stays there, and filters find it. |
| `trk state "In QA" --color #4a90e2` | Keeps the color for programs that show one. `trk` itself shows none. |
| `trk state Triage --first-for agents,ben` | New issues of these begin here if nobody says a state: `everybody`, `agents` or members |

Only a person changes them. An agent can read them.

1. The category and who has to act never change after a state was added. Times, claims and filters depend on them. Add another state and move the issues: `trk ls --state "In QA"` names them, and one `trk set` moves them all.
2. A category allows only what leads somewhere:

| Category | Can wait for |
| --- | --- |
| `backlog` | nobody, a person |
| `unstarted` | an agent, which can claim it like Todo, or a person |
| `started` | a person, nobody |
| `completed`, `canceled` | nobody |

3. A usual state cannot be archived, and neither can the one where new issues begin. There is only one state for duplicates.
4. An earlier name belongs to its state for good.
5. A state belongs to one tracker. [Import](trackers.md#import) and [plans](creation.md) name an unknown or archived state and store nothing. The first own decision about states makes the tracker unreadable for versions of `trk` without this feature, because they would use archived states.

## Decide about incoming work

An agent that finds something on the way creates an issue. Whether it is worth doing is a decision that somebody should take once, and not whenever they read Backlog. A project that wants this adds one state:

```sh
trk state Triage --category backlog --next person --first-for agents --who anna,ben
```

From then on `trk ls --waiting`, `trk mine` and `trk status --problems` show new issues of agents as waiting for a person. What people write goes to Backlog as before, or with `--first-for everybody` also to Triage. With names, only the issues of those members arrive there, such as those of a support team. A state that somebody names, also in a [template](creation.md#templates), wins.

With `--who`, each arrival gets a `lead`: the one of these members who answers for the fewest issues there. `trk state` says who is next, and `trk mine` shows each of them their own. That assigns nobody, sends nothing and gives no right. Take somebody who is away off the list, and the next arrivals go to the others.

A project with several teams adds a queue for each, such as `Triage Web` and `Triage API`. Moving an issue from one to the other gives it the next lead there. A lead that somebody has chosen stays.

| Decision | One command |
| --- | --- |
| Take it, with what is needed to plan it | `trk set 17 --state todo --priority high --label api` |
| Not now | `trk set 17 --state backlog` |
| Refuse with a reason, which is required here | `trk set 17 --state canceled --comment "By design, see the guide"` |
| It is known already | `trk set 17 --duplicate-of 9` |
| Ask first | `trk comment 17 "Which browser?"`, and it keeps waiting |
| Give it to another team | `trk set 17 --state "Triage Web"` |
| Put it off | `trk set 17 --snooze 7d`, also `12h`, `4w`, a date or `none` |

The same decision takes several IDs, and [`trk set-many`](edits.md) stores different ones together, each with its `state`, `duplicate_of`, `snooze` and `comment`, also with answers and new issues. The history says who decided what and when, and `trk undo` takes it back.

What is put off leaves `--waiting`, `trk mine` and the problems until the time has come. A comment or another state brings it back at once, because there is something new to decide about. `trk ls --has snooze` finds all of them. A date begins at [midnight of the person who types it](cli.md#for-a-person-at-a-terminal), from an agent or a file at 00:00 UTC.

**Work can wait for a time as well.** An agent whose build runs for eight hours gives the issue back with `trk stuck 17 "The build runs" --until 8h`, also `30m`, `2d` or a date. That ends its claim and asks nobody: the issue is in Todo, and `trk next` offers it again when the time has come. Until then it is in no list of ready work, and whoever claims it by its number is told why it waits and how to begin anyway. `trk set 17 --snooze 7d` does the same for planned work that nobody has begun. A comment changes nothing about it, because the time still has to pass. A batch waits as a whole.

What a project always decides the same way can be a [rule](triage.md) in a file, applied by one call.

trk triages with ordinary states and commands, decides about many issues in one call, and tells the issues of agents from those of people. It sends no notifications. Issues that [`trk import`](trackers.md#import) brings keep the state of their file.

## Checks

| ID | Check |
| --- | --- |
| WS-01 | A state is added, renamed, described and moved within its category, and every command finds it by its key, name and earlier name. Issues and their history do not change. |
| WS-02 | A usual state, the one where issues begin and a taken name are protected. An archived state takes no issue through any command, plan, import or undo and keeps those it has. An agent changes nothing. |
| WS-03 | New issues of agents, chosen members, plans and templates begin where the project says, an explicit state wins, and each arrival has a lead in turn. Another queue gives it the next lead there. Nothing is assigned or claimed. |
| WS-04 | Taking, refusing with a reason, merging and putting off are one command each, or one for many different decisions, which can be repeated after a lost reply. What is put off is in no list of waiting work until its time, a comment or another state. |
| WS-05 | Work that waits for a time is claimed by nobody until then, is no decision of a person, says why it waits and becomes ready without a command. A comment does not end it, and a part waits only with its batch. |
