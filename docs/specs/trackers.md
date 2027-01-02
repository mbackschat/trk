# Trackers

A tracker is one set of issues with its own key, settings and storage. A repository can have several. Each command selects one tracker. See [team work, personal notes and experiments](../multiple-trackers.md) for examples.

## Configuration

`.trk/config.toml` is versioned with the code and lists the trackers everyone can use:

```toml
default = "product"

[trackers.product]
key = "PAY"
backend = "git"
remote = "origin"        # default
branch = "trk"           # any branch name

[trackers.experiments]
key = "EXP"
backend = "git"
branch = "trk-experiments"

[trackers.support]
key = "SUP"
backend = "server"
url = "https://trk.example.invalid/support"
```

Trackers that exist only on this machine, such as [SQLite files](sqlite-backend.md), go into `.trk/local.toml`. It is not versioned and applies to this working copy only:

```toml
active = "private"

[trackers.private]
key = "MY"
backend = "sqlite"
```

### For one clone only

In a repository where you may not commit `.trk`, or where nobody else uses the tracker, `--local` connects just this clone:

```sh
git remote add issues git@example.invalid:shop/issues.git
trk init shop --key SHOP --remote issues --existing --local
```

The entry is in `.git/trk/config.toml`, which Git never shows and all worktrees of the clone read. It has the same settings as `.trk/local.toml`. On a branch whose project names a tracker with the same key, the entry of the project counts.

Where there is no tracker, the refusal names those of this project that it finds: on other branches of the clone, and in the repositories beside it that have been used on this computer. It gives the command that connects the clone to each. It looks nowhere else and connects nothing itself, because only you know what belongs together.

If several repositories share a tracker, `queue = "web"` in its entry names the [view](finding.md#views) with the [work of this repository](selection.md#a-queue-for-each-repository).

Names, keys and storage places must differ, so `PAY-17` always means one issue. The configured key must match the one stored in the tracker.

## Your own settings

`~/.config/trk/config.toml` belongs to you and holds what must not be in the project:

```toml
member = "anna"          # default: your name in git

[tokens]
"https://trk.example.invalid/support" = "trk_…"
```

A token is looked up by the address it belongs to, so a changed address in the project's configuration cannot get it. `TRK_TOKEN` takes precedence and is sent to whichever address is configured, so set it only where you trust the project. A token in the project's configuration is an error.

| Variable | Meaning |
| --- | --- |
| `TRK_TRACKER` | [The tracker](#which-one-is-active) for one command or shell |
| `TRK_MEMBER` | Your name, instead of `member` |
| `TRK_TOKEN` | The token, instead of `[tokens]` |
| `TRK_AGENT` | The name of the agent that types, for one that `trk` does not [recognize](../settings.md#person). Empty means a person. |
| `TRK_SESSION` | The [session a claim belongs to](issues.md#claiming), for example one for each subagent |

## Which one is active

The first match wins:

1. `TRK_TRACKER`, for a single command or shell
2. `active` in `.trk/local.toml`, written by `trk use experiments`
3. `default` in `.trk/config.toml`
4. `active` in the configuration [of the clone](#for-one-clone-only)

- **Never fall back silently.** An unknown or unreachable tracker is an error that names the available ones. `trk` does not try the next. An unknown setting is an error too, also one that the chosen backend does not read: `remot` would otherwise mean `origin`.
- An issue number with another tracker's key is refused: `EXP-4 is in "experiments", active is "product"`.
- `trk use` without a name lists the trackers and marks the active one. It warns when this member still holds claims in the tracker being left. If other repositories of this computer [share the active one](storage.md#several-repositories-on-one-computer), it names them, each with its queue, and says which one does not share its claims yet and why.
- Relations between trackers are refused. Use a link.

**For agents, set the tracker by configuration, not by instructions.** Instructions cost tokens in every session and can be overlooked. An agent does not need to know that other trackers exist, so `trk -h` does not mention them. `trk use` is a command for people.

## Choosing a Git repository

Choose one destination for a new tracker. The remote must exist in the project clone and accept a new branch. The branch defaults to `trk`.

| Destination | First setup in the project | Joining after cloning the code |
| --- | --- | --- |
| Dedicated branch of the project's repository | `trk init --key PAY --remote origin` | Use any normal `trk` command. |
| Separate Git repository | Create an empty repository. Run `git remote add issues <tracker-url>`, then `trk init --key PAY --remote issues --branch board`. | Run `git remote add issues <tracker-url>` once in this clone, then use any normal `trk` command. |

Commit `.trk/config.toml` with the code. It contains the remote name and branch, so each clone can choose its own transport and credentials. A missing named remote stops the command. If you omit `--remote`, trk uses `origin` when present and a local branch otherwise. Name the remote explicitly for shared storage.

In both configurations, `trk ls --fresh` obtains current issues and refreshes the [read-only files](cli.md#issues-as-files) in the main working tree. There is no submodule to advance. A separate repository lets a team grant access independently and keeps the tracking history out of ordinary code-only clones. Participating clones still fetch tracker history on first use. See [Git storage options](../research/git-placement.md).

## A tracker to practice in

`trk init --practice ~/trk-practice` makes a new folder with a small tracker in it: five issues, a milestone, a question of an agent, finished work that waits for you, work in progress and a draft. The reply names how to start and the command that removes everything again. It is made with the ordinary commands, sends nothing anywhere and touches no other tracker.

It refuses a folder that exists and every place inside a repository or a project with a tracker, so that practice and real issues cannot be confused.

## Creating and moving

`trk init experiments --key EXP --backend git --branch trk-experiments` creates the storage and adds the entry to `.trk/config.toml`, or to `.trk/local.toml` for SQLite. If the storage already holds a tracker, `trk init` refuses. With `--existing` it only adds the entry, for example for the same SQLite file in another working copy, and it checks that the key fits. `trk init --key PAY` alone uses the name `main`, git and the branch `trk`. The first tracker becomes the default. It also makes git ignore `.trk/local.toml`.

`trk move product product-db` copies a whole tracker into a new, empty one, also between backends, and keeps the key, numbers, history and IDs. The new entry replaces the old one in the configuration. The source keeps its data but is closed for changes and names its successor, so that a developer with an old configuration cannot continue in the old place. Moving is refused while somebody works on an issue or if there is a tracker in the new place.

The source is closed before copying, so that nothing is added in between, and it records where everything goes. That makes the command safe to repeat: after an interruption it continues, and a second person who runs it only gets the new entry. Only the command that closed the source opens it again, and only if the new place certainly holds no copy. Two open copies would let the same issue be worked on twice.

Check for missing referenced or allocated issues before closing the source. Check again at the actual copy and on the destination before switching. Validate duplicate chains on the destination even after an interrupted move. On retry the destination can have new issues. It must still account for every number reserved at the source, including numbers whose records have disappeared. A missing reservation or older format leaves the source closed and the configuration unchanged. Restore the original copy before retrying.

With `--preview`, the command only says what moves, where to and what is in the way, and gives an approval. `--apply APPROVAL` then does exactly that. A tracker [in the checkout](folder-backend.md#moving-to-a-team) moves only like this.

*Later:* moving single issues between trackers.

## Checking an upgrade

Installing a new client leaves compatible tracker data in place. `trk upgrade` reads one fresh shared revision and inspects this clone for pending work. It prints a short inventory with the key, format, revision, issue count, next number, labels, milestones and blockers. Use `--details` for the full list of concerns and `--json` for the revision and digest of all records. A successful inspection can report blockers. This preview never publishes notes, changes claims, starts agents, writes a backup or changes the shared records. It cannot certify the state of another clone.

Before any incompatible change, pause writers in every participating clone. Use a compatible client in the original clone to share pending notes, settle interrupted requests and finish or release claims. Preserve saved edits, run records, working directories and the tracker copy together. A number without a record may be an import gap or a missing issue. Compare prior records and import evidence before acting. Stop if an unreachable clone may still be working. A version refusal requires a compatible client in that clone. Removing the copy or recreating an issue can lose pending work.

An incompatible change requires a specific, checked mapping. [The mechanism](../continuity.md#preserve-this-projects-work-as-trk-evolves) binds the mapping to the complete previewed revision. It refuses incompatible settings, ambiguous records, unresolved local work and shared active claims. The source must have a private, independently readable backup. The conditional write cannot change its base to win a race. A repeated application checks durable evidence before considering staleness. A subsequent change must survive that check. No command offers the synthetic test transition.

Only the original project and effective local workspace location are inspectable. Moving files, changing configuration, or leaving a disconnected clone can hide work from the preview. Check those locations with their owners. A record backup contains issue content and history but excludes storage command history, external file content and machine-local work. Restore it only to an empty isolated tracker for comparison. Correct the authoritative data forward.

### Classifying an existing tracker

An ordinary [label definition](labels.md#define-the-vocabulary) is enough on format 3. To move a format-2 tracker to format 3, give `trk upgrade --map labels.json` an explicit mapping. Preview it first. A mapping file looks like this for a tracker with labels `cli:main`, `database`, `urgent` and `postponed`.

```json
{"label_groups":[{"name":"Component","mode":"multi","labels":["cli:main","database"]}]}
```

Name exact existing labels and a new label group at most once each. Repeated fields, case collisions and mapping one label twice are errors. The mode defaults to multiple choices for existing labels. Unmapped labels remain free. The example leaves `postponed` and `urgent` alone. An empty list requests only the transition to allocation evidence. No issue record changes. Resolve duplicate or undeclared assignments before converting. A conflict in even one closed issue retains the entire prior representation. Use `--details` to see which choices conflict. Fix the data or mapping and preview again.

Before considering a gap unused, compare the original import manifest, earlier history and trusted copies. A missing record alone proves nothing. Restore lost issues instead of releasing their numbers. If an operator has verified all holes are unused, list every range in order with inclusive endpoints, for example `"unused_after_review":[[2,8]]` for a tracker with just 1 and 9. The mapping must account for the exact gaps below the unchanged next number. The highest surviving issue must agree with the counter. Only a tracker still at its initial counter can be empty. Contradictions from surviving records, past or current relationships or retained deletion markers block the change. A copy that disagrees at the very same revision requires `trk doctor` before approval. An older copy can legitimately differ. Local evidence cannot establish what an offline clone contains.

After pausing other writers and checking every participating clone, use `trk upgrade --map labels.json --apply TOKEN --backup /private/path/before.json`. Keep that private backup with the original preview. A matching receipt confirms the prior transition without repeating it over newer work. Use the same backup for every retry. A mapping preview never refreshes or creates this clone’s record cache. A missing backup after publication, a changed mapping, a conflicting private file or a changed source before submission requires inspection. Never create a second backup from the new representation to recover an earlier reply. Restore a backup only into an isolated location, compare subsequent changes and never overwrite a shared tracker.

The preview and the approved application are two distinct decisions. A mapping preview counts the label groups and the labels in them, the source revision (up to 12 characters in short text), target format and the number of blockers when present. Only a clear preview supplies `token`. Use `--details` to see the mapping and affected issues. After a successful submission, text or JSON names the tracker, target format and outcome (`stored` or `already_stored`). Previewing a well-formed plan returns exit code 0 even for a blocked conversion. An unreadable or malformed mapping, changed approval or blocked submission fails.

## Import

Native issues take consecutive numbers. Import keeps the requested numbers, even out of order. An import of 9 alone never assigns 1 through 8. A later import can fill one of those numbers when the store can prove it is unused. Native creation continues at 10. A missing record for an issued number blocks another import at that number, even with the same title. A surviving relation to a missing issue outside the recorded allocations makes the settings unreliable. Resolve the discrepancy before creating or importing anything. Inspect it with `trk doctor`.

A format-2 tracker lacks that proof for numbers below its counter. Its existing issues stay readable and it can issue new numbers. Refuse to fill an unexplained old gap until its [history and import evidence](../research/upgrade-safety.md#gaps-left-by-imports) have been reconciled.

`trk import tasks.json` takes over issues from another tool **with their numbers**, so that commits and documents that name them stay right. Reading that tool's own format is the work of a small script, which can use `jq` or any language. `--check` says what would happen and stores nothing. GitHub, Linear and tables are read [directly](imports.md). For Backlog.md there is [such a script](../../scripts/from-backlog.py): `scripts/from-backlog.py > tasks.json`. The converter reads a subset of Backlog.md. Keep drafts out of the result by default. Report their count without reading or printing the private text. Only `--include-drafts` converts them to shared Backlog issues labeled `postponed`. Preserve plain task numbers. Map dotted task IDs in numeric component order above all active, archived and completed top-level task numbers, then allocate opted-in drafts in numeric order. Include the source ID of every converted issue as an `other` link such as `backlog:TASK-1.2`. Resolve parents and dependencies through the same map. Refuse ambiguous, malformed, missing or conflicting source identities before producing JSON. Rehearse on a fixed snapshot. A different snapshot can produce a different mapping. It reports omitted archived and completed records, ordering, history and former workers. It accepts High, Medium and Low, ignoring case. No priority maps to zero. An unsupported nonempty priority stops conversion before any JSON is written. Check the [migration recipe](../cookbook.md#backlog) before relying on source numbers. Tasks in progress become Needs Attention, because a person has to decide who goes on.

```json
{
  "milestones": [{"number": 23, "title": "Import of large models", "description": "…"}],
  "issues": [{
    "number": 117, "title": "Refund lacks currency", "state": "todo", "description": "…",
    "criteria": [{"text": "receipts show it", "done": true}, {"text": "a test covers it"}],
    "priority": 2, "labels": ["api"], "milestone": 23, "blocked_by": [116],
    "comments": [{"at": "2026-12-27T19:20:00Z", "by": "anna", "text": "…"}], "created": "2026-12-20T08:00:00Z"
  }]
}
```

- Everything or nothing is stored. Repeating the command with the same file changes nothing: issues and milestones that are here already stay as they are, and the reply counts them. If their title is different, the import is refused.
- `source` says where an issue comes from. It becomes a link, and by it a repeated import knows the issue, also under another number. `--renumber` gives a new number to an issue with a source whose number is taken. `author` names who has filed it.
- A number needs to be free and at most 999,999,999. New issues get numbers after the highest one.
- `number`, `title` and `state` are required. Also possible are `estimate`, `due`, `assignee`, `parent`, `batch`, `related`, `duplicate_of`, `links`, `progress`, `completed` and `canceled`. An unknown field is an error at every level, because its content would be lost.
- Labels and members that do not exist yet are added and named in the reply. Milestones have to be in the tracker or in the file.
- In Progress is refused, because nobody has claimed the issue here. An issue may refer to others in the file or in the tracker.

## Checks

| ID | Check |
| --- | --- |
| TR-01 | Commands on one tracker never change another, with two git branches and with a git branch and SQLite. |
| TR-02 | Each of the four ways to choose works in the stated order. An unknown name is an error and changes nothing. |
| TR-03 | An issue number of another tracker is refused and the tracker is named. |
| TR-05 | Two working copies of one clone can use different trackers at the same time. |
| TR-06 | After `trk move`, the source refuses changes and names the new tracker. Repeating the command never opens it again, and continues an interrupted move. Accept later allocations at the destination and refuse a missing reservation or referenced issue even if all surviving issue IDs match. Both snapshots must store each issued record under its own number. |
| TR-07 | An import keeps numbers, texts and dates. It stores everything or nothing, never replaces an issue, and can be repeated. A known number that came from another source task refuses the import, also under an equal title, unless `--renumber` gives it another one. The Backlog.md adapter refuses unsupported priorities before output and allows a corrected source in one retry. |
| TR-08 | Inspect one revision without shared changes. Identify pending local work and active claims, bound the summary and offer details. |
| TR-09 | Verify a private backup, reject a changed mapping or source revision and recover once after a lost reply. Preserve later writes and compare a separately restored copy, including all identities, lifecycle records, ordering, milestones and eligibility. |
| TR-10 | On all stores, keep deliberate import gaps distinct from missing issues. Preserve late fills and allocate above the highest number. Verify an interrupted create before and after publication, compaction, a later loss and a separate restore. Refuse creation and import when surviving paths or references contradict the issued ranges, including inside a gap. Restore positive evidence with the recovered records. |
| TR-11 | Preview a format-2 tracker as format 3. Preserve all records, flat names, assignments, history and eligibility under the explicit mapping. Diagnose conflicting label group definitions, duplicate keys, unknown names and incompatible choices on open and closed issues. No changes or token while blocked. Warm clients must keep the approved content on their next read and write. |
| TR-12 | Account for every gap explicitly without enumerating the unused numbers. Contradictions from the records, shared deletion evidence or the local copy prevent conversion. Past parent, duplicate, blocker and related changes count on both sides. Unrelated numbers and free text do not. Never release a number on inference alone. Recheck at application. |
| TR-13 | Bind approval to the original snapshot and the complete mapping. Verify a private backup, local recovery and one conditional publication. Reconcile a lost reply from the same backup without undoing later work. Demonstrate isolation, stale repair, landing and claim races on all stores. |
| TR-14 | Require JSON objects for imports, individual issues, label mappings and label group definitions. Refuse positional fields before any write or approval. Keep the documented arrays of objects and reviewed ranges. |
| TR-15 | Convert a nested parent and dependency, preserving stable numeric IDs, prior archive numbers in the allocation baseline and explicit source links. Opt in separately to draft publication. Verify no draft body or title in the default result or diagnostics. Keep ordinary Markdown comments. Reject ambiguous identities or unresolved targets, including a different milestone prefix at the same number, without partial output or a traceback. |
| TR-16 | A misspelled setting in each of the three files, or one of another backend, is refused, by `trk init` and `trk move` before anything is created or closed, and otherwise with its file and the valid names before anything is read or written. |
| TR-18 | `--local` connects a clone and all its worktrees and leaves `git status` clean. An entry of the project with the same key counts before it. Without a tracker, the refusal names one of another branch or of a repository beside this one with a command that works as it stands, and nothing from elsewhere. |
| TR-17 | One command makes a tracker to practice in with issues, a milestone, a question, finished work and a draft, in a new folder. It changes nothing in a folder that exists, a repository or a project, and the command it names removes everything it made. |
