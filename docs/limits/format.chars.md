# `format.chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `format.chars` | 65,536 UTF-16 code units | `crates/ferroan-format/src/lib.rs` | hard | no | `string.Format` has no format-length cap. Ferroan refuses a longer format before it copies the text into UTF-16 and reports the observed length. A format at the cap still parses. |
