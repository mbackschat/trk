# Export

An export is a file for somebody without access to the tracker: a customer, an auditor, a spreadsheet, or an agent elsewhere. Select with `trk ls`, look at the list, then repeat the command with `--export`:

```sh
trk ls --state done --milestone 2 --export release.csv
trk show 17 --export refund.md --with comments,files
```

```text
refund.md: 1 issue, 3 KB
refund-files/: 2 files, 410 KB
left out: 12 history entries, 1 question. Add them with --with history,questions
refers to issues that are not in it: PAY-9
1 link, whose targets are not in it
```

| Ending | Content | For |
| --- | --- | --- |
| `.json` | Every field, with names instead of internal numbers, and an envelope that says what it is | Programs and agents |
| `.csv` | One row for each issue, 25 columns with the "done when" points as `[x]` and `[ ]`, [RFC 4180](https://www.rfc-editor.org/rfc/rfc4180) in UTF-8 | Spreadsheets |
| `.md` | The issues as a document with a table of all, for reading and printing | People |
| `.html` | One [page](#page) with progress, a table and all issues, for any browser | People without the tracker |

Only `json`, `csv`, `md` or `html` instead of a file name prints it.

1. **The same selection.** All filters of `trk ls` apply, and `trk show 3 8 12 --export FILE` takes certain issues. An export has no limit of 50. It holds what is confirmed in the shared tracker, never [drafts](drafts.md) or notes that wait locally. If the tracker cannot be reached and the local copy is old, or if a record cannot be read, there is no export.
2. **Nothing is left out silently.** Fields, description and "done when" points are always in it. Comments, questions, notes with plan and next step, history and the contents of attachments are left out unless `--with` names them, because they are often not meant for others. The reply and the file count what is missing: these parts, issues in Backlog that the filter did not reach, and what `--limit` cut. Issues that are only referred to appear by their ID, without title or state.
3. **Attachments.** Without `--with files` an attachment is listed with name, size and checksum as not included. With it the contents lie in `NAME-files/ID/` beside the file, which gives the path of each. If one is missing or damaged in the storage, or if a link stands in place of the folder, nothing is exported. Files in that folder that are not from this export, such as an attachment that was removed since, stay there and are named, so that nobody passes them on by mistake. All together may have 200 MB. A link stays a link, and nothing is fetched from it.
4. **Repeatable.** The same content with the same command gives the same bytes. Instead of the time of the export, the file has the time of the newest change in it. Only the [sprint](sprints.md) of an open issue follows the clock, because unfinished work goes on to the next one. All times are absolute and in UTC.
5. **Files.** An existing file with other content is never replaced, except an earlier export with `--replace`. Contents in the folder are never replaced. An interrupted export leaves no half file. An agent writes only into the checkout and not into hidden folders.
6. **Text from others.** CSV cells that a spreadsheet would calculate, because they begin with `=`, `+`, `-` or `@`, get an apostrophe in front, and the reply counts them. In Markdown no text can end its section or its table.

An export removes no names from texts, so read it before you give it away. It cannot be taken back. `trk` does not refresh a spreadsheet: run the command again with `--replace`. To move work between trackers, use a [plan or import](trackers.md#import), and for a board see `TRK-37`.

## Page

`trk ls --all --milestone 2 --export status.html` shows somebody without account, checkout or `trk` where a release stands.

1. **One file.** Nothing in it comes from elsewhere: no script, font or picture. It opens from a mail attachment, a shared folder or any web host.
2. **Content.** First what the page holds, the newest change and what is missing. If one [sprint](sprints.md) was selected, its dates and goal follow. Then comes the progress of each [project](projects.md) and milestone that occurs, counted over all of its issues and not only the selected ones. After that a table by state, and each issue with its description, points, links and relations. Every issue has its own address, such as `status.html#PAY-17`. Nothing is folded, so the search of the browser finds everything. The names of members are on it.
3. **Texts cannot act.** HTML in an issue is shown as text. Only `https`, `http` and `mailto` become links, and a picture becomes a link to it. The page forbids the browser to run or fetch anything with a [content security policy](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/CSP), and asks search engines not to list it. Attachments taken along with `--with files` are saved and not opened.
4. **Readable without style.** Headings, lists and tables carry the structure, and states and points are words, for screen readers and the keyboard. Light and dark follow the system.

`trk` uploads nothing. A page for a few people belongs on a host with a login. The [examples](../scripts.md#refresh-a-page-for-others) refresh one with `--replace`. It has no board, filters or sorting: they need a script, see `TRK-37`.

## JSON

```json
{
  "format": "trk-export-1",
  "tracker": "PAY",
  "selection": "trk show 17",
  "count": 1,
  "newest_change": "2026-12-30T09:12:00Z",
  "left_out": {"comments": 4},
  "outside": ["PAY-9"],
  "milestones": {"M2": "Refunds"},
  "issues": [{"name": "PAY-17", "title": "Refunds show the currency", "state": "Done", "category": "completed", "blocked_by": ["PAY-9"]}]
}
```

Fields are those of `trk show --json`. Empty ones are absent. A change that breaks readers gets another `format`.

## Checks

| ID | Check |
| --- | --- |
| XP-01 | An export holds exactly what the filter selects, also beyond 50 issues, says what was not selected or left out, and never contains a draft or the title of an issue that was not selected. |
| XP-02 | The same tracker and command give the same bytes. JSON, CSV and Markdown can be read without the checkout, whatever the texts contain. |
| XP-03 | Contents of attachments come only on request. A missing one refuses the export. |
| XP-04 | No file of somebody else is replaced. An agent cannot write outside the checkout or into hidden folders. |
| XP-05 | One call exports, and its reply stays below 600 bytes for 60 issues. An unreachable tracker with an old copy gives no export. |
| PG-01 | The page counts whole projects and milestones, whatever the filter is. It holds exactly what the filter selects, names what is left out and is identical when repeated. |
| PG-02 | It has no script and no address that a browser loads by itself. Text of an issue, whatever it contains, is shown and never carried out. |
| PG-03 | Titles, states, points, relations and links can be read without style, with the keyboard and by a screen reader. |
| PG-04 | One call exports the page, with a reply below 600 bytes for 60 issues. |
