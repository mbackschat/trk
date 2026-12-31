# SQLite backend

Use `trk init solo --key PAY --backend sqlite` for one tracker on one machine. `solo` is the project-local name. See [multiple trackers](../multiple-trackers.md) for a personal tracker beside a shared one.

## When to use it

| Situation | Why |
| --- | --- |
| One developer on one machine, with any number of agents | Claims need no network and work offline |
| A private or experimental tracker beside the team's | Nothing reaches the repository |
| The git host forbids extra branches or force-pushes, or there is no remote | No host involved |

It cannot share issues between machines. When a second developer joins, [`trk move`](trackers.md#creating-and-moving) transfers everything to a git tracker with numbers and history intact.

## Rules

- The file defaults to `~/.local/share/trk/pay.db` for `PAY`, with the key in lowercase. An absolute `XDG_DATA_HOME` replaces `~/.local/share`. Use `--path` for another local database. Keep it outside the checkout so deleting a clone cannot delete your issues.
- The entry goes into `.trk/local.toml`, because the file exists on this machine only. In the shared configuration, every developer would get a separate tracker with the same numbers.
- A missing file is an error. Only `trk init` creates one, so a wrong path never looks like an empty tracker.
- Several processes may use the file at once. A change is reported only after it is on disk, so a crash or power loss does not take it back.
- Before the first change of each day `trk` saves a consistent copy beside the file and keeps the last seven (*initial*). These protect against mistakes, not against losing the disk; for that, the data folder must be part of the machine's backup.
- Do not put the file on a network drive or in a synchronized folder. File locking is unreliable there.
- `compact()` shrinks the file.

## Files

Contents of [attachments](issues.md#attachments) lie in a folder beside the database, `pay.db.files`, under their SHA-256. In the database each of the daily copies would hold them again. A backup needs the folder too. `trk compact` deletes those that no issue needs once they are an hour old, because a command stores a content before it names it. Both happen under the write lock of the database, and a deletion counts as a new revision.

## Restoring a daily copy

1. Stop `trk serve` if it holds this tracker, and let running `trk` commands finish.
2. Move `<key>.db` away and delete `<key>.db-wal` and `<key>.db-shm` if they exist. They belong to the old file and would damage the restored one.
3. Copy `<key>.db.<day>.copy` to `<key>.db`.

Everything after that copy is gone, and its issue numbers are given again. Local copies notice the difference and load everything anew.

## Checks

| ID | Check |
| --- | --- |
| SQ-01 | The [storage checks](storage.md#checks) pass with ten processes on one file. |
| SQ-02 | Killing a process at any point leaves a readable file with every acknowledged change. |
| SQ-03 | A missing file is refused and not created. |
| SQ-04 | A daily copy made during writes opens and is complete up to one revision. |
| SQ-05 | Moving to a git tracker and back gives the same replies as before. |
| SQ-06 | A daily copy restored as described works, also for a process that had the old file open. |
