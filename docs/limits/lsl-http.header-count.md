# `lsl-http.header-count`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `lsl-http.header-count` | 64 request headers | `crates/ferroan-region/src/lsl_http.rs` | hard | no | The header copy has no cap. The four synthetic names are written after this check. Ferroan refuses the 65th request header. |
