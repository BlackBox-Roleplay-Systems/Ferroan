# TB35

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB35 | 21 Nov 2026, TB22 fix probe (manager) | `Source/OpenSim.Data.PGSQL/PGSQLFSAssetData.cs` `Store` (`f67db54399`; unchanged at Pin5 `c70fee205f`) | `found` is set only on insert, so storing an id that already has a row answers the zero UUID, as a failure, although the row is there. With the TB23 fix the file is still repaired | `#482`, merge `7d5928641a` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `cargo xtask asset fsassets-cross` at Pin7; no TB35 line since Pin6 |
