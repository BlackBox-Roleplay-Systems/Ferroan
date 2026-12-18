# TB205

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB205 | 26 Nov 2026, Q226 | `PGSQLSimulationData.cs` `StoreRegionEnvironmentSettings` (851–875) and `StoreTerrain` (623–658) at `c401bceecd` | Each store deletes on one connection and inserts on another. An insert that fails after the delete committed leaves the region with no environment row, or no terrain row. Seen by reading those two methods. | No known viewer needs the row to disappear when the insert fails. | Run the environment delete and insert in one transaction, and the terrain delete and insert the same way. The terrain writer already did (D140). | Not filed yet |
