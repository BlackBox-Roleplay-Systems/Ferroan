# `script.listen-rate`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.listen-rate` | 20 listen events per script per second | `crates/ferroan-scripting/src/listens.rs` | hard | `[InWorldz.Phlox] MaxListenEventsPerSecond` | `PhloxListenManager.DefaultMaxListenEventsPerSecond` is 20 and the ini key ships commented (2568), so 20 stands; 0 or below delivers them all, as YEngine does with no per-script rate. `IsRateLimited` drops the event past the cap and counts it (646–694); the recording's burst is 20 delivered and 5 refused. Ferroan reports the drop. |
