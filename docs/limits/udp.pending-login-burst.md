# `udp.pending-login-burst`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.pending-login-burst` | 32 datagrams | `crates/ferroan-client/src/circuit.rs` | hard | no | Pin8's pending queue is unbounded and expires after 60 seconds. Ferroan refuses the newest datagram past 32 and preserves the queued order. A repeated `UseCircuitCode` (same code, agent and session) is acknowledged and not appended. A different `UseCircuitCode` replaces the entry and drops the burst. An unreserved entry expires after 60 seconds. A code reserved when the login is accepted stays until that login is served or its login-connect deadline passes. |
