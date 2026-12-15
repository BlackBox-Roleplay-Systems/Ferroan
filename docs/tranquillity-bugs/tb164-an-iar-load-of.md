# TB164

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB164 | 26 Nov 2026, Phase 4 plan | `InventoryArchiveReadRequest.cs` `ModifySerializedObject` (531–536), `SceneObjectSerializer.cs` `ToOriginalXmlFormat` (426), and `SceneObjectPartInventory.cs` `GetScriptStates` (1952–1953) at `c401bceecd` | An IAR load of an object rewrites the asset while the object is not in a scene. `GetScriptStates` returns nothing, and the rewrite drops any `GroupScriptStates` the archive carried. The loaded object has no script state. Source inspection. | An operator restoring an inventory archive. No viewer protocol needs the state to be missing. | Object XML Ferroan writes carries no `GroupScriptStates` (P4.22), so this writer does not produce the block. A compare of archive load does not expect the state the archive carried. | Not filed yet |
