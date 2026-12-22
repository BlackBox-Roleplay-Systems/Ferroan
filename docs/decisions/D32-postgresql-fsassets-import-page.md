# D32

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D32 | PostgreSQL FSAssets import page | `PGSQLFSAssetData.Import` at `c70fee205f` lines 256–259 writes `LIMIT start OFFSET count`. Nobody can depend on an import that reads the wrong page. The import command and the plugin reader use `ORDER BY id LIMIT count OFFSET start` (TB40). MySQL uses `ORDER BY id LIMIT start, count`. The pin still swaps the PostgreSQL arguments. `cargo xtask asset fsassets-cross` prints TB40. This is not TB19 | The maintainer chose the fixed page on 21 November 2026 and is adding the C# fix to the upstream batch. Q23d sends that page. Recorded by Q23b |
