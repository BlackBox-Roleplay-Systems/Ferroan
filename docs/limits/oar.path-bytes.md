# `oar.path-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.path-bytes` | 1024 bytes | `crates/ferroan-scene/src/oar/tar.rs` | hard | no | Pin8 does not cap a member path. A GNU long name longer than this is refused before its body is read. |
