# TB19

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB19 | 21 Nov 2026, Q20 (#59) | `Source/OpenSim.Data.PGSQL/PGSQLAssetData.cs` `FetchAssetMetadataSet` (`c70fee205f`) | The SQL is `LIMIT :stop OFFSET :start` with `stop = start + count - 1`, so the page is one row short. `start` 0 and `count` 1 asks for `LIMIT 0` and returns nothing. `start` 0 and `count` 0 asks for `LIMIT -1`, which PostgreSQL rejects. The only in-tree caller found uses a count of 1000, so the short page is invisible there. SQLite and MySQL use `LIMIT start, count` | `#477`, merge `7529624959` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `fixtures/asset` at Pin7 (revision only). Ferroan has used `LIMIT count OFFSET start` since Pin6 |
