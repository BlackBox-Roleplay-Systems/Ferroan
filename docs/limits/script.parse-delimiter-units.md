# `script.parse-delimiter-units`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.parse-delimiter-units` | 524,288 UTF-16 code units | `crates/ferroan-scripting/src/functions/mod.rs` | hard | no | The delimiter texts `iwParseString2List` builds from the list entries are heap strings at 2 bytes per UTF-16 unit (`XMRHeapTracker.cs` 300–303). Ferroan caps their running total at the same 524,288 units as one source. A string entry's units are measured before its text is copied, so the refusal precedes that copy; the other kinds are counted as they are formatted, their widths bounded by their grammars. |
