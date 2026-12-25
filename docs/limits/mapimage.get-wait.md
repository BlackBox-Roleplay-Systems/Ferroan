# `mapimage.get-wait`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `mapimage.get-wait` | 5000 ms | `crates/ferroan-services/src/mapimage/http.rs` | hard | no | The pin has this fuse: the GET handler takes `Monitor.TryEnter(ev, 5000)` on a process-static lock (`MapGetServerConnector.cs` 85) and answers 503 with `Retry-After: 10` and an empty body when the wait runs out. The port keeps both the wait and the answer — the readout charges the wait and one millisecond more — under the handler's `application/xml` preset, the preset the pin's `BaseHttpServer` has written before `ProcessRequest` runs and this branch does not override. The port's lock is per service instance where the pin's is process-static. `a_held_get_lock_answers_503_with_the_preset_and_retry_after` in `crates/ferroan-services/src/mapimage/http.rs` drives it. |
