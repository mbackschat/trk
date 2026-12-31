# Comments and discussions

A comment has a number that never changes. Others can reply to it, its author can correct it, and it can wait for somebody until it is settled.

```text
$ trk comment PAY-17 "30 s or 30 ms?" --on "after 30" --open
PAY-17/C3 added
$ trk comment PAY-17/C3 "Seconds, now in the text" --resolve
PAY-17/C4 added
```

| To do | Command |
| --- | --- |
| Say something | `trk comment 17 "text"` |
| Ask for a change or an opinion that must not be forgotten | `trk comment 17 "text" --open`, with `--on "passage"` about one passage of the title, description or points |
| Reply | `trk comment 17/C3 "text"` |
| Settle it, with or without words | `trk comment 17/C3 "text" --resolve` |
| Take it up again | `trk comment 17/C3 "text" --open` |
| Correct your own comment | `trk comment 17/C3 "text" --edit` |
| Agree without words, or take it back | `trk comment 17/C3 --react 👍`, `--unreact 👍`. Without `/C3` it is about the issue |
| Make an issue of it | `trk new "title" --from-comment 17/C3` |
| Read one discussion with all earlier texts | `trk show 17/C3` |
| Find what is open | `trk ls --has open-discussion`, as data `trk show 17 --json discussions` |

1. `C3` is the third thing that was said on the issue. The list only grows, so the number holds after replies, corrections, other changes, `trk move` and for comments from before this feature. A reply to a reply belongs to the same discussion.
2. `trk show` and `trk next` show open discussions before the issue, each with its first comment and the last five replies. A settled one counts as ordinary comments, of which only the last two are shown. After a review, the next run gets its first comment and how it was settled. So a claim does not repeat what is settled.
3. A comment is open only after `--open`, and an ordinary reply changes nothing about that. An open discussion delays no claim, no handover and no approval, and it starts nothing. What must be decided before work goes on is a [question](issues.md#questions-and-decisions). What sends work back is `trk answer`.
4. Settling refuses if a reply has come that this computer did not have yet, and shows it. The confirmation names the last reply before, so that you notice one that you have not read.
5. A passage is copied exactly, and it stays with the comment when the text changes. What it was about is then in `trk show 17 --versions`.
6. A correction takes the place of the text everywhere and is news for the claim. Only the author can correct. A person and their agent are two authors. The summary of a handover, the reason of a stop and notes stay as they were said.
7. Nothing deletes a comment. Settling ends a discussion, and a correction can withdraw a text. The earlier text stays readable, and in Git it stays in any case, so a secret that got into a comment has to be replaced where it is used.
8. **One comment makes one issue.** The new issue quotes the comment with its name and is related to its issue. The comment remembers it: `trk show 17/C3` ends with `became PAY-20`. A second attempt is refused and names the first, whoever makes it, unless that one was canceled. For two issues from one comment, use `--relates` for the second.
9. **A reaction is one emoji by one person** or by one person's agent. Giving it twice changes nothing, and everybody takes back only their own. It is no approval: no state, claim, point or decision depends on it, and it is no news for the run that works on the issue. `trk show 17/C3` shows it at the comment, `trk show 17` that of the issue. A comment has at most 12 different ones.

Older versions of `trk` show replies and corrections as further comments and keep them.

## Checks

| ID | Check |
| --- | --- |
| CL-55 | A comment keeps its number, author and order after replies, corrections, a change of priority, simultaneous comments and a move. A discussion is open exactly from `--open` to `--resolve`, and can be opened again with everything that was said. |
| CL-56 | Settling after a reply that the writer cannot have read refuses with this reply. Two corrections of the same text do not replace each other, and nobody corrects the words of others or of a handover. |
| CL-57 | Open discussions come with the claim and with `show`, once and before the issue. Settled ones do not add to it. A reply and a correction reach the run that works on the issue. |
| CL-72 | One comment becomes one issue, also for two people with outdated copies on every shared backend. Both ends can be found after titles and texts have changed. |
| CL-73 | A reaction counts once for each person, only its author can remove it, and it stays in the history. It changes no state, point or claim, and an issue without reactions reads as before. |
