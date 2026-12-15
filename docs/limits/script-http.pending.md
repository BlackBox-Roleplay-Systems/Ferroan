# `script-http.pending`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script-http.pending` | 4,096 queued requests | `crates/ferroan-region/src/script_http.rs` | hard | no | `m_pendingRequests` has no cap. Ferroan refuses a new id past 4,096. |
