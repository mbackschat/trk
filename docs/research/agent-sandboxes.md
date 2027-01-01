# Running a local CLI inside the sandboxes of Codex CLI and Claude Code

Checked 2026-12-27 with Codex CLI 0.180.0 (source tag [rust-v0.180.0](https://github.com/openai/codex/tree/rust-v0.180.0), commit `cc8ab2ea`) and Claude Code 2.1.358, on macOS 27.3 arm64. Nothing was run on Linux. No agent session was started. `trk` stands for the program's final name.

Basis letters in the tables: **D** official documentation (read), **S** official source (read), **T** tried here (Codex only, through `codex sandbox`, `codex execpolicy check` and `codex features list`).

Researched by a MEDIUM agent. It binds nothing; the decision taken from it is in [storage](../specs/storage.md#local-copy).

## Answer

- **Location:** keep the program's own files (SQLite trackers, local copies, pending notes, locks) under `~/.local/share/trk/`. Git's refs and objects for the git backend stay in the project's `.git`.
- **Setup:** one user-level rule per agent that allows `trk` without a question and runs it outside the sandbox, with the storage-changing and server subcommands still prompting.
- **No location avoids setup.** Only the working copy is writable by default in both sandboxes, and it is separate for every worktree. Network and SSH agent are closed by default wherever a sandbox is on.

## Tried with trk itself

On 2026-12-27 with `trk` at commit `fb31be1`, `codex sandbox` and `workspace-write`, a throwaway configuration and a local remote. At first without an agent session.

| Case | Result |
| --- | --- |
| Default, any backend, main checkout, linked worktree or new clone | Every command fails at the data folder, also `trk ls`. Nothing is changed. |
| SQLite, data folder in `writable_roots` | `next`, `note` and `finish` work |
| git, data folder and `.git/trk` in `writable_roots` | Fails: `git fast-import` writes to `.git/objects` |

Three real sessions followed on the same day, with settings from the command line only, the git backend and a local remote. Each agent ran `ls`, `next`, `note` with two lines of text, `show 1 | head -3` and `finish`.

| Session | Result |
| --- | --- |
| Codex 0.180.0, `codex exec`, rule in the project's `.codex/rules` | The rule was not loaded: trust given with `-c` does not count, and `--trust` would be stored in the user's configuration. All commands were blocked, and the agent read the hint in the error. |
| Claude Code 2.1.358, `claude -p`, `excludedCommands: ["trk *"]` and the allow rule | All commands worked outside the sandbox, also the text with a line break. Only the one with the pipe stayed inside and was blocked. |
| Claude Code 2.1.358, `allowWrite` for the data folder and the local remote | All commands worked inside, also the one with the pipe. Claude's sandbox lets git write to `.git`. |

On 2026-12-28 a session with Codex 0.180.0 (`codex exec`, `workspace-write`, git backend, local remote) and the rule [below](#codex-codexrulestrkrules) in `~/.codex/rules/trk.rules` settled the rest: `trk ls` and `trk next` ran outside the sandbox and stored the claim, and `trk compact` was refused, because `codex exec` cannot ask anybody.

On 2027-01-01 a session with Codex 0.180.0 (`gpt-6.2-sol`, `xhigh`) got the text of the [README](../../README.md#let-your-agent-set-it-up) in a throwaway project, with `trk init` done before, because `codex exec` cannot ask. It added the lines to `AGENTS.md`, planned two issues, and claimed, fixed, tested, committed and handed over the first one. Only `trk create-many - <<JSON` was refused, and it went on with a file.

So the git backend needs the rule that runs `trk` outside Codex's sandbox. `trk finish` runs no project script, so it needs no `prompt` rule.

## What the program must do

| Requirement | Reason | Basis |
| --- | --- | --- |
| Work as one plain command: own limit and filter options, `-C <dir>` instead of `cd`, long text from a file option | Pipes, redirections, heredocs, `cd`, substitutions and variable prefixes can keep the call inside the sandbox in both agents | D, S, T |
| Be installed on `PATH` and called by bare name | Claude rules do not match a full path. Codex ignores `./trk`. | D, T |
| Require the subcommand as the first argument | A prompt rule for `trk compact` does not catch `trk --tracker x compact` | T |
| Never run repository scripts, or follow a repository-supplied URL, from a command that the allow rule covers | Outside the sandbox, a command that runs a repository script executes agent-written code without limits. `.trk/` is writable by the agent, so pin the server URL and remote outside the working copy. | design |
| Read without write access | A SQLite WAL database in a read-only folder failed to open. It worked with a rollback journal, and with persisted `-wal` and `-shm` files. | T |
| Name the fix when blocked, and report success only after storing | On `EPERM`, `EROFS` or a network error, one line naming the setup saves retries. Codex sets `CODEX_SANDBOX` (macOS) and `CODEX_SANDBOX_NETWORK_DISABLED=1`. No equivalent is documented for Claude; `CLAUDECODE=1` only says that Claude started the process. | [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/spawn.rs#L21), [D](https://code.claude.com/docs/en/env-vars), T |
| Never wait for a password prompt (`GIT_TERMINAL_PROMPT=0`, SSH `BatchMode`) | A hidden prompt stalls the agent | design |
| Create its data folder during setup | Codex on Linux drops a write grant for a folder that does not exist | [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/protocol/src/permissions.rs#L1816) |

## How agents name themselves

Read on 2027-01-01 by a MEDIUM agent, nothing tried. `trk` must know whether an agent types, because only a person may accept work or change settings.

| Agent | Variable for the commands it runs | Basis |
| --- | --- | --- |
| Gemini CLI | `GEMINI_CLI=1` | [D](https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/shell.md) |
| Cursor | `CURSOR_AGENT` | [detect-agent](https://github.com/vercel/vercel/blob/main/packages/detect-agent/src/index.ts) of Vercel only |
| OpenCode | `OPENCODE=1` | the same |
| Copilot CLI | `COPILOT_CLI` | the same |
| Others | `AI_AGENT` with their name | asked for by detect-agent. Claude Code 2.1.358 sets it too (seen). |

`CURSOR_TRACE_ID` and `REPL_ID` are left out, because we could not rule out that a person's own terminal in such an editor has them. Gemini CLI reads `GEMINI.md` and not `AGENTS.md` unless its settings [say so](https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/gemini-md.md), and it includes a file with `@./AGENTS.md`. Claude Code reads `AGENTS.md` by itself only since 2.1.277 and only without a `CLAUDE.md` ([D](https://code.claude.com/docs/en/memory)).

## Codex CLI 0.180.0

| Question | Fact | Basis |
| --- | --- | --- |
| Default sandbox and approvals | Trusted git project: `workspace-write` with `on-request`, network off. Untrusted folders are more restricted. `-a` offers `on-request` and `never`. | [D](https://learn.chatgpt.com/docs/agent-approvals-security), [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/config/mod.rs#L4301), T (`--help`) |
| Is `.git` writable? | No. `.git` in every writable root is read-only, also when it is a pointer file, and so is the git directory it points to. `.agents`, `.codex` and `.aws` are protected too. | [D](https://learn.chatgpt.com/docs/agent-approvals-security), [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/protocol/src/permissions.rs#L2800), T |
| Linked worktree | The main `.git` and `.git/worktrees/<name>` are both denied | T |
| Can a subfolder of `.git` be granted? | Yes, by absolute path, in `writable_roots` or a permission profile. A workspace-relative grant of `.git/trk` works in the main checkout but **stops every command in a linked worktree** ("Not a directory"). | T |
| Is `.git/trk` enough for git? | No. `git fetch` failed on `.git/FETCH_HEAD`; it also writes refs and objects. | T |
| Home folder | Not writable unless granted. `~` works in both config forms. | T |
| Network by default | Off, including the SSH agent socket and DNS | [D](https://learn.chatgpt.com/docs/agent-approvals-security), T |
| Allow network | `network_access = true` under `[sandbox_workspace_write]`, or `enabled = true` under `[permissions.<p>.network]`. This opens it for every command. Per-host limits need the experimental `network_proxy` feature. With network on, the SSH agent and HTTPS worked. | [D](https://learn.chatgpt.com/docs/permissions), T |
| Network for one command | Only by leaving the sandbox: an approval for that call, or an allow rule. The finer permission features are under development and off. | [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/exec_policy.rs#L495), T |
| Allow a prefix permanently | `prefix_rule(pattern=[...], decision="allow")`. User: `~/.codex/rules/*.rules`. Project: `<repo>/.codex/rules/*.rules`, trusted projects only (`[projects."<path>"]`, `trust_level = "trusted"`). Restart needed. Rules are experimental. `forbidden` beats `prompt` beats `allow`. | [D](https://learn.chatgpt.com/docs/agent-configuration/rules), [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/config/src/loader/mod.rs#L165), T |
| Allowed command: inside or outside? | **Outside**, without a prompt, but only if every part of a compound command is allowed. `trk ls \| head` stays inside. A permission profile with denied reads also keeps it inside. | [D](https://learn.chatgpt.com/docs/agent-configuration/rules), [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/exec_policy.rs#L495), [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/tools/sandboxing.rs#L261) |
| What a rule matches | Plain words joined by `&&`, `\|\|`, `;`, `\|` are split. Redirection, substitution, variables, wildcards or control flow turn the whole script into one `bash -lc` string, which does not match. `env trk` and `timeout 30 trk` do not match. | [D](https://learn.chatgpt.com/docs/agent-configuration/rules), [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/shell-command/src/bash.rs#L29), T |
| Full paths | Without `host_executable`, **any** absolute path ending in `/trk` matches, including one the agent just created. With it, only the listed paths match. | T |
| Environment | Everything is inherited by default, including `*TOKEN*`, `*KEY*`, `*SECRET*`. Filter with `[shell_environment_policy]`. `codex sandbox` passed `SSH_AUTH_SOCK` and a synthetic token. | [D](https://learn.chatgpt.com/docs/config-file/config-advanced), [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/protocol/src/config_types.rs#L274), T |
| `codex exec` | Documented default is read-only, so pass `--sandbox` explicitly. Approval requests are rejected, so a `prompt` rule fails there. Project config and rules load only if trusted (`--trust`). `--ignore-rules` and `--ignore-user-config` exist. | [D](https://learn.chatgpt.com/docs/non-interactive-mode), [S](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/exec/src/lib.rs#L2757), T (`--help`) |

## Claude Code 2.1.358

This table comes from the documentation. What was tried is [above](#tried-with-trk-itself).

| Question | Fact | Basis |
| --- | --- | --- |
| Default sandbox | **Off** (`sandbox.enabled: false`). Then only permission rules and modes apply. macOS needs nothing to turn it on; Linux and WSL2 need `bubblewrap` and `socat`, and run unsandboxed if unavailable unless `failIfUnavailable`. | [D](https://code.claude.com/docs/en/sandbox-setup) |
| Default permission mode | Interactive: `auto` (a classifier decides what no rule covers). `claude -p`: Manual, so a call needing approval is denied. | [D](https://code.claude.com/docs/en/permission-modes) |
| Writable in the sandbox | Working directory, added directories, a temp folder and a few others. More with `sandbox.filesystem.allowWrite` or `Edit(...)` allow rules. The home folder is not writable. | [D](https://code.claude.com/docs/en/sandbox-reference#default-access-for-sandboxed-commands) |
| Is `.git` writable? | Partly. `.git/config` and `.git/hooks` are blocked. Whether a program may create `.git/trk/` is not stated exactly. Started in a subfolder, `.git` can be out of reach. | [D](https://code.claude.com/docs/en/sandbox-reference#git-data-written-inside-the-sandbox), [D](https://code.claude.com/docs/en/sandbox-troubleshooting) |
| Linked worktree | The shared `.git` stays readable and writable to sandboxed commands | [D](https://code.claude.com/docs/en/settings-reference), [D](https://code.claude.com/docs/en/worktrees) |
| Network by default | No host allowed. An unlisted host leads to a question, a classifier decision or a block, by mode. | [D](https://code.claude.com/docs/en/sandbox-reference#default-access-for-sandboxed-commands) |
| Allow a host or one command | `sandbox.network.allowedDomains` (no port means all ports, needed for SSH). In auto mode a single call can ask for hosts (`allowed_domains`). | [D](https://code.claude.com/docs/en/settings-reference#sandbox-network-alloweddomains), [D](https://code.claude.com/docs/en/sandbox-reference) |
| SSH | `~/.ssh` is mostly hidden since 2.1.341 and the agent socket is blocked. Needs `filesystem.allowRead` for the key, or `network.allowUnixSockets` (macOS) or `allowAllUnixSockets` (Linux). | [D](https://code.claude.com/docs/en/sandbox-troubleshooting#sandboxed-git-commands-fail-over-ssh), [D](https://code.claude.com/docs/en/settings-reference#sandbox-network-allowunixsockets) |
| Allow a prefix permanently | `"permissions": {"allow": ["Bash(trk *)"]}`, also matching bare `trk`. User: `~/.claude/settings.json`. Project: `.claude/settings.json` (shared, needs workspace trust) or `.claude/settings.local.json`. Precedence: deny, ask, allow. Every part of a compound command must be allowed or read-only. | [D](https://code.claude.com/docs/en/permissions#compound-commands) |
| Allowed command: inside or outside? | **Inside** when the sandbox is on. A rule only removes the question. | [D](https://code.claude.com/docs/en/sandboxing) |
| Run outside | `sandbox.excludedCommands: ["trk *"]`, or a retry with `dangerouslyDisableSandbox` that goes through permissions. An excluded call stays inside if it has `cd`, a redirection or heredoc (not `2>&1`), a substitution, control flow, a full path, or another command not excluded. | [D](https://code.claude.com/docs/en/settings-reference#sandbox-excludedcommands) |
| Environment | Inherited, including secrets. `sandbox.credentials.envVars` denies or masks; `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1` strips credentials and on Linux disables `excludedCommands`. | [D](https://code.claude.com/docs/en/sandbox-reference#default-access-for-sandboxed-commands), [D](https://code.claude.com/docs/en/env-vars) |
| `claude -p` | No trust dialog. Allow rules in the committed project file are ignored in an untrusted folder; user rules and `--allowedTools` apply. A question means a denial. | [D](https://code.claude.com/docs/en/permissions#project-allow-rules-and-workspace-trust), T (`--help` only) |
| Managed machines | An organization can forbid unsandboxed commands and ignore repository sandbox entries | [D](https://code.claude.com/docs/en/sandbox-admin-config) |

## Where to store data

| | `<common git dir>/trk/` | Inside the working copy | `~/.local/share/trk/` |
| --- | --- | --- | --- |
| Codex default, main checkout | Denied (T) | Writable (T) | Denied (T) |
| Codex default, linked worktree | Denied (T) | Writable, one per worktree | Denied (T) |
| Claude sandbox on | Probably writable (open) | Writable | Needs `allowWrite` |
| Narrow grant to stay sandboxed | One absolute path per repository | None | One line for all repositories (T) |
| Shared by all worktrees | Yes | No | Yes |
| Other | Deleted with the clone | Removed by `git clean -x`; editable by the agent's file tools | Survives the clone; needs a key per tracker |

**Recommendation: `~/.local/share/trk/`.** With the recommended outside-sandbox rule every location works, so the difference lies in the sandboxed setups. The local copy, pending notes and lock exist for every backend, and the storage rules want one behaviour for all backends. If they lie in `.git`, even a SQLite tracker cannot run sandboxed in Codex with a data-folder grant. The home folder is the only shared place that one static grant covers in every repository and worktree, and the SQLite file is there already. This does not make the git backend work sandboxed; it needs the rule either way. Cost: local data needs a key and cleanup. Key it by the tracker's storage place (remote and branch, or server URL) rather than the clone's path, so that a moved clone cannot orphan pending notes. That replaces "per clone" sharing and needs checking against the storage checks.

**What would tip it:** if only the outside-sandbox rule will ever be supported, keep `<git directory>/trk/<name>/` as the git backend specification says today. It needs no key and no cleanup.

**Git objects stay in the project's `.git`.** A private bare repository under the data folder would let the git backend run inside a narrow grant (init, fetch and a SQLite write worked there, T), and the tracker branch needs no code objects. But repository-local git settings and `includeIf "gitdir:..."` identities would no longer apply, which contradicts "existing credentials keep working". Revisit if users cannot add outside-sandbox rules.

## Recommended setup

Use one of the two variants, not both: a data folder that sandboxed commands can write, combined with a `trk` that runs outside, lets the sandbox plant input for the unsandboxed program.

### Codex: `~/.codex/rules/trk.rules`

Replace the path with the output of `command -v trk`. A shorter rule without the path and without the second part is unsafe: Codex then runs any program called `trk`, also `/tmp/x/trk`, outside the sandbox (T, 2026-12-28). This file, then with one more command in its list, gave the expected decisions in `codex execpolicy check` (T).

```python
host_executable(name = "trk", paths = ["/usr/local/bin/trk"])

prefix_rule(
    pattern = ["trk"],
    decision = "allow",
    justification = "trk writes its own data folder and syncs it",
    match = ["trk ls", "trk show PAY-1"],
    not_match = ["trkx ls", "env trk ls"],
)

prefix_rule(
    pattern = ["trk", ["serve", "init", "move", "compact"]],
    decision = "prompt",
    justification = "changes storage or starts a server",
    match = ["trk compact"],
)
```

Check with `codex execpolicy check --rules ~/.codex/rules/trk.rules --resolve-host-executables -- trk ls`, then restart Codex. Prefer the user file: a rule committed to `.codex/rules/` would let a repository ask every member to run a program unsandboxed.

### Claude Code: `~/.claude/settings.json` (merge into existing arrays)

```json
{
  "permissions": {
    "allow": ["Bash(trk *)"],
    "ask": [
      "Bash(trk init *)", "Bash(trk move *)", "Bash(trk compact *)",
      "Bash(trk serve *)"
    ]
  },
  "sandbox": {
    "excludedCommands": ["trk *"]
  }
}
```

`excludedCommands` has an effect only when the sandbox is on; it does not turn it on.

### Variant that stays sandboxed

For SQLite trackers this is the safer choice and needs no network. Create the folder first.

Codex, `~/.codex/config.toml` (writes and the network switch tried with `sandbox_mode="workspace-write"` passed on the command line; without it, the built-in workspace profile of a trusted project honours these keys [per source](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/config/mod.rs#L4134)):

```toml
[sandbox_workspace_write]
writable_roots = ["~/.local/share/trk"]
# network_access = true   # server or HTTPS remote only; opens every command
```

These keys are ignored once a permission profile is selected. The profile form, also tried:

```toml
default_permissions = "trk"

[permissions.trk]
extends = ":workspace"

[permissions.trk.filesystem]
"~/.local/share/trk" = "write"
```

Claude Code (not tried):

```json
{
  "permissions": { "allow": ["Bash(trk *)"] },
  "sandbox": {
    "filesystem": { "allowWrite": ["~/.local/share/trk"] },
    "network": { "allowedDomains": ["tracker.example.com"] }
  }
}
```

The git backend over SSH has no good sandboxed variant: Codex needs all of `.git` writable and the network open, and Claude needs the key or agent exposed to every command. Use the rule.

## Unproven, and how to prove it

Put this script on `PATH` as `sbprobe` (dry-run under `codex sandbox` with a local remote). Allow it exactly like `trk` above, then in one short session per case, with a low-cost model, ask the agent to run `sbprobe` and then `sbprobe | head -20` and quote both outputs.

```sh
#!/bin/sh
# Prints what this process may do. Run it from inside a git working copy.
w() { if mkdir -p "$1" 2>/dev/null && : > "$1/probe" 2>/dev/null; then echo "write $2: ok"; rm -f "$1/probe"; rmdir "$1" 2>/dev/null; else echo "write $2: DENIED"; fi; }
common=$(git rev-parse --path-format=absolute --git-common-dir) || exit 1
w "$common/sbprobe" git-common-dir
w "$HOME/.local/share/sbprobe" home-data
w "$PWD/.sbprobe" working-copy
echo "CODEX_SANDBOX=${CODEX_SANDBOX:-unset} network_disabled=${CODEX_SANDBOX_NETWORK_DISABLED:-0} CLAUDECODE=${CLAUDECODE:-unset}"
echo "SSH_AUTH_SOCK=${SSH_AUTH_SOCK:+set}"
ssh-add -l >/dev/null 2>&1; echo "ssh-add exit: $? (0 or 1 = agent reachable, 2 = not)"
if GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND='ssh -oBatchMode=yes' git ls-remote -q origin HEAD >/dev/null 2>&1; then echo "git ls-remote origin: ok"; else echo "git ls-remote origin: FAILED"; fi
```

| Open point | Case that settles it |
| --- | --- |
| Codex rule in an interactive session (`codex exec` is tried) | With the rule: plain call all `ok`, piped call denied |
| Claude `excludedCommands` plus allow rule | Sandbox on, interactive and `claude -p`: same expectation |
| Claude default access to `.git`, main checkout and worktree | Sandbox on, no exclusion, from both |
| Claude sandboxed variant with `allowWrite` and `allowedDomains` | Sandbox on, that snippet |
| SSH push and HTTPS credential helper or macOS Keychain | Add `git push --dry-run origin HEAD` to the script; one SSH and one HTTPS remote, with and without the rule |
| Everything on Linux, including folder pre-creation and socket blocking | Repeat the cases on Linux |
| Whether project `sandbox.*` settings need workspace trust | `claude -p` in an untrusted clone with a project-level exclusion |
| `codex exec` default sandbox in a trusted project (source suggests it can differ from the documented read-only) | `codex exec` without `--sandbox` |
| Quoted multi-line arguments still match rules | Call with such an argument under both rules |

## What I read and what I tried

**Read:** the official pages linked above; the Claude Code changelog from 2.1.341 to 2.1.358; parts of the Codex source at the tag; `--help` of `codex`, `codex exec`, `codex sandbox`, `codex execpolicy` and `claude`. No personal configuration, credential or session file was opened.

**Tried** (macOS, throwaway `CODEX_HOME`, repository, linked worktree and keyless `ssh-agent` in a temporary folder):

| Trial | Result |
| --- | --- |
| Workspace profile, writes from main checkout and worktree | Working copy ok; `.git`, `.git/trk`, worktree git directory, outside folder denied |
| Explicit grants for `.git/trk` and a data folder | Both writable, also from the worktree; rest of `.git` still denied |
| Workspace-relative grant of `.git/trk` | Main checkout ok; in the worktree the sandbox failed to start |
| `git fetch` with only `.git/trk` granted | Failed on `.git/FETCH_HEAD` |
| `git init --bare`, fetch and SQLite write inside a granted home folder | All ok |
| Network off | SSH agent "Operation not permitted"; no DNS; `git ls-remote` over HTTPS failed |
| Network on | Agent reachable; HTTPS 200; `git ls-remote` over HTTPS ok |
| Rules check | Decisions as in the Codex table and setup file |
| SQLite read in an unwritable folder | WAL failed; rollback journal and persisted WAL files worked |

**Not tried:** Claude Code behavior of any kind beyond `--help`, Linux, a real agent session, a real SSH remote, any push to a network host, credential helpers and the Keychain.
