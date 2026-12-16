# D34

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D34 | Authorization does not open an unused asset plugin | `AuthorizationServiceBase` at `1d7abb8337` requires an `IAssetDataPlugin` and calls `Initialise`. `IsAuthorizedForRegion` never reads that plugin and always returns true (TB42). Ferroan checks `LocalServiceModule` and opens no database. The C# side of `live compare auth` still names a scratch asset SQLite file so that process can start | The HTTP reply is the same either way. Recorded by Q25. Since Pin8 the pin starts without a `StorageProvider` too (#527, TB42); it still loads one that is named, and Ferroan does not |
