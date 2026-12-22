# `ossl.list-entries`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `ossl.list-entries` | 256 comma entries | `crates/ferroan-scripting/src/ossl_gate.rs` | hard | no | The pin splits one `Allow_` or `Creators_` line on commas with no cap (`OsslGate.cs` 155, 187). Ferroan reads the first 256 entries and drops the rest, reporting a drop. A shipped line holds at most three; the cap is far above any real list. |
