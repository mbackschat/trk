# trk

The project task tracker for coding agents. It gives each agent the next issue, keeps two of them from working on the same one, and accepts work only with its evidence.

```sh
npm install -g trk-cli
trk --version
trk guide
```

The command is `trk`. It runs on macOS with Apple silicon and on every Linux distribution, x86-64 or ARM. The programs are in this package: nothing is downloaded or run when it is installed, and it needs neither root nor Node.js to work. A tracker in Git needs Git 2.31 or newer.

This package is for places that reach npm but not GitHub, such as sandboxes for agents. **It does not get every release.** The newest version, the documentation and other ways to install are at [github.com/mbackschat/trk](https://github.com/mbackschat/trk).
