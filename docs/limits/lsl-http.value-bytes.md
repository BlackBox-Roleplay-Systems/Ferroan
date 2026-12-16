# `lsl-http.value-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `lsl-http.value-bytes` | 8,192 bytes | `crates/ferroan-region/src/lsl_http.rs` | hard | no | A header, query, path info, content type, shard, user agent, object name, or region name has no cap. Ferroan refuses a longer value. |
