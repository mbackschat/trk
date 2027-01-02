# Settings

Every setting of `trk`, with what holds without it. An unknown key is refused with the valid ones, so a misspelled one is never ignored.

## Project

`.trk/config.toml` is versioned with the code, so a change is reviewed like code. `.trk/local.toml` has the same keys for one machine only, is not versioned and wins over the first. Only a tracker stands in one of the two files, apart from its `queue`. See [trackers](specs/trackers.md#configuration).

| Setting | Default | What it decides |
| --- | --- | --- |
| `default` | none | The tracker that everybody uses. Only in `config.toml`. `trk init` writes it for the first one. |
| `active` | none | The tracker that this machine uses instead. Only in `local.toml`, written by `trk use`. Without either of the two, every command asks to choose. |
| `trackers.NAME.key` | required | The letters before the numbers, such as `PAY` |
| `trackers.NAME.backend` | git | [Where the issues are stored](specs/storage.md): git, server, sqlite or git-folder |
| `trackers.NAME.branch` | trk | git: the [branch](specs/git-backend.md) that holds them |
| `trackers.NAME.remote` | origin if there is one, otherwise only here | git: the [remote](specs/trackers.md#choosing-a-git-repository) that shares them |
| `trackers.NAME.timeout_seconds` | 30 | git, server: how long the network may be silent |
| `trackers.NAME.url` | required | server: the [address](specs/server-backend.md) of the tracker |
| `trackers.NAME.allow_http` | false | server: send the token without encryption, only inside a VPN |
| `trackers.NAME.path` | in your data folder | sqlite: the [file](specs/sqlite-backend.md#files) |
| `trackers.NAME.queue` | the whole tracker | The view with the [work of this repository](specs/selection.md#a-queue-for-each-repository). Alone in `local.toml`, it is that of one person. |
| `views.NAME` | none | Options for `trk ls` and `trk next` [under a name](specs/finding.md#views) |
| `issue_files` | true | Whether issues lie [as files](specs/cli.md#issues-as-files) in `.trk/issues/`: `true`, `false` or `"open"` for the open ones alone |
| `closing_words` | true | Whether `Closes PAY-17` in a commit [proposes a command](specs/commits.md) |

The [rules for incoming work](specs/triage.md) have a file of their own, `.trk/triage.toml`.

## Person

`~/.config/trk/config.toml` is [yours alone](specs/trackers.md#your-own-settings), in the folder `$XDG_CONFIG_HOME` if that is set. The variables hold for one command or shell and win over all files.

| Setting | Default | What it decides |
| --- | --- | --- |
| `member` | your name in git | Your name in the tracker |
| `tokens` | none | The token for each address of a server |
| `colors` | terminal | The [colors](specs/screen.md#signs-and-colors) of `trk tui` and `trk show`: `terminal` for its own 16, `dark` or `light` for fixed ones on such a background, `none`. In `trk tui` it is the first of the [settings](specs/screen.md#settings). `NO_COLOR` wins. |
| `TRK_TRACKER` | none | The tracker |
| `TRK_MEMBER` | none | Your name |
| `TRK_TOKEN` | none | The token. It goes to whatever address is configured. |
| `TRK_AGENT` | recognized for Claude Code, Codex, Gemini CLI, Cursor, OpenCode, Copilot CLI and whoever sets `AI_AGENT` | The agent that types. Empty means a person. Set it in the environment of any other agent, or trk takes its work for yours. |
| `TRK_SESSION` | the session of the client | The session that [a claim belongs to](specs/issues.md#claiming) |

## Tracker

These are stored with the issues and hold for everybody who uses the tracker. `trk settings` shows them, and only a person changes them. Commands of their own have [`trk finish-state`](specs/issues.md#states), [`trk state`](specs/states.md), [`trk points`](specs/issues.md#common-points), [`trk label`](specs/labels.md), [`trk relation`](specs/issues.md#named-relations) and [`trk template`](specs/creation.md#templates).

| Option of `trk settings` | Default | What it decides |
| --- | --- | --- |
| `--close-parents` | false | Whether the last sub-issue [closes its parent](specs/issues.md#closing-a-family) |
| `--close-children` | false | Whether a parent that is Done closes its sub-issues |
| `--exceptions` | true | Whether a person can [accept work with open points](specs/issues.md#accepting-work) |
| `--told-answers` | true | Whether an agent can record [what a person said](specs/issues.md#questions-and-decisions) to a blocking question |
| `--estimates` | numbers | The [scale](specs/issues.md#estimates-and-due-dates) |
| `--larger-estimates` | false | Also the two next larger steps |
| `--zero-estimates` | false | Whether a scale has 0 |
| `--time-zone` | UTC | Where a day ends for due dates |
| `--milestones-in-order` | false | Whether `trk next` takes work of the [first open milestone](specs/issues.md#milestones) first |
| `--priorities-in-order` | false | Whether `trk next` follows [an order by hand](specs/issues.md#an-order-by-hand) within a priority, instead of the age |
| `--add-member` | whoever has written | Colleagues who [can be named](specs/issues.md#claiming) before they have written anything |
| `--remove-member` | none | A name to take out that no open issue uses |
