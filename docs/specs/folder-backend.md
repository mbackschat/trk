# Folder backend

The issues lie as files in the checkout and are committed with the code. Each version of the code then shows the issues that went with it.

```sh
trk init solo --key PAY --backend git-folder
```

## When to use it

| Situation | Backend |
| --- | --- |
| One person, one checkout, and the issues belong into the history of the code | `git-folder` |
| One person who wants the same list on every branch | [`sqlite`](sqlite-backend.md) |
| Several people or several checkouts | [`git`](git-backend.md) or [`server`](server-backend.md) |

## Files

| Place | Content |
| --- | --- |
| `.trk/records/PAY/issues/17.md`, `17.json` | An issue, [as in the Git backend](git-backend.md#an-issue-as-a-file). The name stays when the title changes. |
| `.trk/records/PAY/tracker.json` | Settings, members and issued numbers |
| `.trk/records/PAY/files/` | Contents of [attachments](issues.md#attachments) |
| `.trk/records/PAY/snapshot` | Identity, revision and the digest of every file |
| `.git/trk/` | The right to change this tracker, the newest state, its receipts and the copies of the last seven days. Git does not commit it. |
| `.trk/config.toml` | The entry of the tracker, to be committed |

1. Every change is in the files before `trk` says so. A reader sees the state before or after it. If a command is interrupted in between, the next one completes the files, and an interrupted `trk init` can be repeated.
2. `trk` never stages, commits, fetches or pushes here. You decide when to commit, and then the whole folder `.trk/records/PAY`. An ordinary push shares the issues with everybody who gets the code.
3. Change issues with `trk`, not in the files. [Notes](storage.md#confirmed-and-pending) wait on this computer until the next change, as with every backend.

## Branches

There is one newest state. A checkout with it can be changed, whatever its branch is called. A checkout with an older one can be read, and says so first. `--json` has no place for that remark and is refused with it, like every change and every `--check` of one.

| Situation | What happens |
| --- | --- |
| You finish PAY-17 on `feature` and go back to `main`, which shows it as Todo | Reading works. Every change is refused, also a new issue. The refusal names the branch where `trk` has last seen the newest state. |
| You merge `feature`, or bring only its issues with `trk doctor --repair` | `main` has the newest state and can be changed. |
| A claim or a note belongs to `feature` | It waits there. |
| You merge two branches that both have changes in the folder, also after bringing only the issues | Git reports a conflict in `snapshot`. `trk doctor --repair` writes the newest state, then `git add` the folder. |
| Files are missing, changed by hand, committed or reset only in part, or links | Reading and changing are refused with the names. `trk doctor --repair` writes the newest state again and keeps what was there in `.git/trk/`. It does not follow a link. |
| `git clean` has deleted everything before the first commit | `trk init NAME --key PAY --backend git-folder --existing` brings the entry and the files back. |
| A branch from before the tracker | `trk init` refuses its key. |
| `.git/trk/` comes from a backup and does not know the state of the files, or of the last change here | Reading only, on every branch. Nothing writes the older state over them, because the numbers in between would be given again. |
| You merge changes that another copy of the whole repository has made | Nothing is chosen for you. [Compare](#compare-two-versions) both sides. `git checkout --ours -- .trk/records/PAY` or `--theirs` says which side counts. |

Bringing only the issues onto a branch can show work as done whose code is not there. If hotfixes on older versions are frequent, `sqlite` suits better.

Commit before you switch, and finish or release what is claimed. A reset or `git clean` deletes what was never committed, but the newest state is still in `.git/trk/`.

### Compare two versions

`trk doctor --compare feature` shows what differs between this checkout and a branch or commit, also in a clone and during a merge. It changes and fetches nothing.

```text
theirs has revision 3 from another copy of this repository. Only one side can count: …
PAY-1 state: Todo here, Done there; priority: High here, Low there; description
PAY-2 is another issue there: "Fix login" here, "Export data" there
only here: PAY-3
```

1. The first line says what the other version is and how to go on: the same state, another state of the same copy, or changes from another copy.
2. Up to 30 issues are shown with their fields. Further ones are named. Long texts are only said to differ.
3. A version that does not exist here, one without this tracker, one with another tracker under the same key and an incomplete one are refused with the reason. None of them looks like "no difference", and a file that cannot be read never means that a number is free.
4. The comparison is for a person who decides. A state on another branch claims nothing and finishes no blocker here.

## Moving to a team

`trk move solo team --backend git --remote origin --preview` shows the number of issues, the resolved address without a password, the new entry and an approval. The same command with `--apply APPROVAL` does exactly that. For this backend the preview is required, for the [others](trackers.md#creating-and-moving) it is offered.

| In the way | Until |
| --- | --- |
| The checkout is older, or files are not committed | The newest state is here and in a commit |
| Somebody works on an issue, or an edit, a note or a reply is unsettled on this computer | It is finished or released |
| Another branch has changes of the same tracker from a copy of the repository | Somebody has decided which one counts |
| The remote is read from one repository and written to another, as in a fork | There is a remote of its own for the tracker |
| There is a tracker in the new place, or it cannot be reached | Another place is chosen |

- Another issue, another address behind the same remote name or another setting makes the approval invalid.
- After an interruption, repeat the command. It continues to the same place only. If only the reply was lost, it says that nothing was left to do.
- Afterwards the folder is an archive. Commit it with the new entry. Older branches still show their state, name the new tracker and cannot open the old one again, and neither can `trk doctor --repair` or `trk init`.

## Limits

- Only the checkout in which the tracker was created may change it, also after it was renamed. As long as that one exists, another [working copy](https://git-scm.com/docs/git-worktree) and a copy only read.
- A clone never gets the right to change the tracker by itself. [Move](#moving-to-a-team) the tracker before a second computer or person joins. If the first computer is lost, so is that right, and the issues can only be read. Its backup has to include `.git/trk/`.
- Two computers with a copy of the whole repository, `.git` included, both have the right. As soon as the changes of one arrive at the other, that one only reads. Until then nobody can notice it. The same holds after all of `.git/trk/` was restored from a backup, as long as only a branch of the same age is checked out.

If every branch could change issues, the same number could be given twice, and an issue could be claimed on two branches. We accept that an older branch has to wait, because a claim must hold.

## Checks

| ID | Check |
| --- | --- |
| FB-01 | A claim, a note and a handover take the calls and the replies of SQLite, stage and commit nothing, and the [storage checks](storage.md#checks) pass. After an interruption at any point the next command completes the files. |
| FB-02 | An older checkout, a clone, a copy and a second working copy can be read and not changed, also within the time in which a copy counts as recent. A refusal of at most 240 bytes names the branch and the way out. A mix of several states is refused with the files. Numbers are never given twice. |
| FB-03 | A populated tracker moves with two commands, however many issues it has: a preview, which changes nothing, and its approval. A later change, another address, open work and uncommitted files stop it. After a lost reply or an interruption the same command completes it or says that it is done, with at most 160 bytes. A new clone has the same records, history, numbers and attachments. |
| FB-04 | After the move, the old configuration, an older branch, `trk doctor --repair` and a branch without the tracker cannot open the old one again. An older state cannot be moved. |
| FB-05 | A comparison with another version names the issues that differ with their fields, those on one side only and a number that two issues have. It changes nothing. A missing version, one without the tracker and an incomplete one are three different refusals. |
