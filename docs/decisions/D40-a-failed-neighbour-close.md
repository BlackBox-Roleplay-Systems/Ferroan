# D40

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D40 | A failed neighbour close is an error | `CloseAgent` at `1052cbae82` returns true after a failed DELETE (TB56). The destination does not depend on that boolean. Ferroan returns the delivery error. The DELETE path, the region id and the auth query stay the same. This item has no live hop; Q18b3's compare is the first place that close runs against a region | Recorded by Q18b1 |
