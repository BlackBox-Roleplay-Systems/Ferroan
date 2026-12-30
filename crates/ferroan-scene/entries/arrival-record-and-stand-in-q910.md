## The arrival's record and the stand-in's skip (Q910)

[Q910](../../../docs/found/Q910.md) is a login whose visible pose is one number
on the pin's login thread and two on Ferroan's. The pin's order, read at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`, carries no frame boundary inside
it: `CompleteMovement` (`ScenePresence.cs` 2325) runs `MakeRootAgent`, the
illegal-position clamp, the landing ray and every send on one thread, and
nothing in that window steps the character, so the block the neighbours receive
and the number the region replies with are two reads of one field. Ferroan's
arrival runs on the frame thread with the physics leg beside it, and a frame
boundary falls between the arrival and the first character heartbeat. This row
puts one number on the record before either writer can move it, and closes the
window the second writer had.

**The record carries the centre before the announcement.** `Request::Arrive`'s
arm lifts the asked pose through `character::arrival_centre_lifted` and writes it
onto the record (`frame.rs` 13595-13596) before it takes the pose it will reply
with (13597), before `scene.announce(agent)` (13614) and before
`reply.send(pose)` (13618). The order is the finding and not a detail: the
neighbours' block is built out of the record and the reply out of the local the
record was just written to, so neither can carry the seat while the other carries
the centre. `full_of` (`frame.rs` 20880) is the bystander's read, and where the
presence holds no seat it answers the record's own position and no velocity
(20903) -- the number an observer's full block is compared against. This is also
what reverses the Q829 clause [arrival-centre-q829.md](arrival-centre-q829.md) 7
still carries, "The record keeps its own pose for that frame and, on the path
that owns a character, the next drain writes the actor onto it": the drain still
writes the actor onto the record, and what changes is that the record is already
at the centre when it does, so that write moves it the settled centimetre and not
the distance between the seat and the centre.

**The stand-in's skip keys on the pose owner, and the seat is the second half of
it.** A seat is a record of what the worker was told and not of who owns the
avatar: `character::work_for` creates one for each stepping presence that holds
none on the next heartbeat, and a refused post drops the unplaced ones again so
the reconcile asks (`frame.rs` 17366), so gating on the seat alone left the
window between an arrival and its first heartbeat to the stand-in. On the
standing branch `walk::integrate` then sets `position[2]` to the cell plus
`AVATAR_SIZE_Z` (`walk.rs` 82 and 94) -- 27.1 over a 25.0 m cell against the
26.06 the arrival had answered -- with nothing lowering it back, and the create
loop re-derives its descriptor from the moved record
(`frame/character.rs` 666), so the character was spawned a metre above the
centre the region had announced. `step_avatars` (`frame.rs` 42968) now takes the
pose owner as well as the seats and skips every presence it owns, seat or no
seat; the seat check still does the work in a region the stand-in owns, where
`heartbeat_work` answers default work without reconciling and `scene.characters`
stays empty, so the owner half costs a hash lookup per avatar and buys the case
where a test or a later row populates the map without the pose owner. The call in
`frame/run.rs` 875 passes `scene.pose_owner` beside the seat map and the Q153c
note above it (870-874) carries the account.

That last sentence is the one
[character-pose-owner-q153c.md](character-pose-owner-q153c.md) 5 has to be read
with: "`tick`'s `step_avatars` skips every presence that holds a seat, and that
skip is the exclusivity: the two writers cannot meet on one avatar however the
owner was resolved." Q910 falsifies both halves of it. The skip is no longer the
seat, and "however the owner was resolved" names exactly the case the row
closes -- a characters region owns its avatars from the arrival, before any seat
exists. Section 8 of [AGENTS.md](../../../AGENTS.md) keeps this entry from
editing another item's file, so the correction is named here and in the found
document rather than written under Q153c's or Q829's name.

**The residual is a second arrival, and the policy is ported with no caller.**
Ferroan's arrival runs no ray, so two arriving capsules start interpenetrating
and the first step depenetrates them, the older presence taking the shove.
`DEFAULT_AVATAR_SIZE` is `[0.45, 0.6, 2.1]` and `capsule_from_size` gives it a
radius of 0.225 m, so two capsules touch at 0.45 m of centre separation and
nothing under that separates them. Pin10 lifts the newcomer onto the ray hit
instead (`ScenePresence.cs` 1552-1613, written back over `m_pos` at 1615), and
[fixtures/avatars/README.md](../../../fixtures/avatars/README.md) records exactly
that: the second bot arriving about two metres above the owner and pushing the
owner 2 cm west. `crates/ferroan-physics/src/landing_ray.rs` and
`Physics::arrival_ray` (`crates/ferroan-physics/src/thread.rs` 1172) are the port
and have no caller outside `ferroan-physics`, while `answer` carries
`Some(&physics)` at `frame/run.rs` 712, so `Request::Arrive` could reach a cast.
P3.16 deferred the two-avatar live landing to P3.76 in its own row, so this entry
records the residual and names those two rows rather than putting a blocking ray
cast on every login.

**A bystander's block reads a cache, and the recording shows the cache moving.**
The full-update encoder writes `data.OffsetPosition` (`LLClientView.cs` 7529),
the property returns the cached `m_pos` and nothing else
(`ScenePresence.cs` 855-857), and on the arrival path the last read that writes
that cache is 2451 inside `CompleteMovement`, with nothing between it and the
send at 2492 reading the getter again. So the number a bystander is sent is the
actor's position as of 2451 and not a live read, and the step thread moves the
actor without the cache (`JoltScene.cs` 3214 into `JoltCharacter.cs` 186) while
the arrival hold preserves the carry velocity and takes no lock across the sends
(`JoltPhysicsBackend.cs` 3991-3996). `the_csharp_bystander_block_is_a_cache_that_moves`
in [`xtask/src/avatars_capture.rs`](../../../xtask/src/avatars_capture.rs)
decodes the five avatar blocks [fixtures/avatars/avatars.cap](../../../fixtures/avatars/README.md)
holds and requires the movement the account predicts -- 0.056366 m and
0.171823 m under an avatar whose velocity block reads zero in all five. The
fixture is Pin8 `c401bceecd` on ubODE and records no circuit, so it witnesses the
field and not a number this row's rig can assert; a Pin10 bystander capture needs
the live grid and is pending.

**The witnesses and where each expectation comes from.** Every test is in
`crates/ferroan-scene/src/frame/tests/character.rs`. `the_arrival_puts_one_number_on_the_wire`
subscribes its neighbour before the request, drains its feed empty and asserts on
the first full block the production `announce` inside `Request::Arrive`
delivers, so a record write moved after the announcement reddens it with
`[128.0, 128.0, 0.0]` against `[128.0, 128.0, 26.06]`.
`the_pose_sent_is_the_centre_on_either_side_of_a_frame_boundary` ticks before the
first heartbeat and asserts the record, the next creation's descriptor and an
observer's full block against the captured centre in
[fixtures/arrival-centre/exchanges.json](../../../fixtures/arrival-centre/README.md),
which is the Pin10 Jolt capture and not a literal.
`the_stand_in_does_not_write_a_presence_that_holds_a_seat` carries the seat case,
a seatless characters case and a stand-in case that proves the stand-in does run,
plus the seat check on its own. That last half exists because every other
seat-bearing witness in that file runs on a characters region, where the owner
check already skips the presence and the seat check is never consulted: without
it, deleting `seats.contains_key` would redden nothing.
`the_second_arrival_does_not_move_the_first_avatar` asserts its 6 m and 0.6 m
cases against that same captured centre and, at the same XY where the two
capsules overlap, asserts only that both z still settle on it. The shove's
magnitude is this rig's own depenetration output and is recorded rather than
asserted: [docs/found/Q910.md](../../../docs/found/Q910.md) 89-96 keeps the
measurement and the sweep, and no geometric bound stands in for it either, since
the two capsules touch at 0.45 m of centre separation and the solver overshoots
the measured gap to 0.489 m. The pin answers the same case at
[fixtures/avatars/README.md](../../../fixtures/avatars/README.md) -- the owner
pushed 2 cm west to 127.98 and the newcomer stacked about two metres above it --
and an arrival that runs no ray cannot meet it, so the gap is the residual and
P3.16's, deferred to P3.76. The measurements, the reproductions of each
unfixed tree and the numbers this entry names are in
[docs/found/Q910.md](../../../docs/found/Q910.md), and the arrival centre
arithmetic itself is [arrival-centre-q829.md](arrival-centre-q829.md) and
[arrival-terrain-blend-q833.md](arrival-terrain-blend-q833.md).