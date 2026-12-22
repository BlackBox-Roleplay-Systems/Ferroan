# D80

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D80 | Derive a lone expanded parcel's metadata from its final bitmap | When a lone parcel gains the region's uncovered cells, derive its properties bitmap, area, owner's simwide area, bounding box, fake parcel ID, start point and centre point from the expanded footprint. Use that footprint for all bitmap-derived values. Keep the stored row intact. | Pin8 uses the old footprint to calculate the whole-region parcel's prim capacity, which can be zero, and refuses a subdivision larger than the original footprint (TB97). No viewer or server dependency on these effects is known. Approved for Q60a. |
