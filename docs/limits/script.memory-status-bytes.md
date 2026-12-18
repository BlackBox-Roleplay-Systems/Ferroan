# `script.memory-status-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.memory-status-bytes` | 16,384 bytes | `crates/ferroan-scripting/src/functions/ossl_simulator.rs` | hard | no | The pin's `Util.GetPhysicalMemUse` (`Util.cs` 3669-3673 at Pin10) asks the process for its own `WorkingSet64` and bounds nothing: the figure comes from the OS, not from a file. Ferroan's Linux reader for the same figure reads the `VmRSS` line of the process's own `/proc/self/status` — the file `xtask/src/memory.rs`'s sampler reads — and a status file longer than 16,384 bytes is not the kernel's: the read stops one byte past the bound, the whole file is refused under this id with the observed length as its figure, and the `osGetSimulatorMemory` pair answers no reading, the same answer a host with no `/proc` gets. Linux writes about 1.5 KiB, so the bound is Ferroan's guard over the file, not a port of any pin cap. |
