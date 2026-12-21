# `presence.agent-ids`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `presence.agent-ids` | 131070 user IDs per GetAgents call | `crates/ferroan-services/src/presence/http.rs`, `crates/ferroan-services/src/presence/service.rs` | hard | no | Pin8 has no count cap. This permits every list that fits a 1 MiB body, even empty IDs encoded as eight-byte `&uuids[]` terms after `METHOD=getagents`. |
