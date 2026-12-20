# D69

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D69 | A terse block past the packet limit starts a new packet | At `c401bceecd`, the last terse block of a batch that ends at or past 1200 bytes is written but not counted, so the viewer drops that update (TB85). A viewer needs every update it was sent. Ferroan moves that block to a new `ImprovedTerseObjectUpdate`, as C# already does for a block that is not the last. Eighteen avatar blocks fit one packet. The live walk sends one block per batch, so the report allow-list stays empty | Recorded by Q46b |
