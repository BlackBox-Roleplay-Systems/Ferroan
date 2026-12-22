# `wind.volume-height`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `wind.volume-height` | 512 m | `crates/ferroan-scene/src/wind_volumes.rs` | hard | `[Weather] max_height` | `WindVolumeStore.Validate` refuses a cylinder past the cap (`WindVolumeStore.cs` 186); a sphere's height is not read, as at the pin. Whole metres under `wind.volume-radius`'s rule. |
