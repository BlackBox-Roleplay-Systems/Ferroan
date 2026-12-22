# `lsl-http.url-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `lsl-http.url-bytes` | 8,192 bytes | `crates/ferroan-region/src/lsl_http.rs` | hard | no | The absolute path and a release string have no cap. Ferroan refuses a longer path before the request is stored. |
