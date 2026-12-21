# `script.region-pump-passes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.region-pump-passes` | 256 passes per drain | `crates/ferroan-scripting/src/thread.rs` | hard | no | The pin's master loop has no cap: it goes round again at once while a session is runnable (`PhloxMasterScheduler.cs` `WorkLoop`). The frozen-clock drain behind `ScriptThread::set_region_clock` (P4.6's verification seam, the pin's `Clock.SetSourceForTesting` with the harness's pump) stops after 256 passes with sessions still runnable, reports this id, and leaves the runnable sessions for the thread's own passes, which keep driving them. Nothing is lost; the cap only stops one command from spinning the script thread forever on a script that never finishes. A pass drives every runnable session, so the pass count alone does not bound what the command costs: `script.region-pump-drives` is the work half of the bound. |
