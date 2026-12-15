# TB52

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB52 | 22 Nov 2026, manager's SQL sweep | `Source/OpenSim.Data.MySQL/MySQLGroupsData.cs` `RetrieveGroups` (lines 85-87) (`1d7abb8337`) | The group search text is escaped with `MySqlHelper.EscapeString` and placed in the statement text, not bound. It depends on the server's backslash-escape mode, and `%` and `_` in the search are wildcards | [#523](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/523), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | `cargo xtask groups cross mysql` compares the bound search with the pinned plugin over 24 patterns — `%`, `_`, `!`, a backslash, a quote, a case-folded name — and the SQLite store's `\` escape with `cargo xtask groups cross sqlite` (Q33b, Q33a) |
