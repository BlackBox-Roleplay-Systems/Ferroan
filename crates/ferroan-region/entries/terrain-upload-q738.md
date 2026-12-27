## Terrain upload (P5.18g, Q738)

The region's half of the viewer's terrain `upload filename` is the route, the one gate
and the decode worker. `SceneCall::UploadTerrain(String)` carries the viewer's own file
name from the circuit's (260) arm — the `terrain`/`upload filename` case of
`HandleEstateOwnerMessage`
(`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 11252-11255 at Pin10
`7dbaf74dd6`, behind `CanIssueEstateCommand(c.m_agentId, false)` at 11236) — to
`upload_terrain` in `src/main.rs`, which runs that ask through
`StaffGate::can_issue_estate_command` and answers a refusal as the pin's silent return
(11262): `Applied`, no alert, no `RequestXfer`, the connection lives. The upload runs no
owner gate, unlike the bake's (`TerrainModule.cs` 1551), because
`HandleUploadTerrain`
(`Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs` 1826-1856)
asks none; `src/circuit_dispatch.rs` 229-241 intercepts the call behind that gate, the
same three routed terrain calls it already carries, and `TerrainFrame::upload_terrain`
posts it as one inbound slot and no answer, whose full-queue refusal is the pin's
packet-queue drop reported under the bound it already carries, while `src/scene_call.rs`'s
own arm refuses as the exhaustive fallback for a direct reach where the gate has not run.
The gate's own witnesses are in `src/main.rs`'s test module:
`a_260_terrain_upload_packet_answers_the_owner_and_nothing_for_a_stranger`, which sends a
real (260) packet through the closure `src/circuit_dispatch.rs` installs, and
`a_direct_terrain_upload_call_is_refused_by_the_dispatcher`, which reaches the arm with no
gate above it. The second route is the viewer's `SendXferPacket`, which the pin hands to
`OnXferReceive` and the download machine never subscribes: `SceneCall::XferUploadPacket`
carries no gate, because `HandleSendXferPacket` (10354-10358) runs none, and it carries the
agent the circuit received the packet on, because 1845 subscribes the upload's handler on
that one client and the frame therefore answers a packet only for the viewer the region's
single place belongs to. `Inbound::XferAbort` runs the download machine's `abort_xfer` and
the upload's `abort_terrain_upload` in order, and the two answer differently: the download
answers any client's id, because `XferModule.NewClient` (201-203) subscribes it on every
client and Q735 registered that, while the upload answers one client's, and only on its own
id (1725), because 1846 subscribes its handler on the client that asked and 1809 takes that
subscription off again.

The decode worker is this crate's, `src/terrain_decode.rs`: one `tokio::spawn`ed task,
started once at `src/startup.rs` 1291-1296 beside the store worker and aborted in both
the register and the shutdown cascade, taking a `tokio::sync::mpsc::Receiver` of
`TerrainDecodeJob` the frame hands over when an upload's last packet arrives. The work
runs inline on that task and not on `spawn_blocking`, for the reason `map_upload.rs`
records — a `spawn_blocking` handle ignores `abort()`, and every other worker in this
region's cascade is aborted — and it runs `ferroan_scene::terrain_formats::decode_from_stream`
over the assembled file, then posts the channel back to the frame, which merges it. The
queue is one job deep, bounded by
[`region.terrain-decode-jobs`](../../../docs/limits/region.terrain-decode-jobs.md) and
reported through `ferroan-diag` on the route `terrain-decodes` when it is full: the file
is dropped, the ground is untouched and the viewer keeps the alert they were already
sent, which is the cost of the pin's own order — `HandleTerrainApplication` frees the
region's upload place at 1737-1739 before it loads at 1750-1751, so a second upload begun
inside one decode can complete first. A closed queue is no worker, and abandons the file
with its own log line as `region.terrain-saves` does for a region with no object store.
The frame builds the channel once at open and hands the receiver out exactly once through
`terrain_decode_inbox`, so a region cannot start two workers; a second call answers
`None`, and `the_worker_takes_a_handed_off_file_and_the_frame_answers_it` asserts it
while driving three refused files through the real worker and the real frame and a fourth
upload's ask behind them. Everything past the gate — the place, the alerts, the size
bound, the merge and the bake — is the scene crate's, in
[`ferroan-scene's terrain upload section`](../../ferroan-scene/entries/terrain-upload-q738.md)
and its `frame/scene_terrain_upload.rs`; the machine the file is assembled by is Q736's
and its caller claim is corrected there. [docs/found/Q738.md](../../../docs/found/Q738.md)
records the row.
