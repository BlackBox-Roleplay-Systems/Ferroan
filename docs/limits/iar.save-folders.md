# `iar.save-folders`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.save-folders` | 65,536 folders written in one IAR save | `crates/ferroan-scene/src/iar/save.rs` | hard | no | `SaveInvFolder` (274–316) recurses per folder with no count bound, and the walk's own stack follows the tree's depth. The same value as `iar.load-folders` and `oar.parcels`. Ferroan charges a folder before its directory member and refuses past the cap, after the folders before it are written. |
