# `script-http.parameters`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script-http.parameters` | 64 parameter strings | `crates/ferroan-region/src/script_http.rs` | hard | no | The parameter list has no cap. Ferroan refuses a longer list before `int.Parse`. |
