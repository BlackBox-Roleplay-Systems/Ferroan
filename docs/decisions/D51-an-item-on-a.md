# D51

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D51 | An item on a rewritten PostgreSQL root still loads | At `c401bceecd`, the inventory query uses the rewritten prim id, so an item stored under the original id is absent (TB68). A viewer does not need that item to be missing. Q55b read the original id and set the parent id to the loaded prim id. QR22 supersedes the rewrite (D63): the children are left out, so that item is not loaded. The committed dump still shows the pin's promoted root and has no item on it. There is no live compare for this object load | Recorded by Q55b, superseded by QR22; withdrawn by Q395: Pin10 no longer rewrites the root (#580), so the item loads from the id it is stored under (TB68 fixed) |
