# `lsl-http.query-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `lsl-http.query-bytes` | 8,192 bytes | `crates/ferroan-region/src/lsl_http.rs` | hard | no | The raw query, including its leading `?`, is bounded before it is parsed. Ferroan refuses a longer raw query and reports the refusal. A fully percent-encoded value can be refused here even when the decoded header would fit in `lsl-http.value-bytes`. The decoded header remains `lsl-http.value-bytes`. |
