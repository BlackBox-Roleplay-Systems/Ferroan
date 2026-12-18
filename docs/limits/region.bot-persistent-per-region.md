# `region.bot-persistent-per-region`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.bot-persistent-per-region` | configured `MaxPerRegion`, default 50 | `crates/ferroan-scene/src/bot_persistence.rs` | hard | `[BotPersistence] MaxPerRegion` | `BotPersistenceManager.cs` 89 starts the field at 50, 139 reads the key, and `CheckCapacityLimits` 606–613 counts the region's active rows and refuses at `count >= cap`. The pin tests this cap first (606), so a store at both this cap and the owner's answers `REGION_CAP`, which is what tells that order apart; `ValidateForRespawn` 1039–1043 applies the same number a second way, against the in-memory set rather than the table, and P5.45b ports it. Same `>=` test and no unlimited gate as the other two. |
