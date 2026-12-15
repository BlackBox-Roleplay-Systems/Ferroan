# TB50

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB50 | 22 Nov 2026, manager's C# fix work (#490) | `Source/OpenSim.Services.FSAssetService/FSAssetService.cs` `Delete` (line 915) (`1d7abb8337`) | Always answers true, whatever the store reports | `#501`, merge `dc0ed57018` on `develop` | `1052cbae82` (Pin7) | `FsAssetService::delete` now returns the plugin's answer instead of true (`crates/ferroan-services/src/asset/fservice.rs`) |
