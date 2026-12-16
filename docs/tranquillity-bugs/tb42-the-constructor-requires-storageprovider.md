# TB42

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB42 | 21 Nov 2026, Q25 | `Source/OpenSim.Services.AuthorizationService/AuthorizationServiceBase.cs` constructor (lines 68–75, `1d7abb8337`) | The constructor requires `StorageProvider` to load an `IAssetDataPlugin` and calls `Initialise`. `AuthorizationService.IsAuthorizedForRegion` never reads that plugin and always returns true with message `Authorized`. The HTTP handler ignores that message and sends the id plus ` has been authorized` | [#527](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/527), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | No fixture. Ferroan already opened no database (D34). The fix still loads a `StorageProvider` that is named; Ferroan does not |
