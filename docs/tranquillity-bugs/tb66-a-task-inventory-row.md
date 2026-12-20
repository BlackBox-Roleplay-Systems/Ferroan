# TB66

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB66 | 24 Nov 2026, Q55b | `Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs` `LoadItems` (223–251) and `BuildItem` (1491–1517) (`c401bceecd`) | A task-inventory row that cannot be built stops the region's object load. A null description or a flags value that is not a uint is enough. No groups are returned | Nobody. A viewer does not need the region to be empty | Ferroan leaves that row out and keeps the prim, the other items and the other groups (D50). The regionstore dump matches the rows that load | Not filed yet |
