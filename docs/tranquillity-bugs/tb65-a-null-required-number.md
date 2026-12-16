# TB65

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB65 | 24 Nov 2026, Q55b | `Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs` `BuildPrim` (1226–1300) (`c401bceecd`) | A null required number or text stops the region's object load. A null name or a null creation date is enough. No groups are returned | Nobody. A viewer does not need the other prims to be missing | Ferroan leaves that prim out and keeps the others (D49). The successful dump stores zero for an omitted sit-target number | Not filed yet |
