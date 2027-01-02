<h1 align="center">trk</h1>

<p align="center">
  <strong>The project task tracker for coding agents.</strong><br>
  Agents claim issues and hand them over with evidence. You decide what counts.
</p>

<p align="center">
  <a href="#get-started">Get started</a> &middot;
  <a href="#the-tui-decide-on-one-screen">The TUI</a> &middot;
  <a href="#glossary">Glossary</a> &middot;
  <a href="docs/walkthrough.md">A day with trk</a> &middot;
  <a href="docs/README.md">Documentation</a>
</p>

<p align="center">
  <code>brew install mbackschat/tap/trk</code> &nbsp;or the <a href="#1-install">script for macOS and Linux</a>
</p>

<p align="center">
  <img src="docs/media/agent.svg" alt="A session of a coding agent. It claims PAY-3 with trk next and writes the export. Its first trk finish is refused, because two points are not confirmed. After a check it hands PAY-3 over with --met 1,2 and claims PAY-4. A strip above the prompt says that PAY-2 waits for a person, PAY-4 is in progress and two issues are done." width="100%">
</p>

trk gives the coding agents of a project a **shared list of issues that they can work on without getting in each other's way**, and you **one screen on which you answer, accept and plan**. An agent claims an issue with one command and hands it over with another, but only with evidence. What needs a person appears on your screen.

An **issue** is one piece of work with a number, such as `PAY-17`: a feature, a fix, a question or an idea. Other trackers call it a task, a ticket or a work item. It can have sub-issues, wait for others and belong to a milestone. Several small ones that one agent does in one go are a batch.

> [!NOTE]
> trk needs no account and sends nothing anywhere except to the place you choose. The issues live in your Git remote, in a local file or on your own server. It works with every agent that can run a command, and it never starts one itself.

## Why trk

Several agents can write code at the same time. What fails then is rarely the code. Two agents take the same issue, a finished issue was never tested, a decision is buried in a chat that nobody finds again, and every status question costs thousands of tokens.

trk is built around three answers:

1. **One issue, one worker.** A claim is confirmed by the shared storage before the agent starts. Blocked work is not offered, and a lost connection cannot turn into two claims.
2. **Evidence before "done".** An issue names what must be true. A handover that leaves a point open is refused, with the exact command that corrects it.
3. **As few tokens and calls as possible.** Replies are short, one call does the usual step, and [each path has a budget that is tested](docs/specs/budgets.md).

The goal is to be the best tracker for this one job. [Linear](https://linear.app) and [Backlog.md](https://github.com/MrLesk/Backlog.md) are good tools with other goals: Linear plans the work of whole organizations as a service, and Backlog.md keeps tasks as Markdown files in the code branch. trk learned from both, shares no code with them and is not affiliated with either.

---

## What you get

- **One screen for your decisions.** [`trk tui`](#the-tui-decide-on-one-screen) shows what waits for you with its evidence beside it, who works on what, and what comes next.
- **Exclusive claims.** `trk next` takes the most urgent issue that can start. Several related ones go together with `trk next 3 8 12`, and a specialist gets only its part with `trk next --label database`.
- **Handover with proof.** Points that are checked off one by one, [common points](docs/specs/issues.md#common-points) for every issue, and a review before anything counts as done.
- **One issue, several repositories.** An agent claims an issue once and works on it in each repository that it touches, with one handover at the end. Dependencies, lists and commits [go across them](docs/multiple-trackers.md#one-product-in-several-repositories).
- **Questions that find a person.** `trk ask` keeps the agent working or stops it, and `trk mine` shows what waits for you. What you decide in the conversation is recorded too, and you confirm it with one key. An answer can become a [proposed decision](docs/specs/decisions.md) in your repository.
- **What an issue has cost.** An [add-on for your agent](#in-your-agent-the-current-issues-and-what-each-one-cost) counts the tokens of each issue and shows the current ones at the prompt. The count is there for Claude Code, Codex CLI and OpenCode, the strip for Claude Code and OpenCode.
- **Dependency order.** `trk ls --steps` shows what comes first, `trk ls --together` what fits into one session, and `trk impact 17` what a finished issue unlocks.
- **Changes in bulk.** [Whole plans](docs/specs/creation.md), [different edits](docs/specs/edits.md) and handovers go in one call: all or nothing, and safe to repeat after a lost reply.
- **Drafts, exports and imports.** [Private drafts](docs/specs/drafts.md), an [export](docs/specs/export.md) for people outside, and [imports](docs/specs/imports.md) from GitHub, Linear, Backlog.md and tables.
- **No lock-in.** Several ways to store the same tracker, and `trk move` changes between them. Each issue is also a Markdown file.

---

## Your agents: three commands

An agent needs only a few commands. Every reply says what was stored or how to go on, as in the picture at the top:

```sh
trk next                                                                # claims an issue
trk ask 1 "Is the ISO code enough?"                                     # asks you, goes on
trk finish 1 "Receipts show the ISO code, tested with EUR" --met 1,2    # hands it over
```

This works the same way in any agent: [set it up once](#let-your-agent-set-it-up).

### In your agent: the current issues, and what each one cost

While you type, a strip at the prompt shows what the session works on and what waits for you:

```text
trk · PAY-8 waits for you · this session: 1 in progress, 1 open, 1 in review, 1 done · M2 3/8 Tax office
  ! PAY-8 Rounding of half cents
  ◼ PAY-12 Export for the tax office
  ◻ PAY-14 Refund in instalments › waits for PAY-12
  ◆ PAY-3 Receipt lacks the currency
  ✔ PAY-5 Reminder by letter
```

The add-on counts the tokens as well, including those of subagents, and every handover takes them along. `trk stats` then says what finished work has cost, `trk stats --by label` for each kind of work, and `--by member` or `--by milestone` likewise. Neither the strip nor the count costs the model a token.

| Agent | Current issues | Tokens of each issue | Set up |
| --- | --- | --- | --- |
| Claude Code | Above the prompt | Yes | [Two commands](integrations/claude-code/README.md#install) |
| Codex CLI | No, a line there would cost the model tokens | Yes | [Two commands](integrations/codex/README.md#install) |
| OpenCode | Above the prompt | Yes | [One command](integrations/opencode/README.md#install) |

---

## The TUI: decide on one screen

<p align="center">
  <a href="docs/guides/screen.md"><img src="docs/media/screen.svg" alt="trk tui with the tab For you. A line at the top says how the project stands. On the left four issues wait: a question of an agent, two reviews and a new report to sort, and below them stands what is being worked on and what was closed lately. On the right is the chosen review with the summary of the agent, two confirmed points and the two issues that can start once it is accepted." width="100%"></a>
</p>

`trk tui` is made for the person who gives work to agents. It opens with how the project stands and what waits for you, with the evidence beside each issue. Accepting is one key, an answer one sentence, and the next issue is chosen by itself. Use the keyboard, the mouse or both, and go from one project to the next without leaving it. States, labels and the rules of the project are changed there too.

| Tab | It answers |
| --- | --- |
| **For you** | What do I have to decide? Questions, stopped work, reviews and new reports, with what each one holds up. |
| **Agents** | Who works on what, at which step, and who has gone quiet? |
| **Work** | What is open, how urgent and how far is it, why is something not ready, and what was done this week? |
| **Backlog** | Which ideas are worth doing? Put them in order, plan one or drop it. |
| **Milestones** | How far is the release, and what holds it up? Plan, order and close milestones, and see one alone in every tab. |
| **Order** | What do agents take next? Move an issue up or down. |
| **Board** | The work in columns, as many as your window has room for. Drag a card, or move it with Shift and an arrow. |
| **Docs** | Which decisions wait, and what has been decided? Accept or reject a [decision](docs/specs/decisions.md#all-documents), and read and search the documents of the project. |
| **Stats** | Do we finish more than we create, when is the milestone ready at this speed, and what has been lying around? [Curves, bars and a calendar](docs/media/stats.svg), and each number opens its issues. |
| **Sprint** | What is planned for which sprint? Only if the project has sprints. |

<p align="center">
  <a href="docs/guides/screen.md#plan"><img src="docs/media/board.svg" alt="trk tui with the tab Board. The issues stand in the columns Triage, Todo, In Progress and Needs Attention, and a line names those beside them. Over the dim board a list is open below the field Priority, in which high is ticked. Beside each value stands how many issues have it." width="100%"></a>
</p>


- **Think again.** Nothing leaves for five seconds, and until then you can take it back. Ten decisions are one push, not ten.
- **Live beside your agents.** Leave it open, it updates by itself. What they do in this checkout appears within a second, what others do on their computers within about a minute while you use it, and `R` looks at once. The frame says for five seconds what has changed, without covering anything. The terminal rings when something new waits for you.
- **Safe.** If somebody has changed the issue meanwhile, your decision is not stored over it, and you see why.
- **Find it again.** `/` searches for words while you type, and `f` chooses by state, label, priority, milestone or person, and what comes first. Both narrow every tab at once, the tabs say where something fits, and a highlighted line reminds you until `Esc`.
- **Write without leaving.** `n` takes an idea in one line, or with all its details in the same form. `e` corrects a title or a description, and `Q` asks a question for whoever works on it next.
- **See it without reading.** A sign and a color say how far each issue is, and both mean the same in every tab. A question opens in a box over the screen, and the issue it is about stays readable.
- **Click what you see.** Tabs, rows, filters, choices and the facts of an issue, and the wheel scrolls lists and texts. `M` gives the mouse back to the terminal for selecting text.
- **Any terminal.** It names its keys at the bottom, takes the colors of your own theme, and works without colors, over SSH and in a narrow window.

[Practice it in ten minutes](docs/guides/screen.md#practice) with a small tracker of its own, also offline with `trk guide screen`.

What the screen does, the command line can do as well: `trk mine`, `trk answer`, `trk set`.

---

## Files and scripts

### As files and in your editor

Open `.trk/issues/` in any editor or viewer: it holds every issue as Markdown, up to date after each command. `trk edit 17` opens one to change it, and `trk show 17 --markdown` prints it.

### In scripts

`--json` with the names of the fields returns only what you need, for one issue, several or a list. The [examples with jq](docs/scripts.md) are replayed in our tests.

```sh
trk ls --ready --json number,title
trk show 8 3 12 --json number,criteria
```

---

## Get started

### 1. Install

On macOS with Apple silicon and on every Linux distribution, x86-64 or ARM:

```sh
curl -fsSL https://github.com/mbackschat/trk/releases/latest/download/install.sh | sh
```

The [script](packaging/install.sh) checks the checksum and puts the program into `~/.local/bin`. The same command updates it.

| Instead | Command |
| --- | --- |
| [Homebrew](https://brew.sh), macOS and Linux | `brew install mbackschat/tap/trk` |
| [npm](https://www.npmjs.com/package/trk-cli), where GitHub cannot be reached. It does not get every release, and the npm package `trk` is another project | `npm install -g trk-cli` |
| [Rust](https://www.rust-lang.org/tools/install) 1.98 or newer | `cargo install --git https://github.com/mbackschat/trk --locked` |
| In a Dockerfile or a [sandbox for agents](docs/cookbook.md#sandbox) | the script, ending with `sh -s -- --to /usr/local` |

Trackers in Git need Git 2.31 or newer. Without a tracker in Git nothing else is needed.

### 2. Try it

Use a fresh directory and a shell of its own. The data stays in that directory, so that nothing you already have is touched.

```sh
umask 077
mkdir trk-demo && cd trk-demo
export XDG_DATA_HOME="$PWD/data" TRK_MEMBER=anna TRK_TRACKER=demo
trk init demo --key PAY --backend sqlite
trk new "Refund currency" --criterion "Receipt contains EUR" --state todo
trk next 1
trk finish 1 "Checked EUR"
trk finish 1 "Checked EUR" --met 1
trk ls --state review
```

The first `finish` leaves out the point on purpose. It exits with 1, names what is missing and shows how to retry. In a real project, use `--met` only for what you have checked. The last line lists `PAY-1 Review`. Now you decide, on the screen:

```sh
trk tui
```

To have more to look at, `trk init --practice ~/trk-practice` makes a [tracker with issues, a question and finished work](docs/specs/trackers.md#a-tracker-to-practice-in) in a folder of its own, and says how to remove it.

<details>
<summary>The same handover with two points, as in the <a href="docs/walkthrough.md#finish">full tour</a></summary>

<!-- mdrun:include docs/walkthrough.md region=refund-handover checksum=e94929b14442de5d -->

Handing over without having checked the points is refused. The error contains what is missing and the way out.

```sh
trk finish 1 "Refund receipts show the currency"
```

```output
error: PAY-1 is not done: 1 refund receipts show the currency; 2 a test covers EUR and USD. Once verified, retry with --met 1,2. Otherwise use trk stuck PAY-1 "reason"
```

```sh
trk finish 1 "Refund receipts show the currency, tested with EUR and USD" --met 1,2
```

```output
PAY-1 Review
```

<!-- /mdrun:include -->

</details>

### 3. Use it in your project

```sh
trk init --key PAY --remote origin
```

This keeps the issues on a branch `trk` of your remote, apart from your code. The command prints a few lines for `AGENTS.md`, so that agents know what to do. Other places:

| Where the issues live | Good for | Command |
| --- | --- | --- |
| A branch of the project's remote | A team that already shares a repository | `trk init --key PAY --remote origin` |
| [Another Git repository](docs/specs/trackers.md#choosing-a-git-repository) | Issues that not everybody with the code may see | `git remote add issues URL`, then `trk init --key PAY --remote issues` |
| A local file | One person, or a trial | `trk init --key PAY --backend sqlite` |
| [Inside the checkout](docs/specs/folder-backend.md) | One person whose issues travel with the code | `trk init --key PAY --backend git-folder` |
| [Your own server](docs/specs/server-backend.md) | Teams without a shared Git remote | `trk init --key PAY --backend server --url URL` |

#### Let your agent set it up

This works with any agent that can run a command. Install `trk` first, and then paste:

> Set up trk in this project: run `trk init --key PAY --remote origin` and add the lines it prints to `AGENTS.md`. If there is a `CLAUDE.md` or `GEMINI.md`, add the line `@./AGENTS.md` to it, unless it has these lines already. Then split our plan into issues with "done when" points and leave them in Backlog.

After that you only ask for work, in your own words. One thing is different for each agent:

| Agent | What you do once |
| --- | --- |
| Codex CLI | Its sandbox blocks `trk`. [Allow it](docs/cookbook.md#codex) before you start, otherwise Codex asks for each command |
| Claude Code | Nothing. If you have switched its sandbox on, add `"trk *"` to `sandbox.excludedCommands` in `~/.claude/settings.json` |
| OpenCode | Nothing that we know of. Tried without a model only |
| Gemini CLI, Cursor, Copilot CLI | Nothing that we know of. `trk` recognizes them, but we have not tried them |
| Any other | Set `TRK_AGENT` to its name in its environment. Otherwise `trk` takes it for you, and it could accept its own work |

---

## Working with AI agents

You look at the work at three points:

1. **Review the plan.** Let an agent split an idea into issues with acceptance criteria. They wait in Backlog until you move them to Todo.
   > *"Break the refund feature into small issues with `trk create-many`. State what must be true for each."*
2. **Answer questions.** The agent asks with `trk ask`, or stops with `trk stuck` if it cannot go on. Both wait on [your screen](#the-tui-decide-on-one-screen).
   > *"Take the next issue with `trk next`. Ask with `trk ask` instead of guessing."*
3. **Review the result.** Finished work waits in Review with a summary and its checked points. Accept it, or send it back with what is missing.

---

## Find the right command

`trk -h` lists the commands, `trk --help` shows a worked example, and `trk COMMAND --help` has the exact options. The guides are built in: `trk guide`.

| You want to | Command |
| --- | --- |
| Decide and plan on one screen | [`trk tui`](docs/guides/screen.md) |
| See what is open, and what waits for you | `trk ls`, `trk mine` |
| Find issues, also closed ones | `trk ls "refund" --all` |
| Choose which active issue to reopen | [`trk ls --state in-progress --assignee me --brief`](docs/specs/cli.md#choosing-an-issue-to-reopen) |
| Compare states and milestones | `trk status` |
| Know why an issue is blocked and what it would unlock | `trk impact 17` |
| Add linked issues in one request | [`trk create-many plan.json`](docs/specs/creation.md) |
| Recover a lost reply | [`trk guide plans --section retry`](docs/guides/plans.md#retry) |
| Keep a personal notebook beside team work | [`trk guide trackers`](docs/multiple-trackers.md) |
| Bring your issues from another tool | [Backlog.md](docs/cookbook.md#backlog), [Linear](docs/cookbook.md#linear) or [GitHub](docs/specs/imports.md) |
| Write release notes | `trk changelog M5` |
| Check data and compatibility | `trk doctor`, [`trk upgrade`](docs/specs/trackers.md#checking-an-upgrade) |

---

## Configuration

A tracker works without any settings. What you decide holds for the whole team and is stored with the tracker.

| Decide | With |
| --- | --- |
| Whether finished work waits for a review | `trk finish-state` |
| Points that every issue has to meet, such as "Tests pass" | [`trk points`](docs/specs/issues.md#common-points) |
| States, labels and relations of your own | [`trk state`](docs/specs/states.md), [`trk label`](docs/specs/labels.md), [`trk relation`](docs/specs/issues.md#named-relations) |
| Plan what a team finishes in the next weeks, with a report for each period | [`trk sprint`](docs/specs/sprints.md) |
| Work that comes again every week or month | [`trk repeat`](docs/specs/creation.md#issues-that-come-again) |
| Forms for new issues | [`trk template`](docs/specs/creation.md#templates) |
| Estimates, time zone, closing of parents | [`trk settings`](docs/specs/cli.md#settings-of-a-tracker) |

## Documentation and guides

| Guide | What it covers |
| --- | --- |
| [A day with trk](docs/walkthrough.md) | The whole way of an issue with real replies, also `trk guide tour` |
| [Work as a team](docs/guides/team.md) | The first day of a member, several teams in one repository, also `trk guide team` |
| [Decide and plan on one screen](docs/guides/screen.md) | Practice `trk tui` in ten minutes, then use it every day. Also `trk guide screen` |
| [trk in scripts](docs/scripts.md) | JSON, `jq` and other tools, also `trk guide scripts` |
| In [Claude Code](integrations/claude-code/README.md) and [OpenCode](integrations/opencode/README.md) | See above the prompt what a session works on |
| [Cookbook](docs/cookbook.md) | Kinds of issues, moving from Backlog.md and Linear, Docker |
| [Specifications](docs/specs/README.md) | How everything must behave, each rule with its check |
| [Architecture](docs/architecture.md) | How it is built, and why |
| [Keeping existing work](docs/continuity.md) | How the checkout can move and the format can change without losing work |
| [Contributing](CLAUDE.md) | Rules for work on trk itself |

---

## Glossary

One word for each thing, in the commands, the replies and the documents.

### The life of an issue

<p align="center">
  <img src="docs/media/issue-life.svg" alt="An issue goes from Backlog to Todo when you plan it, to In Progress with trk next, to Review with trk finish, and to Done when you accept it. You can send it back to Todo. With trk stuck it waits in Needs Attention until you answer. Backlog and Todo are the stage open, In Progress is working, Needs Attention is asked, Review and Done are finished." width="100%">
</p>

| Term | Meaning | Elsewhere |
| --- | --- | --- |
| **State** | Where an issue is on its way, such as Backlog, Todo, In Progress, Review or Done. A project can have its own. | Status, column |
| **Stage** | How far an issue is, whatever the project calls its states: open, working, asked or finished | Status category |
| **Claim**, **run** | An agent claims an issue, so that nobody else can work on it. The run lasts from the claim to the handover, a stop or a release, also over several sessions. | Assign, start |
| **Question** | What an agent needs to know from a person. It stops the work only if it has to. | Comment, blocker |
| **Handover** | The agent says what it did and which points it has checked. A person accepts it or sends it back. | Close, resolve |
| **Session** | One conversation with a coding agent | Chat, thread |

Canceled and Duplicate end an issue at any time.

### What belongs to an issue

<p align="center">
  <img src="docs/media/issue-parts.svg" alt="The issue PAY-17 with its state, priority, lead, assignee, label, relation, points, sub-issues, comments and a question. Around it are its milestone and project, a batch, the run of the agent with its session, the handover and your answer." width="100%">
</p>

| Term | Meaning | Elsewhere |
| --- | --- | --- |
| **Issue** | One piece of work with a number, such as `PAY-17`: a feature, a fix, a question or an idea | Task, ticket, work item |
| **Point** | One thing that must be true before an issue is done, listed under "done when" | Acceptance criterion |
| **Sub-issue** | An issue that is part of another one, its parent. The parent waits until all are closed. | Subtask, child |
| **Batch** | A parent whose sub-issues one agent works through in one go | – |
| **Relation** | Issues block each other, belong together or repeat each other. `trk next` offers nothing that is blocked. | Dependency, link |
| **Label** | A word to sort issues by. A label group holds those of one kind, such as Component. | Tag, custom field |
| **Lead**, **assignee** | The member who answers for an issue, and the one who works on it | Owner, reporter |
| **Milestone** | A goal that several issues reach together, such as a release. In their order, milestones are the schedule. | Release, version, epic |
| **Project** | A goal that needs several milestones, with somebody in charge. Only for teams that pursue several goals at once. | Initiative, epic |

### Around the issues

| Term | Meaning | Elsewhere |
| --- | --- | --- |
| **Tracker** | All issues of a project with their key, such as `PAY`, and the place where they are stored. Most projects have one. | Project, board, workspace |
| **Member** | A person of the team. Agents act in the name of a member. | User, assignee |
| **View**, **queue** | Filters under a name. A queue is the view from which `trk next` takes work in a repository. | Saved filter |

---

trk is available under the [MIT license](LICENSE).
