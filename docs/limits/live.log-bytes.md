# `live.log-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `live.log-bytes` | 64 MiB | `xtask/src/avatar_live.rs` | hard | no | No C# counterpart. Avatar-service readiness and error reporting read at most 64 MiB of a log. A mismatch or log excerpt keeps 2,000 bytes on a character boundary. |
