# `physics.mesh-asset-failed`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.mesh-asset-failed` | 256 distinct failed assets remembered | `crates/ferroan-physics/src/mesh_cache.rs` | hard | no | C# remembers every failed asset for the retry window and never forgets its log line (`JoltScene.cs` 2086–2087, 2176–2189). A failure past the bound is not remembered and is reported: the next prim that needs that asset asks again at once. The waiting list still drains. A retried asset keeps its log flag and one slot, so the bound counts every distinct asset the cache has remembered. |
