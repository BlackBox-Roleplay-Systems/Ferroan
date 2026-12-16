# `region.bot-outfit-name-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.bot-outfit-name-bytes` | 255 bytes per outfit name at the bot create door | `crates/ferroan-scene/src/bot.rs` (the bound), `crates/ferroan-scene/src/frame.rs` (`create_bot`) | hard | no | No matching cap. 255 is the class the pin writes the strings beside it in — `SendAgentDataUpdate` carries a resident's names through `Util.StringToBytes256`, which truncates at 255 (`LLClientView.cs` 3174–3178, `Util.cs` 2880–2883) — and the name is folded and hashed into the outfit key (`BotManager.cs` 323–327) and kept as a map key by the outfit writes P5.47c ports (1612–1622, 1639–1647), so text with no bound would grow a hash input and two maps without limit. Charged before the name is folded, hashed or kept, under route `bot.create`, by the create door and by `OutfitStore::store_outfit`, the write P5.47c's saves will call. |
