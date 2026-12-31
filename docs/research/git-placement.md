# Git storage for trk

Findings from 2026-12-28. Two independent choices matter. The project selects where the authoritative tracker lives. TRK-43 concerns how to keep file contents available without making every issue read or clone carry all attachments.

## Sharing a tracker

**Recommendation.** Keep a dedicated branch on the project's repository as the default. Support a dedicated Git repository using a named remote in the project clone. Keep the same [local Markdown view](../specs/cli.md#issues-as-files) in both cases. A team can grant access to the second repository separately. This does not isolate a user's local Git object database, caches or previously downloaded copies.

| Mechanism | What a task change would do | Assessment |
| --- | --- | --- |
| Dedicated branch on the project's repository | Advance an independent history through the existing code remote. A [full network clone](https://git-scm.com/docs/git-clone) normally obtains that history. | Simplest for a team sharing access to code and tasks. No extra setup on a new clone with `origin`. |
| Dedicated repository via [named remote](https://git-scm.com/docs/git-remote) | Advance the tracker branch on a different remote. Code-only clones omit those objects. Each participating clone needs the named remote once. | Recommended for separate access or growth. [Tracker fetch](../../src/storage/git.rs) selects one branch and [local rendering](../../src/cli/folder.rs) needs no checkout, pin update or agent action. |
| [Submodule](https://git-scm.com/docs/gitsubmodules) | The project records a specific tracker commit. [Updating from the remote](https://git-scm.com/docs/git-submodule) can leave the checkout ahead of that pin. | Useful for a frozen dependency. An active claim needs the current state even while the code stays unchanged. |
| [Subtree](https://git-scm.com/book/en/v2/Git-Tools-Advanced-Merging) | Imports a snapshot into the code tree. Further synchronization needs another import. | Duplicates tracker data and makes visibility depend on code integration. |
| Separate bare clone outside the project | Keeps even fetched tracker objects out of the local code repository. Requires another store, association with this clone, credentials, backup and cleanup. | Reconsider if local separation is required. The generated view already meets the editor use case. |
| [Linked worktree](https://git-scm.com/docs/git-worktree) | Adds a checkout sharing Git references. | Does not connect an independent repository or solve data growth. No checkout of the tracker branch is needed. |

**Tried.** Apple Git 2.54.0, installed Tracker, two synthetic bare remotes, two code clones and `file://` transport. The committed configuration named `tasks`. A fresh clone without it refused a read. Once configured, it read the task in one command, rendered an ignored `.trk/issues/PAY-1-a-synthetic-task.md` and left the checkout clean. A comment from that clone appeared in the other clone's Markdown on the next fresh read. The code remote held no tracker branch. A separate submodule experiment kept the old revision on ordinary update and marked the submodule modified after `update --remote`. Importing the tracker tree with `read-tree --prefix` staged six paths. The separate bare clone as a trk backend and linked worktrees were assessed by inspection only.

**Cost.** Two local trials measured CLI launch through exit. Initialization took 315–332 ms, the first create 418–720 ms, a missing-remote refusal 69–77 ms, a fresh read 232–298 ms and a comment 286–310 ms. These are functional probes during development, with no hosted latency or real agent. The extra setup belongs to the clone, once. Routine task handling needs no submodule update, second Tracker query or code commit. Provider calls and token savings were not measured.

## Keeping attachments out of ordinary clones

[Linear's file storage](https://linear.app/developers/file-storage-authentication) separates authorized file access from issue text. trk needs [durable inline references](components-and-workflows.md#persistent-issue-attachments) and on-demand reads. Putting bytes in any ordinary tracker branch, including one in a dedicated repository, transfers both current and historical contents when Tracker first fetches that branch. A separate tracker repository alone solves only the code-only clone case.

**Tried.** On each trial four distinct synthetic files of 16 KiB represented an old version, its replacement and two files on independent, parentless commits under a test reference. The fresh code clone had none. The first Tracker sync and an ordinary network clone of the tracker repository each received the two branch versions and neither independent file. An explicit fetch by full reference brought in only the chosen independent file in 64–78 ms. Object presence was checked with `git cat-file`. A clone from a [plain local path](https://git-scm.com/docs/git-clone) can copy or hardlink the object database directly. A mirror intentionally includes additional references.

**Retention.** An issue's code branch can disappear while all its evidence remains reachable elsewhere. In an isolated bare fixture, immediate [garbage collection](https://git-scm.com/docs/git-gc#_notes) retained the old file through branch history and an independent file through its remaining reference. Only after removing its last reference did that file disappear from the bare store. The reader still had it. Ordinary repositories can retain reflogs, other references, backups and grace periods. Never make deleting a task's code branch the way to remove evidence. [Tracker compaction](../specs/git-backend.md#growth) preserves current records and saves a bundle of history.

**Delivered on 2026-12-30** as [one reference per content](../specs/git-backend.md#files). Measured with the finished commands on one Mac, a local `file://` remote and five random files of 200 KB:

| Step | Time | Result |
| --- | ---: | --- |
| Create an issue with five files, or without | 799 ms, 309 ms | One push each |
| Ordinary clone of the project | 178 ms | 32 KB, before any issue it was 29 KB |
| Mirror clone | 190 ms | 1,033 KB, all contents |
| First read of the issues in the fresh clone | 177 ms | Still 32 KB |
| Get one file, get it again | 133 ms, 22 ms | 200 KB more, then nothing |
| Remove four files, `trk compact` | 177 ms, 581 ms | The remote shrinks from 1,031 to 233 KB with its garbage collection |

A bundle of the mirror clone restored all five references. No hosted remote was used.

**Candidate design before that.** Keep attachment IDs and metadata in the issue. Resolve an immutable content reference only on demand. A name or digest in text alone cannot keep a Git object alive. For Git, test one independently reachable commit per distinct file on the selected tracker remote. For SQLite, evaluate a separate binary table in the database with the existing backup boundary. The server could use the same table and return selected bytes. The [storage contract](../specs/storage.md#the-contract) currently exchanges JSON records. Ordinary sync should not need binary bodies. Test moves, backups and restore with the full set of referenced files.

| Open question | Evidence and design constraint |
| --- | --- |
| Host support | [gittuf](https://gittuf.dev/documentation/contributors/manual) documents explicit transfer of custom refs and its [GitHub app](https://github.com/gittuf/github-app) uses one. trk's namespace, repository rules and behavior on each supported host remain unverified. No live repository was used. |
| Publication | [Atomic push](https://git-scm.com/docs/git-push) requires server support. Even [transactional ref updates](https://git-scm.com/docs/git-update-ref) can be observed in part by concurrent readers. Check retry and recovery after missing bytes or an uncertain reply. Publishing bytes first can leave orphans. Never publish dangling metadata or collect data still in use. |
| Growth and backup | [Protocol v2](https://git-scm.com/docs/gitprotocol-v2) allows filtered fetch advertisements. [Push advertisements](https://github.blog/open-source/git/highlights-from-git-2-42/) and maintenance can still grow with reference count. [GitHub limits](https://docs.github.com/en/repositories/creating-and-managing-repositories/repository-limits) include 100 MB per object and 2 GB per push. Branch guidance does not establish a safe custom-ref count. Verify a [mirror backup](https://docs.github.com/en/repositories/archiving-a-github-repository/backing-up-a-repository) by restoring and checking every digest. |
| Alternatives | A separate file store adds access and backup coordination. [Git LFS](https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-git-large-file-storage) puts pointers in Git and introduces hosting, client and quota requirements. Neither should become a silent prerequisite. |
| Agent budget | Target one invocation to attach and cite several files, no file reads for ordinary issue text and one invocation to retrieve a known selection. Include retries, bytes and elapsed time. The local Git experiment measures feasibility only. |

### Boundaries to verify for attachments

On 2026-12-29 a MEDIUM reading and a follow-up source check identified these constraints at `f25fbdd`. This was a review of the paths. The transfer and retention measurements above used synthetic Git objects. They do not establish end-to-end file support on a real host.

| Operation | Failure to prevent | What establishes a correct result |
| --- | --- | --- |
| Attach and refer to several files | The [storage contract](../../src/storage/mod.rs) and [upgrade snapshot](../../src/tracker/upgrade.rs) carry JSON records. A receipt can establish publication [without returning the original reply](../../src/tracker.rs). A retry after the source files vanish must not allocate new identities. | Validate every input, generate a recoverable mapping to stable IDs, confirm the required bodies and conditionally publish metadata and references in one logical operation. A replay returns that mapping. No ordinary issue read fetches file contents. |
| Retrieve exact bytes | The [Git adapter](../../src/storage/git.rs) also has a lossy text output helper. The [HTTP service](../../src/storage/serve.rs) caps an ordinary request at 64 MiB while the [client](../../src/storage/server.rs) can read a JSON result without a size bound. | Keep binary content off routine replies. Read by explicit identity with a length bound. Verify size and digest before declaring retrieval complete. Refuse an unavailable object without writing a partial destination. |
| Preserve data during recovery | A [SQLite database copy](../../src/storage/sqlite.rs) includes database tables. An ordinary Git bundle or record snapshot need not cover unrelated refs. The [move](../../src/cli/setup.rs) closes the source before copying. The [doctor](../../src/cli/doctor.rs) can recover a record from local data or history. | Verify payloads across moves, backups and isolated restores, including a retry after the destination has advanced. A restored reference alone is insufficient proof that the file survives. |
| Duplicate and undo | [Issue edits](../../src/rules/people.rs) deduplicate links and [state transitions](../../src/rules/work.rs) clear the duplicate target. Neither action identifies which evidence was copied to an existing issue. | Preserve source identity, target provenance and permission boundaries. Undo only the original transfer. Protect later changes. |

### Checking a backup after an isolated restore

A second MEDIUM code reading and direct inspection on 2026-12-29 confirmed that the [move check](../../src/cli/setup.rs) compares record IDs and keys, validates the format and checks number reservations. Taken alone, those checks cannot distinguish correct attachment metadata from a file missing at the destination. On a resumed move, verify the live attachment inventory at the destination and preserve evidence of intentional removals. A reachable, damaged destination cannot count as absent. Keep the source closed on uncertainty.

In a local `file://` trial, one atomic Git push published metadata and five separate parentless commits containing distinct synthetic 16 KiB files in 131 ms. Fetching the tracker branch took 63 ms and obtained none of those commits. Asking for two valid refs and a missing third failed in 33 ms and left the reader with no file refs. Asking for the two valid refs together took 85 ms, returned both files byte for byte and left the others absent. A missing ref therefore needs a specific diagnosis. It cannot establish that the other selections are unavailable.

| Git bundle | Bytes | Creation | Verification | Fetch into empty repository | File contents recovered |
| --- | ---: | ---: | ---: | ---: | ---: |
| Tracker branch only | 494 | 32 ms | Passed in 16 ms | 44 ms | 0 of 5 |
| Same branch and five independent refs | 83,873 | 32 ms | Passed in 18 ms | 58 ms | 5 of 5 |

Both restores reproduced the exact list of references. Only the second reproduced their bytes. Check each required file against independently retained content evidence after restore. A successful bundle verification alone cannot establish that a backup covered every reference. These are isolated Git command times. The probe did not exercise a hosted remote, Tracker commands or agent tool costs.
