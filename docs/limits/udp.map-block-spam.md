# `udp.map-block-spam`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.map-block-spam` | 30000 ms per agent | `crates/ferroan-client/src/world_map.rs` | hard | no | `SPAMBLOCKTIMEms` is 30000 (`WorldMapModule.cs` 901) and a past-cap request sets `spamBlocked[agentID] = now + SPAMBLOCKTIMEms` (979). C# writes one debug line and sends nothing for a blocked agent. Ferroan refuses the request and reports `udp.map-block-spam` with the milliseconds still blocked. An agent is released when its block has expired and its queue has drained (921–932), and the slow expire pass releases at most one blocked agent per request, the first key only (936–953). |
