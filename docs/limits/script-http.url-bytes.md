# `script-http.url-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script-http.url-bytes` | 8,192 bytes | `crates/ferroan-region/src/script_http.rs` | hard | no | `StartHttpRequest` keeps the URL string with no cap. Ferroan refuses a longer URL before the request is queued. |
