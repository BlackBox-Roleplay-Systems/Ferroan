# D50

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D50 | A PostgreSQL task-inventory row that cannot be built is left out | At `c401bceecd`, that failure stops the region's object load (TB66). A viewer does not need the region to be empty. Ferroan keeps the prim, the items that did load, and the other groups. The PostgreSQL regionstore dump matches the rows that load. There is no live compare for task inventory yet | Recorded by Q55b |
