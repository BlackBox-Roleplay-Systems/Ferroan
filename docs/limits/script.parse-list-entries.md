# `script.parse-list-entries`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.parse-list-entries` | 131,072 entries | `crates/ferroan-scripting/src/functions/mod.rs` | hard | no | The three list arguments of `iwParseString2List` are uncapped in Phlox, and a list entry costs 8 heap bytes (`LSL_Types.cs` 825). Ferroan refuses a call whose separators, spacers and args total more than 131,072 entries before it builds any delimiter text; the count follows the `yengine.migrate-items` rationale. |
