# Cookbook

Use a fresh directory, a free key and synthetic data for each rehearsal. Keep imports, backups and private data outside the repository. For team work and a separate personal queue, see [One project, several trackers](multiple-trackers.md) or `trk guide trackers`.

## Docker

Run trk in a disposable development container and keep its SQLite data on the host. Use one stable project path and a private, local, writable directory for all data of trk. A single database mount misses pending notes and can separate SQLite from its write-ahead log.

Start with an empty project and an image that contains Linux `trk` on `PATH`. Set `TRACKER_IMAGE` to that image. Create the directory as the user who will run trk. On Linux, match the container user to the owner of both mounts.

```sh
umask 077
export TRACKER_DATA="$HOME/.local/share/trk-docker/pay"
mkdir -p "$TRACKER_DATA"
```

Save `compose.yaml` in the project.

```yaml
services:
  dev:
    image: ${TRACKER_IMAGE:?Set TRACKER_IMAGE to your development image}
    working_dir: /workspace
    environment:
      XDG_DATA_HOME: /trk-data
      TRK_MEMBER: anna
      TRK_TRACKER: solo
    volumes:
      - type: bind
        source: .
        target: /workspace
      - type: bind
        source: ${TRACKER_DATA:?Set TRACKER_DATA to an absolute host directory}
        target: /trk-data/trk
```

Each command below starts a new container. Run `init` only once. The last read must show both PAY-1 and “Reproduced with EUR”.

```sh
docker compose config --quiet
docker compose run --rm --no-deps --entrypoint trk dev init solo --key PAY --backend sqlite
docker compose run --rm --no-deps --entrypoint trk dev new "Refund currency" --state todo
docker compose run --rm --no-deps --entrypoint trk dev next 1
docker compose run --rm --no-deps --entrypoint trk dev note 1 "Reproduced with EUR"
docker compose run --rm --no-deps --entrypoint trk dev show 1 --fresh --json number,progress
```

The project retains `.trk/local.toml`. The second mount retains `pay.db`, its side files, daily copies and per-checkout state. Keep the same checkout path, including any external Git directory. To change the mount or share access, read `trk guide cookbook --section storage` first.

## One issue

From an idea to its acceptance, with the people Anna and Ivo and two agents. Each step is one command.

| Step | Command |
| --- | --- |
| Write an idea down for yourself, then for all | `trk new "Receipt lost" --draft`, later `trk draft D1 --publish` |
| Decide that it is done, by whom it is answered for, and what it touches | `trk set 17 --state todo --lead ivo --label Database --milestone M2` |
| An agent takes the next one of its kind | `trk next --label Database --not label=Security` |
| It asks without stopping, and a person answers | `trk ask 17 "Round up?"`, `trk answer 17 --question Q1 "To even"` |
| You decide while you talk to it, and it records that for you to confirm | `trk ask 17 "Round up?" --told "To even"`, `trk answer 17/Q1 --confirm 1` |
| The answer becomes a proposed decision of the project | `trk answer 17 --question Q1 --decision docs/decisions/rounding.md` |
| Hand over with the points that were checked | `trk finish 17 "Rounds to even, tested with 0.005" --met 1,2` |
| Accept, or send back with a reason | `trk set 17 --state done`, `trk set 17 --state todo --comment "why"` |
| Somebody else goes on | `trk release 17`, then `trk next 17`. In the same clone `trk next 17 --take-over` is enough. |
| Change something only if it is still as you have read it | `trk set 17 --was priority=medium --priority low` |
| Take it up again after Done | `trk set 17 --state todo --comment "why"`. What was said and accepted stays. |

A queue that is used often gets a name in `.trk/config.toml`. Listing and claiming then take the same issues:

```toml
[views]
storage-review = ["--ready", "--any-label", "Database,CLI", "--not", "label=Security", "--milestone", "M2"]
```

`trk ls --view storage-review` shows it, `trk next --view storage-review` takes the first one. An exclusion lets everything through that nobody has classified. If that is not safe, ask for a value instead: `--label Risk`, with the name of a label group, takes only issues that have one.

## Kinds

Other trackers have a type for each issue, such as bug, feature or chore. In `trk` that is a label group in which an issue has one label at most:

```sh
trk label bug feature chore spike --group Type --mode single
trk new "Update the dependencies" --label chore
```

| To | Command |
| --- | --- |
| Give an issue another kind. The new one takes the place of the old one. | `trk set 17 --label bug` |
| List or claim one kind | `trk ls --label chore`, `trk next --label chore` |
| Find what has no kind yet | `trk ls --not label=Type` |
| See how much of the finished work each kind was | `trk stats --by label` |
| Ask for more with one kind, such as a test for each bug | [A template](specs/creation.md#templates) |

- **One kind or several labels?** Take `--mode single` for what excludes each other: the kind, the risk, the size. Then each issue counts once in the figures, and a second choice is refused. Leave labels free, or use `--mode multi`, for what can hold together, such as the parts of a product that an issue touches.
- **Labels that you have already** can be put into a label group at any time. If an issue has two of them, the command says so and changes nothing. Take one away with `trk set 17 --remove-label spike` and repeat it.
- **Keep the list short.** A kind is worth having if somebody filters, claims or counts by it. Priority, state and milestone have fields of their own and need no label.

## Schedule

| Need | Command |
| --- | --- |
| See all milestones with their work and what waits for what | `trk milestone --steps` |
| Move a milestone forward | `trk milestone M3 --before M2` |
| Give out work in the order of the milestones, decided by a person | `trk settings --milestones-in-order true` |
| Do this one before that one | `trk set 9 --before 4 --within priority` |
| Let `trk next` follow that order, decided by a person | `trk settings --priorities-in-order true` |
| Keep a list in an order of your own | `trk set 9 7 --before 4`, `trk ls --sort manual` |
| Plan sprints of two weeks | `trk sprint --start 2027-01-04 --weeks 2` |
| Put issues into the current sprint and see how it stands | `trk set 17 18 --sprint current`, `trk sprint` |
| Let an issue come again every week | `trk repeat 17 --every week --due 2027-01-15` |
| Make a colleague known before they have written anything | `trk settings --add-member ben` |

## Relations

| To say | Command | Effect |
| --- | --- | --- |
| It is a part of something | `trk set 18 --parent 17` | The parent waits until its parts are closed |
| It must wait | `trk set 18 --blocked-by 17` | `trk next` leaves it out until 17 is closed |
| The other way round after all | `trk set 17 --not-blocks 18 --blocked-by 18` | Both changes at once, so there is no loop in between |
| It only helps to understand | `trk set 18 --relates 17`, or a name of your project: `--relates implements=17` | None on the work |
| It is the same | `trk set 18 --duplicate-of 17` | Links, relations and what waited for 18 go to 17. `--duplicate-of none` undoes it. |
| It is about a file or page | `trk set 18 --link "docs/refund.md#totals"`, a fixed version with `docs/refund.md@1f3c9d2` | Found by `trk ls --all --link …`. `trk doctor` names files and versions that are missing. |
| Several belong into one session | `trk batch "title" 3 8` | One agent claims and hands over all |

Both ends show it: `trk show 17`. For a tree use `trk ls --tree --under 17`, for the order `trk ls --steps`, for what closing would set free `trk impact 17`.

## Claude tasks

If you only want to see what a session works on, take the [strip above the prompt](../integrations/claude-code/README.md). It needs neither this list nor a call by the agent.

Claude Code can show a list of tasks below the conversation, with what is open, in progress and done. `trk` does not fill it. The agent can, if you want to follow a longer piece of work there.

1. Newer models have the task tools only if you turn them on. Add this to `~/.claude/settings.json` and start a new session:

   ```json
   { "env": { "CLAUDE_CODE_ENABLE_TODO_TOOLS": "1" } }
   ```

2. Tell the agent, for example in `CLAUDE.md`: "Show the issues you work on in your task list, with their ID first. Tick one off after `trk finish`."
3. Press Ctrl+T to show or hide the list. To share one between sessions, start each with the same name: `CLAUDE_CODE_TASK_LIST_ID=pay claude`.

The list is only a view. Claims, points and reviews are in the tracker, and ticking something off in the list changes no issue. Each entry costs the agent about three calls: add, start, tick off. Claude Code also shows the whole list to the agent again from time to time, so keep it short. For one or two issues it is not worth it.

## Requests

You need not say "add an issue". With the lines of `trk guide agents` in your `CLAUDE.md` or `AGENTS.md`, the agent records what you ask for in your own words, before it starts. If you want it otherwise, change that line: it is yours.

| You want | Do this |
| --- | --- |
| Every request recorded | Nothing more. In [short sessions](research/field-notes.md#a-line-beside-each-request) this was enough: 6 of 6 wishes were recorded. |
| Only what you name | Replace the line that begins with "When a person asks for work" by "Record an issue only if I ask for it" |
| Every request recorded, also after many hours | Add the reminder below. In one long session six requests were missed although the rule was there. |

The reminder repeats the rule beside each message. You do not see it, it costs about 30 tokens a message, and nobody has measured yet whether it helps. In Claude Code switch on the option `remind` of the [mod](../integrations/claude-code/README.md), which leaves out short answers and names the issue in progress. Without the mod a hook in `.claude/settings.json` of the project does it for every message, where all can read it:

```json
{ "hooks": { "UserPromptSubmit": [ { "hooks": [ { "type": "command", "command": "echo 'If this asks for work, record it in trk first. Not for a question or a tiny edit.'" } ] } ] } }
```

Codex knows [hooks](https://learn.chatgpt.com/docs/hooks) of the same name in `.codex/hooks.json`. We have not tried it there.

## Draft

Collect what you know, look at it again, and only then tell the team.

```sh
trk new "Receipt is lost" --description "Since the restart" --draft
trk draft D1 --criterion "It can be printed again" --priority high
trk draft D1 --check
trk draft D1 --publish
```

A copy of an existing issue with its sub-issues starts with `trk show 5 --as-plan --tree | trk draft --from -`. All rules are in [Drafts](specs/drafts.md).

## Queue

Let a person decide about what agents find, before it lies in Backlog among everything else. Two members take turns.

```sh
trk state Triage --category backlog --next person --first-for agents --who anna,ben
trk ls --waiting
trk set 17 --state todo --priority high
trk set 18 19 --state canceled --comment "By design, see the guide"
trk set 20 --duplicate-of 9
trk set 21 --snooze 7d
```

For ten different decisions, send one `trk set-many` with `state`, `duplicate_of`, `snooze` and `comment` instead of ten commands. What you always decide the same way goes into `.trk/triage.toml`, see `trk triage --help` and the [rules for incoming work](specs/triage.md). All rules of the queue are in [States of a project](specs/states.md).

## Codex

The sandbox of Codex CLI protects `.git`, your home folder and the network, and `trk` needs all three. A person allows it once for each computer, and restarts Codex:

```sh
mkdir -p ~/.codex/rules
cat > ~/.codex/rules/trk.rules <<END
host_executable(name = "trk", paths = ["$(command -v trk)"])
prefix_rule(pattern = ["trk"], decision = "allow")
prefix_rule(pattern = ["trk", ["serve", "init", "move", "compact"]], decision = "prompt")
END
```

Then Codex runs `trk` outside its sandbox without asking, except for the four commands that open a port or decide where the issues live. Only the program at this path may do that, not another one with its name. Nothing else changes for Codex.

- **Its instructions** are in `AGENTS.md`. Its [documentation](https://learn.chatgpt.com/docs/agent-configuration/agents-md) names no way to include another file, so the lines of `trk guide agents` must be in that file itself.
- **One plain command.** With a pipe, a redirect or a heredoc, as in `trk show 1 | head` or `trk create-many - <<END`, the call stays in the sandbox and fails. A plan goes into a file: `trk create-many plan.json`.
- **Without the rule** Codex asks you for each command. `codex exec` cannot ask, so there it fails.

## Sandbox

A sandbox for agents gets `trk` when its image is built, with the same script as everywhere. Debian, Ubuntu, Fedora and Alpine work, also in their small images. It needs `curl` or `wget`, and Git if the tracker is in Git.

```dockerfile
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl git
RUN curl -fsSL https://github.com/mbackschat/trk/releases/latest/download/install.sh | sh -s -- --to /usr/local
```

For the same version in every build name it: `--version 0.2.0 --to /usr/local`, and take the script from `releases/download/v0.2.0`.

In a sandbox that runs already, the script needs no root. The program lives as long as the sandbox does, so put it into the image to keep it.

```sh
curl -fsSL https://github.com/mbackschat/trk/releases/latest/download/install.sh | sh
```

| What it needs there | How |
| --- | --- |
| Two open hosts | `github.com` and `release-assets.githubusercontent.com`, to which GitHub sends each download |
| A folder on the `PATH` | It installs into `~/.local/bin` and says if that is not on the `PATH`. Shells of agents often read no profile. Then add `--to FOLDER` after `sh -s --`, where `FOLDER/bin` is on the `PATH` and you may write |
| Only npm is open | `npm install -g trk-cli`, where also a proxy for npm serves it. It does not get every release, and some proxies hold back versions younger than 7 days |
| No open host at all | Copy the archive and `SHA256SUMS` of the [release](https://github.com/mbackschat/trk/releases) and `install.sh` into the sandbox, and run `sh install.sh --from FOLDER` |

| Sandbox | Where the lines go |
| --- | --- |
| [NVIDIA OpenShell](https://docs.nvidia.com/openshell/latest/how-it-works/sandboxes/overview) | Your own image, which `openshell sandbox create --from IMAGE` takes |
| [Eclipse Enclave](https://github.com/eclipse-enclave/enclave/blob/main/docs/extensions/README.md) | The `install.sh` of a feature |
| [Claude Code in the cloud](https://code.claude.com/docs/en/cloud-environments), [Codex in the cloud](https://learn.chatgpt.com/docs/environments/cloud-environment) | The setup script of the environment |

While the agent works, `trk` needs the host of the Git remote that holds the tracker, or the address of `trk serve`. Allow it in the network rules of the sandbox. Not tried in OpenShell and Enclave themselves.

## Storage

For a container-only tracker, a [named volume](https://docs.docker.com/engine/storage/volumes/) avoids the host file-sharing layer on Docker Desktop. In the [Docker recipe](#docker) replace the second mount with `- trkdata:/trk-data/trk` and declare the volume at the top level, alongside `services`.

```yaml
volumes:
  trkdata: {}
```

Keep the same Compose project name. Removing the volume, for example with `down -v`, removes its contents. Switching mounts does not copy data. Finish or confirm pending work on the original mount, stop clients, and back up the entire directory before moving it. Verify the copy before retiring the original. Daily database copies alone omit unconfirmed notes.

| Symptom | Check first |
| --- | --- |
| The issue is there but its note is missing | Restore the previous data mount, project path and member. Reopen with `trk show 1 --fresh --notes`. A second checkout has its own queue. |
| No tracker is registered in a new checkout | Confirm the existing path and key. For this recipe use `trk init solo --key PAY --backend sqlite --existing`. This reconnects to stored issues, without importing another checkout’s queue. |
| Opening or creating the database fails | Check the mount source, user, directory write access, hard links and file locking. Avoid network drives and synchronized folders. |

[Docker bind mounts](https://docs.docker.com/engine/storage/bind-mounts/) on Desktop cross a Linux VM boundary. [SQLite WAL](https://www.sqlite.org/wal.html) requires shared memory and reliable locking on one host. Use one environment to open the files. If both host and container need live access, let one `trk serve` process own the data and connect both clients to its [server endpoint](specs/server-backend.md) over protected HTTPS. Keep tokens out of the repository. Loopback in a container addresses that container.

## Backlog

Migrate a Backlog.md folder with the [repository converter](../scripts/from-backlog.py). It needs Python 3 and a source checkout of trk. Keep a complete, read-only snapshot of the source. Set `TRACKER_SOURCE` to the checkout and `BACKLOG` to the snapshot’s `backlog` directory. In a new private rehearsal directory, select a free key matching the issue prefix. The example uses PAY.

```sh
trk init rehearsal --key PAY --backend sqlite --path "$PWD/../pay-rehearsal.db"
export TRK_TRACKER=rehearsal
python3 "$TRACKER_SOURCE/scripts/from-backlog.py" "$BACKLOG" > backlog.json &&
trk import backlog.json --check
```

Inspect the converter’s omissions and the JSON before writing. Match source IDs, checkboxes and order, issue counts, parents, dependencies and milestones. A successful preview shows that trk accepts the input. Compare it with the original separately. Correct a refused snapshot in a copy and rerun the converter before previewing it.

| Source | Destination |
| --- | --- |
| To Do, In Progress, Done | Todo, Needs Attention, Done |
| Plain task IDs | Original numbers and an `other` link like `backlog:TASK-1` |
| Dotted task IDs | New numbers in numeric component order above all active, archived and completed top-level task numbers. Each remapped issue carries an `other` link like `backlog:TASK-1.2`. |
| Parents and dependencies | Links to the mapped target in the same snapshot. A missing or omitted target stops conversion. |
| Acceptance Criteria | Ordered criteria with checked state |
| Implementation Plan | Description text |
| Implementation Notes, Final Summary, Questions & answers, prior in-progress assignment | Comments when the source has a timestamp, or description text without one |
| Labels and type | Labels. To allow one type for each issue, [make a label group](#kinds) of them after the import. |
| Reporter | Attributed in the description as the Backlog.md reporter |
| High, Medium, Low | Corresponding priority. Absent or empty means none. Any other nonempty priority stops conversion and names the file. |
| Active drafts | Omitted by default. `--include-drafts` adds them as shared Backlog issues labeled `postponed`, allocated in numeric order after the dotted task IDs, with `backlog:DRAFT-…` links. `--only-drafts` prints them as a plan instead: `… --only-drafts \| trk draft --from -` keeps them [private](specs/drafts.md). |

Check custom statuses, priorities, IDs and labels explicitly. The converter reads a subset of YAML. Retain the source for original assignments, history and ordering. It reports omitted archived and completed task IDs and counts omitted drafts without reading their content. Restore an omitted task in the rehearsal snapshot or reconcile any live reference to it before converting. An omitted number remains available to trk if no imported issue uses it. Keep the same snapshot for rehearsal and final conversion because the mapping depends on the set of source IDs.

Once reconciled, import the reviewed file. Use `trk show 1 --json number,criteria,comments` with an actual imported number to check the result.

```sh
trk import backlog.json
trk status
```

If a reply is lost, repeat the unchanged file. A task that is here already is known by its `backlog:` link and stays as it is. If new tasks have moved the numbers of dotted ones, add `--renumber`. Correct conversion errors in a fresh rehearsal. Keep the source until the final target is verified.

## Linear

Export the issues in Linear as [CSV](https://linear.app/docs/exporting-data) and try the import in a tracker of its own first. All rules are in [Importing from other trackers](specs/imports.md).

```sh
trk init rehearsal --key PAY --backend sqlite --path "$PWD/../linear-rehearsal.db"
export TRK_TRACKER=rehearsal
trk import linear.csv --from linear --check
```

The reply names what needs a decision, such as own states, people who are not members here, and two teams with the same numbers. Put the decisions into one file and look again:

```json
{
  "only": {"Team": ["Payments"]},
  "states": {"QA": "review"},
  "people": {"ben@example.com": "ben"},
  "columns": {"Project": "milestone"}
}
```

```sh
trk import linear.csv --from linear --map map.json --check
trk import linear.csv --from linear --map map.json
trk ls --all --count
```

Then repeat the last import in the real tracker, without `TRK_TRACKER`. Later exports add only new issues. To take everything back that nobody has touched, add `--withdraw`.

## GitHub Issues

```sh
gh issue list --state all --limit 9999 --json number,title,body,state,stateReason,url,labels,assignees,author,milestone,comments,createdAt,updatedAt,closedAt > issues.json
trk import issues.json --from github --map '{"people":{"octocat":"anna"},"priorities":{"P1":"high"}}' --check
```

Without `--check` the issues are stored with their numbers, authors, dates and comments. Open ones begin in Backlog, so that no agent takes one before somebody has looked at it. Use `"states": {"open": "todo"}` if all are ready.
