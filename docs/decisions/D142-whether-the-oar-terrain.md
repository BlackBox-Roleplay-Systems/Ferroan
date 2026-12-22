# D142

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D142 | Whether the OAR terrain merge crops a RAW32 square to the region corner | Do not crop. `load_raw32` keeps the trimmed square, up to 4096 on a side, and `merge_with_bounding` samples that square. A default console load still reads the region-sized corner, because the bounding origin is (0, 0) and the size is the region. `--bounding-origin` and `--rotation` can read cells past that corner. A trim above 4096 stays `terrain.edge` | Pin8's `MergeWithBounding` indexes the loaded channel (`TerrainChannel.cs` 376). Cropping at decode would drop cells a bounding origin or a rotation can sample. Recorded by Q216a. The 75,759,615-byte member cap is P2.0e4.3b and is not this decision. |
