# `physics.sensor-query-hits`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.sensor-query-hits` | 32 unique bodies in one `jolt sensortest` overlap window | `crates/ferroan-physics/src/sensor_query.rs` | hard | no | `SensorTest` allocates `new BodyId[32]` (`JoltScene.cs` 972) and `CollectUniqueBodies` writes at most the span, truncating silently (`JoltPhysicsBackend.cs` 4894–4910). Ferroan keeps the same console text — the count stops at 32, as the recording shows — and reports every dropped hit. The native overlap query that fills the window is a later row (P3.13a2, P3.3h). |
