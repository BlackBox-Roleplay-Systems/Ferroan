# D140

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D140 | PostgreSQL environment and terrain stores keep the previous row when the insert fails | Pin8's `StoreRegionEnvironmentSettings` and `StoreTerrain` each delete on one connection and insert on another, so a failed insert drops the row (TB205). Ferroan runs each pair in one transaction: the environment writer, and the terrain writer that already did. A successful store still leaves the same cells as Pin8 | Nobody needs the row to disappear. Recorded by Q226 |
