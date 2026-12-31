# Creating linked issues in one command

TRK-72, 2026-12-28. The [creation plan contract](../specs/creation.md) owns the interface and checks. This is separate from [assigning a batch to one worker](../specs/batches.md), [editing existing issues](../specs/cli.md#commands-for-people) and [importing a tracker](../specs/trackers.md#import). The output is a set of ordinary issues with independent lifecycles.

## What Linear documents

[Linear's issue guide](https://linear.app/docs/creating-issues) describes acting on a selection. The [pinned SDK schema](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L21491-L21512) separately describes `issueBatchCreate` and `issueBatchUpdate`. Create accepts 1–50 ordered inputs and rolls back all creations on failure. A client can supply the parent's UUID and put the parent first. Update applies one patch to 1–50 distinct existing IDs in one transaction. The [result](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L14433-L14458) includes resulting issues, assigned identifiers and values after defaults. This is schema evidence. No live Linear mutation was attempted.

The [input](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L14964-L15097) has an optional UUID v4, a parent and a special link through `referenceCommentId`. It has no general blocker or related-issue list. The [relation mutation](https://github.com/linear/linear/blob/aacef3137086c3c57fd854227919e997e58f62dc/packages/sdk/src/schema.graphql#L21812) is separate. Including these relationships in the same transaction is a trk extension. [Linear's editor](https://linear.app/docs/parent-and-sub-issues) supports creating children from a list and inheriting priority. trk inherits omitted priority at creation, with an explicit value including none taking precedence (TRK-103). Reparenting existing work is different. No implicit grant of claim authority follows from a parent.

The cited descriptions do not establish replay semantics for an uncertain response or exhaustive per-row diagnostics. trk requires both safe retries and atomicity.

## Why accept forward references

An ordinary parent waits for its open children. For example, P has child C, C blocks X and X blocks P. The waiting order is C, X, P. Requiring each parent before its children and each blocker before its dependents would exclude that valid plan. Assign numbers in input order and resolve inheritance separately.

## Independent review

A review at `959547c` caught the original parent example and the ordering restriction. The proposed remedy for identity is persistent issue metadata recording a versioned digest of the complete request and its position, independent of expiring command history. Keep identity stable across edits, including a changed reference name supplied on retry. See [BC-03](../specs/creation.md#checks) for the corresponding checks. Do not silently recreate missing rows. Retain the optional preview for people reviewing proposed work. Ordinary submission must validate without it.

The reviewer measured three linked creates in one shell attempt at 263 input bytes and 965 ms with a local remote. An illustrative JSON submission used 327 bytes. One ten-create loop took 3,280 ms. Existing import took 311, 351 and 298 ms for 3, 10 and 50 issues respectively, one sample each. Import requires preassigned numbers. These reviewer measurements are context, not a bulk-create benchmark. A shell loop can already be one tool call. It can publish a partial plan after a bad label or expose a Todo parent before its children exist. Atomic visibility and fewer repairs are the strongest reasons for the change. Provider savings remain unmeasured.

Two reviews at `b0aa8a0` refined this design. Derive each issue ID from the scope, request and ordinal. Keep the same versioned digest of normalized submitted intent on every entry, excluding inherited values that might later change. A receipt only on the first row would disappear with that row. If a five-entry plan loses its first two records, a two-entry retry must still find the remaining evidence. Refuse conflicts and list the existing mapping before suggesting a different key for an intentionally separate plan. Even complete metadata cannot distinguish an entirely rolled-back tracker from one that never received a request. Restore consistent backups before resubmitting after such loss.

A member can change between machines and a run ID changes on restart. Neither belongs in a durable request identity. Restoring a run's rights to everything it once created would let it modify work already handed to somebody else. Recheck the state at mutation time, including after any contention. A plan replay reports all results, including those outside its present authority.

The reviewer saw unknown metadata survive ordinary edits, compaction and a repair on the installed client. [Issue records](../../src/rules/records.rs) preserve extra fields. We independently reproduced the damaged-record and duplicate-identity cases in isolated Git fixtures. A retry returned a second issue after a damaged record or returned the wrong title when two IDs matched. A previously unrelated creation still succeeded, as [repair](../specs/repair.md) requires. This narrows the extra guard for individual creates to recovery of an interrupted attempt. A bulk request can arrive in a different clone, so a missing local attempt cannot prove it is new.

## Diagnosing overlapping dependencies

On 2026-12-29 a MEDIUM reading of the bulk plan identified a case where [path reconstruction](../../src/rules/work.rs) could run indefinitely. An independent bounded trace found that A waiting on C, C on B, B on C and D, and D on A replaces C's first predecessor A with B. Reconstructing the cycle from D then repeats B and C. This same traversal serves imports, single edits and [repair](../../src/rules/repair.rs).

[Linear documents dependency flags](https://linear.app/docs/issue-property#blocked-and-blocking) and changes the visible relation on resolution. Those instructions do not establish which cycles a writer accepts. trk requires a finite explanation because blockers determine whether an agent can start. Keep the first predecessor, report a real cycle, and let the author decide which dependency to change. The [IS-05 test](../../tests/suite/efficiency.rs) exercises an atomic refusal and a corrected import with a shared prerequisite. It checks a two-invocation budget of 190 reply bytes. A separate [doctor fixture](../../tests/suite/repair.rs) checks that diagnosis preserves the relationships. No live agent trial ran.

## Four related tasks on a local Git remote

On 2026-12-29 the [offline comparison](../../tests/suite/bulk.rs) and a separate debug-client probe created a parent, two children with a blocker, and a fourth issue related to an existing one. Both children inherited High priority. Verification compared names, titles, states, labels, links, parents and priorities. The repair case misspelled a label and named a missing related issue. The bundled script deliberately continued after the first error so it could report both in the first shell call. The plan retained its request key across correction. No case needed a preview.

| Input path | Shell calls | Tracker invocations | Input bytes | Reply bytes | Publications | Wall ms | Git ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Separate commands | 4 | 4 | 142 | 188 | 4 | 1,802 | 589 |
| Bundled commands | 1 | 4 | 242 | 188 | 4 | 1,832 | 616 |
| Plan on stdin | 1 | 1 | 271 | 64 | 1 | 426 | 144 |
| Write and submit a file | 1 | 1 | 295 | 64 | 1 | 853 | 388 |
| Separate with correction | 6 | 6 | 228 | 332 | 4 | 2,162 | 611 |
| Bundled with correction | 2 | 6 | 371 | 332 | 4 | 2,014 | 565 |
| Resend corrected stdin | 2 | 2 | 547 | 202 | 1 | 646 | 183 |
| Edit and resubmit a file | 2 | 2 | 377 | 202 | 1 | 1,026 | 307 |

Each row is one observation with a disposable bare remote. Count shell requests at the fixture boundary, excluding common setup and independent verification. Input includes shell syntax, plan text and corrections. Replies count the merged output as seen by this caller. The file case writes the first document and then edits the two values in place. Git time sums top-level processes from Trace2, including their children once. An internal Git process never counts as an agent tool call. No individual Tracker invocation exceeded one second. The longer shell attempts included four sequential commands. The first file attempt with errors took 409 ms and its correction 617 ms.

Bundling already achieves one tool call on success. Its failure path published the first two tasks. The plan published neither until both errors were fixed. Use stdin for short inputs and keep a file for larger plans or likely corrections. Reusing the file saved 170 input bytes over resending both plans. The clean stdin case used five more total bytes than separate commands, with three fewer shell requests. Whether this reduces provider tokens depends on repeated context, cache use and tokenization. No paid session was run.

### Installed client and token estimates

On 2026-12-29 the release build at `f25fbdd` repeated the four-task comparison with one additional lost-reply case. Each final projection matched. Count the arguments and visible output of each shell call separately. The estimates use the [o200k_base split and vocabulary](https://github.com/openai/tiktoken/blob/main/tiktoken_ext/openai_public.py#L87-L112) offline. The vocabulary matched its published digest. The counter reproduced the token IDs for the [three encoding examples](https://cookbook.openai.com/examples/how_to_count_tokens_with_tiktoken). Tool wrappers, provider framing, repeated context, caching and model reasoning are unmeasured.

| Path | Shell calls | Invocations | Publications | Argument tokens | Reply tokens | Total | Wall ms | Git ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Separate | 4 | 4 | 4 | 41 | 67 | 108 | 1,328 | 365 |
| Bundled | 1 | 4 | 4 | 94 | 67 | 161 | 1,315 | 360 |
| Plan on stdin | 1 | 1 | 1 | 83 | 28 | 111 | 325 | 106 |
| File | 1 | 1 | 1 | 89 | 28 | 117 | 347 | 106 |
| File with lost first reply | 2 | 2 | 1 | 94 | 31 | 125 | 581 | 143 |
| Separate with correction | 6 | 6 | 4 | 68 | 110 | 178 | 1,815 | 464 |
| Bundled with correction | 2 | 6 | 4 | 151 | 110 | 261 | 1,874 | 477 |
| Resend corrected stdin | 2 | 2 | 1 | 168 | 67 | 235 | 684 | 177 |
| Edit and resubmit a file | 2 | 2 | 1 | 121 | 67 | 188 | 741 | 177 |

The clean plan saved three round trips at an estimated cost of three extra tokens for the measured text. Resending a full input on correction cost 47 more tokens than editing the file. The lost reply simulation counted the original arguments but omitted the first output. Reusing the file recovered the same four assignments in one retry. A bundled call can exceed a second while running four commands. No individual observed invocation crossed that threshold. Each row is one local observation. Total model cost remains open under the [measurement rules](../specs/budgets.md#proving-savings).

### Mistyped commands

Adding `create-many` pushed the error for `trk frobnicate` to 201 bytes. A caller paid for the whole command list on each guess. Keep close spelling suggestions and use a short list of common commands for an unrecognized word. The same [CL-09 case](../../tests/suite/cli.rs) now costs 154 bytes with one reply. A long unrelated word is omitted when repeating it would break the limit.

### Recovery and compatibility

The [recovery cases](../../tests/suite/bulk_recovery.rs) add one changed retry after a lost reply, then repeat the original intent with reordered object keys. A surviving later UUID must still block a shorter request when all metadata is lost and the earlier positions hold unrelated valid identities. A guard for duplicate refs and unknown stamp versions runs on preview and submission. A MEDIUM test author supplied these cases. Earlier allocation tests with missing records could also pass through a generic incomplete-inventory check.

A separate format-2 Git fixture initialized with the preceding writer accepted the new two-issue plan in 553 ms. The old writer changed a description and compacted the repository. Replay from a new session took 349 ms, retained both IDs, showed the edited description and left the remote revision unchanged. This used a local fixture only. Loss of every identifying record, stamp and allocation still requires a consistent backup.

The first selected JSON result initially showed the default update time and no history because serialization added creation data after the result was prepared. Initialize this evidence when the issue enters the change so the response matches a fresh lookup. Several invalid values also repeated the entire allowed list per row. Show each relevant vocabulary once. Both behaviors are checked in the [plan fixtures](../../tests/suite/bulk.rs).

## One correction for independent problems

2026-12-29. A HIGH review of the user guide and CLI fixtures identified two extra round trips. The field checks in [plan creation](../../src/rules/bulk.rs) stopped before relationship checks. A bad label and a missing link hid a separate cycle even with `--all-errors`. A parent cycle alone also hid an independent blocker loop. With more than ten distinct causes, callers had to discover the larger reply after submitting. The [documentation of Linear](#what-linear-documents) does not promise exhaustive diagnostics. trk can check unambiguous local relationships without guessing how a person will repair the fields.

[BC-09](../specs/creation.md#checks) reports a path for independent parent and open blocker cycles together with the field problems. An unresolved row identity or state cannot prove a blocker loop. The full rules still check existing work, authorization and batch constraints before publication. Keep the compact limit by default. The [script example](../scripts.md#create-linked-issues-together) demonstrates a refusal, correction under the same key and unchanged replay. A rejected request creates no reservation.

| Same local Git fixture | Invocations | Argument / reply bytes | Estimated argument / reply tokens | CLI elapsed including Git | Git time |
| --- | ---: | ---: | ---: | ---: | ---: |
| Four rows, prior client | 3 | 114 / 301 | 24 / 89 | 582 ms | 153 ms |
| Four rows, combined diagnosis | 2 | 76 / 246 | 16 / 75 | 463 ms | 130 ms |
| Fourteen distinct unknown references, all causes on first call | 2 | 76 / 1,209 | 16 / 370 | 471 ms | 137 ms |

One trial per row, comparing the installed release at `e07a801` to a debug candidate. The original four-row file was 233 bytes, the intermediate correction 228 and the final one 206. The larger file went from 808 to 426 bytes. The table counts `trk create-many plan.json --all-errors` and merged output streams from initial submission to storage. Test setup, file edits and independent verification are separate. The first refusal grew from 135 to 170 bytes, eliminating a second 90-byte refusal. Both clients left the remote unchanged after each refusal, published once and produced identical final links, labels and numbers. No measured invocation exceeded one second.

A caller correcting the plan after reading each reply makes one fewer submission and can skip an intermediate file edit. A shell tool can combine an edit and submission. Provider attempts, total inputs including repeated context, model output and actual savings remain unknown. The [offline estimates](#installed-client-and-token-estimates) count neither provider overhead nor edits.

### First submission and ordinary corrections

On 2026-12-29 the installed `456678c` and a debug candidate ran the same journeys, each in a new local tracker with a bare Git remote on one busy machine. One observation per row. Arguments are the shell lines, replies are both output streams, and tokens are offline `o200k_base` [estimates](#installed-client-and-token-estimates). Writing the plan file is excluded. The files cost 37, 38, 332 and 192 tokens for the valid pair, the bad pair, the fourteen mistakes and their correction.

| Journey | Client | Submissions and help | Argument / reply bytes | Estimated argument / reply tokens | Wall ms | Git ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Two linked issues, reading `--help` first | Installed | 2 | 47 / 1,000 | 10 / 245 | 1,125 | 536 |
| | Candidate | 2 | 47 / 973 | 10 / 242 | 756 | 400 |
| The same with a known form | Candidate | 1 | 25 / 32 | 5 / 14 | 831 | 404 |
| The same as two `trk new` | Candidate | 2 | 72 / 94 | 19 / 28 | 1,411 | 709 |
| The same as one bundled shell call | Candidate | 1 | 76 / 94 | 21 / 28 | 1,590 | 811 |
| No request key, one bad label, one bad reference | Installed | 3 | 75 / 239 | 15 / 70 | 927 | 474 |
| | Candidate | 2 | 50 / 275 | 10 / 79 | 882 | 444 |
| Fourteen bad references | Installed | 3 | 88 / 1,929 | 18 / 566 | 1,358 | 694 |
| | Candidate | 2 | 50 / 1,204 | 10 / 370 | 908 | 462 |

Naming the missing key together with the other mistakes saves one submission for nine more reply tokens. A byte limit instead of ten causes saves the lookup with `--all-errors` and 204 estimated tokens. The correct path is unchanged. For two issues whose form has to be looked up first, two `trk new` cost less than help and a plan: 47 against 252 tokens and the same two calls. So the instructions name `trk new` first. The time differences between the clients are within the noise of one observation. Direct creation takes two publications and is over 1 s in total, but no single command is. Model output, repeated context and real savings remain unmeasured.

### Costs of a safe plan file and a lost identity

| Question | Plan file of a worker (BU-43) | Lost identity or unexplained number (BU-44) |
| --- | --- | --- |
| Outcome | Follow-ups are stored once and the plan is in no commit. Before, an automatic commit took `plan.json` along and a crash lost it. | The caller knows which issue is in the way and how to go on. Before, the refusal named only `trk doctor`, which had nothing to repair. |
| Calls | Unchanged. After a correction or restart the kept file saves writing the plan again. | One refusal, then the remedy. One `trk doctor` call without a result is gone. |
| Text | 27 more prompt bytes per worker session. A first wording took 34 and broke the limit of BU-17. | At most 224 reply bytes, only on this refusal. |
| What would change it | Workers that read standard input reliably need no file. | A way to prove that a lost issue did not come from a plan. |

### Waiting through a child

HIGH review of `dae253e` found two missing local explanations. An open parent waits for its open child even without an explicit blocker. Seeing every row in a diagnostic also failed to cover a separate pair of edges joining two loops. Both were reproduced. Follow the [ordinary wait rules](../specs/issues.md) for known open rows. Show a path for every blocker that participates in a loop and has no path shown yet. Keep the parent-only and full-graph checks. [BC-09](../specs/creation.md) covers a closed child, acyclic convergence, ambiguous names and three two-way waits on four rows.

A disposable local Git project compared the installed `ade9f7f` with the debug candidate. One plan had a bad label and a three-row wait through a child. Both restored the same links, labels and numbers and left the remote unchanged on refusals. The earlier journey took three submissions, 114 argument bytes, 223 reply bytes and 579 ms including 150 ms in Git. The combined refusal and correction took two submissions, 76 argument bytes, 171 reply bytes and 457 ms including 116 ms in Git. The [offline estimate](#installed-client-and-token-estimates) for command and reply text fell from 99 to 76 tokens. The first refusal grew by 34 bytes, avoiding the next 86-byte refusal. One observation each excludes setup, file edits and verification. Provider calls and savings remain unmeasured.
