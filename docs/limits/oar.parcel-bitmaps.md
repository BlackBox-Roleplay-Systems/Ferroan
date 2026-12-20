# `oar.parcel-bitmaps`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.parcel-bitmaps` | 256 MiB of region-sized bitmaps held by the loaded parcels of one OAR load | `crates/ferroan-scene/src/parcels/oar.rs` | hard | no | `LoadParcels` turns every parcel with land into a bitmap the size of the region and keeps them all, with no bound. A file with a one-byte bitmap is about 40 bytes, so `oar.parcel-xml-bytes` alone would allow 65,536 parcels of 128 KiB each (8 GiB) in a 4096 m region. The budget holds 65,536 parcels in a 256 m region, 32,768 at 1024 m and 2,048 at 4096 m. Checked before each parcel is remapped; the load is refused at the parcel past it. |
