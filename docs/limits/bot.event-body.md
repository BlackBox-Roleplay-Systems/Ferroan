# `bot.event-body`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.event-body` | 8 MiB | `tools/bot/src/caps.rs` | hard | no | `EventQueueGetModule.GetEvents` sends every queued event in one reply and libopenmetaverse does not cap the read. A larger reply fails that poll. |
