# `script.codec-result-units`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.codec-result-units` | 524,288 UTF-16 code units | `crates/ferroan-scripting/src/halcyon.rs` | hard | no | An alphabet encode builds its result with no cap (`HalcyonStringCodec.cs` 446-480), and the result is a string on the same 1024 KiB heap at two bytes per unit (`XMREngine.cs` 219, `XMRHeapTracker.cs` 300-303), so 524,288 units is the largest one encode answers. Ferroan refuses a result past that, under this id: each growing encoder checks the text it has built inside its loop and its result once more after the loop, and each initial reservation is clamped to the same cap, so no call reserves or answers more than this bound models. The largest recorded result is the 262,144-unit base16 encode of the largest vector input, inside the cap, so the bound refuses no vector. |
