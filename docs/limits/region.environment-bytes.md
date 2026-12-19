# `region.environment-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.environment-bytes` | 16,777,215 bytes | `crates/ferroan-scene/src/environment.rs` | hard | no | No matching cap. MySQL `MEDIUMTEXT` holds at most this many bytes. The load measures the byte length in SQL and fetches the cell only when it is within the cap. SQLite uses `length(CAST(llsd_settings AS BLOB))` because `length()` counts characters for text. PostgreSQL uses `octet_length` and MySQL uses `LENGTH`. A store of a longer value is refused before any write. |
