# Issues

Each [tracker](trackers.md) has one key, such as `PAY`. Several teams in one tracker are *Later*.

This contract describes trk today. What is missing, and why, is in [issue capabilities](../research/issue-capabilities.md).

## Fields

| Field | Rule |
| --- | --- |
| `id` | Canonical, non-nil UUID for a new issue, immutable. Imported records use `imported-N` with their own number. A `repaired-N` placeholder marks a missing original ID and cannot authorize a retry. |
| `number` | Positive. Native numbers are consecutive from the current counter. [Imported numbers](trackers.md#import) can leave unused gaps. `PAY-17` is the key plus the number. Never reused. |
| `title` | Not blank |
| `description` | Markdown, optional |
| `criteria` | Checklist of what must be true when the work is done, each met or not |
| `state` | One of the tracker's states |
| `priority` | 0 none, 1 urgent, 2 high, 3 medium, 4 low. None sorts last. A new child inherits the current parent priority only when omitted. Explicit none wins. Editing, moving or batching existing issues leaves their priorities alone. |
| `estimate`, `due` | [How much work it is and its last day](#estimates-and-due-dates), both optional |
| `assignee` | At most one member. In Todo it says [who is to work on it](#who-answers-and-who-works), in progress who does. |
| `lead` | Optional member who answers for the issue, whoever works on it. Nothing but a change of this field changes it. |
| `labels` | Set of assignable [project labels](labels.md). `label_groups` in a projection shows the values of each label group. |
| `milestone` | At most one of the tracker's [milestones](#milestones) |
| `sprint` | At most one [sprint](sprints.md), the period in which a team wants to finish it |
| `project` | At most one [project](projects.md), through the milestone or named by an issue without one |
| `parent` | At most one. No loops. |
| `batch` | True on a parent that one agent works through, see [batches](batches.md) |
| `links` | [URL or reference](cli.md#issue-links) and kind. Native kinds are `pr` and `other`. [Import](format.md#issue-record) preserves other strings. |
| `progress` | The working notes of the current run, see below |
| `comments` | Discussion by people and agents: author, time, Markdown |
| `runs` | Past and current runs, see [budgets](budgets.md#what-is-recorded) |
| [Run limits](budgets.md#limits) | The workflow controls budgets. A run can carry a deadline. The [issue record](format.md#issue-record) has no separate `limits` field. |
| `history` | Who changed which field when, including automatic changes. Of a description it keeps the replaced text, of "done when" points the ones removed, added, met or no longer met. |
| `created`, `updated`, `started`, `completed`, `canceled` | UTC instants |

Priorities, state categories, relation directions and identifiers use terms that are common among trackers, such as those of Linear, so that an import needs no translation.

## States

Each state has a name, a category and an **actor**: who has to act next. Each state also has a fixed, unique key such as `in-progress`. Records and code use the key, the category and the actor, never the name.

| State | Category | Actor | Meaning |
| --- | --- | --- | --- |
| Backlog | `backlog` | nobody | Not planned yet |
| Todo | `unstarted` | agent | Ready to be claimed |
| In Progress | `started` | agent | Claimed by a run |
| Needs Attention | `started` | person | Stuck, or past its deadline |
| Review | `started` | person | Finished, waiting for a decision |
| Merging | `started` | person | Approved, waiting to be merged by a person or a script of the project |
| Done | `completed` | nobody | Delivered |
| Canceled | `canceled` | nobody | Dropped |
| Duplicate | `duplicate` | nobody | Covered by another issue |

A person can rename these states and add more, and choose where new issues begin: [states of a project](states.md). The ones listed here always exist, because the commands move issues to them.

- `trk finish-state` shows where finished work goes: `Review` by default. A person can change it to `Merging`, to merge without review.
- Entering `started` from another category sets `started`. Entering `completed` sets that instant, entering `canceled` or `duplicate` sets `canceled`; leaving clears it. An issue is **open** while neither is set. Returning to Backlog or Todo clears `started`. Moving between two started states keeps `started`.
- People may change state directly except for any state in the Duplicate category, which requires the [original issue](#relations) via `--duplicate-of`. Moving a claimed issue out of In Progress ends its run. Agents work through `next`, `finish`, `stuck` and [blocking questions](#questions-and-decisions). They can also set a state, for example to accept work in Review if the project wants that, but not the state, the assignee or the marks at the "done when" points of an issue that another run holds. `trk release` takes it away openly.
- Sending work back means moving it to Todo with a comment, in one step with `trk answer`. It stays assigned, because its branch is on that member's machine. The next run gets that comment first and continues on the same branch.

### Accepting work

Moving an issue to Done or Merging says that its "done when" points are met. If one is not marked, `trk set` refuses and names all open points of all issues in the call, also those of the parts of a batch. Nothing changes. Check them and repeat with `--met`, in the same call.

A person can accept the work as it is with `--despite "reason"`. The reason and the open points become a comment, and the marks stay as they are. An agent cannot do that, and `trk settings --exceptions false` takes it from everybody. `trk finish` has always refused open points. Issues that are Done already stay so, and Canceled and Duplicate need no points. From Merging to Done nothing is asked again.

An agent cannot move an issue to Done while a part of it is open, because unfinished work would look finished. The refusal names the open parts. Finish them, cancel them or take them out with `--parent none`, also in the same call. A person can do it and is told what stays open: `still open below PAY-3: PAY-4 Backlog`. The screen says the same as soon as it is decided. With [`--close-children`](#closing-a-family) the parts are closed too, and then nothing is open.

Which issues [only a person accepts](labels.md#what-only-a-person-accepts) depends on their labels.

### Time in each state

`trk show ID --times` gives the time in each state, the number of visits, the time under a claim and who moved the issue when. `--json times` has every visit with `state`, `from`, `until`, `seconds` and `by`. All of it is elapsed time by the clock; only the claims say when somebody worked. What the history does not say is `unknown` or `null`, such as the time before an import, and a sum with an unknown part is unknown too.

`trk ls --state review --for 7d` finds what has been in its present state for at least that long, longest first. Changing something else does not start the time again, coming back to the state does.

### Changing what was read

`trk set ID --was priority=medium --priority low` changes the priority only if it is still Medium. Without `--was`, the last writer wins, which is right for most changes and saves a read.

| Guard | Holds while |
| --- | --- |
| `--was FIELD=VALUE` | `title`, `state`, `priority`, `milestone`, `project`, `sprint`, `assignee`, `labels`, `estimate` or `due` have this value. Other changes and new comments do not matter. Repeat the option for several fields. `none` is an empty field. |
| `--was revision=REVISION` | Nobody has decided anything else about the issue, comments included, not even changed something and changed it back. `trk show ID --json revision,…` gives the value with what you read. |

A revision leaves out progress, runs and which points are met, because an agent notes those while others read. For several issues, a field guard applies to each, and one that does not hold stops all of them. So the IDs that a list has given can be changed together, and one that has left the list meanwhile is named. For different guards use `was` in [`trk set-many`](edits.md), with the same fields.

### Estimates and due dates

`trk new` and `trk set` take `--estimate` and `--due`, and `none` clears either. Both also work in [plans](creation.md), [different edits](edits.md) and `trk edit`. Neither changes who gets an issue next, how long a run may take or what an agent may do.

An estimate is a number on the scale of the tracker. No estimate means that nobody has said, and 0 that it is nothing. Without a decision any whole number up to 1000 is valid. A person can choose a scale with `trk settings --estimates`:

| Scale | Steps | With `--larger-estimates true` |
| --- | --- | --- |
| `linear` | 1, 2, 3, 4, 5 | 6, 7 |
| `fibonacci` | 1, 2, 3, 5, 8 | 13, 21 |
| `exponential` | 1, 2, 4, 8, 16 | 32, 64 |
| `shirts` | XS, S, M, L, XL, stored as the Fibonacci numbers | XXL, XXXL |
| `off` | none, new estimates are refused | none |

A scale has 0 only with `--zero-estimates true`. A value between the steps is refused and the steps are named. Taking the nearest one would store something else than was said. For the same reason a new scale leaves earlier estimates alone. The reply names them, and they can stay until somebody estimates the issue again.

A due date is a calendar date such as `2026-12-31`, the same for everybody, never converted and not an instant. The work is in time on that day and overdue from the next one. When the day ends is decided by the time zone of the tracker, `trk settings --time-zone Europe/Berlin`, otherwise UTC. The system's own zone data says which day it is, summer time included.

`trk ls --due overdue`, `--due 7d` and `--due 2026-12-31` list open issues up to that day, earliest first, with the distance. `--has` and `--no` know `estimate` and `due`, and `--sort` too, where issues without a value come last.

### Taking a change back

`trk undo ID...` takes back your last change of each named issue, all or none, also if a list does not show them any more. The reply names the fields and when the change was made. "You" is the member with the agent, so nobody takes back what somebody else decided.

A field that somebody has changed again is not overwritten: the undo is refused and names them. Labels, relations, references and points that others have added since stay. A claim or a handover is not taken back, because an agent may have acted on it already; [release](#claiming) or claim the issue. `trk set 1 --blocks 2` is stored with 2, so it is undone there, and an undo of 1 says so instead of reaching for an older change. What was closed [along with](#closing-a-family) an issue has to be named too. The history keeps both changes. An undo cannot be undone; set the value again.

## Questions and decisions

A [question](cli.md#questions-and-answers) belongs to one issue. This requires format 3. Older trackers can still use comments and `stuck` until an explicit [upgrade](trackers.md#classifying-an-existing-tracker). `PAY-17/Q2` always means its second question, independent of comments and edits. The issue owns the question, its kind, author, timestamp and all answers in order. Never delete or reuse positions. Each answer has its own author and timestamp. The latest one is the decision. A blocking request needs the answer of a person. Revisions require the version being replaced. A competing answer never overwrites a decision. A fresh question is a separate request. Repeating an unanswered request from the same author with identical text and kind returns the existing question.

An advisory request can be asked on any open issue, including during work or review. It does not delay a claim, a handover or approval. A reply received before a handover commits is a requirement. A reply after that handover is information for review and leaves the state alone. An ordinary comment is always advisory. Questions and answers have their own journal and never duplicate their text in the comment stream. A decision for the whole project becomes a [document with a reference](decisions.md) to the answer.

**An answer from the conversation.** People often decide while they talk to the agent, and then the decision is only in the chat. The agent writes it down for them in one call:

| The agent | Result |
| --- | --- |
| `trk ask 17 "Which currency?" --told "EUR only"` | Question and answer at once. An open question with the same words is answered first, and a decision that is there already stays as it is. |
| `trk answer 17/Q1 "EUR only" --told` | Answers a question that is stored, also a blocking one. Work that it had stopped returns to Todo. |

1. The author is `anna (told claude)`: anna said it, and claude has recorded it. That is a statement of the agent and no proof. It holds at once, so that the work can go on, and anna sees it in [`trk mine`](mine.md), in the [list of what waits for a person](mine.md#what-waits-for-a-person) and in the first tab of the [screen](screen.md) until the issue is closed. Others are not asked, because only anna knows whether it is right.
2. `trk answer 17/Q1 --confirm 1` says that version 1 is right. It is stored as the next version with the same words and is no new decision: no run has to read it again, and no document from it is out of date. Other words with `--revise 1` are a new decision, which reaches the work like every other. Both are refused if somebody has changed the answer since. Only the person it comes from confirms. Another person can decide it with `--revise`, and an agent changes it only with what it was `--told`.
3. It is an answer and never an acceptance. It marks no point, accepts no work and closes nothing.
4. A project that wants the answer to a blocking question only from the person at the terminal sets [`trk settings --told-answers false`](cli.md#settings-of-a-tracker).

| When a blocking question is asked | Effect |
| --- | --- |
| A run holds the issue | Only that run can ask. Deliver pending notes, end the run as stuck and move the issue to Needs Attention. A [batch part](batches.md#rules) leaves with dependent work exactly as for `stuck`. The rest of the batch continues. |
| Planned, unclaimed work in any agent-owned Unstarted state | Move to Needs Attention. For a part still belonging to a batch, wait for the batch run or remove the part from the batch before asking. |
| Already in Needs Attention | Keep the prior reason and any other blockers. |
| Backlog, review, merging or closed | Refuse a new blocker. Plan, return or reopen the work first. |

While any blocker is unanswered, prevent reassignment into a batch, claims and state changes, including changes by an ordinary `answer`. Only the last blocking answer can return work stopped by these questions to Todo. Independently stopped work stays stopped. Keep assignees and dependencies. An answer never starts a run. Keep accepting answers to existing questions, even on closed work.

## Relations

| Relation | Effect |
| --- | --- |
| A blocks B | B cannot be claimed until A is closed: completed, canceled or duplicate |
| A relates to B | Context only |
| A duplicates B | A moves to Duplicate and points to B |

Creating the same relation twice changes nothing. An issue cannot relate to itself. If issues wait for each other in a loop, none of them can be claimed; the command that would close a loop is refused and names the loop. This includes waiting through a parent or a batch, and reopening an issue. [Linear](https://linear.app/docs/issue-property#blocked-and-blocking) describes indicators for dependencies. trk enforces eligibility and refuses cycles because a worker could otherwise wait forever.

Each Duplicate points to an existing issue. Multiple issues can name the same target. A chain can pass through earlier duplicates but must terminate at an issue outside the Duplicate category. Check closed issues too. If the proposed target would make a loop, show the cycle and refuse the whole change. A person can choose a different target or reopen the intended original. See the [duplicate comparison](../research/issue-relationships.md#linear).

### Named relations

A project can say more about a relation than *related* or *blocked by*. `trk relation implements --inverse "implemented by"` defines a name for each end, `trk relation "contrasts with"` one that means the same at both. `trk relation` lists them.

| To do | Command |
| --- | --- |
| Name a relation, from either end | `trk set 17 --relates implements=9,12`, `trk set 9 --relates "implemented by=17"` |
| Take the name off | `trk set 17 --not-relates implements=9`. The issues stay related. |
| Remove or replace the relation | `trk set 17 --not-relates 9`, or `--not-blocked-by 9` for one that blocks. With `--relates tests=9` in the same command it begins anew. |
| Find issues | `trk ls --related implements=9`, `trk ls --has implements`, `trk ls --no "implemented by"` |
| In a plan or in edits | `"related": ["implements=@api", 12]` |
| In an import | `"relations": {"implements": [9]}`, after the name has been defined |
| As data | `trk show 17 --json relations`, with every name at this end, the other issue and its state |

1. A name marks an edge that exists, *related* or *blocked by*, and both issues know it. Everything that works for related issues works for named ones, also in programs that ignore names. An edge takes its names along when it goes. A name that goes leaves the edge, so no blocker disappears because of a word.
2. Wording decides nothing. Only a relation defined with `--blocks` makes the first issue wait for the second. It is an ordinary blocker then, with the same checks for loops, claims, `trk impact` and closing, and is shown as `blocked by PAY-9 Todo (needs)`. Whether a relation blocks and whether its ends differ cannot be changed later, because issues rely on it.
3. Names of both ends, also earlier ones, are unique in the project and differ from the words that `trk` uses itself. `--rename` changes the name of the end that is given, and the earlier one still finds it. It can never become the name of the other end. Only a person can remove a relation. Its issues keep the plain one, and `--restore` brings the name back.
4. A merged duplicate passes names on together with their relations and takes them back. Plans, copies of a family and `trk move` keep them. Undo refuses to remove an edge that somebody has named since.

### Merging duplicates

`trk set A --duplicate-of B` closes A and merges it into B, in one change. The reply says what B takes over:

- the references of A that B did not have
- the [files](#attachments) of A whose content B did not have
- the Related links of A
- the issues that waited for A. They wait for B now, because the work is not done. If B is done already, they are free

Title, description, points, comments, runs and history stay with A, and `trk show B` lists it under duplicates. Nothing that B had is changed, and B keeps its claim.

`trk set A --duplicate-of none` undoes this. A returns to its earlier state, but from In Progress to Todo and from Merging to Review, because nobody works on it any more and the approval was for something else. Any other state given with `--state`, and another original, undo it in the same way. B then loses only what A alone has brought. It keeps what another duplicate has brought too, what somebody has changed since, and what somebody has stated for B itself.

If B would have to wait for an issue that waits for A, the merge is refused and names the loop.

### Closing a family

A person can decide with [`trk settings`](cli.md#settings-of-a-tracker) that parents and sub-issues close each other. Both directions are independent and off at first.

| Option | Effect |
| --- | --- |
| `--close-parents true` | When the last open sub-issue closes, its parent closes too: as Done if at least one sub-issue is done, otherwise as Canceled. |
| `--close-children true` | When a parent becomes Done, its open sub-issues become Done. |

Both go on through all levels, in the same change. The reply names every issue that was closed, and the history event of each names under `because` the issue it followed. Whatever waited for one of them is free at once.

Unlike in Linear, nothing closes that still needs somebody: an issue with a claim, an unmet "done when" point, an unanswered blocking question or an open blocker outside. A parent then stays open and can be claimed like any other issue. A command that would close such a sub-issue is refused as a whole and names each. Closed issues keep their outcome, reopening one reopens no other, and [batches](batches.md#rules) keep their own rules.

## Attachments

A link points to something that has a place of its own. A diagnosis, a log or a screenshot from somebody's machine has none, so the tracker keeps the file.

| Command | Effect |
| --- | --- |
| `trk new "Flicker" --attach before.png --attach after=/tmp/2.png` | Attach files, also under another name. The same option works with `trk set`, `trk comment` and `trk finish`. |
| `trk files 17` | List them with ID, name, type, size, author and time. `--json` adds the digest. |
| `trk files 17 A1 A3 --get` | Write the chosen ones, or all, below `.trk/files` and print the paths. `--to DIR` chooses the folder. |
| `trk files 17 A2 --remove`, `--restore` | Take one off the issue, or bring it back |

1. Everything in one call is one change and one push. If one file cannot be read or is over 20 MB, nothing is stored, and the refusal names each file with its reason.
2. An ID such as `A1` belongs to one content for good. A removed number is not given again, and two files may have the same name. Attaching the same content under the same name again changes nothing.
3. A text refers to a file with `[the error](attachment:A2)`. In the command that attaches it, its name does: `[the error](attachment:after)` is stored with the ID. An unknown ID, an unknown name and a name that two files share are refused. The summary of `trk finish` is stored as it is.
4. Showing an issue costs one line with ID, name and size. Contents are never printed, and nothing fetches them unasked. What arrives is compared with the digest first. A file with another content is never replaced.
5. A duplicate passes its files on to the original, each content once and with `from` as its origin. If the merge is undone, the original loses only what this duplicate has brought.
6. Removing changes the issue and deletes nothing. `trk compact` deletes contents that no issue needs any more, and after that `--restore` is refused. A copy that somebody has fetched stays with them, so removal does not take back a secret. Change the secret.
7. `trk doctor` names files whose content is lost. `trk doctor --repair` stores it again from a clone that has fetched it.
8. Proposals, specifications and other documents of the project stay in the repository, and an issue refers to them with `--link`. Files over 20 MB belong into a file store of their own, with a link.

Contents have no access rights of their own: who can read the tracker can read its files. The first attachment sets `policy.attachments`, so that programs which do not know contents refuse the tracker instead of moving it without them.

## Claiming

An issue is **eligible** when its state is Todo or another agent-owned Unstarted state, no open issue blocks it, it is unassigned or assigned to the claiming member, it is not inside a batch, and it is not an ordinary parent with open sub-issues.

Claiming moves it to In Progress, assigns the member and opens a run with an ID, the agent, the machine and, if a [program](#claims-by-a-program) has set one, a deadline. All of this is one change, so of two simultaneous claims exactly one succeeds.

- The order is priority, then oldest creation time, then number. A person can let [an order by hand](#an-order-by-hand) replace the age. If the tracker [follows its milestones](#milestones), they decide before the priority. A [specialist](selection.md) uses that order among matching issues and batches.
- Repeating a claim with the same run ID and label selection returns the same issue as long as that run holds it.
- Whoever stores anything, or names themselves as lead or assignee, becomes a member of the tracker. A person can make a colleague known who has not written anything yet, with `trk settings --add-member ben`, and take a wrong name out with `--remove-member` as long as no open issue uses it. Nobody else can be named, because a typing error would be a new member.
- `trk release` ends the run, returns the issue to Todo and removes the assignee, so that anybody can claim it. It also frees an issue in Todo that is assigned to somebody.
- Finishing ticks off the plan and clears the next step. The criteria say whether the work is done, and an open plan would only make a reader look for something missing.
- Only the current run may write progress, finish or report stuck. A run that lost its claim gets an error telling it to stop.
- Several agents can work in one clone, so a claim also belongs to the agent session that made it. Another session is told by `trk show` and refused by everything that writes, and it learns how to continue if that session has ended: `trk next PAY-17 --take-over`. That replaces the claim in one step, so nobody else can get the issue in between. Several IDs are replaced together. If one is held elsewhere, not claimed or overdue, the others stay as they are. Claims that come from more than one session, or are newer than the ones this session has been told of, are named once first. If yet another session has claimed the issue since this one was told, the command is refused once and says so, because only the claim one knows of can be called ended. It works only in the clone that made the claim, because on other machines nobody can know whether the session has ended. Plan and notes stay. The session comes from `TRK_SESSION` or from what Claude Code and Codex set. A person at a terminal has none and may write to every claim of the clone. Subagents of one session look the same, so give each its own `TRK_SESSION` or its own issue.
- There is no heartbeat, because it would only add writes. If a run has passed its deadline by more than ten minutes, any `trk next` may move the issue to Needs Attention. This covers a machine that disappeared. Claims made by hand have no deadline. An expired claim found on retry, restart or attempted deadline extension must reach Needs Attention once before anything else happens with it. A late usage report may still add facts to its own ended run. It cannot change the original deadline or affect a successor.

A read-only overview counts every stored record under its current configured state, including batch wrappers. This matches the complete issue list. Use the existing [milestone denominator](#milestones) for progress. Ready counts eligible claims for the calling member. Blocked counts that member's otherwise eligible claims waiting on an open dependency or a required child, including external blockers on planned batch parts. Count a batch as one claim. Work assigned to others, Backlog and issues held by a run do not contribute to either subset. Waiting counts open issues in person-owned states.

For the effect of closing one issue, take its direct open blockers and dependents and follow open blocking links to distinct downstream issues. Show those edges independently of the claims that become possible. Compare eligibility before and after a hypothetical move to Done, including [batch effects](batches.md). Report external blockers of every planned part, even when the batch has a direct blocker too. Releasing a claim or handing it to Review leaves it open. An already closed issue unlocks nothing. A hierarchy can change eligibility without a declared blocking edge.

### Claims by a program

A program that starts agents uses the same commands as everybody else. Three hidden options and one hidden command exist for it, because only it knows these facts. None of them gives it more rights.

| Command | Effect |
| --- | --- |
| `trk next [ID] --run RUN` | Claim under an ID that the program has chosen and noted before. After any crash the same command returns the same claim, and never a second one. |
| `trk next … --hours 4` | Let the run end by itself. A run past this deadline goes to Needs Attention. |
| `trk release ID --run RUN` | Release only if this run still holds the issue |
| `trk record ID --run RUN --facts JSON [--minutes-left N]` | Add [what the run has used and changed](budgets.md#what-is-recorded), also after its end, or move its deadline |

### Who answers and who works

Three questions have an answer of their own. A project that needs only the last two leaves `lead` empty and sees no difference.

| Question | Where | When it changes |
| --- | --- | --- |
| Who answers for the result? | `lead`, set with `trk set 17 --lead anna` | Only by a change of the field. Naming somebody where nobody is named is open to all, giving the lead to somebody else or to nobody takes a person. |
| Who is to work on it next? | `assignee` in Todo, set with `trk set 17 --assignee ben` | A claim sets it, `trk release` clears it, work that is sent back stays with whoever did it |
| Who works on it now? | The [run](#claiming) with member, agent and machine | A claim starts it. Handover, release, a stop or its deadline end it. |

1. A lead opens nothing: no claim, no run, no way past a blocker. An assignee reserves the issue for that member and starts nothing either.
2. `trk ls --lead anna --assignee ben` finds both in one read, `--no lead` what nobody answers for, `--not lead=me` the work of others. `trk ls --waiting --lead me` is what waits for a decision of yours.
3. Everybody who has worked on an issue is in its runs. `trk show 17 --json contributors` names each once.
4. An agent that wants another lead asks with `trk ask`. The question, the answer, a refusal and every change stay with the issue.
5. An issue that touches several components keeps one lead and has a label for each component. If the parts are for different people, give each a [sub-issue](#relations) with an assignee of its own.

## Progress

Progress has three parts, so an agent sends only what changed:

| Part | Content |
| --- | --- |
| Plan | Checklist, set once and ticked by item number |
| Notes | Short entries, appended |
| Next | One line: what to do next |

A new run on the same issue keeps the plan and notes. `trk show` prints the plan, the next step and the latest notes, and says how many older ones there are.

## Criteria

Criteria say when an issue is done. The agent reports each one as met, and `trk finish` is refused while one is not, naming it. If a criterion turns out to be wrong, the agent reports stuck; only people change or remove criteria while a run is active; anybody may add one. A criterion counts as met by its text, so changing its text makes it unmet and changing the order does not. Meeting them is the agent's statement, not proof. Proof comes from `verify` and the review.

A number names a criterion by the text at that position when it was last shown. An addition preserves the meaning of older numbers, but its own number requires confirmation if it exceeds the list delivered to this session. A refusal that includes the current numbering supplies that confirmation only when the caller receives it. When no order has been delivered or supplied, no number is known. A newly announced batch part counts as a read of its description and criteria only on delivery.

Criterion identity ignores runs of whitespace and leading or trailing whitespace. A full list must give distinct texts. Adding the same criterion again leaves it unchanged. An older list with repeated text permits unrelated edits, but its numbers, marks and completion are ambiguous. A person can replace the whole list with distinct texts. Keep the marks of uniquely matched points and recheck repeated ones. If a pending note cannot identify a single point, preserve the statement with the issue without checking a box.

Checks that apply to every issue and that a machine can decide, such as passing tests, belong in the `verify` script and not in each issue. What only somebody can say is a [common point](#common-points).

## Common points

Some things have to be true of every finished issue, but no script can tell: the release notes are written, a migration was rehearsed. `trk points` lists such points. Only a person changes them, because they decide what counts as finished for everybody. Without any, nothing is different.

| Command | Effect |
| --- | --- |
| `trk points --add "Release notes are written" --add "No secret is logged"` | Add points for all issues. They are called P1, P2 and so on. |
| `trk points --add "A screen reader works" --label UI` | Only for issues with this label |
| `trk points --replace P1="Release notes name the issue"` | Another wording. It gets a new number in the same place. |
| `trk points --remove P2 --order P4,P3` | Stop asking for one, or list these first |
| `trk finish 17 "summary" --met 1,2,P1` | Confirm points of the issue and common ones together |
| `trk set 17 --exempt P3="no user interface"` | By a person: it does not apply here |

1. They are asked for wherever the points of an issue are: a handover and an acceptance are refused while one is open, name it with its text and give the command that answers it. `--despite` accepts without it and keeps the reason.
2. The points of an issue stay its own. Additional ones for one issue are ordinary "done when" points.
3. A number stands for one wording for good. A changed text therefore has to be confirmed again, and what was confirmed before stays in the history with who and when.
4. A change holds at once for every open issue, also for work that waits for its review. Closed issues stay as they are.
5. The parts of a batch are handed over with it, so the points are confirmed once, for the batch.
6. A claim shows the texts the first time a session sees them and afterwards only `P1 P2`. `trk show 17 --json common_points` has the texts, who has confirmed them, and reasons for exemptions.
7. A confirmation is what somebody says. The `verify` script is what a machine has found. Neither replaces the other.

## Milestones

A milestone is a goal that several issues reach together. It has a unique number (`M1`), a unique title and a description, which says how reaching it is proven. A title cannot begin like a number (`M2 …`), because both name a milestone in commands. As with issues, a description is replaced only by somebody who has read it. A goal that needs several milestones is a [project](projects.md).

1. Progress is the number of finished issues and of all that count. Canceled issues, duplicates and batches do not count; the parts of a batch do.
2. A new sub-issue belongs to the milestone of its parent unless it names another one.
3. A milestone can be closed when none of its issues is open, and only [by a person](#the-end-of-a-milestone). No issue can be added to a closed one, and reopening one of its issues opens it again.
4. Usually milestones do not change what an agent gets next. Priorities and relations do that. If their order is the schedule, a person turns on `trk settings --milestones-in-order true`: `trk next` then gives urgent work first, after it that of the current [sprint](sprints.md), if there is one, then the work of the first open milestone, by priority and age, and so on. Work without a milestone comes last. If nothing is ready in one milestone, the next one follows. Leave it off if several teams pursue different goals at the same time, or let each take its own with `--milestone`.
5. `trk milestone --steps` shows the whole schedule: the open milestones in order, below each its open issues in the order in which they are given out, and what they wait for.
6. `--due 2027-01-15` sets the last day and `--due none` clears it. Lists say how far away it is, by the [day of the tracker](#estimates-and-due-dates). `--before M2` puts a milestone before another one and `--before none` at the end. Without that they are in the order of their creation.

| Command | Lists | Number and history | Its issues |
| --- | --- | --- | --- |
| `trk milestone M1 --close` | `--state closed`, `--all` | stay | none may be open |
| `trk milestone M1 --archive` | only `--all` | stay | none may be open |
| `trk milestone M1 --remove --issues keep` | only `--all` | stay | still name it, also open ones |
| `trk milestone M1 --remove --issues clear` | only `--all` | stay | belong to no milestone |
| `trk milestone M1 --remove --issues M2` | only `--all` | stay | belong to M2, which must be open |

Without `--issues` a milestone with issues is not removed. The refusal says how many there are, how many of them are open, and names the choices. Everything happens in one change, closed issues included. `--restore` brings back an archived or removed milestone, open if it has open issues and otherwise closed. It does not fetch issues that have gone elsewhere, because somebody may have decided about them since. A number never means another milestone again. A title is free after a removal.

### The end of a milestone

That all issues are done does not say that the goal is reached. So a person closes a milestone, opens it again and archives it, and an agent can only propose the end, with what proves it:

```text
$ trk milestone M1 --propose "The trial run of 12 refunds passed in EUR and USD"
M1 12/12  Refunds work
proposed. A person closes it: trk milestone M1 --close
```

1. The proposal stands in `trk mine` and `trk status --problems` as `1 milestone to close`, and on the [screen](screen.md) with the milestone. It is refused as long as an issue of it is open. What is not finished is carried on first, in one change: `trk set 7 9 --milestone M2`.
2. The person closes it with `trk milestone M1 --close`, if they like with their own `--evidence "…"`. If something is missing, they put an issue into it. That ends the proposal, also if the issue moves on to another milestone, and after the work it takes a new one. The same words are enough for that.
3. `trk milestone M1` keeps all of it: who proposed, closed, opened, archived and restored it, when and with which words, and which issues went to which other milestone. An issue that is opened again opens its milestone, and that is named too. `trk undo` puts nothing back into a closed one, and an import cannot bring such a history along. `--json` has the same as `history` and `carried`.
4. An agent removes a milestone only if it has no issues.

How to get there, from the last findings to the acceptance: [the guide for teams](../guides/team.md#end-a-milestone).

## An order by hand

Priorities, dependencies and milestones say what comes first. Where they leave a choice, people can put issues in an order of their own. There are three, and none changes another:

| Order | Which issues | Where it shows |
| --- | --- | --- |
| Manual | All, whatever their priority and milestone | `trk ls --sort manual` |
| `--within priority` | Those of the same priority | `trk ls --sort priority`, and `trk next` if a person has turned that on |
| `--within parent` | The sub-issues of one issue | The parent, `trk ls --sort parent`, and the parts of a [batch](batches.md) in the order in which the agent gets them |

```sh
trk set 9 7 --before 4                       # 9, 7, 4 in the manual order
trk set 9 --priority high --before 4 --within priority
trk set 9 --milestone M2 --after all         # The last one, in M2
trk new "Rounding" --parent 12 --after 13 --within parent
```

1. `--before ID` and `--after ID` put it directly beside that issue, `--before all` and `--after all` at an end. Several issues stand there in the order in which they are given. The reply names the neighbors: `manual order: … PAY-3, PAY-9, PAY-7, PAY-4 … (trk next does not follow it)`.
2. An issue that nobody has moved stands at its own number, so new ones come last. A move changes only the moved issue. All others keep their order, also those that a list does not show, because they are closed or in Backlog.
3. The place is stored together with everything else in the call, such as a state, a milestone or a priority, or nothing is. In [`trk set-many`](edits.md#different-edits-in-one-request) the fields are `before`, `after` and `within`. The moves happen there after all other edits, in the order of the request.
4. A place survives another state, milestone or project. Another priority ends the place within the priority, and another parent the one within the parent, because it was chosen among others.
5. `trk next` goes by age within a priority. If a person turns on `trk settings --priorities-in-order true`, it goes by the order within the priority instead, and so do `trk ls`, `--ready`, `--steps` and `trk milestone --steps`. What can be claimed at all stays the same.
6. A move beside an issue of another priority or parent is refused, and so is one beside itself. A repetition changes nothing. [`trk undo`](#taking-a-change-back) puts an issue back.

Two people can move issues at the same time. Each move is judged by what is stored, so the later one stands beside the issue that it names, wherever that is by now. [Linear](https://linear.app/docs/display-options) also has an order by hand beside the one by priority, which gave the idea of keeping them apart.

## Checks

| ID | Check |
| --- | --- |
| IS-01 | A blank title is refused and uses no number. The next valid issue gets the first number. |
| IS-02 | Issues created at the same moment on several machines get distinct, consecutive numbers. |
| IS-03 | Of several simultaneous claims of one issue, exactly one succeeds. The others are told who holds it or get another issue. |
| IS-04 | Todo → In Progress → Review → Done → Todo keeps one start instant while started, sets completion only in Done, and clears both after reopening. |
| IS-05 | An issue blocked by an open issue is not eligible. Closing the blocker makes it eligible. Overlapping blocker loops produce a concrete cycle on import and diagnosis. Converging paths alone remain valid. |
| IS-06 | A run that lost its claim can neither note, finish nor report stuck, also when another session in the same clone has claimed the issue since. If impact, a read or a claim refusal identified another holder, take-over detects any intervening replacement. An older client’s partial terminal read cannot erase that protection. |
| IS-07 | A run past its deadline on a vanished machine ends in Needs Attention once, with its progress intact. Repeated claims and extensions with that run ID must observe the stored expiry and a single explanation. Check the exact grace boundary, the following second and a replacement run. A stale decision must also observe the second beyond the boundary when the revision changes. |
| IS-08 | All rules hold with renamed states. |
| IS-09 | An issue with an unmet criterion cannot be finished, and the refusal names the criterion. A reopened point on a part in Review blocks a new handover of that part or its batch. Replaying a stored part summary preserves later review decisions. Distinguish an ordinary comment with the same words. Preserve a pre-upgrade handover across a later correction in the same run. Keep the run identity across agent name changes. Refuse ambiguous repeats after a downgrade without reapplying marks, including a Review transition that reused the last ordinary comment. Preserve ordinary comments when attaching an issue to a batch. |
| IS-10 | An agent cannot remove what its work is measured by while it works on the issue. |
| IS-11 | Child creation inherits only omitted parent defaults, including a priority updated by a competing writer. An invalid inherited priority refuses creation before allocating a number. An explicit valid value wins. Existing issues keep their priority. Opposite parent changes cannot both succeed on any backend. |
| IS-12 | Open blocker relationships remain distinct from the actual new claims after closing one issue. Verify shared descendants, second blockers, ownership, ordinary parents, active batches and closed work. |
| IS-13 | Reject repeated normalized criterion texts in a replacement or import. Preserve unique points on reorder, refuse ambiguous edits and handover, and retain pending evidence without choosing between duplicates. |
| IS-14 | Assign permanent question and answer references, preserve authors and all versions, refuse competing answers with the current version and reconcile a lost reply. Ordinary comments remain independent. |
| IS-15 | Advisory requests leave work eligible. A blocking request stops only the covered work, including batch detachment. Include custom agent-owned Unstarted states, a lost reply on a detached part and an attempted new change there. Refuse bypass, preserve independent reasons and resume only after the last blocker, without starting a run. |
| IS-16 | Compare the latest decisions before a fresh handover. Exercise both commit orders, omitted parts in Review, later revisions, failed delivery, an outdated session and a replay after review. |
| IS-17 | One `trk set` turns a blocker round, or replaces it by another relation. Without the removal it is refused with the complete command and changes nothing. One `trk new` with `--children`, `--blocks`, `--blocked-by` or `--relates` creates an issue linked to several existing ones, all or none, and names a parent that loses a sub-issue. Claims stay. A title in place of a number is refused with the issues it can mean. |
| IS-18 | References are added, named, renamed, replaced and removed in one change, also by a plan or for several issues. A reference that was not there is named in the reply. What somebody says to have changed keeps its author beside what a run has changed. `trk doctor` names the files that are missing here and the fixed versions that this clone does not have, and nothing is fetched. |
| IS-19 | Work with open points becomes neither Done nor Merging by a direct change, alone, with others or as part of a batch. The refusal names all points and changes nothing. One corrected call succeeds. Only a person can accept it with a reason, which is kept without inventing marks. |
| IS-20 | A guarded change is refused if one field, or with a revision anything people decide, is not as it was read, on every store. For several issues all or none change. Notes of a running agent do not matter. |
| IS-21 | An agent cannot change the state, assignee or marks of an issue that another run holds, neither its own points nor the common ones, alone, among others, as part of a batch or by taking an earlier change back. The refusal names the holder and the ways out, and nothing changes. The run itself and a person can. |
| IS-22 | An agent records with one call what a person said, with both names in the author, also for a blocking question. The person finds it, and nobody else is asked, until they confirm or correct exactly the version they have read. A confirmation reaches no run again, a correction does. It marks no point and accepts nothing, neither an agent nor another person confirms it, and a project can forbid it for blocking questions. |
| TI-01 | The time in each state follows from the history alone. Repeated visits count for themselves, changes in the same second take no time, and what is not known is said to be unknown. |
| TI-02 | A list finds issues that have been in their state for a given time, longest first. Other changes do not move them. |
| UN-01 | An undo restores every field of one's own last change on all named issues, or changes nothing. Repeating it does not go further back than the creation, and each change is taken back once, also if several were made in the same second. |
| UN-02 | An undo keeps what others have added, refuses to overwrite what they have changed, and takes back neither a claim nor by mistake an older change. It takes nothing out of a batch that somebody works on, for a person neither. |
| PL-01 | Estimate and due date can be set, changed, guarded and cleared in every way an issue is created or changed. Unknown stays apart from 0, a scale accepts exactly its steps, and a refusal names them. |
| PL-02 | Overdue is an open issue whose day has ended in the tracker's zone. Lists and the report of problems agree and say by how many days. |
| PL-03 | Only a person changes the settings. A new scale keeps earlier estimates and names them. An unknown time zone is refused instead of being UTC. |
| RS-01 | The lead stays the same through naming a worker, claim, lost reply, release, reassignment, handover, return and acceptance, while assignee and run follow the work. |
| RS-02 | An agent can name a missing lead but neither replace nor remove one. A lead opens no claim and no blocked issue. Question, refusal and every change can be read later, and the change can be guarded and undone. |
| RS-03 | Lead and assignee are selected independently, also through plans, edits and templates. Readiness never looks at the lead. |
| RS-04 | Whoever has created, changed or commented on an issue can be named by everybody. Reading and a refused change make nobody known. A person adds and removes others, but not one whom an open issue names. |
| AT-01 | Markdown, JSON, a log with other bytes and three screenshots, two of the same name, are attached in one publication and read byte for byte in another clone after the sources are gone. Metadata in text and JSON, a filter for issues with files. |
| AT-02 | After a lost reply the same command adds nothing. Without its source it fails instead of creating another identity, and one unreadable or too large file holds back all. |
| AT-03 | Texts of the same command refer by name and are stored with the ID. Unknown and ambiguous names are refused, texts about attachments stay as they are, and a removed number is never given again. |
| AT-04 | Removing one file keeps the others, other issues with the same content and the source. Only `trk compact` deletes, restoring works until then, and a file of the reader is never overwritten. |
| AT-05 | A duplicate passes on each content once with its origin. Undoing the merge takes back only that. |
| AT-06 | Moving a tracker between backends carries every content. A lost one is named with its issue, does not hold up the others and comes back from a clone that has it. |
| AT-07 | A handover stores its evidence in the same publication and once after a lost reply. Clones and reading issues fetch no content. |
| AT-10 | A competing change or cleanup, also in the same clone, neither turns an attachment into an error nor lets a command succeed whose content is gone. |
| AT-12 | Attachments and references to documents of the project on the same issue leave each other alone. The document is never copied, moved or removed. |
| RN-01 | A named relation is shown, projected and found from both ends in one read and one change. Saying it again, from either end, adds nothing. |
| RN-02 | Only a relation defined to block holds back work, with all rules for blockers, also in a run. Taking off a name never removes a blocker, and one command replaces a relation or turns it round. |
| RN-03 | Names are unambiguous among both ends, earlier names and the words of `trk`. A rename or removal changes no issue, and no definition can reverse an existing relation. |
| RN-04 | A lost reply, undo, removal from either end, merging and separating duplicates, and repair leave no name without its edge or its other end. An undo does not take away what somebody else has named since. In one request, all removals come first. |
| RN-05 | Creation plans, bulk edits, copies, moves and imports carry names, and an undefined one is refused. |
| CP-01 | A handover needs the points of the issue and the common ones. One refusal names all that are open, and the command it gives answers it. Nothing is stored before. A batch confirms them once. Without common points no reply differs. |
| CP-02 | Another wording gets another number, and an earlier confirmation does not count for it. Only a person changes, removes or exempts, and a repetition changes nothing. A point for a label follows its new name and its merge, and prevents its deletion. |
| CP-03 | An acceptance is judged by the points of that moment, whatever was handed over before. A reviewer with an older list is refused and told the current wording. A lost reply confirms nothing twice, and `--despite` makes up no mark. |
| FA-01 | Parents and sub-issues close each other only after a person has turned it on. The last sub-issue closes all parents above it in one change, as Done or Canceled, and reply and history name them. Repeating or reopening moves nothing else. |
| FA-02 | A parent with open points, a claim or a question stays open and can be claimed. Batches keep their rules. Common points count like its own. |
| FA-04 | An agent closes no parent and no batch over open parts, with any command, and is told which they are. A person is told what stays open. A parent offers only parts that can be claimed now. |
| FA-03 | A parent that is Done closes everything open below it, or the command is refused and names what still needs somebody. A closed issue keeps its outcome. |
| ME-01 | A merge gives the original the references, Related links and waiting issues of the duplicate in one change, on every store, and the reply names them. Repeating it changes nothing. What waited for the duplicate is not free before the original is closed. |
| ME-02 | Undoing a merge restores the earlier state without reviving a claim or an approval, and takes back only what this duplicate alone has brought and nobody has changed. This holds with a second duplicate, another original, a chain, and a loop that is refused. |
| RE-01 | Require an original for every Duplicate category state. Reject unknown target states, mutual and longer duplicate loops, including concurrent changes and an import with forward references. Preserve the earlier state, allow converging paths and retry, and refuse to transfer, restore or automatically resolve a damaged chain. Validate recorded numbers against their addresses and check the destination again when resuming a move. |
| HI-01 | One command that changes "done when" points leaves one event per issue with its actor, its time and only the points that differ. A repetition, a refusal and a command without effect leave none. An older writer keeps the events of a newer one. |
| PO-01 | There is always room between two places. A move changes only the moved issue and keeps every other order, also of closed work and Backlog. Two issues that a move of several has brought to the same place are taken apart by the next move between them. |
| PO-02 | The three orders do not change each other. Each one is the same after a reload, in another clone, after another state or milestone, and after a move that was judged by an older copy. |
| PO-03 | A place and other changes are stored together or not at all, for one issue, several and [different edits](edits.md#different-edits-in-one-request) in one call. A new issue can begin at a place. |
| PO-04 | A move that the order cannot express is refused with the reason, and the place stays. A repetition stores nothing, and an undo restores the earlier place. |
| PO-05 | Only a person can let `trk next` follow the order within a priority. Without that no claim changes. A batch names its parts in their order. |
| MI-01 | An issue belongs to at most one milestone, named by number or title. |
| MI-02 | Progress, lists and figures count exactly the issues of a milestone. |
| MI-03 | A closed milestone has no open issue, unless it was removed and its issues still name it. |
| MI-04 | A repeated command creates no second milestone, and titles stay unique. |
| MI-05 | A number or title means one milestone only, and no description is replaced unread. |
| MI-06 | A list by closure returns exactly the open or the closed milestones, whatever their progress, and changes nothing. |
| MI-07 | State totals reconcile with the complete issue list. Ready and waiting agree with the issue filters. Milestone counts match explicit closure, mixed batches and dropped work. |
| MI-08 | A due date and an order are set together with other fields in one call, keep their place through an import, and add nothing to replies about milestones without them. |
| MI-09 | An archived milestone is only in `--all`, still named by its issues and found by its number. It comes back by `--restore` or with the first of its issues that is open again. |
| MI-10 | Removing a milestone with issues needs one choice for all of them and is refused with count and choices otherwise. A repetition after a lost reply undoes no later decision, and a restored one collides with no title. |
| MI-11 | If a person has turned it on, readiness, claims and steps follow the order of the milestones after urgent work, by the order that is stored when the claim is. Without it nothing changes. An agent cannot turn it on. |
| MI-12 | One call shows all open milestones in order with their open issues, what each waits for, and how many issues have no milestone. |
| MI-13 | Only a person closes, opens again and archives a milestone, and removes one that has issues. An agent proposes the end with its evidence, the person finds the proposal, and anything that is open in it afterwards makes it old for good, until a new one. |
| MI-14 | One call shows who proposed, closed and opened a milestone when and with which words, and which of its issues went to which other one, also after another version of trk has changed it. A milestone that never ended adds nothing to a reply. |
