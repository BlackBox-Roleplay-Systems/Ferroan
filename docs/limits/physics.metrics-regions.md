# `physics.metrics-regions`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.metrics-regions` | 64 regions in one metrics report | `crates/ferroan-physics/src/console_cmds.rs` | hard | no | `JoltMetrics.Report` walks its dictionary with no cap (`JoltMetrics.cs` 172–189). Ferroan refuses a report past 64 regions and returns no line. A report inside the cap lists every region before the process sum. |
