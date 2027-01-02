# `trk` in Codex CLI

`trk-tokens` is a [plugin](https://developers.openai.com/plugins/build/plugins) for Codex CLI that counts what each issue has cost. [`trk stats`](../../docs/specs/budgets.md#figures) shows the sum for each finished issue, member or label.

After every request to the model, also one of a subagent, Codex runs `trk codex tokens` on this computer and hands over how many tokens it took. The handover of an issue takes the sum along. That costs the model nothing, sends nothing of its own and shows nothing in the conversation. Only the three numbers for new input, cached input and output are stored, and **everybody who can read the tracker sees them**.

Everything the session does while it holds an issue counts for that issue, also a question about something else. A session that holds several issues divides its tokens equally among them. The request in which the agent hands over ends only after the handover, so its tokens are missing. A claim made before the plugin counted stays unknown, and so does one that is handed over in another clone.

## Install

You need Codex CLI, tried with 0.180.0, and a `trk` that knows `trk codex tokens`. In a terminal, in the checkout of this repository:

```sh
codex plugin marketplace add ./integrations/codex
codex plugin add trk-tokens@trk
```

Then start Codex and trust the two hooks in `/hooks`. Until then, and after each change of them, Codex does not run them. `codex plugin remove trk-tokens@trk` removes the plugin, and `codex plugin marketplace remove trk` also where it came from.

Codex also has to be allowed to run `trk` itself: [the rule for its sandbox](../../docs/cookbook.md#codex).

## What it does not show

The strip of [Claude Code](../claude-code/README.md) with the current issues is not there. Codex lets nothing be shown above its prompt, and a line below it would cost the model tokens in each request ([measured](../../docs/research/codex-opencode.md#codex-cli)). Until then `trk ls --session` lists the issues of the session, and `trk tui` shows them in a second terminal.

## Checks

`python3 integrations/codex/test.py` runs a session of the installed Codex with the plugin, in a folder of its own. A server on this computer answers in place of the model, so it needs no account and costs nothing.

| ID | Observable result |
| --- | --- |
| CT-11 | The tokens of a Codex session and its subagents are in the run of the issue after the handover, none twice. A report that cannot be used, or in a folder without a tracker, leaves no word in the conversation. |
