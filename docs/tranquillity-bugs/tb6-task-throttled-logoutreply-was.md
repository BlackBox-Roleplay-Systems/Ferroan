# TB6

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB6 | 18 Nov 2026, Q10 live CI | `LLClientView.SendLogoutPacket`, `LLUDPServer.LogoutHandler`, `LLUDPClient.Shutdown` | Task-throttled LogoutReply was dropped on immediate close | `88589b381c`, [PR #428](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/428), on `develop` | `f67db54399` (Pin4) | `fixtures/pin3/lifecycle.json` records actual Unknown-category send; fresh circuit capture includes LogoutReply. Rust already sends before close; Q10 keeps its strict reply requirement. Pin4 regenerate: `logout_category` stays Unknown; revision field only |
