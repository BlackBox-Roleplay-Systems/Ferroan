# TB29

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB29 | 21 Nov 2026, Q22a | `Source/OpenSim.Data.PGSQL/PGSQLXAssetData.cs` `FetchAssetMetadataSet` (`c70fee205f`) | The SQL is `LIMIT :start, :count`. PostgreSQL 16 rejects it with `42601: LIMIT #,# syntax is not supported`. The catch logs and returns an empty list, and access times are not updated. At `c70fee205f` this was not TB19: the ordinary asset store then used `LIMIT start+count-1`. Pin6 uses `LIMIT count OFFSET start` for both. MySQL XAsset uses `LIMIT start, count` and returns the page | `#479`, merge `5da1338a24` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `cargo xtask asset xasset-cross` at Pin7; no TB29 line since Pin6 |
