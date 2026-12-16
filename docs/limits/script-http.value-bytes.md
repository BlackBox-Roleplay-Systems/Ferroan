# `script-http.value-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script-http.value-bytes` | 8,192 bytes | `crates/ferroan-outbound/src/lib.rs` and `crates/ferroan-region/src/script_http.rs` | hard | no | A header name, header value, parameter string, or filter entry has no cap. Ferroan refuses a longer value. |
