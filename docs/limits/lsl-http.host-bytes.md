# `lsl-http.host-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `lsl-http.host-bytes` | 253 bytes | `crates/ferroan-region/src/lsl_http.rs` | hard | no | `ExternalHostNameForLSL` has no cap. Ferroan refuses a longer host at construction. |
