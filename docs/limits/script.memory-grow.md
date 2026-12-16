# `script.memory-grow`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.memory-grow` | 131,072 bytes | `crates/ferroan-scripting/src/executor.rs` | hard | no | Phlox `MemoryInfo.MAX_MEMORY` is `0x20000` (128 KiB) and Linden's `kDefaultMemoryLimit` is `1024 * 128` (`Executor.h` 23–24); both are 131,072 bytes, and `fixtures/script-memory/header.txt` records that limit at the pin. The grow request is carried through to the boundary operation: `ScriptThread::memory_grow` refuses a request past this cap before it takes a command slot and before it copies the source, and the boundary operation `executor::memory_grow` refuses it again before the native memory call, so a refused request copies no source and reaches neither the shim nor the engine. The VM's own limit still stops growth inside a running script. The readout's observed value is the requested bytes. |
