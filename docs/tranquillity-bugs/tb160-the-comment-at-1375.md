# TB160

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB160 | 26 Nov 2026, Phase 4 plan | `RegionServer.ini.example` (1373–1376) and `Phlox.ScriptEngine/OsslGate.cs` (93–96, 138–142, 208–212) at `c401bceecd` | The comment at 1375 says that leaving `osslDefaultEnable.ini` out disables the OSSL functions. Removing the include leaves the `[OSSL]` section empty. `AllowOSFunctions` stays true. A function with no `Allow_` or `Creators_` line uses the threat test, and the threat level stays `VeryLow`, so those functions stay on at `VeryLow` or below. With no `[OSSL]` section at all, the gate reads `[InWorldz.Phlox]` instead. The comment is wrong for Phlox. Source inspection. | An operator who trusts the comment and thinks OSSL is off. | Follow the code. With the shipped file omitted, OSSL stays on at `VeryLow`. P4.16. | Not filed yet |
