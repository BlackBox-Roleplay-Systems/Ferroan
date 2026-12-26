## Part-camera writes (Q480d)

`frame/scene_part_camera.rs` holds the four P4.G9.6d write handlers and this
crate's whole edit to the row is that module, the `mod` line beside the other
row-owned modules, the four arms in `TerrainFrame::scene_call`'s match, the
`Request::PartCameraState` variant and its arm, and the `mod tests` line beside
`part_camera_replay`. The pin's four bodies are `LSLSystemAPI.cs` 3627-3635,
3681-3689 and 3691-3694 at Pin10 `7dbaf74dd6`, and each is a bare field write:
`llSetCameraEyeOffset` and `llSetCameraAtOffset` call one `SceneObjectPart`
setter each (5509-5512 and 5504-5507), `llSetLinkCamera` loops `GetLinkParts`
(7050-7079) calling the eye and then the at setter on every selected part, and
`llForceMouselook` calls `SetForceMouselook(mouselook != 0)` (5514-5517). All
three setters assign their field and nothing else — no `HasGroupChanged`, no
`ScheduleFullUpdate`, no `TriggerScriptChangedEvent` and no packet — so the
three `ScriptFieldEdit` arms the row adds to `StoredScene::apply_script_field`
carry `(0, false, false)`, the shape Q469's plain-property writes carry, and
`offer_script_effect` has nothing to offer. The value reaches a viewer through
the pin's own two readers and no third: `sit_response_values`, which reads the
three fields off the stored part, falls back to the root's when a child's two
offsets are both zero and otherwise takes the part's rotation and offset
(`ScenePresence.cs` 3530-3558), and the part's region-store columns
(`PGSQLSimulationData.cs` 1901-1912, bound by `persist.rs` and read back by
`objects.rs`), so a write survives a save and a restart with no packet of its
own. The setters clamp nothing and test no finiteness, so neither does this
row: a NaN or an infinity lands in the part as the pin's would, and the
recording's `non-finite` section carries one of each of the three — the root's
eye the NaN, the root's at the positive infinity and, through the link form,
the child's eye the negative infinity — with the replay comparing all three.
What the region-store columns make of a non-finite value is past this row's
setters and is not settled here: `persist.rs` 723-728 binds the six floats as
plain parameters and no test in this row writes a non-finite value through
them. The null host is not one answer over the four — the three host forms
dereference `m_host` with no check, so a gone part answers
`SceneAnswer::Failed` as the pin's body throws, while `llSetLinkCamera` reaches
`GetLinkParts`, whose first statement is `m_host?.ParentGroup` with a null
break, and answers Void for an empty selection exactly as a link number past
the prim count or an unknown negative one does. The selection the loop runs is
`StoredScene::link_parts`, which this row does not change, and what the
recording carries of it is in three sections: `selectors` and
`selectors-child-host` run the five constants and the two silent numbers over a
three-prim group with the root and the first child as host, and `set-reach`
runs the two set-shaped constants the other way round, because the constant
that writes last is the one whose reach on every part the after-lines show —
`selectors` runs `LINK_SET` first so that `LINK_ALL_CHILDREN`'s own reach stays
visible in the root's after-line, and that leaves `LINK_SET`'s pair on the two
children overwritten before the read.
