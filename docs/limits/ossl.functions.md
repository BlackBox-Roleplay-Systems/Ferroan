# `ossl.functions`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `ossl.functions` | 1,024 entries | `crates/ferroan-scripting/src/ossl_gate.rs` | soft | no | The pin's `ConcurrentDictionary` of per-function permissions has no cap (`OsslGate.cs` 81, 204). Ferroan caches the first 1,024 functions; past that the line is parsed per call and not stored, so the verdict is unchanged and the table stays bounded. The readout is a drop. |
