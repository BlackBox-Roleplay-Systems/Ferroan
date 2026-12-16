# `console.sessions`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `console.sessions` | 32 sessions | `crates/ferroan-log/src/console.rs` | hard | no | `RemoteConsole.cs` `DoExpire` (lines 360–383 at the pin) removes a connection whose `last` is more than 500000 ms behind `Environment.TickCount`. The timer period is 5 seconds (line 129). `last` is set when the session starts (line 411) and when a poll checks or reads events (lines 621 and 641), not when a command arrives. C# does not cap the count. Ferroan compares a monotonic clock, so the 500 s idle check does not wrap. A new session past 32 is refused. |
