# `region.terrain-frames`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.terrain-frames` | 1,000,000 frames | `crates/ferroan-scene/src/frame.rs` | hard | no | `UpdateTerrainEveryNFrames` (`Scene.cs` 1158 at Pin10, 1157 at the Pin8 the Q382 row cites) has no upper bound in the pin, and its `GetInt` answers the default for a key it cannot parse; a configured 0 would make the frame test divide by zero. Ferroan refuses a configured interval below 1 or above 1,000,000 at open, as `UpdateStorageEveryNFrames` is refused there (`region.backup-frames`), and reports the range cases here; a value that is not a signed integer stops the open without this limit, as the backup key's does. The default is 1000. |
