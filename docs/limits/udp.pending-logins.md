# `udp.pending-logins`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.pending-logins` | 61 source endpoints | `crates/ferroan-client/src/circuit.rs` | hard | no | Pin8 tracks pending circuits by endpoint and removes the cache when `HandleUseCircuitCode` fails (`LLUDPServer.cs` 1615-1688). Ferroan remembers one login per endpoint for 40 ordinary and 21 bypass admissions. A `UseCircuitCode` with the same code, agent and session is acknowledged and not queued again, and that entry moves to the back. A different `UseCircuitCode` replaces the entry and drops the old burst. An unreserved entry expires after 60 seconds, as Pin8's `AddOrUpdate` of 60 does (`LLUDPServer.cs` 1285). A code reserved when the login is accepted stays until that login is served or its login-connect deadline passes. A new endpoint at capacity evicts the oldest and records a `drop`. |
