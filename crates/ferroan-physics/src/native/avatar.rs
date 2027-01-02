// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.PhysicsModules.Jolt.Backend/JoltPhysicsBackend.cs
//   (CreateCharacter 3024-3138, IsFinite/IsUsable 2033-2041,
//   WireCharacter 3143-3166, SupportRadiusOf 3170,
//   MakeCharacterSettings 3172-3187, NoteCharacterBodyContact 3223-3250,
//   LooseObjectInStep 3255-3281, MoveOutOfCapsule 3283-3296,
//   WakeWhatNoLongerRests 3300-3311, PointVelocity 3314-3318,
//   StrikeSpeed 3322, CharacterFeetNormalZ 3326,
//   FinishCharacterContacts 3340-3413, Strikes 3418, Strike 3424-3446,
//   StrikeAvatarsInTheWay 3630-3646, StrikeAvatarInTheWay 3652-3696,
//   SomethingNearer 3700-3715, BuildStandingCapsule 3744-3758,
//   RemoveCharacter 3760-3793, SetCharacterTransform 3795-3807,
//   SetCharacterWantsContactEvents 3810-3818, ReGroundCharacter
//   3819-3839, CharacterShapeMaxPenetrationDepth 3862,
//   SetShapeWithoutScratch 3864-3865, SetCharacterShape 3867-3902,
//   SetCharacterMass 3904-3912, ReplaceCharacterForSupportRadius
//   3917-3932, SetCharacterMovement 3954-3966, AddCharacterImpulse
//   3968-3987, SetCharacterCarry 3989-3997, ArrivalCarryFadeSeconds
//   4004, RelaxArrivalCarry 4008-4021, PushFadeOnGroundSeconds 4023,
//   PushFadeFlyingSeconds 4024, ApplyPushes 4031-4062, StepCharacter
//   4102-4319, SetClear 4335-4343, CarriedSpeedSlack 4346,
//   CarriedVelocity 4352-4369, SetCharacterBuoyancy 4428-4434,
//   FadePush 4508-4522, DefaultCollideSettings 4734-4745,
//   OverlapBox 4776-4799, CollectUniqueBodies 4894-4912, the Step phase 1
//   at 5131-5147, the Step's strike call at 5154-5156, the record at
//   5530-5589 and CharacterBodyContact at 5592),
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs
//   (AllowOutsideRegion 97, ApplyCharacterState 183-212 with its
//   KeepInRegion call at 187, EdgeMargin 219, KeepInRegion 221-234,
//   SetMomentum 378-388 with its SetCharacterCarry call at 387, AddForce
//   466-471),
//   KanikaBreed/OpenSim-Tranquillity at
//   41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0

//! The avatar: a Jolt `CharacterVirtual` stepped outside `Update2`, its query
//! marker body, and the record `StepCharacter` reads.
//!
//! `CreateCharacter` (3024) builds the Z-up standing capsule, the character
//! settings, the controller and the kinematic query marker on the AvatarQuery
//! layer. The Step phase 1 (5131-5147) steps every controller before the
//! solve, so it sees the world at frame start, and syncs each marker to the
//! just-stepped pose. `StepCharacter` (4102) is the motion path: ground
//! velocity, jump, the ground hold, the split gravity, the flying branch's
//! full 3D control, the pushes, the Z-up stair settings, the extended update,
//! the late gravity and the placed set-out.
//! `RemoveCharacter` (3760) is the lifecycle counterpart:
//! the marker body first, then the controller, then the two shapes.
//!
//! The third recording, `avatar-stand-up-inside.txt`, is the harness's own
//! stand-up-inside scenario: the avatar is added a second into the run, at
//! the middle of a fixed 2 m cube with no clearance check, and Jolt's
//! character moves it out in the first step. That step closes the placed
//! set-out (4287-4292), `SetClear` (4335-4343) and the refresh after a
//! set-out (4312-4318) bit for bit: the avatar reports no speed for the
//! step, stands clear of the cube's face and finds the terrain as its
//! ground again.
//!
//! Q145 (P3.13b) adds four more. `avatar-run.txt` is the harness's run
//! scenario: the walk request with always-run on, as ScenePresence sends both,
//! so the intent is the run factor's speed against the walk recording's and the
//! two report distinct steady speeds. `avatar-buoyancy-1.txt` and
//! `avatar-buoyancy-half.txt` are the harness's ledge scenarios at the gravity
//! scale's two non-zero points: `gz = Gravity.Z * (1f - rec.Buoyancy)` (4118)
//! is zero at buoyancy 1, so the avatar leaves the platform with no ground hold
//! and no stick-to-floor and holds its height across the air, and half of
//! gravity at 0.5, so it falls at half. `avatar-fly-buoyancy.txt` is the
//! harness's fly scenario with an attachment's buoyancy on the actor: the
//! flying branch (4148-4164) reads no `gz`, the late gravity needs a `falling`
//! the flying branch never sets, and `stick` short-circuits on `Flying`, so
//! that run and the same scenario with no buoyancy answer the same bits.
//! `SetCharacterBuoyancy` (4428) is the writer the scale needs, and
//! `set_character_buoyancy` is this port's. The hover spring keeps no writer
//! here (below), so the pin's `!hovering` terms are inert in this port and the
//! scale cannot reach a hovering avatar.
//!
//! Q146 (P3.13c) adds four more. `avatar-fly-up.txt` and
//! `avatar-fly-down.txt` are the harness's straight-up and straight-down
//! flights at the fly request: `JoltCharacter.DesiredVelocity`
//! (`JoltCharacter.cs` 254-265) scales the whole intent by the fly factor and
//! the downward part by the fly-down factor, the flying branch (4148-4164)
//! reads no gravity, and the runs report Second Life's 16.00 and 22.87 m/s
//! with no horizontal leak (`AvatarSpeedTests.cs` 63-68).
//! `avatar-fly-to-walk.txt` is the fly scenario with ScenePresence's fly-off
//! mid-run (`ScenePresence.cs` 2917-2921): `Flying` goes false and the walk
//! request takes over at the first input at or after 1 s, the recording
//! carries the beat as `walk_at`, and the avatar falls to the course and
//! walks. `avatar-mass.txt` is a backend-direct probe of the controller mass
//! switch (4256-4262): while the avatar flies the controller carries
//! `FlyingCharacterMass` (4379, 0.001 kg) so it presses nothing it touches
//! with its weight, and the record's own `Mass` — the real avatar mass the
//! strike spends (`Strike` 3426, reached from `StrikeAvatarInTheWay` 3693;
//! the strike path 3630-3645 is a later row's) — stays untouched by every
//! step.
//!
//! Q148 (P3.14b) adds the step-up gate's sweep and six more recordings.
//! `LooseObjectInStep` (3255-3281) is ported as `loose_object_in_step`, over
//! an `OverlapBox` query (4776-4799) of its own: the box's own convex
//! radius, no wake margin, Jolt's default collide settings (4734-4745), the
//! Dynamic filter, and the eight-body cap in first-hit order
//! (`CollectUniqueBodies` 4894-4912). The step reads it at 4246, and
//! `the_step_turns_the_step_up_off_for_a_loose_box` closes the wiring: a
//! dynamic box in the feet path hands the controller zero step-up and a
//! static box in the same place the descriptor's step height.
//! `avatar-platform.txt` and `avatar-platform-drop.txt` are the harness's
//! own platform scenarios: the avatar stands on the fixed 4 x 4 x 0.5 m box
//! whose top is 3 m above the course at (170, 60), and a second arrives 3 m
//! above that box, falls and lands on it — the same `StepCharacter` path with
//! a prim as the ground. `avatar-stand-15.txt` and `avatar-stand-60.txt` run
//! the harness's stand at 15 and 60 degrees: inside the descriptor's
//! MaxSlopeAngle (50 degrees) the ground hold answers and the avatar neither
//! creeps nor moves; outside it the ground state is OnSteepGround, gravity
//! resumes (4205) and collide-and-slide sends it down the face to the flat,
//! where the step's zeroed horizontal intent and the hold stop it.
//! `avatar-stairs.txt` is the oracle's own staircase — three fixed boxes, two
//! 0.3 m risers inside the StepHeight (0.45) and a wall whose 0.6 m riser is
//! over it: the avatar steps up the two treads and is stopped at the wall's
//! face, asked velocity still the walk and reported velocity gone.
//! `avatar-loose-gate.txt` is a backend-direct probe of the pin's private
//! method itself, reflected and asked at ten cases over a settled character:
//! the dynamic box in the feet path is the one true verdict, and each of the
//! nine false ones removes a term — the ground state, the Dynamic filter, the
//! reach, the lateral and vertical extents, the swept floor's lift, the speed
//! floor, the record's motion, the Flying flag. The recording's case lines
//! compare against the port's own gate read-out, `read_character_step_up_gate`,
//! so a term wrong in the port answers where the pin answers, and the
//! trajectory half of "the avatar does not step up onto the loose object" —
//! the box being pushed and moved out of the capsule — is the contact row's
//! mechanism (P3.14c, Q149).
//!
//! Q149 (P3.14c) landed the contact, strike, carry and push paths, and with
//! them the four cases the row closes on, three of them by recording:
//!   - `NoteCharacterBodyContact`'s note half (3223-3250) and the listener
//!     `WireCharacter` (3143-3166) registers: every contact the controller's
//!     update reports is noted with its body, sub-shape, point, normal, phase
//!     and whether the body is loose, and a loose one writes the controller's
//!     contact settings — `CanPushCharacter` from the phase, `StruckBy` and
//!     `Placed` (3245), and `CanReceiveImpulses` false. The notes are the same
//!     list `FinishCharacterContacts` (3340-3413) then deals with, with
//!     `WakeWhatNoLongerRests` (3300-3311), `MoveOutOfCapsule` (3283-3296) and
//!     `PointVelocity` (3314-3318) as its helpers.
//!   - the arrival carry: `SetCharacterCarry` (3989-3997), the two
//!     `StepCharacter` reads of it on the ground (4213-4214) and in flight
//!     (4153-4159), `RelaxArrivalCarry` (4008-4021) and `CarriedVelocity`
//!     (4352-4369), whose `CarriedSpeedSlack` (4346) is the clamp on a move the
//!     carry outlives. Its pin-side writer is the arrival momentum,
//!     `JoltCharacter.SetMomentum` (`JoltCharacter.cs` 378-388, the call at
//!     387).
//!   - the push: `AddCharacterImpulse` (3968-3987), which scales by the
//!     largest component so a force past a float cannot overflow, spends
//!     `min(size, PushAllowance)` and normalises the direction, and `FadePush`
//!     (4508-4522), which takes back what the move blocked. `ApplyPushes`
//!     (4031-4062) was already ported and `apply_pushes_matches_the_recording`
//!     already closed its arithmetic against `avatar-pushes.txt` under three
//!     caps; what was missing was its writer, and `avatar-push-up.txt` and
//!     `avatar-push-flood.txt` are the harness's own two push scenarios.
//!   - the strike: `StrikeAvatarsInTheWay` (3630-3646),
//!     `StrikeAvatarInTheWay` (3652-3696), `SomethingNearer` (3700-3715),
//!     `Strikes` (3418) and `Strike` (3424-3446), run from `RegionScene::update`
//!     after the characters' own steps and before the system's update, as the
//!     pin runs them at 5156.
//!   - `SetCharacterWantsContactEvents` (3810-3818), the gate the pin's Persist
//!     half reads, and `drain_characters`, the caller `KeepInRegion` never had:
//!     `JoltCharacter.ApplyCharacterState` (187) clamps the avatar 0.01 m inside
//!     the region (221-234) and writes a clamped pose back through
//!     `SetCharacterTransform` (3795-3807), which also sets `Placed`. D188 left
//!     that caller to this row and `avatar-run-mod-4.txt` is the channel that
//!     reaches the edge.
//!
//! Q814 (P3.14c2) lands the producer this paragraph used to name as missing:
//! `PushCharacterBodyContact` (3195-3216) from both `OnContactRemoved`'s `End`
//! (3152-3153) and `FinishCharacterContacts`'s per-note call (3410),
//! `PushCharacterCharacterContact` (3718-3739), and the `_charVsChar`
//! registration (1054, 3157-3161) with the resize re-wire (3927-3931). The
//! scene's ring carries the avatar side now — `SceneContactPhase::End`, and the
//! four user-data fields `JoltScene.cs` 3351-3362 reads to tell an avatar from a
//! body and one avatar from another — and `scene_contacts()` delivers them.
//! P3.15e (Q153e) is the row that reads them: the heartbeat's `ReportStep`
//! dispatch hands the drained ring to `ActorSets::dispatch` and the collision
//! plane each avatar's set names rides back with the character states
//! (`dispatch_collisions`). The script collision events are still a later
//! row; the feet the animator reads come from `ApplyCharacterState`'s
//! `IsSupported` and not from a report here.
//!
//! What is still left to its own row, and why it is inert here:
//!   - `SweepCharacterAgainstSensors` (the sensor rows): the scene holds no
//!     sensor.
//!   - the hover spring and the constant force (`SetCharacterHover`,
//!     `SetCharacterConstantForce`, `AdvanceForceCarry`, `CapLength`,
//!     `FinishForceCarry`): `HoverAt` and `ForceAcceleration` have no writer
//!     here, so `hovering` and `forced` are always false.
//!
//! The listener's registration does not perturb a recording that never meets a
//! loose body, and that is measured rather than argued: every avatar channel
//! below was recorded and replayed before the listener existed, and every one
//! of them still closes bit for bit after it. The reason is the gate's own
//! shape — `loose` is false for terrain and for anything the avatar stands on
//! (3231-3233), so a non-loose contact writes no setting and leaves Jolt's
//! defaults alone. A loose body is the case that does write them, and no
//! recording yet places one an avatar meets.

use super::{
    INVALID_BODY, JOLT_COLLISION_TOLERANCE, JOLT_PENETRATION_TOLERANCE, LAYER_AVATAR,
    LAYER_DYNAMIC, LAYER_QUERY, MAX_LINEAR_SPEED, NativeError, QUERY_AVATAR, QUERY_DYNAMIC,
    QUERY_STATIC, QUERY_TERRAIN, RegionScene, SWEEP_HIT_CAP, convex_radius, identity_quat,
    native_vec, open_query_filter, quarter_turn_x, system_lock, zero_vec,
};
use crate::character::{
    ConstantForce, HoverRequest, MarkerDesc, at_least, hover_height_at, lesser,
};
use oxijolt_sys::*;
use std::os::raw::c_void;
use std::sync::Once;
use std::sync::atomic::AtomicU32;

/// `PushStrengthBaseNewtons` (714): the descriptor's push strength scales to
/// the controller's `MaxStrength` by it.
pub(crate) const PUSH_STRENGTH_BASE_NEWTONS: f32 = 100.0;

/// `PlacedSetOutSlack` (4323): how much further than its velocity takes it (m)
/// a placed avatar may move before the move counts as a set-out.
const PLACED_SET_OUT_SLACK: f32 = 0.01;

/// `SetOutClearance` (4326): how far (m) past Jolt's character padding a set
/// out avatar is left from what it was set out of.
const SET_OUT_CLEARANCE: f32 = 0.01;

/// `FlyingCharacterMass` (4379, read at 4260): the mass (kg) the controller
/// carries while the avatar flies, so it presses nothing it touches with its
/// weight.
const FLYING_CHARACTER_MASS: f32 = 0.001;

/// `CharacterShapeMaxPenetrationDepth` (3862): `float.MaxValue`.
/// `CharacterVirtual::SetShape` draws on the joltc TempAllocator only to test
/// the new shape for penetration, and it does that only below this depth
/// (CharacterVirtual.cpp:1550 at v5.6.0); at it the shape is exchanged and no
/// allocator is touched. Every swap in this port goes through
/// [`RegionScene::set_character_shape`] at this one value, as the pin's does
/// through `SetShapeWithoutScratch` (3864-3865).
const CHARACTER_SHAPE_MAX_PENETRATION_DEPTH: f32 = f32::MAX;

/// `MinQuaternionLengthSq` (2037): an orientation below this length squared
/// is unusable.
const MIN_QUATERNION_LENGTH_SQ: f32 = 1e-8;

/// `StrikeSpeed` (3322): a loose object coming at the avatar faster than this
/// (m/s) strikes it; slower, it is only touching, which the avatar may be
/// pushing. A resting object's own jitter is far below it.
const STRIKE_SPEED: f32 = 0.1;

/// `CharacterFeetNormalZ` (3326): a character contact whose normal — from the
/// avatar into what it touches — points down by more than this is under its
/// feet. `0.5` is the cosine of a 60 degree face, the module's
/// `AvatarFeetNormalZ` (`collision.rs`'s `AVATAR_FEET_NORMAL_Z` reads the same
/// constant off `JoltScene.cs` 3424).
const CHARACTER_FEET_NORMAL_Z: f32 = 0.5;

/// `ArrivalCarryFadeSeconds` (4004): how fast (s) the velocity an avatar
/// arrived with gives way, on the ground, to the velocity its controls ask
/// for. Short: an avatar that lands from a jump with its key let go stops
/// within a step.
const ARRIVAL_CARRY_FADE_SECONDS: f32 = 0.1;

/// `PushFadeOnGroundSeconds` (4023) and `PushFadeFlyingSeconds` (4024): how
/// fast an avatar's push speed fades, on ground it can walk on and flying. In
/// the air it keeps it.
const PUSH_FADE_ON_GROUND_SECONDS: f32 = 0.25;
const PUSH_FADE_FLYING_SECONDS: f32 = 1.0;

/// `MinHoverTau` (4383): the smallest tau a hover acts on, two physics frames
/// (2/45 s). `HoverVelocity`'s spring reads the larger of the stored tau and
/// this (4407), so a smaller tau acts as this one, as on a prim.
const MIN_HOVER_TAU: f32 = 2.0 / 45.0;

/// `MaxHoverSpeed` (4386): the most vertical speed (m/s) a hover gives an
/// avatar, ubODE's limit. `HoverVelocity` caps it and drops the spring's carry
/// when it does (4420-4424).
const MAX_HOVER_SPEED: f32 = 50.0;

/// `CarriedSpeedSlack` (4346): how much faster (m/s) than the bodies that
/// pushed it carry it an avatar may move before the rest counts as set out.
const CARRIED_SPEED_SLACK: f32 = 0.01;

/// `MoveOutOfCapsule` (3289): the extra metres past the capsule radius and
/// Jolt's character padding a body is left from, so an avatar that starts its
/// move within its padding of a body is not held by it.
const MOVE_OUT_EXTRA_CLEARANCE: f32 = 0.005;

/// `MoveOutOfCapsule`'s no-move threshold (3291): a move below this length
/// squared moves nothing.
const MOVE_OUT_MIN_LENGTH_SQ: f32 = 1e-8;

/// `RelaxArrivalCarry`'s settled threshold (4013): a carry within this length
/// squared of the intent is the intent, and the carry is cleared.
const CARRY_SETTLED_LENGTH_SQ: f32 = 1e-4;

/// `FadePush`'s settled threshold (4521) and `FinishForceCarry`'s: a push
/// below this length squared is none, and the avatar is as one never pushed.
const PUSH_SETTLED_LENGTH_SQ: f32 = 1e-6;

/// `letSleep`'s standing-still bound (3381): an avatar whose velocity squared
/// is below this came to rest on what it holds up.
const RESTING_SPEED_SQ: f32 = 0.0025;

/// `SomethingNearer`'s and `StrikeAvatarInTheWay`'s degenerate-normal bound
/// (3676, 3712): a penetration axis below this length is no direction.
const AXIS_MIN_LENGTH: f32 = 1e-6;

/// `loose_object_in_step`'s and `FinishCharacterContacts`'s level-length
/// floor (3259, 3388): a level component below this is no direction.
const LEVEL_MIN_LENGTH: f32 = 1e-3;

/// `AvatarContacts` — the contacts one character's update may note, the
/// `physics.avatar-contacts` bound. Jolt collects at most
/// `CharacterVirtual::mMaxNumHits` of them and its default is 256
/// (`vendor/JoltPhysics/Jolt/Physics/Character/CharacterVirtual.h` 53), which
/// the pin never changes (`MakeCharacterSettings` 3172-3187 sets no
/// `MaxNumHits`), so this is the pin's own count and not a tighter Ferroan
/// one. A note past the cap is dropped and counted: the step-up gate's sweep
/// and the strike path both read the list, and a dropped note leaves the
/// avatar standing on what it dropped, as `LooseObjectInStep`'s own eight-body
/// cap does.
const AVATAR_CONTACT_CAP: usize = 256;

/// Q814 (P3.14c2) — the contact reports one character may queue in one step,
/// the `physics.avatar-contact-reports` bound.
///
/// A standing avatar re-reports its floor every step, which is the pin's own
/// comment at 3130-3131 and what the Persist gate exists to suppress, so the
/// per-step count is the bound this row adds. The pin caps nothing per avatar
/// and leaves the whole scene to its ring (`MaxContactConstraints * 2`,
/// reported as `physics.contacts`), so this is tighter than the pin on purpose
/// and the difference is recorded in `docs/found/Q814.md`.
///
/// The value is [`AVATAR_CONTACT_CAP`], Jolt's own `CharacterVirtual::
/// mMaxNumHits` default, for the same reason it is that value: one noted
/// contact makes one report from `FinishCharacterContacts` (3410), the same
/// contact can make an `End` from `OnContactRemoved` (3152-3153), and an
/// avatar-vs-avatar contact makes one of its own (3718-3739), so the note cap
/// is the count Jolt itself puts under one character update and the bound is
/// not tighter than what the engine hands the listener.
///
/// **What is dropped first is the report that arrives past the cap**, in
/// arrival order within the step. The `End`s and the avatar-vs-avatar reports
/// of an update that met its note cap go first, then the tail of
/// `FinishCharacterContacts`'s own per-note reports, which is the last source
/// to run. A dropped report is a collision event that step does not raise, and
/// the loss is one step of a prim's event set rather than a stuck collision:
/// the reader keeps a contact that is missing only because neither body is
/// awake (`JoltScene.cs` 3365-3369), and a contact the engine stopped
/// reporting ends there for everyone. Every drop is counted and leaves a
/// readout through `physics.avatar-contact-reports`, at the step's end, beside
/// the note cap's own.
const AVATAR_REPORT_CAP: usize = AVATAR_CONTACT_CAP;

/// `StrikeAvatarInTheWay`'s own cast bound. The pin asks
/// `CollisionCollectorType.ClosestHit` (3669-3670), returns on an empty list
/// and reads exactly `_avatarCastHits[0]` (3671-3673), so one hit is all it
/// ever reads and a second is counted, not kept. The way cast beside it asks
/// `AllHit` (3703-3704) and keeps [`SWEEP_HIT_CAP`]. Both casts report a hit
/// past their cap through `physics.avatar-strike-cast-hits`, once each, the
/// way the sensor sweep reports its own — that id is the sweep of fast bodies
/// and names `native.rs`, so this pass reports under its own.
const STRIKE_CAST_CAP: usize = 1;

/// When a contact of the character's own update was noted. The pin's
/// `ContactPhase` (`IPhysicsBackend.cs`), the same three `collision.rs`'s
/// report carries.
pub(crate) use crate::collision::ContactPhase;

/// `CharacterBodyContact` (5592): one contact of the character's own update
/// with a body, noted by the listener for `FinishCharacterContacts`. The
/// normal points from the avatar into what it touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CharacterBodyContact {
    /// `BodyJoltId`: the touched body's Jolt id.
    pub body_jolt_id: u32,
    /// `SubShape`: the sub-shape of that body.
    pub sub_shape: u32,
    /// `Point`: the contact point in world space.
    pub point: [f32; 3],
    /// `Normal`: from the avatar into the body.
    pub normal: [f32; 3],
    /// `Phase`.
    pub phase: ContactPhase,
    /// `Loose`: a body the simulation moves, other than what the avatar
    /// stands on (`NoteCharacterBodyContact` 3228-3234).
    pub loose: bool,
}

/// The contact half of one character's record, in the raw-allocated block
/// whose address the character contact listener's user data carries.
///
/// This is `JoltCharacterRecord`'s contact state (`Contacts`, `StruckBy` and
/// `Placed`, 5530-5589) kept apart from [`CharacterEntry`] because the
/// listener writes it from inside `JPH_CharacterVirtual_ExtendedUpdate`, on
/// the thread that called it, while the scene is mutably borrowed by
/// `step_character`. A separate allocation at a fixed address is the same
/// rule [`StepHub`] follows (`native.rs` 14667): the pointer joltc holds comes
/// from the allocation, never from a reborrow, so the callback's `&mut` cannot
/// invalidate anything the scene holds.
///
/// `Resting` is not here: `WakeWhatNoLongerRests` and the let-sleep add run
/// inside `FinishCharacterContacts`, outside the callback, and stay on the
/// entry.
pub(crate) struct CharacterSlot {
    /// The scene's no-lock body interface, copied at create: the callback's
    /// motion-type and object-layer reads (`NoteCharacterBodyContact` 3232).
    /// The locking one would wait on a step that holds it, as `StepHub`'s copy
    /// exists for the same reason.
    bodies: *mut JPH_BodyInterface,
    /// The listener registered on this character's controller, or null when
    /// none is. Destroyed by `remove_character` and by the scene's `Drop`,
    /// before the slot itself is freed.
    pub(crate) listener: *mut JPH_CharacterContactListener,
    /// `rec.Placed`: an avatar the caller has just put in place is set out of
    /// a loose object in that same update (3243).
    placed: bool,
    /// `rec.StruckBy` (3343): the bodies that struck this avatar, read by
    /// this update's contacts and written by the strikes from here on, for
    /// the next update's contacts. The body table bounds it and the note cap
    /// does not: the way pass writes one id per swept active body, which
    /// `strike`'s own SAFETY comment counts.
    struck_by: Vec<u32>,
    /// `rec.Contacts` (4236): this update's noted contacts, cleared before
    /// the move and emptied by `FinishCharacterContacts`.
    contacts: Vec<CharacterBodyContact>,
    /// Notes dropped at [`AVATAR_CONTACT_CAP`] since the last drain, reported
    /// through `physics.avatar-contacts`. The pin's list does not cap.
    contact_drops: u64,
    /// The scene's contact law, copied at create: where the three character
    /// reports go (`PushCharacterBodyContact` 3195-3216 and
    /// `PushCharacterCharacterContact` 3718-3739 push into the ring through
    /// it) and where the touched body's `WantsContactEvents` is read for the
    /// Persist gate (3198). The ring mutex is the only shared state the
    /// callbacks take, as [`super::ContactLaw::push_report`] records, so the
    /// pointer is a copy of an address and not a borrow of the scene: the
    /// scene is mutably borrowed by `step_character` while this callback runs.
    /// Boxed once by `RegionScene::new` and never moved, so the address holds
    /// for the scene's life.
    law: *const super::ContactLaw,
    /// `rec.WantsContactEvents` (3069): the avatar's own half of the Persist
    /// gate at 3198-3200. It lives here and not on [`CharacterEntry`] because
    /// the callback that reads it cannot reach the entry, and one writer per
    /// flag is the rule `CharacterSlot`'s own doc states for `Placed`:
    /// `add_character` writes it from the descriptor and
    /// `set_character_wants_contact_events` (3810-3818) is its only other
    /// writer, to both at once.
    wants: bool,
    /// `rec.StepVelocity`: the velocity this character's step asked for, which
    /// `PushCharacterCharacterContact` (3724) subtracts from the other
    /// controller's live velocity to get the report's relative speed. The step
    /// writes it beside the entry's own copy, as it writes `Placed`'s; the
    /// callback cannot reach the entry, and the avatar-vs-avatar report is
    /// raised from inside the extended update, before the step has returned.
    step_velocity: [f32; 3],
    /// Reports this character has queued in the step now running, against
    /// [`AVATAR_REPORT_CAP`]. `step_character` zeroes it before the extended
    /// update, so the bound is per step and per avatar, as the row's brief
    /// asks; the ring's own cap is the scene-wide backstop beside it.
    queued: u32,
    /// Reports dropped at [`AVATAR_REPORT_CAP`] in the step now running,
    /// reported through `physics.avatar-contact-reports` by
    /// [`report_step_report_drops`], which `finish_character_contacts` calls
    /// after its per-note report loop and not before it. Unlike [`Self::queued`],
    /// which `step_character` resets, nothing else clears this: a drop is
    /// reported once. The read covers the step's first two sources and not its
    /// third — the post-loop `RefreshContacts` pass, which waits a step.
    report_drops: u64,
}

impl CharacterSlot {
    /// Whether `body` is a loose object on the terms `NoteCharacterBodyContact`
    /// (3228-3234) gives: dynamic in motion and on the Dynamic layer, its
    /// contact normal not pointing down past the feet threshold, and not the
    /// ground the avatar is standing on.
    ///
    /// # Safety
    /// `bodies` is the scene's no-lock body interface, alive until the scene
    /// drops it. The callback runs on the thread inside `ExtendedUpdate`, so
    /// no create or destroy runs during the reads.
    unsafe fn is_loose(&self, bodies: *mut JPH_BodyInterface, body: u32, normal_z: f32) -> bool {
        if body == INVALID_BODY {
            return false;
        }
        // SAFETY: as above; the call reads one body's motion type.
        let motion = unsafe { JPH_BodyInterface_GetMotionType(bodies, body) };
        // SAFETY: as above; the call reads one body's object layer.
        let layer = unsafe { JPH_BodyInterface_GetObjectLayer(bodies, body) };
        motion == JPH_MotionType_Dynamic
            && layer == LAYER_DYNAMIC
            && normal_z >= -CHARACTER_FEET_NORMAL_Z
    }
}

/// The process's one character-contact-procs table (Q149, P3.14c; the five
/// character reports are Q814, P3.14c2).
///
/// joltc keeps one table for the process, as it does for the body contact
/// listener (`native.rs` 12656), so every character listener in the crate
/// calls the same procs and each carries its own [`CharacterSlot`].
///
/// Five of the pin's eleven slots are set, exactly the five `WireCharacter`
/// (3143-3166) subscribes to:
///   - `OnContactAdded` and `OnContactPersisted` (3150-3151) note the contact
///     for `FinishCharacterContacts` and write the loose body's push terms
///     (`NoteCharacterBodyContact` 3223-3250).
///   - `OnContactRemoved` (3152-3153) pushes an `End` report through
///     `PushCharacterBodyContact` (3195-3216), from inside the callback.
///   - `OnCharacterContactAdded` and `OnCharacterContactPersisted`
///     (3162-3165) push the avatar-vs-avatar report through
///     `PushCharacterCharacterContact` (3718-3739), which needs the
///     `_charVsChar` registration at 3157-3161 to fire at all.
///
/// The other six stay empty because the pin subscribes to none of them:
/// `OnAdjustBodyVelocity`, `OnContactValidate`, `OnCharacterContactValidate`,
/// `OnCharacterContactRemoved`, `OnContactSolve` and
/// `OnCharacterContactSolve`. `WireCharacter` is the pin's only writer of a
/// character listener, so an empty slot here is the pin's own null, and a
/// validation slot left empty is what makes joltc accept every contact without
/// converting the collide result, as `CONTACT_PROCS`'s own doc records for the
/// body listener.
static CHARACTER_CONTACT_PROCS: JPH_CharacterContactListener_Procs =
    JPH_CharacterContactListener_Procs {
        OnAdjustBodyVelocity: None,
        OnContactValidate: None,
        OnCharacterContactValidate: None,
        OnContactAdded: Some(on_character_contact_added),
        OnContactPersisted: Some(on_character_contact_persisted),
        OnContactRemoved: Some(on_character_contact_removed),
        OnCharacterContactAdded: Some(on_character_vs_character_contact_added),
        OnCharacterContactPersisted: Some(on_character_vs_character_contact_persisted),
        OnCharacterContactRemoved: None,
        OnContactSolve: None,
        OnCharacterContactSolve: None,
    };

/// Installs [`CHARACTER_CONTACT_PROCS`] once and creates the listener whose
/// user data is `slot`. A null return is joltc's allocation failure.
///
/// # Safety
/// `JPH_Init` has succeeded and the system exists. `slot` is boxed by the
/// caller at that address and stays there until the listener is destroyed and
/// the slot freed, in that order. The caller owns the returned listener.
unsafe fn new_character_contact_listener(
    slot: &mut CharacterSlot,
) -> *mut JPH_CharacterContactListener {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        // SAFETY:
        // Ownership: `CHARACTER_CONTACT_PROCS` is a process static; joltc keeps
        // its address in the listener's procs table.
        // Lifetime: the static lives for the process, longer than any listener.
        // Threading: `Once` runs this on one thread, before the first character
        // listener exists, so no `ExtendedUpdate` reads the table while it is
        // written. No other code in the crate calls
        // `JPH_CharacterContactListener_SetProcs`.
        // Bounds: eleven slots; three are set, eight are empty as above.
        unsafe { JPH_CharacterContactListener_SetProcs(&CHARACTER_CONTACT_PROCS) }
    });
    let user = (slot as *mut CharacterSlot).cast::<c_void>();
    // SAFETY: as the function's own; joltc keeps the address for the listener's
    // life and hands it back unchanged on every call.
    unsafe { JPH_CharacterContactListener_Create(user) }
}

/// A contact the character's own update began this step.
///
/// # Safety
/// joltc's arguments for this listener, live for this call: `user` is the
/// user data of a listener made by [`new_character_contact_listener`],
/// `character` the controller the listener is on, `contact` the contact Jolt
/// collected, `settings` the per-contact settings it writes back.
unsafe extern "C" fn on_character_contact_added(
    user: *mut c_void,
    character: *const JPH_CharacterVirtual,
    contact: *const JPH_CharacterContact,
    settings: *mut JPH_CharacterContactSettings,
) {
    // SAFETY: as this function's own; the phase is the one the pin's
    // subscription at 3150 names.
    unsafe { note_character_contact(user, character, contact, settings, ContactPhase::Begin) }
}

/// A contact the character's own update was already carrying.
///
/// # Safety
/// As for [`on_character_contact_added`].
unsafe extern "C" fn on_character_contact_persisted(
    user: *mut c_void,
    character: *const JPH_CharacterVirtual,
    contact: *const JPH_CharacterContact,
    settings: *mut JPH_CharacterContactSettings,
) {
    // SAFETY: as above; the phase is the one the pin's subscription at 3152
    // names.
    unsafe { note_character_contact(user, character, contact, settings, ContactPhase::Persist) }
}

/// `NoteCharacterBodyContact` (3223-3250): decide whether what the avatar
/// touched is a loose object, hand Jolt the push terms for it, and note the
/// contact for `FinishCharacterContacts`.
///
/// # Safety
/// As for [`on_character_contact_added`]. `character` must be the controller
/// this slot's listener is registered on.
unsafe fn note_character_contact(
    user: *mut c_void,
    character: *const JPH_CharacterVirtual,
    contact: *const JPH_CharacterContact,
    settings: *mut JPH_CharacterContactSettings,
    phase: ContactPhase,
) {
    if user.is_null() || character.is_null() || contact.is_null() || settings.is_null() {
        return;
    }
    // SAFETY:
    // Ownership: `user` is the address of this scene's boxed slot; the
    // listener that carries it was created from that same address and is
    // destroyed before the slot is freed.
    // Lifetime: the slot outlives the call — the controller it is registered
    // on is alive until `remove_character` or `Drop`, and this callback only
    // runs from that controller's `ExtendedUpdate`.
    // Threading: the callback runs on the thread that called
    // `JPH_CharacterVirtual_ExtendedUpdate`, the physics thread, under
    // `system_lock`; no step, create or destroy runs during it.
    // Bounds: `contacts` is capped at [`AVATAR_CONTACT_CAP`] and a note past
    // it drops and counts. `struck_by` is not capped here and does not need
    // one: each id is added once (the `contains` above), the list is cleared
    // every update, and a strike names a body that touches the avatar or would
    // cross it within this one — the way pass casts from a body that has
    // touched nothing yet (3652-3696), so the note cap does not bound the list
    // — which leaves the bodies that can strike as the scene's own, the table
    // `physics.scene-bodies` bounds and reports. The pin's `StruckBy` is a
    // `HashSet<uint>` with no cap either (5582); this is a `Vec`, so the scan
    // is over that same bound.
    let slot = &mut *user.cast::<CharacterSlot>();
    // SAFETY:
    // Ownership: the getters take no ownership and copy one value out each.
    // Lifetime: `character` is live for this call.
    // Threading: as above.
    // Bounds: one controller of this scene.
    let ground = unsafe { JPH_CharacterBase_GetGroundBodyId(base(character.cast_mut())) };
    // SAFETY: as the read above. The same controller of this scene, live for
    // this call, one value copied out of it, no ownership taken, and this
    // thread holds `system_lock`, so no step runs against it.
    let ground_state = unsafe { JPH_CharacterBase_GetGroundState(base(character.cast_mut())) };
    let point = [
        (*contact).position.x,
        (*contact).position.y,
        (*contact).position.z,
    ];
    // Jolt 5.6 hands the listener `mContactNormal` pointing toward the
    // character; v5.4 passed `-inContact.mContactNormal` (APIChanges.md,
    // 20260506, over `WireCharacter` 3145-3147). The module's normal, from the
    // avatar into what it touches, is the negation.
    let normal = [
        -(*contact).contactNormal.x,
        -(*contact).contactNormal.y,
        -(*contact).contactNormal.z,
    ];
    let body = (*contact).bodyB;
    let sub_shape = (*contact).subShapeIDB;
    // SAFETY: as above; the two reads go through the scene's no-lock body
    // interface, which the slot copied at create.
    let loose = unsafe { slot.is_loose(slot.bodies, body, normal[2]) }
        // What the avatar last stood on is never loose, at any edge it
        // touches: it rides that ground, so pushing it as well would feed back
        // into the avatar's own speed (3229-3231).
        && !(ground == body && ground_state == JPH_GroundState_OnGround);
    if loose {
        // Jolt moves the avatar out of the way of a body at the body's own
        // speed. Not on first touch, before `FinishCharacterContacts` has
        // slowed the body to the speed the avatar takes from it, unless the
        // body has already struck the avatar and been slowed so, giving it a
        // push (Strike): denied, Jolt's character held the avatar where it was,
        // the push was lost as blocked, and a fast body struck before this
        // update went on into the avatar and out past it. Never for an object
        // on top of the avatar: with the ground below, Jolt's character took
        // the two for opposing walls and could not move at all (3236-3241).
        // SAFETY: `settings` is joltc's for this call; both fields are the two
        // bytes of `JPH_CharacterContactSettings`.
        unsafe {
            (*settings).canPushCharacter =
                (phase != ContactPhase::Begin || slot.struck_by.contains(&body) || slot.placed)
                    && normal[2] <= CHARACTER_FEET_NORMAL_Z;
            (*settings).canReceiveImpulses = false;
        }
    }
    // A contact that is not loose leaves the settings alone: the `if (loose)`
    // block at 3247 is the pin's only writer, so Jolt's own defaults stand and
    // the avatar stands on what it touched.
    if slot.contacts.len() >= AVATAR_CONTACT_CAP {
        slot.contact_drops = slot.contact_drops.saturating_add(1);
        return;
    }
    slot.contacts.push(CharacterBodyContact {
        body_jolt_id: body,
        sub_shape,
        point,
        normal,
        phase,
        loose,
    });
}

/// `WireCharacter`'s `OnContactRemoved` (3152-3153): a contact this character's
/// update was carrying has ended, so push the `End` report. The pin passes
/// `default` for the point and the normal and takes `relativeSpeed`'s `0f`
/// default, and the Persist gate at 3198-3200 does not reach an `End`.
///
/// # Safety
/// joltc's arguments for this listener, live for this call: `user` is the user
/// data of a listener made by [`new_character_contact_listener`], `character`
/// the controller the listener is registered on, and the two ids the contact
/// Jolt dropped.
unsafe extern "C" fn on_character_contact_removed(
    user: *mut c_void,
    character: *const JPH_CharacterVirtual,
    body: JPH_BodyID,
    sub_shape: JPH_SubShapeID,
) {
    if user.is_null() || character.is_null() {
        return;
    }
    // SAFETY:
    // Ownership: `user` is the address of this scene's boxed slot; the listener
    // that carries it was created from that same address and is destroyed
    // before the slot is freed.
    // Lifetime: the slot outlives the call — the controller it is registered
    // on is alive until `remove_character` or `Drop`, and this callback only
    // runs from that controller's `ExtendedUpdate`.
    // Threading: the callback runs on the thread that called
    // `JPH_CharacterVirtual_ExtendedUpdate`, the physics thread, under
    // `system_lock`, so no step, create or destroy runs during it. This is the
    // case the row's brief singles out — a character removed or resized while a
    // callback runs — and both are answered by that same ordering: the slot is
    // freed only by `remove_character` and by `Drop`, which run on this thread
    // outside any `ExtendedUpdate`, so no callback can be inside one when the
    // slot goes; and `replace_character_for_support_radius` keeps the slot,
    // takes the old controller out of the avatar-vs-avatar registry, destroys
    // it and re-attaches this listener to the replacement, so a resize cannot
    // leave `user` pointing at a controller being destroyed nor a registry
    // holding one.
    // Bounds: one slot, of at most `REGION_MAX_CHARACTERS` characters; the
    // report it queues is counted against [`AVATAR_REPORT_CAP`].
    let slot = unsafe { &mut *user.cast::<CharacterSlot>() };
    // SAFETY:
    // Ownership: the read copies one 64-bit value out and takes no ownership.
    // Lifetime: `character` is live for this call.
    // Threading: as above; this thread holds `system_lock`.
    // Bounds: one controller.
    let user_data =
        u32::try_from(unsafe { JPH_CharacterVirtual_GetUserData(character.cast_mut()) })
            .unwrap_or(0);
    // SAFETY: as this function's own; `slot.law` is the scene's boxed law and
    // the phase is the one the pin's subscription at 3152-3153 names.
    unsafe {
        push_character_body_contact(
            slot,
            body,
            sub_shape,
            user_data,
            CharacterReportGeometry::NONE,
            ContactPhase::End,
        );
    }
}

/// `WireCharacter`'s `OnCharacterContactAdded` (3162-3163).
///
/// # Safety
/// joltc's arguments for this listener, live for this call, as for
/// [`on_character_contact_removed`]; the settings pointer is one Jolt writes
/// back and this report does not read.
unsafe extern "C" fn on_character_vs_character_contact_added(
    user: *mut c_void,
    character: *const JPH_CharacterVirtual,
    contact: *const JPH_CharacterContact,
    _settings: *mut JPH_CharacterContactSettings,
) {
    // SAFETY: as this function's own; the phase is the one the pin's
    // subscription at 3162 names.
    unsafe { push_character_character_contact(user, character, contact, ContactPhase::Begin) }
}

/// `WireCharacter`'s `OnCharacterContactPersisted` (3164-3165).
///
/// # Safety
/// As for [`on_character_vs_character_contact_added`].
unsafe extern "C" fn on_character_vs_character_contact_persisted(
    user: *mut c_void,
    character: *const JPH_CharacterVirtual,
    contact: *const JPH_CharacterContact,
    _settings: *mut JPH_CharacterContactSettings,
) {
    // SAFETY: as above; the phase is the one the pin's subscription at 3164
    // names.
    unsafe { push_character_character_contact(user, character, contact, ContactPhase::Persist) }
}

/// The ring's phase byte for a [`ContactPhase`]. `PHASE_END` is the byte the
/// body listener already writes, so one ring carries one encoding.
fn phase_byte(phase: ContactPhase) -> u8 {
    match phase {
        ContactPhase::Begin => super::PHASE_BEGIN,
        ContactPhase::Persist => super::PHASE_PERSIST,
        ContactPhase::End => super::PHASE_END,
    }
}

/// Queue one character report in the scene's ring, against
/// [`AVATAR_REPORT_CAP`]. A report past the cap is counted and not held, as
/// the ring's own `Push` counts one past [`super::CONTACT_RING_CAP`]: the
/// per-avatar bound is the tighter of the two for one avatar, and the ring's is
/// the scene-wide backstop. [`AVATAR_REPORT_CAP`] records what is dropped
/// first.
///
/// # Safety
/// `slot.law` is this scene's boxed contact law, alive for the scene's life.
unsafe fn queue_character_report(slot: &mut CharacterSlot, report: super::StoredReport) {
    if slot.queued >= AVATAR_REPORT_CAP as u32 {
        slot.report_drops = slot.report_drops.saturating_add(1);
        return;
    }
    slot.queued = slot.queued.saturating_add(1);
    // SAFETY:
    // Ownership: `push_report` takes the report by value, and the ring mutex is
    // the only shared state it takes, as its own doc records.
    // Lifetime: `slot.law` is boxed once by `RegionScene::new` and never moved,
    // so the address holds until the scene drops it — after every controller
    // and therefore after every callback.
    // Threading: the physics thread, inside one of this scene's own
    // `ExtendedUpdate` or just outside it; the mutex excludes the body
    // listener's callbacks, which run on the job workers inside `Update2`.
    // Bounds: one report, of at most `AVATAR_REPORT_CAP` per avatar per step.
    unsafe { &*slot.law }.push_report(report);
}

/// Read and zero the step's report drops, and report them through
/// `physics.avatar-contact-reports` in the same shape as the note cap's
/// `physics.avatar-contacts` readout — the configured cap and the observed
/// count past it, under its own id, so a standing avatar that re-reports its
/// floor every step leaves a countable trace of what the bound dropped and
/// which of the two bounds it was.
///
/// Where this is called from is the whole reason it is its own function.
/// `finish_character_contacts` calls it once on each of its two exits, and only
/// after every report the extended update and that loop queue: the `End`s and
/// the avatar-vs-avatar reports the update raised from inside its callbacks, and
/// then the per-note report it makes for each contact at 3410 — which
/// `docs/limits/physics.avatar-contact-reports.md` names as "the last of the
/// three sources to run". A read above that loop would report a count that does
/// not describe the step it was raised for, and leave the loop's own drops for
/// the next step's readout to report as its own, or lose them when
/// `remove_character` frees the slot first. The step's third source — the
/// `RefreshContacts` pass after this function — is a recorded gap, not covered.
fn report_step_report_drops(slot: &mut CharacterSlot) {
    let report_drops = slot.report_drops;
    slot.report_drops = 0;
    if report_drops > 0 {
        ferroan_diag::drop_bound(
            ferroan_diag::PHYSICS_AVATAR_CONTACT_REPORTS,
            ferroan_diag::Kind::Hard,
            AVATAR_REPORT_CAP as u64,
            (AVATAR_REPORT_CAP as u64).saturating_add(report_drops),
            "physics.avatar-contact-reports",
        );
    }
}

/// The geometry one character report carries: the contact point, the normal
/// from the avatar into what it touches, and how fast the two close along that
/// normal. Kept as one value because the `End` report has none of the three —
/// `OnContactRemoved`'s call passes `default` for the point and the normal and
/// takes `relativeSpeed`'s `0f` default (3152-3153) — and [`CharacterReportGeometry::NONE`]
/// is that call's argument.
#[derive(Clone, Copy)]
struct CharacterReportGeometry {
    point: [f32; 3],
    normal: [f32; 3],
    relative_speed: f32,
}

impl CharacterReportGeometry {
    /// The `End` report's geometry: no point, no normal, no speed.
    const NONE: Self = Self {
        point: [0.0; 3],
        normal: [0.0; 3],
        relative_speed: 0.0,
    };

    /// One noted contact's geometry, with the relative speed
    /// `FinishCharacterContacts` computed at 3360 from the two point velocities
    /// and the contact normal.
    fn of(contact: &CharacterBodyContact, v_body: [f32; 3], v_char: [f32; 3]) -> Self {
        Self {
            point: contact.point,
            normal: contact.normal,
            relative_speed: dot(
                [
                    v_body[0] - v_char[0],
                    v_body[1] - v_char[1],
                    v_body[2] - v_char[2],
                ],
                contact.normal,
            ),
        }
    }
}

/// `PushCharacterBodyContact` (3195-3216): push an avatar-vs-BODY contact into
/// the ring. Side A is the avatar — `BodyId.Invalid`, because a character is
/// not a solver body, with its own id on `UserDataA` **and** on
/// `ChildUserDataA`, since a character has no sub-shapes and is itself the
/// struck part (3205-3206) — and side B is the touched body. `Persist` is
/// forwarded only if the avatar or the other body wants events (3198-3200);
/// `Begin` and `End` are never gated.
///
/// Side B's own user data and struck part are left to the drain
/// (`RegionScene::struck_part`), which resolves both from the scene's handle
/// table: the only path that calls this from inside a callback is
/// `OnContactRemoved`, whose body may already be gone, and a native read of a
/// possibly-freed body is what the pin's reverse map exists to avoid.
///
/// # Safety
/// `user_data` is this character's own id, read from its controller. `slot` is
/// the boxed block the listener's user data carries, alive and not being freed,
/// and `slot.law` is the scene's boxed contact law.
unsafe fn push_character_body_contact(
    slot: &mut CharacterSlot,
    body: u32,
    sub_shape: u32,
    user_data: u32,
    geometry: CharacterReportGeometry,
    phase: ContactPhase,
) {
    // SAFETY:
    // Ownership: `wants` reads one map entry and takes no ownership.
    // Lifetime: as `queue_character_report`'s for `slot.law`.
    // Threading: the map is a `RwLock` the physics thread writes outside
    // `Update2` and a callback reads inside it, as `ContactLaw::wants` records.
    // Bounds: one body id, looked up in a map that answers false for an absent
    // body, and one slot.
    let other_wants = unsafe { &*slot.law }.wants(body);
    if phase == ContactPhase::Persist && !(slot.wants || other_wants) {
        return;
    }
    // SAFETY: as this function's own; the report names this character on side
    // A and the touched body on side B, and side B's user data is the drain's.
    unsafe {
        queue_character_report(
            slot,
            super::StoredReport {
                a: INVALID_BODY,
                b: body,
                phase: phase_byte(phase),
                point: geometry.point,
                normal: geometry.normal,
                relative_speed: geometry.relative_speed,
                // A controller-resolved contact; no solver impulse (3211).
                impulse: 0.0,
                user_a: user_data,
                child_user_a: user_data,
                user_b: 0,
                child_user_b: 0,
                sub_shape,
            },
        );
    }
}

/// `PushCharacterCharacterContact` (3718-3739): push an avatar-vs-AVATAR
/// contact. Both sides are avatars and carry no body, so `a` and `b` are both
/// [`INVALID_BODY`] and the two user-data pairs name them; the reader tells the
/// pair apart at `JoltScene.cs` 3359 by both sides being invalid and both being
/// avatars it knows.
///
/// The gate is this avatar's own flag alone (3721-3722). The pin's note
/// beside it claims the other avatar reports its own side symmetrically; the
/// recording's pair case and the port's pair scene each show one side only.
///
/// # Safety
/// As [`push_character_body_contact`], and `character` must be the controller
/// this slot's listener is registered on, with `contact` the avatar-vs-avatar
/// contact Jolt collected for it.
unsafe fn push_character_character_contact(
    user: *mut c_void,
    character: *const JPH_CharacterVirtual,
    contact: *const JPH_CharacterContact,
    phase: ContactPhase,
) {
    if user.is_null() || character.is_null() || contact.is_null() {
        return;
    }
    // SAFETY: as [`on_character_contact_removed`]'s for the slot: the same
    // boxed block, the same ordering against a remove or a resize, and the same
    // physics thread under `system_lock`.
    let slot = unsafe { &mut *user.cast::<CharacterSlot>() };
    if phase == ContactPhase::Persist && !slot.wants {
        return;
    }
    // SAFETY:
    // Ownership: the reads copy values out and take no ownership; `characterB`
    // is the other controller, which Jolt keeps alive for the update that
    // reports the contact.
    // Lifetime: `contact` is live for this call and both controllers outlive
    // it; this thread holds `system_lock`, so no controller is destroyed during
    // the reads.
    // Threading: the physics thread inside `ExtendedUpdate`, as above. The
    // `cast_mut` hands joltc a `*mut` for two calls that write nothing: the
    // velocity out-param and the user-data read, the same shape
    // `note_character_contact`'s ground reads use.
    // Bounds: one controller, one vector and one slot.
    let (other_user_data, relative_speed) = unsafe {
        let other = (*contact).characterB;
        if other.is_null() {
            (0, 0.0)
        } else {
            let user_data =
                u32::try_from(JPH_CharacterVirtual_GetUserData(other.cast_mut())).unwrap_or(0);
            let mut other_velocity = zero_vec();
            JPH_CharacterVirtual_GetLinearVelocity(other.cast_mut(), &mut other_velocity);
            // This avatar moves with the velocity of its step; the other with
            // the one it last stepped with (3723-3724).
            let closing = [
                other_velocity.x - slot.step_velocity[0],
                other_velocity.y - slot.step_velocity[1],
                other_velocity.z - slot.step_velocity[2],
            ];
            (user_data, dot(closing, character_normal(contact)))
        }
    };
    // SAFETY:
    // Ownership: the read copies one 64-bit value out of the controller and
    // takes no ownership.
    // Lifetime: `character` is live for this call.
    // Threading: as above.
    // Bounds: one controller.
    let user_data =
        u32::try_from(unsafe { JPH_CharacterVirtual_GetUserData(character.cast_mut()) })
            .unwrap_or(0);
    // SAFETY: as this function's own; `contact` is live for this call and its
    // three fields are copied out by value.
    let (point, normal) = unsafe { (contact_points(contact), character_normal(contact)) };
    // SAFETY: as this function's own; the report names both avatars on sides
    // with no body, and the pin's `relativeSpeed` is the one computed above.
    unsafe {
        queue_character_report(
            slot,
            super::StoredReport {
                a: INVALID_BODY,
                b: INVALID_BODY,
                phase: phase_byte(phase),
                point,
                normal,
                relative_speed,
                // A controller-resolved contact; no solver impulse (3735).
                impulse: 0.0,
                user_a: user_data,
                // Avatars have no sub-shapes; each side is its own part (3731).
                child_user_a: user_data,
                user_b: other_user_data,
                child_user_b: other_user_data,
                sub_shape: 0,
            },
        );
    }
}

/// `WireCharacter`'s normal for a character contact (3150, 3162-3165): Jolt 5.6
/// hands the listener `mContactNormal` pointing toward the character, so the
/// module's normal — from the avatar into what it touches — is the negation.
fn character_normal(contact: *const JPH_CharacterContact) -> [f32; 3] {
    // SAFETY: `contact` is joltc's for this call and live; the three fields are
    // copied out by value. Callers hold `system_lock` on the physics thread, as
    // the two push functions' own SAFETY comments record.
    unsafe {
        [
            -(*contact).contactNormal.x,
            -(*contact).contactNormal.y,
            -(*contact).contactNormal.z,
        ]
    }
}

/// The contact's world-space point (3149, 3151).
///
/// # Safety
/// `contact` is joltc's for this call and live, on the physics thread under
/// `system_lock`, as the callers record.
unsafe fn contact_points(contact: *const JPH_CharacterContact) -> [f32; 3] {
    // SAFETY: as this function's own; the three fields are copied out by value.
    unsafe {
        [
            (*contact).position.x,
            (*contact).position.y,
            (*contact).position.z,
        ]
    }
}

/// The `ExtendedUpdateSettings` defaults JoltPhysicsSharp 2.22.0's
/// constructor gives (its `WalkStairsMinStepForward` and
/// `WalkStairsStepForwardTest`; `StickToFloorStepDown`, `WalkStairsStepUp`
/// and `WalkStairsStepDownExtra` are overwritten by the Z-up remap or zero).
pub(crate) const STEP_MIN_FORWARD: f32 = 0.02;
pub(crate) const STEP_FORWARD_TEST: f32 = 0.15;

/// `MathF.Cos(MathUtil.DegreesToRadians(75f))`, the constructor's
/// `WalkStairsCosAngleForwardContact`: `75f * (PI / 180f)` then the cosine,
/// `3E8483EF` on the pinned toolchain and recorded in both avatar files.
pub(crate) fn stairs_cos_angle() -> f32 {
    (75.0f32 * (std::f32::consts::PI / 180.0f32)).cos()
}

/// One character's readout: what the drain's `BuildCharacterState` (4079)
/// and the record's own fields report. The live controller pose, the
/// reported and asked velocities, the ground handle and its flags, the
/// marker's synced pose and the awake-body count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneCharacterState {
    pub position: [f32; 3],
    /// `rec.MovedVelocity`: how far the last step really moved it, plus the
    /// gravity it gained after the move.
    pub linear_velocity: [f32; 3],
    /// `rec.StepVelocity`: the velocity the last step asked for. This is the
    /// solved one — the pin's own comment on the field calls it "the velocity the
    /// avatar moved with in its last step" (`JoltPhysicsBackend.cs` 5579 at
    /// Pin10) and the avatar recordings carry it as `ax`/`ay`/`az` — so it is
    /// what the step ended up wanting to move at after gravity, the ground's
    /// velocity, the jump, the pushes and the carry were applied to the command.
    /// [`Self::desired_velocity`] is the command those were applied to.
    pub asked_velocity: [f32; 3],
    /// `rec.DesiredVelocity` (5565 at Pin10), the command the last push set
    /// before any of that. The pin stores it in `SetCharacterMovement` (3935)
    /// and reads it at the top of `StepCharacter` (4108); what arrives is
    /// `JoltCharacter.DesiredVelocity()` (`JoltCharacter.cs` 254-265), the held
    /// target scaled by the walk, run or fly factor, which `PushMovement`
    /// (239-248) sends. Ferroan's frame computes the same product over the same
    /// intent, flying flag and tuning factors and `set_character_movement`
    /// stores it on the entry, so this is the held command and not a solved
    /// velocity. The two differ exactly where the step changed the command: a
    /// fall adds gravity to [`Self::asked_velocity`] alone, and a push adds the
    /// push's own velocity to it alone.
    pub desired_velocity: [f32; 3],
    /// The ground body's scene handle, 0 when there is none.
    pub ground: u32,
    /// The ground body is the region terrain. The scene's only body on the
    /// terrain layer is `terrain_body`, so the handle comparison is the
    /// record's `Layer == Terrain`.
    pub ground_is_terrain: bool,
    pub supported: bool,
    /// Standing on a slope too steep to hold.
    pub sliding: bool,
    pub ground_normal: [f32; 3],
    /// `JPH_GroundState`: 0 OnGround, 1 OnSteepGround, 2 NotSupported,
    /// 3 InAir.
    pub ground_state: u8,
    /// The query marker's synced position; zero when the marker was refused.
    pub marker: [f32; 3],
    /// The marker's scene handle; 0 when there is none.
    pub marker_handle: u32,
    /// The marker's Jolt body id, 0 when there is none.
    pub marker_body: u32,
    /// `JPH_PhysicsSystem_GetNumActiveBodies(Rigid)`.
    pub active: u32,
    /// `rec.Placed`: put where it was by the caller since its last step.
    pub placed: bool,
    /// `rec.UserData`, the descriptor's user data.
    pub user_data: u32,
}

/// One character's readout for one physics step that is **not** the last of its
/// heartbeat (Q909's second FIX).
///
/// Neither server used to write a line for the steps in between. The pin
/// requests the character buffer on the last backend step of a heartbeat only —
/// `SimulateSubsteps` (`JoltScene.cs` 3288 at Pin10) passes `_charBuf` when
/// `k == n - 1` and `Span<CharacterState>.Empty` for every step before it — and
/// drains once at 3300, so a heartbeat that ran four steps reported one of them
/// while `_stepCount` (incremented once per heartbeat at `k == 0`, 3293) said
/// the region had stepped. Ferroan advanced the whole count in one
/// [`RegionScene::advance`] call and drained once after it, for the same result.
/// This is the readout the steps in between get: the same
/// [`SceneCharacterState`] the drain reads, taken between two steps rather than
/// after the last one.
///
/// The pose it carries is **raw**, and so is the pin's: `KeepInRegion` runs in
/// `ApplyCharacterState` (`JoltCharacter.cs` 187-212), which the last step's
/// report reaches and a mid-step read does not, and on the Ferroan side the clamp
/// is inside [`RegionScene::drain_characters`], which is the last step's read.
/// The split is symmetric — mid-step lines raw, the last line clamped — and a
/// reader comparing the two servers' `pos=` across a heartbeat has to know it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepRecord {
    /// Which step of the heartbeat this is, 0-based. The last step of a
    /// heartbeat is absent and its readout rides
    /// [`crate::CharacterAnswer::states`], which the drain takes.
    pub step: i32,
    /// The readout, the same `character_states_locked` read the drain takes.
    pub state: SceneCharacterState,
}

/// The size probe's read-out (Q151): what `SetCharacterShape` (3867-3902) and
/// `SetCharacterMass` (3904-3912) leave of the record and of the controller,
/// so `avatar-size.txt`'s `before_*` and `after_*` lines compare against what
/// the port really carries instead of against a second derivation of the two
/// methods inside the test.
#[cfg(test)]
pub struct SceneCharacterShape {
    /// `rec.CapsuleHalfHeight` and `rec.CapsuleRadius` (5542-5543), the
    /// record's unclamped copies of what the setter was given.
    pub capsule_half_height: f32,
    pub capsule_radius: f32,
    /// `rec.SupportRadius` (5544): the radius the supporting plane was built
    /// from, and the field the rebuild at 3893 decides on.
    pub support_radius: f32,
    /// `rec.Mass` (5562): what a loose object striking the avatar meets, and
    /// what `StepCharacter` reads at 4260.
    pub mass: f32,
    /// `CharacterVirtual.Mass`, the property 4261-4262 writes: the mass the
    /// controller carries against its supports. It follows the record only at
    /// a step, or at a rebuild that takes the record's mass into its settings.
    pub controller_mass: f32,
    /// `JoltCharacter.StandHalf` (90), the actor's own sum of the two capsule
    /// fields, which the terrain-edit lift reads.
    pub stand_half: f32,
    /// `rec.MarkerBodyId` (3890-3892) and the marker's scene handle: the body
    /// the query marker keeps across a size change.
    pub marker_body: u32,
    pub marker_handle: u32,
    /// `rec.UserData` (5536), the descriptor's user data.
    pub user_data: u32,
    /// `JPH_CharacterVirtual_GetID`: the controller's `CharacterID`, which
    /// Jolt's counter hands out (CharacterID.h 74-92). A size change that
    /// moves the supporting radius rebuilds the controller and takes a new
    /// id; one that does not keeps the old.
    pub controller_id: u32,
    /// The supporting plane the controller carries (3176-3177), read back
    /// through `JPH_CharacterBase_GetSupportingVolume`. Its distance is
    /// `-SupportRadiusOf(rec.CapsuleRadius)`, so it says whether the plane the
    /// controller was built over is the new radius's.
    pub support_plane_distance: f32,
}

/// The loose-gate probe's read-out (Q148): the step-up gate's verdict for one
/// character at one explicit velocity and dt, with the controller state the
/// gate read — the position bits, the ground state, the ground body id and
/// the supported flag — so a recording's case lines compare against what the
/// port's gate really saw and not against a second derivation of 3255-3281
/// inside the test.
#[cfg(test)]
pub struct GateReadout {
    pub verdict: bool,
    pub position: [f32; 3],
    /// `JPH_GroundState`: 0 OnGround, 1 OnSteepGround, 2 NotSupported,
    /// 3 InAir.
    pub ground_state: u8,
    /// The ground body's Jolt body id, the controller's `GroundBodyId`.
    pub ground: u32,
    pub supported: bool,
}

/// The position probe's read-out (Q150): the controller's pose and its raw
/// ground id, what `SetCharacterTransform` (3795-3807) writes and what
/// `ReGroundCharacter` (3819-3839) clears, read back through the Jolt getters.
/// The pin's probe (`avatar-position.txt`) reflects the same fields off the
/// controller and the record, so the recording's writes and refusals compare
/// against what the port really carries: the rotation and the controller's own
/// velocity are in no state line, and the scene state's ground is the scene
/// handle while the pin's trace names the Jolt id.
#[cfg(test)]
pub struct PoseReadout {
    /// `CharacterVirtual.Position`, the controller's own pose.
    pub position: [f32; 3],
    /// `CharacterVirtual.Rotation`, which the position set writes beside the
    /// position.
    pub rotation: [f32; 4],
    /// `CharacterVirtual.LinearVelocity`, the controller's own velocity — the
    /// lane a position set carries and a reground clears.
    pub linear_velocity: [f32; 3],
    /// The ground body's Jolt body id, the controller's `GroundBodyId`, raw:
    /// `u32::MAX` (the invalid id) when the controller has touched no ground.
    pub ground: u32,
}

/// One character: the controller, the two shapes it references, its query
/// marker, and the `JoltCharacterRecord` fields (5530) `StepCharacter`
/// reads. The tuning fields the step does not read stay with the descriptor
/// that built the controller; the contact row adds what it reports.
pub(crate) struct CharacterEntry {
    pub(crate) handle: u32,
    pub(crate) character: *mut JPH_CharacterVirtual,
    /// The Z-up rotated capsule the settings and the marker body share.
    pub(crate) wrapper: *mut JPH_Shape,
    /// The Y-up capsule the wrapper references.
    pub(crate) inner: *mut JPH_Shape,
    /// The marker's Jolt body id; 0 when the body table refused it.
    pub(crate) marker: u32,
    /// The marker's scene handle; 0 when there is none.
    pub(crate) marker_handle: u32,
    // The record fields the step reads and writes.
    pub(crate) desired: [f32; 3],
    pub(crate) jump_requested: bool,
    pub(crate) flying: bool,
    /// The actor number this entry was created at (Q981): the number the frame
    /// stamped the seat beside it with, drawn from the region's one actor counter
    /// and not counted, and zero only from `add_character`, the form a create
    /// built by hand in a worker test takes because no region stands behind it to
    /// draw one from. A batched movement that is not older raises it. [`Self`]
    /// holds no actor of its own — the frame's seat does — and this is kept so a
    /// movement that belongs to an older actor can be told from one that belongs
    /// to the actor this entry steps.
    pub(crate) generation: u64,
    pub(crate) push: [f32; 3],
    pub(crate) pending_push: [f32; 3],
    pub(crate) push_allowance: f32,
    pub(crate) step_velocity: [f32; 3],
    pub(crate) moved_velocity: [f32; 3],
    pub(crate) jump_speed: f32,
    pub(crate) mass: f32,
    pub(crate) step_height: f32,
    /// `rec.Carry` (5560): the velocity an avatar arrived with, written by
    /// `SetCharacterCarry` (3989) and faded by `RelaxArrivalCarry` (4008).
    pub(crate) carry: [f32; 3],
    /// `rec.Resting` (5570): the bodies `FinishCharacterContacts` let fall
    /// asleep on this avatar (3404), woken by `WakeWhatNoLongerRests` (3302)
    /// once an update no longer touches them.
    pub(crate) resting: Vec<u32>,
    /// The contact half of the record, in its own allocation. The listener's
    /// user data carries this pointer.
    pub(crate) slot: *mut CharacterSlot,
    /// `LooseAtSide` (5568): set by `FinishCharacterContacts` (3368) from a
    /// loose side contact and cleared at its start (3343); the step-up gate
    /// (4246) reads it.
    pub(crate) loose_at_side: bool,
    /// `JoltCharacter.AllowOutsideRegion` (`JoltCharacter.cs` 97): an avatar
    /// allowed outside the region is not clamped by the drain. False for an
    /// ordinary avatar, which stays [`EDGE_MARGIN`] inside
    /// (`crate::character::keep_in_region`).
    pub(crate) allow_outside: bool,
    /// `Buoyancy`: `SetCharacterBuoyancy` (4428) writes it through
    /// `set_character_buoyancy`, and the gravity scale at 4118 reads it. Zero
    /// until a worn attachment sets one (Q145).
    pub(crate) buoyancy: f32,
    /// `rec.HoverAt` (5568): where hover holds the capsule centre over (x, y),
    /// the pin's `HoverAt` delegate. `None` is hover off, and is what makes
    /// `StepCharacter`'s `hovering` false (4122). `SetCharacterHover` (4436)
    /// writes it through `set_character_hover`. A closure cannot cross the thread
    /// seam, so the delegate's height and base are kept as a [`HoverRequest`] and
    /// [`RegionScene::hover_velocity`] computes the height from the terrain, the
    /// water and this entry's `stand_half` each step, as the pin's delegate reads
    /// them live (`HoverHeightAt`, `JoltCharacter.cs` 569-581).
    pub(crate) hover: Option<HoverRequest>,
    /// `rec.HoverTau` (5569): the spring's timescale, in seconds.
    /// `SetCharacterHover` writes it; [`RegionScene::hover_velocity`] reads the
    /// larger of it and [`MIN_HOVER_TAU`] (4407).
    pub(crate) hover_tau: f32,
    /// `rec.HoverCarry` (5570): the spring's velocity this step's move did not
    /// use, for the next. `HoverVelocity` (4418, 4423), `SetCharacterHover`'s null
    /// transition (4445) and the held-up reset (4300) write it.
    pub(crate) hover_carry: f32,
    /// `rec.HoverRise` (5571): the ground's rise under the avatar's path in its
    /// last hovering step (m/s). `HoverVelocity` (4419) and the same two resets
    /// (4301, 4446) write it.
    pub(crate) hover_rise: f32,
    /// `rec.ForceAcceleration` (5574): an attachment's `llSetForce` acceleration
    /// on the wearer, in region axes. `PushConstantForce` (`JoltCharacter.cs`
    /// 502-508 at Pin10, 491-497 at Pin9) derives it from this entry's
    /// `constant_force` and its `mass`, and `SetCharacterConstantForce` (4442 at
    /// Pin10, 4453 at Pin9) is what writes it; `StepCharacter` reads it (4130).
    /// It is a derived field, which is why the pair below exists: a change of
    /// facing re-derives it, and so does a new call.
    pub(crate) force_acceleration: [f32; 3],
    /// `JoltCharacter._constantForce` and `_constantForceLocal`
    /// (`JoltCharacter.cs` 487-488 at Pin10, 476-477 at Pin9): the force an
    /// attachment's `llSetForce` left on the wearer, and whether the script gave
    /// it in the avatar's own axes. The pin keeps the pair and not the
    /// acceleration it derived from it, so a change of facing turns it again
    /// (the `Orientation` setter, 335-336 at both pins) and a new call replaces
    /// it while a zero force ends it (`PushConstantForce`, 502-508 at Pin10,
    /// 491-497 at Pin9). Q464 (P4.G8.1) is the caller that hands it over. The
    /// actor is the wearer's, not the worn group's: a group with no physics
    /// actor is what makes `llSetForce` from a worn item a call on the presence
    /// (`LSLSystemAPI.cs` 2270-2274), and the presence forwards the pair to its
    /// own actor (`ScenePresence.cs` 6317-6327).
    pub(crate) constant_force: ConstantForce,
    /// `JoltCharacter._orientation` (`JoltCharacter.cs` 47, seeded from the
    /// descriptor at 159 and written by the `Orientation` setter 328-338, the
    /// same at both pins): the avatar's facing as of the create or the last
    /// transform this entry took. A vertical capsule is radially symmetric, so
    /// the pin caches the facing rather than pushing a transform on every turn
    /// (324-327) — and a local constant force turns with it (335-336), which is
    /// why this entry keeps it rather than reading the controller's own rotation
    /// back.
    pub(crate) orientation: [f32; 4],
    /// `rec.ForceCarry` (5575): the velocity the constant force has given that the
    /// controller does not keep itself. `FinishForceCarry` (4503) and the step's
    /// own zeroing (4145, 4175) write it; `StepCharacter` (4131, 4223) and
    /// `FinishForceCarry` (4484) read it.
    pub(crate) force_carry: [f32; 3],
    /// `JoltCharacter.StandHalf` (90): the descriptor's capsule half-height
    /// plus its radius, the seat geometry the terrain-edit lift reads
    /// (`ReGroundAvatarsOnTerrainChange`, `JoltScene.cs` 3672-3689). The
    /// descriptor the lift's law produces carries `CapsuleFromSize`'s own
    /// floors, as the C# instance's capsule does.
    pub(crate) stand_half: f32,
    /// `JoltCharacterRecord.CapsuleHalfHeight` and `CapsuleRadius`
    /// (`JoltPhysicsBackend.cs` 3070-3071): the descriptor's own values, the
    /// record's unclamped copy. The step-up gate's sweep reads the pair to
    /// find the avatar's feet (3264-3265), as it reads `rec.StepHeight` (Q148).
    pub(crate) capsule_half_height: f32,
    pub(crate) capsule_radius: f32,
    /// `JoltCharacterRecord.SupportRadius` (5544): the radius the supporting
    /// plane was built from, `SupportRadiusOf` (3170) over the descriptor's.
    /// `CharacterVirtual` takes its supporting volume only at creation (joltc
    /// has no call to change it, 3168-3169), so a size change that moves the
    /// radius rebuilds the controller (`ReplaceCharacterForSupportRadius`,
    /// 3917-3932) and this is the field that decides it (3893).
    pub(crate) support_radius: f32,
    /// `JoltCharacterRecord.MaxSlopeAngle` (5545) and `PushStrength` (5547):
    /// the record's own copies of the descriptor's tuning, written from it at
    /// 3075. A rebuild reads them back (3920) with the record's mass and its
    /// new radius, so the port keeps them per character rather than
    /// re-deriving them from a descriptor that no longer exists.
    pub(crate) max_slope_angle: f32,
    /// `rec.PushStrength` (3075): the descriptor's relative push scale, which
    /// `FinishCharacterContacts` (3351) scales an object push by.
    pub(crate) push_strength: f32,
    pub(crate) user_data: u32,
    /// Test read-out only: the `ExtendedUpdateSettings` the last step handed
    /// `CharacterVirtual.ExtendedUpdate`, or `None` before the first step.
    /// The pin builds them as a local at 4250 and keeps none — its one
    /// per-step event, `CharacterStepped` (4375), carries a
    /// `CharacterStepTrace` (5590) whose six fields are no setting — so the
    /// port records what it passed and the recording's compare reads that
    /// back instead of deriving 4249's condition a second time in the test.
    /// The field exists in a test build alone: `read_character_extended_update`
    /// is its only reader and that is `#[cfg(test)]` too, so no production
    /// build carries it.
    #[cfg(test)]
    pub(crate) last_extended: Option<JPH_ExtendedUpdateSettings>,
}

impl RegionScene {
    /// One heartbeat's character work, applied in the order
    /// [`crate::CharacterWork`] names and answered with the creates' handles
    /// and every refusal (Q153c).
    ///
    /// This is the frame thread's one post carrying the pin entry points that
    /// run outside `Simulate`: `RemoveAvatar` (`JoltScene.cs` 1223-1231),
    /// `CreateAvatar` (1157-1204) with the `PushMovement`
    /// `CreateCharacterInternal` makes right behind it (`JoltCharacter.cs`
    /// 155-174), the `SetCharacterTransform` the `AbsolutePosition` setter
    /// forwards (`ScenePresence.cs` 829-843, `JoltCharacter.cs` 281-293) and the
    /// `PushMovement` a `ScenePresence.Update` makes (`JoltCharacter.cs`
    /// 239-248). The pin runs them on the login, leave and script threads
    /// against a lock the step thread also takes; Ferroan's frame thread owns
    /// the scene (D39) and the physics thread owns Jolt, so the frame hands the
    /// work over and this runs it here, on the physics thread, before the step.
    ///
    /// A create's own push rides inside the create loop, because the pin's
    /// `CreateCharacterInternal` pushes before it returns and the handle does not
    /// exist until `CreateCharacter` answers: a handle-keyed list on this post
    /// cannot carry it, and a first step with zero desired velocity and
    /// `flying = false` is one `FRAME_TIME` of falling for an arrival that flew.
    ///
    /// A refusal does not stop the rest of the work. Each operation answers the
    /// same error its own door would (`add_character`'s `Bounds` for a
    /// non-finite descriptor or a full character table, `remove_character`'s
    /// `Body` for a handle the scene does not hold, `set_character_transform`'s
    /// `Bounds` for a non-finite position or an unusable orientation,
    /// `set_character_movement`'s `Bounds` for a non-finite desired velocity),
    /// and the caller logs one line per entry rather than the post failing: one
    /// avatar whose appearance the region cannot build must not cost the region
    /// its step.
    pub(crate) fn apply_character_work(
        &mut self,
        work: &crate::CharacterWork,
    ) -> crate::CharacterAnswer {
        let mut answer = crate::CharacterAnswer::default();
        for handle in &work.remove {
            if self.remove_character(*handle).is_err() {
                answer.refused.push(crate::CharacterRefusal {
                    id: *handle,
                    op: crate::CharacterOp::Remove,
                });
            }
        }
        for create in &work.create {
            match self.add_character_at(&create.desc, create.generation) {
                Ok(handle) => {
                    answer.created.push((create.desc.user_data, handle));
                    // The create's own push carries the actor's number as well,
                    // and the entry already holds it: `add_character_at` seeded
                    // it from the same create, so the comparison below is "level
                    // or newer" and nothing here is refused (Q981's fix round).
                    // The push is what writes the intent, which is the half of
                    // `CreateCharacterInternal`'s `PushMovement` this loop carries.
                    if self
                        .set_character_movement(
                            handle,
                            create.desired,
                            create.jump,
                            create.flying,
                            Some(create.generation),
                        )
                        .is_err()
                    {
                        answer.refused.push(crate::CharacterRefusal {
                            id: handle,
                            op: crate::CharacterOp::Movement,
                        });
                    }
                }
                Err(_) => answer.refused.push(crate::CharacterRefusal {
                    id: create.desc.user_data,
                    op: crate::CharacterOp::Create,
                }),
            }
        }
        for transform in &work.transforms {
            if self
                .set_character_transform(
                    transform.handle,
                    transform.position,
                    transform.orientation,
                )
                .is_err()
            {
                answer.refused.push(crate::CharacterRefusal {
                    id: transform.handle,
                    op: crate::CharacterOp::Transform,
                });
            }
        }
        for movement in &work.movement {
            if self
                .set_character_movement(
                    movement.handle,
                    movement.desired,
                    movement.jump,
                    movement.flying,
                    Some(movement.generation),
                )
                .is_err()
            {
                answer.refused.push(crate::CharacterRefusal {
                    id: movement.handle,
                    op: crate::CharacterOp::Movement,
                });
            }
        }
        answer
    }

    /// [`Self::add_character_at`] at the number a character built by hand
    /// carries, which is the one a fresh entry has always held.
    ///
    /// The zero form is what [`Physics::add_scene_character`] posts, the pin's
    /// own direct door: its caller holds the seat and waits on the answer, so
    /// nothing can have replaced the actor between the call and the worker's
    /// apply. The frame's two doors both know the number before the entry
    /// exists and take [`Self::add_character_at`] instead (Q981).
    pub(crate) fn add_character(&mut self, desc: &MarkerDesc) -> Result<u32, NativeError> {
        self.add_character_at(desc, 0)
    }

    /// `CreateCharacter` (3024). The descriptor's position must be finite and
    /// its orientation usable (2033-2041); C# throws there, the thread API
    /// answers `Bounds`. Every other float field must be finite too — the pin
    /// does not check them, and a NaN half-height or radius would survive the
    /// `BuildStandingCapsule` (3744) `MathF.Max(0.01f, …)` clamps, which keep
    /// a NaN, and reach the capsule: `JPH_CapsuleShape_Create` never returns
    /// null (joltc.cpp 2638-2644), so no `Cook` refusal can fire on it, and
    /// the NaN would reach the controller and, through the query marker, the
    /// broadphase. Ferroan refuses any non-finite field with `Bounds` before
    /// allocating anything, the way the pin's own mutator policy (2042-2044:
    /// a non-finite value is "never passed to Jolt") does for the setters;
    /// the gap is recorded in TRANQUILLITY_BUGS.md as TB276. The capsule
    /// clamps like `BuildStandingCapsule` for the finite values.
    ///
    /// The controller is stepped outside the solve; the marker is a kinematic
    /// body on the AvatarQuery layer that never enters it, so a body-table
    /// refusal leaves the character walking without one (3105-3113), reported
    /// through `physics.scene-bodies` as the table bound it is. A null
    /// creation settings is an allocation failure and not that bound: the call
    /// answers `System` and the controller and the two shapes leave with it,
    /// counting no refusal.
    ///
    /// The character count itself is a Ferroan bound: Pin9's `_characters`
    /// `HandleTable` doubles when full (5388-5420) and `CreateCharacter` has
    /// no count check, so `add_character` refuses a character past
    /// `REGION_MAX_CHARACTERS` live characters with `Bounds` before any
    /// allocation and stores nothing for it, reported through
    /// `physics.scene-characters`. Removal frees the slot, so the bound
    /// counts live characters, not arrivals.
    ///
    /// `generation` is the actor number the entry starts at, and the pin has no
    /// field for it: the latch lives on the `JoltCharacter` (`JoltCharacter.cs`
    /// 56) and `RemoveFromPhysicalScene` (`ScenePresence.cs` 1821-1836) takes it
    /// with the object, so one actor per character is the pin's own guarantee and
    /// Ferroan's seat outliving its presence is what needs the number
    /// ([`CharacterMovement::generation`]). It is handed over **here** and not
    /// with the create's own push, because the push is the first movement the
    /// character answers and a push the worker refuses leaves the entry at zero
    /// below a seat already stamped with the actor's number — which is how an old
    /// number's jump came to be admitted for a handle no movement had reached yet
    /// (Q981, the independent review's one point). Every entry the scene holds is
    /// made here, so every one starts level with the seat built for it.
    pub(crate) fn add_character_at(
        &mut self,
        desc: &MarkerDesc,
        generation: u64,
    ) -> Result<u32, NativeError> {
        if self.characters.len() >= super::REGION_MAX_CHARACTERS {
            ferroan_diag::refuse(
                ferroan_diag::PHYSICS_SCENE_CHARACTERS,
                ferroan_diag::Kind::Hard,
                super::REGION_MAX_CHARACTERS as u64,
                self.characters.len() as u64 + 1,
                "physics.scene",
            );
            return Err(NativeError::Bounds);
        }
        // The pin guards only the position and the orientation (3037) and
        // lets a non-finite tuning field through to the capsule and the
        // controller (TB276); Ferroan refuses any non-finite field here,
        // before any allocation.
        if !desc.position.iter().all(|v| v.is_finite())
            || !usable_orientation(desc.orientation)
            || !desc.half_height.is_finite()
            || !desc.radius.is_finite()
            || !desc.mass.is_finite()
            || !desc.friction.is_finite()
            || !desc.max_slope_angle.is_finite()
            || !desc.step_height.is_finite()
            || !desc.push_strength.is_finite()
            || !desc.jump_speed.is_finite()
        {
            return Err(NativeError::Bounds);
        }
        // The scene's contact law, whose address the slot carries so a callback
        // can push a character report into the ring without reaching the scene
        // (`step_character` holds it mutably). `RegionScene::new` makes the sink
        // a `ContactSink::Law` and never changes it, so this is always
        // `Some`; the arm is the invariant's refusal, before any allocation.
        let law: *const super::ContactLaw = match self.sink.law() {
            Some(law) => law as *const super::ContactLaw,
            None => return Err(NativeError::System),
        };
        let push_allowance = at_least(0.0, self.settings.avatar_push_max_speed);
        let position = vec3(desc.position);
        let rotation = quat(desc.orientation);
        let handle;
        let marker;
        let _guard = system_lock();
        // SAFETY:
        // Ownership: the capsule, the wrapper and the controller are created
        // here; on every failure path below the objects already created are
        // destroyed before the error returns, and the one that survives goes
        // into the entry, whose destroys are `remove_character` and `Drop`. A
        // controller already added to `self.char_vs_char` leaves that registry
        // before it is destroyed, on every path that destroys one.
        // The marker body is created through the body interface and removed
        // the same way. `cook_standing_capsule` hands its pair over on the one
        // path that returns it and destroys both on every other.
        // Lifetime: `desc`, `settings`, `position` and `rotation` are locals
        // or borrows the creates copy out of before returning; the entry
        // stores copies of the tuning fields, not pointers into them.
        // Threading: the caller is the physics thread and holds
        // `system_lock`, so no `Update2` or destroy runs during the creates.
        // Bounds: the capsule clamps are the C# `MathF.Max` values, taken
        // inside `cook_standing_capsule`; the marker layer is `LAYER_QUERY`,
        // one of the ten configured layers; at most one body is added, against
        // the table the system was created with; the entry this pushes is one
        // of at most `REGION_MAX_CHARACTERS`, checked before this block runs.
        unsafe {
            let (wrapper, inner) = cook_standing_capsule(desc.half_height, desc.radius)?;
            // MakeCharacterSettings (3172) over the `Init` defaults; the
            // cooked wrapper is the one field the settings take from here.
            let mut settings = character_settings(desc, &self.settings);
            settings.base.shape = wrapper.cast_const();
            let character = JPH_CharacterVirtual_Create(
                &settings,
                &position,
                &rotation,
                u64::from(desc.user_data),
                self.system,
            );
            if character.is_null() {
                JPH_Shape_Destroy(wrapper);
                JPH_Shape_Destroy(inner);
                return Err(NativeError::System);
            }
            JPH_CharacterBase_SetMaxSlopeAngle(base(character), desc.max_slope_angle);
            JPH_CharacterVirtual_SetUserData(character, u64::from(desc.user_data));
            // `WireCharacter` (3143): the listener that notes this
            // character's contacts, and the slot its user data carries. The
            // body interface is the no-lock one, as `StepHub`'s is: the
            // locking one would wait on a step that holds it.
            let slot = Box::into_raw(Box::new(CharacterSlot {
                bodies: JPH_PhysicsSystem_GetBodyInterfaceNoLock(self.system),
                listener: std::ptr::null_mut(),
                placed: true,
                struck_by: Vec::new(),
                contacts: Vec::new(),
                contact_drops: 0,
                law,
                // `rec.WantsContactEvents` (3069), from the descriptor: the
                // avatar's half of the Persist gate.
                wants: desc.wants_contact_events,
                step_velocity: [0.0; 3],
                queued: 0,
                report_drops: 0,
            }));
            let listener = new_character_contact_listener(&mut *slot);
            if listener.is_null() {
                // A null listener is an allocation failure, not a bound: the
                // controller and the two shapes leave with it, in the order
                // `RemoveCharacter` destroys them, and the slot after them.
                JPH_CharacterBase_Destroy(base(character));
                JPH_Shape_Destroy(wrapper);
                JPH_Shape_Destroy(inner);
                drop(Box::from_raw(slot));
                return Err(NativeError::System);
            }
            // SAFETY:
            // Ownership: `character` is the controller created above and
            // `listener` the one created from this slot; joltc keeps the
            // listener until it is destroyed or the controller goes, and
            // `remove_character` and `Drop` destroy it in that order.
            // Lifetime: `slot` outlives the controller; the write stores the
            // listener's own address in it.
            // Threading: the caller is the physics thread and holds
            // `system_lock`, so no step runs during the registration.
            // Bounds: one controller and one listener.
            JPH_CharacterVirtual_SetListener(character, listener);
            (*slot).listener = listener;
            // `WireCharacter`'s avatar-vs-avatar half (3157-3161): register in
            // the shared collision so the two capsules push and block, and point
            // the controller at it so Jolt reports the pair's contacts to this
            // listener. `RegionScene::new` refuses a scene whose registry is
            // null, so the address is this scene's one and is alive until its
            // `Drop`, after every controller.
            // SAFETY:
            // Ownership: neither call takes ownership of the controller; the
            // registry holds a borrow of it and the scene holds the registry.
            // Lifetime: `character` is the controller created above and
            // `self.char_vs_char` the registry `new` made; both outlive this
            // call, and `remove_character` takes the controller out of the
            // registry before it destroys it.
            // Threading: the caller is the physics thread and holds
            // `system_lock`, so no step and no other registration runs during
            // it.
            // Bounds: one controller into one registry of at most
            // `REGION_MAX_CHARACTERS`, the bound `add_character` checks at its
            // head.
            JPH_CharacterVsCharacterCollisionSimple_AddCharacter(self.char_vs_char, character);
            JPH_CharacterVirtual_SetCharacterVsCharacterCollision(character, self.char_vs_char);
            let mut marker_id = 0u32;
            let mut marker_slot = 0u32;
            let creation = JPH_BodyCreationSettings_Create3(
                wrapper.cast_const(),
                &position,
                &rotation,
                JPH_MotionType_Kinematic,
                LAYER_QUERY,
            );
            if creation.is_null() {
                // A null creation settings is an allocation failure, not the
                // body table being full: the call answers `System` as the null
                // controller above does, and the body-table bound (`physics.
                // scene-bodies`) is the `INVALID_BODY` path's alone (3099-3105)
                // — reporting it here would name a bound the attempted count
                // had not reached. The controller and the two shapes leave
                // together, controller first as `remove_character` orders them.
                //
                // The registry goes first of all, as `RemoveCharacter` orders
                // it (3770-3771): the controller was added to `_charVsChar`
                // above, and the registry holds a borrow of it that it reads
                // when it collides the pair. Destroying the controller with
                // the borrow left in place would leave the next step colliding
                // against freed memory, and this is the one path in the
                // function that destroys a controller already registered.
                JPH_CharacterVsCharacterCollisionSimple_RemoveCharacter(
                    self.char_vs_char,
                    character,
                );
                JPH_CharacterBase_Destroy(base(character));
                JPH_Shape_Destroy(wrapper);
                JPH_Shape_Destroy(inner);
                return Err(NativeError::System);
            }
            JPH_BodyCreationSettings_SetUserData(creation, u64::from(desc.user_data));
            let id = JPH_BodyInterface_CreateAndAddBody(
                self.bodies,
                creation,
                JPH_Activation_DontActivate,
            );
            JPH_BodyCreationSettings_Destroy(creation);
            if id == INVALID_BODY {
                self.refuse_marker();
            } else {
                marker_id = id;
                self.register_handle(id);
                marker_slot = self.handles.get(&id).copied().unwrap_or(0);
                // Q162 (P3.20c): the record `CreateCharacter` makes for the
                // marker (`JoltPhysicsBackend.cs` 3116, Pin9) is a marker's:
                // `PushContact`'s stamp skips its pairs (1621), as it skips
                // an avatar marker's in C#.
                if let Some(law) = self.sink.law() {
                    law.carry_marker(id);
                }
            }
            handle = self.char_slots.add();
            marker = marker_id;
            self.characters.push(CharacterEntry {
                handle,
                character,
                wrapper,
                inner,
                marker: marker_id,
                marker_handle: marker_slot,
                desired: [0.0; 3],
                jump_requested: false,
                flying: false,
                // The number the frame stamped the seat with, so the two agree
                // from creation and not from the first movement that reaches the
                // entry (Q981).
                generation,
                push: [0.0; 3],
                pending_push: [0.0; 3],
                push_allowance,
                step_velocity: [0.0; 3],
                moved_velocity: [0.0; 3],
                jump_speed: desc.jump_speed,
                mass: desc.mass,
                step_height: desc.step_height,
                carry: [0.0; 3],
                resting: Vec::new(),
                slot,
                loose_at_side: false,
                allow_outside: false,
                buoyancy: 0.0,
                hover: None,
                hover_tau: 0.0,
                hover_carry: 0.0,
                hover_rise: 0.0,
                force_acceleration: [0.0; 3],
                constant_force: ConstantForce::default(),
                // `JoltCharacter` starts its own `_orientation` at the identity
                // (47) and hands that to the descriptor (159), then the
                // presence writes its body rotation as the actor is added to
                // the physical scene (`ScenePresence.cs` 5553). Ferroan's
                // descriptor is built from the pose the avatar was created
                // with, so seeding from it lands the cache where the pin's
                // 5553 write lands it, and the window between the two is one
                // Ferroan never opens: a constant force can only be set by a
                // script that is already running on an avatar in the region.
                orientation: desc.orientation,
                force_carry: [0.0; 3],
                stand_half: desc.half_height + desc.radius,
                capsule_half_height: desc.half_height,
                capsule_radius: desc.radius,
                // `SupportRadius = SupportRadiusOf(desc.CapsuleRadius)`
                // (3072): the same 0.01 floor `BuildStandingCapsule` (3744)
                // puts under the shape it cooked.
                support_radius: at_least(0.01, desc.radius),
                max_slope_angle: desc.max_slope_angle,
                push_strength: desc.push_strength,
                user_data: desc.user_data,
                #[cfg(test)]
                last_extended: None,
            });
        }
        self.note(format!(
            "AddCharacter handle={handle} marker={marker:08X} mass={:08X} slope={:08X} \
             strength={:08X} user={}",
            desc.mass.to_bits(),
            desc.max_slope_angle.to_bits(),
            (at_least(0.0, desc.push_strength) * PUSH_STRENGTH_BASE_NEWTONS).to_bits(),
            desc.user_data,
        ));
        Ok(handle)
    }

    /// The marker's body-table refusal (3099-3105): the character keeps
    /// walking and queries do not see it. C# counts it; the readout reports
    /// it through the body-table bound.
    fn refuse_marker(&self) {
        ferroan_diag::refuse(
            ferroan_diag::PHYSICS_SCENE_BODIES,
            ferroan_diag::Kind::Hard,
            u64::from(self.settings.max_bodies),
            self.held_bodies() as u64 + 1,
            "physics.scene",
        );
    }

    /// `SetCharacterMovement` (3954): the intent the next step reads. C#
    /// drops a non-finite desired velocity and counts it; the thread API
    /// answers that refusal.
    ///
    /// `generation` is `None` on the direct door — [`Physics::set_scene_character_movement`],
    /// the pin's own write, which the seat's owner posts and waits on and which
    /// therefore cannot be older than the entry — and `Some` everywhere the frame
    /// posts, the batched movement and the create's own push alike, each carrying
    /// the actor it belongs to (Q981). The create stamps the entry with the
    /// number the frame stamps the seat with, so the worker's record of a
    /// character is level with the frame's from the first post and not from the
    /// one after it. A batched
    /// movement older than the generation the entry already holds belongs to an
    /// actor this entry has been written under once already, and is dropped
    /// whole: the pin has no such case because it destroys the actor and the
    /// latch goes with it (`ScenePresence.cs` 1821-1836, `JoltCharacter.cs` 56),
    /// while Ferroan keeps the seat and its handle across a sit and a stand that
    /// land between two posts. A dropped movement answers nothing and is not a
    /// refusal — no actor is gone and nothing was mis-addressed, the post is
    /// simply an older one — and the frame pushes every placed stepping seat on
    /// every post, so the actor that replaced it writes its own intent on the
    /// same heartbeat or the next.
    pub(crate) fn set_character_movement(
        &mut self,
        handle: u32,
        desired: [f32; 3],
        jump: bool,
        flying: bool,
        generation: Option<u64>,
    ) -> Result<(), NativeError> {
        if !desired.iter().all(|v| v.is_finite()) {
            return Err(NativeError::Bounds);
        }
        let entry = self.entry_mut(handle)?;
        if let Some(generation) = generation {
            if generation < entry.generation {
                return Ok(());
            }
            entry.generation = generation;
        }
        entry.desired = desired;
        entry.jump_requested = jump;
        entry.flying = flying;
        Ok(())
    }

    /// `SetCharacterBuoyancy` (4428-4434): the attachment's buoyancy on the
    /// wearer, which `StepCharacter` scales gravity by
    /// (`Gravity.Z * (1f - rec.Buoyancy)`, 4118). The pin checks the value
    /// before the table, counts a non-finite one (`CountRejectedNonFinite`
    /// 2044-2045, called at 4430) and leaves the stored one — `store_buoyancy`'s
    /// law (`character.rs`, P3.13a1). This port refuses and leaves the stored
    /// one, and does not move that counter, as `set_character_movement`'s and
    /// `add_character`'s refusals do not either; `set_water_height` is the only
    /// refusal here that counts one (Q114), and docs/found/Q145.md records the
    /// gap. A handle the scene does not hold answers `Body`, as the pin's
    /// `TryGet` miss does.
    pub(crate) fn set_character_buoyancy(
        &mut self,
        handle: u32,
        buoyancy: f32,
    ) -> Result<(), NativeError> {
        if !buoyancy.is_finite() {
            return Err(NativeError::Bounds);
        }
        let entry = self.entry_mut(handle)?;
        entry.buoyancy = buoyancy;
        Ok(())
    }

    /// `ReGroundCharacter` (`JoltPhysicsBackend.cs` 3819-3838): snap the
    /// capsule to `position` and clear what the step carries, so a just-lifted
    /// avatar does not bring its accumulated fall speed into the next step.
    /// C#'s gate is the one `StepCharacter` runs under, so the write is atomic
    /// against the per-step controller update; this port takes `system_lock`
    /// for the same reason, and its callers must not hold it (the terrain
    /// pass below runs after `set_height_map`'s swap lock is released, as the
    /// backend's own gate is taken per write there too). C# checks the
    /// position before the table and counts a non-finite one; this port
    /// refuses it and leaves the character, and does not move that counter,
    /// as the character setters' refusals do not either (docs/found/Q145.md).
    /// The hover carry and rise C# zeroes here (3833-3834) are zeroed too, so a
    /// just-lifted hovering avatar does not bring the spring's accumulated
    /// velocity into the next step (Q174).
    pub(crate) fn re_ground_character(
        &mut self,
        handle: u32,
        position: [f32; 3],
    ) -> Result<(), NativeError> {
        if !position.iter().all(|v| v.is_finite()) {
            return Err(NativeError::Bounds);
        }
        let entry = self.entry_mut(handle)?;
        let ch = entry.character;
        let _guard = system_lock();
        // SAFETY:
        // Ownership: `ch` is this entry's controller, alive until
        // `remove_character` or `Drop`; the setters write its position and
        // velocity.
        // Lifetime: `vec3(position)` and `zero_vec()` are temporaries Jolt
        // copies from.
        // Threading: this call holds `system_lock`, so no `Update2` or
        // destroy runs during the writes; callers must not hold it
        // themselves (the mutex is not reentrant).
        // Bounds: one controller and two finite vectors.
        unsafe {
            JPH_CharacterVirtual_SetPosition(ch, &vec3(position));
            JPH_CharacterVirtual_SetLinearVelocity(ch, &zero_vec());
            // SAFETY:
            // Ownership: `entry.slot` is this character's own allocation,
            // created by `add_character` and freed by `remove_character` or the
            // scene's `Drop`; this is one write to its flag.
            // Lifetime: the entry is alive for the whole call and the slot
            // outlives it.
            // Threading: the caller is the physics thread and holds
            // `system_lock`, so no `ExtendedUpdate` reads the flag during the
            // write.
            // Bounds: one bool.
            (*entry.slot).placed = true;
        }
        entry.moved_velocity = [0.0; 3];
        // `ReGroundCharacter` 3833-3834: the hover spring starts again from
        // rest, as the linear velocity does.
        entry.hover_carry = 0.0;
        entry.hover_rise = 0.0;
        Ok(())
    }

    /// `SetCharacterTransform` (`JoltPhysicsBackend.cs` 3795-3807): the
    /// position set, which the actor's `Position` setter
    /// (`JoltCharacter.cs` 281-293, the teleport or direct set ScenePresence
    /// writes) forwards while the character is valid. The pin checks the
    /// position finite and the orientation usable (`IsFinite`/`IsUsable`
    /// 2033-2041) before it takes the table and counts a refused one
    /// (`CountRejectedNonFinite` 2044-2045, called at 3797); this port refuses
    /// it with `Bounds` and leaves the character, and does not move that
    /// counter, as the character setters' refusals do not either
    /// (docs/found/Q145.md). A handle the scene does not hold answers `Body`,
    /// as the pin's `TryGet` miss does.
    ///
    /// Under the gate `StepCharacter` runs under — this port's `system_lock`,
    /// for the reason [`Self::re_ground_character`] states — a record with a
    /// live controller takes the position and the rotation and is marked
    /// `Placed`, so the next step reads the placed set-out (4287-4292) and
    /// `SetClear` (4335-4343). The setter writes no velocity: a position set
    /// carries the velocity the character had, and the un-bury that clears it
    /// is [`Self::re_ground_character`].
    ///
    /// The call also stands for the pin's `Orientation` setter
    /// (`JoltCharacter.cs` 328-338): it caches the facing this entry keeps and
    /// re-pushes a local constant force with it, which is the only reason the
    /// entry carries one rather than reading the controller's rotation back.
    pub(crate) fn set_character_transform(
        &mut self,
        handle: u32,
        position: [f32; 3],
        orientation: [f32; 4],
    ) -> Result<(), NativeError> {
        if !position.iter().all(|v| v.is_finite()) || !usable_orientation(orientation) {
            return Err(NativeError::Bounds);
        }
        let index = self
            .characters
            .iter()
            .position(|entry| entry.handle == handle)
            .ok_or(NativeError::Body)?;
        // `JoltCharacter.Orientation`'s setter (328-338) caches the facing and
        // re-pushes a local constant force with it, and the comment above it
        // (324-327) is why the pin does not simply read the controller's
        // rotation back: a vertical capsule is radially symmetric, so pushing a
        // transform on every turn would re-seat the position and fight the
        // drain. This seam carries the position and the facing in one call, so
        // it is the one place Ferroan learns a facing, and it stands for both
        // of the pin's setters: `Position` (281-293) forwards the transform
        // with the orientation the actor holds, and `Orientation` turns a local
        // force. The cadence differs and is recorded in docs/found/Q464.md:
        // the pin's presence writes `PhysicsActor.Orientation` on every update
        // (`ScenePresence.cs` 974, 5553), while Ferroan's frame posts a
        // transform only for a pose whose position moved
        // (`crates/ferroan-scene/src/frame/character.rs`).
        self.characters[index].orientation = orientation;
        if self.characters[index].constant_force.local
            && self.characters[index].constant_force.force != [0.0; 3]
        {
            self.push_constant_force(index);
        }
        let entry = &mut self.characters[index];
        let ch = entry.character;
        let _guard = system_lock();
        // SAFETY:
        // Ownership: `ch` is this entry's controller, alive until
        // `remove_character` or `Drop`; the setters write its pose.
        // `entry.slot` is this character's own allocation, created by
        // `add_character` and freed by `remove_character` or the scene's
        // `Drop`; the last line is one write to its flag.
        // Lifetime: `vec3(position)` and `quat(orientation)` are temporaries
        // Jolt copies from, and the entry is alive for the whole call while
        // the slot outlives it.
        // Threading: this call holds `system_lock`, so no `Update2`, no
        // `ExtendedUpdate` and no destroy runs during the writes; callers must
        // not hold it themselves (the mutex is not reentrant). The slot is the
        // listener's own block, so the callback reads the flag this writes on
        // the same thread and never across one.
        // Bounds: one controller, two finite usable vectors and one bool.
        unsafe {
            JPH_CharacterVirtual_SetPosition(ch, &vec3(position));
            JPH_CharacterVirtual_SetRotation(ch, &quat(orientation));
            (*entry.slot).placed = true;
        }
        Ok(())
    }

    /// `SetCharacterMass` (3904-3912): the record's own mass, which
    /// `StepCharacter` hands the controller at its next step
    /// (`rec.Flying ? FlyingCharacterMass : rec.Mass`, 4260-4262). The pin
    /// checks the value before the table, counts a non-finite or a
    /// non-positive one (`CountRejectedNonFinite`, called at 3906) and leaves
    /// the stored mass; the controller's own mass is not written here, so a
    /// size change whose supporting radius does not move leaves the controller
    /// carrying the old mass until its next step — `avatar-size.txt`'s
    /// `radius-kept` case records exactly that. This port refuses and leaves
    /// the stored one, and does not move that counter, as
    /// `set_character_movement`'s and `set_character_buoyancy`'s refusals do
    /// not either (docs/found/Q145.md). A handle the scene does not hold
    /// answers `Body`, as the pin's `TryGet` miss does.
    pub(crate) fn set_character_mass(&mut self, handle: u32, mass: f32) -> Result<(), NativeError> {
        // The pin's guard, verbatim at 3906: `!float.IsFinite(mass) ||
        // !(mass > 0f)`. The first arm refuses a NaN and both infinities;
        // the second refuses a zero and every negative — `!(mass > 0f)` is
        // true for all of them, and for a NaN too, which the first arm has
        // already caught. The port's two arms refuse exactly that set.
        if !mass.is_finite() || mass <= 0.0 {
            return Err(NativeError::Bounds);
        }
        let entry = self.entry_mut(handle)?;
        entry.mass = mass;
        Ok(())
    }

    /// `SetCharacterShape` (3867-3902): the avatar's new capsule, on its live
    /// controller and on its query marker. The pin checks both floats before
    /// the table and counts a non-finite one (3869); this port refuses and
    /// leaves the character alone, and does not move that counter, as the
    /// character setters' refusals do not either (docs/found/Q145.md).
    ///
    /// Under the locks the pin takes (3870-3871: `_characterGate` inside
    /// `_simLock`, because `CharacterVirtual::SetShape` draws on the
    /// joltc TempAllocator at `joltc.cpp:8223`) this port takes
    /// `system_lock`, the one lock its whole native surface is under. The
    /// swap runs at [`CHARACTER_SHAPE_MAX_PENETRATION_DEPTH`], the pin's
    /// `float.MaxValue` (3862): at that depth Jolt exchanges the shape and
    /// touches no allocator (CharacterVirtual.cpp:1550 at v5.6.0), which is
    /// what lets the call run off the step thread at all.
    ///
    /// On a swap the old shape pair leaves and the record's copies, the
    /// stand half and the marker's shape take the new ones (3884-3889) — the
    /// marker keeps its body id, so a query finds the avatar at its new size
    /// and no longer at its old one. A radius that moved rebuilds the
    /// controller, because `CharacterVirtual` takes its supporting volume only
    /// at creation (3893-3894). On a refused swap the pin disposes the pair it
    /// built and keeps the old shape (3896-3900); so does this port, and it
    /// answers `Ok` as the pin's `void` does.
    ///
    /// The caller must not hold `system_lock` (the mutex is not reentrant).
    pub(crate) fn set_character_shape(
        &mut self,
        handle: u32,
        half_height: f32,
        radius: f32,
    ) -> Result<(), NativeError> {
        if !half_height.is_finite() || !radius.is_finite() {
            return Err(NativeError::Bounds);
        }
        let index = self
            .characters
            .iter()
            .position(|entry| entry.handle == handle)
            .ok_or(NativeError::Body)?;
        let _guard = system_lock();
        // SAFETY:
        // Ownership: `cook_standing_capsule` hands the pair over on its one
        // success path and destroys both on every failure path of its own.
        // This block only cooks and swaps; the pair it returns is the caller's
        // from here, and the pair a refused swap built is destroyed below.
        // Lifetime: `half_height` and `radius` are copied floats. The
        // controller holds the wrapper by native reference from the swap on,
        // and the entry and the marker body keep it alive until
        // `remove_character`.
        // Threading: this call holds `system_lock`, so no `Update2`, no other
        // character phase and no destroy runs during the swap; callers must
        // not hold it themselves (the mutex is not reentrant).
        // Bounds: two finite floats under the pin's 0.01 floor; one
        // controller, one shape and one layer each, all of this scene's, and
        // `LAYER_AVATAR` is one of the ten configured.
        let (wrapper, inner, swapped) = unsafe {
            let (wrapper, inner) = cook_standing_capsule(half_height, radius)?;
            let swapped = JPH_CharacterVirtual_SetShape(
                self.characters[index].character,
                wrapper.cast_const(),
                CHARACTER_SHAPE_MAX_PENETRATION_DEPTH,
                LAYER_AVATAR,
                self.system,
                std::ptr::null(),
                std::ptr::null(),
            );
            (wrapper, inner, swapped)
        };
        if !swapped {
            // SAFETY: the refused swap's pair is this block's alone — the
            // entry still holds its own, untouched, exactly as 3896-3900
            // leaves it. Ownership, lifetime, threading and bounds are as in
            // the block above, and neither destroy runs twice.
            unsafe {
                JPH_Shape_Destroy(wrapper);
                JPH_Shape_Destroy(inner);
            }
            return Ok(());
        }
        let entry = &mut self.characters[index];
        // SAFETY: the entry's own pair leaves here and the new one takes its
        // place, so each of the four is destroyed exactly once — the old two
        // by this call, the new two by `remove_character` or `Drop`. Ownership,
        // lifetime, threading and bounds are as in the block above.
        unsafe {
            JPH_Shape_Destroy(entry.wrapper);
            JPH_Shape_Destroy(entry.inner);
            entry.wrapper = wrapper;
            entry.inner = inner;
        }
        entry.capsule_half_height = half_height;
        entry.capsule_radius = radius;
        // `JoltCharacter.StandHalf` (90) is the actor's own sum of the two
        // fields the setter just wrote (399), and the terrain-edit lift reads
        // it (`ReGroundAvatarsOnTerrainChange`, `JoltScene.cs` 3672-3689).
        entry.stand_half = half_height + radius;
        // The query marker carries the capsule too (3890-3892): queries find
        // the avatar at its new size. The body id does not change, so the old
        // shape is gone from it rather than joined by a new one.
        if entry.marker != 0 {
            // SAFETY: the marker body is this scene's, created by
            // `add_character` (3091-3097) and destroyed by `remove_character`,
            // and the id is one of its own or zero, which the test excludes.
            // `wrapper` is the shape the entry now owns and the body
            // native-references, as at creation; `false` is the pin's
            // `updateMassProperties` and `DontActivate` its activation.
            // Ownership, lifetime, threading and bounds are as in the block
            // above.
            unsafe {
                JPH_BodyInterface_SetShape(
                    self.bodies,
                    entry.marker,
                    wrapper.cast_const(),
                    false,
                    JPH_Activation_DontActivate,
                );
            }
        }
        if at_least(0.01, radius) != entry.support_radius {
            Self::replace_character_for_support_radius(
                entry,
                &self.settings,
                self.system,
                self.char_vs_char,
            );
        }
        Ok(())
    }

    /// `ReplaceCharacterForSupportRadius` (3917-3932): build the avatar's
    /// controller again from the record's current state, over the supporting
    /// plane its present radius gives. The new one is made before the old is
    /// let go, so a failure leaves the avatar as it was; the pin's own failure
    /// path is a throw out of `new CharacterVirtual` inside a `lock`, which
    /// would leave the record's controller pointing at a shape pair the swap
    /// had already replaced. This port keeps the old controller instead — it
    /// now carries the new shape, so nothing leaks and `remove_character`
    /// still destroys all of it — and answers nothing, as the pin's method is
    /// `void`. **D257** records the divergence and why the port cannot throw;
    /// docs/found/Q151.md carries it beside the row's measurements.
    ///
    /// `WireCharacter`'s re-wire is this function's last act (3927-3931): the
    /// old controller leaves the avatar-vs-avatar registry, the listener goes
    /// back on the replacement, and the replacement takes the old controller's
    /// place in the registry. Q814 (P3.14c2) lands it; before that row the
    /// resized avatar kept no listener at all, because
    /// `CharacterVirtual::mListener` is a raw pointer the controller does not
    /// own (`vendor/JoltPhysics/Jolt/Physics/Character/CharacterVirtual.h` 693)
    /// and nothing re-attached it. The caller holds `system_lock`.
    fn replace_character_for_support_radius(
        entry: &mut CharacterEntry,
        scene: &super::SceneSettings,
        system: *mut JPH_PhysicsSystem,
        char_vs_char: *mut JPH_CharacterVsCharacterCollision,
    ) {
        let old = entry.character;
        let mut position = zero_vec();
        let mut rotation = identity_quat();
        let mut velocity = zero_vec();
        // SAFETY:
        // Ownership: `old` is this entry's controller and is destroyed below;
        // the replacement takes its place in the entry, whose destroys are
        // `remove_character` and `Drop`.
        // Lifetime: the three getters copy out; nothing stored points at the
        // temporaries.
        // Threading: the caller holds `system_lock`, so no step or destroy
        // runs between the reads and the create.
        // Bounds: one controller, one vector and one quaternion each.
        unsafe {
            JPH_CharacterVirtual_GetPosition(old, &mut position);
            JPH_CharacterVirtual_GetRotation(old, &mut rotation);
            JPH_CharacterVirtual_GetLinearVelocity(old, &mut velocity);
        }
        let mut settings = character_settings_for(
            entry.capsule_radius,
            entry.max_slope_angle,
            entry.mass,
            entry.push_strength,
            scene,
        );
        settings.base.shape = entry.wrapper.cast_const();
        // SAFETY:
        // Ownership: the controller this returns is the replacement and
        // nothing else takes it — on null the caller leaves `old` in the entry
        // and destroys nothing here; below, the replacement is stored in the
        // entry and `old` is destroyed once, after it is fully wired.
        // Lifetime: `settings` is a local the create copies out of, including
        // the `base.shape` pointer, which is `entry.wrapper` — the shape the
        // entry owns and the marker body native-references, so it outlives the
        // new controller. `position`, `rotation` and `user_data` are copied
        // values.
        // Threading: the caller holds `system_lock`, so no `Update2`, no step
        // and no destroy runs during the create; callers must not hold it
        // themselves (the mutex is not reentrant).
        // Bounds: one controller, one scene, one shape each, all of this
        // scene's; the settings come from `character_settings_for`, which
        // applies the pin's own 0.01 floor and the scene's layer mask.
        let replacement = unsafe {
            JPH_CharacterVirtual_Create(
                &settings,
                &position,
                &rotation,
                u64::from(entry.user_data),
                system,
            )
        };
        if replacement.is_null() {
            return;
        }
        // SAFETY:
        // Ownership: the replacement was created here and the entry takes it;
        // `old` is destroyed once, after the replacement is fully wired, in
        // the pin's order (3927-3929). The registry takes a borrow of each
        // controller and owns neither: `old` leaves it before the destroy and
        // `replacement` enters it after, so no borrow outlives what it names.
        // `entry.slot` and the listener behind `(*entry.slot).listener` are
        // untouched by this block — the listener is one object re-attached to a
        // second controller, not a second listener — so the slot's own
        // `listener` field stays correct and `remove_character` still destroys
        // it exactly once.
        // Lifetime: `settings` is a local the create copies out of; the shape
        // it points at is `entry.wrapper`, which outlives the call. `char_vs_char`
        // is this scene's registry, alive until `Drop`. `character` is live for
        // every call below: `old` until its destroy and `replacement` after it.
        // Threading: the caller holds `system_lock`, so no `Update2`, no step,
        // no destroy and no character callback runs during the block — which is
        // what makes it safe to move a controller between the registry and the
        // listener while the scene is live.
        // Bounds: one controller, one slope angle, one user data, one vector,
        // one listener and one registry, against at most `REGION_MAX_CHARACTERS`.
        unsafe {
            JPH_CharacterBase_SetMaxSlopeAngle(base(replacement), entry.max_slope_angle);
            JPH_CharacterVirtual_SetUserData(replacement, u64::from(entry.user_data));
            JPH_CharacterVirtual_SetLinearVelocity(replacement, &velocity);
            JPH_CharacterVsCharacterCollisionSimple_RemoveCharacter(char_vs_char, old);
            JPH_CharacterBase_Destroy(base(old));
            // `WireCharacter(rec, replacement)` (3931): the listener back on
            // the replacement, and the replacement in the registry.
            JPH_CharacterVirtual_SetListener(replacement, (*entry.slot).listener);
            JPH_CharacterVsCharacterCollisionSimple_AddCharacter(char_vs_char, replacement);
            JPH_CharacterVirtual_SetCharacterVsCharacterCollision(replacement, char_vs_char);
        }
        entry.character = replacement;
        entry.support_radius = at_least(0.01, entry.capsule_radius);
    }

    /// `ReGroundAvatarsOnTerrainChange` (`JoltScene.cs` 3672-3689): after a
    /// terrain edit, lift every avatar now below the new surface onto it.
    /// The decision is `TryComputeUnbury`'s (3629-3633) over the just-cooked
    /// field, and the write is `ReGroundCharacter`'s. Flying avatars are
    /// lifted too — a buried flyer cannot rise through the solid heightfield
    /// above it (3669-3670) — and the pass only lifts: a lowered terrain
    /// leaves an avatar above the surface, to settle by normal gravity
    /// (3605-3607). Callers must not hold `system_lock`: the pose snapshot
    /// takes it, and each write takes it again through
    /// [`Self::re_ground_character`], as the backend's gate does per write.
    pub(crate) fn re_ground_on_terrain_change(&mut self) {
        // The snapshot C# takes under `_avatars` before it writes any of
        // them (3674-3675), with the seat each buried avatar would take:
        // the pose is a native read, so it runs under the lock, and the
        // field the seat reads is retained scene state.
        let seats: Vec<(u32, [f32; 3])> = {
            let _guard = system_lock();
            self.characters
                .iter()
                .filter_map(|entry| {
                    let position = position_of(entry.character);
                    let terrain_z = self.terrain_height_at(position[0], position[1]);
                    // The feet offset: the `AddAvatar` parameter
                    // (`JoltScene.cs` 1053) has no writer in this port. The
                    // harness's own avatars carry zero (Harness.cs 614),
                    // which is what the seat formula here uses; the
                    // production seam carries the real gap when the region
                    // path to a character is wired (docs/found/Q147.md).
                    crate::character::try_compute_unbury(
                        position[2],
                        terrain_z,
                        entry.stand_half,
                        0.0,
                        crate::character::TERRAIN_UNBURY_EPS,
                    )
                    .map(|seat| (entry.handle, [position[0], position[1], seat]))
                })
                .collect()
        };
        for (handle, seat) in seats {
            // The write cannot refuse on a seat this port computed: the
            // field is finite (the swap cooked it), the stand half is finite
            // (`add_character` refused a non-finite descriptor) and the pose
            // came from the controller.
            let _ = self.re_ground_character(handle, seat);
        }
    }

    /// `RemoveCharacter` (3760): the list entry leaves, then the marker body
    /// (it native-refs the shared wrapper), then the controller (it holds a
    /// ref to the system), then the two shapes. The avatar-vs-avatar registry
    /// and the contact rows' bookkeeping go with their rows.
    pub(crate) fn remove_character(&mut self, handle: u32) -> Result<(), NativeError> {
        let index = self
            .characters
            .iter()
            .position(|entry| entry.handle == handle)
            .ok_or(NativeError::Body)?;
        let entry = self.characters.remove(index);
        let _guard = system_lock();
        // SAFETY:
        // Ownership: the entry left `characters`; this is the one destroy of
        // its marker body, controller and both shapes. The marker body is
        // destroyed first because it native-references the wrapper, and the
        // controller before the shapes because it holds a reference to the
        // system.
        // Lifetime: `bodies` and `system` live until `Drop`, which is after
        // this call.
        // Threading: the caller is the physics thread and holds
        // `system_lock`.
        // Bounds: the ids are ones this scene created.
        unsafe {
            // `_charVsChar.Remove(rec.Character)` (`JoltPhysicsBackend.cs`
            // 3770-3771, Pin9), before the controller goes: the registry holds
            // a borrow of it and reads that borrow when it collides the pair,
            // so a character left in it is a dangling pointer the next step
            // dereferences. The pin removes it from the list and the registry
            // before it destroys the marker body, and this keeps that order.
            // SAFETY:
            // Ownership: the call drops the registry's borrow and takes none of
            // the controller; `entry.character` is destroyed below, once.
            // Lifetime: `self.char_vs_char` is this scene's registry, alive
            // until `Drop`, which runs after this call.
            // Threading: the caller is the physics thread and holds
            // `system_lock`, so no step and no callback reads the registry
            // during the removal.
            // Bounds: one controller of at most `REGION_MAX_CHARACTERS`.
            JPH_CharacterVsCharacterCollisionSimple_RemoveCharacter(
                self.char_vs_char,
                entry.character,
            );
            if entry.marker != 0 {
                JPH_BodyInterface_RemoveAndDestroyBody(self.bodies, entry.marker);
            }
            JPH_CharacterBase_Destroy(base(entry.character));
            JPH_Shape_Destroy(entry.wrapper);
            JPH_Shape_Destroy(entry.inner);
            // SAFETY:
            // Ownership: `entry.slot` is this character's own raw allocation,
            // created by `add_character` with `Box::into_raw`; this is its one
            // free, and the entry left `characters` above so no other path can
            // reach it. Its listener was created from the same address and is
            // destroyed first, so no callback reads a freed slot.
            // Lifetime: the controller is already destroyed, so no
            // `ExtendedUpdate` can run and fire the listener.
            // Threading: the caller is the physics thread and holds
            // `system_lock`.
            // Bounds: one allocation and one listener.
            if !(*entry.slot).listener.is_null() {
                JPH_CharacterContactListener_Destroy((*entry.slot).listener);
            }
            drop(Box::from_raw(entry.slot));
        }
        if entry.marker != 0 {
            self.release_handle(entry.marker);
            // Q162 (P3.20c): the marker's record dies with the body, as
            // `RemoveBody` removes one (`JoltPhysicsBackend.cs` 2241, Pin9),
            // so a recycled id never inherits the marker flag.
            if let Some(law) = self.sink.law() {
                law.retire_stamp(entry.marker);
            }
        }
        self.char_slots.remove(handle);
        self.note(format!("RemoveCharacter handle={handle}"));
        Ok(())
    }

    /// Test read-out: the `ExtendedUpdateSettings` the last step handed
    /// `CharacterVirtual.ExtendedUpdate` for this character (4250-4264), or
    /// `None` when the scene holds no such character or it has not stepped
    /// yet. The pin keeps no copy of them — `ext` is a local at 4250 and its
    /// one per-step event carries no setting — so this is the only way a
    /// recording's `ext_*` fields can be met by what the port really passes
    /// instead of by a second derivation of 4249 in the test.
    #[cfg(test)]
    pub(crate) fn read_character_extended_update(
        &self,
        handle: u32,
    ) -> Option<JPH_ExtendedUpdateSettings> {
        let _guard = system_lock();
        self.characters
            .iter()
            .find(|entry| entry.handle == handle)
            .and_then(|entry| entry.last_extended)
    }

    /// Test read-out: the movement intent the record holds for this character
    /// and the two flags that went with it (5550-5554), or `None` when the
    /// scene holds no such character. Q574's guard recording compares the three
    /// fields `SetCharacterMovement` (3954-3966) writes against this, so a
    /// refusal is met by what the port really stored and not by a second copy
    /// of the check inside the test.
    #[cfg(test)]
    pub(crate) fn read_character_desired(&self, handle: u32) -> Option<([f32; 3], bool, bool)> {
        let _guard = system_lock();
        self.characters
            .iter()
            .find(|entry| entry.handle == handle)
            .map(|entry| (entry.desired, entry.jump_requested, entry.flying))
    }

    /// Test read-out: the velocity the record carries from an arrival
    /// (`rec.Carry`), or `None` when the scene holds no such character.
    /// `SetCharacterCarry` (3989-3997) writes it and `RelaxArrivalCarry`
    /// (4008-4021) is the only other writer, so a test that reads it through
    /// here meets what the port really stored and not a second derivation of
    /// 3995 inside the test — the same reason [`Self::read_character_desired`]
    /// exists for Q574's guard recording.
    ///
    /// Gated on the crate's `test-support` feature as well as on `cfg(test)`
    /// because Q511b's caller is in `crates/ferroan-scene`, behind
    /// `Physics::scene_character_carry`, which that feature exposes.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn read_character_carry(&self, handle: u32) -> Option<[f32; 3]> {
        let _guard = system_lock();
        self.characters
            .iter()
            .find(|entry| entry.handle == handle)
            .map(|entry| entry.carry)
    }

    /// Test read-out: the controller's mass (4260-4262's `ch.Mass`), the
    /// record's own `Mass` and its `Flying` flag, or `None` when the scene
    /// holds no such character. The pin's probe reflects the same three off
    /// the record and the controller (`avatar-mass.txt`), so this is the only
    /// way the recording's `mass_after`, `rec_mass` and `rec_flying` lines can
    /// be met by what the port really carries instead of by a second
    /// derivation of 4260 inside the test.
    #[cfg(test)]
    pub(crate) fn read_character_mass(&self, handle: u32) -> Option<(f32, f32, bool)> {
        let _guard = system_lock();
        self.characters
            .iter()
            .find(|entry| entry.handle == handle)
            .map(|entry| {
                // SAFETY:
                // Ownership: `entry.character` was created by `add_character`
                // and is destroyed by `remove_character` or `Drop`; nothing
                // else touches it between two steps.
                // Lifetime: the getter copies a float out; no pointer escapes.
                // Threading: the caller holds `system_lock`, so no step runs
                // during the read.
                // Bounds: one controller of this scene.
                let mass = unsafe { JPH_CharacterVirtual_GetMass(entry.character) };
                (mass, entry.mass, entry.flying)
            })
    }

    /// Test read-out: the controller's max-slope cosine and its max
    /// strength — the two settings `MakeCharacterSettings` (3172) writes from
    /// the tuning it is handed (`MaxSlopeAngle` at 3178, `MaxStrength` as
    /// `MathF.Max(0f, pushStrength) * PushStrengthBaseNewtons` at 3180, over
    /// the 100 N at 714), and the two `ReplaceCharacterForSupportRadius`
    /// (3917-3932) re-derives from the record's own copies at 3920 and
    /// re-writes on the replacement at 3923 — or `None` when the scene holds
    /// no such character. The recording's size cases read no slope or
    /// strength line, so this is the only read-out of what a rebuild carries.
    #[cfg(test)]
    pub(crate) fn read_character_tuning(&self, handle: u32) -> Option<(f32, f32)> {
        let _guard = system_lock();
        self.characters
            .iter()
            .find(|entry| entry.handle == handle)
            .map(|entry| {
                // SAFETY:
                // Ownership: `entry.character` was created by `add_character`
                // or by `replace_character_for_support_radius` and is
                // destroyed by `remove_character`, by a further rebuild, or
                // by `Drop`; nothing else touches it between two steps.
                // Lifetime: the two getters copy a float out; no pointer
                // escapes.
                // Threading: the caller holds `system_lock`, so no step or
                // rebuild runs during the read.
                // Bounds: one controller of this scene.
                unsafe {
                    let cos_slope = JPH_CharacterBase_GetCosMaxSlopeAngle(base(entry.character));
                    let strength = JPH_CharacterVirtual_GetMaxStrength(entry.character);
                    (cos_slope, strength)
                }
            })
    }

    /// Test read-out: the record's two push fields for one character — the
    /// pending push [`Self::add_character_impulse`] has banked and the allowance
    /// left to spend on it — or `None` when the scene holds no such character.
    /// Q468's `add_character_force` tests read this to tell a push from no
    /// push: a refusal that banked nothing and an ask the guard never reached
    /// both leave the controller's velocity at the same zero, so only the
    /// record tells a no-op from a push that was never asked for.
    ///
    /// Both fields are the record's own, so this touches no controller and
    /// carries no `unsafe`, unlike the read-outs above it. The tests that read
    /// it compare bits, as `apply_pushes_matches_the_recording` reads its
    /// record: the division and the unit-length scaling are exact, so a
    /// difference of one ulp is the failure they exist to catch.
    #[cfg(test)]
    pub(crate) fn read_character_push_state(&self, handle: u32) -> Option<([f32; 3], f32)> {
        let _guard = system_lock();
        self.characters
            .iter()
            .find(|entry| entry.handle == handle)
            .map(|entry| (entry.pending_push, entry.push_allowance))
    }

    /// Test read-out: the record's and the controller's shape state for one
    /// character, or `None` when the scene holds no such character. The pin's
    /// size probe reflects the same fields off the record and the controller
    /// (`avatar-size.txt`), so the recording's `before_*` and `after_*` lines
    /// compare against what the port really carries — the two capsule fields,
    /// the supporting radius, both masses, the stand half, the marker's body
    /// and handle, the controller's id and the supporting plane it was built
    /// over — instead of against a second derivation of 3867-3902 inside the
    /// test.
    #[cfg(test)]
    pub(crate) fn read_character_shape(&self, handle: u32) -> Option<SceneCharacterShape> {
        let _guard = system_lock();
        self.characters
            .iter()
            .find(|entry| entry.handle == handle)
            .map(|entry| {
                // SAFETY:
                // Ownership: `entry.character` was created by `add_character`
                // or by `replace_character_for_support_radius` and is
                // destroyed by `remove_character`, by a further rebuild, or by
                // `Drop`; nothing else touches it between two steps.
                // Lifetime: the four getters copy out; the plane is a local
                // the struct copies a float from, so no pointer escapes.
                // Threading: the caller holds `system_lock`, so no step or
                // rebuild runs during the read.
                // Bounds: one controller, one plane of three floats and one
                // id, all of this scene's.
                unsafe {
                    let controller_mass = JPH_CharacterVirtual_GetMass(entry.character);
                    let controller_id = JPH_CharacterVirtual_GetID(entry.character);
                    let mut plane = JPH_Plane {
                        normal: zero_vec(),
                        distance: 0.0,
                    };
                    JPH_CharacterBase_GetSupportingVolume(base(entry.character), &mut plane);
                    SceneCharacterShape {
                        capsule_half_height: entry.capsule_half_height,
                        capsule_radius: entry.capsule_radius,
                        support_radius: entry.support_radius,
                        mass: entry.mass,
                        controller_mass,
                        stand_half: entry.stand_half,
                        marker_body: entry.marker,
                        marker_handle: entry.marker_handle,
                        user_data: entry.user_data,
                        controller_id,
                        support_plane_distance: plane.distance,
                    }
                }
            })
    }

    /// Test read-out: the controller's pose and its raw ground id for one
    /// character, or `None` when the scene holds no such character. Q150's
    /// position probe reflects the same fields off the pin's controller
    /// (`avatar-position.txt`), so the recording's transform writes, its
    /// carried and cleared velocities and its ground comparisons read back
    /// through the getters below instead of through a second derivation of
    /// 3795-3807 and 3819-3839 inside the test.
    #[cfg(test)]
    pub(crate) fn read_character_pose(&self, handle: u32) -> Option<PoseReadout> {
        let _guard = system_lock();
        self.characters
            .iter()
            .find(|entry| entry.handle == handle)
            .map(|entry| {
                // SAFETY:
                // Ownership: `entry.character` was created by `add_character`
                // and is destroyed by `remove_character` or by `Drop`; nothing
                // else touches it between two steps.
                // Lifetime: the getters copy out into locals; no pointer
                // escapes.
                // Threading: this call holds `system_lock`, so no step or
                // destroy runs during the read.
                // Bounds: one controller, two vectors, one quaternion and one
                // id, all of this scene's.
                unsafe {
                    let mut position = zero_vec();
                    let mut rotation = identity_quat();
                    let mut velocity = zero_vec();
                    JPH_CharacterVirtual_GetPosition(entry.character, &mut position);
                    JPH_CharacterVirtual_GetRotation(entry.character, &mut rotation);
                    JPH_CharacterVirtual_GetLinearVelocity(entry.character, &mut velocity);
                    let ground = JPH_CharacterBase_GetGroundBodyId(base(entry.character));
                    PoseReadout {
                        position: arr3(position),
                        rotation: [rotation.x, rotation.y, rotation.z, rotation.w],
                        linear_velocity: arr3(velocity),
                        // Raw, as the pin's trace and state name it: the
                        // invalid id (u32::MAX) when the controller has
                        // touched no ground.
                        ground,
                    }
                }
            })
    }

    /// The drain's readout (4079) for every character, in step order.
    pub(crate) fn character_states(&self) -> Result<Vec<SceneCharacterState>, NativeError> {
        let _guard = system_lock();
        Ok(self.character_states_locked())
    }

    /// [`Self::character_states`] with the lock already held, so a caller that
    /// clamps what it read can hold one lock across both.
    ///
    /// Infallible, and it never was not: the read is a getter per field of a
    /// controller this scene made and holds, with no value from outside and no
    /// refusal path, so the `Result` it returned could only ever be `Ok`.
    /// [`Self::capture_step_record`] reads it between two steps of a recording
    /// heartbeat, where a dropped step would leave a hole in the record Q909's
    /// second FIX asks to close; taking the `Result` off the shared read makes
    /// "no step is lost to a read that cannot fail" a fact of the types and not
    /// a comment beside one.
    fn character_states_locked(&self) -> Vec<SceneCharacterState> {
        let mut out = Vec::with_capacity(self.characters.len());
        for entry in &self.characters {
            // SAFETY:
            // Ownership: `entry.character` and `entry.marker` were created by
            // `add_character` and are destroyed by `remove_character` or
            // `Drop`; nothing else touches them between two steps.
            // Lifetime: the out-params are locals; the getters copy out.
            // Threading: the physics thread holds `system_lock`, so no
            // `Update2` runs during the reads.
            // Bounds: one controller and one body id from this system; the
            // handle map lookup is a `BTreeMap` get.
            unsafe {
                let mut position = zero_vec();
                let mut normal = zero_vec();
                JPH_CharacterVirtual_GetPosition(entry.character, &mut position);
                JPH_CharacterBase_GetGroundNormal(base(entry.character), &mut normal);
                let ground = JPH_CharacterBase_GetGroundBodyId(base(entry.character));
                let ground_state = JPH_CharacterBase_GetGroundState(base(entry.character));
                let supported = JPH_CharacterBase_IsSupported(base(entry.character));
                let mut marker = zero_vec();
                if entry.marker != 0 {
                    JPH_BodyInterface_GetPosition(self.bodies, entry.marker, &mut marker);
                }
                let active = JPH_PhysicsSystem_GetNumActiveBodies(self.system, JPH_BodyType_Rigid);
                out.push(SceneCharacterState {
                    position: arr3(position),
                    linear_velocity: entry.moved_velocity,
                    asked_velocity: entry.step_velocity,
                    desired_velocity: entry.desired,
                    ground: self.handles.get(&ground).copied().unwrap_or(0),
                    // The pin reports false with no ground record (4091-4092:
                    // `groundRec != null && …`); an airborne character's ground
                    // id is the invalid body, which equals an unset `terrain_body`
                    // in a scene with no terrain yet.
                    ground_is_terrain: ground != INVALID_BODY && ground == self.terrain_body,
                    supported,
                    sliding: ground_state == JPH_GroundState_OnSteepGround,
                    ground_normal: arr3(normal),
                    ground_state: ground_state as u8,
                    marker: arr3(marker),
                    marker_handle: entry.marker_handle,
                    marker_body: entry.marker,
                    active,
                    // SAFETY: `entry.slot` is this character's own allocation,
                    // created by `add_character` and freed by
                    // `remove_character` or `Drop`; the physics thread holds
                    // `system_lock`, so no callback writes the flag during the
                    // read. One bool.
                    placed: (*entry.slot).placed,
                    user_data: entry.user_data,
                });
            }
        }
        out
    }

    /// Whether [`Self::advance`] captures each step it runs, one readout per
    /// character per step, into [`Self::step_records`] (Q909's second FIX).
    ///
    /// The dispatch sets this before every advance and sets it `false` on every
    /// heartbeat that carries no character job, so the flag never outlives the
    /// heartbeat that asked for it and a region nobody reads the record for pays
    /// no capture. It is the scene's own field and not an argument of `advance`
    /// because the pin's equivalent is one too: `m_stepLog`, read once at
    /// `Initialise` (`JoltScene.cs` 432-436 at Pin10) and read inside
    /// `SimulateSubsteps`' step loop at every step it runs.
    pub(crate) fn set_step_record(&mut self, record: bool) {
        self.step_record = record;
    }

    /// The record's captured steps, in step order, and the buffer left empty.
    ///
    /// The thread takes them after the advance that filled them and before it
    /// drains the last step's states, which is the order the two halves of one
    /// heartbeat's record are written in. [`Self::advance`] empties the buffer
    /// at its top as well, so an advance that failed — and whose heartbeat
    /// therefore answered a refusal and took nothing — leaves nothing behind for
    /// the next one to pick up and number its own steps after.
    pub(crate) fn take_step_records(&mut self) -> Vec<StepRecord> {
        std::mem::take(&mut self.step_records)
    }

    /// One step's readout for every character, into [`Self::step_records`].
    ///
    /// Runs between two steps of an advance that was told to record: after the
    /// step's own `Update2` and before the next one's controllers, which is the
    /// instant the pin's `TryGetCharacterState` (`JoltPhysicsBackend.cs` 4053 at
    /// Pin10) reads from inside `SimulateSubsteps`' loop, and why the two
    /// servers' mid-step lines carry the same quantities. The lock is taken here
    /// and not passed in: `update` released it when it returned, and the scene's
    /// reads take it one at a time because it is not reentrant.
    pub(crate) fn capture_step_record(&mut self, step: i32) {
        let _guard = system_lock();
        for state in self.character_states_locked() {
            self.step_records.push(StepRecord { step, state });
        }
    }

    /// The Step phase 1 (5131-5147): step every controller, sync its marker
    /// to the just-stepped pose, and forget the removed bodies. The caller
    /// holds `system_lock` for the phase and the `Update2` after it:
    /// `ExtendedUpdate` does not draw on the scene's `TempAllocator` — joltc's
    /// character calls draw on the process-global `s_TempAllocator`
    /// (joltc.cpp 8745, 8761) while `Update2` draws on the scene's. The lock
    /// is what makes the global safe: every Jolt entry point in this repo
    /// runs under it, so no two calls ever share the allocator.
    pub(crate) fn step_characters(&mut self, dt: f32) {
        for index in 0..self.characters.len() {
            self.step_character(index, dt);
            let Some(entry) = self.characters.get(index) else {
                continue;
            };
            if entry.marker != 0 {
                // SAFETY:
                // Ownership: `entry.marker` and `entry.character` are this
                // scene's; the sync reads the controller and writes the body
                // pose.
                // Lifetime: `position` and `rotation` are locals Jolt copies
                // from.
                // Threading: the caller holds `system_lock`; the marker is
                // DontActivate, so it stays out of the active set.
                // Bounds: one body id from this system.
                unsafe {
                    let mut position = zero_vec();
                    let mut rotation = identity_quat();
                    JPH_CharacterVirtual_GetPosition(entry.character, &mut position);
                    JPH_CharacterVirtual_GetRotation(entry.character, &mut rotation);
                    JPH_BodyInterface_SetPositionAndRotation(
                        self.bodies,
                        entry.marker,
                        &position,
                        &rotation,
                        JPH_Activation_DontActivate,
                    );
                }
            }
        }
        self.removed_ids.clear();
    }

    /// `LooseObjectInStep` (3255-3281): whether a loose object — a dynamic
    /// body other than the character's own ground — lies in the box the
    /// avatar's feet sweep this step, below its step height: the level
    /// velocity's reach plus Jolt's 0.1 m predictive contact distance, the
    /// capsule's radius around it, and the step height tall, lifted 0.05 m
    /// off the feet. The step-up gate at 4246 reads it: an avatar whose feet
    /// path holds a loose object does not step up onto it — the comment at
    /// 4242-4245 names the three-times-speed flip-over a step-up onto a light
    /// box caused — it pushes it instead. The push and the move-out are the
    /// contact row's mechanism (P3.14c, Q149); until that row lands, the
    /// gate's answer decides `WalkStairsStepUp` and nothing else.
    ///
    /// The ground exclusion (3273: a found body that is the character's own
    /// ground is skipped) is defensive here as it is there: the sweep's floor
    /// is 0.05 m above the feet and a body the avatar stands on has its top
    /// at the feet, so no ground body reaches the sweep. The layer is checked
    /// twice as the pin checks it twice — the collector's filter is the live
    /// one, and a held body's native layer is its record's layer
    /// (`note_sensor_destroyed`'s note) — so the loop reads the motion the
    /// held record carries and skips the ground.
    fn loose_object_in_step(&self, index: usize, velocity: [f32; 3], dt: f32) -> bool {
        let entry = &self.characters[index];
        let ch = entry.character;
        // `level` zeroes the vertical lane (3257): a falling or climbing
        // avatar's vertical motion never reaches the sweep.
        let level = [velocity[0], velocity[1], 0.0];
        let speed = length(level);
        // SAFETY:
        // Ownership: `ch` is this entry's controller, alive until
        // `remove_character` or `Drop`; the read touches no other state.
        // Lifetime: the getter copies one enum out; no pointer escapes.
        // Threading: the caller holds `system_lock`, so no step runs during
        // the reads.
        // Bounds: one controller of this scene.
        let ground_state = unsafe { JPH_CharacterBase_GetGroundState(base(ch)) };
        if entry.flying || speed < 0.01 || ground_state != JPH_GroundState_OnGround {
            return false;
        }
        let dir = [level[0] / speed, level[1] / speed, 0.0];
        let reach = speed * dt + 0.1;
        let pos = position_of(ch);
        let feet = pos[2] - entry.capsule_half_height - entry.capsule_radius;
        let r = entry.capsule_radius;
        let from = [pos[0], pos[1], 0.0];
        let to = [from[0] + dir[0] * reach, from[1] + dir[1] * reach, 0.0];
        let center = [
            (from[0] + to[0]) * 0.5,
            (from[1] + to[1]) * 0.5,
            feet + 0.05 + entry.step_height * 0.5,
        ];
        let half = [
            (to[0] - from[0]).abs() * 0.5 + r,
            (to[1] - from[1]).abs() * 0.5 + r,
            entry.step_height * 0.5,
        ];
        // `OverlapBox` (4776-4799) at the Dynamic filter. The identity
        // orientation the pin passes is usable (2037), and the centre and the
        // half-extents are finite whenever the controller's position and the
        // velocity are: the create refuses a non-finite descriptor and
        // `set_character_movement` refuses a non-finite intent, and the pushes
        // fold into finite velocities. The sweep answers empty on a
        // non-finite input, as the pin's guard does.
        let found = loose_object_sweep(self.system, center, half);
        // SAFETY:
        // Ownership: `ch` is this entry's controller; the read touches no
        // other state.
        // Lifetime: the getter copies one id out.
        // Threading: the caller holds `system_lock`.
        // Bounds: one controller of this scene; one id the system issued.
        let ground = unsafe { JPH_CharacterBase_GetGroundBodyId(base(ch)) };
        for id in found {
            if id == ground {
                continue;
            }
            if self.find_held(id).is_some_and(|held| held.dynamic()) {
                return true;
            }
        }
        false
    }

    /// Test read-out: the step-up gate's verdict for one character at an
    /// explicit velocity and dt, without stepping (3255-3281, the call the
    /// step makes at 4246). The loose-gate probe's Rust half (`avatar-loose-
    /// gate.txt`) calls this between heartbeats and compares the verdict, and
    /// the controller state the gate read, against the pin's own
    /// `LooseObjectInStep` answers — the only way a recording of a private
    /// method's verdicts can be met by what the port really computes.
    #[cfg(test)]
    pub(crate) fn read_character_step_up_gate(
        &self,
        handle: u32,
        velocity: [f32; 3],
        dt: f32,
    ) -> Option<GateReadout> {
        let _guard = system_lock();
        let index = self
            .characters
            .iter()
            .position(|entry| entry.handle == handle)?;
        let entry = &self.characters[index];
        let ch = entry.character;
        // SAFETY:
        // Ownership: `ch` is this entry's controller, alive until
        // `remove_character` or `Drop`; the reads touch no other state.
        // Lifetime: the getters copy out; no pointer escapes.
        // Threading: this read-out holds `system_lock`, so no step runs
        // during the reads.
        // Bounds: one controller of this scene.
        let (position, ground_state, ground, supported) = unsafe {
            (
                position_of(ch),
                JPH_CharacterBase_GetGroundState(base(ch)),
                JPH_CharacterBase_GetGroundBodyId(base(ch)),
                JPH_CharacterBase_IsSupported(base(ch)),
            )
        };
        Some(GateReadout {
            verdict: self.loose_object_in_step(index, velocity, dt),
            position,
            ground_state: ground_state as u8,
            ground,
            supported,
        })
    }

    /// `StepCharacter` (4102), the walk branch and everything after it that
    /// the recordings can reach. The caller holds `system_lock`.
    fn step_character(&mut self, index: usize, dt: f32) {
        // The ground the avatar stands on was removed since its last step: it
        // still holds the removed body as its ground and finds no ground
        // velocity in it, so find the ground again, as after a teleport (4112).
        if !self.removed_ids.is_empty() {
            let character = self.characters[index].character;
            // SAFETY: `character` is this scene's controller, alive until
            // `remove_character` or `Drop`; the read touches no other state.
            // The caller holds `system_lock`, so no destroy runs concurrently.
            let ground = unsafe { JPH_CharacterBase_GetGroundBodyId(base(character)) };
            if ground != 0 && self.removed_ids.contains(&ground) {
                // SAFETY: `character` is this scene's controller; the refresh
                // reads the broadphase around it. The caller holds
                // `system_lock`; the layer is one of the ten configured.
                unsafe {
                    JPH_CharacterVirtual_RefreshContacts(
                        character,
                        LAYER_AVATAR,
                        self.system,
                        std::ptr::null(),
                        std::ptr::null(),
                    );
                }
            }
        }
        // Buoyancy scales gravity as it does on a prim (4118); with none
        // stored, `gz * 1` is `gz`. A constant force's vertical acceleration
        // adds to it while walking or in the air, and not while flying or
        // hovering (4134-4135).
        let mut gz = self.settings.gravity_z * (1.0 - self.characters[index].buoyancy);
        let push_cap = self.settings.avatar_push_max_speed;
        let push_recovery = self.settings.avatar_push_recovery;
        let ch = self.characters[index].character;
        let flying = self.characters[index].flying;
        let desired = self.characters[index].desired;
        let hover = self.characters[index].hover;

        let mut falling = false;
        let mut new_vel;
        // `hovering` is the pin's `rec.HoverAt != null` (4122). A hover is
        // driven by its controls, so the arrival velocity is for a walk or a
        // flight and the carry is cleared (4123-4124).
        let hovering = hover.is_some();
        if hovering {
            self.characters[index].carry = [0.0; 3];
        }
        // A constant force (an attachment's `llSetForce`): its acceleration and
        // the velocity it has given (4130-4135). The acceleration is the whole
        // request; the carry is what [`Self::finish_force_carry`] keeps of the
        // velocity the force gave that the controller does not hold itself.
        let force = self.characters[index].force_acceleration;
        let forced = force != [0.0; 3] || self.characters[index].force_carry != [0.0; 3];
        let mut force_step = [0.0; 3];
        let mut force_tau = 0.0;
        if forced && !hovering && !flying && force[2] != 0.0 {
            gz += force[2];
        }

        if let Some(request) = hover {
            // Hover from an attachment: the walk or flight across, the spring
            // up and down; no gravity, no jump (4137-4147).
            new_vel = self.hover_velocity(
                index,
                ch,
                request,
                desired,
                dt,
                if forced { force[2] } else { 0.0 },
            );
            if forced {
                // SAFETY: `ch` is this entry's controller, alive until
                // `remove_character` or `Drop`; the read copies one enum. The
                // caller holds `system_lock`, and `hover_velocity`'s own
                // `UpdateGroundVelocity` has just refreshed the ground state.
                let on_ground = unsafe {
                    JPH_CharacterBase_GetGroundState(base(ch)) == JPH_GroundState_OnGround
                };
                // A vertical force the spring took is across only, and its
                // carry's vertical part is not kept (4143-4145).
                force_step = [force[0], force[1], 0.0];
                force_tau = if on_ground {
                    PUSH_FADE_ON_GROUND_SECONDS
                } else {
                    0.0
                };
                self.characters[index].force_carry[2] = 0.0;
            }
        } else if flying {
            // Flying: full 3D control, ground gravity disabled (4148-4164).
            // The horizontal velocity the avatar arrived with fades to what
            // its controls ask for as it does on the ground (4153-4159), so a
            // flight that crossed a border alone with no key held comes to
            // rest where a flight stops when the key is let go. The climb and
            // descent are the controls' alone. A constant force is carried in
            // all three axes here and fades as a flight's push does.
            let entry = &mut self.characters[index];
            if entry.carry != [0.0; 3] {
                let across = relax_arrival_carry(entry, [desired[0], desired[1], 0.0], true, dt);
                new_vel = [across[0], across[1], desired[2]];
            } else {
                new_vel = desired;
            }
            if forced {
                force_step = force;
                force_tau = PUSH_FADE_FLYING_SECONDS;
            }
        } else {
            let entry = &mut self.characters[index];
            let mut ground_velocity = zero_vec();
            let on_walkable;
            let mut vz;
            // SAFETY:
            // Ownership: `ch` is this entry's controller, alive until
            // `remove_character` or `Drop`.
            // Lifetime: the out-params are locals; the getters copy out.
            // Threading: the caller holds `system_lock`.
            // Bounds: the calls take one controller and copy one vector each.
            unsafe {
                JPH_CharacterVirtual_UpdateGroundVelocity(ch);
                JPH_CharacterBase_GetGroundVelocity(base(ch), &mut ground_velocity);
                let state = JPH_CharacterBase_GetGroundState(base(ch));
                on_walkable = state == JPH_GroundState_OnGround;
                let mut linear = zero_vec();
                JPH_CharacterVirtual_GetLinearVelocity(ch, &mut linear);
                vz = linear.z;
                // A vertical velocity the force gave while flying is already in
                // the controller's own (the flying step set it to the force's
                // carry), so when the avatar stops flying it is not added again
                // (4171-4178): the force is across only from here, and its
                // carry's vertical part is dropped.
                if forced {
                    entry.force_carry[2] = 0.0;
                    force_step = [force[0], force[1], 0.0];
                    force_tau = if on_walkable {
                        PUSH_FADE_ON_GROUND_SECONDS
                    } else {
                        0.0
                    };
                }
                // On walkable ground and not moving up: adopt the ground's
                // vertical velocity (moving platform) rather than the
                // accumulated fall speed (4182-4183).
                if on_walkable && vz <= 0.0 {
                    vz = ground_velocity.z;
                }
                // Jump only from walkable ground (4186).
                if entry.jump_requested && on_walkable {
                    vz = entry.jump_speed;
                }
            }
            // The ground hold (4198): a supported avatar on a walkable slope
            // does not slide, so gravity is not accumulated while it holds.
            // The move below gets half a step of gravity now (4205) and the
            // other half after the move (4266-4273).
            let held_by_ground = on_walkable && !entry.jump_requested && gz <= 0.0;
            if !held_by_ground {
                vz += gz * dt * 0.5;
                falling = true;
            }
            // Horizontal = intent, plus the ground's horizontal velocity so
            // we ride a platform being pushed sideways (4212-4218). The
            // velocity the avatar arrived with gives way to the intent first
            // (4213-4214), on the ground the fast way and in the air not at
            // all.
            let mut horiz = [desired[0], desired[1], 0.0];
            if entry.carry != [0.0; 3] {
                horiz = relax_arrival_carry(entry, horiz, on_walkable, dt);
            }
            if on_walkable {
                horiz[0] += ground_velocity.x;
                horiz[1] += ground_velocity.y;
            }
            new_vel = [horiz[0], horiz[1], vz];
        }
        // The force's velocity half way through the step, which is how far it
        // moves the avatar over the step (4221-4223). The carry is read again:
        // the hover and walk branches zeroed its vertical part.
        if forced {
            let carry = self.characters[index].force_carry;
            let half = advance_force_carry(carry, force_step, force_tau, dt * 0.5);
            new_vel = [
                new_vel[0] + half[0],
                new_vel[1] + half[1],
                new_vel[2] + half[2],
            ];
        }
        // The pushes this step folds in are the ones the record already held
        // before the fold (4225): `pushed` is what `FadePush` later reads, and
        // it is not the fold's own answer.
        let pushed = self.characters[index].push != [0.0; 3]
            || self.characters[index].pending_push != [0.0; 3];
        new_vel = apply_pushes(
            &mut self.characters[index],
            new_vel,
            push_cap,
            push_recovery,
            dt,
        );
        // A constant force is capped to the engine's body speed cap, as a prim
        // under `llSetForce` meets (4227-4228).
        if forced {
            new_vel = cap_length(new_vel, self.force_speed_cap());
        }
        // Pushed up off the ground: from now it flies as a jump does, half a
        // step of gravity before the move (4229-4233). A hovering avatar is
        // held at its own height, so it is not pushed up as a jump is.
        if !flying && !hovering && !falling && new_vel[2] > 0.0 {
            new_vel[2] += gz * dt * 0.5;
            falling = true;
        }
        let start_pos = position_of(ch);
        // SAFETY:
        // Ownership: `ch` is this entry's controller; the write sets the
        // velocity the extended update below moves it with.
        // Lifetime: `vec3(new_vel)` is a temporary Jolt copies from.
        // Threading: the caller holds `system_lock`.
        // Bounds: one finite vector.
        unsafe {
            JPH_CharacterVirtual_SetLinearVelocity(ch, &vec3(new_vel));
        }
        self.characters[index].step_velocity = new_vel;
        self.characters[index].jump_requested = false;
        // `rec.Contacts.Clear()` (4236): the move starts from no contacts, so
        // the notes the listener collects during `ExtendedUpdate` below are
        // this update's alone.
        let slot = self.characters[index].slot;
        // SAFETY:
        // Ownership: `slot` is this character's own allocation, created by
        // `add_character` and freed by `remove_character` or `Drop`; this is
        // its one clear per step.
        // Lifetime: the entry outlives the call.
        // Threading: the physics thread holds `system_lock`, so no callback is
        // running and no other step reads the list.
        // Bounds: the list holds at most `AVATAR_CONTACT_CAP` notes and is
        // emptied here.
        unsafe {
            (*slot).contacts.clear();
            // `rec.StepVelocity` (4236's neighbour), the slot's copy: the
            // avatar-vs-avatar report subtracts it from the other controller's
            // live velocity (3724), and that report is raised from inside the
            // extended update below, before this step has returned.
            (*slot).step_velocity = new_vel;
            // The step's report queue opens at zero, so [`AVATAR_REPORT_CAP`]
            // bounds one step and one avatar, as the row's brief asks. This is
            // the step's one unconditional reset; `finish_character_contacts`
            // reads and zeroes the drop count in `report_step_report_drops`,
            // after its per-note report loop and on its no-contact exit. The
            // `RefreshContacts` pass below is a third source, recorded as a gap.
            (*slot).queued = 0;
        }
        // The Z-up remap of the stair settings (4242-4254), behind the
        // step-up gate (4246): `LooseAtSide`, which `FinishCharacterContacts`
        // sets from a loose side contact (3368) and clears at its start
        // (3343), and `LooseObjectInStep`'s sweep, which Q148 wires: a dynamic
        // box in the feet path turns the step-up off and the avatar pushes it
        // instead — the push being `FinishCharacterContacts`'s loose-object
        // half and `MoveOutOfCapsule` (P3.14c, Q149). The pin hands the flying
        // avatar the stick-to-floor sweep too, and nothing pulls a hovering one
        // down (4247-4249: `!hovering && (rec.Flying || gz < 0f)`). Jolt runs
        // the sweep only when the character leaves support without moving up (its
        // `ExtendedUpdate`'s `ground_to_air` gate), so a flyer that never touched
        // the ground is unaffected by it: a flyer 0.30 m above flat ground,
        // inside the 0.45 m step-down, does not move. The flying-side term's
        // *pull* has no observable effect in this port; its value is the one the
        // test read-out below returns, so a term wrong in any of the three ways
        // the battery names fails the recordings rather than passing beside them.
        //
        // The gate reads the record through the scene's own tables, so it
        // runs on the index while the entry borrow above has ended.
        let step_up =
            !self.characters[index].loose_at_side && !self.loose_object_in_step(index, new_vel, dt);
        let stick = !hovering && (self.characters[index].flying || gz < 0.0);
        let ext = extended_update(self.characters[index].step_height, step_up, stick);
        // What the controller is about to be handed, kept for the test
        // read-out: the very binding the call below passes. The pin builds
        // these settings as a local at 4250 and stores none, so without this
        // the recording's `ext_*` fields could only be met by a second
        // derivation of 4249 inside the test, and a production term wrong
        // there would be compared against that derivation and not against
        // the term.
        #[cfg(test)]
        {
            self.characters[index].last_extended = Some(ext);
        }
        // A flying avatar has no weight to give (4256-4262).
        let character_mass = if self.characters[index].flying {
            FLYING_CHARACTER_MASS
        } else {
            self.characters[index].mass
        };
        // SAFETY:
        // Ownership: `ch`, the settings struct and the body interface are
        // this scene's; `ExtendedUpdate` moves the controller and notes
        // contacts its (unwired) listener would receive.
        // Lifetime: `ext` is a local Jolt reads during the call.
        // Threading: the caller holds `system_lock`, which is the pool gate
        // rule the C# `Enter` marks. `ExtendedUpdate` draws on joltc's
        // process-global `s_TempAllocator` (joltc.cpp 8745, 8761), not the
        // scene's `TempAllocator` as `Update2` does, and every Jolt entry
        // point in this repo runs under this lock, so no two calls share the
        // global allocator. The layer is one of the ten configured; the
        // filters are null, as C# passes them.
        // Bounds: one controller, one finite `dt`, one vector.
        unsafe {
            if JPH_CharacterVirtual_GetMass(ch) != character_mass {
                JPH_CharacterVirtual_SetMass(ch, character_mass);
            }
            JPH_CharacterVirtual_ExtendedUpdate(
                ch,
                dt,
                &ext,
                LAYER_AVATAR,
                self.system,
                std::ptr::null(),
                std::ptr::null(),
            );
            // The second half of the step's gravity, while the character is
            // still in the air after the move (4266-4273).
            let mut late = 0.0;
            if falling && JPH_CharacterBase_GetGroundState(base(ch)) == JPH_GroundState_InAir {
                late = gz * dt * 0.5;
                let mut linear = zero_vec();
                JPH_CharacterVirtual_GetLinearVelocity(ch, &mut linear);
                // C# adds the vector `(0, 0, late)`: the horizontal
                // components are added as `+ 0.0`, which maps `-0.0` to
                // `+0.0`.
                linear.x += 0.0;
                linear.y += 0.0;
                linear.z += late;
                JPH_CharacterVirtual_SetLinearVelocity(ch, &linear);
            }
            // What the avatar reports is how it really moved this step, plus
            // the gravity it gained after the move, not the velocity it was
            // asked to move with (4275-4295).
            let end_pos = position_of(ch);
            let displacement = [
                end_pos[0] - start_pos[0],
                end_pos[1] - start_pos[1],
                end_pos[2] - start_pos[2],
            ];
            let mut moved = [
                displacement[0] / dt,
                displacement[1] / dt,
                displacement[2] / dt,
            ];
            let mut cleared = false;
            if (*slot).placed && length(displacement) > length(new_vel) * dt + PLACED_SET_OUT_SLACK
            {
                moved = [0.0; 3];
                let set_out = [
                    displacement[0] - new_vel[0] * dt,
                    displacement[1] - new_vel[1] * dt,
                    displacement[2] - new_vel[2] * dt,
                ];
                cleared = set_clear(ch, set_out);
            } else if let Some(carried) = carried_velocity(
                &(*slot).contacts,
                &(*slot).struck_by,
                (*slot).bodies,
                new_vel,
            ) {
                // A body Jolt let push the avatar carries it at the body's
                // speed (4287-4294), and the avatar reports no more than the
                // speed such bodies carry it at.
                let carried_len = length(carried);
                let moved_len = length(moved);
                if moved_len > carried_len + CARRIED_SPEED_SLACK {
                    let share = carried_len / moved_len;
                    moved = [moved[0] * share, moved[1] * share, moved[2] * share];
                }
            }
            self.characters[index].moved_velocity = [moved[0], moved[1], moved[2] + late];
            // SAFETY: as the clear above; this is the step's one write of the
            // flag, and the callback that reads it is not running.
            (*slot).placed = false;
            // Held up or down by something while hovering: the spring starts
            // again from how it moved, not from the velocity it asked for
            // (4298-4302).
            if hovering {
                let error = displacement[2] / dt - new_vel[2];
                if error.abs() > 0.01 + 0.1 * new_vel[2].abs() {
                    self.characters[index].hover_carry = 0.0;
                    self.characters[index].hover_rise = 0.0;
                }
            }
            // After the move: what blocked the avatar takes the push speed it
            // blocked (4305). `SweepCharacterAgainstSensors` (4309) is the
            // sensor rows' and the scene holds no character sensor.
            if pushed {
                fade_push(&mut self.characters[index], ch, new_vel, start_pos, dt);
            }
            // After the move: the force's velocity on to the end of the step,
            // less what blocked the avatar took, as a push's is (4306-4307).
            if forced {
                self.finish_force_carry(index, ch, force_step, force_tau, new_vel, start_pos, dt);
            }
            // After the contacts (4311).
            self.finish_character_contacts(index, ch, dt);
            // Where it stands and what it touches are found again where it was
            // left, after this update's contacts were reported (4313-4317).
            if cleared {
                JPH_CharacterVirtual_RefreshContacts(
                    ch,
                    LAYER_AVATAR,
                    self.system,
                    std::ptr::null(),
                    std::ptr::null(),
                );
            }
        }
    }

    fn entry_mut(&mut self, handle: u32) -> Result<&mut CharacterEntry, NativeError> {
        self.characters
            .iter_mut()
            .find(|entry| entry.handle == handle)
            .ok_or(NativeError::Body)
    }

    /// The characters' markers count toward the body table, as the C#
    /// `_bodies` table counts the marker records.
    pub(crate) fn marker_count(&self) -> usize {
        self.characters
            .iter()
            .filter(|entry| entry.marker != 0)
            .count()
    }

    /// The bodies removed since the last character phase, for the ground
    /// guard's membership test (4112). The pin adds only while characters
    /// exist (2243: `if (_characterList.Count > 0)`) and reclaims the set
    /// once every avatar has been stepped (5145); this port mirrors both:
    /// `step_characters` clears at the end of the phase, so the set holds
    /// one phase's removals, the prim churn between two character phases.
    /// That churn is not a count the 256-character cap bounds, and the set
    /// is a working set reclaimed every phase rather than an admission
    /// bound: nothing admits or reports against it, so it carries no
    /// limit id.
    pub(crate) fn note_removed_body(&mut self, id: u32) {
        if !self.characters.is_empty() && id != INVALID_BODY {
            self.removed_ids.insert(id);
        }
    }
}

/// Q149 (P3.14c): the contact, strike, carry and push paths of the avatar.
///
/// These are the methods `StepCharacter`'s tail calls and the step phase calls
/// before `Update2`. Each names the C# it ports and the line it reads.
impl RegionScene {
    /// `SetCharacterCarry` (3989-3997): the velocity an avatar arrived with,
    /// handed to the backend as momentum. A non-finite velocity is refused and
    /// counted, as the pin's non-finite guard refuses it; the stored carry
    /// stays. The vertical part is not carried (3985-3986: a flight's climb and
    /// descent follow its controls), so only X and Y are stored.
    pub(crate) fn set_character_carry(
        &mut self,
        handle: u32,
        velocity: [f32; 3],
    ) -> Result<(), NativeError> {
        if !velocity.iter().all(|v| v.is_finite()) {
            self.rejected_non_finite = self.rejected_non_finite.saturating_add(1);
            return Err(NativeError::Bounds);
        }
        let Some(entry) = self
            .characters
            .iter_mut()
            .find(|entry| entry.handle == handle)
        else {
            return Ok(());
        };
        entry.carry = [velocity[0], velocity[1], 0.0];
        Ok(())
    }

    /// `PushConstantForce` (`JoltCharacter.cs` 502-508 at Pin10, 491-497 at
    /// Pin9): turn what [`Self::constant_force`] holds by the entry's facing
    /// when the script asked for the avatar's own axes, divide by the mass and
    /// hand the result to the backend. The guard is the pin's own — no live
    /// controller or no positive mass (504-505, 493-494 at Pin9) — and a refused
    /// push leaves [`Self::force_acceleration`] as it was, because the pair the
    /// pin stores is the actor's state and not the derived acceleration:
    /// `SetConstantForce` (494-500, 483-489 at Pin9) writes the pair before it
    /// pushes, so a force set while the avatar has no mass stays and a later
    /// facing or mass change carries it. Q464 (P4.G8.1) is the caller that hands
    /// the pair over.
    fn push_constant_force(&mut self, index: usize) {
        let (force, local, orientation, mass) = {
            let entry = &self.characters[index];
            (
                entry.constant_force.force,
                entry.constant_force.local,
                entry.orientation,
                entry.mass,
            )
        };
        let valid = !self.characters[index].character.is_null();
        let mut held = self.characters[index].constant_force;
        // `ConstantForce::set` is the pin's own two halves in one law: it
        // stores the pair, then turns a local one by the facing and divides by
        // the mass, and answers `None` on either of the guards above. The store
        // lands on the copy, so this is a re-push and not a set: the entry's
        // own pair is what the next push reads.
        let Some(acceleration) = held.set(force, local, orientation, mass, valid) else {
            return;
        };
        self.characters[index].force_acceleration = acceleration;
    }

    /// `SetConstantForce` (`JoltCharacter.cs` 494-500 at Pin10, 483-489 at
    /// Pin9) over `SetCharacterConstantForce` (`JoltPhysicsBackend.cs`
    /// 4442-4448 at Pin10, 4453-4459 at Pin9): an attachment's `llSetForce`, the
    /// force in newtons and the flag saying whether the script gave it in the
    /// avatar's own axes. The actor keeps the pair (487-488 at Pin10) and the
    /// backend keeps the acceleration it derived (502-508), so
    /// [`Self::step_character`] reading `force_acceleration` each step is the
    /// pin's own order and the velocity it has given is
    /// [`Self::finish_force_carry`]'s. A zero force ends it, as the pin's doc
    /// says (490-493 at Pin10, 479-482 at Pin9) and as
    /// `a_new_call_replaces_it_and_a_zero_ends_it` below witnesses.
    ///
    /// The pin checks the force finite and counts a refused one
    /// (`CountRejectedNonFinite`, called at 4444 by the backend arm at Pin10 and
    /// at 4455 at Pin9); this port refuses it with `Bounds` and leaves the pair,
    /// moving the counter as the character setters' refusals do, and
    /// `a_refused_attachment_force_leaves_the_record_and_counts` is the only
    /// witness: the actor layer refuses a non-finite force and tau earlier
    /// still (496 at Pin10, 485 at Pin9), so no recording reaches either arm. A
    /// handle the scene does not hold answers `Ok`, as the pin's `TryGet` miss
    /// does.
    pub(crate) fn set_character_constant_force(
        &mut self,
        handle: u32,
        force: [f32; 3],
        local: bool,
    ) -> Result<(), NativeError> {
        if !force.iter().all(|v| v.is_finite()) {
            self.rejected_non_finite = self.rejected_non_finite.saturating_add(1);
            return Err(NativeError::Bounds);
        }
        let Some(index) = self
            .characters
            .iter()
            .position(|entry| entry.handle == handle)
        else {
            return Ok(());
        };
        let (orientation, mass) = (
            self.characters[index].orientation,
            self.characters[index].mass,
        );
        let valid = !self.characters[index].character.is_null();
        if let Some(acceleration) =
            self.characters[index]
                .constant_force
                .set(force, local, orientation, mass, valid)
        {
            self.characters[index].force_acceleration = acceleration;
        }
        Ok(())
    }

    /// `SetCharacterHover` (`JoltPhysicsBackend.cs` 4436-4451): where a worn
    /// attachment's hover holds the capsule centre over (x, y), as the height and
    /// base the pin's `HoverAt` delegate closes over (`JoltCharacter.cs`
    /// 556-581), and the spring's timescale. A closure cannot cross the thread
    /// seam, so the delegate is kept as a [`HoverRequest`] and the height is
    /// computed from the terrain, the water and the entry's stand half each step
    /// ([`Self::hover_velocity`]), as the pin's delegate reads them live. The pin
    /// checks `tau` finite and counts a refused one (4438); this port refuses it
    /// with `Bounds`. On a hover and no-hover transition — either side null
    /// (4443) — the spring's carry and rise are cleared, so a hover that ends
    /// does not bring its accumulated velocity into the next step. A handle the
    /// scene does not hold answers `Ok`, as the pin's `TryGet` miss does.
    pub(crate) fn set_character_hover(
        &mut self,
        handle: u32,
        request: Option<HoverRequest>,
        tau: f32,
    ) -> Result<(), NativeError> {
        if !tau.is_finite() {
            self.rejected_non_finite = self.rejected_non_finite.saturating_add(1);
            return Err(NativeError::Bounds);
        }
        let Some(entry) = self
            .characters
            .iter_mut()
            .find(|entry| entry.handle == handle)
        else {
            return Ok(());
        };
        if entry.hover.is_none() || request.is_none() {
            entry.hover_carry = 0.0;
            entry.hover_rise = 0.0;
        }
        entry.hover = request;
        entry.hover_tau = tau;
        Ok(())
    }

    /// `ForceSpeedCap` (4472): the most speed a constant force may give an
    /// avatar — the engine's body speed cap, which a prim under `llSetForce`
    /// meets. The configured cap when it is positive, else the engine's own
    /// [`MAX_LINEAR_SPEED`], as the pin falls back to
    /// `PhysicsBackendSettings.JoltMaxLinearSpeed`. A NaN or zero cap takes the
    /// fallback, as `> 0f` is false for both.
    fn force_speed_cap(&self) -> f32 {
        if self.settings.body_max_linear_speed > 0.0 {
            self.settings.body_max_linear_speed
        } else {
            MAX_LINEAR_SPEED
        }
    }

    /// `HoverVelocity` (`JoltPhysicsBackend.cs` 4396-4426): the velocity a
    /// hovering avatar moves with this step. Across: what it is asked for,
    /// walking or flying, plus the ground's velocity on ground it can walk on.
    /// Up and down: the critically damped spring the SL wiki describes for
    /// `llSetHoverHeight`, reaching the height over `tau` seconds, with the
    /// height following the ground along the avatar's path so it rises with the
    /// ground as the avatar moves on. A constant force's vertical acceleration
    /// acts on the spring too, settling it at the height moved by that much.
    ///
    /// The spring is solved in double, as the pin solves it: `Math.Exp` is the
    /// double exponential, and `w`, `e0`, `v0`, `c`, `x`, `e1`, `v1` and `move`
    /// are double. The height, the rise, `vz`, the carry and the stored rise are
    /// float, and `v0` is the float `MovedVelocity.Z + HoverCarry - HoverRise`
    /// widened, so the carry's arithmetic is the pin's to the last bit.
    fn hover_velocity(
        &mut self,
        index: usize,
        ch: *mut JPH_CharacterVirtual,
        request: HoverRequest,
        desired: [f32; 3],
        dt: f32,
        force_z: f32,
    ) -> [f32; 3] {
        // SAFETY: `ch` is this entry's controller, alive until
        // `remove_character` or `Drop`; the calls copy one velocity and one
        // enum each. The caller holds `system_lock`.
        let across = unsafe {
            JPH_CharacterVirtual_UpdateGroundVelocity(ch);
            let mut across = [desired[0], desired[1], 0.0];
            if JPH_CharacterBase_GetGroundState(base(ch)) == JPH_GroundState_OnGround {
                let mut ground_velocity = zero_vec();
                JPH_CharacterBase_GetGroundVelocity(base(ch), &mut ground_velocity);
                across[0] += ground_velocity.x;
                across[1] += ground_velocity.y;
            }
            across
        };
        let pos = position_of(ch);
        // The height delegate (`HoverHeightAt`, `JoltCharacter.cs` 569-581)
        // reads the terrain at the point and the region's water level, then the
        // entry's stand half. `now` is the height under the avatar, `next` the
        // height under where this step's across moves it, and the rise is the
        // difference over `dt`.
        let water = self.water_height();
        let stand_half = self.characters[index].stand_half;
        let now = hover_height_at(
            self.terrain_height_at(pos[0], pos[1]),
            water,
            request.height,
            request.kind,
            stand_half,
        );
        let next = hover_height_at(
            self.terrain_height_at(pos[0] + across[0] * dt, pos[1] + across[1] * dt),
            water,
            request.height,
            request.kind,
            stand_half,
        );
        let rise = (next - now) / dt;
        // The spring, in the pin's double arithmetic (4407-4419).
        let tau = self.characters[index].hover_tau;
        let moved_z = self.characters[index].moved_velocity[2];
        let hover_carry = self.characters[index].hover_carry;
        let hover_rise = self.characters[index].hover_rise;
        let w = 1.0_f64 / f64::from(at_least(tau, MIN_HOVER_TAU));
        let mut e0 = f64::from(pos[2] - now);
        if force_z != 0.0 {
            e0 -= f64::from(force_z) / (w * w);
        }
        let v0 = f64::from(moved_z + hover_carry - hover_rise);
        let c = v0 + w * e0;
        let x = (-w * f64::from(dt)).exp();
        let e1 = (e0 + c * f64::from(dt)) * x;
        let v1 = (v0 - w * c * f64::from(dt)) * x;
        let move_ = (e1 - e0) / f64::from(dt);
        let mut vz = rise + move_ as f32;
        let mut new_carry = (v1 - move_) as f32;
        if vz.abs() > MAX_HOVER_SPEED {
            vz = MAX_HOVER_SPEED.copysign(vz);
            new_carry = 0.0;
        }
        self.characters[index].hover_carry = new_carry;
        self.characters[index].hover_rise = rise;
        [across[0], across[1], vz]
    }

    /// `FinishForceCarry` (4482-4504): after the move, the force's velocity on
    /// to the end of the step, less what blocked the avatar took, as a push's is
    /// ([`fade_push`]): across by the share of its level speed the move made,
    /// and up or down likewise. Then capped to [`Self::force_speed_cap`], and
    /// with the force ended a velocity faded to nothing is none, as a push's is.
    // The pin's `FinishForceCarry` takes seven (4482); this takes the scene and
    // the record's index in place of its one `rec`, which is the eighth.
    #[allow(clippy::too_many_arguments)]
    fn finish_force_carry(
        &mut self,
        index: usize,
        ch: *mut JPH_CharacterVirtual,
        accel: [f32; 3],
        tau: f32,
        commanded: [f32; 3],
        start_pos: [f32; 3],
        dt: f32,
    ) {
        let carry_in = self.characters[index].force_carry;
        let mut carry = advance_force_carry(carry_in, accel, tau, dt);
        let end = position_of(ch);
        let moved = [
            (end[0] - start_pos[0]) / dt,
            (end[1] - start_pos[1]) / dt,
            (end[2] - start_pos[2]) / dt,
        ];
        // `new Vector2(commanded.X, commanded.Y).Length()`: the level speeds.
        let wanted = (commanded[0] * commanded[0] + commanded[1] * commanded[1]).sqrt();
        let made = (moved[0] * moved[0] + moved[1] * moved[1]).sqrt();
        if wanted > 0.01 && made < wanted {
            let share = made / wanted;
            carry = [carry[0] * share, carry[1] * share, carry[2]];
        }
        if commanded[2].abs() > 0.01 && carry[2] != 0.0 {
            let share = moved[2] / commanded[2];
            if share < 1.0 {
                // `MathF.Max(0f, share)`: a blocked climb takes none of the
                // force's vertical carry, and a fall past what was asked keeps
                // the share it made.
                carry[2] *= at_least(0.0, share);
            }
        }
        carry = cap_length(carry, self.force_speed_cap());
        // With the force ended, a velocity faded to nothing is none (as a
        // push's is), and the avatar is as one never pushed.
        if accel == [0.0; 3] && length_sq(carry) < PUSH_SETTLED_LENGTH_SQ {
            carry = [0.0; 3];
        }
        self.characters[index].force_carry = carry;
    }

    /// `AddCharacterImpulse` (3968-3987): a push — `llPushObject` on this
    /// avatar, or an attachment's `llApplyImpulse` on its wearer, reaching
    /// here through [`Self::add_character_force`] (`JoltCharacter.cs`
    /// 477-482) — as a velocity change. Direction and size
    /// are taken separately so a push whose length is beyond a float cannot
    /// overflow: the whole allowance is then spent. A non-finite change is
    /// refused and counted; a zero-length one is a no-op; so is no allowance
    /// left.
    pub(crate) fn add_character_impulse(
        &mut self,
        handle: u32,
        velocity_change: [f32; 3],
    ) -> Result<(), NativeError> {
        if !velocity_change.iter().all(|v| v.is_finite()) {
            self.rejected_non_finite = self.rejected_non_finite.saturating_add(1);
            return Err(NativeError::Bounds);
        }
        let Some(entry) = self
            .characters
            .iter_mut()
            .find(|entry| entry.handle == handle)
        else {
            return Ok(());
        };
        let largest = velocity_change
            .iter()
            .fold(0.0f32, |acc, v| acc.max(v.abs()));
        // C# writes `!(largest > 0.0)` at 3977, and the negated form is
        // the one that takes a NaN through this branch: `!(x > y)` is true
        // when x is NaN, where `x <= y` would be false.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(largest > 0.0) {
            return Ok(());
        }
        let scaled = [
            velocity_change[0] / largest,
            velocity_change[1] / largest,
            velocity_change[2] / largest,
        ];
        // May be infinite: then the whole allowance is spent.
        let size = length(scaled) * largest;
        let allowed = lesser(size, entry.push_allowance);
        // C# writes `!(allowed > 0.0)` at 3982, and the negated form is
        // the one that takes a NaN through this branch: `!(x > y)` is true
        // when x is NaN, where `x <= y` would be false.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(allowed > 0.0) {
            return Ok(());
        }
        entry.push_allowance -= allowed;
        // `Vector3.Normalize(scaled)`: the scaled vector's own direction, which
        // is the request's, at unit length.
        let scaled_length = length(scaled);
        if scaled_length > 0.0 {
            let share = allowed / scaled_length;
            entry.pending_push = [
                entry.pending_push[0] + scaled[0] * share,
                entry.pending_push[1] + scaled[1] * share,
                entry.pending_push[2] + scaled[2] * share,
            ];
        }
        Ok(())
    }

    /// `AddForce` (`JoltCharacter.cs` 477-482, Pin10): a push as a force —
    /// `llPushObject` on this avatar, or an attachment's `llApplyImpulse` on
    /// its wearer (`ScenePresence.PushForce`, `ScenePresence.cs` 6298-6301) —
    /// divided by the avatar's mass before it reaches
    /// [`Self::add_character_impulse`], as the pin's
    /// `_backend.AddCharacterImpulse(_character, ToS(force / _mass))` does at
    /// 481. The pin's `_character.IsValid` arm (480) is the entry lookup: an
    /// unknown handle is a no-op here, as it is there. The `pushforce`
    /// parameter is ignored in the pin's body and so is it here, and Second
    /// Life ignores the angular part on an avatar and its attachments (the
    /// pin's doc at 472-476), so the inert `AddAngularForce` (483) has no
    /// counterpart. A non-finite force is counted and refused before the
    /// lookup, as the pin's `NonFiniteGuard` (479) precedes its `IsValid`
    /// arm; `_mass > 0f` is read in the positive form, so a zero or negative
    /// mass — which the descriptor may carry — is a no-op, and so is a NaN
    /// mass, exactly as `if (_character.IsValid && _mass > 0f)` leaves them.
    /// A finite force over a tiny mass can divide to an infinity: that is not
    /// counted here, and reaches [`Self::add_character_impulse`]'s own guard,
    /// which counts it where the pin's backend guard would.
    ///
    /// Q468 (P4.G8.5) is the caller: the frame's `llPushObject` handler
    /// (`crates/ferroan-scene/src/frame/scene_push.rs`) reaches an avatar's
    /// handle through the scene's character seat map, which P3.15c (Q153c)
    /// writes for a walking avatar under the region's ini.
    pub(crate) fn add_character_force(
        &mut self,
        handle: u32,
        force: [f32; 3],
    ) -> Result<(), NativeError> {
        if !force.iter().all(|v| v.is_finite()) {
            self.rejected_non_finite = self.rejected_non_finite.saturating_add(1);
            return Err(NativeError::Bounds);
        }
        let mass = self
            .characters
            .iter()
            .find(|entry| entry.handle == handle)
            .map_or(0.0, |entry| entry.mass);
        // The pin's guard reads the stored mass in the positive form at 480,
        // so this no-ops on a zero, a negative and a NaN alike; an unknown
        // handle answers the same 0.0 and takes the same no-op, as the
        // `IsValid` arm does.
        if mass > 0.0 {
            let divided = [force[0] / mass, force[1] / mass, force[2] / mass];
            self.add_character_impulse(handle, divided)
        } else {
            Ok(())
        }
    }

    /// `SetCharacterWantsContactEvents` (3810-3818): the avatar's half of the
    /// Persist gate `PushCharacterBodyContact` (3198-3200) reads. Q814
    /// (P3.14c2) lands that gate, so this is now its writer and the flag lives
    /// on [`CharacterSlot`], the block the callback can reach; the entry keeps
    /// no copy, as `CharacterSlot`'s own doc records for `Placed`.
    pub(crate) fn set_character_wants_contact_events(
        &mut self,
        handle: u32,
        wants: bool,
    ) -> Result<(), NativeError> {
        let Some(entry) = self.characters.iter().find(|entry| entry.handle == handle) else {
            return Ok(());
        };
        // SAFETY:
        // Ownership: `entry.slot` is this character's own allocation, created
        // by `add_character` and freed by `remove_character` or `Drop`; this
        // writes one field of it.
        // Lifetime: the slot outlives the call — the entry holds it and the
        // listener that carries its address is destroyed before the slot is
        // freed.
        // Threading: the caller is the physics thread. No `ExtendedUpdate` runs
        // against this controller outside `step_character`, and this setter is
        // not called from inside one, so the write cannot race a callback's
        // read of the same field.
        // Bounds: one field of one slot.
        unsafe {
            (*entry.slot).wants = wants;
        }
        Ok(())
    }

    /// `JoltCharacter.AllowOutsideRegion`'s writer (`JoltCharacter.cs` 97): an
    /// avatar allowed outside the region is not clamped by the drain
    /// (`KeepInRegion` 224-225). An ordinary avatar stays inside.
    pub(crate) fn set_character_allow_outside(
        &mut self,
        handle: u32,
        allow: bool,
    ) -> Result<(), NativeError> {
        let Some(entry) = self
            .characters
            .iter_mut()
            .find(|entry| entry.handle == handle)
        else {
            return Ok(());
        };
        entry.allow_outside = allow;
        Ok(())
    }

    /// The actor's per-frame drain, position half: `JoltCharacter`
    /// `ApplyCharacterState` (183-212) reads the state, calls `KeepInRegion`
    /// (187, 221-234) and writes a clamped pose back through
    /// `SetCharacterTransform` (230-232). Ferroan ports no actor object, so the
    /// clamp and its write-back are the scene's and this is the pass a host runs
    /// once per frame, after the step and before it reads the state.
    ///
    /// `KeepInRegion`'s own law is `character::keep_in_region` (P3.13a1), which
    /// [character_oracle.rs] already compares against the pin's; this is its
    /// caller, which no row had. The region is the scene's one
    /// [`REGION_METRES`] region, the size `set_scene_terrain` already refuses
    /// anything else against; the pin reads the same two numbers off
    /// `JoltScene.RegionSizeX` and `RegionSizeY` (`JoltScene.cs` 147-148), which
    /// come from the region's own size and are that map's dimensions.
    ///
    /// Returns the clamped states, in step order.
    pub(crate) fn drain_characters(&mut self) -> Result<Vec<SceneCharacterState>, NativeError> {
        let _guard = system_lock();
        let mut states = self.character_states_locked();
        for (index, state) in states.iter_mut().enumerate() {
            let Some(entry) = self.characters.get(index) else {
                continue;
            };
            let clamp = crate::character::keep_in_region(
                state.position,
                super::REGION_METRES as f32,
                super::REGION_METRES as f32,
                entry.allow_outside,
                true,
            );
            state.position = clamp.position;
            if clamp.wrote_transform {
                // `SetCharacterTransform` (3795-3807) sets `Placed` with the
                // pose, and `StepCharacter` (4288) reads it on the next step:
                // an avatar just set out of the edge is held back for that one
                // step's set-out gate, as one just re-grounded is. The state
                // this function returns carries the bit too, because the pin's
                // actor reads the record after `ApplyCharacterState` has run
                // (`JoltCharacter.cs` 187) and the recorded `placed` is the
                // post-clamp one: `avatar-run-mod-4.txt` holds it on states 47
                // through 54 and `avatar-push-flood.txt` from state 40 on, the
                // spans where the avatar is held at the margin.
                state.placed = true;
                // SAFETY:
                // Ownership: `entry.character` is this scene's controller,
                // alive until `remove_character` or `Drop`; `entry.slot` is
                // this entry's own allocation, alive for the same span. The
                // three writes set the controller's pose and the slot's flag.
                // Lifetime: `vec3` and `quat` are temporaries Jolt copies from,
                // and `rotation` outlives the call that reads it.
                // Threading: the caller is the physics thread and holds
                // `system_lock`, so no step runs during the writes; the slot is
                // only ever reached from the step thread and from this listener
                // callback, which Jolt invokes on that same thread inside the
                // step this lock excludes.
                // Bounds: one finite pose this function just clamped, and the
                // rotation the controller itself holds.
                unsafe {
                    let mut rotation = identity_quat();
                    JPH_CharacterVirtual_GetRotation(entry.character, &mut rotation);
                    JPH_CharacterVirtual_SetPosition(entry.character, &vec3(clamp.position));
                    JPH_CharacterVirtual_SetRotation(entry.character, &rotation);
                    (*entry.slot).placed = true;
                }
            }
        }
        Ok(states)
    }

    /// `FinishCharacterContacts` (3340-3413): after the character's move, each
    /// contact it noted is dealt with. The speeds are those before this: the
    /// avatar's step velocity, and the body's as the last physics step left it.
    ///
    /// A loose object coming at the avatar strikes it as two bodies meeting with
    /// no bounce; an avatar moving into a loose object pushes it along, level,
    /// with a force of its mass times its speed into the object times
    /// `[Jolt] AvatarObjectPushPerMomentum`, held to `AvatarObjectPushMaxForce`
    /// and scaled by its `PushStrength`, and never faster than the avatar moves
    /// that way.
    ///
    /// Q814 (P3.14c2) lands this function's last act, the
    /// `PushCharacterBodyContact` (3195-3216) call it makes per note at 3410 —
    /// the one that runs outside the callback, with the relative speed 3360
    /// computed — and the two readouts at the step's end: the note cap's
    /// `physics.avatar-contacts` and the report bound's
    /// `physics.avatar-contact-reports`.
    fn finish_character_contacts(&mut self, index: usize, ch: *mut JPH_CharacterVirtual, dt: f32) {
        let push_per_momentum = self.settings.avatar_object_push_per_momentum;
        let push_max_force = self.settings.avatar_object_push_max_force;
        let gravity_z = self.settings.gravity_z;
        let slot = self.characters[index].slot;
        // SAFETY:
        // Ownership: `slot` is this character's own allocation, created by
        // `add_character` and freed by `remove_character` or `Drop`; this
        // function is its one reader and writer per step.
        // Lifetime: the entry outlives the call and the slot outlives it.
        // Threading: the physics thread holds `system_lock`; the controller's
        // `ExtendedUpdate` has returned, so no callback is running.
        // Bounds: the contact list holds at most `AVATAR_CONTACT_CAP` notes;
        // `struck_by` is cleared here and grows only by strikes, one id per
        // body the scene holds, which `physics.scene-bodies` bounds.
        let (contacts, drops) = unsafe {
            let contacts: Vec<CharacterBodyContact> = (*slot).contacts.clone();
            (*slot).contacts.clear();
            let drops = (*slot).contact_drops;
            (*slot).contact_drops = 0;
            // `rec.StruckBy.Clear()` (3343): read by this update's contacts;
            // the strikes from here on are for the next.
            (*slot).struck_by.clear();
            (contacts, drops)
        };
        // `rec.LooseAtSide = false` (3343), before any contact can set it.
        self.characters[index].loose_at_side = false;
        if drops > 0 {
            ferroan_diag::drop_bound(
                ferroan_diag::PHYSICS_AVATAR_CONTACTS,
                ferroan_diag::Kind::Hard,
                AVATAR_CONTACT_CAP as u64,
                (AVATAR_CONTACT_CAP as u64).saturating_add(drops),
                "physics.avatar-contacts",
            );
        }
        if !self.characters[index].resting.is_empty() {
            self.wake_what_no_longer_rests(index, &contacts);
        }
        if contacts.is_empty() {
            // Nothing for the loop below to push, so this read is of the whole
            // step's queueing: the `End`s and the avatar-vs-avatar reports the
            // extended update raised from inside its callbacks.
            // SAFETY: `slot` is this character's own allocation, as above, and
            // outlives the call; this thread is the physics thread and holds
            // `system_lock`, so no callback is running.
            unsafe { report_step_report_drops(&mut *slot) };
            return;
        }
        let v_char = self.characters[index].step_velocity;
        // SAFETY: `ch` is this character's controller; the read copies one enum.
        let supported =
            unsafe { JPH_CharacterBase_GetGroundState(base(ch)) == JPH_GroundState_OnGround };
        let push_scale = at_least(0.0, self.characters[index].push_strength);
        let mass = self.characters[index].mass;
        let (half_height, radius) = (
            self.characters[index].capsule_half_height,
            self.characters[index].capsule_radius,
        );
        for contact in contacts.iter() {
            let jid = contact.body_jolt_id;
            // The record the pin looks up (`_joltToRecord`), read as the body's
            // own motion type and mass: a body the scene holds is the record,
            // and one it does not hold is no body of this system, which the
            // reads below answer as static and massless.
            let known = self.find_held(jid).is_some();
            let other_mass = self.find_held(jid).map_or(0.0, |held| held_mass(&held));
            // SAFETY:
            // Ownership: the call reads one body's motion type and takes no
            // ownership.
            // Lifetime: `jid` is a body id of this system.
            // Threading: the physics thread holds `system_lock`.
            // Bounds: one body id.
            let dynamic = known
                && unsafe { JPH_BodyInterface_GetMotionType(self.bodies, jid) }
                    != JPH_MotionType_Static;
            let v_body = if known && dynamic {
                // SAFETY: `jid` is a body of this system and the three reads
                // inside copy one vector each; they take no ownership, the
                // vectors are locals, and this thread holds `system_lock`.
                unsafe { point_velocity(self.bodies, jid, contact.point) }
            } else {
                [0.0; 3]
            };
            let mut held_down = false;
            let mut struck = false;
            let mut let_sleep = false;
            let mut lead = [0.0; 3];
            if contact.loose && known && mass > 0.0 && other_mass > 0.0 {
                let n = contact.normal;
                if n[2].abs() < CHARACTER_FEET_NORMAL_Z {
                    self.characters[index].loose_at_side = true;
                }
                let a = dot(v_char, n);
                let b = dot(v_body, n);
                // An avatar on the ground does not give under an object on it
                // or coming down on it.
                held_down = supported && n[2] > CHARACTER_FEET_NORMAL_Z;
                if strikes(a, b, held_down) {
                    struck = true;
                    lead = self.strike(index, jid, other_mass, n, a, b, held_down, supported, dt);
                    // Come to rest on an avatar standing still, it is let fall
                    // asleep there: held up each step against the step's gravity
                    // it would sink and be lifted again, never still
                    // (3379-3382).
                    let_sleep = held_down
                        && length_sq(v_char) < RESTING_SPEED_SQ
                        && b > -2.0 * gravity_z.abs() * dt;
                } else {
                    let mut level = [n[0], n[1], 0.0];
                    let len = length(level);
                    if len > LEVEL_MIN_LENGTH {
                        level = [level[0] / len, level[1] / len, 0.0];
                        let ah = dot(v_char, level);
                        let bh = dot(v_body, level);
                        // Only an avatar moving into the object pushes it. One
                        // moving away (ah below zero) with an object coming at
                        // it from the side, a falling box against its rounded
                        // foot, would get a negative force and so a push into
                        // the avatar of the force's size.
                        if ah > 0.0 && ah > bh {
                            // The force is the avatar's mass x its speed into
                            // the object x the per-momentum factor, held to the
                            // maximum: running pushes harder than walking, and a
                            // heavier avatar harder than a light one.
                            let push_force =
                                push_scale * lesser(push_max_force, mass * ah * push_per_momentum);
                            let target = lesser(ah, bh + push_force * dt / other_mass);
                            // SAFETY: `jid` is a body of this system, held by
                            // the scene; the write adds one impulse to it on the
                            // physics thread under the lock.
                            unsafe {
                                let mut add = vec3([
                                    level[0] * (target - bh),
                                    level[1] * (target - bh),
                                    level[2] * (target - bh),
                                ]);
                                JPH_BodyInterface_AddLinearVelocity(self.bodies, jid, &mut add);
                            }
                        }
                    }
                }
            }
            if contact.loose && known && (other_mass < mass || held_down || struck) {
                self.move_out_of_capsule(
                    ch,
                    half_height,
                    radius,
                    jid,
                    contact.point,
                    contact.normal,
                    lead,
                    !let_sleep,
                );
            }
            if let_sleep {
                // SAFETY: `jid` is a body of this system; the call puts it to
                // sleep on the physics thread under the lock.
                unsafe { JPH_BodyInterface_DeactivateBody(self.bodies, jid) };
                if !self.characters[index].resting.contains(&jid) {
                    self.characters[index].resting.push(jid);
                }
            }
            // `PushCharacterBodyContact` (3195-3216), the call
            // `FinishCharacterContacts` makes per note at 3410 — the one that
            // runs outside the callback, carrying the relative speed this
            // update computed at 3360 from the two point velocities and the
            // contact normal.
            // SAFETY:
            // Ownership: the push takes the report by value, and the ring mutex
            // is the only shared state it takes; `slot.law` is this scene's
            // boxed contact law.
            // Lifetime: `slot` is this character's own allocation and outlives
            // the call; `ch`, its controller, is live.
            // Threading: the physics thread holds `system_lock` and this
            // controller's `ExtendedUpdate` has returned, so no callback is
            // running — the same ordering the reads above this loop rely on.
            // Bounds: one report per note, of at most `AVATAR_CONTACT_CAP`
            // notes, and the queue counts against `AVATAR_REPORT_CAP`.
            unsafe {
                push_character_body_contact(
                    &mut *slot,
                    jid,
                    contact.sub_shape,
                    self.characters[index].user_data,
                    CharacterReportGeometry::of(contact, v_body, v_char),
                    contact.phase,
                );
            }
        }
        // Every report this step queues has now been made: the `End`s and the
        // avatar-vs-avatar reports inside the extended update, and then the
        // per-note report this loop made for each contact — the last of the
        // three sources `docs/limits/physics.avatar-contact-reports.md` names.
        // The read goes here and not above the loop, where a drop this loop
        // caused would be left in the slot for the next step's readout to
        // report as its own, or lost outright when `remove_character` frees the
        // slot before anything reads it again.
        // SAFETY: `slot` is this character's own allocation and outlives the
        // call, as above; the loop's `&mut *slot` reborrow ended with it, and
        // this thread holds `system_lock`.
        unsafe { report_step_report_drops(&mut *slot) };
    }

    /// Test-only: put one character's report queue at its cap, leave `drops`
    /// drops already counted against it, note `notes` contacts, and run the
    /// real [`Self::finish_character_contacts`] over that state.
    ///
    /// The state is the one an update that ended [`AVATAR_REPORT_CAP`] contacts
    /// leaves the slot in, and only `OnContactRemoved`'s `End`s can reach it:
    /// Jolt collects an update's body contacts and its avatar-vs-avatar contacts
    /// through **one** `ContactCollector` — `CheckCollision` hands the registry
    /// the same collector it was given (`CharacterVirtual.cpp` 411) and
    /// `GetContactsAtPosition` builds it bounded by
    /// `CharacterVirtual::mMaxNumHits` at 424 — and the collector stops adding
    /// hits at that bound (258 and 303), which defaults to 256
    /// (`CharacterVirtual.h` 53; the collector class is at 572, in
    /// `oxijolt-sys` 1.6.0). The pin never overrides it: `MakeCharacterSettings`
    /// 3172-3187 sets none. So those two sources together cannot queue more than
    /// the cap on their own, while the `End`s are diffed against the active
    /// contacts by `FinishTrackingContactChanges` (1403-1440) and not collected.
    /// Standing that many bodies in a scene to reach the same state would turn
    /// the test into a geometry experiment about Jolt's sweep, so this puts the
    /// slot in the state and then runs the production function over it.
    ///
    /// `notes` is 1 for the case the report bound's own readout placement turns
    /// on — the per-note report the loop makes is the report that arrives past
    /// the cap — and 0 for the function's early return, which must report what
    /// the callbacks dropped too.
    #[cfg(test)]
    pub(crate) fn finish_contacts_with_a_full_report_queue(
        &mut self,
        handle: u32,
        dt: f32,
        drops: u64,
        notes: usize,
    ) -> Result<(), NativeError> {
        let index = self
            .characters
            .iter()
            .position(|entry| entry.handle == handle)
            .ok_or(NativeError::Body)?;
        let slot = self.characters[index].slot;
        let ch = self.characters[index].character;
        // SAFETY:
        // Ownership: `slot` is this character's own allocation, created by
        // `add_character` and freed by `remove_character` or `Drop`; the test
        // holds the scene for the length of the call and nothing else reaches
        // the slot between here and the call below.
        // Lifetime: the entry outlives the call and the slot outlives it.
        // Threading: the caller is the physics thread and holds `system_lock`,
        // as every caller of `finish_character_contacts` is, so no callback is
        // running.
        // Bounds: the queue is set to the cap it is bounded by, the drop count
        // to a value `saturating_add` already absorbs, and the note list to at
        // most [`AVATAR_CONTACT_CAP`] entries — `notes` is 0 or 1.
        unsafe {
            (*slot).queued = AVATAR_REPORT_CAP as u32;
            (*slot).report_drops = drops;
            (*slot).contacts.clear();
            for _ in 0..notes {
                (*slot).contacts.push(CharacterBodyContact {
                    // A body id the scene does not hold, so the loop reads no
                    // native body state: `find_held` answers `None` for it and
                    // the note is not loose, which leaves the push as the one
                    // act this loop performs on it.
                    body_jolt_id: INVALID_BODY,
                    sub_shape: 0,
                    point: [64.0, 64.0, 26.0],
                    normal: [0.0, 0.0, -1.0],
                    phase: ContactPhase::Begin,
                    loose: false,
                });
            }
        }
        self.finish_character_contacts(index, ch, dt);
        Ok(())
    }

    /// `WakeWhatNoLongerRests` (3300-3311): a body let fall asleep on the
    /// avatar is woken, and falls, once the avatar's update no longer touches
    /// it — it moved off, or the body was taken away.
    fn wake_what_no_longer_rests(&mut self, index: usize, contacts: &[CharacterBodyContact]) {
        let resting = std::mem::take(&mut self.characters[index].resting);
        let mut kept = Vec::with_capacity(resting.len());
        for id in resting {
            if contacts.iter().any(|contact| contact.body_jolt_id == id) {
                kept.push(id);
                continue;
            }
            // The pin reads the record's own motion type, gated on the record
            // table: `_joltToRecord.TryGetValue(id, out gone) && gone.MotionType
            // == BodyMotionType.Dynamic` (3307). A body the scene has removed is
            // not in that table and is not woken, and the native getter asked
            // about an id the body manager no longer holds is not that answer —
            // a recycled slot would read as whatever the new occupant is. So
            // the gate comes first and the motion type is the record's, as the
            // pin's is; only a body this scene still holds reaches the
            // interface below.
            let dynamic = match self.find_held(id) {
                Some(held) => held.dynamic(),
                None => false,
            };
            if dynamic {
                // SAFETY:
                // Ownership: `ActivateBody` takes no ownership; it marks one
                // body active.
                // Lifetime: `id` is a body this scene still holds — the
                // `find_held` above answered for it and the borrow ended at
                // that statement, so nothing was removed between the two.
                // Threading: the physics thread holds `system_lock`, so no
                // create, destroy or update runs alongside.
                // Bounds: one body id, and the scene's own body table bounds
                // how many (`physics.scene-bodies`).
                unsafe { JPH_BodyInterface_ActivateBody(self.bodies, id) };
            }
        }
        self.characters[index].resting = kept;
    }

    /// `MoveOutOfCapsule` (3283-3296): hold the body back for this step by what
    /// it would gain on the avatar meanwhile, and left clear of the capsule.
    /// The pin gives it seven parameters, the record among them (3283); this
    /// takes the record's two capsule fields as their own arguments, so eight
    /// named ones, and the lint counts nine with `self`.
    #[allow(clippy::too_many_arguments)]
    fn move_out_of_capsule(
        &mut self,
        ch: *mut JPH_CharacterVirtual,
        half_height: f32,
        radius: f32,
        jid: u32,
        point: [f32; 3],
        normal: [f32; 3],
        lead: [f32; 3],
        wake: bool,
    ) {
        // SAFETY:
        // Ownership: `ch` is this character's controller and `jid` a body of
        // this system; the reads copy one pose each and the write moves one
        // body.
        // Lifetime: the vectors are locals Jolt copies from.
        // Threading: the physics thread holds `system_lock`, so no step or
        // destroy runs during the call.
        // Bounds: one body id and one finite pose; the clamp is between two
        // finite heights.
        unsafe {
            let pos = position_of(ch);
            let z = point[2].clamp(pos[2] - half_height, pos[2] + half_height);
            // Out past the character's padding too: a character that starts its
            // move within its padding of a body is held by it, and an avatar
            // with a box resting on its head could not walk out from under it.
            let clear =
                radius + JPH_CharacterVirtual_GetCharacterPadding(ch) + MOVE_OUT_EXTRA_CLEARANCE;
            let dx = point[0] - pos[0];
            let dy = point[1] - pos[1];
            let dz = point[2] - z;
            let depth = at_least(0.0, clear - (dx * dx + dy * dy + dz * dz).sqrt());
            let moved = [
                normal[0] * depth + lead[0],
                normal[1] * depth + lead[1],
                normal[2] * depth + lead[2],
            ];
            if length_sq(moved) < MOVE_OUT_MIN_LENGTH_SQ {
                return;
            }
            let mut at = zero_vec();
            JPH_BodyInterface_GetPosition(self.bodies, jid, &mut at);
            at.x += moved[0];
            at.y += moved[1];
            at.z += moved[2];
            JPH_BodyInterface_SetPosition(
                self.bodies,
                jid,
                &mut at,
                if wake {
                    JPH_Activation_Activate
                } else {
                    JPH_Activation_DontActivate
                },
            );
        }
    }

    /// `Strike` (3424-3446): a loose object striking the avatar, by the rule
    /// `FinishCharacterContacts` describes. Changes the object's velocity and
    /// gives the avatar its push. Returns how far the object is to be held back
    /// for this step, since the avatar takes its share only on its next one.
    /// The pin gives it nine parameters (3424) and this keeps all nine — the
    /// record as its own slot's index, the other body as its mass — so the
    /// lint counts ten with `self`.
    #[allow(clippy::too_many_arguments)]
    fn strike(
        &mut self,
        index: usize,
        jid: u32,
        other_mass: f32,
        n: [f32; 3],
        a: f32,
        b: f32,
        held: bool,
        supported: bool,
        dt: f32,
    ) -> [f32; 3] {
        let mass = self.characters[index].mass;
        let mut common = if held {
            a
        } else {
            (mass * a + other_mass * b) / (mass + other_mass)
        };
        if !held {
            // The avatar's share is held to its push allowance; what it cannot
            // take, the object loses, so it goes on no faster than the avatar
            // does and never into it.
            let give = [
                n[0] * (common - a),
                n[1] * (common - a),
                n[2] * (common - a),
            ];
            let mut give = give;
            if supported && give[2] < 0.0 {
                give[2] = 0.0;
            }
            let wanted = length(give);
            let taken = lesser(wanted, at_least(0.0, self.characters[index].push_allowance));
            if taken > 0.0 {
                let share = taken / wanted;
                let handle = self.characters[index].handle;
                let _ = self.add_character_impulse(
                    handle,
                    [give[0] * share, give[1] * share, give[2] * share],
                );
            }
            if taken > STRIKE_SPEED {
                let slot = self.characters[index].slot;
                // SAFETY:
                // Ownership: `slot` is this character's own allocation, created
                // by `add_character` and freed by `remove_character` or the
                // scene's `Drop`; the push writes the `Vec` inside it and takes
                // nothing.
                // Lifetime: the entry outlives the call and the slot outlives
                // it.
                // Threading: the physics thread holds `system_lock`, and both
                // callers run inside a step — this one's contact loop, or
                // `strike_avatar_in_the_way` between the character phase and
                // `Update2` — so no contact callback is running.
                // Bounds: the note cap does not bound this list, and the way
                // caller's body is not among the avatar's contacts. That pass
                // runs after `finish_character_contacts` has cloned and cleared
                // `contacts`, and names a body that would cross an avatar
                // within this update and has touched nothing yet (3652-3696).
                // What does bound it: `jid` is one body id of this system, each
                // id is added once (the `contains`), and the list is cleared
                // every update, so it holds at most one update's strikes — the
                // contact loop's, at most [`AVATAR_CONTACT_CAP`] of them, and
                // the way pass's, one per body in the set its sweep walks: the
                // system's active rigid bodies, whose count `active_rigid_ids`
                // clamps to the configured `MaxBodies` table. Two ids account
                // for that table and both report when it fills:
                // `physics.max-bodies`, the configuration itself, and
                // `physics.scene-bodies`, the admissions the scene makes
                // against it, one slot short for the terrain. The pin's bound
                // is the same, `rec.StruckBy` being a `HashSet<uint>` with no
                // cap (5582), swept from `_activeBodies` (3499).
                unsafe {
                    if !(*slot).struck_by.contains(&jid) {
                        (*slot).struck_by.push(jid);
                    }
                }
            }
            common = a - (if wanted > 0.0 { taken / wanted } else { 0.0 }) * (a - common);
        }
        // SAFETY: `jid` is a body of this system, held by the scene; the write
        // adds one impulse to it on the physics thread under the lock.
        unsafe {
            let mut gain = vec3([
                n[0] * (common - b),
                n[1] * (common - b),
                n[2] * (common - b),
            ]);
            JPH_BodyInterface_AddLinearVelocity(self.bodies, jid, &mut gain);
        }
        // The avatar takes its share on its next step, so for this one the
        // object is held back by what it would gain on the avatar meanwhile:
        // else it goes that far into it.
        [
            n[0] * ((a - common) * dt),
            n[1] * ((a - common) * dt),
            n[2] * ((a - common) * dt),
        ]
    }

    /// `StrikeAvatarsInTheWay` (3630-3646): before the update, each awake body
    /// that would go on more than the thinnest avatar's radius past where it
    /// first touches an avatar in this update, with nothing nearer in its way,
    /// strikes the avatar now. Slower bodies are left to the avatar's own
    /// update.
    pub(crate) fn strike_avatars_in_the_way(&mut self, delta_time: f32) {
        if self.characters.is_empty() {
            return;
        }
        let mut thinnest = f32::MAX;
        for entry in self.characters.iter() {
            if entry.marker != 0 && !entry.character.is_null() {
                thinnest = lesser(thinnest, entry.capsule_radius);
            }
        }
        if thinnest == f32::MAX {
            return;
        }
        let count = self.active_rigid_ids();
        // Copied out first: `strike_avatar_in_the_way` takes `&mut self` and
        // `active_rigid_ids` is the only writer of the scratch the ids come from.
        let ids: Vec<u32> = self.active_ids[..count].to_vec();
        for id in ids {
            self.strike_avatar_in_the_way(id, delta_time, thinnest);
        }
    }

    /// `StrikeAvatarInTheWay` (3652-3696): one body's strike, if it would cross
    /// an avatar within this update.
    fn strike_avatar_in_the_way(&mut self, jolt_id: u32, dt: f32, thinnest: f32) {
        // The record's mass and motion type, read under one borrow that ends
        // at this statement: `Strike` spends the mass (3426) and
        // `something_nearer` needs `&mut self`, so the native reads below take
        // the borrow again rather than hold it across them.
        let (other_mass, dynamic) = match self.find_held(jolt_id) {
            Some(held) => (held_mass(&held), held.dynamic()),
            None => (0.0, false),
        };
        if other_mass <= 0.0 || !dynamic {
            return;
        }
        // SAFETY: `jolt_id` is a body of this system and the read copies one
        // layer out; the physics thread holds `system_lock`.
        if unsafe { JPH_BodyInterface_GetObjectLayer(self.bodies, jolt_id) } != LAYER_DYNAMIC {
            return;
        }
        // SAFETY:
        // Ownership: `jolt_id` is a body of this system and the reads copy one
        // value each.
        // Lifetime: the vectors are locals.
        // Threading: the physics thread holds `system_lock`, between the
        // character phase and `Update2`, exactly where the pin calls this.
        // Bounds: one body id, one finite `dt`.
        let (velocity, from, rotation, shape) = unsafe {
            let mut velocity = zero_vec();
            JPH_BodyInterface_GetLinearVelocity(self.bodies, jolt_id, &mut velocity);
            let mut at = zero_vec();
            JPH_BodyInterface_GetPosition(self.bodies, jolt_id, &mut at);
            let mut rotation = identity_quat();
            JPH_BodyInterface_GetRotation(self.bodies, jolt_id, &mut rotation);
            let shape = JPH_BodyInterface_GetShape(self.bodies, jolt_id);
            (velocity, at, rotation, shape)
        };
        let speed = length([velocity.x, velocity.y, velocity.z]);
        let travel = speed * dt;
        // C# writes `!(travel > thinnest) || shape.is_null()` at 3661, and the negated form is
        // the one that takes a NaN through this branch: `!(x > y)` is true
        // when x is NaN, where `x <= y` would be false.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(travel > thinnest) || shape.is_null() {
            return;
        }
        let dir = [velocity.x / speed, velocity.y / speed, velocity.z / speed];
        // The convention `ShapeCast` passes the transform in: transposed.
        let mut cast = std::mem::MaybeUninit::<JPH_RMat4>::uninit();
        let motion = native_vec([velocity.x * dt, velocity.y * dt, velocity.z * dt]);
        // SAFETY: the transform is built from this body's own finite pose.
        unsafe {
            JPH_RMat4_RotationTranslation(cast.as_mut_ptr(), &rotation, &from);
        }
        let mut hits: Vec<StrikeCastHit> = Vec::with_capacity(STRIKE_CAST_CAP);
        let mut bits = QUERY_AVATAR;
        // SAFETY: `bits` is this function's local mask; `open_query_filter`
        // installs the process-wide query procs and hands back a filter this
        // function destroys below. The physics thread holds `system_lock`.
        let Ok(filter) = (unsafe { open_query_filter(&mut bits) }) else {
            return;
        };
        let mut cast_settings = std::mem::MaybeUninit::<JPH_ShapeCastSettings>::uninit();
        let strike_drops;
        // SAFETY:
        // Ownership: the settings object, the collector and its `hits` vector
        // are stack locals of this frame; the shape belongs to the body and is
        // read inside the query; the filter is the one `open_query_filter`
        // created above.
        // Lifetime: all of them outlive the synchronous cast below, and the
        // collector's `dropped` is copied out before it goes out of scope, so
        // the report below reads a plain `u64` and not a borrow of `hits`.
        // Threading: the physics thread holds `system_lock`; the cast runs on
        // this thread and its callback does not re-enter it.
        // Bounds: the collector stops keeping hits at `STRIKE_CAST_CAP` and
        // counts the rest, which the report below leaves a readout through
        // `physics.avatar-strike-cast-hits`; the path and the settings are
        // finite values this caller computed.
        unsafe {
            default_cast_settings(cast_settings.as_mut_ptr());
            let mut collector = StrikeHits {
                hits: &mut hits,
                dropped: 0,
            };
            let mut zero = zero_vec();
            JPH_NarrowPhaseQuery_CastShape2(
                JPH_PhysicsSystem_GetNarrowPhaseQuery(self.system),
                shape,
                cast.as_ptr(),
                &motion,
                cast_settings.as_ptr(),
                &mut zero,
                JPH_CollisionCollectorType_ClosestHit,
                Some(on_strike_cast_hit),
                (&raw mut collector).cast(),
                std::ptr::null(),
                filter,
                std::ptr::null(),
                std::ptr::null(),
            );
            strike_drops = collector.dropped;
            JPH_ObjectLayerFilter_Destroy(filter);
        }
        // The cast's dropped total, reported here as the sensor sweep reports
        // its own (`native.rs` 3631-3641): a collector past its cap keeps no
        // more and counts each drop, and a count that leaves no readout is a
        // bound this row cannot answer for.
        if strike_drops > 0 {
            ferroan_diag::drop_bound(
                ferroan_diag::PHYSICS_AVATAR_STRIKE_CAST_HITS,
                ferroan_diag::Kind::Hard,
                STRIKE_CAST_CAP as u64,
                (STRIKE_CAST_CAP as u64).saturating_add(strike_drops),
                "physics.strike",
            );
        }
        if hits.is_empty() {
            return;
        }
        let hit = hits[0];
        // The character whose marker the cast hit.
        let Some(index) = self
            .characters
            .iter()
            .position(|entry| entry.marker == hit.body)
        else {
            return;
        };
        let reach = hit.fraction * travel;
        let mass = self.characters[index].mass;
        // C# writes `mass <= 0.0 || !(travel - reach > self.characters[index].capsule_radius)` at 3679, and the negated form is
        // the one that takes a NaN through this branch: `!(x > y)` is true
        // when x is NaN, where `x <= y` would be false.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if mass <= 0.0 || !(travel - reach > self.characters[index].capsule_radius) {
            return;
        }
        // PenetrationAxis points from the cast body into the avatar; the normal
        // from the avatar into the body is its negation.
        let axis_length = length(hit.axis);
        // C# writes `!(axis_length > AXIS_MIN_LENGTH)` at 3683, and the negated form is
        // the one that takes a NaN through this branch: `!(x > y)` is true
        // when x is NaN, where `x <= y` would be false.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(axis_length > AXIS_MIN_LENGTH) {
            return;
        }
        let n = [
            -hit.axis[0] / axis_length,
            -hit.axis[1] / axis_length,
            -hit.axis[2] / axis_length,
        ];
        let ch = self.characters[index].character;
        let v_char = self.characters[index].step_velocity;
        let a = dot(v_char, n);
        let b = dot([velocity.x, velocity.y, velocity.z], n);
        // SAFETY: `ch` is this character's controller; the read copies one enum.
        let supported =
            unsafe { JPH_CharacterBase_GetGroundState(base(ch)) == JPH_GroundState_OnGround };
        let held_down = supported && n[2] > CHARACTER_FEET_NORMAL_Z;
        if !strikes(a, b, held_down)
            || self.something_nearer(shape, cast.as_ptr(), motion, jolt_id, dir, travel, reach)
        {
            return;
        }
        let lead = self.strike(
            index, jolt_id, other_mass, n, a, b, held_down, supported, dt,
        );
        // SAFETY:
        // Ownership: `jolt_id` is a body of this system; the write moves it to
        // the touch and wakes it.
        // Lifetime: `dir`, `motion`, `lead` and `reach` are locals or values
        // this function computed.
        // Threading: the physics thread holds `system_lock`.
        // Bounds: one body id, a finite pose and one finite vector.
        unsafe {
            let mut at = native_vec([
                from.x + dir[0] * reach + lead[0],
                from.y + dir[1] * reach + lead[1],
                from.z + dir[2] * reach + lead[2],
            ]);
            JPH_BodyInterface_SetPosition(self.bodies, jolt_id, &mut at, JPH_Activation_Activate);
        }
    }

    /// `SomethingNearer` (3700-3715): whether a surface facing the body's motion
    /// lies in its way nearer than `reach` — then Jolt meets that first. What
    /// the body only slides along is not in its way. The pin gives it seven
    /// parameters, its `uint self` becoming `self_id` (3700), so the named
    /// ones match and the lint counts eight with `self`.
    #[allow(clippy::too_many_arguments)]
    fn something_nearer(
        &mut self,
        shape: *const JPH_Shape,
        cast: *const JPH_RMat4,
        motion: JPH_Vec3,
        self_id: u32,
        dir: [f32; 3],
        travel: f32,
        reach: f32,
    ) -> bool {
        let mut bits = QUERY_TERRAIN | QUERY_STATIC | QUERY_DYNAMIC;
        // SAFETY: `bits` is this function's local mask; the filter is destroyed
        // before this returns.
        let Ok(filter) = (unsafe { open_query_filter(&mut bits) }) else {
            return false;
        };
        let mut hits: Vec<WayCastHit> = Vec::new();
        let mut cast_settings = std::mem::MaybeUninit::<JPH_ShapeCastSettings>::uninit();
        let way_drops;
        // SAFETY:
        // Ownership: the settings object and the collector are stack locals of
        // this frame; the shape belongs to the body and is read inside the
        // query.
        // Lifetime: both outlive the synchronous cast below.
        // Threading: the physics thread holds `system_lock`; the cast runs on
        // this thread and its callback does not re-enter it.
        // Bounds: the collector stops keeping hits at `SWEEP_HIT_CAP` and counts
        // the rest, which the report below leaves a readout through
        // `physics.avatar-strike-cast-hits`; the path and the settings are finite
        // values this caller computed. The collector's `dropped` is copied out
        // before it goes out of scope, so that report reads a plain `u64`.
        unsafe {
            default_cast_settings(cast_settings.as_mut_ptr());
            let mut collector = WayHits {
                hits: &mut hits,
                dropped: 0,
            };
            let mut zero = zero_vec();
            JPH_NarrowPhaseQuery_CastShape2(
                JPH_PhysicsSystem_GetNarrowPhaseQuery(self.system),
                shape,
                cast,
                &motion,
                cast_settings.as_ptr(),
                &mut zero,
                JPH_CollisionCollectorType_AllHit,
                Some(on_way_cast_hit),
                (&raw mut collector).cast(),
                std::ptr::null(),
                filter,
                std::ptr::null(),
                std::ptr::null(),
            );
            way_drops = collector.dropped;
            JPH_ObjectLayerFilter_Destroy(filter);
        }
        if way_drops > 0 {
            ferroan_diag::drop_bound(
                ferroan_diag::PHYSICS_AVATAR_STRIKE_CAST_HITS,
                ferroan_diag::Kind::Hard,
                SWEEP_HIT_CAP as u64,
                (SWEEP_HIT_CAP as u64).saturating_add(way_drops),
                "physics.strike",
            );
        }
        hits.iter().any(|hit| {
            if hit.body == self_id || hit.fraction * travel >= reach {
                return false;
            }
            let len = length(hit.axis);
            len > AXIS_MIN_LENGTH
                && dot(
                    [hit.axis[0] / len, hit.axis[1] / len, hit.axis[2] / len],
                    dir,
                ) > 0.1
        })
    }
}

/// `held_mass`: `JoltBodyRecord.Mass` (2512) through either of the scene's two
/// body tables. Zero on a static box and on a part that has none.
fn held_mass(held: &super::HeldRef<'_>) -> f32 {
    match held {
        super::HeldRef::Box(held) => held.mass,
        super::HeldRef::Prim(held) => held.body_mass,
    }
}

/// `PointVelocity` (3314-3318): a body's velocity at a world point — its
/// centre of mass's, and its turning about it.
///
/// # Safety
/// `bodies` is the scene's body interface and `jid` a body of its system, both
/// alive for the call. The physics thread holds `system_lock`. The three reads
/// copy one vector each and take no ownership.
unsafe fn point_velocity(bodies: *mut JPH_BodyInterface, jid: u32, point: [f32; 3]) -> [f32; 3] {
    let mut com = zero_vec();
    let mut linear = zero_vec();
    let mut angular = zero_vec();
    // SAFETY: as this function's `# Safety` above. `bodies` is the scene's own
    // interface, `jid` a body of it, and the three vectors are locals this
    // function owns. The caller holds `system_lock`, so the body is neither
    // moved nor destroyed under the reads.
    unsafe {
        JPH_BodyInterface_GetCenterOfMassPosition(bodies, jid, &mut com);
        JPH_BodyInterface_GetLinearVelocity(bodies, jid, &mut linear);
        JPH_BodyInterface_GetAngularVelocity(bodies, jid, &mut angular);
    }
    let r = [point[0] - com.x, point[1] - com.y, point[2] - com.z];
    let cross = [
        angular.y * r[2] - angular.z * r[1],
        angular.z * r[0] - angular.x * r[2],
        angular.x * r[1] - angular.y * r[0],
    ];
    [
        linear.x + cross[0],
        linear.y + cross[1],
        linear.z + cross[2],
    ]
}

/// `Strikes` (3418): whether a loose object strikes the avatar. It comes at it
/// faster than [`STRIKE_SPEED`] and faster than the avatar moves that way, or it
/// comes down on an avatar that holds it up. `a` and `b` are the avatar's and
/// the object's speeds along the contact normal, from the avatar into the
/// object.
fn strikes(a: f32, b: f32, held: bool) -> bool {
    (b < -STRIKE_SPEED && a > b) || (held && b < 0.0)
}

/// `CarriedVelocity` (4352-4369): the velocity the bodies Jolt let push the
/// avatar in this update carry it at, starting from the velocity it moved with.
/// Along each such contact's normal it moves away no slower than a body coming
/// at it. `None` when no body pushed it. A body may push it on the terms
/// `NoteCharacterBodyContact` gives Jolt: a loose object, not under its feet,
/// that touched it before or has struck it.
///
/// # Safety
/// `bodies` is the scene's no-lock body interface and every id in `contacts` a
/// body of its system, alive for the call. The physics thread holds
/// `system_lock`.
unsafe fn carried_velocity(
    contacts: &[CharacterBodyContact],
    struck_by: &[u32],
    bodies: *mut JPH_BodyInterface,
    velocity: [f32; 3],
) -> Option<[f32; 3]> {
    let mut carried: Option<[f32; 3]> = None;
    for contact in contacts {
        if !contact.loose
            || contact.normal[2] > CHARACTER_FEET_NORMAL_Z
            || (contact.phase == ContactPhase::Begin && !struck_by.contains(&contact.body_jolt_id))
        {
            continue;
        }
        let b = dot(
            point_velocity(bodies, contact.body_jolt_id, contact.point),
            contact.normal,
        );
        // Not coming at it: the avatar is pushing it, or they part.
        // C# writes `!(b < 0.0)` at 4362, and the negated form is
        // the one that takes a NaN through this branch: `!(x > y)` is true
        // when x is NaN, where `x <= y` would be false.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(b < 0.0) {
            continue;
        }
        let v = carried.unwrap_or(velocity);
        let a = dot(v, contact.normal);
        carried = Some(if a > b {
            let share = b - a;
            [
                v[0] + contact.normal[0] * share,
                v[1] + contact.normal[1] * share,
                v[2] + contact.normal[2] * share,
            ]
        } else {
            v
        });
    }
    carried
}

/// `RelaxArrivalCarry` (4008-4021): the velocity an avatar arrived with taken
/// to the step's walking intent. It stays as it was in the air, and on walkable
/// ground, and while flying, the part of it beyond the intent fades. Returns the
/// horizontal velocity to move with and writes the record's carry.
fn relax_arrival_carry(
    entry: &mut CharacterEntry,
    intent: [f32; 3],
    on_walkable: bool,
    dt: f32,
) -> [f32; 3] {
    let mut rel = [
        entry.carry[0] - intent[0],
        entry.carry[1] - intent[1],
        entry.carry[2] - intent[2],
    ];
    if on_walkable {
        let fade = (-dt / ARRIVAL_CARRY_FADE_SECONDS).exp();
        rel = [rel[0] * fade, rel[1] * fade, rel[2] * fade];
    }
    if length_sq(rel) < CARRY_SETTLED_LENGTH_SQ {
        entry.carry = [0.0; 3];
        return intent;
    }
    entry.carry = [intent[0] + rel[0], intent[1] + rel[1], intent[2] + rel[2]];
    entry.carry
}

/// `FadePush` (4508-4522): after the move, what blocked the avatar takes the
/// push speed it blocked (a wall stops it), then the push speed fades on
/// walkable ground and when flying.
///
/// # Safety
/// `ch` is this entry's controller, alive for the call, and the physics thread
/// holds `system_lock`. The two reads copy one pose and one enum each.
unsafe fn fade_push(
    entry: &mut CharacterEntry,
    ch: *mut JPH_CharacterVirtual,
    commanded: [f32; 3],
    start_pos: [f32; 3],
    dt: f32,
) {
    let end = position_of(ch);
    let moved = [
        (end[0] - start_pos[0]) / dt,
        (end[1] - start_pos[1]) / dt,
        (end[2] - start_pos[2]) / dt,
    ];
    // `new Vector2(commanded.X, commanded.Y).Length()`: the level speed.
    let wanted = (commanded[0] * commanded[0] + commanded[1] * commanded[1]).sqrt();
    let made = (moved[0] * moved[0] + moved[1] * moved[1]).sqrt();
    if wanted > 0.01 && made < wanted {
        let share = made / wanted;
        entry.push = [entry.push[0] * share, entry.push[1] * share, entry.push[2]];
    }
    let fade = if entry.flying {
        PUSH_FADE_FLYING_SECONDS
    } else if JPH_CharacterBase_GetGroundState(base(ch)) == JPH_GroundState_OnGround {
        PUSH_FADE_ON_GROUND_SECONDS
    } else {
        0.0
    };
    if fade > 0.0 {
        let k = (-dt / fade).exp();
        entry.push = [entry.push[0] * k, entry.push[1] * k, entry.push[2] * k];
    }
    // With the push faded to nothing, the avatar is as one never pushed.
    if length_sq(entry.push) < PUSH_SETTLED_LENGTH_SQ {
        entry.push = [0.0; 3];
    }
}

/// `AdvanceForceCarry` (4463-4469): the velocity a constant force has given,
/// `h` seconds on: `v' = a - v / tau`, solved exactly, so it is the same at any
/// step rate. With no fade (`tau` 0) it is `v + a h`; with one it settles at
/// `a tau`. The exponential is the float `MathF.Exp`, as the pin's is.
fn advance_force_carry(v: [f32; 3], a: [f32; 3], tau: f32, h: f32) -> [f32; 3] {
    // C# writes `!(tau > 0f)` (4465): a NaN tau takes this branch too, as the
    // negated form is the one that lets a NaN through.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(tau > 0.0) {
        return [v[0] + a[0] * h, v[1] + a[1] * h, v[2] + a[2] * h];
    }
    let steady = [a[0] * tau, a[1] * tau, a[2] * tau];
    let k = (-h / tau).exp();
    [
        steady[0] + (v[0] - steady[0]) * k,
        steady[1] + (v[1] - steady[1]) * k,
        steady[2] + (v[2] - steady[2]) * k,
    ]
}

/// `CapLength` (4474-4478): scale `v` to at most `cap`, leaving it alone at or
/// under. `v.Length()` is the float length, and the scale is `cap / len`.
fn cap_length(v: [f32; 3], cap: f32) -> [f32; 3] {
    let len = length(v);
    if len > cap {
        let share = cap / len;
        [v[0] * share, v[1] * share, v[2] * share]
    } else {
        v
    }
}

/// `DefaultCastSettings` (4746-4755): the same tolerances Jolt seeds, the cast's
/// all-edges mode, both back-face modes and the two false switches. The sensor
/// sweep writes the same seven fields inline (`native.rs` 3478-3484).
///
/// # Safety
/// `settings` is a stack local this caller owns and Jolt fills; it outlives
/// every cast that reads it.
unsafe fn default_cast_settings(settings: *mut JPH_ShapeCastSettings) {
    // SAFETY: as this function's `# Safety` above. `settings` is the stack
    // local the calling cast owns and Jolt fills, it outlives every read here,
    // and the writes below touch the seven fields of one such local and nothing
    // else. No other thread reaches it: the cast that reads it runs on the
    // physics thread that built it.
    unsafe {
        JPH_ShapeCastSettings_Init(settings);
        let cast = settings;
        (*cast).base.activeEdgeMode = JPH_ActiveEdgeMode_CollideWithAll;
        (*cast).base.collisionTolerance = JOLT_COLLISION_TOLERANCE;
        (*cast).base.penetrationTolerance = JOLT_PENETRATION_TOLERANCE;
        (*cast).backFaceModeTriangles = JPH_BackFaceMode_IgnoreBackFaces;
        (*cast).backFaceModeConvex = JPH_BackFaceMode_IgnoreBackFaces;
        (*cast).returnDeepestPoint = false;
        (*cast).useShrunkenShapeAndConvexRadius = false;
    }
}

/// One hit of [`RegionScene::strike_avatar_in_the_way`]'s closest cast: the body
/// the avatar's marker is on, how far along the path it was met, and the
/// penetration axis the normal is negated from.
#[derive(Clone, Copy)]
struct StrikeCastHit {
    body: u32,
    fraction: f32,
    axis: [f32; 3],
}

/// The avatar cast's collector. [`STRIKE_CAST_CAP`] is one: the pin asks for
/// `ClosestHit` and reads `_avatarCastHits[0]` (3672-3673), so a second hit is
/// never read and is counted, not kept.
struct StrikeHits<'a> {
    hits: &'a mut Vec<StrikeCastHit>,
    dropped: u64,
}

/// # Safety
/// joltc's arguments for this collector: `context` is the lending frame's
/// [`StrikeHits`] and `result` the one hit the cast produced, live for this
/// call.
unsafe extern "C" fn on_strike_cast_hit(context: *mut c_void, result: *const JPH_ShapeCastResult) {
    // SAFETY:
    // Ownership: the collector is a stack local of the lending frame; the hit
    // is copied out and nothing is taken.
    // Lifetime: joltc calls this inside the cast, before that frame returns,
    // and the collector outlives the call.
    // Threading: the cast runs on the physics thread between the character
    // phase and `Update2`, outside any callback, and does not take
    // `system_lock`.
    // Bounds: the push happens only below the cap and the count past it
    // saturates; the reads are the one result joltc passed.
    unsafe {
        let collector = &mut *context.cast::<StrikeHits>();
        if collector.hits.len() >= STRIKE_CAST_CAP {
            collector.dropped = collector.dropped.saturating_add(1);
            return;
        }
        collector.hits.push(StrikeCastHit {
            body: (*result).bodyID2,
            fraction: (*result).fraction,
            axis: [
                (*result).penetrationAxis.x,
                (*result).penetrationAxis.y,
                (*result).penetrationAxis.z,
            ],
        });
    }
}

/// One hit of [`RegionScene::something_nearer`]'s all-hit cast.
struct WayCastHit {
    body: u32,
    fraction: f32,
    axis: [f32; 3],
}

/// The way cast's collector, capped as the sensor sweep's path cast is, at the
/// same [`SWEEP_HIT_CAP`]: joltc's callback returns unit and cannot stop a
/// query early, so a hit past the cap is counted, not kept. The count reports
/// under `physics.avatar-strike-cast-hits` once the cast ends, which is the
/// sweep's own shape at `native.rs` 3631-3641 and not that sweep's id, whose
/// row names `native.rs` as its site.
struct WayHits<'a> {
    hits: &'a mut Vec<WayCastHit>,
    dropped: u64,
}

/// # Safety
/// As for [`on_strike_cast_hit`], with [`WayHits`] as the collector.
unsafe extern "C" fn on_way_cast_hit(context: *mut c_void, result: *const JPH_ShapeCastResult) {
    // SAFETY: as [`on_strike_cast_hit`]'s own, naming this collector.
    unsafe {
        let collector = &mut *context.cast::<WayHits>();
        if collector.hits.len() >= SWEEP_HIT_CAP {
            collector.dropped = collector.dropped.saturating_add(1);
            return;
        }
        collector.hits.push(WayCastHit {
            body: (*result).bodyID2,
            fraction: (*result).fraction,
            axis: [
                (*result).penetrationAxis.x,
                (*result).penetrationAxis.y,
                (*result).penetrationAxis.z,
            ],
        });
    }
}

/// `ApplyPushes` (4031-4062): the pushes received since the last step folded
/// into the velocity this step moves with. Pushes may add speed up to the
/// cap, never past it, and never past the speed the avatar already had. With
/// no push ever sent (the push row), this returns the velocity it was given
/// and refills the allowance; the component adds still run, because `-0.0`
/// plus `+0.0` is `+0.0`.
fn apply_pushes(
    entry: &mut CharacterEntry,
    vel: [f32; 3],
    cap: f32,
    recovery: f32,
    dt: f32,
) -> [f32; 3] {
    // C# writes `!(cap > 0f)` (4034): a NaN cap takes this branch too.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(cap > 0.0) {
        entry.push = [0.0; 3];
        entry.pending_push = [0.0; 3];
        return vel;
    }
    entry.push_allowance = lesser(cap, entry.push_allowance + at_least(0.0, recovery) * dt);
    let before = if entry.flying {
        entry.push
    } else {
        [entry.push[0], entry.push[1], vel[2]]
    };
    let add = entry.pending_push;
    entry.pending_push = [0.0; 3];
    let mut after = [before[0] + add[0], before[1] + add[1], before[2] + add[2]];
    let limit = at_least(length(before), cap);
    if length_sq(after) > limit * limit {
        // The part of this step's pushes that takes the speed to the limit:
        // `|before + t add| = limit`.
        let a = length_sq(add);
        let b = 2.0 * dot(before, add);
        let c = length_sq(before) - limit * limit;
        let t = if a > 0.0 {
            // C# (4052): `(-b + MathF.Sqrt(MathF.Max(0f, b * b - 4f * a * c))) / (2f * a)` —
            // the square root takes the clamped discriminant only, not the
            // whole numerator.
            (-b + at_least(0.0, (b * b) - (4.0 * a * c)).sqrt()) / (2.0 * a)
        } else {
            0.0
        };
        let t = t.clamp(0.0, 1.0);
        after = [
            before[0] + add[0] * t,
            before[1] + add[1] * t,
            before[2] + add[2] * t,
        ];
    }
    if entry.flying {
        entry.push = after;
        return [vel[0] + after[0], vel[1] + after[1], vel[2] + after[2]];
    }
    entry.push = [after[0], after[1], 0.0];
    [vel[0] + after[0], vel[1] + after[1], after[2]]
}

/// The gate sweep's body cap: the pin's `stackalloc BodyId[8]` (3269) and
/// `CollectUniqueBodies`'s stop at the caller's buffer capacity
/// (4894-4912).
const GATE_SWEEP_CAP: usize = 8;

/// The gate sweep's collector: the distinct Dynamic-layer bodies of one
/// synchronous query, in first-hit order, capped at [`GATE_SWEEP_CAP`]. The
/// pin's query filter drops the other layers and this collector drops them
/// the same way; a body the scene does not hold cannot be found — every body
/// of this scene is in `prims` or `more_bodies`, and the terrain and the
/// markers are not on the Dynamic layer — so the cap keeps the pin's first
/// eight, in the pin's order.
struct GateHits {
    bodies: *mut JPH_BodyInterface,
    ids: Vec<u32>,
}

unsafe extern "C" fn gate_hit(
    context: *mut c_void,
    hit: *const oxijolt_sys::JPH_CollideShapeResult,
) -> f32 {
    // SAFETY: `loose_object_sweep` exclusively lends the stack collector for
    // this synchronous call on the owner thread. Jolt owns one valid result
    // and its live body ID for this callback. The no-lock interface belongs
    // to the same idle system.
    let (hits, id, layer) = unsafe {
        let hits = &mut *context.cast::<GateHits>();
        let id = (*hit).bodyID2;
        let layer = oxijolt_sys::JPH_BodyInterface_GetObjectLayer(hits.bodies, id);
        (hits, id, layer)
    };
    if hits.ids.len() < GATE_SWEEP_CAP && layer == LAYER_DYNAMIC && !hits.ids.contains(&id) {
        hits.ids.push(id);
    }
    if hits.ids.len() == GATE_SWEEP_CAP {
        -f32::MAX
    } else {
        f32::MAX
    }
}

/// The gate's `OverlapBox` query (4776-4799) at the Dynamic filter: the
/// distinct Dynamic-layer bodies overlapping the box at `center` with
/// `half` extents, in first-hit order, up to eight. Unlike
/// `overlap_dynamic_bodies` the extents are the caller's own — no wake
/// margin grows them — and the answer keeps first-hit order instead of
/// sorting, as `CollectUniqueBodies` does. The collision settings are Jolt's
/// own defaults, which are the pin's `DefaultCollideSettings` values
/// (4734-4745): the 1e-4 tolerances, the zero separation distance, the
/// active-edge and back-face modes. The orientation is the identity the pin
/// passes (3270), usable by construction (2037).
fn loose_object_sweep(
    system: *mut JPH_PhysicsSystem,
    center: [f32; 3],
    half: [f32; 3],
) -> Vec<u32> {
    if !center.iter().all(|n| n.is_finite()) || !half.iter().all(|n| n.is_finite()) {
        return Vec::new();
    }
    let mut transform = std::mem::MaybeUninit::uninit();
    let mut settings = std::mem::MaybeUninit::uninit();
    // SAFETY: this caller holds the system and owns the temporary shape
    // reference, released after the synchronous query. Jolt initializes both
    // local outputs. The owner thread runs between updates, and the query and
    // collector cannot outlive this call. The extents are the sweep's own
    // finite half-extents of a capsule geometry, the collector stores at most
    // the eight ids the pin's stack buffer holds, and the body interface is
    // the system's own no-lock one for this idle moment.
    unsafe {
        let shape = JPH_BoxShape_Create(&native_vec(half), convex_radius(half));
        if shape.is_null() {
            return Vec::new();
        }
        let mut hits = GateHits {
            bodies: JPH_PhysicsSystem_GetBodyInterfaceNoLock(system),
            ids: Vec::with_capacity(GATE_SWEEP_CAP),
        };
        JPH_RMat4_RotationTranslation(
            transform.as_mut_ptr(),
            &identity_quat(),
            &native_vec(center),
        );
        JPH_CollideShapeSettings_Init(settings.as_mut_ptr());
        JPH_NarrowPhaseQuery_CollideShape(
            JPH_PhysicsSystem_GetNarrowPhaseQuery(system),
            shape.cast(),
            &native_vec([1.0; 3]),
            transform.as_ptr(),
            settings.as_ptr(),
            &mut native_vec([0.0; 3]),
            Some(gate_hit),
            (&raw mut hits).cast(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
        );
        JPH_Shape_Destroy(shape.cast());
        hits.ids
    }
}

/// `SetClear` (4335-4343): out sideways, left `SetOutClearance` further on,
/// clear of the face. Returns whether it was moved.
fn set_clear(ch: *mut JPH_CharacterVirtual, set_out: [f32; 3]) -> bool {
    let level = [set_out[0], set_out[1], 0.0];
    let across = length(level);
    // C# writes `!(across > PlacedSetOutSlack)` (4340).
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(across > PLACED_SET_OUT_SLACK) {
        return false;
    }
    let scale = SET_OUT_CLEARANCE / across;
    // SAFETY:
    // Ownership: `ch` is the caller's controller; the setter writes its
    // position.
    // Lifetime: `position` is a local Jolt copies from.
    // Threading: the caller holds `system_lock`.
    // Bounds: one finite vector scaled by a positive quotient.
    unsafe {
        let mut position = zero_vec();
        JPH_CharacterVirtual_GetPosition(ch, &mut position);
        position.x += level[0] * scale;
        position.y += level[1] * scale;
        position.z += level[2] * scale;
        JPH_CharacterVirtual_SetPosition(ch, &position);
    }
    true
}

/// `IsUsable` (2038-2041): finite, and at least this long squared.
fn usable_orientation(q: [f32; 4]) -> bool {
    q.iter().all(|v| v.is_finite()) && dot4(q) >= MIN_QUATERNION_LENGTH_SQ
}

/// The controller as its base: the bindings keep `CharacterVirtual` and
/// `CharacterBase` as separate opaque types, as Jolt's C++ inheritance does.
fn base(ch: *mut JPH_CharacterVirtual) -> *mut JPH_CharacterBase {
    ch.cast()
}

/// `BuildStandingCapsule` (3744-3761): cook a Z-up standing capsule and return
/// both halves, `(wrapper, inner)`. Jolt's `CapsuleShape` axis is Y, so the
/// capsule is wrapped in a `RotatedTranslatedShape` rotated Y->Z
/// (`CapsuleYToZ`, 710); the wrapper holds a native reference to the inner and
/// the two are destroyed together, by `remove_character` or by the swap in
/// `set_character_shape`. Each axis takes the pin's `MathF.Max(0.01f, …)`
/// floor, which `add_character` (3042) and `SetCharacterShape` (3876) both
/// reach through here.
///
/// A null from any of the three calls is the cook refusal `RequireCooked`
/// answers, and the inner capsule leaves with it — the pin's `catch` at
/// 3757-3760 disposes the capsule and rethrows, and the binding turns the
/// throw into the same refusal.
///
/// The caller holds `system_lock`, so no `Update2` or destroy runs during the
/// cook, and the returned pair is the caller's to destroy exactly once.
///
/// SAFETY:
/// Ownership: the three creates hand over ownership of what they return; every
/// early return below destroys what it already holds and returns nothing, and
/// the one success path returns both pointers to the caller, which stores them
/// in a `CharacterEntry` whose destroys are `remove_character` and `Drop`.
/// Lifetime: `zero_vec()` and `quarter_turn_x()` are temporaries the settings
/// constructor copies from before returning; nothing stored points at them.
/// Threading: the caller is the physics thread and holds `system_lock`.
/// Bounds: two finite floats, each clamped; at most one capsule, one settings
/// and one wrapper are alive from this call.
pub(crate) unsafe fn cook_standing_capsule(
    half_height: f32,
    radius: f32,
) -> Result<(*mut JPH_Shape, *mut JPH_Shape), NativeError> {
    let capsule = JPH_CapsuleShape_Create(at_least(0.01, half_height), at_least(0.01, radius));
    if capsule.is_null() {
        return Err(NativeError::Cook);
    }
    let inner = capsule.cast::<JPH_Shape>();
    let rt = JPH_RotatedTranslatedShapeSettings_Create2(
        &zero_vec(),
        &quarter_turn_x(),
        inner.cast_const(),
    );
    if rt.is_null() {
        JPH_Shape_Destroy(inner);
        return Err(NativeError::Cook);
    }
    let wrapper = JPH_RotatedTranslatedShapeSettings_CreateShape(rt).cast::<JPH_Shape>();
    JPH_ShapeSettings_Destroy(rt.cast());
    if wrapper.is_null() {
        JPH_Shape_Destroy(inner);
        return Err(NativeError::Cook);
    }
    Ok((wrapper, inner))
}

/// `MakeCharacterSettings` (3172) over the `JPH_CharacterVirtualSettings_Init`
/// defaults, as the binding's `ToNative` writes them: the explicit fields over
/// everything `Init` set. The caller fills in the one field that is a pointer:
/// the cooked standing capsule. The defaults themselves are written directly,
/// not taken from a per-call `Init` — see `character_settings_defaults`.
pub(crate) fn character_settings(
    desc: &MarkerDesc,
    scene: &super::SceneSettings,
) -> JPH_CharacterVirtualSettings {
    character_settings_for(
        desc.radius,
        desc.max_slope_angle,
        desc.mass,
        desc.push_strength,
        scene,
    )
}

/// The same six fields the pin's `MakeCharacterSettings` (3172-3187) writes,
/// over the values a caller holds rather than over a descriptor. The create
/// reaches it through [`character_settings`] (3043);
/// `ReplaceCharacterForSupportRadius` (3920) reaches it over a record, whose
/// radius, slope, mass and push strength the record keeps of its own. The
/// shape stays the caller's to fill: both callers cook one first.
pub(crate) fn character_settings_for(
    radius: f32,
    max_slope_angle: f32,
    mass: f32,
    push_strength: f32,
    scene: &super::SceneSettings,
) -> JPH_CharacterVirtualSettings {
    let mut settings = character_settings_defaults();
    settings.base.up = JPH_Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };
    settings.base.supportingVolume = JPH_Plane {
        normal: JPH_Vec3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        },
        distance: -at_least(0.01, radius),
    };
    settings.base.maxSlopeAngle = max_slope_angle;
    settings.base.enhancedInternalEdgeRemoval = scene.avatar_enhanced_edge_removal;
    settings.mass = mass;
    settings.maxStrength = at_least(0.0, push_strength) * PUSH_STRENGTH_BASE_NEWTONS;
    settings
}

/// The `JPH_CharacterVirtualSettings_Init` defaults (joltc.cpp 8427-8454,
/// over Jolt 5.6's `CharacterVirtualSettings` and `CharacterBaseSettings`
/// constructor defaults), written directly. `Init` cannot run per character:
/// on a shapeless default settings it allocates an `EmptyShapeSettings`
/// (refcount 1; its pointer is a C++ local in `JPH_CharacterBaseSettings_Init`,
/// joltc.cpp 8149-8150, unreachable after the call) and an `EmptyShape`
/// (refcount 2: the settings' cached result and the caller's `base.shape`),
/// and `character_settings` overwrites `base.shape` with the cooked capsule
/// without freeing either — one leaked shape pair per avatar arrival, without
/// bound over the region's uptime. The pin's binding leaks the same pair per
/// managed settings object (JoltPhysicsSharp 2.22.0 decompiled: its constructor
/// calls `Init` on a stack local); TRANQUILLITY_BUGS.md TB277 records that.
///
/// `the_direct_defaults_match_the_binding_init` compares every field below
/// against a live `Init` on each test run, so the transcription cannot drift.
/// `ID` is the one non-constant default, taken from `next_character_id`, the
/// replica of Jolt's own counter; the null `shape` is the fix's point — the
/// caller fills the capsule, and nothing ever holds the leaked pair.
fn character_settings_defaults() -> JPH_CharacterVirtualSettings {
    JPH_CharacterVirtualSettings {
        base: JPH_CharacterBaseSettings {
            // `Vec3::sAxisY()` (CharacterBase.h 34).
            up: JPH_Vec3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            // `Plane(Vec3::sAxisY(), -1.0e10f)` (CharacterBase.h 39).
            supportingVolume: JPH_Plane {
                normal: JPH_Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                distance: -1.0e10,
            },
            // `DegreesToRadians(50.0f)` (CharacterBase.h 42; Math.h 16-19
            // writes it `inV * (JPH_PI / 180.0f)`, the association this
            // mirrors).
            maxSlopeAngle: 50.0 * (std::f32::consts::PI / 180.0),
            // CharacterBase.h 45.
            enhancedInternalEdgeRemoval: false,
            // `Init` stores a leaked `EmptyShape` here (joltc.cpp 8149-8152);
            // the direct write carries null and the caller fills the capsule.
            shape: std::ptr::null(),
        },
        ID: next_character_id(),
        // CharacterVirtual.h 37 and 40.
        mass: 70.0,
        maxStrength: 100.0,
        // `Vec3::sZero()` (CharacterVirtual.h 43).
        shapeOffset: JPH_Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        // `EBackFaceMode::CollideWithBackFaces` (CharacterVirtual.h 46), the
        // bindings' enum constant 1.
        backFaceMode: JPH_BackFaceMode_CollideWithBackFaces,
        // CharacterVirtual.h 47-55, the library's own defaults.
        predictiveContactDistance: 0.1,
        maxCollisionIterations: 5,
        maxConstraintIterations: 15,
        minTimeRemaining: 1.0e-4,
        collisionTolerance: 1.0e-3,
        characterPadding: 0.02,
        maxNumHits: 256,
        hitReductionCosMaxAngle: 0.999,
        penetrationRecoverySpeed: 1.0,
        // `mInnerBodyShape` is null, so `Init` skips it (joltc.cpp 8449-8453)
        // and the memset zero stands.
        innerBodyShape: std::ptr::null(),
        // The default `BodyID` is the invalid one (BodyID.h 17, 24-26; the
        // member is CharacterVirtual.h 65), whose
        // `GetIndexAndSequenceNumber` is its raw value.
        innerBodyIDOverride: INVALID_CHARACTER_ID,
        // CharacterVirtual.h 68.
        innerBodyLayer: 0,
    }
}

/// Jolt's `CharacterID` counter (`CharacterID.h` 74-92): starts at 1, each
/// call takes the next value and skips the invalid id. The per-call `Init`
/// consumed it; the direct-write defaults take it per character, so characters
/// get the same sequential ids the binding's per-call `Init` gave them.
static NEXT_CHARACTER_ID: AtomicU32 = AtomicU32::new(1);

/// `CharacterID::cInvalidCharacterID` (`CharacterID.h` 17), the id the counter
/// skips; also the raw value of the default `BodyID` (`BodyID.h` 17, 24-26),
/// which `innerBodyIDOverride` carries.
const INVALID_CHARACTER_ID: u32 = 0xFFFF_FFFF;

fn next_character_id() -> u32 {
    loop {
        let next = NEXT_CHARACTER_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if next != INVALID_CHARACTER_ID {
            return next;
        }
    }
}

/// The Z-up remap of the stair settings (4242-4256): the step-up height and
/// the stick-to-floor pull come from the record's step height, over the
/// JoltPhysicsSharp 2.22.0 constructor's defaults for the four fields the
/// remap does not touch.
pub(crate) fn extended_update(
    step_height: f32,
    step_up: bool,
    stick: bool,
) -> JPH_ExtendedUpdateSettings {
    JPH_ExtendedUpdateSettings {
        stickToFloorStepDown: if stick {
            vec3([0.0, 0.0, -at_least(0.05, step_height)])
        } else {
            zero_vec()
        },
        walkStairsStepUp: if step_up {
            vec3([0.0, 0.0, at_least(0.0, step_height)])
        } else {
            zero_vec()
        },
        walkStairsMinStepForward: STEP_MIN_FORWARD,
        walkStairsStepForwardTest: STEP_FORWARD_TEST,
        walkStairsCosAngleForwardContact: stairs_cos_angle(),
        walkStairsStepDownExtra: zero_vec(),
    }
}

fn vec3(v: [f32; 3]) -> JPH_Vec3 {
    JPH_Vec3 {
        x: v[0],
        y: v[1],
        z: v[2],
    }
}

fn quat(q: [f32; 4]) -> JPH_Quat {
    JPH_Quat {
        x: q[0],
        y: q[1],
        z: q[2],
        w: q[3],
    }
}

fn arr3(v: JPH_Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn position_of(ch: *mut JPH_CharacterVirtual) -> [f32; 3] {
    let mut position = zero_vec();
    // SAFETY: the caller holds `system_lock`; `ch` is a live controller and
    // the getter copies one vector into the local.
    unsafe {
        JPH_CharacterVirtual_GetPosition(ch, &mut position);
    }
    arr3(position)
}

/// `Vector3.LengthSquared`: `(X*X + Y*Y) + Z*Z`, the left-to-right sum.
fn length_sq(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]
}

/// `Vector3.Length`.
fn length(v: [f32; 3]) -> f32 {
    length_sq(v).sqrt()
}

/// `Vector3.Dot`: `(a.X*b.X + a.Y*b.Y) + a.Z*b.Z`, the left-to-right sum.
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]
}

/// `Quaternion.LengthSquared`.
fn dot4(q: [f32; 4]) -> f32 {
    ((q[0] * q[0] + q[1] * q[1]) + q[2] * q[2]) + q[3] * q[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One run of the pushes recording: the cap and the recovery the backend
    /// ran under, and its vectors.
    struct PushRun {
        cap: f32,
        recovery: f32,
        vectors: Vec<(String, PushVector)>,
    }

    /// One vector: the record's four inputs, the velocity and step length
    /// given to `ApplyPushes`, and everything the pin's call returned or
    /// wrote back.
    struct PushVector {
        flying: bool,
        push: [f32; 3],
        pending: [f32; 3],
        allowance: f32,
        vel: [f32; 3],
        out_vel: [f32; 3],
        out_push: [f32; 3],
        out_pending: [f32; 3],
        out_allowance: f32,
    }

    impl Default for PushVector {
        fn default() -> Self {
            Self {
                flying: false,
                push: [0.0; 3],
                pending: [0.0; 3],
                allowance: 0.0,
                vel: [0.0; 3],
                out_vel: [0.0; 3],
                out_push: [0.0; 3],
                out_pending: [0.0; 3],
                out_allowance: 0.0,
            }
        }
    }

    fn hex_one(rest: &[&str], what: &str) -> f32 {
        assert_eq!(rest.len(), 1, "{what}: one hex float expected");
        f32::from_bits(u32::from_str_radix(rest[0], 16).expect("hex bits"))
    }

    fn hex_vec(rest: &[&str], what: &str) -> [f32; 3] {
        assert_eq!(rest.len(), 3, "{what}: three hex floats expected");
        [
            hex_one(&rest[..1], what),
            hex_one(&rest[1..2], what),
            hex_one(&rest[2..3], what),
        ]
    }

    /// The fixture's step length and runs. The header's provenance and
    /// descriptor lines are the recorder's; a key this test does not know is
    /// a failure, not a skip.
    fn parse_pushes(text: &str) -> (f32, Vec<PushRun>) {
        let mut dt = f32::NAN;
        let mut runs: Vec<PushRun> = Vec::new();
        let mut name = String::new();
        let mut cap = f32::NAN;
        let mut recovery = f32::NAN;
        let mut vectors: Vec<(String, PushVector)> = Vec::new();
        let mut current: Option<(String, PushVector)> = None;
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(key) = words.next() else { continue };
            let rest: Vec<&str> = words.collect();
            match key {
                "dt" => dt = hex_one(&rest, "dt"),
                "run" => {
                    if let Some(pair) = current.take() {
                        vectors.push(pair);
                    }
                    if !name.is_empty() {
                        runs.push(PushRun {
                            cap,
                            recovery,
                            vectors: std::mem::take(&mut vectors),
                        });
                    }
                    name = rest.first().expect("run name").to_string();
                    cap = f32::NAN;
                    recovery = f32::NAN;
                }
                "push_max_speed" => cap = hex_one(&rest, "push_max_speed"),
                "push_recovery" => recovery = hex_one(&rest, "push_recovery"),
                "vector" => {
                    if let Some(pair) = current.take() {
                        vectors.push(pair);
                    }
                    current = Some((
                        rest.first().expect("vector name").to_string(),
                        PushVector::default(),
                    ));
                }
                "format"
                | "channel"
                | "scenario"
                | "baseline"
                | "source"
                | "source_record"
                | "source_settings"
                | "native_file"
                | "native_size"
                | "native_sha256"
                | "native_rid"
                | "native_origin"
                | "desc_position"
                | "desc_orientation"
                | "desc_half_height"
                | "desc_radius"
                | "desc_mass"
                | "desc_friction"
                | "desc_max_slope"
                | "desc_step_height"
                | "desc_push_strength"
                | "desc_jump_speed"
                | "desc_wants_contact_events"
                | "desc_user_data" => {}
                _ => {
                    let (_, vector) = current.as_mut().expect("vector field outside a vector");
                    match key {
                        "flying" => vector.flying = rest[0] == "1",
                        "push" => vector.push = hex_vec(&rest, "push"),
                        "pending" => vector.pending = hex_vec(&rest, "pending"),
                        "allowance" => vector.allowance = hex_one(&rest, "allowance"),
                        "vel" => vector.vel = hex_vec(&rest, "vel"),
                        "out_vel" => vector.out_vel = hex_vec(&rest, "out_vel"),
                        "out_push" => vector.out_push = hex_vec(&rest, "out_push"),
                        "out_pending" => vector.out_pending = hex_vec(&rest, "out_pending"),
                        "out_allowance" => vector.out_allowance = hex_one(&rest, "out_allowance"),
                        other => panic!("unexpected line {other}"),
                    }
                }
            }
        }
        if let Some(pair) = current.take() {
            vectors.push(pair);
        }
        if !name.is_empty() {
            runs.push(PushRun {
                cap,
                recovery,
                vectors,
            });
        }
        (dt, runs)
    }

    /// FIX 1's proof, and the only pin-side evidence `ApplyPushes` has: the
    /// three scenario recordings never send a push, so the quadratic, the cap,
    /// the flying branch, the slow-only clamp and the allowance refill close
    /// here against `avatar-pushes.txt` — the pinned backend's own
    /// `ApplyPushes` (4031-4062), driven directly on the deterministic
    /// linux-x64 joltc, under three caps: 5, 0 and NaN, the last two taking
    /// the early return (4034-4039) that a port writing `cap <= 0f` would
    /// miss. Every vector compares the returned velocity and the record's
    /// three written fields, bit for bit; the vectors that separate the two
    /// roots of the quadratic (the aligned hit, the opposed hit, the
    /// above-cap slow-only clamp and the small cross term) fail the pre-fix
    /// formula, which squares the whole numerator.
    #[test]
    fn apply_pushes_matches_the_recording() {
        let text = include_str!("../../../../fixtures/jolt-record/avatar-pushes.txt");
        let (dt, runs) = parse_pushes(text);
        // The replay is pure arithmetic, so the capture's provenance is tied
        // to the pinned deterministic joltc the way the sibling avatar
        // recordings tie theirs (run_avatar_recording's baseline line).
        let field = |key: &str| -> String {
            let prefix = format!("{key} ");
            text.lines()
                .find_map(|line| line.strip_prefix(&prefix).map(str::to_owned))
                .unwrap_or_else(|| panic!("the fixture's {key} line"))
        };
        assert_eq!(field("scenario"), "avatar-pushes");
        assert_eq!(field("channel"), "backend");
        assert_eq!(
            field("baseline"),
            "det-886e0886-linux-x64",
            "the capture's pinned joltc anchor"
        );
        assert_eq!(
            field("native_sha256"),
            "27EFC48C813E75294DA11EAF22618BC1E0A5426A50EDDE7870EF4A60C8E4288B",
            "the capture ran the pinned native file"
        );
        assert_eq!(field("native_origin"), "Rebuilt");
        assert_eq!(field("native_rid"), "linux-x64");
        assert!(dt > 0.0, "the recording's step length");
        assert_eq!(runs.len(), 3, "the cap, zero and NaN runs");
        let vectors: usize = runs.iter().map(|run| run.vectors.len()).sum();
        assert_eq!(vectors, 10, "eight cap vectors and two early returns");
        for run in &runs {
            assert!(run.recovery > 0.0, "the run's recovery");
            for (name, v) in &run.vectors {
                // The entry's pointers are never touched: `apply_pushes` is
                // the record's four fields and arithmetic, and the recording
                // proves every bit of it.
                let mut entry = CharacterEntry {
                    handle: 0,
                    character: std::ptr::null_mut(),
                    wrapper: std::ptr::null_mut(),
                    inner: std::ptr::null_mut(),
                    marker: 0,
                    marker_handle: 0,
                    desired: [0.0; 3],
                    jump_requested: false,
                    flying: v.flying,
                    generation: 0,
                    push: v.push,
                    pending_push: v.pending,
                    push_allowance: v.allowance,
                    step_velocity: [0.0; 3],
                    moved_velocity: [0.0; 3],
                    jump_speed: 0.0,
                    mass: 0.0,
                    step_height: 0.0,
                    carry: [0.0; 3],
                    resting: Vec::new(),
                    // Never touched: `apply_pushes` is the record's four
                    // fields and arithmetic, and the contact half lives in the
                    // slot.
                    slot: std::ptr::null_mut(),
                    loose_at_side: false,
                    allow_outside: false,
                    buoyancy: 0.0,
                    hover: None,
                    hover_tau: 0.0,
                    hover_carry: 0.0,
                    hover_rise: 0.0,
                    force_acceleration: [0.0; 3],
                    // Never read here, as the two fields above are never read:
                    // `apply_pushes` is the record's four fields and
                    // arithmetic. The defaults are the pin's own field
                    // initialisers (47, 487-488).
                    constant_force: ConstantForce::default(),
                    orientation: [0.0, 0.0, 0.0, 1.0],
                    force_carry: [0.0; 3],
                    stand_half: 0.0,
                    capsule_half_height: 0.0,
                    capsule_radius: 0.0,
                    support_radius: 0.0,
                    max_slope_angle: 0.0,
                    push_strength: 0.0,
                    user_data: 0,
                    #[cfg(test)]
                    last_extended: None,
                };
                let out = apply_pushes(&mut entry, v.vel, run.cap, run.recovery, dt);
                let where_ = format!("{name} (run cap {:08X})", run.cap.to_bits());
                assert_eq!(
                    out.map(f32::to_bits),
                    v.out_vel.map(f32::to_bits),
                    "the returned velocity, {where_}"
                );
                assert_eq!(
                    entry.push.map(f32::to_bits),
                    v.out_push.map(f32::to_bits),
                    "the carried push, {where_}"
                );
                assert_eq!(
                    entry.pending_push.map(f32::to_bits),
                    v.out_pending.map(f32::to_bits),
                    "the pending push, {where_}"
                );
                assert_eq!(
                    entry.push_allowance.to_bits(),
                    v.out_allowance.to_bits(),
                    "the allowance, {where_}"
                );
            }
        }
    }

    /// One `AdvanceForceCarry` case: the carry so far, the acceleration, the
    /// fade and the step, and the vector the pin's own method returned.
    struct ForceCarryCase {
        v: [f32; 3],
        a: [f32; 3],
        tau: f32,
        h: f32,
        out: [f32; 3],
    }

    /// One `CapLength` case: the vector, the cap and what the pin returned.
    struct CapCase {
        v: [f32; 3],
        cap: f32,
        out: [f32; 3],
    }

    /// The character fixture's force-carry family, and the constant `ForceSpeedCap`
    /// falls back to. The rest of that file is the actor seam's, which
    /// `character_oracle.rs` reads and pairs against `calls.txt`; these rows are
    /// result-only, so nothing pairs them. A row of this family carrying the
    /// wrong field count is a failure rather than a skip, as in `parse_pushes`.
    fn parse_force_carry(text: &str) -> (f32, Vec<ForceCarryCase>, Vec<CapCase>) {
        let mut max_linear = f32::NAN;
        let mut saw_max_linear = false;
        let mut carries: Vec<ForceCarryCase> = Vec::new();
        let mut caps: Vec<CapCase> = Vec::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(key) = words.next() else { continue };
            let rest: Vec<&str> = words.collect();
            match key {
                "max_linear" => {
                    assert!(!saw_max_linear, "two max_linear lines");
                    max_linear = hex_one(&rest, "max_linear");
                    saw_max_linear = true;
                }
                "force_carry" => {
                    assert_eq!(rest.len(), 11, "force_carry: {line}");
                    carries.push(ForceCarryCase {
                        v: hex_vec(&rest[..3], "force_carry v"),
                        a: hex_vec(&rest[3..6], "force_carry a"),
                        tau: hex_one(&rest[6..7], "force_carry tau"),
                        h: hex_one(&rest[7..8], "force_carry h"),
                        out: hex_vec(&rest[8..], "force_carry out"),
                    });
                }
                "cap_len" => {
                    assert_eq!(rest.len(), 7, "cap_len: {line}");
                    caps.push(CapCase {
                        v: hex_vec(&rest[..3], "cap_len v"),
                        cap: hex_one(&rest[3..4], "cap_len cap"),
                        out: hex_vec(&rest[4..], "cap_len out"),
                    });
                }
                _ => {}
            }
        }
        assert!(saw_max_linear, "the fixture's max_linear line");
        (max_linear, carries, caps)
    }

    /// The character fixture's hover-bounds family: the two constants the hover
    /// spring acts within, reflected off the pin's `JoltPhysicsBackend` by the file
    /// oracle. Result-only, as `parse_force_carry`'s are, so nothing pairs them, and
    /// `hex_one` is what makes a row of the wrong field count a failure rather than a
    /// skip.
    fn parse_hover_bounds(text: &str) -> (f32, f32) {
        let mut tau_floor = f32::NAN;
        let mut speed_cap = f32::NAN;
        let mut saw_floor = false;
        let mut saw_cap = false;
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(key) = words.next() else { continue };
            let rest: Vec<&str> = words.collect();
            match key {
                "hover_tau_floor" => {
                    assert!(!saw_floor, "two hover_tau_floor lines");
                    tau_floor = hex_one(&rest, "hover_tau_floor");
                    saw_floor = true;
                }
                "hover_speed_cap" => {
                    assert!(!saw_cap, "two hover_speed_cap lines");
                    speed_cap = hex_one(&rest, "hover_speed_cap");
                    saw_cap = true;
                }
                _ => {}
            }
        }
        assert!(saw_floor, "the fixture's hover_tau_floor line");
        assert!(saw_cap, "the fixture's hover_speed_cap line");
        (tau_floor, speed_cap)
    }

    /// Q174's second finding: a constant force's fading arm, the cap's cut and
    /// the cap's fallback constant had no recording and no unit test. Neither
    /// record channel reaches a fade — `avatar-force-across` falls and
    /// `avatar-force-weight` hangs, so `on_walkable` and `on_ground` are false on
    /// every recorded step and `force_tau` stays 0 — and the pin's harness holds
    /// no scenario that flies or stands under a force, so no channel can be added
    /// to it. These rows close the gap against the pin's own methods, reflected
    /// off `JoltPhysicsBackend` by the file oracle: `AdvanceForceCarry`
    /// (4463-4469) and `CapLength` (4474-4478), both private static and pure, and
    /// `PhysicsBackendSettings.JoltMaxLinearSpeed` (`IPhysicsBackend.cs` 1113),
    /// the constant `ForceSpeedCap` (4472) falls back to. Every case compares
    /// bits. Four ways these lines can be wrong redden them, each measured: an
    /// inverted `-h / tau`, a dropped no-fade branch, a `Vector3.Length` without
    /// its square root, and a fallback constant one different. Two do not, and
    /// neither is a defect these rows could have caught. A double exponential
    /// answers the same bits on all four fades, so they do not tell the float
    /// `f32::exp` from the double one — the last-ulp latitude
    /// `relax_arrival_carry_is_the_pins_law` documents, which there needs a
    /// `1e-5` tolerance and here does not. And a cap of `>=` rather than `>` is
    /// unobservable at the cap itself, the share being exactly 1 and `v * 1f`
    /// leaving every bit alone, so the row at the cap witnesses that such a
    /// vector comes back alone rather than cut, and nothing finer. What no
    /// reflection reaches — `ForceSpeedCap`'s configured-cap branch, being a
    /// private instance property over the backend's settings, and
    /// `FinishForceCarry`'s settled-zero cut (4501), which takes the record —
    /// stays unwitnessed, and the entry file says so.
    #[test]
    fn the_force_carry_laws_are_the_pins() {
        let text = include_str!("../../../../fixtures/jolt-file/character/result.txt");
        for provenance in [
            "format 1",
            "source JoltPhysicsBackend.cs 4463-4469 4474-4478",
            "source IPhysicsBackend.cs 1113",
            "native not_started",
        ] {
            assert!(
                text.lines().any(|line| line == provenance),
                "the fixture's {provenance} line"
            );
        }
        let (max_linear, carries, caps) = parse_force_carry(text);
        assert_eq!(
            max_linear.to_bits(),
            MAX_LINEAR_SPEED.to_bits(),
            "the cap `ForceSpeedCap` falls back to"
        );

        // Both arms of the carry, and both fades the port carries among the
        // fading ones: a recording holding one arm only, or fading at a tau
        // neither constant names, would leave the other untested and still pass.
        let fading: Vec<&ForceCarryCase> = carries.iter().filter(|case| case.tau > 0.0).collect();
        let plain: Vec<&ForceCarryCase> = carries.iter().filter(|case| case.tau <= 0.0).collect();
        assert!(!fading.is_empty(), "the fading arm");
        assert!(!plain.is_empty(), "the no-fade arm");
        for tau in [PUSH_FADE_ON_GROUND_SECONDS, PUSH_FADE_FLYING_SECONDS] {
            assert!(
                fading.iter().any(|case| case.tau == tau),
                "a fade of {tau}, one of the two the port carries"
            );
        }
        for case in &carries {
            let got = advance_force_carry(case.v, case.a, case.tau, case.h);
            let where_ = format!("tau {:08X}, h {:08X}", case.tau.to_bits(), case.h.to_bits());
            assert_eq!(
                got.map(f32::to_bits),
                case.out.map(f32::to_bits),
                "the carried velocity, {where_}"
            );
            if case.tau > 0.0 {
                // A fading case must not answer what the no-fade arm answers, or
                // these rows witness no exponential at all.
                let unfaded = [
                    case.v[0] + case.a[0] * case.h,
                    case.v[1] + case.a[1] * case.h,
                    case.v[2] + case.a[2] * case.h,
                ];
                assert_ne!(
                    got.map(f32::to_bits),
                    unfaded.map(f32::to_bits),
                    "the fade moved the carry, {where_}"
                );
            }
        }

        // The cut's three sides, read off what the pin returned rather than off
        // the port's own length: one vector over the cap and scaled to it, one
        // under and left alone, and one at the cap, left alone as well. The two
        // alone rows are what tell a cut from no cut; whether the comparison is
        // `>` or `>=` is not observable here, as the doc comment measures.
        let scaled: Vec<&CapCase> = caps
            .iter()
            .filter(|case| case.out.map(f32::to_bits) != case.v.map(f32::to_bits))
            .collect();
        let alone: Vec<&CapCase> = caps
            .iter()
            .filter(|case| case.out.map(f32::to_bits) == case.v.map(f32::to_bits))
            .collect();
        assert!(!scaled.is_empty(), "a vector over the cap, scaled to it");
        assert!(alone.len() > 1, "one left alone under the cap");
        let at_cap = alone
            .iter()
            .filter(|case| case.cap.to_bits() == max_linear.to_bits())
            .count();
        assert_eq!(at_cap, 1, "the one row driven at the engine's own cap");
        for case in &caps {
            let got = cap_length(case.v, case.cap);
            let where_ = format!(
                "v {:08X}, cap {:08X}",
                case.v[0].to_bits(),
                case.cap.to_bits()
            );
            assert_eq!(
                got.map(f32::to_bits),
                case.out.map(f32::to_bits),
                "the capped vector, {where_}"
            );
        }
    }

    /// Q174's third gap, which this round's own review found and the first pass did
    /// not: the hover spring's two bounds are constants and no recording fires
    /// either arm. [`MIN_HOVER_TAU`] is the floor [`hover_velocity`] acts the stored
    /// tau against through [`at_least`], the pin's `MathF.Max`
    /// (`JoltPhysicsBackend.cs` 4407), and [`MAX_HOVER_SPEED`] the vertical speed it
    /// caps at, dropping the spring's carry when it does (4420-4424). The harness
    /// acts its hover at tau 0.5 s (`AvatarForceScenarios.cs` 38, written at 91),
    /// more than eleven times that floor, so the larger is always the stored tau and
    /// the floor never wins; and the two hover recordings peak at 5.54 m/s across
    /// their 418 state rows, a factor of nine under the cap, so it is never reached.
    /// The spring is an instance method over the record and the controller, so no
    /// reflection invokes it the way `AdvanceForceCarry` and `CapLength` are invoked
    /// for the carry. What these two rows witness is therefore the constants and not
    /// arms: a port holding either value wrong reddens them, while a port that
    /// dropped the floor or the cap altogether answers what the recordings hold
    /// either way, and the entry file records that.
    #[test]
    fn the_hover_bounds_are_the_pins() {
        let text = include_str!("../../../../fixtures/jolt-file/character/result.txt");
        assert!(
            text.lines()
                .any(|line| line == "source JoltPhysicsBackend.cs 4383 4386"),
            "the fixture's source line for the two bounds"
        );
        let (tau_floor, speed_cap) = parse_hover_bounds(text);
        assert_eq!(
            tau_floor.to_bits(),
            MIN_HOVER_TAU.to_bits(),
            "the spring's tau floor, two physics frames of the pin's own 45 Hz step"
        );
        assert_eq!(
            speed_cap.to_bits(),
            MAX_HOVER_SPEED.to_bits(),
            "the spring's vertical speed cap"
        );
    }

    /// A record with nothing but its carry set, for [`relax_arrival_carry`],
    /// which reads and writes `Carry` alone (4009-4019). The entry's three
    /// pointers stay null, as in `apply_pushes_matches_the_recording`'s record,
    /// and that is the proof they are never touched: a dereference here would
    /// fault rather than fail.
    fn carry_entry(carry: [f32; 3]) -> CharacterEntry {
        let mut entry = CharacterEntry {
            handle: 0,
            character: std::ptr::null_mut(),
            wrapper: std::ptr::null_mut(),
            inner: std::ptr::null_mut(),
            marker: 0,
            marker_handle: 0,
            desired: [0.0; 3],
            jump_requested: false,
            flying: false,
            generation: 0,
            push: [0.0; 3],
            pending_push: [0.0; 3],
            push_allowance: 0.0,
            step_velocity: [0.0; 3],
            moved_velocity: [0.0; 3],
            jump_speed: 0.0,
            mass: 0.0,
            step_height: 0.0,
            carry: [0.0; 3],
            resting: Vec::new(),
            slot: std::ptr::null_mut(),
            loose_at_side: false,
            allow_outside: false,
            buoyancy: 0.0,
            hover: None,
            hover_tau: 0.0,
            hover_carry: 0.0,
            hover_rise: 0.0,
            force_acceleration: [0.0; 3],
            // Never read here, as this record is nothing but its carry and
            // `relax_arrival_carry` reads and writes `Carry` alone. The
            // defaults are the pin's own field initialisers (47, 487-488).
            constant_force: ConstantForce::default(),
            orientation: [0.0, 0.0, 0.0, 1.0],
            force_carry: [0.0; 3],
            stand_half: 0.0,
            capsule_half_height: 0.0,
            capsule_radius: 0.0,
            support_radius: 0.0,
            max_slope_angle: 0.0,
            push_strength: 0.0,
            user_data: 0,
            last_extended: None,
        };
        entry.carry = carry;
        entry
    }

    fn assert_carry_vector(case: &str, what: &str, got: [f32; 3], want: [f32; 3], exact: bool) {
        for axis in 0..3 {
            if exact {
                assert_eq!(
                    got[axis].to_bits(),
                    want[axis].to_bits(),
                    "{case}: {what} axis {axis}"
                );
            } else {
                assert!(
                    (got[axis] - want[axis]).abs() <= 1e-5,
                    "{case}: {what} axis {axis}: {} vs {}",
                    got[axis],
                    want[axis]
                );
            }
        }
    }

    /// Q149's arrival carry, and until this test the only place its law is
    /// written down at all. `RelaxArrivalCarry` (4008-4021) runs from two
    /// places in `StepCharacter`, both guarded by `entry.carry != [0.0; 3]`
    /// (2083 in flight, 2134 on the ground), and nothing in this crate ever
    /// writes a non-zero carry except this function itself: the harness's
    /// scenarios send no momentum, so `SetCharacterCarry` (3989-3997) is never
    /// called by a recording and the guard is false in every channel. Measured
    /// before this test existed — two mutations of the function the row ports,
    /// each applied to a clean tree and each followed by
    /// `cargo test -p ferroan-physics --lib`: inverting the fade at 4011
    /// (`-dt` to `dt`) and reading the carry as zero instead of `entry.carry`
    /// both left it at **566 passed, 0 failed**.
    ///
    /// The expectations are the pin's own arithmetic and not this port's
    /// output: `rel = Carry - intent` (4009); `rel *= MathF.Exp(-dt /
    /// ArrivalCarryFadeSeconds)` on walkable ground only (4010-4011); below
    /// `1e-4f` length squared the record is zeroed and the **intent** is
    /// returned (4012-4016); otherwise `Carry = intent + rel` is written and
    /// returned (4017-4019). `dt` is the literal `0.1` the pin's own constant
    /// holds (4004), asserted below against the port's copy so a retune of
    /// either reddens here rather than moving every expectation with it, which
    /// makes the ground fade `exp(-1)` and each literal checkable by hand
    /// against those lines.
    ///
    /// The two faded magnitudes carry a `1e-5` tolerance because `MathF.Exp`
    /// and Rust's `f32::exp` may differ in the last ulp. Nothing else does:
    /// the air case, both cleared cases and every zero component are compared
    /// bit for bit, and both branch decisions sit far from the threshold — the
    /// faded carry below it measures 3.4e-6 against `1e-4`, the one kept above
    /// it 3.4e-4 — so no ulp can move a branch. The inverted fade moves the
    /// kept case to 10.154845 against 3.103638 and the dropped carry to
    /// 1.264241, six orders of magnitude outside the tolerance.
    /// One case of [`relax_arrival_carry_is_the_pins_law`]: the record's carry,
    /// the step's intent, whether the ground is walkable, what the pin's lines
    /// say the call returns and writes back, and whether those are compared bit
    /// for bit or within the last ulp of `exp`.
    struct CarryCase {
        name: &'static str,
        carry: [f32; 3],
        intent: [f32; 3],
        walkable: bool,
        returned: [f32; 3],
        written: [f32; 3],
        exact: bool,
    }

    #[test]
    // The two faded expectations are the pin's f32 values written at full
    // precision, so that the literal in this file is the number 4010-4011
    // produces and not a truncation of it. Truncating would still sit inside
    // the 1e-5 the comparison allows, but it would no longer be the derivable
    // number the doc comment cites.
    #[allow(clippy::excessive_precision)]
    fn relax_arrival_carry_is_the_pins_law() {
        // The pin's two literals, at 4004 and 4013.
        assert_eq!(ARRIVAL_CARRY_FADE_SECONDS.to_bits(), 0.1_f32.to_bits());
        assert_eq!(CARRY_SETTLED_LENGTH_SQ.to_bits(), 1e-4_f32.to_bits());
        let dt = 0.1_f32;
        let cases = [
            CarryCase {
                name: "the air keeps the carry",
                carry: [5.0, -2.0, 0.0],
                intent: [1.0, 1.0, 0.0],
                walkable: false,
                returned: [5.0, -2.0, 0.0],
                written: [5.0, -2.0, 0.0],
                exact: true,
            },
            CarryCase {
                name: "the ground fades what is beyond the intent",
                carry: [5.0, 0.0, 0.0],
                intent: [2.0, 0.0, 0.0],
                walkable: true,
                returned: [3.1036384105682373, 0.0, 0.0],
                written: [3.1036384105682373, 0.0, 0.0],
                exact: false,
            },
            CarryCase {
                name: "a carry already at the intent is cleared",
                carry: [2.0, 0.0, 0.0],
                intent: [2.0, 0.0, 0.0],
                walkable: true,
                returned: [2.0, 0.0, 0.0],
                written: [0.0, 0.0, 0.0],
                exact: true,
            },
            CarryCase {
                name: "a faded carry below the threshold is cleared",
                carry: [2.005, 0.0, 0.0],
                intent: [2.0, 0.0, 0.0],
                walkable: true,
                returned: [2.0, 0.0, 0.0],
                written: [0.0, 0.0, 0.0],
                exact: true,
            },
            CarryCase {
                name: "a faded carry above the threshold is kept",
                carry: [2.05, 0.0, 0.0],
                intent: [2.0, 0.0, 0.0],
                walkable: true,
                returned: [2.0183939933776855, 0.0, 0.0],
                written: [2.0183939933776855, 0.0, 0.0],
                exact: false,
            },
        ];
        for case in cases {
            let mut entry = carry_entry(case.carry);
            let returned = relax_arrival_carry(&mut entry, case.intent, case.walkable, dt);
            assert_carry_vector(
                case.name,
                "the returned velocity",
                returned,
                case.returned,
                case.exact,
            );
            assert_carry_vector(
                case.name,
                "the carry written back",
                entry.carry,
                case.written,
                case.exact,
            );
        }
    }

    /// One case of [`strikes_is_the_pins_rule`]: the avatar's and the object's
    /// speeds along the contact normal from the avatar into the object, whether
    /// the avatar holds the object up, and what the pin's line answers.
    struct StrikeCase {
        name: &'static str,
        a: f32,
        b: f32,
        held: bool,
        wants: bool,
    }

    /// `Strikes` (3418): `(b < -StrikeSpeed && a > b) || (held && b < 0f)`, over
    /// `StrikeSpeed = 0.1f` (3322). The port is the same expression over the same
    /// constant, and both of its callers gate on it — `finish_character_contacts`
    /// (2694) and `strike_avatar_in_the_way` (3167) — while no recording this row
    /// ships places a loose body an avatar meets, so the gate has no coverage
    /// through the native path. This closes it the way
    /// [`relax_arrival_carry_is_the_pins_law`] closes the carry's fade: the
    /// verdicts are read off the pin's line and not off the port, and the pin's
    /// own constant is pinned to its literal first, so neither a moved comparison
    /// nor a changed threshold passes.
    ///
    /// Each case is there for one term of 3418. The first arm on its own (1, 5);
    /// the `a > b` comparison against it and at equality (2, 3); the threshold at
    /// exactly `-StrikeSpeed`, which the strict comparison does not take (4); an
    /// object inside the threshold but above zero, reaching the rule only through
    /// the second arm (6, 7); `b < 0f` at exactly `+0.0` and at `-0.0`, which
    /// IEEE compares equal, so a held object already moving away does not strike
    /// (8, 9); a pair neither arm reaches (10, 11); and a non-finite lane on
    /// either side, which no comparison here accepts (12, 13).
    #[test]
    fn strikes_is_the_pins_rule() {
        // The pin's constant, 3322: `private const float StrikeSpeed = 0.1f;`
        assert_same_bits("StrikeSpeed", STRIKE_SPEED, 0.1_f32);
        let cases = [
            StrikeCase {
                name: "the object comes at a standing avatar",
                a: 0.0,
                b: -1.0,
                held: false,
                wants: true,
            },
            StrikeCase {
                name: "the avatar moves along the normal faster than the object comes",
                a: -2.0,
                b: -1.0,
                held: false,
                wants: false,
            },
            StrikeCase {
                name: "the avatar and the object move along the normal at the same speed",
                a: -1.0,
                b: -1.0,
                held: false,
                wants: false,
            },
            StrikeCase {
                name: "the object is exactly at the threshold",
                a: 0.0,
                b: -0.1,
                held: false,
                wants: false,
            },
            StrikeCase {
                name: "the object is below the threshold and the avatar stands",
                a: 0.0,
                b: -0.15,
                held: false,
                wants: true,
            },
            StrikeCase {
                name: "an object inside the threshold, not held, is only touching",
                a: 0.0,
                b: -0.05,
                held: false,
                wants: false,
            },
            StrikeCase {
                name: "an object inside the threshold, held, comes down on the avatar",
                a: 0.0,
                b: -0.05,
                held: true,
                wants: true,
            },
            StrikeCase {
                name: "a held object at exactly zero speed does not strike",
                a: 0.0,
                b: 0.0,
                held: true,
                wants: false,
            },
            StrikeCase {
                name: "a held object at negative zero does not strike",
                a: 5.0,
                b: -0.0,
                held: true,
                wants: false,
            },
            StrikeCase {
                name: "an object moving away, not held",
                a: 0.0,
                b: 2.0,
                held: false,
                wants: false,
            },
            StrikeCase {
                name: "an object moving away, held",
                a: 0.0,
                b: 2.0,
                held: true,
                wants: false,
            },
            StrikeCase {
                name: "a non-finite avatar speed strikes nothing",
                a: f32::NAN,
                b: -1.0,
                held: false,
                wants: false,
            },
            StrikeCase {
                name: "a non-finite object speed strikes nothing, held or not",
                a: 0.0,
                b: f32::NAN,
                held: true,
                wants: false,
            },
        ];
        for case in cases {
            assert_eq!(
                strikes(case.a, case.b, case.held),
                case.wants,
                "{}: a {} b {} held {}",
                case.name,
                case.a,
                case.b,
                case.held
            );
        }
    }

    fn assert_same_bits(what: &str, a: f32, b: f32) {
        assert_eq!(a.to_bits(), b.to_bits(), "{what}");
    }

    /// FIX 3's proof: the direct-write defaults are the
    /// `JPH_CharacterVirtualSettings_Init` defaults, field for field. The test
    /// calls the real `Init` once — leaking its one unreachable
    /// `EmptyShapeSettings`/`EmptyShape` pair, the bounded once-per-process
    /// leak the direct write removes from the production path — and compares
    /// every field's bits against it. `ID` is the one field that cannot be
    /// compared: Jolt's counter (`CharacterID.h` 74-92) advances per `Init`
    /// call in whatever order the parallel tests run, so the test checks the
    /// direct write's id is a valid counter value instead.
    #[test]
    fn the_direct_defaults_match_the_binding_init() {
        // The `new` inside `Init` needs Jolt's foundation up: every production
        // path has it up (`PhysicsSystem::new` calls `ensure_foundation`
        // first), and run alone this test must raise it too — without it the
        // allocator is uninitialized and the call segfaults.
        super::super::ensure_foundation().expect("the Jolt foundation");
        let mut init = std::mem::MaybeUninit::<JPH_CharacterVirtualSettings>::uninit();
        // SAFETY:
        // Ownership: the settings struct is a local; `Init` writes every field
        // before `assume_init` reads it back. The pointers it stores (the
        // leaked empty-shape pair, joltc.cpp 8149-8152) are never
        // dereferenced: the comparison reads their addresses as data, and the
        // pair outlives the process by design.
        // Lifetime: nothing here frees or reborrows them; the local struct
        // goes out of scope without a release, which is exactly what the
        // production path no longer does.
        // Threading: `Init` is a pure writer into the local; the pair is
        // process-global by Jolt's design and no other thread reads it.
        // Bounds: one fully written struct.
        let init = unsafe {
            JPH_CharacterVirtualSettings_Init(init.as_mut_ptr());
            init.assume_init()
        };
        let direct = character_settings_defaults();
        assert!(
            direct.base.shape.is_null(),
            "the direct write carries no shape; the caller fills the capsule"
        );
        assert!(
            !init.base.shape.is_null(),
            "Init stores the leaked empty shape"
        );
        assert_same_bits("base.up.x", direct.base.up.x, init.base.up.x);
        assert_same_bits("base.up.y", direct.base.up.y, init.base.up.y);
        assert_same_bits("base.up.z", direct.base.up.z, init.base.up.z);
        assert_same_bits(
            "base.supportingVolume.normal.x",
            direct.base.supportingVolume.normal.x,
            init.base.supportingVolume.normal.x,
        );
        assert_same_bits(
            "base.supportingVolume.normal.y",
            direct.base.supportingVolume.normal.y,
            init.base.supportingVolume.normal.y,
        );
        assert_same_bits(
            "base.supportingVolume.normal.z",
            direct.base.supportingVolume.normal.z,
            init.base.supportingVolume.normal.z,
        );
        assert_same_bits(
            "base.supportingVolume.distance",
            direct.base.supportingVolume.distance,
            init.base.supportingVolume.distance,
        );
        assert_same_bits(
            "base.maxSlopeAngle",
            direct.base.maxSlopeAngle,
            init.base.maxSlopeAngle,
        );
        assert_eq!(
            direct.base.enhancedInternalEdgeRemoval, init.base.enhancedInternalEdgeRemoval,
            "base.enhancedInternalEdgeRemoval"
        );
        assert_ne!(
            direct.ID, INVALID_CHARACTER_ID,
            "the counter's id is a valid character id"
        );
        assert_same_bits("mass", direct.mass, init.mass);
        assert_same_bits("maxStrength", direct.maxStrength, init.maxStrength);
        assert_same_bits("shapeOffset.x", direct.shapeOffset.x, init.shapeOffset.x);
        assert_same_bits("shapeOffset.y", direct.shapeOffset.y, init.shapeOffset.y);
        assert_same_bits("shapeOffset.z", direct.shapeOffset.z, init.shapeOffset.z);
        assert_eq!(direct.backFaceMode, init.backFaceMode, "backFaceMode");
        assert_same_bits(
            "predictiveContactDistance",
            direct.predictiveContactDistance,
            init.predictiveContactDistance,
        );
        assert_eq!(
            direct.maxCollisionIterations, init.maxCollisionIterations,
            "maxCollisionIterations"
        );
        assert_eq!(
            direct.maxConstraintIterations, init.maxConstraintIterations,
            "maxConstraintIterations"
        );
        assert_same_bits(
            "minTimeRemaining",
            direct.minTimeRemaining,
            init.minTimeRemaining,
        );
        assert_same_bits(
            "collisionTolerance",
            direct.collisionTolerance,
            init.collisionTolerance,
        );
        assert_same_bits(
            "characterPadding",
            direct.characterPadding,
            init.characterPadding,
        );
        assert_eq!(direct.maxNumHits, init.maxNumHits, "maxNumHits");
        assert_same_bits(
            "hitReductionCosMaxAngle",
            direct.hitReductionCosMaxAngle,
            init.hitReductionCosMaxAngle,
        );
        assert_same_bits(
            "penetrationRecoverySpeed",
            direct.penetrationRecoverySpeed,
            init.penetrationRecoverySpeed,
        );
        assert_eq!(direct.innerBodyShape, init.innerBodyShape, "innerBodyShape");
        assert_eq!(
            direct.innerBodyIDOverride, init.innerBodyIDOverride,
            "innerBodyIDOverride"
        );
        assert_eq!(direct.innerBodyLayer, init.innerBodyLayer, "innerBodyLayer");
    }

    /// Q146: the stick-to-floor sweep's floor and the step-up's clamp, the
    /// two constants no scenario recording can reach. Every recorded avatar
    /// carries the descriptor's `StepHeight` of 0.45 (`IPhysicsBackend.cs`
    /// 346-357), so the pin's `-MathF.Max(0.05f, rec.StepHeight)` (4253) and
    /// `MathF.Max(0f, rec.StepHeight)` (4252) both answer the step height
    /// there and the 0.05 floor never binds: a port that dropped it, or the
    /// step-up's clamp, would match every recorded bit. The expected values
    /// below are the C# formula's at heights the recordings never take — the
    /// floor's 0.05, the clamp's zero — not this port's `at_least` reads.
    #[test]
    fn the_stick_floor_and_the_step_clamp_are_the_pins() {
        // (step height, stick-down, step-up) as 4252 and 4253 compute them.
        let cases = [
            (0.45f32, -0.45f32, 0.45f32),
            (0.05, -0.05, 0.05),
            (0.049, -0.05, 0.049),
            (0.0, -0.05, 0.0),
            (-0.2, -0.05, 0.0),
        ];
        for (step_height, down, up) in cases {
            let ext = extended_update(step_height, true, true);
            assert_same_bits("stick-to-floor step-down", ext.stickToFloorStepDown.z, down);
            assert_same_bits(
                "stick-to-floor step-down x",
                ext.stickToFloorStepDown.x,
                0.0,
            );
            assert_same_bits(
                "stick-to-floor step-down y",
                ext.stickToFloorStepDown.y,
                0.0,
            );
            assert_same_bits("walk stairs step-up", ext.walkStairsStepUp.z, up);
            assert_same_bits("walk stairs step-up x", ext.walkStairsStepUp.x, 0.0);
            assert_same_bits("walk stairs step-up y", ext.walkStairsStepUp.y, 0.0);
        }
        // No stick, no pull (4249's false side); no step-up, no climb.
        let ext = extended_update(0.45, true, false);
        assert_eq!(
            arr3(ext.stickToFloorStepDown),
            [0.0f32; 3],
            "an unstuck step pulls down"
        );
        let ext = extended_update(0.45, false, true);
        assert_eq!(
            arr3(ext.walkStairsStepUp),
            [0.0f32; 3],
            "a loose side steps up"
        );
    }

    /// Q814 (P3.14c2): the per-avatar, per-step report bound.
    ///
    /// A standing avatar re-reports its floor every step, which is the pin's own
    /// comment at 3130-3131 and what the Persist gate exists to suppress, so
    /// what one avatar may queue in one step is bounded and the report that
    /// arrives past the cap is dropped and counted rather than held. The value
    /// is Jolt's own `CharacterVirtual::mMaxNumHits` default, carried by
    /// [`AVATAR_CONTACT_CAP`]; `docs/limits/physics.avatar-contact-reports.md`
    /// records why it is that value and what is dropped first.
    ///
    /// The queue is the slot's and the ring is the law's, and a callback reaches
    /// both through [`queue_character_report`], so this drives the two the way a
    /// callback does and reads both back: the ring holds exactly the cap and the
    /// slot counts every report past it. The ring's own cap is far above this
    /// one, so a run that fills the per-avatar bound must leave the scene-wide
    /// ring untouched — that is the difference between the two bounds and the
    /// last assertion here.
    ///
    /// The value is pinned by a literal in the test and not only in the limit
    /// file, and the loop and every expectation are driven from that literal
    /// rather than from the constants under test: changing either cap fails this
    /// test instead of being followed by it, which is what makes the number the
    /// limit id documents a number something stands on.
    #[test]
    fn the_per_avatar_report_bound_drops_past_its_cap() {
        // 256 is Jolt's own `CharacterVirtual::mMaxNumHits` default
        // (`vendor/JoltPhysics/Jolt/Physics/Character/CharacterVirtual.h` 53 in
        // `oxijolt-sys` 1.6.0), which the pin never overrides
        // (`MakeCharacterSettings` 3172-3187 sets no `MaxNumHits`), and which
        // `docs/limits/physics.avatar-contact-reports.md` names as the id's
        // value. It is a literal here so that neither constant can move without
        // this test going red.
        const DOCUMENTED: usize = 256;
        assert_eq!(
            AVATAR_CONTACT_CAP, DOCUMENTED,
            "the note cap is no longer Jolt's own mMaxNumHits default, which \
             docs/limits/physics.avatar-contact-reports.md names"
        );
        assert_eq!(
            AVATAR_REPORT_CAP, DOCUMENTED,
            "the per-avatar report bound is no longer the value its own limit \
             id documents"
        );
        let law = super::super::ContactLaw::new(
            std::ptr::null_mut(),
            super::super::GRAVITY_Z,
            0.02,
            0.36,
        );
        let mut slot = CharacterSlot {
            bodies: std::ptr::null_mut(),
            listener: std::ptr::null_mut(),
            placed: false,
            struck_by: Vec::new(),
            contacts: Vec::new(),
            contact_drops: 0,
            law: &law as *const super::super::ContactLaw,
            wants: false,
            step_velocity: [0.0; 3],
            queued: 0,
            report_drops: 0,
        };
        let report = || super::super::StoredReport {
            a: INVALID_BODY,
            b: INVALID_BODY,
            phase: super::super::PHASE_BEGIN,
            point: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            relative_speed: 0.0,
            impulse: 0.0,
            user_a: 7,
            child_user_a: 7,
            user_b: 11,
            child_user_b: 11,
            sub_shape: 0,
        };
        for _ in 0..(DOCUMENTED + 5) {
            // SAFETY:
            // Ownership: this test owns both `law` and `slot`; the slot's `law`
            // is that law's address and nothing else holds either.
            // Lifetime: both outlive the loop and the reads below.
            // Threading: one thread; no callback runs, so the ring mutex is
            // uncontended.
            // Bounds: one report at a time, `DOCUMENTED + 5` of them.
            unsafe { queue_character_report(&mut slot, report()) };
        }
        let (held, dropped) = law.drain_reports();
        assert_eq!(
            held.len(),
            DOCUMENTED,
            "the per-avatar bound held more than the cap its limit id documents"
        );
        assert_eq!(
            slot.report_drops, 5,
            "the reports past the cap were not counted"
        );
        assert_eq!(
            slot.queued, DOCUMENTED as u32,
            "the queue counted past its own cap"
        );
        assert_eq!(
            dropped, 0,
            "the per-avatar bound filled the scene-wide ring, which it must not"
        );
        assert_eq!(held[0].user_a, 7, "the held report lost the avatar's id");
        assert_eq!(held[0].user_b, 11, "the held report lost the other side");
        // The queue opens again at the next step: `step_character` zeroes it at
        // the step's one unconditional reset, and so does this.
        slot.queued = 0;
        // SAFETY: as the loop's; the law and the slot are still this test's.
        unsafe { queue_character_report(&mut slot, report()) };
        assert_eq!(
            law.drain_reports().0.len(),
            1,
            "the next step's first report was still dropped"
        );
    }

    /// The character listener's eleven slots mirror `WireCharacter`'s
    /// subscriptions: the body's three and the pair's two —
    /// `OnCharacterContactAdded` and `OnCharacterContactPersisted` (3162-3165)
    /// — are `Some`, and the six the static's own doc names are `None`. The
    /// pair's `Persisted` registration is a wiring fact no scene can witness:
    /// a pair contact measures one-shot, so that callback never fires in a
    /// two-avatar scene, and this test is what turns its deletion red.
    #[test]
    fn the_character_procs_mirror_what_wire_character_registers() {
        assert!(
            CHARACTER_CONTACT_PROCS.OnAdjustBodyVelocity.is_none(),
            "the pin subscribes to no OnAdjustBodyVelocity"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnContactValidate.is_none(),
            "the pin subscribes to no OnContactValidate"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnCharacterContactValidate.is_none(),
            "the pin subscribes to no OnCharacterContactValidate"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnContactAdded.is_some(),
            "the pin registers OnContactAdded for the body"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnContactPersisted.is_some(),
            "the pin registers OnContactPersisted for the body"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnContactRemoved.is_some(),
            "the pin registers OnContactRemoved for the body"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnCharacterContactAdded.is_some(),
            "the pin registers OnCharacterContactAdded (3162-3163)"
        );
        assert!(
            CHARACTER_CONTACT_PROCS
                .OnCharacterContactPersisted
                .is_some(),
            "the pin registers OnCharacterContactPersisted (3164-3165)"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnCharacterContactRemoved.is_none(),
            "the pin subscribes to no OnCharacterContactRemoved"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnContactSolve.is_none(),
            "the pin subscribes to no OnContactSolve"
        );
        assert!(
            CHARACTER_CONTACT_PROCS.OnCharacterContactSolve.is_none(),
            "the pin subscribes to no OnCharacterContactSolve"
        );
    }
}
