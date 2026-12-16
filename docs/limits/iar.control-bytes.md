# `iar.control-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.control-bytes` | 8 MiB | `crates/ferroan-scene/src/iar/load.rs` | hard | no | The IAR walk's `archive.xml` member. `LoadControlFile` (`InventoryArchiveReadRequest.cs` 574–592) reads the body whole, decodes it as ASCII and parses it into a tree; the pin caps nothing and `iar.member-bytes` allows 1536 MiB. The same value as `oar.control-bytes`: the file is the pin's own small version document. Ferroan refuses on the declared size before the body is read; a negative size is left for the read, which reports the pin's count text. |
