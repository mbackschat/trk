# `trk` in OpenCode

`trk-opencode` is a [plugin](https://opencode.ai/docs/plugins/) for OpenCode 2. It shows above the prompt which issues the session works on, and counts what each of them has cost:

```text
trk · PAY-8 waits for you · this session: 1 in progress, 1 open, 1 in review, 1 done · M2 3/8 Tax office
  ! PAY-8 Rounding of half cents
  ◼ PAY-12 Export for the tax office
  ◻ PAY-14 Refund in instalments › waits for PAY-12
  ◆ PAY-3 Receipt lacks the currency
  ✔ PAY-5 Reminder by letter
```

The signs, the order and when it goes away are the same as [in Claude Code](../claude-code/README.md). It looks again after each request to the model. Each look is one call of [`trk strip`](../../docs/specs/finding.md#for-a-display), which reads only the copy in this clone. Without `trk`, outside a project, after an error or after two seconds there is no strip until the next look.

## What an issue has cost

After every request to the model the plugin tells `trk` on this computer how many tokens it took, and the handover of an issue takes the sum along. [`trk stats`](../../docs/specs/budgets.md#figures) shows it for each finished issue, member or label. That costs the model nothing and sends nothing of its own. Only the three numbers for new input, cached input and output are stored, and **everybody who can read the tracker sees them**.

Everything the session does while it holds an issue counts for that issue, also a question about something else. A session that holds several issues divides its tokens equally among them. A subagent counts for the session that has started it, unless it has claimed an issue itself. The request in which the agent hands over ends only after the handover, so its tokens are missing.

## Install

You need OpenCode 2, tried with 2.5.1, and a `trk` that knows `trk strip`. Version 1, which npm installs as `opencode-ai`, runs no plugins of this kind. In a terminal, in the checkout of this repository:

```sh
mkdir -p ~/.config/opencode/plugins && ln -s "$PWD/integrations/opencode" ~/.config/opencode/plugins/trk
```

Start OpenCode again after that. `rm ~/.config/opencode/plugins/trk` removes it.

There are two options, each in the file of the part that it is for, because OpenCode hands them over separately:

| To | Write |
| --- | --- |
| list the open issues of a [view](../../docs/specs/finding.md#views) as well | into `~/.config/opencode/cli.json`: `{ "plugins": [{ "package": "/path/to/trk/integrations/opencode", "options": { "view": "release" } }] }` |
| switch the count off | into `opencode.json`, and remove the link: `{ "plugins": [{ "package": "/path/to/trk/integrations/opencode", "options": { "tokens": false } }] }` |

A plugin runs with your rights. This one is three short files, [server.ts](server.ts), [tui.tsx](tui.tsx) and [trk.ts](trk.ts), and starts no program but `trk`.

## What it does not show

The strip is about the session that you look at. An issue that a subagent has claimed itself stands in the session of the subagent.

## Checks

`python3 integrations/opencode/test.py` runs two sessions of the installed OpenCode with the plugin, in a folder of its own. A server on this computer answers in place of the model, so it needs no account and costs nothing. [CT-05](../../docs/specs/finding.md#checks) holds the calls and `trk` together.

| ID | Observable result |
| --- | --- |
| CT-12 | The tokens of an OpenCode session and its subagent are in the run of the issue after the handover, none twice, and the strip with the claimed issue stands above the prompt. |
