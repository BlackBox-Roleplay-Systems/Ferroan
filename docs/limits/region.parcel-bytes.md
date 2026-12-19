# `region.parcel-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.parcel-bytes` | 64 MiB per region | `crates/ferroan-scene/src/parcels.rs` | hard | no | Total SQLite byte lengths of the selected land and access columns except Bitmap, checked before fetching values. The region dimensions and `region.parcels` bound bitmap reads. |
