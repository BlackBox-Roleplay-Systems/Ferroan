# `script.run-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.run-queue` | 64 scripts | `crates/ferroan-scripting/src/thread.rs` | hard | no | The script thread's run queue has no cap in Phlox. Ferroan refuses the 65th script, and it refuses a due `WakeEvent.None` that would make 65. A preempted script keeps a native instance. The 65th retained instance is refused before the engine opens it, and finishing one frees that slot. A resume while the script is still on the sleep heap is refused until `tick` moves a due plain wake onto the run queue. A finished instance leaves the run queue, the waiting list and any plain sleep but keeps its non-plain wakes, so an armed timer still fires and posts; a failed one leaves everything. |
