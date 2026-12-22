# TB28

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB28 | 21 Nov 2026, Q22a | `Source/OpenSim.Data.MySQL/MySQLXAssetData.cs` `AssetsExist` (`c70fee205f`) | The SQL is `SELECT ID FROM assets WHERE ID IN (...)`, the ordinary asset table, not `XAssetsMeta`. An id that is only in `XAssetsMeta` is reported absent. An empty input returns an empty array. PostgreSQL selects `XAssetsMeta` | `#476`, merge `2c9b503cf4` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `cargo xtask asset xasset-cross` at Pin7; no TB28 line since Pin6 |
