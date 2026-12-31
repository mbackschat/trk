# Archives and Homebrew

How to build, check, install and remove a release of `trk`, and what was decided for TRK-135 and TRK-136. The rules and check IDs belong to [Distribution](specs/distribution.md). Nothing here publishes anything.

No agent impact: no command, reply or help text of `trk` changes, and no call is added to the [agent workflow](specs/budgets.md#design-and-review). The scripts are for the person who makes a release.

## Decision

### Targets

| System | Target | Executable that is accepted |
| --- | --- | --- |
| macOS on Apple Silicon | `aarch64-apple-darwin` | Mach-O for arm64 alone, with libraries of macOS only |
| Linux x86_64 | `x86_64-unknown-linux-musl` | 64-bit ELF for x86_64, static |
| Linux arm64 | `aarch64-unknown-linux-musl` | 64-bit ELF for arm64, static |

Intel Macs, Windows and other processors are not built. The tools and the formula refuse them.

### Contents

`trk-VERSION-TARGET.tar.gz` has one top folder of the same name, and `SHA256SUMS` lies beside the archives. The verifier accepts these files and no others.

| Path | What it is |
| --- | --- |
| `bin/trk` | The program |
| `share/man/man1/trk.1`, `trk-COMMAND.1` | Manuals of the public commands, made from the real program by [manuals.py](../scripts/manuals.py) |
| `share/doc/trk/README.md` | [Install, upgrade, removal](../packaging/usage.md) |
| `share/doc/trk/LICENSE` | The license of trk |
| `share/doc/trk/THIRD_PARTY_NOTICES.txt` | Licenses of the code of others |
| `share/doc/trk/BUILD.json` | Identity of the program and the SHA-256 of every other file |

The same input gives the same bytes: entries are sorted, owner and time are zero, modes are fixed. This holds for one Python and zlib. Another zlib may compress the same content differently.

### Identity of the program

`BUILD.json` names the version of `Cargo.toml`, the target, the SHA-256 and size of the program, a package revision (1) and the source revision. The revision is a full commit hash, or `unknown` for a program that was not built by `compile`. The program carries no revision itself, so this is a statement of the builder. `trk --version` is compared with the version when the manuals are made and again by the qualification.

### Needed at run time

`git` 2.31 or newer for the Git backend. `kill` stops a `git` that hangs, `sh` opens the editor of `trk edit`, and `date` is asked if a tracker has a time zone. The toolchain and the packaging scripts are not needed.

### Privacy

No local path, user name or address of the builder may be in an archive. The check looks at every file for paths below `/Users`, `/home` and `/root`, and for the home folder, user name and Git address of the machine that runs it. A text with a finding is always refused. A program with a finding is refused unless `--allow-local-paths` is given. Then each tool repeats the finding. Such an archive is a trial on the builder's machine and must not be handed out.

Addresses of other people remain: authors in license texts, and names inside bundled certificates and code.

`cargo install` leaves such paths in the program: the one installed on 2026-12-30 held 466 below the builder's home folder. `compile` therefore builds with `--remap-path-prefix` for Rust and `-ffile-prefix-map` for the C code of SQLite and ring. On 2026-12-30 the macOS program built this way had none of these paths left. On 2026-12-31 the same held for both Linux programs.

### Licenses

trk is under the [MIT license](../LICENSE), which every archive has in it.

The notices are derived at each build for the code that is linked: `cargo metadata --offline --locked` for the target, without build, test and macro dependencies, and the texts from the crate archives that match `Cargo.lock`. A linked dependency without a text needs a reviewed exception with its reason in [notices.py](../packaging/notices.py). None is needed today. A license outside the reviewed list stops the build.

SQLite, the source notices of ring, the Rust standard library, compiler-builtins and, for Linux, musl 1.2.5 have their own sections. The two [bundled texts](../packaging/licenses/compiler-builtins-1.98.1-LICENSE.txt) and [musl notices](../packaging/licenses/musl-1.2.5-NOTICES.txt) come from the mdrun packaging, are pinned by checksum and were reviewed there for Rust 1.98. Another release line of Rust stops the build.

Built on a Mac, the only C library within reach is the one of Rust. **Open** (TRK-137): for a build on Linux nobody has proven with a link map that the program holds this musl and not that of the system. mdrun checks this.

### Compared with mdrun

| From mdrun | Here |
| --- | --- |
| Three targets, one tar.gz each, Homebrew formula from checked digests | Taken over |
| Notices from locked crate archives, separate toolchain notices | One file, derived at each build instead of a checked-in copy |
| Disposable Homebrew installation in the check | Not used: it changes the installation. Homebrew only reads the formula |
| DEB and RPM | Later, TRK-137 |
| Python wheel and SDK | Not applicable |

### Ways that are not offered

Decided on 2026-12-31. The script serves every distribution with one command, and Homebrew serves macOS and Linux.

| Way | Why not now | What would change it |
| --- | --- | --- |
| crates.io, PyPI | The name `trk` belongs to others there. Each adds an upload, a login and a check to every release. `cargo install --git` already serves people with Rust. | Users who ask |
| Every release on npm | The [package](#npm) needs an upload by the owner each time | Users who cannot open the [two hosts](cookbook.md#sandbox) of the script |
| DEB and RPM | A download and one more command, for the same static program | Companies that install only through the package manager |
| Container image | One program needs none: a Dockerfile runs the [script](cookbook.md#sandbox) | – |
| Main catalog of Homebrew | It takes only projects that are known well enough | About 75 stars |

The name `trk-cli` was free at all three registries on 2026-12-31. None of them lets anybody reserve a name: [npm](https://docs.npmjs.com/policies/disputes), [crates.io](https://crates.io/policies) and [PyPI](https://peps.python.org/pep-0541/) forbid packages that only hold one. Only publishing a working `trk` takes it. So the owner published 0.2.0 on npm on that day, once.

## Build

Needs Python 3.11 or newer, the Rust toolchain of the program, `rustc` on the path and a filled Cargo cache. Run from the repository root. `dist/` is ignored by Git.

```sh
python3 -B packaging/distribution.py compile aarch64-apple-darwin
python3 -B packaging/distribution.py build aarch64-apple-darwin=target/aarch64-apple-darwin/release/trk --source-revision HASH --output dist/mac
```

`compile` refuses uncommitted changes, runs `cargo build --release --locked --target T` with the remapping above and prints the program and `HASH`. Each Linux target needs `rustup target add T`. A Mac builds them too, without Docker: `compile` then links with the linker and the musl of Rust itself, so no other C library gets in, and takes the C compiler for SQLite and ring from a fixed release of zig, which [uv](https://docs.astral.sh/uv/) keeps in its cache and does not install ([zig.sh](../packaging/zig.sh)). On Linux of the same processor it uses `musl-tools`. The notices must be made where the program was compiled, or with the same Rust: a program of another compiler commit is refused. For a program that does not run on the building machine add `--manuals-from PATH`, a `trk` of the same source that does.

One call can take several `TARGET=PATH` pairs. It writes a new folder only after all of them passed. To join folders from several machines, copy the archives into one and concatenate their `SHA256SUMS`.

## Check

| Command | What it does |
| --- | --- |
| `python3 -B packaging/distribution.py verify ARCHIVE` | Checksum, exact contents, links and paths, target of the program, privacy, order, owner, mode and time |
| `python3 -B packaging/qualify.py ARCHIVE` | Verifies, unpacks into a temporary folder with an empty home and only `trk` and `git` on the path, then runs version, help, guide, a whole handover on SQLite and `man -M`. Removes the folder |
| `python3 -B packaging/verify_homebrew.py FORMULA DIST` | See [Homebrew](#homebrew) |
| `python3 -B -m unittest discover -s packaging` | Tests with small synthetic programs and archives, also of `install.sh` with a stand-in for GitHub |

`qualify.py` exits with 0 only if every check ran and passed, with 1 after a failure and with 3 if something was `not run`. An archive for another system is verified and not run. Both checks need this checkout.

The checksums detect accidents, not forgery. From the first release that the [workflow](#making-a-release) has built, GitHub keeps a signed proof of the commit and the workflow for each file. `gh attestation verify FILE --repo mbackschat/trk` checks it. The programs themselves are not signed for macOS.

## Install, upgrade and removal

People use [one command](specs/distribution.md#installing-without-a-package-manager), which runs [install.sh](../packaging/install.sh). `sh packaging/install.sh --from dist/all --to /tmp/trial` tries a release before it is published. The commands for doing it by hand are in the [usage text](../packaging/usage.md), which travels in it.

Limits:

- Removal keeps the data: `~/.local/share/trk` (or `$XDG_DATA_HOME/trk`), the `.trk` folders, tracker branches and databases, and settings of agents.
- An upgrade by hand does not delete manuals of commands that no longer exist.
- An older `trk` may refuse a tracker that a newer one has [upgraded](specs/trackers.md#checking-an-upgrade). Installing an old archive is no rollback of data.
- The macOS program is signed only by the linker and not notarized. macOS may block it after a download with a browser. Not tried.

## Homebrew

```sh
python3 -B packaging/distribution.py formula dist/all --url https://HOST/PATH --homepage https://HOST/PAGE --output dist/trk.rb
python3 -B packaging/verify_homebrew.py dist/trk.rb dist/all
```

The generator verifies all three archives, requires that they are of one build and refuses any other entry in `SHA256SUMS`. The address must be `https` or `file` without user, query or fragment. Credentials never go into a formula. An Intel Mac gets "The arm64 architecture is required for this software."

The formula has no `version` line, because Homebrew reads the version from the address and `brew audit` refuses a second statement. It names the MIT license. It names `uses_from_macos "git", since: :monterey`. Homebrew formulae rarely name `git`, only if the system's may be too old: that is the case here for older macOS and for Linux, where 2.31 is not certain. Its `test do` block runs a handover on SQLite without network.

The verification runs `ruby -c`, matches address and digest of each platform with its archive, lets [a stand-in](../packaging/homebrew/standin.rb) run install and test into a throwaway folder, and asks Homebrew itself what it reads from the formula, with the network and writes to Homebrew forbidden. The stand-in is not Homebrew.

Use it later as follows. These commands change the Homebrew installation and were not run.

```sh
brew tap-new OWNER/TAP --no-git
cp dist/trk.rb "$(brew --repository OWNER/TAP)/Formula/"
brew audit --strict OWNER/TAP/trk
brew install OWNER/TAP/trk
brew test OWNER/TAP/trk
brew upgrade OWNER/TAP/trk
brew uninstall OWNER/TAP/trk
```

`brew upgrade` sees only a new version or package revision. After a rebuild of the same version pass `--package-revision 2` to `build`. The formula then has `revision 1`, because Homebrew counts from 0. `brew uninstall` removes program, manuals and documents and keeps the data.

## npm

`python3 -B packaging/npm.py dist/VERSION` writes `trk-cli-VERSION.tgz` beside the archives. It publishes nothing. The command stays `trk`.

| Decision | Reason |
| --- | --- |
| One package with all three programs, about 22 MB | One name and one upload. The usual way, a package for each system behind a small one, breaks with `--omit=optional`, and a proxy that holds back new versions can let the parts through at different times. It pays for programs that are much larger. |
| A shell script starts the program | Node.js alone would add about 34 ms to each call, the script adds about 15 (Mac, 2026-12-31) |
| No script at installation and no dependency | Sandboxes forbid scripts of packages and unknown hosts |
| No update by `trk` itself | Some proxies hold back versions younger than 7 days |

The owner uploads it with `npm publish dist/VERSION/trk-cli-VERSION.tgz`. npm shows the mail address of the account to everybody. A version can never be uploaded a second time with other content. After the first upload npm listed only `0.0.0-stage`, a placeholder of its own, for a few minutes.

## What ran and what did not

On 2026-12-30 on an Apple Silicon Mac, and on 2026-12-31 for [release 0.1.0](https://github.com/mbackschat/trk/releases/tag/v0.1.0).

| Check | Result |
| --- | --- |
| macOS archive from the installed program, built twice | Same SHA-256, about 2 s each, 6.5 MB |
| Verifier on it | Refused without `--allow-local-paths` for 466 paths, the home folder and the user name. Passed with it |
| Qualification on it | 7 checks passed in 1.7 s |
| Install, upgrade and removal commands of the usage text, temporary home | Ran. The database stayed |
| Notices for both Linux targets | Generated, without an executable |
| Formula for this archive and two synthetic Linux archives | `ruby -c`, three platforms, refusal of Intel, stand-in install and test, reading by Homebrew passed |
| `compile` for macOS at revision `411c633`, then archive, verifier and qualification | No local path, accepted without `--allow-local-paths`, 52 files, 6.6 MB, 7 checks passed in 1.5 s |
| 0.1.0, `compile` for all three targets on the Mac | About 90 s each. No local path in any of them, 57 files in each archive, 7.0 to 7.7 MB |
| 0.1.0 on real Linux, x86-64 and ARM: Debian 13, Fedora 45 and Alpine, small images | [All six passed](https://github.com/mbackschat/trk/actions/runs/52965911783): installation, update, a handover on SQLite and one with a shared Git repository. The first run found two faults of the script on Fedora, which were corrected before the release |
| 0.1.0 from its public address into an empty home folder on the Mac | Installed, then "up to date" |
| 0.1.0 with `brew install` from the tap on the Mac | Installed and used, then removed |
| 0.2.0, `compile` for all three targets on the Mac, one after the other | 9 minutes in all, 57 files in each archive, 7.1 to 7.7 MB, no local path |
| 0.2.0 on real Linux, x86-64 and ARM: the three images as before, and the [npm package](#npm) on Ubuntu 24.04, offline and without root | [All eight passed](https://github.com/mbackschat/trk/actions/runs/52987066180) |
| 0.2.0 on the Mac: public command in an empty home folder, `brew install` from the tap, npm package | Each installed and answered as 0.2.0 |
| 0.2.0 from npm on the Mac: `npm install -g trk-cli` without a login, into an empty folder | The same bytes as the package built here, and a handover on SQLite. The file could be fetched about 7 minutes after the upload |
| The [workflow](#making-a-release), with the version still at 0.2.0 | [Passed from start to finish](https://github.com/mbackschat/trk/actions/runs/53029429796) in its fourth run: the complete check on Linux and macOS in 3 and 7 minutes, all builds in 14, eight installations. Of all six files the origin was proven, and `verify` accepted the archives on the Mac |
| `brew style`, `brew audit`, `brew test` | Not run: they download Ruby gems, and rubygems.org did not answer on 2026-12-31. The test block of the formula passed with the stand-in |
| `brew install` on Linux, mise, OpenShell, Enclave | Not run |

## Making a release

The complete check and the builds run on GitHub, whose standard machines are free for public repositories (decided on 2026-12-31). On the owner's Mac they took 13 and 9 minutes.

1. Set the version in `Cargo.toml` and `Cargo.lock`, run the tests of what has changed and `scripts/check.sh linux`, which finds here what does not compile there. Commit, and push once the owner agrees.
2. Start the workflow [Release candidate](../.github/workflows/release.yml) by hand: `gh workflow run release.yml`. It runs `scripts/check.sh` on Linux and macOS, builds the three programs, packs and verifies them, makes the [npm package](#npm), and installs and uses all of it on Debian, Fedora, Alpine, Ubuntu and macOS ([smoke.sh](../packaging/smoke.sh)). Nothing else starts it. It can read the repository and sign where the files come from, and it cannot publish. Macs are sometimes scarce there: a job that got none ends as cancelled after 15 minutes. `gh run rerun RUN --failed` repeats only such jobs and keeps the rest.
3. If everything passed, fetch the files with `gh run download RUN --name release --dir dist/VERSION`. `verify` each archive here as well, because only this computer knows the names that must not be in it, and check the [origin](#check).
4. Publish the release `vVERSION` from that commit with the three archives, `SHA256SUMS` and `install.sh`. Try the command from its public address.
5. Write the formula with `--url https://github.com/mbackschat/trk/releases/download/vVERSION` and put it into the tap.
6. Only if the owner wants this version on npm: let the owner upload the package.

Without GitHub everything can be done here: run `scripts/check.sh` once, `compile` each target, then one `build` with all three.
