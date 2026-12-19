# `script.codec-list-entries`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.codec-list-entries` | 131,072 entries | `crates/ferroan-scripting/src/halcyon.rs` | hard | no | The `extraParams` list is read by index with no cap (`HalcyonStringCodec.cs` 103-122). An `LSL_Types` list entry charges 8 heap bytes (`LSL_Types.cs` 825), so the 1024 KiB heap (`XMREngine.cs` 219) holds 131,072 entries. Ferroan refuses a longer list before the input-codec scan, under this id. |
