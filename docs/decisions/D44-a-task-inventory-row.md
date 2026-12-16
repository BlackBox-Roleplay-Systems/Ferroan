# D44

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D44 | A task-inventory row that cannot be built is left out | At `c401bceecd`, that failure leaves the prim in the region and drops every item that prim held (TB60). A viewer does not need the other items to be missing. Ferroan keeps the prim and the items that did load. The regionstore dump matches the rows that load. There is no live compare for task inventory yet | Recorded by Q54 |
