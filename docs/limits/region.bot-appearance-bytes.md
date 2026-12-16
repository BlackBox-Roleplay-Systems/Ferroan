# `region.bot-appearance-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.bot-appearance-bytes` | 1 MiB per stored bot appearance | `crates/ferroan-scene/src/bot_persistence.rs` | hard | no | No matching cap: `SetPersistent` packs the bot's presence appearance and writes the result (`BotPersistenceManager.cs` 294–310, 353–354) whatever its size, and the column is a BLOB (206). 1 MiB is the class `region.npc-appearance-bytes` puts on an NPC create, which bounds the same value at the same door. Charged before any byte is bound into the insert, under route `bot.set-persistent`; a refusal answers the code the pin's own insert catch answers (`NOT_FOUND`, 374–379), so a caller cannot tell the two apart. |
