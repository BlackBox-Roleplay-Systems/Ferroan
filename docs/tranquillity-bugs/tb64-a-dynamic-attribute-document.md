# TB64

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB64 | 24 Nov 2026, Q55a | `Source/OpenSim.Data.MySQL/MySQLSimulationData.cs` `BuildPrim` (1150–1151) and `Source/OpenSim.Framework/DAMap.cs` `ReadXml` (82) (`c401bceecd`) | A dynamic-attribute document whose top value is an integer stops the region's object load. The other prims are not returned | Nobody. A viewer does not need the other prims to be missing | Ferroan leaves that prim out and keeps the others (D48). The successful regionstore dump does not include that prim | Not filed yet |
