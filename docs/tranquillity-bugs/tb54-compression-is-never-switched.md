# TB54

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB54 | 22 Nov 2026, manager's C# fix work | `Source/OpenSim.Data.MySQL/MySQLXAssetData.cs` and `Source/OpenSim.Data.PGSQL/PGSQLXAssetData.cs` (`m_enableCompression`) (`1d7abb8337`) | Compression is never switched on: nothing sets `m_enableCompression`. If it were, the PostgreSQL store would write no compressed bytes (the gzip stream is closed before the write) and the MySQL store would write gzip without its footer | [#530](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/530), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | No fixture. Compression was dead code and is removed; Ferroan stores uncompressed |
