# `region.agent-uploads`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.agent-uploads` | 8 waiting uploads for one agent | `crates/ferroan-region/src/fetch_caps.rs` | hard | no | C# does not cap one agent. A mesh fee and a texture both stay, and a sound, an animation and a snapshot fit under this bound. A new mesh fee drops that agent's earlier waiting mesh-fee path, so repeated fee clicks do not fill the 8. An offer past 8 answers `uploader limit reached for this agent` while the region still has room under `region.pending-uploads`. |
