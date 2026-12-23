# `udp.circuit-inbox`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.circuit-inbox` | 128 datagrams per circuit | `crates/ferroan-client/src/circuit.rs` | hard | no | Pin8 `LLUDPServer.cs` has no corresponding per-circuit cap. Ferroan refuses the newest datagram on a bound circuit and preserves the queued order. The login burst that arrives before its serve is `udp.pending-login-burst`, not this inbox. |
