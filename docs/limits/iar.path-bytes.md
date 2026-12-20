# `iar.path-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.path-bytes` | 1024 bytes | `crates/ferroan-scene/src/oar/tar.rs` (the shared reader, with the IAR caps) | hard | no | The same value as `oar.path-bytes`. A GNU long name longer than this is refused before its body is read. |
