# TB97

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB97 | 25 Nov 2026, Q60a | `LandManagementModule.cs` 818, 1288, 1924–1943, `LandObject.cs` 437, 1261–1327 and `LLClientView.cs` 6781–6784 (`c401bceecd`) | A lone stored parcel expands to cover the region. Its properties bitmap, area, simwide area, bounding box, fake parcel ID, start point and centre point retain the old footprint. Its prim capacity can be zero, and a subdivision larger than the old footprint is refused. | No known viewer or server dependency | Derive all bitmap-based values from the expanded cell map (D80). Q60a computes area and simwide area. Parcel-properties delivery is P2.6b. | Not filed yet |
