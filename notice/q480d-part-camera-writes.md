Q480d's part-camera write path follows Tranquillity `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
(`llSetCameraEyeOffset` 3627-3630, `llSetCameraAtOffset` 3632-3635,
`llSetLinkCamera` 3681-3689, `llForceMouselook` 3691-3694; `GetLinkParts`
7050-7079, its null-safe first statement at 7052-7053, the `case 0: case
LINK_ROOT:` twin at 7068-7069 and the default branch's `1 < n <= PrimCount`
guard at 7072-7077; `llSetScale`'s null-host return at 2041 and `SetColor`'s
null check at 7256, the two writes beside this row's that answer void for a
gone host, and `SetColor`'s unconditional `SendFullUpdateToAllClients` at
7262, the packet this row's four do not send),
`Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs` (the three fields
418-420, their setters 5504-5517, their getters 5519-5531,
`TriggerScriptChangedEvent` 4751-4756 and the `Scale` setter's post at 1273),
`Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs` (the sit response's
three reads at 3530-3533, the child-to-root fallback at 3541-3544 and the send
at 3556-3558), `Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs`
(`isTimeToPersist` 293-298 and `ProcessBackup`'s `HasGroupChanged` gate at
3291, which is why a camera write causes no save of its own),
`Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs` 1901-1912 (the three columns
the write has to survive into),
`Source/InWorldz.Phlox/Compiler/DefaultConstants.cs` 290-295 (the five link
constants the recording's scripts spell as literals, because Ferroan's own LSL
front end registers no constant table for them) and
`Source/InWorldz.Phlox/Compiler/GenVisitor.cs` 87-95 (`FormatFloat`, TB309: a
float literal that saturates to an infinity is written as text the assembler's
lexer cannot read, so the recording's non-finite values are expressions the
engine evaluates), all at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
None of those sources is copied. The four bindings under
`crates/ferroan-scripting/src/bindings/` are new Ferroan code — trampolines in
the shim's own idiom, not fragments lifted from it — and
`crates/ferroan-scene/src/frame/scene_part_camera.rs`, the three
`ScriptFieldEdit` variants and their arms in
`crates/ferroan-scene/src/stored_scene.rs` and the frame's four dispatch arms
are the port of the four bodies above, new under MIT.
`tools/script-oracle/Sets/PartCamera.cs` adds no file from the pin either: it
builds the seven sections' six scripts from the case table, drives the pinned
Phlox engine's own `GetLinkParts` and its three `SceneObjectPart` setters
through a real region scene, and records what the engine's getters answer off
the parts the scene holds after each script settled.
