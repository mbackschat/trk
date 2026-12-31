# A page for people without the tracker

Status: under discussion, from the owner's request of 2026-12-30. Nothing here is approved. The static export of [Backlog.md](https://github.com/MrLesk/Backlog.md) prompted the idea. Related: TRK-37 (interactive board, postponed).

## Problem

A customer or manager wants to see where a release stands. They have no account, no checkout and no `trk`. [`--export`](../specs/export.md) already gives JSON, CSV and Markdown. Markdown is the only one of them for people, and a browser does not show it by itself.

## Proposed

One more ending of the existing export:

```sh
trk ls --all --milestone 2 --export status.html
```

```text
status.html: 34 issues, 41 KB
left out: 12 comments, 2 questions. Add them with --with comments,questions
```

1. **One file.** Everything is in it, without script, font, image or request from elsewhere. It opens from a mail attachment, a shared folder or any web host.
2. **Content.** First the title, the time of the newest change and what is missing. Then the progress of each [project](../specs/projects.md) and milestone that occurs, counted over the whole of it and not only over the selection. If the selection is one [sprint](../specs/sprints.md), such as `--sprint current`, its dates and goal come first. After that a table of the issues by state, and below each issue with its description, points, links and relations. Every issue has an address of its own, `status.html#PAY-17`. The names of members are on the page, as assignees and authors. Nothing is folded, so that the search of every browser finds it.
3. **All rules of the export hold.** The selection is that of `trk ls`. Only confirmed data is in it, never drafts. Comments, questions, history and files come only on request, and the page says what was left out. The same data gives the same bytes. No other file is replaced.
4. **Text from others cannot act.** HTML in an issue is shown as text. Links work for `https`, `http` and `mailto`. The page forbids scripts to the browser by a [content security policy](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/CSP) and asks search engines not to list it.
5. **Publishing stays with you.** `trk` writes a file and uploads nothing. The [examples](../scripts.md) get one that refreshes the page in a scheduled job with `--replace`.

## Agent cost

One call and at most 600 bytes of reply, as for the other exports. Nothing changes for other commands. No agent reads the page.

## Left out

- **Documents and decisions.** The export is one of issues, and a document may say things that are not meant for these readers. A link to a file of the repository is shown as text, because it would lead nowhere.
- A board, filters and sorting in the page. They need a script and belong to an interactive view, TRK-37.
- Uploading, a server and protection by a password. A page for a few people belongs on a host with a login.

## Questions for the owner

1. **Is a page without a board enough?** Recommended: yes, as the first step. It answers "where do we stand" and costs little. If readers need to filter hundreds of issues, TRK-37 is the better place.
2. **Several pages for large trackers?** Recommended: no. One file is easier to pass on. 500 issues are about 0.5 MB.

## Checks, if approved

| ID | Check |
| --- | --- |
| PG-01 | Progress counts whole projects and milestones, whatever the filter is. The page holds exactly what the filter selects and names what is left out, like the other formats, and is identical when repeated. |
| PG-02 | It has no script and no address that a browser would load by itself. Text of an issue, whatever it contains, is shown and never carried out. |
| PG-03 | Titles, states, points, relations and links of every issue can be read without style sheets, with the keyboard and by a screen reader. |
| PG-04 | One call exports, with a reply below 600 bytes for 60 issues. |
