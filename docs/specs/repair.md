# Repair

`trk` stores a change completely or not at all, so its own commands leave no broken data. People and agents can still change the storage without it: they edit files on the tracker's branch, resolve a merge there, or delete the branch as unused. Then `trk` must lose nothing, name the problem and offer a way back.

| Command | Effect |
| --- | --- |
| `trk doctor` | Checks the whole tracker and says what a repair would do. Changes nothing. Exit code 1 if there is something. It also names what nobody but a person can put right and what damages nothing, such as [two decisions with one number](decisions.md#all-documents). |
| `trk doctor --repair` | Repairs everything that has a safe answer, as one change, and reports each step |
| `trk doctor --repair --from-copy TOKEN` | Approve the earlier local versions named in a refusal. Check for newer versions on other machines first. |
| `trk doctor --accept-lost PAY-2` | Give an issue a new ID after its original one is lost and no copy has it. A person first checks that no issue was created twice. The change is recorded as a comment. |
| `trk doctor --compare VERSION` | Shows what differs from another branch or commit if the issues are [files in the checkout](folder-backend.md#compare-two-versions). Changes nothing. |
| `trk doctor --restore` | Puts a deleted tracker back from this clone's copy |

## While something is broken

- A record that cannot be read arrives in the local copy as text. Commands that need it stop and name `trk doctor`. Others go on.
- A record counts only under its own name. Content with another issue's number is damage and never replaces that issue. Other files on the tracker's branch are ignored.
- Treat an unsupported format as a compatibility boundary. Use a compatible release. Repair checks the current settings before consulting history and cannot restore settings across a more recent, incompatible version. Recheck a local copy before publishing it to an empty store.
- `trk new` checks that its number is free, whatever the counter says. Otherwise a counter that was set back would make it replace an issue. After an interrupted create, a missing or unreadable identity could hide the original. If the ID is absent and issued numbers lack their identities, stop and name `trk doctor`. A new unrelated idea can still be recorded when the surviving records agree with the recorded ranges. Check every surviving issue path and the targets of parent, blocker, related and duplicate links against the ranges before allocating or filling a gap. This includes closed issues and links made during import. An older copy of the settings could otherwise redirect a missing blocker to unrelated work.
- A newer revision can remove an issue without supplying its last contents. Preserve the earlier local version through inspection, ordinary refresh and failed repair. Neither inspection nor an ordinary repair may silently restore it. Name every affected issue and return approval bound to the exact earlier versions, actor, tracker, current records and revision. A different set needs fresh approval. Missing proof or unreadable evidence still requires a trusted copy. A successful restoration invalidates the approval.
- Nothing repairs itself silently. One repair is enough for the whole team, because it is an ordinary change.
- `trk doctor` reads the whole storage again instead of trusting the local copy, because somebody may have edited an SQLite file in a way that a sync cannot notice.

## What a repair does

| Problem | Repair |
| --- | --- |
| The content is no JSON or Markdown that `trk` can read, or has git's marks for two versions in it | The last readable version, if the backend keeps older ones, as git does. Otherwise an issue in Needs Attention that has the whole text as its description. |
| A field has a value of the wrong kind, or a required one is missing | Only this field comes from the last readable version. Without one it is removed, and its old value is kept in a comment. Of a claim or run only the wrong value goes, so nobody loses work. |
| The issue's number does not fit its place | It gets the number of its place |
| An issue is missing although its number was given out | Its last version, from git's history or this clone's copy. Check deletion history in both doctor modes even if the remaining issues agree with the current settings. Follow links from the recovered issue and restore the corresponding number reservations in the same repair. If a declared or referenced issue is missing and no trace remains, keep references and ask for a trusted copy. On older trackers report unreferenced gaps as ambiguous. See [imported numbers](trackers.md#import). |
| Several records have the same issue ID | Report their numbers and leave restoration to a person with a trusted copy. Choosing one could redirect a retry. |
| Somebody changed a record in an SQLite file directly | It is stored again, so that the other clones learn about it |
| States, `finish_state` or the next number in the settings make no sense | Only these come from the last readable version, otherwise they get their usual value |
| The settings cannot be read at all | Use the nearest recoverable settings and preserve the allocation policy even if a different field is invalid. If that is impossible, restore a trusted copy. |
| The next number is in use | One more than the highest number |
| Unknown state | The state with that name, otherwise the one that fits the dates, otherwise Needs Attention |
| Claimed, but not in In Progress | In Progress again, so that nobody loses work. If the issue is closed, the claim ends. |
| Dates that do not fit the state | They follow the state |
| Relations to impossible numbers or to the same issue, or known to one side only | Removed, or added on the other side |
| A milestone that does not exist | The issue belongs to none |
| Parents that form a loop | The last parent is removed |
| Issues that wait for each other, a batch within a batch, a sub-issue and its parent that block each other | Left to a person, who knows what is meant. The advice names a relation that exists. |

An issue that could not be read gets a comment that starts with `trk doctor:`. All other changes to issues appear in their history as usual, except corrected dates. The unreadable content itself stays in the branch's history until `trk compact`.

Agents may repair, because nothing is lost by it. Restoring is a person's decision: a wrong branch name in the settings looks the same as a deleted branch, and putting the tracker there would split the team. `trk` cannot check who decides, so the error says so, and `--restore` never writes over anything that exists. It also refuses if this clone's copy has another key. Files that SQLite has left beside a deleted database are renamed, because SQLite would mix them into the new one.

An older but complete state, for example after somebody has pushed an old branch by force, cannot be recognized. Everything looks right then.

## Checks

| ID | Check |
| --- | --- |
| RP-01 | A new issue never replaces another one, whatever the counter says. |
| RP-02 | An unreadable issue or unreadable settings are named and come back in their last readable version. Without one, the text of the issue is kept. |
| RP-03 | A field with a wrong value costs only this field, and its value can still be read. |
| RP-04 | After a repair the check finds nothing more, and contradictions end without taking work away from anybody. |
| RE-02 | Report a [duplicate cycle](issues.md#relations) in both doctor modes. Resolve display names before checking the graph. Preserve every edge until a person chooses an original. Never convert an alias to Duplicate without its original. Refuse to restore a cycle or a target at the wrong address from the local copy. |
| RP-05 | A deleted tracker comes back from a clone with every backend, never over an existing one. |
| RP-07 | Every writer respects an incompatible format. Recheck registration, move, restore, repair and each attempt to compact. A refusal preserves shared records, history and interrupted claims. |
| RP-08 | Neither other files on the branch nor content in the wrong place replace an issue or stop a command that does not need them. |
| RP-09 | A deleted issue comes back with its relations. All files of a recovered Git issue must belong to one revision, even after a change of representation or deletion in stages. When a deletion follows damage, use the last readable version from that issue's history. Refuse when no complete version remains or its known identity disagrees. Never fall back through a prior deletion. |
| RP-13 | A detectably damaged, deleted or duplicate identity, including a reset allocator, an invalid UUID or a missing number, cannot redirect or duplicate an interrupted creation. Unrelated new ideas still work. Both doctor modes preserve and name duplicate records. |
| RP-14 | Report a run ID shared by two issues in both doctor modes. Preserve the records and refuse to infer which issue held the claim. Ignore scalar entries in an unrelated closed issue's run history during ID lookup and let doctor diagnose them. An issued or referenced number with no identity prevents ruling out a prior claim. Restore the missing record before retrying the claim. |
| RP-15 | Check every issued range including very high numbers. An ordinary gap needs no repair. An absent issued number or an undeclared record cannot make a repeat look like a new request. An ambiguous legacy gap cannot authorize reuse. When an earlier settings record or a surviving relation reveals a missing dependency, use available deletion history in the same repair. An earlier verified relationship in the history and a deletion marker without a recoverable record both count as evidence. A valid reference remains evidence even when a restored counter and all remaining paths agree. Refuse to unlink a missing target. Look for independent deleted records even when settings and references no longer name them. A sparse legacy gap cannot displace that evidence from the diagnostic. |
| RP-10 | Repair broken settings without moving issues to other states. Refuse duplicate state keys or milestone numbers without overwriting either definition. |
| RP-11 | Direct edits of the storage are found, even if a sync does not notice them. Keep local evidence when an incremental refresh or an inspection sees a deletion without contents. Preserve it through a refused or failed repair. A prior local version can support an explicit repair with a warning that later changes may be missing. A replacement at that path or a change of history ends the earlier evidence. |
| RP-12 | A sensible change in an issue's Markdown file counts, and a broken or deleted file costs at most later changes. |
| RP-06 | After any command of `trk` there is nothing to repair. |
