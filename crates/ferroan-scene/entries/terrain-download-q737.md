## Terrain download (P5.18e, Q737)

`frame/scene_terrain_download.rs` is the frame half of the viewer's terrain
`download filename`: `Scene::apply_request_terrain` runs `HandleTerrainRequest`
(`Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs`
1858-1891 at Pin10 `7dbaf74dd6`) against the region's own heightmap.
`frame.rs` carries the `mod` line, the `TerrainFrame::request_terrain` push and
the test module's own line, and `inbound.rs` the post and its apply arm; the
save, the two alerts, the registration and the opening packet are in the child
file, per the split's busy-file rule. The pin's `terr != null` (1863) is the
heightmap's presence, so a frame with no map drops the post as a brush post
without one does. The save is `terrain_formats::save_to_stream` over
`terrain.raw` — the Q733 saver the pin's `SaveToStream`
(`Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs` 562-580)
reaches — and a save that produces nothing, no loader matching the extension or
the `SupportedHeight > MaxHeight()` gate at 568 refusing the channel, and a save
that threw both answer the pin's `Terrain error` (1879-1883), the thrown one
logging as 1876 does first. The success path keeps the pin's order: the written
alert (1885), a fresh random Xfer key (1886, `(UUID.Random()).ToString()`),
`add_new_file` (1887, the Q735 engine and its first production caller), the
debug line (1889) and `SendInitiateDownload` (1890,
`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 6068-6075) as the
`AvatarPacket::InitiateDownload` the circuit frames reliable and plain. The
registration is inline and not a posted `Inbound::XferAddFile`: the pin
registers and sends in one call, and deferring it to a later frame would open a
window where the viewer's `RequestXfer` — which the opening packet prompts —
finds no file. The pin ignores `AddNewFile`'s boolean and so does this: a
Ferroan bound refusal reports inside the module and the packet still goes out,
as the pin's does. The viewer's own file name is the one external byte the
handler carries, cut at the field's width and reported under
[`terrain.download-name-bytes`](../../../docs/limits/terrain.download-name-bytes.md)
where the pin fills the same `Variable 1` field through TB298's uncapped
overload; the download's own file is named by `SimFilename`, the registered key,
so a cut costs that viewer a shortened save name and never a wrong file — the
reason this site cuts where the upload sibling (TB394) refuses. The region runs
the packet's estate-command gate (`LLClientView.cs` 11236) and no owner gate,
unlike the bake's. The tests are
`src/frame/tests/terrain_download.rs`, over a hand-built scene with the post
applied the way the frame thread applies it: the success chain and the two
`Terrain error` shapes, the post dropped without a map, the name cut and its
report, and a fresh key per download. What those bytes are is Q733's fixture's
claim and what happens to them after the opening packet is Q735's;
[docs/found/Q737.md](../../../docs/found/Q737.md) records the row.
