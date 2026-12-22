# `region.parcels`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.parcels` | 65,536 stored parcels per region | `crates/ferroan-scene/src/parcels.rs` | hard | no | Pin8 loads the matching land rows. Ferroan counts matching rows before reading their bitmaps. SQLite returns at most one byte per eight region cells from each bitmap (128 KiB for a 4096 m square region). Each prefix is applied to the cell map as its parcel is loaded. |
