# `bakes.id-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bakes.id-bytes` | 255 bytes | `crates/ferroan-services/src/bakes.rs` | hard | no | Ferroan also requires portable names for the leaf and each directory component (D98, TB132). Invalid paths receive 500 before file access. The region sends a 36-character agent UUID. |
