# TB2

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB2 | 17 Nov 2026, live harness | `Source/OpenSim.Data.SQLite/Resources/UserAccount.migrations` | SQLite stopped at version 3 without `DisplayName` and `NameChanged`, so creating a user failed | `bd0600003c` (Tranquillity PR #411) | `c85783e` (#17) | SQLite `UserAccount` fixture and migration catalog (#17) |
