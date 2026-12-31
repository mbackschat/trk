# Decide and plan on one screen

`trk tui` is for the person who gives work to agents. It shows what waits for you, who works on what and what comes next, and it sends several decisions in one push. Everything here is also a command, so nobody has to use it. All details are in the [specification](../specs/screen.md).

New to it? [Practice](#practice) first, ten minutes in a tracker of its own. For real work, start it in the checkout in which your agents work. It needs no setup. `1` to `4` or `Tab` change the view, `?` shows all keys, and `q` leaves.

## Practice

This makes a small tracker in one folder, in which an agent has asked something, finished something and still works on something. It sends nothing anywhere. Use a terminal of its own, at least 120 columns wide:

```sh
mkdir -p ~/trk-demo && cd ~/trk-demo
export XDG_DATA_HOME="$PWD/data"
trk init demo --key PAY --backend sqlite
trk milestone "Refunds work"
trk new "Round half cents" --state todo --milestone M1 --criterion "0.005 becomes 0.01"
trk new "Show the currency" --state todo --milestone M1 --criterion "Receipts show EUR and USD"
trk new "Export refunds as CSV" --state todo --milestone M1 --criterion "Every refund has a row"
trk new "Send a receipt by mail" --state todo --blocked-by 2
trk new "Refund several orders at once" --state todo

export TRK_AGENT=claude # what follows is the work of an agent
trk next 1 && trk stuck 1 "Up or down? I advise to round up, as the tax office does."
trk next 2 && trk finish 2 "Receipts show EUR and USD, tested with both" --met 1
trk next 3 && trk note 3 "The header is written" --next "Write the rows"
unset TRK_AGENT
trk tui
```

The number in brackets at the top is the view you are in. The line at the bottom names the keys, and says why if a key does nothing.

| To | Press | You see |
| --- | --- | --- |
| Answer the agent's question | `r` `Round up` `Enter` | `→ Todo, Round up`, and the next issue is chosen |
| Accept the finished work | `a` | `→ Done`, `not sent yet` |
| Think again | `u` | `taken back` |
| Accept it after all | `a` | `2 not sent` |
| Store both, or wait five seconds | `S` | `2 decisions stored` |
| See who works on what | `Tab` | `claude`, `next: Write the rows` |
| Go on to the work | `Tab` | `by state`, and `PAY-4` can start now |
| Give two issues the same priority | `Space` `j` `Space` `p` | `How urgent is PAY-1, PAY-5?` |
| Choose by typing | `hi` `Enter` | `→ priority high` |
| Open an issue, scroll with `j` | `Enter` | The highlight moves to its title, `Esc back` |
| Go back | `Esc` | `Enter open` |
| See the work as a board, and the list again | `v` `v` | `by state` |
| Show only some work | `/` `--st` `Tab` `in` `Tab` `Enter` | `only --state 'In Progress'` |
| Show everything again | `/` `Ctrl-U` `Enter` | `PAY-4` |
| Write down an idea | `n` `Export` | `Perhaps it is there already` |
| Close it without storing. The text waits for the next `n` | `Esc` | `Enter open` |
| See how far the milestone is | `4` | `Refunds work` |
| See the commands that would have done the same | `c` | `trk set PAY-` |
| Close that, and leave | `Esc` `q` | |

Then close the terminal, because it still points to the practice folder, and delete `~/trk-demo`.

## A round in five minutes

1. **`1` For you.** The first row has waited for you, and the issue with its evidence is beside it. Decide, and the next one is chosen by itself:

   | It says | You press |
   | --- | --- |
   | `answer` | `r` and your answer. Is it worth keeping for others? `d` makes it a [proposed decision](../specs/decisions.md) in a file. |
   | `review` | `a` accepts. If a point is open, it asks what you have checked. `b` sends it back, and your text says what is missing. |
   | `sort` | `s` and the state it belongs to, such as Todo. |

2. **`2` Agents.** Who has said nothing for long? The row says when the last sign came and which step it was at. If the session is dead, `x` frees the issue. Notes and points that were stored stay in it.
3. **`4` Milestones.** What comes next, in the order in which agents get it? What holds a milestone up is below its name.
4. **Wait five seconds, or press `S`.** Until then `u` takes the last decision back. The line at the bottom says how many are not sent and when they are stored.

Leave it open beside your agents. What they do in this checkout appears within a second, and the terminal rings when something new waits for you.

## Plan

| You want to | Do this |
| --- | --- |
| Plan in peace | `H` holds everything until `S` |
| Give five issues the same priority, milestone, label or owner | `3`, `Space` on each of them, then `p`, `m`, `l` or `o`. Letters search in every list. |
| Say what has to be done first | `w`, and choose it. A loop is refused at once. |
| Write down an idea | `n`. Similar issues appear while you type the title. Text that is not finished is still there after a crash. |
| See only the work of one team | `/` and `--label payments`, or `--view payments`. `Tab` completes both. `/` and `Enter` shows everything again. |
| See the work as a board | `v`, from 120 columns on. The arrows go through it, and `s` moves an issue. |
| Give chosen issues to an agent | `y` copies `trk next 3 8`. Paste it into the session. |
| Repeat something in a script | `c` shows your decisions as commands |

## When something is refused

Somebody has changed the issue since you looked. Nothing of yours was stored, and the first view shows the reason with the present value. Decide again, or press `u` to drop it. `S` sends the others without it.

Without a connection decisions stay on this computer, also after `q` and a restart, and leave with the next one that works.
