# Decide and plan on one screen

`trk tui` is for the person who gives work to agents. It shows what waits for you, who works on what and what comes next, and it sends several decisions in one push. Everything here is also a command, so nobody has to use it. All details are in the [specification](../specs/screen.md).

New to it? [Practice](#practice) first, ten minutes in a tracker of its own. For real work, start it in the checkout in which your agents work. It needs no setup. `1` to `9`, `0`, `,` or `Tab` go to a tab, `?` shows all keys, finds one by what it does, and runs it with `Enter`, and `q` leaves. Or use the mouse: whatever you see can be clicked.

## Practice

This makes a small tracker in a new folder, in which an agent has asked something, finished something and still works on something. It sends nothing anywhere. Use a terminal at least 120 columns wide:

```sh
trk init --practice ~/trk-practice
cd ~/trk-practice
trk tui
```

The tab in brackets at the top is where you are, and each always shows the same list. The line at the bottom names the keys, and says why if a key does nothing.

| To | Press | You see |
| --- | --- | --- |
| Answer the agent's question | `r` `Round up` `Enter` | `→ Todo, comment: Round up`, and the next issue is chosen |
| Accept the finished work | `a` | `→ Done`, `not stored yet` |
| Think again | `u` | `taken back` |
| Accept it after all | `a` | `2 not stored yet` |
| Store both, or wait five seconds | `S` | `2 decisions stored` |
| See who works on what | `Tab` | `claude`, `next: Write the rows` |
| Go on to the work | `Tab` | `Todo ·`, and `PAY-4` can start now |
| Give two issues the same priority | `Space` `j` `Space` `p` | `How urgent is PAY-1, PAY-5?` |
| Choose by typing | `hi` `Enter` | `→ priority high` |
| Open an issue, scroll with `j` | `Enter` | The highlight moves to its title, `Esc back` |
| Go back | `Esc` | `Enter open` |
| See what agents get next | `6` | `Agents take` |
| See the work as a board, and the list again | `7` `3` | `Todo ·` |
| Show only some work, in every tab | `/` `--st` `Tab` `in` `Tab` `Enter` | `Search: --state 'In Progress'   1 of` |
| Show everything again | `Esc` | `PAY-4` |
| Choose a filter from the menu | `f` `prio` `Enter` `hi` `Enter` | `Search: --priority high` |
| Show everything again | `Esc` | `PAY-4` |
| Write down an idea | `n` `Export` | `Perhaps it is there already` |
| Close it without storing. The text waits for the next `n` | `Esc` | `Enter open` |
| See how far the milestone is | `5` | `Refunds work` |
| See the commands that would have done the same | `c` | `trk set PAY-` |
| Close that, and leave | `Esc` `q` | |

To remove it, run the command that `trk init` has printed as its last line.

## With the mouse

| You want to | Do this |
| --- | --- |
| Look at an issue | Click its row, and once more to open it |
| Change something about it | Click its state, priority, label or milestone on its page |
| Show only some work | Click a name in the line below the search, such as `State: all ▾`, and then what you want to see. A click beside the list takes it. |
| Read on | Turn the wheel over the list or over the issue beside it, or drag the bar in its frame |
| Move a card of the board | Drag it to another column |
| Say what agents do next | In tab 6 drag an issue to its place. A line shows where it will stand. In tab 4 the same puts ideas in order. |
| Fold a section of a list, or open it | Click its name |
| See what a number in the line of the project counts | Click it |
| Select several issues | `Ctrl`-click, or `Alt`-click if your terminal opens its own menu |
| Select text | Hold `Shift` and drag, in Terminal of macOS `Fn`, in iTerm `Option`. Or press `M`, and the mouse is that of the terminal until you press it again. `TRK_MOUSE=off trk tui` begins like that. |

What the signs in front of the issues mean: `○` can be taken, `◐` is being worked on, `◆` waits for a person, `◌` waits for other work, `·` is an idea, `✔` is done and `✘` was dropped. `blocks 2` at the end of a row says that two others wait for it, and `in the text` that a search has found its words in the description.

## A round in five minutes

1. **`1` For you.** The line at the top says how the project stands. The first row has waited for you, and the issue with its evidence is beside it. Decide, and the next one is chosen by itself:

   | It says | You press |
   | --- | --- |
   | `answer` | `r` and your answer. Is it worth keeping for others? `d` makes it a [proposed decision](../specs/decisions.md) in a file. |
   | `review` | `a` accepts. If a point is open, it asks what you have checked. `b` sends it back, and your text says what is missing. |
   | `confirm` | You said this to an agent, and it has written it down. `a` if that is right. `r` opens it with its words, so that you can correct them. |
   | `sort` | `s` and the state it belongs to, such as Todo. |

2. **`2` Agents.** Who has said nothing for long? Such an issue is marked. If the session is dead, `x` frees it. Notes and points that were stored stay in it.
3. **`5` Milestones.** What comes next, in the order in which agents get it? What holds a milestone up is below its name. What belongs to none yet stands at the end.
4. **Wait five seconds, or press `S`.** Until then `u` takes the last decision back. The line at the bottom says when they are stored and what you can press until then, and after that `everybody has your last decision`. Nobody else sees a decision before.

Once a week, look at **`9` Stats** too: is more created than finished, when is the milestone ready at this speed, and what has been lying around for long? `Enter` on a number lists its issues, and `f` chooses another period.

![The tab Stats of trk tui. A curve for the finished issues rises towards the one for the created issues. Around it stand bars for each week, state and priority, two milestones with a forecast, the oldest work and a calendar of the activity.](../media/stats.svg)

Leave it open beside your agents. What they do in this checkout appears within a second, and the lowest line of the frame says for five seconds what it was, such as `claude: PAY-5 begun`. The terminal rings when something new waits for you. What others do on their computers is fetched at most once a minute, and no longer after five minutes without a key. `R` fetches at once. After you have installed a newer trk, leave the screen and start it again, because an open one stays the version that it was. It reminds you of that within about a minute.

## Plan

| You want to | Do this |
| --- | --- |
| Say something about an issue | `r`. Without an open question your text becomes a comment and changes nothing else. |
| Correct a title or a description | `e`. `Tab` goes from one to the other, the arrow keys go through a long text, and `Enter` stores it. For everything else `E` opens the whole issue in your editor. |
| Ask something before work begins | `Q`. Whoever takes the issue next sees your question, and the answer appears on its page. |
| See why an issue is not ready | `Enter` on it. Below `Waits for` stands what has to be done, step by step, and below `Parts` how far each one is. `Tab` and `Enter` open an issue that is named there, and `Esc` leads back. |
| Find an issue | `/` and a word of it. The list follows while you type, and `Enter` goes back to it. The numbers in the tabs say where it is, and an empty list names the tabs that have it. `Esc` shows everything again, and the issue stays chosen. |
| Plan a milestone | `5`, then `N`, its title and `Enter`. `Tab` goes to its goal and its date. |
| Change a milestone | `5` and the milestone. `e` corrects its title, goal and date, `K` and `J` move it in the schedule, and `s` closes, reopens or archives it. An agent may have asked for it: then it stands in the first tab as `close` with its proof, and the same key works there. |
| See only one milestone | `v` on it, or on an issue that belongs to it. It holds in every tab until `Esc`. |
| Give a milestone to what has none | `5`, `Space` on each issue below `No milestone`, then `m`. `Space` goes on to the next row by itself. |
| See how urgent and how far everything is | `3`. An exclamation mark, an arrow up and an arrow down beside the number are urgent, high and low. On the right stand labels, progress, the date and what an issue waits for, as far as your window has room. `next up` is what an agent gets next. |
| Look at what is done | `3` and `End`. The last 7 days are at the end of the list, and `Enter` on the row below them lists everything that was closed. Or `/` and `--state closed`. |
| See what is due first, or what is new | `f`, `sort`, `Enter`, and then the order. It holds in every tab except 4 and 6, also tomorrow, until you choose the first line of that list. |
| Begin at a certain place | `trk tui 42` opens that issue, `trk tui M2` that milestone, and `trk tui --label api` shows only that work. `--tab board` chooses the tab. Without these it begins as you have left it: with the same tab, sorting and sections, and without a search. |
| Plan in peace | `H` holds everything until `S` |
| Give five issues the same priority, milestone, label or owner | `3`, `Space` on each of them, then `p`, `m`, `l` or `o`. Letters search in every list. You can search in between: what is selected stays selected. |
| Say what has to be done first | `w`, and choose it. A loop is refused at once. |
| Write down an idea | `n`, the title and `Enter`. It waits in Backlog. `Tab` goes to the other fields: for now or later, priority, why, points, labels, milestone, date. Similar issues appear while you type the title. Text that is not finished is still there after a crash. |
| Choose from your ideas | `4`. `K` and `J` put them in order, `p` says how urgent one is, and `s` plans it with `todo` or drops it. |
| Accept a decision of the project | In the first tab `a` on the row that says `decide`, or `8` and the document. `a` accepts it, `b` rejects it, and `s` has other words. The change is in the file, so commit it. |
| Read or find a document | `8`, and `/` with words from its text. It opens where they stand. `E` opens the file in your editor. |
| See only the work of one team | `f`, `label`, `Enter`, and then the label. It holds in every tab until `Esc`, and the highlighted line says so. A view that is kept in the project: `/` and `--view payments`. |
| See how far each milestone, label or person is | `3` `g`, then what to list the work by. `Z` folds all sections to one line each, `←` only what you are in, a parent or the section, and `→` opens it again. |
| Say what agents do next | `6`, then `K` and `J` move an issue up and down. Between priorities it is `p`. |
| Move work on a board | `7`. The arrows go through it. `Shift-→` or `>` moves a card to the next column, `Shift-←` or `<` back, and several that are selected go together. Work that was handed over is accepted or sent back this way, with the same questions as in the list. |
| Give chosen issues to an agent | `y` and `Enter` copy `trk next 3 8`. Paste it into the session. The same menu has their numbers and links. |
| Go to another project | `P`, or click the name of the project in the first line, and choose it. What you have begun here is still there when you come back. |
| Rename a state, add a label or change a rule of the project | `,` opens the settings, each with what it says now and, beside it, what it decides. `/` searches them, and before anything is stored for everybody you read what it changes. To merge two labels, use [`trk label`](../specs/labels.md). |
| Read it better on my background | `,`, then `Enter` on the first row: the colors of the terminal, fixed ones for a dark or a light background, or none. You see each while you go through them. Only for you, in all projects. |
| Repeat something in a script | `c` shows your decisions as commands |

## When something is refused

Somebody has changed the issue since you looked. Nothing of yours was stored, and the first view shows the reason with the present value. Decide again, or press `u` to drop it. `S` stores the others without it.

Without a connection decisions stay on this computer, also after `q` and a restart, and leave with the next one that works.
