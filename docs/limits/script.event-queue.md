# `script.event-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.event-queue` | 64 events | `crates/ferroan-scripting/src/events.rs` | hard | no | Phlox `MAX_EVENT_QUEUE_DEPTH` and `RuntimeState.MAX_EVENT_QUEUE_SIZE`. An ordinary event past that depth is dropped. `on_rez`, `state_entry`, `state_exit` and `timer` stay queued. This is not the viewer id `event.queue`. |
