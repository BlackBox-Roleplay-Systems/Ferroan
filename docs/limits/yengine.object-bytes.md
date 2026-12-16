# `yengine.object-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.object-bytes` | 8 MiB | `crates/ferroan-scripting/src/object.rs` | hard | no | `ScriptCodeGen` writes the object file with no cap. Ferroan refuses a larger file before it reads the header. |
