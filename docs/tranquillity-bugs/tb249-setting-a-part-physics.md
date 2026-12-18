# TB249

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB249 | 3 Dec 2026, Q254 | Pin9 `41f18f983b`, `SceneObjectPart.cs` `PhysicsShapeType` setter (1951–1961) | Setting a part's physics shape type to none calls `Scene.RemovePhysicalPrim(1)` whenever the part has an actor, physical or not, so a nonphysical part's edit lowers `m_physicalPrim` and `ActivePrim` (stat id 12) can drop below the number of physical parts, even below 0. Seen by reading the pinned source while checking the Q254 physical-part count; not exercised by an oracle. | No known viewer depends on it. The statistics floater shows the count. | Ferroan counts the parts with a physical actor, so the edit lowers the count only for a physical part. | Not filed. |
