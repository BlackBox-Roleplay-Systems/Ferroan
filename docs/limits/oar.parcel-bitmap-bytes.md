# `oar.parcel-bitmap-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.parcel-bitmap-bytes` | 131,072 bytes in one parcel's decoded bitmap | `crates/ferroan-scene/src/parcels/oar/land_xml.rs` | hard | no | Pin8 decodes any length and works on a square grid of that many bits, half again as large on each side while it turns the parcel. 131,072 bytes is a 4096 m square region (`Constants.MaximumRegionSize`). Ferroan refuses the load on a larger bitmap. |
