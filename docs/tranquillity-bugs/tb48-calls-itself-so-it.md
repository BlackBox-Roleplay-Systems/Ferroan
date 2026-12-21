# TB48

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB48 | 22 Nov 2026, manager's SQL sweep | `Source/OpenSim.Data.PGSQL/PGSQLFriendsData.cs` `GetFriends(Guid)` (lines 103-106) (`1d7abb8337`) | Calls itself, so it overflows the stack if anything calls it. Nothing does today | `#502`, merge `aae2beed75` on `develop` | `1052cbae82` (Pin7) | No fixture. Friends is not ported (P1.8) |
