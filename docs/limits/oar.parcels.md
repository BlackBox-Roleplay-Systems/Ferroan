# `oar.parcels`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.parcels` | 65,536 parcel files in one OAR load | `crates/ferroan-scene/src/parcels/oar.rs` | hard | no | `LoadParcels` reads every `landdata/` file. The same value as `region.parcels`. Ferroan refuses the load's parcels before reading any; nothing is installed, as when Pin8's parcel read throws. |
