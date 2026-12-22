# TB60

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB60 | 24 Nov 2026, Q54 | `Source/OpenSim.Data.SQLite/SQLiteSimulationData.cs` `LoadItems` (795–815) and `buildItem` (1909–1939) (`c401bceecd`) | A task-inventory row that cannot be built stops that prim's inventory load. The prim stays in the region with no items, including items that were already read | Nobody. A viewer does not need the other items to be missing | Ferroan leaves that row out and keeps the others (D44). The regionstore dump matches the rows that load | Not filed yet |
