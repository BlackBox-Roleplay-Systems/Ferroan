# TB186

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB186 | 26 Nov 2026, Q69 | `Vector3.cs` `Vector3(byte[], int)` (119–122) and `UtilsConversions.cs` `BytesToFloatSafepos` (1106–1109) at `c401bceecd` | A short `MultipleObjectUpdate` block reads past the array. The read has no bounds check and does not fault. libomv always allocates `Data` (`_Packets_.cs` 72795), so an empty block that names a missing part still gets `SendKillObject`. Source inspection. | A viewer that named a part this region does not have. | Ignore a short block. Send the ghost kill before the empty-data check, so an empty block that names a missing part is killed. | Not filed yet |
