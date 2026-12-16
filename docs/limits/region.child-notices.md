# `region.child-notices`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.child-notices` | 64 waiting child notices | `crates/ferroan-scene/src/frame.rs` | soft | no | Pin8's child-update queue is unbounded. A full queue rolls a movement pass back and defers an arrival; the drive catches up on a later frame. Ferroan reports the refusal. |
