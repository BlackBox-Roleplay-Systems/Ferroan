# D58

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D58 | A permission mask with bit 31 is read | At `c401bceecd`, masks are written as unsigned text and read as a signed int, so a mask with bit 31 set refuses the object (TB74). Nobody needs the object to be dropped. Ferroan reads the unsigned value the writer emits. The probe records the pin returning no group. There is no live compare for this read | Recorded by Q58 |
