# `wind.volumes-region`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `wind.volumes-region` | 16 volumes alive at one time in one region | `crates/ferroan-scene/src/wind_volumes.rs` | hard | `[Weather] max_volumes_region` | `WindVolumeStore.Create` refuses at the cap (`WindVolumeStore.cs` 67) and logs nothing; the code reaches a script as `osWindVolumeCreate`'s return (`OSSL_Api.cs` 1718-1729). Ferroan reports the refusal under this id with the live count as the observed value. Expired volumes are dropped before the count, as `Live` does, and a cap read below zero counts as zero, as `Math.Max(0, ...)` does (`WindModule.cs` 424). |
