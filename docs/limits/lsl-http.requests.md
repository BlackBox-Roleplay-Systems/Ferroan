# `lsl-http.requests`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `lsl-http.requests` | 4,096 pending requests | `crates/ferroan-region/src/lsl_http.rs` | hard | no | `m_RequestMap` has no cap. Ferroan refuses a new request past 4,096. |
