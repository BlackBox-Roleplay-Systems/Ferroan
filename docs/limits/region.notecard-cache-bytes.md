# `region.notecard-cache-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.notecard-cache-bytes` | 8 MiB | `crates/ferroan-scene/src/notecard.rs` | soft | no | The pin's cache has no byte bound (Q375). Ferroan charges every stored card its text bytes plus 32 bytes per line and refuses to store a card that would take the cache past 8 MiB; the card is still answered from its fetch, reported here. An asset body itself is bounded by `asset.remote-body` (16 MiB) before the parse. |
