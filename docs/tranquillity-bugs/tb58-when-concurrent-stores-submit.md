# TB58

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB58 | 24 Nov 2026, QR2 | `Source/OpenSim.Data.MySQL/MySQLXAssetData.cs` `StoreAsset` 250-272 and `ExistsData` 331-361; `Source/OpenSim.Data.PGSQL/PGSQLXAssetData.cs` `StoreAsset` 267-289 and `ExistsData` 353-379 (`c401bceecd`) | When concurrent stores submit the same new bytes under different ids, one id can be missing after both calls return. On PostgreSQL the two calls must come from different processes. A failed hash lookup can appear as a missing hash | [#542](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/542), merged on `develop` (`911dbb686c`) | `7dbaf74dd6` (Pin10, Q395) | `fixtures/asset/pin10-xasset-race.json` recaptured by `cargo xtask asset xasset-cross` on MySQL 8.4: both ids exist (`{"exists":[true,true]}`; Pin8 and Pin9 lost the second). Ferroan already kept both ids (D43); no Rust change |
