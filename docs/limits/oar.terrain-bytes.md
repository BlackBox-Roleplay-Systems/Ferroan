# `oar.terrain-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.terrain-bytes` | 128 MiB | `crates/ferroan-scene/src/oar/tar.rs` | hard | no | A kept member whose relative path starts with `terrains/` and is not a raw member already refused by `oar.terrain-member`. A `.r32` or `.f32` above 75,759,615 bytes never reaches this row. A skipped non-raw terrain member is not refused here. Pin8 has no such cap. |
