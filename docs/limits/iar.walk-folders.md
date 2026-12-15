# `iar.walk-folders`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.walk-folders` | 65,536 folders | `crates/ferroan-region/src/iar_drive.rs` | hard | no | The pin's walk (`SendBulkUpdateInventoryFolderRecursive`, `LLClientView.cs` 2726–2780) reads `GetFolderContent` from its own inventory service in-process and caps the folder count nowhere. Ferroan's client-update drive reads the tree over the xinventory HTTP boundary, so the service is outside input: the drive collects at most this many folders per walk — the same value as `iar.load-folders`, the most folders one IAR load can place, so a walk of a legitimately loaded tree never reaches it — and past it refuses the folder's push, no partial walk as the null-collection refusal does, with `iar.walk-folders` reported once. |
