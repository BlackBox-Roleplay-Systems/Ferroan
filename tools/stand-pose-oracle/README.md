# Stand-pose oracle

The companion to Q199b (P3.79b) that records the stand pose from the pin's own
C#, so the three stand routes in Ferroan have a figure to be checked against that
the port never computed. The frame's tests compare a Ferroan constant against
that same constant, which proves the three routes agree with each other and nothing
else; the pin computes the pose once, in `ScenePresence.StandUp`
(3334–3436), and only a recording of the pin's own sit-then-stand can say where
it lands.

What it does, and where each piece comes from:

- **The real path.** A `SceneHelpers` test scene on BasicPhysics with a real
  presence, a real `TestClient` and a real part, seated through the pin's own
  `HandleAgentRequestSit` (3569–3605) or `HandleAgentSitOnGround` (3943–3957)
  and stood through its `StandUp()` — the same two doors the pin's own
  `ScenePresenceSitTests` drives, so the sit's writes to `m_pos`, `m_bodyRot`,
  `ParentID` and `m_sitAvatarHeight` are the pin's and not a transcription of
  them.
- **The inputs are read back, not echoed.** Every figure the pose is computed
  from is captured *after* the sit wrote it and *before* the stand read it:
  `ParentGroup.AbsolutePosition` (`SceneObjectGroup.cs` 931–934), the root's
  `RotationOffset` (3361), `sp.OffsetPosition` (`m_pos`, 3362), `sp.Rotation`
  (`m_bodyRot`, 3364), `part.GetWorldPosition()` / `GetWorldRotation()`
  (`SceneObjectPart.cs` 2747–2753, 2760–2765, 3390 and 3392), `part.StandOffset`
  (1470, 3368), `sp.PhysicsActor.Size.Z * 0.5` (3500–3501, read before 3519–3520
  takes the actor away) and `sp.Appearance.AvatarHeight` (3408). The pose itself
  is `sp.OffsetPosition` and `sp.Rotation` after the stand — **not**
  `AbsolutePosition`, which after 3417–3418's re-add returns the new actor's
  position and not the pose 3414 wrote.
- **No part actors.** `root.PhysActor` is cleared on every case, and the seated
  child's too, because `SceneObjectPart.GroupPosition`'s getter defers to a held
  physics actor on a root (873–883) and would answer wherever the actor was
  rather than the stored position 3362 reads. Clearing it is also what makes a
  *moved* seat recordable at all: `stand-moved-root` writes the root's stored
  group position between the sit and the stand, and with no actor held that is
  the figure 3362 and `SceneObjectGroup.AbsolutePosition` (931–934) read back.
  A seat the **physics engine** moved is a different term and the recording does
  not carry it — with an actor held, `GroupPosition` is the actor's position, and
  the pin's own setter (898–915) writes the actor too.
  [docs/found/Q199b.md](../../docs/found/Q199b.md) records both halves.
- **Every case gets its own UUID tails.** `CreateSceneObject` builds the group
  UUID from the tail it is handed (`SceneHelpers.cs` 720) and
  `SceneGraph.AddSceneObject` refuses a group whose UUID the scene already holds
  (458–463) without attaching it, which leaves the linkset's parts with no
  LocalId. The tails step per case — the presence by one, the group by four, the
  stride leaving room for the parts `CreateSceneObject` numbers after the root.
  That fault is invisible in the rows it writes, so the program's own comment
  carries the citation.
- **The grid.** Nine cases. The pin's own `TestSitAndStandWithNoSitTarget`
  (100–124) over a root and its `TestSitAndStandWithNoSitTargetChildPrim`
  (127–152) over `Parts[1]` at (2, 3, 4), which is 3362's turn over a group whose
  seated part is not the root. 3503–3507's explicit branch, whose `m_pos` is the
  sit target's offset while the stand still takes 3386's — the two are
  independent, and a host that read the sit target's offset as the stand offset
  would land there. 3390–3411's branch on a root and over a pitched child, the
  latter the one row where 3390 and 3392 answer figures an identity child would
  leave free, and where 3393's yaw-only extraction drops the child's 90° pitch
  out of the turn: a host turning `soff` by the part's whole rotation answers
  `(128.7, 127.95, 25.95)` against the recorded `(128.7, 127.9, 26.1)`.
  3361–3365 over a yawed root, where the seat offset turns by the root's rotation
  alone — 3362 runs before 3363 composes the body in — the body rotation
  composes into `m_bodyRot` and 3373–3385 normalises a yaw that is not the
  identity. A stand-offset row at a non-default appearance height, the only case
  where `SetSize` (488–514) leaves the actor's box behind, so `app_h` 2.4 and
  `sit_h` 1.05 disagree about the avatar's size and the lift is the appearance's
  1.3 where the box's would be 0.625. The seat moved between the sit and the
  stand, so `gabs` is the moved group and `seat` the offset the sit wrote and
  3362 sums the two: a host that cached the group's position at the sit answers
  the pre-move figure. And `TestSitAndStandOnGround` (217–235), 3338's
  `satOnObject` false, where 3344–3415 does not run at all and the pose is
  whatever the presence had — recorded so a host that computed a pose there shows
  up as a changed `m_pos`.

Run it with `cargo xtask stand-pose generate` (writes
`fixtures/stand-pose/stand.txt`) or `cargo xtask stand-pose verify` (compares
against the committed file; the header names the pin revision, so a pin move
fails the gate until someone re-runs and confirms the figures). CI runs `verify`
in the `scenarios_parcel` job beside the other scene oracles. The build needs
`FERROAN_REF` at the reference checkouts root and compiles the pin's
`OpenSim.Tests.Common` — no source is copied into the repository.

The compare is Rust against C# (D150). Nothing here runs Ferroan and no Ferroan
round trip is a fixture.