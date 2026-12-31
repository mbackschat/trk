# trk

`trk` is the project task tracker for coding agents, from [github.com/mbackschat/trk](https://github.com/mbackschat/trk), under the MIT license in `LICENSE` beside this file. `THIRD_PARTY_NOTICES.txt` has the licenses of the code of others in it.

`BUILD.json` beside this file names the version, the target, the source revision and the SHA-256 of the program.

## Needed to run

| Program | For |
| --- | --- |
| `git` 2.31 or newer | The Git backend |
| `sh`, `kill` | `kill` stops a `git` that hangs. `sh` opens the editor of `trk edit` |
| `date` | Only for a tracker that has a time zone |

## Install

Check the archive against `SHA256SUMS`, unpack it and copy the three parts below a folder of your choice. `~/.local` is an example.

```sh
shasum -a 256 -c SHA256SUMS --ignore-missing
tar -xzf trk-VERSION-TARGET.tar.gz
install -d ~/.local/bin ~/.local/share/man/man1 ~/.local/share/doc/trk
install -m 755 trk-VERSION-TARGET/bin/trk ~/.local/bin/
install -m 644 trk-VERSION-TARGET/share/man/man1/*.1 ~/.local/share/man/man1/
install -m 644 trk-VERSION-TARGET/share/doc/trk/* ~/.local/share/doc/trk/
trk --version
man -M ~/.local/share/man trk
```

Put `~/.local/bin` on your `PATH`. On Linux use `sha256sum -c SHA256SUMS --ignore-missing`.

## Upgrade

Stop `trk serve` first. Then install the newer archive over the old files with the same commands. Manual pages of commands that no longer exist stay until you remove them. Read the notes of the new version about the format of a tracker: `trk upgrade` previews a change and changes nothing.

## Remove

```sh
rm ~/.local/bin/trk ~/.local/share/man/man1/trk.1 ~/.local/share/man/man1/trk-*.1
rm -r ~/.local/share/doc/trk
```

Your data stays: the folder `~/.local/share/trk` (or `$XDG_DATA_HOME/trk`), the `.trk` folders of your projects, the branch or database that holds a tracker, and any setting you added for your agent.
