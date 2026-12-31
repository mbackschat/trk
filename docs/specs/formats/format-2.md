# Tracker format 2

**Previous format.** Introduced in `e9612d1`. The last default writer before `8b0c74d` is `src/rules/records.rs` of the revision before it, in the private history from before publication. Today's [format 3](../format.md) client recognizes this immediate predecessor for the [reviewed conversion](../trackers.md#classifying-an-existing-tracker).

## Logical records

| Path | Record and interpretation |
| --- | --- |
| `tracker` | JSON object. Integer `format` equals 2. Required `key` string, positive `next` integer, `states` array with `key`, `name`, `category` and `actor` strings, and `finish_state` equal to `review` or `merging`. The `labels` and `members` registries are arrays of names. Optional embedded `milestones` use a numeric `number`, `title`, optional `description` and a `closed` timestamp only when closed. A `moved_to` object closes the source. |
| `issues/N` | Same basic issue, relations, timestamps, history, comments, progress and runs as the [current issue record](../format.md#issue-record). The `id` is a string, typically a UUID, `imported-N` or a repair placeholder `repaired-N`. Numbers and references are numeric. Each issue has at most one parent. Labels are flat strings. No group, enforced decision journal or allocation policy. A `tracker_questions` extension is opaque. |

Format 2 has **no authoritative issued-number ranges**. Below the next counter, a missing issue may be an unused import number or a lost record. References and prior deletion evidence can contradict a claim that a number was unused. A field named `policy` is opaque even if it happens to contain an object that looks like current policy. Additional fields belong to their original record. Preserve them on unrelated changes.

## Physical layout and boundary

Git stores `tracker.json`. Issue 17 uses `issues/0000/17.md` and `issues/0000/17.json` when split, or one complete JSON object without the split marker. The remainder's `$markdown` array identifies fields inferred by parsing Markdown but absent in the original. Remove those inferences and overlay the remaining JSON. Check the original pairing. Mixing bodies and remainders can lose data. SQLite and the server store the logical JSON as whole records.

Before converting, account for every number below `next`, shared claims, landings, pending notes, interrupted replies and recovery state in every participating clone. Require explicit evidence for any unused ranges and preserve the original revision in a private backup. A pre-existing `policy` or `upgrades` extension cannot be overwritten by the mapping. A valid conversion changes tracker settings and adds the approval receipt. It leaves issue identities, old assignments, history and the counter unchanged. Conversion neither groups labels implicitly nor infers ownership.

See [the migration evidence](../../research/upgrade-safety.md) for controlled failure cases. Keep an older client away from a newer authoritative tracker even when some fields happen to be readable.
