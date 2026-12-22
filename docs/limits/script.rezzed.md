# `script.rezzed`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.rezzed` | 64 scripts | `crates/ferroan-scripting/src/thread.rs` | hard | no | Default scripts the script thread keeps counted in `ActiveScripts` after their `state_entry` (P4.17). Pin9's `SceneGraph.AddActiveScripts` has no cap. Ferroan refuses the 65th rez before the engine runs it, the same count as `script.run-queue`. `derez` frees the slot. |
