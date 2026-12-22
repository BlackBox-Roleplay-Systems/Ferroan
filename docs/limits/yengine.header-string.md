# `yengine.header-string`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.header-string` | 4,096 bytes | `crates/ferroan-scripting/src/object.rs` | hard | no | `BinaryReader.ReadString` has no cap. Ferroan refuses a header string, including the source hash, a state name or a global name, longer than 4,096 bytes. |
