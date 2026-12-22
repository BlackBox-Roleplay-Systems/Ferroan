# `udp.map-block-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.map-block-queue` | 150 queued world-map block requests per agent | `crates/ferroan-client/src/world_map.rs` | hard | no | `WorldMapModule.RequestMapBlocks` keeps `agentq.Count < 150`, and a past-cap request is dropped and blocks the agent for `SPAMBLOCKTIMEms` with one debug line (`WorldMapModule.cs` 975–981). Ferroan refuses the request and reports `udp.map-block-queue` at 151, then the block that request starts. |
