# `live.memory-status-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `live.memory-status-bytes` | 16 KiB of `/proc/<pid>/status` | `xtask/src/memory.rs` | hard | no | No C# counterpart: the memory sampler is a Ferroan test tool. It reads `VmRSS` and `VmHWM` of a server the harness started. Linux writes about 1.5 KiB; a longer file fails that sample and the run. |
