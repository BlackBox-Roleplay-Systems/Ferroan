# Sit-pose oracle

The companion to Q198 (P3.78) that records the explicit-target seat pose
from the pin's own C#, so `seat_pose` and `seated_world_position` have a
consumer checked against figures the port never computed. The sit pipeline's
unit tests carry hand-computed figures with tolerances, and the seeded-sit
capture (`fixtures/seeded-sit`, Q198b) covers one legacy root case at
1e-4 — neither can tell the pin's exact float bits apart from a
transcription that reorders the arithmetic, and the capture cannot reach the
non-legacy lift at all (its region ran with the legacy offsets the default
installs).

What it does, and where each piece comes from:

- **The real path.** A `SceneHelpers` test scene (BasicPhysics — the
  explicit-target branch runs no native, as the row says) with a real
  presence, a real part carrying a real sit target, driven through the
  pin's `HandleAgentRequestSit` (`ScenePresence.cs` 3569-3605) over
  `SendSitResponse` (3483-3567) into the inline `HandleAgentSit` (3561).
  The pose 3817-3910 computes is read back off the presence afterwards:
  `OffsetPosition` (`m_pos`), `Rotation` and the seated
  `AbsolutePosition` the getter derives (786-822). The pin's own
  `TestSitAndStandWithSitTarget` is commented out at the pin ("sit position
  math as changed"), so this program drives the path the suite left open.
- **The branch guards.** Every case asserts the explicit branch ran — the
  physics actor went (3519-3520), the sit claim is on the part (5867-5868),
  the seat parented (3921-3923) — so a case can never record an
  engine-branch pose by accident. The sit-active range stays 0 and the
  request offset is zero: the explicit branch discards it (3503-3506)
  anyway, and the distance checks (3489-3498) stay out.
- **Read-back inputs.** Every input is read back from the pin's objects
  before the sit ran, not echoed from the case: the root's placement went
  through `GroupPosition` (its `AbsolutePosition` override, 1367-1374, is
  get-only), the rotation setters normalize, and the root's getters may
  answer from the physics actor — so the recorded bits are exactly what the
  pose code consumed. The legacy flag is a scene field set before the
  presence is constructed, because the presence copies it in its constructor
  (1205) — the same install the region makes from `[Startup] LegacySitOffsets`
  (`Scene.cs` 985). Heights go through `Appearance.SetSize` (488-514), the
  production-shaped path that stores the height the non-legacy lift reads
  (3895).
- **The grid.** Eighteen cases: the legacy lift (identity up, the seeded
  capture's target, a 90-degree pitch, an unnormalized target whose squared
  norm turns the 0.05 division back into exactly the identity's lift, and a
  target whose norm rounds off below the 1e-6 division guard); the
  non-legacy lift (the default height, a 40-degree tilt — the
  associativity discriminator, the capture's target at 2.5, an unnormalized
  target through the normalize branch, a zero quaternion and a near-unit
  quaternion); a rotated root; the child composition (a 90-degree pitch,
  a 30-degree pitch at a custom height, a tilted target under a
  45-degree child under a 90-degree root — the two-non-trivial-rotation
  quaternion product — and a child whose tiny-norm target composes to a
  rotation that is not the raw target); and the setter's guard itself (an
  infinite and a NaN target component). The degenerate and non-finite
  targets record the `Rotation` setter's guard (965-992) keeping the
  presence's pre-sit rotation — both clauses of it, the `float.IsFinite`
  check and the 1e-6 squared-length bound; the fixture carries that
  rotation as its `pres` columns and the setter's decision as its final
  `landed` column — 1 when the presence's `Rotation` after the sit differs
  from the one it carried before, which for a path that writes `Rotation`
  exactly once (3911) is exactly whether the composed pose landed, so the
  consuming tests key their branch on the recording and not on Ferroan's
  own pose value — and the non-finite rows carry the NaN seat offset and
  world position the pin's lift arithmetic produced (the 0.05 divided by
  an infinite norm, the up axis's infinite-times-zero products, the false
  NaN comparisons).
- **The height.** `Appearance.AvatarHeight` is stored the production way —
  `SetSize` clamps it to 0.1..32 and keeps it (499-503) — and the recorded
  figure is the read-back, so the lift consumes the same bits both sides.

Run it with `cargo xtask sit-pose generate` (writes
`fixtures/sit-pose/poses.txt`) or `cargo xtask sit-pose verify` (compares
against the committed file; the header names the pin revision, so a pin move
fails the gate until someone re-runs and confirms the figures). The build
needs `FERROAN_REF` at the reference checkouts root and compiles the pin's
`OpenSim.Tests.Common` — no source is copied into the repository.