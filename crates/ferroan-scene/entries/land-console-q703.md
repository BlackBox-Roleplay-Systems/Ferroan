### The land console's reset (P5.12a, Q703)

`land clear` is the region's console command and the reset behind it is this
crate's. Three files carry it and `src/frame.rs` carries only what the busy-file
rule allows: the `mod` line, the `Request::LandClear` and `Request::LandSnapshot`
variants, their two dispatch arms
in `answer` and the test module's own `mod` line.

`src/parcels/clear.rs` is the map half, beside `parcels/divide.rs` and
`parcels/join.rs` for the same reason the split left them there: `ParcelMap::cleared`
is `ResetSimLandObjects` (`LandManagementModule.cs` 291-306) followed by
`CreateDefaultParcel` (312-325), and it needs the two private writers that build a
map under construction — `insert` and `fill_unclaimed` — which are reachable from
`crate::parcels` and from nowhere else. The reset cannot refuse, which is why it
answers a value and not an `Option`: `ResetSimLandObjects` replaces the grid and
empties the land list, so `AddLandObject`'s overlap test (769-793) finds no cell
taken and the parcel it adds always goes in. What rides over is the estate mirror,
the text bound and the region's shape, because `EstateSettings` is the region's and
not the land channel's — the owner, the managers, the ban list and the god and user
levels stay installed across a clear exactly as they do at the pin. The parcel the
reset makes is a new `LandData` and so a new random global id (`LandData.cs` 748),
disjoint from the ids the removals delete, and its box is the one
`AddLandObject`'s `ForceUpdateLandInfo` (818) recomputes: without it the ban lines,
which read the box's X and Y bounds, would read a degenerate parcel. The Z is a
terrain sample and not the ground answer: the pin samples `m_scene.Heightmap` for
both box corners (`LandObject.cs` 1309 and 1327), so `ParcelMap::cleared` takes the
heightmap and hands it to `update_geometry`, and the frame's `Request::LandClear`
arm passes the terrain its own run loop owns. An earlier draft passed `None`, which
`sample` answers at zero, and put a zero Z on both corners of a region with hills —
a divergence from the pin's observable behaviour and not a bound, since the frame's
run loop holds the heightmap for the whole of its turn and there is no window in
which the sample is unavailable.

`Cleared` answers both the map and the global ids the map held before, in vector
order. The pin walks a dictionary and this walks a vector, so the order is the
local-id order and not the dictionary's; the two agree while no parcel has been
removed, and a removal only ever deletes a row that is already gone, so no row
depends on the order the ids arrive in.

`src/frame/scene_land_console.rs` is the frame's half: `TerrainFrame::land_clear`,
one door with an answer, and `Scene::apply_land_clear` behind it. The door answers
because the pin's `HandleClearCommand` (2718-2735) runs `Clear(true)` on the
console's own thread and prints only after it, so a handler that printed first
would claim a reset that had not run. The apply runs the two queues in `Clear`'s
order and not the join's — `CreateDefaultParcel` (888) ends in `AddLandObject`'s
`TriggerLandObjectAdded` (825), which `Scene.cs` 953 wires to `StoreLandObject`, so
the default parcel is **stored before** the removal loop at 890-895 runs — and each
queue call flushes what it is given, so the row leaves as one message and the
deletions as another, 888 before 890-895. The two sets are disjoint parcels, so no
row is written over another and what the order decides is only the state a crash
leaves behind.

The apply's viewer sends are Ferroan's own addition and not the pin's. `Clear`,
`ResetSimLandObjects` and `CreateDefaultParcel` send nothing: every
`SendLandUpdateToAvatarsOverMe` and `ForEachClient(SendParcelOverlay)` call site is
outside the three. The row asks for the messages to the viewers, and an avatar here
reads its parcel state on `AgentMovementComplete` alone, so one standing on the
region would otherwise go on showing parcels that no longer exist until it moved or
logged in again. [docs/found/Q703.md](../../../docs/found/Q703.md) records the
divergence.

`src/land_console.rs` is the seam the two crates share and holds four types.
`LandCleared` carries the region's name, whether a reset ran, the parcel count, the
local id the reset left and the ids it dropped — the five fields the handler prints
its line from — beside the `LandClearRefusal` that says why a reset did not run:
`NoParcelMap` for the scene holding no map, and `WriterFull` for the region being
behind a writer that has not moved far enough for the reset — its pending stores at
the `region.land-stores` bound, or its pending removals leaving no room under
`region.land-removals` for the parcels the reset drops. A scene holding no parcel map
answers `reset: false` rather than nothing, because `open_scene` always gives one and
the window it leaves is the shutdown's. Both refusals answer `reset: false`, so the
handler matches on `refusal` and not on that flag — the two are different news, an
empty map and a full writer queue behind an untouched one, and each names itself.

The reset reserves both of its queues before it publishes the map. `Clear` runs
synchronously on the pin's own thread and so has no leg where a row is lost;
Ferroan's frame posts to a writer that may be behind, and publishing first turns a
full queue into a parcel a restart loses — `queue_land_write` would refuse the store
on `region.land-stores` and go on, then `queue_land_removals` would cancel the
pending writes for the parcels this clear drops and glue the deletions to whatever
was left: the old rows deleted, the new one never stored, and the handler answering
success. So the drain comes first and `persist::land_stores_accepted` decides, and a
bound it cannot clear refuses the whole reset before anything is published, which is
the one point at which refusing costs nothing.

The deletions get the same reservation and a second bound
(`region.land-removals`). `Clear` fires `TriggerLandObjectRemoved` for every old id
(890-895) and has no leg where one is lost, while `requeue_removals` keeps only the
prefix of a list that fits: a clear behind a pending list with room for none of the
new ones would publish the map, answer success naming every parcel it dropped and
truncate the overflow's deletions away, the old rows surviving the drain and
returning on the restart. `persist::land_removals_accepted` is asked before the
publish instead, and a list it cannot take whole refuses the reset the way the
store's does. Nothing is dropped between the check and `queue_land_removals`: the
only flushes in that window are the store's own above and the ones inside
`queue_land_write`, and a flush takes the whole removals list at once, so it either
sends it and empties the list or hands the whole of it back — whatever fits at the
check still fits at the queueing.

`LandSnapshot` is the other and it is `land show`'s one live read: the map, the
region handle, the two capacity inputs, `Scene::prim_tally`'s per-parcel counts and
every parcel's `ParcelEndpoints`, one post answering everything both report legs read
off the live scene. It exists because `TerrainFrame::parcels` is the **load-time**
map and a parcel edit never moves that handle. `ParcelEndpoints` is
`LandObject.StartPoint` and `EndPoint` (`LandObject.cs` 147-159), each
`cell * Constants.LandUnit`, and `ParcelMap::parcel_endpoints` collects the whole
map's pairs in one pass over the grid rather than one walk per parcel: the first and
the last marked cell, which are the bounding box's corners only on a rectangular
parcel and are not on an L-shaped one, which is why the summary's two columns are
read off the walk and not off the parcel's `aabb_min` and `aabb_max`.

`LandSnapshot::row` is 2757's `m_landList.TryGetValue(landLocalId)` and refuses an id
below 1 before it scans, which is `ParcelMap::by_local_id`'s own rule and not a second
opinion. The pin's dictionary never holds such a key — `AddLandObject` (755) assigns
from `m_lastLandLocalID + 1`, so the first parcel is 1, and `removeLandObject` (916)
drops the slave's key rather than renumbering the rest — while Ferroan's vector keeps
the slot a join leaves with its local id zeroed (`parcels/join.rs` 67-74), so a bare
scan would answer the id 0 with a whole detail report for a parcel the pin says it
cannot find.

`LandSnapshot::rows` applies the same rule to the summary's walk, because 2783 reads
the same dictionary: `foreach (ILandObject lo in m_landList.Values)` holds no parcel a
join removed, while the vector does, so an unfiltered walk printed a row for the
removed parcel carrying the id 0, its name, zeroed endpoints and a fake id derived
from no cell — a row the pin's dictionary cannot produce, and one that reached the
region handler's `no cell for local id` warn from a region that was running. The
region's half of that claim is witnessed in
`crates/ferroan-region/src/land_console.rs`, over a join built through the public API
and the frame post the handler makes rather than a call into `Scene`.

The evidence is the pin's own and not a round trip.
`fixtures/oar-parcels/parcels.json` records `LandChannel.Clear(setupDefaultParcel:
true)` over a `FixtureScene` at Pin10 `7dbaf74dd6`, and its `no-land` case — an
archive that offered no parcel — is the reset alone, which is what lets
`src/frame/tests/land_console.rs` start from a region holding two parcels and still
compare against a record taken from a different start. The eight tests there are
the recording's field-for-field compare over the fields a reset can get wrong (the
owner, the flags, the landing type, the two areas, the grid and the bitmap bytes,
with the claim time compared against the region's clock because the recording
spells a generated parcel's `ClaimDate` as `"generated"`), the restart (the two
messages applied to a copied `fixtures/persist/seeded.db` the way `write_land`
applies them, the region's `land` rows counted before and after, and the store read
back through the loader the region's startup uses), `land show`'s two legs — the
load-time map's and the live snapshot's — before and after a clear, a hilly region's
two corner heights, the full writer's refusal with the old map left in place behind
each of the two bounds — the pending stores, and a pending removals list the reset's
own deletions would not fit behind, the second drained and reloaded so both of its
old rows are seen gone — and `land show 0` over a map a real join left a zeroed slot
in, where the three ids below 1 answer 2759's line, the master is still answered, and
the summary's walk serves the master alone and not the slot.
`crate::parcels::oar::tests::every_install_matches_pin8`
compares the same record against `installed_oar`, the archive path, and cannot see
this one: `ParcelMap::cleared` is a different function behind a different door.