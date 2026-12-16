# Parcel selection observations

Run `cargo xtask parcel-select generate` to write
[observations.json](../../fixtures/parcel-select/observations.json). Run
`cargo xtask parcel-select verify` to repeat the observations and require the
same file. The live workflow runs it in its "Verify the oracles" step. The
runner builds the pin's `OpenSim.Framework` and `OpenSim.Region.CoreModules`
from the task-owned clone at `.scratch/oracle-sources/OpenSim-Tranquillity`,
checked out at the revision in [REFERENCES.md](../../docs/REFERENCES.md). It
does not start a region or a server. Set `FERROAN_REF` to the reference
checkouts root (the parent of `OpenSim-Tranquillity`) when it is not
`~/Git/reference`.

Each case drives the real
`LandManagementModule.ClientOnParcelSelectObjects`
(`LandManagementModule.cs` 1705-1708 at Pin10 `7dbaf74dd6`) over its real
`m_landList`, into the real `LandObject.SendForceObjectSelect`
(`LandObject.cs` 1743-1780) — the path the UDP `ParcelSelectObjects` handler
reaches through `LLClientView.HandleParcelSelectObjects` (10935-10949). The
scene is a real `Scene` over a real `RegionInfo`, the permission decision is
the real `DefaultPermissionsModule` (registered as `PermissionsModule.cs` 273
does), the parcel is a real `LandObject`, and the prims are real
`SceneObjectGroup`s entered into the real scene graph, with the pin's own
rebuild — `EventManagerOnParcelPrimCountUpdate`
(`LandManagementModule.cs` 1195-1210) — refilling `primsOverMe`, the list
`SendForceObjectSelect` walks, from it: the rebuild adds every group that is
present and not an attachment (1205-1207), a temporary-on-rez prim among
them, because `PrimCountModule`'s temporary skip (`PrimCountModule.cs`
171-172) is the tally's and has no counterpart in the list. A prim at local
id 0 is fed straight to `AddPrimOverMe`, after the rebuild, because the graph
cannot hold id 0 — `AttachToScene` allocates one
(`SceneObjectGroup.cs` 2385-2386) — which is the only way the
`obj.LocalId > 0` branch (`LandObject.cs` 1755) is reachable. The land
channel is a recording stand-in that captures the `List<uint>` handed to
`SendForceClientSelectObjects` (`LLClientView.cs` 6920). Nothing here
reimplements the decision.

Each record carries the input (the requester, their grid level, group
membership and powers, the estate, the parcel's owner, group and group-owned
flag, the prims over it with their local ids, owners, groups and
temporary/attachment marks, the request
type and the returned owner list) and what the pin observed: `thrown` (the
exception type, for a local id the land list does not hold — TB234, the dispatch
indexes `m_landList[local_id]` with no lookup), `called` (whether
`SendForceClientSelectObjects` ran, which separates a refused caller, never
reaching it, from an admitted caller with no match, reaching it with an empty
list) and `ids` (the forced local ids, sorted, since the pin's `primsOverMe`
is an insertion-ordered list a rebuild reshuffles).

The fixture also carries the header of the packet
`SendForceClientSelectObjects` writes, under `header`, measured on the
assembly the pin ships rather than read off the call site. That method sets
only `_Header.ResetList` (6932, 6937), `Data` (6958) and `Header.Zerocoded`
(6959) and never touches `Header.Reliable`, so the reliable bit on the wire is
the one `Packet.BuildPacket` constructs: `reliableAsBuilt` and
`zerocodedAsBuilt` are that constructed pair, `id` and `frequency` are the
packet's number and band, and the four `msg*` values are the `Helpers.MSG_*`
constants `LLUDPServer.SendPacketData` tests out of the flag byte to install
`ResendUnacked` (LLUDPServer.cs 820-821). `chunks` carries the flag byte and
the length of each of the three chunk shapes the pin's loop writes — the first,
a rest chunk and a full 251-id chunk — every one reliable and zero-coded, so
the bit does not depend on the chunk. The packet is never recycled either:
`PacketPool.ReturnPacket` pools four types and `ForceObjectSelect` is not one
of them (PacketPool.cs 195-231), so every `GetPacket` cold-builds.
`cargo test -p ferroan-client --lib
the_force_object_select_header_is_reliable_like_the_pins` reads it back and
checks the recorded id and frequency against Ferroan's own message.

The request types are `LandChannel.LAND_SELECT_OBJECTS_OWNER/GROUP/OTHER`
(2, 4, 8 — `LandChannel.cs` 49-51) and `ObjectReturnType.List` (16 —
OpenMetaverse `ParcelManager.cs` 44-58, the pin's NuGet UtopiaSkye.OpenMetaverse
1.2.9). `Program.cs` is new Ferroan code; none of the pin's C# files is copied
into this repository.