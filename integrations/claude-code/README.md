# `trk` in Claude Code

`trk-issues` is a [mod](https://code.claude.com/docs/en/plugins/mods/overview.md) for Claude Code. It shows above the prompt which issues the session works on:

```text
trk · PAY-8 waits for you · 2 of 5 done · 1 in progress · M2 3/8 Tax office
  ! PAY-8 Rounding of half cents
  ◼ PAY-12 Export for the tax office
  ◻ PAY-14 Refund in instalments › waits for PAY-12
  ✔ PAY-3 Receipt lacks the currency
  ✔ PAY-5 Reminder by letter
```

| Sign | Meaning |
| --- | --- |
| ! | Waits for you: a question, or a step that only a person can do |
| ◼ | This session works on it |
| ◻ | Open: a part of a claimed batch, or in the view you have named |
| ✔ | Handed over or closed |

It lists at most five issues, the finished ones last, and counts the rest by their stage: `… +6 issues (4 open, 2 done)`. The heading begins with what waits for you and ends with the [milestone](../../docs/specs/issues.md#milestones) of the unfinished issues and how many of all its issues are done. Once all of them are finished, it goes away until the session claims the next one. It is a display: nothing can be changed in it, and Claude Code can fold it away. It looks again when a session starts, after a command of the agent with `trk`, and at the end of a turn. Each look reads [only the copy in this clone](../../docs/specs/finding.md#for-a-display), so it sends nothing to the server, and a change by somebody else appears once this clone knows of it. Without `trk`, outside a project, after an error or after two seconds there is no strip until the next look, and the agent's commands are not affected.

## What you ask for is recorded

You need not say "add an issue". Ask for something in your own words, as a task, a bug or an idea, also while the agent works on something else. With each message of four words or more, the mod gives the agent one line that you do not see:

```text
If this asks for work, record it in trk before you start: trk new, or a point of an open issue. Not for a question or a tiny edit. You work on PAY-12.
```

The [lines for `CLAUDE.md`](../../docs/specs/cli.md#instructions-for-agents) say the same once at the beginning. This one stands beside the request, because rules fade in a long conversation. It is about 30 tokens for each message, and nothing for commands, notifications, short answers and projects without `trk`. The option `remind` of the mod switches it off. In [short sessions](../../docs/research/field-notes.md#a-line-beside-each-request) it changed nothing, and for long ones its benefit is not proven.

Codex can do the same without a mod: a [hook](https://learn.chatgpt.com/docs/hooks) for `UserPromptSubmit` in `.codex/hooks.json` may return `additionalContext`, once the person has trusted it. It cannot choose by the kind of message, so a script has to leave out short answers itself. We do not ship one and have not tried it.

## Install

You need Claude Code 2.1.287 or newer and a `trk` that knows `trk ls --session`. In a terminal, in the checkout of this repository:

```sh
claude plugin marketplace add ./integrations/claude-code
claude plugin install trk-issues@trk
```

To list the open issues of a [view](../../docs/specs/finding.md#views) as well, set the option `view` of the mod to its name in Claude Code's settings menu. `claude plugin uninstall trk-issues` removes it.

A mod runs with your rights. This one is a single file, [register.tsx](trk-issues/hooks/register.tsx), and starts no program but `trk`.

## Checks

`claude plugin validate trk-issues` checks the mod and `claude plugin test trk-issues` runs its tests, in this folder and without a model. [CT-05](../../docs/specs/finding.md#checks) holds the call and `trk` together.

| ID | Observable result |
| --- | --- |
| CT-01 | The strip has the right issues with the right signs, in the terminal and in the desktop app, and is there only while something is unfinished. |
| CT-03 | The reply of the agent's command is passed on unchanged, and only commands with `trk` lead to a new look. |
| CT-03 | The strip costs no tokens. Measured on 2026-12-30 with Claude Code 2.1.358 and two sessions with the same two prompts, one with the strip: the first request had 45,126 tokens in both, later ones differed only by what the model had written itself, and the text of the strip was nowhere in the recorded conversation. |
| CT-04 | Without a usable answer there is no strip, and the agent's command ends as usual. |
| CT-08 | A request of a person, also one typed while the agent works, comes with one line about recording it and the issue in progress. Commands, short answers, notifications and projects without `trk` get none, and an option switches it off. |
| CT-07 | The heading names the milestone of the unfinished issues with its progress, or several without their titles, and none if they have none. |
| CT-09 | The heading begins with the name of the issue that waits for the person, or the first one and how many more, and fits 80 columns. |
| CT-06 | After a look that failed or was too slow, the end of the turn brings the strip back. A view that cannot be read hides only its own issues. |
