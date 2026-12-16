# `region.npc-name-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.npc-name-bytes` | 255 bytes per name or group title at the create door | `crates/ferroan-scene/src/npc.rs` (the bound), `crates/ferroan-scene/src/frame.rs` (`create_npc`) | hard | no | No matching cap. 255 is the class the pin itself writes these strings in: `SendAgentDataUpdate` carries first, last and group title through `Util.StringToBytes256`, which truncates at 255 (`LLClientView.cs` 3174–3178, `Util.cs` 2880–2883), and the avatar block's NameValue is a two-byte length field (`LLClientView.cs` 7560–7561), so text with no bound would eventually wrap the block it lands in. Charged before any byte is kept, under route `npc.create`. |
