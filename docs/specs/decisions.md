# Decisions from answers

An answer to a [question](issues.md#questions-and-decisions) settles one issue. If it holds for the project, it belongs into a document in the repository, where it is reviewed like code:

```sh
trk answer 17 --question Q1 --decision docs/decisions/currency.md
```

```text
docs/decisions/currency.md proposes PAY-17/Q1 v2. Nothing is decided until the project accepts it
```

1. **The document** is written if it does not exist, with the question, the answer, `Status: Proposed` and the line `From: PAY-17/Q1 v2, answered by anna on 2026-12-30`. An existing one is never changed. The reply then gives the line to add. Whoever can read the repository can read the copied texts.
2. **The version.** The latest answer is meant, or the one that `--version` names. The document stays with it. A later answer changes neither the document nor its status, and the review says that the answer has changed. Give the command again to move the document to the new answer.
3. **The way back.** The issue links to the document with the kind `decision`. `trk ls --link docs/decisions/currency.md --all` finds the issues behind a document, and `trk show 17` the documents of an issue. `trk set 17 --not-link docs/decisions/currency.md` takes a rejected one off.
4. **Repeating** the command after a lost reply or a failed push goes on where it stopped: the document is written first, then the link, and neither twice. After its reply the command counts as new, so it also brings back a link that somebody has taken off.
5. **Accepting** is an ordinary change of the document, for example to `Status: Accepted`. A person does it in an editor or [on the screen](#all-documents). `trk` accepts nothing by itself, and an answer or a link gives no permission for anything.

## Review

`trk questions --review` shows everything undecided, once for each issue:

```text
PAY-17 In Progress High anna  Refunds show the currency
  Q1 v3 anna: EUR and USD
    from v2: docs/decisions/currency.md, Proposed. The answer has changed since
  Q2 blocking, no answer: Which rounding?
1 draft that only you see: trk draft
```

It lists questions without an answer, and documents that are proposed, do not name their answer, come from an outdated one, have moved or are gone. `--all` adds what is settled, `--json` gives the same as data, `{"issues": [...], "more": 0}`. The state on the first line tells whether somebody can work on the issue. `trk next` does not look at decisions.

A document that has moved is found by its `From:` line. A document can name its successor, for example `Superseded by: [Two currencies](two-currencies.md)`. The review follows it to the last one and reports a loop or a missing successor. The link on the issue stays, so that the original decision can still be found. Everything is read from the checkout at hand, so another checkout can say something else.

Each text is shortened to 160 characters, and `trk questions 17 --all` has all of it. One review shows up to 30 issues and says how many more there are.

## All documents

The tab `Docs` of [`trk tui`](screen.md) shows a person the Markdown documents of the checkout: what Git knows or has not been told to ignore, outside hidden folders and without symbolic links, and without Git all files below the project. It reads up to 2,000 of them, or 40 MB, when somebody opens the tab or searches, and nothing of them is stored anywhere.

- **How far a document is** it says itself, in one of three common forms: a line `Status: Proposed`, a heading `Status` with the word below it, or `status: proposed` between two lines `---` at the beginning. The first word counts, or up to three, as in `Under discussion`. Every project can have its own words. `Proposed`, `Draft` and `Under discussion` wait for somebody and stand first, and those without a status stand by folder.
- **Accept and reject** write `Accepted` or `Rejected` in the place of the word, in the same form and with the same capital letter. A day or a name directly after it goes, because it was that of the old status. A remark after a comma or a full stop stays. Everything else in the file is as before. If the file says something else by then, nothing is changed. Other words, also those that the project uses already, can be chosen from a list.
- **It is a file like others.** The list says `not committed` as long as others do not have it so. `trk` commits nothing.
- **A number that two decisions have,** such as `0012-currency.md` and `0012-rounding.md` in one folder, is marked there and named by `trk doctor`, with the next free number. Two branches create that without a conflict. A translation such as `0012-currency.de.md` and a day at the beginning of a name are no such case.

An agent does not need the tab: it reads files itself, and `trk questions --review` names what is undecided.

## Checks

| ID | Check |
| --- | --- |
| DC-01 | One answer version becomes one proposed document with a link in both directions, also after a lost reply. An existing document keeps its text. A later answer leaves both unchanged and is reported. |
| DC-02 | The review names each issue once with all its open questions and documents, stays below 400 bytes for two questions and a document, and changes nothing. |
| DC-03 | A moved, missing, superseded or looping document is reported and never followed out of the checkout. |
| DC-04 | A document is written only into the checkout, as Markdown and outside hidden folders. |
| DC-05 | The status is found in each of the three forms, and another one takes its place without a change of anything else. |
| DC-06 | `trk doctor` names two decisions with the same number in one folder and a free one, and no translations or dated names. |
