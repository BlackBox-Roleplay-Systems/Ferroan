# `iar.save-path-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.save-path-bytes` | 1024 bytes | `crates/ferroan-scene/src/iar/save.rs` | hard | no | One IAR save member path. `CreateArchiveFolderName` (558–565) and `CreateArchiveItemName` (573–580) put the escaped node name, the `__` separator and the id into the path, so a long folder or item name reaches the tar header's 100-byte name field and the GNU long-name member past it; the pin caps nothing and `iar.path-bytes` allows the same 1024. The same value as `oar.save-path-bytes` and `iar.path-bytes`. |
