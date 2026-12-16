# `region.agent-animations`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.agent-animations` | 254 animations besides the default per avatar | `crates/ferroan-scene/src/animation.rs` | hard | no | `AnimationSet` has no cap, and `AgentData` from a neighbour is read whole (`FromArray`). `AvatarAnimation` counts its animation blocks in a byte, so Ferroan keeps the default and at most 254 others: a returning `UpdateAgent`'s `animations` past that are dropped, and so is an add past it, each with a readout. The default animation and the motion state are always applied. |
