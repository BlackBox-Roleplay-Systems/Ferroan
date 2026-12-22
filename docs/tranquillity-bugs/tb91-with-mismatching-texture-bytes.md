# TB91

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB91 | 25 Nov 2026, QR14 | `Source/OpenSim.Services.FSAssetService/FSAssetService.cs` (`c401bceecd`, `GetCheckedFsData`, `Store`, `WriteStoreFile`) | With mismatching texture bytes in the spool and a good gzip, the Pin8 file oracle answers missing. A repeat store can return the asset ID without replacing the damaged spool. The writer can then overwrite the good gzip. | No viewer or server needs damaged content. | Fetch checks the base copy and a repeat store repairs the spool. The writer preserves a base copy that matches the hash (D76). | Open |
