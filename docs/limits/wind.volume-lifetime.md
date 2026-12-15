# `wind.volume-lifetime`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `wind.volume-lifetime` | 3600 s | `crates/ferroan-scene/src/wind_volumes.rs` | hard | `[Weather] max_lifetime` | `WindVolumeStore.Validate` refuses a lifetime past the cap (`WindVolumeStore.cs` 187). Whole seconds under `wind.volume-radius`'s rule. The stored expiry is `now + (long)(LifetimeSeconds * 1000f)`: the float product first, then a cast that truncates toward zero as the C# cast does. |
