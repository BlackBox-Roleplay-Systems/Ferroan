# `physics.shape-slots`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.shape-slots` | 16,777,216 handle slots | `crates/ferroan-physics/src/native/shapes.rs` | hard | no | No matching cap: C# packs the slot into 24 bits with no check (`JoltPhysicsBackend.cs` 5423), and a slot at or past that field would overlap the generation bits, so a returned handle could name a different shape. The shape table refuses the next registration at the cap, destroys the shape it just cooked and keeps every existing handle valid. A region's shape count stops at its body and cell caps long before this. |
