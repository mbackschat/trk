# Drafts

A draft is an issue, or a plan of up to 50, that only you see. Backlog is not private: everybody who can read the tracker sees it, and its issues have numbers. A draft has neither a number nor a state, nobody can claim it, and no run starts from it.

```sh
trk new "Receipt is lost" --description - --criterion "It can be printed again" --draft
trk draft D1 --label api --publish
```

| Command | Effect |
| --- | --- |
| `trk new "title" … --draft` | Save it as `D1`, `D2` and so on, with the options of `trk new` |
| `trk draft` | Your drafts. `--all` adds those that ended in the last 30 days. |
| `trk draft D1` | Its text |
| `trk draft D1 --title … --label …` | Change fields with the same options. `--criterion` adds a point, everything else replaces the value, and `none` clears it. |
| `trk draft --edit`, `trk draft D1 --edit` | Write it in your editor. The text stays if the editor or the computer stops. |
| `trk draft D1 --check` | Everything that is in the way of publishing it |
| `trk draft D1 --publish` | Create the issues. `--keep` keeps the draft for another copy, so each repetition creates one, and `trk draft` names the last. |
| `trk draft D1 --comment-on 17` | Add the text to an issue as a comment instead |
| `trk draft D1 --discard`, `--restore` | Put it away, or bring back one that was published or discarded |
| `trk draft D1 --json`, `trk draft --from FILE` | The draft as a [plan](creation.md#one-request), and a draft from such a plan |

1. **Where it lies.** In a file of this computer that only your user account can read, beside the local copy of the tracker. It belongs to one member, one tracker and one clone. All checkouts of the clone share it, and it survives a deleted checkout. `trk` never sends it anywhere, and no command that reads the tracker shows it, except that `trk mine` says how many you have. Your own agents on this computer can read it.
2. **Publishing.** Labels, members, templates and relations are checked now and not when the draft was saved, so a template asks what it asks today. If something is wrong, all of it is named, nothing is created and the draft stays. After a lost reply the same command says what was created and creates nothing twice. Whoever publishes it is the author.
3. **A refused text is not lost.** If `trk new` refuses an issue with a long description, for example because of an unknown label, the text becomes a draft, and the refusal names it. Files, `--blocks`, `--children` and `--from-comment` are not part of it. `trk draft D1 --label api --publish` corrects it without sending the text again. It goes away as soon as an issue with the same title and description was created. After an unknown outcome there is no draft: repeat the command.
4. **Copies.** `trk show 5 --as-plan --tree | trk draft --from -` makes a private copy of an issue with its sub-issues. Claims, notes, comments, links and met points stay with the original. Nothing in a plan is executed or fetched.
5. **Sharing.** `trk draft D1 --json > receipt.json` writes a file, and whoever gets it reads it with `trk draft --from receipt.json`. The file cannot be taken back, and a changed draft does not change it. `trk` has no command that puts a draft into the tracker or a repository, because everybody with access could read it there, also later and in old revisions. If two people publish the same file, one set of issues is created.
6. **No way back.** A published issue cannot become private, because others may have read it. Make a copy and cancel the original with a reason. Its number is never used again.

A draft holds no attachments and makes no existing issue wait: add both after publishing. Drafts of other programs, for example those that [the converter for Backlog.md](../cookbook.md#backlog) leaves out by default, can be read with `--from` and do not reach the team until somebody publishes them.

## Checks

| ID | Check |
| --- | --- |
| DF-01 | Saving, changing, listing and reading a draft needs no shared tracker and changes nothing there. The files are readable for their owner only, and another member on the computer does not see them. |
| DF-02 | Publishing creates the issues once, also after a lost reply and by two people with the same file. A mistake creates nothing and keeps the draft. `--keep` makes an independent copy each time. A discarded draft and one that is open in an editor are not published. While an editor has it, every other change of it is refused too. |
| DF-03 | A refused long text can be corrected and published with one call of at most 60 bytes, and leaves nothing behind. |
| DF-04 | An interrupted editor, a text with mistakes, a published and a discarded draft can be recovered. |
| DF-05 | A plan becomes a draft and comes back unchanged. A copy has no claims, evidence or comments of its original. A draft can become a comment. |
