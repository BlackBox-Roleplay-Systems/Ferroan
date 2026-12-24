# Stand-pose fixture

The stand pose's evidence: what the pin's `ScenePresence.StandUp` (3334–3436,
its pose 3358–3414) answers over a real TestScene presence that the pin's own
`HandleAgentRequestSit` (3569–3605) or `HandleAgentSitOnGround` (3943–3957)
seated, at Pin10.
[tools/stand-pose-oracle](../../tools/stand-pose-oracle/README.md) records it and
`cargo xtask stand-pose verify` holds it against the pin, so a pin move fails
until someone re-runs `generate` and confirms the pose still matches.

`stand.txt` carries nine rows — 47 space-separated columns:

```
name sit_route child sit_target
from_x from_y from_z
gabs_x gabs_y gabs_z  root_x root_y root_z root_w
seat_x seat_y seat_z  body_x body_y body_z body_w
part_x part_y part_z  partw_x partw_y partw_z partw_w
soff_x soff_y soff_z  sit_h app_h
pose_x pose_y pose_z  posew_x posew_y posew_z posew_w
parent_zero sit_ground actor sitting target_zero sit_anim move_anim
```

The first four name the case. `sit_route` is 1 for `HandleAgentRequestSit`
seating on the part and 2 for `HandleAgentSitOnGround` seating nothing; every
row then calls `StandUp()`. `child` is the seated part being the linkset child
rather than the root, and `sit_target` the part carrying an explicit sit target,
which is what picks 3503–3507's branch at the sit.

**The input columns are what `StandUp` reads, captured after the sit wrote them
and before the stand read them** — not the case's constants. `from` is the
presence's position before the sit (3493–3497's range check, 3513's ten metres),
`gabs` is `part.ParentGroup.AbsolutePosition` (3362), `root` the group root's
`RotationOffset` (3361), `seat` and `body` the presence's `m_pos` and
`m_bodyRot` (3362, 3364), `part` and `partw` `part.GetWorldPosition()` and
`GetWorldRotation()` (3390, 3392), and `soff` `part.StandOffset` (3368), whose
being zero or not is 3369's test and picks the branch. Floats are the
round-trippable `R` format; the header names the revision the rows ran at.

`sit_h` and `app_h` are the two heights the branches lift by and they are never
equal: `sit_h` is `PhysicsActor.Size.Z * 0.5` — the actor box, which is the
appearance height plus 0.2 — sampled at 3500–3501 and kept across the sit
because 3519–3520 takes the actor away, and `app_h` is `Appearance.AvatarHeight`
(166), which 3408 reads at stand time. The zero-`StandOffset` branch lifts by
`sit_h * 0.5 + 0.1` (3386) and the stand-offset branch by `app_h * 0.5 + 0.1`
(3409). `sit_h` is captured *before* the sit for the reason the pin's own test
preserves it (111–112); `app_h` after, because nothing writes it in between.

`pose` and `posew` are the stand's answer: `m_pos` (3414) and `m_bodyRot`
(3365), read back as `OffsetPosition` (856–858) and `Rotation` (951–956). They
are **not** `AbsolutePosition`, which after 3417–3418's re-add returns the new
actor's position and not the pose 3414 wrote.

Three columns are relations rather than figures, and the header says so:

- **`posew` is `root * body` on every row, including the part's-rotation rows.**
  3392 reassigns the *local* `standRotation` in the stand-offset branch and
  never re-writes the field 3365 wrote, so a host that took the pose rotation
  from the part's world rotation lands elsewhere on `stand-offset-child` — where
  the part carries a 90° pitch that 3393's yaw-only extraction drops out of the
  turn of `soff`, and the two answers differ on all three axes.
- **`part` and `partw` are read off the part, not derived from the group.** The
  child rows' part sits at (130, 131, 29) or (128.5, 128, 25) inside a group
  whose absolute position is (128, 128, 25), so a host that stood from
  `AbsolutePosition` on the stand-offset branch answers the group's figure.
- **`parent_zero`, `sitting` and `target_zero` are the release observables**,
  and `sit_ground`, `actor`, `sit_anim` and `move_anim` are the ones the pin's
  own sit/stand tests assert (100–124, 217–235): `ParentID == 0` (3358),
  `SitGround` (3340), `PhysicsActor != null` — the re-add 3417–3418 makes and
  the pin's test asserts at 123 — `part.GetSittingAvatarsCount()` (3423),
  `part.SitTargetAvatar.IsZero()` (5896–5897), `sitAnimation` (3431) and
  `Animator.CurrentMovementAnimation` (`ScenePresenceAnimator.cs` 53, set by
  3433's `SetMovementAnimations("STAND")`, 605–612). The brief's "one update to
  viewers" is not among them and cannot be: `SendAvatarDataToAllAgents` (4455–4472)
  walks every presence in the scene and `TestClient` has no avatar-data hook to
  count through, so that count is Ferroan's and the frame test owns it.

What the grid pins that the frame's own tests cannot:

- **The pose itself, on both branches.** The frame's tests compare a Ferroan
  constant against that same constant, which proves the three stand routes agree
  with each other and nothing else. `every_recorded_stand_pose_matches_the_recompute`
  re-runs `crate::sit::stand_pose` over the recorded input columns and holds the
  answer against the recorded `pose` and `posew` at exact equality, so a term
  that moved in the pin — the 0.65, the 0.1, the yaw-only normalisation, the
  order of 3362's two factors — fails on the pin's own figures.
- **The two branches read different heights.** `stand-no-target-root` (zero
  `soff`, default height) lifts 0.625 and `stand-offset-root` (non-zero `soff`,
  the same height) lifts 1.05, so the pair tells a host reading one height on
  both branches apart. `stand-offset-tall` is the only row whose height was set
  after arrival, so the only one where `SetSize` (488–514) leaves the actor's
  box behind: its lift is the appearance's 1.3 where the box's would be 0.625.
- **3362 sums the group and the seat offset, and 3363 turns the offset by the
  root's rotation alone.** `stand-moved-root` moves the group between the sit
  and the stand, so `gabs` is the moved (131, 125, 27.5) and `seat` is the
  offset the sit wrote; a host that cached the group's position at the sit
  answers the pre-move figure. `stand-rotated-root` turns the offset by a 90°
  root and composes the body into `posew`, which is 3373–3385's yaw
  normalisation over a rotation that is not the identity.
- **The ground sit computes nothing.** `stand-ground` is 3338's `satOnObject`
  false: 3344–3415 does not run, its `pose` and `posew` are the presence's own
  figures carried through untouched and its `actor` is the one 3417–3418 gives
  back. Recorded so a host that computed a pose there shows up as a changed
  `m_pos`. The pin's `TestSitAndStandOnGround` (217–235) asserts exactly that
  pair.
- **The explicit sit target does not move the stand.** The sit writes the
  target's offset into `m_pos` — `seat` `0 0 0.85` on `stand-sit-target-root`
  against `0 0 1.0499992` on the plain rows — and the stand still takes 3386's
  or 3409's term from the group and the part, never the sit target's offset. The
  two are independent, and a host that read the sit target's offset as the stand
  offset would land there.

The consuming tests are in
[stand_pose_replay.rs](../../crates/ferroan-scene/src/frame/tests/stand_pose_replay.rs),
and not every row is driven through the frame's own doors, because not every row's
inputs are reachable from them.

`every_recorded_stand_pose_matches_the_recompute` is the pure recompute above over
all nine rows. The other seven tests divide those nine three ways. Two are driven
end to end through a Ferroan door: `stand-sit-target-root`, whose geometry
`seated_scene` rebuilds, and `stand-ground`. Three are read for a figure the tests
compare although no door seats them — `stand-no-target-root` for the height
`the_sit_keeps_the_size_the_stand_lifts_by` holds, and `stand-no-target-root` and
`stand-offset-root` for the two lifts `the_two_branches_lift_by_different_heights`
takes, with `stand-offset-tall` the row that shows the two heights parting. The
last four are held by the recompute alone: `stand-no-target-child` and
`stand-offset-child`, whose seated part is a linkset member and which
`seated_scene` does not build; `stand-rotated-root`, whose root carries a 90° yaw
the frame's `SitRequest` never sets; and `stand-moved-root`, whose group moved
between the sit and the stand and which the frame cannot drive at all, because the
inbound protocol has no object-move route — the move is a physics or a script
event — so the brief's "a seat that moved under the avatar" is carried by this row
alone.

The rest run Ferroan's doors.
`the_viewer_stand_gathers_the_pose_the_pin_lands` seats a viewer through the real
`Inbound::SitRequest` on the part `stand-sit-target-root` ran and holds
`Scene::stand_pose_for`'s gather and its answer against that row exactly.
`the_viewer_stand_sends_one_update_to_viewers` and
`the_stand_up_control_poses_through_the_same_gather` run the teleport's
`StandUp(false)` (1877–1878) and the `CONTROL_STAND_UP` control and hold the
brief's five observables after each. `a_seat_whose_part_left_releases_without_posing`
takes the part out of the store and holds the release without a write, which is
the brief's "a seat that was deleted under the avatar" and the only half of that
pair the frame can reach. `a_ground_sit_stands_without_a_pose` holds
`stand-ground`'s case end to end — no seat record, no pose, no block.
`the_sit_keeps_the_size_the_stand_lifts_by` holds the size across the sit and the
lift the stand reads back, because it is the one input the sit writes and the one
this row had to add to the viewer's route. `the_two_branches_lift_by_different_heights`
holds the three lifts above against the columns they are read from.
