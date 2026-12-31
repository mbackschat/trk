# Components, responsibility and questions

Discussion notes from 2026-12-28. The [product boundaries](../PRODUCT.md#name-and-boundaries) stand. **Low priority** — Groma support or a comparable standalone trk architecture tool is outside trk. trk should not require an architecture map.

**Scope decision.** The owner accepted the recommendations for the backlog, with High before Medium and Low. The examples below illustrate design choices for later discussion. The tracker holds current priorities, criteria and state. No example changes the [trk specifications](../specs/README.md).

## Recommendations and tracker references

The priority column records the 2026-12-28 discussion. The references identify the associated issues without prescribing an implementation order within a priority. The [claim rules](../specs/issues.md#claiming) order eligible work by priority, creation time and issue number. Backlog entries are ineligible until planned. A blocked High issue does not hold up unrelated eligible Medium work.

| Priority | Issue | Recommendation and reason |
| --- | --- | --- |
| High | TRK-55 | Group labels so projects can validate classifications and selection limits without a field for each category. |
| High | TRK-56 | Check a worker's requested selection in the same operation as claiming, including after a retry. |
| High | TRK-57 | Show dependency impact and explain why work cannot start. Preserve automatic claim order. |
| High | TRK-58 | Track advisory and blocking questions individually so partial feedback can coexist with progress. |
| Delivered | TRK-43 | [Attachments](../specs/issues.md#attachments) keep [evidence on the issue](#persistent-issue-attachments), and task text can cite a specific file. |
| Delivered | TRK-62 | [Lead, assignee and run](../specs/issues.md#who-answers-and-who-works) distinguish enduring responsibility, an intended worker and the active claim. |
| Medium | TRK-63 | Combine filters and reuse project-defined views for common searches and scoped selection. |
| Low | TRK-65 | Evaluate Groma integration and an independent architecture tool. |
| Low | TRK-66 | Aggregate release progress across repositories while each repository remains responsible for its own tasks and claims. |
| Low | TRK-67 | Keep routing, escalation and review policy in the project workflow. |

## Persistent issue attachments

On 2026-12-28 the owner identified a case where a link alone is insufficient. A developer investigating a bug on another machine needs the original diagnosis and screenshots, even if the reporter's temporary files are gone. TRK-43 now covers that case. Its first two criteria still own links and duplicate transfers.

| Evidence | Implication for trk |
| --- | --- |
| [Linear attachments](https://linear.app/developers/attachments) identify an external resource by issue and URL. Repeating that pair updates the existing attachment. The API also supports metadata. | Preserve link identity. A filename alone cannot identify a file when two screenshots share the name. |
| [Linear file uploads](https://linear.app/developers/how-to-upload-a-file-to-linear) put bytes in private storage and support Markdown references in descriptions and comments. | Keep bytes available across authorized clones. [Storage and retention](git-placement.md#keeping-attachments-out-of-ordinary-clones) are open design questions. A removed link cannot recall an existing copy. |

**trk proposal.** Show compact attachment metadata with stable references. Keep the original filename, media type, byte size, contributor and time available. For example, `Compare [before saving](attachment:att-1) with [the error](attachment:att-2)` could distinguish two files named `screen.png`. The syntax is illustrative. A rename or removal must never redirect an old reference to another file. Reading an issue should neither load file contents into the model nor grant execution or transfer permission.

**Checks for the design.** Submit a diagnosis, trace and screenshots together and cite the selected files in the same submission. Compare that journey with a manual handoff, including lost replies, a fresh clone and one missing file. Return references immediately and fetch only requested content. Actual savings are unmeasured.

### When an issue becomes a duplicate

A MEDIUM review and a separate primary-source check on 2026-12-29 looked at Linear's public description of merging duplicates. No live workspace or external document was opened.

| Operation | Verified Linear behavior | Implication for trk |
| --- | --- | --- |
| Attach a URL | The [guide](https://linear.app/developers/attachments) and [creation input](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L1739-L1786) use issue plus URL. Supplying the same pair updates one attachment. A linked comment is only created on insertion. [Updating by ID](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L1872-L1892) preserves omitted options, replaces supplied metadata and cannot change the URL or issue. | Confirm the same stable reference on update and replay. The same URL on a different issue is independent. URL normalization and the rights of an unrelated integration to overwrite metadata remain unverified. |
| Find and attribute a resource | [Lookup by URL](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L32750-L32817) can return several accessible matches. Linear keeps [source and previous issue](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L1612-L1663) separately from a display credit. The [application permission](https://linear.app/developers/oauth-2-0-authentication#redirect-user-access-requests-to-linear) and the displayed name can differ. | Preserve source, contributor and original issue. A URL's domain and a display name cannot establish write authorization. |
| Mark a duplicate | The [issue guide](https://linear.app/docs/issue-property#duplicate) and [May release](https://linear.app/changelog/2026-05-21-project-slack-channels#issue-duplicates) describe a dedicated status and transferring attachments, customer requests and synchronized Slack threads to the original. [Former attachments](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L13516-L13531) track moves. [Relation changes](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L21329-L21363) require access to both issues and the relevant merge permissions. | Record provenance for each transfer. Keep the same identity and avoid a second transfer on replay. Reject an unresolved URL collision without overwriting either record. |
| Undo and visibility | [Removing the relation](https://linear.app/changelog/2026-06-18-agent-assisted-project-updates#:~:text=When%20you%20remove%20a%20duplicate%20relation) restores the former status. The SDK mentions returning customer requests when applicable. [Native documents](https://linear.app/docs/documents#sharing-documents-internally) have distinct sharing rules. [Moving one](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L19769-L19781) can affect visibility. [Direct upload URLs](https://linear.app/docs/private-teams#visibility) can remain accessible at workspace scope. | **Open** in Linear's public contract here are generic attachment restoration, intervening edits, removal and reuse, inline references, visibility across team boundaries and native document moves. trk must preserve later edits and independent links, avoid resurrecting removed files and leave external document access alone. |

An offline oracle should mark A as a duplicate of B, update the transferred evidence on B, add independent evidence on B and reverse the relation. Verify the transferred identity, latest metadata, later additions and original destination independently. Exercise an existing URL on both issues, removal followed by reuse and a lost reply. A complete earlier trk baseline is unavailable. Target one command per mutation or recovery, no per-file reads and no payload transfer for metadata-only changes. Measure the complete journey including retries, visible bytes and elapsed time with Git separated.

## What should a component mean?

Consider a task to expose a new database field through the CLI. A database team could own delivery, a CLI specialist could review the interface, and one coding agent could implement the change. These are separate questions.

| Question | Example | Where the answer could live |
| --- | --- | --- |
| Which areas should find the task? | Database and CLI | Tracker labels such as `component:database` and `component:cli` |
| What does the design affect? | A schema element and an export flow, even before code exists | Optional project-scoped references resolved by an architecture tool |
| Who is responsible? | Database team, with CLI review | Project ownership rules and an explicit choice when rules overlap |
| Who may start the work? | One eligible worker | The project's rules select candidates. The tracker grants the [exclusive claim](../specs/issues.md#claiming). |
| What actually changed? | The diff includes an unexpected web serializer | Evidence from version control, compared with intended scope |

**Recommendation.** Flat labels support discovery today. Prefer general label groups for validation and selection limits before introducing a dedicated components field. A reference becomes useful when an agent needs to look up an actual element or flow. Avoid requiring people to maintain the same component list in two fields.

| Example group | Values | Selection |
| --- | --- | --- |
| Component | database, cli, web-app, api | Multiple |
| Type | feature, bug, refactoring, documentation | Single |
| Risk | low, medium, high | Single |
| Expertise | rust, sql, frontend, security | Multiple |
| Team | platform, backend, frontend | Single if the project wants one lead |

For the export change, a project might require database integration tests, CLI documentation and an extra reviewer for high risk. The tracker validates the classification. The project interprets it. If the task is unclassified or two leads match, the project chooses a general queue or requests a decision. A general worker taking specialist work should be an explicit policy.

If two teams can deliver independently, ordinary sub-issues give each a claim and a handover. A [batch](../specs/batches.md#rules) gives one worker all planned parts. For a single cross-cutting change, the project needs a rule for choosing a lead or asking a person. An assignee alone cannot express lasting ownership because releasing a claim clears it.

### Label behavior and compatibility

On 2026-12-29 a MEDIUM reading compared the current public [issue label guide](https://linear.app/docs/issue-property#issue-labels), [subteams](https://linear.app/docs/sub-teams), [custom views](https://linear.app/docs/custom-views#label-views) and GraphQL contract. The author checked the relevant operations in the pinned [SDK schema](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql), blob `430960cee9dd5bbce0345bd5e974b8dc235d4d76`. Links here use physical file lines. The public sources describe product behavior. No live Linear workspace or data was used.

| Operation | Evidence and limits |
| --- | --- |
| Define and assign | The [label guide](https://linear.app/docs/issue-property#issue-labels) permits one level and 250 children. A new group defaults to single choice. Grouping existing values defaults to multiple choices. Only children attach. The [create input](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L15009-L15012) restricts labels to the issue’s team, limits a single-choice group to one and gives explicit choices precedence over template defaults. |
| Change a selection | [Issue update](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L18218-L18297) separates a replacement list from additions and removals. An empty replacement clears the set. [Bulk update](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L21500-L21512) uses one patch for up to 50 distinct issues in a transaction. The schema leaves competing editor choices and an additive same-group conflict open. trk specifies [both](../specs/labels.md). |
| Find assigned work | [Label views](https://linear.app/docs/issue-property#label-filtering-and-views) distinguish workspace and team scope. A group can select work through its children. The relationship is explicit on the [label object](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L16005-L16124). Multi-select reporting can have overlapping buckets. Summing bucket counts would overcount some issues. |
| Keep references meaningful | The [label UUID](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L16055-L16074) remains stable when a label is renamed or moved. [Archive](https://linear.app/docs/issue-property#archive-labels) preserves assignments and historical filtering. The [lifecycle mutations](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L21754-L21808) cover retirement, restoration, deletion including inherited copies and same-name replacement. An [event](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L15498-L15505) can keep the original ID even if the corresponding object can no longer be fetched. |
| Evidence limits | Public documentation leaves conflicts during a merge, cross-scope moves, saved selection rewrites and undo across subsequent assignments open. trk requires an explicit treatment of those cases. A project vocabulary confers no authority to claim, own or delegate an issue. |

A second MEDIUM reading found that trk’s [label filtering](../../src/cli/issues.rs) used a literal name before pagination. [Statistics](../../src/cli/stats.rs) grouped by the stored strings and [history](../../src/rules/work.rs) saved before and after arrays. A change to settings alone refreshed the [milestone projection](../../src/cli/folder.rs), leaving issue files untouched. An import could create flat names. These are distinct checks for a change to label identity.

### Where an exclusive label can be lost

On 2026-12-29 a MEDIUM reading and an independent trace of the [edit rules](../../src/rules/people.rs), [draft merge](../../src/cli/document.rs), [command retry](../../src/tracker.rs), [attempt file](../../src/tracker/attempt.rs), [plan](../../src/rules/bulk.rs) and [import](../../src/rules/import.rs) identified three boundaries. This was source inspection. The [group contract](../specs/labels.md) defines trk's concurrency choices where Linear's public behavior is unclear.

| Starting point | Failure if only the final count is checked | Required observation |
| --- | --- | --- |
| Two writers see Risk Low and choose different siblings. | The retry runs on the winner's revision. Replacing whichever sibling is present would overwrite the winner. Remembering only the backend revision cannot recover the old choice portably after restart. | Compare the attempted change to its initial choice in each touched single-choice group. Refuse all of a conflicting multi-issue change. Preserve unrelated additions. Check publication evidence before reapplying a lost request. |
| Two interactive editors see Low. One chooses High while the other clears Low. | Merging individual strings into a reopened draft silently drops the clear. Changing Low to Medium instead leaves two siblings. | Keep an explicit disagreement for the group, with the current choice and the proposed change. Merge unrelated free labels and multiple choices. Never replace the draft's base until the disagreement is visible. |
| A plan or import introduces several values. | Import builds records outside the usual edit path. Stopping at the first invalid row also loses the value of a full diagnosis. | Apply one rule to all entry points. Report invalid plan rows together. Preserve replay of an already accepted plan after a later edit. |

### References that outlive a label spelling

A MEDIUM source review on 2026-12-29 and follow-up checks of the [group implementation](../../src/rules/labels.rs) found the following failure cases. These are deductions from the implementation before lifecycle changes. The [public contract](#label-behavior-and-compatibility) establishes stable identity and historical filtering. It leaves local recovery and conflicted merges to trk.

| Case | Consequence for trk |
| --- | --- |
| A [saved edit](../../src/cli/document.rs) clears Low while another writer renames it to Mild. A string comparison treats Mild as an independent addition. | Keep the assignment key stable. Compare identities in drafts and contested edits, including clears. Rewriting all issues would also create [false assignment events](../../src/rules/work.rs) and misleading modification times on closed work. |
| A client loses the reply to a scoped [claim](../../src/cli/intent.rs), then the label changes name before the retry. | Keep the original argument resolvable. A new spelling cannot stand in for the original request when retrying it. Recover the exact prior arguments before starting new work. |
| Merging A into B could silently turn [ALL(A,B)](../../src/rules/selection.rs) into B or expand ANY(A,C). A pending removal of A must not remove an independent B. | A retired name must never redirect into a different identity. Report destination, group and unlabelled membership changes in the preview. Require review of affected scopes. A client cannot enumerate external scripts. |
| An [import](../../src/rules/import.rs) registers unknown names. A [plan](../../src/rules/bulk.rs) or a [removal advisory](../../src/rules/people.rs) also looks up names. | Reserve former spellings and enforce one lookup rule on these paths. A spelling reused for a different identity could reactivate an old selection. |
| A names-only change leaves raw [statistics](../../src/cli/stats.rs), [JSON](../../src/cli/show.rs) and [generated Markdown](../../src/cli/folder.rs) out of date. | Render current display names from the vocabulary. Refresh affected projections even if the assigned key is unchanged. Preserve existing historical arrays. |
| A free A merged into single-choice Risk High would replace Low. Two issues can also trade assignments between preview and confirmation while the count stays unchanged. | Report conflicts instead of making a choice. Bind destructive decisions to one revision and requested change. Track the result for replay. Use the [required policy](../../src/rules/allocation.rs) so an older writer cannot bypass retirement. |

### Changing an exclusive label

On 2026-12-29, each disposable local Git project started with `Low, cli, database` on PAY-1. The caller knew every possible risk but had to confirm the final assignment. The flat workflow set High, explicitly removed Low and Medium, and read the resulting labels. Bundling those commands in one shell request saved an agent call. In the grouped fixture, `trk set 1 --label High` both stored and confirmed the choice. Each path made one push. The setup and independent after-state assertion are excluded. [BU-26](../specs/budgets.md) bounds creation, discovery, conflicting edits, correction and replay on synthetic tasks.

| Workflow | Agent calls / Tracker invocations | Command + reply bytes | Estimated command + reply tokens | Elapsed including Git | Git time |
| --- | --- | --- | --- | --- | --- |
| Flat, two calls | 2 / 2 | 77 + 92 | 22 + 27 | 405 ms | 109 ms |
| Flat, one shell request | 1 / 2 | 81 + 92 | 24 + 27 | 437 ms | 114 ms |
| Single-choice group | 1 / 1 | 22 + 45 | 7 + 14 | 300 ms | 88 ms |

Single observations of a debug build on a local bare remote. These are offline `o200k_base` estimates for visible arguments and replies. They exclude provider framing, context, reasoning and setup. The owner defines a group once. The figures do not prove net savings on the first assignment or provider savings.

A separate compatibility probe used the installed release from `6821878` and the grouped candidate. The earlier client read the three flat labels. After grouping Risk, its edit, create, repair and compact attempts all refused with 112-byte explanations. The tip stayed identical through each attempt. Elapsed times were 228, 228, 351 and 193 ms respectively, including 35, 31, 60 and 30 ms of Git. The new reader still found Low and both components. No project conversion took place.

The [tests](../../tests/suite/labels.rs) use separate client caches on the loopback server for stale views. The SQLite desks share one local copy, so those desks alone cannot prove a stale first decision. A command compares the view it first evaluated, an editor the draft it opened. A later independent command in an already refreshed clone has no implicit link to a prior `show`. Both changes in mode can alter the meaning of an edit. A pending additive edit cannot silently remove a sibling after tightening and an implicit replacement cannot silently accumulate siblings after relaxing. The first snapshot also anchors a no-op before an interrupted retry. A lost definition reply followed by a JSON retry returns the current vocabulary and leaves newer changes intact.

### Recovering a conflicting label edit

On 2026-12-29 a HIGH review identified five failure sequences. MEDIUM supplied the [post-publication interruption](../../tests/suite/edit.rs) and [cold Git target](../../tests/suite/label_race.rs) fixtures. The remaining [offline cases](../../tests/suite/labels.rs) cover drafts, closed pipes and plan corrections. The author reproduced all five and tested two adjacent cases. The original implementation could turn a failed write of merged draft text into a clear of every label. A separate cache miss captured no comparison point for the newly discovered task. In a real local Git collision the client then replaced High with Medium. Preserve the earliest known assignment of each target. Confirm a refusal only when delivered and keep an uncertain attempt.

| Journey | Earlier outcome | Verified outcome |
| --- | --- | --- |
| A person submits High, loses the reply and another writer restores Low | Reopening rebased the draft, changed its request identity and stored High again. The earlier reply took 428 ms including 147 ms in Git. | One retry verified the receipt before opening an editor. The original history and Low survived. The reply used 95 bytes and took 197 ms including 36 ms in Git. An unsubmitted draft still opens for review. A different member cannot submit another person's saved draft. |
| A plan row has incompatible Risk and Layer choices | Fixing the reported group on each attempt required three submissions. The calls took 784 ms including 274 ms in Git. | Both groups appeared together. Two submissions took 494 ms including 126 ms in Git. Combined command and standard output size fell from 293 to 230 bytes. |

The observations used separate disposable bare Git repositories, the earlier release at `9ac9dcf` and the debug candidate. On the plan path, one tool call per submission would give three versus two calls. An offline `o200k_base` estimate for those commands and standard output was 71 versus 57 tokens. The estimate excludes creating and correcting the plan, duplicate diagnostics on separate error streams, tool framing, model context and verification. Hosted latency and provider savings remain open.

A second HIGH review of `7e3d6f4` found four gaps. The [editor fixtures](../../tests/suite/edit.rs) supplied by MEDIUM and the [restart fixtures](../../tests/suite/labels.rs) reproduced all four. An expired marker could disappear under an unrelated command. A new group mode could prevent receipt lookup. A disconnected Git retry launched the editor twice. A negative lookup after a stale proposal failed to rule out a later proposal that still had the current revision. Preserve submitted work across these cases, defer unrelated expiry while a draft could own a marker and require a current read. The simulated late acceptance uses the same command identity on a later revision. It proves the ordering independently of network timing.

Two more cases were checked on 2026-12-29 with a disposable bare Git remote. Times cover complete CLI invocations. Git elapsed time is included in each total. Setup, the independent checks and duplicate diagnostics on the error stream are excluded. As above, token counts estimate just the arguments and standard output using `o200k_base`.

| Interruption or conflict | Earlier release at `7e3d6f4` | Corrected behavior |
| --- | --- | --- |
| The original comparison was missing from an interrupted replacement of two issues | Overwrote High without warning in 493 ms including 133 ms in Git. That gives no correct baseline. | Warn with both assignments and wait for an explicit repeat. Two invocations, 169 reply bytes, about 68 tokens, 580 ms including 131 ms in Git. |
| Two simultaneous changes of Risk and Layer on two issues | Named one of four disputes before a repeat would accept them all. Two invocations, 139 reply bytes, about 64 tokens, 705 ms including 170 ms in Git. | Identify all four in the same refusal and state the remedy once. Two invocations, 192 reply bytes, about 80 tokens, 701 ms including 169 ms in Git. |

Both corrected journeys require a decision between the calls. With one invocation per tool attempt they need two attempts. A third call to inspect the other issues is avoidable. Repeating the remedy for each row cost 241 reply bytes in the first version of the second fixture. [BU-26](../specs/budgets.md) now reserves 200 bytes for that complete response and correction. Provider usage and hosted timings remain unmeasured.

### Scope during a claim

On 2026-12-29 a MEDIUM reading and an independent check distinguished interactive filters from the rule for dispatch. These are published contracts. No live Linear sessions were run.

| Evidence | Decision for trk |
| --- | --- |
| [Linear filters](https://linear.app/docs/filters#build-with-operators) offer both any and all for labels. In the [pinned collection filter](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L16161-L16235), requiring several labels uses a separate match for each label. Applying a predicate to every assigned label has different semantics. | For a specialist, every requested label must be present. Extra labels are fine. Listing and claiming must agree. An unknown label needs an actionable error. An empty result cannot expand the search. |
| [Linear delegation](https://linear.app/docs/assigning-issues#delegating-to-agents) keeps the assignee responsible and makes the delegate independently filterable. The [stop signal](https://linear.app/developers/agent-signals#stop) is explicit. The guides do not establish the fate of a live session on label removal. | Keep eligibility separate from ownership. A narrower request cannot redirect an existing claim. |

The [earlier probe](#what-worked-in-disposable-trackers) needed a list followed by a claim. A label could change between them. The current [selection contract](../specs/selection.md) applies the label predicate inside the decision on each revision. Two MEDIUM-authored [contention cases](../../tests/suite/contract.rs) force a new decision on Git, SQLite and the local server. A relabeled task stays unclaimed and the specialist gets the next eligible match. With one matching task and two overlapping requests there is one winner. The losing request returns idle in the same invocation, even with other work available.

### Specialist from claim to handover

A 2026-12-29 debug-client probe on disposable local Git remotes offered an urgent CLI issue and a High database issue. Each path took the database issue with description and criterion, then handed it over with the point marked. Each made two publications. Count one tool request for a shell script bundling the lookup and claim, and include the script in the input. The [offline encoding estimate](bulk-creation.md#installed-client-and-token-estimates) covers command and reply text only.

| Approach | Shell calls | Invocations | Input bytes | Reply bytes | Input tokens | Reply tokens | Wall ms | Git ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| List, claim by ID, finish | 3 | 3 | 90 | 125 | 27 | 40 | 611 | 172 |
| Bundle list and claim with `jq`, finish | 2 | 3 | 130 | 106 | 43 | 31 | 709 | 176 |
| `trk next --label database`, finish | 2 | 2 | 58 | 106 | 17 | 31 | 603 | 162 |

The matching claim took 338 ms including 82 ms in Git. The same selection with no eligible work returned 62 JSON bytes in 219 ms including 40 ms in Git and made no publication. These single observations demonstrate fewer invocations and a shorter exchange. Actual provider tokens, repeated context and cache effects remain open. No real agents were invoked.

## What worked in disposable trackers

I created Schema (database and CLI), Client (CLI, blocked by Schema) and Web (web app) in isolated Backlog.md 2.1.1 and `trk` projects. Only the trk fixture gave Web high priority, to make the difference between listing and claiming visible. No real project issues were used in the test.

| Probe | Result |
| --- | --- |
| `trk ls --ready --label database` and separately `--label cli` | Both returned only Schema. Client stayed blocked. |
| `trk next` after the filtered lists | Claimed Web. The list filter did not constrain the claim. |
| `backlog task list --ready --labels database,cli --plain` | Returned Schema. The task also appeared in `--needs-feedback` with one of two questions unanswered. |
| `backlog task flow --plain` | Recommended Schema and showed that it would unblock Client. |
| `backlog task view TASK-1 --plain` | Showed the planned reference `schema` separately from the reported modified file `src/db.rs`. |

The current [CLI](../../src/cli/issues.rs) accepts one label filter for a list. A worker can select an ID and use `trk next ID`, which rechecks normal eligibility. If someone removes the label between those calls, the claim can still succeed. This matters only if the team needs a guarantee about scope.

**Decision.** A [label selection](../specs/selection.md) is part of claiming, including explicit IDs and planned batch parts. Unclassified issues are available to unrestricted workers and to those explicitly asking for unlabeled work. A worker with no match stays idle. A label grants no permissions.

## Examples for Tracker

**Selections.** The proposed `trk next --label component:database` would ask for the highest-priority eligible matching task. Another example is a named `backend-ready` selection for ready work in either database or API, excluding security-sensitive tasks. Other useful views include reviews assigned to me, or completed CLI tasks in M2. Start with inclusion, exclusion and common combinations from [Linear filters](https://linear.app/docs/filters). Defer a general query language. Invalid saved criteria should never silently widen a selection.

**Dependency impact.** Suppose Schema blocks Repository and Migration, and Repository blocks API and CLI. Schema has two direct dependents and four distinct downstream tasks. If Migration also waits for Security Review, closing Schema could immediately unlock only Repository. A database-only view still needs to explain the security blocker. Keep the impact explanation on demand. A project could use it to choose work later without changing the tracker's default order.

**Feedback.** An agent can start a migration while awaiting advice on CLI formatting. A separate compatibility decision may prevent a safe migration. Answering the formatting question must leave the compatibility blocker intact. Keep individual answers and a cross-task queue. [Backlog.md decisions](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#decisions) illustrate promoting an answer with lasting significance. In trk the decision belongs with the code and can link back to its question. A messaging tool could deliver a notification independently. The tracker retains the answer.

## Priority and parent defaults

Checked 2026-12-28 for TRK-71 and TRK-103. Linear's [filter API](https://linear.app/developers/filtering) warns that a numeric upper bound of 2 also matches issues with no priority. Its [schema](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L14632-L14638) assigns zero to unset, then 1 to 4 from Urgent to Low. trk uses exact values, so `--priority urgent,high` excludes unset work. [Advanced filters](https://linear.app/docs/filters) support nested expressions. A simple union within priority and intersection with the remaining filters covers the immediate need without requiring a query language.

Linear's [new sub-issues](https://linear.app/docs/parent-and-sub-issues) start with their parent's priority, team and project. A cycle depends on state. Labels stay independent. trk copies an omitted priority when creating a child and retains its own open-milestone rule. It has no equivalent team or cycle default here. Explicit none, existing batch members and reparenting are distinct from omitted values at creation. Recompute the defaults if the parent changes before publication. The sources establish behavior in Linear's editor. No live mutation or service-side inheritance experiment was performed.

## Milestone counts and dependency effects

Checked 2026-12-28 for TRK-54 and TRK-57 against public documentation and the pinned SDK. No live workspace was queried.

| Question | Linear behavior | trk decision |
| --- | --- | --- |
| What does progress measure? | [Milestones](https://linear.app/docs/project-milestones) belong to projects. The [calculation](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L29647-L29665) credits completed work fully and started work at a quarter of its estimate. Without any estimated effort, it uses issue counts. It excludes triage, canceled and duplicate issues, returns zero for an empty set and caps progress at 99.9% if unfinished work has zero weight. Status considers completion, date and order. | Keep the exact fraction of completed, countable issues and show explicit closure. Review can still lead to rework. Show an empty milestone as 0/0. |
| How can totals be reconciled? | [Insights](https://linear.app/docs/insights) can group issue counts by status. [Issue properties](https://linear.app/docs/issue-property) distinguish review, cancellation and duplication. | Count each stored issue once under its configured state, including unmilestoned work and batch wrappers. Milestone progress excludes wrappers and dropped work. Calculate readiness for the current member using the same rules as claim. |
| What would a completed task unlock? | The [issue sidebar](https://linear.app/docs/issue-property#blocked-and-blocking) shows direct blocking relationships. A resolved blocker moves under related work. The [schema](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L16290-L16317) exposes edges in both directions. These sources leave cycle acceptance and automatic dispatch unproven. | Keep declared open dependencies separate from eligibility. Compare the ready set before and after a hypothetical move to Done, including the state changes to batch parts. Review, Merging and releasing a claim leave the work open. A shared descendant counts once. |

## Changing requirements during a run

Checked 2026-12-28 for TRK-87 and TRK-58. The public [Linear mutation](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L21970-L21982) takes an issue identifier and an [update input](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L18220-L18349). The input has a destination state and no expected source state, revision or timestamp. [Batch update](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L21502-L21512) uses the same patch. [Webhooks](https://linear.app/developers/webhooks) can report the previous values of changed fields. A notification can trigger a read but cannot make a later state transition conditional. We checked the public contract without a live mutation.

[Resolving a thread](https://linear.app/docs/comment-on-issues#resolve-threads) acts on its root and can select a particular reply. [Reopening it](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L19832-L19854) clears the resolution metadata. Linear advises agents to rely on [recorded activities](https://linear.app/developers/agent-best-practices#agent-activities) when later edits to comments matter. Even a [choice prompt](https://linear.app/developers/agent-signals#select) can be dismissed by a free-text answer. trk treats comments as advisory. An explicit decision needs a stable identifier and an authorized transition. TRK-58 covers the difference between answering a question and resolving a blocker.

trk enforces this in the [Tracker transaction](../specs/storage.md#running-a-command). Only that final transition can be atomic with respect to the issue. Changes arriving later remain available to the reviewer.

## Questions, answers and handover

A MEDIUM comparison and direct primary-source checks on 2026-12-29 support keeping actionable questions on the issue. No live workspace was used.

- A [Linear comment thread](https://linear.app/docs/comment-on-issues#resolve-threads) can be resolved at its root or with a chosen reply. The [schema](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L2767-L2817) keeps the root identity, resolution time, resolver and optional reply. Its [comment filter](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L3057-L3129) exposes the parent but has no resolution-status field.
- An [agent prompt](https://linear.app/developers/agent-interaction) may answer a question or begin a follow-up. A [selection](https://linear.app/developers/agent-signals#select) permits a free-text reply. Linear recommends [recorded activities](https://linear.app/developers/agent-best-practices#agent-activities) to reconstruct a session because comments can be edited. [Workbench](https://linear.app/docs/workbench) points the user to the conversation needing input. Linear describes [blocking](https://linear.app/docs/issue-property#blocked-and-blocking) separately as a relation between issues.
- The sources leave per-question enforcement, cross-issue queues and reply replay across a replacement session open. TRK-58 needs independently identifiable questions and answers. Closing one cannot settle another. An advisory question alone leaves the work eligible. A relevant decision delivered before handover must reach the worker. Keep the answering person and the history even when work moves to another session.

Compare against [BU-06](../specs/budgets.md). A single pending lookup should cover two blockers and one advisory question among long discussions, with one call per answer and reclaim plus finish in two worker calls. A racing answer needs an actionable refusal and one corrected handover. Include lost responses and bound reply bytes separately from elapsed time. Provider token savings are open.

### When an answer arrives during work

On 2026-12-29 a MEDIUM reading followed the [answer command](../../src/rules/people.rs), [claims and handover](../../src/rules/agent.rs) and [delivery evidence](../../src/tracker/pending.rs). The author checked those paths. The following are design constraints drawn from code. The comparison used no live workers.

| Earlier behavior | Failure to prevent |
| --- | --- |
| An issue-wide answer refuses an active claim and otherwise moves an open issue to Todo. | Answering an advisory question must work during the claim. Resolving blocker A cannot resolve B or undo a different reason for stopping. Eligibility and delivery need separate checks. |
| A [stuck part](../specs/batches.md) leaves the batch with its dependents. An attached part in a person-owned state can disappear from the unfinished list. | Preserve explicit detachment and dependencies on a blocking request. Check decisions on a reviewed part even when the final command names only the parent. |
| News about comments can follow the handover write. An earlier client can preserve an extension while ignoring its meaning. | Validate unseen answers before applying any marks and again on stale retries. Bind each question and the exact latest answer and version to verification. Enforce the rule through the [required policy](../specs/storage.md#upgrades-across-clients). A worker must not be able to answer its own blocker. |
| A [receipt](../../src/tracker/pending.rs) can record the last hop to a worker. An internal check can acknowledge a correction before the worker has seen it. | Test a closed pipe, omitted fields, partial batch summaries and interruption before reconsideration. Ensure the next worker receives the exact decision before submitting again. A new read alone cannot validate a proposal prepared against different requirements. |

### Question delivery checks

trk uses [numbered questions](../specs/issues.md#questions-and-decisions) independent of open discussion. A request can collect advice or stop work. The queue spans the tracker, including open requests on closed work. A claim presents decisions together with the task. Questions alone do not add a lookup to a handover. Corrections can include changed issue text, checklist order and one or more answers in a single refusal.

On 2026-12-29 a synthetic comparison on macOS used one debug CLI process per invocation on a local bare Git remote. Two issues had three questions. Another had a 2,700-byte unrelated comment. Each row is one observation. Individual invocations ranged from 84 to 381 ms. An earlier build gave 67 ms for the queue and 671 ms for claim and handover. Elapsed time sums launch through exit per invocation, excluding fixture setup and time between invocations. Git is the sum of top-level Git process times within that total. The [offline estimate](../specs/budgets.md#proving-savings) uses o200k_base on space-joined arguments including `trk` and visible replies. It excludes quoting, wrappers and model context. No provider usage or real agent tool calls were measured.

| Journey | Invocations | Argument + reply bytes | Estimated tokens | Elapsed incl. Git | Git |
| --- | ---: | ---: | ---: | ---: | ---: |
| Record three ordinary comments on the earlier release | 3 | 87 + 60 | 42 | 971 ms | 308 ms |
| Read all comments for three already known IDs on that release | 1 | 37 + 3069 | 761 | 84 ms | 4 ms |
| Ask two blockers and one advisory question | 3 | 67 + 85 | 51 | 984 ms | 281 ms |
| Find every pending question | 1 | 13 + 120 | 44 | 85 ms | 3 ms |
| Answer both blockers | 2 | 60 + 65 | 43 | 639 ms | 187 ms |
| Claim and hand over with both decisions | 2 | 31 + 151 | 68 | 695 ms | 185 ms |
| Claim, receive an intervening decision in the refusal, correct the handover | 3 | 51 + 185 | 74 | 926 ms | 235 ms |
| The other person's intervening answer | 1 | 37 + 34 | 22 | 320 ms | 88 ms |
| Stop a claim with a blocking question, carrying a pending note | 1 | 29 + 32 | 18 | 303 ms | 99 ms |

The earlier client needed the issue numbers and returned every comment, leaving interpretation to the reader. It could neither discover pending questions nor enforce a decision. For this fixture the three explicit requests cost nine more estimated tokens than ordinary comments. The queue needed 44 estimated tokens against 761 for reading the same three known issues' comments. The size of unrelated discussion determines that difference. An ordinary claim and handover still take two invocations. A racing answer costs one extra corrected submission and no lookup. Offline [BU-30](../specs/budgets.md) bounds reply sizes, including interruption and recovery. No provider savings are established.

The earlier format 3 binary from `3cd29b5` refused creation, a state change, repair and compaction after the first question. The tracker tip stayed unchanged after each attempt. Local answer receipts use an additive column with no change to the version 2 receipt database. A MEDIUM inspection of prior named-column writes and an alternating-client fixture verified that earlier evidence survives. Existing delivery tickets prevent a failed output from confirming an unseen answer.

Additional [checks](../../tests/suite/questions.rs) caught a stale writer trying to stop a run that another clone had released. A matching request on the new revision proved nothing about progress waiting in the old clone. Verify the claim before deduplication and clear pending progress only after the combined change succeeds. An uncontested blocking request with a pending note now costs one conditional write. A matching request that needs no write retains the original question number locally for recovery. A reclaimed batch includes decisions for reviewed parts. A retry of a confirmed part can recover its receipt and receive a newer decision before the final batch handover.

## Groma and Backlog.md

The [2026-12-29 CLI comparison](issue-relationships.md#backlogmd) verifies document and decision backlinks.

The [Backlog.md integration](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/README.md#groma-md) uses general references. [Groma's guide](https://github.com/MrLesk/groma.md/blob/8cba988fcc95f113dd57ba042fc3e19962853b2a/docs/agent-instructions/backlog.md#L31-L48) and [resolver](https://github.com/MrLesk/groma.md/blob/8cba988fcc95f113dd57ba042fc3e19962853b2a/src/work/pins.ts#L45-L68) explain what each value does.

| Input | Result on the map |
| --- | --- |
| Exact element ID, including a planned element | Links the task to that element before a file exists. |
| Exact source path or reported modified file | Links through the component that owns the file in the loaded architecture. Git-confirmed renames can preserve the link. |
| Flow ID | Opens the scenario walkthrough. A flow spans elements and gets no single pin. |
| Issue URL or a display title | Remains context. It establishes no architectural ownership. |

**Integration constraint.** Groma defines a [work source](https://github.com/MrLesk/groma.md/blob/8cba988fcc95f113dd57ba042fc3e19962853b2a/packages/work-source/src/index.ts#L17-L57) for reading a snapshot, fetching task details and watching changes. Its [Backlog.md adapter](https://github.com/MrLesk/groma.md/blob/8cba988fcc95f113dd57ba042fc3e19962853b2a/plugins/work-sources/backlog/src/index.ts#L163-L220) supplies references and modified files separately. The [source registry](https://github.com/MrLesk/groma.md/blob/8cba988fcc95f113dd57ba042fc3e19962853b2a/src/work/sources.ts#L20-L28) at the reviewed revision accepts only bundled sources and lists only Backlog.md. Adding labels or matching JSON fields to trk would still leave that integration step open.

The [hosted Backlog interface](https://github.com/MrLesk/groma.md/blob/8cba988fcc95f113dd57ba042fc3e19962853b2a/src/work/supergraph-work.ts#L40-L49) also accepts a server through `GROMA_WORK_URL`. Its compatibility and support as an external adapter were checked on 30 December 2026, see the [evaluation](#an-architecture-map-for-agents).

For example, a CLI export task might reference a planned customer repository and the export flow. A Git diff could also show an unexpected change to authentication. An architecture tool could identify the affected components, owning files, dependents and overlapping work. The project could request a security review. Keep the observed paths separate from declared intent, including when a path no longer resolves.

### An architecture map for agents

**Decision, 30 December 2026: neither feed issues into Groma nor build a map tool now.** The question was whether an agent finds the affected code of an issue, and notices a deviation from the plan, with fewer tokens than today. A MEDIUM agent read [Groma at `5736f3d`](https://github.com/MrLesk/groma.md/tree/5736f3d1b44425d66e72ba0c8d87c624771d2eae) without installing or running it. The claims marked with ✓ were read a second time at the source.

| Question | Finding |
| --- | --- |
| Can it read our issues? | Only [bundled sources](https://github.com/MrLesk/groma.md/blob/5736f3d1b44425d66e72ba0c8d87c624771d2eae/src/work/sources.ts#L20-L30), which is Backlog.md ✓. The interface behind `GROMA_WORK_URL` expects a snapshot, details and server-sent events with an optional bearer token. A local `trk` process could serve it, but it has no version and is described only in code. |
| Would an agent profit? | No. The web and terminal viewers read tasks, the command line does not. It answers which component owns a file and what it is connected to, in about 330 to 880 bytes. |
| Does it know Rust dependencies? | It scans Rust, but [ordinary calls](https://github.com/MrLesk/groma.md/blob/5736f3d1b44425d66e72ba0c8d87c624771d2eae/docs/scanners/rust/index.md?plain=1#L90) create no relationships ✓. In its own check of a real crate it derived none ✓. They are written by hand. |
| What does it cost? | A program of 125 to 150 MB, 86 MB more for Rust, automatic scanner updates by default ✓, and names, groups, relationships and flows kept by hand. MIT, one main author, version 1.0.0 of 19 December 2026. |

Three cases on paper, compared with `git diff --name-only`, a [label group](../specs/labels.md) Component and a list of path patterns for each label:

| Case | Labels and path patterns | A map in addition |
| --- | --- | --- |
| A planned element without files | The label exists first, and new files that match nothing stand out | A description and planned connections |
| A flow across two components | Both labels are on the issue. The order and direction are missing. | A connection, declared by hand |
| A change in an unexpected area | The touched components without those on the issue | Nothing |

What an agent wants to know, asked on this project the same day with what there is:

| Question | Answer today | Result |
| --- | --- | --- |
| What is planned for a component? | `trk ls --label NAME` | The open issues |
| Which components does an issue affect? | `trk show ID --json labels` | The component labels |
| Which files belong to it? | A path pattern for each label | The changed files of each component |
| What depends on what? | `rg` for `crate::NAME` | The modules that use it |
| Does the change leave the plan? | `git log --grep "Refs TRK-207" --name-only` with the patterns | For TRK-207 change and label agree. |

- **Identity and stale references.** An issue names its tracker by key. `trk doctor` lists open issues whose files are gone, `git log -M` follows a confirmed rename, and a path that matches two patterns or none is shown as such and not guessed.
- **Not equated.** A path pattern says where a component lies. It assigns no work, grants no right and changes no issue, and a map reader would have neither.
- **Smallest useful step, if one is needed:** a versioned file with path patterns for each Component label, and a script that speaks only if the change and the labels disagree. That needs nothing new in Tracker.
- **Reopen when** [measured sessions](../agent-tests.md) show that finding the affected code takes a large part of the tokens, reviews miss dependencies that labels and tests cannot express, or Groma offers versioned work sources, task queries on its command line and Rust dependencies.

## Other findings worth discussing

| Source | Observation | Relevance to trk |
| --- | --- | --- |
| Backlog.md [dependency graph](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#dependency-graph-in-task-detail) and [Flow](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/README.md#L130-L141) | Agents can see upstream blockers and downstream impact. | Explain what finishing a task unlocks, including across component filters. trk can retain its deterministic claim order. |
| Backlog.md [questions and answers](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#L164-L174) | Questions can be answered individually while work remains ready. | Distinguish a request for advice from a blocking decision. trk already has a waiting queue. A lasting decision can link back to its question from the code repository. |
| Backlog.md [revision checks](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#L68-L84) and [watched lists](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/CLI-INSTRUCTIONS.md#L245-L253) | A caller can guard a replacement against stale text. A watcher receives a complete filtered snapshot on change. | A saved edit and a live read solve different problems. A map could consume snapshots without becoming another writer. |
| Backlog.md [workspaces](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/README.md#multi-repo-workspaces) and [migration](https://github.com/MrLesk/Backlog.md/blob/v2.1.1/MIGRATING-TO-2.0.md#native-multi-project-support) | Former project categories became labels. Linked milestones aggregate progress across independently managed projects. | Cross-repository reporting can keep claims local. Component classification alone is a weak reason to introduce multiple trackers. |
| Linear [component labels](https://linear.app/changelog/2022-11-10-label-groups), [groups](https://linear.app/docs/issue-property#label-groups) and [Jira import](https://linear.app/docs/jira-to-linear#data-included-in-the-import) | Linear uses a Component group, supports single or multiple selections and imports Jira components as team labels. | Multi-select suits shared changes. If a team needs a single lead, express that separately. |
| Linear [triage](https://linear.app/docs/triage#triage-rules), [delegation](https://linear.app/docs/assigning-issues#delegating-to-agents) and [sessions](https://linear.app/developers/agent-interaction#agent-session) | Ordered rules can transfer an issue to a team whose rules also run. A human can retain responsibility while an agent works in a session. | A standing owner, intended worker and active claim can differ. |

## Scope of the comparison

MEDIUM research agents reviewed Backlog.md and Linear independently. I checked the relevant trk contracts, upstream sources and the CLI examples above. Groma was reviewed at the linked revision and Linear through its public documentation. I did not run Groma or access a Linear workspace.

The [earlier Backlog.md comparison](../specs/workflows.md#learned-from-backlogmd) already covers criteria, plan review and readiness. trk's [storage rules](../specs/storage.md) already guard stale description replacements and retry stale transactions. Review other field replacements only where lost edits are observed. Revisit watched lists if polling becomes insufficient (TRK-31), and reviewer rotation if a team needs it. Related discussions cover label-driven review and agent choice (TRK-33 and TRK-34), multiple teams (TRK-40) and milestone reporting (TRK-53 and TRK-54).
