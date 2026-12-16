# `script-http.header-count`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script-http.header-count` | 64 headers | `crates/ferroan-region/src/script_http.rs` | hard | no | The header dictionary has no cap. The custom-header scan still stops at 8 names. Ferroan refuses a 65th stored header. |
