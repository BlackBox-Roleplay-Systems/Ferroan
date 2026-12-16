# TB9

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB9 | 19 Nov 2026, maintainer | `Scene.CloseAgent` and `LLClientView.OnConnectionClosed` | One throwing callback prevented later cleanup and left a ghost | `88589b381c`, [PR #428](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/428), on `develop` | `f67db54399` (Pin4) | Actual C# callback failure/removal observations in `fixtures/pin3/lifecycle.json`; Rust failing-GridUser test proves Presence, CAPS removal and subsequent admission still run. Pin4 regenerate: same observations, revision field only |
