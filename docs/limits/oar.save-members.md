# `oar.save-members`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.save-members` | 262,144 members in one saved OAR | `crates/ferroan-scene/src/oar/save.rs` | hard | no | The save counts no members: `ArchiveRegion` writes the control file, then each region's settings, its parcels, its terrain and its objects, then the assets (`ArchiveWriteRequest.cs` 168–200). The same figure as `oar.members`, so an archive Ferroan writes is one Ferroan reads back. Checked over the whole member plan before the first header is written, so a refused save writes nothing. |
