# `wind.volume-radius`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `wind.volume-radius` | 128 m | `crates/ferroan-scene/src/wind_volumes.rs` | hard | `[Weather] max_radius` | `WindVolumeStore.Validate` refuses a radius past the cap (`WindVolumeStore.cs` 185), which for a sphere is the three-dimensional one. A negative cap counts as zero (`WindModule.cs` 426). The readout carries whole metres, the cap rounded down and the refused radius rounded up: two adjacent `f32` radii at 128 m are 0.015 mm apart, and a pair that read equal on a refusal would say nothing. |
