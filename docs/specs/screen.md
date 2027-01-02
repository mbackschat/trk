# What a screen shows

`trk tui`, and later `trk web`, show a person what waits for a decision, who works on what and what comes next. The [browser](../proposals/browser-view.md) is kept for later. `trk tui` shows everything, opens the [editor](cli.md#editing-texts), decides what waits for a person, plans the work and ends claims.

## `trk tui`

| Tab | Always shows |
| --- | --- |
| **1 For you** | How the project stands in one line: what is done, what waits for you, what is in progress, what is ready, and the next milestone. Then what to answer, review, sort, decide or confirm, since when, and which issues wait for it. Below it, in the same list, stand what is being worked on and what was closed in the last 7 days. Each of the three has a heading and can be folded, and the cursor goes through all of them. |
| **2 Agents** | Who works on what since when. What the agent has said stands below it in one line: the current step, the last note and how long ago the last sign of life was. The issue beside it has the rest, also the [reported tokens](budgets.md). What nobody has said is left out. Only 7 quiet days or a passed deadline are marked, with the key that frees the issue. |
| **3 Work** | What is planned and worked on, by state, with the reason why something is not ready, or [in other sections](#sections). Then what was closed in the last 7 days with the last one first, and a row that lists all closed ones with `Enter`. The issue that `trk next` would give says so. |
| **4 Backlog** | What nobody has planned yet: the issues of every state of that kind, by priority and in the order that people have given them. Here `K` and `J` move an issue, and `s` plans or drops it. |
| **5 Milestones** | The schedule, as [`trk milestone --steps`](issues.md#milestones) gives it: the open milestones in order, each with its progress, its date, what waits for a person or for work elsewhere, and its next 20 issues with what they wait for. An opened one lists all that is open by its steps. Below them stand the open issues without a milestone, and then the closed milestones. |
| **6 Order** | What agents can be given, by priority and in the [order by hand](issues.md#an-order-by-hand) within each. It says which order agents follow, and here `K` and `J` move an issue. |
| **7 Board** | The issues of 3 and 4 in columns of at least 24 characters, as many as fit beside each other. Where there is room, the states without issues have one too. A long title takes a second line. An opened issue stands in a window over them. The arrows reach the others, and a line above the columns names those on each side with their numbers. |
| **8 Docs** | The Markdown [documents of the checkout](decisions.md#all-documents): first the decisions by how far they are, those that wait for somebody at the top, then the others by folder. The page beside shows the text and the issues that it names. |
| **9 Stats** | How the project develops, [in figures](#the-figures): created and finished as curves, the milestones with a forecast, the oldest work, what blocks most, states, people and activity. Each number opens the issues that it counts. |
| **0 Sprint** | The open issues by [sprint](sprints.md). Only if the project has any. |

- **A tab has one list and no modes** ([why](#how-the-screen-is-designed)). `/` narrows all tabs in their place until `Esc`, and a highlighted bar below the tabs says so as long as it lasts. From 100 × 24 characters on, a line below it names state, label, priority, milestone, assignee and sorting, each with what holds now, and a click opens its list there. A narrower window has the same under `f`. The lists follow while somebody types, and `Esc` before `Enter` brings back what was there. What fits in Backlog is found too, unlike by `trk ls`, in its own tab. In 8 the words of a search are looked up in the text of each document, its row shows the line that has them, and it opens there. The options are about issues and leave the documents alone. In 3 there is also `List by`, for its [sections](#sections). A sorting can be typed or chosen in the same way, but it hides nothing and is no search: it orders each section of every tab except 4 and 6, whose order people have made, stays when a search ends, and goes with the first line of its list.
- **Rows that can be compared:** Each begins with the [sign](#signs-and-colors) of how far the issue is. Beside the number stands the priority: an exclamation mark for urgent, an arrow up for high and one down for low. On the right, each in a column of its own, are the labels, how much is done with a circle that fills (of the parts, or else of the points once somebody is at it) with open questions, how many others it `blocks`, the date, and where the issue stands. Below In Progress that is only who works on it. A date that is over is highlighted, one within two weeks is said in days. A state is not repeated below its own heading.
- **An issue** is shown with all that is known about it: state, place and plans, who created and last changed it, what was handed over or why it stopped, description, points, commits, progress, every question with all its answers, links, changed files, attachments, related issues and comments. What it waits for and its parts are trees over all steps. Each issue stands there once, and a part with parts of its own says how many are done. `Tab` and `Enter` lead to every one of them.
- **Every width:** A list gives up the least for the whole list at once: first the labels, then what it blocks, then the progress, then the date. The title keeps its first 16 characters, and takes the space that its own row leaves free before the first column with words. From 100 columns on, the list and the chosen issue stand beside each other, each in a frame with its title. Below, `Enter` opens the issue over the list, and a rule takes the place of the frame, so no column is lost. The line of tabs gives up the name of the project first, then the numbers of issues except that of the first tab, then the space between the names, and then it cuts the names of all but the chosen tab to three letters, which has room for ten tabs at 60 columns. Only below that it moves along with the chosen one, and `‹ ›` say that there are others. Hints get shorter, and below 10 lines the one of the search goes. Only below 20 × 6 characters nothing is shown.
- **Several at once:** What is selected stays selected through searches, and the line above the keys says how many there are and how many of them are not in sight. A key is for all of them. `Esc` ends the search first and the selection after it.
- **Which side has the keys:** The highlight shows it. After `Enter` it moves from the row to the title of the issue, the list turns dim and the frame of the issue takes the color of the keys, or thick lines without colors. `Esc` brings it back.
- **The list of all keys** opens with `?`. First stand the keys that work in the present place, with those that do nothing now dim and the reason beside them, then all others. Letters search it, and `Enter` or a click runs a key.
- **What the last line says** begins with `✔` for done, `!` if the key has changed nothing, `✘` if something failed and `·` for what nobody has to act on. It stays until the next key, and a longer sentence takes a second line.
- **Every key has a visible answer.** It changes something on the screen, or the last line says why nothing happens: the end of the list, a key that is not for milestones, an issue that is still being read. A key without a meaning says so too, except while somebody writes. Fetching, storing and what is held stay visible until they end, and arrows in its frame say that a list or page goes on, with the place where one is.
- **Long lists and texts:** What does not fit in its frame has a bar in the right line of it, as long in proportion as what is seen, and at an end only if that is seen. The frame of a list also says which of its rows is chosen, such as `7 of 46`, because a bar cannot. Where there is no such line, as in a narrow window, arrows say where there is more, and a page says how much of it has been read. As soon as the line with its number and title is out of sight, they stand in the frame. The highlight covers all lines of a row or card. Tables have columns, and where they have no room their cells are wrapped. Code stands behind a line at its left, and nothing of it is cut off. What is finished is dim among the parts and blockers.
- **What a search has found** is underlined in titles and texts. A row whose title does not contain it says `in the text`.
- **The title of the window** names the tracker and how much waits for you, for whoever looks at another tab of the terminal. Afterwards it is as before, or empty where the terminal cannot keep it, so that it shows its own.
- **The issue:** What an agent has handed over, or why it stopped, comes first. Then the text, the points with who has confirmed them, the commits that name the issue, what can start once it is done, progress, questions, and relations in both directions. `Tab` chooses an issue named there, and so does the arrow down once the end of the page is in sight. `Enter` opens it and `Esc` goes back one step.
- **Keys:** `1` to `9`, `0` and `,` open a tab, `Ctrl-D` turns a page and `Ctrl-U` turns it back, like the keys for it. One table defines all keys for behavior, footer and the help under `?`. The footer offers what the chosen row can take: accepting only for what was handed over, planning where issues are planned, and nothing for an issue in an empty list. It takes a second line before it leaves one out, from 20 lines of height on. In each box `Enter` says what it does there. Messages take their keys from it too, and a test compares it with what this page and the [guide](../guides/screen.md) say. Other pages link to the guide instead of naming keys.
- **`Tab` goes on, `Shift-Tab` back,** wherever there is something to go to: the views, the issues named on a page, the choices and points of a dialog, the fields of a new issue. In the search it completes. In any other text, in the help and before a yes there is only one thing, so it does nothing, and it never becomes part of a text.
- **Where it begins:** `trk tui 42` opens that issue and `trk tui M2` that milestone, each over the list in which it stands. Any other words and the options of `trk ls` are a search, as in `trk tui --label api`, and `--tab board` chooses the tab. What does not exist is said in the terminal, and no screen opens. Without these it begins with the tab, the sorting and the sections as somebody has left them on this computer, for each tracker, also if the window was just closed. A search is not remembered, because a list that hides something from the start looks complete.
- **For people:** An agent is refused with the commands to use instead. So is a pipe.
- **Dialogs, menus and the help** open in a box over the screen, which turns dim behind it. The issue that is decided about stays as it is. The upper edge names how the box is closed, the lower one its other keys. A menu of the search opens below its name. In a window lower than 20 lines a box has no frame, so that its text has all lines.
- **With the mouse** everything does what its key does, by the same rules. A click chooses a row and another one opens it. Tabs, keys, menus, choices, points, fields of a form, issues that are named on a page and the state, priority, labels, milestone, sprint and member of an opened issue can be clicked, and what is under the pointer is underlined. A click beside a box closes it. `Ctrl`-click selects several, or with `Alt` where the terminal keeps the other. The wheel scrolls what is under the pointer, also an issue beside the list without opening it. So does dragging its bar, and a click beside the bar goes there. In a list the chosen row comes along. On the board a card is dragged to another column. In 4 and 6 an issue is dragged to its place: a line shows where it will stand, and the last line says after or before which one, or why it has no place there. The name of a section folds and opens it. Each number in the line of the project at the first tab leads to what it counts.
- **Selecting text** is what a terminal does with the mouse, and with `Shift` held it still does (`Fn` in Terminal of macOS, `Option` in iTerm). `M` gives the mouse to the terminal and back. `TRK_MOUSE=off` in the environment begins like that.
- **Texts of others:** Control characters and signs that turn the direction of reading are shown as a space or left out, so a title cannot steer the terminal.
- **Agents in the same checkout:** Twice a second it asks the local copy and the waiting notes whether they have changed, without a process. A claim, note or handover is visible within a second. Notes that are not delivered yet are shown as they will arrive.
- **Everybody else:** It shows what this computer knows at once and fetches on opening, with `R`, and once a minute while somebody uses the screen. After five minutes without a key it stops fetching and says so, and any key starts it again. It never pushes for looking.
- **Slow networks:** Fetching has a thread of its own, so lists and pages stay quick meanwhile. What is chosen stays chosen when the list changes.
- **What has just arrived** stands for five seconds on the left of the lowest line of the frame, which is drawn anyway, so it costs no row: who has done what to which issue, the most important first and a number for the rest. What the person has decided and what the signal names are left out. The cursor, a text, an open box and the last line stay as they are. The same place says once that the tracker is not reached and that it is reached again, and that another trk was installed, which holds only after the next start. The five seconds begin when it is drawn, and wait for the next key if nobody was there for five minutes. Errors and answers to a key are never said there, because they have to stay.
- **Signal:** When a question, stopped work, a review or an arrival comes to wait, the bell of the terminal rings once and the last line names it. What arrives within ten seconds after that is one more signal together. It rings for work that is assigned to you, that you lead or that your agent has done, and for work of nobody. What you have caused yourself gives none, nor does what was already there when the screen was opened. `trk tui --silent` keeps only the line.
- **Leaving:** After quitting, an error, a signal, `Ctrl-Z` or a visit to the editor the terminal is as before. If the window closes, the program ends, and a Git that was only reading is ended with it. What is being stored is not broken off.

**Left out on purpose:** starting or steering agents, because whoever does the work claims it. Merging and deleting labels for good, and what only programs read, such as colors, which have commands. Writing documents, which an editor does better and `E` opens, and access from the network.

### Another project

`P`, or a click on the name of the project in the first line, lists the projects of this computer: every tracker that was used here, once for each repository that is still there. Choosing one shows its tracker. One is open at a time, so nothing is mixed, and nobody reads several at once.

Before this screen goes, it is tried whether the other one can be opened. If not, the reason is said and nothing has changed. Then it is left in the same way as with `q`: what is decided is stored first, what is held or cannot be stored is kept there, and so is a text that is not finished. The other screen says so in its last line, and begins as somebody has left it.

### Settings

`,` or a click opens the last tab. On the left is every setting with what it says now, and on the right what the chosen one decides, what can be chosen, and where that is stored, with the command that does the same. The list has a part for each of those for whom a setting holds, because that is what somebody has to know before they change one:

| Part | In it |
| --- | --- |
| Only for you, in all projects | The [colors](#signs-and-colors) and your own file |
| For everybody who uses the tracker | The [states](states.md), the [labels](labels.md), the [points for every issue](issues.md#common-points), the members and the [rules](cli.md#settings-of-a-tracker) |
| Files of this checkout | The [files of the configuration](../settings.md#project), each opened in the editor, also one that is not there yet |

- **Found by words:** `/` searches names, explanations and values, so nobody has to know a command or where something belongs.
- **Chosen where it is explained:** `Enter` moves the cursor to the choices on the right, where the page has named them, so no box covers the list. In a narrow window they stand below it.
- **One way:** `Enter` goes to the next list and `Esc` one back. A list stays open after a change, because whoever sorts out labels has several of them.
- **Before it is stored** a box says in a sentence what becomes different and what it means for the issues that have it, and for a rule also what held until now. `Esc` leads back to the words that were typed.
- **The rules are those of the commands.** What they refuse is said where it was typed, and only in the message line once somebody has gone on to something else. What somebody else has changed since it was read is shown before it can be replaced. An agent cannot open the screen, and somebody else's change is in the list as soon as it has been read.
- **Back again:** what the commands can change back is changed back in the same place. These changes have no history of their own, so `u` does not know them.

### Sections

`g` shows the list of 3 by milestone, label, assignee or parent instead of by state. These are the same issues, with the same search and the same number in the tab. Each section says how many open issues it has here and, unless it is a state, how much of all its work is done. An issue with two labels stands under both. What belongs to none comes last, and then what was closed in the last 7 days. That is folded at first and not counted with the work. The other tabs keep their order, because it is what they are about.

`z` or a click on its name folds a section to one row, and `Enter`, `z` or another click opens it. The row says `folded` with the number of its issues, which are listed beside it, so nothing seems to be missing. In 5 a milestone is folded by the sign before it. So is an issue with parts in 3, 4 and by sprint: a click on its sign, or `z` while it is chosen, leaves one row that says how many are folded. On any other issue `z` is for the section. `←` folds what the chosen row is in, first the parent and then the section, and `→` opens it again. The last line says which. The columns of the board cannot be folded. A search shows all that it has found. `Z` folds all sections, for a look at how far each of them is, and opens them again. Each tab has its own folded sections, until the screen is closed. What is selected in a folded section stays selected, and a new issue opens the section that it is in.

### The figures

One page in areas, which stand in up to three columns and scroll with the chosen row. An area without data takes no room.

| Area | Says |
| --- | --- |
| Created and finished | Both as curves that add up from the first day of the period, and how many were created, finished and dropped |
| Finished each week | A bar for each of the last 8 weeks of the period |
| Milestones | Each open one with its progress, its date and a forecast, or why there is none |
| Open issues | How many were open at the end of each day |
| In the same state for longest, most others wait for | The issues themselves, with how long or how many |
| By state, by priority | A bar for each, of what is open |
| People | What each one has in progress and has finished in the period |
| Time for an issue | The medians of [`trk stats`](budgets.md#figures) and how many issues they rest on |
| Activity | How many changes each day had, in the last 26 weeks |
| Files that several open issues touch | Files that an issue names or that work on it has changed, so that nobody works on them side by side by accident |

- **Period:** the last 14, 30 or 90 days or everything, chosen with `f` or a click. It opens with 30 days, like `trk stats`. Days and weeks are those of UTC, so that everybody sees the same numbers.
- **Nothing is counted without its issues:** `Enter` or a click on a number lists them, and `Esc` leads back. All issues count, also while a search hides some, and the line with the period says so.
- **Forecast:** the days that the open issues of a milestone need at the speed of its last four weeks, or since its first issue was created if that is less time ago. It says what it rests on, and with fewer than three finished ones it says that it is too early. It is a calculation and no promise, because issues differ in size.

For agents the same is in `trk stats` and `trk milestone`, in fewer tokens. The screen computes it from the local copy, without a process or a call of Git.

## Signs and colors

The colors are the 16 of the terminal, so its theme makes them readable on its background, or none with `NO_COLOR`. Only the blue is a fixed one, because the usual blues of a terminal are too dark on black. Each has one meaning on all tabs, and a sign or word beside it says the same.

Where a terminal makes them or its dim text hard to read, a person chooses fixed ones for a dark or a light background, or none, in the first row of the [settings](#settings). Whoever goes through them sees each one on the whole screen, beside a sample of every meaning, and `Esc` brings the earlier ones back. That holds for them alone, in all projects and for `trk show` too. The background stays that of the terminal. There are no themes to make oneself, because nobody could promise that they are readable.

The frames are drawn with the characters for lines that every terminal has. The Terminal of macOS leaves gaps between them if its rows have more space, except in the line set of the VT100, so there they come from that set, with square corners (the idea is from [Backlog.md](https://github.com/MrLesk/Backlog.md)). It is recognized by `TERM_PROGRAM`, which SSH does not pass on.

| Sign | Color | An issue |
| --- | --- | --- |
| `·` | dim | is an idea in Backlog |
| `◌` | dim | is planned and waits for something else |
| `○` | blue | can be taken |
| `◐` | cyan | is being worked on |
| `◆` | yellow | waits for a person |
| `✔` | green | is done |
| `✘` | dim | was dropped |

Cyan is also the color of the keys and of the frame that has them. Red is urgent, high or late, and magenta names a place: labels, milestones and projects. What is less important or behind a box is dim.

## How the screen is designed

A person uses it between other things and has not read this page. Every change of the screen follows these rules, and a change that breaks one is not finished.

1. **Begin with the person.** Say what they want to do, and go the whole way before there is code: how they find it, what they press, what they see, and how they get back.
2. **A tab never has modes.** It shows the same list whenever it is opened. Another list is another tab, and if it is not worth a tab, it is not on the screen.
3. **No key brings them somewhere they did not ask for.** `Esc` goes one step back, to the same list and the same issue.
4. **One thing has one place.** What is typed appears where its name stands. An action is offered where its object is.
5. **Choices have names.** They are listed to choose from, and no key steps through what cannot be seen.
6. **Only what is known and useful.** A line about something unknown or about a default looks like something to do. What needs the person says so and names the key.
7. **Find it without the help.** What people look for, such as the search, is visible before they look for it. A list that hides something never looks complete: what hides it is highlighted, with the key that ends it.
8. **Nothing is added for free.** Each new element has to be worth the attention it takes from all others. First ask what it can replace.

Before such a change is handed over, its author goes the way of the person in a [real terminal](../agent-tests.md#somebody-who-does-not-know-the-screen) at 60 × 15, 80 × 24 and 130 × 40 characters and looks at each step, also on a light and a colored background. Passing tests show that it works, not that somebody understands it. All rules come from remarks of people who were lost: a list that changed its mode with a hidden key, a row that opened another tab, and a search that was named at the top and typed at the bottom (2027-01-01).

## Deciding

| Key | Does |
| --- | --- |
| `a` | Accepts finished work. Each open point is confirmed with `Space`, or the rest needs a reason. |
| `b` | Sends it back to the agents with what is missing |
| `a` `b` `s` | On a document: accept it, reject it, or give it another status. Where the first tab asks about a proposed decision, `a` and `b` do the same. |
| `r` | Answers the question, or says how stopped work goes on. Where nobody has asked, the text becomes a comment |
| `s` | Sorts: into another state, as the same as another issue, or off until later. An open issue that nobody has handed over can be closed as done with a reason. |
| `x` | [Ends the claim](#planning) of somebody, after a question |
| `d` | Makes the last answer of an issue a [proposed decision](decisions.md) in a file, once the answer is stored |
| `u` | Takes back what is not stored yet, and after that what was stored last from here |
| `S` `H` | Sends everything now, and holds everything until `S` |
| `c` | Shows the commands that would have done the same |

- **In the list or on the page:** The keys mean the chosen issue. In the first view the next open row is chosen afterwards. Where something cannot be done, the reason of the [rules](#one-layer-below-all-screens) is shown.
- **What is asked never hides the evidence.** It stands over the list, or below the issue where there is no list beside it. `Esc` closes it, and a text is there again when the same is asked again. `Alt-Enter` begins a new line, and what is pasted keeps its lines.
- **Where a decision stands:** Its row and page say `not stored yet`, `on its way` or `refused` with the reason. The line above the footer counts them, says in how many seconds they are stored by themselves, and names the keys that take them back or store them at once. "Stored" is said only after the storage has confirmed it, and from then until the next decision the line says that everybody has the last one.
- **Commits:** One Git process reads those of all issues, when the first finished issue is looked at and again for each later handover. Nothing waits for it.

## Planning

| Key | Does |
| --- | --- |
| `Space` | Selects the issue. The next keys mean all selected ones, until `Esc`, a decision about their state or another view. One that leaves the list is not selected any more, and the next deciding key only says so. |
| `p` `l` `m` `o` | Priority, labels, milestone or project, who is to work on it |
| `t` | The [sprint](sprints.md): the current one, one to come, or none. A batch and its parts go together. |
| `w` | What has to be done before it |
| `K` `J` | Up and down in the tab Order, within the priority |
| `g` `z` `Z` | Lists the work by something else than its state, and folds one [section](#sections) or all |
| `n` | A new issue in one form: title, for now or for later, priority, reason, points, labels, milestone and date. `Tab` and `Shift-Tab` go through the fields, and `Enter` stores it from each of them, so an idea needs only its title. In a choice the first letter is enough. What is missing is said where it belongs. |
| `/` | Shows in every tab only what fits, until `Esc`. Words look into title and description, also in Backlog, and the options of [`trk ls`](finding.md) choose further, such as `--label Backend --all` or `--view mine`. `Tab` completes options and names. The line below the tabs names the search in every list. The words are typed there, a mistake in them is said there, and then the whole line is highlighted with the words, how many of how many are shown, and `Esc`. The number in each tab says how much fits there, and a tab without any names the others that have some. Closed issues, if they are asked for, are in 3 and 6. `/` opens it again, where typing begins another one and an arrow key goes on with it. What was chosen stays chosen afterwards. An order needs the whole list, so nothing is moved meanwhile. On an opened issue `/` goes back to the list first. |
| `f` | The same without typing an option: first state, label, priority, milestone, assignee or sprint, each with what holds now, then its values. Of states, labels and priorities several can be ticked with `Space`, and `Enter` without a tick takes the marked one. The choice is written into the search, where it replaces what was there about the same and leaves the rest. `Esc` goes one step back. |
| `e` | Corrects title and description in the box, also several lines. Only what was changed is stored, and it replaces nothing that somebody else has written since: then it says so, and the own text waits for the next `e`. The arrow keys go through the lines. |
| `E` | The whole issue in your editor, as with [`trk edit`](cli.md). The list of keys names the program. |
| `Q` | Asks a question for whoever works on the issue next, as with [`trk ask`](cli.md#questions-and-answers). It is stored at once and stops nothing. |
| `y` | Offers what to copy. The first is the command for an agent, `trk next 3 8` if all can be claimed and otherwise `trk show 3 8`. Then the number, the number with the title, and each link. It goes to the clipboard of macOS, or with `wl-copy`, `xclip` or `xsel` to that of Linux. Over SSH, and without any of them, the terminal is asked to do it. |

- **Lists of choices:** Letters search in the list of what can be chosen, and a number finds its issue. Labels and dependencies are lists with checks. What only some of the selected issues have is marked and stays as it is until somebody touches it, also what is decided about it and not stored yet. Of labels that exclude each other only one stays.
- **Collected like every decision:** Plans of up to 50 issues leave in one push. A plan is bound only to the value it replaces, so a note or another label of somebody else does not refuse it. What is chosen again replaces what is not stored yet, and choosing the stored value takes that back.
- **An order** is shown as it will be. Each moved issue leaves one decision, which names the one above it, however often it was moved, and an issue that is back where it was leaves none. Selected issues move as one block. In another tab, and beyond the end of a priority, the reason is said and nothing is decided. The order of all issues across priorities, `trk ls --sort manual`, is changed with commands.
- **Refused at once:** A plan is judged on this computer, together with the others that are not stored yet. A loop is so named while the person still looks at it, and nothing of it is kept.
- **A new issue** shows up to three [similar ones](finding.md) below the title while it is written. Its number comes with storing, and then it is the chosen one in each tab that has it, unless a key was pressed meanwhile. If the present tab or the search does not show it, the last line says where it is.
- **Never a claim:** The board moves nothing by itself, and work that somebody holds is not moved. `s` works there as in the list. `Shift-→` or `>` moves the chosen cards to the next column and `Shift-←` or `<` back, with the same questions and checks: what was handed over is accepted or sent back, and the opposite direction takes back what is not stored yet. Where only work brings an issue, such as In Progress, it says so and names the way there.
- **Families:** In the work and on the board the parts stand below their parent, each at the end of a line that leads to it, at the place of the first of them, so that nothing urgent sinks because of its parent. A part in another column says whose part it is. In 3, 4 and by sprint the sign before a parent folds and opens its parts. An order of one's own with `f` comes before that.
- **Unfinished texts are kept** on this computer after one second, also if the window closes or the program crashes. The next start says for which issue, and the same key brings the text back. They go in the same step in which their decision is kept. If that is refused, the text is still there.
- **Milestones** are planned in their tab. `N` opens the form of a new one with its title, goal and date, and the title is enough. On a milestone `e` opens the same form with what it says now, `K` and `J` move it in the order, and `s` closes, reopens or archives it. With open issues it cannot be closed, and the last line says how many. An archived one leaves the screen, so the reply names the command that restores it. `v` narrows every tab to the issues of the milestone, or of that of the chosen issue, as a search that `Esc` ends. Each step is a [command](issues.md#milestones) of its own and is stored at once, because the order and the numbers of the others depend on it. A milestone that somebody else changes while the form is open is announced above it, and a field that the person did not touch stays as it is now. A new issue that is written from a milestone belongs to it. If an agent [proposes to close](issues.md#the-end-of-a-milestone) one, it stands in the first tab as `close` below the issues that wait, with who proposes it and the evidence, and is counted there.
- **Stored at once:** Taking back something that is stored, `d` and `x` are commands of their own with one push each. The screen first says what would be [taken back](issues.md#taking-a-change-back), or why that is not possible, and takes back only this change: after a later one of yours it asks again. A new issue is closed and not taken back.
- **Ending a claim** is asked first, because somebody may still be working. The question names who holds the issue since when, the step, the last sign and notes that are only here. It ends this claim only: if the issue was claimed again meanwhile, nothing changes.

## Several decisions, one push

A decision does not leave at once. It is collected on this computer first and sent with the others as [one request](edits.md).

- **When.** Five seconds after the last key, at once with `S`, and never while a question is open or everything is held. Without a connection it is tried again once a minute while somebody uses the screen, and with the next decision. While something is fetched, sending waits and asks again afterwards, so what was held meanwhile stays. `S` covers what was decided before it: a later decision has its own five seconds.
- **Whose.** By itself a screen sends what was decided on it. What another one has left, for example after a crash, is shown and goes with `S`, also if that one holds it. `H` holds what is decided on its own screen.
- **Bound to what was seen.** A decision counts for the issue as it was when the key was pressed that opened it. If it has changed since, the decision is refused and names the present value. An answer is only bound to its question. If the chosen issue leaves the list, the next deciding key only says which one has its place now.
- **Leaving.** `q` stores first, closes then, and the terminal names what was stored that way. If that is not possible, it says so, and `q` again keeps everything here. `Ctrl-C` closes at once. If a change was just being stored then, the last line names its issue, because nobody knows the outcome yet.

- **Kept.** Collected decisions lie in a file of the clone that only the owner of the account can read. They are there until they are stored or taken back, also after a crash.
- **Sent once.** Before anything is sent, the whole request is written down with a key. After a lost connection or a crash the same request is repeated, and one that has arrived already changes nothing. Of two screens only one sends at a time.
- **Taken back.** Before it is sent, a decision can be taken back without a trace, also if sending has failed for certain. If it may have arrived, it cannot, and a new change is needed.
- **Refused.** If one is refused, nothing is stored. It stays in the first view with its reason until it is decided again or taken back. The others are held then and go without it with `S`. An `S` from before the refusal was known does not count.
- **One issue, several decisions.** They become one entry. A later decision about the state replaces an earlier one, another answer to the same question too, and labels, relations and other answers add up. While one is on its way, the next about the state of this issue has to wait for it.
- **New issues.** Until it is stored, a new issue has no number. Other decisions can name it, and they get its number afterwards.
- **Upgrade and move.** `trk upgrade` and a move wait until nothing is collected any more, and name the member whose decisions they are.

## One layer below all screens

```text
commands ──────────► rules ─► local copy ─► Git, server, SQLite
terminal ─► work ──►
```

The module [`work`](../../src/work.rs) gives facts and no words. A command and a screen ask the same functions of the [rules](../architecture.md), so neither can say something that the other denies. A `Desk` is one state of the tracker as one member sees it, and everything asked of it fits together.

| Asked | Same as | Gives |
| --- | --- | --- |
| `decisions` | `trk status --problems`, the part that waits for a person | What to decide, since when, how many issues wait for it, open points |
| `claims` | `trk ls --state in-progress` | Who holds it since when, the current step of the plan, the last note, the tokens, and whether it has gone quiet |
| `issues` | `trk ls` | The chosen issues by state, by priority in the order by hand, or by sprint |
| `milestones` | `trk milestone --steps` | Progress, and what is still open in the order in which it is given out |
| `issue` | `trk show` and `trk impact` | Relations in both directions, what can be claimed once it is done, the description as blocks |

- **Rows:** Each names its tracker, what it waits for, what waits for it, its step and what can be done with it. Sections and their order are data. Projects, sprints or an order by hand add a kind of section, not a second layer.
- **What can be done:** For each action, such as accepting or sending back, a row says that it is possible or why not, as data: held by whom since when, blocked by which issues, which points are open. The commands put the same reason into a sentence.
- **Stricter than the commands in two cases:** An issue that somebody holds is not moved to another state in passing, because that would end the claim. It has to be released first. And only finished work can be accepted or sent back.
- **New parts of the screen** are written so that a [browser](../proposals/browser-view.md#what-a-trial-has-shown) can use them later. A fact about an issue, such as how many of its parts are done, is a field of `work`. What a list holds, how it is sorted and what a row says is a function of the facts, which knows neither keys nor widths. What a person decides becomes a decision in a function without a dialog. Only keys, dialogs, scrolling and drawing know the terminal.
- **Texts:** Markdown arrives as headings, paragraphs, lists, tables and code. HTML in it is shown as written and never interpreted.

## Checks

| ID | Check |
| --- | --- |
| UI-01 | Each view has the same issues, order and reasons as its command, on one shared set of issues with questions, reviews, claims, blockers, a parent and a batch. What it calls possible, the rule accepts, and what it refuses names the reason of the rule. The layer knows no terminal, command or backend. |
| UI-02 | A question, a review, an acceptance with a reason and an arrival are decided in the list and stored in one push. Nothing leaves before. The commands for them are shown. |
| UI-03 | A decision about an issue that has changed meanwhile is refused with both values, and the others can go without it. |
| UI-04 | After a crash at each step, a lost reply or a lost connection every decision is stored once or still there. Nothing is called stored before the storage has confirmed it. A refused one stays with its reason. Two screens do not send the same one. It is sent five seconds after the last key, not while it is held or a question is open, and quitting sends it first. |
| UI-05 | A claim, a note and a handover in the same checkout are visible within a second without Git, and the choice stays. It fetches at most once a minute, and not after five minutes without a key. |
| UI-09 | A question, a stopped issue and a review of an agent that arrive together give one bell and one line. What the person has done, what was there before, what was put off and work of another member give none, and `--silent` rings never. |
| UI-06 | An agent cannot open it, and the reply names the commands. A pipe gets the same help. |
| UI-07 | At 60 × 15, without colors and after an error, a signal, `Ctrl-Z`, a closed window or a visit to the editor, screen and terminal are usable. Signs in a title do not reach the terminal. |
| UI-08 | Footer, help and behavior come from one table, and no key means two things in one place. |
| UI-10 | Priority, labels, milestone, member and dependencies of several selected issues are one push. A loop is refused at once and leaves the rest. Choosing again replaces, and choosing what is stored leaves nothing. A label that is not touched stays. |
| UI-11 | A new issue shows similar ones before it is stored. Its text is there again after the window was closed. |
| UI-12 | The board has the sections and rows of the list, and moving a claimed issue is refused. The search selects as `trk ls` does, with what fits in Backlog, and wrong options say why where they were typed. The command for the chosen issues reaches the clipboard. |
| UI-13 | Stored work is taken back after a question, or the reason why not is shown. An open issue is closed as done with a reason. An answer becomes a proposed decision. |
| UI-14 | A claim shows agent, step, last note, last sign and tokens, as far as somebody has said them, and nothing about the rest. It is ended only after a question that names what it holds, and a claim that began meanwhile stays. |
| UI-15 | The milestones with their issues have the order and the numbers of `trk milestone --steps`, and say what waits for a person or for work elsewhere. |
| UI-25 | Each list names the search without a key, also at 60 × 15 characters. The words are typed and stay in that line, which has the same place before and meanwhile, and no line is empty. While a search is active, the line is highlighted over the whole width with its words, how many of how many are shown, and the key that ends it. Words find issues in Backlog too. |
| UI-26 | On an issue without a question the key for an answer writes a comment, which changes nothing else. A key that would open a box for text and cannot says why in a box that letters do not leave, so a sentence typed after it decides nothing. Arrows go on in the list. |
| UI-27 | An issue that gets another priority gives up a place in the order of the old one, and what was moved beside it keeps its own. Moving it while the new priority is not stored is refused before anything is collected. |
| UI-28 | What was decided with one key about several issues is taken back with one, before and after it is stored. An issue that cannot be taken back any more is named with the reason and stays. |
| UI-29 | The bars of the milestones begin in one column and show tenths, whatever the numbers beside them. |
| UI-30 | Each tab shows the same list however often it is opened and whatever was pressed in others. A search narrows each of them in its place, the tabs say how much fits, and after `Esc` all is there again with the same issue chosen. No key of a row opens another tab. |
| UI-31 | Each field can be filtered without knowing an option, with `f`, the field and the value. The menu shows also what was typed, says how many issues each value has, and changes in the search only what was chosen. The states stand below `open` and `closed`, which mean all of theirs. |
| UI-32 | A row shows priority, date, labels, progress and questions as far as there is room, all rows in the same columns, and an overdue date is highlighted. The title keeps its beginning, and the least important goes first. At 40 × 12 five issues are in sight, and from 20 × 6 on every tab and box can be drawn with the chosen row in sight. |
| UI-33 | What was closed in the last 7 days stands in the work and in a column of the board, the last one first, and is not counted as open. One row leads to all closed issues. Whoever accepts work in the list stays at the same place. |
| UI-34 | The issue that `trk next` would give is marked, and no other. A selection outlives a search, its number says how many are not in sight, and a key is for all of them. |
| UI-35 | The lists and their number follow each letter of a search. An option that is not finished changes nothing and is no error. Whoever stops typing has the list and the chosen issue from before. A sorting is chosen in the menu, holds in each section and ends with the search. |
| UI-36 | A new issue is stored from every field of its form with one key. Its state and priority take one key each. Afterwards it is chosen, or it is said where it stands. What was written or chosen is there again if it could not be kept. |
| UI-37 | Title and description can be corrected on the screen. A change of somebody else is never replaced without a word, neither if it came before storing nor if the text was begun days ago, and the own text is kept. |
| UI-38 | The page of an issue shows creation, last change, milestone, links, all answers, and its parts and blockers over several steps. A person can ask a question there, and a text that could not be stored is offered again. |
| UI-39 | A card moves to the next column with one key, also several together and while a search is active. Nothing gets by hand where only work brings it, and no change of somebody else is overwritten. Columns beside the window are named. |
| UI-40 | Milestones are created, corrected, ordered, closed, reopened and archived in their tab. What is missing is asked for in its field, open issues stop a closure at once, and a change of somebody else is announced before it is replaced. One key shows one milestone in every tab. |
| UI-41 | Each stage of an issue has a sign of its own, and without colors nothing is missing in any tab at 60 × 15, 80 × 24, 130 × 40 and 180 × 50. The first tab begins with how the project stands. A box stands over a dim screen and leaves the issue readable that is decided about. |
| UI-42 | Tabs, rows, keys, menus, choices and cards are used with the mouse alone, with the rules and questions of their keys. A click beside a box closes it and decides nothing. The wheel scrolls what is under the pointer. One key and one variable leave the mouse to the terminal, which has it back after quitting. What is copied is chosen, and the clipboard of each system is reached. |
| UI-45 | The list of all keys says for each key that does nothing now why, in the words that the key itself would say, and runs the chosen one. It finds a key by its sign or words. The footer promises no key that the chosen row refuses. |
| UI-46 | The line above the footer says when a decision is stored by itself and how to take it back or store it at once, and then that everybody has it, until the next one. What was stored while leaving is named in the terminal. |
| UI-47 | What the last line says begins with a sign for done, refused, failed or told, and has a second line before it is cut. |
| UI-44 | The figures of a period are those of the issues and of `trk stats`. Each number opens the issues that it counts, and `Esc` leads back to it. A forecast and a usual time name how many issues they rest on, and there is no forecast from fewer than three. All areas can be reached with the keys in every size, and one without data is left out. |
| UI-48 | The work is shown by state, milestone, label, assignee or parent, with how much of each section is done and the same number of issues in all. A folded section is one row that says so and shows its issues, the left arrow folds it from inside and the right one opens it, as the last line says, a folded parent says how many parts it hides and no search hides any, a key for an issue says why it does nothing there, and everything is there again after opening it. |
| UI-49 | The screen begins with the issue, milestone, tab or search that is asked for, and one that does not exist is refused in the terminal. Tab, sorting and sections are remembered for the tracker, and a search is not. A sorting is no search: it is not announced as one, outlasts it, and refuses nothing that needs the whole list. |
| UI-50 | What nobody has planned has a tab of its own, in the order of `trk ls --state backlog` once the tracker follows the order by hand. It is moved, planned and dropped there like all others, leaves the list of the work, and keeps its column on the board. A search that finds only there says so elsewhere. |
| UI-51 | The documents of the checkout are listed by how far they are and by folder, read, searched in their text and opened at what was found, also without Git. One is accepted or rejected with the keys for that, where it stands and where the first tab asks about it, and the list then says that it is not committed. What the file says by then is not overwritten. |
| UI-52 | With eleven tabs the line of tabs names each of them at 60, 80 and 130 columns, and the chosen one in full. Below that the settings keep their key at its end. |
| UI-53 | Another project of this computer is chosen from a list, in every size of the window. What is held and a text that is not finished are still there on the way back. One that cannot be opened says why, and the present one stays. |
| UI-54 | What an agent has recorded as the answer of this person stands in the first tab as `confirm`. One key confirms it, also for several that are selected, and one opens it with its words to correct them, in the list and on the opened issue. Nobody else has it in their list. |
| UI-55 | A milestone that an agent proposes to close is a row of the first tab and counted there, with who proposes it and the evidence, which its page has too. Its page lists what was done in it and says what to do if something is missing. Two keys close it, also there. |
| UI-56 | States, labels, points, members and the rules of the project are changed from one tab, at 60 x 15 and at 130 x 40 characters. Before each change is stored a sentence says what it does, and what the rules refuse is corrected where it was typed, without touching another box. A change of somebody else is never replaced unseen. |
| UI-57 | Each person chooses the colors of the terminal, fixed ones for a dark or a light background, or none. Each is seen on the whole screen before it is taken, and the earlier ones come back with `Esc`. It holds in all projects and leaves the rest of their file as it was. Every fixed color has a contrast of at least 4.5 to 1 on the usual backgrounds of its kind, also for what can wait. |
| UI-58 | The settings are a tab with a part for each of those for whom they hold. The page beside the list says what the chosen one decides, what can be chosen and where it is stored. Where there is no room for a page, the chosen row says what it is for. A file of the configuration is opened in the editor from its row, and what it says about colors then holds at once. |
| UI-59 | In the Terminal of macOS the lines of all frames are drawn with the set of characters that it joins without gaps, and no other terminal gets that set. |
| UI-60 | In every tab and size each issue that a list shows is reached by the cursor and is in sight when it is chosen. The first tab is one list with what waits, what is being worked on and what was closed, and whoever accepts an issue there gets the next one that waits. On an opened page the cursor goes on to the issues that are named there. |
| UI-61 | An issue of the board and what is behind a figure open in a window over their tab from 100 columns on. The tab stays in place behind it, dimmed and with the chosen card marked. `Esc` goes back one step, a click beside the window closes it, and a question about the issue stands below it. |
| UI-62 | From 100 columns on a setting is chosen on the page beside the list, where its choices stand, and nothing covers the list. The colors change with each arrow in the sample below them. `Esc` brings back what held before. A text or the last question stands in a box with the rest dimmed. |
| UI-63 | Every box and every window over something has an empty edge around it, and what is beside it is dimmed, except the issue that it is about. |
| UI-64 | A list, a page, a column of the board, a window and a box that do not fit have a bar in the right line of their frame, and nothing else has one. Its length is in proportion, it touches an end only if that is seen, and it is dragged and clicked. It is drawn as a background, which every terminal joins without gaps. A list still names its chosen row. |
| UI-65 | What others and agents have changed is named for five seconds in the lowest line of the frame, without a row less, and nothing else on the screen changes by it. What the person has done and what the bell has named is not said there. A lost connection, its return and another installed trk are each said once. |
| UI-43 | A long list says which row is chosen, and a page that has been scrolled what it is about and how much there is. All lines of a chosen row or card are highlighted. What a search has found is underlined, and a row that has it only in its text says so. Tables keep their columns and words, and finished parts are dim. The title of the window says how much waits and is given back. |
| UI-24 | The open issues without a milestone stand below the milestones, in each open state of the project, with Backlog. They are opened and planned there like all others. |
| UI-16 | Issues move by one key each, alone or as a block, also faster than a move is kept. The list shows the order that the commands give after the push, which is one for all. A move that the shown order cannot express is refused before anything is collected. Dragging an issue there makes the same decision. |
| UI-17 | Selected issues go into a sprint or out of it in one push, also parts of the same batch, and the sections of the tab Sprint have the issues of `trk ls --sprint`. Without a calendar there is no such tab, and the keys say how to plan one. |
| UI-18 | Whether the list or the issue has the keys is visible in every width, also without colors. |
| UI-19 | Each key of the table, pressed in each place, on a small and a wide screen and while an issue is still being read, changes the screen or says why not. What takes time and what does not fit is visible. |
| UI-20 | The practice of the [guide](../guides/screen.md#practice) works as it is written: its commands build the tracker, and its keys show what the table says. |
| UI-21 | If a key gets another meaning, each line of the guide and of this page that names it is reported, and so is a key that the table does not know. No message of the program has a key written by hand. Tests press actions, and take a key that they expect to see from the same table, so a key is changed there and in these two pages only. |
| UI-22 | `trk show ID` at a terminal names each part of the issue, in the order what it is, what must be true and what was said. A text cannot steer the terminal. The other commands that describe one thing do the same. An agent gets the [compact form](cli.md#for-a-person-at-a-terminal), also in a terminal. |
| UI-23 | A time of day on the screen is [local time](cli.md#for-a-person-at-a-terminal): what taking back would undo is named without a Z at its end, in the zone that `TZ` names, and a day typed to put something off begins at midnight there. |
