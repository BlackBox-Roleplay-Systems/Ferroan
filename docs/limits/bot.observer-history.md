# `bot.observer-history`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.observer-history` | 256 entries per list per observing circuit, 2,048 datagrams for the 500-part load | `tools/bot/src/scenario/observer.rs`, `tools/bot/src/session.rs` | hard | no | The test viewer retains kill IDs, name replies, changed minimap cells and, for prim arrival, at most 256 full, terse and throttle datagrams per circuit. The 500-part store handoff allows 2,048 datagrams per circuit including repeats. A full history fails the observation. |
