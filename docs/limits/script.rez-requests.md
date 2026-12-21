# `script.rez-requests`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.rez-requests` | 64 requests | `crates/ferroan-scene/src/frame.rs` | hard | no | Default-script rezzes the region frame has accepted and not yet handed to the script thread (P4.17). The frame's request channel has no cap of its own. `TerrainFrame::rez_script` checks `script.chunk-bytes` and this count before it copies the source, and answers the caller with the size or backlog refusal. Once the frame hands a rez on, `script.command-queue` bounds it. |
