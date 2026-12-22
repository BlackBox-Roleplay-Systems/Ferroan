# `physics.asset-hull-limit`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.asset-hull-limit` | 256 hulls and 256 points per hull | `crates/ferroan-physics/src/cook_select.rs`, `crates/ferroan-physics/src/native/shapes.rs` | hard | no | Pin9 rejects the entire asset hull list and tries the mesh points. The hull compound cook bounds the hull list at 256 before it grows and reports this limit: an asset hull list holds at most 256 hulls, the extent `cook_select.rs` refuses past, and a prim's cells never exceed 64 (`physics.prim-cells`). |
