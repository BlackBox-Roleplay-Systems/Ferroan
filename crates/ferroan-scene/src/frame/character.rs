// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs
//   (ArrivalCentreZ 1214-1221; the create, remove and drain order this module
//   follows is CreateAvatar 1164-1204, RemoveAvatar 1223-1231 and
//   ReportStep's character drain 3203-3215, at Pin10)
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs
//   (ApplyCharacterState 183-213 and KeepInRegion 221-234, which `apply`
//   follows, at Pin9 and Pin10 alike; the create's own push is
//   CreateCharacterInternal 155-174 with PushMovement 239-248 and the position
//   set is the Position setter 281-293, both at Pin9 and Pin10 alike; Q981's
//   press is AvatarJump 370-377)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   (the AbsolutePosition setter 829-843, which forwards the position set to
//   the actor, and AddToPhysicalScene 5550-5559, which sets `SetAlwaysRun`
//   after the create; at Pin10, and the same numbers at Pin9; Q981's press
//   arrives through Jump 6293-6296 at Pin10, 6283-6286 at Pin9)
//   Source/OpenSim.Region.Framework/Scenes/Animation/ScenePresenceAnimator.cs
//   (Q981's two press sites, DetermineMovementAnimation 433-490 at 449 and 465;
//   the file is identical at both pins)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// This port remains available under MPL-2.0 and forms part of Ferroan's
// MIT-licensed work.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0

//! Q153c: which of the two writers owns an avatar's position, and the
//! character leg that feeds, steps and answers a Jolt `CharacterVirtual`.
//!
//! Ferroan has two position writers and D38 keeps both until P3.76. The
//! stand-in is `walk::integrate` through [`super::Body::step_physics`], which
//! the tick runs for every presence that steps. The character is Jolt's
//! `CharacterVirtual`, which the worker steps and drains. This module holds the
//! one decision — [`PoseOwner`] — and the three legs that go with it:
//!
//! * [`heartbeat_work`] reconciles the seats against the presences and builds
//!   the frame's character work, on the frame thread;
//! * [`apply`] writes the worker's drain back onto the presences, on the frame
//!   thread, from the one heartbeat reply;
//! * [`super::step_avatars`] skips every presence a characters region owns, so
//!   the stand-in writes only what the character leg does not.
//!
//! One owner per avatar, decided once at open and never per frame, is what
//! makes the two writers unable to both write one presence: in a characters
//! region the stand-in skips every presence that steps, and in a stand-in region
//! [`heartbeat_work`] answers default work without reconciling, so
//! `Scene::characters` stays empty and the character leg never learns of a
//! presence there. A seat is therefore a record of what the worker was told and
//! not of who owns the avatar — [`work_for`] creates one for each stepping
//! presence on the next heartbeat, and a refused post drops the unplaced ones
//! again ([`forget_unplaced`]) — so ownership cannot hang off it alone. Q910's
//! third FIX is the window that cost: an arrival whose first heartbeat was
//! refused held no seat, took the stand-in step, and was born a metre above the
//! centre the region had announced. There is no per-frame election and no flag
//! either writer consults; the pose owner is the whole of it.
//!
//! ## Why the work rides the heartbeat
//!
//! [`ferroan_physics::Physics::add_scene_character`],
//! [`ferroan_physics::Physics::remove_scene_character`],
//! [`ferroan_physics::Physics::set_scene_character_transform`] and
//! [`ferroan_physics::Physics::set_scene_character_movement`] are each a
//! blocking post, and [`ferroan_physics::Physics::scene_character_drain`] is a
//! fifth. One post per avatar per frame would multiply what the frame thread
//! waits on the worker, and the row's constraint is that it waits no longer than
//! it does today. So the four operations ride the heartbeat job the frame
//! already posts, the worker applies them before it steps and answers them with
//! the creates' handles and the drain after it, and
//! [`ferroan_physics::Physics::frame_tick_held_characters`] makes the one wait
//! the frame makes today: the answer is sent before the pose reply, so the
//! second read is already satisfied.
//!
//! The one exception is an arrival, and Q910's review added it.
//! [`create_at_arrival`] posts the create and its intent straight away, because
//! the pin does: `AddToPhysicalScene` runs inside `MakeRootAgent` on the login
//! thread (`ScenePresence.cs` 1628 and 1633) and inserts the query marker the
//! next arrival's landing ray has to meet (`JoltPhysicsBackend.cs` 3052-3064).
//! Two posts on one login and not per avatar per frame, so what the paragraph
//! above constrains -- the frame thread's own wait -- is unchanged by it.
//!
//! That order is the pin's own. `CreateAvatar` and `RemoveAvatar` run outside
//! `Simulate` on the login and leave threads (`JoltScene.cs` 1157-1231),
//! `PushMovement` runs from `ScenePresence.Update` before it
//! (`JoltCharacter.cs` 239-248) and the `AbsolutePosition` setter's
//! `SetCharacterTransform` runs on the teleport thread (`ScenePresence.cs`
//! 829-843), so by the time the pin steps, every character it steps already
//! holds this frame's intent and the position its presence last wrote. The drain
//! is read inside `JoltScene.ReportStep` (3175), whose character-drain loop is
//! at 3203-3215 and which `Simulate` (2923) reaches through `SimulateSubsteps`
//! at 3300, after the backend has stepped every character.
//!
//! Every `JoltScene.cs` line here is at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
//! ([D-Q157](../../../../docs/decisions/D157-pin10-a-split-tranquillity.md)):
//! that file's line numbers move between the pins, and Pin10 is the reference
//! for everything but the four physics oracles.
//!
//! Every `ScenePresence.cs` line here is at Pin10 too and sits **ten lines
//! lower** at Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4` from line 313 on;
//! `CollisionPlane`'s own field initialiser at 311 is the same at both. Every
//! `JoltCharacter.cs` line here is at Pin10 as well, and only `SubscribeEvents`
//! moves, by eleven (426 at Pin9). `JoltPhysicsBackend.cs` is at Pin10 too and
//! sits 33 lines lower at Pin9. `CollisionFrameTracker.cs`, `PhysicsActor.cs`,
//! `IPhysicsBackend.cs` and `ScenePresenceAnimator.cs` are identical at both
//! pins. So a citation in this module that names no pin is at Pin10, and reading
//! one at Pin9 means adding the shift above.
//!
//! ## What this row does not do
//!
//! Physics off skips the heartbeat, so no state arrives and a character avatar
//! holds its last pose; falling back to the stand-in there would be two writers,
//! which is what this module exists to prevent. Recorded in
//! [docs/found/Q153c.md](../../../../docs/found/Q153c.md).
//!
//! ## What Q981 wired here
//!
//! This row left the jump unwired and the latch always false: nothing called the
//! pin's `AvatarJump` (`JoltCharacter.cs` 370-377), and the field the record
//! carried existed so a later row would not re-derive it from a pose. Q981 is
//! that row. [`work_for`] takes the press the animator reports
//! ([`super::Body::take_jump_press`]) off every stepping presence, writes it
//! through [`jump_latch_on_press`] onto the seat that presence holds, and the
//! push at the end of the same post carries it: the pin's one `Jump(9.4f)` call
//! (`ScenePresenceAnimator.cs` 449, 465), split across the frame because the
//! animator here reports a fact and does not call out to the presence.
//! [`apply`]'s drain keeps releasing it through [`jump_latch_after_drain`], so a
//! held key's movement writes between the two cannot cancel the launch and the
//! latch goes once the avatar has actually left the ground.
//!
//! A region the stand-in owns never reaches [`work_for`], so [`heartbeat_work`]'s
//! own arm takes the press off every presence and drops it: the pin's actor there
//! is a `BasicActor` or a `POSCharacter` whose `AvatarJump` is empty, and a press
//! left on the presence would launch on the first later post that placed a seat.
//!
//! The number a press is tied to is the region's and not the presence's.
//! [`super::Body::jump_generation`] is drawn from [`crate::motion::ActorSerials`]
//! and not counted up inside the body, because [`work_for`]'s reconcile moves a
//! seat forward to the number its presence holds and every count starts at zero:
//! a presence that logged out and back in under one physics pause arrived level
//! with the latch its seat had inherited, and the replacement launched on the
//! previous session's press. A sit and a stand before the press put the arrival
//! below the worker's entry instead, and the movement was refused. The pin needs
//! no number for either, because it disposes the actor with the presence
//! (`ScenePresence.cs` 1289) and builds another on arrival (1633), taking
//! `_jumpLatched` (`JoltCharacter.cs` 56) with it, while the seat here survives
//! the pause behind `frame/run.rs`'s `physics_enabled` gate.
//! [D-Q981](../../../../docs/decisions/D-Q981-the-region-owns-one-actor-counter.md)
//! records the divergence and the alternatives it declined.
//!
//! ## What Q153e added here
//!
//! This row left the collision plane at [`super::UNIT_W`] and named Q153e as the
//! divergence. [docs/found/Q153e.md](../../../../docs/found/Q153e.md) closes it:
//! [`apply`] writes the plane the worker's dispatch answered onto the presence
//! after the states, [`acknowledge`] puts the constant back when a seat goes, and
//! [`SUBSCRIBED_MS`] is the window that forwards the `Persist` contacts the plane
//! is chosen from.
//!
//! The feet the animator reads are not this module's to add and were not added
//! here: [`apply`] already writes `SceneCharacterState::supported` into
//! `Body::set_colliding`, which is the pin's own chain — `IsColliding =
//! s.IsSupported` (`JoltCharacter.cs` 198-200) read by
//! `ScenePresenceAnimator.DetermineMovementAnimation` (`ScenePresenceAnimator.cs`
//! 260, which takes `actor.IsColliding` at 338) — and the pin's `CharacterFeet`
//! normal test feeds the collision plane and the RideOn link and nothing else.
//! Q153e's tests pin both halves.

use super::*;

use ferroan_physics::{
    Arrival, AvatarTuning, CharacterAnswer, CharacterCreate, CharacterMovement, CharacterOp,
    CharacterTransform, CharacterWork, DEFAULT_AVATAR_SIZE, Intent, MarkerRequest,
    PHYS_NUMBER_COLLISIONS, SceneCharacterState, arrival_landing, desired_velocity,
    jump_latch_after_drain, jump_latch_on_press, keep_in_region, marker_descriptor,
    movement_sends_latch, stand_half_for, terrain_height_at, try_compute_unbury,
};

/// The centimetres `ArrivalCentreZ` lifts an arriving character above its
/// terrain seat (`JoltScene.cs` 1219), so the character settles from just above
/// rather than starting in penetration, which would resolve as a shove on its
/// first step. Ferroan's own constant and not
/// [`ferroan_physics::EDGE_MARGIN`], which is the region clamp's margin and a
/// different fact.
const ARRIVAL_LIFT: f32 = 0.01;

/// The avatar's feet offset, the `feetOffset` `CreateAvatar` carries and adds to
/// the stand half (`JoltScene.cs` 1164, 1219). The pin reads it off the
/// avatar's appearance; Ferroan's avatar has none — [`DEFAULT_AVATAR_SIZE`] is
/// the default capsule and nothing else sizes a character — so this is zero and
/// the seat is the stand half alone.
const FEET_OFFSET: f32 = 0.0;

/// `JoltCharacter._subscribedMs` at construction, which `CreateCharacterInternal`
/// passes to the descriptor as `WantsContactEvents` (`JoltCharacter.cs` 164).
///
/// The pin's own value at construction is zero and it subscribes afterwards:
/// `ScenePresence.AddToPhysicalScene` calls `pa.SubscribeEvents(100)` straight
/// after `AddAvatar` (`ScenePresence.cs` 5555-5557), which stores the window and
/// pushes `SetCharacterWantsContactEvents` to the backend
/// (`JoltCharacter.cs` 437-442). Ferroan carries the same window here instead of
/// posting the subscribe, because the two land in the same heartbeat and the
/// post would be a second wait on the worker for one avatar — the thing Q153c
/// removed. `SubscribedEvents()` is `_subscribedMs > 0` and nothing decrements
/// it, so a character Ferroan creates is in `JoltScene._frameAvatars` for as long
/// as it is in the scene, as the pin's is.
///
/// Q153e raises this from zero. The window is what forwards a character's
/// `Persist` contacts (`JoltPhysicsBackend.cs` 3166-3168 at Pin10, 3199-3201 at
/// Pin9), and without it an avatar resting on the ground is reported once at
/// `Begin` and never again, so
/// the dispatch ends its set every frame and the collision plane falls back to
/// [`ferroan_physics::UNIT_W`] on every frame but the first. docs/found/Q153c.md
/// records the zero as a divergence Q153e closes.
const SUBSCRIBED_MS: i32 = 100;

/// The handle a seat holds before the worker has answered its create.
///
/// [`ferroan_physics`]' character ids come from `next_character_id`, which
/// starts at 1 and skips [`ferroan_physics::INVALID_CHARACTER_ID`], so zero is
/// not one the worker can hand back and a seat holding it is a create that was
/// asked for and not placed.
const UNPLACED: u32 = 0;

/// Who writes an avatar's position on this region's frame thread.
///
/// D38 keeps the analytic stand-in until P3.76 removes it, and D110 keeps
/// `[Startup] physics` an engine key Ferroan logs and ignores for its prims, so
/// neither writer can be chosen by the other today. Q153c gives the key a second
/// meaning on the region's own ini: it picks the locomotion writer. Q924 amends
/// both decisions for what that second meaning reads — the value is no longer
/// "exactly `Jolt`" but one of the names the pin's modules answer to whose
/// `AddAvatar` builds a real character body, and `[Ferroan] AvatarPhysics` is
/// the key of Ferroan's own that forces the stand-in back for one release. The
/// rule and its two tables live in [`super::physics_selection`], and the
/// decision is [D-Q924](../../../../docs/decisions/D-Q924-avatar-physics-on-by-default.md);
/// Q153c's own is
/// [D-Q153c](../../../../docs/decisions/D-Q153c-avatar-pose-owner.md). The
/// stand-in is not a selectable engine, and both the switch and the way back to
/// it go away with P3.76.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PoseOwner {
    /// D38's stand-in: [`super::Body::step_physics`] integrates `walk` and
    /// writes the pose. The default, and what every frame that did not open
    /// from the region's ini keeps.
    #[default]
    StandIn,
    /// Q153c's Jolt characters: the worker's `CharacterVirtual` writes the
    /// pose, the velocity and the ground contact, and [`super::Body::step_physics`]
    /// does not run for a presence that holds a seat.
    Characters,
}

impl PoseOwner {
    // Q924 removed `PoseOwner::resolve` and left the rule in
    // `super::physics_selection::select`, which answers the owner, the start's
    // line and the Ferroan-own key out of one reading of the config. A wrapper
    // here would be a second way in and the lib build would call it dead: the
    // region's one production caller needs all three, and every caller that
    // wants the owner alone is a test.

    /// Whether the character leg runs. One reader, so a call site cannot half
    /// apply the owner: the reconcile and the feed are gated on this and so is
    /// the tick's skip, through the seats the reconcile leaves.
    #[must_use]
    pub(crate) fn uses_characters(self) -> bool {
        self == Self::Characters
    }

    /// The one line a region logs at start, naming which owner of the pose it
    /// resolved (Q830). The live harness reads that phrase back out of the
    /// region's own log for a Ferroan run with physics, so the two phrases are
    /// the witness and not prose: `xtask/src/live.rs` names each as a constant
    /// and refuses a run whose log carries neither.
    ///
    /// A `tracing` record and not a `log` one. `ferroan_log::install` builds a
    /// `tracing` registry whose layer writes to the region's stdout and, when
    /// `LOGDIR` names one, to its daily file; nothing in the workspace bridges a
    /// `log` record into that registry, so a `log::info!` here would be emitted
    /// to nobody and the harness would read an absence that meant nothing.
    ///
    /// The caller hands this the region's own `region_ini` and the line is
    /// written only when it is `true`, so the decision stays
    /// [`super::physics_selection::select`]'s and this only reports it. Every
    /// rig opens through a door that passes `false`, which is how the gate
    /// silences them: a rig's config already carries the production default for
    /// `[Startup] physics`, and a line from a test frame would say nothing about
    /// a region and would drown the one that does.
    ///
    /// Q924 widened the tails and left the two phrases alone. The tail used to
    /// name the value `Jolt`, which stopped being true when the rule became the
    /// pin's three collision engines, and the stand-in arm now has two tails
    /// because an operator who wrote the Ferroan-own key has to be able to see
    /// that it took. The review of that round found the generic stand-in tail's
    /// second clause false for `POS`: the pin's `POSScene` registers the scene,
    /// adds prims, tests the avatar's overlap against them inside `Simulate` and
    /// restores the avatar's Z (`POSScene.cs` 89, 148, 170 and 225 at Pin10,
    /// measured in `fixtures/walk/pos-cbcd-drop.json`), so `physics = POS` does
    /// name an engine whose avatars collide with prims - and Ferroan's stand-in
    /// ignores them anyway, the exception `D-Q924` records. The tail now names
    /// the writer and what it does and claims nothing about the pin's engine.
    /// The harness reads the phrases and no more:
    /// `pose_owner_log_ok` compares the prefix and `the_pose_owner_witness_is_the_line_the_region_writes`
    /// counts the two occurrences of the bracketed tag in this file, so a third
    /// arm writing its own tag reddens that test and has to bring a third
    /// constant here with it.
    ///
    /// `operator` is [`super::physics_selection::select`]'s own reading of
    /// `[Ferroan] AvatarPhysics`, handed in rather than read again so that the
    /// line and the rule cannot disagree.
    pub(crate) fn log_resolved(
        self,
        region_ini: bool,
        operator: super::physics_selection::OperatorKey,
    ) {
        if !region_ini {
            return;
        }
        match (self, operator) {
            (Self::Characters, _) => tracing::info!(
                "ferroan-scene: {POSE_OWNER_CHARACTERS} - the region ini's [Startup] physics \
                 names an engine whose avatars collide, and Ferroan runs Jolt in its place"
            ),
            (Self::StandIn, super::physics_selection::OperatorKey::StandIn) => tracing::info!(
                "ferroan-scene: {POSE_OWNER_STAND_IN} - [Ferroan] AvatarPhysics = standin \
                 keeps D38's walking stand-in for an avatar"
            ),
            (Self::StandIn, _) => tracing::info!(
                "ferroan-scene: {POSE_OWNER_STAND_IN} - the region ini's [Startup] physics \
                 leaves D38's walking stand-in writing an avatar's position, which ignores \
                 prims (D-Q924)"
            ),
        }
    }
}

/// The two phrases a Ferroan region writes at start, and the whole of the
/// contract `xtask/src/live.rs` reads back out of the region's log (Q830, Q924).
/// Constants and not literals inside the arms because the harness holds each
/// phrase as its own constant, greps this file for both with `include_str!`, and
/// counts the occurrences of the bracketed tag: the two crates are separate and
/// a name in a comment is not a binding, so the literal has to be here for that
/// grep to find. Three arms write two phrases - the two stand-in tails differ
/// after the tag - and the count is what says so.
const POSE_OWNER_CHARACTERS: &str = "[POSE OWNER] characters";
const POSE_OWNER_STAND_IN: &str = "[POSE OWNER] stand-in";

/// The one line a region logs when its own ini put the frame on Jolt, and the
/// bytes the live harness holds as the Ferroan side of a `--physics jolt` run
/// (Q842c). Two tests hold it from either side and catch different changes.
/// `ferroan_jolt_selection_matches_the_region` in `xtask/src/live.rs` reads this
/// constant out of this file at compile time, so a reword of either copy
/// reddens it. `the_jolt_line_is_what_the_harness_reads` in
/// `frame/tests/character.rs` opens a frame through each door under a capturing
/// subscriber and requires the emitted bytes to be this constant, so it catches
/// a line that stops being emitted or is emitted on the wrong door rather than
/// a change of wording: it imports the constant, so a reword keeps it green.
///
/// Q924: the line names the value `Jolt` in its own text, so it is a witness for
/// that value and for no other, and [`super::physics_selection::select`] hands
/// it out for that value alone. A region that reached the characters on `ubODE`
/// or `BulletSim` logs no selection line; the substitution is already announced
/// by `ferroan-physics`' D110 warning, which names the value and says Ferroan
/// runs Jolt in its place, and by the characters phrase above.
pub(crate) const JOLT_SELECTION_LINE: &str =
    "[Startup] physics = Jolt; the Jolt characters write an avatar's position";

/// One presence's Jolt character, as `JoltScene._avatars[handle]` holds it
/// (`JoltScene.cs` 1197). The frame thread keys these by the presence's agent
/// id; the worker knows only the local id the descriptor carried.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CharacterSeat {
    /// The `CharacterVirtual` handle `CreateCharacter` returned, or [`UNPLACED`]
    /// while the create has not been answered or was refused.
    pub(crate) handle: u32,
    /// The descriptor's user data: the region's local id for this avatar, the
    /// `ScenePresence.LocalId` the pin passes as `CreateAvatar`'s first argument
    /// (`ScenePresence.cs` 1204, `JoltScene.cs` 1157). The drained state carries
    /// it back, so it is what keys an answer to this presence.
    pub(crate) local_id: u32,
    /// `JoltCharacter._jumpLatched` (`JoltCharacter.cs` 370-377), which
    /// `PushMovement` forwards (`JoltCharacter.cs` 245) and `ApplyCharacterState`
    /// clears (`JoltCharacter.cs` 205-209). [`work_for`] writes it from the
    /// press the animator reports (Q981) and [`apply`] releases it, so the
    /// movement writes a held key pushes between the two cannot cancel the
    /// launch. The field is the latch and nothing re-derives it from a pose.
    ///
    /// It is stamped with [`Self::generation`], because a latch on its own cannot
    /// say which actor it was written under (Q981). The pin's needs no stamp:
    /// `_jumpLatched` lives on the `JoltCharacter` (`JoltCharacter.cs` 56, 372)
    /// and `RemoveFromPhysicalScene` (`ScenePresence.cs` 1821-1836) destroys the
    /// object with it. Ferroan keeps this seat and its handle across a sit and a
    /// stand that land between two posts, so the handle outlives the actor and a
    /// latch written under the one before would be forwarded by the next push.
    /// [`work_for`] therefore clears a latch whose generation has fallen behind
    /// its presence's before it writes or reads one.
    pub(crate) latched: bool,
    /// `Body::jump_generation` as it stood when [`Self::latched`] was last
    /// written (Q981). [`CharacterSeat::asked`] stamps a seat with the number of
    /// the actor it was asked for, and [`work_for`] brings it up to the presence's
    /// number on the first post that sees it, so the seat is never ahead of the
    /// presence and the comparison is always "behind, or level".
    pub(crate) generation: u64,
    /// The position the worker's character is believed to hold, and what
    /// [`work_for`] compares the presence's pose against to decide whether this
    /// frame's post carries a `SetCharacterTransform`.
    ///
    /// The pin has one writer of the actor's position and it is the setter:
    /// `ScenePresence.AbsolutePosition`'s setter forwards `PhysicsActor.Position`
    /// (`ScenePresence.cs` 829-843) and `JoltCharacter.Position` stores it and
    /// calls `SetCharacterTransform` (`JoltCharacter.cs` 281-293). Ferroan's
    /// production code writes `avatar.pose.position` directly — a teleport, a bot
    /// teleport, a ban enforcement, the move-to-target close-enough snap — and
    /// the drain then wrote the character's own position back over it, so a
    /// same-region set never moved the avatar. This field is the frame's record of
    /// the worker's side of that comparison: it starts at the position the
    /// descriptor carried, because the worker holds exactly that, and [`apply`]
    /// moves it to the drained position on every answer. A pose that differs from
    /// it is a position set the worker has not seen, and the post carries it.
    pub(crate) held: [f32; 3],
}

impl CharacterSeat {
    /// A seat asked for and not yet answered, at the position its descriptor
    /// carries — which is what the worker's character will hold, so the frame's
    /// record of it is true from the moment the seat exists.
    ///
    /// `generation` is the number of the actor this seat was asked for, and the
    /// caller reads it off the presence's body rather than counting one here
    /// (Q981's fix round). The region's one counter ([`crate::motion::ActorSerials`])
    /// is the only thing that hands actor numbers out, so a seat stamped with a
    /// number of its own could land level with an actor already in the region, or
    /// below one that left, and inherit that actor's latch. A seat built by hand
    /// carries zero until [`work_for`]'s reconcile raises it, which is the safe
    /// side: an unlatched seat has no latch to be stale.
    #[must_use]
    pub(crate) fn asked(local_id: u32, position: [f32; 3], generation: u64) -> Self {
        Self {
            handle: UNPLACED,
            local_id,
            latched: false,
            generation,
            held: position,
        }
    }

    /// Whether the worker has placed this character.
    #[must_use]
    pub(crate) fn placed(&self) -> bool {
        self.handle != UNPLACED
    }
}

/// The region's extent in metres: the heightmap's own, or the stand-in's
/// default when the region has no terrain. One source, read by the arrival, by
/// [`super::step_avatars`]' border fail and by `KeepInRegion`
/// (`JoltCharacter.cs` 221-234, called from the drain at 187) in [`apply`].
#[must_use]
pub(crate) fn region_extent(map: Option<&Heightmap>) -> (f32, f32) {
    match map {
        Some(map) => (map.width() as f32, map.height() as f32),
        None => (walk::DEFAULT_EXTENT, walk::DEFAULT_EXTENT),
    }
}

/// The capsule centre Z an arriving avatar is spawned at: `ArrivalCentreZ`
/// (`JoltScene.cs` 1214-1221) over the terrain `CreateAvatar` reads at
/// 1170-1188. The asked Z unless it is not finite or would put the body below
/// its terrain seat, and then the seat plus [`ARRIVAL_LIFT`], so the character
/// settles from just above. Never lower than asked, and a non-finite terrain
/// leaves the asked Z as it is.
///
/// One divergence from the pin remains, and it is recorded in
/// docs/found/Q153c.md: the pin's feet offset comes from the appearance, which
/// Ferroan's avatar does not carry, so it is [`FEET_OFFSET`]. The terrain was
/// the second one — Ferroan read [`walk::terrain_height`]'s cell so that the
/// character's seat and the stand-in's ground answered one number — and Q833
/// closed it, because the two answers are not the same number on a slope and the
/// pin's is what the wire carries. The stand-in keeps its cell. The pin's read is
/// safe on the login thread because it makes no native call, and so is
/// [`ferroan_physics::terrain_height_at`]: the THREAD SAFETY comment at
/// `JoltScene.cs` 1180-1186 forbids a raycast there, and a blend over the
/// region's own samples is not one.
#[must_use]
pub(crate) fn arrival_centre(
    asked: [f32; 3],
    terrain_z: f32,
    stand_half: f32,
    feet_offset: f32,
) -> [f32; 3] {
    let centre_z = if !terrain_z.is_finite() {
        asked[2]
    } else if !asked[2].is_finite()
        || try_compute_unbury(asked[2], terrain_z, stand_half, feet_offset, 0.0).is_some()
    {
        terrain_z + stand_half + feet_offset + ARRIVAL_LIFT
    } else {
        asked[2]
    };
    [asked[0], asked[1], centre_z]
}

/// The centre one pose's character is created at: [`arrival_centre`] over
/// [`ferroan_physics::terrain_height_at`] of the region's map,
/// [`stand_half_for`] of [`DEFAULT_AVATAR_SIZE`] and [`FEET_OFFSET`] — the
/// numbers `JoltScene.CreateAvatar` (`JoltScene.cs` 1164-1204) puts the actor at.
///
/// The door a region asks through when it has to say where an arrival lands
/// before the character exists (Q829), and the door the frame's `Arrive` answer
/// goes through. The create loop runs this arithmetic over the pose the frame
/// keeps to build the descriptor it posts, so the answer has to run it over the
/// same pose or the packet and the spawn disagree. The pin reads the same number
/// the same way round: `CompleteMovement` logs `AbsolutePosition` while
/// `PhysicsActor` is still null and so logs `StartPos`, hands that to
/// `MakeRootAgent`, and then re-reads the getter for `MoveAgentIntoRegion`, by
/// which time it has written `m_pos = PhysicsActor.Position` and returned it
/// (`ScenePresence.cs` 784-790, 2325-2331, 2375, 2451 at Pin10), so the packet
/// carries the centre and not the field it logged. Whether a frame runs it at
/// all is [`arrival_centre_lifted`]'s decision and not this function's.
///
/// The terrain is the blend, and not the cell (Q833). `CreateAvatar` reads
/// `TerrainHeightAt` (`JoltScene.cs` 1187-1188), which blends the four samples
/// around the position over the field `SetTerrain` cooked. On a slope that is
/// not the height of the cell the position falls in: the harness's own island
/// tilts by up to nine centimetres per metre on the row its login lands on, so
/// the two disagree by up to a decimetre, and by two ULP on the near-flat
/// ground it logs in on, where a login 1.07e-4 m off a cell corner reads a hair
/// below that cell's height.
/// A region with no map has no field, which leaves the pin's `terrainZ` at NaN
/// and `ArrivalCentreZ` answering the asked Z (1180-1188, 1216-1217); the
/// stand-in's ground keeps its cell, because [`walk::terrain_height`] is the
/// surface it steps against and D38 leaves it there.
pub(crate) fn arrival_centre_for(map: Option<&Heightmap>, position: [f32; 3]) -> [f32; 3] {
    let terrain = match map {
        Some(map) => terrain_height_at(
            map.width(),
            map.height(),
            map.cells(),
            position[0],
            position[1],
        ),
        None => f32::NAN,
    };
    arrival_centre(
        position,
        terrain,
        stand_half_for(DEFAULT_AVATAR_SIZE),
        FEET_OFFSET,
    )
}

/// The lift both arrival doors run, and the one place that decides whether a
/// frame lifts at all (Q829).
///
/// The gate is [`PoseOwner`], because the pin gates the lift there. `ArrivalCentreZ`
/// (`JoltScene.cs` 1214-1221 at Pin10) has exactly one production caller in the
/// whole checkout, inside the Jolt module's private `CreateAvatar` (1164-1204),
/// and that method answers `PhysicsActor.Null` with no backend while its own
/// comment says BulletS and ubODE "take that position as given" — a region on
/// any other backend never applies an arrival centre, and D38's stand-in is the
/// other backend. Q829's first round gated the lift on the heightmap alone, so a
/// region whose ini does not say exactly `physics = Jolt` put the centre in the
/// packet and in the `GridUser` row while it stepped its record from the seat;
/// the merge queue's chat leg refused that, because the chat pose it reads is the
/// record's and `grid_capture::say_keeps_arrival_xy` is right to compare the two.
///
/// The heightmap stays in the gate: a frame with no heightmap has no ground to
/// lift onto, where `TerrainFrame::arrival_centre` refuses with `NoMap` and
/// `terrain_login` does not lift either, so a lift the region never asked for
/// would put a third number on the wire.
pub(crate) fn arrival_centre_lifted(
    pose_owner: PoseOwner,
    map: Option<&Heightmap>,
    position: [f32; 3],
) -> [f32; 3] {
    match (pose_owner.uses_characters(), map) {
        (true, Some(terrain)) => arrival_centre_for(Some(terrain), position),
        _ => position,
    }
}

/// The pin's `MakeRootAgent` landing block over one arrival pose, and then
/// [`arrival_centre_lifted`] over what it left. This is Q910's FIX 1 and the
/// landing policy's one production caller.
///
/// `ScenePresence.MakeRootAgent` does not seat a newcomer on the ground alone.
/// Past the illegal-position clamp and the ground lift it casts down from
/// `physTestHeight` with `RayFilterFlags.BackFaceCull |
/// RayFilterFlags.PrimsNonPhantomAgents` (`ScenePresence.cs` 1552-1560 at
/// Pin10 `7dbaf74dd6`) — a filter that carries the agent layer — walks the hits
/// for a skip gap and raises the newcomer to `hit.Z + localAVHalfHeight`
/// (1608-1610) before it writes the result over `m_pos` (1615). A second viewer
/// logging in over a settled one is therefore placed **on top of it**, and the
/// two capsules never share a centre.
///
/// Ferroan ran no ray. The arrival lifted against the terrain alone and the
/// create the next heartbeat built posted at the same XY, so two characters
/// started interpenetrating and the first step depenetrated them, the older one
/// taking the shove: 0.489 m at zero gap on the rig in
/// `frame/tests/character.rs`, against the three C# samples at
/// [docs/found/Q153d.md](../../../../docs/found/Q153d.md) 82, which read the older
/// avatar 1.4 mm off its own login XY and unmoved by the arrival.
/// [`ferroan_physics::arrival_landing`] is that block, already ported and
/// compared hit for hit with the Pin9 recording
/// (`fixtures/jolt-record/landing-ray.txt`); what was missing was the call.
///
/// ## What the pin reads where Ferroan reads something else
///
/// * `carried` is `IsCarriedHere()`. Nothing in a frame arrives carried, so it
///   reads false; the port keeps the field for the day a carry lands.
/// * `position_changed` is what `CheckAndAdjustLandingPoint_OS` and `_SL`
///   reported (`ScenePresence.cs` 6998, 7049). Neither is ported — Ferroan has
///   no landing-point adjuster — so it reads false, which is the pin's own
///   answer over ground it did not adjust.
/// * `supports_filtered` is `m_scene.SupportsRayCastFiltered()`: true for the
///   Jolt module, false for BasicPhysics (`PhysicsScene.cs` 347-350). The gate
///   below is [`PoseOwner`] and not a heightmap, for the reason
///   [`arrival_centre_lifted`] gives — a frame the stand-in owns has no
///   filtered ray to cast, exactly as a BasicPhysics region has none, and
///   answers the pose it was given.
/// * `ground_height` is `m_scene.GetGroundHeight(x, y)`, which is
///   `Heightmap.GetHeight` (`Scene.cs` 6128-6131). Ferroan reads that field
///   through [`terrain_height_at`], the blend `CreateAvatar` uses, for the
///   reason Q833 recorded: one number for the packet, the `GridUser` row and
///   the collision surface.
/// * `avatar_height` is `Appearance.AvatarHeight`, and in the pin the same
///   appearance's box is what `AddToPhysicalScene` hands `AddAvatar`
///   (`ScenePresence.cs` 5550-5552), so the half-height the block lifts by and
///   the half-height of the body it lands on are one number. Ferroan's
///   character has no appearance-sized capsule — the create descriptor carries
///   [`DEFAULT_AVATAR_SIZE`] and nothing else sizes one — so the height is that
///   capsule's own, twice [`stand_half_for`]. Reading the wearer's stored
///   height here would raise a newcomer by 0.95 m onto a body 1.05 m half tall
///   and leave it 10 cm inside the one below, which is the defect this row
///   closes at a smaller scale. The stored height keeps feeding the actor's
///   mass through `arrive_at_rest` and no shape.
/// * `teleport_flags` is `m_teleportFlags`, the accepted login's word, and it
///   is what the block's flag gate reads. A plain login carries
///   `ViaLogin | ViaRegionID` (`LLLoginService.cs` 737, 747, 768, 777-778),
///   which satisfies it; an agent with no viewer reads 0 and casts nothing.
///
/// ## Why the block's own ground lift is not the answer
///
/// The block lifts onto `terrain + 0.01 + half` and [`arrival_centre`]'s seat
/// is `terrain + stand_half + feet_offset + 0.01` — the same fact in the other
/// association, which in `f32` is not always the same value. Taking the block's
/// would put a third number on the wire for every arrival the ray does not
/// move, which is the divergence Q829's chat leg refused. So the block runs for
/// its ray and its raise and [`arrival_centre_lifted`] still supplies the seat:
/// an arrival nothing landed on is answered bit for bit as it is answered
/// today, and one the ray raised goes through the same seat the packet, the row
/// and the spawn carry. A raise the ray did not earn never reaches the seat
/// arithmetic, so a hit below the ground the block already lifted onto changes
/// nothing here either — and in the pin it changes nothing there, `ArrivalCentreZ`
/// answering the higher of the two.
pub(crate) fn arrival_seated(
    pose_owner: PoseOwner,
    map: Option<&Heightmap>,
    physics: Option<&Physics>,
    teleport_flags: u32,
    position: [f32; 3],
) -> [f32; 3] {
    if !pose_owner.uses_characters() {
        return position;
    }
    let Some(terrain) = map else {
        return position;
    };
    let ground = terrain_height_at(
        terrain.width(),
        terrain.height(),
        terrain.cells(),
        position[0],
        position[1],
    );
    if !ground.is_finite() {
        // A field with no finite sample has no ground to land on, and
        // `arrival_centre` answers the asked Z when `terrainZ` is NaN
        // (`JoltScene.cs` 1180-1188, 1216-1217).
        return arrival_centre_lifted(pose_owner, Some(terrain), position);
    }
    let arrival = Arrival {
        position,
        ground_height: ground,
        avatar_height: Some(2.0 * stand_half_for(DEFAULT_AVATAR_SIZE)),
        carried: false,
        position_changed: false,
        supports_filtered: true,
        teleport_flags,
    };
    // A cast the worker's queue is full of, one its simulator's ray budget
    // refused or cut short, or one from a worker with no region scene all
    // answer no hits, as `Scene.RayCastFiltered`'s null and the
    // five-argument entry's empty list do (`Scene.cs` 2488-2493,
    // `JoltPhysicsBackend.RayCasts.cs` 320-330). The queue's own refusal has
    // already reported through `physics.request-queue` inside `try_post`.
    let landing = arrival_landing(&arrival, |start, length| match physics {
        Some(physics) => physics
            .arrival_ray(start, length, PHYS_NUMBER_COLLISIONS)
            .unwrap_or_default(),
        None => Vec::new(),
    });
    let seated = if landing.landed {
        landing.position
    } else {
        position
    };
    arrival_centre_lifted(pose_owner, Some(terrain), seated)
}

/// Create the arriving presence's character inside the arrival itself, which is
/// where the pin creates it. **Q910's review FIX 1.**
///
/// `MakeRootAgent` writes the lifted position over `m_pos`
/// (`ScenePresence.cs` 1615 at Pin10) and calls `AddToPhysicalScene` in that
/// same method -- 1628 on the `TeleportFlags.Default` branch and 1633 on the
/// other -- and `AddToPhysicalScene` hands `PhysicsScene.AddAvatar` the position
/// it just wrote and the appearance's box (5548-5552). `CreateAvatar`
/// (`JoltScene.cs` 1164-1204) takes that position through `ArrivalCentreZ` (1189,
/// defined 1214-1221) and the backend builds the `CharacterVirtual` from it
/// (`JoltPhysicsBackend.cs` 3026), inserting the avatar's **query marker** with
/// it: a kinematic body on the inert `AvatarQuery` layer whose own
/// comment states the purpose, "so RayCast/Overlap/ShapeCast can find the
/// avatar" (`JoltPhysicsBackend.cs` 3052-3064, `CreateAndAddBody` at 3063). All
/// of it runs on the login thread, before the first reply and before any step,
/// so the next arrival's cast meets it.
///
/// Ferroan deferred the create to the next heartbeat's post, and the frame
/// answers successive requests before that heartbeat runs: `frame/run.rs`
/// drains inbound at 603 and again at 667 and neither drain heartbeats, the
/// heartbeat sitting only in the `wait.is_zero()` branch at 627. The review
/// names the two branches by the lines that open them, 609 and 661, which is
/// where they are at the revision it read and this file has not moved. So a
/// second login arriving on the
/// first's reply cast its landing ray at a worker that did not yet know the
/// first avatar was there, both answers read one centre, the two capsules
/// started interpenetrating, and the first step resolved that by shoving them
/// apart. The review measured the newcomer at `[127.62278, 127.67335,
/// 26.050009]`, about 0.50 m sideways, four frames on; the rig in
/// `frame/tests/character.rs` reproduces both replies as `[128, 128, 26.06]`.
///
/// The descriptor is the one [`work_for`] builds for this presence, from the
/// same tuning off the same worker and the same centre arithmetic over the pose
/// the record now holds, and the intent rides with it for the reason that one
/// carries it: `CreateCharacterInternal` calls `PushMovement` straight after
/// `CreateCharacter`, "so frame 1 already has flying/desired set and reports a
/// valid state" (`JoltCharacter.cs` 155-174), and a handle-keyed movement list
/// cannot carry that because the handle does not exist until the worker answers.
///
/// Two blocking posts, both on the queue the arrival's own landing ray is
/// already on and both answered by one worker, so the create is in the scene
/// before the next ray is cast. The module doc's "why the work rides the
/// heartbeat" counts posts per avatar per frame; an arrival is one login and not
/// a frame, and the pin's own `CreateAvatar` is one of those posts taken on the
/// login thread.
///
/// The create carries the actor's number beside the descriptor, and not only the
/// push that follows it: the entry the worker makes starts at that number, so
/// the seat and the worker agree from creation and not from the first movement
/// that reaches either. A push refused below would leave the entry under the
/// seat, and an old number's jump would then be admitted for a handle no
/// movement had reached yet (Q981, the independent review's one point).
///
/// Every refusal leaves no seat and [`work_for`] asks again, and a paused region
/// creates nothing at all, the create being the heartbeat's moved earlier. The
/// bounds behind a refusal are the worker's own and already
/// reported inside it: a character past 256 live ones is refused before any
/// allocation as `physics.scene-characters`, and a full request queue as
/// `physics.request-queue`. Nothing here adds a bound.
pub(crate) fn create_at_arrival(
    physics: Option<&Physics>,
    scene: &mut Scene,
    map: Option<&Heightmap>,
    agent: Uuid,
) {
    let Some(physics) = physics else {
        return;
    };
    // Two gates: `uses_characters`, the one [`heartbeat_work`] answers default
    // work on and `arrival_seated` reads above the call, and `physics_enabled`,
    // the one `frame/run.rs` 735 puts that heartbeat under. The create moved out.
    if !scene.pose_owner.uses_characters() || !scene.physics_enabled {
        return;
    }
    let tuning = physics.avatar_tuning();
    // Everything the create reads comes off the presence, and the borrow ends
    // here: the seat below goes into the same scene.
    let (position, rotation, desired, jump, flying, generation) = {
        let Some(avatar) = scene.presences.get(&agent) else {
            return;
        };
        // The one predicate [`work_for`] gates its create on and the stand-in's
        // tick guards on: a presence that does not step gets no character,
        // seated or not, and an arrival that seated the avatar before serving it
        // therefore creates nothing and lets the sit's own path own the pose.
        if !avatar.body.steps() {
            return;
        }
        let (desired, jump, flying) = push_of(&tuning, avatar, false);
        (
            avatar.pose.position,
            avatar.pose.rotation,
            desired,
            jump,
            flying,
            // The number of the actor this arrival builds, read off the presence
            // and not counted (Q981's fix round), so the seat below and the
            // character the direct door tells the worker about start at one
            // number and neither is behind the other before anything has moved.
            // It rides the create and not the push below it: a push the worker
            // refuses would leave the entry under the seat, and the seat's own
            // number is what the next post is measured against.
            avatar.body.jump_generation(),
        )
    };
    // A presence the reconcile already seated keeps its seat: this is the create
    // the heartbeat would have posted, moved earlier and not duplicated.
    if scene.characters.contains_key(&agent) {
        return;
    }
    let local_id = scene.local_ids.allocate();
    // The one arithmetic, and the same call [`work_for`]'s create loop, the
    // region's own ask and the arrival packet go through (Q829, Q833).
    // `arrival_centre` never lowers and `arrival_seated` has already run it over
    // this pose, so this is the identity over a record nothing has moved and the
    // centre over one the landing ray raised.
    let centre = arrival_centre_for(map, position);
    let desc = marker_descriptor(MarkerRequest {
        position: centre,
        orientation: rotation,
        size: DEFAULT_AVATAR_SIZE,
        jump_speed: tuning.jump_speed,
        subscribed_ms: SUBSCRIBED_MS,
        user_data: local_id,
    });
    match physics.add_scene_character_at(desc, generation) {
        Ok(handle) => {
            // The intent, straight after the create, as `CreateCharacterInternal`
            // sends it. A push the worker refuses leaves the character in place
            // with no intent, and the next heartbeat pushes again on the placed
            // seat, which is the self-healing rule [`work_for`]'s movement loop
            // already states.
            let _ = physics.set_scene_character_movement(handle, desired, jump, flying);
            // Placed and holding the position the worker's character holds, which
            // is what the descriptor carried -- the same starting record
            // [`CharacterSeat::asked`] gives an unplaced one, and the reason the
            // next frame's transform loop carries nothing for it.
            scene.characters.insert(
                agent,
                CharacterSeat {
                    handle,
                    local_id,
                    latched: false,
                    generation,
                    held: centre,
                },
            );
        }
        Err(error) => {
            log::warn!(
                "ferroan-scene: the worker refused to create the arriving character \
                 for {agent} ({error:?}); the next heartbeat asks again"
            );
        }
    }
}

/// Whether one heartbeat's character work is empty, which it is on every frame
/// of a region the stand-in owns.
///
/// An empty post goes through [`ferroan_physics::Physics::frame_tick_held`],
/// the door the frame uses today, so the default path posts, waits on and
/// answers exactly what it does now and no row's evidence moves under Q153c.
/// The character door is reached only when there is work to carry.
#[must_use]
pub(crate) fn work_is_idle(work: &CharacterWork) -> bool {
    work.create.is_empty()
        && work.remove.is_empty()
        && work.transforms.is_empty()
        && work.movement.is_empty()
}

/// Drop the seats a post that never reached the worker asked for.
///
/// A refused post answers nothing, so every seat still unplaced is a create the
/// worker never saw, and leaving it would freeze the avatar: the reconcile does
/// not ask again for a presence that already holds a seat. Dropping them asks
/// again on the next frame. A seat the worker refused after seeing the create is
/// dropped here too when a later post fails, which asks again; that is the
/// self-healing side of the same rule, and what it costs is one retry per frame
/// while the worker is stopped.
pub(crate) fn forget_unplaced(scene: &mut Scene) {
    scene.characters.retain(|_, seat| seat.placed());
}

/// Let go of the seats the worker has been told to free, on the post that was
/// answered.
///
/// [`work_for`] asks for a remove and leaves the seat in place, so a post the
/// worker refused asks again next frame instead of losing the remove. This is
/// the other half: an answered post is the frame's acknowledgment that the
/// worker took the job, and the seat's presence no longer means anything to the
/// worker after that. It drops every seat whose presence does not
/// [`super::Body::steps`], which is the one predicate [`work_for`] reads, so the
/// four seams the row names — the leave, the crossing, the sit and the object
/// seat — are the four this answers, and no seam needs its own call.
///
/// A seat whose presence still steps is kept whether or not it is placed: the
/// unplaced ones are creates the worker answered with a refusal, and
/// [`forget_unplaced`] is the refusal arm's own recovery for a post that never
/// reached it.
pub(crate) fn acknowledge(scene: &mut Scene) {
    let gone: Vec<Uuid> = scene
        .characters
        .iter()
        .filter(|(agent, _)| {
            !scene
                .presences
                .get(agent)
                .is_some_and(|avatar| avatar.body.steps())
        })
        .map(|(agent, _)| *agent)
        .collect();
    for agent in gone {
        scene.characters.remove(&agent);
        // `ScenePresence.MakeChildAgent` puts `CollisionPlane` back to
        // `Vector4.UnitW` (`ScenePresence.cs` 1802) when the presence stops being
        // one the physics scene holds, and the seat is the one seam on this leg
        // where a presence stops being physical: the leave, the crossing, the sit
        // and the object seat all drop it. Without this the presence would carry
        // the plane the worker chose for a scene it is no longer in, and the
        // terse threshold compares the plane's X, Y and W, so a crossed avatar
        // would report a grounded plane across a teleport. The pin resets on the
        // child-agent path alone and leaves a sit's plane; Ferroan has no
        // child-agent hook here and one reset covers both, which docs/found/Q153e.md
        // records.
        if let Some(avatar) = scene.presences.get_mut(&agent) {
            avatar.collision_plane = crate::terse::UNIT_W;
        }
    }
}

/// One heartbeat's character work for a region the character leg owns, with the
/// tuning [`ferroan_physics::Physics::start`] already loaded.
///
/// The tuning comes off the worker and not off a second [`ferroan_physics::load`]:
/// `Physics::start` parses the region's ini and logs its warnings, and a second
/// parse here would log the same lines twice.
///
/// A region the stand-in owns posts no character work and takes the jump presses
/// with it. [`work_for`] is the only taker of the press the animator reports, so a
/// region that never reaches it would keep the press on the presence for as long
/// as the animator holds it — and the animator stamps under this owner too, since
/// [`super::Body::steps`] has no pose-owner term and `heartbeat_end` is ungated —
/// and the first post that did place a seat would launch on a report possibly
/// seconds earlier. The pin drops the press at the report instead: the two
/// no-collision engines [`super::physics_selection`] names give the avatar a
/// `BasicActor` or a `POSCharacter`, and `AvatarJump` is empty in both
/// (`BasicPhysicsActor.cs` 210, `POSCharacter.cs` 247, identical at both pins)
/// against the one body that latches in `JoltCharacter.cs` 370-377. Taking it off
/// every presence here and dropping it is that empty call.
///
/// The arm is on this post's door, so a heartbeat skipped by physics off leaves
/// the press on the presence. Nothing launches on it there either way: with no
/// post running, [`work_for`] runs for no owner and no seat is written or pushed,
/// and a characters region's actor is the `JoltCharacter` whose `_jumpLatched` the
/// pin's own `PhysicsEnabled = false` leaves set for the same reason — the flag
/// stops the scene stepping (`Scene.cs` 99-115) and takes no actor away.
pub(crate) fn heartbeat_work(
    physics: &Physics,
    scene: &mut Scene,
    map: Option<&Heightmap>,
) -> CharacterWork {
    if !scene.pose_owner.uses_characters() {
        for avatar in scene.presences.values_mut() {
            let _ = avatar.body.take_jump_press();
        }
        return CharacterWork::default();
    }
    work_for(physics.avatar_tuning(), scene, map)
}

/// The reconcile and the feed, split from [`heartbeat_work`] so a test can hand
/// it a tuning of its own and read the work back without a worker.
///
/// A presence has a character exactly when [`super::Body::steps`] says it
/// steps, which is the one predicate the stand-in's tick guards on and the
/// animator's `Actor` reads. That one answer covers every seam the row names, so
/// no seam needs its own call and a later row cannot add one and miss another:
/// `Request::Arrive`'s [`super::hold_for_arrival`] holds the actor until the
/// arrival packet samples it and [`super::arrive_at_rest`] makes it one, a leave
/// drops the presence, a region crossing is `set_child`, and a sit is `seated`
/// or an object seat.
pub(crate) fn work_for(
    tuning: AvatarTuning,
    scene: &mut Scene,
    map: Option<&Heightmap>,
) -> CharacterWork {
    let mut work = CharacterWork::default();
    // The removes first. `JoltScene.RemoveAvatar` (1223-1231) frees the handle
    // before `CreateAvatar` (1157-1204) can take another, and a create that
    // reused a live handle would answer the wrong presence. A seat the worker
    // never placed has no handle to free, so [`acknowledge`] drops it without
    // asking.
    //
    // A placed seat stays in the map until [`acknowledge`] runs on the post that
    // carries its remove. A post the worker refused answers nothing, so the
    // remove went nowhere, and a seat the reconcile had already dropped would
    // leave the worker stepping a `CharacterVirtual` for an avatar that left,
    // sat or crossed for the life of the region with no record left to free it
    // with. Keeping the seat is what makes the next frame ask again.
    for (agent, seat) in &scene.characters {
        let stepping = scene
            .presences
            .get(agent)
            .is_some_and(|avatar| avatar.body.steps());
        if !stepping && seat.placed() {
            work.remove.push(seat.handle);
        }
    }
    // The latches whose actor is gone, and the one place that can see both maps
    // (Q981's fix round). `Body::drop_jump_press` is the one function that ends a
    // press and it raises the presence's actor count, but the seat is the frame's
    // record and not the presence's, so the latch it holds is cleared here rather
    // than there: a seat whose generation has fallen behind its presence's holds
    // a latch written under an actor this presence no longer has.
    //
    // The route that needs it is a sit and a stand **between two posts**. The
    // pin takes the actor away on the sit (`ScenePresence.cs` 3950) and builds a
    // fresh one on the stand (3418), so the latch dies with the object; Ferroan
    // keeps the seat and its handle, and when both halves land inside one frame
    // `steps()` is true again at the next post, so the remove above pushes
    // nothing, the seat is never rebuilt and its latch survives the actor. The
    // press then rides the push below and the replacement actor launches on a key
    // the viewer let go before it existed.
    //
    // Before the press collection and not after, because a press reported on this
    // post belongs to the actor the presence has *now*: the reconcile only ever
    // moves a seat forward to the number its presence holds, so a press written
    // after it is stamped with the same number and the two cannot disagree.
    for (agent, seat) in &mut scene.characters {
        let Some(avatar) = scene.presences.get(agent) else {
            continue;
        };
        let generation = avatar.body.jump_generation();
        if seat.generation != generation {
            seat.latched = false;
            seat.generation = generation;
        }
    }
    // The jump presses, after the removes and before the creates and the pushes
    // (Q981). The pin's `ScenePresenceAnimator` calls out to the presence it
    // belongs to: `m_scenePresence.Jump(9.4f)` (`ScenePresenceAnimator.cs` 449
    // and 465) is `PhysicsActor?.AvatarJump(impulseZ)` (`ScenePresence.cs`
    // 6293-6296), and `AvatarJump` (`JoltCharacter.cs` 370-377) sets
    // `_jumpLatched` and calls `PushMovement` straight after. Ferroan's animator
    // runs on the frame thread and reports the press instead of calling out
    // ([`super::Body::take_jump_press`]), so the two halves of that one call are
    // this drain and the push at the end of this post: the latch is written here
    // and every placed stepping seat is pushed with it below, in the pin's own
    // order. A press collected here launches on this post and not on the next.
    //
    // The take is off every presence and the write is only where a seat survived
    // the removes above. A presence with no seat is the pin's null `PhysicsActor`
    // and the press is dropped as `PhysicsActor?.` drops it, which covers two of
    // them here: a presence whose create this post has not answered yet (the pin
    // has no window there because it creates the actor at attach) and one that
    // sat or crossed between the report and the post. The third is the stand-in
    // owner, under which [`heartbeat_work`] never reaches this function, so the
    // drop is not here either: [`heartbeat_work`]'s stand-in arm takes the press
    // off every presence and drops it, because the pin's actor there is a
    // `BasicActor` or a `POSCharacter` whose `AvatarJump` is empty
    // (`BasicPhysicsActor.cs` 210, `POSCharacter.cs` 247).
    //
    // A press a frame's post has already run is collected on the next one. That
    // is the residual [docs/found/Q153c.md](../../../../docs/found/Q153c.md)
    // records for the velocity and the same one `FRAME_TIME` long: the loop takes
    // the heartbeat before its tick, so a press from the `AgentUpdate` door rides
    // this frame's post and one from `RegionHeartbeatEnd` rides the next.
    let mut pressed: Vec<(Uuid, f32)> = Vec::new();
    for (agent, avatar) in &mut scene.presences {
        if let Some(impulse) = avatar.body.take_jump_press() {
            pressed.push((*agent, impulse));
        }
    }
    for (agent, impulse) in pressed {
        if let Some(seat) = scene.characters.get_mut(&agent) {
            // `AvatarJump` stores the latch and ignores `forceZ`
            // (`JoltCharacter.cs` 370-375), which is the law's own statement;
            // the impulse is passed because the pin passes it.
            seat.latched = jump_latch_on_press(impulse);
        }
    }
    // The creates, in the presence map's order, each with a local id from the
    // region's one id space and each carrying the intent the presence already
    // holds. The pin takes the id from `ScenePresence.LocalId`; Ferroan's local
    // id lives on the `Viewer`, which an avatar that has not attached a client
    // does not have, so the character allocates its own from the same space
    // objects do (`SceneBase.AllocateLocalId`). The divergence is in
    // docs/found/Q153c.md.
    //
    // The intent rides the create because the pin's does. `CreateCharacterInternal`
    // calls `PushMovement` straight after `_backend.CreateCharacter`, "so frame 1
    // already has flying/desired set and reports a valid state"
    // (`JoltCharacter.cs` 155-174), and `AddToPhysicalScene` then sets
    // `SetAlwaysRun`, whose setter pushes again (`ScenePresence.cs` 5550-5559,
    // `JoltCharacter.cs` 429-432). A handle-keyed movement list cannot carry
    // that: the handle does not exist until the worker answers, and the answer
    // arrives after the step, so a create on this post would step with zero
    // desired velocity and `flying = false` — one `FRAME_TIME` of falling for an
    // arrival that flew, and the walk factor for an always-run avatar's first
    // step.
    let mut fresh = Vec::new();
    for (agent, avatar) in &scene.presences {
        if !avatar.body.steps() || scene.characters.contains_key(agent) {
            continue;
        }
        let (desired, jump, flying) = push_of(&tuning, avatar, false);
        fresh.push((
            *agent,
            avatar.pose.position,
            avatar.pose.rotation,
            desired,
            jump,
            flying,
            // Read here, where the presence is still in scope, and carried
            // through the tuple: the create and the seat are both stamped with
            // the number of the actor this presence has, and not with a number
            // of its own (Q981's fix round).
            avatar.body.jump_generation(),
        ));
    }
    for (agent, position, rotation, desired, jump, flying, generation) in fresh {
        let local_id = scene.local_ids.allocate();
        // The one arithmetic, and the same call the region's own ask and the
        // arrival packet go through (Q829, Q833): the descriptor cannot carry a
        // centre the frame never told the region about, over a terrain read the
        // packet did not take.
        let centre = arrival_centre_for(map, position);
        let desc = marker_descriptor(MarkerRequest {
            position: centre,
            orientation: rotation,
            size: DEFAULT_AVATAR_SIZE,
            jump_speed: tuning.jump_speed,
            subscribed_ms: SUBSCRIBED_MS,
            user_data: local_id,
        });
        // Q909's spawn half: the arrival centre and the step height the
        // descriptor actually carries, which is the witness Q153d's finding 5
        // could not read off either side's log. Off unless the region's ini asks.
        if scene.physics_step_log {
            log_spawn(
                scene.physics_steps,
                local_id,
                centre,
                desc.step_height,
                desired,
            );
        }
        work.create.push(CharacterCreate {
            desc,
            desired,
            jump,
            flying,
            generation,
        });
        // The seat's record of the worker's position starts at the centre the
        // descriptor carries, which is what the worker's character holds when
        // `CreateAvatar` answers.
        scene
            .characters
            .insert(agent, CharacterSeat::asked(local_id, centre, generation));
    }
    // The position sets, for the placed seats whose pose is not what the worker
    // holds. This is `ScenePresence.AbsolutePosition`'s setter, which forwards
    // `PhysicsActor.Position` to `SetCharacterTransform` when the actor exists
    // and `ParentID == 0` (`ScenePresence.cs` 829-843); the actor stores the
    // value and calls `SetCharacterTransform` with the orientation it holds
    // (`JoltCharacter.cs` 281-293), and the pin's own comment there is the
    // invariant: "Only ScenePresence writes this (teleport / direct set); the
    // drain writes _position directly, so this force-transform never fights
    // passive physics motion."
    //
    // Ferroan's production code writes `avatar.pose.position` and nothing else:
    // `Request::Teleport`, `Request::Complete`, `teleport_bot`,
    // `force_avatar_to_position` and the close-enough snap in
    // [`super::Body::handle_move_to_target_update`]. A request is answered
    // between heartbeats and the next tick runs the heartbeat before the tick,
    // so without this the drain overwrote the pose from the character's own
    // position and a same-region set never moved the avatar, while a sit, a
    // stand and a crossing moved it, because `steps()` goes false there and the
    // next post removes and later recreates the character at the pose it holds.
    //
    // A seat this post asked to remove is skipped with it, by the same `steps()`
    // guard the push below reads: the worker frees the handle before it applies
    // the post's transforms, so one for a character already gone would answer a
    // refusal. An unplaced seat is skipped too — there is no handle to carry one,
    // and a create the worker refused is refused again only when it is asked
    // again, which the reconcile does not do.
    //
    // `held` is not updated here. It moves only when the answer says what the
    // worker now holds, so a transform the worker refused is carried again on the
    // next frame instead of being lost, which is the same self-healing rule the
    // remove above states.
    for (agent, seat) in &scene.characters {
        if !seat.placed() {
            continue;
        }
        let Some(avatar) = scene.presences.get(agent) else {
            continue;
        };
        if !avatar.body.steps() {
            continue;
        }
        if seat.held == avatar.pose.position {
            continue;
        }
        work.transforms.push(CharacterTransform {
            handle: seat.handle,
            position: avatar.pose.position,
            orientation: avatar.pose.rotation,
        });
    }
    // The pushes last, and they carry every placed seat of a presence that
    // steps. The pin pushes on every write to `TargetVelocity` and `Velocity`
    // (`JoltCharacter.cs` 340-361) and from `ScenePresence.Update` each tick;
    // Ferroan's frame runs its heartbeat before its tick and answers requests
    // between heartbeats, so a velocity this frame wrote reaches the controller
    // on the next heartbeat, one `FRAME_TIME` later. That is the residual of the
    // pin's immediate push and it is recorded in docs/found/Q153c.md; what is
    // not residual is a character that never receives an intent, because every
    // placed stepping seat is pushed on every post.
    //
    // A seat is placed by the answer to an earlier post and not by this one, so a
    // create on this post is skipped here — its intent rode with it.
    //
    // The push carries the seat's actor generation beside the latch (Q981), so
    // the worker can tell a movement that belongs to the actor it steps from one
    // that belongs to the one before it. The reconcile above has already brought
    // the seat level with its presence, so the number stamped here is the
    // presence's own and the latch beside it is that actor's.
    for (agent, seat) in &scene.characters {
        if !seat.placed() {
            continue;
        }
        let Some(avatar) = scene.presences.get(agent) else {
            continue;
        };
        if !avatar.body.steps() {
            continue;
        }
        let (desired, jump, flying) = push_of(&tuning, avatar, seat.latched);
        work.movement.push(CharacterMovement {
            handle: seat.handle,
            desired,
            jump,
            flying,
            generation: seat.generation,
        });
    }
    // Q909's second FIX: the record's per-step capture rides this post, so the
    // worker captures the steps of a heartbeat that carries characters and not
    // the steps of one that does not. The key is the region's own
    // `[Startup] PhysicsStepLog` and the same one [`apply`] writes the lines
    // under, so a region that writes no line captures nothing.
    //
    // [`work_is_idle`] does not read this field, and must not: it decides which
    // door a frame posts through, and a frame with no characters to carry has no
    // job, no drain and no line whatever the record asks for. The push above is
    // what keeps the course's frames off that door, because every placed stepping
    // seat is pushed on every post.
    work.record = scene.physics_step_log;
    work
}

/// One presence's push: the three things `PushMovement` sends
/// (`JoltCharacter.cs` 239-248) — `ToS(DesiredVelocity())`, `_jumpLatched` and
/// `_flying`.
///
/// The desired velocity is the target before any speed factor, scaled by the
/// tuning's factor table through [`desired_velocity`], which is the same
/// arithmetic the Q574 replay checks against the recording's `intent_desired`.
/// One statement for both the create's own push and the frame's, so the first
/// step and the second cannot disagree about what the intent is.
fn push_of(tuning: &AvatarTuning, avatar: &Avatar, latched: bool) -> ([f32; 3], bool, bool) {
    let flying = avatar.body.flying();
    (
        desired_velocity(Intent {
            target: avatar.body.request_velocity(),
            flying,
            always_run: avatar.body.always_run(),
            factors: tuning.factors,
        }),
        movement_sends_latch(latched),
        flying,
    )
}

/// The key Q909's fourth item puts the per-step physics record behind
/// (`[Startup] PhysicsStepLog`), and the one reading of it.
///
/// The live harness writes it into both regions' ini for the physics course and
/// into no other run's, so the record exists on exactly the runs that compare
/// the two servers, and the C# side of the same record is the capture patch's
/// own `[PHYSICS STEP]` line, which reads the same key from the same section.
/// Only the exact value `true` turns it on. Anything else leaves it off and says
/// so once, which is D110's rule for a key this codebase reads and not a
/// refusal: a region still runs, and a typo'd switch is a typo the operator can
/// see rather than one that leaves a measurement empty for want of a line.
pub(crate) const STEP_LOG_KEY: &str = "PhysicsStepLog";

/// Whether this region writes the record, from the region's own ini alone.
///
/// The `region_ini` gate is [`super::physics_selection::select`]'s and for the same reason:
/// every rig in the workspace opens a frame through a door that passes `false`,
/// so a config a test built cannot put a region's readout on, and the record is
/// written on a real region's log and on no test's.
#[must_use]
pub(crate) fn step_log_from(region_ini: bool, config: &Config) -> bool {
    if !region_ini {
        return false;
    }
    match config.get("Startup", STEP_LOG_KEY).map(str::trim) {
        None | Some("") => false,
        Some("true") => true,
        Some(other) => {
            tracing::warn!(
                "ferroan-scene: [Startup] {STEP_LOG_KEY} is '{other}', which is not 'true'; \
                 the per-step physics record stays off"
            );
            false
        }
    }
}

/// One physics step of one avatar, as [`apply`] writes it.
///
/// A diagnostic and not a behaviour: every number here is one the frame was
/// going to use anyway, read in the order it uses them, and nothing reads any of
/// them back. The line goes out on the region's own log through the same
/// `tracing` registry [`PoseOwner::log_resolved`] writes to, so it lands where
/// the harness reads a Ferroan region's evidence and nowhere else.
///
/// `step` is this region's count of backend physics steps and not a clock:
/// [`apply`] advances it by the steps a heartbeat ran, so on a region that
/// substeps the number rises at the step rate and not at the frame rate. The C#
/// side counts the same quantity in `JoltScene.m_stepLogSteps`, one per
/// `backend.Step` on both paths that step, and numbers every line it writes from
/// it - the drain's and the mid-step ones alike - while `JoltScene._stepCount`,
/// which counts heartbeats, is left to the diagnostics that read it as such.
/// Neither count starts at the other's start, so a reader pairs the two logs by
/// the order of the lines within a run and not by equality of the numbers.
/// `pos` is the pose the wire carries — clamped by `KeepInRegion` exactly as
/// [`apply`] clamps it — and not the worker's raw drained position, because the
/// raw one is never what a viewer sees and the comparator reads the clamped one.
/// A line for a step that is not the last of its heartbeat is the one exception
/// and carries the raw pose, because `KeepInRegion` runs inside the drain on both
/// servers and a mid-step read never reaches it; `ferroan_physics::StepRecord`
/// records the split and why it is symmetric.
/// `want` is the held command, the counterpart of `rec.DesiredVelocity`
/// (`JoltPhysicsBackend.cs` 5565 at Pin10, stored by `SetCharacterMovement`
/// 3935 from `JoltCharacter.DesiredVelocity()`), which is the same quantity the
/// C# side logs as its own `want`. It is **not** the solved velocity: that is
/// `SceneCharacterState::asked_velocity` (`rec.StepVelocity`), which gravity,
/// the ground's velocity, the jump, the pushes and the carry have already been
/// applied to, and which the two differ on exactly then — a fall leaves the
/// command's vertical term at zero while the solved one carries the gravity the
/// step gained, and a push moves the solved one and not the command. A record
/// that logged the solved one here reported `-0.1090` of vertical `want` on a
/// forward-only walk (Ferroan leg 2 of the first measurement, `region.log` 181),
/// which is what made the two servers' `want` columns unreadable against each
/// other. `moved` is `rec.MovedVelocity`, how far the step really moved it.
///
/// `ground` is the record's own `JPH_GroundState` and the one field the C# line
/// does not carry: the managed `CharacterState` (`IPhysicsBackend.cs` 375-391)
/// has no ground-state enum, so the two sides' shared support class is `sup`,
/// `slide` and `terr`, and `ground` is Ferroan's extra reading of the same fact.
/// It goes last for that reason. The two servers' lines then carry the same
/// fields from `step=` through `normal=` in the same order and at the same
/// numeric widths, and the one field only one side has is the tail, so a reader
/// holding the two logs side by side can diff them column by column and read the
/// difference off the field that changed rather than off a column that shifted.
/// The span is not byte-identical and is not claimed to be: the three support
/// flags render as C#'s `True`/`False` and Rust's `true`/`false`, so a byte diff
/// lights on three columns and a column diff does not. Neither side is restyled
/// to the other's, because each is its own language's spelling of a bool and a
/// diagnostic that changes how a region writes is not one that only writes.
fn log_step(step: u64, local_id: u32, position: [f32; 3], state: &SceneCharacterState) {
    tracing::info!(
        target: "ferroan::physics-step",
        "[PHYSICS STEP] ferroan step={step} id={local_id} \
         pos={:.4} {:.4} {:.4} moved={:.4} {:.4} {:.4} want={:.4} {:.4} {:.4} \
         sup={} slide={} terr={} normal={:.6} {:.6} {:.6} ground={}",
        position[0],
        position[1],
        position[2],
        state.linear_velocity[0],
        state.linear_velocity[1],
        state.linear_velocity[2],
        state.desired_velocity[0],
        state.desired_velocity[1],
        state.desired_velocity[2],
        state.supported,
        state.sliding,
        state.ground_is_terrain,
        state.ground_normal[0],
        state.ground_normal[1],
        state.ground_normal[2],
        ground_state_name(state.ground_state),
    );
}

/// `JPH_GroundState`'s four values by name, so a reader does not have to hold
/// the enum's ordering (`crates/ferroan-physics/src/native/avatar.rs` 1146-1148
/// carries it: 0 OnGround, 1 OnSteepGround, 2 NotSupported, 3 InAir). A value
/// outside those four is named by its number rather than guessed at, because the
/// record is evidence and a wrong name in it is worse than an odd one; the
/// worker writes this field from Jolt's own enum, so a fifth value would mean
/// the enum grew and this table is behind. The four known names are borrowed and
/// only the unknown one allocates, which keeps the record's own cost at nothing
/// on every run that is not reading it.
#[must_use]
fn ground_state_name(state: u8) -> std::borrow::Cow<'static, str> {
    match state {
        0 => std::borrow::Cow::Borrowed("on-ground"),
        1 => std::borrow::Cow::Borrowed("steep"),
        2 => std::borrow::Cow::Borrowed("unsupported"),
        3 => std::borrow::Cow::Borrowed("in-air"),
        // Never panics: a diagnostic that stops the frame is not a diagnostic.
        _ => std::borrow::Cow::Owned(format!("unlisted-{state}")),
    }
}

/// One avatar's spawn, as [`work_for`] writes it when it asks for the create.
///
/// Q153d's witness gap, in as many words: "Neither side logs the step height its
/// character was given" (`docs/found/Q153d.md` 74), and finding 5's two accounts
/// of the step — a controller that refused a rise and an input that ran out —
/// could not be told apart because neither side recorded the height it declared.
/// `centre` is the arrival centre the descriptor carries, the one
/// [`arrival_centre_for`] computed over the terrain read this frame, and
/// `step_height` is the descriptor's own field rather than a constant read back
/// out of this crate, so the line says what the character was given and not what
/// the source says the default is. `want` is the create's own push, which the
/// pin makes in `CreateCharacterInternal` straight after `CreateCharacter`
/// (`JoltCharacter.cs` 155-174) and which is why frame 1 already has an intent.
fn log_spawn(step: u64, local_id: u32, centre: [f32; 3], step_height: f32, wanted: [f32; 3]) {
    tracing::info!(
        target: "ferroan::physics-step",
        "[PHYSICS STEP] ferroan spawn step={step} id={local_id} \
         centre={:.4} {:.4} {:.4} step_height={step_height:.4} \
         want={:.4} {:.4} {:.4}",
        centre[0],
        centre[1],
        centre[2],
        wanted[0],
        wanted[1],
        wanted[2],
    );
}

/// The answer to one heartbeat's character work, written back onto the
/// presences.
///
/// Every write comes from the one [`SceneCharacterState`] the worker drained:
/// the position through `KeepInRegion` (`JoltCharacter.cs` 221-234, called from
/// the drain at 187), the velocity into both the pose and the body's own copy,
/// and the ground contact into the body's `colliding`, which is what the
/// animator's `Actor` reads. So "on ground" for an animation and the pose the
/// terse update carries are one fact from one source, which is what the row asks
/// for. The delayed stop runs here as it runs at the tail of
/// [`super::Body::step_physics`], so the two legs stop an avatar the same way.
///
/// `now_ms` is the caller's frame clock, which [`super::Body::finish_step`] takes
/// and `step_physics` passes down: the heartbeat stamps `clock_ms(Instant::now())`
/// once per post, so the stop is measured on the one scene clock the inbound leg
/// stamps the deadline on, and a test drives the stop with the deadline it set
/// instead of waiting for the wall clock to reach it.
///
/// `Body::step_physics` leaves one field of the body this leg does not write:
/// `last_finite`, whose only reader is the finite guard in `handle_movement`
/// (`motion.rs` 1404-1410), which restores it when the pose handed to it is not
/// finite. That guard cannot fire for an avatar this leg owns, because a drained
/// state whose position or velocity is not finite never reaches the pose;
/// [`state_is_usable`] refuses it. The inbound path that reaches the guard is
/// not gated on the pose owner either (`frame/inbound.rs` 910 calls
/// `Body::apply` for every presence), so it records the drained position into
/// `last_finite` at `motion.rs` 1410 on every update whose movement half runs.
/// The field can therefore lag only across the frames an update carries no
/// significant movement, and nothing reads it there.
///
/// A create the worker refused leaves its seat unplaced and is not asked again:
/// the pin's `CreateAvatar` answers `PhysicsActor.Null` when the backend cannot
/// make one (`JoltScene.cs` 1166-1168) and that avatar does not move either.
pub(crate) fn apply(scene: &mut Scene, answer: &CharacterAnswer, now_ms: u64) {
    if answer.created.is_empty()
        && answer.refused.is_empty()
        && answer.states.is_empty()
        && answer.planes.is_empty()
        && answer.step_records.is_empty()
    {
        return;
    }
    // The local id the descriptor carried keys an answer back to a presence:
    // the frame thread holds the seats by agent id and the worker knows nothing
    // but the user data. The map is bounded by the seats, which are bounded by
    // the presences.
    let mut by_local: HashMap<u32, Uuid> = HashMap::with_capacity(scene.characters.len());
    for (agent, seat) in &scene.characters {
        by_local.insert(seat.local_id, *agent);
    }
    for (local_id, handle) in &answer.created {
        let Some(agent) = by_local.get(local_id) else {
            // A create the frame did not ask for. The worker answers only what
            // it was given, so this is a bug on this side; the handle is
            // dropped rather than stored against no presence.
            log::warn!(
                "ferroan-scene: the worker created a character the frame did not ask for (local id {local_id})"
            );
            continue;
        };
        if let Some(seat) = scene.characters.get_mut(agent) {
            seat.handle = *handle;
        }
    }
    for refusal in &answer.refused {
        // A create refusal names the local id the descriptor carried, which is
        // the one id the frame can name a presence by. A removal, a position set
        // and a movement refusal name a handle, and a removal's seat is already
        // dropped, so those three lines carry the id the worker answered and no
        // agent.
        let named = if refusal.op == CharacterOp::Create {
            by_local
                .get(&refusal.id)
                .map_or_else(String::new, |agent| format!(" for {agent}"))
        } else {
            String::new()
        };
        match refusal.op {
            CharacterOp::Create => log::warn!(
                "ferroan-scene: the worker refused to create a character{named} ({refusal:?}); \
                 the avatar keeps its seat, unplaced, and is not asked again"
            ),
            CharacterOp::Remove => log::warn!(
                "ferroan-scene: the worker refused to remove a character{named} ({refusal:?})"
            ),
            CharacterOp::Transform => log::warn!(
                "ferroan-scene: the worker refused a position set ({refusal:?}); \
                 the next frame carries it again"
            ),
            CharacterOp::Movement => log::warn!(
                "ferroan-scene: the worker refused a movement push ({refusal:?}); \
                 the next frame pushes again"
            ),
        }
    }
    let (extent_x, extent_y) = scene.character_extent;
    // Q909's per-step record, read before the two disjoint borrows below take
    // `scene`. The count advances by the backend steps this heartbeat ran and not
    // by the one drain, because the record writes a line per step and a line per
    // step carries a number per step; a frame whose answer is only a collision
    // plane still spends nothing, because such a frame carries no states and so
    // no steps were asked of the worker. It does not pair the two servers' logs:
    // [`log_step`] gives the reason the two counts do not start at the same
    // number, and a reader pairs them by the order of the lines within a run and
    // not by equality of the numbers.
    let step_log = scene.physics_step_log;
    if !answer.states.is_empty() {
        scene.physics_steps = scene
            .physics_steps
            .wrapping_add(answer.steps_run.max(0) as u64);
    }
    let step = scene.physics_steps;
    // The steps before this heartbeat's last one, written before the drain's own
    // lines so the log reads in the order the steps ran. `step` is the number the
    // drain's lines carry and it is the last step of this heartbeat, so the
    // captured ones are the `steps_run - 1` before it.
    //
    // Written as the worker captured them and with no seat lookup: a line here is
    // evidence of what the physics did to a character, and filtering it through
    // the presence map below would hide exactly the anomaly the record is read
    // for — including a pose that is not finite, which the drain refuses to write
    // onto a presence and which a record has to show.
    if step_log {
        let spent = answer.steps_run.max(0) as u64;
        let first = step.saturating_add(1).saturating_sub(spent);
        for record in &answer.step_records {
            log_step(
                first.saturating_add(record.step.max(0) as u64),
                record.state.user_data,
                record.state.position,
                &record.state,
            );
        }
    }
    // Two disjoint fields of one scene, borrowed at once so the loop below can
    // read a seat and write its presence. `character_extent` is copied out
    // before either.
    let presences = &mut scene.presences;
    let seats = &mut scene.characters;
    for state in &answer.states {
        let Some(agent) = by_local.get(&state.user_data).copied() else {
            // A state for a seat the reconcile dropped between the post and the
            // answer: a leave or a crossing. Nothing to write it onto.
            continue;
        };
        let Some(seat) = seats.get_mut(&agent) else {
            continue;
        };
        if !seat.placed() {
            // Refused, so the worker reports no state for it.
            continue;
        }
        let Some(avatar) = presences.get_mut(&agent) else {
            continue;
        };
        // A state the worker could not step is not written. Jolt's controller
        // should not produce one, and a NaN position or velocity would reach the
        // terse block and the wire, which assume a finite pose.
        if !state_is_usable(state) {
            log::warn!(
                "ferroan-scene: the worker drained a character whose state is not finite \
                 (local id {}); the avatar keeps the pose it had",
                state.user_data
            );
            continue;
        }
        avatar.pose.position =
            keep_in_region(state.position, extent_x, extent_y, false, true).position;
        avatar.pose.velocity = state.linear_velocity;
        avatar.body.set_step_velocity(state.linear_velocity);
        avatar.body.set_colliding(state.supported);
        seat.latched =
            jump_latch_after_drain(seat.latched, state.linear_velocity[2], state.supported);
        // What the worker's character now holds, which is the raw drained
        // position and not the clamped pose above: [`work_for`] compares the two
        // and a pose the clamp moved is a position set the next post carries.
        seat.held = state.position;
        avatar.body.finish_step(&mut avatar.pose, now_ms);
        // Q909's per-step record, last: every number on the line is the one this
        // loop has just written, so the record cannot show a pose the frame did
        // not take. `avatar.pose.position` and not `state.position`, because the
        // clamped pose is what the wire carries and what the course comparator
        // reads, and `finish_step` has had its say by now.
        //
        // Gated on a positive count, because the pin reports nothing at all on a
        // heartbeat that ran no step: `SimulateSubsteps` returns at
        // `JoltScene.cs` 3262 at Pin10 (`if (n == 0) return 1f;`) before
        // `ReportStep` and its drain. This worker answers such a heartbeat by
        // draining the characters anyway - the count is the answer's and the
        // drain rides it (`crates/ferroan-physics/src/thread.rs` 3799-3818) -
        // and the counter above adds `steps_run.max(0)`, which is zero here, so
        // an ungated line repeats the number the last stepping heartbeat spent:
        // the re-review's probe after step 1 read a second
        // `[PHYSICS STEP] ferroan step=1` for the zero-step answer. The loop's
        // writes above are the frame's own treatment of a drained state and
        // stay; the re-review gates the line and not them. The captured-lines
        // block needs no gate of its own: a heartbeat that ran no step captured
        // nothing, so `step_records` arrives empty, and the worker's regression
        // beside the four-step case holds that shape.
        if step_log && answer.steps_run > 0 {
            log_step(step, state.user_data, avatar.pose.position, state);
        }
    }
    // The collision planes, after the states, which is the order the pin runs the
    // two in: `ReportStep` drains the characters (`JoltScene.cs` 3203-3215) and
    // then calls `DispatchContacts` (3219), and `PhysicsCollisionUpdate` chooses
    // the plane from the set that call built for one avatar
    // (`ScenePresence.cs` 5718-5743 at Pin10). The worker answers both on this one post
    // (Q153e), so the plane an avatar stands on reaches the terse block in the
    // same frame as the pose it stands at.
    //
    // A plane the dispatch did not answer is not written, and that is the pin's
    // rule and not an omission: an avatar in neither `Current` nor the ended list
    // of `_collisions` is not told at all, so its `CollisionPlane` keeps the value
    // it had (`JoltScene.cs` 3542-3565). One the dispatch told with an empty set
    // arrives as [`crate::terse::UNIT_W`] and is written, because an empty set is
    // `coldata.Count == 0` and that branch sets the constant back (5718-5719).
    for (local_id, plane) in &answer.planes {
        let Some(agent) = by_local.get(local_id).copied() else {
            // A plane for a seat the reconcile dropped between the post and the
            // answer, as a state's is. The worker's tracker keeps the id until the
            // frame that ends it, so this is one frame of lag and not a leak.
            continue;
        };
        let Some(avatar) = presences.get_mut(&agent) else {
            continue;
        };
        if !plane_is_usable(plane) {
            log::warn!(
                "ferroan-scene: the worker answered a collision plane that is not finite \
                 (local id {local_id}); the avatar keeps the plane it had"
            );
            continue;
        }
        avatar.collision_plane = *plane;
    }
}

/// Whether one answered collision plane is usable, which the apply leg's plane
/// loop asks. It is [`state_is_usable`]'s guard for the other answer: the plane
/// is written into the terse block and the full update, the wire threshold
/// compares its X, Y and W at `POSITION_SMALL_TOLERANCE`
/// (`ScenePresence.cs` 4117-4119), and a non-finite component there is a plane
/// that never matches what was last sent, so the avatar would send a terse update
/// every frame.
#[must_use]
fn plane_is_usable(plane: &[f32; 4]) -> bool {
    plane.iter().all(|value| value.is_finite())
}

/// Whether one drained state is usable, which the apply leg's guard asks. A
/// state whose position or velocity is not finite cannot be written onto a
/// presence: the terse block and [`super::Body::step_physics`]' border fail both
/// assume a finite pose, and a NaN there reaches the wire.
#[must_use]
pub(crate) fn state_is_usable(state: &SceneCharacterState) -> bool {
    state.position.iter().all(|value| value.is_finite())
        && state.linear_velocity.iter().all(|value| value.is_finite())
}
