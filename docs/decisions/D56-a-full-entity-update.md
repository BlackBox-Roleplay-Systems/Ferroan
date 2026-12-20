# D56

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D56 | A full entity-update queue still accepts a kill and an avatar | `PriorityQueue.Enqueue` never refuses. With `ObjectsCullingByDistance` false, a new viewer is offered one full update per prim, so a region at `region.objects` (100,000) fills a queue of that same size and every later id is dropped, including the viewer's own avatar, another avatar, and a kill for an object deleted afterwards. Dropping any of those is viewer-visible. Ferroan bounds the queue at `region.objects` plus 4,096. A new id past that bound is refused only when it is not a kill and its priority is above 1. A kill and priorities 0 and 1 displace the newest lowest-priority ordinary entry, or stay even when that would pass the bound. The packet path does not enqueue yet, so there is no live compare | Recorded by the review of #232 |
