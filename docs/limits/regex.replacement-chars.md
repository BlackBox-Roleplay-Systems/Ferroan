# `regex.replacement-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regex.replacement-chars` | 65,536 UTF-16 code units | `crates/ferroan-regex/src/replace.rs` | hard | no | .NET does not cap the replacement. Ferroan refuses a longer replacement before copying it and before the `$` group-number scan. A replacement at the cap is still scanned. A count of 0 does not skip this check. The readout's observed value is that length. This is not a .NET refusal. |
