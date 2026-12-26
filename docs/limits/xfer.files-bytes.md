# `xfer.files-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `xfer.files-bytes` | 64 MiB across every registered file | `crates/ferroan-scene/src/xfer.rs` | hard | no | No matching C# bound: the pin's `NewFiles` total grows with the registrations. Four times the per-file bound, so a producer can hold four maximum files at once; the working total — one terrain save, one mute list and a task inventory — is a few MiB at most. A replacement registration swaps one buffer for another (`XferModule.cs` 163), so the held total moves by the difference and not by the whole new size. |