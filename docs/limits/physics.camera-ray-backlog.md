# `physics.camera-ray-backlog`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.camera-ray-backlog` | 256 waiting camera rays | `crates/ferroan-physics/src/thread.rs`, `crates/ferroan-scene/src/frame.rs` | hard | no | Pin8's camera queue is an unbounded `ConcurrentQueue` (`JoltScene.cs` 2676, enqueue at 2690). Ferroan answers a request past 256 with a miss and does not queue it. The frame runs the callback for that miss at once, so it holds at most 256 unanswered rays whether physics is on or off and whether the viewers are still there; a ray past that is refused in the frame with the same id and the same miss. The queued rays are cast after physics resumes. The bound is distinct from `CameraRayBudgetMs` (default 30). The frame heartbeat is not this queue. |
