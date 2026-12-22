# `texture.bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `texture.bytes` | 64 KiB | `crates/ferroan-types/src/texture.rs`, `crates/ferroan-scene/src/prim_appearance.rs` | hard | no | OpenMetaverse does not cap a texture entry. An `ObjectImage` payload past this cap is refused and the part stays. |
