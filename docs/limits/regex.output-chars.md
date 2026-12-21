# `regex.output-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regex.output-chars` | 65,536 UTF-16 code units | `crates/ferroan-regex/src/replace.rs` | hard | no | .NET builds the replacement with no size cap. Ferroan refuses before the result would pass 65,536 UTF-16 code units, including text copied from the subject. A result at the cap is kept. The readout's observed value is the length that would have been stored. This is not a .NET refusal. |
