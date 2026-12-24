# `mapimage.zoom-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `mapimage.zoom-queue` | 1024 entries | `crates/ferroan-services/src/mapimage/zoom.rs` | soft | no | The pin's zoom queue is unbounded: `ZoomTileWorkQueue.Enqueue` (`MapImageService.cs` 150 and 174) adds to a static `Dictionary<UUID, HashSet<TileInfo>>` that a fire-and-forget worker drains after its 5000 ms fuse (298–393), with no depth anywhere on the path. The port's counterpart is one long-lived bounded worker over a channel of this depth that ends with the process; a tile arriving past the full channel drops with this soft readout — the level-1 tile is still stored and served, and only its zoom parents miss this tile. The pin's 5000 ms fuse is kept as the queue's arming delay after idle. |
