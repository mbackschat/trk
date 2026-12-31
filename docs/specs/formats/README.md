# Earlier Tracker formats

The [current contract](../format.md) defines the writer and the supported upgrade. These files describe the historical records. They do not authorize an old client to write current data.

| Format | Historical distinction | Direct migration in the current client |
| --- | --- | --- |
| [2](format-2.md) | Explicit separation from early JSON-only readers. Flat classification and a counter without allocation ranges. | 2 → 3 with a reviewed mapping and verified backup |
| [1](format-1.md) | The same version was used for two different Git representations. | None |

On a version bump, preserve the outgoing document as `format-N.md` here. Check links from its new location, identify the last writer revision, mark the supported migration and keep the new contract at the stable [format](../format.md) path. Never silently reinterpret old data under the new version.
