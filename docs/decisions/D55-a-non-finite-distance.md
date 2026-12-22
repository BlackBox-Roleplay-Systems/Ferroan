# D55

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D55 | A non-finite distance is the last priority queue | At `c401bceecd`, a distance that is not finite overflows the queue index and `PriorityQueue.Enqueue` drops that update (TB72). Nobody needs the update to be missing. Ferroan places that prim on queue 12. Finite distances keep the same buckets. The packet path does not prioritize yet, so there is no live compare | Recorded by Q42 |
