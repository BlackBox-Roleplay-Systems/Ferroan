# `regions.field-types`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regions.field-types` | 1,600 column entries per realm | `crates/ferroan-services/src/regions/pgsql.rs` | hard | no | The pin's `LoadFieldTypes` reads the realm's `INFORMATION_SCHEMA` column rows with no cap, and PostgreSQL itself lets a table hold at most 1,600 columns, so a realm's map cannot legitimately grow past the bound. Ferroan caps the query at 1,601 rows and refuses the map when the 1,601st entry would be stored, so the readout reports 1,601; a same-named table in two schemas, which the pin's query does not filter out, is kept once (TB283). |
