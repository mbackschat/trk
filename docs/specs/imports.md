# Importing from other trackers

`trk import FILE --from github|linear|csv` reads what another tracker has exported and stores it as described under [Import](trackers.md#import). trk fetches nothing itself. A Backlog.md folder has its own [converter](../cookbook.md#backlog), whose result follows the same rules for identity, numbers and withdrawing.

```sh
trk import issues.json --from github --map map.json --check
trk import issues.json --from github --map map.json
```

`--check` stores nothing and says what the import would do and what does not fit. The second call says the same and stores everything or nothing.

| Source | File |
| --- | --- |
| `github` | `gh issue list --state all --limit 9999 --json number,title,body,state,stateReason,url,labels,assignees,author,milestone,comments,createdAt,updatedAt,closedAt`, or a list from the REST API, which has no comments |
| `linear` | The [CSV export](https://linear.app/docs/exporting-data) of a workspace, team or view |
| `csv` | A table with a header, separated by commas or semicolons |

## Mapping

The names of people, states and labels differ between trackers. `--map` takes JSON from a file or directly:

```json
{
  "states": {"QA": "review", "Someday": "backlog"},
  "people": {"octocat": "anna", "old-colleague": null},
  "labels": {"kind/bug": "Bug", "wontfix": null},
  "priorities": {"P1": "high"},
  "columns": {"Key": "id", "Epic": "parent", "Votes": null},
  "only": {"Team": ["Payments"]},
  "name": "jira"
}
```

| Part | Without a mapping |
| --- | --- |
| `states` | A state of the same name here. Open and Triage become Backlog, In Progress needs a person here, Closed and Completed become Done, Not planned becomes Canceled. Any other name stops the import. |
| `people` | A member of the same name is assigned. Nobody becomes a member through a file. Others are named in the reply and kept as text. `null` leaves somebody out. |
| `labels` | The same name, and the reply names new ones. `null` leaves a label out. |
| `priorities` | Urgent, High, Medium, Low, none, or 1 to 4 and 0. A label named here becomes the priority. |
| `columns` | Common headers are recognized. Another column with content is kept as a comment, `null` drops it. Fields: `id`, `title`, `description`, `state`, `priority`, `estimate`, `due`, `assignee`, `lead`, `author`, `labels`, `milestone`, `parent`, `blocked_by`, `related`, `duplicate_of`, `links`, `url`, `criteria`, `created`, `updated`, `completed`, `canceled`. |
| `only` | All rows. Otherwise those with one of the values, for example one team. |
| `name` | `linear`. Give a second workspace another name, because both can have an `ENG-12`. For a table it is the `url` column. A table without one needs a name, because the source of each issue begins with it. |

## Rules

1. **Identity.** Each issue keeps where it came from as a link, such as `https://github.com/acme/pay/issues/12` or `linear:PAY-12`. Another link to the same address means nothing. By this link, and not by number or title, a repeated import knows it again. It adds only issues that are new in the file and changes nothing on the others, whatever was edited on either side. The reply counts those that have another title by now. A new issue can refer to one that an earlier file has brought, which then shows the relation too. `trk ls --link linear:PAY-12 --all` finds an issue by it. This is a migration and no synchronization.
2. **Numbers** stay if they are free. If one is taken by another issue, or if two teams have the same one, nothing is stored. `--renumber` then gives new numbers to exactly these, and parents, blockers and relations follow. The same option is needed again when the import is repeated with new conflicts.
3. **People and dates.** Dates of creation and completion, comments with author and time, and who has filed the issue are kept. `trk mine` shows filed issues to the member that the mapping names.
4. **Nothing is lost silently.** What has no field here becomes one comment on the issue. The reply counts each kind with up to three examples: unmapped people, columns, references to issues outside the file, relations that trk does not allow, such as a parent that blocks its own part or a loop, pull requests, comments that the file does not have, and linked files that stay behind the login of the other tracker. Problems that need a decision are named together, five kinds at most, and nothing is stored.
5. **Withdrawing.** `trk import FILE --from … --withdraw` cancels the issues of this file on which nobody has worked. It names those that stay: somebody has changed, claimed, discussed or asked something, open work waits for them, or somebody's own issue was closed as a duplicate of them. Issued numbers never become free again. A later import of the same file does not bring them back.
6. **Safety.** Nothing in the file is executed, no link is opened, and no issue becomes claimable that was not Todo there or in the mapping. Private teams are not in an export of Linear unless its author can see them. Look at `--check` before a private export goes into a shared tracker.

Not read: attachments, reactions, cycles, projects, customer requests and project boards. A column or field for them is named in the reply. Map a project column with `"columns": {"Project": "milestone"}`, if that is what it is for you.

## Checks

| ID | Check |
| --- | --- |
| IM-01 | A GitHub export keeps number, address, author, dates, comments and milestone. Pull requests, missing comments and unknown people are counted. An unknown state stops everything. |
| IM-02 | A Linear export and a table with own headers become issues with family and relations. Quoted, German and older dates and tables are read, and whatever has no field stays as text. |
| IM-03 | A repeated import adds only what is new and changes no later edit, also after issues got other numbers. Two sources with one number or one title stay two issues. |
| IM-04 | Withdrawing cancels only issues that nobody has touched and no open work needs, can be repeated, and is not undone by another import. |
| IM-05 | One preview and one import, with a reply below 1,200 bytes for 200 issues that all have the same problem. |
