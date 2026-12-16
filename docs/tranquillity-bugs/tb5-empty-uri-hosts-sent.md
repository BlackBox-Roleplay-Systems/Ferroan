# TB5

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB5 | 18 Nov 2026, Q10f URI oracle | `Source/OpenSim.Server.Handlers/Base/ControlPlaneAccess.cs` | Empty URI hosts sent an empty name to DNS; host:port and raw IPv6 forms could trust machine-local addresses | `9e464d5395` / `5e1e9979c0`, [PR #429](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/429), on `develop` | `f67db54399` (Pin4) | Actual C# host extraction, IP normalization and refresh observations in `fixtures/pin3/trust.json`; Rust policy follows the fixes with bounded resources. The maintainer approved the D20 revision on 19 November 2026. Pin4 regenerate: same observations, revision field only |
