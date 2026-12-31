# Create independent issues together

Use `trk create-many` for a set of issues that people can claim separately. A [batch](../specs/batches.md) gives several issues to one worker instead.

## Good issues

- One result that somebody can use, small enough for one session. Split by result, not by file or layer.
- Clear without this conversation: what is wrong or missing, where, and why it matters.
- Points that can be checked, such as "An empty export has the headers", not "Improve the export".
- What must come first is a blocker. What belongs together has a parent.
- No issue for what you finish right now, and none for a guess. An idea stays in Backlog.
- Look first whether it exists: `trk ls --like "title"`. At the end, tell the person what you have created.

## Create

Save the following as `plan.json`. The references live only in this request. A number names an issue already in the selected tracker.

```json
{"request":"refund-1","issues":[
  {"ref":"api","title":"Return the currency","criteria":["EUR is present"],"priority":"high","state":"todo"},
  {"ref":"print","title":"Print the currency","blocked_by":["@api"],"state":"todo"}
]}
```

Run `trk create-many plan.json`. The reply maps each reference to an issue. Both issues are stored together or neither is. For deliberate inspection before writing use `--check`. It reserves no numbers.

Keep the file out of the project's commits. Use a file outside the checkout, or standard input with `-`.

## Copy

`trk show 5 --as-plan --tree | trk create-many -` copies an issue with its sub-issues, without claims, progress or met points. Save the plan first to change it or to keep it as a template.

## Templates

`trk template` lists the forms of this tracker, and `trk template bug` shows what one sets and asks for. Use it in one call: `trk new "Export fails" --template bug --label Desktop --answer "Steps=Open it twice"`. A row of a plan takes `"template":"bug","answers":{"Steps":"Open it twice"}`. A refusal names everything that is missing. `trk template --help` shows how to define one.

## Repeat

`trk new "Update dependencies" --state todo --every month --due 2027-01-31` creates the first one, `trk repeat 17 --every week --due 2027-01-15` lets an existing issue come again. `trk next` creates the next one on the day after the date, once the last one is closed. `trk repeat` shows what comes when, and `trk repeat R1` how to begin. Change it with `--every`, `--due` and `--like 23`, stop it with `--end`.

## Edit

Different changes to existing issues go together too. Save them outside the project and run `trk set-many edits.json`:

```json
{"request":"review-7","edits":[
  {"id":17,"add_criteria":["Empty exports keep headers"]},
  {"id":18,"priority":"high","was":{"priority":"low"},"blocked_by":[17]}
]}
```

`answers`, `assignee`, `description` and new `issues` with a `ref` fit into the same request:

```json
{"request":"review-8","issues":[{"ref":"a","title":"Rounding"}],"edits":[
  {"id":17,"answers":{"Q1":"EUR only"}},
  {"id":18,"state":"todo","comment":"The header is missing","blocked_by":["@a"]}
]}
```

To close finished issues, each with its points and evidence, use `{"id":17,"met":[1,2],"state":"done","comment":"Tested with cash"}`. Parents go into the same request. Work that others review is [handed over](#hand-over) instead.

All are stored or none. `was` refuses the request if somebody has changed that value since you read it. Repeating the same file after a lost reply is safe. See the [fields](../specs/edits.md).

## Hand over

Finish several claimed issues, or parts of a batch, each with evidence of its own. Run `trk finish-many handovers.json`:

```json
{"issues":[
  {"id":17,"summary":"Receipts show EUR, tested with cash and card","met":[1,2]},
  {"id":18,"summary":"Empty exports keep headers, tested","met":[1]}
]}
```

All are handed over or none. A refusal names every issue with its reason. Repeating the same input is safe. For one shared text use `trk finish 17 18 "summary"`.

## Correct

If validation refuses a plan, fix the named issues and retry the corrected input with the same unused key. For example, `@printer` needs a matching `"ref":"printer"`. Check spelling and parent or blocker loops. The first reply collects independent problems in 2 KiB. If it reports omissions, use `--all-errors` to see every cause and valid choice.

## Retry

After a lost reply, repeat `trk create-many plan.json` with the original request key and unchanged data. A committed request returns the same issue numbers with current states. Output options may change. The order of issues and arrays still matters.

A changed payload with the same key conflicts. Recover the original mapping first. Use `trk set` or `trk edit` to revise existing issues. Use a new request key only for genuinely separate work. If the tracker was restored from a backup, reconcile the source before creating anything again.
