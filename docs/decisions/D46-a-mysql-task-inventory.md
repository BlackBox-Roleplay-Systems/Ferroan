# D46

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D46 | A MySQL task-inventory row that cannot be built is left out | At `c401bceecd`, that failure stops the region's object load (TB62). A viewer does not need the region to be empty. Ferroan keeps the prim, the items that did load, and the other groups. The MySQL regionstore dump matches the rows that load. There is no live compare for task inventory yet | Recorded by Q55a |
