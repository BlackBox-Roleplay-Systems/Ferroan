# TB63

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB63 | 24 Nov 2026, Q55a | `Source/OpenSim.Data.MySQL/MySQLSimulationData.cs` `BuildItem` (1268–1276) (`c401bceecd`) | An experience id that is not a uuid stops the region's object load. When the cell can be read as text, an unparsable id is the zero id | Nobody. The item is expected to load with the zero id | Ferroan reads the text and uses the zero id (D47). The successful dump stores the zero id | Not filed yet |
