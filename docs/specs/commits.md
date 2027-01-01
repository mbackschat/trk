# Commits and release notes

How `trk` reads issues from the commit messages of the local repository. Nothing here changes an issue, asks a Git host or costs an agent a call while it commits. The checks for this are GC-01 to GC-06, FE-01, FE-02, SF-01 and SF-02.

## Finding issues and commits

| Command | Answer |
| --- | --- |
| `trk commits 17` | The commits on all local branches that name the issue or a part of it, in every repository of this computer that [shares the tracker](storage.md#several-repositories-on-one-computer) |
| `trk commits v1.2..HEAD`, `trk commits 1a2b3c4` | The issues that these commits name, with their state. A hash is found in each of these repositories, a range only in the present one |

A commit names an issue with its whole ID, `PAY-17`, in any case, anywhere in the message. A branch name such as `anna/PAY-17-round` in the message of a merge counts. After one of the words that Linear and Git hosts know, such as *Fixes*, *Closes* or *Resolves*, the commit closes the issue, also in a list: `Fixes PAY-1, PAY-2 and PAY-3`.

1. IDs with another key, in quoted lines, in code and in the title that a revert repeats do not count.
2. A commit that was reverted is shown as reverted and closes nothing. If the revert was reverted, it counts again.
3. A rebase leaves copies of a commit on other branches. The same author, time and title are shown once.
4. The commits of the tracker's own branch are left out.
5. If several repositories share the tracker, each commit names its own, and the last line says which ones were searched. That costs one Git process for each. One without a Git history is named, and one that was deleted is left out.
6. `(not pushed)` stands behind a commit that no remote branch has, as far as this clone knows. A repository without a remote says nothing.

`trk finish`, `trk release` and `trk stuck` say so in one line, because whoever goes on or reviews it may sit at another computer: `not pushed yet: 2 commits in core (3f2a91c0 on main), 1 commit in client (77ab01c2 on issue/PAY-17)`. It is a remark and refuses nothing. It costs one Git process for each repository with a remote, and none without one.

A closing word is evidence that somebody claims to have finished. It proposes the next command and never carries it out: criteria, a review and a claim that somebody else holds stay as they are. `closing_words = false` in `.trk/config.toml` leaves out the proposal.

## Finished, but not in this branch

The tracker knows for everybody at once that an issue is Done. It does not know whether its code is in this checkout. So a claim of an issue whose blockers are finished looks for their commits and adds a remark:

```text
PAY-1 is Done, but 2 of its commits are not in this branch: 3f2a91c0 on issue/PAY-1. Merge that first, or start from there
```

1. It is a remark and the claim stays, because the work may be needed only for reading.
2. If any commit in this checkout names the blocker, nothing is said. After a squash or a rebase the old commits stay on their branch, and a remark about them would be wrong. Commits that were taken back there do not count.
3. Only the blockers of the claimed issues and the parts of a batch are looked at, on local branches and on those that Git has fetched. Nothing is fetched for it. Work without a commit that names its issue is not noticed.
4. The other repositories that share the tracker are asked too: `PAY-1 is Done, but its commit is not in the branch checked out in core: 3f2a91c0 on issue/PAY-1`. Whether the work needs it there, the agent decides.
5. `trk show 2 --json blockers_elsewhere` gives a program the number, the commits, the newest one and its branch. `trk tui` shows the same words beside the issue.

**Cost.** One Git process if there is a finished blocker, which looks only at commits that this checkout does not have. Only if it finds some, a second one asks whether others here name the issue. The same again for each further repository. Without a finished blocker there is none. [Backlog.md](https://github.com/MrLesk/Backlog.md), which keeps its files in the branch, made us aware of this case.

## The same files

Two agents on different branches can change the same file and find out only when somebody merges. If an open issue has commits that are not in this checkout, a claim and a handover compare the files:

```text
PAY-3 (ben, In Progress) has changed the same files, not merged yet: src/cart.rs, src/tax.rs on origin/issue/PAY-3
```

| Compared | With |
| --- | --- |
| At a claim: files that the text of the issue names, and those that its earlier commits have changed | Files in the commits of every other open issue that somebody has begun and that this checkout does not have, on local branches and on those that Git has fetched |
| At a handover: files that the commits of this issue have changed | The same |

1. It is a remark and refuses nothing. Often both changes fit together, and whoever merges second should know.
2. Only work that is not merged counts. In our own tracker 77 of 100 pairs of issues have a file in common (2026-12-31, 75 issues), so a remark about merged work would always be there and say nothing. After a squash the old commits stay on their branch, so those from before the newest commit here for the same issue count as merged.
3. At most three issues and three files of each are named, those first that the fewest issues have changed.
4. Nothing is fetched for it, stored or pushed. Changes without a commit, and commits that name no issue, are not noticed.
5. `trk tui` shows the same words beside the issue, and `trk show 2 --json same_files` gives a program the numbers, files and branches.

**Cost.** One Git process, and only if another open issue has been claimed at some time. It is the same one that looks for [finished blockers](#finished-but-not-in-this-branch). A second one reads what this checkout has of these issues, only if there is unmerged work to compare with. In our own repository, with 315 commits, each takes 0.01 to 0.03 s (2026-12-31).

## Release notes

`trk changelog M5` writes the notes for a milestone, `trk changelog v1.2..HEAD` for the issues that a range names. For a milestone, commits in every repository that shares the tracker count, a range belongs to the present one. The result is Markdown, or data with `--json`.

1. Only completed issues are delivered. Each has its title, the beginning of its handover summary, its links and what it breaks. `--full` gives whole summaries.
2. *Breaking* comes from `BREAKING CHANGE:` or a `!` in a commit that names the issue, or from a label with that word.
3. Canceled, duplicate, reopened and unfinished issues are listed with their state as not included. A completed issue without a summary, link or commit is named, so that nobody takes its state for proof. The notes say what is finished now: after an issue of an earlier release was reopened, they leave it out. What was published then is the text that you published.

## Compared with Linear

Linear [links commits](https://linear.app/docs/github) through an app on the Git host. It starts an issue on push and completes it on the default branch. It [collects release notes](https://linear.app/docs/releases) from the issues of a release. trk works offline, before any push and without a pull request, and a word in a commit cannot skip a review. It does not notice a commit by itself: somebody has to ask. Release stages are not part of this.

## Checks

| ID | Guarantee |
| --- | --- |
| GC-01 | Only whole IDs with the tracker's key count, outside quotations and code. Closing words hold for a list and end with it. Marks of a breaking change are recognized. |
| GC-02 | Commits are found from the issue and issues from a commit or range, with unknown, reverted and rebased ones told apart, in one Git process. |
| GC-03 | Closing words change neither state nor claim nor points, and the proposal can be turned off. |
| GC-04 | A changelog reports only completed issues with outcome, links and breaking changes, and names the others and missing evidence. |
| GC-05 | A commit that no remote has is marked, and a handover, a release and a question to a person name such work with the repository. One Git process for each repository with a remote, none without one. |
| GC-06 | The commits of an issue include those of its parts at any depth. |
| FE-01 | A finished blocker whose commits are only on another branch is named with a commit and a branch, by a claim, for a program and on the screen. One that is merged, squashed, rebased, taken back or without commits is not. |
| SF-01 | A claim and a handover name an open issue whose commits elsewhere have changed the same files, with files and branch. Merged work, closed issues, the issue itself and the tracker's own branch are not named. |
| SF-02 | The claim and the handover succeed in all cases. Without another open issue that somebody has begun there is no additional Git process. |
| FE-02 | The claim succeeds in all cases. Without a finished blocker there is no additional Git process, and one if nothing is missing. |
