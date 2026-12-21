# `physics.scene-ray-hits`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.scene-ray-hits` | 256 distinct hits per query | `crates/ferroan-physics/src/thread.rs` | hard | no | Larger caller spans are refused. Coincident hits on one body use one output slot. |
