# `oar.members`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.members` | 262,144 | `crates/ferroan-scene/src/oar/tar.rs` | hard | no | Pin8 does not cap the member count. A late control file starts a new count, so an archive at the limit can still be read twice. |
