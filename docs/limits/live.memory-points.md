# `live.memory-points`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `live.memory-points` | 16 points per process in one run | `xtask/src/memory.rs` | hard | no | No C# counterpart. A grid run takes `idle`, one `handshake` point per bot login and `after logout` (`live run all grid` takes 13); `live memory` adds `settled` or `scene arrived` and at most 8 points for its one Robust. The last slot is kept for `after logout`: a point past the first 15 is not taken, the line ends `, N points dropped (limit live.memory-points)`, each drop reports through the limit, and the run goes on. |
