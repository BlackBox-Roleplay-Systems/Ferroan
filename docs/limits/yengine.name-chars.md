# `yengine.name-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.name-chars` | 255 characters | `crates/ferroan-scripting/src/tokenize.rs` | hard | no | `MAX_NAME_LEN` is 255. A longer name is an error and produces no name token. Ferroan reports the same refusal. |
