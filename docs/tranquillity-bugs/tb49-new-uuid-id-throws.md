# TB49

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB49 | 22 Nov 2026, manager's C# fix work (#490) | `Source/OpenSim.Data.PGSQL/PGSQLFSAssetData.cs` `Get` (line 100) (`1d7abb8337`) | `new UUID(id)` throws when the id is not a UUID, before the query, so the caller gets an exception, not a missing asset. #490 fixed the same in `Delete`, not here | `#500`, merge `9bd3b05f24` on `develop` | `1052cbae82` (Pin7) | No fixture. Ferroan's `Get` of a non-uuid was already a miss |
