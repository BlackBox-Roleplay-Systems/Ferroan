# `script.parse-result-items`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.parse-result-items` | 131,072 entries | `crates/ferroan-scripting/src/functions/mod.rs` | hard | no | The result list of `iwParseString2List` is uncapped in Phlox, and an entry costs 8 heap bytes (`LSL_Types.cs` 825). Ferroan checks before each of the four push sites — the head, the empty field, the spacer and the tail — and refuses the entry that would have been stored. The result text stays bounded by the source units and the delimiter texts, because the items are disjoint pieces of them. |
