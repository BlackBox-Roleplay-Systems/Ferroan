# TB46

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB46 | 22 Nov 2026, manager's SQL sweep | `Source/OpenSim.Services.Friends/FriendsService.cs` `GetFriends(string)` (lines 63-82) (`1d7abb8337`) | Checks `i.Friend` before it is assigned, so every row is skipped as junk and the lookup always answers no friends. Lookups by a string id (Hypergrid friends) find nobody | [#519](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/519), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | No fixture. Friends is not ported (P1.8) |
