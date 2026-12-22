# `http.response-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `http.response-bytes` | caller limit, default 50,000,000 | `crates/ferroan-http/src/client.rs`, `crates/ferroan-region/src/simulation_client.rs` | hard | the form caller passes it, fixed for simulation | Region grid replies (including Groups V2 memberships and the region experience connector's replies at 1 MiB) and outbound simulation replies use 1 MiB. The simulation connector checks both the advertised length and the streamed bytes. C# does not cap the read. |
