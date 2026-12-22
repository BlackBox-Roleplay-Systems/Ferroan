# `yengine.migrate-string`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.migrate-string` | 2,097,152 bytes | `crates/ferroan-scripting/src/codec.rs`, `crates/ferroan-scripting/src/write.rs` | hard | no | `BinaryReader.ReadString` has no cap. The default heap is 1024 KiB (`XMREngine.cs` 219) and a string costs 2 bytes per UTF-16 unit (`XMRHeapTracker.cs` 300–303), so a global string of 524,288 units is legal and can be 1,572,864 UTF-8 bytes. Ferroan allows 2 MiB and refuses a longer migration string, including a type code, before it copies the bytes. The writer refuses a longer string before it writes the seven-bit length. |
