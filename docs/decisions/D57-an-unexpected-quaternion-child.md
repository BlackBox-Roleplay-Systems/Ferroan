# D57

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D57 | An unexpected quaternion child is skipped | At `c401bceecd`, reading a quaternion element that contains an unexpected child or bare text never finishes (TB73). A crossing or an object archive that contains one holds that read. Nobody needs the read to hang. Ferroan skips the child and continues. That input is not sent to the oracle. There is no live compare for this read | Recorded by Q58 |
