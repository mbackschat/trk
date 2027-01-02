# One project, several trackers

Keep one tracker when the work shares a queue, dependencies and access. Add another when the work belongs to a different audience or needs a separate history. A tracker owns its issue numbers, labels, milestones, claims and storage. Each command addresses one tracker.

| Work in the same codebase | Recommended setup | Why |
| --- | --- | --- |
| Team bugs, features and release work | One shared `team` tracker on Git or a server | A fix can block a release and both belong in the same status report. |
| Database and CLI specialists on the same release | One tracker with [labels and label groups](specs/labels.md) | `trk next --label database` claims matching work and respects blockers across components. |
| One product in several repositories, such as `api` and `web` | [One tracker, each repository with its own queue](#one-product-in-several-repositories) | One list and one release. One issue can be worked on in both under one claim, an issue in `web` can wait for one in `api`, and nobody gets work for the other checkout. |
| Personal reminders, reading notes and half-formed ideas | A local `solo` tracker on [SQLite](specs/sqlite-backend.md) | Keep a notebook across code branches without publishing it to the team. |
| Trying an import or rehearsing a workflow | A separate SQLite tracker with its own key and file | Test data cannot change the team's issues or consume its numbers. Use a disposable project for experiments that also change code. |
| Support cases with a smaller audience | A separate [Git repository](specs/trackers.md#choosing-a-git-repository) with its own access rules | Two branches in the same repository are generally readable by the same people. A tracker name or label grants no privacy. |

## One product in several repositories

The issues get a Git repository or a [server](specs/server-backend.md) of their own, and each code repository connects to it:

```sh
# in api
git remote add issues git@example.invalid:shop/issues.git
trk init shop --key SHOP --remote issues
trk label web api
trk label --group Repository web api
# in web
git remote add issues git@example.invalid:shop/issues.git
trk init shop --key SHOP --remote issues --existing
```

Then each names its queue in `.trk/config.toml` and commits it. In `web`, and with `queue = "api"` in `api`:

```toml
default = "shop"

[trackers.shop]
key = "SHOP"
backend = "git"
remote = "issues"
queue = "web"

[views]
web = ["--label", "web"]
api = ["--label", "api"]
```

From now on `trk next` in `web` takes only work for `web`. To see which repositories of your computer share the tracker, ask in any of them with `trk use`: `claims and notes are shared by: here (queue web), api (queue api)`.

**In a repository of another team**, where `.trk` is not yours to commit, add `--local` to the second command: `trk init shop --key SHOP --remote issues --existing --local`. The entry then lies in Git's own folder of this clone, all its worktrees use it, and `git status` stays clean.

If you forget it, or begin on a branch without the configuration, the first `trk` command names the tracker of the other branch or of the repository beside this one, with the command that connects yours. See [the details](specs/trackers.md#for-one-clone-only).

**A change that needs several repositories is one issue.** It carries the label of each one, is ready in all their queues and is claimed once. Give it a point for each repository, so that everybody sees how far it is:

```sh
trk new "Show the currency" --state todo --label web,api --criterion "api: returns it" --criterion "web: shows it"
# in api
trk next
git commit -am "feat: return the currency" -m "Refs SHOP-1"
trk note 1 "The field is called currency" --met 1
# in web, in the same session
git commit -am "feat: show the currency" -m "Refs SHOP-1"
trk finish 1 "Both are in place" --met 2
trk commits 1
```

The session keeps its claim when it changes the repository, without a setting: repositories on the same computer with the same tracker [share their claims and notes](specs/storage.md#several-repositories-on-one-computer). `trk commits 1` names the commits in both, and so does the page of the issue in `trk tui`. On another computer everybody sees the same issue and its notes, and the commits of the repositories that they have there.

**Parts for different people or agents are issues of their own.** Put them into one milestone or below one parent, and let one wait for the other:

```sh
# in web
trk milestone "Returns"
trk new "Accept a return" --state todo --label api --milestone Returns
trk new "Ask for a return" --state todo --label web --milestone Returns --blocked-by 2
trk milestone Returns
trk ls --not label=Repository
```

`trk next` in `web` offers the second issue only when the first is done in `api`. The last two commands show what the release still needs from both, and what belongs to no repository yet. `trk next 2 --view none` takes work of the other repository anyway. See [the rules](specs/selection.md#a-queue-for-each-repository).

## Keep a personal notebook beside team work

In a new project with an existing `origin` remote and an unused `trk` branch, one person initializes the shared tracker. This command publishes tracker data. Commit the generated `.trk/config.toml` with the project so other clones find it.

```sh
trk init team --key PAY --remote origin
```

If the project already uses a tracker, skip that step. Run `trk use` to see its name and key. The examples below use `team` for the shared tracker. Substitute your actual name, often `main`.

Add a personal tracker once in your checkout.

```sh
trk init solo --key MYPAY --backend sqlite
trk use
```

| Argument | Meaning |
| --- | --- |
| `solo` | A name you choose for commands and configuration. Omit the name to use `main`, regardless of the Git branch. |
| `--key MYPAY` | Issues are named `MYPAY-1`, `MYPAY-2` and so on. The team can have its own `PAY-1`. |
| `--backend sqlite` | Store the records in a local database. The checkout remembers the connection in the ignored `.trk/local.toml`. |

When `team` was already selected, it stays selected. The star in `trk use` shows where commands go. For a single personal note, leave the shared selection in place.

```sh
TRK_TRACKER=solo trk new "Check rounding in refunds" --description "Compare the printed total with the export."
TRK_TRACKER=solo trk ls --state backlog
```

A new issue starts in Backlog. A normal `trk ls` omits those issues, and `trk next` cannot claim them. Add another observation with `TRK_TRACKER=solo trk comment MYPAY-1 "Only happens with discounts"` using the ID returned by `new`.

**A progress note on team work can reach the team.** `trk note` belongs to a claimed run. It waits locally for [delivery](specs/storage.md#confirmed-and-pending) to that tracker. Use the personal tracker for material that should stay on your machine. SQLite files and local views are readable by processes with access to them. Keep secrets out of issues.

## Switch for a longer session

```sh
trk use solo
trk ls --state backlog
TRK_TRACKER=team trk ls --ready
trk use team
```

The third command reads the team queue once. The last changes this checkout's selection back to `team`. A switch leaves existing claims in place. Finish or release each claim in the tracker that owns it. A qualified ID from another tracker produces an error naming both trackers. An unqualified `1` always means issue 1 in the selected tracker.

- **Concurrent agents.** Give each process its own `TRK_TRACKER` for the entire session, including claim, progress and handover. This avoids changing another shell's selection. See [selection precedence](specs/trackers.md#which-one-is-active).
- **Reading files.** The generated [issue files](specs/cli.md#issues-as-files) follow the checkout selection. A one-command override leaves that view on the usual tracker. Use `TRK_TRACKER=solo trk show MYPAY-1` for an explicit read.
- **Sharing one idea.** Create a team issue containing just the information you intend to share. For example, `TRK_TRACKER=team trk new "Round discounted refunds consistently" --criterion "Printed and exported totals agree"`. It gets a separate ID and history. Trackers have no combined search, parent links or blockers across them.
- **Sharing everything.** [Move the whole tracker](specs/trackers.md#creating-and-moving) only if its complete history should reach the new audience. The destination must be empty. A move closes the old tracker for changes and preserves its key and issue IDs. It cannot merge personal work into an existing team queue.

## If a name or key is taken

Each name and key must be unique in the project, even across storage types. A different path cannot override that rule. `trk use` lists existing names and keys.

The [default database](specs/sqlite-backend.md) is `~/.local/share/trk/mypay.db`, or `$XDG_DATA_HOME/trk/mypay.db` with an absolute data home. Another repository using the same key can reach that same path. Creation refuses to overwrite an existing file.

| Intent | Action |
| --- | --- |
| Use an existing entry here | Select it with `trk use solo`. |
| Use the same database in another checkout on this machine | Run `trk init solo --key MYPAY --backend sqlite --existing` there. The stored key must match. |
| Keep independent issues in another project | Prefer a different key. With intentional key reuse across projects, supply a separate `--path` outside the repository. |

Back up the database as well as your code. Switching branches keeps the same SQLite tracker. Cloning the code on a second machine does not bring it along.
