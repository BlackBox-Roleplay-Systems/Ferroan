# `script.event-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.event-queue` | 64 events | `crates/ferroan-scripting/src/events.rs` | hard | no | Phlox `MAX_EVENT_QUEUE_DEPTH` and `RuntimeState.MAX_EVENT_QUEUE_SIZE`. An ordinary event past that depth is dropped. `on_rez`, `state_entry`, `state_exit` and `timer` stay queued. The inbound `http_request` a granted URL's listener posts counts here too since Q844a, and so does its drop: the pin appends that event to the one `RuntimeState.QueueEvent` every event of the script shares and delivers the oldest (`RuntimeState.cs` 482, `PhloxExecutionScheduler.cs` 1527 at Pin10 `7dbaf74dd6`), so a queue the engine kept beside it would run the request after the script's other events rather than in the order they arrived. This is not the viewer id `event.queue`. |
