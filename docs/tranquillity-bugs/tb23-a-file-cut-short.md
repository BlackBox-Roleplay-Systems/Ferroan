# TB23

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB23 | 21 Nov 2026, FSAssets probe | `Source/OpenSim.Services.FSAssetService/FSAssetService.cs` `Get`, `GetFsData`, `Store` and `AssetExists` (`f67db54399`; unchanged at Pin5 `c70fee205f`) | A file cut short is served with HTTP 200 as the bytes that unpack (2,044 of 4,096 in the probe); an empty file, or no file at all, as an empty asset with 200. Storing the same content again does not repair a damaged file, under a new id or the old one: the write is skipped because a file for the hash exists, and the MySQL store keeps an existing row unchanged | `#483`, merge `290373cfe8` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `cargo xtask asset fsassets-files` at Pin7; no TB23 line since Pin6 |
