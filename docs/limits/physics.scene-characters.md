# `physics.scene-characters`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.scene-characters` | 256 live characters | `crates/ferroan-physics/src/native/avatar.rs` | hard | no | Ferroan bound; Pin9 has no count check — `_characters` is a `HandleTable` that doubles its slot array when full (`JoltPhysicsBackend.cs` 5388-5420) — so an arrival flood would grow a controller, two cooked capsule shapes and a query marker per character without bound. `CreateCharacter` refuses a character past 256 with `Bounds` before any allocation and stores nothing for it; the depth matches `physics.request-queue`. Removal frees the slot, so the bound counts live characters, not arrivals. A character's query marker counts against `physics.scene-bodies` as well. |
