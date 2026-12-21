# Parcel join observations from Pin10

`observations.json` records what the pinned `LandManagementModule.Join`
(`Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs`
1347-1414 at Tranquillity `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) stores
and answers for 25 inputs, together with its first gate `JoinDivideAllowed`
(1331-1336), the store it makes through `performFinalLandJoin` (899-918) —
the cell remap, the dwell sum at 915, `removeLandObject` (834-869) and
`UpdateLandObject` (252-275) — and the two sends the method makes after it:
the master's `SendLandUpdateToAvatarsOverMe` (1412) and
`ForEachClient(SendParcelOverlay)` (1413). `tools/parcel-join-oracle` produces
the file: a real `Scene` over a real `RegionInfo`, the real
`DefaultPermissionsModule` installed through `Initialise` and `AddRegion`, the
real `PrimCountModule` the land module takes at `RegionLoaded` (188), parcels
the real `AddLandObject` (739-828) took, and recording `IClientAPI` proxies
seated in the scene's `ClientManager` so the overlay send runs for real.
Nothing here reimplements the decision.

Each record carries the input (`cases[].input`: actor, membership and powers,
user level, the permissions module's absence, `AllowLandJoinDivide`, the
estate, the parcels before the join as rectangles and `LandData`, and the
selection in whole metres) and what the pin observed
(`cases[].observed`: `stored`, `lastLocalId`, `threw` and `threwMessage`,
`localIds`, every surviving parcel's fields, `gridRuns`, and the two sends
under `overlay` and `properties`).

All three recorded shapes are inputs to the replay, and their encodings are
choices a reader should know. `stored` reads whether `m_landList` shrank —
`removeLandObject` took the slaves' keys out — and is not the same as "the
join succeeded": an exception raised by the sends at 1412-1413 would leave the
store written, and `threw` says so. The join creates nothing, so every
survivor carries the `GlobalID` the case named and no unrepeatable
`UUID.Random()` draw stands in for one. `gridRuns` is the cell map
(`m_landIDList`, one local id per 4 m cell, zero where no parcel holds it) run
length encoded in row-major order as `[local id, count]` pairs — 4,096 cells a
case as rows would be a dump — and the replay expands the runs and compares
them cell for cell; the encoding keeps every cell, so a difference still
localises to a run. `overlay` is a sha256 per packet over the pin's own
1,024-byte `byteArray` (`LandManagementModule.cs` 1439, 1464), which is
exactly what `ParcelMap::overlay` encodes, so the replay hashes Ferroan's
chunks for both recipients and requires the pin's sequences and digests instead
of comparing a transcription of them. `properties` is the `SendLandProperties`
argument list, recorded by calling `SendLandProperties(0, false, 0, client)` on
each parcel the join left in `m_landList` because the root loop that would make
the call needs a login (below); the replay compares the three arguments that
call fixes, the two prim counts against the pin's own arithmetic over the
areas the same record carries, and the master's element — the pin's own send
at 1412 — out of them.

The box's Z is zero on every parcel. `UpdateGeometryValues` samples
`m_scene.Heightmap` at both corners (`LandObject.cs` 1309 and 1327) and the
fixture's scene loads none, which is the pin's own answer at 1306-1309 and
1324-1327; the X and Y are the merged bitmap's and are recorded exactly, the
master's being the union's.

**The gap.** `SendLandUpdateToAvatarsOverMe` (1002-1026) fires
`TriggerParcelPrimCountUpdate` at 1009 — which reaches
`FinalizeLandPrimCountUpdate` (1157-1193) through the subscription `AddRegion`
makes, so the `SimwideArea` recount is observed, and a refused join fires
nothing and the parcels keep their zero — and then walks the scene graph's
roots. No public path adds a root presence without a full login, so that loop
body does not run here and the avatar-selection rule (1010-1024), including
the `Invulnerable` write the parcel flags make, is unobservable in this
harness. What the loop would send is recorded instead:
`SendLandProperties(0, false, 0, client)` — the call `SendLandUpdateToClient`
(995-999) makes — on each parcel in the list, stored or not. Its arguments are
the parcel's and the region's, not the client's, so one client answers for
all. Which parcel the pin sends properties for — the master's alone, 1412 — is
not observable here; `frame::tests::a_parcel_join_stores_the_union_and_sends_the_pins_two`
proves the send set instead.

The file's head carries the revision, the region size, the region's
`ObjectCapacity`, the power bit the assembly names (`landDivideJoin`), the ids
the cases and the two recording clients name (`users`) and the five permission
settings every case runs under (`settings`). The settings and the capacity are
read from the oracle's own defaults and from the first case's `RegionInfo`
rather than repeated: `IsGridAdministrator` (`PermissionsModule.cs`
641-660) and the mode fold read the five, no case overrides them, and both prim
counts scale by the capacity. `landDivideJoin` is read off
`OpenMetaverse.GroupPowers` itself, the enum not being in the pin's source, and
the replay asserts `powers::LAND_DIVIDE_JOIN` equals it.

Two recording clients are seated in the scene's `ClientManager` for every case,
so `ForEachClient(SendParcelOverlay)` (1413) runs for real and the overlay's
per-recipient type byte is observable for both: the actor and a stranger. The
two ids must differ, and the actor is the stranger in three cases — "admin",
"member" and "stranger" all send as it — so those three seat a second viewer
(`users.otherViewer`) instead, or the second seat replaces the first under
`Scene.SeatClient` and the actor's recorder records no overlay at all. A
refused join reaches no send, so its two entries are empty; a stored one
records four packets per client.

## Case design

- Cases 1-4 are the store, and the master's selection. Case 1 is the row's
  close: two same-owner halves, the tie on area keeping the first sample
  (1367's strict `>`), the master west and keeping its `GlobalID`, the slave's
  cells moved, both areas recounted and the owner's `SimwideArea` set to the
  region's 65536 by the trigger at 1009. Case 2 draws the master from a later
  sample — the east slab outareas the west, so local id 2 survives and 1 is
  removed. Case 3 joins three parcels into the last. Case 4 pins the dwell sum
  at 915 to the bit: the master carries 2^24 and the slaves add 1.0 then 2.0
  in sample order, where f32 midpoint-to-even rounds 2^24 + 1 back down, so
  the pin stores 16777218 and a port that summed the slaves first would store
  16777220.
- Cases 5-6 are the refusals with no exception: a selection that sampled one
  parcel and an empty selection, both `maxindex < 0 || Count < 2` (1378-1380).
  Both parcels stand with their areas untouched, and the refused join's
  recorded `SimwideArea` stays zero because nothing fired the recount.
- Cases 7-8 are the owner check (1389-1394), which reads the master's owner,
  not the actor's. Case 7: a sampled slave of another owner returns the join
  with nothing stored. Case 8: a third parcel of another owner outside the
  selection is never sampled and never asked about — it stands at local id 3
  with its cells, its owner and its own `SimwideArea`, while the two sampled
  join; the replay's conservation check reads the survivors against the
  started parcels.
- Case 9 is the second gate: a stranger with `AllowLandJoinDivide` on passes
  the first and is refused by `CanEditParcelProperties` on the master
  (1384-1389).
- Cases 10-14 are the two gates with the region's `AllowLandJoinDivide` off.
  Case 10 refuses an ordinary owner at the first gate (1331-1336). Case 11
  passes the first — the estate owner is an estate manager — and is refused by
  the second, because TB233 drops `allowManager` at `PermissionsModule.cs`
  1410. Case 12 admits the estate manager who owns the parcels: both gates and
  the owner check pass, and the join stores. Case 13 refuses the same manager
  who does not own them, at the second gate after the first admitted them.
  Case 14 admits the administrator, who then joins parcels owned by a third
  party — the actor's right to edit is the second gate's question about the
  master alone.
- Case 15 answers both gates true through the permissions module's absence
  (`Scene.Permissions.cs` 911-923, 942-953) and stores the join.
- Cases 16-17 are the `LandDivideJoin` bit on group-owned parcels, whose
  owner is the group both parcels carry: a member holding 32768 passes the
  second gate and stores; one holding 16384 is refused. P5.30 (Q752) closes
  the bit's own story; the head's `landDivideJoin` is the reading these two
  cases were written against.
- Cases 18-20 are the throws `Join` has no catch for — unlike `Subdivide`'s
  walk catch (1246-1262). `GetLandObject` (1023-1055) answers a point outside
  the region with "Error: Parcel not found at point x, y" (1031-1038), case 18
  at 300 and case 19 at -4, and a cell no parcel holds with
  `KeyNotFoundException` at 1048 — case 20's map leaves the southeast quarter
  unowned and the walk reaches (128, 0) — where the catch at 1050-1053 takes
  `IndexOutOfRangeException` only. Each leaves the method with nothing stored;
  Ferroan refuses the same walk at the first bad sample under
  `parcel.join-walk` ([docs/limits/parcel.join-walk.md](../../docs/limits/parcel.join-walk.md)),
  and the replay asserts the shared observable.
- Case 21 is the walk's own bounds: 2 m to 257 m on both axes samples 2, 6,
  ..., 254, every point inside, and the selection joins as an in-range one
  does. The pin samples only what `west + 4k < east` reaches, so bounds past
  the edge are not themselves a refusal — unlike the divide, whose pre-walk
  bound exists because `divide_bound` saturates a +Inf East at `i32::MAX`.
- Case 22 is the other face of the same fact: the selection stops at 192 m,
  but the merge is the union of the sampled parcels' bitmaps (1400-1401), so
  the east half joins whole and the master's area is the region's 65536, not
  the selection's 49152.
- Case 23 pins that the merge carries no slave field: the master keeps its
  name and sale price, and the slave's price, pass, music and clean time leave
  with the parcel.
- Case 24 pins the overlay's type byte over the merged cells: the east half
  was for sale, so the stranger's recorded packets carry the master's byte
  where the east cells were — a port that merged flags, or left the slave's
  byte behind, digests differently for that recipient.
- Case 25 is the walk's own axis order, which cases 1-24 cannot tell: they
  all lay their parcels out as full-height vertical bands, where the pin's
  x-outer walk (1357-1360) and a transposed y-outer one first-sample the
  parcels in the same order. The 2x2 block of four equal quadrants is the
  layout where the two orders first-sample differently — x outer takes the
  west column (c1 then c3) before the east (c2 then c4), so the slaves join
  as c3, c2, c4, while a y-outer walk takes c2, c3, c4 — and the dwell sum
  at 915 makes the orders visible in bits: the master carries 2^24 (ulp
  2.0) and the slaves 2.0, 1.0 and 4.0, where the pin's order stores
  16777224 (2^24 + 3 is a midpoint that rounds to even) and a transposed
  walk would store 16777222. The equal quadrants tie the master's
  selection too: the first sample, c1, is the master under either order.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask parcel-join generate
FERROAN_REF=<the reference checkouts root> cargo xtask parcel-join verify
```

`verify` rebuilds the observations and compares the file byte for byte. The
build needs the task-owned clone at
`.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the
shared reference is a depth-1 clone and Nerdbank.GitVersioning fails with
"Shallow clone lacks the objects required to calculate version height". Two
repairs are on record — `git fetch --depth=1000 github develop` inside the
clone (`docs/found/Q341.md`), and `git fetch --deepen=40000` from a sibling
lane's already-deep clone, which needs no network (`docs/found/Q647.md`). A
deep Pin10 clone kept apart from the read-only reference serves as
`FERROAN_REF` directly on the build hosts. The revision in the file must be
the Pin10 row of `docs/REFERENCES.md`.

The replay is `cargo test -p ferroan-scene parcels::join`, which runs `joined`
over every case and compares the stored parcels, the cell map, the dwell bits
and the refusals; the three exceptions are asserted as refusals, since the
port returns where the pin throws. The frame's two sends, the first gate's
region setting and the circuit's arm have their own tests
(`frame::tests::a_parcel_join_stores_the_union_and_sends_the_pins_two`,
`a_parcel_join_the_pin_refuses_stores_and_sends_nothing`,
`the_first_gate_reads_the_region_setting_for_a_join`,
`circuit_tests::the_parcel_join_forwards_its_four_bounds`), and
`docs/found/Q650.md` records what the observations settled.