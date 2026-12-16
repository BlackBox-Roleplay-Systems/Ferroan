# `script.start-chat-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.start-chat-queue` | 64 notes | `crates/ferroan-region/src/region_scripts.rs` | hard | no | No matching queue at the pin, which sends each `llSay` to scene chat inside the script's call (`LSLSystemAPI.cs:1542`). A started item's sink runs on the script thread and only queues its drive's says for the region's one chat delivery thread, so the script thread never waits on the frame. A note that finds 64 already waiting is dropped with this readout. |
