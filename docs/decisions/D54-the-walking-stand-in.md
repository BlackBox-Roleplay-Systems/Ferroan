# D54

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D54 | The walking stand-in reads the terrain cell by map width | At `c401bceecd`, BasicPhysics steps the ground with the region's Y size as the row stride (TB71). The stored map is `y * width + x`. On a square region both indexes match. A region that is wider than it is deep reads the wrong cell. A region that is deeper than it is wide indexes past the array and the step throws. A viewer does not need that cell. Ferroan uses the map width. P2.0d only serves 256 by 256, so the live compare never takes this path and the report allow-list stays empty | Recorded by Q45 |
