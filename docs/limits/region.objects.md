# `region.objects`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.objects` | 100,000 prims | `crates/ferroan-scene/src/objects.rs`, `crates/ferroan-scene/src/stored_scene.rs` | hard | no | Scene startup has no region-wide object cap. The count is taken while that region's rows are read. Ferroan refuses as soon as the kept prims pass 100,000, which still admits the 40,000-prim measurement. A rez is refused and reported once stored plus runtime prims already reach the cap. A duplicate is refused and reported once the kept prims plus the copy's prim count would pass the cap; the pin's duplicate path has no capacity check at all. An arriving crossing is refused and reported once the kept prims plus the arriving group's whole prim count would pass the cap; the pin's incoming path has no capacity check either. Pin8's default modules have no prim-limit check. [D42](../DECISIONS.md). |
