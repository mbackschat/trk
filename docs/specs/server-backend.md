# Server backend

One `trk serve` process holds the shared state for a team. This is the best backend for team work: claims take one short request, writes do not grow the project repository, and each member is identified. Its price is one machine that has to be running and reachable. Without such a machine, use [git branches](git-backend.md).

## Why this and not a hosted database

| | `trk serve` | Hosted Postgres |
| --- | --- | --- |
| To set up | Same program, one data folder | Account, database, access from every machine |
| Who may do what | A token per member. Members reach only the [storage operations](storage.md#the-contract). | Everyone has database access |
| Test without network or account | Yes | Needs a database |
| Runs without a machine of your own | No | Yes |

Choose Postgres later only if nobody wants to run a process anywhere.

## Where it can run

It needs little: a small rented server, an office machine, or one developer's computer reached through a VPN. While it is off or asleep, others can read their local copy but cannot claim or finish.

## Rules

- `trk serve --data DIR --listen ADDRESS` serves any number of trackers. Each is a [SQLite file](sqlite-backend.md) in the data folder with the same durability and daily copies. There is one implementation of storing, not two.
- `trk serve --data DIR --add-member NAME` prints a new token once. Only its hash is stored. Adding the name again replaces the token.
- Clients configure `backend = "server"` and `url = "https://…/product"`. The token comes from `TRK_TOKEN` or the user's own configuration and is never read from `.trk/config.toml`, which is versioned.
- The server listens on this machine only unless told otherwise. It speaks plain HTTP. For other machines, put a VPN or an HTTPS proxy in front. The client refuses to send a token over plain HTTP to another machine unless the tracker's settings contain `allow_http = true`, which is meant for a VPN. Over plain HTTP it also ignores proxy settings, because a proxy could read the token.
- The server stores which member sent each command. It does not run the issue rules; `trk` does, on the member's machine. A member is trusted not to bypass them, as with git.
- Trackers are addressed by name. Names contain lower-case letters, digits and dashes only, so they can never point outside the data folder.
- A server that does not accept a connection within 10 seconds, or does not answer within 30, counts as not reachable. The tracker's `timeout_seconds` replaces both.
- A request that fails before it was sent is `Unreachable`. One that fails afterwards is `Unknown`, because the server may have stored it.
- Upgrade inspection of a mapping and repair require access to retained deletion markers. The server must support conditional republication for an upgrade. An unsupported request cannot count as absence of evidence.
- SIGTERM and Ctrl-C end the server after the running requests and leave one complete file per tracker.

## Files

The server keeps contents of [attachments](issues.md#attachments) like the [SQLite backend](sqlite-backend.md#files), in a folder beside each tracker file. One request carries one content and only with a valid token. The server checks the size and the digest itself, because under a wrong name a content would stand for another one in every issue.

## Checks

| ID | Check |
| --- | --- |
| SV-01 | The [storage checks](storage.md#checks) pass with separate clients. |
| SV-02 | A missing, wrong or replaced token is denied and changes nothing. |
| SV-03 | Killing the server during writes loses no acknowledged change. After a restart, clients continue. |
| SV-04 | The client does not send its token over plain HTTP to another machine without `allow_http`. |
| SV-05 | A tracker name with other characters is refused. |

| SV-06 | If a server rejects a request for deletion evidence or republication as unknown, refuse and name the server version to check. Never proceed as if no marker existed. |
