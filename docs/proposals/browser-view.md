# See and steer the work in the browser

Status: postponed. On 2026-12-31 the owner approved the direction below together with the [terminal view](../specs/screen.md), which came first. Building it is not approved. The idea waits as TRK-37. [To pick it up](#to-pick-it-up) says how to begin.

## Problem

The terminal view answers what has to be decided. Some things a terminal shows badly or not at all: pictures and files, long texts, a drawing of what waits for what, a wide board, the work of several agents over time, and a link to one issue that can be passed on.

## Design

`trk web` starts a small web server inside `trk`, prints one address and ends with `Ctrl-C`. The page has the [views, words and keys](../specs/screen.md#trk-tui) of `trk tui`, and [several decisions are one push](../specs/screen.md#several-decisions-one-push) here as well. `trk serve` is something else, the shared storage of a team.

```text
page (TypeScript) ◄── JSON, live changes ──► trk web (Rust) ─► shared layer ─► rules
```

The page contains no rule. What is ready, what is allowed and what has not been sent comes from the [shared layer](../specs/screen.md#one-layer-below-all-screens). Terminal and browser can therefore not disagree.

### What to see

| To see | How | Library |
| --- | --- | --- |
| What an issue waits for and unlocks | A drawing from left to right, one column for each [step](../specs/finding.md#what-comes-first-and-what-belongs-together), with the issue in the middle and at most two steps to each side until more is asked for. Beside it the same as an indented list, for keyboard and screen reader. | None at first. In our own tracker the [largest connected group has 7 issues](../research/interactive-libraries.md#how-large-a-drawing-gets). If lines cross too often, dagre arranges them for 49 KB. |
| Board | Columns by state, milestone or step. A card can be dragged, and every move also has a key. A move is collected like any other decision, and never claims an issue or ends a claim. | None, the browser can drag |
| Who works on what | A band for each agent with its claims over time, its handovers and where it has stopped | None, drawn as SVG |
| Progress of a milestone | A bar of its issues by state, and what holds it up | None |
| The schedule over time | Milestones and projects with their dates on a line, in their order, and what moves when one is late. [Linear](https://linear.app/docs/timeline) shows projects this way, which gave the idea. Needs projects (TRK-81) and dependencies between them (TRK-229). | None at first, drawn as SVG |
| Texts | Parsed in Rust as for the terminal and sent as HTML, so both show the same. Pictures and files of the issue are shown in place. | None in the page |

**Idea, not decided:** choosing an issue in the drawing highlights only what leads to it and what follows, not its siblings. [Backlog.md](https://github.com/MrLesk/Backlog.md) does this in its Flow view, and it keeps larger drawings readable.

### Protection

The page can decide what a person can, so other programs and websites must not reach it:

1. It listens on this computer only. From elsewhere it is reached through an SSH tunnel.
2. Each start creates a secret, which is part of the printed address and is then kept in a cookie. Without it nothing is readable. It keeps out websites and accidental use. It is no protection against a program that runs under the same user and searches for it, just as such a program can run any command.
3. Requests with a foreign origin or host name are refused, and the page cannot be shown inside another.
4. Text from issues cannot run scripts, and nothing is loaded from elsewhere.
5. An agent cannot start it, as with `trk tui`.
6. A field that is unknown or not allowed is refused, never dropped in silence.

## Technology

| Part | Choice | Why |
| --- | --- | --- |
| Page | TypeScript with Preact, 12 KB | Suits live changes, keys and a board. React does the same with 217 KB. |
| Components | Our own, few: list, board, dialog, menu, picker with search. The browser brings dialogs and pop-ups. | Common libraries are made for React, and we need few parts. The picker is the hard one. If it is not good enough for keyboard and screen reader, Ariakit is the next choice (153 KB, not yet tried with Preact). |
| Style | Plain CSS with variables for light and dark | No further tool |
| Addresses of views and issues | A few lines of our own | Four views and one page for an issue |
| Building | esbuild and `pnpm`, only for those who change the page | The built page is in the repository and in the program. Users need no Node, `cargo install` keeps working, and a check compares the page with its source. |
| Server | axum and tokio, which `trk serve` already uses | Probably no further Rust package. The Markdown parser comes with the terminal view, and `uuid` can make the secret. |

The [sizes are measured](../research/interactive-libraries.md#libraries-for-a-page), minified and not compressed. The page should stay below 300 KB.

| Alternative | When it would be better |
| --- | --- |
| HTML from Rust with little script | If the browser is only for reading. Selecting several issues, dragging and unsent decisions get awkward. |
| Rust in the browser (WebAssembly) | If a second language has to be avoided. Usually larger downloads, slower builds and fewer ready-made parts. |

## What the terminal view has taught

Learned while building and reviewing `trk tui`, on 2026-12-31:

| Learned | For the page |
| --- | --- |
| Most faults were in the time between looking and storing: a row that moved under the key, a decision made while another was on its way, a refusal that held back the rest. | A decision takes along the issue as it was when its dialog opened. Collecting, sending and refusing are done, so the page only calls them and shows their outcome. |
| What is stored at once behaves differently from what is collected: taking back, ending a claim, a proposed decision. | Keep the question before it, bound to exactly what it was about. |
| A plan has to be judged when it is made. A loop that is only refused with the push holds up everything decided after it. | Ask the program after each drop on the board, and do not judge in the page. |
| Texts are lost when a window closes, and people expect them to be there again. | Use the same place for unfinished texts as the terminal, not the storage of the browser. Then either of them can go on. |
| A command that prints its reply cannot be used by a screen. Three had to be split into the change and its words. | The page needs outcomes as data. That is still open for these three. |
| Tests of a real program in a small terminal found faults that tests of single parts did not: text over the screen, a lost line, a wrong warning. | The page needs tests in a real browser from the first day. |

## What a trial has shown

On 2027-01-01 a throwaway page used the present code from outside (TRK-312): all seven tabs with their numbers, the search, the filter menu, an issue with its text and points, one decision that was stored and one that was refused. It took 102 lines of Rust and 10 of page. In the existing code 17 lines changed in six files, nearly all of them only to make something public. With 48 issues all tabs together came in 0.05 s and 36 KB, an issue in 0.01 s and a stored decision in 0.1 s, on SQLite and in a build without optimization.

| Part | Lines | For the page |
| --- | --- | --- |
| Reading, keeping and sending (`Source` in `tui/worker.rs`, `cli/screen.rs`) | about 360 | As it is |
| The lists of the tabs, search and counts (`Shown` in `tui/app/shown.rs`), completing and the filter menu | about 300 | As it is |
| What can be chosen and the decision that becomes of it (`tui/decide.rs`) | about 600 | As it is. Three sentences name keys and have to get them from outside |
| The words for where an issue stands, in `tui/draw.rs` | about 120 | As it is, once moved out of the drawing |
| Which earlier decision a new one replaces, when it is sent and what a refusal holds back, in `App` | about 250 | Mixed with messages and dialogs. The trial wrote the simplest case again. This is what really has to be separated |
| Keys, dialogs, scrolling and drawing | about 2,500 | Stays with the terminal |

**Chosen way:** nothing is split in advance. When the page is built, its first step moves the first four parts into a module of their own, unchanged, and separates the fifth, with the existing tests as the guard. Splitting everything now would have touched most files of the screen without a use. Until then the [rules for new parts](../specs/screen.md#one-layer-below-all-screens) keep that step small.

## What it costs after the terminal view

| Part | State then |
| --- | --- |
| What is ready, allowed or waiting. The tabs with their lists, search and filter. Storing, taking back, conflicts, lost replies. Noticing changes. | Reused, [tried](#what-a-trial-has-shown) |
| Which decision replaces another, and when they are sent | Reused once it is separated from the terminal |
| Reading Markdown | Reused, the output as HTML is new |
| Requests and live changes between page and program | New |
| Protection | New, with a review of its own |
| Views, issue page, forms, keys, light and dark | New, the largest part |
| Drawings, dragging, agents over time | New |
| Tests in real browsers and a second toolchain with its packages | New, and they remain as upkeep |

Everything that is to appear in both views has to be drawn twice from then on. Agents pay nothing: no reply changes except one line of help.

## Left out

Access from the network, which needs accounts and encryption. Editing settings, states and rules. Documents and decisions as files. Statistics. Diagrams in texts, which appear as their source: Mermaid alone has 2.5 MB and would pay only if issues often contain diagrams, loaded on demand. An editor with colors (CodeMirror, 493 KB): a text field with a preview has to do.

## To pick it up

Reopen when people who use `trk tui` miss drawings, pictures, comfortable reading or a link to an issue.

1. **Ask what is missed.** If it is only reading, build a page without decisions. Most forms, dragging and part of the protection drop out, and HTML from Rust may do. For readers without access there is the [page of the export](../specs/export.md#page).
2. **Build a trial page and throw it away:** the drawing with our own issues and with a larger project, the picker with keyboard and screen reader, the size, and live changes. It decides between our own drawing and dagre, and our own picker and Ariakit.
3. **Look at the versions again.** The packages were compared on 2026-12-31. Choose the tool for tests in real browsers, which has not been looked into. Playwright is one candidate.
4. **Bring this document up to date** with what the terminal view has taught, and ask the owner to approve the scope.

## Checks, if approved

| ID | Check |
| --- | --- |
| WB-01 | A request without the secret, or with a foreign origin or host, is refused, also for reading. The page cannot be framed. |
| WB-02 | Text, names of files and links from an issue run nothing, whatever they contain. Nothing is loaded from elsewhere. |
| WB-03 | Each view shows the same issues, order and reasons as `trk tui`. A drawing and its list contain the same. |
| WB-04 | Every decision, also a dragged one, follows UI-02 to UI-04 of the [terminal view](../specs/screen.md#checks). |
| WB-05 | Everything can be done with the keyboard. Light, dark and reduced motion are respected. |
| WB-06 | The page in the program belongs to its source and stays below its size. Installing needs no Node. |
| WB-07 | An open page that nobody uses causes no Git process after five minutes, and `Ctrl-C` leaves no process behind. |
