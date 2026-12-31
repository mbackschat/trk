# Decide and plan on one screen

`trk tui` is for the person who gives work to agents. It shows what waits for you, who works on what and what comes next, and it sends several decisions in one push. Everything here is also a command, so nobody has to use it. All details are in the [specification](../specs/screen.md).

Start it in the checkout in which your agents work. It needs no setup. `1` to `4` or `Tab` change the view, `?` shows all keys, and `q` leaves.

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
