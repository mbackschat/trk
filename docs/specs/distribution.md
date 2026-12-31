# Distribution

How to do it is in [Archives and Homebrew](../packaging.md). An operator builds a candidate for a known source checkout without publishing it, changing versions, writing a package repository, or accessing project issues. The [command migration](../continuity.md) owns command names. The current executable is `trk`. Use the actual version in [Cargo.toml](../../Cargo.toml). Package revision is independent of the program version. The default private revision is 1.

## Targets

| System | Rust target | Formats |
| --- | --- | --- |
| macOS Apple Silicon | `aarch64-apple-darwin` | tar.gz and Homebrew |
| Linux AMD64 | `x86_64-unknown-linux-musl` | tar.gz, Homebrew, DEB and RPM |
| Linux ARM64 | `aarch64-unknown-linux-musl` | tar.gz, Homebrew, DEB and RPM |

Build all programs from the same reviewed checkout and locked dependencies. Test the actual program on each target before calling it qualified. Record emulation separately. The Linux files must be static executables of the named architecture. A matching filename alone proves nothing. Runtime tools are Git 2.31 or newer, a POSIX shell, `kill`, and `date` for a tracker with a time zone. The toolchain, package builder and example tools stay outside the runtime installation.

## Contents

Ship a single executable with its [embedded guides](cli.md#offline-guides), README, a main manual, one manual per visible primary command and notices. Aliases share a primary entry. Keep hidden commands for programs out of the manual. Use the CLI's actual accepted syntax and options, with one example and a relevant, executable guide pointer. Common exit conventions belong in the main page. Manual lookup adds no steps to the [agent workflow](budgets.md#design-and-review).

Each archive has a single versioned root. Require exactly the expected regular files and modes. Fail on extra or missing files, duplicate names, links, traversal, architecture mismatches, or changed content. Never copy a checkout, credentials, data directory, absolute developer paths or unreviewed output into a package. The MIT license of trk is in it. Include third-party license notices from the exact locked distribution.

A local assembly uses trusted build inputs. Write into a new output directory only after every requested component passes checks. Verify the complete inventory and SHA-256 manifest. The checksum list detects accidental changes relative to a trusted build. Authenticating a public release requires separate release authority. No signing, tag, repository publication, tap update or automatic installation occurs here.

## Installing without a package manager

Everybody installs and updates with one command, which runs [install.sh](../../packaging/install.sh) from the release:

```sh
curl -fsSL https://github.com/mbackschat/trk/releases/latest/download/install.sh | sh
```

It needs `curl` or `wget`, and neither a login, Rust nor a checkout. It uses only plain download addresses of the release, because some [sandboxes for agents](../cookbook.md#sandbox) close the interface of GitHub. It puts the program, the manuals and the notices below `~/.local`, or elsewhere with `--to`. `--version 0.1.0` takes a certain release and `--from FOLDER` archives that lie in a folder. Everything is checked before anything is replaced, and the program is exchanged in one step, so an agent that calls it meanwhile finds the old or the new one.

A release has the archives of all three targets, their `SHA256SUMS` and `install.sh`. Only the owner publishes one.

## Package managers

The Homebrew formula selects the exact archive and digest for the supported OS and CPU. Its version is in each address, because Homebrew's audit refuses a second statement of it. Provide a native installation test. Reject unsupported platforms and ambiguous or credential-bearing source URLs. Do not select a machine by guessing. Validate the formula and stage an installation under a disposable prefix. Loading it into a real tap is a separate action.

The [npm package](../packaging.md#npm) `trk-cli` holds the same programs, for places that reach npm and not GitHub.

Linux packages contain the same bytes as the checked Linux tarballs. Place the executable in `/usr/bin`, compressed section-one manuals in `/usr/share/man/man1` and supporting files in `/usr/share/doc/trk`. Each package identifies its own architecture, revision and distro dependencies. Omit install hooks and tracker state. Installing, upgrading and removing the packages must preserve synthetic user data. Check both package metadata and installed behavior.

## Checks

| ID | Evidence |
| --- | --- |
| PK-01 | Every visible primary command has one reference page derived from current help. The main manual and direct guide links work in isolation. Detect a missing or hidden command and an obsolete option. |
| PK-02 | **Checked** with synthetic archives and with the three programs of 0.1.0, on macOS and on real Linux. Check executable target and inventory before assembly and on reading the result. Refuse missing or unexpected content, an altered file, a wrong architecture, duplicate archive entries and unsafe paths. The verified program completes a local claim and handover from outside the source tree. |
| PK-03 | **Checked with a stand-in for Homebrew. Open** (TRK-136): installation by Homebrew itself. Check formula syntax, the selected digest on all three platforms, unsupported combinations, substitutions, version and installed payload in a disposable prefix. |
| PK-05 | One command installs, updates and repeats, for the system it runs on. The archive comes from the release or a folder, with `curl` or, where only that exists, `wget`. A wrong checksum, a program that does not start or names another version and a missing archive change nothing. Another `trk` that comes first on the path is named. |
| PK-06 | The npm package holds the bytes of one checked release, runs and fetches nothing when it is installed, and starts the program for the system with all arguments and its exit status. An unknown system gets a clear message. An installation offline and without root completes a handover. |
| PK-04 | **Open** (TRK-137) Check both Debian and Fedora packages for each Linux target. Reject altered inputs. Inspect identity, dependencies, modes and installed files. Install, upgrade, rerun a local read, remove and verify retained data. Record what actually ran. |
