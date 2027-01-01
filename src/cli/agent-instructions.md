## Issues

- Planned work is in `trk`, as issues. Claim the next with `trk next` or a specific one with `trk next ID`. Resume an interrupted session with `trk next ID --take-over`.
- When a person asks for work, in whatever words (task, bug, idea), record it before you start: `trk new "title" --state todo --description "why" --criterion "done when"`, then `trk next ID`. Without `--state todo` it is for later. What belongs to an open issue becomes a point: `trk set ID --criterion "..."`. Not for a question or a tiny edit. Repeat `--criterion` for each point, and add `--parent ID` or `--blocked-by ID`.
- Search with `trk ls "text"` or read several with `trk show 8 3 --json number,criteria`.
- Commit with the ID in the message, then hand over: `trk finish ID "change and verification" --met 1,2`. Mark only what you checked. `--next` also claims the next.
- For a missing decision or access, run `trk stuck ID "what is needed and what you advise"` and stop work on it.
- Save progress with `trk note ID "what changed" --next "next step"`.
- Several issues take one call and one push: `trk set 8 3 --priority high` for the same change, `trk set-many -` for different ones, `trk create-many -` for new ones, `trk finish-many -` to hand over. `trk guide plans` shows the JSON. Codex needs a file instead of `-`.
