# D126

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D126 | Stored `DisablePhysics` at region start | Ferroan reproduces Pin8: the region constructor reads the stored flag, and the Jolt scene then sets `PhysicsEnabled` true | Pin8 sets `PhysicsEnabled` from `!DisablePhysics` (`Scene.cs` 961) and `JoltScene` then assigns `scene.PhysicsEnabled = true` (`JoltScene.cs` 586), so a stored disable does not survive startup (TB162). The estate debug request and the console can still change it later. Manager default, 26 November 2026; the maintainer may override. P3.58 and P3.59. |
