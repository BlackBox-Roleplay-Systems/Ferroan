### The land console's reset (P5.12a, Q703)

`land clear` is the region's console command and the reset behind it is this
crate's. Three files carry it and `src/frame.rs` carries only what the busy-file
rule allows: the `mod` line, the `Request::LandClear` variant, its dispatch arm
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
which read the box's X and Y bounds, would read a degenerate parcel. The Z is the
ground answer rather than a terrain sample for the reason `oar/installed_oar`
records — the pin samples `m_scene.Heightmap` for it (1309, 1327) and the frame
thread holds no door to one.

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

`src/land_console.rs` is the seam the two crates share, one type and nothing else:
`LandCleared` carries the region's name, whether a reset ran, the parcel count, the
local id the reset left and the ids it dropped — the five fields the handler prints
its line from. A scene holding no parcel map answers `reset: false` rather than
nothing, because `open_scene` always gives one and the window it leaves is the
shutdown's.

The evidence is the pin's own and not a round trip.
`fixtures/oar-parcels/parcels.json` records `LandChannel.Clear(setupDefaultParcel:
true)` over a `FixtureScene` at Pin10 `7dbaf74dd6`, and its `no-land` case — an
archive that offered no parcel — is the reset alone, which is what lets
`src/frame/tests/land_console.rs` start from a region holding two parcels and still
compare against a record taken from a different start. The three tests there are
the recording's field-for-field compare over the fields a reset can get wrong (the
owner, the flags, the landing type, the two areas, the grid and the bitmap bytes,
with the claim time compared against the region's clock because the recording
spells a generated parcel's `ClaimDate` as `"generated"`), the restart (the two
messages applied to a copied `fixtures/persist/seeded.db` the way `write_land`
applies them, the region's `land` rows counted before and after, and the store read
back through the loader the region's startup uses), and `land show`'s lookup leg
over the live map before and after a clear. `crate::parcels::oar::tests::every_install_matches_pin8`
compares the same record against `installed_oar`, the archive path, and cannot see
this one: `ParcelMap::cleared` is a different function behind a different door.