# `event.queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `event.queue` | 256 events per agent | `crates/ferroan-client/src/event_queue.rs` | soft | no | Each accepted agent has its own queue. The queue is not capped. |
