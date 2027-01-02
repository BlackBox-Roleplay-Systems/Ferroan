// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.PhysicsModules.SharedBase/PhysicsActor.cs,
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs,
//   Source/OpenSim.Framework/PhysicsInertia.cs, and 4 more.
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.PhysicsModules.Jolt.Backend/JoltPhysicsBackend.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs
//   Source/OpenSim.Region.PhysicsModules.SharedBase/PhysicsActor.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/CollisionFrameTracker.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.Kinematic.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltConfig.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt.Backend/JoltPhysicsBackend.RayCasts.cs
//   Source/OpenSim.Framework/PhysicsInertia.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   plus 5 more, each cited with its lines in the comments below.
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The physics thread and its request queue.
//!
//! Pin8 takes `_simLock` for the whole step and for every query
//! (`JoltPhysicsBackend.cs` 4583–4597). A query issued during the step waits
//! for it. Ferroan does not put Jolt calls on the frame thread ([D6]). The
//! frame posts one heartbeat and reads the pose only after that reply.
//! [`Physics::sample`] is the `TryGetBodyState` read (`JoltPhysicsBackend.cs`
//! 2972–2994, called from `JoltPrim.cs` 932 and `JoltScene.CarryRidersOfChild`
//! 3505): a sample posted during the step waits until the step finishes and
//! returns the post-step state. Cached pose reads, the `JoltPrim.Position`
//! equivalent (`JoltPrim.cs` 1046–1048), must never go through `sample`. They
//! return the last drained pose and do not wait. Shutdown answers every
//! request already queued and does not join the thread.
//!
//! The depth is [`REQUEST_QUEUE`], the same 256 as `region.scene-inbound`.
//! A caller past that bound is refused and does not wait. Script rays, the
//! arrival ray, and body create and remove are requests on this queue. The
//! viewer camera ray is a separate channel, [`crate::CAMERA_RAY_BACKLOG`].
//! A request past that bound is a miss and is not queued. The heartbeat
//! drains that channel before the step. The frame's heartbeat is not on the
//! request queue. It has a one-deep path the thread serves first,
//! so rays waiting on the queue cannot refuse it, as Pin8's `Simulate` always
//! runs. Rays and bodies the frame held for that simulate are drained before
//! the step, including when the step count is zero (`JoltScene.cs` 2802–2811
//! and 3107–3118). The stock scenario places the drop box and caches the pose
//! read after the backend step (P3.64). An ordinary region leaves that box
//! absent. A zero-step reply keeps the cached pose. Avatars stay on the
//! stand-in until P3.76. A frame whose region ini says `[Startup] physics = Jolt`
//! puts its walking avatars on Jolt characters and reads the drain off that same
//! heartbeat post instead (Q153c, D38).

use std::cell::Cell;
use std::error::Error;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ferroan_config::Config;
use ferroan_diag::{
    Kind, PHYSICS_CAMERA_RAY_BACKLOG, PHYSICS_COLLISION_DELIVERIES, PHYSICS_CONTACT_HOLD,
    PHYSICS_REQUEST_QUEUE, drop_bound, refuse,
};

use crate::camera_ray::{
    CAMERA_RAY_BACKLOG, CameraRay, CameraReply, CastLimits, PendingRay, queue_miss,
};

use crate::character::HoverRequest;
use crate::dilation::DilationWindow;
use crate::jolt_config::{self, BasicForces, JoltLoad};
use crate::native::{NativeError, PhysicsSystem, RegionScene, SceneBodyState, SceneSettings};
use crate::substep::SubstepAccumulator;

/// The step-up gate read-out as a plain tuple — verdict, character position,
/// ground state, ground body id, supported flag. Q148's test-only plumbing:
/// `Physics::scene_character_step_up_gate` destructures the `GateReadout` in
/// the native module into this, so the test type never leaves that module.
/// The alias is the name clippy's `type_complexity` asks for on the method's
/// signature; it is private and `#[cfg(test)]`, and no struct crosses.
#[cfg(test)]
type StepUpGateReadout = (bool, [f32; 3], u8, u32, bool);

/// The size read-out as a plain tuple — capsule half-height, capsule radius,
/// supporting radius, the record's mass, the controller's mass, the stand
/// half, the marker's body id, the marker's handle, the user data, the
/// controller's id and the supporting plane's distance. Q151's test-only
/// plumbing, on the step-up gate's precedent:
/// `Physics::scene_character_shape` destructures the native module's
/// `SceneCharacterShape` into this, so the test type never leaves that module.
#[cfg(test)]
type SizeReadout = (f32, f32, f32, f32, f32, f32, u32, u32, u32, u32, f32);

/// The position read-out as a plain tuple — the controller's position, its
/// rotation, its own linear velocity and its raw ground body id. Q150's
/// test-only plumbing, on the size read-out's precedent:
/// `Physics::scene_character_pose` destructures the native module's
/// `PoseReadout` into this, so the test type never leaves that module.
#[cfg(test)]
type PoseReadout = ([f32; 3], [f32; 4], [f32; 3], u32);

/// Drop start `(128, 128, 30.5)`. `fixtures/jolt-record/drop`.
const STOCK_START: [f32; 3] = [128.0, 128.0, 30.5];
/// Half extent of the 1 m drop box (`Harness.cs` `AddBox` size `(1, 1, 1)`).
const STOCK_HALF: [f32; 3] = [0.5, 0.5, 0.5];

/// Waiting requests on the physics thread. Same depth as `region.scene-inbound`.
pub const REQUEST_QUEUE: usize = 256;

/// Collidable deliveries one heartbeat's dispatch may leave for the frame
/// before the post drops one (Q842b1, P4.20d2a).
///
/// The pin has no such leg. `DispatchContacts` invokes
/// `part.SendCollisionUpdate` and therefore `PhysicsCollision` synchronously on
/// the heartbeat thread (`JoltScene.cs` 3392 and `PhysicsActor.cs` 358-361 at
/// Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`), so the only queue between
/// a contact and a script event is the script scheduler's own, and the frame
/// thread is not in it. Ferroan's frame and its physics worker are separate
/// threads (D6) and the frame makes exactly one wait per heartbeat — the pose
/// reply — so the deliveries cross a post the frame drains and never waits on.
///
/// One heartbeat's worth is what the bound has to hold, because the frame drains
/// once per tick and the two are one to one: a post that is refused here is a
/// delivery the frame would not have read this tick either. One heartbeat's worth
/// is one delivery per resting contacting prim, and that is a measured rate and
/// not a guess: the P4.20d1 row of TASKS.md records 300 resting wood boxes asking
/// for 72 000 deliveries over 240 beats, which is exactly one per box per beat,
/// because `should_deliver_to_part` throttles an object contact to
/// `CollisionFrameTracker.MinRepeatSeconds` (0.13 s, `CollisionFrameTracker.cs`
/// 45) but returns a ground-only set every heartbeat and every one of those boxes
/// rests on terrain. So this depth covers a region of some 2 000 resting prims and
/// the whole 10 000-prim cap does not fit: a region that fills the post drops the
/// newest delivery and is counted under `physics.collision-deliveries`, the same
/// rule the contact ring behind this one states. A post that is closed rather
/// than full — the region's handle was dropped while this worker ran a heartbeat
/// the region had already posted — drops its deliveries in silence, because
/// nobody is left to read them and no overflow happened. The pin has no leg to
/// fill — its `DispatchContacts` reaches the part door synchronously — so the
/// drop is Ferroan's own and the price of the frame and the worker being two
/// threads.
pub const COLLISION_DELIVERIES: usize = 2048;

std::thread_local! {
    static OWNER: Cell<bool> = const { Cell::new(false) };
}

/// The calling thread is the one started by [`Physics::start`].
pub(crate) fn on_physics_thread() -> bool {
    OWNER.with(|flag| flag.get())
}

fn enter_owner() {
    OWNER.with(|flag| flag.set(true));
}

/// Sets the physics-thread flag for a test and clears it on drop.
#[cfg(test)]
pub(crate) struct OwnerGuard;

#[cfg(test)]
impl OwnerGuard {
    pub(crate) fn enter() -> Self {
        enter_owner();
        Self
    }
}

#[cfg(test)]
impl Drop for OwnerGuard {
    fn drop(&mut self) {
        OWNER.with(|flag| flag.set(false));
    }
}

/// The physics thread did not start.
#[derive(Debug)]
pub struct SpawnError;

impl fmt::Display for SpawnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("physics thread did not start")
    }
}

impl Error for SpawnError {}

/// The caller was not given a physics answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// [`REQUEST_QUEUE`] requests were already waiting. The caller did not wait.
    Full,
    /// The native simulation could not advance.
    Simulation,
    /// The thread is gone. The caller did not stay blocked.
    Stopped,
    /// The body's table is at `physics.max-bodies`. Nothing was stored.
    Capacity,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Simulation => "native simulation update failed",
            Self::Full => "physics request queue is full",
            Self::Stopped => "physics thread has stopped",
            Self::Capacity => "physics body table is full",
        })
    }
}

impl Error for Refusal {}

/// One heartbeat the physics thread has finished.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// Physics steps this heartbeat. From [`SubstepAccumulator`] when the
    /// effective rate is above zero, otherwise one step, as `Simulate` does
    /// when `_substeps` is null (`JoltScene.cs` 2795–2833).
    pub count: i32,
    /// Steps taken since the thread started.
    pub total_steps: i64,
    /// The rate [`JoltLoad::effective_step_rate`] stored at start.
    pub effective_rate: f32,
    /// The heartbeat passed to [`jolt_config::load`]. Not `[Startup] FrameTime`.
    pub heartbeat_seconds: f32,
    /// [`DilationWindow::time_dilation`] after this heartbeat, as bits.
    pub time_dilation_bits: u32,
    /// The drop box after this heartbeat, when the stock scenario placed one.
    /// Absent on an ordinary region.
    pub stock_box: Option<StockBox>,
}

/// The pose after the latest heartbeat reply. The stock box is absent until
/// the first reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pose {
    /// A heartbeat has been answered.
    pub ready: bool,
    /// [`Step::count`] of that heartbeat. Zero when none has finished.
    pub last_count: i32,
    /// [`Step::total_steps`] after that heartbeat.
    pub total_steps: i64,
    /// [`Step::time_dilation_bits`]. Full dilation until the second heartbeat.
    pub time_dilation_bits: u32,
    /// The stock drop box. Absent until a heartbeat has been answered.
    pub stock_box: Option<StockBox>,
}

/// The drop box carried on a heartbeat reply.
///
/// Position and velocity are the bits read from the body after the backend
/// step. A later sample returns this same value. A zero-step reply repeats
/// it. The pre-contact samples are compared with the drop recording. The
/// engine contact is P3.66.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StockBox {
    /// World position, as `f32` bits.
    pub position_bits: [u32; 3],
    /// Linear velocity, as `f32` bits.
    pub velocity_bits: [u32; 3],
}

/// A script ray answered on the physics thread.
///
/// The script `llCastRay` cast is a later row, so this misses. Pin8 `RayCast`
/// returns no hit when `_system` is null (`JoltPhysicsBackend.cs`
/// 4604–4605). The arrival landing ray answers [`crate::LandingHit`]s through
/// [`Physics::arrival_ray`] instead (Q154).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RayReply {
    pub hit: bool,
}

/// Work `Simulate` drains before the step (`JoltScene.cs` 2802–2811).
///
/// A ray is answered before the step. A body is inserted before the step
/// and its reply is the view after that step. This owner does not cast, so
/// the ray misses. The cast is a later row.
#[derive(Debug)]
pub enum HeldWork {
    /// One script ray waiting for this simulate.
    Ray(Sender<Result<RayReply, Refusal>>),
    /// One body waiting to be inserted before this simulate's step.
    Body {
        /// The body `StepOwner::insert` stores.
        placed: crate::body_flags::PlacedBody,
        /// The view after the step, or the refusal if the table did not take it.
        reply: Sender<Result<crate::body_flags::StepView, Refusal>>,
    },
}

/// What a heartbeat answers: the step, or the refusal and any held work the
/// thread never took.
type HeartbeatReply = Result<Step, (Refusal, Vec<HeldWork>)>;

/// A heartbeat's held work and its reply, kept together.
///
/// A heartbeat can be posted into the one-deep slot after the thread's last
/// drain and before its receiver is dropped. The receiver then drops the job
/// unanswered. Dropping this guard unanswered hands the held work back as
/// [`Refusal::Stopped`], so the caller gets it back as when the post itself
/// misses the thread.
struct HeldReply {
    held: Vec<HeldWork>,
    reply: Option<Sender<HeartbeatReply>>,
}

impl HeldReply {
    fn new(held: Vec<HeldWork>, reply: Sender<HeartbeatReply>) -> Self {
        Self {
            held,
            reply: Some(reply),
        }
    }

    /// The held work, for the thread to answer. A later drop returns nothing.
    fn take_held(&mut self) -> Vec<HeldWork> {
        std::mem::take(&mut self.held)
    }

    /// Answers the heartbeat. Held work was taken by the thread.
    fn answer(mut self, result: Result<Step, Refusal>) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.send(result.map_err(|refusal| (refusal, Vec::new())));
        }
    }

    /// The held work of a job the caller got back unsent. Nothing is answered.
    fn reclaim(mut self) -> Vec<HeldWork> {
        self.reply = None;
        self.take_held()
    }
}

impl Drop for HeldReply {
    fn drop(&mut self) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.send(Err((Refusal::Stopped, self.take_held())));
        }
    }
}

/// A body create or remove answered on the physics thread.
///
/// A create with no descriptor changes nothing. A placed body is stored on
/// the step owner and `changed` is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyReply {
    pub changed: bool,
}

/// The movement one character reads on the step it is created or next stepped
/// on: `SetCharacterMovement`'s four arguments (`JoltPhysicsBackend.cs` 3954),
/// which `JoltCharacter.PushMovement` (239-248) sends as the desired velocity,
/// the stored jump latch and the flying flag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterMovement {
    /// The handle `add_character` returned for this character.
    pub handle: u32,
    /// `DesiredVelocity()` (254-265): the request the scene's movement wrote,
    /// already scaled by the `[Jolt]` speed factor.
    pub desired: [f32; 3],
    /// `_jumpLatched`, sent as it stands and not cleared here (245).
    pub jump: bool,
    /// `_flying` (245), which the backend reads to scale gravity and the push.
    pub flying: bool,
    /// The actor this movement belongs to (Q981). The frame's character seat
    /// stamps the push with the number of the actor its own latch was written
    /// under, and that number is drawn from the region's one actor counter
    /// (`ferroan-scene`, `motion::ActorSerials`) and not counted up inside one
    /// presence: a departure leaves the seat behind while physics is paused, and
    /// a returning presence that counted from zero again arrives level with the
    /// latch it inherited, or below it.
    ///
    /// The pin needs no such number because it destroys the actor: the latch
    /// lives on the `JoltCharacter` (`JoltCharacter.cs` 56, 372) and
    /// `RemoveFromPhysicalScene` (`ScenePresence.cs` 1821-1836) takes it with
    /// the object. Ferroan keeps the seat and its handle across a sit and a
    /// stand that happen between two posts, so the handle alone cannot say which
    /// actor a post is for, and a latch written under an older one would be
    /// forwarded by the next push. The worker therefore refuses a movement whose
    /// generation is older than the one its entry already holds: the entry has
    /// been written by a newer actor and this post belongs to the one before it.
    ///
    /// On today's door the window is shut without it — the frame makes one
    /// blocking post per heartbeat (`Physics::frame_tick_held_characters` waits
    /// on the answer), so no route can run between the work being built and the
    /// worker applying it — and the check is what keeps it shut if a later row
    /// posts the work ahead of itself. It is also the witness the seat's own
    /// clear is measured against: a seat whose latch died with its actor sends
    /// `jump: false` under the newer generation, and the entry it reaches holds
    /// no latch from the one before.
    pub generation: u64,
}

/// One avatar to create, with the intent it is pushed with on the same post
/// (Q153c, the independent review's FIX 2).
///
/// The pin has no frame between a create and its first intent: `CreateCharacterInternal`
/// calls `PushMovement` straight after `_backend.CreateCharacter`, "so frame 1
/// already has flying/desired set and reports a valid state"
/// (`JoltCharacter.cs` 155-174), and `ScenePresence.AddToPhysicalScene` then sets
/// `SetAlwaysRun`, whose setter pushes again (`ScenePresence.cs` 5550-5559,
/// `JoltCharacter.cs` 429-432). A handle-keyed movement list cannot carry that:
/// the handle does not exist until the worker answers, and the answer arrives
/// after the step. So the intent rides the create.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterCreate {
    /// The `CharacterDesc` `CreateCharacter` receives.
    pub desc: crate::MarkerDesc,
    /// `DesiredVelocity()` (`JoltCharacter.cs` 254-265) as the presence already
    /// holds it, which `PushMovement` (239-248) sends with the stored latch and
    /// the flying flag.
    pub desired: [f32; 3],
    /// `_jumpLatched` (`JoltCharacter.cs` 245), false at construction.
    pub jump: bool,
    /// `_flying` (`JoltCharacter.cs` 104), which the constructor stores from
    /// `AddAvatar`'s `isFlying` and the backend reads to scale gravity.
    pub flying: bool,
    /// The actor this create is for: the number the seat it builds is stamped
    /// with, and the number the character's entry starts at (Q981's fix round).
    ///
    /// `add_character` gives a fresh entry zero, so without this the worker's
    /// record of a character would sit below the seat's until the first batched
    /// movement raised it — and a movement addressed to a handle the worker had
    /// reused would be measured against that zero and accepted, carrying the
    /// actor before it into the character built for the one after. The frame
    /// reads the number off the presence's body, the same read that stamps the
    /// seat, so the two agree before either is written. A create built by hand
    /// in a worker test carries zero, the number a fresh entry holds, because
    /// there is no region behind it to draw one from.
    pub generation: u64,
}

/// One character's position set, on the post that carries it (Q153c, the
/// independent review's FIX 1).
///
/// `SetCharacterTransform` (`JoltPhysicsBackend.cs` 3795-3807) is what the
/// actor's `Position` setter forwards (`JoltCharacter.cs` 281-293), which is
/// what `ScenePresence.AbsolutePosition`'s setter writes
/// (`ScenePresence.cs` 829-843) on a teleport, a bot teleport and a ban
/// enforcement. The controller takes the position and the rotation and is marked
/// `Placed`, so the next step reads the placed set-out and the drain does not
/// hand the old position back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterTransform {
    /// The handle `add_character` returned for this character.
    pub handle: u32,
    /// The position the scene wrote, in region coordinates, the capsule centre.
    pub position: [f32; 3],
    /// The rotation the actor holds, which the pin forwards beside the position.
    pub orientation: [f32; 4],
}

/// One heartbeat's character work: what the frame's owner decided this frame,
/// applied on the physics thread before the step (Q153c).
///
/// The four lists are the pin's entry points and their order is the frame's, not
/// the pin's: `RemoveAvatar` and `CreateAvatar` run outside `Simulate` on the
/// login and leave threads (`JoltScene.cs` 1157-1231), `PushMovement` runs from
/// `ScenePresence.Update` before it (`JoltCharacter.cs` 239-248) and the
/// `AbsolutePosition` setter's `SetCharacterTransform` runs on the teleport
/// thread (`ScenePresence.cs` 829-843). Ferroan's frame thread owns the scene
/// (D39) and makes one blocking post per frame, so all of them ride that post
/// and the thread applies them in the order here — removes, then creates with
/// the intent each is pushed with, then position sets, then movement — before
/// anything it steps. A frame with no characters to change sends empty lists,
/// and the heartbeat costs what it costs today.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterWork {
    /// Avatars to create, in the order the frame walked them, each with the
    /// intent the pin pushes on the same post. Each descriptor's `user_data` is
    /// that avatar's local id, which the pin's `CreateAvatar` puts on the record
    /// as `LocalID` (`JoltCharacter.cs` 100, 165) and the drain echoes back
    /// (`SceneCharacterState::user_data`).
    pub create: Vec<CharacterCreate>,
    /// Handles to remove. A handle the scene does not hold is reported, not
    /// fatal: the frame's owner and the scene can disagree for one frame when
    /// a create was refused.
    pub remove: Vec<u32>,
    /// Position sets for live characters, by handle, applied after the creates
    /// and before the movements. An empty list is the ordinary frame.
    pub transforms: Vec<CharacterTransform>,
    /// The movement each live character reads on this heartbeat's step, by
    /// handle.
    pub movement: Vec<CharacterMovement>,
    /// Whether the worker captures the steps this heartbeat runs, one readout
    /// per character per step, for the per-step physics record (Q909's second
    /// FIX). The frame sets it from the region's own `[Startup] PhysicsStepLog`
    /// key, the same key that decides whether the record is written at all, so
    /// a region that writes no line pays no capture and a region that writes one
    /// gets a line per step and not one per heartbeat.
    ///
    /// It rides the work and not a setter of its own because the frame is the
    /// only reader of the record and the only owner of the region's ini, and
    /// because the work is already one post: a second channel for the same
    /// heartbeat would be a second thing to keep in step with it.
    pub record: bool,
}

/// One character operation the physics thread refused, and the id it names. A
/// refused [`CharacterWork::create`] carries the descriptor's local id, the one
/// id the frame can name a presence by. Every other entry carries the handle the
/// worker gave it, and a create's own pushed intent is one of them: the worker
/// pushes that as a [`CharacterOp::Movement`] only once the create has answered
/// with a handle to refuse. The frame logs one line per entry; the list is
/// bounded by the work it answers, which is bounded by the region's presence
/// count and, for a create, by `physics.scene-characters`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterRefusal {
    /// The id the operation named.
    pub id: u32,
    /// Which of the four it was.
    pub op: CharacterOp,
}

/// Which list a [`CharacterRefusal`] came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharacterOp {
    /// `CreateCharacter` refused the descriptor (`JoltPhysicsBackend.cs` 3037).
    Create,
    /// `RemoveCharacter` found no such handle (3760).
    Remove,
    /// `SetCharacterTransform` refused the position, the orientation or the
    /// handle (3795-3807).
    Transform,
    /// `SetCharacterMovement` refused the desired velocity or the handle (3954).
    Movement,
}

/// What one heartbeat's character work answered (Q153c).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterAnswer {
    /// The handles the creates made, as `(user_data, handle)` pairs in the
    /// order the frame asked. A create the scene refused is absent and named in
    /// [`Self::refused`].
    pub created: Vec<(u32, u32)>,
    /// The operations that were refused, in the order the work listed them.
    pub refused: Vec<CharacterRefusal>,
    /// The states the step produced, drained after the body drain and before
    /// the pose reply, which is where `JoltScene.ReportStep` runs it
    /// (`JoltScene.cs` 3203-3215 at Pin10, called from `Simulate` at 3300).
    /// Empty when the scene refused the drain.
    pub states: Vec<crate::SceneCharacterState>,
    /// How many backend steps this heartbeat ran (Q909's second FIX), the count
    /// `JoltScene.cs` 3148 marks the region as having stepped on and the number
    /// the record's `step=` now advances by. Zero when the answer carries no
    /// character job, which is also when the record writes nothing.
    pub steps_run: i32,
    /// The steps before this heartbeat's last one, in step order, each with
    /// every character's readout (Q909's second FIX). Empty unless
    /// [`CharacterWork::record`] asked for the capture, and empty for a
    /// one-step heartbeat, whose only step is [`Self::states`]. The pin leaves
    /// these out entirely — `SimulateSubsteps` hands `Span<CharacterState>.Empty`
    /// to every backend step but the last (`JoltScene.cs` 3288 at Pin10) — which
    /// is the gap this closes.
    pub step_records: Vec<crate::StepRecord>,
    /// The collision plane each avatar this heartbeat told now carries, as
    /// `(local_id, plane)` pairs sorted by local id (Q153e).
    ///
    /// This is [`crate::FrameOutput::planes`], and it rides the same post as the
    /// states because it comes from the same place in the pin:
    /// `DispatchContacts` runs inside `ReportStep` (`JoltScene.cs` 3219 at
    /// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and
    /// `ScenePresence.PhysicsCollisionUpdate` reads the set it built for one
    /// avatar (`ScenePresence.cs` 5718-5743 at Pin10, 5708-5733 at Pin9
    /// `41f18f983bb2bfc82e033fed410d361ba57d5aa4`), so the plane and the
    /// character state of one heartbeat are one answer and not two waits. An
    /// avatar the frame did not tell is absent and keeps the plane it had; an
    /// avatar the frame told with an empty set is present with
    /// [`crate::UNIT_W`].
    pub planes: Vec<(u32, [f32; 4])>,
}

/// The work a heartbeat carries and the channel its answer goes back on.
/// Private: the frame reaches it only through
/// [`Physics::frame_tick_held_characters`].
struct CharacterJob {
    work: CharacterWork,
    answer: Sender<CharacterAnswer>,
}

enum Job {
    Heartbeat {
        frame_seconds: f64,
        hold: Option<Hold>,
        /// The held list, drained before the step, and the reply. Empty for
        /// a heartbeat with nothing held.
        reply: HeldReply,
        /// `Some` when the frame's avatar owner put its characters on this
        /// heartbeat (Q153c). The thread applies the work before the step,
        /// drains the states after the body drain and before the pose reply,
        /// and answers on the channel — so a frame that owns characters waits
        /// on this one post and no other. `None` leaves the characters alone,
        /// and a heartbeat that does not ask for them costs nothing more.
        characters: Option<CharacterJob>,
    },
    Sample {
        reply: Sender<Result<Pose, Refusal>>,
    },
    ScriptRay {
        reply: Sender<Result<RayReply, Refusal>>,
    },
    /// One arrival landing ray, answered by the crate's landing cast (Q154):
    /// the start, the length and the hit count `MakeRootAgent` asks for.
    ArrivalRay {
        origin: [f32; 3],
        length: f32,
        count: u32,
        reply: Sender<Result<Vec<crate::LandingHit>, Refusal>>,
    },
    /// One rez placement ray, answered by the crate's rez cast (Q155): the
    /// start, the direction and the length `GetNewRezLocation` casts, and the
    /// hit count its `physcount` asks for.
    RezRay {
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
        reply: Sender<Result<Vec<crate::RezHit>, Refusal>>,
    },
    /// The four-argument `RaycastWorld`, the script's entry
    /// (`JoltScene.cs` 2274–2281), charged to `RayCastBudget.Script`.
    WorldScriptRay {
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
        reply: Sender<Result<crate::ray_casts::ScriptRayCast, Refusal>>,
    },
    /// The five-argument `RaycastWorld`, the filtered entry
    /// (`JoltScene.cs` 2283–2284), charged through `BudgetFor`.
    WorldFilteredRay {
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
        flags: u32,
        reply: Sender<Result<crate::ray_casts::WorldCast, Refusal>>,
    },
    /// `RaycastActor` (`JoltScene.cs` 2293–2337): a ray against one part only.
    ActorRay {
        local: u32,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
        flags: u32,
        reply: Sender<Result<crate::ray_casts::WorldCast, Refusal>>,
    },
    /// `SitAvatar` (`JoltScene.cs` 2345–2354): the untargeted sit ray against
    /// one part and the callback's answer (P3.25).
    SitRay {
        local: u32,
        camera: [f32; 3],
        offset: [f32; 3],
        av_offset: [f32; 3],
        reply: Sender<Result<crate::sit_ray::SitResponse, Refusal>>,
    },
    /// Both budgets' counters, as the capacity report reads them.
    RayBudgetReport {
        reply: Sender<Result<crate::ray_budget::RayBudgetReport, Refusal>>,
    },
    CreateBody {
        placed: Option<crate::body_flags::PlacedBody>,
        reply: Sender<Result<BodyReply, Refusal>>,
    },
    ReadPlaced {
        reply: Sender<Result<Vec<crate::body_flags::StepView>, Refusal>>,
    },
    PlacedGravity {
        index: usize,
        reply: Sender<Result<Option<f32>, Refusal>>,
    },
    /// The gravity factor a placed body carries, written as the pin's buoyancy or
    /// gravity modifier writes it (`JoltPrim.cs` 1813–1820, pushed at 891).
    PlacedGravitySet {
        index: usize,
        factor: f32,
        reply: Sender<Result<bool, Refusal>>,
    },
    /// A spin written on a placed body, marked as one a script wrote
    /// (`JoltPrim.cs` 1594–1604) so the rotation target gives it back at a
    /// let-go instead of ending it.
    PlacedAngular {
        index: usize,
        angular: [f32; 3],
        reply: Sender<Result<bool, Refusal>>,
    },
    ArmTarget {
        index: usize,
        settings: crate::target_body::TargetSettings,
        reply: Sender<Result<bool, Refusal>>,
    },
    CommandTarget {
        index: usize,
        command: crate::target_body::TargetCommand,
        reply: Sender<Result<bool, Refusal>>,
    },
    TargetFlags {
        index: usize,
        reply: Sender<Result<crate::target_body::TargetFlags, Refusal>>,
    },
    RemoveBody {
        reply: Sender<Result<BodyReply, Refusal>>,
    },
    Scene(Box<dyn FnOnce(&mut Engine) + Send>),
    Native {
        reply: Sender<Result<(), NativeError>>,
    },
    /// One closure on the physics thread. The drop scene uses it. The closure
    /// does not outlive the call.
    #[cfg(test)]
    Work {
        work: Box<dyn FnOnce() + Send>,
        done: Sender<()>,
    },
    /// Size, shape, rotation or a linked child, on the step owner.
    EditBody {
        index: usize,
        edit: BodyEdit,
        reply: Sender<Result<crate::body_flags::ResizeReply, Refusal>>,
    },
    /// Collision-shape count of one stored prim.
    ShapeCount {
        index: usize,
        reply: Sender<Result<Option<f32>, Refusal>>,
    },
}

/// A resize edit posted to the physics thread.
#[derive(Clone, Copy, Debug)]
pub enum BodyEdit {
    /// `JoltPrim.Size`. Full size, metres.
    Size([f32; 3]),
    /// `JoltPrim.Shape` for a uniform sphere at the current size.
    Sphere,
    /// Set the world position of a prim.
    Position([f32; 3]),
    /// Set the prim orientation, xyzw.
    Rotation([f32; 4]),
    /// Independent hold for a physical root.
    HoldStill(bool),
    /// `JoltPrim.IsPhysical` (`JoltPrim.cs` 1168–1221). The body is made again
    /// where the object is, carrying the velocity the actor has, and a series of
    /// plain sets survives it: the prim is kinematic again as soon as it is not
    /// physical (`JoltPrim.Kinematic.cs` 137–139, `JoltPrim.cs` 558).
    Physical(bool),
    /// One child of this root. The child has no body of its own.
    Link {
        /// World position, metres.
        position: [f32; 3],
        /// xyzw.
        rotation: [f32; 4],
        /// Full size, metres.
        size: [f32; 3],
    },
    /// Resize the `part`th child of this root.
    LinkedSize {
        /// Index among this root's children, in link order.
        part: usize,
        /// Full size, metres.
        size: [f32; 3],
    },
}

/// Test gate. The step signals `entered`, then waits until `release` or until
/// shutdown has sent `saw_stop` and received `proceed`.
struct Hold {
    entered: Sender<()>,
    release: Receiver<()>,
    saw_stop: Sender<()>,
    proceed: Receiver<()>,
}

#[cfg(test)]
struct Gates {
    entered: Receiver<()>,
    release: Sender<()>,
    saw_stop: Receiver<()>,
    proceed: Sender<()>,
}

#[cfg(test)]
fn hold_pair() -> (Hold, Gates) {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (saw_tx, saw_rx) = mpsc::channel();
    let (proceed_tx, proceed_rx) = mpsc::channel();
    (
        Hold {
            entered: entered_tx,
            release: release_rx,
            saw_stop: saw_tx,
            proceed: proceed_rx,
        },
        Gates {
            entered: entered_rx,
            release: release_tx,
            saw_stop: saw_rx,
            proceed: proceed_tx,
        },
    )
}

#[derive(Clone)]
struct Share {
    requests: SyncSender<Job>,
    /// One heartbeat waiting. The thread takes this before [`REQUEST_QUEUE`].
    heartbeats: SyncSender<Job>,
    /// Viewer camera rays. Not [`REQUEST_QUEUE`]. Depth [`CAMERA_RAY_BACKLOG`].
    camera: SyncSender<PendingRay>,
    camera_budget_ms: f64,
    /// `[Jolt] PhysicsSit` (`JoltConfig.cs`, parsed at `jolt_config.rs` 589),
    /// which `JoltScene.SitAvatar` gates its dispatch on (2481–2490 at Pin10).
    /// Read once at start and held here: the frame asks the handle, as it asks
    /// [`Physics::supports_camera_ray`], rather than re-parsing the ini.
    physics_sit: bool,
    wake: SyncSender<()>,
    stopping: Arc<AtomicBool>,
    heartbeat_seconds: f32,
    effective_rate: f32,
    /// The `[Jolt]` avatar knobs the frame's character leg reads (Q153c), taken
    /// from the load this worker already ran so the frame parses no ini twice
    /// and logs no warning twice.
    avatar_tuning: crate::AvatarTuning,
    /// The scene's box slots, which is what [`Physics::contact_event_batch_cap`]
    /// publishes and what `RegionScene::admit_contact_batch` measures a batch
    /// against (Q932 review FIX 2). Taken from the same load the scene is
    /// created with, so the frame's chunk bound and the worker's admission are
    /// one figure and not two.
    contact_batch_cap: usize,
}

struct Engine {
    scene: Option<RegionScene>,
    /// The loaded `[Jolt] Gravity` and `MaxBodies` the scene is created with.
    /// `None` when the loaded gravity is not finite; the scene is then refused.
    scene_settings: Option<SceneSettings>,
    /// The loaded `[Jolt]` vehicle settings (`JoltScene.VehicleSettings`,
    /// `JoltScene.cs` 406) and `[Jolt] VehicleGroundGravityFactor`
    /// (`JoltScene.cs` 85), which the scene is created with before its first
    /// vehicle (Q161).
    vehicle_settings: crate::vehicle_laws::VehicleSettings,
    vehicle_ground_gravity: f32,
    collision_steps: i32,
    accumulator: Option<SubstepAccumulator>,
    total_steps: i64,
    last_count: i32,
    ready: bool,
    effective_rate: f32,
    heartbeat_seconds: f32,
    stopping: Arc<AtomicBool>,
    camera_budget_ms: f64,
    /// `RayCastMaxHits`, `RayCastMaxTestedHits`, `RayCastSimulatorBudgetMs`
    /// and `RayCastBudgetMs` for the camera's, the arrival ray's and the two
    /// `RaycastWorld` entries' `CastAll`.
    ray_limits: CastLimits,
    /// The clock the ray-cast budgets read and charge on
    /// (`PhysicsBackendSettings.RayCastClock`, `JoltScene.cs` 2367–2370). The
    /// wall clock in production; a test drives its own so what the budgets admit,
    /// refuse and charge does not depend on the machine's load.
    clock: Arc<dyn crate::ray_budget::RayClock>,
    /// Both budgets' spent time and counters for this heartbeat
    /// (`JoltPhysicsBackend.RayCasts.cs` 183–187). `BeginRayCastBudget` starts
    /// them again at the top of every simulate (`JoltScene.cs` 2794).
    budgets: crate::ray_budget::RayBudgets,
    /// `JoltScene._collisions`, the [`crate::ActorSets`] the dispatch accumulates
    /// into and ends frames from (Q153e). One per worker and not per heartbeat:
    /// the pin's tracker holds `Current` and `Previous` across calls
    /// (`CollisionFrameTracker.cs` 22–36, with the swap of the two at 104–105;
    /// that file is identical at both pins), and an avatar with no contact this
    /// heartbeat and none last frame is in neither list, so it is not told and
    /// keeps the plane it had — which only a stateful tracker can answer.
    sets: crate::collision::ActorSets,
    /// Seconds of physics simulated since the worker started, which is what the
    /// dispatch reads as `now`. The pin's tracker reads `JoltScene.SimTime` for
    /// the 0.13 s repeat window (`CollisionFrameTracker.cs` 45, opened and
    /// stamped by `ShouldDeliverToPart` at 58–67); only the prim path opens that
    /// window, and since Q842b1 the prim path is the one that tells, so the
    /// accumulate is the frame's own `frame_seconds` and not a wall clock.
    simulate_time: f64,
    /// Where the dispatch's collidable deliveries go (Q842b1). One per worker,
    /// held beside `Self::sets` because both are the worker's own state across
    /// heartbeats: the deliveries are what `JoltScene.ReportStep` hands
    /// `SceneObjectPart.PhysicsCollision` synchronously at the pin
    /// (`JoltScene.cs` 3392 at Pin9), and this is the post that carries the same
    /// hand-off across Ferroan's two threads.
    collision_sink: SyncSender<crate::collision::Delivery>,
    /// The reports the dispatch has drained that no reader of
    /// [`Physics::scene_contacts`] has taken yet (Q842b1), in push order and
    /// bounded by `CONTACT_RING_CAP`, the ring's own cap and the bound that
    /// door documents. Appended to by [`hold_unread`] and emptied by a read,
    /// never replaced whole: a door that reads once after thirty heartbeats gets
    /// the thirty beats' reports, which is the contract the door states and the
    /// one the review of `99f3f6325e` found a whole-heartbeat replacement had
    /// broken. A worker whose frame never reads the door fills this and then
    /// refuses what is past the cap, counted as a `physics.contact-hold` drop —
    /// its own id, and not `physics.contacts`, because the two bounds lose a
    /// report for different reasons.
    last_reports: Vec<crate::SceneContactReport>,
    /// `JoltScene.TimeDilation`. Starts at 1. The first heartbeat does not
    /// sample, matching `NoteHeartbeatGap` when no earlier simulate exists.
    dilation: DilationWindow,
    last_simulate: Option<Instant>,
    owner: crate::body_flags::StepOwner,
    /// The drop scenario. Ordinary regions leave this false.
    stock: bool,
    /// Index of the drop box in the step owner. Cleared when that body is removed.
    stock_index: Option<usize>,
    /// Pose read after the latest backend step. Samples return this value.
    /// Cleared with the body, so a later occupant of the same index is not the box.
    stock_cache: Option<StockBox>,
    /// The drop box was placed and then removed. Later heartbeats do not place another.
    stock_gone: bool,
}

/// The data `PhysicsActor.SetInertiaData` receives: the counterpart of
/// `PhysicsInertiaData` (`PhysicsInertia.cs`) — the linkset's total mass, its
/// centre of mass relative to the root part, the diagonal moments of inertia
/// relative to the centre of mass and the principal axes, and the principal
/// axis rotation (or the upper triangle of the inertia tensor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertiaData {
    /// `TotalMass`.
    pub mass: f32,
    /// `CenterOfMass`, relative to the root part.
    pub center: [f32; 3],
    /// `Inertia`: Ixx, Iyy and Izz.
    pub inertia: [f32; 3],
    /// `InertiaRotation`: the principal axis rotation, XYZW.
    pub rotation: [f32; 4],
}

/// One region's physics thread.
///
/// Drop sets shutdown and detaches the thread. It does not join.
pub struct Physics {
    share: Share,
    /// The worker's end of the delivery post (Q842b1). The frame drains it with
    /// [`Physics::collision_deliveries`] and never waits on it.
    collisions: Receiver<crate::collision::Delivery>,
    thread: Option<JoinHandle<()>>,
}

/// A shareable handle on one running worker, for a test that has to use that
/// worker from two threads at once.
///
/// [`Physics`] is `Send` and not `Sync`, because it carries the delivery
/// receiver and an `mpsc::Receiver` is not shareable between threads. Every
/// post it makes goes through [`Share`] instead, and a `Share` is cloneable and
/// `Sync`, so this holds a clone and gives a second thread the request side
/// without the receiver. A post made on it posts to the same queue the frame's
/// own posts go to, counts against the same [`REQUEST_QUEUE`] and is refused by
/// the same refusal, and answers on the receiver the post returns.
///
/// Dropping one posts nothing and stops nothing: the worker is shut down through
/// the [`Physics`] that made it, and a handle outlives no more of the worker
/// than that handle does. Q932's refused-confirmation-read regression needs it,
/// and it needs it because of where the read is: `Physics::with_scene` posts a
/// job and then **blocks** on the answer, so the pass that runs a contact-event
/// batch and its confirmation read is a thread of its own from the moment it
/// posts, and the queue has to be filled while it waits. Without a shareable
/// handle the two threads each need a `&Physics`, and `&T: Send` wants
/// `T: Sync`.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone)]
pub struct PhysicsHandle(Share);

#[cfg(any(test, feature = "test-support"))]
impl PhysicsHandle {
    /// [`Physics::sit_ray_post`] on a shareable handle. A sit ray is the post to
    /// fill with: it is queued on [`REQUEST_QUEUE`] like any other, it answers
    /// on its own receiver, and a local the scene holds no body for is refused by
    /// the sit-ray arm and moves no body.
    pub fn sit_ray_post(
        &self,
        local: u32,
        camera: [f32; 3],
        offset: [f32; 3],
        av_offset: [f32; 3],
    ) -> Receiver<Result<crate::sit_ray::SitResponse, Refusal>> {
        self.0.sit_ray_post(local, camera, offset, av_offset)
    }
}

impl Physics {
    /// A shareable handle on this worker, as [`PhysicsHandle`] explains. The
    /// frame never takes one; the handle exists for a test that fills the
    /// request queue from a thread while a pass blocks inside [`Self::with_scene`].
    #[cfg(any(test, feature = "test-support"))]
    pub fn handle(&self) -> PhysicsHandle {
        PhysicsHandle(self.share.clone())
    }

    /// Starts the thread for the frame. The ini is `[Startup] physics = Jolt`
    /// and the heartbeat is the frame's own period, not a `FrameTime` key.
    /// An ordinary region does not place the stock drop box.
    pub fn for_frame(heartbeat_seconds: f32) -> Result<Self, SpawnError> {
        let config = Config::parse("[Startup]\nphysics = Jolt\n").map_err(|_| SpawnError)?;
        Self::start(&config, heartbeat_seconds)
    }

    /// The drop scenario. `[Jolt] PhysicsStepRate` is 0, so each heartbeat is
    /// one backend step of `heartbeat_seconds`. The 1 m box is placed on the
    /// worker before that step. [`Self::for_frame`] does not call this.
    pub fn for_stock_drop(heartbeat_seconds: f32) -> Result<Self, SpawnError> {
        let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n")
            .map_err(|_| SpawnError)?;
        Self::open(&config, heartbeat_seconds, true)
    }

    /// Starts the thread. `heartbeat_seconds` is passed to [`jolt_config::load`]
    /// and is not read from `[Startup] FrameTime`. The stock drop box is not
    /// placed.
    pub fn start(config: &Config, heartbeat_seconds: f32) -> Result<Self, SpawnError> {
        Self::open(config, heartbeat_seconds, false)
    }

    /// [`Self::start`] for the drop scenario on a caller-supplied ini.
    #[cfg(test)]
    fn start_stock(config: &Config, heartbeat_seconds: f32) -> Result<Self, SpawnError> {
        Self::open(config, heartbeat_seconds, true)
    }

    /// [`Self::start`] with a camera budget that never runs out: the limit
    /// is `i64::MAX` stopwatch ticks, so every queued camera ray is answered
    /// on the next heartbeat whatever the machine's load. A replay that
    /// queues several rays against moving bodies needs them all cast on the
    /// heartbeat the recording cast them on.
    #[cfg(test)]
    pub(crate) fn start_unbudgeted(
        config: &Config,
        heartbeat_seconds: f32,
    ) -> Result<Self, SpawnError> {
        let mut loaded = jolt_config::load(config, heartbeat_seconds);
        loaded.config.camera_ray_budget_ms = f32::MAX;
        Self::open_loaded(loaded, false, None)
    }

    fn open(config: &Config, heartbeat_seconds: f32, stock: bool) -> Result<Self, SpawnError> {
        Self::open_loaded(jolt_config::load(config, heartbeat_seconds), stock, None)
    }

    /// [`Self::start`] with the clock the ray-cast budgets read and charge on
    /// (`PhysicsBackendSettings.RayCastClock`, forwarded at `JoltScene.cs` 475 and
    /// set by the module at 2367–2370). [`SystemClock`] is the production clock;
    /// a test drives its own, so what the budgets admit, refuse and charge does
    /// not depend on the machine's load.
    pub fn start_with_clock(
        config: &Config,
        heartbeat_seconds: f32,
        clock: Arc<dyn crate::ray_budget::RayClock>,
    ) -> Result<Self, SpawnError> {
        Self::open_loaded(
            jolt_config::load(config, heartbeat_seconds),
            false,
            Some(clock),
        )
    }

    fn open_loaded(
        loaded: jolt_config::JoltLoad,
        stock: bool,
        clock: Option<Arc<dyn crate::ray_budget::RayClock>>,
    ) -> Result<Self, SpawnError> {
        let (requests_tx, requests_rx) = mpsc::sync_channel(REQUEST_QUEUE);
        let (heartbeats_tx, heartbeats_rx) = mpsc::sync_channel(1);
        let (camera_tx, camera_rx) = mpsc::sync_channel(CAMERA_RAY_BACKLOG);
        let (collision_tx, collision_rx) = mpsc::sync_channel(COLLISION_DELIVERIES);
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        let stopping = Arc::new(AtomicBool::new(false));
        let share = Share {
            requests: requests_tx,
            heartbeats: heartbeats_tx,
            camera: camera_tx,
            camera_budget_ms: f64::from(loaded.config.camera_ray_budget_ms),
            physics_sit: loaded.config.physics_sit,
            wake: wake_tx,
            stopping: Arc::clone(&stopping),
            heartbeat_seconds: loaded.heartbeat_seconds,
            effective_rate: loaded.effective_step_rate,
            avatar_tuning: loaded.config.avatar_tuning(),
            contact_batch_cap: SceneSettings::new(loaded.config.gravity, loaded.config.max_bodies)
                .map(|settings| settings.box_slots() as usize)
                // The reading `Engine::from_load` gives the scene's own
                // settings: a setting the worker will not build leaves it no
                // scene, and a handle with no scene refuses every call, so the
                // figure the frame chunks at never reaches an admission. Zero is
                // the direction that cannot over-send, and `sync_prim_bodies`
                // raises it to one.
                .unwrap_or(0),
        };

        let thread = std::thread::Builder::new()
            .name("ferroan-physics".to_owned())
            .spawn(move || {
                run(
                    Engine::from_load(&loaded, stopping, stock, clock, collision_tx),
                    heartbeats_rx,
                    requests_rx,
                    camera_rx,
                    wake_rx,
                )
            })
            .map_err(|_| SpawnError)?;
        Ok(Self {
            share,
            collisions: collision_rx,
            thread: Some(thread),
        })
    }

    /// Stop the worker thread and wait for it to leave, keeping this handle.
    ///
    /// Every call the handle makes afterwards is refused with
    /// [`Refusal::Stopped`], the answer a region that has stopped stepping gives
    /// and the one the frame's placement record reads as "the worker holds
    /// nothing I can vouch for" (`ferroan-scene`'s `sync_prim_bodies`).
    ///
    /// [`Drop`] stops the thread the same way and detaches, because a region's
    /// handle is dropped with the region and nobody is left to read an answer.
    /// This joins instead, so a caller that stops the worker and then posts
    /// gets the refusal from the closed channel and not from a race with the
    /// thread's exit: the thread drains what is already posted and leaves, and
    /// the join is what makes the refusal after it deterministic. Calling this
    /// twice, or after a drop has taken the handle, changes nothing.
    ///
    /// The frame loop does not call it. A region's handle is owned by the frame
    /// thread and lives and dies with it, so the worker reaches this state only
    /// by leaving on its own; the arms that read it are driven through this
    /// method rather than left undrivable.
    pub fn stop(&mut self) {
        self.share.stopping.store(true, Ordering::Release);
        self.share.poke();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    /// Park the worker inside one heartbeat so another caller can fill the
    /// request queue while it is held (Q932 review FIX).
    ///
    /// Test-only, behind this crate's `test-support` feature and on
    /// `ferroan_scripting::ScriptThread::hold_worker`'s shape: an ordinary
    /// library consumer reaches no way to park the thread. The worker answers on
    /// `entered` once it is inside the heartbeat — between the camera-ray drain
    /// and the step, the point a heartbeat's own `hold` has always parked it —
    /// and then waits on `release`, so the caller that holds it must send on
    /// `release` before the test ends: a worker left parked takes nothing off the
    /// request queue, and the only way out without a token is the shutdown one
    /// below.
    ///
    /// The parked heartbeat's own step answer is not kept. [`Physics::heartbeat`]
    /// blocks its caller to read that answer and this one does not, so a caller
    /// that parks the worker posts and carries on and the reply is dropped on the
    /// worker's side, which is what a heartbeat the thread took and never
    /// answered leaves too. The step still runs once the hold opens.
    ///
    /// A worker stopped while parked leaves the hold at once, and a dropped
    /// `release` sender does not wedge it. The shutdown handshake's far ends are
    /// not kept here — `saw_stop` has no reader and `proceed` no sender — so the
    /// branch the heartbeat takes for a stopping worker reads a disconnected
    /// channel and returns rather than waiting for a token no caller holds.
    ///
    /// # Errors
    /// [`Refusal::Stopped`] when the post does not reach the thread. The
    /// heartbeat path is one deep and a second heartbeat waits for the one
    /// already waiting, so this is not [`Refusal::Full`].
    #[cfg(any(test, feature = "test-support"))]
    pub fn hold_worker(&self, entered: Sender<()>, release: Receiver<()>) -> Result<(), Refusal> {
        let (saw_stop, no_reader) = mpsc::channel();
        drop(no_reader);
        let (no_sender, proceed) = mpsc::channel();
        drop(no_sender);
        let (reply, no_caller) = mpsc::channel();
        drop(no_caller);
        let job = Job::Heartbeat {
            frame_seconds: f64::from(self.share.heartbeat_seconds),
            hold: Some(Hold {
                entered,
                release,
                saw_stop,
                proceed,
            }),
            reply: HeldReply::new(Vec::new(), reply),
            characters: None,
        };
        match self.share.post_heartbeat(job) {
            Ok(()) => Ok(()),
            // The refused job comes back boxed and nothing was stored: an empty
            // held list has no work to reclaim, so the box is dropped.
            Err((refusal, _)) => Err(refusal),
        }
    }

    /// The heartbeat passed to [`jolt_config::load`].
    pub fn heartbeat_seconds(&self) -> f32 {
        self.share.heartbeat_seconds
    }

    /// [`JoltLoad::effective_step_rate`] for that heartbeat.
    pub fn effective_rate(&self) -> f32 {
        self.share.effective_rate
    }

    /// What the frame does on one tick: post the heartbeat on the path the
    /// thread serves first, and take the pose from that reply. The heartbeat
    /// does not use [`REQUEST_QUEUE`]. The sample is not sent first.
    pub fn frame_tick(&self, frame_seconds: f64) -> Result<Pose, Refusal> {
        self.frame_tick_held(frame_seconds, Vec::new())
            .map_err(|(refusal, _held)| refusal)
    }

    /// [`Self::frame_tick`] that drains `held` before the step.
    ///
    /// A post that does not reach the worker returns `held` so the caller
    /// can keep it. Once the worker has taken the heartbeat, the ray and
    /// body replies belong to that simulate.
    pub fn frame_tick_held(
        &self,
        frame_seconds: f64,
        held: Vec<HeldWork>,
    ) -> Result<Pose, (Refusal, Vec<HeldWork>)> {
        let step = self.share.heartbeat_held(frame_seconds, None, held, None)?;
        Ok(Pose {
            ready: true,
            last_count: step.count,
            total_steps: step.total_steps,
            time_dilation_bits: step.time_dilation_bits,
            stock_box: step.stock_box,
        })
    }

    /// [`Self::frame_tick_held`] with one frame's character work and the
    /// character drain on the same post (Q153c).
    ///
    /// The thread applies `work` before it steps, drains the characters after
    /// the body drain and before it answers the pose, which is the order
    /// `JoltScene.ReportStep` runs them in (`JoltScene.cs` 3203-3215, called
    /// from `Simulate` at 3300). The answer comes back on its own channel and
    /// is already sent by the time the pose reply arrives, so the caller makes
    /// the one wait it makes today and posts no second request —
    /// [`Self::add_scene_character`], [`Self::remove_scene_character`],
    /// [`Self::set_scene_character_transform`] and [`Self::set_scene_character_movement`] are
    /// each a blocking post, and one per avatar per frame would multiply what the frame thread
    /// waits on the worker; [`Self::scene_character_drain`] alone would double it.
    ///
    /// A post that does not reach the worker returns `held` and answers nothing,
    /// as [`Self::frame_tick_held`] does.
    pub fn frame_tick_held_characters(
        &self,
        frame_seconds: f64,
        held: Vec<HeldWork>,
        work: CharacterWork,
    ) -> Result<(Pose, CharacterAnswer), (Refusal, Vec<HeldWork>)> {
        let (tx, rx) = mpsc::channel();
        let step = self.share.heartbeat_held(
            frame_seconds,
            None,
            held,
            Some(CharacterJob { work, answer: tx }),
        )?;
        // The thread sends the answer before it answers the pose, so this read
        // is already satisfied and the frame does not wait on the worker twice.
        let characters = rx.recv().unwrap_or_default();
        Ok((
            Pose {
                ready: true,
                last_count: step.count,
                total_steps: step.total_steps,
                time_dilation_bits: step.time_dilation_bits,
                stock_box: step.stock_box,
            },
            characters,
        ))
    }

    /// The `[Jolt]` avatar knobs this worker loaded (Q153c): the four speed
    /// factors `DesiredVelocity` scales by and the jump speed the character
    /// descriptor carries. The frame's character owner reads them here rather
    /// than parsing the region's ini a second time, which would log the same
    /// warnings [`Self::start`] already logged.
    #[must_use]
    pub fn avatar_tuning(&self) -> crate::AvatarTuning {
        self.share.avatar_tuning
    }

    /// Appends the collidable deliveries the worker's heartbeats left for the
    /// frame (Q842b1, P4.20d2a) and answers how many it took.
    ///
    /// This never waits, on the post or on the worker. It is a `try_recv` loop
    /// over a channel the worker fills with `try_send` at
    /// `COLLISION_DELIVERIES` depth, so a frame that falls behind reads what is
    /// there and leaves the rest for its next tick, and a worker that has stopped
    /// answers nothing. The frame's one wait per heartbeat is the pose reply it
    /// already makes; this leg adds no second one, which is what lets the
    /// dispatch run on every heartbeat including the ones with no avatar in the
    /// region.
    ///
    /// The deliveries come in the order the dispatch produced them: the frame's
    /// own collidables first sorted by local id, then the empty updates
    /// `EndFrame` asked for, also sorted. Each one is a whole heartbeat's worth
    /// for that collidable, so a tick that falls behind loses nothing here and
    /// simply tells later — the door reads each delivery's own state, and the
    /// started and ended sets it keeps between deliveries are the door's, not the
    /// post's.
    pub fn collision_deliveries(&self, out: &mut Vec<crate::collision::Delivery>) -> usize {
        let mut drained = 0;
        while let Ok(delivery) = self.collisions.try_recv() {
            out.push(delivery);
            drained += 1;
        }
        drained
    }

    /// Post one heartbeat and wait for its step count.
    pub fn heartbeat(&self, frame_seconds: f64) -> Result<Step, Refusal> {
        self.share.heartbeat(frame_seconds, None)
    }

    /// Queue one viewer camera ray. The next heartbeat casts it against the
    /// region scene with the AllPrims filter. A full channel answers a miss at once.
    pub fn camera_ray(&self, ray: CameraRay) -> Receiver<CameraReply> {
        self.share.camera_ray(ray)
    }

    /// `SupportsRayCast`: `[Jolt] CameraRayBudgetMs > 0` (`JoltScene.cs` 2679).
    #[must_use]
    pub fn supports_camera_ray(&self) -> bool {
        crate::camera_ray::supports_ray(self.share.camera_budget_ms)
    }

    /// `[Jolt] PhysicsSit`, the gate `JoltScene.SitAvatar` reads before it
    /// dispatches (`JoltScene.cs` 2481–2490 at Pin10: `if (!_joltConfig.PhysicsSit)
    /// return 0;`). Absent is true, as [`crate::jolt_config::JoltConfig::default`]
    /// sets it. The frame reads it once per sit through [`Self::sit_ray_post`]'s
    /// caller rather than per heartbeat, so the handle holds the parsed value.
    #[must_use]
    pub fn physics_sit(&self) -> bool {
        self.share.physics_sit
    }

    /// Read the post-step pose.
    ///
    /// A sample posted while a step is running waits until that step finishes,
    /// as `TryGetBodyState` does under `_simLock`. Cached pose reads, the
    /// `JoltPrim.Position` equivalent, must not call this.
    pub fn sample(&self) -> Result<Pose, Refusal> {
        self.share.sample()
    }

    /// A script ray. The `llCastRay` cast is a later row, so this misses.
    pub fn script_ray(&self) -> Result<RayReply, Refusal> {
        self.share.script_ray()
    }

    /// The arrival landing ray (P3.16): `ScenePresence.MakeRootAgent`'s
    /// `RayCastFiltered` (`Scene.cs` 2488–2493) through
    /// `JoltScene.RaycastWorld`'s five-argument entry (`JoltScene.cs`
    /// 2283–2284) and `CastAll` (2415–2448). The direction is the fixed
    /// `(0, 0, -1)` `MakeRootAgent` casts, the filter is
    /// `ToQueryFilter(BackFaceCull | PrimsNonPhantomAgents)`, and `count` is
    /// what the caller passes (`PHYS_NUMBER_COLLISIONS` in production),
    /// clamped to `[Jolt] RayCastMaxHits`.
    ///
    /// The request goes on the P3.3 queue and is answered on the physics
    /// thread, as the C# cast takes `_simLock`. A cast the simulator's ray
    /// budget refuses or cuts short, and a worker with no region scene,
    /// answer no hits, as the five-argument entry gives those callers no
    /// hits. [`crate::arrival_landing`] turns the hits into a landing height.
    pub fn arrival_ray(
        &self,
        origin: [f32; 3],
        length: f32,
        count: u32,
    ) -> Result<Vec<crate::LandingHit>, Refusal> {
        self.share.arrival_ray(origin, length, count)
    }

    /// The rez placement ray (P3.16b): `Scene.GetNewRezLocation`'s
    /// `RayCastFiltered` (`Scene.cs` 2488–2493) through
    /// `JoltScene.RaycastWorld`'s five-argument entry (`JoltScene.cs`
    /// 2283–2284) and `CastAll` (2415–2448). The caller supplies the start,
    /// the unit direction and the length `GetNewRezLocation` computes
    /// (`Scene.cs` 2528–2533, one metre past the segment), `count` is its
    /// `physcount` (`REZ_HIT_COUNT` in production), clamped to
    /// `[Jolt] RayCastMaxHits`, and the filter is
    /// `ToQueryFilter(BackFaceCull | land | physical | nonphysical
    /// | LSLPhantom)` (`REZ_FILTER_BITS`), which includes the terrain layer.
    ///
    /// The request goes on the P3.3 queue and is answered on the physics
    /// thread, as the C# cast takes `_simLock`. A cast the simulator's ray
    /// budget refuses or cuts short, and a worker with no region scene, both
    /// answer no hits, as the five-argument entry gives those callers no
    /// hits. What the hits become is the caller's: the selection
    /// `GetNewRezLocation` does with them is `rez_placement` in this crate,
    /// and the terrain rule a miss keeps is P2.8a's `rez_position` in
    /// `ferroan-scene`.
    pub fn rez_ray(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
    ) -> Result<Vec<crate::RezHit>, Refusal> {
        self.share.rez_ray(origin, direction, length, count)
    }

    /// The four-argument `RaycastWorld` (P3.17b): the script's `llCastRay` entry,
    /// charged to `[Jolt] RayCastBudgetMs`. A cast the region had no time left
    /// for, or that ran out of it, answers
    /// [`ScriptRayCast::exceeded`](crate::ray_casts::ScriptRayCast) instead of
    /// hits, as the C# entry throws `RayCastTimeExceededException` and the script
    /// engine reports Second Life's `RCERR_CAST_TIME_EXCEEDED`
    /// (`JoltScene.cs` 2262–2264 and 2274–2281).
    pub fn raycast_world_script(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
    ) -> Result<crate::ray_casts::ScriptRayCast, Refusal> {
        self.share
            .world_script_ray(origin, direction, length, count)
    }

    /// The five-argument `RaycastWorld` (P3.17b): the filtered entry the
    /// simulator's rez placement, its landing ray and OpenSim's `llCastRay` use.
    /// It is charged through `BudgetFor`, so today every such cast goes to
    /// `[Jolt] RayCastSimulatorBudgetMs`, and a refused or cut-short cast answers
    /// no hits (`JoltScene.cs` 2266–2271 and 2283–2284).
    pub fn raycast_world_filtered(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
        flags: u32,
    ) -> Result<crate::ray_casts::WorldCast, Refusal> {
        self.share
            .world_filtered_ray(origin, direction, length, count, flags)
    }

    /// `RaycastActor` (P3.17b): a ray against one part only, as ubODE's is. The
    /// part's kind must be in `flags`, back faces count unless
    /// `FILTER_BACK_FACE_CULL` is set, and the depth is from the caller's start
    /// (`JoltScene.cs` 2286–2337). A part welded into its linkset is answered on
    /// its root's compound and keeps the hits on its own sub-shape alone, and
    /// the root on sub-shape 0 alone (P3.25; the recording is
    /// `fixtures/jolt-record/sit-ray.txt`).
    pub fn raycast_actor(
        &self,
        local: u32,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
        flags: u32,
    ) -> Result<crate::ray_casts::WorldCast, Refusal> {
        self.share
            .actor_ray(local, origin, direction, length, count, flags)
    }

    /// `SitAvatar` (P3.25): where an avatar sits on a part with no sit target —
    /// the untargeted actor ray and the callback's statuses, run through the
    /// queue as the pin runs it off the caller's thread
    /// (`JoltScene.cs` 2345–2354, `JoltSitAvatar.cs` 68–348). `local` is the
    /// part's local id and 0 for no actor; `camera` the avatar's camera
    /// position; `offset` the clicked point relative to the part's position;
    /// `av_offset` the avatar's sit offset, core's `(0.35, 0, 0.65)`
    /// (`ScenePresence.cs` 3695 at Pin10). The answer is what
    /// `PhysicsSitResponse` receives: the status, the part's id, and the seat
    /// offset and orientation relative to the part. The `[Jolt] PhysicsSit`
    /// gate is the caller's to read, through [`Self::physics_sit`] (Q199a), and
    /// core's own seating is the scene's: this call blocks its caller until the
    /// worker answers, which is what [`Self::sit_ray_post`] does not do.
    pub fn sit_ray(
        &self,
        local: u32,
        camera: [f32; 3],
        offset: [f32; 3],
        av_offset: [f32; 3],
    ) -> Result<crate::sit_ray::SitResponse, Refusal> {
        self.share.sit_ray(local, camera, offset, av_offset)
    }

    /// `JoltScene.SitAvatar`'s dispatch as the pin runs it (2481–2490 at Pin10):
    /// `Util.FireAndForget(delegate { new JoltSitAvatar(this).Sit(...); });
    /// return 1;` — the sit ray goes to the worker and the caller is answered at
    /// once. This is [`Self::sit_ray`]'s queue post without the wait: it returns
    /// the receiver the worker answers on, and the frame's completion pass reads
    /// it on a later tick (Q199a, P3.79a).
    ///
    /// A post that does not reach the worker answers on the receiver at once
    /// with its own [`Refusal`], so the caller never waits and never holds a
    /// record whose answer cannot come: a full [`REQUEST_QUEUE`] reports through
    /// `physics.request-queue` inside [`Self::try_post`] and answers
    /// [`Refusal::Full`], and a stopped worker answers [`Refusal::Stopped`].
    /// The gate is the caller's, through [`Self::physics_sit`].
    pub fn sit_ray_post(
        &self,
        local: u32,
        camera: [f32; 3],
        offset: [f32; 3],
        av_offset: [f32; 3],
    ) -> Receiver<Result<crate::sit_ray::SitResponse, Refusal>> {
        self.share.sit_ray_post(local, camera, offset, av_offset)
    }

    /// Both ray-cast budgets' counters, as `GetCapacityStats`' ray fields answer
    /// them: the casts made, refused and cut short on each, their time, and the
    /// most one heartbeat spent on both together.
    pub fn ray_budget_report(&self) -> Result<crate::ray_budget::RayBudgetReport, Refusal> {
        self.share.ray_budget_report()
    }

    /// Body create with no descriptor. Nothing is stored.
    pub fn create_body(&self) -> Result<BodyReply, Refusal> {
        self.share.body(true)
    }

    /// Store one placed body on the step owner. The next heartbeat steps it.
    pub fn create_placed(
        &self,
        placed: crate::body_flags::PlacedBody,
    ) -> Result<BodyReply, Refusal> {
        self.share.create_placed(placed)
    }

    /// Views of the bodies [`Self::create_placed`] stored, in insert order.
    pub fn placed_views(&self) -> Result<Vec<crate::body_flags::StepView>, Refusal> {
        self.share.placed_views()
    }

    /// Gravity factor of one stored body.
    pub fn placed_gravity(&self, index: usize) -> Result<Option<f32>, Refusal> {
        self.share
            .call(move |reply| Job::PlacedGravity { index, reply })
    }

    /// Write the gravity factor one stored body carries, as the pin writes it from
    /// buoyancy and the gravity modifier (`JoltPrim.cs` 891, 1813–1820). A missing
    /// body returns false; a factor that is not finite also reports
    /// `physics.prim-finite` and writes nothing.
    pub fn set_placed_gravity(&self, index: usize, factor: f32) -> Result<bool, Refusal> {
        if !factor.is_finite() {
            // One script-settable float, guarded by the pin at `JoltPrim.cs` 1441.
            // The refusal reports `physics.prim-finite` as the row names
            // (`docs/LIMITS.md`), on the script route this value arrives on.
            crate::target_body::report_refused(1, 1);
            return Ok(false);
        }
        self.share.call(move |reply| Job::PlacedGravitySet {
            index,
            factor,
            reply,
        })
    }

    /// Write a spin on one stored body the way a script's `RotationalVelocity`
    /// does (`JoltPrim.cs` 1594–1604): the rotation target takes such a spin as
    /// the speed it starts from, and gives it back when it is let go. A missing
    /// body returns false; a component that is not finite also reports
    /// `physics.prim-finite` and writes nothing.
    pub fn set_placed_angular(&self, index: usize, angular: [f32; 3]) -> Result<bool, Refusal> {
        let failed = crate::native::unusable_floats(&angular, false);
        if failed > 0 {
            // Three floats, guarded by the pin at `JoltPrim.cs` 1599.
            crate::target_body::report_refused(3, failed);
            return Ok(false);
        }
        self.share.call(move |reply| Job::PlacedAngular {
            index,
            angular,
            reply,
        })
    }

    /// Attach the move, hover and grab controller to one stored body.
    ///
    /// A missing body or non-finite setting returns false. A refused request
    /// leaves any existing controller attached.
    pub fn arm_target(
        &self,
        index: usize,
        settings: crate::target_body::TargetSettings,
    ) -> Result<bool, Refusal> {
        self.share.call(move |reply| Job::ArmTarget {
            index,
            settings,
            reply,
        })
    }

    /// Store one script request on the controller for `index`.
    ///
    /// False means that body has no controller, or the request was not finite.
    /// A spin grab also writes that angular velocity on the same body.
    pub fn command_target(
        &self,
        index: usize,
        command: crate::target_body::TargetCommand,
    ) -> Result<bool, Refusal> {
        self.share.call(move |reply| Job::CommandTarget {
            index,
            command,
            reply,
        })
    }

    /// The controller's plan for `index` after the last heartbeat.
    pub fn target_flags(&self, index: usize) -> Result<crate::target_body::TargetFlags, Refusal> {
        self.share
            .call(move |reply| Job::TargetFlags { index, reply })
    }

    /// Runs a size, shape or link edit on the physics thread.
    pub fn edit_body(
        &self,
        index: usize,
        edit: BodyEdit,
    ) -> Result<crate::body_flags::ResizeReply, Refusal> {
        self.share.edit_body(index, edit)
    }

    /// Shapes a stored prim adds. A box or a sphere is 1.
    pub fn shape_count(&self, index: usize) -> Result<Option<f32>, Refusal> {
        self.share.shape_count(index)
    }

    /// Drop the most recently stored body and free its slot.
    pub fn remove_body(&self) -> Result<BodyReply, Refusal> {
        self.share.body(false)
    }

    /// Install the row-major terrain samples for one 256 m region on the owner
    /// thread. A second call swaps the held field live: the previous terrain body
    /// is removed and its shape handle released once the new body holds the new
    /// shape, as Pin9's `SetTerrain` does when the terrain module re-fires on a
    /// tainted edit (`JoltScene.cs` 3552-3615).
    pub fn set_scene_terrain(&self, heights: &[f32]) -> Result<(), NativeError> {
        let cells = crate::native::REGION_METRES.pow(2);
        if heights.len() != cells {
            ferroan_diag::refuse(
                ferroan_diag::PHYSICS_SCENE_HEIGHTS,
                Kind::Hard,
                cells as u64,
                heights.len() as u64,
                "physics.scene",
            );
            return Err(NativeError::Bounds);
        }
        if !heights.iter().all(|height| height.is_finite()) {
            return Err(NativeError::Bounds);
        }
        let heights = heights.to_vec();
        self.with_scene(move |scene| scene.set_height_map(&heights))
    }

    /// The region water plane in metres for the same scene, as `SetWaterLevel`
    /// (`JoltScene.cs` 3691-3695) pushes it to the backend's `SetWaterHeight`
    /// (`JoltPhysicsBackend.cs` 4604-4609). A non-finite height is refused and
    /// the stored height stays.
    pub fn set_scene_water(&self, height: f32) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_water_height(height))
    }

    /// The water plane height in metres the worker's scene stores: the backend's
    /// `_waterHeight`, kept for buoyancy and queries.
    pub fn scene_water_height(&self) -> Result<f32, NativeError> {
        self.with_scene(|scene| Ok(scene.water_height()))
    }

    /// The bilinear terrain height at region XY from the field the worker's
    /// scene retained when it cooked the heightfield, as `TerrainHeightAt`
    /// (`JoltScene.cs` 195-210) reads it. A scene with no field reads 0.
    pub fn scene_terrain_height_at(&self, x: f32, y: f32) -> Result<f32, NativeError> {
        self.with_scene(move |scene| Ok(scene.terrain_height_at(x, y)))
    }

    /// `JoltPrim.VehicleType` (`JoltPrim.cs` 2303-2332): the script's vehicle
    /// type on a placed prim. A type that leaves the controller active registers
    /// the prim with the per-frame drive and builds its controller; one that
    /// leaves it inactive unwinds the registration and destroys the controller
    /// with it (2324-2331), as the C# does. `false` for a local the scene does
    /// not hold as a placed prim.
    pub fn scene_vehicle_type(&self, local: u32, code: i32) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_prim_vehicle_type(local, code)))
    }

    /// `JoltPrim.VehicleFloatParam` (2335-2340): a script's float vehicle
    /// setting. A non-finite value is ignored and the stored one stays, as the
    /// C# ignores it (`VehicleController.process_float_param`). The body wakes,
    /// so a sleeping controller steps with it (2740-2744).
    pub fn scene_vehicle_float(
        &self,
        local: u32,
        code: i32,
        value: f32,
    ) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_prim_vehicle_float(local, code, value)))
    }

    /// `JoltPrim.VehicleVectorParam` (2342-2347): a script's vector vehicle
    /// setting, which is how a motor direction is set. A non-finite component is
    /// ignored and the stored one stays.
    pub fn scene_vehicle_vector(
        &self,
        local: u32,
        code: i32,
        value: [f32; 3],
    ) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_prim_vehicle_vector(local, code, value)))
    }

    /// `JoltPrim.VehicleRotationParam` (2349-2354): a script's rotation vehicle
    /// setting, the motor's reference frame.
    pub fn scene_vehicle_rotation(
        &self,
        local: u32,
        code: i32,
        value: [f32; 4],
    ) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_prim_vehicle_rotation(local, code, value)))
    }

    /// `JoltPrim.VehicleFlags` (2356-2361): `llSetVehicleFlags`, with `remove`
    /// telling the set and the remove apart.
    pub fn scene_vehicle_flags(
        &self,
        local: u32,
        script: i32,
        remove: bool,
    ) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_prim_vehicle_flags(local, script, remove)))
    }

    /// A mouse drag of a vehicle (core's `SteerGrab`, `JoltPrim.Grabbed`
    /// 1833-1843). Under InWorldz the drag's target runs in place of the
    /// controller, so nothing steps while the drag is on (2586); under Second
    /// Life it does not suppress it. A prim that is not a vehicle keeps nothing.
    pub fn scene_vehicle_grabbed(&self, local: u32, grabbed: bool) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_vehicle_grabbed(local, grabbed);
            Ok(())
        })
    }

    /// Whether a prim is kept still, for a build-tool selection or a hold for
    /// riders (`JoltPrim.Selected`, 1874-1881). A vehicle kept still does not
    /// step at all (2581).
    pub fn scene_vehicle_selected(&self, local: u32, selected: bool) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_vehicle_selected(local, selected);
            Ok(())
        })
    }

    /// `JoltScene.VehicleClock`'s reading for this scene's controllers, in ticks
    /// (1e7 to the second): what a controller's motor reset clock reads
    /// (`vehicle_step.rs`'s `VehicleController::check_reset_motors`, which
    /// releases the motors after a gap of over a second, `VehicleController.cs`
    /// 1644). The harness sets it before every heartbeat
    /// (`Harness.cs` 1872, 1913-1917) so it can step faster than real time. A
    /// region leaves the pin's field null and the pin's controllers read the
    /// wall clock (`JoltScene.cs` 165-167, 186); nothing in a Ferroan region
    /// calls this yet — the frame loop is the production feed once it is wired
    /// — so until then a region's controllers read this stored clock, frozen
    /// where the scene started it, and not the wall clock the pin's would read:
    /// the behaviour gap `docs/found/Q161.md` records, with the probe that
    /// proved it. A controller made before the call reads what it holds.
    pub fn set_scene_vehicle_clock(&self, ticks: i64) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_vehicle_ticks(ticks);
            Ok(())
        })
    }

    /// What one vehicle's last Update left: the drive's record and the state of
    /// its step force provider. `None` for a local the scene does not host as a
    /// vehicle. This is the subject of the `vehiclestatus` diagnostic
    /// (`JoltScene.VehicleStatus`, 854-866) and of the vehicle channel's tests.
    /// The read drains the provider's collision-step count.
    pub fn scene_vehicle_status(
        &self,
        local: u32,
    ) -> Result<Option<crate::VehicleStatus>, NativeError> {
        self.with_scene(move |scene| Ok(scene.vehicle_status(local)))
    }

    /// Test-only: the vehicle settings and the ground-gravity fudge this
    /// worker's region scene carries, the two `JoltScene.Initialise` reads off
    /// the region (`JoltScene.cs` 406). They come from the loaded `[Jolt]`
    /// section through [`Engine::from_load`], and the scene is made lazily by
    /// [`Self::with_scene`], the only production caller of
    /// `RegionScene::with_vehicle_settings`. Making the scene is part of the
    /// read, as every other scene call does it.
    #[cfg(test)]
    pub fn scene_vehicle_settings(
        &self,
    ) -> Result<(crate::vehicle_laws::VehicleSettings, f32), NativeError> {
        self.with_scene(|scene| Ok(scene.vehicle_settings()))
    }

    /// Add a wood box to the same native scene that the frame heartbeat advances.
    pub fn add_scene_box(
        &self,
        half: [f32; 3],
        position: [f32; 3],
        dynamic: bool,
        gravity_factor: f32,
    ) -> Result<usize, NativeError> {
        self.with_scene(move |scene| scene.add_wood_box(half, position, dynamic, gravity_factor))
    }

    /// Add a character controller (an avatar) to the same native scene, and
    /// return its handle. `CreateCharacter`
    /// (`JoltPhysicsBackend.cs` 3024); a non-finite position or an unusable
    /// orientation is refused. A character past 256 live characters is
    /// refused before any allocation and reported as
    /// `physics.scene-characters`; removal frees the slot.
    ///
    /// The entry starts at the actor number zero holds, which is the number a
    /// character built by hand carries. The frame's arrival knows the number
    /// before the entry exists and takes
    /// [`Self::add_scene_character_at`].
    pub fn add_scene_character(&self, desc: crate::MarkerDesc) -> Result<u32, NativeError> {
        self.with_scene(move |scene| scene.add_character(&desc))
    }

    /// [`Self::add_scene_character`] with the actor number the new entry starts
    /// at, which is the number the frame stamps the seat it builds with
    /// (`CharacterMovement::generation`).
    ///
    /// The pin needs no such argument because one character belongs to one
    /// actor: the jump latch lives on the `JoltCharacter` (`JoltCharacter.cs`
    /// 56) and `RemoveFromPhysicalScene` (`ScenePresence.cs` 1821-1836) takes it
    /// with the object. Ferroan's seat outlives its presence, so the worker's
    /// entry carries the number too, and it is handed over with the create and
    /// not with the create's own push: a push the worker refuses would otherwise
    /// leave the entry at zero below a seat already stamped with the actor's
    /// number, and an old number's jump would be admitted for a handle no
    /// movement had reached yet (Q981, the independent review's one point).
    pub fn add_scene_character_at(
        &self,
        desc: crate::MarkerDesc,
        generation: u64,
    ) -> Result<u32, NativeError> {
        self.with_scene(move |scene| scene.add_character_at(&desc, generation))
    }

    /// `SetCharacterMovement` (3954): the intent the character's next step
    /// reads. C# drops a non-finite desired velocity; the thread API refuses
    /// it.
    ///
    /// This is the pin's own direct write and carries no actor generation
    /// (`CharacterMovement::generation`): the caller holds the seat, posts it
    /// and waits on the answer, so nothing can have replaced the actor between
    /// the call and the worker's apply. [`CharacterWork::movement`] is the other
    /// door and the one that carries the number.
    pub fn set_scene_character_movement(
        &self,
        handle: u32,
        desired: [f32; 3],
        jump: bool,
        flying: bool,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_character_movement(handle, desired, jump, flying, None)
        })
    }

    /// `SetCharacterBuoyancy` (4428): the attachment's buoyancy on the
    /// wearer, which `StepCharacter` scales gravity by
    /// (`Gravity.Z * (1 - buoyancy)`, 4118). C# counts a non-finite value and
    /// leaves the stored one; the thread API refuses it and leaves the scene
    /// unchanged.
    pub fn set_scene_character_buoyancy(
        &self,
        handle: u32,
        buoyancy: f32,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_buoyancy(handle, buoyancy))
    }

    /// `SetCharacterMass` (`JoltPhysicsBackend.cs` 3904-3912): the record's
    /// own mass, which `StepCharacter` hands the controller at its next step
    /// (4260-4262) and which a strike meets an object with. C# counts a
    /// non-finite or a non-positive mass and leaves the stored one; the thread
    /// API refuses it and leaves the scene unchanged. A handle the scene does
    /// not hold answers `Body`.
    pub fn set_scene_character_mass(&self, handle: u32, mass: f32) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_mass(handle, mass))
    }

    /// `SetCharacterShape` (`JoltPhysicsBackend.cs` 3867-3902): the avatar's
    /// new capsule, on its live controller and on its query marker. The
    /// controller's swap runs at the pin's `float.MaxValue` penetration depth,
    /// so it touches no allocator; the old shape pair leaves, the marker keeps
    /// its body id and takes the new shape, and a radius that moved rebuilds
    /// the controller over the new supporting plane (3893-3894). C# counts a
    /// non-finite half-height or radius and leaves the character alone; the
    /// thread API refuses it and leaves the scene unchanged. A refused swap
    /// answers `Ok` as the pin's `void` does, keeping the old shape.
    pub fn set_scene_character_shape(
        &self,
        handle: u32,
        half_height: f32,
        radius: f32,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_shape(handle, half_height, radius))
    }

    /// `SetCharacterTransform` (`JoltPhysicsBackend.cs` 3795-3807): the
    /// position set, which the actor's `Position` setter
    /// (`JoltCharacter.cs` 281-293 — the teleport or direct set ScenePresence
    /// writes) forwards while the character is valid. The controller takes the
    /// position and the rotation and is marked `Placed`, so the next step
    /// reads the placed set-out; the velocity is carried, not cleared — the
    /// un-bury that clears it is [`Self::reground_scene_character`]. C# counts
    /// a non-finite position or an unusable orientation and leaves the
    /// character alone; the thread API refuses it and leaves the scene
    /// unchanged. A handle the scene does not hold answers `Body`.
    pub fn set_scene_character_transform(
        &self,
        handle: u32,
        position: [f32; 3],
        orientation: [f32; 4],
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_transform(handle, position, orientation))
    }

    /// `ReGroundCharacter` (`JoltPhysicsBackend.cs` 3819-3839): snap the
    /// capsule to `position` and clear what the step carries — the
    /// controller's velocity and the record's moved velocity — so a
    /// just-lifted avatar does not bring its accumulated fall speed into the
    /// next step. The actor's `ReGround` law (`character.rs`) zeroes its own
    /// two velocity fields and forwards here while the character is valid;
    /// the scene's post-terrain-edit pass reaches the same call. C# counts a
    /// non-finite position and leaves the character alone; the thread API
    /// refuses it and leaves the scene unchanged. A handle the scene does not
    /// hold answers `Body`.
    pub fn reground_scene_character(
        &self,
        handle: u32,
        position: [f32; 3],
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.re_ground_character(handle, position))
    }

    /// The drain's character readout (`BuildCharacterState`, 4079) in step
    /// order after any preceding heartbeat.
    pub fn scene_character_states(&self) -> Result<Vec<crate::SceneCharacterState>, NativeError> {
        self.with_scene(|scene| scene.character_states())
    }

    /// The actor's per-frame drain, position half (`JoltCharacter.cs`
    /// 183-212): the state readout with `KeepInRegion` (221-234) applied to it
    /// and a clamped pose written back through the controller. An avatar allowed
    /// outside the region is not clamped. Ferroan ports no actor object, so this
    /// is the pass a host runs once per frame, after the heartbeat and before it
    /// reads the state.
    ///
    /// A frame's own drain is [`Self::frame_tick_held_characters`], which
    /// carries this pass on the heartbeat post so the frame thread waits once
    /// (Q153c). This door is the same pass posted as its own request: a
    /// blocking round trip, and the one a caller that is not the frame thread
    /// uses. Every caller of this and of `scene_character_states` inside this
    /// crate is inside `mod tests` in `crates/ferroan-physics/src/native.rs`,
    /// and the one caller outside it is Q468's push replay, which reads a
    /// state from a test in `crates/ferroan-scene` to measure a delivered
    /// push; the scene side is `crates/ferroan-scene/src/frame/character.rs`,
    /// which puts a walking avatar on a Jolt character only when the region's
    /// ini says `[Startup] physics = Jolt` and leaves every other region on
    /// the walking stand-in (D38, removed by P3.76).
    pub fn scene_character_drain(&self) -> Result<Vec<crate::SceneCharacterState>, NativeError> {
        self.with_scene(|scene| scene.drain_characters())
    }

    /// `SetCharacterCarry` (3989-3997): the velocity an avatar arrived with,
    /// which `StepCharacter` fades to its controls' intent (4213-4214 on the
    /// ground, 4153-4159 in flight). `JoltCharacter.SetMomentum`
    /// (`JoltCharacter.cs` 378-382) is the pin's one caller. A non-finite
    /// velocity is counted and refused, as the pin's non-finite guard counts
    /// it; the stored carry stays.
    ///
    /// Q511b (P4.G14.1b) gave this its first caller: the frame's local-teleport
    /// arm, which writes the call's clamped velocity to a placed character's
    /// carry as the pin's `PhysicsActor?.SetMomentum` (1995) does. Q153c (P3.15c)
    /// left it without one when it wired the character to the production frame,
    /// because the pin's caller is the actor's `SetMomentum`, which Ferroan had
    /// not ported, and Ferroan's own arrival zeroes the pose's velocity
    /// (`arrive_at_rest`) before its owner creates the character, so an arrival
    /// carries no momentum to set.
    pub fn set_scene_character_carry(
        &self,
        handle: u32,
        velocity: [f32; 3],
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_carry(handle, velocity))
    }

    /// `AddCharacterImpulse` (3968-3987): a push as a velocity change, spent
    /// against the avatar's push allowance and folded into its next step by
    /// `ApplyPushes` (4031). `JoltCharacter.AddForce` (`JoltCharacter.cs`
    /// 477-482) is the pin's caller, dividing the force by the avatar's mass
    /// first; [`Self::add_scene_character_force`] is that division on this
    /// side. A non-finite change is counted and refused; a zero-length one and
    /// no allowance left are no-ops, as they are there.
    pub fn add_scene_character_impulse(
        &self,
        handle: u32,
        velocity_change: [f32; 3],
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.add_character_impulse(handle, velocity_change))
    }

    /// `JoltCharacter.SetConstantForce` (`JoltCharacter.cs` 494-500) over
    /// `SetCharacterConstantForce` (`JoltPhysicsBackend.cs` 4442-4448 at Pin10,
    /// 4453-4459 at Pin9): the force an attachment's
    /// `llSetForce` left on its wearer, in newtons, and the flag saying whether
    /// the script gave it in the avatar's own axes. `StepCharacter` reads the
    /// derived acceleration each step and adds its vertical part to gravity
    /// while walking or in the air (4130-4135 at Pin9, 4119-4124 at Pin10),
    /// carrying its velocity as a push's is. A non-finite force is counted and
    /// refused as the pin's non-finite guard counts it (496 at the actor on
    /// Pin10, 4455 at the backend on Pin9); the stored pair stays.
    ///
    /// The seam carries the pair and not the acceleration, which is what the pin
    /// carries: the actor keeps `_constantForce` and `_constantForceLocal`
    /// (487-488), turns a local one by the cached facing and divides by the mass
    /// on every push (502-508), and re-pushes when the facing changes (335-336).
    /// Q464 (P4.G8.1) gave it that shape; Q174 (P3.26) left it taking an
    /// already-turned acceleration with nowhere to keep the flag, which is the
    /// divergence [docs/found/Q464.md](../../../../docs/found/Q464.md) records.
    ///
    /// Ferroan has no caller yet, and the reason is not the script layer: the
    /// pin reaches this from `World.GetScenePresence(ParentGroup.AttachedAvatar)`
    /// (`LSLSystemAPI.cs` 2272), and Ferroan's group side carries no
    /// `AttachedAvatar` (Q571a), so a worn item's force has no wearer to hand it
    /// to. `llSetForce`'s attachment arm answers the pin's null-presence path
    /// until that routing exists; the seam and the pair it keeps are what is
    /// ready for it.
    pub fn set_scene_character_constant_force(
        &self,
        handle: u32,
        force: [f32; 3],
        local: bool,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_constant_force(handle, force, local))
    }

    /// `SetCharacterHover` (4436-4451): where a worn attachment's hover holds
    /// the capsule centre, as the height and base the pin's `HoverAt` delegate
    /// closes over, and the spring's timescale. A closure cannot cross the thread
    /// seam, so the delegate is kept as a [`HoverRequest`] and the height is
    /// computed from the terrain, the water and the avatar's stand half each
    /// step. A non-finite tau is counted and refused; on a hover and no-hover
    /// transition the spring's carry and rise are cleared, as they are there.
    ///
    /// Ferroan has no caller yet: the pin's caller is `JoltCharacter.PushHover`
    /// (`JoltCharacter.cs` 556-562), reached from an attachment's
    /// `llSetHoverHeight` and the hover properties, which Ferroan's script layer
    /// (Phase 4) has not ported. Q174 (P3.26) wires the backend and leaves this
    /// seam for that caller.
    pub fn set_scene_character_hover(
        &self,
        handle: u32,
        request: Option<HoverRequest>,
        tau: f32,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_hover(handle, request, tau))
    }

    /// `AddForce` (`JoltCharacter.cs` 477-482): a push as a force —
    /// `llPushObject` on this avatar, or an attachment's `llApplyImpulse` on
    /// its wearer (`ScenePresence.PushForce`, `ScenePresence.cs`
    /// 6298-6301) — divided by the avatar's mass before it reaches
    /// [`Self::add_scene_character_impulse`], as the pin does. The
    /// `pushforce` parameter is ignored in the pin's body and here; Second
    /// Life ignores the angular part on an avatar and its attachments, so the
    /// pin's inert `AddAngularForce` (483) has no counterpart. A non-finite
    /// force is counted and refused, as the pin's `NonFiniteGuard` (479)
    /// counts it; a zero or negative mass, which the descriptor may carry, is
    /// a no-op as the pin's `_mass > 0f` (480) leaves it; an unknown handle is
    /// a no-op as its `_character.IsValid` arm is.
    ///
    /// Q468 (P4.G8.5) is the caller: the frame's `llPushObject` handler
    /// (`crates/ferroan-scene/src/frame/scene_push.rs`) reaches an avatar's
    /// handle through the scene's character seat map, `Scene::characters`, which
    /// Q153c (P3.15c) writes for a walking avatar under `[Startup] physics =
    /// Jolt` and which a seated or non-stepping presence leaves empty. The
    /// handler reads the placed seat as the pin's `PhysicsActor` and refuses a
    /// presence with none, as the pin refuses a null actor at `LSLSystemAPI.cs`
    /// 6605, so a region the stand-in owns pushes nothing.
    pub fn add_scene_character_force(
        &self,
        handle: u32,
        force: [f32; 3],
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.add_character_force(handle, force))
    }

    /// `SetCharacterWantsContactEvents` (3810-3818): the avatar's half of the
    /// Persist gate. Q814 (P3.14c2) lands its reader,
    /// `PushCharacterBodyContact` (3195-3216), which forwards a `Persist` only
    /// if the avatar or the touched body wants events; the flag lives on the
    /// character's contact slot — the boxed block the character listener's user
    /// data carries, which is why a callback can read it — and this is its
    /// writer.
    pub fn set_scene_character_wants_contact_events(
        &self,
        handle: u32,
        wants: bool,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_wants_contact_events(handle, wants))
    }

    /// `JoltCharacter.AllowOutsideRegion` (`JoltCharacter.cs` 97): an avatar
    /// allowed outside the region is not clamped by the drain. An ordinary
    /// avatar stays `0.01` m inside it.
    ///
    /// Ferroan has no writer yet, so every character carries the flag's default
    /// `false` — the pin's own constructor default, `allowOutsideRegion = false`
    /// (`JoltCharacter.cs` 94) — and the drain clamps it. Q153c (P3.15c) wired
    /// the character to the production frame and left this unwritten: no Ferroan
    /// path knows an avatar is allowed outside its region, so every character
    /// its owner creates is clamped to `EDGE_MARGIN` inside one.
    pub fn set_scene_character_allow_outside(
        &self,
        handle: u32,
        allow: bool,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.set_character_allow_outside(handle, allow))
    }

    /// Test read-out: the record's and the controller's shape state for one
    /// character (3867-3912), or `None` when the scene holds no such
    /// character. Q151's size recording reflects the same fields off the pin's
    /// record and controller (`avatar-size.txt`), so its `before_*` and
    /// `after_*` lines compare against what the port carries instead of
    /// against a second derivation of the two methods inside the test. The
    /// read-out is destructured into a plain tuple — capsule half-height,
    /// capsule radius, supporting radius, the record's mass, the controller's
    /// mass, the stand half, the marker's body id, the marker's handle, the
    /// user data, the controller's id and the supporting plane's distance —
    /// the same way as the step-up gate's, so the native module's test type
    /// never leaves it.
    #[cfg(test)]
    pub fn scene_character_shape(&self, handle: u32) -> Result<Option<SizeReadout>, NativeError> {
        self.with_scene(move |scene| {
            Ok(scene.read_character_shape(handle).map(|read| {
                (
                    read.capsule_half_height,
                    read.capsule_radius,
                    read.support_radius,
                    read.mass,
                    read.controller_mass,
                    read.stand_half,
                    read.marker_body,
                    read.marker_handle,
                    read.user_data,
                    read.controller_id,
                    read.support_plane_distance,
                )
            }))
        })
    }

    /// Test read-out: the controller's pose for one character — position,
    /// rotation, its own linear velocity and its raw ground body id — or
    /// `None` when the scene holds no such character. Q150's position
    /// recording reflects the same fields off the pin's controller
    /// (`avatar-position.txt`), so its transform writes, the velocity a set
    /// carries and a reground clears, and its ground comparisons read back
    /// through this instead of through a second derivation of 3795-3807 and
    /// 3819-3839 inside the test. Destructured into a plain tuple the way the
    /// size and gate read-outs are, so the native module's test type never
    /// leaves it.
    #[cfg(test)]
    pub fn scene_character_pose(&self, handle: u32) -> Result<Option<PoseReadout>, NativeError> {
        self.with_scene(move |scene| {
            Ok(scene.read_character_pose(handle).map(|read| {
                (
                    read.position,
                    read.rotation,
                    read.linear_velocity,
                    read.ground,
                )
            }))
        })
    }

    /// Test read-out: the `ExtendedUpdateSettings` the last step handed
    /// `CharacterVirtual.ExtendedUpdate` for this character (4250-4264), or
    /// `None` before its first step. The pin stores no copy of them, so the
    /// avatar recordings compare their `ext_*` fields against this read-out
    /// instead of against a second derivation of 4249 inside the test.
    #[cfg(test)]
    pub fn scene_character_extended_update(
        &self,
        handle: u32,
    ) -> Result<Option<oxijolt_sys::JPH_ExtendedUpdateSettings>, NativeError> {
        self.with_scene(move |scene| Ok(scene.read_character_extended_update(handle)))
    }

    /// Test read-out: the movement intent the record holds (5550-5554) and the
    /// jump and flying flags `SetCharacterMovement` (3954-3966) writes with it,
    /// or `None` when the scene holds no such character. Q574's guard recording
    /// compares the pin's stored fields against this read-out.
    #[cfg(test)]
    pub fn scene_character_desired(
        &self,
        handle: u32,
    ) -> Result<Option<([f32; 3], bool, bool)>, NativeError> {
        self.with_scene(move |scene| Ok(scene.read_character_desired(handle)))
    }

    /// Test read-out: the arrival carry the record holds (`rec.Carry`), or
    /// `None` when the scene holds no such character. Q149's carry proof reads
    /// what `SetCharacterCarry` (3989-3997) stored through this rather than
    /// deriving 3995 inside the test, the way [`Self::scene_character_desired`]
    /// does for Q574's guard recording.
    ///
    /// Q511b (P4.G14.1b) gave [`Self::set_scene_character_carry`] its first
    /// caller, the frame's local-teleport arm, and that arm's witness is in
    /// `crates/ferroan-scene` - so this read-out is gated on the crate's
    /// `test-support` feature as well as on `cfg(test)`, and `ferroan-scene`
    /// enables it through its dev-dependency. An ordinary library consumer
    /// still cannot reach it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn scene_character_carry(&self, handle: u32) -> Result<Option<[f32; 3]>, NativeError> {
        self.with_scene(move |scene| Ok(scene.read_character_carry(handle)))
    }

    /// Test read-out: the controller's mass, the record's own `Mass` and its
    /// `Flying` flag for one character (4260-4262), or `None` when the scene
    /// holds no such character. The pin's mass probe reflects the same three
    /// (`avatar-mass.txt`), so the recording's mass lines compare against
    /// what the port carries instead of against a second derivation of 4260
    /// inside the test.
    #[cfg(test)]
    pub fn scene_character_mass(
        &self,
        handle: u32,
    ) -> Result<Option<(f32, f32, bool)>, NativeError> {
        self.with_scene(move |scene| Ok(scene.read_character_mass(handle)))
    }

    /// Test read-out: the step-up gate's verdict for one character at one
    /// explicit velocity and dt, without stepping (3255-3281, the call the
    /// step makes at 4246), or `None` when the scene holds no such character.
    /// The read-out is destructured into a plain tuple — verdict, character
    /// position, ground state, ground body id, supported flag — the same way
    /// as the two reads above, so the test type `GateReadout` never leaves
    /// the native module. Q148's loose-gate probe reflects the pin's own
    /// `LooseObjectInStep` (`avatar-loose-gate.txt`), so the recording's case
    /// lines compare against what the port's gate really computed instead of
    /// against a second derivation of 3255-3281 inside the test.
    #[cfg(test)]
    pub fn scene_character_step_up_gate(
        &self,
        handle: u32,
        velocity: [f32; 3],
        dt: f32,
    ) -> Result<Option<StepUpGateReadout>, NativeError> {
        self.with_scene(move |scene| {
            Ok(scene
                .read_character_step_up_gate(handle, velocity, dt)
                .map(|read| {
                    (
                        read.verdict,
                        read.position,
                        read.ground_state,
                        read.ground,
                        read.supported,
                    )
                }))
        })
    }

    /// `RemoveCharacter` (3760): the query marker, the controller and the
    /// two shapes leave the scene.
    pub fn remove_scene_character(&self, handle: u32) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.remove_character(handle))
    }

    /// Put the frame's restored prims in the region scene the camera ray
    /// casts against. Each local in `remove` leaves first. A local in `place`
    /// replaces its old body. Placement stops at the first prim past
    /// `physics.scene-bodies`. Returns how many of `place` are in the scene.
    pub fn sync_scene_prims(
        &self,
        remove: Vec<u32>,
        place: Vec<crate::ScenePrim>,
    ) -> Result<usize, NativeError> {
        self.with_scene(move |scene| Ok(scene.sync_prims(&remove, &place)))
    }

    /// Re-cook the prims the frame changed: `PhysicsActor.Size` and `Shape`
    /// (`JoltPrim.cs` 1141–1168). A part the scene holds keeps what holds it —
    /// a lone part's body and handle, a welded part's place in its root's
    /// compound — and takes the new shape, whose old contacts the engine drops
    /// with the swap. A part the scene does not hold is placed. Returns how
    /// many were applied.
    pub fn recook_scene_prims(&self, place: Vec<crate::ScenePrim>) -> Result<usize, NativeError> {
        self.with_scene(move |scene| Ok(scene.recook_prims(&place)))
    }

    /// Give placed prims a new friction and restitution in place, keeping
    /// each body's pose and velocity. Each entry is a part's local id, its
    /// friction and its restitution. Returns how many entries found their
    /// prim. A batch past `physics.material-batch`, the scene's box slots,
    /// is refused before any setter runs — a non-physical part's entry runs
    /// the `WakeWhatRestsOn` collide query, as the five setter batches' do.
    pub fn set_scene_prim_materials(
        &self,
        materials: Vec<(u32, f32, f32)>,
    ) -> Result<usize, NativeError> {
        self.with_scene(move |scene| {
            scene.admit_batch(materials.len())?;
            Ok(materials
                .iter()
                .filter(|(local, friction, restitution)| {
                    scene.set_prim_material(*local, *friction, *restitution)
                })
                .count())
        })
    }

    /// `JoltPrim.SubscribeEvents` and `UnSubscribeEvents` (`JoltPrim.cs`
    /// 2286–2296 at Pin9 `41f18f983b`) for a batch of placed parts: each
    /// entry's contact-event gate flips where the part stands and the body is
    /// **not** recreated, so a part keeps its pose, its velocity and its place
    /// in a compound across the flip. Q932 (P4.20d3d) is the route — the frame
    /// re-derives every part it has placed from the running scripts' handlers
    /// and the part's own flags and pushes the ones whose gate moved — and
    /// before it the gate was carried at placement alone. Returns how many
    /// entries found their prim; an entry whose flag already stood at the
    /// value asked for counts as found and changes nothing. A batch past
    /// `physics.contact-batch`, the scene's box slots, is refused before any
    /// setter runs, as the five setter batches' are.
    ///
    /// The bound counts **body slots** and the entries count **parts**, which
    /// are not the same number for a welded linkset: a child takes an entry and
    /// shares its root's slot (`RegionScene::set_prim_contact_events` moves the
    /// child's own descriptor and writes no body record), so a refresh pass over
    /// a region whose parts outnumber its bodies is refused whole however small
    /// it is. [`Self::contact_event_batch_cap`] publishes the figure and the
    /// frame chunks at it (Q932 review FIX 2); a caller that sends one batch
    /// straight gets the refusal and nothing written.
    ///
    /// # Errors
    /// As [`Self::set_scene_prim_materials`].
    pub fn set_scene_prim_contact_events(
        &self,
        events: Vec<(u32, bool)>,
    ) -> Result<usize, NativeError> {
        self.with_scene(move |scene| {
            scene.admit_contact_batch(events.len())?;
            Ok(events
                .iter()
                .filter(|(local, wants)| scene.set_prim_contact_events(*local, *wants).found())
                .count())
        })
    }

    /// The contact-subscription batch's admission bound: the scene's box slots,
    /// `[Jolt] MaxBodies` less the one the terrain holds, the same figure
    /// `RegionScene::admit_contact_batch` measures against and reported under
    /// the `physics.contact-batch` limit id. Q932 review FIX 2.
    ///
    /// The frame's refresh pass collects one entry per changed **part** across
    /// every root it holds, and a welded child is a part that shares its root's
    /// body slot, so the pass can name more entries than the bound while the
    /// worker holds every one of them. The frame reads this and sends bounded
    /// chunks that cover every changed part rather than one batch the bound
    /// refuses whole. It is a figure and not a call: the worker answers it from
    /// the settings this handle was started with, so it cannot disagree with the
    /// admission the same handle makes.
    #[must_use]
    pub fn contact_event_batch_cap(&self) -> usize {
        self.share.contact_batch_cap
    }

    /// `PhysicsActor.MovedByKeyframedMotion` (`JoltPrim.Kinematic.cs`
    /// 101–126): the hint that keyframed motion is moving a part now. Core
    /// plays llSetKeyframedMotion: the hint goes on before the motion and off
    /// at its last tick, and the pose sets in between go through
    /// [`Self::scene_prim_keyframed_pose`]. `false` answers every refusal the
    /// pin makes silently — a part the scene does not hold, a welded child or
    /// a root with children, a physical, phantom or volume-detect part,
    /// `[Jolt] KeyframedMotionCarriesRiders` off, and a hint state already
    /// the one asked for. Q195 (P3.75); the recording is
    /// `fixtures/jolt-record/shuttle-keyframed-0.txt`.
    pub fn scene_prim_keyframed(&self, local: u32, on: bool) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_prim_keyframed(local, on)))
    }

    /// The Position set on a moving support (`JoltPrim.cs` 1059 →
    /// `NoteKinematicPose`, `JoltPrim.Kinematic.cs` 172–189): the pose is
    /// recorded for the next heartbeat's covered time, and the body itself is
    /// left to the step the heartbeat runs. `false` answers a pose that is not
    /// a number, a part the scene does not hold or that is not a moving
    /// support, and a pose equal to the one the object cache holds. Q195
    /// (P3.75).
    pub fn scene_prim_keyframed_pose(
        &self,
        local: u32,
        position: [f32; 3],
    ) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.note_prim_pose(local, position)))
    }

    /// `SceneObjectPart.SetFloatOnWater` (`SceneObjectPart.cs` 3791–3797)
    /// forwarded to the actor: the flag goes to the actor only. Under Jolt
    /// the actor's `FloatOnWater` setter is the base virtual that does
    /// nothing (`PhysicsActor.cs` 541), so the call stores the flag nowhere
    /// and leaves every body bit-identical, submerged or not, at any water
    /// level (P3.88, Q575; the recording is
    /// `fixtures/jolt-record/float-on-water.txt`). The pin's
    /// `floatYN == 1` conversion, the script gate and the refusals are
    /// P4.G18.4's (Q533), which wires this seam.
    pub fn set_scene_prim_float_on_water(&self, local: u32, on: bool) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_prim_float_on_water(local, on);
            Ok(())
        })
    }

    /// `JoltPrim.Buoyancy` (`JoltPrim.cs` 2000–2014 at Pin10) for one placed
    /// part, the Q466a scene route's write: the guard, InWorldz's 0.977-to-1
    /// boundary, the unchanged skip, the stored `_buoyancy` and the gravity
    /// factor the body rewrites with a wake (`ApplyScriptGravity`,
    /// 2018–2024). A refusal is the guard's own `physics.prim-finite` report
    /// and note, not an error: the call arrived and the pin's setter would
    /// have ignored it too.
    ///
    /// # Errors
    /// As [`Self::set_scene_prim_float_on_water`].
    pub fn set_scene_prim_buoyancy(&self, local: u32, value: f32) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_prim_buoyancy(local, value);
            Ok(())
        })
    }

    /// The move-to-target writes (`JoltPrim.Targets.cs` 89–118's `PIDTarget`,
    /// `PIDTau` and `PIDActive`) for one placed part, the Q466a scene route's
    /// write: an active request stores the target and the tau on the drive
    /// the region scene hosts and registers the prim for its Update-rate
    /// walk; a stop clears `PIDActive` and leaves the remembered target and
    /// tau. The finiteness guard is the drive's own — a refused request
    /// reports `physics.prim-finite` and stores nothing, as the pin's setter
    /// refusals do — so this seam answers nothing about it.
    ///
    /// # Errors
    /// As [`Self::set_scene_prim_float_on_water`].
    pub fn set_scene_prim_move(
        &self,
        local: u32,
        target: [f32; 3],
        tau: f32,
        active: bool,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_prim_move(local, target, tau, active);
            Ok(())
        })
    }

    /// The hover writes (`JoltPrim.Targets.cs` 120–172's `PIDHoverHeight`,
    /// `PIDHoverType`, `PIDHoverTau`, `PIDHoverRepel` and `PIDHoverActive`)
    /// for one placed part, on the same standing as
    /// [`Self::set_scene_prim_move`]'s: an active request stores the height
    /// — clamped to ±4096, as the pin's setter does — the surface the water
    /// flag picked, the tau and the repel flag, and registers the prim; the
    /// zero height's and the stop's write clears `PIDHoverActive` and leaves
    /// the remembered fields. The finiteness guard is the drive's own, as in
    /// [`Self::set_scene_prim_move`].
    ///
    /// # Errors
    /// As [`Self::set_scene_prim_float_on_water`].
    pub fn set_scene_prim_hover(
        &self,
        local: u32,
        height: f32,
        hover_type: u8,
        tau: f32,
        repel: bool,
        active: bool,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_prim_hover(local, height, hover_type, tau, repel, active);
            Ok(())
        })
    }

    /// `JoltPrim.Friction` (`JoltPrim.cs` 1382–1390) per entry: a part's
    /// local id and its friction. A non-finite value is refused and the
    /// stored one stays; a finite one clamps to 0..=255. Returns how many
    /// entries found their prim. A batch past `physics.material-batch`, the
    /// scene's box slots, is refused before any setter runs.
    pub fn set_scene_prim_friction(&self, changes: Vec<(u32, f32)>) -> Result<usize, NativeError> {
        self.with_scene(move |scene| {
            scene.admit_batch(changes.len())?;
            Ok(changes
                .iter()
                .filter(|(local, value)| scene.set_prim_friction(*local, *value).found())
                .count())
        })
    }

    /// `JoltPrim.Restitution` (`JoltPrim.cs` 1392–1400) per entry: a part's
    /// local id and its restitution. A non-finite value is refused and the
    /// stored one stays; a finite one clamps to 0..=1. Returns how many
    /// entries found their prim. A batch past `physics.material-batch`, the
    /// scene's box slots, is refused before any setter runs.
    pub fn set_scene_prim_restitution(
        &self,
        changes: Vec<(u32, f32)>,
    ) -> Result<usize, NativeError> {
        self.with_scene(move |scene| {
            scene.admit_batch(changes.len())?;
            Ok(changes
                .iter()
                .filter(|(local, value)| scene.set_prim_restitution(*local, *value).found())
                .count())
        })
    }

    /// `JoltPrim.SetMaterial` (`JoltPrim.cs` 1402–1410) per entry: a part's
    /// local id and its `PRIM_MATERIAL` index, which the scene's
    /// `[Jolt] BasicForcesBehaviour` table selects. An index outside the
    /// table is ignored. Returns how many entries found their prim. A batch
    /// past `physics.material-batch`, the scene's box slots, is refused
    /// before any setter runs.
    pub fn set_scene_prim_presets(&self, changes: Vec<(u32, i32)>) -> Result<usize, NativeError> {
        self.with_scene(move |scene| {
            scene.admit_batch(changes.len())?;
            Ok(changes
                .iter()
                .filter(|(local, material)| scene.set_prim_preset(*local, *material).found())
                .count())
        })
    }

    /// The scene's `[Jolt] BasicForcesBehaviour`, which its `SetMaterial`
    /// table reads (`MaterialTableFor`, `JoltPrim.cs` 113–114). The materials
    /// recording switches the behaviour between the two preset tables; the C#
    /// scene reads its config field on every call, so this takes between
    /// calls too.
    pub fn set_scene_basic_forces(&self, behaviour: crate::BasicForces) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.set_basic_forces(behaviour);
            Ok(())
        })
    }

    /// `JoltPrim.Density` (`JoltPrim.cs` 1292–1309) per entry: a part's local
    /// id and its density in simulator units. A non-finite value is refused
    /// and the stored one stays; a finite one clamps to 1..=22587. A child or
    /// a compound root marks its root for the next simulate's rebuild; any
    /// other body takes the new mass now. Returns how many entries found
    /// their prim. A batch past `physics.material-batch`, the scene's box
    /// slots, is refused before any setter runs.
    pub fn set_scene_prim_density(&self, changes: Vec<(u32, f32)>) -> Result<usize, NativeError> {
        self.with_scene(move |scene| {
            scene.admit_batch(changes.len())?;
            Ok(changes
                .iter()
                .filter(|(local, value)| scene.set_prim_density(*local, *value).found())
                .count())
        })
    }

    /// `JoltPrim.GravModifier` (`JoltPrim.cs` 1436–1447) per entry: a part's
    /// local id and its gravity multiplier. A non-finite value is refused and
    /// the stored one stays; a finite one clamps to −1..=28. A child stores
    /// the value and writes nothing; a root or lone body writes the script
    /// gravity factor to its body. Returns how many entries found their prim.
    /// A batch past `physics.material-batch`, the scene's box slots, is
    /// refused before any setter runs.
    pub fn set_scene_prim_gravity_modifiers(
        &self,
        changes: Vec<(u32, f32)>,
    ) -> Result<usize, NativeError> {
        self.with_scene(move |scene| {
            scene.admit_batch(changes.len())?;
            Ok(changes
                .iter()
                .filter(|(local, value)| scene.set_prim_gravity_modifier(*local, *value).found())
                .count())
        })
    }

    /// One placed part's state for the recording replay: see
    /// [`crate::native::RegionScene::prim_read`].
    #[cfg(test)]
    pub(crate) fn scene_prim_reads(
        &self,
        locals: &[u32],
    ) -> Result<Vec<Option<crate::native::PrimRead>>, NativeError> {
        let locals = locals.to_vec();
        self.with_scene(move |scene| Ok(locals.iter().map(|l| scene.prim_read(*l)).collect()))
    }

    /// One placed part's cook for the recording replay: see
    /// [`crate::native::RegionScene::prim_cook`]. The joltc subtype is the
    /// mirror of `JoltPrim.ShapeKind` (`JoltPrim.cs` 178), so a recording's
    /// `kind` lines compare against what Ferroan actually built; the hull
    /// count reads back only where the part's own shape is the compound — a
    /// cells part's shared unit cook sits behind a scaled wrapper whose
    /// base no joltc accessor reaches.
    #[cfg(test)]
    pub(crate) fn scene_prim_cook(
        &self,
        locals: &[u32],
    ) -> Result<Vec<Option<crate::native::PrimCook>>, NativeError> {
        let locals = locals.to_vec();
        self.with_scene(move |scene| Ok(locals.iter().map(|l| scene.prim_cook(*l)).collect()))
    }

    /// One part's actor readouts: the pose, velocity and spin its `JoltPrim`
    /// cache holds, its own mass and the mass its body's record holds, and its
    /// centre of mass (`JoltPrim.cs` 1046–1075, 1228–1237, 1453–1502). None
    /// for a local the scene does not hold.
    pub fn scene_prim_state(
        &self,
        local: u32,
    ) -> Result<Option<crate::ScenePrimState>, NativeError> {
        self.with_scene(move |scene| Ok(scene.prim_state(local)))
    }

    /// `GetShapeDensity` for the shape one part holds
    /// (`JoltPhysicsBackend.cs` 2744–2756): a hull compound answers its
    /// first hull's density, a convex shape its own, and every other shape
    /// zero. None for a local the scene does not hold.
    pub fn scene_shape_density(&self, local: u32) -> Result<Option<f32>, NativeError> {
        self.with_scene(move |scene| Ok(scene.shape_density(local)))
    }

    /// Several placed parts' actor readouts in one worker round trip, the
    /// results in `locals` order. The computed branch of
    /// `SceneObjectGroup.GetInertiaData` reads every part's mass and centre of
    /// mass, so a linkset read must not cost one round trip per part. A local
    /// the scene does not hold is `None`, as in the single read above.
    pub fn scene_prim_states(
        &self,
        locals: &[u32],
    ) -> Result<Vec<Option<crate::ScenePrimState>>, NativeError> {
        let locals = locals.to_vec();
        self.with_scene(move |scene| Ok(locals.iter().map(|l| scene.prim_state(*l)).collect()))
    }

    /// `PhysicsActor.SetInertiaData` (`PhysicsActor.cs` 643–645), which the
    /// Jolt module does not override: the base virtual is empty, so the call
    /// is accepted and writes nothing. A stored override never reaches the
    /// body — its mass, centre of mass and inertia tensor stay the ones it was
    /// created with. The machinery a module that applied the override would
    /// reach for is `SetBodyMass` (`JoltPhysicsBackend.cs` 2372–2396), and
    /// nothing on this path calls it. An unknown local is accepted the way
    /// C#'s `pa?.SetInertiaData` skips a part with no actor.
    pub fn set_inertia_data(&self, _local: u32, _data: &InertiaData) -> Result<(), NativeError> {
        Ok(())
    }

    /// The two live counts `Run.Capacity` reports
    /// (`JoltPhysicsBackend.cs` 4995–4996): the system's body count and the
    /// shape handle table's live count.
    pub fn scene_counts(&self) -> Result<crate::SceneCounts, NativeError> {
        self.with_scene(|scene| Ok(scene.scene_counts()))
    }

    /// `link` on a part (`JoltPrim.cs` 1993–1996 and 2028–2042): the child
    /// records its root and the root is marked dirty, so the weld waits for the
    /// next heartbeat and the child keeps the body, pose and velocity it has
    /// until then. False for a part the scene does not hold, a root that is
    /// gone, a part that is not dynamic, and one already welded.
    pub fn link_scene_prim(&self, child: u32, root: u32) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.link_prim(child, root)))
    }

    /// `delink` on a welded part (`JoltPrim.cs` 2001–2020): it takes its own
    /// body where its root has carried it, at the root's velocity plus the
    /// cross of the root's spin and its offset from the root, and with the
    /// root's spin. The root's compound is released at the next heartbeat. A
    /// part whose `link` the drain has not run yet cancels the pending link
    /// instead and keeps the body it has (2003–2016). False for a part that is
    /// not welded and not pending, and for one the body table will not admit.
    pub fn delink_scene_prim(&self, local: u32) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.delink_prim(local)))
    }

    /// `RotationalVelocity` on a part (`JoltPrim.cs` 1594–1605): a script's
    /// spin reaches the body the engine steps. A spin that is not a number is
    /// refused and leaves the last one. False for a local the scene does not
    /// hold.
    pub fn set_scene_prim_angular(
        &self,
        local: u32,
        angular: [f32; 3],
    ) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_prim_angular(local, angular)))
    }

    /// The speed a script's `llSetVelocity` reaches a placed part
    /// (`SetBodyLinearVelocity`, `JoltPhysicsBackend.cs` 2380–2392, Pin9):
    /// Jolt wakes a sleeping body whose new speed is not near zero. A speed
    /// that is not a number is refused and leaves the last one. False for a
    /// local the scene does not hold.
    pub fn set_scene_prim_linear(&self, local: u32, linear: [f32; 3]) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_prim_linear(local, linear)))
    }

    /// `RecreateBody` for one placed part (`JoltPrim.IsPhysical` 1168–1221):
    /// the toggle from static to physical and back, re-cooking the shape and
    /// carrying the transform and velocity over. `dynamics` is the frame's
    /// read of the part's material for a toggle to physical, and it replaces
    /// the actor's stored fields under the setters' own clamp and refuse
    /// rules; the body is built from the actor either way — `None` rebuilds
    /// at the actor's stored density, gravity modifier and buoyancy, as
    /// `CreateBodyInternal` reads them off the part (`JoltPrim.cs` 585, 592).
    /// A toggle to physical also runs the complexity check the pin's setter runs
    /// after its recreate (`JoltPrim.cs` 1183–1185), so a part made physical
    /// whose group total crosses `[Jolt] MaxPhysicalComplexity` raises its owner
    /// alert through [`RegionScene::drain_complexity_refusals`]; a toggle to
    /// non-physical is not checked, as the pin's `if (value)` leaves it.
    /// Returns what the new body reports and what the recreate carried, or
    /// `applied: false` when the part is not placed, its flag did not change,
    /// or it is a welded root, whose compound is P3.12b.
    pub fn set_scene_prim_physical(
        &self,
        local: u32,
        physical: bool,
        dynamics: Option<crate::PrimDynamics>,
    ) -> Result<crate::PrimToggle, NativeError> {
        self.with_scene(move |scene| scene.set_prim_physical(local, physical, dynamics))
    }

    /// What one placed part's body reports now, or `None` when the part is
    /// not in the scene: its handle, layer, motion, sensor bit, pose and the
    /// cook facts its entry stores.
    pub fn scene_prim_body_state(
        &self,
        local: u32,
    ) -> Result<Option<crate::PrimBodyState>, NativeError> {
        self.with_scene(move |scene| Ok(scene.prim_body_state(local)))
    }

    /// `JoltPrim.HullCount` (`JoltPrim.cs` 264–267) for one placed part or for a
    /// **welded child of one**, or `None` when the scene does not hold the id.
    /// A welded child has no body of its own and so no
    /// [`crate::PrimBodyState`], but the pin keeps its actor and the build
    /// window's `PhysicsCost` reads that actor's count for it
    /// (`SceneObjectPart.cs` 1893). The count is raw: the `none` zero at 273 is
    /// the caller's, which holds the part beside the local id.
    pub fn scene_prim_hull_count(&self, local: u32) -> Result<Option<u32>, NativeError> {
        self.with_scene(move |scene| Ok(scene.prim_hull_count(local)))
    }

    /// The mass one placed part's built body holds, read back from the
    /// backend's motion properties, or `None` when the part is not placed or
    /// its body is not dynamic. The live-body counterpart of the pin's
    /// `JoltPrim.Mass` for a lone dynamic body (`JoltPrim.cs` 1228–1236),
    /// which reads the backend's creation-time record (`GetBodyMass`,
    /// `JoltPhysicsBackend.cs` 2518–2523); a test that pins the material a
    /// recreate reads compares this against the bits the pin recorded for the
    /// same part.
    pub fn scene_prim_mass(&self, local: u32) -> Result<Option<f32>, NativeError> {
        self.with_scene(move |scene| Ok(scene.prim_mass(local)))
    }

    /// `JoltPrim.SetScriptForce` (`JoltPrim.cs` 1873-1888, Pin10) — the
    /// constant force `llSetForce` leaves on a physical prim, and the public
    /// route to it: Q127 (P3.46) left [`RegionScene::set_script_force`]
    /// `pub(crate)`, so Q464 (P4.G8.1) wrote the route and is its first
    /// caller. The vector is in region axes as of the call: the pin's
    /// `llSetForce` turns a local one by the calling prim's
    /// `GetWorldRotation()` before it hands it over
    /// (`LSLSystemAPI.cs` 2277-2278), and `force_local` only says the script
    /// gave it in the prim's own axes, so the actor keeps a second copy turned
    /// into the prim's frame and turns it with the body on every step. A
    /// welded child hands the call to its root, both vectors survive a body
    /// recreate, and the forced-set membership follows the pair no longer both
    /// being zero.
    ///
    /// The answer is whether the part took it: `false` for a vector that is
    /// not a number, which the actor's own guard counts as
    /// `physics.prim-finite` on route `physics.script` and leaves the last
    /// stored pair alone, and for a local the scene does not hold. A refusal
    /// here is not an error — the pin's setter answers nothing and keeps
    /// going — so it rides `Ok` and the counter, as [`Self::add_scene_prim_force`]
    /// rides its own refusals.
    ///
    /// # Errors
    /// As [`RegionScene::add_force`]: a stopped or refusing worker.
    pub fn set_scene_prim_script_force(
        &self,
        local: u32,
        force: [f32; 3],
        force_local: bool,
    ) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_script_force(local, force, force_local)))
    }

    /// `JoltPrim.SetScriptTorque` (`JoltPrim.cs` 1856-1871, Pin10), as
    /// [`Self::set_scene_prim_script_force`] is for the force: the constant
    /// torque `llSetTorque` leaves on a physical prim, the same non-finite
    /// count and refusal, the same welded-child forward and the same
    /// forced-set membership over the pair.
    ///
    /// # Errors
    /// As [`Self::set_scene_prim_script_force`].
    pub fn set_scene_prim_script_torque(
        &self,
        local: u32,
        torque: [f32; 3],
        torque_local: bool,
    ) -> Result<bool, NativeError> {
        self.with_scene(move |scene| Ok(scene.set_script_torque(local, torque, torque_local)))
    }

    /// `JoltPrim.AddForce` for one placed part (`JoltPrim.cs` 2185–2197,
    /// Pin9): a push takes the force times the scene's push scale, anything
    /// else divides it by the last stored step, and a part that links to a
    /// root lands on the root's compound, as the pin delegates. The force
    /// accumulates and is consumed by the next step; a sleeping body wakes.
    /// A root whose linkset rebuild is pending holds the scaled force for the
    /// body that rebuild makes and the drain gives it to the new body before
    /// the step (`JoltPrim.cs` 2475–2478, Pin10), which is the window a
    /// `llSetStatus(STATUS_PHYSICS, TRUE)` and an `llApplyImpulse` in the same
    /// event lands in.
    ///
    /// # Errors
    /// As [`RegionScene::add_force`].
    pub fn add_scene_prim_force(
        &self,
        local: u32,
        force: [f32; 3],
        push: bool,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.add_force(local, force, push))
    }

    /// `JoltPrim.AddAngularForce` for one placed part (`JoltPrim.cs`
    /// 2199–2208, Pin9): a push torque lands as it comes, with no scale; an
    /// ordinary one is divided by the last stored step and cut to the spin
    /// `BodyMaxAngularSpeed` allows in one step — the cut is the only
    /// enforcement, Jolt 5.6 not clamping angular velocity while stepping. A
    /// root whose rebuild is pending holds the torque it computed, cut or not,
    /// for the body that rebuild makes (`JoltPrim.cs` 2490–2492, Pin10).
    ///
    /// # Errors
    /// As [`RegionScene::add_angular_force`].
    pub fn add_scene_prim_angular_force(
        &self,
        local: u32,
        torque: [f32; 3],
        push: bool,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.add_angular_force(local, torque, push))
    }

    /// `JoltPrim.LockAngularMotion` for one placed part (`JoltPrim.cs`
    /// 2150–2155, Pin9): one of the six axis-lock and unlock controls. A
    /// child forwards to its root, and the root masks the byte with 0x0E
    /// (`axisSelect`'s 0x02 X, 0x04 Y, 0x08 Z, set = locked), stores it and
    /// writes it to the body: a locked axis gets an infinite inertia, so a
    /// fixed backend impulse that would spin a free body does not spin a
    /// locked one, and locking stops a turning body (`SetBodyRotationLocks`'
    /// zero rule, `JoltPhysicsBackend.cs` 2511–2514). The byte survives the
    /// part's next body — a rebuild, a re-place or a physicality toggle
    /// re-applies it (`JoltPrim.cs` 650–651, 894–895).
    ///
    /// # Errors
    /// As [`RegionScene::add_force`].
    pub fn lock_scene_prim_angular_motion(
        &self,
        local: u32,
        axislocks: u8,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| scene.lock_angular_motion(local, axislocks))
    }

    /// Sample dynamic bodies in insertion order after any preceding heartbeat.
    pub fn scene_dynamic_bodies(&self) -> Result<Vec<SceneBodyState>, NativeError> {
        self.with_scene(|scene| {
            Ok(scene
                .read_more()?
                .into_iter()
                .map(|(pose, _)| pose)
                .collect())
        })
    }

    /// The backend contact reports the region scene pushed during the
    /// heartbeats since this door was last read, in push order (`PushContact`,
    /// `JoltPhysicsBackend.cs` 1607–1680, Pin9). A read empties the hold, and a
    /// report past the hold's cap is counted as a `physics.contact-hold` drop
    /// and not held; `physics.contacts` stays the ring's own drops.
    ///
    /// Since Q814 (P3.14c2) the ring also carries a character's own reports:
    /// `PushCharacterBodyContact` (3195–3216) from `OnContactRemoved`'s `End`
    /// (3152–3153) and from `FinishCharacterContacts`'s per-note call (3410),
    /// and `PushCharacterCharacterContact` (3718–3739). Their side A is the
    /// avatar and carries no body, so `SceneContactReport::a` reads 0 there —
    /// `BodyId.Invalid` — and the four user-data fields name the two sides the
    /// way `JoltScene.cs` 3351–3362 reads them. What a report is *for* (the
    /// collision plane, the feet, the script collision events) is P3.15e
    /// (Q153e).
    ///
    /// Q153e gives the ring its first production reader, but not through this
    /// door: the plane is written by the worker's own heartbeat, so the
    /// `Job::Heartbeat` arm drains the ring on the worker thread and hands it
    /// to `dispatch_collisions` there, and this method stays the test and
    /// oracle door onto the same reports.
    ///
    /// Since Q842b1 (P4.20d2a) the dispatch runs on *every* heartbeat, because
    /// the pin's `ReportStep` calls `DispatchContacts` unconditionally
    /// (`JoltScene.cs` 3076 at Pin9) and a region with no presence in it still
    /// has prims resting on prims. Every heartbeat therefore empties the ring,
    /// so this door answers from what the dispatch has drained and no reader has
    /// taken yet (`Engine::last_reports`, kept by `hold_unread`) rather than from
    /// the ring, which would be empty after any step. The contract holds across
    /// heartbeats: a caller that reads twice in a row gets the reports once and
    /// then nothing, and a caller that reads after thirty heartbeats gets the
    /// thirty beats' reports in push order. The hold is bounded by
    /// `CONTACT_RING_CAP`, the cap this doc documents, and a report the bound
    /// refuses is counted as a `physics.contact-hold` drop rather than discarded
    /// in silence — which a region whose frame never reads this door does reach,
    /// and which is that id's own report and not `physics.contacts`'s.
    pub fn scene_contacts(&self) -> Result<Vec<crate::SceneContactReport>, NativeError> {
        self.with_engine(|engine| Ok(std::mem::take(&mut engine.last_reports)))
    }

    /// The begins the fast-body sensor sweep has raised that the engine did
    /// not (`SensorCrossingsRaised`, `JoltPhysicsBackend.cs` 3483–3485,
    /// Pin9): the counter the `fast-body` recording reads per beat.
    pub fn scene_sensor_crossings(&self) -> Result<u64, NativeError> {
        self.with_scene(|scene| Ok(scene.sensor_crossings()))
    }

    /// The complexity refusals `CheckComplexityLimit` (`JoltPrim.cs`
    /// 318–332) has raised since the last drain: the objects whose compound
    /// hull count crossed `[Jolt] MaxPhysicalComplexity`, each with the
    /// count, the configured limit and the detail `RaiseComplexityError`
    /// carries (`JoltPrim.cs` 330). The frame drains them after every sync
    /// that can raise one. A refusal past the ring cap is counted as
    /// `physics.complexity-refusals` and not held.
    ///
    /// Unlike the other scene reads, this one does not create the region
    /// scene: a worker that holds none has raised nothing, and the frame's
    /// first hand-off must not initialise Jolt for a region that places no
    /// prim. The startup sync of restored groups raises refusals the dirty
    /// sync that follows does not, so the frame cannot gate the drain on
    /// having synced something.
    pub fn scene_complexity_refusals(&self) -> Result<Vec<crate::ComplexityRefusal>, NativeError> {
        let (tx, rx) = mpsc::channel();
        self.share
            .try_post(Job::Scene(Box::new(move |engine| {
                let refusals = engine
                    .scene
                    .as_mut()
                    .map(RegionScene::drain_complexity_refusals)
                    .unwrap_or_default();
                let _ = tx.send(refusals);
            })))
            .map_err(NativeError::Refused)?;
        rx.recv()
            .map_err(|_| NativeError::Refused(Refusal::Stopped))
    }

    /// Test-only: whether this worker's engine already holds a region scene.
    ///
    /// [`Self::scene_complexity_refusals`] must not create one while every
    /// other scene read creates it lazily, and `Engine.scene` is private, so
    /// this is the only observable of that contract.
    #[cfg(test)]
    pub(crate) fn scene_exists(&self) -> Result<bool, NativeError> {
        let (tx, rx) = mpsc::channel();
        self.share
            .try_post(Job::Scene(Box::new(move |engine| {
                let _ = tx.send(engine.scene.is_some());
            })))
            .map_err(NativeError::Refused)?;
        rx.recv()
            .map_err(|_| NativeError::Refused(Refusal::Stopped))
    }

    /// Test-only: the scene's step timing the prim-level force paths read
    /// (`JoltScene.cs` 160, 175–177) — the last stored step and the push
    /// scale — so a wiring test ties the heartbeat handler's store to the
    /// words the recording carries. Like [`Self::scene_exists`] it reads
    /// without creating a scene: a worker that holds none reports the pin's
    /// own initial values.
    #[cfg(test)]
    pub(crate) fn scene_step_timing(&self) -> Result<(f32, f32), NativeError> {
        let (tx, rx) = mpsc::channel();
        self.share
            .try_post(Job::Scene(Box::new(move |engine| {
                let timing = engine
                    .scene
                    .as_ref()
                    .map_or((0.0909, 1.0), |scene| scene.step_timing());
                let _ = tx.send(timing);
            })))
            .map_err(NativeError::Refused)?;
        rx.recv()
            .map_err(|_| NativeError::Refused(Refusal::Stopped))
    }

    /// Create a static analytic prim with the local identifier used in query replies.
    pub fn add_scene_static(
        &self,
        kind: crate::AnalyticKind,
        size: [f32; 3],
        position: [f32; 3],
        local: u32,
    ) -> Result<(), NativeError> {
        self.with_scene(move |scene| {
            scene.add_analytic_static(kind, size, position, u64::from(local))
        })
    }

    /// Cast the closest-hit query on this worker's populated region.
    pub fn scene_ray(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        filter: u32,
    ) -> Result<Option<crate::SceneRayHit>, NativeError> {
        self.with_scene(move |scene| scene.ray_cast(origin, direction, length, filter))
    }

    /// Return at most `limit` distinct hits in increasing distance order.
    pub fn scene_rays(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        filter: u32,
        limit: usize,
    ) -> Result<Vec<crate::SceneRayHit>, NativeError> {
        if limit > crate::native::RAY_COLLECT_CAP {
            ferroan_diag::refuse(
                ferroan_diag::PHYSICS_SCENE_RAY_HITS,
                Kind::Hard,
                crate::native::RAY_COLLECT_CAP as u64,
                limit as u64,
                "physics.scene",
            );
            return Err(NativeError::Bounds);
        }
        self.with_scene(move |scene| {
            let mut hits = vec![crate::SceneRayHit::default(); limit];
            let kept = scene.ray_cast_all(origin, direction, length, filter, &mut hits)?;
            hits.truncate(kept);
            Ok(hits)
        })
    }

    /// Runs `work` on the physics thread against the region scene, creating it
    /// first if this worker holds none.
    fn with_scene<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut RegionScene) -> Result<T, NativeError> + Send + 'static,
    ) -> Result<T, NativeError> {
        self.with_engine(|engine| work(engine.scene.as_mut().ok_or(NativeError::System)?))
    }

    /// `Self::with_scene` against the whole engine, for the readouts that
    /// are the worker's own state and not the region's: `scene_contacts` answers
    /// from the reports the dispatch has drained and no reader has taken yet,
    /// which the engine holds and not the scene.
    fn with_engine<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Engine) -> Result<T, NativeError> + Send + 'static,
    ) -> Result<T, NativeError> {
        let (tx, rx) = mpsc::channel();
        self.share
            .try_post(Job::Scene(Box::new(move |engine| {
                let result = (|| {
                    if engine.scene.is_none() {
                        let settings = engine.scene_settings.ok_or(NativeError::Bounds)?;
                        let mut scene = RegionScene::new(settings)?;
                        // Q161: the region's vehicle settings and the
                        // ground-gravity fudge, read once as
                        // `JoltScene.Initialise` reads them (`JoltScene.cs`
                        // 406), before any vehicle is registered.
                        scene.with_vehicle_settings(
                            engine.vehicle_settings.clone(),
                            engine.vehicle_ground_gravity,
                        );
                        engine.scene = Some(scene);
                    }
                    work(engine)
                })();
                let _ = tx.send(result);
            })))
            .map_err(NativeError::Refused)?;
        rx.recv()
            .map_err(|_| NativeError::Refused(Refusal::Stopped))?
    }

    /// Create one [`PhysicsSystem`] on this thread and drop it there.
    pub fn create_and_drop_system(&self) -> Result<(), NativeError> {
        self.share.create_and_drop_system()
    }

    /// Runs `work` on this physics thread and returns what it returns.
    #[cfg(test)]
    pub(crate) fn on_thread<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Refusal> {
        let (result_tx, result_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let job = Job::Work {
            work: Box::new(move || {
                let _ = result_tx.send(work());
            }),
            done: done_tx,
        };
        self.share.try_post(job)?;
        match done_rx.recv() {
            Ok(()) => {}
            Err(_) => return Err(Refusal::Stopped),
        }
        match result_rx.recv() {
            Ok(value) => Ok(value),
            Err(_) => Err(Refusal::Stopped),
        }
    }
}

impl Drop for Physics {
    fn drop(&mut self) {
        self.share.stopping.store(true, Ordering::Release);
        self.share.poke();
        // Detach. Callers wait on a reply channel, not on this join.
        drop(self.thread.take());
    }
}

impl Engine {
    fn from_load(
        loaded: &JoltLoad,
        stopping: Arc<AtomicBool>,
        stock: bool,
        clock: Option<Arc<dyn crate::ray_budget::RayClock>>,
        collision_sink: SyncSender<crate::collision::Delivery>,
    ) -> Self {
        // `JoltScene.CollisionSteps`, measured on the effective rate: a region
        // that substeps takes fewer solver slices per step. One backend step
        // gives every body this count (`JoltPhysicsBackend.cs` 5152), so the body
        // table and the region scene must not disagree about it.
        let collision_steps = crate::native::collision_steps_at(
            loaded.effective_step_rate,
            loaded.config.collision_steps,
            loaded.config.physics_step_collision_steps,
        );
        Self {
            scene: None,
            vehicle_settings: crate::vehicle_laws::VehicleSettings::from_config(&loaded.config),
            vehicle_ground_gravity: loaded.config.vehicle_ground_gravity_factor,
            scene_settings: SceneSettings::new(loaded.config.gravity, loaded.config.max_bodies)
                .ok()
                .map(|settings| {
                    settings
                        .with_two_sided_meshes(loaded.config.two_sided_mesh_collision)
                        .with_basic_forces(loaded.config.basic_forces_behaviour)
                        // `[Jolt] MaxPhysicalComplexity` (`JoltConfig.cs`
                        // 110–113, read by `JoltScene.cs` 92): 0 is no limit.
                        .with_max_physical_complexity(loaded.config.max_physical_complexity)
                        .with_avatar(
                            loaded.config.avatar_enhanced_edge_removal,
                            loaded.config.avatar_push_max_speed,
                            loaded.config.avatar_push_recovery,
                            loaded.config.avatar_object_push_per_momentum,
                            loaded.config.avatar_object_push_max_force,
                        )
                        // `[Jolt] BodyMaxAngularSpeed` (`JoltConfig.cs` 97–98):
                        // the spin cap `JoltPrim.LimitTorque` cuts an ordinary
                        // angular request to (`JoltPrim.cs` 1771).
                        .with_body_max_angular_speed(loaded.config.body_max_angular_speed)
                        // `[Jolt] BodyMaxLinearSpeed` (`JoltConfig.cs`
                        // 154–155): the speed cap a constant force on an
                        // avatar is limited to (`JoltPhysicsBackend.cs` 4472).
                        .with_body_max_linear_speed(loaded.config.body_max_linear_speed)
                        // `[Jolt] KeyframedMotionCarriesRiders`
                        // (`JoltConfig.cs` 141): the hint arm of
                        // `KinematicWanted` (`JoltPrim.Kinematic.cs`
                        // 137–139) — Q195 (P3.75).
                        .with_keyframed_motion_carries_riders(
                            loaded.config.keyframed_motion_carries_riders,
                        )
                }),
            collision_steps,
            accumulator: SubstepAccumulator::new(loaded.effective_step_rate).ok(),
            total_steps: 0,
            last_count: 0,
            ready: false,
            effective_rate: loaded.effective_step_rate,
            heartbeat_seconds: loaded.heartbeat_seconds,
            stopping,
            camera_budget_ms: f64::from(loaded.config.camera_ray_budget_ms),
            ray_limits: CastLimits::from_config(&loaded.config),
            clock: clock.unwrap_or_else(|| Arc::new(crate::ray_budget::SystemClock::new())),
            budgets: crate::ray_budget::RayBudgets::new(),
            sets: crate::collision::ActorSets::new(),
            simulate_time: 0.0,
            collision_sink,
            last_reports: Vec::new(),
            owner: {
                let mut owner = crate::body_flags::StepOwner::new(
                    [0.0, 0.0, loaded.config.gravity],
                    loaded.config.prim_linear_damping,
                    loaded.heartbeat_seconds,
                    u32::try_from(collision_steps).unwrap_or(0),
                    body_budget(loaded.config.max_bodies),
                );
                owner.jolt = loaded.config.clone();
                owner.inworldz_sizes =
                    loaded.config.basic_forces_behaviour == BasicForces::InWorldz;
                owner
            },
            dilation: DilationWindow::default(),
            last_simulate: None,
            stock,
            stock_index: None,
            stock_cache: None,
            stock_gone: false,
        }
    }

    fn pose(&self) -> Pose {
        Pose {
            ready: self.ready,
            last_count: self.last_count,
            total_steps: self.total_steps,
            time_dilation_bits: self.dilation.time_dilation().to_bits(),
            stock_box: self.stock_cache,
        }
    }

    /// Places the 1 m drop box once. A failed insert leaves the scenario off
    /// so a later heartbeat does not retry it.
    fn place_stock_box(&mut self) {
        if !self.stock || self.stock_gone || self.stock_index.is_some() {
            return;
        }
        let placed = crate::body_flags::PlacedBody {
            flags: crate::body_flags::FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: STOCK_START,
            half: STOCK_HALF,
        };
        match self.owner.insert(placed) {
            Ok(_) => self.stock_index = Some(self.owner.len().saturating_sub(1)),
            Err(_) => self.stock = false,
        }
    }

    /// Copies the drop box pose into the fixed-size cache. A missing body
    /// clears the cache. A later body at the same index is not the drop box.
    fn remember_stock_box(&mut self) {
        let Some(index) = self.stock_index else {
            return;
        };
        let Some(view) = self.owner.view(index) else {
            self.stock_index = None;
            self.stock_cache = None;
            self.stock_gone = true;
            return;
        };
        self.stock_cache = Some(StockBox {
            position_bits: view.position.map(f32::to_bits),
            velocity_bits: view.velocity.map(f32::to_bits),
        });
    }

    /// The removed body was the drop box. The cache and the index go with it.
    fn forget_stock_at(&mut self, index: usize) {
        if self.stock_index == Some(index) {
            self.stock_index = None;
            self.stock_cache = None;
            self.stock_gone = true;
        }
    }

    /// `NoteHeartbeatGap`: the real gap since the previous heartbeat, in
    /// nanoseconds, over a frequency of one billion. A zero step against a
    /// positive gap stores dilation 0.
    fn note_dilation(&mut self, frame_seconds: f64) {
        let now = Instant::now();
        if let Some(last) = self.last_simulate {
            let ticks =
                i64::try_from(now.saturating_duration_since(last).as_nanos()).unwrap_or(i64::MAX);
            self.dilation
                .note_sample(frame_seconds as f32, ticks, 1_000_000_000);
        }
        self.last_simulate = Some(now);
    }

    fn take_steps(&mut self, frame_seconds: f64) -> Step {
        self.note_dilation(frame_seconds);
        let count = if let Some(accumulator) = self.accumulator.as_mut() {
            accumulator.advance(frame_seconds)
        } else {
            // `_substeps` is null: one backend step for the heartbeat.
            1
        };
        self.total_steps += i64::from(count);
        self.last_count = count;
        self.ready = true;
        Step {
            count,
            total_steps: self.total_steps,
            effective_rate: self.effective_rate,
            heartbeat_seconds: self.heartbeat_seconds,
            time_dilation_bits: self.dilation.time_dilation().to_bits(),
            stock_box: None,
        }
    }

    /// The duration of one backend step. A rate of zero uses the heartbeat.
    fn step_seconds(&self) -> f32 {
        match self.accumulator.as_ref() {
            Some(accumulator) => accumulator.step_seconds(),
            None => self.heartbeat_seconds,
        }
    }

    /// Both budgets' counters with the clock they are measured on, as
    /// `GetCapacityStats`' ray fields answer them (`JoltPhysicsBackend.RayCasts.cs`
    /// 368–377).
    fn budget_report(&self) -> crate::ray_budget::RayBudgetReport {
        crate::ray_budget::RayBudgetReport {
            stats: self.budgets.stats(),
            frequency: self.clock.frequency(),
        }
    }
}

/// `MaxBodies`, with zero meaning the Pin9 default of 65536.
fn body_budget(max_bodies: i32) -> u32 {
    if max_bodies <= 0 {
        65_536
    } else {
        u32::try_from(max_bodies).unwrap_or(u32::MAX)
    }
}

impl Share {
    fn heartbeat(&self, frame_seconds: f64, hold: Option<Hold>) -> Result<Step, Refusal> {
        self.heartbeat_held(frame_seconds, hold, Vec::new(), None)
            .map_err(|(refusal, _held)| refusal)
    }

    fn heartbeat_held(
        &self,
        frame_seconds: f64,
        hold: Option<Hold>,
        held: Vec<HeldWork>,
        characters: Option<CharacterJob>,
    ) -> Result<Step, (Refusal, Vec<HeldWork>)> {
        if held.len() > REQUEST_QUEUE {
            refuse(
                PHYSICS_REQUEST_QUEUE,
                Kind::Hard,
                REQUEST_QUEUE as u64,
                held.len() as u64,
                "physics",
            );
            return Err((Refusal::Full, held));
        }
        let (tx, rx) = mpsc::channel();
        let job = Job::Heartbeat {
            frame_seconds,
            hold,
            reply: HeldReply::new(held, tx),
            characters,
        };
        if let Err((refusal, job)) = self.post_heartbeat(job) {
            let held = match *job {
                Job::Heartbeat { reply, .. } => reply.reclaim(),
                _ => Vec::new(),
            };
            return Err((refusal, held));
        }
        // A job the thread dropped unanswered answers through `HeldReply`'s
        // drop with its held work.
        rx.recv()
            .unwrap_or_else(|_| Err((Refusal::Stopped, Vec::new())))
    }

    /// The one-deep heartbeat path. A second heartbeat waits until the thread
    /// takes the one already waiting. It is not [`Refusal::Full`].
    ///
    /// The refused job comes back boxed. `Job::Heartbeat` has carried a frame's
    /// character work since Q153c, and an unboxed `Result` holding that job is
    /// past the size a `Result` may carry, so the box is what keeps this
    /// signature inside it. The allocation is on the path only a worker that
    /// has already stopped reaches; a frame that posts pays nothing.
    fn post_heartbeat(&self, job: Job) -> Result<(), (Refusal, Box<Job>)> {
        match self.heartbeats.send(job) {
            Ok(()) => {
                self.poke();
                Ok(())
            }
            Err(mpsc::SendError(job)) => Err((Refusal::Stopped, Box::new(job))),
        }
    }

    fn poke(&self) {
        let _ = self.wake.try_send(());
    }

    /// A full channel answers a miss and does not queue. Sending does not wake
    /// the thread: the heartbeat drains this channel.
    fn camera_ray(&self, ray: CameraRay) -> Receiver<CameraReply> {
        let (tx, rx) = mpsc::channel();
        if !crate::camera_ray::supports_ray(self.camera_budget_ms) {
            let _ = tx.send(crate::camera_ray::base_miss());
            return rx;
        }
        let pending = PendingRay { ray, reply: tx };
        match self.camera.try_send(pending) {
            Ok(()) => rx,
            Err(TrySendError::Full(pending)) => {
                refuse(
                    PHYSICS_CAMERA_RAY_BACKLOG,
                    Kind::Hard,
                    CAMERA_RAY_BACKLOG as u64,
                    CAMERA_RAY_BACKLOG as u64 + 1,
                    "physics",
                );
                let _ = pending.reply.send(queue_miss());
                rx
            }
            Err(TrySendError::Disconnected(pending)) => {
                let _ = pending.reply.send(queue_miss());
                rx
            }
        }
    }

    fn sample(&self) -> Result<Pose, Refusal> {
        self.call(|reply| Job::Sample { reply })
    }

    fn script_ray(&self) -> Result<RayReply, Refusal> {
        self.call(|reply| Job::ScriptRay { reply })
    }

    fn arrival_ray(
        &self,
        origin: [f32; 3],
        length: f32,
        count: u32,
    ) -> Result<Vec<crate::LandingHit>, Refusal> {
        self.call(|reply| Job::ArrivalRay {
            origin,
            length,
            count,
            reply,
        })
    }

    fn world_script_ray(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
    ) -> Result<crate::ray_casts::ScriptRayCast, Refusal> {
        self.call(|reply| Job::WorldScriptRay {
            origin,
            direction,
            length,
            count,
            reply,
        })
    }

    fn world_filtered_ray(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
        flags: u32,
    ) -> Result<crate::ray_casts::WorldCast, Refusal> {
        self.call(|reply| Job::WorldFilteredRay {
            origin,
            direction,
            length,
            count,
            flags,
            reply,
        })
    }

    fn actor_ray(
        &self,
        local: u32,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
        flags: u32,
    ) -> Result<crate::ray_casts::WorldCast, Refusal> {
        self.call(|reply| Job::ActorRay {
            local,
            origin,
            direction,
            length,
            count,
            flags,
            reply,
        })
    }

    fn sit_ray(
        &self,
        local: u32,
        camera: [f32; 3],
        offset: [f32; 3],
        av_offset: [f32; 3],
    ) -> Result<crate::sit_ray::SitResponse, Refusal> {
        self.call(|reply| Job::SitRay {
            local,
            camera,
            offset,
            av_offset,
            reply,
        })
    }

    /// [`Physics::sit_ray_post`]'s half of `Share`: the queue post without the
    /// wait. The sender is cloned before the job takes it, so a post that did
    /// not land still answers on the receiver — the frame's record never holds a
    /// job whose reply can never come.
    fn sit_ray_post(
        &self,
        local: u32,
        camera: [f32; 3],
        offset: [f32; 3],
        av_offset: [f32; 3],
    ) -> Receiver<Result<crate::sit_ray::SitResponse, Refusal>> {
        let (tx, rx) = mpsc::channel();
        let job = Job::SitRay {
            local,
            camera,
            offset,
            av_offset,
            reply: tx.clone(),
        };
        match self.try_post(job) {
            Ok(()) => rx,
            Err(refusal) => {
                let _ = tx.send(Err(refusal));
                rx
            }
        }
    }

    fn ray_budget_report(&self) -> Result<crate::ray_budget::RayBudgetReport, Refusal> {
        self.call(|reply| Job::RayBudgetReport { reply })
    }

    fn rez_ray(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        length: f32,
        count: u32,
    ) -> Result<Vec<crate::RezHit>, Refusal> {
        self.call(|reply| Job::RezRay {
            origin,
            direction,
            length,
            count,
            reply,
        })
    }

    fn body(&self, create: bool) -> Result<BodyReply, Refusal> {
        if create {
            self.call(|reply| Job::CreateBody {
                placed: None,
                reply,
            })
        } else {
            self.call(|reply| Job::RemoveBody { reply })
        }
    }

    fn create_placed(&self, placed: crate::body_flags::PlacedBody) -> Result<BodyReply, Refusal> {
        self.call(|reply| Job::CreateBody {
            placed: Some(placed),
            reply,
        })
    }

    fn placed_views(&self) -> Result<Vec<crate::body_flags::StepView>, Refusal> {
        self.call(|reply| Job::ReadPlaced { reply })
    }

    fn edit_body(
        &self,
        index: usize,
        edit: BodyEdit,
    ) -> Result<crate::body_flags::ResizeReply, Refusal> {
        self.call(|reply| Job::EditBody { index, edit, reply })
    }

    fn shape_count(&self, index: usize) -> Result<Option<f32>, Refusal> {
        self.call(|reply| Job::ShapeCount { index, reply })
    }

    fn create_and_drop_system(&self) -> Result<(), NativeError> {
        let (tx, rx) = mpsc::channel();
        if let Err(refusal) = self.try_post(Job::Native { reply: tx }) {
            return Err(NativeError::Refused(refusal));
        }
        match rx.recv() {
            Ok(result) => result,
            Err(_) => Err(NativeError::Refused(Refusal::Stopped)),
        }
    }

    #[cfg(test)]
    fn enqueue_ray(&self) -> Result<Receiver<Result<RayReply, Refusal>>, Refusal> {
        let (tx, rx) = mpsc::channel();
        self.try_post(Job::ScriptRay { reply: tx })?;
        Ok(rx)
    }

    fn call<T>(
        &self,
        job_for: impl FnOnce(Sender<Result<T, Refusal>>) -> Job,
    ) -> Result<T, Refusal> {
        let (tx, rx) = mpsc::channel();
        self.try_post(job_for(tx))?;
        match rx.recv() {
            Ok(result) => result,
            Err(_) => Err(Refusal::Stopped),
        }
    }

    fn try_post(&self, job: Job) -> Result<(), Refusal> {
        match self.requests.try_send(job) {
            Ok(()) => {
                self.poke();
                Ok(())
            }
            Err(TrySendError::Full(_)) => {
                refuse(
                    PHYSICS_REQUEST_QUEUE,
                    Kind::Hard,
                    REQUEST_QUEUE as u64,
                    REQUEST_QUEUE as u64 + 1,
                    "physics",
                );
                Err(Refusal::Full)
            }
            Err(TrySendError::Disconnected(_)) => Err(Refusal::Stopped),
        }
    }
}

fn run(
    mut engine: Engine,
    heartbeats: Receiver<Job>,
    requests: Receiver<Job>,
    camera: Receiver<PendingRay>,
    wake: Receiver<()>,
) {
    enter_owner();
    loop {
        if engine.stopping.load(Ordering::Acquire) {
            drain(&mut engine, &heartbeats, &requests, &camera);
            break;
        }
        if let Some(job) = next_job(&heartbeats, &requests) {
            dispatch(&mut engine, job, &camera);
            continue;
        }
        if wake.recv().is_err() {
            drain(&mut engine, &heartbeats, &requests, &camera);
            break;
        }
    }
}

/// A waiting heartbeat, or else one request. Heartbeats are not behind the
/// request queue.
fn next_job(heartbeats: &Receiver<Job>, requests: &Receiver<Job>) -> Option<Job> {
    if let Ok(job) = heartbeats.try_recv() {
        return Some(job);
    }
    requests.try_recv().ok()
}

fn drain(
    engine: &mut Engine,
    heartbeats: &Receiver<Job>,
    requests: &Receiver<Job>,
    camera: &Receiver<PendingRay>,
) {
    while let Some(job) = next_job(heartbeats, requests) {
        dispatch(engine, job, camera);
    }
    crate::camera_ray::teardown(|| camera.try_recv().ok());
}

/// The scene, the `[Jolt]` values and the budget account one cast reads, all
/// borrowed from the engine the physics thread owns.
fn worker_cast(
    engine: &mut Engine,
) -> (
    Option<&mut RegionScene>,
    CastLimits,
    crate::ray_casts::RayCastAccount<'_>,
) {
    let limits = engine.ray_limits;
    let config = limits.config(engine.clock.frequency());
    (
        engine.scene.as_mut(),
        limits,
        crate::ray_casts::RayCastAccount {
            clock: &*engine.clock,
            budgets: &mut engine.budgets,
            config,
        },
    )
}

/// One `DispatchContacts` call over the reports the ring holds since the last
/// heartbeat, and the collision planes it answers for the avatars it told
/// (Q153e).
///
/// Every `JoltScene.cs` and `ScenePresence.cs` line in this doc is at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, which is where the numbers move;
/// `CollisionFrameTracker.cs` is identical at Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`
/// and so carries no pin of its own.
///
/// The pin runs `DispatchContacts` from inside `ReportStep` (`JoltScene.cs`
/// 3219), which `Simulate` calls once per heartbeat after the step and the two
/// drains (`3203-3215`), and `ScenePresence.PhysicsCollisionUpdate` then reads
/// the set the dispatch built for one avatar to choose its plane
/// (`ScenePresence.cs` 5718-5743). This is the same order on the same thread:
/// the step has run, the characters are drained and the contacts the step pushed
/// are in the ring.
///
/// **The reports are drained once per heartbeat and not once per substep, and
/// `merge_substeps` is true because of that.** `Simulate`'s substepping path
/// accumulates `contactCount` over its steps, ORs their overflow flags and
/// passes `mergeSubsteps: true` (`JoltScene.cs` 3290-3300), so the buffer holds
/// every step's reports and a pair several steps reported is deduplicated by its
/// two child ids and counted once (`3455-3462`). Ferroan's ring is drained the
/// same way, so the same flag is the faithful one; the single-step path passes
/// `false` (3034), and deduplicating one step's reports changes nothing, since a
/// pair appears once per step.
///
/// `overflow` is false, and that is a recorded divergence and not an oversight.
/// The pin passes `r.ContactBufferOverflowed`, and on an overflowed frame
/// `EndFrame` ends nobody (`CollisionFrameTracker.cs` 189-201), so no avatar's
/// plane is reset. Ferroan's step result carries no such flag — `Step` holds the
/// count, the totals and the dilation and nothing else — and its ring counts a
/// drop as `physics.contacts` instead of telling the caller. docs/found/Q153e.md
/// records it.
///
/// `capacity` is [`CONTACT_RING_CAP`], the ring's own cap and therefore the
/// outside bound on what one drain can return: a production frame admits every
/// report it is given, and the dispatch's `physics.contacts` count can only fire
/// if the ring ever holds more than its cap, which it cannot.
///
/// The actors are both halves of the pin's frame map: the scene's characters
/// ([`RegionScene::frame_avatars`]) and the prims this frame's ids resolve to
/// ([`RegionScene::frame_prims`]), which is what lets a continuing pair be
/// reported at all.
///
/// The whole [`crate::FrameOutput`] leaves this, and not the planes alone
/// (Q842b1, P4.20d2a). Q842a left the dispatch's sends to be dropped every
/// heartbeat, because the pin's next step — `SceneObjectPart.PhysicsCollision`,
/// the part door — was not ported and a delivery had nowhere to go. It is now:
/// the frame drains [`Physics::collision_deliveries`] on its own tick and runs
/// the door over each one, so `sends` is what a prim's script event is built
/// from and the dispatch costs a region with nothing to tell one drain of an
/// empty ring and an actor list none of whose members is subscribed.
///
/// **A heartbeat that took no step dispatches nothing** (Q842b1, the review of
/// `99f3f6325e`). `Simulate` adds the heartbeat to `SimTime` (`JoltScene.cs`
/// 2793 at Pin9) and then hands it to `SimulateSubsteps`, which returns at 3117
/// when the accumulator took no step — before `ReportStep` (3154) and so before
/// `DispatchContacts` (3076) — with the pin's own reason on that line: "nothing
/// stepped: no reports, and no collision_end for contacts that were not
/// re-checked". An empty dispatch over a live contact ends it, and a contact
/// that was not re-checked has not ended, so the tracker keeps the frame it last
/// built and the part keeps the land state the frame gave it. The clock still
/// advances here, because the pin advanced it at 2793 before the branch. `steps`
/// is the count the accumulator handed out; the single-step path always steps
/// once and always reports (`StepOnce`, 2880-2892, whose `ReportStep` at 2891 is
/// unconditional), so it never passes zero.
fn dispatch_collisions(engine: &mut Engine, frame_seconds: f64, steps: i32) -> crate::FrameOutput {
    let Some(scene) = engine.scene.as_mut() else {
        // A worker that holds no region scene pushed no contact, so there is
        // nothing to dispatch and nobody to tell.
        return crate::FrameOutput::default();
    };
    engine.simulate_time += frame_seconds.max(0.0);
    if steps <= 0 {
        return crate::FrameOutput::default();
    }
    // The drain and the dispatch form are one read and one map over it, and the
    // reports themselves are kept for [`Physics::scene_contacts`] rather than
    // dropped with the form (Q842b1). Every heartbeat drains now, so a door that
    // reads the ring after a step would otherwise always find it empty; what the
    // drain took is therefore held until a reader takes it, in push order and
    // bounded by the ring's own cap, which is the bound that door documents.
    let (reports, contacts) = report_forms(scene);
    hold_unread(&mut engine.last_reports, reports);
    dispatch_frame(scene, &mut engine.sets, contacts, engine.simulate_time)
}

/// Keep one heartbeat's drained reports for the door that has not taken them
/// yet, in push order and bounded by `CONTACT_RING_CAP` — the ring's own cap and
/// the bound [`Physics::scene_contacts`] documents (Q842b1).
///
/// The bound is the ring's because the reports came out of it. The end refused is
/// the ring's too: `ReportRing::push` counts and drops the newest report a full
/// ring cannot take, and this hold refuses and counts the newest past its cap for
/// the same reason, so a reader that arrives late gets the reports in push order
/// up to the cap.
///
/// The count is `physics.contact-hold` and not `physics.contacts`. That id counts
/// a report the *engine* could not keep, past a buffer the pin sizes; this one
/// counts a report no reader has taken, and the two have different causes and
/// different remedies. Sharing the id would turn the ring's readout into a
/// permanent report for every region that has any contact at all and never opens
/// the door, which is worse than the silent discard it replaces. A region that
/// never reads the door reaches the cap and then refuses every report after it,
/// once per heartbeat, throttled to one line per interval by the diagnostics
/// helper's own rate; what it retains stops at the cap, and the readout says
/// which of the two bounds was reached.
fn hold_unread(held: &mut Vec<crate::SceneContactReport>, reports: Vec<crate::SceneContactReport>) {
    let cap = super::native::CONTACT_RING_CAP;
    let room = cap.saturating_sub(held.len());
    let refused = reports.len().saturating_sub(room);
    if refused > 0 {
        drop_bound(
            PHYSICS_CONTACT_HOLD,
            Kind::Hard,
            cap as u64,
            (cap as u64).saturating_add(u64::try_from(refused).unwrap_or(u64::MAX)),
            "physics.contact-hold",
        );
    }
    held.extend(reports.into_iter().take(room));
}

/// The ring's reports and the dispatch's form of them, from one drain
/// (`SceneContactReport::dispatch_form` per report), so the shipping path and
/// the tests read the same pair and cannot drift apart.
fn report_forms(
    scene: &mut RegionScene,
) -> (Vec<crate::SceneContactReport>, Vec<crate::ContactReport>) {
    let reports = scene.drain_contacts();
    let contacts = reports
        .iter()
        .map(crate::SceneContactReport::dispatch_form)
        .collect();
    (reports, contacts)
}

/// The ring's reports in the dispatch's own form: one drain per heartbeat, so a
/// pair several substeps reported arrives once and the dispatch deduplicates it
/// by its two child ids. [`dispatch_collisions`] carries the pin's
/// `mergeSubsteps` reading this follows.
///
/// The shipping path reaches this pair through [`report_forms`] and keeps the
/// reports beside the form; `the_frame_names_the_parts_a_contact_reports` and
/// `the_cost_of_a_region_of_resting_objects` in `native.rs` call this wrapper
/// beside [`dispatch_frame`], so the sequence the shipping path runs is
/// the sequence a test reads and a mutation in either half cannot pass for
/// green. It is test-only because since Q842b1 the worker drains on every
/// heartbeat and a production caller would find the ring empty.
#[cfg(test)]
pub(crate) fn contact_reports(scene: &mut RegionScene) -> Vec<crate::ContactReport> {
    report_forms(scene).1
}

/// One `DispatchContacts` call over the reports `report_forms` drained:
/// the frame's ids, the actor list they resolve to beside the avatars, and the
/// dispatch itself.
///
/// `_frameIds` (`JoltScene.cs` 3420-3435, Pin10) is built before `BeginFrame`,
/// so it reads the tracker's own last-frame state beside this frame's reports,
/// and `_framePrims` (3436-3442) resolves it against the placed parts. Both
/// lists go in as one actor map, because the dispatch's lookups read the pin's
/// two maps through one `TryGetValue` each.
///
/// `now` is the time the worker has simulated, which is what the pin's tracker
/// reads for the 0.13 s repeat window (`CollisionFrameTracker.cs` 45).
pub(crate) fn dispatch_frame(
    scene: &mut RegionScene,
    sets: &mut crate::collision::ActorSets,
    contacts: Vec<crate::ContactReport>,
    now: f64,
) -> crate::FrameOutput {
    let ids = sets.frame_ids(&contacts);
    let mut actors = scene.frame_avatars();
    actors.extend(scene.frame_prims(&ids));
    sets.dispatch(&crate::FrameInput {
        time: now,
        merge_substeps: true,
        overflow: false,
        capacity: super::native::CONTACT_RING_CAP,
        actors,
        contacts,
    })
}

fn dispatch(engine: &mut Engine, job: Job, camera: &Receiver<PendingRay>) {
    match job {
        Job::Heartbeat {
            frame_seconds,
            hold,
            mut reply,
            characters,
        } => {
            // The frame's characters first, before anything this heartbeat
            // steps or casts: `CreateAvatar` and `RemoveAvatar` run outside
            // `Simulate` on the login and leave threads (`JoltScene.cs`
            // 1157-1231), `PushMovement` runs from `ScenePresence.Update`
            // before it (`JoltCharacter.cs` 239-248) and the `AbsolutePosition`
            // setter's `SetCharacterTransform` runs on the teleport thread
            // (`ScenePresence.cs` 829-843). So by the time the pin steps, every
            // character it steps already holds this frame's intent, its placed
            // position and the push the create made behind itself. A heartbeat
            // with no characters leaves this alone, and the answer the frame gets
            // back carries the creates' handles with the states, so the owner
            // learns both from the one wait (Q153c).
            let character_job = characters;
            // Q909's second FIX: the record's per-step capture is asked for on
            // the character job, because the frame that owns the record is the
            // only reader of it. A heartbeat with no character job leaves the
            // scene's flag off, so nothing is captured for nobody to read.
            let record_steps = character_job.as_ref().is_some_and(|job| job.work.record);
            let mut character_answer = match character_job.as_ref() {
                Some(job) => match engine.scene.as_mut() {
                    Some(scene) => scene.apply_character_work(&job.work),
                    None => CharacterAnswer::default(),
                },
                None => CharacterAnswer::default(),
            };
            // `backend.BeginRayCastBudget()` is the first thing `Simulate` does
            // (`JoltScene.cs` 2794), before the linkset drain and the camera
            // rays, and at every `PhysicsStepRate`: both budgets' spent time and
            // the combined total start again, so a cast the last heartbeat
            // refused is admitted here.
            engine.budgets.begin_heartbeat();
            let held = reply.take_held();
            // `DrainDirtyLinksets` runs before `DrainCameraRays` and the step
            // (`JoltScene.cs` 2802–2803): a link or a delink recorded since the
            // last heartbeat welds or releases here, so a ray this heartbeat
            // casts meets the compound or the parts the recording has them in.
            if let Some(scene) = engine.scene.as_mut() {
                scene.drain_dirty_links();
            }
            // `DrainCameraRays` runs before the pending activation and the
            // step (`JoltScene.cs` 2803 and 3110), so each ray is cast against
            // the region scene as the last heartbeat left it.
            let start = Instant::now();
            let budget_ms = engine.camera_budget_ms;
            let limits = engine.ray_limits;
            let scene = &mut engine.scene;
            let budgets = &mut engine.budgets;
            let config = limits.config(engine.clock.frequency());
            let mut account = crate::ray_casts::RayCastAccount {
                clock: &*engine.clock,
                budgets,
                config,
            };
            crate::camera_ray::drain(
                || camera.try_recv().ok(),
                budget_ms,
                || i64::try_from(start.elapsed().as_nanos()).unwrap_or(i64::MAX),
                1_000_000_000,
                |ray| crate::camera_ray::cast(scene.as_mut(), ray, limits, &mut account),
            );
            if let Some(hold) = hold {
                pause(&hold, &engine.stopping);
            }
            // Rays and new bodies land before the step, as DrainCameraRays
            // and DrainPendingActivation do. A zero step still drains.
            // The drop box is placed only for the stock scenario, then read
            // after the backend step into a fixed-size cache.
            engine.place_stock_box();
            let bodies = accept_held(engine, held);
            let mut step = engine.take_steps(frame_seconds);
            let owner_dt = engine.step_seconds();
            // `JoltScene.cs` 2818 (single step) and 3115–3116 (substepping):
            // the step length and the push scale the prim-level force paths
            // divide by are stored at the top of every heartbeat's Simulate —
            // before the vehicle and script forces and before the backend
            // step, and before the substepping path checks whether any step
            // ran. `frame_seconds as f32` is the `Simulate` argument.
            let step_dt = engine
                .accumulator
                .as_ref()
                .map(SubstepAccumulator::step_seconds);
            if let Some(scene) = engine.scene.as_mut() {
                scene.note_step_timing(frame_seconds as f32, step_dt);
            }
            if step.count > 0 {
                // JoltScene.cs 3148 counts the heartbeat once it has taken a step,
                // and IsRegionLoading is that count at zero.
                engine.owner.mark_stepped();
            }
            if engine.owner.has_target() {
                if step.count <= 0 {
                    engine.owner.simulate(0, owner_dt);
                } else {
                    let mut pairs = std::collections::BTreeSet::new();
                    engine.owner.step_supports(owner_dt * step.count as f32);
                    for _ in 0..step.count {
                        engine.owner.drive_scene(owner_dt, &mut pairs);
                    }
                    engine.owner.publish_scores(&pairs);
                }
            } else {
                engine.owner.simulate(step.count, owner_dt);
            }
            let dt = engine
                .accumulator
                .as_ref()
                .map_or(frame_seconds as f32, SubstepAccumulator::step_seconds);
            let result = match engine.scene.as_mut() {
                Some(scene) if dt.is_finite() && dt > 0.0 => {
                    // Set before every advance and to `false` on every heartbeat
                    // that carries no character job, so the scene's flag never
                    // outlives the heartbeat that asked for it.
                    scene.set_step_record(record_steps);
                    // `frame_seconds as f32` is the `Simulate` argument the pin
                    // carries down to `ReportStep` as `timeStep`
                    // (`JoltScene.cs` 3300, Pin10) and on to `ApplyStepState`'s
                    // `StepAcceleration` divisor (3199), which is the whole
                    // heartbeat and not the `n * dt` the backend actually drained
                    // (3299 — `DrainCoversSeconds`, used only at 710 and 998).
                    scene
                        .advance(step.count, dt, frame_seconds as f32, engine.collision_steps)
                        .map_err(|_| Refusal::Simulation)
                }
                _ => Ok(()),
            };
            engine.remember_stock_box();
            step.stock_box = engine.stock_cache;
            reply_held_bodies(engine, bodies);
            // The character drain, after the body drain above and before the
            // pose reply, which is the order `JoltScene.ReportStep` runs it in
            // (`JoltScene.cs` 3203-3215, called from `Simulate` at 3300): the
            // backend stepped every `CharacterVirtual` before `_system.Update`
            // and filled the character buffer, and the scene reads it here so
            // the avatar sees the new transform in the same reply as the pose.
            // Riding this job is what keeps a frame that owns characters on the
            // one wait it makes today (Q153c). A heartbeat that did not ask for
            // the characters leaves it alone, so the readouts the crate's own
            // tests take after a step are untouched.
            if character_job.is_some() {
                // Q909's second FIX, first half: the count the record's `step=`
                // advances by, which is the number of backend steps this
                // heartbeat ran and not the number of drains. It is set whether
                // or not the record is on, because the counter is counted
                // whether or not the record is on, and a run that switches the
                // record on mid-life starts at the steps this region already
                // ran.
                character_answer.steps_run = step.count;
                // The steps before the last one, taken before the drain so the
                // two halves of one heartbeat's record arrive in the order they
                // were captured.
                character_answer.step_records = match engine.scene.as_mut() {
                    Some(scene) => scene.take_step_records(),
                    None => Vec::new(),
                };
                character_answer.states = match engine.scene.as_mut() {
                    Some(scene) => scene.drain_characters().unwrap_or_default(),
                    None => Vec::new(),
                };
            }
            // `DispatchContacts` runs on every heartbeat and not only on the one
            // that carries characters (Q842b1, P4.20d2a). The pin's step has no
            // avatar in it: `ReportStep` calls it unconditionally
            // (`JoltScene.cs` 3076 at Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`,
            // the same `ReportStep` that drains the characters at 3060-3072), and a
            // region with no presence in it still has prims resting on prims whose
            // continuing `collision` the tracker's 0.13 s window lets through.
            // Q153e hung this call on the character job because the plane was its
            // only reader and the plane rode that job's post; the deliveries have a
            // post of their own now, so the call leaves the job and the job reads
            // what it still needs. It still runs after the step and the two drains
            // and before the frame reads the answer, which is the pin's order.
            // "Every heartbeat" is every heartbeat that stepped: the pin's
            // `SimulateSubsteps` returns at `JoltScene.cs` 3117 at Pin9 on a
            // heartbeat whose accumulator handed out no step, before `ReportStep`
            // (3154) and so before `DispatchContacts` (3076), so `step.count` goes
            // in and a heartbeat that stepped nothing dispatches nothing and keeps
            // the tracker's last frame. An avatar this heartbeat did not tell keeps
            // the plane it had.
            let dispatched = dispatch_collisions(engine, frame_seconds, step.count);
            if let Some(job) = character_job {
                // `DispatchContacts` (Q153e), which is where an avatar's collision
                // plane comes from: it runs before the frame reads the answer, so
                // the plane rides this one post with the states and the frame still
                // waits once. See [`dispatch_collisions`] for the pin's order and
                // for the divergences it records.
                character_answer.planes = dispatched.planes;
                let _ = job.answer.send(character_answer);
            }
            // The deliveries cross on their own bounded post and the worker never
            // waits on it: the frame drains [`Physics::collision_deliveries`] on
            // its own tick, so a frame that is behind reads what is there and a
            // region whose worker has stopped reads nothing. A full post drops the
            // newest delivery — the one the frame would have read last — and the
            // count is reported once for the heartbeat, the shape
            // `physics.contacts` gives the contact ring behind this one. A closed
            // post is not an overflow and is not counted: [`Physics::drop`] sets
            // the stop flag, detaches this thread and takes the receiving half
            // with it, and a heartbeat the region had already posted still runs
            // to this send loop against a receiver that is gone. Nobody will read
            // those deliveries — the region went away with its frame — so they
            // are dropped in silence, the same distinction `Share::camera_ray`
            // and `Share::try_post` draw between a full post and a closed one.
            let mut dropped = 0u64;
            for send in dispatched.sends {
                match engine.collision_sink.try_send(send) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) => dropped += 1,
                    Err(TrySendError::Disconnected(_)) => {}
                }
            }
            if dropped > 0 {
                drop_bound(
                    PHYSICS_COLLISION_DELIVERIES,
                    Kind::Hard,
                    COLLISION_DELIVERIES as u64,
                    COLLISION_DELIVERIES as u64 + dropped,
                    "physics",
                );
            }
            reply.answer(result.map(|()| step));
        }
        Job::Sample { reply } => {
            // The step that was running has already finished: this thread
            // dispatches one job at a time, and a sample waits behind it.
            let _ = reply.send(Ok(engine.pose()));
        }
        Job::ScriptRay { reply } => {
            debug_assert!(on_physics_thread());
            let _ = reply.send(Ok(RayReply { hit: false }));
        }
        Job::ArrivalRay {
            origin,
            length,
            count,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            // The gone region scene and a cast the budget refuses or cuts
            // short both answer no hits, as the five-argument entry gives
            // them (`JoltScene.cs` 2283–2284, `RayCasts.cs` 320–330).
            let scene = engine.scene.as_mut();
            let limits = engine.ray_limits;
            let config = limits.config(engine.clock.frequency());
            let mut account = crate::ray_casts::RayCastAccount {
                clock: &*engine.clock,
                budgets: &mut engine.budgets,
                config,
            };
            let hits = crate::landing_ray::landing_cast(
                scene,
                origin,
                length,
                count,
                limits,
                &mut account,
            );
            let _ = reply.send(Ok(hits));
        }
        Job::RezRay {
            origin,
            direction,
            length,
            count,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            // The same two answers as the arrival ray: the gone region scene
            // and a cast the budget refuses or cuts short both answer no
            // hits, as the five-argument entry gives them (`JoltScene.cs`
            // 2283–2284, `RayCasts.cs` 320–330).
            let (scene, limits, mut account) = worker_cast(engine);
            let hits = crate::rez_ray::rez_cast(
                scene,
                origin,
                direction,
                length,
                count,
                limits,
                &mut account,
            );
            let _ = reply.send(Ok(hits));
        }
        Job::WorldScriptRay {
            origin,
            direction,
            length,
            count,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            let (scene, limits, mut account) = worker_cast(engine);
            // The four-argument caller is told a cast the region had no time left
            // for, or that ran out of it, as Second Life's
            // `RCERR_CAST_TIME_EXCEEDED`; the hits of a cast that did not run are
            // not reported (`JoltScene.cs` 2262–2264 and 2278–2279).
            let cast = crate::ray_casts::raycast_world_script(
                scene,
                origin,
                direction,
                length,
                count,
                limits,
                &mut account,
            );
            let _ = reply.send(Ok(cast));
        }
        Job::WorldFilteredRay {
            origin,
            direction,
            length,
            count,
            flags,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            let (scene, limits, mut account) = worker_cast(engine);
            let cast = crate::ray_casts::raycast_world_filtered(
                scene,
                origin,
                direction,
                length,
                count,
                flags,
                limits,
                &mut account,
            );
            let _ = reply.send(Ok(cast));
        }
        Job::ActorRay {
            local,
            origin,
            direction,
            length,
            count,
            flags,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            let (scene, limits, mut account) = worker_cast(engine);
            let cast = crate::ray_casts::raycast_actor(
                scene,
                local,
                origin,
                direction,
                length,
                count,
                flags,
                limits,
                &mut account,
            );
            let _ = reply.send(Ok(cast));
        }
        Job::SitRay {
            local,
            camera,
            offset,
            av_offset,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            let (scene, limits, mut account) = worker_cast(engine);
            let answer = crate::sit_ray::sit_scene(
                scene,
                local,
                camera,
                offset,
                av_offset,
                limits,
                &mut account,
            );
            let _ = reply.send(Ok(answer));
        }
        Job::RayBudgetReport { reply } => {
            debug_assert!(on_physics_thread());
            let _ = reply.send(Ok(engine.budget_report()));
        }
        Job::CreateBody { placed, reply } => {
            debug_assert!(on_physics_thread());
            let result = if let Some(placed) = placed {
                match engine.owner.insert(placed) {
                    Ok(_) => Ok(BodyReply { changed: true }),
                    Err(crate::body_flags::InsertError::Full(full)) => {
                        refuse(
                            ferroan_diag::PHYSICS_MAX_BODIES,
                            Kind::Hard,
                            full.configured,
                            full.observed,
                            "physics.bodies",
                        );
                        Err(Refusal::Capacity)
                    }
                    Err(crate::body_flags::InsertError::Backend) => {
                        Ok(BodyReply { changed: false })
                    }
                }
            } else {
                Ok(BodyReply { changed: false })
            };
            let _ = reply.send(result);
        }
        Job::RemoveBody { reply } => {
            debug_assert!(on_physics_thread());
            let removed = engine.owner.len();
            let changed = engine.owner.remove_last();
            if changed {
                engine.forget_stock_at(removed.saturating_sub(1));
            }
            let _ = reply.send(Ok(BodyReply { changed }));
        }
        Job::ReadPlaced { reply } => {
            debug_assert!(on_physics_thread());
            let _ = reply.send(Ok(engine.owner.observed_views()));
        }
        Job::PlacedGravity { index, reply } => {
            debug_assert!(on_physics_thread());
            let _ = reply.send(Ok(engine.owner.gravity_factor(index)));
        }
        Job::PlacedGravitySet {
            index,
            factor,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            let wrote = engine.owner.set_gravity_factor(index, factor);
            let _ = reply.send(Ok(wrote));
        }
        Job::PlacedAngular {
            index,
            angular,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            let wrote = engine.owner.script_angular_velocity(index, angular);
            let _ = reply.send(Ok(wrote));
        }
        Job::ArmTarget {
            index,
            settings,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            let armed = engine.owner.arm_at(index, settings);
            let _ = reply.send(Ok(armed));
        }
        Job::CommandTarget {
            index,
            command,
            reply,
        } => {
            debug_assert!(on_physics_thread());
            let applied = engine.owner.command_at(index, command);
            let _ = reply.send(Ok(applied));
        }
        Job::TargetFlags { index, reply } => {
            debug_assert!(on_physics_thread());
            let _ = reply.send(Ok(engine.owner.target_flags_at(index)));
        }
        Job::Scene(work) => work(engine),
        Job::Native { reply } => {
            let result = PhysicsSystem::new().map(drop);
            let _ = reply.send(result);
        }
        #[cfg(test)]
        Job::Work { work, done } => {
            debug_assert!(on_physics_thread());
            work();
            let _ = done.send(());
        }
        Job::EditBody { index, edit, reply } => {
            debug_assert!(on_physics_thread());
            let result = match edit {
                BodyEdit::Size(size) => engine.owner.set_size(index, size),
                BodyEdit::Position(position) => engine.owner.set_position(index, position),
                BodyEdit::Sphere => engine.owner.set_sphere(index),
                BodyEdit::Rotation(rotation) => engine.owner.set_rotation(index, rotation),
                BodyEdit::HoldStill(held) => engine.owner.set_held(index, held),
                BodyEdit::Physical(physical) => engine.owner.set_physical(index, physical),
                BodyEdit::Link {
                    position,
                    rotation,
                    size,
                } => engine.owner.link_part(index, position, rotation, size),
                BodyEdit::LinkedSize { part, size } => {
                    engine.owner.set_linked_size(index, part, size)
                }
            };
            let _ = reply.send(Ok(result));
        }
        Job::ShapeCount { index, reply } => {
            debug_assert!(on_physics_thread());
            let _ = reply.send(Ok(engine.owner.shape_count(index)));
        }
    }
}

/// One body accepted before the step. The reply waits for the post-step view.
struct HeldBody {
    index: usize,
    reply: Sender<Result<crate::body_flags::StepView, Refusal>>,
}

/// Answer every held ray, and insert every held body, before the step.
///
/// A ray misses: this owner does not cast. A full table refuses that body
/// through `physics.max-bodies` and stores nothing. A backend refusal answers
/// [`Refusal::Stopped`] and stores nothing.
fn accept_held(engine: &mut Engine, held: Vec<HeldWork>) -> Vec<HeldBody> {
    let mut accepted = Vec::new();
    for work in held {
        match work {
            HeldWork::Ray(reply) => {
                let _ = reply.send(Ok(RayReply { hit: false }));
            }
            HeldWork::Body { placed, reply } => match engine.owner.insert(placed) {
                Ok(_) => {
                    accepted.push(HeldBody {
                        index: engine.owner.len().saturating_sub(1),
                        reply,
                    });
                }
                Err(crate::body_flags::InsertError::Full(full)) => {
                    refuse(
                        ferroan_diag::PHYSICS_MAX_BODIES,
                        Kind::Hard,
                        full.configured,
                        full.observed,
                        "physics.bodies",
                    );
                    let _ = reply.send(Err(Refusal::Capacity));
                }
                Err(crate::body_flags::InsertError::Backend) => {
                    let _ = reply.send(Err(Refusal::Stopped));
                }
            },
        }
    }
    accepted
}

/// The view after the step. A missing index is [`Refusal::Stopped`].
fn reply_held_bodies(engine: &Engine, bodies: Vec<HeldBody>) {
    let views = engine.owner.views();
    for body in bodies {
        let result = match views.get(body.index).copied() {
            Some(view) => Ok(view),
            None => Err(Refusal::Stopped),
        };
        let _ = body.reply.send(result);
    }
}

fn pause(hold: &Hold, stopping: &AtomicBool) {
    let _ = hold.entered.send(());
    loop {
        if hold.release.try_recv().is_ok() {
            return;
        }
        if stopping.load(Ordering::Acquire) {
            let _ = hold.saw_stop.send(());
            let _ = hold.proceed.recv();
            return;
        }
        std::thread::park_timeout(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The nesting witness's wall limit, and nothing outside the witness uses
    // it, so it is imported here and not at the top of the file, where a build
    // without `cfg(test)` compiles the test module away and calls the import
    // unused.
    use ferroan_diag::PHYSICS_HANG_WITNESS_WALL;
    use std::sync::mpsc::TryRecvError;
    use std::thread;
    use std::time::Instant;

    fn fixture() -> serde_json::Value {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/jolt/substeps.json");
        let text = std::fs::read_to_string(&path).expect("substeps fixture");
        serde_json::from_str(&text).expect("substeps json")
    }

    fn hex_u64(text: &str) -> u64 {
        u64::from_str_radix(text, 16).expect("hex")
    }

    fn hex_u32(text: &str) -> u32 {
        u32::from_str_radix(text, 16).expect("hex")
    }

    #[test]
    fn the_frame_tick_reads_the_pose_after_the_heartbeat() {
        let doc = fixture();
        let sequence = doc.get("sequence").expect("sequence");
        let heartbeat = f64::from_bits(hex_u64(
            sequence
                .get("heartbeat_f64_bits")
                .and_then(|value| value.as_str())
                .expect("bits"),
        ));
        let rate = f32::from_bits(hex_u32(
            sequence
                .get("rate_hz_bits")
                .and_then(|value| value.as_str())
                .expect("rate"),
        ));
        assert_eq!(rate.to_bits(), 0x4234_0000);
        assert_eq!(0.0909f32.to_bits(), 0x3dba_29c7);
        assert_eq!(heartbeat.to_bits(), f64::from(0.0909f32).to_bits());
        let physics = Physics::for_frame(0.0909).expect("thread");
        assert_eq!(physics.heartbeat_seconds().to_bits(), 0.0909f32.to_bits());
        assert_eq!(physics.effective_rate().to_bits(), rate.to_bits());
        let before = physics.sample().expect("sample before");
        assert!(!before.ready);
        let counts = sequence
            .get("counts")
            .and_then(|value| value.as_array())
            .expect("counts");
        assert_eq!(counts.len(), 1000);
        let fours = counts
            .iter()
            .filter(|count| count.as_i64() == Some(4))
            .count();
        let fives = counts
            .iter()
            .filter(|count| count.as_i64() == Some(5))
            .count();
        assert_eq!(fours, 910);
        assert_eq!(fives, 90);
        let mut total = 0i64;
        for count in counts {
            let expected = i32::try_from(count.as_i64().expect("count")).expect("i32");
            let pose = physics.frame_tick(heartbeat).expect("tick");
            total += i64::from(expected);
            assert!(pose.ready);
            assert_eq!(pose.last_count, expected);
            assert_eq!(pose.total_steps, total);
        }
        assert_eq!(total, 4090);
    }

    #[test]
    fn the_reader_uses_the_heartbeat_it_was_given() {
        let text = "[Startup]\nphysics = Jolt\nFrameTime = 0.0909\n[Jolt]\nPhysicsStepRate = 45\n";
        let config = Config::parse(text).expect("ini");
        let slow = Physics::start(&config, 0.01).expect("slow");
        assert_eq!(slow.heartbeat_seconds().to_bits(), 0.01f32.to_bits());
        assert_eq!(slow.effective_rate(), 0.0);
        let step = slow.heartbeat(f64::from(0.01f32)).expect("one step");
        assert_eq!(step.count, 1);
        assert_eq!(step.heartbeat_seconds.to_bits(), 0.01f32.to_bits());
        let region = Physics::start(&config, 0.0909).expect("region");
        assert_eq!(region.effective_rate().to_bits(), 45.0f32.to_bits());
        let step = region.heartbeat(f64::from(0.0909f32)).expect("four");
        assert_eq!(step.count, 4);
    }

    #[test]
    fn a_sample_during_the_step_waits_for_the_post_step_pose() {
        let physics = Physics::for_frame(0.0909).expect("thread");
        let share = physics.share.clone();
        let (hold, gates) = hold_pair();
        let worker = thread::spawn(move || share.heartbeat(f64::from(0.0909f32), Some(hold)));
        gates
            .entered
            .recv_timeout(Duration::from_secs(2))
            .expect("entered");
        let sampler = physics.share.clone();
        let (done_tx, done_rx) = mpsc::channel();
        let helper = thread::spawn(move || {
            let _ = done_tx.send(sampler.sample());
        });
        assert!(
            matches!(
                done_rx.recv_timeout(Duration::from_millis(50)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ),
            "sample returned while the step was still held"
        );
        gates.release.send(()).expect("release");
        let pose = done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("sample finished")
            .expect("pose");
        assert!(pose.ready);
        assert_eq!(pose.last_count, 4);
        assert_eq!(pose.total_steps, 4);
        helper.join().expect("helper");
        let step = worker.join().expect("worker").expect("step");
        assert_eq!(step.count, 4);
    }

    #[test]
    fn the_257th_caller_is_refused_and_does_not_wait() {
        let physics = Physics::for_frame(0.0909).expect("thread");
        let share = physics.share.clone();
        let (hold, gates) = hold_pair();
        let worker = thread::spawn(move || share.heartbeat(f64::from(0.0909f32), Some(hold)));
        gates
            .entered
            .recv_timeout(Duration::from_secs(2))
            .expect("entered");
        let mut waiting = Vec::with_capacity(REQUEST_QUEUE);
        for _ in 0..REQUEST_QUEUE {
            waiting.push(physics.share.enqueue_ray().expect("queued"));
        }
        let started = Instant::now();
        let extra = physics.share.enqueue_ray();
        let elapsed = started.elapsed();
        assert_eq!(extra.err(), Some(Refusal::Full));
        assert!(elapsed < Duration::from_millis(50), "{elapsed:?}");
        assert!(ferroan_diag::metrics().contains("physics.request-queue"));
        gates.release.send(()).expect("release");
        worker.join().expect("worker").expect("step");
        for rx in waiting {
            let reply = rx.recv_timeout(Duration::from_secs(2)).expect("ray");
            assert_eq!(reply, Ok(RayReply { hit: false }));
        }
    }

    /// The float-on-water forward dispatches. The scene setter it forwards
    /// to is the measured no-op (`PhysicsActor.FloatOnWater`,
    /// `PhysicsActor.cs` 523), and the recording replay drives the scene
    /// seam directly, so the post is the only observable
    /// `Physics::set_scene_prim_float_on_water` has — the access point
    /// P4.G18.4 (Q533) wires. With the worker held mid-step and the request
    /// queue full, the seam must answer the worker's refusal instead of
    /// `Ok(())`: a forward whose body skipped the post would pass every
    /// other float-on-water test and fail here (mutation (e) of the Q575
    /// found record).
    #[test]
    fn the_float_on_water_forward_answers_the_workers_refusal() {
        let physics = Physics::for_frame(0.0909).expect("thread");
        let share = physics.share.clone();
        let (hold, gates) = hold_pair();
        let worker = thread::spawn(move || share.heartbeat(f64::from(0.0909f32), Some(hold)));
        gates
            .entered
            .recv_timeout(Duration::from_secs(2))
            .expect("entered");
        let mut waiting = Vec::with_capacity(REQUEST_QUEUE);
        for _ in 0..REQUEST_QUEUE {
            waiting.push(physics.share.enqueue_ray().expect("queued"));
        }
        // The worker cannot take the post, so the seam answers its refusal.
        let refused = physics
            .set_scene_prim_float_on_water(1, true)
            .expect_err("the full queue refuses the post");
        assert!(
            matches!(refused, NativeError::Refused(Refusal::Full)),
            "{refused:?}"
        );
        gates.release.send(()).expect("release");
        worker.join().expect("worker").expect("step");
        for rx in waiting {
            let reply = rx.recv_timeout(Duration::from_secs(2)).expect("ray");
            assert_eq!(reply, Ok(RayReply { hit: false }));
        }
    }

    #[test]
    fn the_heartbeat_is_served_before_a_full_request_queue() {
        let physics = Physics::for_frame(0.0909).expect("thread");
        let share = physics.share.clone();
        let (hold, gates) = hold_pair();
        let worker = thread::spawn(move || share.heartbeat(f64::from(0.0909f32), Some(hold)));
        gates
            .entered
            .recv_timeout(Duration::from_secs(2))
            .expect("entered");
        let mut waiting = Vec::with_capacity(REQUEST_QUEUE);
        for _ in 0..REQUEST_QUEUE {
            waiting.push(physics.share.enqueue_ray().expect("queued"));
        }
        assert_eq!(physics.share.enqueue_ray().err(), Some(Refusal::Full));
        let second = physics.share.clone();
        let (hold_next, next) = hold_pair();
        let worker_next =
            thread::spawn(move || second.heartbeat(f64::from(0.0909f32), Some(hold_next)));
        assert!(
            matches!(
                next.entered.recv_timeout(Duration::from_millis(50)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ),
            "second heartbeat ran before the held step finished"
        );
        gates.release.send(()).expect("release");
        next.entered
            .recv_timeout(Duration::from_secs(2))
            .expect("heartbeat served before the queued rays");
        assert!(matches!(waiting[0].try_recv(), Err(TryRecvError::Empty)));
        next.release.send(()).expect("release next");
        let first = worker.join().expect("worker").expect("step");
        let followed = worker_next.join().expect("next").expect("step");
        assert_eq!(first.count, 4);
        assert_eq!(followed.count, 4);
        assert_eq!(followed.total_steps, 8);
        for rx in waiting {
            rx.recv_timeout(Duration::from_secs(2))
                .expect("ray")
                .expect("ok");
        }
    }

    #[test]
    fn shutdown_answers_queued_callers_and_does_not_join() {
        let physics = Physics::for_frame(0.0909).expect("thread");
        let share = physics.share.clone();
        let (hold, gates) = hold_pair();
        let worker = thread::spawn(move || share.heartbeat(f64::from(0.0909f32), Some(hold)));
        gates
            .entered
            .recv_timeout(Duration::from_secs(2))
            .expect("entered");
        let mut waiting = Vec::new();
        for _ in 0..4 {
            waiting.push(physics.share.enqueue_ray().expect("queued"));
        }
        let late = physics.share.clone();
        drop(physics);
        gates
            .saw_stop
            .recv_timeout(Duration::from_secs(2))
            .expect("saw stop");
        assert!(matches!(waiting[0].try_recv(), Err(TryRecvError::Empty)));
        gates.proceed.send(()).expect("proceed");
        let step = worker.join().expect("worker").expect("step");
        assert_eq!(step.count, 4);
        for rx in waiting {
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(2)).expect("queued"),
                Ok(RayReply { hit: false })
            );
        }
        // A caller that arrives once the thread has left must be refused
        // without waiting. A post that races the receiver's drop is answered
        // or disconnected, and the next post is the refusal.
        let started = Instant::now();
        let mut answer = late.enqueue_ray();
        while let Ok(rx) = answer {
            let _ = rx.recv_timeout(Duration::from_secs(2));
            answer = late.enqueue_ray();
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "caller still waiting"
            );
        }
        let refused_at = Instant::now();
        assert_eq!(answer.err(), Some(Refusal::Stopped));
        assert!(
            refused_at.saturating_duration_since(started) < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }

    /// Q842b1, first-pass fix: a region dropped while a heartbeat it had
    /// posted is still running must not report the delivery bound. `Drop` sets
    /// the stop flag, detaches this thread and takes the post's receiving half
    /// with it, and the heartbeat already posted runs to its send loop against
    /// a closed channel: the resting wood box below wants contact events, so
    /// that heartbeat's dispatch builds its delivery exactly as the scene
    /// test's twelve heartbeats do, and the delivery meets `Disconnected`. The
    /// region is gone, nobody will read the post, and no overflow happened —
    /// only a full post drops and counts. The warm-up beats prove the setup
    /// delivers before the drop, so this test reddens on an implementation
    /// that counts the closed post too: the false `physics.collision-deliveries`
    /// report is the only thing the two implementations differ in. The other
    /// side of the same counter — the report a full post owes — is witnessed
    /// in another process, `tests/collision_post_overflow.rs`, because the
    /// absence claimed here and the presence fired there would otherwise
    /// collide inside one binary's global cell.
    #[test]
    fn a_region_dropped_mid_heartbeat_reports_no_delivery_overflow() {
        let config = Config::parse("[Jolt]\nPhysicsStepRate = 0").expect("the ini parses");
        let dt = 1.0 / 11.0f32;
        let physics = Physics::start(&config, dt).expect("physics");
        physics
            .set_scene_terrain(&vec![25.0; 256 * 256])
            .expect("the terrain");
        // The box rests 5 cm above the level map and settles inside the window:
        // a box resting on terrain is the ground-only set the tracker never
        // throttles, one delivery per heartbeat, the rate the bound is sized on.
        physics
            .sync_scene_prims(
                Vec::new(),
                vec![crate::ScenePrim {
                    local: 1,
                    shape: crate::ScenePrimShape::Analytic(crate::AnalyticShape::Box {
                        half: [0.5, 0.5, 0.5],
                    }),
                    position: [128.5, 64.5, 25.55],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    sensor: false,
                    phantom: false,
                    physical: true,
                    convex: false,
                    shape_none: false,
                    dynamics: Some(crate::PrimDynamics {
                        density: 1000.0,
                        gravity_modifier: 1.0,
                        buoyancy: 0.0,
                    }),
                    link_root: 1,
                    friction: 0.5,
                    restitution: 0.0,
                    rotation_axis_locks: 0,
                    wants_contact_events: true,
                }],
            )
            .expect("the resting box is placed");
        let mut deliveries = Vec::new();
        let mut total = 0;
        let mut last = 0;
        for _ in 0..12 {
            physics.heartbeat(f64::from(dt)).expect("the beat");
            last = physics.collision_deliveries(&mut deliveries);
            total += last;
            deliveries.clear();
        }
        assert!(total > 0, "the resting box delivered nothing");
        assert!(last > 0, "the resting box stopped delivering");
        // The next heartbeat is held before its step; the region is dropped
        // while it waits, and released once the worker has seen the stop, so
        // its send loop runs against the closed post deterministically.
        let share = physics.share.clone();
        let (hold, gates) = hold_pair();
        let worker = thread::spawn(move || share.heartbeat(f64::from(dt), Some(hold)));
        gates
            .entered
            .recv_timeout(Duration::from_secs(2))
            .expect("entered");
        drop(physics);
        gates
            .saw_stop
            .recv_timeout(Duration::from_secs(2))
            .expect("saw stop");
        gates.proceed.send(()).expect("proceed");
        worker.join().expect("worker").expect("step");
        assert!(
            !ferroan_diag::metrics().contains("physics.collision-deliveries"),
            "the closed post was counted as an overflow"
        );
    }

    /// [`Physics::stop`] leaves the handle answering the refusal a stopped
    /// region answers, and leaves it idempotent: the worker has joined, so the
    /// post after it is the closed channel's refusal and not a race with the
    /// thread's exit. The frame's placement record reads exactly this answer as
    /// "the worker holds nothing I can vouch for", and a scene test drives that
    /// arm through this method.
    #[test]
    fn a_stopped_handle_answers_the_refusal_and_stops_twice() {
        let mut physics = Physics::for_frame(0.0909).expect("thread");
        // A live handle answers, and the call the frame's sync makes is the one
        // this proves about.
        assert_eq!(
            physics.sync_scene_prims(Vec::new(), Vec::new()),
            Ok(0),
            "a live worker answers the sync"
        );
        physics.stop();
        assert_eq!(
            physics
                .sync_scene_prims(Vec::new(), Vec::new())
                .unwrap_err(),
            NativeError::Refused(Refusal::Stopped),
            "the stopped handle refuses the sync"
        );
        assert_eq!(
            physics.scene_prim_states(&[1]).unwrap_err(),
            NativeError::Refused(Refusal::Stopped),
            "and every other scene call with it"
        );
        // A second stop has no handle left to join and changes no answer.
        physics.stop();
        assert_eq!(
            physics
                .sync_scene_prims(Vec::new(), Vec::new())
                .unwrap_err(),
            NativeError::Refused(Refusal::Stopped)
        );
    }

    /// `[Jolt] PhysicsSit` reaches the handle, and the handle is the source the
    /// frame copies into `scene.physics_sit_gate` once at start
    /// (`ferroan-scene`'s `run.rs` 322) — the gate `JoltScene.SitAvatar`
    /// dispatches on (`JoltScene.cs` 2481–2490 at Pin10) and answers 0 with
    /// when it is off. The key absent is the shipped `true`, the default the
    /// config oracle dumps against the pin's own C# reader; an explicit `true`
    /// and `false` each reach the handle as themselves.
    #[test]
    fn the_handle_answers_the_physics_sit_gate_from_the_ini() {
        // The ini `for_frame` builds carries no `[Jolt] PhysicsSit` key.
        let mut physics = Physics::for_frame(0.0909).expect("thread");
        assert!(
            physics.physics_sit(),
            "the key absent is the shipped default, true"
        );
        physics.stop();

        for (raw, wanted) in [("false", false), ("true", true)] {
            let config = Config::parse(&format!(
                "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsSit = {raw}\n"
            ))
            .expect("the ini parses");
            let mut physics = Physics::start(&config, 0.0909).expect("thread");
            assert_eq!(
                physics.physics_sit(),
                wanted,
                "PhysicsSit = {raw} reaches the handle the frame reads"
            );
            physics.stop();
        }
    }

    #[test]
    fn a_refused_system_create_carries_the_refusal() {
        let physics = Physics::for_frame(0.0909).expect("thread");
        let share = physics.share.clone();
        let (hold, gates) = hold_pair();
        let worker = thread::spawn(move || share.heartbeat(f64::from(0.0909f32), Some(hold)));
        gates
            .entered
            .recv_timeout(Duration::from_secs(2))
            .expect("entered");
        let mut waiting = Vec::with_capacity(REQUEST_QUEUE);
        for _ in 0..REQUEST_QUEUE {
            waiting.push(physics.share.enqueue_ray().expect("queued"));
        }
        let refused = physics.create_and_drop_system().expect_err("full");
        assert_eq!(refused, NativeError::Refused(Refusal::Full));
        assert_ne!(refused, NativeError::OffThread);
        gates.release.send(()).expect("release");
        worker.join().expect("worker").expect("step");
        for rx in waiting {
            rx.recv_timeout(Duration::from_secs(2))
                .expect("ray")
                .expect("ok");
        }
        let late = physics.share.clone();
        drop(physics);
        let started = Instant::now();
        loop {
            match late.create_and_drop_system() {
                Err(NativeError::Refused(Refusal::Stopped)) => break,
                Ok(()) | Err(NativeError::Refused(Refusal::Full)) => {}
                Err(error) => panic!("system create returned {error}"),
            }
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "create still waiting"
            );
        }
    }

    #[test]
    fn rays_and_body_requests_are_answered_on_the_thread() {
        let physics = Physics::for_frame(0.0909).expect("thread");
        assert_eq!(physics.script_ray(), Ok(RayReply { hit: false }));
        // The worker has no region scene yet: the arrival ray answers no hits.
        assert_eq!(
            physics.arrival_ray([128.0, 128.0, 300.0], 275.0, 30),
            Ok(Vec::new())
        );
        assert_eq!(physics.create_body(), Ok(BodyReply { changed: false }));
        assert_eq!(physics.remove_body(), Ok(BodyReply { changed: false }));
        let placed = crate::PlacedBody {
            flags: crate::FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [80.0, 40.0, 30.5],
            half: [0.5, 0.5, 0.5],
        };
        assert_eq!(
            physics.create_placed(placed),
            Ok(BodyReply { changed: true })
        );
        physics.heartbeat(f64::from(0.0909f32)).expect("step");
        let views = physics.placed_views().expect("views");
        assert_eq!(views.len(), 1);
        assert!(views[0].awake);
        assert!(!views[0].pending);
        assert!(views[0].position[2] < 30.5);
        assert_eq!(views[0].events, 0);
        assert!(!views[0].subscribed);
    }

    /// Q903: with a body armed as a target the physics thread takes the one
    /// process-wide lock twice in a heartbeat — once inside the targeted step
    /// and once inside the scene's own step — and the two run one after the
    /// other. This drives both through the real heartbeat, which is the only
    /// production caller of the targeted step. The lock is not reentrant, so a
    /// nesting would not answer with an error: the region would stop. Returning
    /// at all, and the body having moved, is the witness.
    ///
    /// `NEST_LIMIT` bounds the run, because the witness has no other failure
    /// mode than a hang. A nesting stops the physics thread on the lock it
    /// already holds, and every call below posts a job and waits for its reply,
    /// so the test stops waiting too and no Rust code can interrupt either. The
    /// watchdog reports the hit as `physics.hang-witness-wall`
    /// (`docs/limits/physics.hang-witness-wall.md`) and ends the process on a
    /// timeout with the cause named, the way
    /// `native::tests::many_threads_create_and_destroy_worlds_while_listeners_step`
    /// ends a create that is spinning inside joltc's system map. It returns when
    /// the sender goes away without signalling, so a failure this test carries
    /// for itself is not buried under a reported hang.
    ///
    /// What that timeout looks like from outside, measured rather than assumed:
    /// the harness captures the process's output and prints a test's capture
    /// only once the test has finished, so a run ended here prints the exit
    /// status and the harness's own note to re-run with `--nocapture`, and the
    /// named cause appears on that re-run. The sibling's watchdog has the same
    /// shape and the same limitation. Ending the run is the point: without the
    /// bound the regression stops the whole test binary, and every physics test
    /// after this one behind the lock the wedged thread holds.
    #[test]
    fn the_targeted_step_and_the_scene_step_do_not_nest_the_one_lock() {
        /// How long the whole test may take before the run is called a hang. Ten
        /// heartbeats of one hovered body finish in well under a second, so this
        /// is far above the healthy wall clock and only ends a stopped one.
        const NEST_LIMIT: Duration = Duration::from_secs(60);

        let (done_tx, done_rx) = mpsc::channel::<()>();
        let start = Instant::now();
        let watchdog = thread::spawn(move || {
            match done_rx.recv_timeout(NEST_LIMIT) {
                Ok(()) => {}
                // The test unwound without signalling, so the failure it is
                // reporting is its own and not a hang.
                Err(mpsc::RecvTimeoutError::Disconnected) => {}
                // Nothing was sent and the limit passed. The physics thread is
                // inside an acquisition of a lock it already holds.
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    refuse(
                        PHYSICS_HANG_WITNESS_WALL,
                        Kind::Hard,
                        NEST_LIMIT.as_secs(),
                        start.elapsed().as_secs(),
                        "physics.hang-witness",
                    );
                    eprintln!(
                        "Q903: this test did not finish within {NEST_LIMIT:?}; the physics \
                         thread stopped answering a posted job, which is what nesting the one \
                         process-wide lock looks like from the caller, and nothing can \
                         interrupt it"
                    );
                    std::process::exit(2);
                }
            }
        });

        let physics = Physics::for_frame(0.0909).expect("thread");
        // The heartbeat steps the scene only if something made it, and without
        // the scene the second acquisition never happens and this test proves
        // nothing about the order.
        assert!(physics.scene_water_height().is_ok());
        let placed = crate::PlacedBody {
            flags: crate::FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [128.0, 128.0, 40.0],
            half: [0.5, 0.5, 0.5],
        };
        assert_eq!(
            physics.create_placed(placed),
            Ok(BodyReply { changed: true })
        );
        let settings = crate::target_body::TargetSettings {
            ground: 10.0,
            span: crate::terrain::GroundSpan::flat(),
            water: 30.0,
            script_gravity: 1.0,
            max_linear_speed: 500.0,
            linear_damping: 0.0,
            angular_damping: 0.05,
            max_angular_speed: 47.12389,
            measure: crate::targets::HoverMeasure::Ground,
            volume_detect: false,
        };
        assert!(physics.arm_target(0, settings).expect("arm"));
        // Arming alone leaves the drive unarmed, and an unarmed drive steps
        // through the fallback that never reaches the listener. A hover command
        // is what arms it, and it asks for the height the body already stands
        // at, so the drive holding it there is what tells the two paths apart:
        // the fallback would let gravity take it.
        assert!(
            physics
                .command_target(
                    0,
                    crate::target_body::TargetCommand::Hover {
                        height: 30.0,
                        tau: 0.1,
                        repel: false,
                        water: None,
                    }
                )
                .expect("hover")
        );
        for _ in 0..10 {
            physics
                .heartbeat(f64::from(0.0909f32))
                .expect("the targeted step and the scene step both returned");
        }
        let views = physics.placed_views().expect("views");
        assert_eq!(views.len(), 1);
        assert!(
            views[0].position[2] > 39.0,
            "the hovered body fell instead of being held: its z is {}",
            views[0].position[2]
        );

        // Signalled last, so every posted job the test makes is inside the bound.
        // An assertion that fails above unwinds past this and the sender goes
        // away, which the watchdog reads as a run that is not a hang.
        done_tx.send(()).expect("watchdog");
        drop(done_tx);
        watchdog.join().expect("watchdog");
    }

    #[test]
    fn zero_elapsed_steps_do_not_move_the_body() {
        let ini = "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n";
        let config = Config::parse(ini).expect("ini");
        let physics = Physics::start(&config, 1.0 / 11.0).expect("thread");
        assert_eq!(physics.effective_rate().to_bits(), 45.0f32.to_bits());
        let placed = crate::PlacedBody {
            flags: crate::FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [80.0, 40.0, 30.5],
            half: [0.5, 0.5, 0.5],
        };
        physics.create_placed(placed).expect("placed");
        let born = physics.placed_views().expect("born");
        let first = physics.heartbeat(0.0).expect("zero");
        let second = physics.heartbeat(0.0).expect("zero again");
        let held = physics.placed_views().expect("held");
        assert_eq!(first.count, 0);
        assert_eq!(first.total_steps, 0);
        assert_eq!(second.count, 0);
        assert_eq!(second.total_steps, 0);
        assert_eq!(held[0].position[2].to_bits(), born[0].position[2].to_bits());
        assert_eq!(held[0].position[0].to_bits(), 80.0f32.to_bits());
        let one = physics.heartbeat(1.0 / 45.0).expect("one");
        let two = physics.heartbeat(1.0 / 45.0).expect("two");
        let moved = physics.placed_views().expect("moved");
        assert_eq!(one.count, 1);
        assert_eq!(two.count, 1);
        assert_eq!(two.total_steps, 2);
        assert!(moved[0].position[2] < held[0].position[2]);
    }

    /// One heartbeat that owes several fixed steps matches the same steps
    /// delivered one at a time. N steps of `dt` is not one step of `N * dt`.
    #[test]
    fn several_steps_in_one_heartbeat_match_single_steps() {
        let ini = "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n";
        let config = Config::parse(ini).expect("ini");
        let placed = crate::PlacedBody {
            flags: crate::FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [80.0, 40.0, 30.5],
            half: [0.5, 0.5, 0.5],
        };
        let burst = Physics::start(&config, 0.0909).expect("burst");
        burst.create_placed(placed).expect("placed");
        let owed = burst.heartbeat(f64::from(0.0909f32)).expect("several");
        assert!(owed.count > 1, "heartbeat owed {}", owed.count);
        let burst_views = burst.placed_views().expect("burst views");
        let paced = Physics::start(&config, 0.0909).expect("paced");
        paced.create_placed(placed).expect("placed");
        let rate = paced.effective_rate();
        let step_seconds = f64::from((1.0 / f64::from(rate)) as f32);
        for _ in 0..owed.count {
            let one = paced.heartbeat(step_seconds).expect("one");
            assert_eq!(one.count, 1);
        }
        let paced_views = paced.placed_views().expect("paced views");
        assert_eq!(burst_views.len(), paced_views.len());
        for (left, right) in burst_views.iter().zip(paced_views.iter()) {
            for axis in 0..3 {
                assert_eq!(
                    left.position[axis].to_bits(),
                    right.position[axis].to_bits(),
                    "position {axis}"
                );
                assert_eq!(
                    left.velocity[axis].to_bits(),
                    right.velocity[axis].to_bits(),
                    "velocity {axis}"
                );
            }
        }
    }

    /// The worker's region scene carries the loaded `[Jolt]` vehicle settings
    /// and the ground-gravity fudge, the two `JoltScene.Initialise` reads off
    /// the region (`JoltScene.cs` 406). [`Physics::with_scene`] is the only
    /// production caller of `RegionScene::with_vehicle_settings`, and every
    /// vehicle-channel test in `native.rs` builds its scene and calls that
    /// method itself, so this is the only test that reaches the line a region
    /// runs. `VehicleSettings::default()` is SecondLife with the documented
    /// presets and a ground gravity of 1.0, which is what a scene made without
    /// the loaded section answers; the shipped section here is InWorldz with the
    /// legacy presets, and the other region's differs in the behaviour, the
    /// effective presets, the fudge and one numeric key, so no default reaches
    /// any of them by accident.
    #[test]
    fn the_loaded_jolt_section_reaches_the_scene_the_thread_makes() {
        let shipped = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n")
            .expect("ini");
        let physics = Physics::start(&shipped, 1.0 / 11.0).expect("thread");
        // The scene is made by the first call that needs it, and the settings
        // are read as it is made.
        assert!(
            !physics.scene_exists().expect("the read"),
            "a started worker holds no scene"
        );
        physics
            .sync_scene_prims(Vec::new(), Vec::new())
            .expect("the scene");
        assert!(
            physics.scene_exists().expect("the read"),
            "the sync made one"
        );
        let (settings, ground) = physics.scene_vehicle_settings().expect("the read");
        assert_eq!(
            settings.behaviour,
            jolt_config::VehicleBehaviour::InWorldz,
            "the shipped `[Jolt] VehicleBehaviour`, not the Rust default's SecondLife"
        );
        assert_eq!(
            settings.presets,
            jolt_config::VehiclePresetSet::Legacy,
            "the effective presets under it, not the default's Documented"
        );
        assert_eq!(
            ground, 1.0,
            "the shipped `[Jolt] VehicleGroundGravityFactor`"
        );
        // A region whose own section differs in every one of them.
        let other = Config::parse(concat!(
            "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n",
            "VehicleBehaviour = SecondLife\n",
            "VehicleGroundGravityFactor = 0.5\n",
            "VehicleRestSpeed = 0.75\n",
        ))
        .expect("ini");
        let region = Physics::start(&other, 1.0 / 11.0).expect("thread");
        region
            .sync_scene_prims(Vec::new(), Vec::new())
            .expect("the scene");
        let (settings, ground) = region.scene_vehicle_settings().expect("the read");
        assert_eq!(
            settings.behaviour,
            jolt_config::VehicleBehaviour::SecondLife,
            "the region's own `[Jolt] VehicleBehaviour`"
        );
        assert_eq!(
            settings.presets,
            jolt_config::VehiclePresetSet::Documented,
            "SecondLife with `[Jolt] VehiclePresets` unset is the documented set"
        );
        assert_eq!(
            ground, 0.5,
            "the region's own `[Jolt] VehicleGroundGravityFactor`"
        );
        assert!(
            (settings.rest_speed - 0.75).abs() <= f32::EPSILON,
            "a numeric vehicle key travels too: rest speed reads {}",
            settings.rest_speed
        );
    }

    /// Q153c first-pass review, check 4: the frame's reconcile reads this
    /// answer, so every refusal rule on that side assumes the worker answers a
    /// refused create, a refused remove, a refused position set and a refused
    /// movement with the [`CharacterOp`] and the id the work carried. Nothing
    /// proved it — every scene-side refusal test hand-builds its
    /// [`CharacterAnswer`] — so this posts real [`CharacterWork`] through
    /// [`Physics::frame_tick_held_characters`] carrying all four and reads the
    /// answer back.
    ///
    /// Two posts, because the disagreement the [`CharacterWork`] doc describes
    /// happens in that order. The first creates one character and is the
    /// positive control: a scene that could not make one at all would refuse
    /// everything below and prove nothing. The second removes the handle that
    /// post answered — which succeeds, so the remove door is witnessed open —
    /// and then names a slot the scene never allocated in `remove`, the same
    /// slot in `transforms`, that same now-dead handle in `movement`, and a
    /// descriptor whose position is not finite in `create`, which is the refusal
    /// [`RegionScene::add_character`] documents for a field the pin guards.
    #[test]
    fn a_refused_character_work_answers_one_refusal_per_entry_with_its_id() {
        let shipped =
            Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n").expect("ini");
        let physics = Physics::start(&shipped, 1.0 / 11.0).expect("thread");
        let cells = crate::native::REGION_METRES.pow(2);
        physics
            .set_scene_terrain(&vec![25.0f32; cells])
            .expect("the terrain");

        /// One create as the frame's reconcile builds it: a descriptor at a size
        /// the pin's own `BuildStandingCapsule` cooks, with the intent the
        /// presence already holds, which `CreateCharacterInternal` pushes behind
        /// the create (`JoltCharacter.cs` 155-174).
        fn standing(user_data: u32) -> CharacterCreate {
            CharacterCreate {
                desc: crate::marker_descriptor(crate::MarkerRequest {
                    position: [170.0, 60.0, 26.0],
                    orientation: [0.0, 0.0, 0.0, 1.0],
                    size: crate::DEFAULT_AVATAR_SIZE,
                    jump_speed: 6.0,
                    // The window the frame's reconcile carries at construction
                    // (Q153e), so the descriptor wants contact events and the
                    // character's `Persist` reports reach the ring.
                    subscribed_ms: 100,
                    user_data,
                }),
                desired: [0.0, 0.0, 0.0],
                jump: false,
                flying: false,
                generation: 0,
            }
        }

        let (_pose, first) = physics
            .frame_tick_held_characters(
                1.0 / 11.0,
                Vec::new(),
                CharacterWork {
                    create: vec![standing(4242)],
                    ..CharacterWork::default()
                },
            )
            .expect("the first post");
        assert!(
            first.refused.is_empty(),
            "a finite descriptor was refused: {first:?}"
        );
        assert_eq!(
            first.created.len(),
            1,
            "the create answered nothing: {first:?}"
        );
        assert_eq!(first.created[0].0, 4242, "the answer carries the local id");
        let handle = first.created[0].1;
        assert_ne!(handle, 0, "the answer carries no handle");

        // A slot `HandleSlots::add` never opened. The one character above took
        // the first slot, so this generation-and-slot pair names nothing the
        // scene holds: the handle a refused create leaves its owner holding.
        let slot_bits = (1_u32 << 24) - 1;
        let never = (handle & !slot_bits) | 7;
        let mut refused = standing(4243);
        refused.desc.position = [f32::NAN, 60.0, 26.0];

        let (_pose, answer) = physics
            .frame_tick_held_characters(
                1.0 / 11.0,
                Vec::new(),
                CharacterWork {
                    create: vec![refused],
                    remove: vec![handle, never],
                    transforms: vec![CharacterTransform {
                        handle: never,
                        position: [170.0, 60.0, 26.0],
                        orientation: [0.0, 0.0, 0.0, 1.0],
                    }],
                    movement: vec![CharacterMovement {
                        handle,
                        desired: [1.0, 0.0, 0.0],
                        jump: false,
                        flying: false,
                        generation: 0,
                    }],
                    record: false,
                },
            )
            .expect("the second post");

        assert!(
            answer.created.is_empty(),
            "a create the scene refused answered a handle: {answer:?}"
        );
        assert_eq!(
            answer.refused,
            vec![
                CharacterRefusal {
                    id: never,
                    op: CharacterOp::Remove,
                },
                CharacterRefusal {
                    id: 4243,
                    op: CharacterOp::Create,
                },
                CharacterRefusal {
                    id: never,
                    op: CharacterOp::Transform,
                },
                CharacterRefusal {
                    id: handle,
                    op: CharacterOp::Movement,
                },
            ],
            "one refusal per entry, each with the op and the id the work \
             carried, in the order the work listed them"
        );
        assert!(
            answer.states.is_empty(),
            "the step drained a character the same post removed: {answer:?}"
        );
    }

    /// Q153c's second-pass FIX 2 on the worker side: the intent a create carries
    /// has to reach the step the same post takes, because the pin's
    /// `CreateCharacterInternal` pushes it behind `CreateCharacter` "so frame 1
    /// already has flying/desired set and reports a valid state"
    /// (`JoltCharacter.cs` 155-174). A handle-keyed list cannot carry it — the
    /// handle does not exist until this post answers — so the frame's recording
    /// compare is the other half of the witness and this is the cheap one.
    ///
    /// Two creates on one post, and the second's intent is not finite. The push
    /// door refuses that, which is the refusal [`CharacterOp::Movement`] names
    /// for a handle the create just made, and the create itself must still answer
    /// or the frame loses a character it was told to build.
    ///
    /// What proves the push ran is the first character's `asked_velocity`:
    /// `rec.StepVelocity` is the velocity the step asked for, and the recording's
    /// first stepped state carries `ax 404CCCCD`, the 3.2 its `intent_desired`
    /// asked for. An intent that never arrived reads zero there and the position
    /// does not move.
    #[test]
    fn a_create_carries_its_intent_into_the_step_the_same_post_takes() {
        let shipped =
            Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n").expect("ini");
        let physics = Physics::start(&shipped, 1.0 / 11.0).expect("thread");
        let cells = crate::native::REGION_METRES.pow(2);
        physics
            .set_scene_terrain(&vec![25.0f32; cells])
            .expect("the terrain");

        /// One create as the frame's reconcile builds it, at the seat the pin's
        /// `ArrivalCentreZ` lifts an arrival to and at the recording's own jump
        /// speed.
        fn create(user_data: u32, position: [f32; 3], desired: [f32; 3]) -> CharacterCreate {
            CharacterCreate {
                desc: crate::marker_descriptor(crate::MarkerRequest {
                    position,
                    orientation: [0.0, 0.0, 0.0, 1.0],
                    size: crate::DEFAULT_AVATAR_SIZE,
                    jump_speed: 4.0,
                    // The window the frame's reconcile carries at construction
                    // (Q153e).
                    subscribed_ms: 100,
                    user_data,
                }),
                desired,
                jump: false,
                flying: false,
                generation: 0,
            }
        }

        let stand_half = crate::stand_half_for(crate::DEFAULT_AVATAR_SIZE);
        let spawn = [170.0f32, 60.0, 25.0 + stand_half + 0.01];
        let (_pose, answer) = physics
            .frame_tick_held_characters(
                1.0 / 11.0,
                Vec::new(),
                CharacterWork {
                    create: vec![
                        create(4242, spawn, [3.2, 0.0, 0.0]),
                        create(4243, [180.0, 60.0, spawn[2]], [f32::NAN, 0.0, 0.0]),
                    ],
                    ..CharacterWork::default()
                },
            )
            .expect("the post");

        let asked: Vec<u32> = answer.created.iter().map(|pair| pair.0).collect();
        assert_eq!(
            asked,
            vec![4242, 4243],
            "a refused push must not lose the create: {answer:?}"
        );
        assert_eq!(
            answer.refused,
            vec![CharacterRefusal {
                id: answer.created[1].1,
                op: CharacterOp::Movement,
            }],
            "the non-finite intent refused at the push door and nowhere else: {answer:?}"
        );
        let stepped = answer
            .states
            .first()
            .expect("the post stepped a character it created");
        assert_eq!(
            stepped.user_data, 4242,
            "the first drained state is the first create: {answer:?}"
        );
        assert_eq!(
            [stepped.asked_velocity[0], stepped.asked_velocity[1]],
            [3.2, 0.0],
            "the step did not ask for the horizontal intent the create carried; \
             the vertical is the gravity the controller integrates, which the \
             recording's own first stepped state carries in its `az`: {stepped:?}"
        );
        assert!(
            stepped.asked_velocity[2] < 0.0,
            "the step asked for no gravity: {stepped:?}"
        );
        assert!(
            stepped.position[0] > spawn[0],
            "the character did not move on the intent: {stepped:?}"
        );
    }

    /// Q909's second FIX: a heartbeat that runs more than one backend step
    /// records every step but the last, and the count it answers is the number of
    /// steps and not the number of drains.
    ///
    /// The pin leaves the steps in between out entirely. `SimulateSubsteps`
    /// (`JoltScene.cs` 3288 at Pin10) hands `Span<CharacterState>.Empty` to every
    /// backend step but the last and requests the character buffer only when
    /// `k == n - 1`, then drains once at 3300 — while `_stepCount`, the number the
    /// record used to write, is incremented once per heartbeat at `k == 0` (3293).
    /// Ferroan advanced the whole count in one [`crate::native::RegionScene::advance`]
    /// and drained once after it, for the same result: the review measured C# leg 1
    /// reporting 45 Hz at `region.log` 163 while consecutive walker records at 296
    /// and 298 are 87 ms apart, which is four steps and not one.
    ///
    /// Four steps at the shipped 45 Hz on an 11 Hz frame, one avatar walking with a
    /// forward command, so the pose really moves between the captures and a record
    /// that read the same state four times cannot pass. The second post asks for
    /// no capture and is the half that says the count is not the capture's: a run
    /// that switches the record on mid-life has to start at the steps this region
    /// already ran, and a region that never asked must still count them.
    #[test]
    fn a_heartbeat_of_four_steps_records_each_step_but_the_last() {
        let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n")
            .expect("ini");
        let physics = Physics::start(&config, 1.0 / 11.0).expect("thread");
        let cells = crate::native::REGION_METRES.pow(2);
        physics
            .set_scene_terrain(&vec![25.0f32; cells])
            .expect("the terrain");
        let (local_id, command) = (4242u32, [3.2f32, 0.0, 0.0]);
        let stand_half = crate::stand_half_for(crate::DEFAULT_AVATAR_SIZE);
        let spawn = [170.0f32, 60.0, 25.0 + stand_half + 0.01];
        let (pose, answer) = physics
            .frame_tick_held_characters(
                1.0 / 11.0,
                Vec::new(),
                CharacterWork {
                    create: vec![CharacterCreate {
                        desc: crate::marker_descriptor(crate::MarkerRequest {
                            position: spawn,
                            orientation: [0.0, 0.0, 0.0, 1.0],
                            size: crate::DEFAULT_AVATAR_SIZE,
                            jump_speed: 4.0,
                            subscribed_ms: 100,
                            user_data: local_id,
                        }),
                        desired: command,
                        jump: false,
                        flying: false,
                        generation: 0,
                    }],
                    record: true,
                    ..CharacterWork::default()
                },
            )
            .expect("the post");

        assert_eq!(pose.last_count, 4, "the frame did not run four steps");
        assert_eq!(
            answer.steps_run, 4,
            "the answer does not carry the count the record numbers its lines by"
        );
        assert_eq!(answer.created.len(), 1, "refused: {:?}", answer.refused);
        assert_eq!(
            answer
                .step_records
                .iter()
                .map(|record| record.step)
                .collect::<Vec<_>>(),
            vec![0, 1, 2],
            "the steps before the last one, in the order they ran"
        );
        assert_eq!(
            answer.states.len(),
            1,
            "the drain answered neither this character nor another: {answer:?}"
        );
        let mut readouts = answer
            .step_records
            .iter()
            .map(|record| &record.state)
            .chain(std::iter::once(&answer.states[0]));
        assert!(
            readouts.all(|state| state.user_data == local_id),
            "a step of another character reached this record: {answer:?}"
        );
        // The four readouts are four different poses on the way along +x, which is
        // what says each capture ran after its own step and not all of them after
        // the last one.
        let mut travelled: Vec<f32> = answer
            .step_records
            .iter()
            .map(|record| record.state.position[0])
            .collect();
        travelled.push(answer.states[0].position[0]);
        assert!(
            travelled.windows(2).all(|pair| pair[0] < pair[1]),
            "the steps did not move the character between their readouts: {travelled:?}"
        );
        assert!(
            travelled[0] > spawn[0],
            "the first captured step had not moved yet: {travelled:?}"
        );

        // The same heartbeat shape with the capture asked off: the count still
        // answers, and the record is empty because nothing was captured.
        let handle = answer.created[0].1;
        let (_, quiet) = physics
            .frame_tick_held_characters(
                1.0 / 11.0,
                Vec::new(),
                CharacterWork {
                    movement: vec![CharacterMovement {
                        handle,
                        desired: command,
                        jump: false,
                        flying: false,
                        generation: 0,
                    }],
                    record: false,
                    ..CharacterWork::default()
                },
            )
            .expect("the second post");
        assert_eq!(
            quiet.steps_run, 4,
            "a heartbeat that asked for no record stopped counting its steps"
        );
        assert!(
            quiet.step_records.is_empty(),
            "a heartbeat that asked for no record captured steps anyway: {:?}",
            quiet.step_records
        );
        assert_eq!(quiet.states.len(), 1, "the second post drained nothing");
    }

    /// The re-review's FIX 2, the worker half: a heartbeat that ran no steps
    /// answers the accumulator's own zero and still drains the placed character,
    /// and captures nothing in between.
    ///
    /// The review reproduced this against a live region: "With a placed avatar
    /// at 45 Hz, a 1 ms worker heartbeat returned zero steps, one state and
    /// zero intermediate records." The pin does not answer that shape at all -
    /// `SimulateSubsteps` returns before reporting when no step ran
    /// (`JoltScene.cs` 3262 at Pin10, `if (n == 0) return 1f;`) - but the drain
    /// is this worker's answer shape and the re-review gates the frame's line
    /// on the count, not the drain. This test holds the shape the gate keys on:
    /// the count is the accumulator's zero, the drain still answers the placed
    /// character, and the record is empty because a heartbeat that ran no step
    /// captured no step. The frame-side regression is
    /// `a_zero_step_heartbeat_that_still_drains_a_state_writes_no_line` in
    /// `crates/ferroan-scene/src/frame/tests/character.rs`, beside that crate's
    /// own multi-step record test.
    ///
    /// The first post spends exactly one step - `1/45` s at 45 Hz is one step
    /// and no carry - so the second post's zero is a zero after a one, the
    /// review's own order, and not the zero of a region that never stepped.
    #[test]
    fn a_zero_step_heartbeat_answers_zero_and_still_drains_one_state() {
        let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n")
            .expect("ini");
        let physics = Physics::start(&config, 1.0 / 11.0).expect("thread");
        let cells = crate::native::REGION_METRES.pow(2);
        physics
            .set_scene_terrain(&vec![25.0f32; cells])
            .expect("the terrain");
        let (local_id, command) = (4243u32, [3.2f32, 0.0, 0.0]);
        let stand_half = crate::stand_half_for(crate::DEFAULT_AVATAR_SIZE);
        let spawn = [170.0f32, 60.0, 25.0 + stand_half + 0.01];
        let (first, one) = physics
            .frame_tick_held_characters(
                1.0 / 45.0,
                Vec::new(),
                CharacterWork {
                    create: vec![CharacterCreate {
                        desc: crate::marker_descriptor(crate::MarkerRequest {
                            position: spawn,
                            orientation: [0.0, 0.0, 0.0, 1.0],
                            size: crate::DEFAULT_AVATAR_SIZE,
                            jump_speed: 4.0,
                            subscribed_ms: 100,
                            user_data: local_id,
                        }),
                        desired: command,
                        jump: false,
                        flying: false,
                        generation: 0,
                    }],
                    record: true,
                    ..CharacterWork::default()
                },
            )
            .expect("the first post");

        assert_eq!(first.last_count, 1, "the first post did not run one step");
        assert_eq!(one.steps_run, 1, "the first post did not answer its count");
        assert_eq!(
            one.states.len(),
            1,
            "the first post drained nothing: {one:?}"
        );
        assert!(
            one.step_records.is_empty(),
            "a one-step heartbeat captured steps before its last one: {:?}",
            one.step_records
        );

        // The review's heartbeat: 1 ms at 45 Hz is 0.045 of a step, so the
        // accumulator hands out none and the answer is the zero.
        let handle = one.created[0].1;
        let (second, zero) = physics
            .frame_tick_held_characters(
                0.001,
                Vec::new(),
                CharacterWork {
                    movement: vec![CharacterMovement {
                        handle,
                        desired: command,
                        jump: false,
                        flying: false,
                        generation: 0,
                    }],
                    record: true,
                    ..CharacterWork::default()
                },
            )
            .expect("the second post");

        assert_eq!(second.last_count, 0, "the 1 ms heartbeat ran steps");
        assert_eq!(
            zero.steps_run, 0,
            "the answer does not carry the accumulator's own zero"
        );
        assert_eq!(
            zero.states.len(),
            1,
            "the zero-step heartbeat stopped draining the placed character: {zero:?}"
        );
        assert!(
            zero.step_records.is_empty(),
            "a heartbeat that ran no steps captured steps anyway: {:?}",
            zero.step_records
        );
    }

    /// The spawn Q981's two worker-side tests create their avatar at: one
    /// centimetre above the 25 m terrain.
    fn q981_worker_spawn() -> [f32; 3] {
        let stand_half = crate::stand_half_for(crate::DEFAULT_AVATAR_SIZE);
        [170.0, 60.0, 25.0 + stand_half + 0.01]
    }

    /// One avatar create at [`q981_worker_spawn`], standing still, with a jump
    /// speed of 4 m/s.
    fn q981_worker_create(user_data: u32) -> CharacterCreate {
        CharacterCreate {
            desc: crate::marker_descriptor(crate::MarkerRequest {
                position: q981_worker_spawn(),
                orientation: [0.0, 0.0, 0.0, 1.0],
                size: crate::DEFAULT_AVATAR_SIZE,
                jump_speed: 4.0,
                subscribed_ms: 100,
                user_data,
            }),
            desired: [0.0, 0.0, 0.0],
            jump: false,
            flying: false,
            generation: 0,
        }
    }

    /// How many beats [`q981_worker_avatar`] and the replacement section of
    /// `a_heartbeat_that_ran_no_step_leaves_the_press_in_the_worker` spend putting
    /// an actor on the terrain before it answers. Two is what it takes on this rig
    /// and eight is the bound, so a rig that stopped arriving fails instead of
    /// quietly answering an unsupported actor.
    const Q981_WORKER_SETTLE: u32 = 8;

    /// A flat Jolt region, one avatar created on it, **settled** onto the terrain
    /// and the centre it came to rest at. The rig the two tests below share, which
    /// is the rig `a_zero_step_heartbeat_answers_zero_and_still_drains_one_state`
    /// above and `a_heartbeat_of_four_steps_records_each_step_but_the_last` before
    /// it, less the forward command both of those walk with: a press is a vertical
    /// question and a character that is already moving answers it at an angle.
    ///
    /// The settle is not decoration. The create's own step does not put the
    /// avatar on the terrain: measured over this rig, `ground_state` is 3
    /// (`InAir`) at the create and at the beat after it and 0 (`OnGround`) at the
    /// second, and the centre falls 26.057577 → 26.050312 → 26.050013 before it
    /// holds. `StepCharacter` jumps only from `OnGround` (3152), so a helper that
    /// answered the create's own step hands both tests an actor in the air, and
    /// the first of them reads a step of gravity — −0.43589187 m/s, one 1/45 s
    /// step of it — where it means to read a held rest.
    fn q981_worker_avatar() -> (Physics, u32, f32) {
        let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n")
            .expect("ini");
        let physics = Physics::start(&config, 1.0 / 11.0).expect("thread");
        let cells = crate::native::REGION_METRES.pow(2);
        physics
            .set_scene_terrain(&vec![25.0f32; cells])
            .expect("the terrain");
        let (_, answer) = physics
            .frame_tick_held_characters(
                1.0 / 45.0,
                Vec::new(),
                CharacterWork {
                    create: vec![q981_worker_create(4244)],
                    record: false,
                    ..CharacterWork::default()
                },
            )
            .expect("the create");
        assert_eq!(answer.steps_run, 1, "the create did not spend a step");
        assert!(
            answer.refused.is_empty(),
            "the create was refused: {:?}",
            answer.refused
        );
        assert_eq!(
            answer.states.len(),
            1,
            "the create drained nothing: {answer:?}"
        );
        let handle = answer.created[0].1;
        let mut settled = None;
        for beat in 0..Q981_WORKER_SETTLE {
            let answer = q981_worker_step(&physics, 1.0 / 45.0);
            assert_eq!(
                answer.steps_run, 1,
                "the settling beat {beat} of {Q981_WORKER_SETTLE} ran no step"
            );
            assert_eq!(
                answer.states.len(),
                1,
                "the settling beat {beat} of {Q981_WORKER_SETTLE} drained nothing"
            );
            if answer.states[0].ground_state == 0 {
                settled = Some(answer.states[0].position[2]);
                break;
            }
        }
        let rest = settled.expect("the avatar never reached the terrain");
        (physics, handle, rest)
    }

    /// One movement post for `handle` at a frame time of the test's own choosing.
    fn q981_worker_post(
        physics: &Physics,
        handle: u32,
        seconds: f64,
        jump: bool,
        generation: u64,
    ) -> CharacterAnswer {
        physics
            .frame_tick_held_characters(
                seconds,
                Vec::new(),
                CharacterWork {
                    movement: vec![CharacterMovement {
                        handle,
                        desired: [0.0, 0.0, 0.0],
                        jump,
                        flying: false,
                        generation,
                    }],
                    record: false,
                    ..CharacterWork::default()
                },
            )
            .expect("the post reaches the worker")
            .1
    }

    /// One heartbeat that carries **no work at all**: no create, no removal, no
    /// transform and no movement, so `apply_character_work` writes no entry and
    /// the step reads whatever the entry already holds. That is the post the
    /// frame builds before a seat is placed, and it is the only way to spend a
    /// step on an actor without writing its intent — a movement post writes
    /// `jump_requested` whether or not it carries a press.
    fn q981_worker_step(physics: &Physics, seconds: f64) -> CharacterAnswer {
        physics
            .frame_tick_held_characters(
                seconds,
                Vec::new(),
                CharacterWork {
                    record: false,
                    ..CharacterWork::default()
                },
            )
            .expect("the post reaches the worker")
            .1
    }

    /// Q981's third holder, on the worker's side of the post: a movement the
    /// frame has already sent, stamped with an actor the entry has moved past.
    ///
    /// A press that reached the seat rides the post as `CharacterMovement::jump`,
    /// and the seat is stamped with the actor generation its latch was written
    /// under. The stamp travels, and
    /// [`RegionScene::set_character_movement`] (`native/avatar.rs` 1896–1918)
    /// drops a movement older than the one the entry already holds: the pin needs
    /// no stamp because it destroys the actor and the latch goes with it
    /// (`ScenePresence.cs` 1821–1836, `JoltCharacter.cs` 56), while Ferroan keeps
    /// the seat and its handle across a sit and a stand that land between two
    /// posts. The drop is whole and is not a refusal — no actor is gone and
    /// nothing was mis-addressed — so the entry keeps the intent the stamped post
    /// wrote and the step that follows reads that.
    ///
    /// The third post is the stale one: the same press at a generation below the
    /// entry's, which launches nothing. The fourth is the same press at the
    /// entry's own generation, which does launch, and that is what says the guard
    /// refused an older movement and not every movement.
    #[test]
    fn a_movement_from_an_older_actor_does_not_launch_the_one_that_replaced_it() {
        let (physics, handle, rest) = q981_worker_avatar();
        let near = |a: f32, b: f32| (a - b).abs() <= 0.02;

        let stamped = q981_worker_post(&physics, handle, 1.0 / 45.0, false, 5);
        assert_eq!(stamped.steps_run, 1, "the second post did not spend a step");
        assert!(
            near(stamped.states[0].position[2], rest),
            "a post that asked for no jump moved the character from {} to {}",
            rest,
            stamped.states[0].position[2]
        );

        let stale = q981_worker_post(&physics, handle, 1.0 / 45.0, true, 4);
        assert_eq!(stale.steps_run, 1, "the third post did not spend a step");
        assert!(
            stale.refused.is_empty(),
            "a movement older than the entry's is answered as a refusal, and it \
             is not one: {:?}",
            stale.refused
        );
        assert!(
            stale.states[0].linear_velocity[2].abs() <= 0.5,
            "the stale press launched at {} m/s: the drop is whole, so the entry \
             kept the intent the stamped post wrote and no press was in it",
            stale.states[0].linear_velocity[2]
        );
        assert!(
            near(stale.states[0].position[2], rest),
            "and raised the character from {} to {}",
            rest,
            stale.states[0].position[2]
        );

        let current = q981_worker_post(&physics, handle, 1.0 / 45.0, true, 5);
        assert!(
            current.states[0].linear_velocity[2] > 2.0,
            "the same press at the entry's own generation launched nothing, so \
             the guard above refused every movement and not an older one",
        );
    }

    /// Q981's fourth holder: the worker's own latch, and the pin's answer to it.
    ///
    /// `CharacterEntry::jump_requested` (`native/avatar.rs` 1312) is written by
    /// `set_character_movement` (1915) and cleared by nothing else but
    /// `StepCharacter` (3227), which runs inside a step. A heartbeat the
    /// accumulator hands no step to therefore stores the press and leaves it
    /// stored, and the next heartbeat that steps launches on it whether or not
    /// the frame asked it to. The frame pushes every placed seat on every post,
    /// and the one post that pushes none is the one built before the seat is
    /// placed, which is the window the second post below stands in.
    ///
    /// The pin has no such window. `SimulateSubsteps` returns before reporting
    /// when no step ran (`JoltScene.cs` 3262 at Pin10) and `PushMovement`
    /// (`JoltCharacter.cs` 239–248) runs from `ScenePresence.Update` before every
    /// simulate, so the latch the pin holds is the latch its step reads. Ferroan's
    /// worker drains on a zero-step heartbeat as well — `ReportStep` (3300) runs
    /// after the substepping path — which is the shape
    /// `a_zero_step_heartbeat_answers_zero_and_still_drains_one_state` holds, and
    /// the drain is what lets the frame read a supported avatar out of a beat
    /// that stepped nothing.
    ///
    /// The last two posts are the pin's answer to the same holder: the actor is
    /// destroyed and a fresh one built in its place, and the fresh entry holds no
    /// press (`JoltCharacter.cs` 56, the latch of the object that died with it),
    /// so the step after the removal launches nothing.
    #[test]
    fn a_heartbeat_that_ran_no_step_leaves_the_press_in_the_worker() {
        let (physics, handle, rest) = q981_worker_avatar();
        let near = |a: f32, b: f32| (a - b).abs() <= 0.02;

        // The press on a heartbeat that spends no step: 1 ms at 45 Hz is 0.045 of
        // a step, the same shape the test above holds.
        let held = q981_worker_post(&physics, handle, 0.001, true, 0);
        assert_eq!(
            held.steps_run, 0,
            "the 1 ms heartbeat ran steps, so nothing was left in the entry"
        );
        assert!(
            held.refused.is_empty(),
            "the press was refused: {:?}",
            held.refused
        );
        assert_eq!(
            held.states.len(),
            1,
            "the zero-step heartbeat stopped draining the placed character: {held:?}"
        );
        assert!(
            near(held.states[0].position[2], rest),
            "a heartbeat that ran no step moved the character from {} to {}",
            rest,
            held.states[0].position[2]
        );

        // The next heartbeat steps and no movement rode it, so the entry is the
        // only thing holding the press and the step reads it.
        let launched = q981_worker_step(&physics, 1.0 / 45.0);
        assert_eq!(
            launched.steps_run, 1,
            "the fourth post did not spend a step"
        );
        assert!(
            launched.states[0].linear_velocity[2] > 2.0,
            "the worker launched nothing on the press its own entry still held: \
             {} m/s",
            launched.states[0].linear_velocity[2]
        );

        // The press is armed a second time on the actor that is about to go, on
        // another heartbeat that spends no step, so the worker holds one at the
        // moment the removal runs and not only at the moment it was written.
        let armed = q981_worker_post(&physics, handle, 0.001, true, 0);
        assert_eq!(
            armed.steps_run, 0,
            "the arming beat spent a step and the press went with it"
        );

        // The actor goes and a fresh one is built in its place, in one post: the
        // removes run before the creates in `apply_character_work` (1487–1520).
        let replaced = physics
            .frame_tick_held_characters(
                1.0 / 45.0,
                Vec::new(),
                CharacterWork {
                    remove: vec![handle],
                    create: vec![q981_worker_create(4245)],
                    record: false,
                    ..CharacterWork::default()
                },
            )
            .expect("the replacement")
            .1;
        assert_eq!(
            replaced.steps_run, 1,
            "the replacement post did not spend a step"
        );
        assert_eq!(
            replaced.created.len(),
            1,
            "the replacement answered no fresh character: {:?}",
            replaced.refused
        );

        // The fresh actor's own steps, carried by **empty** posts for the reason
        // [`q981_worker_step`] gives, and the assertion is that none of them
        // launched. [`q981_worker_create`]'s 4245 is what says the one state each
        // drain answers is the replacement's and not a leftover of the handle the
        // same post removed. The pin's answer to this holder is that the actor is
        // destroyed and the latch dies with the object it hangs on
        // (`JoltCharacter.cs` 56), so a press that outlived the entry it was
        // written on would put the tuning's 4 m/s into the first step the fresh
        // actor is supported on. From the create's centimetre that is its
        // **second** step, which is why the loop is bounded and not one beat long:
        // an unsupported actor cannot launch, so a one-beat version passes on an
        // entry that still holds it.
        let mut grounded = false;
        for beat in 0..Q981_WORKER_SETTLE {
            let answer = q981_worker_step(&physics, 1.0 / 45.0);
            assert_eq!(
                answer.steps_run, 1,
                "the replacement's step {beat} of {Q981_WORKER_SETTLE} ran no step"
            );
            assert_eq!(
                answer.states.len(),
                1,
                "the replacement's step {beat} of {Q981_WORKER_SETTLE} drained nothing"
            );
            let state = &answer.states[0];
            assert_eq!(
                state.user_data, 4245,
                "the replacement's step {beat} drained an actor other than the one \
                 its create answered"
            );
            assert!(
                state.linear_velocity[2].abs() <= 0.5,
                "the replacement actor launched at {} m/s on its step {beat}, on a \
                 press that belonged to the actor the removal destroyed",
                state.linear_velocity[2]
            );
            grounded = state.ground_state == 0;
            if grounded {
                break;
            }
        }
        assert!(
            grounded,
            "the replacement actor never reached the terrain in \
             {Q981_WORKER_SETTLE} steps, so no step above met a supported actor \
             and the assertion would pass on an entry that still held the press"
        );
    }
    #[test]
    fn a_configured_body_table_refuses_and_releases() {
        let _guard = crate::terrain::test_refusal_lock();
        let before = crate::terrain::test_refusals(ferroan_diag::PHYSICS_MAX_BODIES);
        let ini = "[Startup]\nphysics = Jolt\n[Jolt]\nMaxBodies = 2\n";
        let config = Config::parse(ini).expect("ini");
        let physics = Physics::start(&config, 1.0 / 11.0).expect("thread");
        let placed = crate::PlacedBody {
            flags: crate::FlagBody {
                physical: false,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [4.0, 5.0, 6.0],
            half: [0.5, 0.5, 0.5],
        };
        assert!(physics.create_placed(placed).expect("first").changed);
        assert!(physics.create_placed(placed).expect("second").changed);
        assert_eq!(
            physics.create_placed(placed).expect_err("third"),
            Refusal::Capacity
        );
        assert_eq!(
            crate::terrain::test_refusals(ferroan_diag::PHYSICS_MAX_BODIES),
            before + 1
        );
        assert!(physics.remove_body().expect("remove").changed);
        assert!(physics.create_placed(placed).expect("after").changed);
        assert_eq!(physics.placed_views().expect("views").len(), 2);
    }

    fn fixture_line<'a>(body: &'a str, key: &str) -> &'a str {
        body.lines()
            .find_map(|row| row.strip_prefix(key))
            .unwrap_or_else(|| panic!("missing {key}"))
    }

    /// Pin9 `CreateAndAddBody` on a table already at `MaxBodies` returns an
    /// invalid id and counts the failure (`JoltPhysicsBackend.cs` 4573-4582).
    /// The create-time owner meets the same full table: it refuses through
    /// `physics.max-bodies`, stores nothing and refuses again on the next call.
    /// On an open table the body is stored, and removing it before the next
    /// create keeps the live count at one, as the terrain swap does.
    #[test]
    fn the_create_time_table_replays_the_terrain_refusal() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/jolt-record/terrain-refusal.txt");
        let text = std::fs::read_to_string(path).expect("terrain refusal");
        assert!(
            text.lines()
                .any(|row| row == "source JoltPhysicsBackend.cs 4573-4582")
        );
        let _guard = crate::terrain::test_refusal_lock();
        let placed = crate::PlacedBody {
            flags: crate::FlagBody {
                physical: false,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [10.0, 10.0, 10.0],
            half: [0.5, 0.5, 0.5],
        };
        let mut cases = 0u32;
        for chunk in text.split("\ncase ").skip(1) {
            let (name, body) = chunk.split_once('\n').expect("case");
            let max_bodies: u32 = fixture_line(body, "max_bodies ").parse().expect("max");
            let filled: usize = fixture_line(body, "filled ").parse().expect("filled");
            let live_before: usize = fixture_line(body, "live_before ").parse().expect("live");
            assert_eq!(filled, live_before, "{name}");
            let ini = format!("[Startup]\nphysics = Jolt\n[Jolt]\nMaxBodies = {max_bodies}\n");
            let config = Config::parse(&ini).expect("ini");
            let physics = Physics::start(&config, 1.0 / 11.0).expect("thread");
            for _ in 0..filled {
                assert!(
                    physics.create_placed(placed).expect("fill").changed,
                    "{name}"
                );
            }
            let base = crate::terrain::test_refusals(ferroan_diag::PHYSICS_MAX_BODIES);
            let first = physics.create_placed(placed);
            assert_eq!(
                first.is_err(),
                fixture_line(body, "missing_first ") == "true",
                "{name}"
            );
            if let Err(refusal) = &first {
                assert_eq!(*refusal, Refusal::Capacity, "{name}");
            }
            let failures_first: u64 = fixture_line(body, "failures_first ")
                .parse()
                .expect("first");
            assert_eq!(
                crate::terrain::test_refusals(ferroan_diag::PHYSICS_MAX_BODIES) - base,
                failures_first,
                "{name}"
            );
            let live_first: usize = fixture_line(body, "live_first ").parse().expect("live");
            assert_eq!(
                physics.placed_views().expect("views").len(),
                live_first,
                "{name}"
            );
            if first.is_ok() {
                assert!(physics.remove_body().expect("swap").changed, "{name}");
            }
            let swap = physics.create_placed(placed);
            assert_eq!(
                swap.is_err(),
                fixture_line(body, "missing_swap ") == "true",
                "{name}"
            );
            let failures_swap: u64 = fixture_line(body, "failures_swap ").parse().expect("swap");
            assert_eq!(
                crate::terrain::test_refusals(ferroan_diag::PHYSICS_MAX_BODIES) - base,
                failures_swap,
                "{name}"
            );
            let live_swap: usize = fixture_line(body, "live_swap ").parse().expect("live");
            assert_eq!(
                physics.placed_views().expect("views").len(),
                live_swap,
                "{name}"
            );
            cases += 1;
        }
        assert_eq!(cases, 2);
    }

    fn held_box() -> crate::PlacedBody {
        crate::PlacedBody {
            flags: crate::FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [80.0, 40.0, 30.5],
            half: [0.5, 0.5, 0.5],
        }
    }

    #[test]
    fn a_held_ray_and_body_run_on_the_step_that_follows() {
        let physics = Physics::for_frame(1.0 / 11.0).expect("thread");
        let (ray_tx, ray_rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        let pose = physics
            .frame_tick_held(
                1.0 / 11.0,
                vec![
                    HeldWork::Ray(ray_tx),
                    HeldWork::Body {
                        placed: held_box(),
                        reply: body_tx,
                    },
                ],
            )
            .expect("tick");
        assert!(pose.total_steps >= 1);
        assert_eq!(ray_rx.recv().expect("ray"), Ok(RayReply { hit: false }));
        let view = body_rx.recv().expect("body").expect("stored");
        assert!(view.position[2] < 30.5);
        assert!(view.awake);
        assert!(!view.pending);
    }

    #[test]
    fn a_zero_step_still_answers_held_work_and_leaves_the_pose() {
        let ini = "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n";
        let config = Config::parse(ini).expect("ini");
        let physics = Physics::start(&config, 1.0 / 11.0).expect("thread");
        let (ray_tx, ray_rx) = mpsc::channel();
        let (body_tx, body_rx) = mpsc::channel();
        let pose = physics
            .frame_tick_held(
                0.0,
                vec![
                    HeldWork::Ray(ray_tx),
                    HeldWork::Body {
                        placed: held_box(),
                        reply: body_tx,
                    },
                ],
            )
            .expect("tick");
        assert_eq!(pose.last_count, 0);
        assert_eq!(pose.total_steps, 0);
        assert_eq!(ray_rx.recv().expect("ray"), Ok(RayReply { hit: false }));
        let view = body_rx.recv().expect("body").expect("stored");
        assert_eq!(view.position[2].to_bits(), 30.5f32.to_bits());
        assert_eq!(view.position[0].to_bits(), 80.0f32.to_bits());
    }

    #[test]
    fn a_held_list_past_the_request_queue_comes_back() {
        let physics = Physics::for_frame(1.0 / 11.0).expect("thread");
        let mut held = Vec::new();
        let mut waiting = Vec::new();
        for _ in 0..=REQUEST_QUEUE {
            let (tx, rx) = mpsc::channel();
            held.push(HeldWork::Ray(tx));
            waiting.push(rx);
        }
        let (refusal, returned) = physics.frame_tick_held(0.0, held).expect_err("over");
        assert_eq!(refusal, Refusal::Full);
        assert_eq!(returned.len(), REQUEST_QUEUE + 1);
        assert_eq!(waiting[0].try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn a_post_that_misses_the_worker_returns_the_held_work() {
        let physics = Physics::for_frame(1.0 / 11.0).expect("thread");
        let share = physics.share.clone();
        drop(physics);
        let started = Instant::now();
        loop {
            let (tx, _rx) = mpsc::channel();
            match share.heartbeat_held(0.0, None, vec![HeldWork::Ray(tx)], None) {
                Err((Refusal::Stopped, returned)) => {
                    assert_eq!(returned.len(), 1);
                    break;
                }
                Ok(_) => {}
                Err((refusal, _)) => panic!("heartbeat returned {refusal}"),
            }
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "worker still taking heartbeats"
            );
        }
    }

    #[test]
    fn a_heartbeat_left_in_the_slot_at_shutdown_returns_the_held_work() {
        // The post lands after the thread's last drain; the receiver then
        // drops the job unanswered.
        let (slot_tx, slot_rx) = mpsc::sync_channel(1);
        let (reply_tx, reply_rx) = mpsc::channel();
        let (ray_tx, ray_rx) = mpsc::channel();
        let job = Job::Heartbeat {
            frame_seconds: 0.0,
            hold: None,
            reply: HeldReply::new(vec![HeldWork::Ray(ray_tx)], reply_tx),
            characters: None,
        };
        assert!(slot_tx.send(job).is_ok());
        drop(slot_rx);
        let (refusal, returned) = reply_rx.recv().expect("answered").expect_err("stopped");
        assert_eq!(refusal, Refusal::Stopped);
        assert_eq!(returned.len(), 1);
        assert_eq!(ray_rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn the_first_heartbeat_is_full_dilation_and_a_later_zero_step_is_not() {
        let physics = Physics::for_frame(1.0 / 11.0).expect("thread");
        let first = physics.frame_tick(0.0).expect("first");
        assert_eq!(first.time_dilation_bits, 1.0f32.to_bits());
        std::thread::sleep(Duration::from_millis(20));
        let second = physics.frame_tick(0.0).expect("second");
        assert_eq!(second.time_dilation_bits, 0.0f32.to_bits());
    }

    /// An ordinary region never places the drop box.
    #[test]
    fn an_ordinary_region_omits_the_stock_box() {
        let physics = Physics::for_frame(1.0 / 11.0).expect("thread");
        let held = physics.frame_tick(0.0).expect("zero");
        assert!(held.ready);
        assert!(held.stock_box.is_none());
        let stepped = physics.frame_tick(f64::from(1.0f32 / 11.0)).expect("step");
        assert!(stepped.stock_box.is_none());
        assert!(physics.sample().expect("sample").stock_box.is_none());
        assert!(physics.placed_views().expect("views").is_empty());
    }

    /// A heartbeat that takes no backend step leaves the placed box where it
    /// was. The next sample is that same cached pose.
    #[test]
    fn a_zero_step_reply_keeps_the_stock_box() {
        let text = "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 45\n";
        let config = Config::parse(text).expect("ini");
        let physics = Physics::start_stock(&config, 1.0 / 11.0).expect("thread");
        let first = physics.frame_tick(0.0).expect("first");
        assert_eq!(first.last_count, 0);
        assert_eq!(first.total_steps, 0);
        let box_at_rest = first.stock_box.expect("placed");
        assert_eq!(box_at_rest.position_bits, STOCK_START.map(f32::to_bits));
        assert_eq!(box_at_rest.velocity_bits, [0; 3]);
        let second = physics.frame_tick(0.0).expect("second");
        assert_eq!(second.last_count, 0);
        assert_eq!(second.total_steps, 0);
        assert_eq!(second.stock_box, Some(box_at_rest));
        assert_eq!(
            physics.sample().expect("sample").stock_box,
            Some(box_at_rest)
        );
    }

    /// Removing the drop box clears the cache. An empty table does not keep
    /// the old pose, and a static body that reuses the index is not that box.
    #[test]
    fn removing_the_stock_box_clears_the_cached_pose() {
        let physics = Physics::for_stock_drop(1.0 / 11.0).expect("thread");
        let first = physics.frame_tick(f64::from(1.0f32 / 11.0)).expect("step");
        assert!(first.stock_box.is_some());
        assert!(physics.remove_body().expect("remove").changed);
        let empty = physics.frame_tick(f64::from(1.0f32 / 11.0)).expect("empty");
        assert!(empty.stock_box.is_none());
        assert!(physics.placed_views().expect("empty views").is_empty());
        let placed = crate::PlacedBody {
            flags: crate::FlagBody {
                physical: false,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [14.0, 31.0, 42.0],
            half: [0.5, 0.5, 0.5],
        };
        assert!(physics.create_placed(placed).expect("insert").changed);
        let reused = physics
            .frame_tick(f64::from(1.0f32 / 11.0))
            .expect("reused");
        assert!(reused.stock_box.is_none());
        let views = physics.placed_views().expect("views");
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].position[0].to_bits(), 14.0f32.to_bits());
        assert_eq!(views[0].position[1].to_bits(), 31.0f32.to_bits());
        assert_eq!(views[0].position[2].to_bits(), 42.0f32.to_bits());
    }

    /// The replacement reuses the index before another heartbeat. The empty
    /// heartbeat is not what clears the cache: removal already did.
    #[test]
    fn replacing_the_stock_box_before_the_next_heartbeat_is_not_that_box() {
        let physics = Physics::for_stock_drop(1.0 / 11.0).expect("thread");
        let first = physics.frame_tick(f64::from(1.0f32 / 11.0)).expect("step");
        assert!(first.stock_box.is_some());
        assert!(physics.remove_body().expect("remove").changed);
        let placed = crate::PlacedBody {
            flags: crate::FlagBody {
                physical: false,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [14.0, 31.0, 42.0],
            half: [0.5, 0.5, 0.5],
        };
        assert!(physics.create_placed(placed).expect("insert").changed);
        assert!(physics.sample().expect("sample").stock_box.is_none());
        let views = physics.placed_views().expect("views");
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].position[0].to_bits(), 14.0f32.to_bits());
        assert_eq!(views[0].position[1].to_bits(), 31.0f32.to_bits());
        assert_eq!(views[0].position[2].to_bits(), 42.0f32.to_bits());
        let reused = physics
            .frame_tick(f64::from(1.0f32 / 11.0))
            .expect("reused");
        assert!(reused.stock_box.is_none());
    }

    /// Samples before `land-start` are the pose read after the backend step.
    /// The pose is empty before the first reply. The contact sample is not
    /// continued free flight.
    #[test]
    fn the_stock_frame_reads_the_drop_box_after_the_reply() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/jolt-record/drop");
        let samples = std::fs::read_to_string(root.join("samples.txt")).expect("samples");
        let events = std::fs::read_to_string(root.join("events.txt")).expect("events");
        let config = std::fs::read_to_string(root.join("config.txt")).expect("config");
        let provenance = std::fs::read_to_string(root.join("provenance.txt")).expect("provenance");
        assert_eq!(drop_header(&config, "Gravity "), "C11CE80A");
        assert_eq!(drop_header(&config, "PrimLinearDamping "), "3CA3D70A");
        assert_eq!(drop_header(&config, "CollisionSteps "), "6");
        let heartbeat = f32::from_bits(
            u32::from_str_radix(drop_header(&provenance, "simulate_dt_f32 "), 16).expect("dt"),
        );
        assert_eq!(heartbeat.to_bits(), 0x3DBA_2E8C);
        let contact = events
            .lines()
            .find(|line| line.contains("phase=land-start"))
            .map(|line| drop_token(line, "i").parse::<u32>().expect("index"))
            .expect("land-start");
        assert_eq!(contact, 11);
        let physics = Physics::for_stock_drop(heartbeat).expect("thread");
        let before = physics.sample().expect("before");
        assert!(!before.ready);
        assert!(before.stock_box.is_none());
        for index in 0..contact {
            let pose = physics.frame_tick(f64::from(heartbeat)).expect("tick");
            assert!(pose.ready);
            let body = pose.stock_box.expect("box");
            let sampled = physics
                .sample()
                .expect("sample")
                .stock_box
                .expect("sampled");
            assert_eq!(sampled, body);
            let line = samples
                .lines()
                .find(|line| line.starts_with(&format!("i={index} ")))
                .unwrap_or_else(|| panic!("sample {index}"));
            assert_eq!(
                body.position_bits,
                [
                    drop_bits(line, "px"),
                    drop_bits(line, "py"),
                    drop_bits(line, "pz"),
                ],
                "sample {index} position"
            );
            assert_eq!(
                body.velocity_bits,
                [
                    drop_bits(line, "vx"),
                    drop_bits(line, "vy"),
                    drop_bits(line, "vz"),
                ],
                "sample {index} velocity"
            );
            assert_eq!(drop_token(line, "touching"), "0");
        }
        let landed = physics.frame_tick(f64::from(heartbeat)).expect("contact");
        let landed_box = landed.stock_box.expect("landed box");
        let contact_line = samples
            .lines()
            .find(|line| line.starts_with("i=11 "))
            .expect("contact sample");
        assert_ne!(
            landed_box.velocity_bits[2],
            drop_bits(contact_line, "vz"),
            "contact is not free flight"
        );
    }

    fn drop_header<'a>(text: &'a str, key: &str) -> &'a str {
        text.lines()
            .find_map(|line| line.strip_prefix(key))
            .unwrap_or_else(|| panic!("missing {key}"))
            .trim()
    }

    fn drop_token<'a>(line: &'a str, key: &str) -> &'a str {
        let prefix = format!("{key}=");
        line.split_whitespace()
            .find_map(|word| word.strip_prefix(&prefix))
            .unwrap_or_else(|| panic!("missing {key}"))
    }

    /// Q153e: what the frame's subscription window is for, measured on a real
    /// worker.
    ///
    /// The frame's reconcile raises `SUBSCRIBED_MS` from zero to the pin's 100
    /// (`pa.SubscribeEvents(100)` straight after `AddAvatar`:
    /// `ScenePresence.cs` 5547 at Pin9, 5557 at Pin10), and
    /// [`crate::marker_descriptor`] reads it as
    /// `wants_contact_events`. The backend then gates the report on that window:
    /// `push_character_body_contact` (`native/avatar.rs`) drops a `Persist` when
    /// neither side wants events, and lets a `Begin` and an `End` through. The
    /// recorded fixture is the same difference —
    /// `fixtures/jolt-record/avatar-contacts.txt`'s `standing` case runs
    /// `wants 0` and answers one `begin` on beat 0 and nothing on beats 1-11,
    /// while `stepping` runs `wants 1` and a `persist` every beat.
    ///
    /// Two characters on one worker at two X, one at each window, so the
    /// difference is measured and not argued. What the run shows is three things
    /// and the test pins all three: the create frame tells both (Jolt reports a
    /// `Begin` for a character that is already at rest, and a `Begin` is not
    /// gated); the frame after it ends the zero-window avatar and answers
    /// [`crate::UNIT_W`] for it while the windowed one keeps its plane; and from
    /// then on the zero-window avatar is told nothing at all, because
    /// [`crate::collision::ActorSets::end_frame`] only ends an id it still holds
    /// in `collided_last` and that frame removed it. So a zero window does not
    /// leave an avatar with no plane, it leaves one with a plane frozen at the
    /// last frame it was told — which is why the pin subscribes every root
    /// avatar and why Q153e raises the window.
    #[test]
    fn a_window_of_zero_freezes_the_plane_one_frame_after_the_create() {
        const TERRAIN: f32 = 25.0;
        /// How far the plane's W may sit from the ground it was measured on. The
        /// contact points are at 25.000013 and the capsule rests a little above
        /// the heightmap, so this is the same tolerance the scene side uses.
        const PLANE_W_TOLERANCE: f32 = 0.05;
        const SUBSEQUENT: u32 = 12;

        let shipped =
            Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n").expect("ini");
        let physics = Physics::start(&shipped, 1.0 / 11.0).expect("thread");
        let cells = crate::native::REGION_METRES.pow(2);
        physics
            .set_scene_terrain(&vec![TERRAIN; cells])
            .expect("the terrain");

        /// One character at rest on the terrain, as the frame's reconcile builds
        /// it. The window is the only thing the two differ in.
        fn at_rest(user_data: u32, x: f32, window: i32) -> CharacterCreate {
            CharacterCreate {
                desc: crate::marker_descriptor(crate::MarkerRequest {
                    position: [
                        x,
                        60.0,
                        TERRAIN + crate::stand_half_for(crate::DEFAULT_AVATAR_SIZE),
                    ],
                    orientation: [0.0, 0.0, 0.0, 1.0],
                    size: crate::DEFAULT_AVATAR_SIZE,
                    jump_speed: 6.0,
                    subscribed_ms: window,
                    user_data,
                }),
                desired: [0.0, 0.0, 0.0],
                jump: false,
                flying: false,
                generation: 0,
            }
        }

        /// The plane the dispatch answered for `local_id`, or `None` when it
        /// answered none. An avatar the frame did not tell is absent and keeps
        /// the plane it had, which is the whole of the third assertion below.
        fn plane_of(planes: &[(u32, [f32; 4])], local_id: u32) -> Option<[f32; 4]> {
            planes
                .iter()
                .find(|(id, _)| *id == local_id)
                .map(|(_, p)| *p)
        }

        let (windowed, blind) = (11u32, 22u32);
        let (_pose, created) = physics
            .frame_tick_held_characters(
                1.0 / 11.0,
                Vec::new(),
                CharacterWork {
                    create: vec![at_rest(windowed, 100.0, 100), at_rest(blind, 120.0, 0)],
                    ..CharacterWork::default()
                },
            )
            .expect("the create post");
        assert!(
            created.refused.is_empty(),
            "a character the scene refused proves nothing: {:?}",
            created.refused
        );
        assert_eq!(
            created.created.len(),
            2,
            "the create answered fewer than both: {:?}",
            created.created
        );
        // The loop below asserts once per plane, so an empty answer would run none
        // of them and frame two's comparison would then match None against None.
        assert_eq!(
            created.planes.len(),
            2,
            "the create frame answered {} planes and not both avatars'",
            created.planes.len()
        );
        for local_id in [windowed, blind] {
            assert!(
                plane_of(&created.planes, local_id).is_some(),
                "avatar {local_id} was not told on the frame it landed: {:?}",
                created.planes
            );
        }

        // Frame one of the run: both avatars are at rest on the terrain, Jolt
        // reports a `Begin` for each, and a `Begin` is not gated by the window,
        // so both are told and both are told the ground under them.
        for (local_id, plane) in &created.planes {
            assert!(
                *plane != crate::UNIT_W,
                "avatar {local_id} was told nothing on the frame it landed: {plane:?}"
            );
            assert!(
                plane[2] > crate::AVATAR_FEET_NORMAL_Z,
                "the feet contact on avatar {local_id} did not qualify: {plane:?}"
            );
            assert!(
                (plane[3] - TERRAIN).abs() < PLANE_W_TOLERANCE,
                "avatar {local_id}'s plane is not the terrain it rests on: {plane:?}"
            );
        }

        // Frame two: the windowed avatar is still in contact and still told; the
        // zero-window one has no `Persist` report to show, so `end_frame` ends it
        // and the dispatch answers unit W for it.
        let (_pose, ended) = physics
            .frame_tick_held_characters(1.0 / 11.0, Vec::new(), CharacterWork::default())
            .expect("the first heartbeat");
        assert_eq!(
            plane_of(&ended.planes, windowed),
            plane_of(&created.planes, windowed),
            "the windowed avatar's plane moved between two frames at rest"
        );
        assert_eq!(
            plane_of(&ended.planes, blind),
            Some(crate::UNIT_W),
            "a zero window kept the create frame's plane: {:?}",
            ended.planes
        );

        // And from then on the zero-window avatar is not told at all: it left
        // `collided_last` on the frame above, so `end_frame` has nothing to end
        // and the dispatch names neither avatar it stopped telling. The frame
        // reads an absent avatar as "keeps the plane it had", and the plane it
        // had is the unit W it was just told.
        for frame in 0..SUBSEQUENT {
            let (_pose, answer) = physics
                .frame_tick_held_characters(1.0 / 11.0, Vec::new(), CharacterWork::default())
                .expect("a heartbeat");
            let windowed_plane = plane_of(&answer.planes, windowed)
                .unwrap_or_else(|| panic!("frame {frame}: the windowed avatar went untold"));
            assert!(
                windowed_plane != crate::UNIT_W,
                "frame {frame}: the windowed avatar lost its plane: {:?}",
                answer.planes
            );
            assert!(
                (windowed_plane[3] - TERRAIN).abs() < PLANE_W_TOLERANCE,
                "frame {frame}: the windowed avatar's plane left the terrain: {windowed_plane:?}"
            );
            assert_eq!(
                plane_of(&answer.planes, blind),
                None,
                "frame {frame}: a zero-window avatar was told again: {:?}",
                answer.planes
            );
        }
    }

    /// Q153e's jump case on a real worker, and the brief's "a jump".
    ///
    /// The plane is the contact's and not the avatar's, so a jump takes it away
    /// and the landing brings it back. While the character is in the air the
    /// backend reports no contact, the dispatch has an empty set for it and
    /// `EndFrame` ends it, and an empty set is unit W
    /// (`ScenePresence.cs` 5708-5709 at Pin9, 5718-5719 at Pin10) — the same
    /// reading the constant carries when nothing ever qualified.
    ///
    /// The jump is the production post and not a teleport. `CharacterMovement::jump`
    /// is `_jumpLatched` sent as it stands (`JoltCharacter.cs` 245), the backend
    /// turns it into `vz = jump_speed` while the character is on walkable ground
    /// (`native/avatar.rs`'s `jump_requested && on_walkable`), and the drained
    /// state's own `position` and `ground_state` say the character really left the
    /// ground rather than the plane merely flickering. `ground_state` is
    /// `JPH_GroundState`: 0 OnGround, 1 OnSteepGround, 2 NotSupported, 3 InAir.
    #[test]
    fn a_jump_takes_the_plane_away_and_the_landing_brings_it_back() {
        const TERRAIN: f32 = 25.0;
        const JUMP_SPEED: f32 = 6.0;
        /// The plane's W may sit from the ground it was measured on by no more than
        /// the penetration the solver leaves, which is the tolerance the scene side
        /// uses for the same reading.
        const PLANE_W_TOLERANCE: f32 = 0.05;
        /// How far above its resting seat the jump has to carry the character for
        /// the test to call it a jump. `jump_speed` is 6 m/s against the region's
        /// gravity, so the rise is far above this; the figure is here to refuse a
        /// run that only ever hopped.
        const MIN_RISE: f32 = 0.5;

        let shipped =
            Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n").expect("ini");
        let physics = Physics::start(&shipped, 1.0 / 11.0).expect("thread");
        let cells = crate::native::REGION_METRES.pow(2);
        physics
            .set_scene_terrain(&vec![TERRAIN; cells])
            .expect("the terrain");

        let local_id = 31u32;
        let (_pose, created) = physics
            .frame_tick_held_characters(
                1.0 / 11.0,
                Vec::new(),
                CharacterWork {
                    create: vec![CharacterCreate {
                        desc: crate::marker_descriptor(crate::MarkerRequest {
                            position: [
                                100.0,
                                60.0,
                                TERRAIN + crate::stand_half_for(crate::DEFAULT_AVATAR_SIZE),
                            ],
                            orientation: [0.0, 0.0, 0.0, 1.0],
                            size: crate::DEFAULT_AVATAR_SIZE,
                            jump_speed: JUMP_SPEED,
                            // The window the frame carries at construction
                            // (Q153e), so the character answers a plane every frame
                            // it is in contact and not only its first.
                            subscribed_ms: 100,
                            user_data: local_id,
                        }),
                        desired: [0.0, 0.0, 0.0],
                        jump: false,
                        flying: false,
                        generation: 0,
                    }],
                    ..CharacterWork::default()
                },
            )
            .expect("the create post");
        assert!(created.refused.is_empty(), "refused: {:?}", created.refused);
        assert_eq!(
            created.created.len(),
            1,
            "the create answered neither one handle nor two: {:?}",
            created.created
        );
        let (id, handle) = created.created[0];
        assert_eq!(id, local_id, "the answer carries the wrong id");
        assert_ne!(handle, 0, "the answer carries no handle");

        /// The plane this post answered for `local_id`, or `None` when it answered
        /// none, and the state that came with it.
        fn answered<'a>(
            planes: &'a [(u32, [f32; 4])],
            states: &'a [crate::SceneCharacterState],
            local_id: u32,
        ) -> (Option<[f32; 4]>, Option<&'a crate::SceneCharacterState>) {
            (
                planes
                    .iter()
                    .find(|(id, _)| *id == local_id)
                    .map(|(_, p)| *p),
                states.iter().find(|state| state.user_data == local_id),
            )
        }

        // Settle first. The character is at rest on the terrain, so it is supported
        // and told the ground under it.
        let mut rest_z = 0.0f32;
        for frame in 0..5u32 {
            let (_pose, answer) = physics
                .frame_tick_held_characters(1.0 / 11.0, Vec::new(), CharacterWork::default())
                .expect("a settling heartbeat");
            let (plane, state) = answered(&answer.planes, &answer.states, local_id);
            let plane = plane.unwrap_or_else(|| panic!("frame {frame}: no plane at rest"));
            assert_ne!(plane, crate::UNIT_W, "frame {frame}: {plane:?}");
            assert!(
                (plane[3] - TERRAIN).abs() < PLANE_W_TOLERANCE,
                "frame {frame}: the plane's W is {:?} and the terrain is {TERRAIN}",
                plane[3]
            );
            let state = state.expect("the state of a character the frame owns");
            assert!(state.supported, "frame {frame}: not supported at rest");
            rest_z = state.position[2];
        }

        // The jump: one post carrying `_jumpLatched`.
        let (_pose, _) = physics
            .frame_tick_held_characters(
                1.0 / 11.0,
                Vec::new(),
                CharacterWork {
                    movement: vec![CharacterMovement {
                        handle,
                        desired: [0.0, 0.0, 0.0],
                        jump: true,
                        flying: false,
                        generation: 0,
                    }],
                    ..CharacterWork::default()
                },
            )
            .expect("the jump post");

        // Airborne: the plane goes, and the character is above its seat and off the
        // ground. Both halves, because a plane that went while the character never
        // left would prove nothing about the jump. The whole rise is walked and not
        // one frame of it, so the peak and the ground state are read off the arc:
        // no frame of the rise may answer a plane. The walk stops past the apex,
        // where the fall begins and the landing check below owns the plane again.
        let mut gone = None;
        let mut rise = 0.0f32;
        let mut off_ground = false;
        let mut last_z = rest_z;
        for frame in 0..40u32 {
            let (_pose, answer) = physics
                .frame_tick_held_characters(1.0 / 11.0, Vec::new(), CharacterWork::default())
                .expect("an airborne heartbeat");
            let (plane, state) = answered(&answer.planes, &answer.states, local_id);
            let rising = match state {
                Some(state) => {
                    let z = state.position[2];
                    rise = rise.max(z - rest_z);
                    off_ground |= state.ground_state != 0;
                    let rising = z > last_z;
                    last_z = z;
                    rising
                }
                None => true,
            };
            match plane {
                Some(plane) if plane != crate::UNIT_W && rising => panic!(
                    "frame {frame}: the character is off the ground and still told \
                     a plane: {plane:?}"
                ),
                _ => {
                    gone.get_or_insert(frame);
                }
            }
            if gone.is_some() && !rising {
                break;
            }
        }
        let gone =
            gone.unwrap_or_else(|| panic!("the jump never took the plane away; rise {rise}"));
        assert!(
            rise > MIN_RISE,
            "the character rose {rise} m, which is not a jump off {JUMP_SPEED} m/s"
        );
        assert!(
            off_ground,
            "the plane went on frame {gone} and the character's ground state never \
             left OnGround"
        );

        // And the landing: the plane comes back, on the terrain, with the character
        // supported again.
        let mut landed = None;
        for frame in 0..120u32 {
            let (_pose, answer) = physics
                .frame_tick_held_characters(1.0 / 11.0, Vec::new(), CharacterWork::default())
                .expect("a falling heartbeat");
            let (plane, state) = answered(&answer.planes, &answer.states, local_id);
            if let (Some(plane), Some(state)) = (plane, state)
                && plane != crate::UNIT_W
                && state.supported
            {
                assert!(
                    (plane[3] - TERRAIN).abs() < PLANE_W_TOLERANCE,
                    "the landing's plane's W is {:?} and the terrain is {TERRAIN}",
                    plane[3]
                );
                landed.get_or_insert(frame);
                break;
            }
        }
        assert!(
            landed.is_some(),
            "the character never came back to the ground it jumped from"
        );
    }

    /// The `physics.contact-hold` drop count, read the way `native.rs`'s
    /// contact-log and scene-ring cases read `physics.contacts`: the crate's
    /// shared limit lock serialises the tests that report an id, so a delta taken
    /// inside one is exact. The two ids are read apart because they count two
    /// different losses, and this helper names the one the hold reports.
    fn hold_drops() -> u64 {
        let needle = "ferroan_limit_hits_total{limit=\"physics.contact-hold\",action=\"drop\"} ";
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// The `physics.contacts` drop count — the contact ring's own readout, and the
    /// one this id was kept apart from. The hold's case reads it beside its own
    /// and asserts it does not move, which is the separation the two ids exist
    /// for: a refusal of the hold says nobody took a report the drain kept, and
    /// must not read as a report the engine could not keep.
    fn ring_drops() -> u64 {
        let needle = "ferroan_limit_hits_total{limit=\"physics.contacts\",action=\"drop\"} ";
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// `count` reports, each naming its own index in `a`, so a test can tell which
    /// end of the list a bound kept.
    fn reports(count: usize) -> Vec<crate::SceneContactReport> {
        (0..count)
            .map(|index| crate::SceneContactReport {
                a: u32::try_from(index).expect("an index fits a local id"),
                b: 1,
                phase: crate::SceneContactPhase::Begin,
                point: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                relative_speed: 0.0,
                impulse: 0.0,
                user_a: 0,
                child_user_a: 0,
                user_b: 0,
                child_user_b: 0,
            })
            .collect()
    }

    /// Q842b1, the review of `99f3f6325e`: the hold the dispatch keeps for
    /// `Physics::scene_contacts` is bounded by the ring's own cap, keeps what it
    /// can hold in push order, and counts what it refuses.
    ///
    /// `ReportRing::push` is the precedent this follows: a report a full ring
    /// cannot take is counted and dropped, the ring keeps what it already holds,
    /// and the drain still reports it in the order it filled. The hold is the
    /// second place one report can be lost — the drain takes the report out of the
    /// ring on every heartbeat, so a reader later than the cap would never see it
    /// — and it is bounded by the same cap and refused at the same end. The count
    /// is its own id, `physics.contact-hold`, and not the `physics.contacts` the
    /// ring reports: a region that never opens the door would otherwise fill the
    /// hold and then turn the ring's readout into a permanent report, so the two
    /// losses say their own names. `docs/limits/physics.contact-hold.md` states
    /// the bound, the end refused and what a hit on it means.
    #[test]
    fn the_unread_hold_is_bounded_by_the_ring_cap_and_counts_what_it_refuses() {
        // The crate's shared limit lock, for the reason `native.rs`'s contact-log
        // case names beside it.
        let _limits = crate::terrain::test_refusal_lock();
        let before = hold_drops();
        let ring_before = ring_drops();
        let cap = crate::native::CONTACT_RING_CAP;
        let mut held = Vec::new();
        // A heartbeat's worth inside the cap is held whole and in push order, and
        // a read empties it — the other half of "since this door was last read".
        hold_unread(&mut held, reports(7));
        assert_eq!(held.len(), 7);
        assert_eq!(
            held.iter().map(|report| report.a).collect::<Vec<u32>>(),
            (0..7).collect::<Vec<u32>>(),
            "the hold reordered the reports it took"
        );
        assert_eq!(std::mem::take(&mut held).len(), 7);
        assert!(held.is_empty(), "the read left reports behind");
        assert_eq!(
            hold_drops(),
            before,
            "a hold inside its cap was counted as a refusal"
        );
        // Past the cap, the cap's worth already held survives and the newest
        // reports are refused, counted once.
        hold_unread(&mut held, reports(cap + 5));
        assert_eq!(held.len(), cap, "the hold grew past the ring's own cap");
        assert_eq!(
            held.first().map(|report| report.a),
            Some(0),
            "the hold kept the newest reports and dropped the oldest"
        );
        assert_eq!(
            held.last().map(|report| report.a),
            Some(u32::try_from(cap - 1).expect("the cap fits a local id")),
            "the hold did not keep the reports up to its cap"
        );
        assert_eq!(hold_drops(), before + 1, "the refusal was not counted");
        // A second batch against a full hold refuses all of it and counts again,
        // leaving what was held untouched.
        hold_unread(&mut held, reports(3));
        assert_eq!(held.len(), cap, "a full hold took more reports");
        assert_eq!(
            hold_drops(),
            before + 2,
            "the second refusal was not counted"
        );
        // The separation the two ids exist for. Neither refusal moved the ring's
        // own readout, so `physics.contacts` still says only what the engine could
        // not keep and a region that never opens the door cannot make it say
        // otherwise forever.
        assert_eq!(
            ring_drops(),
            ring_before,
            "a refusal of the hold moved the contact ring's readout"
        );
    }

    fn drop_bits(line: &str, key: &str) -> u32 {
        u32::from_str_radix(drop_token(line, key), 16).expect("hex")
    }

    /// The contact-subscription batch admits at most the scene's box slots
    /// (`physics.contact-batch`, Q932): a batch past it is refused before any
    /// setter runs and stores nothing, a batch at the cap runs and counts every
    /// entry that found its prim, and an entry naming a local the scene does not
    /// hold is not counted.
    ///
    /// C# has no batch API to bound — `JoltPrim.SubscribeEvents` and
    /// `UnSubscribeEvents` (`JoltPrim.cs` 2286–2296 at Pin9 `41f18f983b`) are
    /// per-prim and one call moves one prim, from
    /// `SceneObjectPart.UpdatePhysicsSubscribedEvents` — so the batch is
    /// Ferroan's own surface and the bound is its own.
    ///
    /// The bound **is** reachable from a region, and the sentence that said
    /// otherwise here until Q932 review FIX 2 was wrong. It counts the scene's
    /// box slots and the entries count parts, and a welded child takes an entry
    /// without taking a slot, so the frame's batch — the parts whose gate moved,
    /// a subset of the placed set — can name more entries than the bound while
    /// the worker holds every one of them. The case below pins that arithmetic
    /// and the frame now chunks at [`Physics::contact_event_batch_cap`] instead
    /// of sending one batch. The reasoning is
    /// [`Physics::set_scene_prim_contact_events`]'s and the shape is
    /// `the_material_batches_stop_at_the_scene_box_slots` in `materials.rs`,
    /// which the five setter batches share one admission with.
    #[test]
    fn the_contact_subscription_batch_stops_at_the_scene_box_slots() {
        // `MaxBodies = 4`: terrain holds one slot, so the box slots are 3, as
        // the material batch's own test reads them from the same table.
        let config = Config::parse(
            "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\nMaxBodies = 4\n",
        )
        .expect("ini");
        let physics = Physics::start_unbudgeted(&config, 1.0 / 11.0).expect("thread");
        let static_prim = |local: u32| crate::ScenePrim {
            local,
            shape: crate::ScenePrimShape::Analytic(crate::AnalyticShape::Box {
                half: [0.5, 0.5, 0.5],
            }),
            position: [10.0, 40.0, 30.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            sensor: false,
            phantom: false,
            physical: false,
            convex: false,
            shape_none: false,
            dynamics: None,
            link_root: local,
            friction: 0.7,
            restitution: 0.3,
            rotation_axis_locks: 0,
            wants_contact_events: false,
        };
        assert_eq!(
            physics
                .sync_scene_prims(Vec::new(), vec![static_prim(7001), static_prim(7002)])
                .expect("sync"),
            2
        );
        let slots = 3usize;

        // One entry past the cap: refused before any setter runs, and the
        // readout names the route that tripped it rather than the material one
        // beside it, which shares the admission.
        let refused = physics
            .set_scene_prim_contact_events(vec![(7001u32, true); slots + 1])
            .expect_err("oversized contact batch");
        assert!(
            matches!(refused, crate::native::NativeError::Bounds),
            "{refused:?}"
        );
        assert!(
            ferroan_diag::metrics().contains("physics.contact-batch"),
            "the refusal left no readout under its own id"
        );

        // At the cap the batch runs, and an entry whose gate already stood at
        // the value asked for counts as found: most of a refresh pass is those,
        // the frame's own diff having run first.
        assert_eq!(
            physics
                .set_scene_prim_contact_events(vec![
                    (7001u32, true),
                    (7002u32, true),
                    (7001u32, true),
                ])
                .expect("contact batch at the cap"),
            slots,
            "three entries, two prims, every one of them found"
        );

        // A local the scene holds neither as a part nor as a welded child is
        // not counted, and the one it does hold is.
        assert_eq!(
            physics
                .set_scene_prim_contact_events(vec![(9999u32, true), (7001u32, false)])
                .expect("contact batch"),
            1,
            "9999 is in no table, so only 7001's flip is answered"
        );
    }

    /// The same setter's **welded-child** arm, which the batch bound above never
    /// reaches: both of its parts are solo and the one local it does not hold is
    /// in no table at all. A child the drain has welded has left `prims` for its
    /// root's `children`, so its gate is moved by the second arm and not the
    /// first, and the frame's route collects a member's own local too —
    /// `sync_prim_bodies` zips a group's stored and new descriptors and takes
    /// every part whose gate moved — so a group whose root's script changed state
    /// moves its members' gates through this arm. The pin's shape is the one the
    /// setter's doc records: the child subscribes its own actor and the pair it
    /// is named in belongs to the linkset, which is
    /// `JoltPrim.SubscribeEvents` (`JoltPrim.cs` 2286-2296 at Pin9
    /// `41f18f983b`) flipping a gate where the part stands.
    ///
    /// What this witnesses is that the arm is **reached and answered**: a welded
    /// child is counted where a local in no table is not. What it cannot witness
    /// is **which entry** the arm wrote, and the case says so rather than
    /// implying more. The child's descriptor gate is read only inside
    /// `RegionScene::frame_prims`, which is `pub(crate)` and reaches a test only
    /// through the dispatch, and the root's body record only through a contact
    /// the Persist gate forwards; no readout at this crate's public seam carries
    /// either — `ScenePrimState`, `PrimBodyState` and `PrimRead` each name the
    /// part's pose, mass and cook and no subscription — so a setter that wrote
    /// the root's descriptor for the child, or one that moved the root's body
    /// record with it, would leave this case green. A readout that could tell the
    /// two apart is a production change to a shared crate and is not this row's.
    #[test]
    fn a_welded_child_is_answered_by_the_contact_subscription_seam() {
        let config = Config::parse(
            "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\nMaxBodies = 4\n",
        )
        .expect("ini");
        let physics = Physics::start_unbudgeted(&config, 1.0 / 11.0).expect("thread");
        let physical = |local: u32, at: f32| crate::ScenePrim {
            local,
            shape: crate::ScenePrimShape::Analytic(crate::AnalyticShape::Box {
                half: [0.5, 0.5, 0.5],
            }),
            position: [at, 128.0, 40.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            sensor: false,
            phantom: false,
            physical: true,
            convex: false,
            shape_none: false,
            dynamics: Some(crate::PrimDynamics {
                density: 1000.0,
                gravity_modifier: 1.0,
                buoyancy: 0.0,
            }),
            link_root: local,
            friction: 0.7,
            restitution: 0.3,
            rotation_axis_locks: 0,
            wants_contact_events: false,
        };
        assert_eq!(
            physics
                .sync_scene_prims(
                    Vec::new(),
                    vec![physical(7001, 128.0), physical(7002, 130.0)]
                )
                .expect("sync"),
            2
        );
        // The link as `LinkChild` takes it and the heartbeat that welds it. Until
        // that drain runs the child keeps the body it has and is still its own
        // entry, so the arm below is the one a welded child takes and not a solo
        // part's; the readout is what tells the two apart.
        assert!(physics.link_scene_prim(7002, 7001).expect("link"));
        physics.heartbeat(1.0 / 11.0).expect("heartbeat");
        let welded = physics
            .scene_prim_state(7002)
            .expect("read")
            .expect("the child is in the scene");
        assert!(welded.welded && !welded.body, "the drain did not weld it");

        // A welded child is found and answered: the arm resolves `linked_to`, the
        // root's entry and the child inside it, and every one of those three
        // answers `PrimSet::found`.
        assert_eq!(
            physics
                .set_scene_prim_contact_events(vec![(7002u32, true)])
                .expect("contact batch"),
            1,
            "a welded child the drain moved into its root's children table"
        );
        // The same child asked again is answered too — the unchanged skip counts
        // as found, as the setter's own doc says, most of a refresh pass being
        // those — while a local the scene holds neither as a part nor as a welded
        // child is not.
        assert_eq!(
            physics
                .set_scene_prim_contact_events(vec![(7002u32, true), (9999u32, true)])
                .expect("contact batch"),
            1,
            "9999 is in no table, so only the child's answer is counted"
        );
    }

    /// Four parts over three box slots: the bound refuses the four together and
    /// answers them split, which is the arithmetic Q932 review FIX 2 turns on.
    ///
    /// The review's own measurement at its own figures. `physics.contact-batch`
    /// admits a batch against the scene's **body slots** — `[Jolt] MaxBodies`
    /// less the one the terrain holds — and the entries count **parts**, and the
    /// two are different numbers for a linkset: a welded child has left `prims`
    /// for its root's `children` and takes no slot, yet the frame's refresh
    /// collects one entry per changed part across every root it holds. Two prims
    /// welded and two more placed is four entries against three slots, every one
    /// of which the worker answers on its own, and the review measured the four
    /// sent together coming back `Bounds` "before any write".
    ///
    /// This is the seam's half of that. The frame's half — that it chunks at
    /// [`Physics::contact_event_batch_cap`] and that the chunks cover every
    /// changed part — is `four_gates_over_three_body_slots_reach_the_worker_as_chunks`
    /// in `ferroan-scene`'s `frame/tests/contact_subscription.rs`, which witnesses
    /// the answer through the worker's own delivery post rather than through a
    /// count, because a count here cannot say which entry was written.
    #[test]
    fn four_parts_over_three_box_slots_are_answered_in_chunks() {
        let config = Config::parse(
            "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\nMaxBodies = 4\n",
        )
        .expect("ini");
        let physics = Physics::start_unbudgeted(&config, 1.0 / 11.0).expect("thread");
        let physical = |local: u32, at: f32| crate::ScenePrim {
            local,
            shape: crate::ScenePrimShape::Analytic(crate::AnalyticShape::Box {
                half: [0.5, 0.5, 0.5],
            }),
            position: [at, 128.0, 40.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            sensor: false,
            phantom: false,
            physical: true,
            convex: false,
            shape_none: false,
            dynamics: Some(crate::PrimDynamics {
                density: 1000.0,
                gravity_modifier: 1.0,
                buoyancy: 0.0,
            }),
            link_root: local,
            friction: 0.7,
            restitution: 0.3,
            rotation_axis_locks: 0,
            wants_contact_events: false,
        };
        // The review's own order, and each half placed and welded before the next
        // is placed: four unbodied prims is four bodies against the three slots
        // `[Jolt] MaxBodies = 4` leaves beside the terrain, and
        // `physics.scene-bodies` would refuse the second pair before this case's
        // arithmetic was reached at all.
        assert_eq!(
            physics
                .sync_scene_prims(
                    Vec::new(),
                    vec![physical(7001, 128.0), physical(7002, 130.0)]
                )
                .expect("sync"),
            2
        );
        assert!(physics.link_scene_prim(7002, 7001).expect("link"));
        physics.heartbeat(1.0 / 11.0).expect("heartbeat");
        assert_eq!(
            physics
                .sync_scene_prims(
                    Vec::new(),
                    vec![physical(7003, 140.0), physical(7004, 142.0)]
                )
                .expect("sync"),
            2
        );
        assert!(physics.link_scene_prim(7004, 7003).expect("link"));
        physics.heartbeat(1.0 / 11.0).expect("heartbeat");

        // Two bodies and four parts. The readout is what tells the two numbers
        // apart, and a child the drain has not moved is still its own body, so
        // without this the case would be measuring four solos against three
        // slots — a different claim, and one the bound refuses for a different
        // reason.
        let slots = 3usize;
        assert_eq!(
            physics.contact_event_batch_cap(),
            slots,
            "the figure the frame chunks at is not the figure the admission measures \
             against, so the chunks and the bound disagree about what fits"
        );
        for child in [7002u32, 7004] {
            let state = physics
                .scene_prim_state(child)
                .expect("read")
                .expect("the child is in the scene");
            assert!(
                state.welded && !state.body,
                "{child} is neither welded nor bodyless, so it holds a slot of its own \
                 and the four entries below are four slots, not four parts over three"
            );
        }

        // All four together: refused, and refused before any setter runs, which
        // is the review's "before any write" and the reason the frame's chunks
        // are its own and not the bound's.
        let refused = physics
            .set_scene_prim_contact_events(vec![
                (7001u32, true),
                (7002, true),
                (7003, true),
                (7004, true),
            ])
            .expect_err("four entries against three box slots");
        assert!(
            matches!(refused, crate::native::NativeError::Bounds),
            "{refused:?}"
        );

        // Split at the bound, and every part still covered: the chunk at the cap
        // and the chunk past it both run, and between them all four are answered.
        // This is the pair of calls the frame's dispatch makes for this pass.
        assert_eq!(
            physics
                .set_scene_prim_contact_events(vec![(7001u32, true), (7002, true), (7003, true)])
                .expect("the chunk at the bound"),
            slots,
            "three entries over two welded pairs, every one of them found"
        );
        assert_eq!(
            physics
                .set_scene_prim_contact_events(vec![(7004u32, true)])
                .expect("the chunk past the bound"),
            1,
            "the part the first chunk could not carry"
        );
    }
}
