# `oar.parcel-access`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.parcel-access` | 65,536 access entries in all the parcel files of one OAR load, before the account filter | `crates/ferroan-scene/src/parcels/oar/land_xml.rs` | hard | no | `ProcessParcelAccessList` has no bound. The same value as `region.parcel-access`. Ferroan refuses the load at the entry past it. |
