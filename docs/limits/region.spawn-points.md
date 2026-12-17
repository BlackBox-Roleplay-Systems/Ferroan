# `region.spawn-points`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.spawn-points` | 256 rows per region | `crates/ferroan-scene/src/settings.rs` | hard | no | `LoadSpawnPoints` reads every matching row on SQLite, MySQL and PostgreSQL, and Pin9 starts the region either way. Each read uses `LIMIT 257`. When that extra row is present, Ferroan keeps the first 256 in row order, reports the hit, and the region still starts. `StoreRegionSettings` has no cap: C# deletes the region's spawn rows and inserts every point the object holds. The writer bounds the same id, keeps the first 256 in list order, reports the hit, and stores those rows. |
