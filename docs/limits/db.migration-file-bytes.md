# `db.migration-file-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `db.migration-file-bytes` | 1 MiB | `crates/ferroan-db/src/migrations.rs` | hard | no | Tranquillity reads `*.migrations` out of its own assembly as embedded resources (`Migration.cs` 358), so at Pin10 `7dbaf74dd6` they are the sizes it ships: the largest is `RegionStore.migrations` at 46,961 bytes. `store_versions_in_dir` re-reads a directory on disk, where a hand-edited or corrupt resource is any size, and the unfixed read was unbounded — a 64 MiB resource produced a 67,109,058-byte error string (Q587). The declared length is checked before the buffer grows and the reader is capped again. 1 MiB is 22 times the largest file at the pin. |
