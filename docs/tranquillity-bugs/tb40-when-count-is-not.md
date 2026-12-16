# TB40

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB40 | 21 Nov 2026, Q23b | `Source/OpenSim.Data.PGSQL/PGSQLFSAssetData.cs` `Import` (lines 256–259, `c70fee205f`) | When `count` is not -1 the SQL is `limit {start} offset {count}`, so the page arguments are swapped. MySQL uses `LIMIT start, count` and is not this bug | `#491`, merge `f7c12ae3d0` on `develop` | `1052cbae82` (Pin7) | `cargo xtask asset fsassets-cross`: the pin's page with `count` 0 is empty, as Ferroan's; no TB40 line |
