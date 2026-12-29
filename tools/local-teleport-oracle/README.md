# Local-teleport oracle

The companion to Q511b (P4.G14.1b) that records the local teleport's velocity
from the pin's own C#, so the clamp at the region boundary has a figure to be
checked against that the port never computed. Ferroan's `LocalTeleport` request
gains a velocity field and its handler writes it to the pose and to both avatar
bodies; what the pin does with that velocity at an edge - which component it
zeroes, which it keeps, and what it does with a `NaN`, an infinity or an
`f32::MAX` - is decided in `ScenePresence.LocalTeleport`
(`Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs` 1909-2000), and only
a recording of the pin's own call can say.

What it does, and where each piece comes from:

- **The real path.** A `SceneHelpers` test scene on BasicPhysics
  (`SceneHelpers.cs` 112-115 into 122-125, whose physics is `StartPhysicsScene`
  331-342 with `physics = basicphysics` at 335) with a real presence added by
  `AddScenePresence` (486-523) and seated as a root agent by `CompleteMovement`
  (557-558). The call runs through `LocalTeleport` itself - the door the pin's
  script bridge reaches through `Scene.RequestLocalTeleport` (`Scene.cs`
  5365-5369, whose one statement is `sp.LocalTeleport(...)` at 5368) - so the
  clamp at 1914-1938 and the momentum gate at 1993-1997 are the pin's and not a
  transcription of them.
- **The rig is actor-free, and that is what makes the velocity recordable.**
  `BasicPhysicsActor.SetMomentum` (`BasicPhysicsActor.cs` 220-222) is an empty
  body, and `ScenePresence.Velocity`'s getter reads through to a held actor
  (875-889, the read at 881), so with an actor held the getter answers whatever
  the backend settled on and the value the gate stored in `m_velocity` at 1996 is
  shadowed on every read. The property's setter is `private set` (571-586, 577),
  so the field cannot be seeded either. `RemoveFromPhysicalScene` (1821-1836,
  public, `Interlocked.Exchange(ref m_physActor, null)` at 1823) is the only
  route, and the program calls it on every presence before its call. The boundary
  clamp reads no actor, so what the rows record is the pin's clamp on the real
  path; only the actor's own momentum - a no-op on BasicPhysics - is absent. The
  `actor` column records `sp.PhysicsActor != null` after it, and all sixteen rows
  read `0`, which is the witness that nothing was shadowed.
  [docs/found/Q511b.md](../../docs/found/Q511b.md) records both halves, and the
  Jolt character's `SetMomentum` (`JoltCharacter.cs` 378-382) - the row's second
  body, which needs native Jolt that BasicPhysics does not load - is held on a
  real worker in
  [local_teleport_replay.rs](../../crates/ferroan-scene/src/frame/tests/local_teleport_replay.rs)
  instead.
- **The inputs are the case's own constants and the readback is off the pin's
  object.** `in_*` is the `newpos` and `newvel` the case hands `LocalTeleport`
  (1909); `out_*` is `OffsetPosition` (`m_pos`, 856-858, what the `else` branch's
  `AbsolutePosition = newpos` at 1991 stored - the write at 1987 is the other
  branch, and `flags` 1 does not take it) and `Velocity` (`m_velocity` through the
  actor-free getter) after the call. Floats are the round-trippable `R` format, so
  a `NaN` or an infinity records as the word the pin's own formatting produces.
- **The grid.** Sixteen cases over a 256 m region on both axes - `Constants.RegionSize`
  (`Constants.cs` 46, under the legacy comment at 43-45) which `SceneHelpers.cs`
  124 hands to `SetupScene` and 149-150 sets as `RegionInfo.RegionSizeX` and
  `RegionSizeY`, the two figures 1920, 1922, 1933 and 1935 read. One case per
  edge and one for each corner, so every branch of 1914-1938 runs in both
  directions. The discriminating pair is `inward-kept-low-x` and
  `inward-kept-high-x`: at an edge only the *outward* component is zeroed, so a
  positive X at the low edge and a negative X at the high edge both survive, and a
  clamp that zeroed both components - or that keyed on the clamped position rather
  than the request's - answers zero on one of them. Then the non-finite and very
  large velocities the row names: a `NaN`, which the clamp keeps wherever the row
  sits because `NaN < 0` and `NaN > 0` are both false; a positive and a negative
  infinity, kept inside the region and zeroed outward at an edge; `1e6`; and
  `float.MaxValue`, which the pin bounds nowhere.
- **Every row carries `flags` 1**, the `SetHomeToTarget` bit the momentum gate at
  1993 tests, so the gate writes the survivor to `m_velocity`. With `flags` 1 the
  `(flags & 0x1e)` branch at 1955 is not taken, so no flying or look-at flag runs
  and no `SendLocalTeleport` packet goes out: the row records the clamp and the
  gate and nothing beside them. A `flags` 0 row would be worse than useless here -
  the gate would be shut, `m_velocity` would never be written, and the readback
  would answer the *pre-call* velocity. [docs/found/Q511b.md](../../docs/found/Q511b.md)
  records why the gate's absence is carried by a Ferroan-side test and not by the
  recording.

Run it with `cargo xtask local-teleport generate` (writes
`fixtures/local-teleport/local-teleport.txt`) or `cargo xtask local-teleport verify`
(compares against the committed file; the header names the pin revision, so a pin
move fails the gate until someone re-runs and confirms the figures). CI runs
`verify` in the `scenarios_parcel` job beside the other scene oracles. The build
needs `FERROAN_REF` at the reference checkouts root and compiles the pin's
`OpenSim.Tests.Common` - no source is copied into the repository.

The compare is Rust against C# (D150). Nothing here runs Ferroan and no Ferroan
round trip is a fixture.
