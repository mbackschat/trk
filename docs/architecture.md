# Architecture

The [specifications](specs/README.md) say what the current program does. This document records how it is built and why. The [product boundaries](PRODUCT.md#name-and-boundaries) say what belongs to it.

## Decisions

For every design and review, use the [agent cost checks](specs/budgets.md#design-and-review). Separate the agent's tool calls and tokens from backend latency and resource use.

| Decision | Reason | Alternatives |
| --- | --- | --- |
| **Rust** (owner, 2026-12-27) | Small standalone program, strict checks of the issue rules, mdrun's release setup can be reused | Go: faster builds (0.6 s against 1.1 s after an edit in prototypes), larger program (10.7 against 5.1 MiB) |
| **No GraphQL** | No client needs it | `juniper`, if a public API is ever needed |
| **Storage behind an adapter, with git branches, our own server and SQLite from the start** (owner, 2026-12-27) | Team work is the normal case. Git needs nothing to host, the server is the best option once a machine exists. [Three real implementations](specs/storage.md#backends) keep the contract free of any one store's habits. | Hosted Postgres: needs an account and database access for everyone. |
| **The installed `git` program** | Credentials, SSH and proxies already work | A git library: another large dependency that must repeat that setup |
| **Fast enough means 500 issues a day** (owner, 2026-12-27) | That is one change every 14 seconds in a working day, and every backend manages it. Tokens per finished issue matter far more. The server and SQLite exist to keep the contract honest and to be usable, not to be fast. | Speed targets and load tests per backend: they answered no open question and took over the owner's machine |
| **Checks use two cores and few writers** (owner, 2026-12-27) | They run before every commit, on a machine somebody is working on. Two or three writers show a lost change or a double claim. | Ten writers: heavy, and they show the same kinds of fault as three |
| **Tests use Git only where Git is the subject** (owner, 2026-12-30) | One push starts about eight processes, and most tests check rules that are the same for every backend. They use `sqlite`, or `server` if several people take part. The storage contract, recovery, commits, notes that wait for a push, and one whole journey run on Git. A guard counts the tests that use it. | Every test on Git: about 57,000 processes in a full run. A backend only for tests: it would prove nothing that SQLite does not prove. |
| **One Rust test program, build folder up to 3 GB** | Every further test program links all dependencies again, and Cargo never deletes old builds. `scripts/check.sh` does. Outside it a scratch folder reached 4.4 GB (2026-12-27), so both clients use the same [scratch warning](agent-tests.md#repository-checks). | A separate program per test file |
| **Files of at most 1,000 lines of code, tests of at most 2,000** (owner, 2027-01-01) | Agents and people read and search a file as a whole. Two test files had grown to almost 3,000 lines and one command file to 2,350, because nothing said stop. `scripts/file_sizes.py` refuses more and names a changed file from 600 and 1,000 on. [LOCmetry](https://github.com/mbackschat/locmetry) counts, so comments and blank lines cost nothing and nobody saves on them. Its [settings](../.locmetryrc) say what belongs to the product. | Exceptions for old files: they were split at once, by topic and without changing a line. Physical lines: they punish comments. |
| **TOML for settings, JSON for records** | One simple parser each | YAML |
| **Markdown files for people** (owner, 2026-12-28) | People read issues in folders and on the git host. The git backend [stores issues as Markdown](specs/git-backend.md#an-issue-as-a-file), and every backend shows [the same files](specs/cli.md#issues-as-files) in the project. | JSON only: a description is one long line there |

Prototype figures come from one busy Apple silicon Mac and are approximate.

## Questions for each change

Faults that had passed all tests taught us to ask these. A test answers each that applies.

| If the change | Ask |
| --- | --- |
| stores something | What if somebody else writes between any two steps? Is a record that could not be read again refused before it is stored, by the same function that reads it? Is success said only after it is stored? |
| adds a command that writes | What does a repetition do, and one with other content? Does `trk move --preview` still work afterwards? |
| touches files or the folder of Git | What if it was copied, restored, merged or interrupted? People do that without `trk`. |
| compares by a number, a name or an address | What if another thing has the same one? |
| runs by itself | What could make it repeat or undo itself? |
| works across repositories | Does it hold in each of them, from the claim to the review, and not only in the first? |
| prints a command | Does a test send it exactly as printed? |
| changes a refusal or the name of a field | Which tests and documents still have the old words? |
| is seen on the screen | What if an answer arrives after another box was opened, or what was shown has changed since? How does it look with our own tracker, in four sizes? |

A test that fails now and then is a finding until its cause is known. Before something is recommended, ask whether anybody needs it at all, and try the case of the person who asked.

## Structure

```text
cli ─► tracker (local copy; loop: sync, apply rules, commit) ─► storage contract ─► git | server | sqlite | git-folder
         │
         └─► rules (pure functions: state + command + time → changes)
```

- `rules` uses no clock, files, network or random numbers. They are passed in. All issue behavior is tested here. The [token counters](../src/usage.rs) keep an overflow visible instead of wrapping around.
- Only the git backend knows about tracker branches and pushes. The SQLite backend owns the authoritative database. The server delegates storage to it. Independently, every client uses SQLite for its [local copy and pending notes](specs/storage.md#local-copy).
- `cli` never changes records itself.
- [`work`](specs/screen.md) stands between the rules and a screen. It gives facts without words, so that the terminal and later the browser show the same as the commands.

## Dependencies

Expected: `serde`, `serde_json`, `toml`, `clap`, `rusqlite` with its bundled SQLite, and a UUID library. A screen adds a Markdown parser, `pulldown-cmark` without default features. Version 0.13.6 is 62 days old, brings `unicase` as its only new package, and the wikilink option with the known advisories is off (2026-12-31). [`trk tui`](specs/screen.md) adds `ratatui` with `crossterm` and `signal-hook`, `tui-input` 0.15.6 for one line of text (20 days old, no new package below it), and `vt100` for tests ([why these](research/interactive-libraries.md)). Of the 59 new lines in the lockfile none is younger than 14 days, yanked or named in an open [RustSec](https://rustsec.org) advisory. `kasuari` and `line-clipping` are held at older versions for their age. The program grew from 13.0 to 13.8 MB. The server adds `axum` with `tokio`, its client `ureq`, and tokens `sha2`. Everything else needs a demonstrated reason. Only the server process uses an async runtime.
