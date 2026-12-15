# `presence.row-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `presence.row-bytes` | 16 KiB per Presence row, field selector or lookup value | `crates/ferroan-services/src/presence/mod.rs`, `crates/ferroan-services/src/presence/mysql.rs`, `crates/ferroan-services/src/presence/postgres.rs` | hard | no | Null has no byte limit. The row budget counts allocated UTF-8 string capacity for the user ID and all additional field keys and values. Queries check the selector and value individually. |
