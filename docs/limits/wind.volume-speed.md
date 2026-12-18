# `wind.volume-speed`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `wind.volume-speed` | 50 m/s | `crates/ferroan-scene/src/wind_volumes.rs` | hard | `[Weather] max_speed` | `WindVolumeStore.Validate` refuses a velocity whose length is past the cap (`WindVolumeStore.cs` 188), and the same cap clamps the sum of all volumes at a point (154). This id reports the refusal; the clamp stays the pin's and silent, because it fires on every sample and the pin logs nothing there. Whole metres per second under `wind.volume-radius`'s rule. |
