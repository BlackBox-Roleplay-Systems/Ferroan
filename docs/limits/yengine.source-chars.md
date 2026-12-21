# `yengine.source-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.source-chars` | 1,048,576 UTF-16 code units | `crates/ferroan-scripting/src/tokenize.rs` | hard | no | `Tokenize` reads the whole script and has no cap. Ferroan refuses before it parses. The refusal is not part of the source-hash fixture. |
