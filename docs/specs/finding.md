# Finding issues

An agent searches before it files something, so that work is not recorded twice, and to choose what belongs together. One `trk ls` combines words, fields, relations and what is missing. Every condition has to hold.

```sh
trk ls refund currency --all
trk ls "half cent" --in comments,history
trk ls --label api --not label=security --no assignee
```

## Words

| Option | Meaning |
| --- | --- |
| `TEXT...` | Each argument is a word or a phrase, without regard to case. All must occur in the title or description. `--any` asks for one of them. |
| `--in PARTS` | Look in these parts instead: title, description, criteria, comments, notes, questions, links, history, files or `all`. Each issue then shows one passage of about 120 bytes. A former description is part of the history. `files` are those that [runs have changed](budgets.md#changed-files), also under former names, and those that somebody [says to have changed](cli.md#issue-links), which the passage then says. Planned or mentioned files are not among them. With `--all`, `trk ls src/tax.rs --in files --all` names every issue that has touched this file. |
| `--not text=TEXT` | Leave out what mentions the text in title or description |

- An argument that is the name of an issue such as `PAY-17`, its UUID or one of its links finds that issue, wherever else the text occurs. Without `--sort` it comes first.
- A search includes Backlog. If nothing matches but closed issues would, the reply says so: `no issue matches. 1 closed: --all`.
- There is no correction of typing errors and no ranking by meaning. For work that may be the same in other words, use [`--like`](#similar-work). An empty result means that the words do not occur. Linked documents are not opened.

## Fields and relations

| Option | Meaning |
| --- | --- |
| `--not FIELD=VALUE` | Leave out by label, state, priority, assignee, milestone, project, parent or link. Repeat it for more. `none` stands for a missing value. |
| `--has WHAT`, `--no WHAT` | With or without: parent, children, open-children, blockers, blocks, related, duplicates, label, milestone, project, assignee, priority, description, criteria, links, questions, comments, open-discussion. Several must all hold. |
| `--blocked-by ID`, `--blocks ID` | What waits for the issue, and what it waits for |
| `--related ID`, `--under ID` | Related from either side, and everything below it at any depth |

`blockers`, `blocks` and `questions` count what is still open. `--blocked-by` names the stored relation, also after the blocker is finished. An unknown label, member, state, milestone or issue is an error, never an empty or a wider result.

These options narrow a reading. What may be claimed is decided by [`trk next`](selection.md) alone.

## Similar work

`trk ls --like "Export invoices as PDF"` lists what may be about the same, the most similar first, also in Backlog and closed. `trk ls --like 17` compares with an issue. At most five are listed, each with the words that it shares:

```text
PAY-9 Done  Write invoices as PDF files  (pdf, invoices)
```

Words that are rare in this tracker count more, and words with the same beginning are the same, such as *invoices* and *invoicing*. Titles count on both sides, descriptions only as far as they contain what was asked. Filters such as `--state todo` or `--label` narrow the answer. Nothing is sent anywhere.

`trk new` compares each new title without being asked and adds one line if half of both titles is the same, weighted like this: `similar: PAY-9 Done  Write invoices as PDF. If it is the same: trk set 17 --duplicate-of 9`. Otherwise it says nothing. What follows is a decision, and nothing happens without it:

| Decision | Command |
| --- | --- |
| It is the same | `trk set 17 --duplicate-of 9`, which can be [separated again](issues.md#merging-duplicates) |
| It belongs together | `trk set 17 --relates 9`, or with a [name](issues.md#named-relations) |
| Only the information is new | `trk set 17 --duplicate-of 9` and `trk comment 9 "what is new"` |
| Something else | Nothing. The line does not come again. |

## From the other end

A relation is stored on one issue but matters to both. `trk show 51` names the open issues that wait for it, up to ten, and what was closed as its duplicate. `trk ls --under 141 --tree` indents sub-issues below their parents, as far as both match the other options.

With `--json`, `show` and `ls` offer six more fields: `ancestors` from the parent upwards, `children`, `blocks`, `duplicates`, `mentions` and `mentioned_by`. Each entry has the number and the state, for example `"blocks":[{"number":92,"state":"Todo"}]`, also if it is closed. They come from the same snapshot as the rest and count as read by nobody. If damage elsewhere prevents the answer, `show` says so instead of claiming that nobody waits. What would become ready is a question for [`trk impact`](issues.md#claiming).

`mentions` are the issues that description, criteria and comments name, such as `PAY-17`, and `mentioned_by` those that name this one. They are read from the texts each time, so nothing is stored, nothing changes at the other issue, and a mention ends with the words. Code, addresses and paths name nobody, nor does the key of another tracker. A number without an issue appears with the state `null`. Issues that a relation connects already are left out.

## What comes first, and what belongs together

`trk ls --milestone M5 --steps` puts the open issues that match into steps. Step 1 waits for nothing, step 2 for something in step 1, and so on. The steps follow from all open issues: a prerequisite that does not match is named with its state. The parts of a batch wait together, and an ordinary parent waits for its sub-issues. The last line says where to start: the claimable issue with the highest priority, among those the one that most others wait for, then the oldest. It also says if [`trk next`](issues.md#claiming), which knows priority and age only, would take another. A relation holds for the issue that has it: if a parent waits and its parts do not, a line names them with the command that makes them wait, and so does the reply to a [plan](creation.md) with such parents. A step says nothing about claims, so the state stays in each line. With `--json name,title` a program gets `start`, `next` (what a claim would take) and `issues`, each with the chosen fields, its `step` and what it waits for in `after`, with states. The step is `null` for issues that wait for each other.

`trk ls --state todo --together` suggests issues for one session. They name the same file, address or reference such as `LB-42` in description, criteria or links, or one of their earlier runs has changed that file, which the reason then says. An issue also fits together with everything it waits for, directly or through others, if that makes at most five, because one session can do them in order. A part of such a row is not suggested as well. At most five open issues of the tracker name a reference: what many share says nothing about any two. Each suggestion gives the reason, the titles and the complete `trk batch` command. Issues that are claimed, in a batch, waiting for something outside the suggestion or waiting for sub-issues are left out. It is a hint from texts, so read the issues first. No batch is created by itself, and nothing leaves the computer.

## Views

A project keeps a selection under a name in `.trk/config.toml`, or for one machine in `.trk/local.toml`:

```toml
[views]
backend = ["--ready", "--label", "backend"]
my-reviews = ["--state", "review", "--assignee", "me"]
```

`trk ls --view backend` stands for exactly these options, and more can be added. `me` is whoever asks. `trk next --view backend` claims from the same selection, without `--ready`, and refuses a view with options that a claim does not have. A claim selects by labels and milestone, because these say what kind of work it is. A repository can have [one view as its usual queue](selection.md#a-queue-for-each-repository). Priority, words or an assignee are left to people: the order of the queue follows from the priority already, and a claim by words would be a guess. Views are versioned and reviewed with the code. An option or label that no longer exists is an error. A view belongs to the project, not to a person, and has no permissions of its own.

## For a display

`trk ls --session` lists what this agent session has claimed, with the parts of its batches. An issue stays listed after its handover, its question or its acceptance, and leaves the list if it was given back. The clone remembers the claims of a session for 30 days. Without a session ID the option is refused.

`trk ls --offline` answers from the copy in this clone and contacts nobody. The first line says how old the copy is, and with `--json` the field `copy_age` does. Because it is meant for displays, it does not count as reading: an agent that wants to change a description or confirm points still has to read them. The field `stage` says [how far an issue is](cli.md#choosing-an-issue-to-reopen), whatever the project calls its states.

`trk strip` prints what the add-ons for [Claude Code](../../integrations/claude-code/README.md) and [OpenCode](../../integrations/opencode/README.md) draw above the prompt, as JSON: the heading, at most five lines with their stage, what has no line, and the names of the issues in progress. It is about the issues of this session, and with `--view NAME` also about the open ones of a [view](#views). It reads only the copy, and its words are put together here, so that an add-on only draws them and all agents show the same. It is not in the help, because nobody types it.

## Checks

| ID | Check |
| --- | --- |
| CL-41 | Several words, a phrase, alternatives, exclusions and other parts are found in one call, with a bounded passage. Names, UUIDs and exact links find their issue first. An empty search mentions closed matches. |
| CL-42 | Each relation is found from both ends and at any depth, and finished blockers count as finished. A name that does not exist refuses the command. |
| CL-44 | One `show` or `ls` names the issues at the other end with their states, on every backend. A tree lists every match once, also in a damaged family. Damage in another issue does not hide the one asked for. |
| CL-45 | Steps respect every open prerequisite, also through others and outside the selection, and list each match once, also in a loop. Parts that can start although their parent waits are named. The start can be claimed. Nothing changes. |
| CL-47 | One search finds the issues whose runs have changed a file, open or closed, by a part of its path and also under a former name. A file that is only mentioned is not among them. |
| CL-48 | Mentions are found from both ends without changing the other issue. Code, addresses, foreign keys, repetitions, the issue itself and existing relations give none, and a missing number is visible. |
| CL-46 | A suggestion names its reason and a command that works as it stands. Common references, claimed or held up issues and parts of a batch give none. A row of issues waiting for each other is one suggestion. |
| CL-43 | A view gives the same result as its options, for reading and for claiming, also with labels, exclusions and a milestone together. An unknown, malformed or outdated one is refused. |
| CL-60 | A claim says what waits for the issue, a list what an issue waits for, and a claim that finds nothing names up to three issues for each reason, so that nobody has to list them again. |
| CT-01 | After a claim, a handover, a question, a release and an acceptance, `--session` lists the right issues with the right stage. Two sessions in one clone see each their own. |
| CT-02 | `--offline` asks nobody, however old the copy is, and tells its age. |
| CT-05 | The calls of `trk strip` in the add-ons for Claude Code and OpenCode are understood, and they know all of its fields. |
| CL-51 | Similar issues are found in other word forms, in Backlog and closed, with the shared words as the reason. Common words alone give none. A new issue names a striking match once, and neither changes anything. |
