# Return-object observations from Pin10

`observations.json` records what the pinned `LandManagementModule.ReturnObjectsInParcel`
(`Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs` 1994-2055 at
Tranquillity `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) decides with the real
`DefaultPermissionsModule.CanReturnObjects`
(`Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs` 1684-1787)
for 51 inputs. `tools/return-oracle` produces the file and its `revision` field is the
pin; `cargo xtask return verify` rebuilds the oracle from a clean scratch checkout of
that revision and requires the same observations. Nothing here reimplements the
decision.

The rig is a real in-memory scene: a `FixtureScene` whose `returnObjects` override
records the sets that reach it instead of running the pin's `AddReturn` and
`DeRezObjects` (the record is not among the row's closes, and the take path the
`DeRezObjects` half rides is the take oracle's), a real `DefaultPermissionsModule`
installed through `Initialise` and `AddRegion` — removed again for the no-module arm —
and a `LandManagementModule` whose `m_landList` and cell map reflection sets hold the
fixture's parcel (no `AddRegion`, so no `MainConsole` command registration). Boxes
enter through `AddNewSceneObject` with fixed uuids, and the parcel's prim feed is the
module's own public `EventManagerOnParcelPrimCountAdd` — the handler `OnObjectAddedToScene`
runs — so the selection reads the position-based maintenance the pin maintains; an
`offParcel` box sits beyond the region bounds where the lookup answers null. The actor
is one child presence per case, the proxy client supplies `GetGroupPowers` and
`IsGroupMember` the way `LLClientView` does, and the proxy user-account service answers
the case's `userLevel`, which the presence folds into `IsGod`.

Each case carries its `input` — the dimensions (`name`, the actor's land, group and
estate flags and `powers`, `userLevel`, `noPermissionsModule`, the parcel's shape,
`objects` with their `tag`, `owner`, optional `group`, `attachment`, `offParcel` and
`child`, and `returnType`, `localId`, `ownerTags`, `taskTags`, plus the nested
`settings` block) — and its `expected`:

- `calls`: the per-owner sets that reach `returnObjects`, canonical — the box uuid
  text inside one call sorted, the calls sorted among themselves — because the pin's
  per-owner order is its dictionary enumeration order, not reproducible and not
  viewer-observable (docs/found/Q657.md).
- `resolvedGod`: the presence's own `IsGod`, so the Ferroan replay feeds it to its
  context instead of re-deriving the god rules.
- `thrown`: the exception the handler threw. The `LocalID == -1` refusal throws
  `ArgumentOutOfRangeException` on every refusal it tries to write — its log line
  indexes the list the decision just emptied (`LandManagementModule.cs` 2051-2053,
  TB356) — after the calls the iteration reached, so the recording keeps both.

The two `minus-one-link-child-*` cases record the pin's null for a link child's
uuid: `child` links one extra part to the box through the pin's own `CopyPart`
(user-exposed, so the child takes a fresh uuid), and the task lookup reads an
entity map that holds groups and presences, no parts (`SceneGraph.cs` 501-508,
1228-1233) — the child's uuid skips exactly as an unknown one does, alone, and
behind which the owner's own box still rides (docs/found/Q657.md).

`group-type-parcel-owners-own-group-box-skipped` records the Group arm's own
exclusion (`LandObject.cs` 1941-1942): a box the parcel owner owns and has set
to the parcel's group does not ride, inside that arm, and no other arm runs in a
Group-type call. `type-owner-group-combined-selects-nothing` records the chain's
exact equality: the combined `Owner | Group` (6) rides no arm over a parcel
holding both the owner's box and a group-set box, where a bitwise reading would
select both (docs/found/Q657.md).

The case-level `settings` block repeats `input.settings`: the oracle's projection
serializes the case record and its `Settings` property side by side. The replay reads
`input.settings`.

The group-owned sequence is recorded as the pin runs it: the three bit checks stack
(TB222). The section 5 answer to question 14 (decided 10 December 2026, #627) diverges —
a group-deeded box leaves on `ReturnGroupOwned` alone, a group-set box on
`ReturnGroupSet` alone, the neither box still on `ReturnNonGroup` — and the replay in
`crates/ferroan-scene/src/parcels/returning.rs` asserts Ferroan's outcome beside the
pin's recording for the four cases the answer changes (`group-land-group-owned-bit`,
`group-land-group-set-bit`, `group-land-owned-and-set-without-nongroup`,
`minus-one-group-land-deeded`), and that the two differ (docs/found/Q657.md). The refusal-first case (`minus-one-refused-then-kept`) diverges differently: the pin's throw precedes any call, and Ferroan logs the refusal and the later list leaves (D245).

`cargo test -p ferroan-scene parcels::returning` replays every case through
`returns_for` and `can_return_objects`; the oracle's own rig is described in
[tools/return-oracle/README.md](../../tools/return-oracle/README.md). The live workflow
runs `cargo xtask return verify` in its "Verify the oracles" step.