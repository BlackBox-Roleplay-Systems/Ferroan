# `script.parse-source-units`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.parse-source-units` | 524,288 UTF-16 code units | `crates/ferroan-scripting/src/functions/mod.rs` | hard | no | `iwParseString2List` takes its source string uncapped. The default heap is 1024 KiB (`XMREngine.cs` 219) and a heap string costs 2 bytes per UTF-16 unit (`XMRHeapTracker.cs` 300–303), so 524,288 units is the largest string the heap holds whole. Ferroan counts units, two per astral character, and refuses a longer source before it copies. The refusal is not part of the recording. |
