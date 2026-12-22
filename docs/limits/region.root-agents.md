# `region.root-agents`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.root-agents` | 40 root agents | `crates/ferroan-region/src/simulation.rs` | hard | no | `RegionSettings.AgentLimit` defaults to 40 (`Source/OpenSim.Framework/RegionSettings.cs`). `Scene.CheckLandPositionAccess` returns true for `Permissions.IsGod` and `Permissions.IsEstateManager` before the count, then refuses with "The region is full" when root agents minus root NPCs reach that limit. Ferroan counts admitted root sessions, including one that has not finished arrival. Agents allowed past the count by the configured permissions handler use `region.root-bypass`. A same-agent replacement does not take a second place. |
