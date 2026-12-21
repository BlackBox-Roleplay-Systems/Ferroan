# `iar.save-items`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.save-items` | 65,536 items written in one IAR save | `crates/ferroan-scene/src/iar/save.rs` | hard | no | `SaveInvItem` (168–264) writes one member per item with no count bound, and `CountItems` is the tally the saved event reports. The same value as `iar.load-items`. Ferroan charges an item before its member is written and refuses past the cap, after the items before it are written. |
