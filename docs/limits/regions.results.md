# `regions.results`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regions.results` | 1,024 rows per lookup | `crates/ferroan-services/src/regions/mod.rs`, `crates/ferroan-services/src/regions/mysql.rs`, `crates/ferroan-services/src/regions/pgsql.rs` | hard | no | `MySQLRegionData.RunCommand` and `PGSQLRegionData.RunCommand` read every matching row and the Null provider visits all of them. Each SQL provider caps its query at 1,025 rows and Ferroan refuses the whole lookup when the 1,025th arrives, so the readout reports 1,025; the Null provider, which visits every row, refuses on its 1,025th match the same way. |
