# `script.min-delay-events`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.min-delay-events` | 64 events | `crates/ferroan-scripting/src/thread.rs` | hard | no | Trace lines one held region start's minimum event delay readout keeps (P4.10). Pin10 has no such log; the pin's harness taps the engine's events. A line past the cap is dropped and the readout reports the count, the shape `script.perms-events` gives a permission session's log. This is not `script.event-queue`, which bounds a script's posted events. |
