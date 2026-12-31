# Use the tracker from other programs

Status: under discussion, an idea of the owner from 2026-12-29. Nothing here is approved or planned. [See and steer the work on one screen](interactive-views.md) proposes the first layer, the operations, with a terminal view as its first client. This proposal then only covers programs outside `trk`.

## Problem

A frontend, an editor extension or a script has to start `trk` for each action and read text meant for agents. `--json` covers reads, but most changes reply with a line of text. A program cannot keep a view open, cannot tell "refused" from "stored, reply lost" except by exit code, and pays a process start per call. Three postponed ideas need the same missing piece: the MCP server (TRK-36), the web board (TRK-37) and issue events (TRK-97).

## Which layer to open

| Layer today | What it guarantees | Suitable for others |
| --- | --- | --- |
| `storage`: records and conditional commits | Nobody overwrites a change unseen | **No.** It knows no issue rules. A client could close claimed work or claim twice. |
| `rules`: decisions on a state | Valid issues, claims and dependencies | Not alone. It neither stores nor repeats. |
| `tracker`: local copy, retries, recovery after a lost reply | One stored result per request | Not alone. Waiting notes, unread feedback and sessions are handled above it, in `src/cli/session.rs`. |
| **Operations**, today mixed into the commands | All of the above, plus notes, sessions and authority | **Yes**, once separated from printing |

So the SDK opens the tracker *below the command line but above the rules*. The command line becomes its first client, which keeps both from drifting apart.

## Proposed design

**1. Operations.** One typed request and one typed outcome per user action. No text, no exit codes.

```rust
pub struct Request<T> { pub key: String, pub actor: Actor, pub operation: T }
pub enum Outcome<T> {
    Stored { value: T, revision: String },
    Refused { reason: String, issues: Vec<u64> },
    Unknown { retry: String }, // repeat with the same key
    Unreachable { waiting: bool },
}
```

**2. `trk api`.** A local process that reads one JSON request per line and answers with one JSON line. It works from every language, needs no port or token, and ends with its caller.

```json
{"id":1,"op":"hello","api":1}
{"id":2,"op":"list","filter":{"state":["todo"]},"fields":["number","title"],"limit":50}
{"id":3,"op":"edit","key":"board-7","edits":[{"id":17,"priority":"high","was":{"priority":"low"}}]}
```

```json
{"id":3,"stored":true,"revision":"3f9a1c0b","issues":[{"number":17,"priority":"high"}]}
```

**3. Clients.** Thin typed packages, generated from one JSON Schema that `trk api --schema` prints. They start the process, match replies and types, and contain no rules.

## Required behavior

- **Same rules, same authority.** A client acts as a member, an agent or a session, exactly like the command line. A program cannot declare itself a person to pass a check meant for people.
- **Truthful outcomes.** "Stored" only after the backend confirmed it. An unknown outcome names the key to repeat, and the repetition stores nothing twice.
- **Few pushes.** Several edits, creations or handovers fit in one request and one publication. A client cannot switch this off, and a loop of single changes gets the same advice as on the command line.
- **Reading is local.** Lists and issues come from the local copy, with its age. `changes` returns what differs since a revision. It asks the backend at most every 30 seconds, however many views are open.
- **Compatibility.** `hello` negotiates the version. New fields may appear at any time, a removed or changed one needs a new version. The previous version stays for one release.

## Optional later

A stable Rust crate for programs that embed the tracker. MCP as an adapter over the same operations. HTTP for a browser, which needs its own decision about login, origin checks and exposure. Push events instead of `changes`.

## Excluded

Access to `storage` or to the files and tables behind it, plugins inside `trk`, a query language, and a second implementation of the rules in another language.

## Alternatives

| Alternative | For | Against |
| --- | --- | --- |
| Only complete `--json` for every command | Smallest step, useful at once | A process per call, no open view, outcomes stay exit codes |
| Rust crate first | Fast, typed | Serves Rust only, and freezes internal types early |
| HTTP first | Browsers connect directly | Login and exposure before the first useful client |
| Document the storage format for direct use | No work on an interface | Lost changes and double claims, see above |

## Who gains, and what it costs

For a frontend the gain is clear. For agents it is **Open**: a shell call of `trk` is already one tool call with a short reply, and an SDK adds documentation to read. It can pay off when an agent writes a program that makes many decisions in one tool call. The command line therefore stays the way for agents until a measurement shows otherwise. The main cost is separating operations from about 6,800 lines of command code, and a contract that later changes must respect.

## Questions for the owner

1. **Which program comes first?** Recommended: a small read-and-edit board (TRK-37) as the test client. Without a real client the interface would be guesswork. An editor extension you want sooner would tip it.
2. **How far now?** Recommended: separate the operations only along with tasks that change this code anyway, and start `trk api` when the first client is wanted. A second program that already parses `trk` output would tip it towards now.
3. **Public or internal?** Recommended: internal and marked unstable until one client has used it for a while. Publication is a separate decision.

## Checks, if approved

| ID | Check |
| --- | --- |
| SD-01 | The same operation through the command line and `trk api` gives the same stored issue and history on every backend. |
| SD-02 | After an interruption at any point, a repetition with the same key reports the one stored result. |
| SD-03 | A client without authority is refused as on the command line, including a program that claims to be a person. |
| SD-04 | Twenty edits in one request are one publication. Ten open views cause at most one fetch in 30 seconds. |
| SD-05 | A client of the previous version works, and an unsupported one gets a clear refusal before anything is stored. |
| SD-06 | An agent task with and without the SDK, compared by total tokens and tool calls. |
