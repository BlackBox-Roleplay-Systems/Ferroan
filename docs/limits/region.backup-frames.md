# `region.backup-frames`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.backup-frames` | 1,000,000 frames | `crates/ferroan-scene/src/persist.rs` | hard | no | `UpdateStorageEveryNFrames` has no upper bound in the pin. Zero would make the frame test divide by the interval. Ferroan refuses a configured interval below 1 or above 1,000,000 and reports this limit. The default is 200. |
