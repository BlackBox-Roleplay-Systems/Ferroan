# TB280

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB280 | 9 Dec 2026, Q71 | Pin10 `7dbaf74dd6`, `SceneGraph.cs` `DuplicateObject` (2274–2277) | The nonexistent-prim warning logs the packet's group uuid: `LogWarning($"[SCENE]: Attempted to duplicate nonexistant prim id {GroupID}")` — the missing prim is `originalPrimID`. The log names the wrong value, and a `CanDuplicateObject` refusal leaves no trace at all. | Nobody: log text only. | Refuses silently and skips the unknown id (`crates/ferroan-scene/src/frame.rs` `duplicate_objects`); the pin's warning has no counterpart. | Not filed |
