# `physics.sensor-sweep-pairs`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.sensor-sweep-pairs` | 256 marked sensor pairs per update | `crates/ferroan-physics/src/native.rs` | hard | no | One update's engine-reported sensor pairs (`_sensorPairsReported`, cleared by every `BeginSensorSweep`, `JoltPhysicsBackend.cs` 3489–3497 and 1614–1616). Pin9's dictionary is unbounded; a mark past the cap is counted here and not held, reported at the update's clear with the real dropped count, so the sweep can raise a second begin for a pair the engine reported in an update past the cap. |
