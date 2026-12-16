# `script.region-start-slices`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.region-start-slices` | 8 slices of 2.5 ms per drive | `crates/ferroan-scripting/src/thread.rs`, `crates/ferroan-scripting/src/executor.cpp` | hard | no | The pin's scheduler gives each script `SCRIPT_TIMESLICE` (8) interpreter ticks a pass (`PhloxExecutionScheduler.cs` 66-68, `DoTimeslices`) and puts it back on the run queue. The SLua engine's windows are timed instead, so one drive of a held region-start session runs at most 8 windows of 2.5 ms (about 20 ms of script time). A drive that stops there with work left and no sleep goes to the back of the script thread's run queue, nothing is lost, and the delay is reported with this id. The same count is `FERROAN_EXECUTOR_REGION_START_SLICES`. |
