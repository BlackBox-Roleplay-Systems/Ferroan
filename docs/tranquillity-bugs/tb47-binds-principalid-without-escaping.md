# TB47

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB47 | 22 Nov 2026, manager's SQL sweep | `Source/OpenSim.Data.MySQL/MySQLFriendsData.cs` `GetFriends(string)` (lines 70-78) (`1d7abb8337`) | Binds `principalID + "%"` without escaping, so `%` and `_` in the id match other users' friendships. Hidden today by TB46, so the two have to be fixed together | [#519](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/519), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | No fixture. Friends is not ported (P1.8) |
