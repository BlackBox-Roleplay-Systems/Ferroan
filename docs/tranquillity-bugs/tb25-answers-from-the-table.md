# TB25

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB25 | 21 Nov 2026, FSAssets probe | `Source/OpenSim.Data.MySQL/MySQLFSAssetData.cs` and `Source/OpenSim.Data.PGSQL/PGSQLFSAssetData.cs` `AssetsExist` (`f67db54399`; unchanged at Pin5 `c70fee205f`) | Answers from the table alone, so an asset whose file is missing, empty or cut short is reported present. `HGAssetMapper.Post` therefore never re-sends it to a grid holding a damaged copy | `#484`, merge `075964bd00` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | No fixture. Q23c's `AssetsExist` checks the file |
