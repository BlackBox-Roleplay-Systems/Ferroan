# `region.bot-name-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.bot-name-bytes` | 255 bytes per stored bot name | `crates/ferroan-scene/src/bot_persistence.rs` | hard | no | No matching cap: `SetPersistent` writes `sp.Firstname ?? "Bot"` and `sp.Lastname ?? "Resident"` (`BotPersistenceManager.cs` 344–345) whatever their length, into two `TEXT NOT NULL` columns (195–196). 255 is the class the pin writes these strings in — `Util.StringToBytes256` truncates there (`Util.cs` 2880–2883) — and the same number `region.npc-name-bytes` and `region.bot-outfit-name-bytes` use, so text with no bound would grow a row and the three index scans that read it without limit. Charged before either name is bound into the insert, each on its own so a wide last name is not missed behind a short first one, under route `bot.set-persistent`. |
