# `physics.mesh-points`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.mesh-points` | 65,536 vertices, triangles and hull points in one decoded asset | `crates/ferroan-physics/src/mesh.rs`, `crates/ferroan-physics/src/native/shapes.rs` | hard | no | `Meshmerizer` does not cap the lists it builds. One submesh addresses vertices with a `u16`, so 65,536 is that index space counted across vertices, triangles and hull points together. The count is checked before those buffers grow. A decode past it is a refused asset, not an empty mesh. Inflated bytes stop at `llsd.parsed-bytes` before the inflate buffer grows. The mesh cook counts the vertices and triangles it is given together against the same cap before the index copy and the triangle list grow; the two-sided copies double the list, not the asset's counts. |
