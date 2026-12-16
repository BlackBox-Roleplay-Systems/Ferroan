# `region.npc-appearance-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.npc-appearance-bytes` | 1 MiB total appearance bytes per NPC create or NPC appearance change | `crates/ferroan-scene/src/npc.rs` (the bound), `crates/ferroan-scene/src/frame.rs` (both doors) | hard | no | No matching cap: the pin's module reads no cap off the `AvatarAppearance` it copies (`NPCModule.cs` 137–139, 204–212). Ferroan bounds the visual-parameter and baked-texture bytes before it keeps them, at the same 1 MiB the avatar service puts on stored appearance rows (`avatar.row-bytes`). Each door charges the total under its own route, `npc.create` and `npc.set-appearance`. |
