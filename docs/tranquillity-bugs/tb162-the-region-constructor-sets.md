# TB162

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB162 | 26 Nov 2026, Q178 | `Scene.cs` 961 and `JoltScene.cs` 586 at `c401bceecd` | The region constructor sets `PhysicsEnabled` from `!RegionSettings.DisablePhysics`. `JoltScene` then sets `scene.PhysicsEnabled = true`, so a stored disable does not survive startup. | No known viewer depends on the stored flag winning at startup. The estate debug request still changes it later. | Reproduce the override (D126). | Not filed yet |
