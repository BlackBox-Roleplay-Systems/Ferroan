# `client.group-updates`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `client.group-updates` | 8 group bridges per circuit | `crates/ferroan-client/src/circuit.rs` | hard | no | C# registers the 386 handler async (`LLClientView.cs` 8568) and `ProcessPacketMethod` 795–806 runs it on the client's `m_asyncPacketProcess` job queue, bounded at 5000 jobs per client and dropped past that with a warning (`JobEngine.cs` 66, 182–215). Ferroan spawns each bridge off the circuit loop and caps the in-flight bridges at 8 per circuit; a request past the cap is dropped with a readout and that 386 gets no 387. A finished answer past the channel's 8 slots is dropped with the same readout. |
