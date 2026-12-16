# `oar.control-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.control-bytes` | 8 MiB | `crates/ferroan-scene/src/oar/tar.rs` | hard | no | A kept `archive.xml` above this is refused before its body is read. `oar.member-bytes` is checked first. A skipped member is not subject to this cap. Pin8 has no such cap. |
