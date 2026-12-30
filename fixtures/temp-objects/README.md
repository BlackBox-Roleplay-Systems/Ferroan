# Temporary-object end observations from Pin10

`observations.json` records what the pin's temporary-object sweep —
`Scene.CleanTempObjects` (`Source/OpenSim.Region.Framework/Scenes/Scene.cs`
6010-6030, called from the heartbeat on `Frame % m_update_temp_cleaning == 0`
behind the `m_cleaningTemps` latch, 1856-1865, at OpenSim-NGC/OpenSim-Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — decides over a real in-memory
scene for 10 inputs, and the delete its candidate reaches: the 2-arg
`DeleteSceneObject(grp, false)` forwarding with `removeScripts: true`
(2923-2926) into the body at 2934-2983, `UnlinkSceneObject` 2992-3015 and
`SceneObjectGroup.DeleteGroupFromScene` (`SceneObjectGroup.cs` 3014-3052).
`tools/temp-oracle` produces the file and its `revision` field is the pin;
`cargo xtask temp-objects verify` rebuilds the oracle from a clean scratch
checkout of that revision and requires the same observations. Nothing here
reimplements the decision.

The rig is a real scene with nothing overridden, so a deletion in the recording
is the pin's own end to end: the graph removal the next `GetEntities()` reads,
the storage delete the registered `ISimulationDataService` proxy holds (the
property's getter throws when no module answers, `Scene.cs` 560-576), the
`IsDeleted` mark and the two kills every open presence is sent. Boxes enter
through the graph with fixed uuids and a name per tag. `Temporary` turns the bit
on through the part's own `AddFlag` (`SceneObjectPart.cs` 2158-2170), the route
a rez takes, and the stamp it writes is *measured* — `ResetExpire` (2153-2156)
adds exactly 60 s to `DateTime.UtcNow`, so the recording keeps a bounded boolean
over the two `UtcNow` reads either side of the call rather than a timestamp.
`ExpiresMinutes` then moves `m_expires` from `UtcNow` by the case's offset, a
negative one past; an absent one leaves whatever the part holds, which for a box
nobody stamped is `DateTime.MinValue` (the field at 562 has no initialiser and
nothing in the pin assigns it but the `Expires` setter). The sitters are real
presences seated through the part's own `AddSittingAvatar` (5863-5882) with
`ParentID` set — a user one and an `Npc`-kind one, because
`GetSittingAvatarsCount` (`SceneObjectGroup.cs` 6777-6781) reads the group's
`m_sittingAvatars`, which `ScenePresence` feeds for every presence kind. A
watcher that sits on nothing is in every case: it is where the two kills are
read.

Each case carries its `input` — the `objects` with their `tag`, `temporary`,
`expiresMinutes` and `sitter`, the `before` and `between` actions (`rem`,
`rem-then-add`, `stand`) and the `sweeps` the rig ran — and its `expected`:

- `deadlines`: the boxes `AddFlag` stamped, each as `sixtySeconds`, the bounded
  span `ResetExpire` writes.
- `sweeps`: one entry per pass, each holding `boxes` — every box's `inScene`,
  `deleted`, `temporary`, `expired` and `sitting` as the sweep read them — the
  `removed` storage entries (uuid and region), and `kills`, the two packets per
  presence per deleted box, by `agent`, `kind` (`immediate` or `delayed`) and
  `tag`. The immediate kill's `detail` is the pin allocator's local id and is
  kept as recorded, not compared.

The 10 cases cover the sweep's four terms one at a time — the expired unseated
box deleted a minute either side of its deadline, the fresh box staying, the
`AddFlag` stamp, the user sitter and the NPC sitter each keeping the box — with
the sitting figure read per pass, so a sitter stands and the next sweep takes the
box; a permanent box whose unstamped deadline reads `DateTime.MinValue` staying,
which is the flag gate and not the clock keeping it; `RemFlag` (3207-3210)
leaving the stale past expiry standing while the bit comes off; `AddFlag`
re-stamping a minute when the bit goes back on inside one pass; and a mixed scene
in one pass where only the expired unseated box goes and both open presences take
its two kills. The NPC case is the figure the port had to choose between, the
autoreturn block three methods away dropping an NPC sitter on purpose
(`SceneObjectGroup.cs` 3268), and the two `RemFlag` cases are the ones
Ferroan's deadline write reproduces: `stamp_temp_expiry`
(`crates/ferroan-scene/src/stored_scene.rs`) is an unconditional `insert`
because an `entry` keeping the first value would leave a re-flagged box expired
the moment the bit went back on.

`cargo test -p ferroan-scene temp_objects` replays every case through Ferroan's
own sweep, comparing the boxes a pass left, the bit and the deadline each
surviving box carried at the instant the pass read it, and the kills every open
viewer took; the three recorded fields it does not compare are named in that
test's own doc comment. The oracle's rig is described in
[tools/temp-oracle/README.md](../../tools/temp-oracle/README.md), the findings in
[docs/found/Q849.md](../../docs/found/Q849.md) — among them the period's
seconds-versus-frames misnomer and the latch that can stick — and the live bot
comparison stays pending with the row that owns it. The live workflow runs
`cargo xtask temp-objects verify` in its "Verify the parcel, object and jolt
oracles" step.