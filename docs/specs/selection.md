# Selecting work by label and milestone

`trk next` chooses the first eligible issue. Add a label selection to make that decision for a specialist in the same command that claims the work. [Readiness](issues.md#claiming) still applies. [Labels](issues.md#fields) classify the work. Assignees, permissions and verification are independent.

| Selection | With `trk ls --ready` or `trk next` |
| --- | --- |
| Omitted | Include all eligible work, including unlabeled issues. |
| `--label database,cli` | Require **all** listed labels. Repeating the flag adds requirements. |
| `--any-label database,cli` | Require **at least one** label from the list. Repeating the flag adds alternatives. |
| `--unlabeled` | Require an empty set of labels. |
| `--not label=security` | Leave out issues with this label, or with any label of a label group. Repeat it for more. **It lets through what nobody has classified.** If that is not safe, require a value: `--label Risk` with the name of a label group. |
| `--milestone M2` | Only issues of this milestone, by number or title. A title means what it means in the shared tracker when the claim is stored. The run keeps the number, so another title changes nothing. While it runs, removing the milestone cannot take its issues out of it. |
| `--project Checkout` | Only issues of this [project](projects.md), whatever their milestone. Not together with `--milestone`, which belongs to one project anyway. |

Combine them as needed: `--any-label database,cli --not label=security` takes work of either component that is not about security. Only `--unlabeled` stands alone. A label name is case-insensitive. A [label group](labels.md) matches any of its children. With multiple label groups, each label group is a separate condition. Excluding a label group finds what has none of its labels, so `trk ls --not label=Component` lists the work nobody has classified yet. An unknown name is refused and never means “missing”. Ignore surrounding spaces, order and duplicates. Reject an empty name or unknown label, even among alternatives. Extra labels are allowed when matching a list. A selection with no eligible work leaves the worker idle. It never falls back to unrestricted work.

## Discovery and claims

The listing is optional. For a database specialist, `trk ls --ready --label database --json name,title` can return `[{"name":"PAY-8","title":"Add index"}]`. Use `trk next --label database` for the working context in one call. A script requesting `trk next --label database --json name,state` receives `{"name":"PAY-8","state":"In Progress"}` or a `nothing_ready` explanation. A general worker uses `trk ls --ready` and `trk next` without flags. See the [executable example](../scripts.md#claim-specialist-work).

Apply the same selection to explicitly named issues and takeovers. Check it again at the actual write revision, alongside the member, dependencies and [priority order](issues.md#fields). An unavailable named issue is refused. No other claim is released or substituted. A [batch](batches.md#rules) and **each part the agent would receive** must match independently. Unplanned or completed parts do not add work. A mixed batch stays available to an unrestricted worker. A normal list without `--ready` filters individual issues, so it can also find a mismatching part.

## What happens after a claim

An interrupted request retains the original selection. A confirmed run stays bound to its issue. Changing the selection under the same run ID cannot redirect it. Retrying the same selection recovers the original claim even after a later label edit. A label change alone cannot release work while its worker might still be running. For interactive work the person or project chooses whether to continue or hand it back with `trk stuck`.

## A queue for each repository

One product can have several repositories and one tracker, with dependencies, milestones and search across all of them. Each repository then names the [view](finding.md#views) that describes its own work, in its entry for the tracker:

```toml
[trackers.shop]
key = "SHOP"
backend = "git"
remote = "issues"
queue = "web"

[views]
web = ["--label", "web"]
```

1. `trk next` takes only work of this queue, without an option that somebody could forget. Further options narrow it: both have to match. `--view` with another name replaces it, and `--view none` switches it off for one command. A view with an option that a claim does not have is refused.
2. **It is checked where the claim is stored**, for the parts of a batch too, so a label that changes in between counts. An issue outside the queue is refused by name, alone or among several, and the refusal names `--view none`. Afterwards a run is not bound to it: another label does not stop an agent, and what this clone has claimed it can take over again.
3. **Nothing waits unseen.** Without work in the queue, `trk next` says how much is ready outside it. A repository does not know what the others take. But if the label of the queue belongs to a [label group](labels.md) such as Repository, an issue without any label of the label group belongs to nobody. `trk next` counts these.
4. Reading shows everything, `trk ls --ready` too, because a blocker in `api` matters in `web`. `trk ls --ready --view web` shows the queue, and `trk ls --not label=Repository` what belongs to nobody. Only `--steps` says what `trk next` would take here.
5. `trk new` adds no label, because a view can be more than one, and a wrong one hides the work from the others. It says `not in the queue "web"`.

6. **A person can choose another one** for their checkout, for example that of their team in a repository that several teams share. `.trk/local.toml` then has an entry for the tracker with nothing but the queue. It wins over the one of the project. An entry with anything else is refused, because it would be another tracker under the same name.

   ```toml
   [trackers.shop]
   queue = "payments"
   ```

An issue that needs several repositories stays one issue. It carries the label of each queue, is ready in all of them and is claimed once, and the session works on it [from each repository](storage.md#several-repositories-on-one-computer). Split it only if different people or agents are to do the parts. The queue belongs to the entry of one tracker, moves with it, and does not count for others in the same configuration. The [guide](../multiple-trackers.md#one-product-in-several-repositories) shows the setup.

## Checks

| Check | Observable result |
| --- | --- |
| MR-01 | Of two repositories with one tracker, each claims only its own queue, also with further options and after a label has changed between selection and claim. Another tracker of the same configuration is not affected. |
| MR-02 | A dependency between the queues holds for claims in both repositories. Ready work that no repository takes is named, never silently left. |
| MR-06 | An entry of a person with only a queue replaces the queue of the project in that checkout, also after a move of the tracker, and changes nothing for others. Any other partial entry is refused. |
| MR-07 | A session claims an issue in one repository and notes, meets points, asks and finishes it from two others with the same tracker, also after an interrupted command. Another session is refused there as in the first, and can take over. |
| MR-08 | Repositories that worked alone join without losing a claim or a note, also when several commands run at once, and a refusal names the one that still waits. Another tracker with the same key, a copy of the file, a relative address in another place or a changed address shares nothing. Whoever leaves takes nothing from the others, and a tracker that moves takes all along. `trk use` names those that share the tracker with their queues, and says nothing about a repository alone. |
| MR-09 | `trk commits`, the page of an issue and the screen show its commits in all repositories of this computer that share the tracker, each once and with its repository, also with several clones of one project. A repository alone gets the same replies with the same Git processes as before. |
| MR-10 | An issue with the labels of two queues is ready in both repositories and claimed once. |
| MR-05 | Without a queue, replies, calls and Git processes are the same as before. |
| SC-01 | Required, alternative and empty label sets agree between readiness and claiming. Keep priority order, extra labels, case-insensitive names and a clear no-match result. Reject `--unlabeled` with other conditions, empty strings and unknown names. |
| SC-02 | Direct claims and takeovers require a match. Keep the existing holder on mismatch. Apply selection to every planned part of a batch. Preserve unrestricted and ordinary list behavior. |
| SC-03 | A label change between selection and publication forces a fresh decision. Two competing specialists cannot claim the same issue. Never claim outside the request. |
| SC-04 | A lost reply and equivalent retry recover one run. Distinct scopes are distinct intents. A supplied run ID remains bound to its original selection and issue after label changes. Retain all earlier unscoped keys. |
| SC-06 | Conditions that are combined select the same work in lists, readiness and claims, also under a new name of a label or label group. An issue with two of the labels is listed once. A missing label group differs from an unknown one, an excluded part keeps the whole batch out, and only one of two claimants gets the work. |
