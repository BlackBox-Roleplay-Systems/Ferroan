# `http.post-body`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `http.post-body` | 1 MiB | `crates/ferroan-region/src/simulation.rs`, `crates/ferroan-region/src/simulation_client.rs`, `crates/ferroan-services/src/login/http.rs` | hard | no | No matching cap. The region answers 413 on an oversized inbound body. The login router bounds the wire body and the decompressed body alike in both of its modes, answering 413 and reporting the refusal only for a body past the bound at the size that breached it; a read the stream fails for another reason is logged and answered the 500 the pin's generic request-read path attempts, with no counted refusal. The outbound connector refuses oversized JSON before compression or delivery. |
