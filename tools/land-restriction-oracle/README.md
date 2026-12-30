# Land-restriction oracle

The companion to Q511c (P4.G14.1c) that records the land rule a teleport runs
*inside* the region, from the pin's own C#, so the rule's answer has a figure to
be checked against that the port never computed. Ferroan's `osLocalTeleportAgent`
binding ends at `ScenePresence.LocalTeleport`
(`Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs` 1909-2000 at Pin10),
whose leg at 1940-1941 is `Scene.TestLandRestrictions` (`Scene.cs` 4593-4647),
and what that rule answers - the narrowing, the god, the ban and the access list,
the ranking of a free neighbour and the march into it - is decided in the pin's
own code and only a recording of the pin's own call can say.

What it does, and where each piece comes from:

- **The real rule, on the pin's own judgements.** Every case builds its own
  `TestScene` through `SceneHelpers.SetupScene` (`SceneHelpers.cs` 117-125, whose
  4-argument form hands `Constants.RegionSize` (256, `Constants.cs` 46) as both
  sizes at 124, so `RegionInfo.RegionSizeX/Y` are 256 at 149-150 and the
  (1000, 1000) pair at 114 is the region's location and not its size), installs
  the pin's `LandManagementModule` the way `ServicesConnectorModule` does
  (`Initialise` 131-150, `AddRegion` 152-182 - whose 160 is what replaces the
  `TestLandChannel` the setup put in place at 203 - and `RegionLoaded` 184-190),
  and seeds three bands through the module's own `AddLandObject` (739-746). The
  `rule` rows then call `Scene.TestLandRestrictions` itself, so the narrowing at
  4595-4603, the god return at 4606-4607, the ban and the access-list judgements
  at 4613-4614, the ranking (`GetNearestAllowedParcel`, 6216-6248) and the march
  (`LandObject.GetNearestPoint`, 179-182) are the pin's and not a transcription
  of them.
- **The bands are seeded through `SetLandBitmap` and not through the
  `LandBitmap` property**, and that is the difference between this rig and the
  one [tools/access-list-oracle](../access-list-oracle/README.md) takes. The
  property (`LandObject.cs` 71-75) only stores the array; `ForceUpdateLandInfo`
  (1188-1331) is what computes `m_centerPoint` (1277-1278) and the two AABBs
  (1295-1322), and both are what `GetNearestPointAlongDirection` (185-318)
  reads, so a parcel seeded through the property has `Vector2.Zero` for all
  three - which is where they start, at 143-144 - and the march has nothing to
  read on any row. `GetSquareLandBitmap` (1365-1369) takes metres, divides by
  `Constants.LandUnit` (4, `Constants.cs` 56) and treats its end as exclusive
  (1396), so the three bands are 0-100, 100-200 and 200-256 and together cover
  the region with no hole. A hole would matter: `GetLandObject(float, float)`
  (972-975) forwards to the indexed one (1029-1055), which reads
  `m_landList[m_landIDList[x / 4, y / 4]]` at 1048 and catches only
  `IndexOutOfRangeException` (1050), so a hole raises a `KeyNotFoundException`
  out of the call at 4609-4610 rather than answering the null the rule expects
  and refuses with at 4611. The three spans are disjoint, so `AddLandObject`'s
  overlap test (769-793, the refusal at 788) never fires; `RegionLoaded` (188)
  leaves the prim-count module null, which is what makes 750-751 skip
  `PrimCounts`.
- **The bands are built clean and the case's own flags and rows go on
  afterwards**, for the reason [tools/access-list-oracle](../access-list-oracle/README.md)
  gives at its `SeedBand` (its `Program.cs` 2232-2239): `Scene.NewUserConnection`
  runs this same rule before it adds the presence - 4415 reaches it through
  `CheckLandPositionAccess`, whose own call is 6656 - so a case whose parcel bans
  its own avatar could never land it through the harness. A `rule` case has no
  presence, so the rows go on straight away; a `door` case seats the presence
  first and writes them after. A band's seed is its `LandData.Flags` and its
  access rows - `UseBanList` (0x400) with `AccessList.Ban` rows,
  `UseAccessList` (0x200) with none, which makes the band private to everybody
  who is not its owner, a god or a group member (956-960), and an
  `AccessList.Access` row, which admits the agent it names (952-953, 983). Every
  expiry is 0 (permanent) or 1 (always past against
  `Util.UnixTimeSinceEpoch()`), so no row reads a clock and `verify` compares
  byte for byte.
- **The god leg is the pin's own fold.** `Scene.Permissions.IsGod`
  (`Scene.Permissions.cs` 883-895) returns true when no handler is registered,
  which is why every rig in the pin's own tests registers `_ => false`; the
  program does the same, in reverse - `God = true` registers nothing.
  `Scene.Permissions` is the one `ScenePermissions` the `Scene` built and the one
  every `LandObject` captured at its own construction (327, 350), so the handler
  reaches the judgements at 878 and 909 as well as the rule's own leg at 4606.
  Each case has its own scene, so the handler is per scene and no case is
  affected by the one before it. The other three exemptions are cases of their
  own: the estate owner or a manager (`IsEstateManagerOrOwner`, at 881, 912 and
  794), `TaxFree` (at 875, 906 and 788) and the parcel's own owner (884-885,
  915-916, 797-798). `LandObject` captures `m_estateSettings` at construction
  (331, 353), so the estate is set before any band is built.
- **The `door` rows drive the real `LocalTeleport` over a real presence**, which
  is what makes the rule's answer observable as a move or as nothing.
  `SceneHelpers.AddScenePresence` (543-561) seats one with a real `TestClient`;
  the rig passes its own subclass, because `TestClient.SendLocalTeleport`
  (`TestClient.cs` 746-748) is a virtual empty body and records nothing, so the
  packet 1988 sends has to be caught by an override. **The presence keeps its
  physics actor**, which is the opposite of Q511b's rig and for the opposite
  reason: `ScenePresence.Flying` (328-336) is not a field, its getter is
  `PhysicsActor != null && PhysicsActor.Flying` and its setter does nothing at
  all with no actor held, so an actor-free presence answers `Flying` false
  whatever 1958-1959 wrote and the `tpflags` 1962-1964 builds would carry
  `ViaLocation` alone on every row - the `IsFlying` (`1 << 13`, `Constants.cs`
  140) bit unwitnessed rather than wrong. `BasicPhysicsActor.Flying`
  (`BasicPhysicsActor.cs` 88) is a plain auto-property, so the bit is real here.
  What the actor costs is the momentum readback Q511b's rig removes the actor
  for: `Velocity`'s getter reads through to a held actor at 881, so the
  `m_velocity` the gate at 1993-1997 stores would be shadowed on every read. No
  `door` row records a velocity; the clamp and the gate that
  [fixtures/local-teleport](../../fixtures/local-teleport/README.md) records are
  its subject and not this one's.
- **`flags` and the look are the door's own two legs.** 8 is the bit 1957 tests
  to set `Flying`, so it opens the `(flags & 0x1e)` gate at 1955 without opening
  the look leg at 1966-1985: the position is written at 1987, `SendLocalTeleport`
  goes out at 1988 carrying `ViaLocation | IsFlying` (8208), the momentum gate at
  1993 stays shut, and the packet carries the presence's own `Lookat` and not the
  third vector the call passes. 2 opens the same gate, leaves `Flying` alone so
  `tpflags` is `ViaLocation` only (16), and runs 1966-1973 on a look the case
  gives as `<0, 3, 4>` - Z zeroed, normalised, and so `<0, 1, 0>` in the packet
  rather than what the caller asked for.
- **`Allowed` and `Reason` are `-` on a `door` row.** `LocalTeleport` takes the
  reason in a discarded `out` (1940) and records nothing of the rule's answer, so
  the only witness the door leaves is the packet: `-` in `flags` is 1941's
  return - the avatar unmoved and nothing sent - and a number is the `tpflags`
  1962-1964 built. The rule's own answer for the same configuration is the
  `rule` row beside it.
- **One scene per case, named after it.** The region name goes into the
  access-list sentence (4634-4635), so every scene is `Land-<name>` and the names
  stay unique, as `GridService.RegisterRegion` requires (`GridService.cs` 319,
  reached through the throw at `Scene.cs` 2425) - and so do the coordinates, 300 m
  apart, because two regions at one coordinate answer "Region overlaps another
  region" (`GridService.cs` 245). The access-list reason the fixture records
  therefore carries its own case's name in it.
- **The inputs are the case's own constants and the readback is off the pin's
  object.** `in_x`/`in_y` is the position the case hands the rule or the door;
  `end_x`/`end_y` on a `rule` row is the two `ref` parameters after it, and on a
  `door` row is `OffsetPosition` (`m_pos`, 856-858) before and after the call
  (`start_x`/`start_y`/`start_z` is the seat, 50 128 2, inside the west band and
  clear of both clamps). The height is recorded on a `door` row and dashed on a
  `rule` row, whose rule has no height parameter at all: 1941 returns before any
  write, so the refused row keeps the seat's `2` and an admitted row carries what
  1949-1953 left in it, which on these four is the request's own `40`. The limit
  that raises it - the flat ground at 20 m plus half the avatar's height plus a
  tenth - is below 40 on all four, so 1953's `<` leaves them alone and no row in
  this fixture witnesses the raise; the script-oracle's `crossing` section asks 5
  m over the same ground and its recording is the raised figure. `door-refused`
  is the one row whose
  request is not over its seat, (60, 140, 40), so those six figures also refuse a
  handler that wrote the requested position and suppressed the packet.
  Floats are the round-trippable `R` format, so a figure records as the number
  the pin's own formatting produces.

Run it with `cargo xtask land-restriction generate` (writes
`fixtures/land-restriction/land-restriction.txt`) or `cargo xtask
land-restriction verify` (rebuilds, re-runs all twenty-six cases and requires the
same file, byte for byte after a CRLF normalisation; the header names the pin
revision, so a pin move fails the gate until someone re-runs and confirms the
figures). The gate is in the live workflow's `scenarios_scene` job beside
`cargo xtask local-teleport verify`, the half of Q901's split that took this
command out of the parcel job. Three of the four CI logs of that job ran it, at
64 to 118 s, so `scenarios_scene`'s `timeout-minutes` comes from a measurement
of the commands it carries and not from an estimate of an unmeasured addition.
The build needs `FERROAN_REF`
at the reference checkouts root and compiles the pin's `OpenSim.Framework`,
`OpenSim.Services.Interfaces`, `OpenSim.Region.Framework`,
`OpenSim.Region.CoreModules` and `OpenSim.Tests.Common` - no source is copied
into the repository.

The compare is Rust against C# (D150). Nothing here runs Ferroan and no Ferroan
round trip is a fixture. The consumer that reads the recording is
`crates/ferroan-scene/src/frame/tests/land_restriction_replay.rs`, which holds
`Scene::test_land_restrictions`
(`crates/ferroan-scene/src/frame/scene_ban_enforcement.rs` 980) against the `rule`
rows and `Scene::scene_call` on `Scene::scene_local_teleport_agent`
(`crates/ferroan-scene/src/frame/scene_local_teleport.rs` 268) against the `door`
rows. It mirrors the case table above — the bands, their seeds, the estate's two
exemptions and the two vectors a door case passes — because the fixture carries
the figures and not the configuration that produced them, and
`the_recording_and_the_oracles_case_table_agree` holds the two to each other by
name, by order and by kind so neither can drift alone.
[docs/testing/oracles/land-restriction.md](../../docs/testing/oracles/land-restriction.md)
carries what each row witnesses, and [docs/found/Q511c.md](../../docs/found/Q511c.md)
records the four pin callers of the rule and every divergence this row leaves.