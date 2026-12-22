# TB51

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB51 | 22 Nov 2026, manager's SQL sweep | `Source/OpenSim.Framework/Util.cs` `EscapeForLike` (line 4512) (`1d7abb8337`) | Escapes `%` and `_` but not the backslash it escapes them with, so a search containing a backslash matches the wrong rows, and a trailing backslash makes PostgreSQL reject the statement | [#522](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/522), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | No fixture. Ferroan builds no region-name `LIKE` yet; where it builds one it escapes as D35 |
