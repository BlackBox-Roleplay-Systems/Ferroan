# TB59

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB59 | 24 Nov 2026, QR2 | `Source/OpenSim.Services.AssetService/XAssetService.cs` `MigrateFromChainedService` (222–226) (`c401bceecd`) | Migrate stores, then deletes the chained asset. A metadata or data failure rolls the write back and the store method still returns, so the delete removes the only copy. A following get of that id is empty. A four-byte character in a `utf8` name, or a creator longer than the column, is enough for the write to roll back | Nobody. The asset is expected to remain | Ferroan reads the asset back before the chain delete. A missing row leaves the chain row in place and this get still returns the chained asset (D43) | Not filed yet |
