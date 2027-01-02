## Tasks

Manage tasks with `trk`. Help is optional.

- Claim the next issue with `trk next` or a specific one with `trk next ID`. Resume an interrupted session with `trk next ID --take-over`.
- Search with `trk ls "text"` or read several at once with `trk show 8 3 --json number,criteria`.
- Commit, then submit for review with `trk finish ID "change and verification" --met 1,2`. Mark only the numbered criteria you checked.
- For a missing decision or access, run `trk stuck ID "what is needed"` and stop work on it.
- Save progress with `trk note ID "what changed" --next "next step"`.
- Record an idea with `trk new "title" --description "why" --criterion "done when"`. Add `--parent ID` or `--blocked-by ID` as needed. Repeat `--criterion` for each point.
- Several issues take one call and one push: `trk set 8 3 --priority high` for the same change, `trk set-many -` for different ones, `trk create-many -` for new ones, `trk finish-many -` to hand over. `trk guide plans` shows the JSON.
