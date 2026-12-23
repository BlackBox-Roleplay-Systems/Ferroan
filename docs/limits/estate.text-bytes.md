# `estate.text-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `estate.text-bytes` | 255 bytes per SQLite settings cell and per `estateban.banTime` | `crates/ferroan-scene/src/estate_store.rs`, `crates/ferroan-services/src/estate/store.rs` | hard | no | SQLite has no TEXT cap. MySQL `EstateName` is `varchar(64)` and `AbuseEmail` is `varchar(255)`, so a name of 65 to 255 bytes is refused by MySQL and not by this bound. Ferroan measures `length(CAST(col AS BLOB))` for every `estate_settings` cell and for `banTime` before it reads them as text. A missing cell counts as zero, because SQLite's multi-argument `max` is NULL when any argument is NULL. It refuses the same size on write and does not put the cell text in the error. |
