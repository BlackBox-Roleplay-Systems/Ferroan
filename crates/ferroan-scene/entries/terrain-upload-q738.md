## Terrain upload (P5.18g, Q738)

`frame/scene_terrain_upload.rs` is the frame half of the viewer's terrain
`upload filename`: `Scene::apply_upload_terrain` runs `HandleUploadTerrain`
(`Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs`
1826-1856 at Pin10 `7dbaf74dd6`), `Scene::apply_xfer_upload_packet` runs the route
`HandleSendXferPacket`
(`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 10354-10358)
makes into `XferReceive`, and `Scene::abort_terrain_upload`,
`Scene::terrain_upload_complete` and `Scene::apply_terrain_decoded` run
`AbortTerrainXferHandler` (1721-1731), `HandleTerrainApplication` (1733-1787) and
`HandleTerrainUploadFailure` (1815-1824). `frame.rs` carries the `mod` line, the
three `TerrainFrame` pushes, the `TERRAIN_DECODE_JOBS` bound, the job type and the
channel factory, `frame/scene_state.rs` the three `Scene` fields, `frame/scene_open.rs`
the channel and its one hand-out, `frame/inbound.rs` the four posts and their arms and
`src/lib.rs` the export; the place, the alerts, the hand-off and the merge are in the
child file, per the split's busy-file rule the download and the bake keep. The machine
underneath is Q736's `xfer_upload`, which holds no clock, sends nothing and routes
nothing; what this file adds is the three things around it — `TerrainUploadPlace`, the
viewer it belongs to and its last-activity stamp, the four ways the place is freed, and
the load. The place is one per region and the second viewer is told to wait its turn
(1851-1854, two spaces after the period); a place whose viewer left or that received
nothing for `TerrainUploadIdle`, two minutes (1793), is given up when the next upload
asks (1831-1836), logged as 1834 does and freed as `DropTerrainUploader` (1805-1813)
does; an abort ends the upload only for the client 1846 subscribed and only on its own id
(1725), and alerts `Terrain Upload aborted by the client` (1728); a completed file frees the
place *before* the load (1737-1739), answers `Terrain Upload Complete. Loading....` (1742), and
hands the file to the region's decode worker under the viewer's own name. The size the machine
begins with is `MaxTerrainFileSize()` (1799-1803) over this region's own geometry,
`max(13 * points, 16L << 20) + 65536`, re-derived in `max_terrain_file_size` and not read
off Q736's ceiling constant, which is a different figure; the two refusals that follow
name different numbers, the declared size and both figures, and the real size and only
the maximum (`EstateTerrainXferHandler.cs` 114-118, 122-123), each sending the pin's
hand-built abort and freeing the place. A region with no terrain channel has no terrain
module to load into, and 1746's `else` answers
`Unable to apply terrain.  Cannot get an instance of the terrain module` (1785) without
decoding; the pin's `terr != null` is the heightmap's presence here, as it is in the
download. The decode is the region's — one long-lived task in
`crates/ferroan-region/src/terrain_decode.rs` running
`terrain_formats::decode_from_stream`, bounded at one job under
[`region.terrain-decode-jobs`](../../../docs/limits/region.terrain-decode-jobs.md) —
because the pin decodes inside the call that received the last packet (1750-1751,
`TerrainModule.LoadFromStream` 450-478) and Ferroan's frame thread does no such work
(D6). The split is free rather than defensive: 461 assigns the channel from the loader
and 462 merges it, so a loader that throws never reaches the merge, and a broken or
cut-off file leaves the old ground exactly as it was on both sides. The pin's four
catches answer two alerts here, and the reasoning is in the file: `EndOfStreamException`
derives from `IOException`, so the three loaders' runs out of stream — LLRAW's `ReadByte`,
RAW32's `ReadSingle` and a `.ter` walk's `ReadInt32` — reach 1759 beside the image family's
null decode, which `TerrainModule` 465-469's `NotImplementedException`-only catch lets out
of the lock; a `TerrainException` (468, 477) derives from `Exception` alone and reaches
1777-1781, as do the loaders' length, edge and taint-word guards, which at the pin are an
undefined cast, an `OverflowException` or an `IndexOutOfRangeException`.
`TerrainError::is_io_exception` carries that mapping, and the stream-end reads are their
own variants beside the guards they must not be confused with. The two security catches
(1763-1776) derive from `SystemException`, so neither would take an `EndOfStreamException`
either, and they answer file-system and code-access failures a `MemoryStream` load does not
reach — in the pin as much as here — so their text carries no constant. `apply_terrain_decoded` then merges at 462's three zero arguments, calls
`apply_bake_terrain` for 463's `UpdateBakedMap()`, logs 472 and sends the extension
alert (1753-1754), the extension being `new FileInfo(filename).Extension` as
`loaded_extension` reads it — .NET's `Path.GetExtension` rule, measured against .NET 10
and recorded by the oracle `bot_persistence.rs` 355-386 already holds. The merge taints
every cell it changes, so the frame loop's two existing passes broadcast the ground and
store it and this file sends no `LayerData` and writes no row. The tests are
`src/frame/tests/terrain_upload.rs`, over a hand-built scene with the posts applied the
way the frame thread applies them, measured against `fixtures/terrain-formats`' committed
`.raw` body and the digest and eleven cells the pin's module recorded for it, plus three
unit tests in the ported file itself over the size expression, the extension and the six
alert texts; the worker's own round trip is
`crates/ferroan-region/src/terrain_decode.rs`'s, and the route out through the circuit is
`crates/ferroan-client/src/circuit_tests.rs`'s. What those bytes are is Q733's fixture's
claim and what the machine does with them is Q736's;
[docs/found/Q738.md](../../../docs/found/Q738.md) records the row.
