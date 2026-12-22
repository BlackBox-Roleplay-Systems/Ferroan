# `extra.bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `extra.bytes` | 64 KiB | `crates/ferroan-types/src/extra.rs`, `crates/ferroan-scene/src/xml.rs` | hard | no | Extra parameters are not capped. An `ObjectExtraParams` payload, the stored blob and the re-encoded blob refuse past this cap. |
