# `physics.material-batch`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.material-batch` | the scene's box slots, 65,535 entries by default | `crates/ferroan-physics/src/native.rs`, `crates/ferroan-physics/src/thread.rs` | hard | `[Jolt] MaxBodies`, as `physics.scene-bodies` | C# has no batch API: the setters are per-prim properties (`JoltPrim.Friction`, `Restitution`, `SetMaterial`, `Density`, `GravModifier`, `JoltPrim.cs` 1292–1447), and one call moves one prim. Ferroan's six batch material APIs — the pair batch and the five setter batches — are its own surface, and each entry does native work: a non-physical part's entry runs the `WakeWhatRestsOn` collide query (`JoltScene.cs` 3439–3465). A batch larger than the table, which could never have all of its entries find their prim, is refused with `NativeError::Bounds` before any setter runs and stores nothing. |
