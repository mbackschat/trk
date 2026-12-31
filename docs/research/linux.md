# Linux and container checks

The [CLI](../specs/cli.md) works on macOS and Linux. A desktop session is unnecessary. The Git backend uses an installed Git 2.31 or newer. The build bundles SQLite and requires a C toolchain. The current implementation depends on Unix file and process semantics. These checks do not establish native Windows support.

## Reproduce the local checks

Use a disposable checkout, a populated Cargo cache, a writable temporary directory and loopback networking. No service credentials, model subscriptions or project tracker are needed. An empty cache needs `cargo fetch --locked` before disconnecting. Run from the repository root.

```sh
CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 nice -n 10 cargo test --locked --offline --quiet
```

On 2026-12-29 a non-root ARM64 container ran Debian 12, Rust 1.98.0 and Git 2.39.5 under Docker Desktop on Apple Silicon. It had two CPUs, no external network, no host mounts and a copy of the source, public dependencies and disposable test fixtures. Tests used local Git repositories, file-backed SQLite, loopback servers. No live agent ran.

The first run passed 14 unit tests and 667 integration tests, with one failure and one ignored test. The [Git isolation test](../../tests/suite/git.rs) used a newer `git for-each-ref --exclude` option. Git 2.39.5 rejected it with status 129 even on an empty repository. Asking for exact ref names and filtering the one expected remote ref in the test preserves the assertion on every other ref without raising the [Git version floor](../specs/git-backend.md). The focused rerun passed in 0.22 seconds.

The following run exposed one expectation that still truncated a first read with three new comments. [CL-35](../specs/cli.md#checks) requires delivery of all three before recording the read. The [fixture](../../tests/suite/cli.rs) now checks that first read and the compact subsequent reply. The final suite passed 15 unit tests and 676 integration tests with one ignored in 217.93 seconds including compilation. The Linux checks include [the tracker contract](../../tests/suite/contract.rs). See [Git’s 2.39 reference](https://git-scm.com/docs/git-for-each-ref/2.39.0) for the portable ref selection.

## SQLite across disposable containers

The [Docker recipe](../cookbook.md#docker) was exercised with a separate native Linux `trk` build. Compose 5.8.1 used a dedicated empty project and a non-root image with a writable data directory. Each row used a separate Compose project. Each invocation started a fresh network-disabled container and removed it on exit. Neither project credentials nor the real task store were mounted.

| Data directory | Init | Create | Claim | Local note | Read from replacement | Handover |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Host directory bind | 387 ms | 299 ms | 207 ms | 220 ms | 222 ms | 261 ms |
| Named volume | 229 ms | 250 ms | 268 ms | 295 ms | 302 ms | 212 ms |

These are single observations including Compose startup. They cannot establish a performance difference. Both cases preserved the registration, database and daily copy. Mounting the same project at a second path hid the local note while preserving the issue. Restoring the original path restored the note. After handover both paths saw the note and Review. Tracker keeps pending state per checkout, so a database file alone cannot reproduce a session. The initial workflow costs five commands including the deliberate replacement check, with no extra Tracker call for container persistence.

Choose a named volume when only containers need access. For a host bind mount, one environment should own SQLite access on a local filesystem. Docker Desktop transports bind mounts through a VM and SQLite WAL relies on shared memory and locking. The tests cover sequential container replacement on this machine. They do not establish simultaneous host and guest access, power-loss durability, or locking on other storage drivers. See [Docker bind mounts](https://docs.docker.com/engine/storage/bind-mounts/), [Docker volumes](https://docs.docker.com/engine/storage/volumes/), [SQLite WAL](https://www.sqlite.org/wal.html) and the [storage recipe](../cookbook.md#storage).

## Import rehearsals

The [Backlog.md recipe](../cookbook.md#backlog) used two synthetic issues produced with [Backlog.md](https://github.com/MrLesk/Backlog.md) 2.1.1. On the macOS debug build, preview, import and replay took 40, 53 and 14 ms and returned 58, 51 and 101 bytes. The tracker preserved the two checked and unchecked criteria, the CLI label, dependency and notes, with an in-progress item held for reassignment. The converter previously accepted both `Urgent` and `critical` and silently emitted zero. It now exits 1 with the source file and supported priorities, emits zero JSON bytes, and succeeds after one correction to `high`. Dates, archive and other fields still need reconciliation. The converter recognizes a subset of source YAML. Keep the snapshot.

The [Linear recipe](../cookbook.md#linear) starts with [the owner's export](https://linear.app/docs/exporting-data) and a deliberate mapping to the [import format](../specs/trackers.md#import). The [Linear importer](https://linear.app/docs/cli-importer) addresses the opposite direction. Two synthetic mapped rows took 38, 60 and 15 ms for preview, import and replay, with 42, 35 and 101 reply bytes. A separate read verified numbers, custom state mapping, priorities and parent. These rehearsals used the existing JSON importer. No live Linear workspace or native CSV converter was involved. Every successful replay skipped both issues without overwriting local changes.
