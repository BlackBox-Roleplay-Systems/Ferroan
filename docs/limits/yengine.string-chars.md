# `yengine.string-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.string-chars` | 4,096 characters, opening quote included | `crates/ferroan-scripting/src/tokenize.rs` | hard | no | `MAX_STRING_LEN` is 4096. The span is the opening quote through the character before the close. A longer string is an error. Ferroan reports the same refusal. |
