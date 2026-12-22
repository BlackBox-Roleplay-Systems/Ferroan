# D42

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D42 | Region prim count and linkset size | 100,000 prims in one region and 10,000 prims in one linkset | Scene startup has no region-wide object cap. `[Startup] LinksetPrims` defaults to 0, and a link is refused only when that maximum is greater than 0. Ferroan refuses a store whose prim count passes `region.objects` (100,000, so a 40,000-prim store still loads) and a linkset whose prim count passes `region.linkset-prims` (10,000). A default region would load both. Recorded by Q53a |
