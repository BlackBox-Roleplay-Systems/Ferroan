# TB43

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB43 | 21 Nov 2026, Q26a | `SQLiteGridUserData.GetAll`, `MySQLGridUserData.GetAll` and `PGSQLGridUserData.GetAll` at `1d7abb8337` | `GetAll` does not treat the user id as a literal prefix: a `%` or `_` in the id matches other user ids, and some ids do not work as lookups. The detail is held for a report to the maintainers upstream and is added here once their fix ships | [#525](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/525), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | `cargo xtask griduser cross` compares an id with `%` and `_` on all three stores and no longer prints `known differences: TB43` |
