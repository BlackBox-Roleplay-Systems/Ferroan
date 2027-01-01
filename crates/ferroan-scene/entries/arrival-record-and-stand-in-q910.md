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
arm lifts the asked pose through `character::arrival_seated` and writes it onto
the record (`frame.rs` 13745-13751) before it takes the pose it will reply with
(13791), before `scene.announce(agent)` (13832) and before `reply.send(pose)`
(13836). The order is the finding and not a detail: the
neighbours' block is built out of the record and the reply out of the local the
record was just written to, so neither can carry the seat while the other carries
the centre. `full_of` (`frame.rs` 21102) is the bystander's read, and where the
presence holds no seat it answers the record's own position and no velocity
(21123-21125) -- the number an observer's full block is compared against. This is also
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
the reconcile asks (`frame.rs` 17557), so gating on the seat alone left the
window between an arrival and its first heartbeat to the stand-in. On the
standing branch `walk::integrate` then sets `position[2]` to the cell plus
`AVATAR_SIZE_Z` (`walk.rs` 82 and 94) -- 27.1 over a 25.0 m cell against the
26.06 the arrival had answered -- with nothing lowering it back, and the create
loop re-derives its descriptor from the moved record
(`frame/character.rs` 944-947), so the character was spawned a metre above the
centre the region had announced. `step_avatars` (`frame.rs` 43190) now takes the
pose owner as well as the seats and skips every presence it owns, seat or no
seat; the seat check still does the work in a region the stand-in owns, where
`heartbeat_work` answers default work without reconciling and `scene.characters`
stays empty, so the owner half costs a hash lookup per avatar and buys the case
where a test or a later row populates the map without the pose owner. **Q910's
review FIX 1 closed the arrival half of that window** -- `create_at_arrival` below
inserts the seat inside the arrival itself, so a presence that arrived holds one
from the frame it arrived on and the owner check is no longer the only thing
between an arrival and the stand-in. What is left of the window is a create the
worker refused, which leaves no seat, and a region nothing ever arrived into. The call in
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

**A second arrival is raised onto the first, by a ray the arrival now casts.**
Ferroan's arrival ran no ray, so two arriving capsules started interpenetrating
and the first step depenetrated them, the older presence taking the shove: a
watcher arrived at the same XY as a settled walker moved it 0.489 m, to
`[127.862854, 127.53066, 26.050304]`. `DEFAULT_AVATAR_SIZE` is `[0.45, 0.6, 2.1]`
and `capsule_from_size` gives it a radius of 0.225 m
(`crates/ferroan-physics/src/character.rs` 82-89 against `MIN_RADIUS` 0.2), so two
capsules touch at 0.45 m of centre separation and nothing under that separates
them. Pin10 lifts the newcomer onto the ray hit instead: `MakeRootAgent` gates on
`!carried && !positionChanged && SupportsRayCastFiltered() && pos.Z <
physTestHeight` and on a teleport word carrying `ViaLogin | ViaRegionID` or
`ViaLocation` or `ViaHGLogin` (`ScenePresence.cs` 1552-1558), casts down from
`physTestHeight` with `BackFaceCull | PrimsNonPhantomAgents` (1560-1575), walks
the hits past the skip gap (1576-1606) and raises the newcomer to
`dest + localAVHalfHeight` (1608-1610), written back over `m_pos` at 1615.
[fixtures/avatars/README.md](../../../fixtures/avatars/README.md) records exactly
that: the second bot arriving about two metres above the owner and pushing the
owner 2 cm west.

`frame::character::arrival_seated` (`frame/character.rs` 578-631, its landing
cast at 621) is that block
followed by `arrival_centre_lifted`, in the pin's order, and
`Request::Arrive` calls it (`frame.rs` 13745-13751). The policy had been ported
for some time -- `crates/ferroan-physics/src/landing_ray.rs` and
`Physics::arrival_ray` (`crates/ferroan-physics/src/thread.rs` 1172), compared hit
for hit against the Pin9 recording at
[fixtures/jolt-record/landing-ray.txt](../../../fixtures/jolt-record/landing-ray.txt)
-- with no caller outside `ferroan-physics`; what was missing was the call, and
`answer` has carried `Some(&physics)` at `frame/run.rs` 712 the whole time. Its
doc names every pin input Ferroan substitutes and why: `carried` and
`position_changed` are not ported (`IsCarriedHere` and
`CheckAndAdjustLandingPoint` have no analogue) and so read the pin's own `false`
over ground the pin did not adjust; `supports_filtered` derives from
`PoseOwner::uses_characters()`; the ground is `terrain_height_at`, the blend
`CreateAvatar` uses and not `GetGroundHeight`; and the avatar height is the
capsule's own `2.0 * stand_half_for(DEFAULT_AVATAR_SIZE)` = 2.1 m and not the
wearer's 1.9 m, because nothing else sizes a Ferroan character and 0.95 m of
half-height would leave the newcomer 10 cm inside the one below it. The teleport
word is read off the arriving agent's own viewer link, which the circuit attaches
before it raises the arrival
(`crates/ferroan-region/src/circuit_dispatch.rs` 1072), so the gate reads a real
login and an agent with no viewer -- a created NPC -- reads 0 and casts nothing.
An arrival the cast does not move is answered bit for bit as the terrain lift
answered it: the landing height replaces the position only when a hit was
selected, so no fixture this row reads moves by a digit.

With the cast in, the same-XY rig tells the watcher `[128.0, 128.0, 28.142712]`,
2.093 m over the walker's settled `[128.0, 128.0, 26.050009]` -- the captured
"about two metres above the owner" -- and the watcher itself settles at
`[128.0, 128.0, 28.190008]`, 4.73 cm above what it was told and stable through
frame 11. The 0.6 m and 6.0 m cases still tell the centre, because the cast starts
outside the walker's 0.225 m radius and misses it; that is the pin's own answer
for a newcomer beside rather than over a settled one. **What stays deferred is the
live comparison, not the policy**: P3.16 deferred the two-avatar *live* landing to
P3.76 in its own row -- "A two-avatar live landing needs P3.15, real query markers
and a second circuit, and it is evidence on P3.76 rather than a dependency of this
query" -- and the ten-login live comparison is still pending on that.

**A bystander's block reads a cache, and the cache's last writer is the parcel
lookup, not the arrival reply.** The full-update encoder writes
`data.OffsetPosition` (`LLClientView.cs` 7529, inside `CreateAvatarUpdateBlock`
at 7507), the property returns the cached `m_pos` and nothing else
(`ScenePresence.cs` 856-858), and the cache is written by a read of
`AbsolutePosition` alone (784-790), which takes `m_pos = PhysicsActor.Position`
at 790 once `AddToPhysicalScene` has published the actor (5548-5560). On the
arrival path the getter is read far more often than this entry used to say, and
the last of those reads is not the one it named. Inside `CompleteMovement`
(2325-2500) it is read at 2331's log arguments, at 2372's
`AbsolutePosition.X == 128f && ... .Y == 128f && ... .Z == 22.5f` test -- three
reads on the standard spawn, and 2373 then *writes* the default landing point --
at 2375's `MakeRootAgent(AbsolutePosition, ...)` argument, at 2427's
`GetLandObject(AbsolutePosition.X, AbsolutePosition.Y)`, at 2444's carried-arrival
log, and at 2451's `MoveAgentIntoRegion(m_scene.RegionInfo, AbsolutePosition,
look)`. Then `CompleteMovement` calls the land channel at 2485 --
`landch?.sendClientInitialLandInfo(client, !m_gotCrossUpdate)` inside
`if (!IsNPC)`, `landch` taken at 2424 -- which delegates at `LandChannel.cs` 213
to `LandManagementModule.cs` 492-508, resolves the arriving avatar at 494, gates
on `!avatar.IsChildAgent` at 497 and reads `avatar.AbsolutePosition` **twice** at
499, once for the X and once for the Y of `GetLandObject`. **Those two are the
last reads before the broadcast.** `SendInitialAvatarDataToAllAgents` follows at
2492 and the send at 4493 encodes what they left, so the number a bystander is
sent is the actor's position **as of the parcel lookup** and not as of the reply,
and a step landing between the two moves it. The lookup also writes
`avatar.currentParcelUUID` at 503, which 4494 reads against each recipient's own.
The window is real rather than theoretical, because the step thread moves the
actor without the cache (`JoltScene.cs` 3214 into `JoltCharacter.cs` 186) while
the arrival hold preserves the carry velocity and takes no lock across the sends
(`JoltPhysicsBackend.cs` 3991-3996). `SendInitialData` does read the getter again
(4362, 4397, 4411), but that path sends the *other* presences' blocks to the
newcomer and not the newcomer's to a bystander.

Ferroan steps nothing inside that window -- the arrival answer and the broadcast
are one frame thread -- so the rig's observer number is the centre either way,
and what the correction changes is the account and not the behaviour.
`the_csharp_bystander_block_is_a_cache_that_moves`
in [`xtask/src/avatars_capture.rs`](../../../xtask/src/avatars_capture.rs)
decodes the five avatar blocks [fixtures/avatars/avatars.cap](../../../fixtures/avatars/README.md)
holds and requires the movement the account predicts -- 0.056366 m and
0.171823 m under an avatar whose velocity block reads zero in all five. The
fixture is Pin8 `c401bceecd` on ubODE and the file carries no endpoint, so the
per-circuit grouping is [the fixture README](../../../fixtures/avatars/README.md) 5's
account of the run and not a decode, and what the fixture witnesses is the field
rather than a number this row's rig can assert. **A Pin10 bystander block is
not obtainable from anything committed, and the reason is the run and not the
capture format.** What the format does not carry is real and is not the obstacle:
`tools/capture/tranquillity-capture.patch` 21 says of `DatagramCapture` that "The
socket address is not written", and `ferroan-capture`'s `Record`
(`crates/ferroan-capture/src/format.rs` 53-57) is `kind`, `time_ms` and `bytes`
with no endpoint field -- but the repository already names a recipient circuit
without one, by writing **one capture per viewer**:
[fixtures/seated-cross/README.md](../../../fixtures/seated-cross/README.md) 32
("the three viewer files", `rider-home.cap` keeping "the linkset updates on the
rider's home circuit", Pin9),
[fixtures/object-cross/README.md](../../../fixtures/object-cross/README.md) 34
("the two viewer files ... on that viewer's circuit", Pin8) and
[fixtures/parcel-timing/README.md](../../../fixtures/parcel-timing/README.md) 12
("the two FERROCAP1 files ... with timestamps relative to their viewer", Pin8). A
new run's extractor writes the bystander's block into a file of its own and the
circuit is the file, and
[fixtures/parcel-hide/README.md](../../../fixtures/parcel-hide/README.md) 14's
"The capture does not record which circuit a datagram went to. The counts are the
proof." is the weaker precedent a run takes when it does not split the file. What
is missing is a capture, and three things stand between here and one. No committed
file holds a Pin10 avatar full block over a Jolt region: `parcel-hide.cap` is Pin10
and does hold full `ObjectUpdate`s for two genuinely concurrent viewers, but it ran
`--physics basicphysics` over a two-parcel 256 m region with its avatars at
(64,128,30) and (192,128,30), so its Z is not assertable on a Jolt 25.0 m cell rig
either. A whitelist has to admit the 76-byte block and an extractor be written for
it, the way
[fixtures/script-teleport/README.md](../../../fixtures/script-teleport/README.md) 28
whitelists five teleport messages across that fixture's two circuits. And the
number a Jolt run gives is run-dependent rather than a constant, because the pin
stacks the newcomer on the resident
([fixtures/avatars/README.md](../../../fixtures/avatars/README.md) 5: the owner
"pushed 2 cm west (127.98) by the newcomer stacked on it") and refreshes the cache
twice inside the parcel lookup the review names. Taking the observer expectation
from a Pin10 C# full block **from the bystander's circuit** therefore needs a live
run under the shared lock, a new fixture set and a new extractor, and is raised as
a question in the lane report rather than guessed at here.

**The witnesses and where each expectation comes from.** Every test is in
`crates/ferroan-scene/src/frame/tests/character.rs`. `the_arrival_puts_one_number_on_the_wire`
subscribes its neighbour before the request, drains its feed empty and asserts on
the first full block the production `announce` inside `Request::Arrive`
delivers, so a record write moved after the announcement reddens it with
`[128.0, 128.0, 0.0]` against `[128.0, 128.0, 26.06]`.
`the_pose_sent_is_the_centre_on_either_side_of_a_frame_boundary` ticks before the
first heartbeat and asserts the record, the seat the arrival left and an
observer's full block against the captured centre in
[fixtures/arrival-centre/exchanges.json](../../../fixtures/arrival-centre/README.md),
which is the Pin10 Jolt capture and not a literal. **FIX 1 moved that test's
second assertion and did not weaken it**: there is no next creation now, because
the arrival made it, so the test reads the seat `create_at_arrival` left --
present, `placed()` and `held` at the captured centre, re-derived from the record
through `arrival_centre_for` exactly as the create loop re-derives it -- and
requires `heartbeat_work` to post no create for it. The old assertion read the
descriptor off the next heartbeat, which is the half the fix falsifies rather than
moves. **That observer number is the
one expectation in the file the review of 2026-12-30 asked to move, and it cannot
be moved from anything committed**: the captured centre is the *arriving viewer's*
`arrival_position` and not a bystander's block, and the cache paragraph above
carries at file and line why no capture in the tree can name one.
`the_stand_in_does_not_write_a_presence_that_holds_a_seat` carries the seat case,
a seatless characters case and a stand-in case that proves the stand-in does run,
plus the seat check on its own. That last half exists because every other
seat-bearing witness in that file runs on a characters region, where the owner
check already skips the presence and the seat check is never consulted: without
it, deleting `seats.contains_key` would redden nothing.
`the_second_arrival_does_not_move_the_first_avatar` asserts its 6 m and 0.6 m
cases against that same captured centre on all three axes and the number the
watcher is told against it too, and at the same XY -- where the two capsules
overlap -- asserts the walker's first block against its own settled record on all
three axes within `Q910_STACK_PUSH`, the block against the record it is read
from, the watcher told about two metres over the owner within the capsule's own
height, and the watcher not having fallen through the one below it.
`Q910_STACK_PUSH` is 2 cm, which is
[fixtures/avatars/README.md](../../../fixtures/avatars/README.md) 5's own "pushed
2 cm west" and the review's tolerance at once, and the unfixed defect is 24 times
it. Every expected value in that test comes from the captured centre or from the
pin's recorded 2 cm and 2 m, and none from decoding a Ferroan answer. The
unfixed tree's magnitude stays recorded rather than asserted --
[docs/found/Q910.md](../../../docs/found/Q910.md) keeps the measurement and the
sweep -- because it is this rig's own depenetration output and no geometric bound
stands in for it: the two capsules touch at 0.45 m of centre separation and the
solver overshoots the measured gap to 0.489 m. It is also not run-to-run
deterministic, which the round's last pass found by accident: two probes on the
same mutated tree, differing only by two `eprintln!` lines, reached different
four-frame outcomes, one passing and one reddening 0.4999 m out, because both of
the reconcile's loops walk a `std::collections::HashMap` -- the removes at
[`frame/character.rs`](../../../crates/ferroan-scene/src/frame/character.rs) 895
and the creates at 924, over the fields at
[`frame/scene_state.rs`](../../../crates/ferroan-scene/src/frame/scene_state.rs)
89 and 1508 -- so the order the two characters are posted to the worker in can
differ between processes. The fixed tree's own bound is not order-sensitive in
twelve fresh processes. The pin answers the same case at
[fixtures/avatars/README.md](../../../fixtures/avatars/README.md) -- the owner
pushed 2 cm west to 127.98 and the newcomer stacked about two metres above it --
which is what the fixed tree now meets. The live two-avatar landing comparison
stays P3.16's, deferred to P3.76. The measurements, the reproductions of each
unfixed tree and the numbers this entry names are in
[docs/found/Q910.md](../../../docs/found/Q910.md), and the arrival centre
arithmetic itself is [arrival-centre-q829.md](arrival-centre-q829.md) and
[arrival-terrain-blend-q833.md](arrival-terrain-blend-q833.md).

**The review of 2026-12-30-0812 added two FIXes, and both are about this entry's
own subject: the create moved into the arrival, and a re-arrival on an existing
root casts nothing.** Its result line is `RESULT Q910
fix/q910-arrival-with-physics 3c0fb8dc1783bed0c84ebb23df404e04a737fef0 FIX`; it
closed the previous round's FIX 4, re-opened nothing else, and left the ten-login
live comparison pending. Each FIX landed as one commit, `15736b1d46` and
`61f1c83510`.

**FIX 1: the arriving presence's character is created inside the arrival, so the
next landing query can see it.** The arrival's ray and the create rode two
different channels of one physics worker. `Physics` carries a priority
`heartbeats` channel and a FIFO `requests` channel; `Job::ArrivalRay` rides
`requests`, and the create rode `heartbeats` until the next heartbeat posted it,
so a second arrival answered in the same frame cast at a worker that had not been
told about the first avatar's character. `frame/run.rs` is where that happens: the
loop drains inbound at 603 and again at 667 and heartbeats only in the
`wait.is_zero()` branch at 627, so a request served in the second branch is served
with no heartbeat between it and the one before. `create_at_arrival`
(`frame/character.rs` 685-772) is the create `work_for` would have posted, moved
earlier and not duplicated: the same `marker_descriptor` over the same
`arrival_centre_for`, from the same tuning off the same worker, the intent pushed
straight after it as `CreateCharacterInternal` does (`JoltCharacter.cs` 155-174),
and a `CharacterSeat` inserted placed at the centre the descriptor carried. It is
called from the arrival arm at `frame.rs` 13814, after the arm takes the pose it
replies with (13791) and before the parcel stamp and the announcement (13832,
13836). The pin's order is the same order: `MakeRootAgent` writes the lifted
position over `m_pos` (`ScenePresence.cs` 1615) and calls `AddToPhysicalScene` in
that same method -- 1628 on the `TeleportFlags.Default` branch and 1633 on the
other -- which hands `PhysicsScene.AddAvatar` that position and the appearance's
box (5548-5552), and `JoltPhysicsBackend.CreateCharacter` inserts the query marker
there, a kinematic body on the inert `AvatarQuery` layer (3052-3064) created at
3063 "so RayCast/Overlap/ShapeCast can find the avatar". Two blocking posts on the
queue the arrival's own ray is already on and answered by one worker, so the marker
is in the scene before the next ray is cast. Every refusal leaves no seat, so the
reconcile asks again on the next heartbeat and the arrival is answered exactly as
it is answered without the function. The module doc's "Why the work rides the
heartbeat" counts posts per avatar per frame and now names this as its one
exception: two posts on one login and not per avatar per frame, so what that
paragraph constrains -- the frame thread's own wait -- is unchanged by it.

**FIX 2: a re-arrival on a presence the region already holds as root casts nothing
and writes nothing.** `MakeRootAgent` opens with `if (!IsChildAgent) return false;`
(`ScenePresence.cs` 1441-1442), which sits *above* the ground read (1536), the
first lift (1548-1550), the landing ray (1552-1613), `AbsolutePosition = pos`
(1615) and `AddToPhysicalScene` (1628, 1633): for an existing root the pin runs no
ray and writes no position, and `CompleteMovement` then logs "Aborting
CompleteMovement call … as they are already root" and returns (2376-2381).
Ferroan read the existing presence at `promoted` (13501) and then ran the cast
unconditionally. The arm now computes `already_root` at 13526 --
`presences.get(&agent).is_some_and(|avatar| !avatar.body.is_child())`, which is
*not* `!promoted`, a brand-new presence holding neither -- and both the cast
(13744) and the create (13813) sit under `if !already_root`. `Body::is_child()` is
`child || !actor`, so a presence that has not been promoted and has no actor reads
as a child and arrives normally.

**The three witnesses.** `two_arrivals_with_no_heartbeat_between_them_stack_the_second`
(`tests/character.rs` 1331) is FIX 1's: two same-position arrivals at one seat,
the second request raised immediately after the first reply and no frame between
them. The **first** reply must read the captured centre from
[fixtures/arrival-centre/exchanges.json](../../../fixtures/arrival-centre/README.md)
and the newcomer's is asserted against that reply and not against the fixture: its
x and y are the seat's own and its z within `2.0..=2.2` of the first's -- the
capsule's own height and not a literal decoded off the tree -- and after four frames
the walker must have been pushed by no more than `Q910_STACK_PUSH` with the
newcomer not fallen through it. An earlier draft of this paragraph said "both
replies must read the captured centre", which the witness does not check: only
`first == centre` is read off the fixture, and the second reply's own numbers are
bounded against the first.
`an_existing_root_re_arrival_keeps_the_position_it_holds` (1427)
is FIX 2's: a resident arrives, settles over four frames, and the same agent
arrives again with the login flags still attached, so the second reply must equal
the settled record exactly and the record must not move. The review measured that
rise at 2.09 m, `[128, 128, 28.142712]` over a resident at `[128, 128,
26.050009]`, and both numbers are what the unfixed tree answers to the digit; the
reproductions are in [docs/found/Q910.md](../../../docs/found/Q910.md).
`a_physics_off_characters_region_creates_no_character_on_arrival` (4534) is the
round's second self-review's, and is appended after the last line the FIXes
left so that no citation into this file moves: a characters region with
`physics_enabled` off, where the arrival must still be told the captured centre
and still write it to the record, must leave `scene.characters` empty after one
arrival and after a second, and then -- physics back on -- a third arrival must
leave exactly one seat. The mirror is the half that keeps the witness honest.
Without it, a rig that created nothing for any reason would pass the first three
assertions, and the gate would be untested rather than tested.

**This round's own self-review found two defects, one in this entry and one in
`TerrainFrame::arrive`'s doc, and both are applied.** The first is the sentence
above, corrected in place with the correction recorded there rather than made
silently. The second is the one that matters. FIX 2 gated the cast and the create
on `if !already_root`, so a re-arrival on an existing root writes no z at all and
the arm's own comment says "The record keeps the position it holds" -- while
`arrive`'s public doc still said "either way the record's own z ends it as the
arrival centre where the region lifts one", naming only the stand-in as the case
that does not. That is the same defect the previous self-review round fixed once,
one case further out, and it is fixed the same way: the doc now names both.

**The amendment is written to move no line.** It replaces eight lines with eight
and the file is 105 858 lines before and after, because `frame.rs`'s comments cite
its own line numbers from many rows and a documentation fix that added five lines
would stale every citation below the doc to say one true sentence more -- a cost
no merge on this branch has paid and none this round should pay on purpose. The
rewrite drops a clause the two lines above it already say ("Either way the actor
exists after this one call") and gains the already-root case, so nothing is lost:
`git diff --numstat` on the file reads nine insertions and nine deletions, the ninth pair
being one citation below, and the hunks read +8/-8 and +1/-1; `pub fn arrive`, `promoted` at 13501, `already_root` at 13526, the cast
gate at 13744, the create at 13814 and every number the paragraphs above give are
the numbers they were at `3ba6baa6ff`.

**One stale citation the finding did not name.** The arm's comment over `entry`
gave `TerrainFrame::arrive`'s own doc as 11401-11404. That was right at the
revision `docs/found/Q910.md`'s first bullet names and had been wrong since
`21bc66e224` grew the doc; it reads 11451 now and the comment says so. It is
corrected here because it is this row's own comment and because the round that
wrote it is the round that is reading it.

**The round's second self-review found a leak FIX 1 introduced, and gates it.**
`create_at_arrival` read `uses_characters` and not `physics_enabled`, and the
heartbeat it moved out of sits under `if scene.physics_enabled` at
[`frame/run.rs`](../../../crates/ferroan-scene/src/frame/run.rs) 626. Its only
release paths are `forget_unplaced` (`frame/character.rs` 798) and `acknowledge`
(818), both reached from `heartbeat_work`, so a characters region with physics off
accumulated a seat and a worker character per login with nothing to drop either,
until `physics.scene-characters` refused at 256 and later arrivals warned. The pin
does not have the hole because it does not need one: it adds ungated
(`ScenePresence.cs` 5547-5552) and removes ungated (1821-1836), and reads
`PhysicsEnabled` on neither. The gate is now `if !scene.pose_owner.uses_characters()
|| !scene.physics_enabled` at `frame/character.rs` 697. The review's other option
-- freeing on `Request::Remove`, which today takes the viewer, the appearance, the
group powers, the attachments, the sit claims and the permission questions and
leaves `scene.characters` alone (15494-15569) -- is not applied and is offered to
the manager as overridable, because it would put a blocking post to the worker on
a departure path that does no physics work today. What the gate must not touch is
the reply: the cast at 13744 is ungated, so a paused region still casts and still
answers the centre, and `Scene.cs` 962's `DisablePhysics` is a state a viewer
cannot see. The finding, the pin's `PhysicsEnabled` reads and the reasoning are in
[docs/found/Q910.md](../../../docs/found/Q910.md)'s last bullet; the decision it
reverses is recorded there too, struck through in prose rather than deleted.

**What revision the line numbers in this entry are read at.** Every `frame.rs`,
`frame/character.rs`, `walk.rs`, `frame/run.rs` and `circuit_dispatch.rs` number
here is read at the tip of `fix/q910-arrival-with-physics` this entry lands on, and
is re-read off the tree rather than carried. Five commits moved them and each move
is recorded, because no number here survives the next commit. The sixth and the
seventh, this round's, moved none of them, and the paragraphs above say why that
was the point.

The cast, `3b65a1c4087fd22935e30c6ca06342b73374eb54`, is what put the lift in the
arm and is the reason `frame/character.rs` reads as it does: its sixty-odd lines of
doc above `arrival_centre_lifted` shift `work_for`'s descriptor from 666 to 795-798
and everything below it in that file. `frame/character.rs`, `frame/walk.rs`,
`frame/run.rs`, `frame/tests/character.rs`, `crates/ferroan-physics`,
`crates/ferroan-capture` and `tools/` were not touched by the merge below, so the
numbers this entry gives for them are the ones the cast left.

The merge of `origin/main` `0fbd56ed1c8b1ca4f085988e83b1595f0f8b6f39`, landed as
`54f38f36871ea122c965faeb93ff78cfc5ad928b`, moved `frame.rs` and not by one amount,
Q865 having added lines above some of these sites and not above others: `pub fn
arrive` from 11428 to 11455, the `arrival_seated` call from 13629 to 13704, the pose
the arm answers with from 13636 to 13749, `scene.announce` from 13653 to 13766 and
`reply.send` from 13657 to 13770, the reconcile ask from 17405 to 17522, `full_of`
and its seat match from 20919 and 20940 to 21036 and 21057, `step_avatars` from 43007
to 43124 and `open_stored_viewer_with_flags` from 43650 to 43770. The merge also made
`ViewerLink::teleport_flags` an `Arc<AtomicU32>` -- one shared cell per admitted
session rather than a word on the link, which is why the arm's own comment names
`circuit_dispatch.rs` 1072 and not 990 -- and moved Q865's camera reset, the pin's
`ScenePresence.cs` 1636, from above the lift to below it, because the pin writes `pos`
over `m_pos` at 1615 and only then reaches 1636.

Then `21bc66e224d07bdc3dede93dab9aba0bf8f3583a`, the self-review's first finding,
added five lines to `TerrainFrame::arrive`'s doc and so moved every number below it
by five: the `arrival_seated` call to 13709-13715, the pose to 13754, `scene.announce`
to 13771 and `reply.send` to 13775, the reconcile ask to 17527, `full_of` to 21041 and
its seat match to 21062-21064, `step_avatars` to 43129 and `open_stored_viewer_with_flags`
to 43775. **Every one of those but the reconcile ask was right at `3c0fb8dc17`,
and the reconcile ask was wrong there and at `21bc66e224` alike**:
`character::heartbeat_work` reads 17496 in both, which is the number the review of
2026-12-30-0812 gives at `crates/ferroan-scene/src/frame.rs:17496`. A number this
entry carried instead of re-reading is the one it got wrong, which is the reason
its own rule says re-read.

Then the review's two FIXes, `15736b1d46` and `61f1c83510`, moved them again, and
not by one amount in either file. In `frame.rs`: `already_root` new at 13526 under
`promoted`, which never moved and still reads 13501; the `arrival_seated` call from
13709-13715 to 13745-13751 and the pose from 13754 to 13791; `create_at_arrival`
new at 13814; `scene.announce` to 13832 and `reply.send` to 13836; the reconcile
ask to 17557; `full_of` and its seat match to 21102 and 21123-21125; `step_avatars`
to 43190 and `open_stored_viewer_with_flags` to 43836. In `frame/character.rs`:
`arrival_seated` from 570-623 to 578-631 with the landing cast at 621,
`create_at_arrival` new at 685-772 with its doc above it from 633, and `work_for`
and its descriptor from 728 and 795-798 to 877 and 944-947. **Those are the numbers
this entry now gives.**

`frame/run.rs` has not moved at any point, and its `Some(&physics)` reads 712 at
`41b7bdc399` as it does here -- the 704 [docs/found/Q910.md](../../../docs/found/Q910.md)
used to give was wrong at the revision that document's own note names. The two
`frame/run.rs` numbers the review of 2026-12-30-0812 gives, 609 and 661, are the
lines that *open* the loop's two inbound drains, `let wait = next…` and `let
request = match rx.recv_timeout(wait)`; the drains themselves are at 603 and 667
and the heartbeat at 627, inside the first branch only. Both readings describe the
same file at the same revision, and FIX 1's account above cites the drains.
Every `ScenePresence.cs`, `LandChannel.cs`,
`LandManagementModule.cs` and `LLClientView.cs` number here is read at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` in the clean read-only checkout
[`docs/REFERENCES.md`](../../../docs/REFERENCES.md) names, under its `Source/` -- the
reference tree's own layout being `Source/OpenSim.Region.Framework/Scenes/` and
not `OpenSim/`.