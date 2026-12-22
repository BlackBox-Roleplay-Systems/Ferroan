# `physics.step-providers`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.step-providers` | box slots (configured `MaxBodies` less one, 65,535 by default) | `crates/ferroan-physics/src/native.rs` | hard | `[Jolt] MaxBodies` | No matching cap: C#'s provider list does not cap (`JoltPhysicsBackend.StepProviders.cs` 57, the array grows by one per attach). Ferroan bounds the list before it grows, at the same box slots the scene's body admission stops at: an attach past the cap is refused with `NativeError::Bounds`, reported here, and the providers already attached stay. A region's provider count stops at its body count long before this. |
