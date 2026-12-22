# D61

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D61 | A whole-table import still skips the start row | At `c401bceecd`, `Import` with `count` -1 reads from the first row and ignores `start` (TB76). An operator who names a start expects those rows to stay out. Ferroan skips that many rows in id order and then reads the rest. The legacy rows and the stored assets are unchanged. The live asset compare does not run import | Recorded by QR24 |
