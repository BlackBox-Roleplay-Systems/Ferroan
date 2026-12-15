# `iar.load-folders`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.load-folders` | 65,536 folders placed in one IAR load | `crates/ferroan-scene/src/iar/mod.rs` | hard | no | `InventoryArchiveReadRequest.CreateFoldersForPath` calls `AddFolder` for every path component without a count bound, and the plan's Bounds section names the IAR load folder count. The same value as `oar.parcels`. Ferroan refuses the load at the folder past it, after the folders before it are placed, as a mid-load throw leaves the pin's partial placement. |
