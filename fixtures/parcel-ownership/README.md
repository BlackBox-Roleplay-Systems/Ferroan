# Parcel ownership observations from Pin10

`observations.json` records what the pinned ownership handlers store, stamp
and send for 38 inputs:
`LandManagementModule.ClientOnParcelAbandonRequest` (1750-1772),
`ClientOnParcelReclaim` (1774-1799) and `ClientOnParcelDeedToGroup`
(1884-1901), with the gates they call (`CanAbandonParcel` 1157-1163,
`CanReclaimParcel` 1165-1171, `CanDeedParcel` 1173-1196,
`GenericParcelOwnerPermission` 1138-1153, `IsGroupMember` 530-544) and the
stores they reach (`LandObject.DeedToGroup` 772-784,
`LandManagementModule.UpdateLandObject` 252-275) at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`. `tools/parcel-ownership-oracle`
produces the file: a real `Scene` over a real `RegionInfo`, the real
`DefaultPermissionsModule` installed through `Initialise` and `AddRegion`, the
real `LandManagementModule` as the land channel over the real fields
`AddRegion` would set (the return oracle's setup), and real presences over
recording `IClientAPI` proxies — the handlers run on the real module, and the
packets each audience member receives are the pin's own sends. Nothing here
reimplements a decision.

Each record carries the input (`cases[].input`: the op, the actor, memberships
and powers, user level, the parcel's stored state, the deed's target group,
the actor's presence kind, the estate and the module mode) and what the pin
observed (`cases[].observed`: `stored`, `storedLocalId`, the `claim` pair,
the `LandData` before and after, and the four audiences). The before record
is taken before the handler runs — the abandon and reclaim handlers mutate
the stored `LandData` in place (1761-1766, 1783-1795) and only then hand it
to `UpdateLandObject`, which stores a copy — and `stored` is the reference
change that copy made.

The claim date stays out of the `LandData` record: a reclaim stamps the wall
clock (`Util.UnixTimeSinceEpoch`, 1786), and the byte-for-byte `verify` would
differ on every run. The top-level `claim` pair carries it instead —
`seededClaim`, the date every parcel starts with (1700000000), and per case
`stamped`, whether the stored claim landed inside the handler's window. The
nine stamped cases are exactly the nine admitted reclaims; no abandon or
deed stamps.

Each audience record carries the member's `tag`, `agentId`, `kind`
(`root-on-parcel`, `root-off-parcel`, `child`, or null for an actor with no
presence), `seated`, the `properties` its `SendLandProperties` calls recorded
(`sequenceId` and `snapSelection`, in send order), the `overlays` count and
`overlaySequences` its `SendLandParcelOverlay` calls recorded — four chunks of
1024 cells, sequences 0 to 3, for the 256 m region — and
`currentParcelUuid`, the pin's parcel-crossing field (`ScenePresence.cs`
203-230), which the port documents as not carried: a root over the parcel
takes the parcel's global id, a ghost and a child keep the zero. The wire
drop at `LLClientView.cs` 12126-12132 is the circuit's and is not this
oracle's: a `noGroupsModule` case still delivers its deed packet to the
handler, which is what a delivered packet reaches.

## Case design

- Every case's parcel carries the four sale bits
  (`ForSale | ForSaleObjects | SellParcelObjects | ShowDirectory`) over
  `LandData`'s own default flags (`0x2800204b`, disjoint from the sale bits),
  a sale price of 41, an authorised buyer, the seeded claim date and the
  stock avatar fields (`SeeAVs` false, `AnyAVSounds` true, `GroupAVSounds`
  false), so the mask clears the four and keeps the base
  (`0x280130cf` to `0x2800204b`, 1766, 1794, LandObject.cs 780) and two of
  the three resets move from false to true on every stored reclaim. The
  third, `AnyAVSounds`, has the stock value as its own reset value and so
  moves nowhere on a stock case: `reclaim-any-av-sounds-off` seeds it false
  and is the case that shows the write at 1792. Between the two, every
  stored field is observable in both directions.
- The sequence clock (`LandObject.m_lastSeqId`, 52) is primed to 7, so a root
  over the parcel's snap send — `SendLandProperties(0, true, ...)` reusing the
  stored clock (510-513) — records 7, a value neither 0 nor -10000. The
  -10000 sends store into the same clock (518), which
  `deed-child-actor` records: the child acts, its -10000 send goes first in
  the walk and stores, and the witness root over the parcel that follows
  reuses -10000 with the snap selection true.
- The audiences are the actor (root, child or no presence per case), a
  witness root over the parcel, a ghost root out of the region (its
  `ContainsPoint` fails on the bounds check, 399-409) and a child over the
  parcel, seated in that order — the walk takes them in presence-map
  insertion order (`GetScenePresences` rebuilds the list from the map's
  values). A refused case sends nothing to anyone, overlays included.
- The oracle answers membership twice, as the pin reads it twice: the
  `IGroupsModule` proxy the server-side `IsGroupMember` reads (530-544)
  answers only when the case sets `member`, and the client cache the deed
  gate's `GetGroupPowers` reads (8474-8482) answers the case's powers for
  the actor in the parcel's own group whatever `member` is. The two agree on
  every case the fixture carries — no case sets powers without the
  membership flag — and the port answers both readers with one closure
  (`OwnershipContext::memberships`, the Q647/Q657 membership substitution).
- Abandon (14 cases: 7 stored, 7 refused) covers the gate's branches — the
  owner, the grid administrator at 200 and not at 199, the group member
  holding `LandRelease` (8192), not a lesser power and not zero, the parcel
  group's own uuid and an avatar owner on a group-owned parcel (the owner
  branch, 1140, precedes membership), bypassed and module-less modes — and
  the two refusals the reclaim admits: the estate manager
  (`allowEstateManager` false, 1162) and the estate owner
  (`IsEstateManagerOrOwner` includes the owner, but the branch is dropped).
  `abandon-no-groups-module` records `IsGroupMember` answering false with no
  module registered (532-533).
- Reclaim (11 cases: 9 stored, 2 refused) covers `allowEstateManager` true
  (1170) — the estate manager and the estate owner admitted where the same
  actors are refused an abandon — and the zero-power fold: the gate asks no
  power, so a membership row holding anything answers (539's first disjunct)
  and a row holding nothing answers too (`(0 & 0) == 0`);
  `reclaim-no-groups-module` and `reclaim-stranger` refuse. Each stored case
  records the claim stamp and the three avatar fields (1791-1793) turning on
  beside the abandon reset, and `reclaim-any-av-sounds-off` records the
  third of those three moving: its `AnyAVSounds` is seeded false, so the
  recorded pair is false before the handler and true after it.
- Deed (13 cases: 5 stored, 8 refused) covers the group check at 1894 running
  before the gate — a wrong group, a zero group and an ungrouped parcel refuse
  even an administrator or an owner holding `LandDeed` (4096) — and
  `CanDeedParcel`'s rules: the owner holding the power stores (and keeps the
  sale price, the authorised buyer and the claim date: `DeedToGroup` writes
  none of them), the owner without it, the owner with no membership and a
  member holding it refuse ("Only the owner can deed!", 1184-1185), the
  administrator stores, the estate manager refuses, the owner with no scene
  presence refuses (1187-1189), and the child actor stores with its -10000
  send first in the walk. Bypassed and module-less modes admit a stranger
  deeding to the parcel's own group.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask parcel-ownership generate
FERROAN_REF=<the reference checkouts root> cargo xtask parcel-ownership verify
```

`verify` rebuilds the observations and compares the file byte for byte. The
build needs the task-owned clone at
`.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the
shared reference is a depth-1 clone and Nerdbank.GitVersioning fails with
"Shallow clone lacks the objects required to calculate version height"
(`git fetch --unshallow <a full clone>` inside the task clone is what worked
here; `docs/found/Q341.md` records the repair). The revision in the file must
be the Pin10 row of `docs/REFERENCES.md`.