# `lsl-http.body-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `lsl-http.body-bytes` | 16,384 bytes | `crates/ferroan-region/src/lsl_http.rs` | hard | no | The request stream and the response body are read whole. Ferroan refuses a longer body before it is stored. |
