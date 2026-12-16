# `oar.save-member-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.save-member-bytes` | 1,610,612,736 bytes (1536 MiB) | `crates/ferroan-scene/src/oar/save.rs` | hard | no | One member body of a saved OAR. `TarArchiveWriter` declares a size as an `int`, so a body over 2 GiB would wrap into a negative octal field. The same figure as `oar.member-bytes`. Checked before the body is written. The byte size of one whole OAR is a later bound, on P5.65, once the asset members make a total meaningful. |
