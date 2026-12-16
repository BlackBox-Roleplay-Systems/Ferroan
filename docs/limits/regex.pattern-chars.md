# `regex.pattern-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regex.pattern-chars` | 65,536 UTF-16 code units | `crates/ferroan-regex/src/lib.rs` | hard | no | `RegexParser` has no pattern-length cap. Ferroan refuses a longer pattern before it parses and reports the observed UTF-16 length. A pattern at the cap still parses. |
