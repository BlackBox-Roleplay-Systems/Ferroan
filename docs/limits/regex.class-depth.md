# `regex.class-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regex.class-depth` | 64 nested class subtractions | `crates/ferroan-regex/src/parse.rs` | hard | no | `ScanCharClass` recurses with no depth cap. The outer class is not a subtraction. Ferroan allows 64 nested subtractions and refuses the 65th. The readout's observed value is that depth. |
