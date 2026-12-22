# `physics.probe-token-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.probe-token-bytes` | 64 bytes per `jolt probe` or `jolt heights` coordinate token | `crates/ferroan-physics/src/terrain_probe.rs` | hard | no | Pin9's `float.TryParse` accepts any token length (`JoltScene.cs` 718–719, 781–782). Ferroan refuses a token past 64 bytes before it is trimmed or parsed; the command then answers the usage line, as an unparsable token does. No real coordinate needs more than a few dozen characters. |
