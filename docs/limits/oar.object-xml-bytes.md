# `oar.object-xml-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.object-xml-bytes` | 64 MiB of `objects/` member text in one OAR load | `crates/ferroan-scene/src/oar/objects.rs` | hard | no | `LoadObjects` holds every kept member's text at once in `sceneContext.SerialisedSceneObjects`. The same value as `oar.parcel-xml-bytes` over the parcel files and as `oar.object-bytes` on one member. Ferroan sums the bytes the walk kept for each member, `entry.body.len()` at `objects.rs` 420, before it parses any of them; a single member past `oar.object-bytes` is refused by the walk first. |