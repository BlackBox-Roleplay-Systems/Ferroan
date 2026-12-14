# Parcel prim count observations from Pin10

`observations.json` records what the pinned `PrimCountModule`
(`Source/OpenSim.Region.CoreModules/World/Land/PrimCountModule.cs` AddObject
167-219, the getters 253-411 and Recount 445-480 at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answers for 11 scenes.
`tools/prim-count-oracle` produces the file: a real `Scene` over a real
`RegionInfo` built by `SceneHelpers`, the real `PrimCountModule` installed
through `Initialise` and `AddRegion`, objects added through
`Scene.AddNewSceneObject`, sitters added through the pin's own
`SceneObjectPart.AddSittingAvatar` (5863), and a recording `ILandChannel`
proxy that serves the case's parcels. Nothing here reimplements the count.

Each case carries the final declarative state (`parcels`: side, GlobalID,
owner and group; `objects`: owner, group, part positions in order and the
temporary, selected, sitting and attached flags) and what the pin observed
(`counts`, one record per parcel: `owner`, `group`, `others`, `selected`,
`total` and `simulator` — the six values `SendLandProperties` packs into the
`ParcelProperties` element). `cargo test -p ferroan-scene
parcels::properties` replays every case: it rebuilds the map and the admitted
groups from the recorded state, runs the tally and compares all six counts
per parcel. The suite runs every case in the file, so a regenerated fixture
moves these cases with it.

## Case design

- Objects are recorded in their final counted state. The oracle has no move
  mechanism, so the boundary case pins the counts a linkset has after the
  crossing; the move itself runs end to end in the frame test
  `a_linkset_moved_across_the_boundary_moves_both_counts`.
- The ownership case builds the prim for a stranger and calls the pin's
  `SceneObjectGroup.SetOwner` (3918-3944) before the first read. The module
  starts tainted, so the first getter recounts from the new owner. The pin's
  own taint never fires on `SetOwner` — TB383 — so a buy after a first read
  answers stale counts at the pin and fresh ones here; the oracle pins the
  fresh half by reading before any taint could have gone stale.
- The two layouts are `cover` (one parcel over the whole 256 m region) and
  `east-west` (west below x=128, east at or above it), the split the Rust
  frame tests use. A point the land channel cannot serve answers null, which
  is `AddObject`'s skip at 175-185.
- The sitting cases seat an uninitialized `ScenePresence` through
  `AddSittingAvatar`, which reads only the presence's UUID and adds it to the
  part's and the group's sitting sets, so `GetSittingAvatarsCount` answers
  one for the group whichever part the sitter holds.

## Regenerating

`cargo xtask prim-count generate` rebuilds the oracle against the scratch
clone of the pin and rewrites this file; `cargo xtask prim-count verify`
rebuilds and compares it, line endings normalised to the LF form
`generate` writes. The Linux live workflow runs `verify` in its
"Verify the oracles" step. `FERROAN_REF` selects the reference root; the
build requires the checkout to sit at the REFERENCES.md main row's revision
and be clean. The commands do not start a region.