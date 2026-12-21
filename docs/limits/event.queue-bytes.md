# `event.queue-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `event.queue-bytes` | 4 MiB per agent | `crates/ferroan-client/src/event_queue.rs` | soft | no | Each accepted agent has its own queue. The queue is not capped. Sixteen maximum events fit. The previous 1 MiB held five 4096 m ParcelProperties elements and refused the sixth. |
