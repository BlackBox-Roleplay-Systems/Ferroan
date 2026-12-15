# TB103

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB103 | 25 Nov 2026, Q59 | `CoalescedSceneObjectsSerializer.cs` `TryFromXml`, `SceneObjectGroup.cs` `GetAxisAlignedBoundingBoxRaw` (2488), `SceneObjectPart.cs` `Scale` (`c401bceecd`) | A coalesced asset containing a part without a shape reads successfully. Writing the result throws `NullReferenceException` while measuring the part. Single-object `SOPToXml2` also throws when it reads `sop.Scale` | No dependency identified | The object reader supplies an empty shape and the group can be written. The oracle records the exception (D83) | Not filed yet |
