# Persist oracle

`cargo xtask persist verify` builds this program against the pinned Tranquillity
checkout and runs `SQLiteSimulationData`. It compares the committed fixture
and does not replace it. `cargo xtask persist generate` writes that fixture.
`write` stores one linkset (a parent and a child), one notecard in the child's
task inventory, and one default parcel, then prints the `LoadObjects` and
`LoadLandObjects` snapshot. `read` prints that snapshot for a file this program
or Ferroan already closed. `remove` calls `RemoveObject` for the seeded group
and prints the snapshot again. `schema` only creates an empty region store.
`edit` takes a UTC tick count and assigns its low 32 bits to every part. That
single assignment is the column comparison. The pin's `Copy` reads the clock
inside each part (`SceneObjectPart.cs` 2475).

`land-edit` (Q648) takes the path of one edit JSON — the viewer's echo of the
stored row with the changed fields set, the table `LLClientView.cs`
10908-10930 reads — and runs the pinned `LandObject.UpdateLandProperties`
(528-722) against the parcel the store holds, over a real `Scene`,
`RegionInfo` and `DefaultPermissionsModule`: the actor is the parcel's owner,
who is also the estate owner, so the gate needs no role. A recording
`ILandChannel` proxy captures the `LandData` the pin hands to
`UpdateLandObject` (LandObject.cs 719), and the real
`SQLiteSimulationData.StoreLandObject` (1073-1127) writes it — the chain the
event fires through `LandManagementModule` (252-275), `EventManager`
(2057-2060) and the `Scene.cs` 953 wiring. `SetParcelOtherCleanTime`'s store
half follows: its permissions gate is the Q647-proven
`CanEditParcelProperties(LandOptions)` call (LandManagementModule.cs 2384),
and the leg runs the assignment (2387) and the same `UpdateLandObject` (2389)
through a second `StoreLandObject`. It prints one JSON line: whether the edit
stored, the first store's `LandData` record, and the clean-time store's.

The parcel is a `LandData` from the constructor, with the 256 m full-region
bitmap (512 bytes of `0xFF`), area 65536, local id 1, and the caller's owner,
global id and claim date. `StoreLandObject` receives those through a small
`ILandObject`. `LandObject`'s constructor still touches the scene when the
scene is null, so the `write` row does not construct one; the `land-edit`
leg constructs the real one it needs. The `write` row's seeded parcel has no
access row. The `land-edit` leg instead hands both stores the four-entry list
its edit JSON carries — a duplicate pair plus two distinct entries, in
injection order — before the pin's first-occurrence dedup writes three rows.
The snapshot is the evidence that C# reads the file Ferroan wrote, and that
Ferroan's load of the C# file wrote those same objects back.