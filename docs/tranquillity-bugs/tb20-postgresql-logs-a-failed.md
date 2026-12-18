# TB20

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB20 | 21 Nov 2026, Q20 (#59) | `Source/OpenSim.Data.PGSQL/PGSQLAssetData.cs` `StoreAsset` and `Source/OpenSim.Data.MySQL/MySQLAssetData.cs` `StoreAsset` (`c70fee205f`) | PostgreSQL logs a failed `ExecuteNonQuery` and still returns true. MySQL returns false only from the catch. A caller cannot tell a swallowed PostgreSQL write from a stored row | `#478`, merge `0a186d51c7` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `fixtures/asset` at Pin7 (revision only). A refused write stays a database error |
