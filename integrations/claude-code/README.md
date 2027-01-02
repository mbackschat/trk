# `trk` in Claude Code

`trk-issues` is a [mod](https://code.claude.com/docs/en/plugins/mods/overview.md) for Claude Code. It shows above the prompt which issues the session works on:

```text
trk · PAY-8 waits for you · this session: 1 in progress, 1 open, 1 in review, 1 done · M2 3/8 Tax office
  ! PAY-8 Rounding of half cents
  ◼ PAY-12 Export for the tax office
  ◻ PAY-14 Refund in instalments › waits for PAY-12
  ◆ PAY-3 Receipt lacks the currency
  ✔ PAY-5 Reminder by letter
```

| Sign | Meaning |
| --- | --- |
| ! | Waits for you: a question, or a step that only a person can do |
| ◼ | This session works on it |
| ◻ | Open: a part of a claimed batch, or in the view you have named |
| ◆ | Handed over, for you to review |
| ✔ | Closed |

It lists at most five issues, first what is unfinished and then what was finished last, and counts the rest by their stage: `… +6 issues (4 in review, 2 done)`. It is about the issues of this session and not about the whole project, which `trk tui` shows. The heading begins with what waits for you, counts the other issues of the session and ends with the [milestone](../../docs/specs/issues.md#milestones) of the unfinished issues and how many of all its issues are done. Once all of them are handed over or closed, it goes away until the session claims the next one. It is a display: nothing can be changed in it, and Claude Code can fold it away. It looks again when a session starts, after a command of the agent with `trk`, and at the end of a turn. Each look is one call of [`trk strip`](../../docs/specs/finding.md#for-a-display), which reads only the copy in this clone, so it sends nothing to the server, and a change by somebody else appears once this clone knows of it. Without `trk`, outside a project, after an error or after two seconds there is no strip until the next look, and the agent's commands are not affected.

## What you ask for is recorded

That the agent records your requests is a rule in the [lines for `CLAUDE.md`](../../docs/specs/cli.md#instructions-for-agents), which you can read and change. For long sessions the mod can repeat it beside each of your messages. This is off unless you switch on the option `remind`, because you do not see the line and its benefit is not proven. The [cookbook](../../docs/cookbook.md#requests) says when it is worth trying and how to do the same without the mod.

## What an issue has cost

The mod also counts the tokens of the session, including those of its subagents, and [`trk stats`](../../docs/specs/budgets.md#figures) shows them for each finished issue, member or label. Before each `trk` command of the agent it tells `trk` on this computer how many there were since the last one, and the handover takes the sum along. That costs the model nothing and sends nothing of its own. Only the three numbers for new input, cached input and output are stored, and **everybody who can read the tracker sees them**. The option `tokens` switches it off.

Everything the session does while it holds an issue counts for that issue, also a question about something else. A session that holds several issues divides its tokens equally among them. A claim made before the mod counted stays unknown, and so does one that is handed over in another clone.

## Install

You need Claude Code 2.1.287 or newer and a `trk` that knows `trk strip`. In a terminal, in the checkout of this repository:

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
| CT-08 | A request of a person, also one typed while the agent works, comes with one line about recording it and the issue in progress. Commands, short answers, notifications and projects without `trk` get none, and nobody gets it without the option `remind`. |
| CT-07 | The heading names the milestone of the unfinished issues with its progress, or several without their titles, and none if they have none. |
| CT-09 | The heading begins with the name of the issue that waits for the person, or the first one and how many more, and says that it counts the issues of this session. What is only handed over is not counted as done. |
| CT-10 | The tokens of the session, its subagents and its compactions are reported before the agent's next command with `trk`, none twice and none lost after a failed report. The option `tokens` switches it off. |
| CT-06 | After a look that failed or was too slow, the end of the turn brings the strip back. A view that cannot be read hides only its own issues. |
