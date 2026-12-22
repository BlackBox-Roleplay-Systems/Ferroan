# D48

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D48 | A prim whose dynamic attributes are not a map is left out | At `c401bceecd`, a dynamic-attribute document whose top value is an integer stops the region's object load (TB64, TB67). A viewer does not need the other prims to be missing. Ferroan leaves that prim out and keeps the others. The successful dump does not include that prim. There is no live compare for this object load | Recorded by Q55a |
