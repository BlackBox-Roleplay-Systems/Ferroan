# `presence.results`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `presence.results` | 1024 rows per provider field lookup | `crates/ferroan-services/src/presence/mod.rs`, `crates/ferroan-services/src/presence/mysql.rs`, `crates/ferroan-services/src/presence/postgres.rs` | hard | no | Null, MySQL and PostgreSQL return every match. Ferroan refuses the whole lookup on the 1025th match. Each SQL provider limits the query to 1025 rows. Delete and region logout visit all matches. |
