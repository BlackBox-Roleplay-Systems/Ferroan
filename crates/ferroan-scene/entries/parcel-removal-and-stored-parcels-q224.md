### Parcel removal and stored parcels other than the default one

`StoreLandObject` and `RemoveLandObject` are ported for every parcel, not only the
default whole-region one, and on all three databases (Q224, P2.0e4.w1).
`Scene.cs` 953-954 wires `OnLandObjectAdded` to `simDataService.StoreLandObject`
and `OnLandObjectRemoved` to `simDataService.RemoveLandObject`, and
`LandManagementModule` fires those events from `AddLandObject` (825), from
`removeLandObject` (866), from `performFinalLandJoin` (916-917) and from `Clear`
for every old parcel (894). Ferroan's parcel map is immutable and replaced
wholesale, so it has no event bus to subscribe to: each mutation names what it
changed and the frame turns those names into writes on the persistence channel
Q648 built. A join queues a removal per local id in `Join::removed` — the ids the
pin's `removeLandObject` 916 dropped — read as `GlobalID`s from the map the join
replaced, and then the master's store; a divide queues both parcels the pin's
`Subdivide` stores — the parent whose area shrank at 1313, then the cut at 1316 —
as two messages in that order. The parcel-properties and clean-time
edit doors now queue a store for **any** parcel, Q648 having gated them on D39's
ordinary path and named this row.

The three backends do not do the same thing and the port follows each.
`SQLiteSimulationData.RemoveLandObject` (1029-1067) deletes the `land` row and
every matching `landaccesslist` row in one `Commit()`. `PGSQLSimulationData`
(869-887) deletes the same two, on two connections and no transaction.
**`MySQLSimulationData.RemoveLandObject` (759-777) deletes the `land` row only** —
it has no access delete — so a removed parcel's access rows stand behind it as
orphans on that backend and on no other. They are loadable everywhere: each
backend's `LoadLandObjects` selects the region's `land` rows and reads access rows
only for a parcel that is there. On the store side SQLite is the only backend
whose `landaccesslist` has no `Expires` column (`RegionStore.migrations` 195-198,
against MySQL's 209-214 and PostgreSQL's 147-151 with `Expires` added at 1103),
the only one that deduplicates the access list through a `HashSet` in
first-occurrence order (1114-1118), and the only one whose load reads `Expires`
back as zero (`buildLandAccessData` 2195-2202 assigns `entry.Expires = 0`). MySQL
and PostgreSQL write the column and do not deduplicate, so a list naming one
avatar twice with the same flags writes two rows there and one on SQLite.
SQLite's deduplication arrived through the pin move: Pin9's `StoreLandObject`
carries no `HashSet` and writes the duplicate, and the five lines Pin10 adds are
measured in [docs/found/Q224.md](../../../docs/found/Q224.md).
`Dwell` reaches an integer column three ways: SQLite converts client side in .NET
(half to even), PostgreSQL's server rounds half to even and MySQL's server rounds
half away from zero, all three measured on the pinned schemas' column types at
the versions this repository runs (postgres:16, mysql:8.4); the port binds the
float on the two servers and rounds in Rust on SQLite, which reproduces each.

Ferroan wraps each backend's land writes in one transaction, where the pin runs
SQLite's two adapter updates, MySQL's three statements and PostgreSQL's three
connections without one. A crash between the pin's steps leaves the orphan state
above, which every backend's load reads back correctly, so the transaction
removes a window whose only observable is a state the reference can load; the
divergence is recorded in [docs/found/Q224.md](../../../docs/found/Q224.md) rather
than reproduced. The frame's pending removal list is bounded at
[`region.land-removals`](../../../docs/limits/region.land-removals.md) and the
excess is refused with the observed count; the pin's list
(`LandManagementModule.cs` 876-895) is unbounded, so that bound is Ferroan's own.
The frame's pending **store** list is bounded too, at
[`region.land-stores`](../../../docs/limits/region.land-stores.md), and the pin
holds no queue of either: its `StoreLandObject` is a synchronous call on the
edit's own thread (`Scene.cs` 953). Q648 held one store in `LandQueue::pending`,
which is right for two edits of a single parcel — the newer row already carries
the older edit's fields and the upsert is idempotent — and wrong for the two
parcels one mutation stores. A divide's two parcels are not one parcel, so behind
a full writer channel the cut's store replaced the parent's: the parent's `land`
row kept the whole-region claim it arrived with while the cut's row was written
with the selection's cells, the two overlapped, and the next load's
`ParcelMap::insert` dropped one with `ignoring overlapping parcel` — the region
came back either undivided or as the cut alone. The slot is now a bounded list:
`queue_land_write` drains, appends what the bound admits and flushes, and
`flush_pending_land` drains front first one store per message, so a mutation's
two stores leave as the pin's two events whether or not the channel has room. A
list drained one at a time also lets a store queued *before* a removal reach the
writer *after* it, and `write_land` runs a message's store before its removals, so
`queue_land_removals` drops the pending stores whose parcel the incoming removals
name — the net state the pin's own sequence leaves, and the one-message
disjointness `write_land`'s doc rests on, both kept; Q648's single slot could not
produce the stale row this prevents, because its one store and the removals always
left together. And
`ForcedBackupAnswer.land` carries the whole list so the shutdown path cannot drop
one either, and `the_shutdown_answer_carries_a_divide_s_both_stores` holds that
half of it. `QueuedBackup.land` stays one store per message and the wire is
unchanged. [D-Q224](../../../docs/decisions/D-Q224-the-pending-land-store-list-is-bounded.md)
records the choice and the bound's value,
`a_full_channel_keeps_a_divide_s_both_stores_in_the_pin_s_order` holds the two
stores and their order behind a full channel, and
`the_store_list_refuses_past_its_bound_and_keeps_what_fits` drives the door and
holds the readout with it.

What those stores carry is each parcel's own cells rather than the bytes its row
arrived with. Q648's rule answers an edit, which moves no cell; a divide and a
join move cells, and the pin re-encodes there — `SetLandBitmap` on the cut
(LandManagementModule.cs 1284) and on the parent (1295), and on a join's master
(1400-1401), each ending in `ForceUpdateLandInfo` and so
`ConvertLandBitmapToBytes` into `LandData.Bitmap` before 1313, 1316 and 917
store. `properties::land_bitmap` over the moved grid is that step. Without it the
cut would have gone out as the writer's 512-byte `0xFF` whole-region constant
over the parent's pre-split claim — two rows that overlap, and the next load's
overlap guard drops one — while a join's master would have kept only its own
cells and lost the joined-over ones on restart. An edit still stores the bytes
its row arrived with, and calls nothing. A parcel `fill_unclaimed` generated has
no row and therefore no bytes to return, which is the third door's case: an edit
landing on the generated remainder stores the encoding of the cells it owns
rather than leaving the payload `None` for the writer's whole-region constant,
which would claim the cells the rows beside it own and the next load's overlap
guard would drop one of the two — `ParcelMap::cells_bitmap`, held by
`a_generated_parcel_stores_only_its_own_cells` against the parcel's own area,
since a popcount does not depend on the byte order the encoder lays out.

The three backends' land statements are now measured against the pin rather than
only read in it. `cargo xtask regionstore parcels-sqlite`, `parcels-mysql` and
`parcels-postgres` write a second parcel with an access list — one agent allowed,
one banned, one allowed until an expiry — and a third that the pin stores and then
removes through its own `RemoveLandObject`, and `regionstore_parcels_sqlite_store_and_removal`
compares Ferroan's reader with the pin's writer field by field on the SQLite pair.
The comparison is two-directional on the two servers as well: the pin reads what
Ferroan wrote into the second region and gets the cells it wrote itself. The
fixtures show the removal asymmetry above — MySQL's dump keeps the removed
parcel's access row as an orphan, the other two do not — and PostgreSQL's records
that the pin's own `StoreLandObject` cannot write a non-empty access list at all,
which is [TB98](../../../docs/tranquillity-bugs/tb98-a-postgres-parcel-access.md).
[docs/testing/oracles/parcel-store-legs.md](../../../docs/testing/oracles/parcel-store-legs.md)
describes the legs and `docs/found/Q224.md` the measurements.
