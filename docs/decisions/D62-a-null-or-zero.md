# D62

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D62 | A null or zero scene-group id is left out | At `c401bceecd`, a null or zero scene-group id on PostgreSQL throws and the region gets no objects (TB77). On MySQL a null or zero id is an orphan and that prim is not loaded. On SQLite a null id skips that prim, and a zero id that is not a prim's own id is not attached. Nobody needs the region empty. Ferroan leaves a null or zero group id out and keeps the other prims, on all three stores. There is no live compare. Pin10 (OpenSim-NGC #580) does the same on all three stores (TB77 fixed) | Recorded by QR22; Pin10 matches it (Q395) |
