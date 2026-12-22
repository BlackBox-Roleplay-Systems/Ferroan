# `region.bot-persistent-per-owner`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.bot-persistent-per-owner` | configured `MaxPerOwner`, default 15 | `crates/ferroan-scene/src/bot_persistence.rs` | hard | `[BotPersistence] MaxPerOwner` | `BotPersistenceManager.cs` 88 starts the field at 15, 138 reads the key, and `CheckCapacityLimits` 616–626 counts the owner's active rows **in this region** and refuses at `count >= cap`. Same `>=` test and no unlimited gate as `region.bot-persistent-per-parcel`. The region filter is the pin's: an owner's bots in another region do not count, and because each region has its own file (`botpersistence_<region id>.db`, 146–152) the filter never excludes a row this store holds. |
