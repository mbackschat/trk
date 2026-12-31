# A day with trk

Anna and her coding agent work on a small shop, and Ben reviews. All replies below are real: `scripts/walkthrough.sh` runs the commands again and compares them. The project is empty at the start, apart from `trk init --key PAY`. Commands without a name in front come from Anna or her agent; Ben's start with `TRK_MEMBER=ben`.

This page shows how it feels to use `trk`. The rules are in the [specifications](specs/README.md).

## Describe the work

An issue says what is wrong and when it is done. The reply confirms what was stored, so that nobody has to look again.

```sh
trk new "Refund receipts omit the currency" --description "Payment receipts show it, refund receipts do not." \
  --criterion "refund receipts show the currency" --criterion "a test covers EUR and USD" --priority high --state todo
```

```output
PAY-1 Todo High  Refund receipts omit the currency
2 "done when" points
```

New issues start in Backlog unless `--state todo` says that an agent may begin. This one is only an idea.

```sh
trk new "Receipts by e-mail" --description "Open: does every customer want that?"
```

```output
PAY-2 Backlog  Receipts by e-mail
```

```sh
trk new "Round half cents" --description "Discounts can give half cents." --state todo
```

```output
PAY-3 Todo  Round half cents
```

One sentence changes without sending the whole text again. Whoever prefers an editor opens the issue as Markdown with `trk edit 3`.

```sh
trk edit 3 --old "half cents." --new "half cents. Round to even."
```

```output
PAY-3 changed: description
PAY-3 Todo  Round half cents
```

The list leaves out ideas but says that there are some.

```sh
trk ls
```

```output
PAY-1 Todo High  Refund receipts omit the currency
PAY-3 Todo  Round half cents
(1 more in Backlog: --state backlog)
```

## The agent takes an issue

One call claims the most urgent issue and shows everything needed to begin. From now on nobody else gets it.

```sh
trk next
```

```output
PAY-1 In Progress High anna  Refund receipts omit the currency
Payment receipts show it, refund receipts do not.
done when: [ ]1 refund receipts show the currency  [ ]2 a test covers EUR and USD
```

For longer work, the agent notes its plan. If its session breaks off, the next one goes on from here.

```sh
trk note 1 "reproduced with a EUR refund" --plan "fix the formatter" --plan "add the test" --tick 1 --next "test for USD"
```

```output
PAY-1 plan 1/2
```

## Finish

<!-- mdrun:region refund-handover -->

Handing over without having checked the points is refused. The error contains what is missing and the way out.

```sh
trk finish 1 "Refund receipts show the currency"
```

```output
error: PAY-1 is not done: 1 refund receipts show the currency; 2 a test covers EUR and USD. Once verified, retry with --met 1,2. Otherwise use trk stuck PAY-1 "reason"
```

```sh
trk finish 1 "Refund receipts show the currency, tested with EUR and USD" --met 1,2
```

```output
PAY-1 Review
```

<!-- /mdrun:region refund-handover -->

The claim, the refusal and the handover as a [recording of 24 seconds](media/handover.gif), without sound.

## Ask instead of guessing

The next issue lacks a decision. The agent hands it back with a question and is free for other work.

```sh
trk next
```

```output
PAY-3 In Progress anna  Round half cents
Discounts can give half cents. Round to even.
```

```sh
trk stuck 3 "Up or to even?"
```

```output
PAY-3 Needs Attention
```

Ben sees what waits for a person: the review and the question.

```sh
TRK_MEMBER=ben trk ls --waiting
```

```output
PAY-1 Review High anna  Refund receipts omit the currency
PAY-3 Needs Attention anna  Round half cents
```

His answer makes the issue ready again.

```sh
TRK_MEMBER=ben trk answer 3 "Always up"
```

```output
PAY-3 Todo
```

Whoever takes it now reads question and answer first. The time is replaced here, because it differs with every run.

```sh
trk next | sed -E 's/[0-9-]{10} [0-9:]{5}Z/(time)/'
```

```output
PAY-3 In Progress anna  Round half cents
new comments
C1 (time) anna: Up or to even?
C2 (time) ben: Always up
description
Discounts can give half cents. Round to even.
```

```sh
trk finish 3 "Rounds up, tested with 0.5 cents"
```

```output
PAY-3 Review
```

## Small issues together

Several small issues share one session, which saves reading the same code several times.

```sh
trk new "Say thanks on receipts"
```

```output
PAY-4 Backlog  Say thanks on receipts
```

```sh
trk new "Fix the typo in the footer"
```

```output
PAY-5 Backlog  Fix the typo in the footer
```

```sh
trk batch "Receipt texts" 4 5 --state todo
```

```output
PAY-6 Todo batch  Receipt texts
batch of 2
```

```sh
trk next
```

```output
PAY-6 In Progress anna batch  Receipt texts
parts
PAY-4 Todo  Say thanks on receipts
PAY-5 Todo  Fix the typo in the footer
Finish each part with trk finish PAY-4 "summary", and PAY-6 last.
trk stuck PAY-4 "reason" detaches it. Continue.
```

Several numbers in one call share a summary.

```sh
trk finish 4 5 6 "Both texts changed and checked"
```

```output
PAY-4 Review
PAY-5 Review
PAY-6 Review
```

## Accept the work

Only a person says that something is done. With the batch, its parts are done too.

```sh
TRK_MEMBER=ben trk set 1 --state done
```

```output
PAY-1 Done High anna  Refund receipts omit the currency
```

```sh
TRK_MEMBER=ben trk set 6 --state done
```

```output
PAY-6 Done anna batch  Receipt texts
```

What is left: one review and the idea.

```sh
trk ls --state review,backlog
```

```output
PAY-2 Backlog  Receipts by e-mail
PAY-3 Review anna  Round half cents
```
