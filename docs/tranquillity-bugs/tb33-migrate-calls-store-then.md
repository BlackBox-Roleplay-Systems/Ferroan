# TB33

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB33 | 21 Nov 2026, Q22b | `Source/OpenSim.Services.AssetService/XAssetService.cs` `MigrateFromChainedService` and `Source/OpenSim.Data.MySQL/MySQLXAssetData.cs` `AssetsExist` (`c70fee205f`) | Migrate calls `Store`, then `chain.Delete`. `Store` skips `StoreAsset` when `AssetsExist` is true. On MySQL that check reads `assets` (TB28), and the id being migrated is in `assets`, so the XAsset write is skipped and the chain delete then removes the only copy. The `Get` that migrated still returns the in-memory asset. A second `Get` is empty. PostgreSQL `AssetsExist` reads `xassetsmeta`, so the same migrate writes the XAsset row and then deletes the chain row | `#475` and `#476` together, on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | The xasset live compare has not listed TB33 since Pin6 |
