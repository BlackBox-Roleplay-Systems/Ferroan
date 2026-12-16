# `physics.prim-cells`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.prim-cells` | 64 convex cells in one prim | `crates/ferroan-physics/src/hull_cells.rs` | hard | no | `PrimHullCells.MaxCells` is 64. A fine 30/30 split past 64 is coarsened, and every candidate `Build` would cook stays within 64. Asking to materialise a split past 64 reports this limit and returns nothing, not a partial compound. The cook and the volume pick are P3.71. |
