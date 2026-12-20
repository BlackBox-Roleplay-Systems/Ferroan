# `script.lane-events`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.lane-events` | 64 events per session | `crates/ferroan-scripting/src/executor.cpp` | hard | no | The pin posts every dataserver event a deferred call's body produces to the script's own event queue (`PostDataserverEvent` → `PostDataserverToPrim` → `PostScriptEvent`, `LSLSystemAPI.cs` 19538-19547, `PhloxEngine.cs` 2137-2163); that queue holds 64 events and drops an incoming ordinary event when full. Ferroan's per-session lane event queue keeps the pin's count: answers queue their events in answer order, an event arriving past 64 is dropped, and the drop reports here as the depth the dropped event would have made. |
