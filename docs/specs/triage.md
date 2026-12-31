# Rules for incoming work

A [decision queue](states.md#decide-about-incoming-work) keeps what agents find until a person decides. Much of it is decided the same way each time: documentation goes to Todo, a problem of the interface goes to that team. `trk triage` does this from a file of the project, in one call and one change for all arrivals.

```toml
# .trk/triage.toml
version = 1

[[rule]]
name = "docs"
from = "Triage"
if = ["--label", "docs", "--not", "priority=urgent"]
set = { state = "Todo", priority = "low" }

[[rule]]
name = "api"
from = "Triage"
if = ["--label", "api"]
set = { state = "Triage API" }

[[rule]]
name = "api outage"
from = "Triage API"
if = ["--priority", "urgent"]
set = { state = "Todo", add_labels = ["on call"] }
```

`PAY-4 Triage → Todo by docs`

| Field | Meaning |
| --- | --- |
| `name` | Appears in the reply, so that everybody can see why an issue is where it is |
| `from` | The queue whose arrivals it looks at: a backlog or unstarted state |
| `if` | Options of [`trk ls`](finding.md), all of which have to hold: `--label`, `--any-label`, `--unlabeled`, `--not`, `--priority`, `--milestone`, `--project`, `--parent`, `--under`, `--has`, `--no`. Without `if` a rule fits everything. |
| `set` | `state`, which must be another one than `from`, and if wanted `priority`, `milestone`, `lead`, `add_labels`, `remove_labels`, as in [`trk set-many`](edits.md) |

## Which rule decides

1. **The first that fits**, in the order of the file. The reply names later ones that fit as well, because they may contradict it. `trk triage --check` says the same and stores nothing.
2. **Another queue applies its own rules.** An issue that a rule moves to another queue is looked at there with what the first rule has changed, and all steps are stored as one change. If that queue has [members who decide in turn](states.md#decide-about-incoming-work), the next one becomes its lead.
3. **A circle ends untouched.** If the rules would bring an issue back to a queue it has passed, nothing about it changes, and the reply names the rules and the way.
4. **Everything else waits for a person**: what fits no rule and what cannot go there. So does a [batch](batches.md) with its parts, because somebody has planned them together. `trk ls --waiting` shows them as before.
5. **Once.** Every rule moves the issue, and rules look only at issues that are still where they began. Whoever moves one back to the queue disagrees with the rule, and it does not insist. What somebody has put off is theirs too, also when it comes back. A label that a person adds to a waiting arrival can make a rule fit.
6. **What somebody has chosen stays.** `priority`, `milestone` and `lead` only fill in what is empty. A lead whose turn it was in the queue counts as empty.
7. **Only the own queue.** In a repository that has a [queue in a shared tracker](selection.md#a-queue-for-each-repository), arrivals outside it are left alone and counted in the reply, because the other repository has rules of its own. What has no label of any queue waits for a person.

## What a rule cannot do

- **Start or accept work.** `state` takes only states in which work waits to begin. Claims, assignees, points, blockers and approvals are not among its fields, so an issue in Todo is still claimed by one agent and waits for its blockers.
- **Listen to a text.** Conditions are properties. A search for words is refused, because whoever writes an issue would choose its way. An agent that may set labels does choose between the ways that the project has opened for that label. If work must not start without a person, no rule should lead to Todo.
- **Change itself.** The file is read from the member's own clone, never from an issue.

All rules are read before the first one is applied. A name that does not exist, an unknown field or a wrong form routes nothing, and the refusal names every mistake. If somebody changes one of the issues meanwhile, all are looked at again, so a rule never overwrites a decision. More than 50 arrivals are stored 50 at a time. If a later part fails, the reply names what was stored before.

## Compared with others

Linear has [triage rules](https://linear.app/docs/triage#triage-rules) in its settings, evaluated when an issue arrives. Here too the first rule that fits decides. In addition a change of the rules is reviewed with the code, `--check` explains a route before it is taken, and contradictions and circles are named. Linear can also assign and notify, which trk leaves out. Backlog.md has no such rules.

## Checks

| ID | Check |
| --- | --- |
| TG-01 | The first rule that fits decides, the reply names it and later ones that fit too. What fits none stays for a person. Nothing is claimed or assigned, and repeating changes nothing. |
| TG-02 | An invalid file or a missing one routes nothing, and one refusal names every mistake. No rule leads to a state in which work has begun or is accepted. |
| TG-03 | A second queue applies its own rules in the same change and names the next lead. Words in the title, description or points of an issue choose nothing. |
| TG-04 | A circle leaves the issue untouched and is explained. What a person has moved back, put off, put into a batch or chosen stays, also after a comment of an agent. |
| TG-06 | A repository with a queue routes only what is in it. |
