# TB70

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB70 | 24 Nov 2026, Q56 | `Source/OpenSim.Data.SQLite/SQLiteSimulationData.cs` `buildRegionSettings` (2050–2107) and `Source/OpenSim.Region.Framework/Scenes/Scene.cs` (894) (`c401bceecd`) | A null covenant, or another cell the settings load casts with no null check, stops scene startup. No region is served | Nobody. A viewer does not need the region to stay down | Ferroan uses the zero id or the fresh numeric default and the region still loads (D53). A null cache id stays absent. The successful dump stores explicit ids | Not filed yet |
