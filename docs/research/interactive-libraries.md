# Libraries for a terminal and a browser view

**31 December 2026.** Evidence for the [decision about screens](../proposals/README.md#interactive-views): which libraries a terminal and a browser view of `trk` could use, what they cost, and how a view notices changes. Written before [`trk tui`](../specs/screen.md) was built. The first part is about the terminal, then come [the page](#libraries-for-a-page), [noticing changes](#noticing-changes) and [the size of a drawing](#how-large-a-drawing-gets).

**[M]** = measured here (macOS arm64, rustc 1.98.0, release, `strip`, thin LTO; one minimal list-and-detail program per library). **[R]** = read in documentation or source. Versions are non-yanked and at least 14 days old, dependencies included; a fresh resolve today pulls younger ones (`libc`, `syn`, `bitflags` and others), so pin with `cargo update --precise`.

## Candidates

"Crates" counts compiled normal dependencies on macOS via `cargo tree` (Linux is one more; r3bl 291). "Added" is binary size above hello world (332 KiB). Licences and minimum Rust (MSRV) are declared values [R]; "–" means none declared.

| Stack | Release [R] | Licence, MSRV | Crates [M] | Added KiB [M] |
| --- | --- | --- | --- | --- |
| [ratatui](https://crates.io/crates/ratatui) + [crossterm](https://crates.io/crates/crossterm), no default features | 0.30.2 (2026-06-19) + 0.29.0 (2025-04-05) | MIT, 1.88 | 60 | 320 |
| same, ratatui defaults | | | 68 | 337 |
| ratatui + [termion](https://crates.io/crates/termion) | 4.0.6 (2025-11-21) | MIT, – | 44 | 302 |
| ratatui + [termina](https://crates.io/crates/ratatui-termina) | 0.1.0 (2026-06-19), termina 0.3.3 | MIT (termina also MPL-2.0), 1.88 | 52 | 302 |
| ratatui + [termwiz](https://crates.io/crates/termwiz) | 0.23.3 (2025-03-20) | MIT, – | 119 | 1,139 |
| [cursive](https://crates.io/crates/cursive) | 0.21.1 (2024-08-03), core 0.4.7 (2026-06-12) | MIT, core 1.70 | 61 | 483 |
| [iocraft](https://crates.io/crates/iocraft) | 0.9.7 (2026-12-08) | MIT/Apache-2.0, – | 80 | 1,979 |
| [tui-realm](https://crates.io/crates/tuirealm) | 4.1.0 (2026-05-02) | MIT, 1.88 | 72 | 435 |
| [r3bl_tui](https://crates.io/crates/r3bl_tui) | 0.7.8 (2026-01-23) | Apache-2.0, – | 262 | not measured |

**Maintenance [R].** The GitHub repositories of ratatui, crossterm, wezterm (termwiz), cursive, iocraft, tui-realm and r3bl are unarchived with commits since October 2026; termion and termina were not checked. crossterm has had no release since April 2025 and has 236 open issues and pull requests.

**Advisories [R]** (OSV, which carries RustSec): none filed against these libraries. r3bl's lockfile contains unmaintained `bincode`, `chrono`, `fxhash`, `instant` and unsound `memmap2`.

**Nothing newer has become common [R].** Downloads in 90 days: ratatui 33.5 million, cursive 332,000, iocraft 94,000, tui-realm 49,000, r3bl 45,000, ftui 34,000 (non-standard licence), rat-salsa 3,000, SuperLightTUI 2,000.

**Why not the others.** cursive's loop [sleeps 30 ms between empty polls](https://docs.rs/crate/cursive_core/0.4.7/source/src/cursive_run.rs) [R]. iocraft's full-screen mode is a future that needs an executor, and the binary is large. tui-realm adds a component framework over ratatui that a few views do not need. r3bl brings tokio, syntect and C code [M]. termion, termina (new, partly unstable API) and termwiz save little or cost much, and crossterm is the [most used backend](https://ratatui.rs/concepts/backends/comparison/) [R].

## Text input and Markdown

| Crate | State [R] | Finding |
| --- | --- | --- |
| [tui-input](https://crates.io/crates/tui-input) 0.15.6 (2026-12-11, MIT) | active | single line; kept a joined emoji whole [M] |
| [ratatui-textarea](https://crates.io/crates/ratatui-textarea) 0.9.5 (2026-11-28, MIT, 1.86) | ratatui organisation's fork | multi-line, undo, wrap; inserts inside a joined emoji [M]; open bugs: [CJK cursor vanishes](https://github.com/ratatui/ratatui-textarea/issues/35), [paste panic](https://github.com/ratatui/ratatui-textarea/issues/47) |
| [tui-textarea](https://crates.io/crates/tui-textarea) 0.7.0 (2024-10-22) | last commit 2024-12 | do not start on it |

For Markdown, map [pulldown-cmark](https://crates.io/crates/pulldown-cmark) 0.13.6 events to ratatui lines yourself. Older 0.13 releases have advisories for the wikilink option ([0414](https://rustsec.org/advisories/RUSTSEC-2026-0414.html), [0433](https://rustsec.org/advisories/RUSTSEC-2026-0433.html)). [tui-markdown](https://crates.io/crates/tui-markdown) 0.3.15 adds 11 crates and 279 KiB without default features, 37 crates and 1.3 MiB with them, including a C regex library and [unmaintained bincode](https://rustsec.org/advisories/RUSTSEC-2025-0141.html) [M]. `Paragraph` scrolls, but asking it for the wrapped height [needs an unstable feature](https://docs.rs/crate/ratatui-widgets/0.3.2/source/src/paragraph.rs), so wrap the text yourself if you need scroll bounds [R].

## Practice

### Restoring the terminal

- **Panic:** `ratatui::init` and `run` [install a restoring hook](https://docs.rs/ratatui/0.30.2/ratatui/fn.init.html) [R]. It is process-wide, so a panicking worker thread also restores the terminal while the UI keeps drawing: treat a closed worker channel as fatal. Extend the hook if you enable bracketed paste or mouse capture.
- **SIGTERM:** the terminal is **not** restored [M]. Register a `signal-hook` flag (0.3.18 is already in the tree through crossterm) and check it in the loop.
- **SIGHUP:** with SIGHUP ignored and the terminal closed, crossterm spins at about 100 % CPU inside `read` or `poll` [M] ([issue 793](https://github.com/crossterm-rs/crossterm/issues/793); [the loop does not leave on end of file](https://docs.rs/crate/crossterm/0.29.0/source/src/event/source/unix/mio.rs) [R]). So do not catch SIGHUP with a flag, and reset it to its default at start.
- **Ctrl-Z:** [raw mode](https://ratatui.rs/concepts/backends/raw-mode/) sends no signal; the key arrives as input. Restore, raise `SIGTSTP`, then set up again and clear, as the [official template](https://github.com/ratatui/templates/blob/main/component-generated/src/tui.rs) does [R].
- **Resize:** crossterm reports it as an event, and ratatui adapts on the next draw [R].
- **`$EDITOR`:** leave the alternate screen and raw mode, run it, re-enter and clear. No other thread may be reading the terminal meanwhile, or it [takes the editor's keys](https://ratatui.rs/recipes/apps/spawn-vim/) [R]. Keep the temporary file until the save succeeded, and save against the revision you started from.

### Events without an async runtime

crossterm allows `read` and `poll` [from one thread only](https://docs.rs/crossterm/0.29.0/crossterm/event/index.html), and without its async stream a blocked `read` cannot be woken [R]. So the main thread draws when something changed, calls `poll(250 ms)`, then drains an `mpsc` channel from a worker thread. For a SQLite store the worker can watch [`PRAGMA data_version`](https://sqlite.org/pragma.html#pragma_data_version) for other writers [R].

| Idle for 10 s [M] | CPU ms | Context switches |
| --- | --- | --- |
| ratatui, blocking `read` | 3.5 | 10 |
| ratatui, `poll(250 ms)` | 13.8 | 54 |
| iocraft | 5.9 | 40 |
| cursive default | 10.3 | 620 |
| tui-realm, 10 ms listener as in its example | 132.6 | 2,129 |

### Testing

| Layer | Catches | Misses |
| --- | --- | --- |
| Unit tests of `update` (key or message in, state and effects out) | behaviour | drawing |
| `TestBackend` with `assert_buffer_lines` | layout, wide characters, styles | escape codes, signals |
| [insta snapshots](https://ratatui.rs/recipes/testing/snapshots/) (1.49.0) of the backend | layout regressions | colour and bold or reverse: the view [writes symbols only](https://docs.rs/crate/ratatui-core/0.1.2/source/src/backend/test.rs) [R] |
| PTY tests: `portable-pty` 0.9.0 with `vt100` 0.18.1, or `expectrl` 0.9.0 | restore after panic, SIGTERM and Ctrl-Z; editor handover with a fake editor; hang-up spin; `NO_COLOR` bytes | slower and timing-sensitive, so keep few |

### Accessibility

- **[NO_COLOR](https://no-color.org/) trap [M]:** under `NO_COLOR=1`, crossterm 0.29 writes `ESC[;m` in place of colours, which also clears the reverse or bold that ratatui has just set, so a highlighted selection can vanish. Call `crossterm::style::force_color_output(true)`, handle `NO_COLOR` in your own theme (no colours, keep modifiers) and test the bytes.
- **16 colours, light and dark:** use named ANSI colours and the default background, so the user's theme decides and no detection is needed. GitHub CLI [moved to 4-bit colours](https://github.blog/engineering/user-experience/building-a-more-accessible-github-cli/) for this [R].
- **[Never colour alone](https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html):** write state and priority as text or a glyph, and mark the selection with `>` too.
- **Screen readers:** constant redraws are [hard to follow in speech](https://github.blog/engineering/user-experience/building-a-more-accessible-github-cli/) [R]. Keep the plain CLI as the accessible route: every action in the interface also has a command, and no spinners.

### Habits worth copying [R, not tried]

| Tool | Behaviour |
| --- | --- |
| lazygit | [`?` opens the key menu](https://github.com/jesseduffield/lazygit/blob/master/docs/keybindings/Keybindings_en.md); [`z`/`Z` undo and redo](https://github.com/jesseduffield/lazygit/blob/master/docs/Undoing.md), but never what was pushed; warnings [can be switched off](https://github.com/jesseduffield/lazygit/blob/master/docs/Config.md) |
| gitui | [context help](https://github.com/gitui-org/gitui), [remappable keys](https://github.com/gitui-org/gitui/blob/master/KEY_CONFIG.md) |
| taskwarrior-tui | [live filter, multiple selection, configurable keys](https://github.com/kdheepak/taskwarrior-tui) |
| gh-dash | [`?` lists keys for the current context, `/` edits the view's query](https://github.com/dlvhdr/gh-dash/blob/main/docs/src/content/docs/getting-started/keybindings/global.mdx) without saving it |
| k9s | [`?` help, `:` commands, `/` filter, Esc back](https://github.com/derailed/k9s); delete asks for confirmation; a read-only mode |
| jjui | [keys for the selection in the status bar](https://github.com/idursun/jjui), multi-select, undo, shows the command it ran and its output |

For `trk`: one key table drives dispatch, footer and `?`. `/` filters live and Esc always goes back one level. A selection of several issues becomes one batched write. Confirm only what cannot be undone, and offer undo only as a new recorded change. Show the equivalent `trk` command after each write. Leave a command palette and configurable keys for later; the key table makes both cheap.

## Structure

Model, update, view ([Elm architecture](https://ratatui.rs/concepts/application-patterns/the-elm-architecture/)), with no component framework.

```text
tui/mod.rs     setup, restore, signals, main loop
tui/app.rs     state; update(message) -> effects; no terminal, no storage
tui/keys.rs    (context, key) -> action, with help text
tui/view/      list, detail, board, form, help: draw from &state only
tui/worker.rs  thread owning the store; commands in, snapshots and results out
tui/editor.rs  handover to $EDITOR and back
```

The worker calls the same operations as the CLI, so issue rules are not repeated and a later SDK has one seam. The interface shows "saved" only after the worker's reply. A board is a row of columns, each a list with its own selection; a form is a few `tui-input` fields plus `$EDITOR` for long text.

## Recommendation

Use **ratatui 0.30.2** (`default-features = false, features = ["crossterm"]`) with **crossterm 0.29.0**, **tui-input 0.15.6** and **pulldown-cmark 0.13.6** (`default-features = false`), long text in `$EDITOR`, and the structure above. Together that is 64 compiled crates, 39 of them not yet in the project's lockfile, and about 664 KiB in an isolated program [M]; no advisories. The size inside `trk` itself is unmeasured.

**What would change it:** if long text must be written inside the interface, add ratatui-textarea 0.9.5 (7 more crates, 115 KiB [M]), after checking its two open bugs and the emoji behaviour.

**Not verified:** runtime behaviour on Linux; Ctrl-Z and resize (read only); any screen reader; the listed tools were not run.

## Libraries for a page

Bundled with esbuild 0.28.2, minified, one entry file for each that keeps the named parts [M]. All versions were at least 14 days old, dependencies included.

| Library | For | KB | KB compressed (gzip) |
| --- | --- | --- | --- |
| Preact 11.3.0 with hooks | Building the page | 12 | 5 |
| React 19.3.1 with react-dom | The same | 217 | 67 |
| @dagrejs/dagre 3.1.5 | Arranging a drawing of dependencies | 49 | 17 |
| elkjs 0.12.2 | The same, with more layouts | 1,461 | 440 |
| Ariakit 0.4.44, combobox only, on Preact's React layer | A picker with search for keyboard and screen reader | 153 | 54 |
| marked 18.4.2 with DOMPurify 3.5.1 | Markdown in the browser | 92 | 30 |
| CodeMirror 6 with Markdown | An editor with colors | 493 | 169 |
| Mermaid 13.0.0 | Diagrams in texts | 2,568 | 910 |

**Conclusion.** Preact with plain CSS is enough for lists, a board, bars and a drawing in columns. Markdown is parsed in Rust, by the parser the terminal needs anyway, so the page needs neither of the two libraries for it. dagre is the first addition if lines cross too often, Ariakit if an own picker is not good enough. Mermaid would only pay if issues often contain diagrams, and then loaded on demand.

**Not verified:** no page was built or opened. Ariakit was bundled with Preact but not run.

## Noticing changes

All commands of a checkout share SQLite files in the user's data folder. A second process asked them for [`PRAGMA data_version`](https://sqlite.org/pragma.html#pragma_data_version), in a throwaway project with a local Git remote, one run each [M].

| Event | File | Visible after |
| --- | --- | --- |
| An agent claims an issue (command took 317 ms) | Local copy | 282 ms after the start of the command |
| An agent records progress | Waiting notes | 23 ms |
| `trk ls` | – | No change is reported |

One look takes 3.4 µs, without Git or network. A view has to watch both files, because progress first waits in the second one. Changes from other computers do not appear this way. They need a fetch.

The finished `trk tui` was measured once on 2026-12-31 with a local copy of this project's tracker of more than 200 issues, as a release build at 120 × 30 [M]. The first picture took 0.8 s, most of it the first copy from Git. At rest it used 0.01 s of processor time in 50 s. A claim and three notes were visible 0.5 s after the start of their commands.

## How large a drawing gets

Our own tracker on 31 December 2026: 213 issues with 43 dependencies between 54 of them. The largest connected group has 7 issues, the longest chain 6 steps, and no issue has more than 4 direct neighbors [M]. One project says little about others. A larger one should be tried before a layout library is ruled out.
