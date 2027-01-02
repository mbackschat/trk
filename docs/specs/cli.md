# CLI

`trk` is the only interface for agents. The output samples are recordings (2026-12-27).

## Commands for agents

| Command | Effect |
| --- | --- |
| `trk next` | Claim the next eligible issue or batch and show it. Add a [label selection](selection.md) for a specialist. `trk next PAY-17` claims a certain one, `trk next 17 18` several related ones together or none, `--take-over` one whose agent session in this clone has ended. `trk next 17 18 19 --take-over` resumes several in one change without printing them, or none. |
| `trk show PAY-17` | What is needed to start or resume. In the session holding the claim include every unread comment on the issue and each fully displayed part, even if they exceed the usual two. `--comments`, `--notes` and `--history` add the full lists. `--as-plan` prints a [plan to copy it](creation.md#copy-existing-issues). |
| `trk note PAY-17 "text"` | Add a note. `--plan` sets the checklist, one item per line or per option, `--tick 1,2` ticks items, `--next "text"` sets the next step, `--met 1,2` marks criteria as met. They can be combined in one call. [Confirm a checkpoint](#confirming-progress-before-handoff) before changing machines. |
| `trk finish PAY-17 "summary"` | Hand the work over. It checks the criteria and the sub-issues and moves the issue. It runs no script and pushes no code: whoever works there does that. `--met 1,2` marks criteria as met in the same call. `--pr URL` stores the address of the pull request. `--next` [claims the next issue](#hand-over-and-go-on) or, as `--next PAY-23`, a certain one in the same push. |
| `trk stuck PAY-17 "reason"` | Stop and name the decision or access that is needed. With `--until 8h` it [waits only for that time](states.md#decide-about-incoming-work) |
| `trk ask PAY-17 "question"` | [Ask for a decision](#questions-and-answers) while continuing work. `--blocking` stops that work. |
| `trk questions [ID]` | Find outstanding decisions. `--all` includes previous answers, `--review` the [documents](decisions.md) from answers. |
| `trk new "title"` | Create an issue. Options: `--description`, `--criterion "text"` (repeatable), `--priority`, `--label`, `--parent`, `--children 3,4` for existing issues that become its sub-issues, `--blocks`, `--blocked-by`, `--state`. Starts in Backlog, so an agent's follow-up ideas are not started without a person's decision. With `--claim` whoever creates it begins at once: Todo and the claim come in the same push, or nothing is created ([CL-82](#checks)). |
| `trk create-many FILE` | [Create a linked plan](creation.md) atomically. Use `-` for standard input. For large diagnostics, use `--all-errors` to remove the byte limit. Reuse the key on retry. |
| `trk triage` | Send incoming work where the [rules of the project](triage.md) in `.trk/triage.toml` say, in one change. `--check` only explains it, `--json` is for programs. |
| `trk set-many FILE` | [Different edits](edits.md) of several issues in one change, or none. Use `-` for standard input. |

## Confirming progress before handoff

A normal `trk note` saves progress locally. Most work needs nothing else. Use a checkpoint when another clone must be able to read progress before the next change, for example before changing machines. These commands do not end a claim. They never stage or push project files.

| Command | Scope and example reply without news |
| --- | --- |
| `trk note 17 "reproduced" --next "test USD" --flush` | Save locally and confirm this note with the earlier waiting notes of its run, including batch parts. `PAY-17 noted, confirmed` |
| `trk flush` | Confirm all notes already waiting for the active tracker in this clone. `3 confirmed` |
| `trk flush` with nothing pending | `No pending notes` without Git or a backend request. This says nothing about incoming changes. |
| `trk ls --fresh` | Read current shared data. This does not deliver notes. |

Confirmation means the [backend accepted the selected work](storage.md#delivery-evidence). A note added after the selection waits for a later delivery. A skipped effect is named with the issue, for example `PAY-17 saved as comment, marks skipped`. Ratios come from the stored result. New comments and decisions can follow. A fallback does not echo the note as news.

| Exit | Meaning and recovery |
| --- | --- |
| 0 | All selected notes were confirmed, including any preserved as comments, or none waited. Another flush now makes a new selection. |
| 1 | Refused. Check whether a new note was saved. Preserve the clone, correct the reported problem and retry. A flush cannot recreate input that was never saved. |
| 2 | Usage error. No enqueue or publication. |
| 3 | Unreachable or outcome unknown. After local save, expect `Saved locally. Delivery unconfirmed. Repeat this command`. Repeat the original command in the same checkout with the same member, agent and input. A standalone flush cannot stand in for the reply to a run checkpoint. |

A lost terminal or relay reply retains the original selection across newer notes, automatic delivery, takeover and restart. Recover it in the [retry window](#success-failure-and-repeating). A later standalone flush cannot silently consume a different operation's missing receipt. Keep the private queue intact if provenance or delivery is uncertain. An empty flush still costs a tool call. Do not poll.

## Commands for people

| Command | Effect |
| --- | --- |
| `trk ls` | List issues. Default: everything open except Backlog, whose size it names. `trk ls "text"` searches Backlog too, `--all` also closed issues. Filters by state, priority, assignee, label, milestone, parent and [exact reference](#issue-links), and by [words, relations, exclusions and views](finding.md). `--priority high` matches exactly. Repeat the flag or separate priorities with commas for alternatives. Other filters must also match. Names and 0–4 follow [issue priorities](issues.md#fields). `--waiting` lists what needs a person, `--ready` what an agent could claim now, in that order. A [label selection](selection.md) applies to that same claim. `--since 7d` lists only what changed in that period, with `--all` also what was closed. |
| `trk status` | Show all state and milestone totals, open or closed, plus current readiness, blocked work and queues for people. |
| `trk mine`, `trk follow PAY-17` | [What concerns you](mine.md), in order, with what is new in issues you follow. The list is private. |
| `trk status --problems` | [What needs somebody today](#what-needs-somebody) and why, by kind and person. Filters by label, milestone, project and assignee |
| `trk ls --steps`, `trk ls --together` | [The order the dependencies allow, and issues that fit into one session](finding.md#what-comes-first-and-what-belongs-together) |
| `trk impact PAY-17` | Explain readiness and show open blocker relationships and newly eligible work if PAY-17 reached Done. |
| `trk set PAY-17 …` | Change any field or relation, including `--state`. Add or remove [labels](labels.md#assign-labels) with `--label` or `--not-label`. Use `--labels` alone for a complete replacement. With several IDs all of them change or none. `--met`, `--not-met` and `--not-criterion` correct single "done when" points. |
| `trk edit PAY-17` | Change the texts, see [editing](#editing-texts) |
| `trk comment PAY-17 "text"` | Add a comment. With `PAY-17/C3` [reply, correct or settle](discussions.md) |
| `trk answer PAY-17 "text"` | Add a comment and return the issue to Todo, in one step |
| `trk answer PAY-17 --question Q1 "text"` | [Answer one question](#questions-and-answers). Use `--revise VERSION` to replace the current decision, `--decision FILE` to [propose it for the project](decisions.md). |
| `trk batch "title" PAY-41 PAY-42` | Create a batch from existing issues |
| `trk milestone` | List open [milestones](issues.md#milestones) with their progress, with `--steps` as a schedule with their issues. `--state closed` lists the closed ones and `--all` both. A milestone whose issues are all finished stays open until somebody closes it. `trk milestone "title"` creates one, `trk milestone M1` shows it with its open issues, and options change, date, order, [propose its end, close](issues.md#the-end-of-a-milestone), [archive or remove](issues.md#milestones) it. |
| `trk project` | List open [projects](projects.md), which are goals of several milestones, with progress, the person in charge and the date. `trk project NAME` says how one stands and what holds it up. |
| `trk points` | List or change the [points that every issue has to meet](issues.md#common-points) |
| `trk relation` | List or define [names for relations](issues.md#named-relations) such as *implements* |
| `trk files 17` | List, get, remove or restore the [files of an issue](issues.md#attachments). `--attach PATH` on `new`, `set`, `comment` and `finish` adds them. |
| `trk commits 17`, `trk commits v1.2..HEAD` | [Commits that name an issue](commits.md), or the issues that commits name |
| `trk changelog M5` | [Release notes](commits.md#release-notes) from a milestone or a range of commits |
| `trk sprint` | How the current [sprint](sprints.md) stands, or `next`, `previous` and `S4`. Plan sprints with `--start DATE --weeks 2`. `trk set 17 --sprint current` puts an issue into one. |
| `trk repeat` | List, begin, change or end [issues that come again](creation.md#issues-that-come-again), and create what is due |
| `trk template` | List, show, define or remove [forms for new issues](creation.md#templates) |
| `trk label [NAME …]` | Define or list [project labels](labels.md). `--group NAME [--mode multi\|single]` puts the values into a label group. `--rename`, `--description`, `--archive`, `--merge-into` and `--delete` [change what is there](labels.md#change-the-vocabulary). `--json` returns all label groups, rules and free values. |
| `trk undo ID...` | [Take back](issues.md#taking-a-change-back) your last change of each issue |
| `trk release PAY-17` | Take an issue away from its run and return it to Todo |
| `trk stats` | [Figures](budgets.md#figures) on finished work, for a period and by member, agent, label, milestone, week or batch |
| `trk init`, `trk use`, `trk move` | Create, choose or move a [tracker](trackers.md) |
| `trk guide [TOPIC]` | Read [offline guides](#offline-guides). Use `--sections` to list section IDs and `--section ID` to read one. |
| `trk finish-state [STATE]` | Show or decide whether [finished work](issues.md#states) is reviewed |
| `trk settings` | Show or decide [what holds for the whole tracker](#settings-of-a-tracker) |
| `trk serve` | Share trackers with a team, see [server backend](server-backend.md) |
| `trk doctor` | Find and [repair](repair.md) data that somebody broke without `trk` |
| `trk import FILE [--check]` | [Keep source numbers](trackers.md#import). Count new and previously imported issues and milestones separately. A missing or ambiguous number requires evidence before reuse. |
| `trk upgrade [--details] [--json]` | [Preview compatibility](trackers.md#checking-an-upgrade) at one revision. Exit 0 means the check ran. Inspect the count of blockers before proceeding. |
| `trk upgrade --map FILE [--details] [--json]` | [Preview an explicit label mapping](trackers.md#classifying-an-existing-tracker). A clean preview returns an approval token. Use the same input with `--apply TOKEN --backup FILE` for the one approved change or its retry. |
| `trk compact` | Clean up the storage, see [git backend](git-backend.md#growth). Says so when the backend does not need it. |

Agents working with a person may use these too. The split decides what the short help and the agent instructions mention.

## Instructions for agents

What an agent reads to find its way costs tokens in every session, so each text covers what its reader needs and no more ([evidence](../research/agent-orientation.md)):

| Text | Read | Contains |
| --- | --- | --- |
| [Instructions for the project](../../src/cli/guide-agents.md), printed by `trk init` for `CLAUDE.md` or `AGENTS.md` | In every session | The common cases, so that nothing else has to be read, and where something belongs: work in an issue, a choice for one issue in a [question](issues.md#questions-and-decisions), knowledge in a guide, a rule for later work in a [decision document](decisions.md) |
| [`trk --help`](../../src/cli/help.txt) | When the instructions are missing or do not cover the case | The usual way as an example, then all commands by purpose |
| Replies and errors | When the case arises | What to do next, such as how to finish a batch, or that a planned issue has no "done when" point yet |
| [`trk guide plans --section good-issues`](../guides/plans.md#good-issues) | Before creating several issues | What is worth an issue, its size and what a good point is |
| `trk <command> --help` | Rarely | All options |

`trk guide agents` prints the first of them again at any time. In a repository with a [queue](selection.md#a-queue-for-each-repository) or with several trackers in `.trk/config.toml` it adds a line for each, because there `trk next` gives only a part of the work. What somebody has set only for themselves is left out. `trk guide agents --check CLAUDE.md` says whether the copy in a file is current (exit 0), of an earlier version, or changed and in which lines (exit 1). If the file only includes another one, as with `@./AGENTS.md`, that one is checked. `trk` writes to no instruction file, because it belongs to the project. A long text would cost tokens in every session. A skill would need an entry in every session and one more call, while a reply comes at the right moment. Whether the advice makes issues better is unproven until a [trial with real agents](../agent-tests.md).

The usual way takes two calls, `trk next` and `trk finish`. More calls cost more than longer replies, because the agent's whole context is read again for each.

### Hand over and go on

`trk finish 17 "summary" --met 1,2 --next` hands the work over and claims the next issue in one change, so a queue of ten issues takes 11 calls and pushes instead of 20. The reply shows the new state and then the claimed issue, as `trk next` does. `--next 23` claims that issue instead, as `trk next 23` does, for whoever knows already what comes next.

- **Same selection.** It takes what the [queue of the repository](selection.md#a-queue-for-each-repository) and the labels of the finished claim allow. If the finished issue frees another one, that one can be claimed at once.
- **The handover counts more.** If nothing is ready or the claim is refused, also of a certain issue, the finished work is stored all the same, and the reply says why no issue was claimed. A refused handover claims nothing.
- **Repeating.** After a lost reply the same command shows the same claim. Once the reply has arrived, a repetition claims nothing further.
- **Whole claims only.** A part of a batch ends no claim, so `--next` belongs to the handover of the batch.

## Offline guides

`trk guide` lists the topics in this binary and one example. `trk guide TOPIC` returns that guide as Markdown. `--sections` lists the section IDs in order. `--section ID` returns just that section, from its level-two heading through any subsections. Form each ID by lowercasing the heading, removing punctuation other than hyphens and underscores and changing spaces to hyphens. Ignore fenced examples and indented code. Keep IDs distinct and stable when editing a guide.

Use `trk guide plans --section retry` to recover a lost creation reply, `trk guide cookbook --section docker` to set up a container, and `trk guide trackers` to separate team and personal work. The [manual](../man/trk.1) and command help point directly to the applicable topic. Keep common agent instructions and recovery actions usable on their own.

Guides are local even in a worker directory. Except for the lines for agents, they read no project settings. They read no tracker, refresh no files and need no installation of a separate documentation package. A wrong topic or ID exits 2 and lists valid choices. Require a topic for either selector and reject using both together.

## Output

1. **Compact text by default.** One issue per line, no colors, tables or decoration. Only [a person at a terminal](#for-a-person-at-a-terminal) gets one issue and the help of a command in a layout of their own. `--json` prints JSON limited to the named fields: `--json number,state`.
2. **Names, never UUIDs.** States, labels and members match without regard to case. `17` and `pay-17` mean `PAY-17`.
3. **A change prints one line with the resulting state**, so no second read is needed.
4. **An error names the fix**: the valid states, who holds the issue, or the command to run next. It never sends the agent to the help. Common words of other tools work too, such as `list`, `create` and `done`. Where it is printed: [pipes and scripts](#pipes-and-scripts).
5. **Nothing is cut silently.** A shortened list says how many entries are missing and how to get them, in the output itself. `--json` cannot say that, so it refuses instead.
6. **Long text comes from standard input (`-`) or from a file (`--file PATH`)**, so Markdown needs no escaping. A file also works where an agent's sandbox does not allow pipes.
7. **`trk -h` fits in 20 lines, `trk --help` in 2.7 KB and 80 columns.** Both list the commands by purpose, each name in the first column and its meaning in the second. Agents open the long one. Hints are conditional ("if tests need a browser, …"), because agents follow unconditional ones even when they do not apply.
8. **Notices ride along.** News for the current run, such as a new comment or a lost claim, is added to the reply to its next command. The agent never needs to poll.

```text
$ trk next
PAY-1 In Progress High anna  Refund lacks currency
The receipt omits the currency on refunds.
done when: [ ]1 refund receipts show the currency  [ ]2 a test covers EUR and JPY

$ trk note 1 "reproduced with EUR refund" --plan "reproduce" --plan "fix formatter" --tick 1 --next "formatter ignores currency"
PAY-1 plan 1/2

$ trk finish 1 "Refund receipts show the currency"
error: PAY-1 is not done: 1 refund receipts show the currency; 2 a test covers EUR and JPY. Once verified, retry with --met 1,2. Otherwise use trk stuck PAY-1 "reason"

$ trk finish 1 "Refund receipts show the currency" --met 1,2
PAY-1 Review

$ trk next
nothing is ready: 1 waiting for a person (trk ls --waiting)
```

The [overview and dependency rules](issues.md#claiming) use one snapshot per command. Both `status` and `impact ID` accept `--fresh` and `--json`. Text uses the configured state names, omits zero state counts and keeps empty milestones at 0/0. Status JSON includes `tracker`, `member`, `total`, `ready`, `blocked`, `waiting`, all configured `states` with key, name and count, and `milestones` with name, title, state, done and issues. Milestone state is `open` or `closed` even when all its issues are done. No issue body is needed.

For example, `trk impact 1` can show that PAY-2 and PAY-3 directly depend on PAY-1 but only PAY-2 becomes ready because PAY-3 also needs PAY-6. JSON gives `name`, `ready`, optional `reason` and issue numbers in `blocked_by`, `blocks`, `downstream` and `unlocks`. For a batch, optional `part_blockers` lists all distinct open prerequisites outside its planned work, separately from the wrapper's direct blockers. Downstream includes direct dependents. Text lists indirect work separately. The default `--limit 50` applies per list. Text signals omissions with totals. JSON refuses truncation and gives the required limit.

`trk show 8 3 12` selects an exact set in input order. Spaces and commas separate numbers or qualified names in the active tracker. The command includes Backlog and closed issues. Resolve the whole selection from one snapshot. Refresh once when a requested ID is absent locally, even on a recent copy. `--fresh` always refreshes. Invalid names and repeated numbers (including `8 PAY-8`) are usage errors. Unavailable issues and foreign trackers refuse the request. An error never includes a successful subset or falls back to a list.

One ID retains the full issue and `--json` object. With multiple IDs, text defaults to one line each. `--comments`, `--notes` and `--history` add only the requested lists. `--versions` gives earlier descriptions. `--markdown` gives the selected documents without expanding children. `--json number,criteria` gives an array of projected objects. Only delivered requirements and claims count as seen. A rejected selection or lost reply cannot acknowledge an unseen edit. If a reply for one of the selected issues is still in flight to this session, wait for that reply before repeating an overlapping read. After an interrupted local confirmation, reread the affected issue or milestone before relying on its contents.

### Issue links

`trk ls --count` counts every match by state, whatever `--limit` says: `55: 54 Todo, 1 In Progress (5 more in Backlog: --state backlog)`. `--state open` chooses all that are not closed, with Backlog, and `--state closed` the others. `--state all` is the same as `--all`. A state of the project with such a name keeps its own meaning.

`--sort FIELD` orders by [manual](issues.md#an-order-by-hand), number, title, state, priority, created, updated, closed, assignee or milestone, and `:desc` reverses it. Issues without a value come last both ways, and equal ones follow their numbers. Without it the order stays: workflow state, then the most recently closed, priority and age. `--ready` and `--waiting` keep their own order.

`--after start` reads a selection in pages of `--limit`. Each page names the cursor of the next one, or its end: `(1–50 of 130, next: --after 50-3f9a1c0b2d4e5f60)`. `--before CURSOR` goes back. With `--json` the page is `{"total":130,"previous":null,"next":"50-3f9a1c0b2d4e5f60","issues":[…]}`, and `next` is null at the end. A cursor stands for the options and the exact issues before it. Changes behind it appear on the pages to come. A change among the issues already read, or other options, is refused, because going on could repeat or miss one. For a long walk `--sort number --all` never moves an issue. Without a cursor, JSON still refuses an incomplete list. Pages are for reading. A bulk change names its issues itself.

`trk new` and `trk set` accept repeated `--link REF` values. A reference can be a URL, a project path with a fragment or an external ID such as one from Jira. `--link "[Design](docs/a b.md#totals)"` gives it a title, as in Markdown, and the same reference with another title renames it. `trk set ID --not-link REF` removes one by reference or title, also together with `--link` for its replacement, and says so if there was none. A path means the file as it is now. `docs/a.md@1f3c9d2` means that version. `trk doctor` names the files that open issues refer to and this checkout does not have, with the command that corrects one.

`trk set ID --changed PATH,PATH` notes files that somebody says they have changed. It is stored with the author as a link of the kind `changed` and never mixed with what [runs were seen to change](budgets.md#changed-files). A planned file is an ordinary `--link`. `trk new "title" --from-comment PAY-3/2` quotes the second comment of an issue as the description, with its name, author and date, and relates the two issues, or makes a sub-issue with `--parent PAY-3`. [One comment makes one issue](discussions.md).

Read the stored values with `trk show ID --json links`. Find every issue with a reference using `trk ls --all --link REF`. Match the complete stored value in any link kind including a pull request, preserving case, punctuation and fragments. Refuse an empty or whitespace-only query. Never fetch the address. Return an issue once even if two kinds match. Apply all ordinary filters and visibility rules before the result limit. Text search still checks the title and description.

### Choosing an issue to reopen

`trk ls --state in-progress --assignee me --brief` shows one row per match. Keep the usual selection, order, freshness, limit, omitted counts and empty result. Choose one of `--brief`, `--json` and `--markdown`. Ordinary replies are unchanged. Example with two confirmed points out of three, one unanswered question and a confirmed next step.

```text
17 2026-12-29T13:00:00Z 2/3 1 open Repair receipt export → check EUR
```

Show the issue number, shared update time, confirmed met/total (0/0 for no criteria), unanswered count, title and confirmed next step when nonempty. Use one line. Limit title and next step to 96 UTF-8 bytes apiece including an ellipsis for omissions, preserving character boundaries. Normalize whitespace and quote a preview as a JSON string when a literal arrow, a space followed by an opening parenthesis, a leading quote or a control character could imitate the row syntax. Count quotes and escapes in the same limit. Mark a blocking question, a new or revised decision for this reader, relevant locally pending notes (including pending-only next steps) and batch or part identity. Do not mix local marks into confirmed counts. Pending text is available through `trk show ID`. A part has its own row if selected. No double-counting or synthetic parent progress.

The additional fields for `ls --json` are integer `met_count`, `criterion_count`, `open_questions`, `blocking_questions`, `unread_decisions` and `pending_notes` and string `next_step` (confirmed, empty when absent). `stage` says how far an issue is, whatever the project calls its states: `open`, `working`, `asked` for a person's answer, or `finished`, which is handed over or closed. `copy_age` is the age of the local copy in seconds. `milestone_progress` has `name`, `title`, `done` and `issues` of its [milestone](issues.md#milestones), or is null. These projections do not acknowledge hidden content. Only a requested complete field follows the ordinary read rules. Scope local information to the authorized run when restricted. Report an unreadable local queue instead of implying it is empty. A summary cannot grant a claim or clear a blocking decision.

## Pipes and scripts

An agent can combine `trk` with `jq`, `xargs` or `grep` in a single tool call. Count actual calls and model-visible tokens under the [budget rules](budgets.md#design-and-review). See [trk in scripts](../scripts.md) for examples.

1. A reply goes to standard output, and nothing else goes there with `--json`.
2. An error goes to standard output, because agents often drop standard error. If the two lead to different places, as in `trk ls | grep`, it goes to both, so that nobody takes a failure for an empty result. With `--json` it goes to standard error only, so that no program takes it for data.
3. Every failure has an [exit code](#success-failure-and-repeating) other than 0.
4. `--json` always contains every field that was asked for: empty lists as `[]`, an empty description as `""`, other missing values as `null`.
5. Ordinary text rows begin with the issue name and state. A [brief row](#choosing-an-issue-to-reopen) begins with the number and update time. A line in parentheses is a remark, so scripts that count use `--json`.
6. Standard input is read only when `-` asks for it, so `trk` can stand in a `while read` loop.

## Questions and answers

| Command | Result |
| --- | --- |
| `trk ask 17 "Which time zone?"` | Add an advisory question. Add `--blocking` if work cannot proceed. The reply includes its permanent reference and any change of state. Repeat after a lost reply, even for a part that the blocking question removed from a batch. |
| `trk questions [17] [--json]` | Unanswered questions, across the tracker by default. Each entry names its issue, question, kind and author, and shows the question text. Add `--all` for answer history or `--fresh` to force a [refresh](storage.md#freshness-of-reads). |
| `trk answer 17 --question Q2 "UTC"` | Answer one request. To change the first answer, use `--revise 1` with the new text. A stale revision shows the current decision and version. An invalid question number shows a valid form. A missing version directs the caller to a fresh projection of the questions. Without `--question`, this remains the issue-wide command to send work back. |
| `trk ask 17 "Which currency?" --told "EUR only"`, `trk answer 17/Q2 "UTC" --told` | An agent records [what a person said](issues.md#questions-and-decisions) in the conversation. The reply says who can confirm it: `PAY-17/Q3 answered v1 for anna to confirm. In Progress`. The person uses `trk answer 17/Q3 --confirm 1`. |
| `trk show 17 --json questions` | All [questions and decisions](issues.md#questions-and-decisions) on one issue. Each question includes its ID and each answer its version. No internal retry data. |

A JSON queue entry includes the qualified issue, the local question ID, `blocking`, `text`, `by`, `at` and an `answers` array. The same issue projection omits the redundant issue key. An answer includes its integer `version`, `text`, `by` and `at`.

Use `--file FILE` or `-` for longer text as with comments. A version is a positive integer. An ordinary issue-wide answer cannot satisfy a numbered request. Only an explicit answer revision can replace the current decision. A lost reply to a submission can be recovered with the same arguments in the same clone, even after a later answer or a new claim.

A normal claim and a full issue read show open questions and the latest answer for each resolved one. A batch claim also supplies decisions from reviewed parts. Progress replies include decisions newly known here, using the ordinary local copy. Recording a note does not force a network refresh. A handover always checks the revision it changes. Record delivery to that session only after printing the question and its current answer. A pending-only list, an omitted field or an interrupted reply cannot acknowledge it. When a handover has missed a decision on the claim, any named part or a reviewed part included by finishing the batch, return the relevant question and answer with its author and version. No submitted mark or handover takes effect. Check the decision and repeat the handover. This also applies if a competing write causes a retry. Replaying a confirmed handover does not undo later answers.

## Editing texts

Changing one sentence must not cost sending the whole description, and nobody should have to edit JSON.

**A passage:** `trk edit PAY-17 --old "EUR only" --new "EUR and USD"` works like the edit tools agents have for files. It is applied to the newest stored text, so changes in other places do not get into its way. The passage has to be there exactly once. If it is not, the refusal shows the text as it is now. With `--new -`, the last line break of standard input is dropped unless the passage ends with one too.

**A "done when" point by its number:** the number counts in the list that this session has seen last. At a terminal without a session ID, read history belongs to the member. A terminal read from an older client with a shared key invalidates the member-specific order for that issue. If somebody has removed the point or this session has never received a list, the refusal returns the current order so you can check and retry. A lost delivery acknowledgment can require a fresh `trk show ID`.

A refused handover saves none of the marks submitted with it. The correction lists what still needs verification and gives all numbers to submit together once checked, excluding marks already saved. When the numbering changed, use the order in the delivered correction. For a multi-issue handover, record the missing evidence on the named part with `trk note` before retrying.

**The whole issue by hand:** `trk edit PAY-17` opens it in `$VISUAL`, `$EDITOR` or the editor git uses. `--editor "bbedit -w"` names another one, for people only.

```markdown
---
title: Refund receipts omit the currency
state: Todo
priority: High
assignee:
labels: billing, receipts
milestone: M1
part of:
blocked by: PAY-3
related to:
---

Payment receipts show it, refund receipts do not.

## Done when

- [ ] refund receipts show the currency
```

1. Fields have fixed names. An empty value clears a field, and a missing line leaves it alone. Comments, notes, runs and history are not in the text, because they are not to be rewritten.
2. Only what differs from the text at the start is a change, and the usual rules apply to it. Everything is stored together or not at all.
3. If somebody else changed one of the same fields in the meantime, the command is refused. Independent tags and relations merge. Two different changes to the same [exclusive label group](labels.md#concurrent-choices) require a decision.
4. Whenever something could not be stored, the text is kept. The next `trk edit PAY-17` repeats its changes on the state of then. Combine independent labels, relations and "done when" points. A `# Resolve` line keeps a disputed label choice visible until the writer removes the line. If both changed another field, a line names the other value. If both changed the description in different places, with an unchanged line between them, the text opens with both changes. Otherwise both versions are in it between markers, and it can be stored only once they are gone. `--discard` forgets a kept text. An editor that ends at once may still have its window open, so that text is kept too. An issue can be open in one editor per clone.
5. Without a terminal there is an editor only with `--editor`, and when called by an agent there is none at all: `trk` may run outside the agent's sandbox, and an editor can be any program. The refusal names the commands for that case.

A saved draft keeps its author and original issue. Recover a submitted edit before combining it with newer changes. If a previous reply was lost, report the confirmed result without reopening the editor. An uncommitted draft still needs the person to approve it. The draft keeps its command identity for as long as it remains submitted, even past the ordinary one-day retry window. Confirm against a fresh revision before applying today's validation. A missing receipt cannot rule out a late proposal at that revision. Keep the original input until the outcome is known. A refresh interrupted between saving the base and text retains a complete pair. If the pair is damaged or incomplete, preserve the files for recovery. Drafts created before the author was recorded have no member evidence.

**What an option does to what is there:**

| Part | Replace | Add | Clear | Leave out |
| --- | --- | --- | --- | --- |
| Description | `set --description`, a passage with `edit --old --new` | `edit --old "last words" --new "last words, more"` | `set --description ""` | stays |
| Done when | `set --criteria`, one with `set --not-criterion 2 --criterion "text"` | `set --criterion` | `set --criteria ""` | stays |
| Plan | `note --plan`, also marks `--tick` | – | – | stays |
| Next step | `note --next` | – | `note --next ""` | stays |
| Notes | – | `note "text"` | – | stay |
| Comments | [`comment ID/Cn --edit`](discussions.md) by the author | `comment` | – | stay |
| Summary of a handover | – | `finish`, once per handover | – | is required |

Texts are kept as Markdown and never converted. Only empty space around a comment, a note or a description is dropped. A checkbox in a text is only text: the points under "done when" are marked with `--met`.

**Earlier descriptions:** the history keeps every replaced description. `trk show PAY-17 --versions` prints them with numbers, and `trk edit PAY-17 --restore 1` brings one back, which is a change like any other.

#### What needs somebody

`trk status --problems` looks at all open issues outside Backlog and prints only those with a reason, sorted by it and longest first: overdue, [waiting for a person](mine.md#what-waits-for-a-person) in an order of its own, with questions and proposed documents, claims that are past their deadline or have stored nothing for `--for 7d` (saying if there is no plan or note for a successor), issues blocked by others (saying if nobody has planned the other or it does not exist), issues that go on although a prerequisite was canceled, work in progress without an assignee, and planned issues without "done when" points. The first line counts each issue once. The last lines count these issues by milestone and label, and say who has how much in progress and in review. `--json` has `looked_at`, `issues`, `findings`, `milestones`, `labels` and `people`. Figures about the past are in `trk stats`.

#### Settings of a tracker

`trk settings` shows them, and only a person changes them, because they hold for everybody. The [screen](screen.md#settings-of-the-project) has them in one list, with the states, labels and common points.

| Option | Decides |
| --- | --- |
| `--close-parents BOOL`, `--close-children BOOL` | Whether parents and sub-issues [close each other](issues.md#closing-a-family) |
| `--estimates SCALE`, `--larger-estimates BOOL`, `--zero-estimates BOOL` | Which [estimates](issues.md#estimates-and-due-dates) are valid |
| `--exceptions BOOL` | Whether a person can accept work with [open points](issues.md#fields), with `--despite` and a reason. On by default. |
| `--told-answers BOOL` | Whether an agent can record [what a person said](issues.md#questions-and-decisions) to a question that stops the work. On by default. |
| `--time-zone ZONE` | When a day ends for due dates |
| `--milestones-in-order BOOL` | Whether `trk next` follows the [order of the milestones](issues.md#milestones). Off by default. |
| `--priorities-in-order BOOL` | Whether `trk next` follows [an order by hand](issues.md#an-order-by-hand) within a priority. Off by default. |
| `--add-member NAMES`, `--remove-member NAMES` | Who [can be named](issues.md#claiming) without having written anything |

Where finished work goes is decided with [`trk finish-state`](issues.md#states).

## For a person at a terminal

`trk show 17` has two forms. An agent pays for each heading, so it gets the compact text: the first line is number, state, priority, assignee and title, and short words such as `done when:`, `new comments`, `description` and `blocked by` say what follows. Fields by name are in `--json title,criteria`, and a wrong name lists all of them. A person at a terminal gets the whole issue with a heading for each part: what is known about it, the description, the points, the plan, the notes, relations and sub-issues with their titles, questions, and the comments from the oldest to the newest. Each heading ends with a colon, so that it stays one in a copied text without colors. The same form serves everything that describes one thing: `next`, `milestone M1`, `project NAME`, `sprint`, `questions`, `show 17/C3`, `draft D1`, `template NAME` and `impact`. Lists keep one line for each issue. Nothing should read this form with a program, because a description can contain the same words. Lines break at the width of the terminal, at most 100 characters. Control characters in texts are left out. `NO_COLOR` switches the colors off, and a terminal without such signs gets plain text.

The help of a command follows the same rule. A person gets broken lines, and for commands with more than 13 options these in sections. An agent or a pipe gets one line for each option. The sections were suggested by the help of [Backlog.md](https://github.com/MrLesk/Backlog.md).

A person is whoever types and reads at a terminal without a [known agent](#instructions-for-agents) having started the command. `trk show 17 | less` therefore gives the compact text, and `--markdown` the long form anywhere.

A person reads each time of day in the local time of the computer, or of the zone that `TZ` names, without a Z at its end: `2027-01-01 14:05`. Each instant has the offset that held then, also across a change of the clocks. This holds for replies and for `trk tui`. Without an offset `(UTC)` follows, as in `2027-01-01 13:05 (UTC)`: in a zone that has none at that time, and where the system does not know the zone and takes UTC instead. Markdown, HTML and the pages of an export are read by people anywhere, so they have this form always. Everything else stays in UTC with a Z, also when a person asks for it: what an agent or a pipe reads, `--json`, `--brief`, CSV and stored text.

A day that a person types at a terminal or in `trk tui`, as in `--since 2027-01-31` or `--snooze 2027-01-31`, begins at their local midnight. From an agent, a pipe or a file it begins at 00:00 UTC. A time that is typed keeps the Z at its end, and dates without a time, such as a due date, stay as they are.

## Markdown for people

`trk show PAY-17 --markdown` prints the whole issue as a document, with all comments and notes, and with `--history` also every change. `trk ls --markdown` and `trk stats --markdown` print tables. All work with the other options and can be written to a file with `> file.md`. The output is much longer than the usual one, so neither replies nor instructions for agents mention it.

Texts of issues come from anybody and must not change the document around them: headings in a description move below its own heading, code blocks and HTML comments left open are closed, comments are quoted, and `<` and `|` in titles are escaped.

## Issues as files

Commands that open the local copy bring `.trk/issues/` up to date with the local copy, after it has replied: open issues as `PAY-17-refund-receipts-show-the-currency.md`, closed ones in `closed/`, in folders of 100 such as `closed/0200-0299/`, and `milestones.md`. They look like the [files of the git backend](git-backend.md#an-issue-as-a-file), whichever backend is used.

- They are for reading and searching. They are read-only, `trk` never reads them, and deleting the folder loses nothing: the next command writes it again. Issues change through `trk edit`.
- Your own files in that folder are left alone. If you change one of ours, `trk` keeps your version as `….changed.md` before it writes a new one.
- They show the tracker that `trk use` has chosen, also while a single command uses another one through `TRK_TRACKER`.
- They are as old as the local copy. Any command that syncs brings them up to date.
- Git ignores the folder, and so do the search tools of agents, which would otherwise find every issue twice.
- `issue_files = false` in `.trk/local.toml` or `.trk/config.toml` switches them off and removes them, and `issue_files = "open"` leaves out the closed ones. Linked git worktrees have none, the main one has them.

## Success, failure and repeating

| Exit code | Meaning |
| --- | --- |
| 0 | Done. The change is stored as [storage](storage.md#confirmed-and-pending) defines. |
| 1 | Refused by a rule. Follow the diagnostic before retrying. |
| 2 | Wrong usage |
| 3 | The tracker could not be reached, or the outcome is unknown. Repeating is safe. |

Every command can be repeated safely, also after an agent's time limit has killed it. Claims, finishing and state changes have the same result when repeated. If a part of a batch was handed over and has come back from review, repeating the same `trk finish` is refused and prints what the reviewer said; a new summary finishes it. A repeated note or comment with the same text directly after the first is stored once.

A handover is conditional on the descriptions delivered to that session for the claim and every named part. A session that never read a description can accept only an empty one. After interruption of a reply with different text, even a deletion needs confirmation. Reading just runs or criteria cannot supply it. A stale finish returns all changed descriptions, including removals, and any unseen checklists with saved marks. It leaves state, comments and criteria untouched. After interrupted delivery, a numbered note can also restore the missing description when it corrects the checklist. A plain note needs no prior read. Reassess and repeat `finish` with the corrected summary and evidence. A new comment alone is advisory. A claim that returns only selected fields leaves omitted comments unread. The next update reports them without repeating the claimed issue as a new batch part. A retry of an already stored handover preserves later review decisions. The rules run on the state being changed, including after a competing write.

When two criteria have the same [normalized text](issues.md#criteria), inspect the positions in the refusal. A person can use `trk set PAY-17 --criteria -` with one distinct point per input line, then mark verified points. This correction replaces the full list.

Only selected JSON fields count as shown. Refusals carry the exact text and criterion order from the decision that produced the reply, including when a queued note must be shared before printing. A plan diagnostic cannot acknowledge criteria. If a number lies outside the last delivered order, verify the newly numbered text in the correction before trying again. A closed output pipe cannot turn a lost read or conflict into consent to overwrite a newer description. An edit or creation can acknowledge a value the caller supplied. A one-line receipt for a matching milestone title cannot acknowledge a description that the caller did not supply.

A [creation plan](creation.md#recover-a-lost-reply) carries its own key and can be replayed across clones, even after compaction.

Some commands would do harm when repeated: `trk new`, `trk batch` and `trk next` would create or claim twice, and `trk set`, `trk ask`, `trk answer`, `trk release` and `trk comment` would undo or double what has happened since. They note on disk what they were asked to do and under which ID, until the reply has been printed. The same command in the same clone, started within a day, continues under that ID or says that it was stored already. After a move to a different tracker the earlier outcome is unknown. Refuse the retry and say how to check it. Keep the interruption marker until that warning reaches the caller. A subsequent deliberate repeat then starts a new command. An interrupted `trk next` is continued only by the same agent session, because its agent may have read the reply. If a missing issued record could hide that run, restore the original records before retrying. This applies even when no work looks ready. If the tracker cannot be reached then, the reply says that the result is not known. A file lock keeps two agents that say the same words at the same moment apart.

For an interrupted change, a missing receipt is safe to retry only with [sufficient history](storage.md#running-a-command). If that history was replaced, the command refuses with exit 1 and names the issue or milestone to inspect. This also applies to an older attempt with no original revision. The attempt remains protected for the rest of the retry window. Inspect the current state and history before deciding on a new change. The ordinary path needs no extra command.

A compatible client upgrade resumes the same attempt, including one made by the earlier unversioned CLI. The [lookup key](storage.md#running-a-command) describes the operation, actor and submitted data. Claims include the session. A change to display options or to what has been read since submission cannot turn a retry into a second request. A supplied run ID remains bound to its first issue even after closure. A refused retry cannot free a claim ID without proof the claim ended. An empty `--run` is invalid. Finish or resolve pending attempts before downgrading. Older binaries cannot recognize newer keys.

## In a sandbox

By default, the sandboxes of Codex and Claude Code let `trk` write neither its data folder nor git's files, and close the network ([research](../research/agent-sandboxes.md)). An error that comes from this says so, and names the setting with which a person can allow `trk`. `trk` never changes that setting itself, because an agent must not widen its own rights. The rule for Codex names the full path of `trk`, because otherwise every program of that name could leave the sandbox, and lets a person decide about `serve`, `init`, `move` and `compact`. The [cookbook](../cookbook.md#codex) has it for the setup, so that the first command does not fail.

| Backend | Inside Codex's sandbox | Inside Claude Code's sandbox | Outside, with a rule for `trk` |
| --- | --- | --- | --- |
| git | Never, because `.git` is protected | With `~/.local/share/trk` allowed for writing, and the host reachable (tried with a local remote only) | Yes, tried with both |
| Server | Only with the data folder and the network allowed (not tried) | Same (not tried) | Yes (not tried) |
| SQLite | With `~/.local/share/trk` allowed for writing | Same (not tried) | Yes |

A rule covers only `trk` alone. With a pipe, as in `trk show 1 | head`, the whole call stays inside. `trk` therefore limits its output itself.

## Checks

| ID | Check |
| --- | --- |
| CL-01 | An unknown state, label or member is refused with the valid names. |
| CL-02 | Every shortened output states what is missing on standard output. |
| CL-03 | Repeating `trk new` or `trk next` after it was killed at any moment, or after its reply was lost, leads to exactly one issue or claim, also if a repetition fails in between. A closed issue retains its run ID. A later automatic claim gets a fresh ID. Restore an absent record before reusing a supplied or interrupted run ID. No other issue can inherit that ID. |
| CL-04 | Resuming an issue needs one command. The reply has plan and next step after a broken-off session, and first of all the reviewer's comment after a review. For a batch it has all this for each open part. |
| CL-05 | Output of the agent commands for a fixed set of issues stays within a recorded byte limit, so growth is noticed. |
| CL-06 | An exit code of 0 is never printed before the change is stored. |
| CL-07 | A repeated `set`, `answer`, `release`, `comment` or `finish` does not undo what others did since. A lost warning after a move cannot authorize a fresh command. An identical ordinary comment cannot stand in for a part handover. Refuse a combined retry if a named part has returned to the worker after the batch ended. |
| CL-08 | No text or link is dropped while the reply reports success. |
| CL-09 | An issue needs two calls, and a mistake costs one short reply that names the way out. For an unknown command without a spelling suggestion, offer common commands in under 200 bytes even for a long word. |
| CL-10 | A refusal contains what the agent would otherwise have to look up, or the command that helps. |
| CL-11 | A command says which part of it had no effect. That is no failure, because it may be a repetition. A command without anything to do is wrong usage. |
| CL-12 | Issues and lists are valid Markdown with the same structure, whatever their texts contain. |
| CL-13 | A period can be given as a length or a date. Anything else is refused with examples. |
| CL-14 | A failure in a pipe is seen, and never reaches a program that waits for JSON. |
| CL-15 | JSON contains every field that was asked for, lists as lists. |
| CL-16 | A passage is replaced in the newest text. One that is missing or not unique is refused with what helps. |
| CL-17 | Every replaced description can be shown and brought back. |
| CL-18 | Editing an issue as text stores exactly what was changed, whatever the description contains. |
| CL-19 | A text that cannot be stored is kept, and nothing of it is stored halfway. An incomplete refresh retains both the intended text and its base. Refuse an unreadable draft or a different recorded author. An uncommitted recovery must still open the editor. |
| CL-20 | What somebody else changed in the meantime is never overwritten, and both versions can be compared. Recover a committed edit before rebasing a saved draft, even when a later writer restored the original value. |
| CL-21 | An agent never waits for an editor and cannot start a program through `--editor`. |
| CL-22 | One command changes several issues, either all or none. |
| CL-23 | A "done when" point can be marked as met or not met, and removed. |
| CL-24 | Criterion numbers follow the last delivered order. Points that a session adds to those it knows count as delivered, if nobody else has changed them. Refuse an unseen first order, addition, lost correction or removed point. A batch announcement counts on delivery. Keep terminal members’ observations separate. A correction shows saved plan and criterion marks and omits provisional marks. A concurrent change during note publication and an unrelated plan error cannot redirect a retry. Replacing an interrupted reply with a partial read cannot confirm omitted requirements. |
| CL-25 | The files in `.trk/issues` follow the tracker with every backend, and nothing about them can make a command fail. No folder of closed issues has more than 100, and files from an earlier version move there by themselves without losing what somebody has changed. |
| CL-26 | After a lost reply, issue or batch creation recovers by the stored ID even after compaction. Only submitted or actually shown text and numbered criteria count as read. The same applies to a milestone edit. |
| CL-27 | A changed or removed description blocks handover on a single issue or batch, even on a retry after contention. A corrective reply conveys every change. An omitted or undelivered description stays unseen. Ordinary comments leave the successful path intact. Check a deletion after an interrupted reply and a later partial read. After interrupted delivery, a corrective handover or numbered note can supply the missing description and list in one refusal. A plain progress note needs no prior receipt. |
| CL-28 | Select one or multiple priorities, including none, before limiting results and counting hidden Backlog matches. Preserve order and readiness. Refuse an empty or invalid value without widening the query. |
| CL-29 | One status reply covers all issues and milestones in one snapshot, including an empty tracker, configured state names and more than fifty issues. An unknown state names the issue and repair command instead of losing it from the counts. Duplicate state keys or milestone numbers block the report. |
| CL-30 | One impact reply explains why a selected issue cannot start, including prerequisites outside its milestone. It also answers for work that a question has stopped. Preserve state, order and claims. JSON cannot silently truncate. |
| CL-31 | A compatible upgrade recognizes interrupted creation, label groups, numbered changes, description edits, claims and milestone changes. Explicit clears and omissions remain distinct, as do a settled result and a new request. An ambiguous legacy text and author require inspection without consuming the marker. Links retain both key forms. Reject an empty release guard before consulting old attempts. |
| CL-32 | After a partial handover refusal, one verified retry submits every unsaved mark. A reordered list takes effect only on delivery. A multi-issue correction names the issue that needs a note. A combined correction includes the current order and saved marks for each named issue whose list changed, even on a different batch part. If verification fails or the order changed, show which marks survived and leave the rejected ones open. |
| CL-33 | Show an exact ordered selection in one snapshot, including pending notes. Preserve single-issue behavior. A duplicate, invalid or unavailable ID yields no issue data. A failed delivery records no read. A concurrent read cannot reverse the same session's criterion numbering. Confirmations from an older client cannot clear a member’s observed replacement claim. |
| CL-34 | Reject a repeated criterion in an editor or list replacement with the issue, both positions and a correction. Keep an editor draft and refuse the entire invalid import. A repeated addition is safe. |
| CL-35 | A comment outside the delivered claim snapshot, including one on a part listed only by title and state, reaches the worker on the next progress reply or handover. Never require polling or repeat a delivered comment because of a summary. Local previews cannot hide unread comments or advance the shared comment count. Overlapping replies can only advance the counts for a still-held claim in the same session. Carry the answer from an earlier standalone run into the first full batch claim. A direct read of a claimed part advances only its own count. Include feedback on every part that leaves the batch, once, whether by `trk stuck`, a blocking question or a person, also when a reply is lost, dependencies change or a person has answered meanwhile. Later comments there are for the next worker. A repeated handover does not return its own words. An unrelated claim cannot mask the active parent on a direct read or redirect a detached part’s retry. Suppress only the outgoing comment at its confirmed position. A part handover retry uses the original run receipt, even when another comment has identical text. A refused local preview reports the recovery problem. |
| CL-36 | Retrieve every embedded guide and every section outside any checkout and inside a worker directory. Compare bytes with the canonical Markdown. Reject bad combinations and unknown names, exclude fenced headings, avoid tracker effects, and check help and manual pointers. |
| CL-37 | The [quick start](../../README.md#get-started) works in a clean local directory. An incomplete handover must leave the issue claimed and unchecked, then the documented correction must put it in Review with the checked criterion. |
| CL-38 | Find issues by exact link in a single list query. Include closed work and Backlog with `--all`, combine state, label, readiness, text, brief and projection, and distinguish lookalike references. Check a [proposal](../proposals/README.md#associate-tasks) and its ordinary children in both directions. |
| CL-40 | Pages of one selection contain every issue once while others change it, or the cursor is refused. A changed filter or order, an empty page, the last page, equal and missing values and the way back are covered. Counts are exact beyond any limit. |
| CL-39 | Taking over several claims changes all of them or none. The new claims are recorded in the clone before they are published, so a repetition after any interruption finds them and makes no second run. Claims of several sessions are named before they are replaced, the replaced session can no longer write, and nothing counts as read that was not shown. |
| CL-49 | Claiming several named issues claims all of them or none, in one change, and shows each. An issue may wait for another one of them. A refusal names every other obstacle. Repeated in the same session it shows them again and makes no second run. |
| CL-50 | One report names what needs somebody and the reason, counts each issue once and leaves out what goes well. An unplanned, missing or canceled prerequisite is told apart, and a silent claim from a busy one. |
| CL-75 | In a terminal of 80 columns no line of the help is longer, and a command with more than 13 options has them in sections, each in exactly one. Every argument and option says what it does, and every heading ends with a colon. An agent gets one line for each option and no sections. |
| CL-76 | `trk set` takes the names that `trk set-many` has for points, labels, links and relations as well, such as `--add-label`, and does not list them. The other way round the refusal names the right field, and says so if it only adds. For an unknown option the tip names one that is misspelled or shortened, or that does the same with the same thing, as `--not-label` for `--rm-label`. Otherwise, for a misspelled name of at most three letters, or if two options are equally near, there is no tip. Never does one name the opposite. |
| CL-77 | A person at a terminal reads local times without `Z`, each with the offset of its day, in replies, history, refusals and `impact`. Where the zone is UTC or unknown, and in Markdown and HTML, `(UTC)` follows the time. An agent, a pipe, `--json` and CSV have UTC with `Z`, also at a terminal. |
| CL-80 | A handover with `--next` that is repeated after its reply names what this session holds, also if another session in the same folder has claimed meanwhile. Only if it holds nothing, it says what became of the issue that was claimed with it and advises to claim another one. The claim of another session or clone is never called its own. |
| CL-81 | A closed blocker is said to have blocked, in the short form, for a person and in Markdown. The claim of several issues ends with a request that hands over all of them, each with its points, also the common ones, and is accepted as it is. |
| CL-82 | `trk new --claim` stores the issue and the claim in one change, also without `--state`, and its reply adds to that of `trk new` only what the agent cannot know: the common points, and with a template or a file the whole issue. If the issue could not be claimed, nothing is created, and the reason comes without the number of an issue that does not exist. That holds for blockers, another assignee, a batch, a state other than Todo and the queue of the repository. Where a person decides first what agents find, `--claim` is refused, with `--state` too. A repetition after a lost reply creates and claims nothing twice. |
| CL-79 | An agent that names itself with `AI_AGENT` or a variable of its own counts as an agent under that name, also one that only says yes. Without one, or with a value that says no, the command is from a person. `TRK_AGENT` wins over all of them, also if it is empty. |
| CL-78 | A day typed by a person at a terminal begins at their midnight, or when the day begins if the clocks skip it. From an agent or a pipe it begins at 00:00 UTC. |
| CL-74 | For an issue that waits for a person, `trk next` names the command that takes it up again once that is settled, for one in Backlog the command that starts it if a person asks for it now, and `trk finish` the one that hands it over. Both work as printed, and each refusal fits in 250 bytes. |
| CL-63 | Instructions, help, README, guides and specifications call an issue nothing else, except in the name "task tracker" and for the tasks of other tools. |
| CL-62 | Help, replies, errors, guides and specifications use the word only for a [label group](README.md#terms), and always in full. |
| CL-61 | A handover claims the next issue in the same change, by the queue and the labels of the finished claim. Without a claim it is stored all the same and says why. A lost reply leads to the same claim, and a repetition after a reply to none. An issue that is named is claimed whatever labels the finished one had. |
| CL-58 | Changes of two people to different places of a description are combined in the editor. Neighbouring lines and additions at one place need a decision. Replacing, adding, clearing and leaving out a part differ as documented, and a checkbox in a text marks no point. |
| CL-83 | `--state open` and `--state closed` choose by whether an issue is closed, also with the states of the project, in lists, views and the search of `trk tui`. A state with such a name wins, the refusal of an unknown state names both, and no change accepts them as a state. |
| CL-84 | `trk next` without an ID ends with one line of at most 80 bytes that names what this agent session still holds beside it, also if nothing is ready, and with `--json` in the field `holds`. Nothing is added if it holds nothing else. |
| AI-01 | What every session reads, and the replies of `trk new` for ideas and for issues with points, are not longer than before. The advice on whole plans is a section of at most 600 bytes, read only by whoever makes one. |
| AI-02 | The advice for an issue without a point comes only to an agent, only for a planned issue, and with a command that works. |
| AI-03 | `trk guide agents` prints what `trk init` prints. The check tells a current, an old and a changed copy apart and writes nothing. |
| AI-04 | Every key that the program reads is on the [settings page](../settings.md) with its default, and every key on the page is read by the program. |
| AI-05 | In a repository with a queue or with several trackers in its versioned configuration, the lines for agents name them, and the check compares a copy with exactly these. Nothing from the configuration of one person is in them. |
| BR-01 | Bound each title and next step in one line. Keep literal steps and pending markers distinct from row syntax. Keep filters, ordering, freshness, limits and batch identities. Exercise a long Unicode title, a queued note, zero criteria, mixed labels and an unreadable queue. |
| BR-02 | Request each derived value independently and with a normal field. Match shared progress and the reader's actual decisions. A failed pipe, interrupted read, edit or answer revision cannot acknowledge unseen work. |
| BR-03 | One selection for five active issues without extra per-issue calls. Keep the ordinary text list unchanged. Verify the full follow-up read on a chosen issue. |
