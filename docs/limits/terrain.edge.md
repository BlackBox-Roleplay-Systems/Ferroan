# `terrain.edge`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `terrain.edge` | 4096 metres | `crates/ferroan-scene/src/height.rs`, `crates/ferroan-scene/src/raw32.rs` | hard | no | `Constants.MaximumRegionSize` is 4096 and `TerrainPatchSize` is 16. A side of 0, not a multiple of 16, or past 4096 is refused. `RAW32.LoadStream` allocates any square the member length implies. The decoder keeps a square trimmed to a multiple of 256, at least 256, and does not crop it to the region corner ([D142](../DECISIONS.md)). The console merge can sample past that corner with `--bounding-origin` and `--rotation`. An OAR whose RAW32 member trims above 4096 loads in Pin8 and is refused here. The terrain-member cap that stops the read before that square is allocated is `oar.terrain-member` (P2.0e4.3b, Q216b). A ground-hover heightfield with either side past 4096 m reports this limit and keeps the controller already on the body. |
