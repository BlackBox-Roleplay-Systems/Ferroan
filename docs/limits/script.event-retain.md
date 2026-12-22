# `script.event-retain`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.event-retain` | 256 events | `crates/ferroan-scripting/src/events.rs` | hard | no | Pin9 `QueueEvent` (`RuntimeState.cs` 481) still enqueues `on_rez`, `state_entry`, `state_exit` and `timer` with no further cap. Ferroan accepts those four past 64 and refuses every post, including those four, once 256 events are waiting. A take from the front frees one slot. |
