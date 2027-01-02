# Current issues and token counts in Codex CLI and OpenCode

Checked on 2027-01-02 for Codex CLI 0.180.0, and the source of OpenCode 2.7.0. Researched by a MEDIUM agent for TRK-345 and TRK-346. No session with a model was started, so how it behaves in use is open. Sessions with a server in place of the model were added on the same day (**T**), for OpenCode with 2.5.1 as Homebrew has it. From them [the count of tokens in Codex CLI](../../integrations/codex/README.md) and [the add-on for OpenCode](../../integrations/opencode/README.md) were built. It binds nothing: what is built is decided in the two issues.

Basis letters: **D** official documentation (read), **S** official source (read), **T** tried here without a model.

The question: what does [our mod for Claude Code](../../integrations/claude-code/README.md) do that the other two allow as well, which is a strip with the current issues and the tokens of each issue?

## Answer

| | Codex CLI | OpenCode 2 |
| --- | --- | --- |
| Current issues | Below the prompt, in place of the built-in status line | Above the prompt, as in Claude Code |
| Tokens of each issue | Yes, with subagents | Yes, with subagents |
| Steps to install | Two commands, trust in `/hooks`, and a choice in `/statusline` | One command |
| What `trk` has to change | Read `CODEX_SESSION_ID` before `CODEX_THREAD_ID`, which is another one in each subagent (S) | Read `OPENCODE_SESSION_ID` |

## Codex CLI

| Question | Finding | Basis |
| --- | --- | --- |
| Where can an extension show text? | A status line provider over MCP, chosen in `/statusline`. It replaces the built-in line below the prompt, has one to three rows and is read again every second. On by default since [0.178.0](https://github.com/openai/codex/releases/tag/rust-v0.178.0). | D ([skill](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md)), rows S ([source](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/tui/src/bottom_pane/chat_composer/composer_layout.rs)), switched on T |
| Where are the tokens? | The [hook](https://learn.chatgpt.com/docs/hooks) `PostModelRequest` has `token_usage` for each request, also those of subagents, and those of a compaction since [0.171.0](https://github.com/openai/codex/releases/tag/rust-v0.171.0). The session files and [OpenTelemetry](https://learn.chatgpt.com/docs/config-file/config-advanced) have them too, the files in a form that may change. | D, compaction S |
| What is known about a command of the agent? | `PreToolUse` and `PostToolUse` have the session, the command and the folder. In a subagent the session is that of its parent. The command itself has `CODEX_THREAD_ID` and `CODEX_SESSION_ID` ([source](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/exec_env.rs)). | D, variables S |
| How is it installed? | `codex plugin marketplace add` and `codex plugin add` ([plugins](https://developers.openai.com/plugins/build/plugins)). Codex asks for trust in the hooks, and again after each change of them. | D, commands T |
| What is not possible? | Adding to the built-in line ([69560](https://github.com/openai/codex/issues/69560)) and a sidebar ([62235](https://github.com/openai/codex/issues/62235)). Nothing was found above the prompt. A slow answer leaves "timed out" in the line ([70697](https://github.com/openai/codex/issues/70697)). | Open requests |

Any MCP server makes Codex offer [three more tools](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/tools/spec_plan.rs) to the model (S), which cost tokens in each request. Measured with the sample status line of OpenAI and a server in place of the model: 3,021 bytes more in each request (43,355 instead of 40,334), which is about 750 tokens, usually from the cache. Whoever has another MCP server already pays for most of it. So the owner has decided against the line on 2027-01-02: for Codex there is only the count (T).

## OpenCode

| Question | Finding | Basis |
| --- | --- | --- |
| Where can an extension show text? | A [plugin of the terminal](https://opencode.ai/docs/build/plugins/cli/) fills places such as `session.composer.top` above the prompt, `sidebar.content` and `prompt.footer.status`, with as many lines as it likes. | D |
| Where are the tokens? | A [plugin of the server](https://opencode.ai/docs/build/plugins/server/) hears `session.step.ended` and `session.compaction.ended`, with input, output, reasoning and cache ([fields](https://github.com/anomalyco/opencode/blob/v2.7.0/packages/core/src/session/usage.ts)). Subagents are sessions below the first one. | Stream D, events and fields S |
| What is known about a command of the agent? | `execute.before` and `execute.after` have the session and the input. The command has `OPENCODE_SESSION_ID` since [2.3.1](https://github.com/anomalyco/opencode/releases/tag/v2.3.1), in a subagent its own. | D, variable S |
| How is it installed? | `opencode plugin add` with a package or a Git address ([plugins](https://opencode.ai/docs/plugins/)). No question about trust was found. | D |
| What is not possible? | [Plugins of version 1](https://opencode.ai/docs/build/plugins/migrate-v1/) do not run in version 2 and the other way round. npm still gives version 1.19.6 under `opencode-ai` (T). | D |

## Limits of both

- The request in which the agent hands an issue over has ended only after `trk finish`, so its tokens are missing from that issue. Both were seen so (T).
- In Codex a hook has the search path of the terminal in which Codex was started, and each request waits about 45 ms for `trk` (T).
- OpenCode says what a request has used after the commands of that request and before the next one begins. A subagent runs in the background, in a session below the one that has started it (T).
- OpenCode has the search path of the terminal in which it was started (T). By default it leaves a service running in the background, which keeps the path of its first start.
- Open: whether Codex counts requests of its own reviews.
