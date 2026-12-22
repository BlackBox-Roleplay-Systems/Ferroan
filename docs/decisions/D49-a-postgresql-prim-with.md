# D49

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D49 | A PostgreSQL prim with a null required number or text is left out | At `c401bceecd`, that null stops the region's object load (TB65). A viewer does not need the other prims to be missing. Ferroan leaves that prim out and keeps the others. The successful dump stores a zero for an omitted sit-target number, so the load returns the region. There is no live compare for this object load | Recorded by Q55b |
