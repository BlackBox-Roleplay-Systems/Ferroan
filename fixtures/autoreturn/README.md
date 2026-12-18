# Parcel autoreturn observations from Pin10

`observations.json` records what the pin's autoreturn block — the
`ProcessBackup` autoreturn half inside `Scene.Backup(false)`
(`Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs` 3246-3285, the
method 3222-3334, and `Source/OpenSim.Region.Framework/Scenes/Scene.cs`
2171-2231 at Tranquillity `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) —
decides with the real `TriggerOnBackup`, `GetLandObject` and `AddReturn` for
18 inputs.
`tools/autoreturn-oracle` produces the file and its `revision` field is the
pin; `cargo xtask autoreturn verify` rebuilds the oracle from a clean scratch
checkout of that revision and requires the same observations. Nothing here
reimplements the decision.

The rig is a real in-memory scene: a `FixtureScene` whose `DeRezObjects`
override records the block's call instead of running the take path (the take
path the pin runs is the take oracle's), and whose `AddNewSceneObject(…,
attachToBackup: true)` builds the real `OnBackup` subscription the block's
`!Backup` guard reads — the same subscription `AttachToBackup` refuses for an
attachment, so the attachment case records the refusal's result. A
`LandManagementModule` whose `m_landList` and cell map reflection fields hold
the case's parcel stands in for `AddRegion`'s land, and boxes enter through
the graph with fixed uuids and a moved `RootPart.Rezzed` — the constructor's
`UtcNow` stamp moved back the way a session rez or a restore would have left
it. No `IMessageTransferModule` is registered, so `Backup`'s drain returns
before it clears `m_returns` (2186-2191), and the `AddReturn` entries the
block leaves stand in the recording for the dialog-19 instant messages the
drain would send; the record's merge semantics ride along — `count` the boxes,
the first box's name and position. The sitters are real presences through the
graph's reflection registration: a user one for the keep, an `Npc`-kind one
for "do not respect npcs" (3268), and a deleted one for the `!sp.IsDeleted`
arm (3270) — each seated through the part's own `AddSittingAvatar` with its
`ParentID` set, the two records the sitter loop reads.

Each case carries its `input` — the parcel (`name`, `otherCleanTime`,
`landOwner`, `landHasGroup`) and its `objects` with their `tag`, `owner`,
optional `group`, `lastOwner`, `ageMinutes` (half a minute either side of the
threshold in the straddle cases, negative for a future `Rezzed`), `temporary`,
`attachment`, `offParcel` and `sitter` — and its `expected`:

- `derez`: the `DeRezObjects` calls the block made — `clientNull`, `tags`,
  `groupId`, `action`, `destinationId`, `addToReturns` — canonical: the tags
  inside one call sorted, the calls sorted among themselves.
- `returns`: the `m_returns` entries — `agent` key, `count`, `objectName`,
  `location` (invariant round-trip text of the recorded position), `reason` —
  sorted by agent key.

The 18 cases cover the threshold straddle half a minute either side of
`OtherCleanTime`, the identity arms (the parcel owner's own box, the parcel
group's box, the zero-group escape and the differing group), `OtherCleanTime`
0 and the negative bounds, the three sitter kinds, the group-deeded box whose
return target is its last owner (3280's ternary), the `TemporaryOnRez` and
attachment guards, the box over no land, two boxes of one owner merging into
one record entry, and a mixed scene in one pass.

`cargo test -p ferroan-scene persist` replays every case through the guards
and `autoreturn_eligible` and each leaving box's target through
`plan_bundles`' `Return` arms; the oracle's own rig is described in
[tools/autoreturn-oracle/README.md](../../tools/autoreturn-oracle/README.md),
the findings in [docs/found/Q707.md](../../docs/found/Q707.md) — among them
the instant-message drain the row defers (P4.30 owns the sender, offline IM
is P1.9) and the child-agent sitter edge the fixture does not reach. The live
workflow runs `cargo xtask autoreturn verify` in its "Verify the oracles"
step.