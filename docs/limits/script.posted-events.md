# `script.posted-events`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.posted-events` | 64 events | `crates/ferroan-scripting/src/thread.rs` | hard | no | The entries one held session's posted-object-event log keeps (Q272): what each touch or collision event became — ran, dropped or folded — with the detect records it carried, for the recording's readback. Pin10 caps no completed-event log; the harness's tap holds every completion of one run. An event past the cap still completes; the log drops its entry and the readout reports the count since the last readout, the shape `script.perms-events` takes. |
