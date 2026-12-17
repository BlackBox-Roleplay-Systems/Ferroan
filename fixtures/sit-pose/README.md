# Sit-pose fixture

The explicit-target seat pose from the pin's own `HandleAgentSit`, recorded
by [tools/sit-pose-oracle](../../tools/sit-pose-oracle/README.md) and checked
by `cargo xtask sit-pose verify`.

`poses.txt` carries one row per case — 39 space-separated columns:

```
name kind legacy height
rootX rootY rootZ rootQX rootQY rootQZ rootQW
childQX childQY childQZ childQW childX childY childZ
tgtX tgtY tgtZ tgtQX tgtQY tgtQZ tgtQW
seatX seatY seatZ seatQX seatQY seatQZ seatQW
worldX worldY worldZ presX presY presZ presW
```

`kind` is 1 when the seat is the root part and 2 when it is a child part
(the child columns carry the child's stored `RotationOffset` and
`OffsetPosition`; identity and zero for kind 1). The geometry columns are
read back from the pin's objects before the sit ran — the stored root
position and rotation, the child's rotation and offset, the sit target — and
the pose columns are the presence's `OffsetPosition` (`m_pos`), `Rotation`
and the seated `AbsolutePosition` the getter derives (786-822) after it. The
last four columns are the rotation the presence carried before the sit: the
`Rotation` setter (965-992) ignores a pose rotation that is not finite or
whose squared length is under 1e-6 and keeps the previous one, so the
degenerate and non-finite target rows record that retained rotation as
their seat rotation — the tiny-norm and zero-quaternion roots, the child
whose tiny-norm target composes to a rotation that is not the raw target,
and the infinite- and NaN-component targets, whose rows also carry the NaN
seat offset and world position the pin's lift arithmetic produced (the
`R` format spells them `NaN` and `Infinity`, which Rust parses back).
Floats are the round-trippable `R` format; the header names the pin revision
the figures ran at, and a pin move fails `verify` until someone re-runs
`generate`.

What the grid pins that no tolerance can:

- The non-legacy lift's association. The pin evaluates
  `up * Appearance.AvatarHeight * 0.02638f` left to right, per component —
  `(up * height) * 0.02638`. The 40-degree tilt row differs by one ulp from
  a hoisted `height * 0.02638` (Y: `-0.032217804` against `-0.0322178`), so
  the transcription's float order is observable, not just its operands.
- The legacy lift's guards: the 0.05 divided by the squared norm unless the
  norm rounded off below 1e-6, where the division is skipped.
- The non-legacy normalize branch: when the squared norm leaves 1 by more
  than 1e-6 the target is scaled (a zero quaternion replaced by the identity
  for the up axis), and a near-unit target is normalized rather than passed
  through.
- The root/child composition: the child's `RotationOffset` turns the seat
  and multiplies into the seat rotation (`rotate_vec` and `quat_mul`'s term
  order against the pin's own bits), the child's offset adds, and the root
  keeps the target's rotation.
- The seated world getter: the root's position plus the seat offset turned
  by the root's world rotation — not the group-relative seat on a rotated
  root.
- Both clauses of the `Rotation` setter's guard (965-992), and the composed
  rotation it reads: the tiny-norm and zero-quaternion rows pin the 1e-6
  squared-length bound; the infinite and NaN target rows pin the
  `float.IsFinite` clause a norm-only rule would miss (`inf >= 1e-6` passes
  a norm test), and the child's tiny-norm target pins that the value 3911
  hands the setter is the composed `RotationOffset * SitTargetOrientation`,
  not the raw target — under a non-trivial child rotation the composed
  value is not the target, so a consumer that keys the retained-rotation
  branch on the target alone reads the wrong branch for that row.

The consuming tests are `the_explicit_seat_pose_matches_a_pinned_run` in
`crates/ferroan-scene/src/sit.rs` — the pure pose, exact — and
`every_recorded_seat_pose_survives_the_real_sit_path` in
`crates/ferroan-scene/src/frame.rs` — every row rebuilt as a stored group
and seated through the real request path, exact on the tracked seat, the
world position, the pose rotation and the seated block, both keying the
retained-rotation branch on the composed pose rotation `seat_pose` returns.
A wrong lift order, a dropped guard, a norm-only rotation rule, a reordered
quaternion product or a lost composition turns either red where the
transcribed unit tests and the seeded-sit capture cannot.