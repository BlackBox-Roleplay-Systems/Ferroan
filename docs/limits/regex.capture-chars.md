# `regex.capture-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regex.capture-chars` | 65,536 UTF-16 code units | `crates/ferroan-regex/src/match.rs` | hard | no | .NET copies every successful group. Ferroan refuses before a copied group would make the gathered captures longer than 65,536 UTF-16 code units. One group of that length still succeeds. The readout's observed value is the length that would have been stored. This is not a .NET refusal. |
