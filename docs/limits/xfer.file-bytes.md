# `xfer.file-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `xfer.file-bytes` | 16 MiB per registered file | `crates/ferroan-scene/src/xfer.rs` | hard | no | No matching C# bound on `FileData.Data` (`XferModule.cs` 61). The largest file a caller registers is a terrain save, and the pin bounds a terrain upload at `MaxTerrainFileSize()` (`EstateManagementModule.cs` 1799-1803), `max(13 * points, 16 MiB) + 64 KiB`; the `.raw` stream a region saves is a 65536-cell heightmap plus a header, well under 1 MiB at any region size the pin saves. 16 MiB is the pin's own constant term and sixteen times the largest file its callers produce. |