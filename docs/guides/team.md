# Work as a team

From access to the repository to the first accepted issue, for a person and their agent, on macOS and Linux. One person [sets the team up](#set-up-once), and everybody else begins with [the first day](#the-first-day). The example has three teams of two in one repository. Leave out what you do not need: one team needs no labels, rules or queues.

## The first day

You need access to the project's repository, Git 2.31 or newer, and `trk`. To install or update it:

```sh
curl -fsSL https://github.com/mbackschat/trk/releases/latest/download/install.sh | sh
```

With Homebrew it is `brew install mbackschat/tap/trk`.

Everything else comes with the project, because `.trk/config.toml` and the lines for agents are versioned with the code. In your clone, see which tracker it is and what is open:

```sh
# ben
trk use
trk ls
```

Your name in the tracker is the one in Git, `git config user.name`. For another one put `member = "ben"` into `~/.config/trk/config.toml`. Decide before you write anything, because a second name is a second member.

Choose the work of your team as what `trk next` gives you. This file is yours alone and not versioned:

```toml
# .trk/local.toml
[trackers.main]
queue = "storefront"
```

Then start your agent as always, and say "take the next issue". It does this:

```sh
# ben (claude)
trk next
trk note 1 "The template has no field for it" --next "add the field"
trk finish 1 "Receipts show EUR and USD, tested with both" --met 1
```

Finished work waits for a person. Look at the issue and the code, then accept it, or send it back with what is missing:

```sh
# anna
trk mine
trk show 1
trk set 1 --state done
```

## Every day

| You want to | Do this |
| --- | --- |
| Have something done | Tell your agent in your own words, as a task, a bug or an idea. It records an issue before it starts. In Claude Code a [mod](../../integrations/claude-code/README.md) shows what it works on. |
| Look around, decide and plan on one screen | `trk tui`, with a [round of five minutes](screen.md). The terminal rings when something new waits for you. |
| See what waits for you | `trk mine`: questions of agents, what you have decided in a conversation, reviews, issues you answer for |
| See who does what | `trk status`, and `trk ls --state in-progress` |
| Know why something is not offered | `trk impact 2` names what it waits for |
| Take work of another team | `trk next 5 --view none` |
| Ask another team for something | An issue with the label of that team, and yours waits for it: `trk set 2 --blocked-by 5` |
| Go on where a broken session stopped | `trk next 1 --take-over` |

If an agent needs a decision, it asks with `trk ask`, or stops with `trk stuck`. You answer with `trk answer`, and the next claim gets the answer.

## End a milestone

That every issue is done does not say that the goal is reached. This is the way from the last findings to the acceptance:

1. **Say early what proves it.** The description of the milestone is the place: `trk milestone M1 --description "Proof: 12 refunds of the trial run in EUR and USD"`.
2. **Sort what comes up.** Whoever finds something writes an issue: into the milestone if the goal needs it, `trk new "USD rounds wrong" --milestone M1 --state todo`, and otherwise without one. It is an idea then, and nobody starts it.
3. **Look at what is left.** `trk milestone M1` lists what is open. What the goal does not need goes on elsewhere, in one change: `trk set 7 9 --milestone M2`.
4. **Prove it.** Tell an agent "prove M1 and propose to close it". It does what the description says, writes an issue for each fault, and at the end `trk milestone M1 --propose "All 12 refunds are right, see docs/trial.md"`.
5. **Accept it.** `trk mine` says `1 milestone to close`. Read the proof with `trk milestone M1`, and close it with `trk milestone M1 --close` or in [`trk tui`](screen.md). Is something missing? Put an issue into the milestone. The proposal is over then.

Later `trk milestone M1` still says who closed it when, with which proof, and what went to which other milestone.

## What others see

| Everybody who can read the repository | Only you, on this computer |
| --- | --- |
| Issues, comments, handovers and who claimed what, with names | `.trk/local.toml`, [drafts](../specs/drafts.md) and your settings |
| Notes of agents, with the next change of the issue at the latest | Notes until then. `trk flush` shares them at once. |

Issues live on a branch of their own, `trk`, and never appear among the changes of the code. Do not check it out, change it by hand or delete it. Everybody who can push can change issues, and **names are not verified** when Git is the storage: the history says what somebody has entered as their name. [Your own server](#later) knows each member by a token.

Somebody without `trk`, such as a customer or manager, gets one [page for the browser](../specs/export.md#page): `trk ls --all --milestone 2 --export status.html`. Read it before you give it away, because it holds names and descriptions.

## Set up once

One person does this and commits `.trk/` and the printed lines for [the agents](../../README.md#let-your-agent-set-it-up):

```sh
trk init --key SHOP
```

Two label groups say whose work it is and which component it touches:

```sh
# anna
trk label storefront payments platform checkout api search
trk label --group Team storefront payments platform
trk label --group Component checkout api search
```

Name each team's part once in `.trk/config.toml`, so that a member only has to choose one:

```toml
[views]
storefront = ["--label", "storefront"]
payments = ["--label", "payments"]
platform = ["--label", "platform"]
```

Agents find work on the way. It arrives in a state of its own and goes to the right team by [rules](../specs/triage.md) in `.trk/triage.toml`, with `trk triage`. What fits no rule waits for a person:

```sh
# anna
trk state Triage --category backlog --next person --first-for agents
trk settings --add-member ben,cleo
```

```toml
# .trk/triage.toml
version = 1

[[rule]]
name = "checkout"
from = "Triage"
if = ["--label", "checkout"]
set = { state = "Todo", add_labels = ["storefront"] }
```

A person who is named before they have written anything has to be added, as above. Then plan. The second issue needs the first, which belongs to another team, so nobody gets it too early:

```sh
# anna
trk milestone "Refunds in two currencies"
trk new "Return the currency" --state todo --label payments,api --milestone M1 --lead cleo --criterion "EUR and USD"
trk new "Show the currency" --state todo --label storefront,checkout --milestone M1 --blocked-by 2 --criterion "The receipt shows it"
trk milestone --steps
trk ls --not label=Team
```

The last command shows what belongs to no team yet. If the milestones are to be done one after the other, [turn on their order](../specs/issues.md#milestones). Teams with different goals at the same time leave it off. They collect their milestones in [projects](../specs/projects.md) instead, each with somebody in charge: `trk project "Two currencies" --description "Customers get back what they paid" --lead cleo --milestones M1`. Then `trk project "Two currencies"` says how the goal stands and what holds it up, and an agent keeps to it with `trk next --project "Two currencies"`.

A team that plans in periods adds [sprints](../specs/sprints.md):

```sh
# anna
trk sprint --start 2027-01-04 --weeks 2
trk set 2 3 --sprint next
trk sprint next --label payments
```

Agents then get the work of the current sprint first with the usual `trk next`. What is not finished goes on to the next one, and `trk sprint previous` is the report.

## Later

- **Another Git host:** the tracker is a branch like any other. Move the repository with all branches, change the address of the remote in each clone with `git remote set-url origin URL`, and go on. Nothing in `trk` knows the host. We use it with GitHub. Bitbucket is not tried yet.
- **A server:** [`trk serve`](../specs/server-backend.md) is worth it if pushes get in each other's way, or if names have to be certain. Finish or release what is claimed, then `trk move main team --backend server --url URL` takes everything along and closes the old tracker. Commands and replies stay the same.
- **More repositories:** [one tracker for several](../multiple-trackers.md#one-product-in-several-repositories).
