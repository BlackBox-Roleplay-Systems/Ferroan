# `script.clock-finite`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.clock-finite` | 2 finite floats | `crates/ferroan-scripting/src/executor.rs` | hard | no | The native `run_script` call takes the region clock pair as two floats. The pin's `llGetRegionFPS` returns `LastReportedSimFPS` and `llGetRegionTimeDilation` returns `Scene.TimeDilation` (`LSLSystemAPI.cs` 1852–1853) and returns the stored float as it is; the dilation ratio is guarded by `gaps <= steps` so it does not divide by zero. Ferroan refuses a pair whose either float is a NaN or an infinity before the native call, and reports it. The readout's configured value is 2, the number of floats in the pair, and its observed value is the count of non-finite floats. A finite pair, including 0 and a negative value, reaches the engine as it is. |
