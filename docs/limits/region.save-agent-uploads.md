# `region.save-agent-uploads`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.save-agent-uploads` | 8 waiting savers for one agent | `crates/ferroan-region/src/fetch_caps.rs` | hard | no | C# caps nothing per agent. The bound is the `NewFileAgentInventory` bound's number on the same route, so one agent's repeated saves cannot fill the region's list while another agent is still offered a path. An offer past 8 answers `uploader limit reached for this agent`. |