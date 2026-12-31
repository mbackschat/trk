# What agents read before they can work

What an agent reads to find its way counts in every session, and a poor diagnostic costs a further call. The owner's projects locmetry and mdrun have worked on both. This note says what we take from them and why (2026-12-27).

Sources are `docs/agent-lessons.md`, `docs/help-design.md` and `docs/research/agents/` in locmetry, which hold the studies, and `docs/plans/usability.md` in mdrun. locmetry compared variants with Codex in controlled pairs and partly with Claude Sonnet informally. mdrun has design rules but no agent measurements, and says so. Neither tested a task tracker or text pasted into a project's `CLAUDE.md`.

## Adopted

| Lesson | Evidence | Here |
| --- | --- | --- |
| Agents open `--help`, not `-h` | 535 of 535 help calls in 310 Codex sessions | `trk --help` shows the whole usual way. `trk -h` stays an index for people. |
| An example alone saves nothing. With "reading more is optional" the covered task took 5 instead of 7.5 calls and a third less uncached input. | 36 sessions, then 54 that found no harm to other tasks | That sentence stands above the example in `trk --help` |
| A routing sentence is read as an instruction. "Start with the index" doubled the calls of an unrelated task. | 8 sessions | The instructions for `CLAUDE.md` call the help optional |
| Reading help and guides was 55 to 93 percent of what tools returned | About 480 sessions | Instructions of 0.8 KB cover all common cases, so that no help is needed. Shortening them further [cost more](#how-short-the-instructions-may-be). What only a batch needs is said in the reply that shows it. |
| Name the fix in the error | Sonnet: insufficient messages fell from 6 to 2 of 10. Codex: 5.5 instead of 6.5 calls. | [CL-10](../specs/cli.md#checks). A refusal also prints what the agent would look up next, such as plan, criteria or the changed description. |
| Agents filter merged output, and a warning on standard error vanished | Four incidents, reproduced | Errors go to standard output and say `error:` first |
| A partial or empty effect must not look like success | Reproduced twice | [CL-11](../specs/cli.md#checks) |
| Test help by running it | Design rule in both projects | A test runs the example in `trk --help` |

## Not adopted

| Idea | Why not |
| --- | --- |
| Mandatory guide discovery | [Section lookup](#offline-guides) is useful for installations without a checkout. Common commands should still work without reading another page. |
| Aggregate unrelated errors in every command (mdrun) | Single-issue actions seldom encounter several independent problems. [Creation plans](bulk-creation.md) do, so they report multiple causes together. |
| No text in `CLAUDE.md` at all | Without a hint an agent does not know that the tasks are in `trk`. One line that only names `trk --help` would cost that help, 1.8 KB, in each session that uses `trk`. |

## How short the instructions may be

On 2026-12-27 MEDIUM agents did the same two tasks with instructions of different length. "Read" counts instructions, help and replies of `trk`.

| Task | Instructions | Calls | of these help | Refused | Read |
| --- | --- | --- | --- | --- | --- |
| One issue, then a batch of three | 0.8 KB, names batches | 8 | 0 | 0 | 1.7 KB |
| | 0.5 KB, one issue only | 13 | 3 | 0 | 4.0 KB |
| | 0.8 KB, all common cases | 9 | 0 | 0 | 1.9 KB |
| Resume, use an answer, plan | 0.8 KB, first version of the commands | 25 | 2 | 3 | 7.7 KB |
| | 1.1 KB, names taking over and searching | 19 | 0 | 1 | 5.7 KB |
| | 0.5 KB, one issue only | 18 | 2 | 0 | 7.4 KB |
| | 0.8 KB, all common cases | 18 | 0 | 0 | 3.8 KB |

What the short text left out, the agents fetched from help that is longer than what was saved. It is one run each, and the commands changed in between, so only the direction counts: name the common cases, because the first lookup costs more than the lines. In the last two runs, all that `trk` made the agents read was 1 to 2 percent of their 44,000 to 48,000 new tokens, at about four bytes per token. Each request also read about 37,000 tokens again from the cache. So from here on, a saved request is worth more than a shorter reply.

Agents also asked for things that cost none of them a call: a label for the claimant's name, a mark for parts of a claimed batch, a remark that finishing ticks the rest of the plan. These stay as they are, because every session would pay for them.

## Consequences for our own tests

The method is in [tests with real agents](../agent-tests.md). Our tests of 2026-12-27 found faults, but they prove no saving: one run each, and the agents had inherited this repository's instructions.

## Offline guides

On 2026-12-29, one source checkout and an installed binary gave different answers to the question “What if I edited a linked plan after losing the reply?” An agent with the source could read the 1,249-byte recovery excerpt in [creation](../specs/creation.md#recover-a-lost-reply). The full specification was 8,805 bytes. The installed `trk create-many --help` was 912 bytes and covered a normal retry. A binary-only user lacked a direct explanation for the conflicting payload.

A MEDIUM comparison and local checks of mdrun 0.4.2 found the following sizes. These are command output bytes, without provider framing.

| Read | Bytes |
| --- | ---: |
| `mdrun guide documents` | 15,941 |
| `mdrun guide documents --sections` | 455 |
| `mdrun guide documents --section showcase-cli-options` | 3,493 |
| `trk -h` before guides | 1,294 |
| `trk --help` before guides | 2,519 |
| `trk next --help` before guides | 547 |
| `trk finish --help` before guides | 539 |

mdrun embeds the maintained Markdown and selects headings outside code fences in [guides.rs](https://github.com/mbackschat/mdrun/blob/main/src/guides.rs). Its [manual](https://github.com/mbackschat/mdrun/blob/main/src/manual.rs) derives pages from the public command model. The rendered `mdrun-verify` page at 80 columns took 8,597 bytes, including common reference material. For trk, keep a short main manual with task pointers, derive command references from the parser and use the same Markdown online and in the executable. Opening an index first would turn a known lookup into two calls. Keep the optional direct route alongside the relevant command and leave the ordinary two-call claim and handover unchanged.

[Linear's import guide](https://linear.app/docs/import-issues) separates provider choices from detailed [CLI importer instructions](https://linear.app/docs/cli-importer). That supports task-based navigation. Those pages give no evidence of an offline guide mechanism or a token advantage for this CLI. trk’s installation and usage measurements determine that choice.

## Executable examples

[The tour](../walkthrough.md) and [scripting examples](../scripts.md) already run against a disposable SQLite tracker via [walkthrough.sh](../../scripts/walkthrough.sh). Before EX-01, missing mdrun or jq exited successfully and recording could mask a failed check. Output equality alone cannot establish exit status or stored state.

The MEDIUM review of [mdrun’s verification guidance](https://github.com/mbackschat/mdrun/blob/main/docs/guides/verification.md) separates three checks. An included excerpt can match its source via `mdrun sync --check --require-include`. Replaying a reviewed source tests its output. An independent query checks its effects. The [example checks](../specs/examples.md) apply these distinctions to a claim followed by a refused and a corrected handover. On 29 December 2026 the replies took 195, 168 and 13 bytes respectively. The refusal keeps the claim and both open criteria. The correction hands over both marks. The illustrated recovery takes three user calls and 376 reply bytes. Getting it right first time takes two and 208. The three independent status projections run only during verification.

A second MEDIUM review compared the [LOCmetry VHS tape](https://github.com/mbackschat/locmetry/blob/main/scripts/demo.tape) with [mdrun’s recorder](https://github.com/mbackschat/mdrun/blob/main/scripts/record_demos.py). The tape fixes geometry and hides setup, with optional postprocessing. The recorder captures real command output in an asciicast, checks results and terminal bounds, and renders afterward. Glow and jq can show what happens to the output. A [short tape](../specs/examples.md#recording) fits this one scenario without a new runtime or ordinary verification dependency. Both designs leave routine command calls and bytes unchanged.

## Cost of finding a recovery command

On 2026-12-29 the mdrun 0.4.2 local binary printed 1,109 bytes for `-h` and 2,621 for `--help`. The documents guide took 15,941 bytes, its section index 455 and the chosen section 3,493. Its 14 generated manuals shared an appendix. In the 8,735-byte source page for `mdrun-verify`, 6,633 bytes from EXIT STATUS onward also occurred verbatim in the main and guide pages. This makes any one page a self-contained reference, at a cost each time a reader opens another. trk keeps the common contract in the main page and specific decisions close to the command. The [manual generator](../../scripts/manuals.py) checks examples, command names, options and guide sections against the actual candidate in an empty directory. It keeps the [main page](../man/trk.1) as the single reference for common behavior. The first 32-command candidate required 55 local invocations during generation including aliases and section validation, with no change to ordinary help or worker dispatch. The long help listing is curated. A newly added command must be added to that listing and the [examples](../../scripts/manuals.json). An incompatible listing format stops packaging.

The following [scripted lookups](../../tests/suite/guides.rs) used a fresh directory, a debug binary on Apple Silicon and the [offline token estimate](../specs/budgets.md#proving-savings). Each invocation includes the typed `trk` command. Wall time covers the process and reply. No project data, Git processes or live agents were involved. The previous binary had no offline guide, so the fair comparison for a known question uses the full guide in this build. A shorter reply is useful only if it answers the question.

| Find out how to retry a lost creation reply | Invocations | Command + reply bytes | Estimated tokens | Wall time |
| --- | ---: | ---: | ---: | ---: |
| Read `trk guide plans` | 1 | 15 + 1,626 | 354 | 7 ms |
| Read `trk guide plans --section retry` | 1 | 31 + 551 | 115 | 7 ms |
| List sections and choose one | 2 | 57 + 572 | 126 | 12 ms |
| Mistype the section and correct it from the error | 2 | 63 + 642 | 144 | 14 ms |
| Discover topic and section, then read | 3 | 66 + 861 | 197 | 19 ms |

The topic list cost 289 reply bytes. The pointer in `--help` added 19 bytes and six estimated tokens. Short help lost nine bytes and two tokens. Help for `next` and `finish` was unchanged at 547 and 539 bytes. The [introduction](../../README.md#get-started) used six commands including setup, one deliberate refusal and a review lookup. It took 204 argument bytes and 1,268 reply bytes, an estimated 386 tokens in 311 ms. Checking stored state in the test is separate. Ordinary claim and handover still require two invocations without a documentation lookup.
