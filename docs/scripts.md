# trk in scripts

One shell call can run several `trk` commands. Each command can publish independently. For a linked plan, [create the issues together](#create-linked-issues-together) so a failure leaves no partial work. The [cost comparison](research/bulk-creation.md#four-related-tasks-on-a-local-git-remote) includes corrections. [The walkthrough](../scripts/walkthrough.sh) verifies these examples against the [CLI contract](specs/cli.md#pipes-and-scripts).

## Create issues from a list

One line per issue. `trk new` reads standard input only when told to with `-`, so the loop gets every line.

```sh
printf '%s\n' "Refund receipts omit the currency" "Round half cents" "Receipts by e-mail" |
  while read -r title; do trk new "$title" --state todo; done
```

```output
PAY-1 Todo  Refund receipts omit the currency
PAY-2 Todo  Round half cents
PAY-3 Todo  Receipts by e-mail
```

From JSON, for example from another tracker:

```sh
echo '[{"title": "Export as CSV", "body": "Asked for by \"accounting\"", "tags": ["export"]}, {"title": "Export as PDF", "body": "", "tags": ["export"]}]' > other.json
trk label export
jq -c '.[]' other.json | while read -r issue; do
  printf '%s\n' "$issue" | jq -r .body |
    trk new "$(printf '%s\n' "$issue" | jq -r .title)" \
      --label "$(printf '%s\n' "$issue" | jq -r '.tags | join(",")')" --description -
done
```

```output
export
PAY-4 Backlog  Export as CSV
PAY-5 Backlog  Export as PDF
```

## Change many issues at once

`jq` chooses, and `xargs` hands all of them to one call of `trk`. Either all change or none.

```sh
trk ls --all --label export --json name | jq -r '.[].name' | xargs trk set --state todo --priority low
```

```output
PAY-4 Todo Low  Export as CSV
PAY-5 Todo Low  Export as PDF
```

## Pass on long text

Whatever a program prints can become a comment or a description. Nothing has to be escaped.

```sh
printf '%s\n' 'The test fails with:' '```' "assert_eq!(\"4.99 €\", \`4.99\`)" '```' | trk comment 1 -
trk show 1 --json comments | jq -r '.comments[-1].text'
```

````output
PAY-1/C1 added
The test fails with:
```
assert_eq!("4.99 €", `4.99`)
```
````

## Ask what trk has no command for

`--json` prints only the named fields. Lists that are empty are there as `[]`, so no filter needs a special case.

```sh
trk next 1 > /dev/null
trk stuck 1 "Which currencies do we support?" > /dev/null
echo "Issues per state:"
trk ls --all --json state | jq -c 'group_by(.state) | map({(.[0].state): length}) | add'
echo "Where agents got stuck, and why:"
trk ls --all --json name,title,runs,comments |
  jq -r '.[] | select(any(.runs[]; .end == "stuck")) | "\(.name) \(.title): \(.comments[-1].text)"'
```

```output
Issues per state:
{"Needs Attention":1,"Todo":4}
Where agents got stuck, and why:
PAY-1 Refund receipts omit the currency: Which currencies do we support?
```

A table for a spreadsheet:

```sh
trk ls --all --json name,state,priority,title | jq -r '.[] | [.name, .state, .priority, .title] | @csv'
```

```output
"PAY-4","Todo",4,"Export as CSV"
"PAY-5","Todo",4,"Export as PDF"
"PAY-2","Todo",0,"Round half cents"
"PAY-3","Todo",0,"Receipts by e-mail"
"PAY-1","Needs Attention",0,"Refund receipts omit the currency"
```

## Without JSON

One issue is one line that starts with its name and state, which is enough for `grep`, `awk` and `sort`.

```sh
trk ls --all | grep -i export | awk '{print $1}' | sort
```

```output
PAY-4
PAY-5
```

## When something fails

With `--json`, an error goes to standard error only, so `jq` never takes it for data.

```sh
trk ls --state nope --json name | jq length
```

```output
error: unknown state "nope". Valid: Backlog, Todo, In Progress, Needs Attention, Review, Merging, Done, Canceled, Duplicate, open, closed
```

Otherwise it is printed where the reply would be, and in a pipe also on standard error. An empty result therefore always means that nothing was found.

<!-- walkthrough:exit=1 -->
```sh
trk ls --state nope | grep Refund
```

```output
error: unknown state "nope". Valid: Backlog, Todo, In Progress, Needs Attention, Review, Merging, Done, Canceled, Duplicate, open, closed
```

A script that has to stop at the first failure needs `set -o pipefail`, because a shell otherwise reports only how the last program of a pipe ended.

## Create linked issues together

Give a [plan](specs/creation.md) a request key. Use `--all-errors` on the first submission if many rows might be wrong. The default reply lists ten causes. Here the child names an unknown label and the parent refers to a missing issue. Neither gets a number.

```sh
cat > refunds.json <<'PLAN'
{"request":"refund-1","issues":[{"ref":"api","title":"Return the currency","parent":"@p","labels":["exprot"]},{"ref":"p","title":"Refunds","priority":"high","related":[99999]}]}
PLAN
trk create-many refunds.json --all-errors 2>&1 || test "$?" -eq 1
```

```output
error: no issues created
api: unknown label "exprot"
p: unknown related PAY-99999. Use @ref for a new issue
Valid label values: export
```

After a refusal, fix both rows under the same key. The intended related issue here is PAY-1. After a lost reply, retry the unchanged input. Only the first successful submission creates issues. The second call below selects different output fields. Changing the submitted plan after success would conflict with the stored key.

```sh
cat > refunds.json <<'PLAN'
{"request":"refund-1","issues":[{"ref":"api","title":"Return the currency","parent":"@p","labels":["export"]},{"ref":"p","title":"Refunds","priority":"high","related":[1]}]}
PLAN
trk create-many refunds.json
trk create-many refunds.json --json number,priority
```

```output
PAY-6 Backlog api
PAY-7 Backlog p
{"issues":[{"number":6,"priority":2,"ref":"api"},{"number":7,"priority":2,"ref":"p"}],"replayed":true}
```

## Claim specialist work

For a specialist, pass the [label selection](specs/selection.md) to `next` directly. A separate list is optional. Here it shows the eligible work before the claims. A project can leave unclassified issues to general workers.

```sh
trk ls --ready --label export --json name
trk next --label export --json name,state
trk next --label export
trk next --label export --json name
trk next --json name,state
```

```output
[{"name":"PAY-4"},
{"name":"PAY-5"}]
{"name":"PAY-4","state":"In Progress"}
PAY-5 In Progress Low anna  Export as PDF
labels export
{"nothing_ready":"nothing is ready for this selection"}
{"name":"PAY-2","state":"In Progress"}
```

## Refresh a page for others

A customer or manager without `trk` reads [one page](specs/export.md#page) in the browser. A scheduled job writes it again and hands it to the web host of your choice. `--replace` writes only over an earlier export. The same data gives the same file, so the job can stop if nothing has changed.

```sh
trk ls --all --label export --export status.html | head -1
trk set 5 --state canceled > /dev/null
cp status.html before.html
trk ls --all --label export --export status.html --replace > /dev/null
cmp -s before.html status.html || echo "changed, so upload it"
grep -o '<th scope="rowgroup"[^<]*' status.html | cut -d '>' -f 2
```

```output
status.html: 3 issues, 4 KB
changed, so upload it
Backlog (1)
In Progress (1)
Canceled (1)
```
