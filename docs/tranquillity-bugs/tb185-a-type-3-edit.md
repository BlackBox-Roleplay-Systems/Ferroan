# TB185

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB185 | 26 Nov 2026, Q69 | `SceneObjectGroup.cs` `doChangeObject` (6102–6107) and `SceneObjectPart.cs` `UpdateRotation` (5190) at `c401bceecd` | A type 3 edit of a child sets the update to part-terse, then sets it back to none when the rotation equals the current rotation. `UpdateRotation` does nothing for an equal rotation, so the new offset reaches nobody and the change clock is not restarted. Source inspection. | No viewer depends on the lost update. | Send the terse update and restart the five-minute clock (D134). | Not filed yet |
