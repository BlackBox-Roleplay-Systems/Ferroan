# `script.perms-events`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.perms-events` | 64 events | `crates/ferroan-scripting/src/executor.rs` | hard | no | Events one permission session's observation log keeps (P4.12). Pin10 caps no completed-event log. An event past the cap still runs; the log drops its line and the readout reports the count. This is not `script.event-queue`, which bounds a script's posted events. |
