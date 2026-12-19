# `physics.steps-per-frame`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.steps-per-frame` | 16 steps per heartbeat | `crates/ferroan-physics/src/substep.rs` | hard | no | Pin8 `SubstepAccumulator.MaxStepsPerFrame` is 16. A heartbeat that would run more steps runs 16, drops the rest, and counts the frame. Ferroan reports that drop. A rate or a heartbeat that is not finite and greater than zero never asks for a step. |
