# TB39

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB39 | 21 Nov 2026, Q23a | `Source/OpenSim.Data.PGSQL/PGSQLFSAssetData.cs` `Delete` (`c70fee205f`) | `new UUID(id)` throws when the id is not a uuid, before the query, so the caller sees the exception and the row stays. A parsed id runs `DELETE` and returns true, including when no row matches. MySQL `Delete` runs for any string and returns true even if `ExecuteNonQuery` failed | `#490`, merge `5603199bad` on `develop` | `1052cbae82` (Pin7) | `cargo xtask asset fsassets-cross`: the PostgreSQL pin answers `deleted` false for a non-uuid, as Ferroan does; no TB39 line. MySQL `Delete` returns the statement's result |
