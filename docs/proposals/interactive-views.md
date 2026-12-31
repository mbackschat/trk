# See and steer the work on one screen

Decision: [approved design](README.md#interactive-views). The approved text, which still contained the browser, is revision `fcfe6e9` of the private history.

Status: approved by the owner on 2026-12-31 with the recommended answers to all questions. The terminal view and the shared layer are planned, the [browser](browser-view.md) follows later. Related: [Use the tracker from other programs](tracker-sdk.md), whose first layer this needs, [the measurements of libraries and costs](../research/interactive-libraries.md), [A page for people without the tracker](../specs/export.md#page), TRK-31 and TRK-37.

## Problem

Agents do the work, and a person decides: answer a question, accept or return finished work, sort what is new, say what comes next. Today each of these is a command, and to find out what to decide takes others: `trk mine`, `trk status --problems`, `trk show`, `trk commits`, `trk impact`. While several agents work, nobody sees at a glance who does what and who has stopped. And ten decisions made one after the other are ten pushes.

[Backlog.md](https://github.com/MrLesk/Backlog.md) shows how pleasant a terminal and a browser view of project tasks can be, and gave the impulse. What the views contain follows from what `trk` knows about the work: exclusive claims, points that must be met, blocking questions, batches, and what a finished issue unlocks.

## Proposed

`trk tui` opens a full screen in the terminal, for people. `trk web` later shows the same in the browser. `trk serve` stays what it is, the shared storage of a team. Both use one shared layer, described [below](#one-layer-for-both).

```text
 trk · PAY    1 For you 4    2 Agents 3    3 Work 27    4 Milestones      2 changes, sent in 4 s
──────────────────────────────────────────────────┬──────────────────────────────────────────────
 ANSWER                                           │ PAY-12  Export for the tax office
 > PAY-8   Round half cents up or down?     12 m  │ Review · handed over by anna (claude), 9 m ago
           stops PAY-9, PAY-14                    │
 REVIEW                                           │ Export writes one row per refund. Tested with
   PAY-12  Export for the tax office         9 m  │ EUR and USD.
           then PAY-14, PAY-15 can start          │
   PAY-3   Receipt lacks the currency        1 h  │ ✔ 1 Every refund has a row
 SORT                                             │ ✔ 2 Empty exports keep the headers
   PAY-31  Crash on an empty cart            2 d  │
                                                  │ Commits  a41c09e  feat: export refunds
                                                  │ Then can start  PAY-14, PAY-15
──────────────────────────────────────────────────┴──────────────────────────────────────────────
 a accept   b send back   space select   enter open   / filter   u take back   ? all keys
```

### The views

| View | Answers | Contains |
| --- | --- | --- |
| **1 For you** | What do I have to decide? | Questions, stopped work, reviews, arrivals to sort and proposed decisions, in the order of [what waits for a person](../specs/mine.md#what-waits-for-a-person). Each row says since when it waits and what waits for it. After a decision the next one is selected. |
| **2 Agents** | Who does what, and who has stopped? | Each claim with its agent, the current step of its plan, the last note, the time since the last sign of life, and the tokens if they are recorded. Claims past their deadline and notes that are not shared yet are marked. |
| **3 Work** | What comes next, and why not this one? | The issues of a [view](../specs/finding.md#views) or a filter, grouped by state, milestone or the [steps of their dependencies](../specs/finding.md#what-comes-first-and-what-belongs-together). A blocked row names what it waits for. From 120 columns on, `v` shows the same groups as a board. |
| **4 Milestones** | Where does the release stand? | Progress, what is open and what holds it up |

**The issue** opens beside the list, or over it on a narrow screen: the text, the points with who confirmed them, the handover, commits, questions, relations in both directions, and what can start once it is done. Every issue named there can be opened, and `Esc` goes back one step.

### Deciding

| Key | Action |
| --- | --- |
| `a` | Accept a finished issue. An open point has to be confirmed first or gets a reason, [as on the command line](../specs/issues.md#accepting-work). |
| `b` | Send back with what is missing |
| `r` | Answer the question, once or as a [proposed decision](../specs/decisions.md) |
| `s` `p` `l` `m` `o` | State, priority, labels, milestone, owner |
| `w` | Waits for: pick the issue that has to be done first. A loop is refused at once and shown. |
| `n` | New issue: title, description and points. Similar issues appear while you type. |
| `e` | The whole text in your editor, as with `trk edit` |
| `space` | Select several. The next action applies to all of them. |
| `y` | Copy what an agent needs, for example `trk next 3 8 12` for the selected issues |
| `u` | Take back |

One table defines the keys of all views, so the footer, the help under `?` and the behavior cannot differ. Every action is also a command, and `c` shows the commands for what was just sent.

### Several decisions, one push

A decision does not leave at once. It is collected, and the screen shows it as not sent. Everything collected goes out together in one push, five seconds after the last key, or at once with `S`. `H` holds the collection until `S`, for planning in peace.

- **Taking back is free** until then and leaves no trace. Afterwards `u` is a [change of its own](../specs/issues.md#taking-a-change-back), if nobody has continued with it.
- **All or none.** If one decision is refused, nothing is stored. It stays with its reason and the present values, and one key sends the others without it.
- **Nothing is overwritten unseen.** Each decision carries what the person saw. If that has changed since, it is refused and shows both.
- **Only stored counts.** "Stored" appears after the backend has confirmed it. The screen never waits for the network. After a lost reply the same request is repeated under its key, so nothing happens twice.
- **Nothing typed is lost.** Texts and collected decisions are kept on this computer until they are stored or discarded, also after a crash.

### Staying current, with little load

| Source | How | Cost |
| --- | --- | --- |
| Agents in the same checkout | The local files that all commands of a checkout share are asked for changes twice a second | 3 µs for each look, no Git, no network. In a trial a claim was visible 0.28 s after the start of its command, and a note 0.02 s (2026-12-31). |
| Everybody else | One fetch on opening, with `R`, and at most once a minute while somebody uses the screen | A few Git processes each time. None after five minutes without a key. |

Looking never pushes.

### Who may use it

`trk tui` is for a person. Started by an agent it is refused with the commands to use instead, because it can do what [only a person may](../specs/issues.md#accepting-work). An agent is recognized as everywhere in `trk`, by its environment, which prevents mistakes and not intent. The screen starts no agent and claims nothing: whoever does the work claims it. A running claim is shown and can be ended after a confirmation, never by moving an issue.

### Every terminal

It works from 60 × 15 characters, with the 16 colors of the terminal or none (`NO_COLOR`), on light and dark. State and selection are always shown by a sign or word as well. If it ends for any reason, the terminal is as before. For screen readers the commands remain the better way.

## Later in the browser

`trk web` is to show the same views in the browser, with drawings of the dependencies and of the work of agents. It is a [design of its own](browser-view.md), kept for later. What it needs from the shared layer is part of the design below.

## One layer for both

```text
commands ─┐
terminal ─┼─► work: views, changes, outcomes ─► rules ─► local copy ─► Git, server, SQLite
browser ──┘
```

The layer returns facts, never text for a screen. Because of the drawings it has to supply, from the start, relations in both directions, the step of each issue, claims with their times and texts as parsed blocks. It says what can be done with an issue and why not, so that no client decides that itself.

```rust
pub struct Row {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub claim: Option<Claim>,     // who, since when, current step, last sign
    pub waits_for: Vec<u64>,
    pub unlocks: Vec<u64>,
    pub step: Option<u32>,        // column of the drawing, none without open dependencies
    pub can: Vec<(Action, Result<(), Reason>)>,
}

pub struct Change { pub issue: u64, pub seen: Revision, pub what: What }
pub enum What { Answer { question: String, text: String }, Accept { met: Vec<usize> }, SendBack { text: String }, Edit(Edit), Create(New) }

pub enum Outcome {
    Stored { revision: Revision },
    Refused { issue: u64, reason: Reason, now: Row },
    Unknown { key: String }, // repeat with the same key
}

pub fn view(&self, wanted: &Wanted) -> Result<Vec<Row>>;
pub fn send(&mut self, key: &str, changes: &[Change]) -> Outcome;
pub fn changed(&mut self) -> bool; // local, see above
```

This is the first layer of the [interface for other programs](tracker-sdk.md#proposed-design). The two views live inside `trk` and need no `trk api`. That can follow when another program wants the same, by then with two clients that have proved the layer. The commands move onto it when they are changed anyway.

A new guarantee is needed below it: every decision of the table above in one request, for up to 50 issues. Today [`trk set-many`](../specs/edits.md) takes most edits and acceptances, but no answers, assignees, descriptions or new issues. The rules can already judge one change on top of another, as `trk finish --next` does, so this extends them and does not replace them. It is the largest part of the work.

## Required, optional, left out

| First version, terminal | Next, on the same layer | Left out |
| --- | --- | --- |
| The four views, the issue, all decisions above, collecting and holding, staying current in the same checkout and from outside | The [browser](browser-view.md) with its drawings. After it: ordering by hand (TRK-98), own keys, a mouse in the terminal as an option | Starting or steering agents. Settings, states and rules, which are rare and have commands. Documents and decisions as files, which an editor shows better. Charts. Access from the network. |

The board is part of the first version, but not its center: a list grouped by state shows the same and also fits into 80 columns.

## Agent cost

No agent path changes. `trk -h` gets one line, about 60 bytes, and a budget test keeps every other reply as it is. Agents gain indirectly: answers arrive sooner, and what comes back from a review names what is missing.

The price is in the program. [ratatui](https://ratatui.rs) with crossterm, a text field and a Markdown parser add about 0.7 MB to 12.9 MB, measured in a program of its own, and 39 further packages to review and update. Nothing has to be installed in addition.

## Alternatives

| Alternative | For | Against |
| --- | --- | --- |
| Browser first | Richer, familiar | Needs protection and a page before the first use, and the person leaves the terminal in which the agents run |
| A separate program over `trk api` | `trk` stays small, others can build theirs | Two things to install, and the interface has to be stable before anybody has used it |
| Only more commands | Nothing new to maintain | No live picture, and still one push for each decision |
| A plain board | Familiar | Shows where issues stand, not what has to be decided |

## Decided by the owner

1. **Terminal first, browser second, both inside `trk`.** See the alternatives.
2. **Send by itself after five seconds.** Single decisions need no second key, and there is time to take them back.
3. **39 further packages.** They are widely used, and writing our own terminal handling would cost more and break more often.

## Checks

| ID | Check |
| --- | --- |
| UI-01 | Each view shows the same issues, order and reasons as its command. |
| UI-02 | Ten decisions of different kinds are one push. If one is refused, nothing is stored, and the rest can be sent without it. |
| UI-03 | A decision about an issue that has changed meanwhile is refused with both values. A claim is never ended by moving an issue. |
| UI-04 | After a lost reply, a crash or a lost connection every decision is stored once or still there. Nothing is called stored before the backend has confirmed it. |
| UI-05 | A claim, note and handover of an agent in the same checkout is visible within a second, without Git. An unused screen starts no process after five minutes. |
| UI-06 | An agent cannot open it, and the reply names the commands. |
| UI-07 | At 60 × 15, without colors and after an error, a signal or a visit to the editor, screen and terminal are usable. |
| UI-08 | Footer, help and behavior come from one table of keys. |
