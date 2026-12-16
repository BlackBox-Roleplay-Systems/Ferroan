# `physics.vehicle-solver-panels`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.vehicle-solver-panels` | 256 Gauss-Legendre panels in one motor step | `crates/ferroan-physics/src/vehicle_solver.rs` | hard | no | Pin9's `VehicleMotorSolver` caps the panels at the same 256 (`VehicleMotorSolver.cs` 47 and 93) but reports nothing. The count comes from the host's step length and the script-held timescales (the shortest is at least `MIN_TIMESTEP_SCALE`), so a step past the cap integrates on 256 wider panels and reports the drop, route `vehicle-solver`, instead of looping without bound. A test covers the report. |
