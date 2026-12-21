# `physics.vehicle-halcyon-steps`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.vehicle-halcyon-steps` | 256 Halcyon steps (of 15 ms) per collision step | `crates/ferroan-physics/src/vehicle_step.rs` | hard | no | Pin9's `StepsDue` (`VehicleController.cs` 2861-2869) has no cap: the count comes from the host's step length, so a large configured physics timestep would loop the motor, hover and attractor laws without bound. A collision step that would run more than 256 Halcyon steps runs 256, drops the time past the cap and reports the drop, as the substep accumulator does for a heartbeat past its cap; the route names which clock hit it (hover, linear-motor or angular-motor). A non-finite step or carry resets that clock's carry instead of leaving it non-finite forever, which would silently disable every Halcyon sub-step for the life of the vehicle. |
