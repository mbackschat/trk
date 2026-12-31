# Git backend

Tracker data lives on a dedicated branch in [the project's repository or a separate Git repository](trackers.md#choosing-a-git-repository). The branch defaults to `trk` and starts with its own history. Repositories can hold several tracker branches. A push must match the expected tip, as [storage](storage.md#the-contract) requires.

## Rules

- Never touch the working tree, the index, the current branch or the user's git settings. Everything uses a separate area for each tracker under `refs/trk/<name>/` and `<git directory>/trk/<name>/`. All worktrees of a clone share it. `trk init` is the exception: it writes `.trk/`.
- Use the installed `git` program, version 2.31 or newer, so existing credentials, SSH keys and proxies keep working. `trk` never answers a password prompt: an SSH agent or a credential helper must be set up.
- Git counts as stuck when the network is silent for 30 seconds, or for the tracker's `timeout_seconds`. It is then stopped together with its helper processes. A slow transfer that still moves is not cut off.
- Never force-push, except in `trk compact`.
- Do not run the project's git hooks for pushes to the tracker branch. They check code and would slow down every claim.
- One process at a time writes to a tracker from each clone. Others wait for a lock, which is released if its holder dies. The dead holder's `git` may live a little longer, so nothing it still does may affect the next command.
- One command is one commit. Its message names the issue and the change, and carries the command ID. An ordinary `git log` on the branch is a readable activity log.
- Git's own merge is never used.
- A fresh read still fetches the configured remote. When the fetched tip equals the local copy's revision, return an empty update without comparing the commit to itself. Do not start a batch object read for an empty list.

## Layout

```text
tracker.json             format version, key, next number, states, labels, members, settings
issues/0000/17.md        one issue for people to read: fields, description, progress, comments
issues/0000/17.json      what that file does not say: ID, runs, history and dates of changes
issues/0001/117.md       100 issues per folder
```

Folders of 100 keep each commit small; one folder with tens of thousands of files would be written again with every change. Files use the number without the key, so renaming the key touches one file. JSON has one field per line for readable differences. The settings are JSON only. An unknown newer format version is refused with a request to update `trk`.

### An issue as a file

```markdown
---
title: Refund receipts show the currency
state: review
priority: high
assignee: anna
labels: [api, receipts]
milestone: M3
part of: 12
blocked by: [4, 5]
links: [pr https://example.invalid/1]
created: 2026-12-28T00:36:46Z
---

The description.

## Done when

- [x] a test covers EUR and USD

## Plan
## Next step
## Notes
## Comments

### anna (claude), 2026-12-28T00:36:46Z

The comment.
```

The owner prefers Markdown for reading (2026-12-28): in JSON a description is one long line, on the git host and in every difference. Commands, `--json` and the other backends do not depend on it.

- **Nothing is lost.** Before a file is written it is read back. A field that does not come back exactly the same goes into the JSON file, which wins. So a text may contain whatever it likes.
- A line in a text that looks like one of our headings gets a backslash before it, which Markdown does not show.
- The fields are valid YAML, so that git hosts show them as a table. `trk` reads only the forms that it writes, and lists without brackets.
- The JSON file says that a Markdown file belongs to it. If one of the two is missing, was replaced by a complete one, has a section twice after a merge, or was saved in another encoding than UTF-8, the issue is damaged, and `trk` does not go on with half of it. An issue that has only a complete JSON file is read from that.
- [Repair](repair.md#checks) reads both paths at the same parent revision of a deletion. Keep evidence of the latest deletion even if its parent is unreadable. Recover a complete version only within the latest uninterrupted sequence of records at that path. Deleting the two halves separately and replacing them with a single JSON record must both preserve a recoverable version (RP-09).
- People change issues with [`trk edit`](cli.md#editing-texts), which checks the rules and records who changed what. A change made in the file on the branch counts too, but without that. What it breaks, [`trk doctor`](repair.md) finds.

### Files

An [attachment](issues.md#attachments) has a commit of its own without a parent, always the same for the same content, under `refs/trk-files/<branch>/<sha256>`. The push that names it carries the reference and the branch with `--atomic`, so there is one push and nobody sees one without the other. A host without atomic pushes refuses attachments and nothing else. Without a remote, one `update-ref` transaction does the same. The reference is offered by its commit, so a content that a cleanup has removed in the meantime comes back with the change that names it.

Neither a clone nor `trk` fetches these references, only `trk files --get` does, and then only the chosen ones. A mirror clone copies them all, so it is a complete backup. A bundle of the branch alone is not. `trk compact` deletes the references of contents that no issue needs. The host removes the bytes with its own garbage collection, and clones that have fetched one keep it.

**Open.** No hosted service has been tried. [gittuf](https://gittuf.dev/documentation/contributors/manual) documents references of its own on GitHub. GitHub refuses single files over 100 MB, and `trk` those over 20 MB.

## Setup

[`trk init`](trackers.md#creating-and-moving) creates the branch and pushes it when the tracker has a remote. It refuses to create over an existing branch. Every command checks for `tracker.json` before writing. A clone with the named remote needs no further setup. A missing explicit remote is an error with instructions to add it. The first sync fetches only the active tracker's branch.

Successful setup and moves name the selected remote and branch or the local branch and explain who can see and change the tracker.

- Everyone who can read the tracker repository can read all issues, notes and comments. A separate branch does not give separate read permissions. In a public repository they are public.
- Everyone who can push can change them. Names in the history come from each member's git identity and are not verified.

If the host's rules forbid direct pushes to new branches, `trk init` shows the host's message and names the branch that needs an exception.

## Growth

A normal full network clone downloads the branches of the cloned repository. A dedicated remote keeps tracker objects out of a code-only clone. Once a user syncs the tracker those objects live in the project's local object store too. Measured on 2026-12-27 with synthetic text, 500 issues a day and four shared writes each, after 25 working days (12,500 issues, 50,000 commits):

| | Size |
| --- | --- |
| Current records only | 23 MiB |
| With history, as written | 108 MiB |
| With history, repacked thoroughly | 54 MiB |

Without cleaning up, that is roughly 0.5 to 1 GB a year. `trk compact` replaces the history of the branch with one commit holding the same data. Issue history is part of the issue files and stays. At this load, run it about once a month; `trk` suggests it from 50,000 commits (*initial*).

A person runs it. The old branch is saved as a bundle in the clone. A clone without the whole history of the tracker, such as a shallow one, is refused. Other clones notice the replacement and take over the new branch, and a command in flight repeats itself. The newest 500 distinct command IDs survive as exact receipt lines in the new commit body. Count the IDs in a previous compaction individually and skip commits without receipts. A summary or a prefix cannot serve as a receipt. A miss after history replacement leaves the outcome uncertain unless the original revision is still an ancestor. [Retry rules](storage.md#running-a-command) cover stored and in-flight attempts.

Deleted text stays in the branch history until compaction, and the host may keep it for longer.

## Load

The design target is **500 issues a day from five machines** on one tracker. Several trackers do not compete with each other, because each has its own branch. At four shared writes per issue, that is 2,000 pushes, or one every 14 seconds in an eight-hour day.

That is well within reach. Measured once on 2026-12-27, with a remote on the same disk and therefore without the network, on a branch with 12,500 issues and 50,000 commits: a first sync takes 0.8 s, a sync with one change 0.14 s and a commit 0.21 s. Ten writers that never pause stored one to four changes per second together, and some waited over eight seconds. So git suits this load, but not constant simultaneous writing.

Tried on 2026-12-28 with a private repository on GitHub over HTTPS and two clones: the host accepted the new branch, gave two simultaneous claims different issues, accepted the replaced history of `trk compact`, and started no builds. Hosts with rules for branches, such as a company's Bitbucket, may refuse the replaced history; the error then shows the host's words.

## Checks

| ID | Check |
| --- | --- |
| GB-01 | The [storage checks](storage.md#checks) pass with separate clones and a delayed remote. A warm fresh read checks the remote without redundant ancestry, tree or object work for an unchanged tip. A later change in another clone becomes visible on the next fresh read. |
| GB-02 | Apart from `trk init`, no command changes `git status`, the current branch, the index or the git settings. |
| GB-03 | A command killed at any point leaves the shared state valid and the next command working. |
| GB-04 | While one clone compacts, others keep working without losing an acknowledged change. |
| GB-05 | A real host accepts creating the branch, simultaneous claims and compacting. Checked by hand, because ordinary tests stay offline: GitHub on 2026-12-28. |
| GB-06 | It works in a fresh clone, a shallow clone, a single-branch clone and a worktree. |
| GB-07 | Pointing the configuration at a code branch is refused without writing to it, also by `trk compact`. A missing or malformed commit base is stale. Never treat a tree as a commit. |
| GB-08 | A silent or stuck connection ends the command within its time limit. An unclear answer to a push is looked up, never reported as refused. |
| GB-09 | An issue reads back from its files exactly as it was written, whatever its texts contain. |
| GB-10 | Two clones share claims and the same local Markdown view with either Git destination. A missing named remote gives one actionable error and cannot fall back to the project. Setup identifies the actual destination including a local branch. |
