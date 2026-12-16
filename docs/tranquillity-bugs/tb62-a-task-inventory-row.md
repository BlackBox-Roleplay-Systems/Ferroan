# TB62

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB62 | 24 Nov 2026, Q55a | `Source/OpenSim.Data.MySQL/MySQLSimulationData.cs` `LoadItems` (465–495) and `BuildItem` (1239–1276) (`c401bceecd`) | A task-inventory row that cannot be built stops the region's object load. A flags value that is not a uint is enough. The failure is logged and no groups are returned | Nobody. A viewer does not need the region to be empty | Ferroan leaves that row out and keeps the prim, the other items and the other groups (D46). The regionstore dump matches the rows that load | Not filed yet |
