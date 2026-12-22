# `region.unreadable-prims`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.unreadable-prims` | 100,000 prim rows (the `region.objects` value) | `crates/ferroan-scene/src/objects.rs` | hard | no | Pin10's SQLite load keeps the stored text of each unreadable root, and its MySQL load stops on a row it cannot build; neither has a cap. Ferroan skips a row it cannot build. The SQLite load keeps that row for its link number and the root test, and the MySQL load keeps the group id of an unreadable root. Those rows do not count toward `region.objects`, so a region of unreadable rows could grow that state with no prim loaded. Ferroan refuses the load once rows it could not build pass the configured `region.objects` value. The PostgreSQL load keeps only the last skipped group and is not counted. |
