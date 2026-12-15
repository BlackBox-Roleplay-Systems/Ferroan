# `ossl.function-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `ossl.function-bytes` | 255 bytes | `crates/ferroan-scripting/src/ossl_gate.rs` | hard | no | The pin builds `"Allow_" + function` and caches the result with no cap on the name (`OsslGate.cs` 138, 204). Ferroan refuses a longer function name before it builds the key, and the refusal is not a permission denial. The pin's names are code literals under 40 bytes, and so are Ferroan's. |
