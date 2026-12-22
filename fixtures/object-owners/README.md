# Parcel object owners from Pin10

`cases.json` records what the pinned path answers for one
`ParcelObjectOwnersRequest`: `LLClientView.HandleParcelObjectOwnersRequest`
(`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 10951-10955,
registered `doasync` at 8630) into
`LandManagementModule.ClientOnParcelObjectOwnerRequest`
(`Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs`
1711-1727), the `TriggerParcelPrimCountUpdate` its line 1725 fires
(`EventManagerOnParcelPrimCountUpdate` 1195-1211 over `ResetOverMeRecords`
1125-1133 and `EventManagerOnParcelPrimCountAdd` 1136-1144), the
`DefaultPermissionsModule.CanEditParcelProperties` gate at 1722
(`PermissionsModule.cs` 1405-1411, `GenericParcelOwnerPermission`
1138-1153) and `LandObject.SendLandObjectOwners` (1792-1840) into
`LLClientView.SendLandObjectOwners` (6975-7007). `tools/object-owners-oracle`
produces the file. Nothing here reimplements the decision.

Each record carries the caller, the requested local id, the world the case
built and what the pin observed: the land list after the request, whether a
packet went out, every packet with its kind and `ThrottleOutPacketType`, every
reply block's `OwnerID`, `IsGroupOwned`, `Count` and `OnlineStatus`, and the
groups-module calls the request made beyond the three the harness answers.

The world holds four parcels over a 256 m region, added in this order so the
local ids are 1 to 4: `west` (0,0)-(128,128) and `plain` (128,128)-(256,192)
belong to `parcel_owner`, `east` (128,0)-(256,128) to `resident`, and `club`
(0,128)-(128,256) is group-owned by `group`. The strip north of `plain` is
deliberately unowned: an object there has no parcel, and the pin's cell lookup
indexes `m_landList` with the cell's zero and lets the `KeyNotFoundException`
through its `IndexOutOfRange` catch (1048-1053), so no case places one. The
eight agents, the group and the two `[Startup]` keys
(`serverside_object_permissions = true`, `region_owner_is_god = true`,
`region_manager_is_god` left at its false default) are recorded too, so a
reader can tell what the gate was asked under.

## Case design

- The gate has one case per reachable rule. `owner-admitted` is the parcel
  owner (1140-1141). `visitor-refused` is a caller with no membership, no
  ownership and no administrator. `estate-manager-refused` is TB233: the call
  site asks for the estate manager (1722) and `CanEditParcelProperties` drops
  the argument (1410), so `GenericParcelOwnerPermission`'s third rule
  (1146-1147) never fires and the caller is refused — and the recount at 1725
  does not run either. `estate-owner-admitted-as-administrator` is the same
  caller's position through a different rule: `region_owner_is_god` makes the
  estate owner an administrator (622-624), so `IsAdministrator` admits without
  the rule the helper drops.
- The group rules need a group-owned parcel, so they read `club`.
  `group-member-admitted` holds `LandOptions`;
  `group-member-without-power-refused` holds nothing, and `IsGroupMember`
  (530-544) needs every asked bit; `group-outsider-refused` has no membership
  row at all. `group-member-on-ungrouped-parcel-refused` puts a member on
  `plain`, which is not group-owned: the second rule reads `IsGroupOwned`
  first (1143-1144), so the membership admits nothing.
- `unknown-local-id` asks for 999. `m_landList.TryGetValue`'s false branch
  (1716-1717) returns before the gate, so the recount does not run and the
  caller hears nothing — the same silence a refusal gives, for a different
  reason, which is why the land list is recorded beside it.
- The tally has one case per filter the recount owns and `PrimCountModule`
  does not share. `linkset-counts-its-parts` counts a three-part group once,
  at its root, with its part count (1811-1822, `SceneObjectGroup.PrimCount`
  620-624). `one-owner-summed` sums two objects onto one owner.
  `temporary-on-rez-counted` keeps a root carrying `TemporaryOnRez`, which
  the recount's own test (1205) does not exclude and `PrimCountModule.AddObject`
  (167-172) drops. `attachment-excluded` drops one, which the same test
  excludes. `off-region-excluded` drops objects at x=300 and at x=-1, where
  `GetLandObject(x, y, true)` (1029-1055) answers null on both halves of the
  bounds rule (1031-1036) — over the region and under it — so neither reaches
  the cell read. `only-the-asked-parcel` puts an object over `east` while the
  request asks for `west`: the recount fills every parcel's list, and the
  reply carries the one asked for.
- The recount's `!IsDeleted` (1205) has two cases, because a delete can leave a
  parcel occupied or empty. `deleted-object-leaves-the-tally` builds three
  objects over `west` — the caller's own two-part `a`, the caller's one-part
  `b` and `resident`'s one-part `c` — deletes `a` through
  `Scene.DeleteSceneObject` (`Scene.cs` 2923-2983) and asks: the reply holds
  `resident`'s row and the caller's at one prim, so a recount that kept the
  deleted group answers the caller at three. `deleted-object-leaves-an-empty-parcel`
  deletes the parcel's only object and records the packet with no blocks
  (6999-7003), the shape an empty parcel has always had: the recount refills
  `primsOverMe` from the scene, so a parcel whose object is gone is empty and
  not refused. The pin's delete is the one the deRez and return paths end at —
  `UnlinkSceneObject` (2992-3015) leaves the scene graph the walk at 1202 reads
  and sets `IsDeleted` at 3009, and `TriggerObjectBeingRemovedFromScene`
  (2971-2974) drops the group from every parcel's record
  (1146-1154) — so both halves of the pin's exclusion are exercised, and a
  `deleted` row is the only flag the world table carries that the object does
  not still hold when the request runs.
- `IsGroupOwned` (6993) has one case per half of its rule.
  `deeded-object-sets-the-group-bit` deeds an object to its own owner, so the
  owner id joins `groups` (1828-1829) and the bit is true while the parcel's
  own group id is nil. `ordinary-object-leaves-the-group-bit-false` has an
  owner that is not its group over a parcel with no group, so neither half
  fires. `group-owned-parcel-sets-the-group-bit` makes the parcel's own group
  id the owner id of every object on it, so the first half fires for one and
  the second for the other.
- `empty-parcel-replies-with-no-blocks` is the admitted caller over a parcel
  with nothing on it: `resident` asks for their own `east` while the only
  object is over `west`, so the gate admits and the tally is empty, and the
  pin still sends the packet with `Array.Empty<DataBlock>()` (6999-7003). It
  is the one case that separates "admitted, nothing over it" from the
  refusals above, which send nothing at all.

## What the recording does not carry

The block order is `Dictionary<UUID, int>`'s enumeration (1796, filled at
1807-1830) over `primsOverMe`, a `List` the recount refills in
`m_scene.Entities.GetEntities()` order (1202); the land list is
`Dictionary<int, ILandObject>`'s (86, 327-333). Neither order is the design's,
and both happen to be the creation order here, which is the order Ferroan's
recount meets its objects in. The replay compares the blocks in order and the
land list as a set keyed by the local id.

`FinalizeLandPrimCountUpdate` (1157-1192) writes `LandData.SimwideArea` and
`LandData.SimwidePrims` onto every parcel of an owner, and the pin's
`PrimCounts` for a parcel comes from the `PrimCountModule` the land module
asks for in `RegionLoaded` (188, read at 750-751). The harness registers that
module, so the finalize step runs; the two fields it writes are P5.12f's
(Q656), which owns the parcel prim counts and their evidence, and this fixture
does not record them. The wire form of both packets is not here either:
`TestLLUDPServer.SendPacket` records the packet object and its category and
does not call the base, so nothing is serialized or zero-encoded. That is
`fixtures/oracle/packet/ParcelObjectOwnersRequest.bin` and
`ParcelObjectOwnersReply.bin`, round-tripped by
`crates/ferroan-protocol/tests/oracle_fixtures.rs`.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask object-owners generate
FERROAN_REF=<the reference checkouts root> cargo xtask object-owners verify
```

`verify` rebuilds the observations and compares the file, the digest and the
revision. The build needs the task-owned clone at
`.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the
shared reference is a depth-1 clone and Nerdbank.GitVersioning fails with
"Shallow clone lacks the objects required to calculate version height"
(`docs/found/Q341.md` records the repair and both fixes; a local
`git fetch --deepen=40000 <a sibling lane's clone>` needs no network). The
revision in `revision.txt` must be the Pin10 row of
`docs/REFERENCES.md`.