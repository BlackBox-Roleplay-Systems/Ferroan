# TB71

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB71 | 24 Nov 2026, Q45 | `Source/OpenSim.Region.PhysicsModules.BasicPhysics/BasicPhysicsScene.cs` `Simulate` (203) and `Source/OpenSim.Framework/TerrainData.cs` `GetFloatsSerialized` (335–347) (`c401bceecd`) | The height sample uses the region's Y size as the row stride. The serialized map is stored with X as the row length. On a square region the cell is the same. On a region that is deeper than it is wide, the index is past the array and the step throws. On a region that is wider than it is deep, the sample is a different cell | Nobody. P2.0d only configures 256 by 256, and a viewer does not need the wrong cell | Ferroan indexes `y * width + x` (D54). There is no live compare for a non-square region, so the report allow-list stays empty | Not filed yet |
