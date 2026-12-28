# Lure acceptance oracle

Q863's closing recording. It takes one **normal within-grid lure acceptance** at
Pin10 in a single run and writes both halves of it: `request.bin`, the packet 71
the reference client's lure send carries, and `answer.txt`, the ordered
`TeleportStart` and `TeleportLocal` the pin's own region answers *those* bytes
with. The two halves are one exchange because the answer is driven from the
recorded bytes and not from the values that produced them - the program encodes
packet 71 with the pinned encoder, decodes it again with the pinned decoder (the
read `LLClientView.HandleTeleportLureRequest` makes,
`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 12280-12287), and
hands what it read to `LureModule.OnTeleportLureRequest`. Nothing here runs
Ferroan and no Ferroan round trip is a fixture (D150).

The review this closes is the one at
`codex-review-auto-20261228-0725.md`: `scene_call.rs` built its packet 71
locally, compared the answer against a *script*-initiated teleport capture, and
its recorded-packet test carried a foreign handle and so expected
`TeleportFailed`. A success could therefore pass without ever replaying the kind
of request the reference client sends. This oracle is the missing recording.

What it does, and where each piece comes from:

- **The request.** `TeleportLureRequestPacket` from the package the pin
  references - `UtopiaSkye.OpenMetaverse` 1.2.9, the library
  [docs/REFERENCES.md](../../docs/REFERENCES.md) names and the one the reference
  client's `AgentManager.TeleportLureRespond` sends through - carrying the four
  fields its `InfoBlock` holds (`AgentID`, `SessionID`, `LureID`,
  `TeleportFlags`) and `OpenMetaverse.TeleportFlags.ViaLure` (**4**), the flag a
  lure send carries. `ToBytes()` writes the 62 bytes recorded as
  `fixtures/lure-acceptance/request.bin`. The agent and the session are the
  circuit's own, as `scene_call.rs`'s `Viewer::open` seats them
  (`Uuid::from_u128(0x863_0001)` and `0x863_0002`), so the recorded packet is the
  packet that circuit is logged in as and not a foreign agent's.
- **The lure id.** `Util.BuildFakeParcelID`
  (`Source/OpenSim.Framework/Util.cs` 2497-2507) over the region's own handle and
  the landing point inside it - which is what makes this a *within-grid* request.
  `Util.ParseFakeParcelID`'s five-argument body (2521-2528) reads the handle and
  the three coordinates back out, and `Util.CompareRegionHandles` (455-467) puts
  the target inside the region, so `EntityTransferModule.Teleport` (653-663)
  takes the within-region leg at 695-775 and not `TeleportAgentToDifferentRegion`.
  A lure whose handle were not this region's would answer `SendTeleportFailed`
  instead, which is the case the committed template packet already covers.
- **The handler.** `LureModule.OnTeleportLureRequest`
  (`Source/OpenSim.Region.CoreModules/Avatar/Lure/LureModule.cs` 192-201) is the
  pin's: it parses the fake parcel id and calls `Scene.RequestTeleportLocation`
  (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 5430-5450) with
  `Vector3.Zero` as the look direction and the request's own flags. The
  subscription that installs it (`OnNewClient`, 110-115) is deliberately not run,
  because `RegionLoaded` (73-93) disables the module without an
  `IMessageTransferModule` and this rig loads none; the handler body and
  everything below it are the pin's, and the gate that the subscription installs
  is Ferroan's own and tested separately.
- **The region.** `SceneHelpers.SetupScene` builds a `TestScene` on BasicPhysics
  and `AddScenePresence` (486-523) adds a root agent through the pin's login
  sequence; `SceneHelpers.SetupSceneModules` (363-423) runs the
  `EntityTransferModule` through `Initialise`, `AddRegion`, `RegionLoaded` and
  `SetModuleInterfaces`, which is the rig
  `CrossingSampleAgeTests.cs` 289-302 uses. `SetupScene`'s x and y are the
  region's *map tile* and not its world location - `RegionInfo.RegionLocX`'s
  setter scales by `Constants.RegionSize` (256, `Constants.cs` 46) into the
  `WorldLocX` field (`RegionInfo.cs` 397-401) and `RegionHandle` packs that world
  pair (426-430) - so the rig's region sits at world (256000, 256256), which is
  the region `scene_call.rs` installs and the handle the recorded request names.
  The program throws if the rig's region is anywhere else, because a request
  naming another region would record a different exchange than the one the Rust
  test replays.
- **The viewer.** `ScenePresence.ControllingClient` (769, `{ get; set; }`) is
  replaced with a `DispatchProxy` over `IClientAPI`, because the rig's own
  `TestClient` keeps no record of the teleport packets. `IClientAPI` is the
  interface `EntityTransferModule` sends through (`SendTeleportStart` 752,
  `SendLocalTeleport` 761), and `LLClientView`'s own implementations pass the
  flags, the position and the look direction through unchanged and set
  `LocationID` 2 (`LLClientView.cs` 2242-2256, 2299-2306), so the recorded
  figures are the figures a viewer would read off the wire. Any other `Send*`
  call is collected into the `sent-other` line rather than dropped, and the
  program refuses to record anything but exactly one start then one local.
- **A normal resident, and not the rig's default god.** With no `OnIsGridGod`
  handler registered `IsGridGod` answers true (`Scene.Permissions.cs` 897-910)
  and `EntityTransferModule.Teleport` folds `Godlike` (512) into the flags
  (626-629). The rig registers a handler answering false, as `PermissionsModule.cs`
  256 does for a real region, so the recorded flags are the request's own. The
  `grid-god`, `flying` and `allow-movement` lines record the three premises
  beside them: `TeleportAgentWithinRegion` adds `IsFlying` (8192) for a flying
  presence (746-747) and `Teleport` refuses a frozen agent (656-661).
- **`look` is (1, 0, 0)** because the handler passes `Vector3.Zero` and
  `TeleportAgentWithinRegion` rewrites a near-zero pair to it (753-759). That
  rewrite is the pin's, and it is why a lure and a script teleport that carries
  no direction land the viewer looking the same way.

Run it with `cargo xtask lure-acceptance generate` (writes
`fixtures/lure-acceptance/request.bin` and `answer.txt`) or
`cargo xtask lure-acceptance verify` (rebuilds the rig and holds both files
against a fresh run, so a pin move fails the gate until someone re-runs
`generate` and confirms the figures). CI runs `verify` in the `scenarios_parcel`
job beside the other scene oracles. The build needs `FERROAN_REF` at the
reference checkouts root and compiles the pin's `OpenSim.Tests.Common` - no
source is copied into the repository.

The consuming test is `a_recorded_lure_acceptance_lands_the_viewer_where_the_pin_landed_it`
in [crates/ferroan-region/src/scene_call.rs](../../crates/ferroan-region/src/scene_call.rs),
which replays `request.bin` over the region's own `CircuitServer` and holds the
viewer's ordered pair against `answer.txt` - the flags, the landing position and
the look direction among them.