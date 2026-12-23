# TB68

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB68 | 24 Nov 2026, Q55b | `Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs` `LoadObjects` (135–158) and `LoadItems` (230–233) (`c401bceecd`) | An item stored on a root whose id was rewritten to the group id is not loaded. The inventory query uses the rewritten id, and the row is stored under the original id | [#580](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/580), merged on `develop` (`b50262c31a`) | `7dbaf74dd6` (Pin10, Q395) | The root is no longer rewritten (TB78), so an item loads from the id it is stored under. Ferroan loads the part and its items (D51 withdrawn); the PostgreSQL unreadable-rows test now expects `rewrite-note` on `rewrite-root` |
