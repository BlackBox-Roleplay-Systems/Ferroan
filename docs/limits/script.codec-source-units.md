# `script.codec-source-units`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.codec-source-units` | 524,288 UTF-16 code units | `crates/ferroan-scripting/src/halcyon.rs` | hard | no | `iwStringCodec` reads `str.Length` and runs the alphabets with no cap (`HalcyonStringCodec.cs` 93-101). The default script heap is 1024 KiB (`XMREngine.cs` 219) and a string costs two bytes per UTF-16 unit (`XMRHeapTracker.cs` 300-303), so 524,288 units is the largest input one script holds, the same count as `yengine.migrate-string`'s units. Ferroan refuses a longer input before the length sleeps, under this id and the route `script.codec`. The pin has no such refusal, so the recording does not carry it. |
