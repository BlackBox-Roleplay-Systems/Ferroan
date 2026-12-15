# `bot.pending-acks`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.pending-acks` | 4096 sequence numbers | `tools/bot/src/circuit.rs` | hard | no | libopenmetaverse queues acks without a bound and flushes at 10. The bot flushes within 100 ms or at 10; past 4096 waiting acks the oldest is dropped, and the region resends that packet. |
