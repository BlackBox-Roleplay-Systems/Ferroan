# `format.output-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `format.output-chars` | 65,536 UTF-16 code units | `crates/ferroan-format/src/lib.rs` | hard | no | `string.Format` has no cap on the result. A field width of a million units still parses. Ferroan checks the next literal, field or pad before appending it and refuses a result that would pass 65,536 UTF-16 code units. A custom pattern counts each generated digit, grouping mark and symbol before it is appended. A text argument is counted before it is copied, and counting stops once the total would pass the budget. The readout's observed value is that length. A result of 65,536 units still renders. |
