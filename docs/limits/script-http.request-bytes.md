# `script-http.request-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script-http.request-bytes` | 16,384 bytes by default, the configured `HttpBodyMaxLenMAX` | `crates/ferroan-region/src/script_http.rs` | hard | `[Network] HttpBodyMaxLenMAX` | The pin caps the response read, not the outbound body. Ferroan refuses an outbound body larger than the configured maximum. The response read still follows the pin's 64..maximum clamp. |
