# `iar.members`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.members` | 262,144 | `crates/ferroan-scene/src/oar/tar.rs` (the shared reader, with the IAR caps) | hard | no | The IAR walk reads one session per load. The same value as `oar.members`. Pin9 does not cap the member count. A member the walk ignores (`userprofiles/`, a GNU long-name carrier) still counts. The IAR walk's three per-member buffers — the deferred-link list, the archived-id map and the link-folder map — each hold up to this many entries, and `iar.load-items`'s row names this one as the bound on them. |
