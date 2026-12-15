# TB81

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB81 | 24 Nov 2026, QR20 | `Source/OpenSim.Region.Framework/Scenes/Scene.cs` zombie close (4342–4350) and `Source/OpenSim.Services.UserAccountService/GridUserService.cs` `LoggedOut` (255–271) (`c401bceecd`) | Killing a stale root calls `GridUserService.LoggedOut`, which stores `Online` false for that user. The teleport replacement is the same user, so it is left offline | Nobody. A viewer does not need the replacement offline | Ferroan leaves GridUser with the replacement (D66). The old Presence session is still logged out. There is no live compare of GridUser after a replaced root, so the report allow-list stays empty | Not filed yet |
