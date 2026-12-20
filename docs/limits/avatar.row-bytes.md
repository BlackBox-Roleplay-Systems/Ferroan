# `avatar.row-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `avatar.row-bytes` | 1 MiB total name and value bytes per principal read, typed conversion or service write | `crates/ferroan-services/src/avatar/store.rs`, `crates/ferroan-services/src/avatar/service.rs` (`check_fields`), `crates/ferroan-services/src/avatar/appearance.rs` | hard | no | Pin8 reads the full values. Ferroan leaves oversized cells in the database and reports a lower bound for a single oversized cell. Appearance cleanup and item removal count only names. The HTTP form byte limit applies before the service checks a write. |
