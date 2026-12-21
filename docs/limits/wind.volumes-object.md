# `wind.volumes-object`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `wind.volumes-object` | 4 volumes alive at one time that one creating object holds | `crates/ferroan-scene/src/wind_volumes.rs` | hard | `[Weather] max_volumes_object` | The same refusal one level down (`WindVolumeStore.cs` 68-69). A nil creator object is not counted, as the pin's `IsZero` check leaves it, and the region cap still applies to it. Ferroan reports the refusal under this id with that object's live count. |
