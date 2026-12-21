# `capture.file-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `capture.file-bytes` | 64 MiB | `xtask/src/grid_capture.rs`, `xtask/src/avatars_capture.rs`, `xtask/src/experience_live.rs` | hard | no | No C# counterpart. A capture read stops at 64 MiB. A longer file fails the run. `live experience` reads the committed `POST /experience` capture under this cap. |
