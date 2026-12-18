# `script.url-events`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.url-events` | 64 posts | `crates/ferroan-scripting/src/executor.cpp` | hard | no | The pin's `UrlModule` posts its `http_request` through the engine's `PostScriptEvent` (`UrlModule.cs` 227-230, 279, 308-310), and the per-script event queue holds the post at the same 64 depth as `script.event-queue` (`RuntimeState.cs` `QueueEvent`). The region session's URL queue — the engine's pending-event set is a bitmask and carries no arguments — keeps the same depth, and a post past it is dropped as the pin drops it. The readout reports the bound once per drive that dropped a post; the observed value is the depth the dropped post met, one more than the cap. The same count is `kUrlEvents`. |
