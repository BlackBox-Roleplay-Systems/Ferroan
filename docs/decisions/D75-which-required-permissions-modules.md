# D75

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D75 | Which required permissions modules a region accepts at startup | Pin8 (`c401bceecd`, `OpenSimBase.cs`, `RegionModulesControllerPlugin.cs`) accepts any listed name present among the loaded region modules, including `ChatModule`. Ferroan represents the two names documented for `permissionmodules` in `RegionServerDefaults.ini`: `DefaultPermissionsModule` and `PrimLimitsModule`. With secure loading enabled (the default), Ferroan refuses startup at the first unsupported or disabled name. This prevents a configuration error from granting ordinary agents the full-region bypass. Setting `[Startup] SecurePermissionsLoading = false` skips the required-module check. | Recorded by QR10 |
