# `physics.mesh-asset-waiting`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.mesh-asset-waiting` | 256 distinct assets with prims waiting | `crates/ferroan-physics/src/mesh_cache.rs` | hard | no | C# does not cap this map (`JoltScene.cs` 2085); the depth matches `physics.request-queue`. A request for one more distinct asset is refused: no asset request is issued, the prim stays a box, and the refusal is reported. Prims already waiting for that asset still cook when its answer arrives. |
