# TB196

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB196 | 26 Nov 2026, Q214 | `DearchiveScenesGroup.cs` `GetRegionFromPath` (207) and the same `StartsWith` pattern in `ArchiveReadRequest.cs` (475–513) at `c401bceecd` | `string.StartsWith` is culture-sensitive. A path whose first character is U+0001 still matches the prefix `regions/`, so Pin8 maps `\u0001regions/1_1_West/x.txt` into region West. The same pattern gates objects, assets, terrains, settings and land data. | Nothing depends on a control character counting as the region prefix. | Compare the prefix ordinally (D133). The later path gates stay with their own rows. | Not filed yet |
