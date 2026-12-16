# `iar.save-members`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.save-members` | 262,144 | `crates/ferroan-scene/src/iar/save.rs` | hard | no | The members one IAR save writes. `Execute` (350–497) writes the control file and then one member per folder and per item the walk reaches, with no count bound, and `iar.members` is the figure this crate's IAR reader already puts on one walk. The same value as `oar.save-members` and `iar.members`. Ferroan refuses before the member past it is written, so the members before it stay in the archive. **It cannot fire**: the two walk caps stop the walk at 65,536 folders and 65,536 items, so one save writes at most 131,073 members against this 262,144, and the figure stays at the family's rather than at the reachable one. |
