# Tracker format 1

**Historical reference.** No direct migration to [format 3](../format.md). The [archive](README.md) records format history separately from support.

The logical `tracker` record had the integer `format: 1`, key, next number and state definitions. Issues used the logical path `issues/N` and numeric references. The number in the path is decimal. An issue body alone does not establish a version. The version belongs to the tracker.

The last writer (`src/rules/records.rs` before `e9612d1`, in the private history from before publication) shared the basic [format 2 records](format-2.md#logical-records). The tracker carried `finish_state`, label and member registries and optional embedded milestones and `moved_to`. At `30cfc0e` milestones and moves were absent. Preserve the actual fields in the snapshot. There was no landing reservation.

An issue had string `id`, numeric `number`, title and description, criteria, state, priority, assignee, flat labels, parent and batch membership, blocking and related numbers, duplicate and external links, progress, comments, runs, history and timestamps. The final writer also knew a milestone number. No allocation ranges or required group policy apply.

| Git writer | Representation of issue 17 |
| --- | --- |
| Before `88baad0` | `issues/0000/17.json` held the complete issue. The directory is the integer quotient of 17 divided by 100 padded to at least four digits. |
| From `88baad0` until `e9612d1` | A readable issue could use `issues/0000/17.md` plus a JSON remainder containing `$markdown`. A full JSON issue could still stand alone. The remainder depends on its companion. |

An earlier JSON-only reader could interpret the remainder as an entire issue, then lose the Markdown fields on its next write. This ambiguity motivated [format 2](format-2.md). Never infer that the JSON half of a split record is a full issue because it parses. Keep the complete original storage and matching reader together.

Evidence is in the private history from before publication: `src/storage/git.rs` before `88baad0` (`file_name`) and before `e9612d1` (`contents` and `record`), and the format change `e9612d1` in `src/rules/records.rs` and `src/rules/work.rs`. This reconstructs the distinction from the historical writers. It is not a new reader or a verified release chain.
