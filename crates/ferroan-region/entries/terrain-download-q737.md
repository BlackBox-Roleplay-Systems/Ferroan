## Terrain download (P5.18e, Q737)

The region's half of the viewer's terrain `download filename` is the route and
the one gate. `SceneCall::RequestTerrain(String)` carries the viewer's own file
name from the circuit's (260) arm — the `terrain`/`download filename` case of
`HandleEstateOwnerMessage` (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs`
11247-11250 at Pin10 `7dbaf74dd6`, behind `CanIssueEstateCommand(c.m_agentId, false)`
at 11236) — to `request_terrain` in `src/main.rs`, which runs that ask through
`StaffGate::can_issue_estate_command` and answers a refusal as the pin's silent
return (11262): `Applied`, no alert, the connection lives. The download runs no
owner gate, unlike the bake's (`TerrainModule.cs` 1551), because
`HandleTerrainRequest`
(`Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs`
1858-1891) asks none; `src/circuit_dispatch.rs` intercepts the call behind that
gate and `TerrainFrame::request_terrain` posts it as one inbound slot and no
answer, whose full-queue refusal is the pin's packet-queue drop reported under
the bound it already carries, while `src/scene_call.rs`'s own arm refuses as the
exhaustive fallback for a direct reach where the gate has not run. The gate's
own witnesses are in `src/main.rs`'s test module:
`a_260_terrain_download_packet_answers_the_owner_and_nothing_for_a_stranger`,
which sends a real (260) packet through the closure
`src/circuit_dispatch.rs` installs, and
`a_direct_terrain_download_call_is_refused_by_the_dispatcher`, which reaches
the arm with no gate above it. Everything past the gate — the
save, the two alerts, the Xfer registration and the opening `InitiateDownload` —
is the scene crate's, in
[`ferroan-scene's terrain download section`](../../ferroan-scene/entries/terrain-download-q737.md)
and its `frame/scene_terrain_download.rs`; the machine the file is registered
with is Q735's and its caller claim is corrected there.
[docs/found/Q737.md](../../../docs/found/Q737.md) records the row.
