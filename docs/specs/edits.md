# Different edits in one request

A review often finds a missing check on one issue, a prerequisite on another and a wrong priority on a third. `trk set-many` stores such edits together. For the same edit on several issues use `trk set 17 18 --priority high`, for new issues alone a [plan](creation.md).

```sh
echo '{"request":"review-7","edits":[{"id":17,"add_criteria":["Empty exports keep headers"]},{"id":18,"priority":"high","was":{"priority":"low"}}]}' | trk set-many -
```

`PAY-17, PAY-18 changed`

| Field | Meaning |
| --- | --- |
| `request` | A key chosen by the caller, one line. It identifies the request when it is repeated. |
| `id` | An existing issue, as number or name. Each issue occurs once. A request has at most 50 entries, new issues included. |
| `add_criteria`, `add_labels`, `remove_labels`, `blocked_by`, `not_blocked_by` | Arrays. What is there already stays, so an addition cannot overwrite the work of others. |
| `met` | Numbers of the "done when" points that are confirmed, as this session has read them, such as `[1,2]` or `["P1"]` for a common one. If the list was not read or has changed, the refusal shows it. A program gives the list it has shown as `was.criteria`. |
| `related`, `add_links` | Arrays of issues, or of references such as a URL or `[Title](reference)`. Added to what is there. |
| `remove_links` | Array of references or titles |
| `description` | Replaces the text that this session has read, or the one given as `was.description`. If it has changed since, the refusal shows the present one. |
| `answers` | Answers to open [questions](issues.md#questions-and-decisions) of the issue, such as `{"Q1":"EUR only"}`. `{"Q1":{"text":"EUR only","told":true}}` records what a person said, `"revise":1` beside the text replaces that version, and `{"Q1":{"confirm":1}}` confirms it. A blocking one needs a person. One that somebody else has answered meanwhile is refused with that answer. |
| `title`, `priority`, `milestone`, `project`, `estimate`, `due` | Replace the value. `"milestone":"none"` takes the issue out, and `none` clears an estimate or a due date. |
| `despite` | The reason why a person accepts work with open points, together with `state` |
| `before`, `after`, `within` | A place in [an order by hand](issues.md#an-order-by-hand): the number of an issue or `all`, and `priority` or `parent` for the order that is meant. The moves come after all other edits, as the request lists them. |
| `state`, `duplicate_of`, `snooze`, `assignee` | A [decision](states.md#decide-about-incoming-work) with the rules of `trk set`, about an issue that nobody works on, alone or as part of a batch, or that the session of this agent has claimed |
| `comment` | Says why, or stands alone |
| `was` | Optional: `title`, `state`, `priority`, `milestone`, `project`, `assignee`, `labels`, `lead`, `estimate`, `due` or `revision` as the caller has [read them](issues.md#changing-what-was-read). If one has changed since, the request is refused and names the current value. |

Omitted fields stay as they are. Descriptions, assignees and the handover have commands of their own, because they need knowledge of the present text or a decision about running work. The state of an issue somebody else works on stays theirs.

- **All or none.** The edits are checked together against one state, with the relations as they are afterwards. A dependency can be turned around in one request, whatever the order of the entries. A refusal starts with `nothing changed`, names each issue with its mistakes and stays within 2 KiB. `--all-errors` shows the rest, `--check` validates without storing.
- **Repeating.** Every [history event](format.md) of the change carries short digests of the request and its edits. The same request is therefore recognized from every clone, for as long as the issues exist, and does not bring back what others have changed since. Other edits under an accepted key are refused. A refused request can be corrected under the same key. A request without any effect leaves no trace.
- **Sending back.** `{"id":17,"state":"todo","comment":"The second half is missing"}` returns finished or stopped work to the agents and says what is missing.
- **New issues along with edits.** `issues` takes rows as in a [plan](creation.md), each with a `ref`. The edits can name them, as in `"blocked_by":["@a"]`, and the reply gives their numbers. They are created after the edits, so a sub-issue takes over the priority and milestone that its parent has then. A refusal names them as `@a` too, because a refused issue has no number.
- **Closing several.** `{"id":17,"met":[1,2],"state":"done","comment":"Tested with cash"}` confirms the points, says how they were checked and accepts the issue, for each issue with evidence of its own. A claim of this session ends with it. Parts are judged before what they belong to, so their parents fit into the same request. Only claims of this very session count. An agent without a session ID cannot do this, and nobody ends the claim of a person this way. Work that somebody else has to review is [handed over](#several-handovers) instead.
- **Cost.** One call, one change of the shared state and one line of reply, compared with one of each for every issue. See the [measurements](../research/field-notes.md#twenty-eight-different-corrections).

## Several handovers

An agent that has finished several issues hands them over with `trk finish-many`, each with its own summary, `met` points and optional `pr`.

```sh
echo '{"issues":[{"id":17,"summary":"Receipts show EUR, tested","met":[1,2]},{"id":18,"summary":"Export has headers, tested"}]}' | trk finish-many -
```

- **Same rule as for one.** Each entry has to satisfy everything that [`trk finish`](cli.md) requires: the claim of this session, descriptions, decisions and criteria as they were read, and all points met. `met` counts only for its own issue. Parts of a claimed batch can go together with the batch, in any order.
- **All or none.** The entries are judged on the state written, each on what the ones before it leave. A refusal starts with `nothing handed over`, names every faulty issue and shows changed texts, so that one corrected request suffices.
- **Repeating.** No request key is needed, because the claim and the summary identify a handover. A repetition after a lost reply stores nothing, also if a reviewer has accepted an issue since.
- **Limits.** Review stays a decision of its own, for several issues with [`trk set-many`](#different-edits-in-one-request).
- **Cost.** One call and one publication for up to 50 issues, compared with one of each for every issue. Waiting notes of all these claims go along.

## Checks

| ID | Check |
| --- | --- |
| BE-01 | Different edits of several issues are stored in one change on every backend. `--check` stores nothing. |
| BE-02 | Independent mistakes, a value changed since it was read, a repeated issue and a loop formed only by the edits together are refused in one reply, and nothing is stored. |
| BE-03 | After a lost reply the same request from any clone changes nothing, also if others have edited the issues since. Other edits under the same key are refused. |
| BE-04 | A mistake in the last of 28 entries publishes nothing, and the corrected request is one change. |
| BE-05 | Points, evidence and acceptance of a parent and its parts are one change, whatever the order of the entries. It ends the claims of this session, and a repetition changes nothing. |
| BE-07 | If the state given for a batch or a parent would undo the one given for its part, or the other way round, the request is refused instead of naming both as changed. |
| BE-08 | Answers, returned work, acceptance with points or a reason, assignees, descriptions and new issues are one change with other edits, on every backend. One refusal stores nothing and names what somebody else has decided meanwhile. A repetition stores nothing twice, for each kind alone and from another clone. |
| BE-09 | Such a request ends or takes over no claim of others. An agent cannot answer a blocking question or accept work with open points by it. |
| BE-06 | Points that this session has not read are refused and shown, and the same request then suffices. An issue claimed by others keeps its state. |
| BE-10 | A row with an `id` under `issues` of `trk set-many` is an edit, the same request as under `edits`, and `trk finish-many` also takes the list alone. Any other row that belongs to another of the three commands gets one refusal of at most 200 bytes, which names the command and its form. This includes `edits` given to `trk finish-many`. An unknown field is refused together with the valid ones, named once. |
| HM-01 | Different evidence for several claims, or for the parts of a batch and the batch, is stored in one change on every backend. Waiting notes go along. `--check` stores nothing. |
| HM-02 | A changed description, an open point, a foreign claim and an unknown issue are refused and nothing is stored. Marks never reach another issue. |
| HM-03 | Repeating the request after a lost reply changes nothing, also if a reviewer has accepted one of the issues. |
