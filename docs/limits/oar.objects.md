# `oar.objects`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.objects` | 65,536 `objects/` members in one OAR load | `crates/ferroan-scene/src/oar/objects.rs` | hard | no | `LoadObjects` reads every `objects/` file the walk kept. The same value as `oar.parcels`. Ferroan refuses the load's objects before parsing any and places nothing; the archive's own member count still reports under `oar.members`, and a member past `oar.object-bytes` reports under that id first. |