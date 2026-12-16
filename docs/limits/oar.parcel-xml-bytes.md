# `oar.parcel-xml-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.parcel-xml-bytes` | 64 MiB in all the parcel files of one OAR load | `crates/ferroan-scene/src/parcels/oar.rs` | hard | no | Pin8 keeps every parcel file as a string and has no bound. The same value as `region.parcel-bytes`. Checked before any file is read. |
