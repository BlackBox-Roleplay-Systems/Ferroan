// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Gods/GodsModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Chat/ChatModule.cs
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Animation/ScenePresenceAnimator.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//   Source/OpenSim.Framework/Constants.cs
//   plus 2 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Movement intent from one viewer's `AgentUpdate` and `SetAlwaysRun`.
//!
//! The packet path drops a child, an in-transit avatar, and a sequence that
//! is not newer (`LLClientView.cs` `HandleAgentUpdate` at lines 8822–8846,
//! pin `c401bceecd`). A kept packet is significant for movement when controls
//! other than finish-anim are held and 20 ms have passed, when controls,
//! flags, state, or the far plane (32 m) change, or when the body quaternion
//! dot falls below `1 - 1e-5` (lines 8783–8798). The camera is significant
//! when center X/Y/Z, at-axis X/Y, or up-axis X/Y moves by more than 0.01
//! (lines 8808–8819). At-axis Z, the left axis, and up-axis Z are not part
//! of that test. Either way, both are forced when the last update that
//! changed both is more than 500 ms old (lines 8854–8857).
//!
//! The packet's raw control word and the presence's filtered word stay apart
//! at the pin, and so here (Q475's call-site round): the raw word drives the
//! drop check, the significance gate above, and the control-event send
//! (`SendControlsToScripts` at `ScenePresence.cs` 2859 and 3027, reached only
//! when the movement half ran — `LLClientView.cs` 8867-8880), while the
//! ignore word filters only the movement half's reads (`RemoveIgnoredControls`,
//! `ScenePresence.cs` 2847). A camera-only update runs the camera half alone
//! and sends no control event; a dropped child, in-transit or old-sequence
//! packet runs neither half.
//!
//! The scene then stores the draw distance (clamped to 32..`MaxDrawDistance`,
//! the `DrawDistance` setter at `ScenePresence.cs` line 721), the title and mute flags, the
//! head, the control flags, and the fly, sit-on-ground, and stand flags
//! (`ScenePresence.HandleAgentUpdate`, lines 2747–3018). Direction bits,
//! including a nudge folded down by 19, become a body-space vector. Walk and
//! run speeds are 0.6 and 1.0 times 4.096; always-run or fast-at/fast-up
//! selects the run speed (`SetAlwaysRun` at `LLClientView.cs` line 9451 and
//! `ScenePresence.cs` lines 1141–1143 and 3953–3955). The vector is rotated
//! by the body, flattened to yaw when not flying, scaled by the presence's
//! speed modifier times that request (`ScenePresence.cs` 1147–1153 and 4022 at
//! Pin10 `7dbaf74dd6`, Q574), and multiplied by four while flying. Flying into
//! the ground (the last step was colliding and the command's Z is negative)
//! zeros the whole command instead, and the
//! animator lands it (`AddNewMovement`, lines 3987–4048). On the ground an up
//! or a downward result adds no Z; while falling, a stop with no direction
//! brakes Z. `AddNewMovement` then runs the animator ([`crate::animation`]).
//! Releasing the keys on the surface or in flight leaves that command for
//! 250 ms; in any other motion state (landing, jumping, falling) the release
//! stops at once. Stop replaces it immediately, at 0.2 times 4.096. A packet
//! that changes no movement but holds finish-anim runs the animator alone.
//! Sitting on the ground and standing set their animations.
//!
//! A camera-only update stores the far plane of the last movement-significant
//! update: `LLClientView` passes its stored arguments, and only the movement
//! branch copies `Far` into them (lines 8870–8894). Packet times are the
//! monotonic [`clock_ms`], as `Util.GetTimeStampMS` is a stopwatch.
//!
//! The frame tick integrates this command (`walk`) and runs the animator on
//! every second heartbeat. "Colliding" is the stand-in's ground contact from
//! the last step; a new actor (an arrival, a local teleport, standing up) has
//! none until its first step. The camera ray (Q471) and the scripted control
//! grabs ([`crate::controls`], Q475) are wired; the hide-title broadcast
//! stays a later row. Move-to-target stays off: neither of these packets
//! starts it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use uuid::Uuid;

use crate::animation::{
    Actor, AnimationTransfer, Animator, Inputs, MOTION_FALLING, MOTION_FLYING, MOTION_ON_SURFACE,
    Update,
};
use crate::controls::remove_ignored_controls;
use crate::frame::Presence;

/// `Scene.m_maxDrawDistance`, the shipped default (`[Startup] MaxDrawDistance`
/// is commented out in `RegionServerDefaults.ini`).
pub const MAX_DRAW_DISTANCE: f32 = 512.0;
/// The `DrawDistance` setter's lower bound.
const MIN_DRAW_DISTANCE: f32 = 32.0;

/// Forward, from `AgentManager.ControlFlags`.
pub const CONTROL_AT_POS: u32 = 1 << 0;
/// Back.
pub const CONTROL_AT_NEG: u32 = 1 << 1;
/// Strafe left.
pub const CONTROL_LEFT_POS: u32 = 1 << 2;
/// Strafe right.
pub const CONTROL_LEFT_NEG: u32 = 1 << 3;
/// Up or jump.
pub const CONTROL_UP_POS: u32 = 1 << 4;
/// Down.
pub const CONTROL_UP_NEG: u32 = 1 << 5;
/// Fast forward. With fast-up, selects the run speed when always-run is off.
pub const CONTROL_FAST_AT: u32 = 1 << 10;
/// Fast up. With fast-at, selects the run speed when always-run is off.
pub const CONTROL_FAST_UP: u32 = 1 << 12;
/// Fly.
pub const CONTROL_FLY: u32 = 1 << 13;
/// Stop (space).
pub const CONTROL_STOP: u32 = 1 << 14;
/// Finish the current animation. Ignored by the 20 ms keep rule.
pub const CONTROL_FINISH_ANIM: u32 = 1 << 15;
/// Stand.
pub const CONTROL_STAND_UP: u32 = 1 << 16;
/// Sit on the ground.
pub const CONTROL_SIT_ON_GROUND: u32 = 1 << 17;
/// Mouselook.
pub const CONTROL_MOUSELOOK: u32 = 1 << 18;
/// A short forward tap.
pub const CONTROL_NUDGE_AT_POS: u32 = 1 << 19;
/// A short back tap.
pub const CONTROL_NUDGE_AT_NEG: u32 = 1 << 20;
/// A short left tap.
pub const CONTROL_NUDGE_LEFT_POS: u32 = 1 << 21;
/// A short right tap.
pub const CONTROL_NUDGE_LEFT_NEG: u32 = 1 << 22;
/// A short up tap.
pub const CONTROL_NUDGE_UP_POS: u32 = 1 << 23;
/// A short down tap.
pub const CONTROL_NUDGE_UP_NEG: u32 = 1 << 24;
/// Turn left. The fly roll needs this together with yaw-pos.
pub const CONTROL_TURN_LEFT: u32 = 1 << 25;
/// Turn right. The fly roll needs this together with yaw-neg.
pub const CONTROL_TURN_RIGHT: u32 = 1 << 26;
/// Yaw left, paired with turn-left for the fly roll.
pub const CONTROL_YAW_POS: u32 = 1 << 8;
/// Yaw right, paired with turn-right for the fly roll.
pub const CONTROL_YAW_NEG: u32 = 1 << 9;
/// Left button down.
pub const CONTROL_LBUTTON_DOWN: u32 = 1 << 28;
/// Left button up (`ACFlags.AGENT_CONTROL_LBUTTON_UP`, 0x20000000): the
/// release edge the control-event mapping resets over (`ScenePresence.cs`
/// 6691, Q475).
pub const CONTROL_LBUTTON_UP: u32 = 1 << 29;
/// Middle/left-button-down pair bit: the right-button down (`ACFlags.
/// AGENT_CONTROL_ML_LBUTTON_DOWN`, 0x40000000), the bit
/// `ScriptControlled.CONTROL_ML_LBUTTON` (1073741824) sits on (Q475).
pub const CONTROL_ML_LBUTTON_DOWN: u32 = 1 << 30;
/// Right-button up (`ACFlags.AGENT_CONTROL_ML_LBUTTON_UP`, 0x80000000): the
/// other release edge the mapping resets over (`ScenePresence.cs` 6691,
/// Q475).
pub const CONTROL_ML_LBUTTON_UP: u32 = 1 << 31;

/// `ScenePresence.CONTROL_FLAG_NORM_MASK` (420-426 at Pin10, Q475): the six
/// direction bits the control-event mapping rides over unchanged and
/// `RemoveIgnoredControls` filters.
pub(crate) const NORM_MASK: u32 = CONTROL_AT_POS
    | CONTROL_AT_NEG
    | CONTROL_LEFT_POS
    | CONTROL_LEFT_NEG
    | CONTROL_UP_POS
    | CONTROL_UP_NEG;
/// `ScenePresence.CONTROL_FLAG_NUDGE_MASK` (427-433 at Pin10, Q475): the six
/// nudge bits, which fold down by 19 onto the direction bits in both the
/// control-event mapping and `RemoveIgnoredControls`.
pub(crate) const NUDGE_MASK: u32 = CONTROL_NUDGE_AT_POS
    | CONTROL_NUDGE_AT_NEG
    | CONTROL_NUDGE_LEFT_POS
    | CONTROL_NUDGE_LEFT_NEG
    | CONTROL_NUDGE_UP_POS
    | CONTROL_NUDGE_UP_NEG;
const DIR: [[f32; 3]; 6] = [
    [1.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, -1.0],
];

const QDELTA_BODY: f32 = 1.0 - 0.00001;
const VDELTA: f32 = 0.01;
const MOVE_GAP_MS: f64 = 20.0;
const FORCE_GAP_MS: f64 = 500.0;
const STOP_HOLD_MS: i64 = 250;
/// `AgentControlNormalVel`.
pub(crate) const NORMAL_SPEED: f32 = 4.096;
/// `AgentControlMidVel`.
const MID_SPEED: f32 = 0.6 * 4.096;
/// `AgentControlStopSlowVel`.
const STOP_SPEED: f32 = 0.2 * 4.096;
const FLY_SPEED_SCALE: f32 = 4.0;
const FLY_ROLL_MAX: f32 = 1.1;
const FLY_ROLL_STEP: f32 = 0.06;
const FLY_ROLL_RESET: f32 = 0.02;
const LENGTH_EPSILON: f32 = 1.0e-7;
/// `AgentUpdateFlags.HideTitle`.
const HIDE_TITLE: u8 = 0x01;
/// `AgentUpdateFlags.MuteCollisions`.
const MUTE_COLLISIONS: u8 = 0x80;

static EPOCH: OnceLock<Instant> = OnceLock::new();

/// Milliseconds on the scene's monotonic clock. The circuit stamps each
/// `AgentUpdate` with its receive instant and the tick reads the same clock,
/// so the 20 ms, 500 ms and delayed-stop tests never see a wall-clock step.
/// An instant before the clock started reads 0.
pub fn clock_ms(at: Instant) -> u64 {
    let epoch = *EPOCH.get_or_init(Instant::now);
    u64::try_from(at.saturating_duration_since(epoch).as_millis()).unwrap_or(u64::MAX)
}

/// `ScenePresence.DrawDistance`'s setter: `Utils.Clamp(value, 32, MaxDrawDistance)`.
/// NaN passes through, as both comparisons are false.
pub(crate) fn clamp_draw_distance(far: f32) -> f32 {
    let far = if far > MAX_DRAW_DISTANCE {
        MAX_DRAW_DISTANCE
    } else {
        far
    };
    if far < MIN_DRAW_DISTANCE {
        MIN_DRAW_DISTANCE
    } else {
        far
    }
}

/// `IsUsableRotation`: finite and not too short to be a rotation.
pub(crate) fn usable_rotation(q: [f32; 4]) -> bool {
    finite4(q) && quat_dot(q, q) >= 1.0e-6
}

/// One decoded `AgentUpdate`. Times and the sequence come from the datagram.
#[derive(Clone, Copy, Debug)]
pub struct MotionUpdate {
    pub now_ms: u64,
    pub sequence: u32,
    pub child: bool,
    pub in_transit: bool,
    pub body_rotation: [f32; 4],
    pub head_rotation: [f32; 4],
    pub state: u8,
    pub camera_center: [f32; 3],
    pub camera_at: [f32; 3],
    pub camera_left: [f32; 3],
    pub camera_up: [f32; 3],
    pub far: f32,
    pub control_flags: u32,
    pub flags: u8,
}

/// What the frame stored for one avatar after the updates it kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub body_rotation: [f32; 4],
    pub head_rotation: [f32; 4],
    pub state: u8,
    pub flags: u8,
    pub control_flags: u32,
    pub draw_distance: f32,
    pub hide_title: bool,
    pub mute_collisions: bool,
    pub left_button: bool,
    pub mouse_look: bool,
    pub always_run: bool,
    pub flying: bool,
    pub sit_ground: bool,
    pub stop_active: bool,
    pub movement_flags: u32,
    /// `ScenePresence.SpeedModifier` (`ScenePresence.cs` 1147–1153), 1.0 until
    /// something writes it. `AddNewMovement` scales the normalised direction by
    /// it times the request it was handed (4022), so it scales the walk and run
    /// intent alike; a move to target replaces both with `m_moveToSpeed` (3296),
    /// which stays off here. Its writers are the script calls P4.G18.4 (Q533)
    /// owns — `osSetSpeed` sets any value and `osSetOwnerSpeed` caps at 4
    /// (`LSLSystemAPI.cs` 12663–12678) — and the pin's property carries no
    /// guard of its own: the pin refuses the non-finite product at the
    /// assignment, its actor's setter keeping the last finite intent
    /// (`JoltCharacter.cs` 352–362), and this port refuses it at the same
    /// store in `add_new_movement`, because no actor object sits on the scene
    /// path.
    pub speed_modifier: f32,
    pub target_velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub delayed_stop_ms: i64,
    pub camera_center: [f32; 3],
    pub camera_at: [f32; 3],
    pub camera_left: [f32; 3],
    pub camera_up: [f32; 3],
    pub camera_rotation: [f32; 4],
    pub needs_camera_collision: bool,
}

/// The movement fields of a returning `UpdateAgent` (`AgentData.Unpack`),
/// and the animator fields `CopyFrom` takes.
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnData {
    pub velocity: [f32; 3],
    pub far: f32,
    pub body_rotation: [f32; 4],
    pub head_rotation: [f32; 4],
    pub control_flags: u32,
    pub always_run: bool,
    pub animations: AnimationTransfer,
}

/// Whether a packet was kept, and which half of it changed the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Applied {
    pub dropped: bool,
    pub movement: bool,
    pub camera: bool,
}

#[derive(Clone, Copy, Debug)]
struct Filter {
    sequence: u32,
    last_update_ms: f64,
    last_move_ms: f64,
    body_rotation: [f32; 4],
    head_rotation: [f32; 4],
    state: u8,
    flags: u8,
    far: f32,
    control_flags: u32,
    camera_center: [f32; 3],
    camera_at: [f32; 3],
    camera_left: [f32; 3],
    camera_up: [f32; 3],
}

/// The state a presence carries while it sits on an object (Q629):
/// `ScenePresence.ParentPart`, `ParentID` and the group-local `m_pos` the
/// `AbsolutePosition` getter recomposes the world position from
/// (`ScenePresence.cs` 784–823, 1019). `None` is `ParentID == 0`, which
/// `IsSatOnObject` reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SitSeat {
    /// The part's uuid, `ParentPart.UUID` — what the already-sitting-here
    /// check at 3586–3588 compares against the part the request names, and
    /// the occupancy key `AddSittingAvatar` writes and `RemoveSittingAvatar`
    /// clears (5863–5875, 5892–5901) in the scene's claim table.
    pub part: Uuid,
    /// `ParentPart.ParentGroup.LocalId`: the seat group's root local id, the
    /// avatar block's `ParentID` field (`LLClientView.cs` 7537–7539,
    /// `SceneObjectGroup.cs` 2026–2029 — a group's local id is its root's).
    pub group_local_id: u32,
    /// `m_pos` while seated: the offset from the group root with the root's
    /// rotation left out. The world position is the root's position plus this
    /// turned by the root's rotation (812–819), which is what the pose keeps.
    pub offset: [f32; 3],
}

/// `ScenePresence`'s move-to-target state (Q629): `m_moveToPositionTarget` and
/// `m_moveToSpeed` (450–462), present standing for `m_movingToTarget`. The
/// per-tick continuation that reads them (`ScenePresence.Update`,
/// 4088–4094) waits on the Phase 3 character plan; what this row delivers is
/// the synchronous half of `MoveToTarget` (3229–3306).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MoveToTarget {
    /// `m_moveToPositionTarget` after the extent clamp and the terrain lift
    /// (3244–3260).
    pub target: [f32; 3],
    /// `m_moveToSpeed`: `AgentControlNormalVel * m_speedModifier` (1143–1152),
    /// the `tau < 0` branch the module's call takes (3296).
    pub speed: f32,
    /// `LandAtTarget` (469): `landAtTarget && shouldfly` (3271), which the
    /// stop branch reads to land the flyer on the target (3105–3115).
    pub land_at_target: bool,
}

/// `m_sitAvatarHeight`'s field initial (`ScenePresence.cs` 370), which stands
/// until a sit reads the physics actor's size (3500–3501).
const SIT_AVATAR_HEIGHT: f32 = 2.0;

/// The region's one actor counter, and the source of every actor number a
/// presence carries (Q981's fix round). One per region, held by the scene and
/// shared with every body in it through an [`Arc`], because the number a seat
/// and the worker's character are stamped with has to say which actor a press
/// belongs to **across the replacement of a whole presence**: the pin destroys
/// its actor (`ScenePresence.cs` 1289, the `Dispose` removal, and
/// `RemoveFromPhysicalScene` 1821-1836) and `JoltCharacter._jumpLatched` (56)
/// is destroyed with it, while Ferroan keeps the seat and its handle behind
/// `frame/run.rs` 735's gate, so an arrival that counted from zero again would
/// meet the seat level with the actor the press belonged to. The divergence is
/// [D-Q981](../../../docs/decisions/D-Q981-the-region-owns-one-actor-counter.md)
/// and not a bug at the pin: the dispose is correct behaviour, and what differs
/// is that the seat outlives the presence it was written for.
///
/// The promise [`Self::next`] keeps is that no number repeats in a region, zero
/// included. A count is comparable only against itself, and this one is.
#[derive(Debug, Default)]
pub(crate) struct ActorSerials(AtomicU64);

impl ActorSerials {
    /// The next actor number, skipping zero on wrap the way the region's local
    /// id space does (`frame::LocalIds::allocate`, Pin8 c401bceecd). Zero is the
    /// number a character no batched movement has reached yet
    /// (`ferroan-physics`, `CharacterEntry::generation`), and a seat built
    /// before any actor drew one carries it, so answering zero here would put a
    /// fresh actor level with a character nothing has pushed. The wrap is
    /// unreachable at 64 bits and the guard costs one branch; it is here so the
    /// promise holds without a reach argument.
    fn next(&self) -> u64 {
        loop {
            let serial = self.0.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            if serial != 0 {
                return serial;
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Body {
    motion: Motion,
    filter: Filter,
    last_finite: [f32; 3],
    /// Velocity the tick integrates. A new actor starts at rest even when the
    /// presence velocity is not. A command copies the target here. The tick
    /// writes the result back and does not copy the target again.
    physics_velocity: [f32; 3],
    /// Ground contact from the last kinematic step. A fresh actor is not colliding.
    colliding: bool,
    /// No physics actor: sitting on the ground or on an object. Later updates
    /// skip the command, and [`Body::flying`] reads false while it stands.
    seated: bool,
    /// `ScenePresence.ParentPart`/`ParentID`/`m_pos` while the presence sits on
    /// an object (Q629). `IsSatOnObject` reads it (1019); the avatar
    /// block's `ParentID` field and its unflattened rotation ride with it.
    sit: Option<SitSeat>,
    /// `m_moveToPositionTarget`/`m_moveToSpeed` while `m_movingToTarget`
    /// stands (Q629).
    move_to: Option<MoveToTarget>,
    /// `m_sitAvatarHeight` (370): the initial until a sit reads the physics
    /// actor's size (3500–3501), and half of it plus 0.1 is the zero
    /// `StandOffset` stand adjustment (3386).
    sit_avatar_height: f32,
    /// `ScenePresence.IsSatOnObject`: seated on a prim's sit target, so
    /// `ParentID` is not zero and the physics actor is removed
    /// (`RemoveFromPhysicalScene`, `SendSitResponse` 3519-3520). The tick, the
    /// animator and a later `AgentUpdate` skip it as [`Self::seated`] does.
    object_seat: bool,
    /// Away in another region. The record stays. The tick does not move it.
    child: bool,
    /// False until the arrival packet has sampled the pose. The tick does not
    /// move a seated record, so that packet and the GridUser report stay the
    /// position written for the login.
    actor: bool,
    /// The actor number this presence's actors carry (Q981).
    /// [`Self::drop_jump_press`] is its only writer after [`Self::new`], and
    /// that is the one function that ends a jump press: the animator's pending
    /// report, the character seat's latch, the post the frame has already sent
    /// and the worker's own latch are all ended by the number going up, because
    /// each of the three downstream holders is stamped with the actor it belongs
    /// to and compared against this. The pin needs no counter —
    /// `RemoveFromPhysicalScene` (`ScenePresence.cs` 1821-1836) destroys the
    /// actor and `JoltCharacter._jumpLatched` (56, 372) is destroyed with it —
    /// and Ferroan keeps the seat and its handle across a sit and a stand that
    /// land between two posts, so the handle alone cannot say which actor a
    /// latch was written under.
    ///
    /// The number is drawn from the region's [`ActorSerials`] and not counted
    /// here, because it has to stay distinct across the replacement of a whole
    /// presence too (Q981's fix round): a departure takes this presence and its
    /// number with it and leaves the seat behind under the pause, and a
    /// returning presence that counted from zero again arrives level with the
    /// latch the seat holds, so the reconcile has nowhere to fall behind to, or
    /// below it, so the worker refuses the push and keeps the latch the refused
    /// one left. The review measured both launching on the previous session's
    /// Page Up.
    jump_generation: u64,
    /// The region's one actor counter, shared with every other body in the
    /// region and with the scene that stamps a seat (Q981's fix round).
    /// [`Self::new`] draws this presence's first actor from it and
    /// [`Self::drop_jump_press`] every one after.
    actor_serials: Arc<ActorSerials>,
    /// `ScenePresence.CameraAtAxis` as C# keeps it: the packet's axis, not
    /// normalised. `CameraAtAxis.Normalize()` (line 3043) runs on a copy of
    /// the auto-property and changes nothing (TB86).
    camera_at_axis: [f32; 3],
    /// `ScenePresence.Animator`.
    animator: Animator,
    /// `Scene.m_useFlySlow`.
    fly_slow: bool,
    /// `ScenePresence.AllowMovement` (`ScenePresence.cs` 733, the auto-property
    /// behind the gate at 2863), true from the constructor's write at 1184. Q658a
    /// writes it through `set_allow_movement`; the parcel freeze is its only
    /// writer at this pin.
    allow_movement: bool,
}

impl Body {
    /// A presence's body, with its first actor drawn from the region's counter.
    ///
    /// The draw is here and not left to the first [`Self::drop_jump_press`],
    /// because a presence needs a number before anything takes an actor away
    /// from it: [`crate::frame::character::create_at_arrival`] seats the arriving
    /// presence and stamps the seat with this number, and a seat stamped zero
    /// would be level with a worker character no batched movement has reached
    /// yet.
    pub(crate) fn new(pose: &Presence, serials: Arc<ActorSerials>) -> Self {
        let jump_generation = serials.next();
        Self {
            motion: Motion {
                body_rotation: pose.rotation,
                head_rotation: [0.0, 0.0, 0.0, 1.0],
                state: 0,
                flags: 0,
                control_flags: pose.control_flags,
                draw_distance: pose.draw_distance,
                hide_title: false,
                mute_collisions: false,
                left_button: false,
                mouse_look: false,
                always_run: false,
                flying: false,
                sit_ground: false,
                stop_active: false,
                movement_flags: 0,
                // `ScenePresence.m_speedModifier` starts at 1.0f.
                speed_modifier: 1.0,
                target_velocity: [0.0, 0.0, 0.0],
                angular_velocity: [0.0, 0.0, 0.0],
                delayed_stop_ms: -1,
                // 1226-1227: the constructor sets
                // `AbsolutePosition = posLastMove = posLastSignificantMove =
                // CameraPosition = m_reprioritizationLastPosition =
                // ControllingClient.StartPos`, so a presence the frame has just
                // seated already holds its camera where it arrived and a
                // discardable packet sent before the viewer's first
                // `AgentUpdate` measures against that point rather than the
                // origin. The `Filter` below keeps its zero: it mirrors what the
                // client has *sent*, and a fresh view has sent no camera, so
                // `camera_significant` (1530) still calls the viewer's first
                // update significant. `MakeRootAgent`'s 1636 reset is in the
                // `m_teleportFlags != Default` branch, and the guard 1441 puts
                // in front of it refuses a presence that is already root; it does
                // not refuse a fresh one, which the pin's constructor makes a
                // child agent at 1185. A body from this constructor is not a
                // child in Ferroan either — `child: false`, `actor: true` — and a
                // hop that creates its presence goes through here with
                // `fresh(landed)`, so the arrival at `Request::Arrive` has
                // nothing to reset, the camera already being the landing
                // position (Q865).
                camera_center: pose.position,
                camera_at: [0.0, 0.0, 0.0],
                camera_left: [0.0, 0.0, 0.0],
                camera_up: [0.0, 0.0, 0.0],
                camera_rotation: [0.0, 0.0, 0.0, 1.0],
                needs_camera_collision: false,
            },
            // A fresh client view has a zero quaternion, not the login heading.
            // Its timestamps are 0 on a stopwatch that has run since boot, so
            // the first update is always forced: minus infinity here.
            filter: Filter {
                sequence: 0,
                last_update_ms: f64::NEG_INFINITY,
                last_move_ms: f64::NEG_INFINITY,
                body_rotation: [0.0, 0.0, 0.0, 0.0],
                head_rotation: [0.0, 0.0, 0.0, 0.0],
                state: 0,
                flags: 0,
                far: 0.0,
                control_flags: 0,
                camera_center: [0.0, 0.0, 0.0],
                camera_at: [0.0, 0.0, 0.0],
                camera_left: [0.0, 0.0, 0.0],
                camera_up: [0.0, 0.0, 0.0],
            },
            last_finite: pose.position,
            physics_velocity: [0.0, 0.0, 0.0],
            colliding: false,
            seated: false,
            sit: None,
            move_to: None,
            sit_avatar_height: SIT_AVATAR_HEIGHT,
            object_seat: false,
            child: false,
            // Direct steps in tests have an actor. A login pose holds it.
            actor: true,
            // The first actor, drawn from the region's counter: a seat built for
            // this presence starts at the same number, so nothing is stale before
            // anything has taken an actor away, and a presence that replaces
            // another arrives above the one the seat's latch was written under.
            jump_generation,
            actor_serials: serials,
            camera_at_axis: [0.0, 0.0, 0.0],
            animator: Animator::new(Uuid::nil()),
            fly_slow: false,
            // 1184: the constructor sets it true, and an avatar is movable until
            // a freeze says otherwise.
            allow_movement: true,
        }
    }

    /// `ScenePresence.AllowMovement`'s setter (733), which the parcel freeze
    /// writes at 2569, 2578 and 2591 and the god module at 251 and 259
    /// (`GodsModule.cs`). The gate it feeds is in `handle_movement` below.
    pub(crate) fn set_allow_movement(&mut self, allow: bool) {
        self.allow_movement = allow;
    }

    /// `ScenePresence.AllowMovement`'s getter (733). The pin reads it at the
    /// movement gate (2863), in `ChatModule.cs` 178 and in
    /// `EntityTransferModule.cs` 656; this port reads it at the gate alone, so
    /// the other two readers have no counterpart here and nothing in a region
    /// reads the flag back. It exists for the test only, the way
    /// `Body::sit_animation` does.
    #[cfg(test)]
    pub(crate) fn allow_movement(&self) -> bool {
        self.allow_movement
    }

    /// `[Startup] enableflyslow`: flying with a direction plays `FLYSLOW`.
    pub(crate) fn set_fly_slow(&mut self, fly_slow: bool) {
        self.fly_slow = fly_slow;
    }

    /// The agent a movement animation names as its object.
    pub(crate) fn set_agent(&mut self, agent: Uuid) {
        self.animator.set_owner(agent);
    }

    /// `ScenePresence.ControllingClient`'s kind, which the presence's own kind
    /// decides (Q637): an `IsNPC` presence's client is the `NPCAvatar`, whose
    /// animation sequence number is the constant 1 and whose setter does
    /// nothing, and every other presence's is an `LLClientView` whose counter
    /// climbs from a clock-masked start. The animator's sequence sites read it
    /// through `Animator::next_sequence`, and the frame's presence state is the
    /// only writer, so the kind and the sequence source cannot drift.
    pub(crate) fn set_bot_client(&mut self, bot: bool) {
        self.animator.set_bot_client(bot);
    }

    pub(crate) fn animator(&self) -> &Animator {
        &self.animator
    }

    /// Whether C# would have sent the animation pack since the last call.
    pub(crate) fn take_animation_pack(&mut self) -> bool {
        self.animator.take_pack_due()
    }

    /// The `Jump(9.4f)` the animator reported since the last call, with the
    /// impulse it passed, and clears it (Q981). [`Animator::take_jump_press`]
    /// under the presence's own name, for the same reason: the pin's
    /// `ScenePresenceAnimator` calls out to the presence it belongs to
    /// (`ScenePresence.Jump`, 6293-6296, which is `PhysicsActor?.AvatarJump`),
    /// and here the animator has no way back to the presence, so the frame that
    /// owns both collects the report. [`crate::frame::character::work_for`] is
    /// the collector, and a press it finds on a presence with no character seat
    /// is the pin's null `PhysicsActor` dropping one. A region the stand-in owns
    /// never reaches the collector at all, so
    /// [`crate::frame::character::heartbeat_work`] takes the press off every
    /// presence there and drops it, which is the pin's `BasicActor.AvatarJump`
    /// and `POSCharacter.AvatarJump` — both empty — doing the same.
    pub(crate) fn take_jump_press(&mut self) -> Option<f32> {
        self.animator.take_jump_press()
    }

    /// Drops a reported press without reading it (Q981). [`Self::take_jump_press`]
    /// returns the report to the frame that owns the actor; this is the pin's
    /// other half of the round trip — the actor it belongs to is gone, and the
    /// latch it set went with the actor. [`Animator::drop_jump_press`] states why
    /// a fresh one starts unlatched, and the eight writers that call this are:
    /// the two doors in `frame/inbound.rs`, `Avatar::add_actor` and
    /// `Avatar::remove_actor` (the port of the pin's `AddToPhysicalScene` and
    /// `RemoveFromPhysicalScene`); the four seat writes the pin takes an actor
    /// away on and Ferroan changes a flag for, `set_sit`, `set_object_seat`, and
    /// `handle_movement`'s ground-sit and non-finite branches; and the two
    /// teleport routes that round trip the actor without passing either door,
    /// `Request::Teleport` in `frame.rs` and `TeleportOnEject`.
    /// docs/found/Q981.md gives them route by route, with the routes that do not
    /// clear and why.
    ///
    /// **This is the one function that ends a press, and it ends it in all four
    /// places a press can sit between the packet and the lift.** Four holders
    /// stand between a viewer's Page Up and the launch, and a route that takes
    /// the actor away or builds a fresh one has to end the press in every one of
    /// them:
    ///
    /// 1. the animator's pending report, [`Animator::jump_press`] — cleared here
    ///    directly, the holder this function had before Q981's fix round;
    /// 2. the character seat's latch, `frame::character::CharacterSeat::latched`
    ///    — written by `work_for` from a report and released by the drain, so a
    ///    press that already reached the seat outlives the animator's;
    /// 3. the post the frame has already sent, `CharacterWork::movement`; and
    /// 4. the worker's own latch, `CharacterEntry::jump_requested`, which a
    ///    heartbeat that ran no substep leaves set.
    ///
    /// The three downstream holders are stamped with the actor they belong to
    /// and compared against [`Self::jump_generation`], which this function is
    /// its only writer for: the seat carries the number its latch was written
    /// under and [`crate::frame::character::work_for`] clears a latch whose
    /// number has fallen behind this one, the batched movement carries the
    /// seat's number to the worker (`CharacterMovement::generation`), and the
    /// worker drops a movement older than the one its entry already holds. So
    /// one call here ends the press in all four, and the eight writers below are
    /// every route that takes an actor away or makes a new one.
    ///
    /// The new actor's number is **drawn** here from the region's counter and
    /// not counted up from this presence's (Q981's fix round), which makes this
    /// the place every fresh actor takes its number: the seat's latch, the post
    /// in flight and the worker's entry are each stamped with a number the
    /// region has already handed out, so the actor that replaced one holds a
    /// number above all three however many presences came and went between the
    /// two. A count raised by one would do the same inside a presence and would
    /// land back on a number already spent across two.
    pub(crate) fn drop_jump_press(&mut self) {
        self.animator.drop_jump_press();
        self.jump_generation = self.actor_serials.next();
    }

    /// The number this presence's current actor carries, the number a character
    /// seat's latch and a batched movement are stamped with (Q981).
    /// [`Self::new`] draws it and [`Self::drop_jump_press`] replaces it, and
    /// nothing else writes it; [`crate::frame::character::work_for`] reads it.
    pub(crate) fn jump_generation(&self) -> u64 {
        self.jump_generation
    }

    /// `HandleAgentAnimation`'s starts and stops. A child (away, or not yet
    /// arrived) changes nothing and owes no pack (`avnChangeAnim`).
    pub(crate) fn viewer_animations(&mut self, changes: &[(Uuid, bool)]) {
        if !self.is_child() {
            self.animator.viewer_change(changes);
        }
    }

    /// `ScenePresenceAnimator.AddAnimation` for a script's call (Q476,
    /// P4.G9.2): the object id is the calling part's UUID, the pin's
    /// `m_host.UUID`. A child changes nothing and owes no pack — the pin's
    /// `IsChildAgent` check runs before the add (`ScenePresenceAnimator.cs`
    /// 81-98 at Pin10), and the frame's handler answers the pin's
    /// granter-absent branch for a child.
    pub(crate) fn add_scripted_animation(&mut self, animation: Uuid, object_id: Uuid) -> bool {
        if self.is_child() {
            return false;
        }
        self.animator.add_scripted(animation, object_id)
    }

    /// `ScenePresenceAnimator.AddAnimation` for a **bot's** door (Q637, behind
    /// `BotManager.StartBotAnimation`, `BotManager.cs` 1515–1524). The add is
    /// [`Self::add_scripted_animation`]'s and not a second path beside it: the
    /// pin has the one `AddAnimation` (81–97), and the sequence number it takes
    /// belongs to the presence's controlling client and not to the door that
    /// reached it — an `IsNPC` presence's client is the `NPCAvatar`, which
    /// answers 1 and spends nothing (`NPCAvatar.cs` 654–658), so the sit's
    /// default and an animation started behind this door carry the same number
    /// in the pack the viewers are sent (Q637). The wrapper stays because it
    /// names the pin's call site and the child guard the fixture's
    /// `anim-start-child-presence` scenario measures it against. The stop is
    /// [`Self::remove_scripted_animation`] and needs no second wrapper:
    /// `BotManager.StopBotAnimation` (1526–1535) passes the pin's default
    /// `false`, which is the flag that wrapper already passes.
    pub(crate) fn add_bot_animation(&mut self, animation: Uuid, object_id: Uuid) -> bool {
        self.add_scripted_animation(animation, object_id)
    }

    /// `ScenePresenceAnimator.RemoveAnimation(animID, false)` for a script's
    /// call (Q476, P4.G9.2). A child changes nothing, as
    /// [`Self::add_scripted_animation`] does.
    pub(crate) fn remove_scripted_animation(&mut self, animation: Uuid) -> bool {
        if self.is_child() {
            return false;
        }
        self.animator.remove_scripted(animation)
    }

    /// `MakeChildAgent`'s `ResetAnimations`.
    pub(crate) fn reset_animations(&mut self) {
        self.animator.reset();
    }

    /// What the animator reads now. The actor is the physics actor: none
    /// while sitting on the ground, away, or before the arrival. The predicate
    /// is [`Body::steps`], the same one the tick guards on and Q153c's pose
    /// owner reads.
    fn animator_inputs(&self, now_ms: u64) -> Inputs {
        let actor = self.steps().then_some(Actor {
            flying: self.motion.flying,
            colliding: self.colliding,
            velocity_z: self.physics_velocity[2],
        });
        Inputs {
            sit_ground: self.motion.sit_ground,
            sitting_on_object: self.sit.is_some(),
            control_flags: self.motion.control_flags,
            actor,
            stop_active: self.motion.stop_active,
            always_run: self.motion.always_run,
            fly_slow: self.fly_slow,
            now_ms: i64::try_from(now_ms).unwrap_or(i64::MAX),
        }
    }

    /// `UpdateMovementAnimations`. Holding down onto the ground while flying
    /// lands, and the actor stops flying.
    pub(crate) fn animate(&mut self, now_ms: u64) -> Update {
        let inputs = self.animator_inputs(now_ms);
        let update = self.animator.update(&inputs);
        self.land(update);
        update
    }

    /// `RegionHeartbeatEnd` for a root presence.
    pub(crate) fn heartbeat(&mut self, now_ms: u64) -> Update {
        let inputs = self.animator_inputs(now_ms);
        let update = self.animator.heartbeat(&inputs);
        self.land(update);
        update
    }

    fn land(&mut self, update: Update) {
        if update.land {
            self.motion.flying = false;
        }
    }

    pub(crate) fn set_child(&mut self, child: bool) {
        self.child = child;
    }

    /// The pin's one flag, `ScenePresence.IsChildAgent` (`ScenePresence.cs`
    /// 1001): its one constructor sets it at 1185, `MakeChildAgent` at 1789 and
    /// `MakeRootAgent` clears it at 1484. A login hold and a view child are
    /// both children to the pin, and `CompleteMovement` is what promotes the
    /// first — Q465a's review round, which had this reading a login hold as a
    /// root and so answering the default mass where the pin answers `0.01`.
    pub(crate) fn child_agent(&self) -> bool {
        self.child
    }

    /// Not root for `ScenePresence.Update`: away in another region, or the
    /// actor held open after `CompleteMovement` has already run. The `!actor`
    /// half is not the pin's rule — `hold_for_arrival` (`frame.rs` 19783) drops
    /// the actor with the flag cleared, where the pin counts that presence root
    /// — so it reads wrong in that one window and `child_agent` is the flag to
    /// read where the pin's flag is what is being asked.
    pub(crate) fn is_child(&self) -> bool {
        self.child || !self.actor
    }

    /// The stored camera at axis `Lookat` reads (TB86).
    pub(crate) fn camera_at_axis(&self) -> [f32; 3] {
        self.camera_at_axis
    }

    pub(crate) fn set_actor(&mut self, actor: bool) {
        self.actor = actor;
    }

    /// `AddToPhysicalScene` on arrival: a new actor, which has not collided yet.
    pub(crate) fn new_actor(&mut self) {
        self.actor = true;
        self.colliding = false;
    }

    /// A local teleport replaces the actor (`TeleportWithMomentum`): the new
    /// one has not collided yet.
    pub(crate) fn clear_contact(&mut self) {
        self.colliding = false;
    }

    /// `StandUp`: a sitter gets a new actor, not flying and not yet colliding.
    /// `STAND` is set either way. The on-object seat goes with it — `ParentID`
    /// and `ParentPart` clear (3358–3359) — while the standing pose, the
    /// occupancy and the packets are the caller's, which holds the part the
    /// seat named.
    pub(crate) fn stand_up(&mut self) {
        if self.seated || self.object_seat {
            self.motion.flying = false;
            self.colliding = false;
        }
        self.motion.sit_ground = false;
        self.seated = false;
        self.sit = None;
        self.object_seat = false;
        self.animator.stand_up();
    }

    /// `IsSitting` (`ScenePresence.cs` 1020): `SitGround || IsSatOnObject`.
    pub(crate) fn is_sitting(&self) -> bool {
        self.motion.sit_ground || self.sit.is_some() || self.object_seat
    }

    /// `IsSatOnObject` (1019): the seat the presence sits on, or `None`.
    pub(crate) fn sitting_on(&self) -> Option<&SitSeat> {
        self.sit.as_ref()
    }

    /// `m_sitAvatarHeight` (370), which `StandUp` reads for the zero
    /// `StandOffset` stand adjustment (3386).
    pub(crate) fn sit_avatar_height(&self) -> f32 {
        self.sit_avatar_height
    }

    /// `SendSitResponse`'s actor read (3500–3501): the avatar box's half height
    /// when the presence has a physics actor, the field initial when it does
    /// not. Ferroan's stand-in box is `walk::AVATAR_SIZE_Z` tall and the pin's
    /// Jolt avatar default is the same 2.1 (`JoltCharacter.cs` 129).
    pub(crate) fn sample_sit_avatar_height(&mut self) {
        self.sample_sit_avatar_height_from(crate::walk::AVATAR_SIZE_Z * 0.5);
    }

    /// The same read with the box height a caller already has. The NPC route's
    /// box is the stand-in's fixed `walk::AVATAR_SIZE_Z`; the viewer's is
    /// `sit::sit_seat_height` over the look the viewer arrived with, which is the
    /// appearance `AddToPhysicalScene` (5550–5553) gives the actor's box. One
    /// guard, one field, two sources — Q199b, so that both sit routes keep
    /// `m_sitAvatarHeight` for `StandUp`'s lift (3386).
    pub(crate) fn sample_sit_avatar_height_from(&mut self, box_height: f32) {
        if self.actor {
            self.sit_avatar_height = box_height;
        }
    }

    /// `HandleAgentSit`'s seat write (3922–3924): the part, its group's root
    /// local id and the group-local `m_pos`.
    ///
    /// `seated` goes with it. The pin takes the presence out of the physical
    /// scene at 3817 before it writes the seat, so a seated presence has no
    /// actor and the tick does not integrate it; [`Body::flying`] and the
    /// animator's actor read the same no-actor state, and [`Body::stand_up`]
    /// gives the sitter back a new actor. The animation is unaffected either
    /// way: `animation.rs` answers on `Inputs::sitting_on_object` before it
    /// looks at the actor.
    pub(crate) fn set_sit(&mut self, seat: SitSeat) {
        // The 3817 removal the doc above names, which Ferroan does not pass a
        // door for: the actor goes and the latch with it (Q981).
        self.drop_jump_press();
        self.seated = true;
        self.sit = Some(seat);
    }

    /// `Velocity = Vector3.Zero` and `m_AngularVelocity = Vector3.Zero`
    /// (3525–3526, 3926–3927): the target the physics reads, the velocity the
    /// tick integrates and the angular velocity the packet filter keeps. The
    /// pose's own velocity is the caller's, as `m_velocity` is the pin's and
    /// the packet reads it (`LLClientView.cs` 7530).
    pub(crate) fn zero_velocities(&mut self) {
        self.motion.target_velocity = [0.0, 0.0, 0.0];
        self.physics_velocity = [0.0, 0.0, 0.0];
        self.motion.angular_velocity = [0.0, 0.0, 0.0];
    }

    /// `HandleAgentSit`'s animation pair (3931–3936 →
    /// `ScenePresenceAnimator.cs` 605–612, 227–240): the sit animation resets
    /// and `SetMovementAnimations("SIT")` plays it, which owes a pack.
    pub(crate) fn sit_on_object(&mut self) {
        self.animator.sit_on_object();
    }

    /// `PhysicsSitResponse`'s animation pair (`ScenePresence.cs` 3785–3790 at
    /// Pin10, Q199a): the sit animation the sit ray's status picks, then
    /// `SetMovementAnimations("SIT")`. A wide top plays `"SIT_GROUND"`, every
    /// other seated status plays [`Body::sit_on_object`]'s `"SIT"`.
    pub(crate) fn sit_on_object_named(&mut self, animation: &'static str) {
        self.animator.sit_object_with(animation);
    }

    /// The animator's sit animation name (Q199a): what `PhysicsSitResponse`
    /// (`ScenePresence.cs` 3785–3788 at Pin10) writes and the pin's own test
    /// reads back off the presence. Nothing in a region reads it, so it exists
    /// for the test only.
    #[cfg(test)]
    pub(crate) fn sit_animation(&self) -> &'static str {
        self.animator.sit_animation()
    }

    /// `HandleMoveToTargetUpdate` (`ScenePresence.cs` 3077–3210), the call
    /// `MoveToTarget` makes synchronously at 3304 with a tolerance of 0.5 and
    /// the one `ScenePresence.Update` makes per tick at 4088–4094 (that
    /// continuation waits on the Phase 3 character plan). The answer is the
    /// pin's `updated` together with the `agent_control_v3` it writes when that
    /// stands; `None` is the close-enough branch, which snaps the pose onto the
    /// target, ends the move and answers false.
    ///
    /// `AbsolutePosition` is the pose: the pin's getter reads the physics
    /// actor's position into `m_pos` first (788–790), and Ferroan's tick
    /// integrates the pose as the actor, so both reads are the same one.
    pub(crate) fn handle_move_to_target_update(
        &mut self,
        pose: &mut Presence,
        tolerance: f32,
        frame_time: f32,
        now_ms: u64,
    ) -> Option<[f32; 3]> {
        let move_to = self.move_to?;
        let mut target = move_to.target;
        let mut speed = move_to.speed;
        let local = [
            target[0] - pose.position[0],
            target[1] - pose.position[1],
            target[2] - pose.position[2],
        ];
        // The square of the XY distance (3090–3093); the commented-out flying
        // variant is not the one this pin takes.
        let mut distance = local[0] * local[0] + local[1] * local[1];
        if distance <= tolerance * tolerance {
            // Close enough (3100–3126): stop, land a flyer told to, put the
            // pose on the target, and end the move.
            pose.velocity = [0.0, 0.0, 0.0];
            self.motion.target_velocity = [0.0, 0.0, 0.0];
            self.physics_velocity = [0.0, 0.0, 0.0];
            if self.flying() && move_to.land_at_target {
                self.set_flying(false);
                // "A horrible hack" (3108–3116): the pin writes the contact
                // five times so the actor reads as landed rather than
                // overshooting. One write says the same here.
                self.colliding = true;
            } else if !self.flying() {
                target[2] = pose.position[2];
            }
            pose.position = target;
            self.reset_move_to_target(now_ms);
            return None;
        }
        if self.flying() && !move_to.land_at_target {
            // A flyer under way measures the 3D distance (3128–3129).
            distance = local[0] * local[0] + local[1] * local[1] + local[2] * local[2];
        }
        if speed > 0.0 && distance <= speed * speed * frame_time * frame_time {
            // Slow to cover the last stretch inside one frame (3131–3133).
            speed = distance.sqrt() / frame_time;
        }
        // Face the target by half the yaw, turn the vector into the avatar
        // frame, flatten it on the ground and normalise (3143–3149).
        let angle = 0.5 * local[1].atan2(local[0]);
        let rotation = [0.0, 0.0, angle.sin(), angle.cos()];
        // `Rotation`'s setter keeps the previous value for one that is not
        // usable (`ScenePresence.cs` 958–968); a yaw from `atan2` always is.
        if usable_rotation(rotation) {
            self.motion.body_rotation = rotation;
            pose.rotation = rotation;
        }
        // `Quaternion.Inverse` of that unit yaw is its conjugate: the pin
        // divides by the squared norm, and the normalise below cancels the
        // scale that division leaves.
        let mut local = rotate_by_quat(local, [0.0, 0.0, -angle.sin(), angle.cos()]);
        if !self.flying() {
            local[2] = 0.0;
        }
        normalize_in(&mut local);
        // The direction flags (3173–3185) in the pin's avatar frame: +X
        // forward, +Y left.
        let mut flags = 0_u32;
        if local[0] < 0.0 {
            flags = CONTROL_AT_NEG;
        } else if local[0] > 0.0 {
            flags = CONTROL_AT_POS;
        }
        if local[1] > 0.0 {
            flags |= CONTROL_LEFT_POS;
        } else if local[1] < 0.0 {
            flags |= CONTROL_LEFT_NEG;
        }
        let mut updated = local[2] != 0.0;
        updated |= flags != 0;
        let without_direction = !NORM_MASK;
        self.motion.movement_flags = (self.motion.movement_flags & without_direction) | flags;
        self.motion.control_flags = (self.motion.control_flags & without_direction) | flags;
        pose.control_flags = self.motion.control_flags;
        self.move_to = Some(MoveToTarget {
            target,
            speed,
            land_at_target: move_to.land_at_target,
        });
        updated.then_some(local)
    }

    /// The move-to-target state (Q629), or `None` for `m_movingToTarget` false.
    pub(crate) fn move_to(&self) -> Option<&MoveToTarget> {
        self.move_to.as_ref()
    }

    /// `MoveToTarget`'s state writes (3296–3300): the target and the speed,
    /// with `m_delayedStop` back at −1 (3231) as the method's first statement.
    pub(crate) fn set_move_to_target(&mut self, target: [f32; 3], speed: f32, land: bool) {
        self.move_to = Some(MoveToTarget {
            target,
            speed,
            land_at_target: land,
        });
        self.motion.delayed_stop_ms = -1;
    }

    /// `ResetMoveToTarget` (3311–3328): the target goes and the speed drops to
    /// the pin's −1 with it, the control flags clear, and the animator settles
    /// on the resting state. The comment at 3321–3324 is the pin's own: the
    /// flag matters because an NPC has no client that would reset it.
    pub(crate) fn reset_move_to_target(&mut self, now_ms: u64) {
        self.move_to = None;
        self.motion.control_flags = 0;
        self.animate(now_ms);
    }

    /// `Flying`'s setter (328–336), which writes the actor. Ferroan holds the
    /// flag on the body and [`Self::flying`] gates it on the actor as the
    /// pin's getter does.
    pub(crate) fn set_flying(&mut self, flying: bool) {
        self.motion.flying = flying;
    }

    /// `IsSatOnObject`: seated on a prim's sit target. The frame sets this when
    /// `HandleAgentSit` parents the avatar to a part and clears it on a stand,
    /// a teleport or a removal.
    pub(crate) fn set_object_seat(&mut self, seated: bool) {
        if seated {
            // Only the way in: `HandleAgentSit` (3817), `SendSitResponse`
            // (3520) and `PhysicsSitResponse` (3738) each take the actor away
            // before they seat, while the stand out replaces none — `StandUp`'s
            // add is guarded on `PhysicsActor == null` (3417-3418). The press
            // belongs to the actor that was taken (Q981).
            self.drop_jump_press();
        }
        self.object_seat = seated;
    }

    /// Whether the avatar sits on a prim, as `CreateAvatarUpdateBlock`'s
    /// rotation rule reads (`!Flying && !IsSatOnObject`, 7438 and 7511).
    pub(crate) fn sits_on_object(&self) -> bool {
        self.object_seat
    }

    /// The physics actor. A view child has none. A login hold also has none
    /// until arrival; that hold is not [`Self::child_agent`].
    pub(crate) fn has_actor(&self) -> bool {
        self.actor
    }

    pub(crate) fn view(&self) -> Motion {
        self.motion
    }

    pub(crate) fn set_always_run(&mut self, always_run: bool) {
        self.motion.always_run = always_run;
    }

    /// `ScenePresence.SetAlwaysRun`'s getter (`ScenePresence.cs` 736–755):
    /// the actor's flag when it has one, the stored flag when it does not.
    /// The follow path reads it off its target to decide running
    /// (`BotManager.cs` 1238, Q634); Ferroan's stand-in keeps the flag the
    /// movement wrote.
    pub(crate) fn always_run(&self) -> bool {
        self.motion.always_run
    }

    /// `ScenePresence.IsColliding` (`ScenePresence.cs` 338–343): the actor's
    /// contact — the pin's property is `PhysicsActor != null &&
    /// PhysicsActor.IsColliding`. Ferroan's stand-in keeps the last kinematic
    /// step's contact and a fresh presence has none, so a bot that never
    /// stepped and one that stepped off the ground both answer false; a
    /// seated presence keeps its last contact here where the pin's null actor
    /// answers false (docs/found/Q629.md). Its readers are the follow path's
    /// jump gate (docs/found/Q634.md, the jump impulse a no-op on the
    /// stand-in) and Q483's in-air arm, which tests [`Self::has_actor`] —
    /// the pin's null-actor half — beside this one; the ground snap in
    /// `walk::integrate` sets the contact every step a grounded presence
    /// takes.
    pub(crate) fn is_colliding(&self) -> bool {
        self.colliding
    }

    /// `ScenePresence.SpeedModifier = value` (`ScenePresence.cs`
    /// 1149-1153), the plain field write the pin's property is: no guard and
    /// no clamp, so a NaN and every value the script hands it land as they
    /// are. The writers are the script calls Q533 (P4.G18.4) owns —
    /// `osSetSpeed` uncapped and `osSetOwnerSpeed` capped at 4 by its own
    /// body — and the reader is [`Motion::speed_modifier`]'s product in
    /// [`Body::add_new_movement`] (4022), which scales the next walk or run
    /// intent by it.
    pub(crate) fn set_speed_modifier(&mut self, value: f32) {
        self.motion.speed_modifier = value;
    }

    /// The presence's `m_speedModifier` read (1147–1151), which the
    /// move-to-target door forms its speed product from
    /// (`ScenePresence.cs` 3296, `AgentControlNormalVel * m_speedModifier`;
    /// Q635's `SetBotSpeed` is the bot module's writer).
    pub(crate) fn speed_modifier(&self) -> f32 {
        self.motion.speed_modifier
    }

    /// `sp.Velocity = Vector3.Zero` and a new physics actor at rest. The fly
    /// and sit flags, the angular velocity and a pending delayed stop stay:
    /// neither `TeleportAgentWithinRegion` nor `MakeRootAgent` clears them.
    pub(crate) fn halt_command(&mut self) {
        self.motion.target_velocity = [0.0, 0.0, 0.0];
        self.physics_velocity = [0.0, 0.0, 0.0];
    }

    /// `RotateToLookAt`: the body faces this way. The packet filter keeps its own copy.
    pub(crate) fn turn_to(&mut self, rotation: [f32; 4], pose: &mut Presence) {
        self.motion.body_rotation = rotation;
        pose.rotation = rotation;
    }

    /// `MakeRootAgent`'s `CameraPosition = pos` (`ScenePresence.cs` 1636): the
    /// reset a teleport whose flags are not `TeleportFlags.Default`
    /// (`Constants.cs` 112) makes when it promotes a child agent to a root one.
    /// `CameraPosition` is a plain auto-property (638), so only the centre
    /// moves — `camera_at`, `camera_left`, `camera_up` and `camera_rotation`
    /// keep what the viewer last sent, as they do at the pin. The packet filter
    /// keeps its own copy of what the client has sent and is not written here
    /// either, so `camera_significant` (1530) still calls the viewer's first
    /// update significant; this is the presence's camera and not the client's.
    /// The one reader on this path is the discardable-packet distance test
    /// (`Scene.PacketHandlers.cs` 533), which compares it against the sender's
    /// `AbsolutePosition`.
    pub(crate) fn set_camera_center(&mut self, camera: [f32; 3]) {
        self.motion.camera_center = camera;
    }

    /// `UpdateChildAgent(AgentPosition)` stores the shifted pose, the shifted
    /// camera and `Far` (`ScenePresence.cs` 5160–5162). A non-finite position
    /// is refused. The draw-distance setter clamps. God state and throttles
    /// are not this call.
    pub(crate) fn place_child_view(
        &mut self,
        position: [f32; 3],
        camera: [f32; 3],
        far: f32,
        pose: &mut Presence,
    ) -> bool {
        if !finite3(position) {
            return false;
        }
        pose.position = position;
        self.last_finite = position;
        let far = clamp_draw_distance(far);
        self.motion.draw_distance = far;
        pose.draw_distance = far;
        if finite3(camera) {
            self.motion.camera_center = camera;
        }
        true
    }

    /// `ScenePresence.Flying`: true only with a physics actor that flies. A
    /// ground sit, a child, and a pose the arrival has not sampled have no actor.
    pub(crate) fn flying(&self) -> bool {
        self.motion.flying && self.actor && !self.seated && !self.object_seat && !self.child
    }

    /// The returning `UpdateAgent`, as `CopyFrom` stores it, then the flying
    /// state `CompleteMovement` gives the new actor from the control flags.
    pub(crate) fn apply_return(&mut self, data: &ReturnData, pose: &mut Presence) {
        pose.velocity = data.velocity;
        let far = clamp_draw_distance(data.far);
        self.motion.draw_distance = far;
        pose.draw_distance = far;
        self.motion.head_rotation = data.head_rotation;
        if usable_rotation(data.body_rotation) {
            self.motion.body_rotation = data.body_rotation;
            pose.rotation = data.body_rotation;
        }
        self.motion.control_flags = data.control_flags;
        pose.control_flags = data.control_flags;
        self.motion.always_run = data.always_run;
        self.animator.copy_from(&data.animations);
        self.motion.flying = data.control_flags & CONTROL_FLY != 0;
    }

    /// Replace the draw `apply_return` stored. A culling hop uses
    /// `kept_far` after the setter's 32 m floor.
    pub(crate) fn set_draw_distance(&mut self, far: f32) {
        self.motion.draw_distance = far;
    }

    /// One forwarded `AgentUpdate`, with the presence's ignore word
    /// (`ScenePresence.IgnoredControls`) as the pin's handler reads it. The
    /// two words the pin keeps apart (Q475's call-site round): the drop check
    /// and the significance gate run on the packet's raw control flags
    /// (`LLClientView.cs` 8833-8844, `CheckAgentMovementUpdateSignificance`
    /// 8784-8790, the stored word at 8872), and `RemoveIgnoredControls`
    /// (`ScenePresence.cs` 2847) runs inside the movement half, over the
    /// flags that half reads — never in front of the gate. Gating the
    /// control-event send on the movement half while the filter sat in front
    /// of the gate would drop the events of a script that took the only held
    /// direction bit: the filtered word stops changing, the raw 20 ms
    /// held-key rule keeps the half running, and the pin posts on every such
    /// call (`SendControlsToScripts` 6722-6733).
    pub(crate) fn apply(
        &mut self,
        update: &MotionUpdate,
        ignored: u32,
        pose: &mut Presence,
    ) -> Applied {
        if update.child || update.in_transit || update.sequence <= self.filter.sequence {
            return Applied {
                dropped: true,
                movement: false,
                camera: false,
            };
        }
        self.filter.sequence = update.sequence;
        let now = update.now_ms as f64;
        let (movement, camera) = if now - self.filter.last_update_ms > FORCE_GAP_MS {
            (true, true)
        } else {
            (
                movement_significant(&self.filter, update, now),
                camera_significant(&self.filter, update),
            )
        };

        if movement {
            self.filter.last_move_ms = now;
            self.filter.body_rotation = update.body_rotation;
            self.filter.control_flags = update.control_flags;
            self.filter.far = update.far;
            self.filter.flags = update.flags;
            self.filter.head_rotation = update.head_rotation;
            self.filter.state = update.state;
            self.motion.needs_camera_collision = !camera;
            self.handle_movement(update, ignored, pose, now);
        }
        if camera {
            self.filter.camera_at = update.camera_at;
            self.filter.camera_center = update.camera_center;
            self.filter.camera_left = update.camera_left;
            self.filter.camera_up = update.camera_up;
            self.motion.needs_camera_collision = true;
            self.handle_camera(update, pose);
        }
        if movement && camera {
            self.filter.last_update_ms = now;
        }
        Applied {
            dropped: false,
            movement,
            camera,
        }
    }

    fn handle_movement(
        &mut self,
        update: &MotionUpdate,
        ignored: u32,
        pose: &mut Presence,
        now: f64,
    ) {
        // The pin's two words (`ScenePresence.HandleAgentUpdate` 2810 and
        // 2847-2848): `all_flags` is the raw packet word and `flags` is
        // `RemoveIgnoredControls(all_flags, IgnoredControls)`. The button,
        // mouse-look, STAND_UP and SIT_ON_GROUND reads (2826-2830, 2833,
        // 2844) take the raw word, and `m_AgentControlFlags` (2848) with the
        // whole movement branch take the filtered one. The filter's mask is
        // the norm and nudge words, so it never touches the four raw reads'
        // bits — the dead legs are docs/found/Q475.md's — and the two words
        // agree there; the reads still name the word the pin reads.
        let all_flags = update.control_flags;
        let flags = remove_ignored_controls(all_flags, ignored);

        if !finite3(pose.position) {
            // `ScenePresence.cs` 2774-2791 takes the actor away around the fix —
            // `bool isphysical = PhysicsActor != null`, then
            // `RemoveFromPhysicalScene()` and `AddToPhysicalScene(false)` — so a
            // fresh actor arrives and the latch dies with the one it replaces.
            // Ferroan writes the position and keeps the flag, so the press goes
            // here instead, and only where the pin's `isphysical` did (Q981).
            if self.actor {
                self.drop_jump_press();
            }
            pose.position = if finite3(self.last_finite) {
                self.last_finite
            } else {
                [127.0, 127.0, 127.0]
            };
        } else {
            self.last_finite = pose.position;
        }

        let far = clamp_draw_distance(update.far);
        self.motion.draw_distance = far;
        pose.draw_distance = far;
        self.motion.flags = update.flags;
        self.motion.hide_title = update.flags & HIDE_TITLE != 0;
        self.motion.mute_collisions = update.flags & MUTE_COLLISIONS != 0;
        self.motion.left_button = all_flags & CONTROL_LBUTTON_DOWN != 0;
        self.motion.mouse_look = all_flags & CONTROL_MOUSELOOK != 0;
        self.motion.head_rotation = update.head_rotation;
        self.motion.state = update.state;

        // An experience-held seat would refuse the stand. This row has none.
        // `StandUp` gives a ground sitter a new actor, not flying and not
        // yet colliding, and always sets `STAND`.
        if all_flags & CONTROL_STAND_UP != 0 {
            self.stand_up();
        }
        if all_flags & CONTROL_SIT_ON_GROUND != 0 {
            self.motion.sit_ground = true;
            self.seated = true;
            // `HandleAgentSitOnGround`'s own removal, in its own place: 3950
            // sits between `SitGround = true` and the velocity zeroes, and
            // Ferroan's ground sit takes no actor away. A press reported before
            // this beat belonged to that actor (Q981).
            self.drop_jump_press();
            self.motion.angular_velocity = [0.0, 0.0, 0.0];
            self.motion.target_velocity = [0.0, 0.0, 0.0];
            self.physics_velocity = [0.0, 0.0, 0.0];
            pose.velocity = [0.0, 0.0, 0.0];
            self.animator.sit_on_ground();
        }

        self.motion.control_flags = flags;
        pose.control_flags = flags;

        if self.seated || self.object_seat {
            return;
        }

        // `ScenePresence.cs` 2863: `if (AllowMovement)` wraps the rotation write
        // at 2871, the move-to-target writes at 2879-2884 and the whole movement
        // block below, while STAND_UP (2841), SIT_ON_GROUND (2844-2845),
        // `m_AgentControlFlags = flags` (2848), `checkCameraCollision` (2852) and
        // the no-actor leg (2855-2860) all run before it. So a frozen avatar
        // still takes its control flags, still stands up and still sits on the
        // ground, and takes no rotation and no movement — the return below sits
        // where the pin's gate opens, above the rotation write and not above the
        // flags write. Q658a's parcel freeze is the writer.
        if !self.allow_movement {
            return;
        }

        // The `Rotation` setter keeps the previous value for one that is not usable.
        if usable_rotation(update.body_rotation) {
            self.motion.body_rotation = update.body_rotation;
            pose.rotation = update.body_rotation;
        }

        let mut movement_flags = flags & (NORM_MASK | NUDGE_MASK);
        let old_flags = self.motion.movement_flags & (NORM_MASK | NUDGE_MASK);
        let mut command = [0.0, 0.0, 0.0];
        let mut speed = NORMAL_SPEED;
        let mut changed = false;
        if movement_flags != 0 {
            changed = true;
            if !self.motion.always_run && flags & (CONTROL_FAST_AT | CONTROL_FAST_UP) == 0 {
                speed = MID_SPEED;
            }
            if movement_flags & NUDGE_MASK != 0 {
                movement_flags |= movement_flags >> 19;
            }
            let mut bit = 1u32;
            for dir in DIR {
                if movement_flags & bit != 0 {
                    command = add3(command, dir);
                }
                bit <<= 1;
            }
        } else if old_flags != 0 {
            changed = true;
        }
        self.motion.movement_flags = movement_flags;

        let new_flying = flags & CONTROL_FLY != 0;
        if new_flying != self.motion.flying {
            self.motion.flying = new_flying;
            changed = true;
        }
        let stop = flags & CONTROL_STOP != 0;
        if stop != self.motion.stop_active {
            self.motion.stop_active = stop;
            changed = true;
        }

        if self.motion.flying {
            let left = CONTROL_TURN_LEFT | CONTROL_YAW_POS;
            let right = CONTROL_TURN_RIGHT | CONTROL_YAW_NEG;
            if flags & left == left {
                apply_flying_roll(
                    &mut self.motion.angular_velocity[2],
                    FLY_ROLL_STEP,
                    flags & CONTROL_UP_POS != 0,
                    flags & CONTROL_UP_NEG != 0,
                );
            } else if flags & right == right {
                apply_flying_roll(
                    &mut self.motion.angular_velocity[2],
                    -FLY_ROLL_STEP,
                    flags & CONTROL_UP_POS != 0,
                    flags & CONTROL_UP_NEG != 0,
                );
            } else if self.motion.angular_velocity[2] != 0.0 {
                let step = roll_reset(self.motion.angular_velocity[2], FLY_ROLL_RESET);
                self.motion.angular_velocity[2] += step;
            }
        } else if self.colliding && command[2] < 0.0 {
            // On the ground, a downward control does not enter the command.
            command[2] = 0.0;
        }

        if !changed {
            if flags & CONTROL_FINISH_ANIM != 0 {
                self.animate(update.now_ms);
            }
            return;
        }
        let state = self.animator.state();
        if self.motion.stop_active {
            // A stop with no direction while falling brakes the fall.
            let breaking = movement_flags == 0 && state == MOTION_FALLING;
            self.add_new_movement(
                command,
                STOP_SPEED,
                update.body_rotation,
                breaking,
                update.now_ms,
            );
            return;
        }
        // Off the surface and not flying (landing, jumping, falling), a
        // release stops at once. Otherwise it waits 250 ms.
        if (state != MOTION_FLYING && state != MOTION_ON_SURFACE) || movement_flags != 0 {
            self.add_new_movement(command, speed, update.body_rotation, false, update.now_ms);
        } else {
            self.motion.delayed_stop_ms = (now as i64).saturating_add(STOP_HOLD_MS);
        }
    }

    fn handle_camera(&mut self, update: &MotionUpdate, pose: &mut Presence) {
        self.motion.camera_center = update.camera_center;
        self.camera_at_axis = update.camera_at;
        self.motion.camera_at = normalize3(update.camera_at);
        self.motion.camera_left = normalize3(update.camera_left);
        self.motion.camera_up = normalize3(update.camera_up);
        let rotation = axes_to_rotation(
            self.motion.camera_at,
            self.motion.camera_left,
            self.motion.camera_up,
        );
        if finite4(rotation) {
            self.motion.camera_rotation = rotation;
        }
        // The stored arguments: this packet's far only when the movement half kept it.
        let far = clamp_draw_distance(self.filter.far);
        self.motion.draw_distance = far;
        pose.draw_distance = far;
    }

    fn add_new_movement(
        &mut self,
        command: [f32; 3],
        speed: f32,
        body: [f32; 4],
        breaking: bool,
        now_ms: u64,
    ) {
        self.motion.delayed_stop_ms = -1;
        let mut rotation = body;
        if !self.motion.flying {
            rotation[0] = 0.0;
            rotation[1] = 0.0;
        }
        let mut direc = rotate_by_quat(command, rotation);
        normalize_in(&mut direc);
        if command[2] == 0.0 && !self.motion.flying {
            direc[2] = 0.0;
        }
        // `AddNewMovement` scales the normalised direction by the presence's
        // speed modifier times the request it was handed (`direc *= SpeedModifier
        // * thisAddSpeedModifier`, 4022), the product formed first as C# forms
        // it. Move-to-target would replace both with `m_moveToSpeed` (4024) and
        // stays off. At the default 1.0 the product is the request unchanged.
        direc = scale3(direc, self.motion.speed_modifier * speed);
        // Falling, a brake tells physics to stop on Z. Flying into the ground
        // zeros the whole command and the animator lands. Otherwise flying is
        // scaled by four. On the ground an up or a downward result
        // contributes no Z: the jump itself is the animator's.
        if self.animator.state() == MOTION_FALLING {
            if breaking {
                direc[2] = -9999.0;
            }
        } else if self.motion.flying {
            if self.colliding && direc[2] < 0.0 {
                direc = [0.0, 0.0, 0.0];
            } else {
                direc = scale3(direc, FLY_SPEED_SCALE);
            }
        } else if self.colliding
            && (self.motion.control_flags & CONTROL_UP_POS != 0 || direc[2] < 0.0)
        {
            direc[2] = 0.0;
        }
        // The pin assigns `TargetVelocity = direc` (4058) and the actor's
        // setter refuses a non-finite vector and keeps the last finite one
        // (`JoltCharacter.cs` 352–362), while `UpdateMovementAnimations`
        // (4059) runs either way. So a non-finite product — a NaN modifier, or
        // a finite one whose product overflows to an infinity — leaves the
        // previous target and velocity standing here, and the animator still
        // runs on the refused set.
        if finite3(direc) {
            self.motion.target_velocity = direc;
            self.physics_velocity = direc;
        }
        self.animate(now_ms);
    }

    /// `AddNewMovement` on the move-to-target path (`ScenePresence.cs`
    /// 3997–4060), which `MoveToTarget` runs once synchronously (3304–3305)
    /// and `ScenePresence.Update` runs per tick (4088–4094 — that continuation
    /// waits on the Phase 3 character plan). Two differences from the viewer
    /// path above: an NPC keeps the rotation's X and Y, the flattening gate at
    /// 4005–4011 reading `!Flying && !IsNPC`, and the speed is `m_moveToSpeed`
    /// rather than the control speed, `notmvtrgt` being false while the target
    /// stands (4019–4024) — so a [`Motion::speed_modifier`] the viewer path
    /// scales by (Q574) does not reach this one, as the pin's `else` does not.
    /// That also leaves the flying branch's landing zeroing and four-fold
    /// scale (4036–4046) and the jump reinforcement (4048–4053) out; of the
    /// three branches only a downward result on the surface still writes
    /// (4054–4055).
    pub(crate) fn add_move_to_target_movement(&mut self, control: [f32; 3], now_ms: u64) {
        self.motion.delayed_stop_ms = -1;
        let mut direc = rotate_by_quat(control, self.motion.body_rotation);
        normalize_in(&mut direc);
        if control[2] == 0.0 && !self.flying() {
            direc[2] = 0.0;
        }
        let speed = self.move_to.as_ref().map_or(0.0, |move_to| move_to.speed);
        direc = scale3(direc, speed);
        if self.animator.state() != MOTION_FALLING
            && !self.flying()
            && self.colliding
            && direc[2] < 0.0
        {
            direc[2] = 0.0;
        }
        self.motion.target_velocity = direc;
        self.physics_velocity = direc;
        self.animate(now_ms);
    }

    /// Whether the stand-in steps this body: the one predicate the tick guards
    /// on, the animator's `Actor` reads, and Q153c's pose owner reads to decide
    /// who writes an avatar's position. Three readers and one answer, so the
    /// two writers cannot disagree about which presence is a walker (Q153c).
    pub(crate) fn steps(&self) -> bool {
        !self.seated && !self.object_seat && !self.child && self.actor
    }

    /// The movement request `ScenePresence` wrote: the target velocity before
    /// any `[Jolt]` speed factor, which is the `target` `DesiredVelocity`
    /// scales (`JoltCharacter.cs` 254-265). Q153c's character owner feeds this
    /// to `SetCharacterMovement`, through the same factor table and the same
    /// arithmetic the Q574 replay in this file's tests checks against the
    /// recorded `intent_desired`; the tick integrates it instead.
    pub(crate) fn request_velocity(&self) -> [f32; 3] {
        self.motion.target_velocity
    }

    /// The last step's result, which the animator reads `velocity_z` from and
    /// a later command copies over (field doc above). The stand-in writes it
    /// from `walk::integrate`; Q153c's character owner writes it from the
    /// drained `SceneCharacterState`, so the animator's vertical velocity comes
    /// from the same source as the pose (Q153c). Q465a's review round adds a
    /// third writer, a test-only door that gives a worn rig's wearer the
    /// velocity the oracle's stand-in actor carries, because the tick integrates
    /// this field and would otherwise rest a wearer the rig had set moving.
    pub(crate) fn set_step_velocity(&mut self, velocity: [f32; 3]) {
        self.physics_velocity = velocity;
    }

    /// The step velocity read whole, for a test outside this file. Both
    /// production readers take part of it — the animator's `velocity_z` and
    /// [`Self::step_physics`]' integrator — so nothing else sees all three
    /// components, and [`Self::finish_step`] zeroes all three. `#[cfg(test)]`
    /// and `pub(crate)` as `avatars.rs`'s `is_empty` is, so no production build
    /// carries it.
    #[cfg(test)]
    pub(crate) fn step_velocity(&self) -> [f32; 3] {
        self.physics_velocity
    }

    /// The ground contact of the last step. The stand-in writes it from
    /// `walk::integrate`; Q153c's character owner writes it from the drained
    /// `SceneCharacterState`, which is the same source the pose comes from, so
    /// "on ground" for the animator and the position are one fact (Q153c).
    pub(crate) fn set_colliding(&mut self, colliding: bool) {
        self.colliding = colliding;
    }

    /// The delayed stop, applied after the move, so the deadline's frame still
    /// travels and the next one rests. Split out of [`Self::step_physics`] by
    /// Q153c so the character leg runs the same stop after it writes a pose the
    /// drain answered; a caller runs it only for a presence that stepped, which
    /// is what [`Body::steps`] answers, as the tick's own guard does.
    pub(crate) fn finish_step(&mut self, pose: &mut Presence, now_ms: u64) {
        let deadline = self.motion.delayed_stop_ms;
        if deadline > 0 && now_ms as i64 > deadline {
            self.motion.delayed_stop_ms = -1;
            self.motion.target_velocity = [0.0, 0.0, 0.0];
            self.physics_velocity = [0.0, 0.0, 0.0];
            pose.velocity = [0.0, 0.0, 0.0];
            // `AddNewMovement(Vector3.Zero, 0)` ends in the animator.
            self.animate(now_ms);
        }
    }

    /// One tick. A seated avatar, a child, and a pose that the arrival packet
    /// has not sampled yet are skipped. The delayed stop is applied after the
    /// move, so the deadline's frame still travels and the next one rests.
    pub(crate) fn step_physics(
        &mut self,
        pose: &mut Presence,
        terrain: f32,
        extent_x: f32,
        extent_y: f32,
        dt: f32,
        now_ms: u64,
    ) {
        if !self.steps() {
            return;
        }
        let step = crate::walk::integrate(
            pose.position,
            self.physics_velocity,
            self.motion.flying,
            extent_x,
            extent_y,
            terrain,
            dt,
        );
        let (position, velocity) =
            crate::walk::fail_border(step.position, step.velocity, extent_x, extent_y, dt);
        if position != step.position || velocity != step.velocity {
            self.motion.target_velocity = [0.0, 0.0, 0.0];
            self.motion.angular_velocity = [0.0, 0.0, 0.0];
        }
        pose.position = position;
        pose.velocity = velocity;
        self.physics_velocity = velocity;
        self.colliding = step.colliding;
        self.last_finite = position;
        self.finish_step(pose, now_ms);
    }
}

fn movement_significant(filter: &Filter, update: &MotionUpdate, now: f64) -> bool {
    let held = update.control_flags & !CONTROL_FINISH_ANIM;
    if held != 0 && now > filter.last_move_ms + MOVE_GAP_MS {
        return true;
    }
    if update.control_flags != filter.control_flags
        || update.flags != filter.flags
        || update.state != filter.state
        || (update.far - filter.far).abs() >= 32.0
    {
        return true;
    }
    quat_dot(update.body_rotation, filter.body_rotation).abs() < QDELTA_BODY
}

fn camera_significant(filter: &Filter, update: &MotionUpdate) -> bool {
    axis_moved(update.camera_center, filter.camera_center)
        || (update.camera_at[0] - filter.camera_at[0]).abs() > VDELTA
        || (update.camera_at[1] - filter.camera_at[1]).abs() > VDELTA
        || (update.camera_up[0] - filter.camera_up[0]).abs() > VDELTA
        || (update.camera_up[1] - filter.camera_up[1]).abs() > VDELTA
}

fn axis_moved(next: [f32; 3], prev: [f32; 3]) -> bool {
    (next[0] - prev[0]).abs() > VDELTA
        || (next[1] - prev[1]).abs() > VDELTA
        || (next[2] - prev[2]).abs() > VDELTA
}

fn apply_flying_roll(z: &mut f32, amount: f32, up: bool, down: bool) {
    let mut roll = (*z + amount).clamp(-FLY_ROLL_MAX, FLY_ROLL_MAX);
    if amount > 0.0 {
        if up && roll >= FLY_ROLL_MAX - 0.04 {
            roll -= 0.9;
        }
        if down && (FLY_ROLL_MAX..FLY_ROLL_MAX + 0.6).contains(&roll) {
            roll += 0.6;
        }
    } else {
        if up && roll <= -FLY_ROLL_MAX {
            roll += 0.6;
        }
        if down && roll >= -FLY_ROLL_MAX - 0.6 {
            roll -= 0.6;
        }
    }
    *z = roll;
}

fn roll_reset(z: f32, amount: f32) -> f32 {
    if z > 0.0 {
        let left = z;
        if amount > left { -left } else { -amount }
    } else {
        let left = -z;
        if amount > left { left } else { amount }
    }
}

/// `Util.Axes2Rot` at `Util.cs` lines 337–388.
fn axes_to_rotation(fwd: [f32; 3], left: [f32; 3], up: [f32; 3]) -> [f32; 4] {
    let tr = fwd[0] + left[1] + up[2] + 1.0;
    if tr >= 1.0 {
        let s = 0.5 / tr.sqrt();
        return [
            (left[2] - up[1]) * s,
            (up[0] - fwd[2]) * s,
            (fwd[1] - left[0]) * s,
            0.25 / s,
        ];
    }
    let max = if left[1] > up[2] { left[1] } else { up[2] };
    if max < fwd[0] {
        let s = (fwd[0] - (left[1] + up[2]) + 1.0).sqrt();
        let x = s * 0.5;
        let s = 0.5 / s;
        [
            x,
            (fwd[1] + left[0]) * s,
            (up[0] + fwd[2]) * s,
            (left[2] - up[1]) * s,
        ]
    } else if max == left[1] {
        let s = (left[1] - (up[2] + fwd[0]) + 1.0).sqrt();
        let y = s * 0.5;
        let s = 0.5 / s;
        [
            (fwd[1] + left[0]) * s,
            y,
            (left[2] + up[1]) * s,
            (up[0] - fwd[2]) * s,
        ]
    } else {
        let s = (up[2] - (fwd[0] + left[1]) + 1.0).sqrt();
        let z = s * 0.5;
        let s = 0.5 / s;
        [
            (up[0] + fwd[2]) * s,
            (left[2] + up[1]) * s,
            z,
            (fwd[1] - left[0]) * s,
        ]
    }
}

pub(crate) fn rotate_by_quat(v: [f32; 3], q: [f32; 4]) -> [f32; 3] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    [
        w * w * v[0] + 2.0 * y * w * v[2] - 2.0 * z * w * v[1]
            + x * x * v[0]
            + 2.0 * y * x * v[1]
            + 2.0 * z * x * v[2]
            - z * z * v[0]
            - y * y * v[0],
        2.0 * x * y * v[0] + y * y * v[1] + 2.0 * z * y * v[2] + 2.0 * w * z * v[0] - z * z * v[1]
            + w * w * v[1]
            - 2.0 * x * w * v[2]
            - x * x * v[1],
        2.0 * x * z * v[0] + 2.0 * y * z * v[1] + z * z * v[2] - 2.0 * w * y * v[0] - y * y * v[2]
            + 2.0 * w * x * v[1]
            - x * x * v[2]
            + w * w * v[2],
    ]
}

fn quat_dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale3(v: [f32; 3], scale: f32) -> [f32; 3] {
    [v[0] * scale, v[1] * scale, v[2] * scale]
}

fn normalize3(mut v: [f32; 3]) -> [f32; 3] {
    normalize_in(&mut v);
    v
}

fn normalize_in(v: &mut [f32; 3]) {
    let mag = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if mag > LENGTH_EPSILON {
        let scale = 1.0 / mag;
        v[0] *= scale;
        v[1] *= scale;
        v[2] *= scale;
    } else {
        *v = [0.0, 0.0, 0.0];
    }
}

fn finite3(v: [f32; 3]) -> bool {
    v.iter().all(|n| n.is_finite())
}

fn finite4(v: [f32; 4]) -> bool {
    v.iter().all(|n| n.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login_pose() -> Presence {
        Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        }
    }

    /// A counter of its own, for a body built outside a region. Every case below
    /// steps one body and reads it, so no number is shared with another body and
    /// all a case needs is the draw itself; the region-wide promise is
    /// [`ActorSerials::next`]'s and is measured where two presences share one
    /// counter, in `frame/tests/character.rs`.
    fn serials() -> Arc<ActorSerials> {
        Arc::default()
    }

    fn update(now_ms: u64, sequence: u32, controls: u32) -> MotionUpdate {
        MotionUpdate {
            now_ms,
            sequence,
            child: false,
            in_transit: false,
            body_rotation: [0.0, 0.0, 0.0, 1.0],
            head_rotation: [0.0, 0.0, 0.0, 1.0],
            state: 0,
            camera_center: [128.0, 128.0, 26.0],
            camera_at: [1.0, 0.0, 0.0],
            camera_left: [0.0, 1.0, 0.0],
            camera_up: [0.0, 0.0, 1.0],
            far: 128.0,
            control_flags: controls,
            flags: 0,
        }
    }

    fn close(got: [f32; 3], expect: [f32; 3]) {
        for (a, b) in got.iter().zip(expect) {
            assert!((a - b).abs() < 1.0e-4, "{got:?} != {expect:?}");
        }
    }

    #[test]
    fn walk_run_fly_stop_and_a_key_release_set_the_command() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        let first = body.apply(&update(1_000, 1, CONTROL_AT_POS), 0, &mut pose);
        assert!(!first.dropped && first.movement && first.camera);
        close(body.view().target_velocity, [MID_SPEED, 0.0, 0.0]);
        assert_eq!(pose.control_flags, CONTROL_AT_POS);
        assert_eq!(pose.draw_distance, 128.0);
        assert_eq!(pose.rotation, [0.0, 0.0, 0.0, 1.0]);

        body.set_always_run(true);
        body.apply(&update(1_030, 2, CONTROL_AT_POS), 0, &mut pose);
        close(body.view().target_velocity, [NORMAL_SPEED, 0.0, 0.0]);

        body.set_always_run(false);
        body.apply(
            &update(1_060, 3, CONTROL_AT_POS | CONTROL_FAST_AT),
            0,
            &mut pose,
        );
        close(body.view().target_velocity, [NORMAL_SPEED, 0.0, 0.0]);

        let yaw = std::f32::consts::FRAC_1_SQRT_2;
        let mut turned = update(1_090, 4, CONTROL_AT_POS);
        turned.body_rotation = [0.0, 0.0, yaw, yaw];
        body.apply(&turned, 0, &mut pose);
        close(body.view().target_velocity, [0.0, MID_SPEED, 0.0]);

        body.apply(&update(1_120, 5, CONTROL_NUDGE_AT_POS), 0, &mut pose);
        close(body.view().target_velocity, [MID_SPEED, 0.0, 0.0]);

        body.apply(
            &update(1_150, 6, CONTROL_FLY | CONTROL_AT_POS),
            0,
            &mut pose,
        );
        assert!(body.view().flying);
        close(
            body.view().target_velocity,
            [MID_SPEED * FLY_SPEED_SCALE, 0.0, 0.0],
        );

        let before = body.view().target_velocity;
        body.apply(&update(1_180, 7, CONTROL_FLY), 0, &mut pose);
        assert_eq!(body.view().target_velocity, before);
        assert_eq!(body.view().delayed_stop_ms, 1_180 + STOP_HOLD_MS);

        body.apply(
            &update(1_210, 8, CONTROL_AT_POS | CONTROL_STOP),
            0,
            &mut pose,
        );
        assert!(body.view().stop_active);
        assert!(!body.view().flying);
        close(body.view().target_velocity, [STOP_SPEED, 0.0, 0.0]);
        assert_eq!(body.view().delayed_stop_ms, -1);
    }

    /// Q574 (P3.87): `ScenePresence.SpeedModifier` scales the request the
    /// normalised direction is multiplied by (`AddNewMovement` 4022 at Pin10
    /// `7dbaf74dd6`), so it scales the walk and run intent alike, and the
    /// product is formed before the flying, falling and colliding branches
    /// below it. The default 1.0 leaves the command what it was. The zero lanes
    /// are ±0.0 on both sides — C#'s `Vector3 *=` multiplies them too — and
    /// compare equal.
    #[test]
    fn a_speed_modifier_scales_the_command() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.apply(&update(1_000, 1, CONTROL_AT_POS), 0, &mut pose);
        assert_eq!(body.view().speed_modifier, 1.0, "the default is not 1.0");
        assert_eq!(body.view().target_velocity, [MID_SPEED, 0.0, 0.0]);

        // The sequence numbers carry on from the apply above, so each iteration
        // is a later packet than the last.
        for (index, (modifier, expected)) in [
            (1.0, MID_SPEED),
            (2.0, MID_SPEED * 2.0),
            (4.0, MID_SPEED * 4.0),
            (0.0, 0.0),
            (-1.0, -MID_SPEED),
        ]
        .into_iter()
        .enumerate()
        {
            let sequence: u32 = (index + 2) as u32;
            body.motion.speed_modifier = modifier;
            body.apply(
                &update(1_000 + 30 * sequence as u64, sequence, CONTROL_AT_POS),
                0,
                &mut pose,
            );
            assert_eq!(
                body.view().target_velocity,
                [expected, 0.0, 0.0],
                "modifier {modifier}"
            );
            // The tick integrates the same product, so the stand-in moves at it.
            assert_eq!(body.physics_velocity, [expected, 0.0, 0.0]);
        }
    }

    /// Q574, the review's FIX: the pin assigns `TargetVelocity = direc` (4058)
    /// and the actor's setter refuses a non-finite vector and keeps the last
    /// finite `_targetVelocity` (`JoltCharacter.cs` 352–362), while
    /// `UpdateMovementAnimations` (4059) still runs. On the scene path the
    /// product is formed and stored in `add_new_movement`, so a NaN modifier —
    /// or a finite one whose product overflows, 1e38 × 4.096 above f32::MAX on
    /// the run channel — leaves the last finite target standing, and the
    /// animator runs either way: the refused apply below still takes the
    /// ground jumper to its PreJump state.
    #[test]
    fn a_non_finite_modifier_leaves_the_last_finite_target() {
        use crate::animation::{MOTION_PREJUMPING, Movement};
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        // The stand-in snaps to the ground on its first step.
        frame_at(&mut body, &mut pose, 1_000);
        assert!(body.colliding);
        // The run channel: the request is 4.096, so 1e38 overflows the product.
        body.set_always_run(true);
        body.motion.speed_modifier = 2.0;
        body.apply(&update(1_010, 1, CONTROL_AT_POS), 0, &mut pose);
        let last = body.view().target_velocity;
        assert_eq!(last, [NORMAL_SPEED * 2.0, 0.0, 0.0]);
        assert_eq!(body.physics_velocity, last);

        for (index, modifier) in [f32::NAN, 1e38].into_iter().enumerate() {
            let sequence: u32 = (index + 2) as u32;
            body.motion.speed_modifier = modifier;
            body.apply(
                &update(1_010 + 30 * sequence as u64, sequence, CONTROL_AT_POS),
                0,
                &mut pose,
            );
            assert_eq!(body.view().target_velocity, last, "modifier {modifier:?}");
            assert_eq!(body.physics_velocity, last, "modifier {modifier:?}");
        }

        // The animator still runs on a refused set: holding up on the ground
        // takes the PreJump state whether the set was stored or refused.
        body.motion.speed_modifier = f32::NAN;
        body.apply(&update(1_100, 4, CONTROL_UP_POS), 0, &mut pose);
        assert_eq!(movement(&body), Movement::PreJump);
        assert_eq!(body.animator().state(), MOTION_PREJUMPING);
        assert_eq!(body.view().target_velocity, last, "the refusal stands");
    }

    /// Q574: the join between the two halves of the product. The scene's scaled
    /// request, through the pin's own `[Jolt]` factor table and
    /// `DesiredVelocity`'s arithmetic (`JoltCharacter.cs` 254–265), is the
    /// intent the pin's character received on the run channel — recorded at the
    /// same modifier, with the harness asking `AvatarWalk * modifier` and
    /// always-run on (`Harness.cs` 1203), which is the request the scene's run
    /// path forms too (4.096, `NORMAL_SPEED`).
    ///
    /// The walk channel is not in this list and cannot be: the harness asks
    /// 4.096 with always-run off (`Harness.cs` 1180–1181), while `ScenePresence`
    /// sends `AgentControlMidVel` for a walk and reserves 4.096 for a run, so
    /// the two are different requests and only the run channel is the same
    /// product on both sides. Its recordings close the same arithmetic through
    /// the physics replay, which reads the modifier out of each fixture.
    #[test]
    fn the_scene_request_times_the_modifier_is_the_intent_the_pin_recorded() {
        let config =
            ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\n").expect("ini");
        let loaded = ferroan_physics::load(&config, (1.0 / 11.0) as f32);
        let factors = ferroan_physics::SpeedFactors {
            walk: loaded.config.avatar_walk_speed_factor,
            run: loaded.config.avatar_run_speed_factor,
            fly: loaded.config.avatar_fly_speed_factor,
            fly_down: loaded.config.avatar_fly_down_speed_factor,
        };
        for (fixture, modifier) in [
            (
                include_str!("../../../fixtures/jolt-record/avatar-run-mod-2.txt"),
                2.0f32,
            ),
            (
                include_str!("../../../fixtures/jolt-record/avatar-run-mod-0.txt"),
                0.0f32,
            ),
            (
                include_str!("../../../fixtures/jolt-record/avatar-run-mod-neg.txt"),
                -1.0f32,
            ),
        ] {
            // The recording's own header names the modifier the run asked under.
            assert_eq!(
                fixture
                    .lines()
                    .find(|line| line.starts_with("speed_modifier "))
                    .and_then(|line| line.split_once(' ').map(|(_, rest)| rest.trim()))
                    .unwrap_or_else(|| panic!("no speed_modifier line")),
                format!("{:08X}", modifier.to_bits()),
                "the fixture and the test disagree on the modifier"
            );

            let mut pose = login_pose();
            let mut body = Body::new(&pose, serials());
            body.motion.speed_modifier = modifier;
            body.set_always_run(true);
            body.apply(&update(1_000, 1, CONTROL_AT_POS), 0, &mut pose);
            let request = body.view().target_velocity;
            assert_eq!(request, [NORMAL_SPEED * modifier, 0.0, 0.0]);

            let intent = ferroan_physics::desired_velocity(ferroan_physics::Intent {
                target: request,
                flying: false,
                always_run: true,
                factors,
            });
            let recorded = fixture
                .lines()
                .find(|line| line.starts_with("intent_desired "))
                .and_then(|line| line.split_once(' ').map(|(_, rest)| rest.trim()))
                .unwrap_or_else(|| panic!("no intent_desired line"));
            let words: Vec<&str> = recorded.split_whitespace().collect();
            assert_eq!(words.len(), 3, "the recorded intent");
            for (at, (lane, word)) in intent.iter().zip(&words).enumerate() {
                let held = f32::from_bits(u32::from_str_radix(word, 16).expect("eight hex digits"));
                if at == 0 {
                    // The lane the avatar moves in: the bits are the claim.
                    assert_eq!(
                        lane.to_bits(),
                        held.to_bits(),
                        "the intent the character received, lane {at}"
                    );
                } else {
                    // The zero lanes. The scene forms them as a product, so a
                    // negative modifier leaves -0.0 where the harness writes a
                    // literal `0f` (`Harness.cs` 1203); the two are the same
                    // velocity and compare equal, and only the sign bit differs.
                    assert_eq!(*lane, held, "the intent the character received, lane {at}");
                    assert!(*lane == 0.0, "lane {at} is not zero: {}", *lane);
                }
            }
        }
    }

    #[test]
    fn sit_stand_and_a_child_or_old_sequence_do_not_walk() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.apply(&update(1_000, 1, CONTROL_SIT_ON_GROUND), 0, &mut pose);
        assert!(body.view().sit_ground);
        assert_eq!(pose.velocity, [0.0, 0.0, 0.0]);
        body.apply(&update(1_040, 2, CONTROL_AT_POS), 0, &mut pose);
        assert_eq!(body.view().target_velocity, [0.0, 0.0, 0.0]);
        assert_eq!(pose.rotation, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(pose.control_flags, CONTROL_AT_POS);

        body.apply(
            &update(1_080, 3, CONTROL_STAND_UP | CONTROL_AT_POS),
            0,
            &mut pose,
        );
        assert!(!body.view().sit_ground);
        close(body.view().target_velocity, [MID_SPEED, 0.0, 0.0]);
        assert_eq!(pose.rotation, [0.0, 0.0, 0.0, 1.0]);

        let mut child = update(2_000, 4, CONTROL_AT_NEG);
        child.child = true;
        let dropped = body.apply(&child, 0, &mut pose);
        assert!(dropped.dropped);
        assert_eq!(pose.control_flags, CONTROL_STAND_UP | CONTROL_AT_POS);

        let mut transit = update(2_001, 4, CONTROL_AT_NEG);
        transit.in_transit = true;
        assert!(body.apply(&transit, 0, &mut pose).dropped);

        let replay = body.apply(&update(2_100, 3, CONTROL_AT_NEG), 0, &mut pose);
        assert!(replay.dropped);
        close(body.view().target_velocity, [MID_SPEED, 0.0, 0.0]);
    }

    #[test]
    fn the_20_ms_hold_and_the_500_ms_force_match_the_filter() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.apply(&update(1_000, 1, CONTROL_AT_POS), 0, &mut pose);
        let held = body.apply(&update(1_020, 2, CONTROL_AT_POS), 0, &mut pose);
        assert!(!held.movement);
        let next = body.apply(&update(1_021, 3, CONTROL_AT_POS), 0, &mut pose);
        assert!(next.movement);

        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        let quiet = update(1_000, 1, 0);
        body.apply(&quiet, 0, &mut pose);
        let mut again = quiet;
        again.now_ms = 1_200;
        again.sequence = 2;
        let idle = body.apply(&again, 0, &mut pose);
        assert!(!idle.movement && !idle.camera);

        again.now_ms = 1_000 + 501;
        again.sequence = 3;
        let forced = body.apply(&again, 0, &mut pose);
        assert!(forced.movement && forced.camera);

        let mut nudge_camera = again;
        nudge_camera.now_ms = 1_000 + 501 + 10;
        nudge_camera.sequence = 4;
        nudge_camera.camera_at = [1.0, 0.01, 0.0];
        let exact = body.apply(&nudge_camera, 0, &mut pose);
        assert!(!exact.camera && !exact.movement);
        nudge_camera.sequence = 5;
        nudge_camera.camera_at = [1.0, 0.02, 0.0];
        let moved = body.apply(&nudge_camera, 0, &mut pose);
        assert!(moved.camera && !moved.movement);
        let stored = normalize3(nudge_camera.camera_at);
        close(body.view().camera_at, stored);
    }

    #[test]
    fn a_non_finite_position_returns_to_the_last_finite_one() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        pose.position = [f32::NAN, 1.0, 2.0];
        body.apply(&update(1_000, 1, 0), 0, &mut pose);
        assert_eq!(pose.position, [128.0, 128.0, 25.0]);
    }

    /// One circuit of the capture: a fresh client view and presence per
    /// `UseCircuitCode`, the sequences that circuit has seen, and its burst.
    struct Replay {
        body: Body,
        pose: Presence,
        seen: std::collections::HashSet<u32>,
        burst: usize,
        updates: u32,
    }

    /// `UseCircuitCode`s this close together are one login burst: the build
    /// scenario logs the owner and the chat account in together, and the
    /// redaction gives both the same ids.
    const BURST_MS: u64 = 100;

    #[test]
    fn session_capture_agent_updates_become_movement_intent() {
        use ferroan_capture::{Kind, read_capture};
        use ferroan_protocol::msgs::{AgentUpdate, SetAlwaysRun, UseCircuitCode};
        use ferroan_protocol::{Msg, parse_packet};

        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/captures/session.cap"
        );
        let bytes = std::fs::read(path).unwrap();
        let records = read_capture(&bytes).unwrap();
        // The capture holds nine circuits under one redacted agent id. Each
        // `UseCircuitCode` starts a new circuit: LLClientView's filter and the
        // presence start over. Two circuits opened in one burst (the owner and
        // the chat account of `build_scenario`) share ids, so a datagram goes
        // to the newest circuit of the latest burst that has not seen its
        // sequence. One every circuit of that burst has seen is a reliable
        // duplicate the UDP server drops (`PacketArchive`).
        let mut circuits: Vec<Replay> = Vec::new();
        let mut agent_updates = 0u32;
        let mut always_runs = 0u32;
        let mut movement_kept = 0u32;
        let mut camera_kept = 0u32;
        let mut duplicates = 0u32;
        let mut filtered = 0u32;
        let mut last_open: Option<u64> = None;

        for record in records {
            if record.kind != Kind::UdpIn {
                continue;
            }
            let Ok(packet) = parse_packet(&record.bytes) else {
                continue;
            };
            if packet.id == UseCircuitCode::ID {
                let burst = match (circuits.last(), last_open) {
                    (Some(last), Some(at)) if record.time_ms.saturating_sub(at) <= BURST_MS => {
                        last.burst
                    }
                    (Some(last), _) => last.burst + 1,
                    (None, _) => 0,
                };
                last_open = Some(record.time_ms);
                let pose = login_pose();
                circuits.push(Replay {
                    body: Body::new(&pose, serials()),
                    pose,
                    seen: std::collections::HashSet::from([packet.sequence]),
                    burst,
                    updates: 0,
                });
                continue;
            }
            let Some(latest) = circuits.last().map(|circuit| circuit.burst) else {
                continue;
            };
            let Some(circuit) = circuits
                .iter_mut()
                .rev()
                .take_while(|circuit| circuit.burst == latest)
                .find(|circuit| !circuit.seen.contains(&packet.sequence))
            else {
                if packet.id == AgentUpdate::ID {
                    agent_updates += 1;
                    duplicates += 1;
                }
                continue;
            };
            circuit.seen.insert(packet.sequence);
            if packet.id == AgentUpdate::ID {
                let message = packet.decode::<AgentUpdate>().unwrap();
                agent_updates += 1;
                circuit.updates += 1;
                let update = MotionUpdate {
                    now_ms: record.time_ms,
                    sequence: packet.sequence,
                    child: false,
                    in_transit: false,
                    body_rotation: message.agent_data.body_rotation.to_array(),
                    head_rotation: message.agent_data.head_rotation.to_array(),
                    state: message.agent_data.state,
                    camera_center: message.agent_data.camera_center.to_array(),
                    camera_at: message.agent_data.camera_at_axis.to_array(),
                    camera_left: message.agent_data.camera_left_axis.to_array(),
                    camera_up: message.agent_data.camera_up_axis.to_array(),
                    far: message.agent_data.far,
                    control_flags: message.agent_data.control_flags,
                    flags: message.agent_data.flags,
                };
                let applied = circuit.body.apply(&update, 0, &mut circuit.pose);
                if applied.dropped {
                    filtered += 1;
                    continue;
                }
                let view = circuit.body.view();
                if applied.movement {
                    movement_kept += 1;
                    assert_eq!(view.control_flags, update.control_flags);
                    assert_eq!(view.draw_distance, update.far);
                    if !view.sit_ground {
                        assert_eq!(circuit.pose.rotation, update.body_rotation);
                    }
                }
                if applied.camera {
                    camera_kept += 1;
                    assert_eq!(view.camera_center, update.camera_center);
                    assert_eq!(view.draw_distance, update.far);
                }
            } else if packet.id == SetAlwaysRun::ID {
                let message = packet.decode::<SetAlwaysRun>().unwrap();
                always_runs += 1;
                circuit.body.set_always_run(message.agent_data.always_run);
                assert_eq!(
                    circuit.body.view().always_run,
                    message.agent_data.always_run
                );
            }
        }
        let walked: Vec<&Replay> = circuits.iter().filter(|c| c.updates > 0).collect();
        let bursts = circuits.last().map_or(0, |circuit| circuit.burst + 1);
        assert_eq!(
            (
                circuits.len(),
                bursts,
                walked.len(),
                agent_updates,
                movement_kept,
                camera_kept,
                duplicates,
                filtered,
                always_runs,
            ),
            (9, 7, 3, 9, 9, 4, 0, 0, 0)
        );

        // The walk circuit: seven held-forward updates, all kept for movement.
        // The camera is forced on the first and again once 500 ms have passed.
        let walk = walked[0];
        let view = walk.body.view();
        assert_eq!(walk.updates, 7);
        assert_eq!(view.control_flags, CONTROL_AT_POS);
        let speed = (view.target_velocity[0] * view.target_velocity[0]
            + view.target_velocity[1] * view.target_velocity[1]
            + view.target_velocity[2] * view.target_velocity[2])
            .sqrt();
        assert!((speed - (0.6 * 4.096)).abs() < 1.0e-4, "{speed}");
        assert!((view.target_velocity[0] - 2.455_391_4).abs() < 1.0e-5);
        assert!((view.target_velocity[1] - 0.104_168_13).abs() < 1.0e-5);
        assert_eq!(view.target_velocity[2], 0.0);

        // The owner and the chat account of the build burst: each sends one
        // standing update (the same sequence 7 on its own circuit), and each
        // stands: no controls held, no command.
        assert_eq!(walked[1].burst, walked[2].burst);
        for stand in &walked[1..] {
            let view = stand.body.view();
            assert_eq!(stand.updates, 1);
            assert_eq!(stand.pose.control_flags, view.control_flags);
            assert_eq!(view.control_flags, 0);
            assert_eq!(view.movement_flags, 0);
            assert_eq!(view.target_velocity, [0.0, 0.0, 0.0]);
            assert_eq!(view.delayed_stop_ms, -1);
            assert!(!view.flying && !view.sit_ground && !view.always_run);
            assert_eq!(view.flags, 0);
            assert_eq!(view.state, 0);
            assert_eq!(view.draw_distance, 128.0);
            assert_eq!(stand.pose.draw_distance, 128.0);
        }
    }

    #[test]
    fn a_camera_only_update_keeps_the_far_of_the_last_movement_update() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.apply(&update(1_000, 1, 0), 0, &mut pose);
        assert_eq!(body.view().draw_distance, 128.0);
        // Far moves by less than 32 m and the camera moves: camera only.
        let mut camera = update(1_100, 2, 0);
        camera.far = 150.0;
        camera.camera_center = [130.0, 128.0, 26.0];
        let applied = body.apply(&camera, 0, &mut pose);
        assert!(applied.camera && !applied.movement);
        assert_eq!(body.view().draw_distance, 128.0);
        assert_eq!(pose.draw_distance, 128.0);
        // A movement update stores the new far, clamped as `DrawDistance` is.
        let mut near = update(1_200, 3, CONTROL_AT_POS);
        near.far = 4.0;
        body.apply(&near, 0, &mut pose);
        assert_eq!(body.view().draw_distance, 32.0);
        let mut far = update(1_300, 4, 0);
        far.far = 1_000.0;
        body.apply(&far, 0, &mut pose);
        assert_eq!(pose.draw_distance, MAX_DRAW_DISTANCE);
    }

    #[test]
    fn the_first_update_on_a_new_clock_is_forced() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        let applied = body.apply(&update(0, 1, 0), 0, &mut pose);
        assert!(applied.movement && applied.camera);
        let later = clock_ms(Instant::now() + std::time::Duration::from_millis(5));
        assert!(later >= clock_ms(Instant::now()));
    }

    #[test]
    fn a_halt_keeps_the_angular_velocity_and_the_delayed_stop() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        let roll = CONTROL_FLY | CONTROL_TURN_LEFT | CONTROL_YAW_POS | CONTROL_AT_POS;
        body.apply(&update(1_000, 1, roll), 0, &mut pose);
        body.apply(&update(1_030, 2, CONTROL_FLY), 0, &mut pose);
        let before = body.view();
        assert!(before.angular_velocity[2] != 0.0);
        assert!(before.delayed_stop_ms > 0);
        body.halt_command();
        let after = body.view();
        assert_eq!(after.target_velocity, [0.0, 0.0, 0.0]);
        assert_eq!(body.physics_velocity, [0.0, 0.0, 0.0]);
        assert_eq!(after.angular_velocity, before.angular_velocity);
        assert_eq!(after.delayed_stop_ms, before.delayed_stop_ms);
        assert!(body.flying());
        body.set_child(true);
        assert!(!body.flying());
    }

    #[test]
    fn a_return_copies_the_agent_data_fields() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        let yaw = std::f32::consts::FRAC_1_SQRT_2;
        body.apply_return(
            &ReturnData {
                velocity: [1.0, 2.0, 0.0],
                far: 16.0,
                body_rotation: [0.0, 0.0, yaw, yaw],
                head_rotation: [0.0, 0.0, 0.5, 0.5],
                control_flags: CONTROL_FLY,
                always_run: true,
                animations: crate::animation::AnimationTransfer::default(),
            },
            &mut pose,
        );
        let view = body.view();
        assert_eq!(pose.velocity, [1.0, 2.0, 0.0]);
        assert_eq!(pose.draw_distance, 32.0);
        assert_eq!(pose.rotation, [0.0, 0.0, yaw, yaw]);
        assert_eq!(view.head_rotation, [0.0, 0.0, 0.5, 0.5]);
        assert_eq!(pose.control_flags, CONTROL_FLY);
        assert!(view.always_run && view.flying && body.flying());
        // A zero rotation is not usable and the previous one stays.
        body.apply_return(
            &ReturnData {
                velocity: [0.0, 0.0, 0.0],
                far: 255.0,
                body_rotation: [0.0, 0.0, 0.0, 0.0],
                head_rotation: [0.0, 0.0, 0.0, 1.0],
                control_flags: 0,
                always_run: false,
                animations: crate::animation::AnimationTransfer::default(),
            },
            &mut pose,
        );
        assert_eq!(pose.rotation, [0.0, 0.0, yaw, yaw]);
        assert!(!body.view().flying && !body.view().always_run);
    }

    #[test]
    fn flying_turn_rolls_and_then_decays() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        let flags = CONTROL_FLY | CONTROL_TURN_LEFT | CONTROL_YAW_POS;
        body.apply(&update(1_000, 1, flags), 0, &mut pose);
        assert!((body.view().angular_velocity[2] - FLY_ROLL_STEP).abs() < 1.0e-6);
        body.apply(&update(1_030, 2, CONTROL_FLY), 0, &mut pose);
        assert!(body.view().angular_velocity[2] < FLY_ROLL_STEP);
        assert!(body.view().angular_velocity[2] > 0.0);
    }

    /// Q198a: the object-seated body holds its state until it stands. The
    /// frame's seat path sets `object_seat`, and two of the three guards the
    /// README's "skips physics, movement and the animation walk" claim rests
    /// on are `handle_movement`'s seated return and `step_physics`'s guard:
    /// a walk command applied while seated changes neither the target
    /// velocity nor the integrated position, and the body walks again after
    /// `stand_up`. The third — `animator_inputs`' `!self.object_seat` term —
    /// has its own test below.
    #[test]
    fn an_object_seated_body_holds_its_state_until_it_stands() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.apply(&update(1_000, 1, CONTROL_AT_POS), 0, &mut pose);
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_050,
        );
        let walked = pose.position[0];
        assert!(walked > 128.0, "the baseline walk moves");
        let held = body.view().target_velocity;
        assert_ne!(held, [0.0, 0.0, 0.0], "the command set a velocity");

        // Seated: a faster walk command changes nothing, and the tick holds.
        body.set_object_seat(true);
        body.apply(
            &update(2_000, 2, CONTROL_AT_POS | CONTROL_FAST_AT),
            0,
            &mut pose,
        );
        assert_eq!(
            body.view().target_velocity,
            held,
            "the seated body takes no new command"
        );
        let frozen = pose.position;
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            2_050,
        );
        assert_eq!(pose.position, frozen, "the seated body does not integrate");

        // Standing releases it: the tick walks the body again.
        body.stand_up();
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            2_100,
        );
        assert!(
            pose.position[0] > frozen[0],
            "the standing body walks again"
        );
    }

    /// Q198a: the object seat takes the arrived body out of the animation
    /// walk — the README claim's third guard, `animator_inputs`'
    /// `!self.object_seat` term. Without this test a mutant dropping that
    /// term turns nothing red: the body above holds its velocity and position
    /// through the seat without the animator ever being asked.
    #[test]
    fn the_object_seat_takes_the_body_out_of_the_animation_walk() {
        let pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.new_actor();
        assert!(
            body.animator_inputs(1_000).actor.is_some(),
            "the arrived body hands the animator its actor"
        );
        body.set_object_seat(true);
        assert!(
            body.animator_inputs(1_000).actor.is_none(),
            "the object-seated body hands the animator no actor"
        );
        body.stand_up();
        assert!(
            body.animator_inputs(1_000).actor.is_some(),
            "the standing body hands its actor back"
        );
    }

    #[test]
    fn a_tick_uses_the_physics_velocity_and_the_stop_lands_after_that_move() {
        let mut pose = login_pose();
        pose.velocity = [9.0, 0.0, 0.0];
        let mut body = Body::new(&pose, serials());
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_000,
        );
        assert_eq!(pose.position[0], 128.0);
        assert_eq!(pose.position[2], 21.0 + crate::walk::AVATAR_SIZE_Z);
        assert_eq!(pose.velocity, [0.0, 0.0, 0.0]);

        body.apply(&update(1_000, 1, CONTROL_AT_POS), 0, &mut pose);
        let speed = body.view().target_velocity[0];
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_050,
        );
        assert!((pose.position[0] - (128.0 + speed * crate::frame::FRAME_TIME)).abs() < 1.0e-5);
        assert_eq!(pose.velocity[0], speed);
        assert_eq!(pose.velocity[2], 0.0);

        body.apply(&update(1_100, 2, 0), 0, &mut pose);
        let deadline = body.view().delayed_stop_ms;
        assert!(deadline > 1_100);
        let before = pose.position[0];
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            deadline as u64,
        );
        assert!(pose.position[0] > before);
        assert_ne!(pose.velocity[0], 0.0);
        let moved = pose.position[0];
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            deadline as u64 + 1,
        );
        assert!(pose.position[0] > moved);
        assert_eq!(pose.velocity, [0.0, 0.0, 0.0]);
        assert_eq!(body.view().target_velocity, [0.0, 0.0, 0.0]);
        let stopped = pose.position[0];
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            deadline as u64 + 200,
        );
        assert_eq!(pose.position[0], stopped);

        body.apply(&update(2_000, 3, CONTROL_AT_POS), 0, &mut pose);
        body.apply(
            &update(2_030, 4, CONTROL_AT_POS | CONTROL_SIT_ON_GROUND),
            0,
            &mut pose,
        );
        let seated = pose.position;
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            2_100,
        );
        assert_eq!(pose.position, seated);
        assert_eq!(pose.velocity, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_border_crossing_stops_the_body() {
        let mut pose = login_pose();
        pose.position = [255.6, 128.0, 25.0];
        let mut body = Body::new(&pose, serials());
        body.physics_velocity = [2.4576, 0.0, 0.0];
        body.motion.target_velocity = [2.4576, 0.0, 0.0];
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_000,
        );
        assert!(pose.position[0] < 256.0);
        assert_eq!(pose.velocity, [0.0, 0.0, 0.0]);
        assert_eq!(body.view().target_velocity, [0.0, 0.0, 0.0]);
        assert_eq!(body.physics_velocity, [0.0, 0.0, 0.0]);
        let stopped = pose.position;
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_200,
        );
        assert_eq!(pose.position[0], stopped[0]);
        assert_eq!(pose.velocity, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn flying_into_the_ground_zeros_the_command() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        let down = CONTROL_FLY | CONTROL_AT_POS | CONTROL_UP_NEG;
        body.apply(&update(1_000, 1, down), 0, &mut pose);
        assert!(body.view().target_velocity[0] != 0.0);
        assert!(body.view().target_velocity[2] < 0.0);

        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_100,
        );
        // Drop onto the ground so this step is colliding. The next command
        // is still flying, and a downward result zeros the whole command.
        pose.position[2] = 23.0;
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_150,
        );
        assert!(body.colliding);
        body.apply(&update(1_200, 2, down), 0, &mut pose);
        assert_eq!(body.view().target_velocity, [0.0, 0.0, 0.0]);
        assert_eq!(body.physics_velocity, [0.0, 0.0, 0.0]);
    }

    /// One frame on flat ground 21, then the heartbeat's end.
    fn frame_at(body: &mut Body, pose: &mut Presence, now_ms: u64) {
        body.step_physics(pose, 21.0, 256.0, 256.0, crate::frame::FRAME_TIME, now_ms);
        body.heartbeat(now_ms);
    }

    fn movement(body: &Body) -> crate::animation::Movement {
        body.animator().current()
    }

    #[test]
    fn walk_and_run_start_on_the_packet_once_the_actor_is_on_the_ground() {
        use crate::animation::Movement;
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        // A new actor has not collided: the packet leaves the state alone.
        body.apply(&update(1_000, 1, CONTROL_AT_POS), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Stand);
        // The step lands it; the second heartbeat walks it.
        frame_at(&mut body, &mut pose, 1_090);
        assert_eq!(movement(&body), Movement::Stand);
        frame_at(&mut body, &mut pose, 1_180);
        assert_eq!(movement(&body), Movement::Walk);

        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.set_always_run(true);
        frame_at(&mut body, &mut pose, 1_000);
        body.apply(&update(1_050, 1, CONTROL_AT_POS), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Run);
        // The release waits for the heartbeat on the surface.
        body.apply(&update(1_100, 2, 0), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Run);
        assert!(body.view().delayed_stop_ms > 0);
        frame_at(&mut body, &mut pose, 1_180);
        assert_eq!(movement(&body), Movement::Stand);
    }

    #[test]
    fn holding_down_onto_the_ground_lands_and_stops_flying() {
        use crate::animation::{MOTION_LANDING, MOTION_ON_SURFACE, Movement};
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        // Fly with no direction takes the delayed path; the heartbeat hovers.
        body.apply(&update(1_000, 1, CONTROL_FLY), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Stand);
        frame_at(&mut body, &mut pose, 1_000);
        frame_at(&mut body, &mut pose, 1_000);
        assert_eq!(movement(&body), Movement::Hover);
        let down = CONTROL_FLY | CONTROL_UP_NEG;
        body.apply(&update(1_010, 2, down), 0, &mut pose);
        assert_eq!(movement(&body), Movement::HoverDown);
        assert!(body.view().target_velocity[2] < 0.0);
        // Down at four times the walk speed until the stand-in snaps to the ground.
        let mut now = 1_010;
        while !body.colliding {
            now += 91;
            body.step_physics(&mut pose, 21.0, 256.0, 256.0, crate::frame::FRAME_TIME, now);
            assert!(now < 2_000, "the flight did not reach the ground");
        }
        assert!(body.flying());
        body.apply(&update(now + 10, 3, down), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Land);
        assert_eq!(body.animator().state(), MOTION_LANDING);
        assert!(!body.flying(), "the animator lands the actor");
        assert_eq!(body.view().target_velocity, [0.0, 0.0, 0.0]);
        // The land holds no time: the next update stands.
        body.apply(&update(now + 20, 4, 0), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Stand);
        assert_eq!(body.animator().state(), MOTION_ON_SURFACE);
    }

    #[test]
    fn a_flight_released_in_the_air_lands_on_the_heartbeat() {
        use crate::animation::Movement;
        let mut pose = login_pose();
        pose.position[2] = 40.0;
        let mut body = Body::new(&pose, serials());
        body.apply(
            &update(1_000, 1, CONTROL_FLY | CONTROL_AT_POS),
            0,
            &mut pose,
        );
        assert_eq!(movement(&body), Movement::Fly);
        frame_at(&mut body, &mut pose, 1_090);
        assert!(!body.colliding);
        // Fly off: the step snaps to the ground.
        body.apply(&update(1_100, 2, 0), 0, &mut pose);
        assert!(!body.flying());
        frame_at(&mut body, &mut pose, 1_180);
        assert!(body.colliding);
        assert_eq!(movement(&body), Movement::Land);
        frame_at(&mut body, &mut pose, 1_270);
        assert_eq!(movement(&body), Movement::Land);
        frame_at(&mut body, &mut pose, 1_360);
        assert_eq!(movement(&body), Movement::Stand);
    }

    #[test]
    fn a_release_off_the_surface_stops_at_once() {
        use crate::animation::{MOTION_PREJUMPING, Movement};
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        frame_at(&mut body, &mut pose, 1_000);
        body.apply(
            &update(1_050, 1, CONTROL_UP_POS | CONTROL_AT_POS),
            0,
            &mut pose,
        );
        assert_eq!(movement(&body), Movement::PreJump);
        assert_eq!(body.animator().state(), MOTION_PREJUMPING);
        // No jump impulse on the stand-in: an up on the ground adds no Z.
        assert_eq!(body.view().target_velocity[2], 0.0);
        body.apply(&update(1_100, 2, 0), 0, &mut pose);
        assert_eq!(body.view().target_velocity, [0.0, 0.0, 0.0]);
        assert_eq!(body.view().delayed_stop_ms, -1);
        // 450 ms after the prejump the jump starts, and 1575 ms after it lands.
        frame_at(&mut body, &mut pose, 1_499);
        frame_at(&mut body, &mut pose, 1_499);
        assert_eq!(movement(&body), Movement::PreJump);
        frame_at(&mut body, &mut pose, 1_500);
        frame_at(&mut body, &mut pose, 1_500);
        assert_eq!(movement(&body), Movement::Jump);
        frame_at(&mut body, &mut pose, 2_626);
        frame_at(&mut body, &mut pose, 2_626);
        assert_eq!(movement(&body), Movement::Land);
        frame_at(&mut body, &mut pose, 2_700);
        frame_at(&mut body, &mut pose, 2_700);
        assert_eq!(movement(&body), Movement::Stand);
    }

    #[test]
    fn sitting_on_the_ground_and_standing_set_the_animation() {
        use crate::animation::{Movement, STAND, default_animation};
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        frame_at(&mut body, &mut pose, 1_000);
        body.apply(&update(1_050, 1, CONTROL_SIT_ON_GROUND), 0, &mut pose);
        assert_eq!(movement(&body), Movement::SitGround);
        assert_eq!(
            body.animator().animations().default_animation().animation,
            default_animation("SIT_GROUND_CONSTRAINED").unwrap()
        );
        // The heartbeat skips a ground sitter.
        frame_at(&mut body, &mut pose, 1_100);
        frame_at(&mut body, &mut pose, 1_200);
        assert_eq!(movement(&body), Movement::SitGround);
        body.apply(&update(1_250, 2, CONTROL_STAND_UP), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Stand);
        assert_eq!(
            body.animator().animations().default_animation().animation,
            STAND
        );
        // The new actor has not collided yet.
        assert!(!body.colliding);
    }

    /// A body on the ground that a returning `UpdateAgent` left falling.
    fn falling_on_the_ground() -> (Body, Presence) {
        use crate::animation::{AnimationTransfer, MOTION_FALLING};
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        frame_at(&mut body, &mut pose, 1_000);
        assert!(body.colliding);
        body.apply_return(
            &ReturnData {
                velocity: [0.0, 0.0, 0.0],
                far: 128.0,
                body_rotation: [0.0, 0.0, 0.0, 1.0],
                head_rotation: [0.0, 0.0, 0.0, 1.0],
                control_flags: 0,
                always_run: false,
                animations: AnimationTransfer {
                    motion_state: MOTION_FALLING,
                    ..AnimationTransfer::default()
                },
            },
            &mut pose,
        );
        assert_eq!(body.animator().state(), MOTION_FALLING);
        (body, pose)
    }

    /// A finish-anim packet with nothing else changed still runs the
    /// animator (`HandleAgentUpdate`'s `AGENT_CONTROL_FINISH_ANIM` branch),
    /// which skips the landing hold. A held movement flag would take the
    /// `AddNewMovement` path instead, so the packet holds only the flag.
    #[test]
    fn a_finish_anim_packet_runs_the_animator_and_ends_the_landing() {
        use crate::animation::Movement;
        let (mut body, mut pose) = falling_on_the_ground();
        frame_at(&mut body, &mut pose, 1_090);
        // The landing holds for 600 ms.
        assert_eq!(movement(&body), Movement::Land);
        body.apply(&update(1_100, 1, CONTROL_FINISH_ANIM), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Stand);
    }

    /// A stop with no direction while falling brakes on Z.
    #[test]
    fn a_stop_while_falling_brakes_the_fall() {
        let (mut body, mut pose) = falling_on_the_ground();
        body.apply(&update(1_050, 1, CONTROL_STOP), 0, &mut pose);
        assert_eq!(body.view().target_velocity[2], -9999.0);
    }

    /// Only a colliding actor drops a downward command on the ground.
    #[test]
    fn the_downward_clamps_apply_only_on_the_ground() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        // A new actor has not collided yet: down enters the command.
        body.apply(&update(1_000, 1, CONTROL_UP_NEG), 0, &mut pose);
        assert!(body.view().target_velocity[2] < 0.0);

        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        frame_at(&mut body, &mut pose, 1_000);
        assert!(body.colliding);
        body.apply(
            &update(1_050, 1, CONTROL_UP_NEG | CONTROL_AT_POS),
            0,
            &mut pose,
        );
        assert_eq!(body.view().target_velocity[2], 0.0);
        assert!(body.view().target_velocity[0] > 0.0);
    }

    /// The delayed stop is `AddNewMovement(Vector3.Zero, 0)`, which ends in
    /// the animator: the frame that stops the body also stands it, before
    /// any heartbeat.
    #[test]
    fn the_delayed_stop_runs_the_animator() {
        use crate::animation::Movement;
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        frame_at(&mut body, &mut pose, 1_000);
        body.apply(&update(1_050, 1, CONTROL_AT_POS), 0, &mut pose);
        assert_eq!(movement(&body), Movement::Walk);
        body.apply(&update(1_100, 2, 0), 0, &mut pose);
        let deadline = body.view().delayed_stop_ms;
        assert_eq!(deadline, 1_350);
        // Steps alone, with no heartbeat: the walk stays until the deadline.
        let step = |body: &mut Body, pose: &mut Presence, now_ms: u64| {
            body.step_physics(pose, 21.0, 256.0, 256.0, crate::frame::FRAME_TIME, now_ms);
        };
        step(&mut body, &mut pose, 1_350);
        assert_eq!(movement(&body), Movement::Walk);
        step(&mut body, &mut pose, 1_351);
        assert_eq!(body.view().target_velocity, [0.0, 0.0, 0.0]);
        assert_eq!(movement(&body), Movement::Stand);
    }

    /// A local teleport stands a ground sitter up first, as
    /// `TeleportWithMomentum`'s `StandUp(false)` does.
    #[test]
    fn standing_up_from_a_ground_sit_clears_the_sit() {
        use crate::animation::{Movement, STAND};
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        frame_at(&mut body, &mut pose, 1_000);
        body.apply(&update(1_050, 1, CONTROL_SIT_ON_GROUND), 0, &mut pose);
        assert!(body.is_sitting());
        body.stand_up();
        assert!(!body.is_sitting());
        assert!(!body.seated);
        assert_eq!(movement(&body), Movement::Stand);
        assert_eq!(
            body.animator().animations().default_animation().animation,
            STAND
        );
        assert!(!body.colliding && !body.flying());
    }

    #[test]
    fn the_region_fly_slow_setting_reaches_the_animator() {
        use crate::animation::Movement;
        let mut pose = login_pose();
        pose.position[2] = 40.0;
        let mut body = Body::new(&pose, serials());
        body.set_fly_slow(true);
        body.apply(
            &update(1_000, 1, CONTROL_FLY | CONTROL_AT_POS),
            0,
            &mut pose,
        );
        assert_eq!(movement(&body), Movement::FlySlow);
    }

    #[test]
    fn a_child_is_not_integrated() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.physics_velocity = [2.0, 0.0, 0.0];
        body.set_child(true);
        let stayed = pose.position;
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_000,
        );
        assert_eq!(pose.position, stayed);
        assert_eq!(body.physics_velocity, [2.0, 0.0, 0.0]);
    }

    /// The seat takes the presence out of the tick, as `HandleAgentSit`'s
    /// `RemoveFromPhysicalScene` (3817) does in the pin: the same skip
    /// `a_child_is_not_integrated` reads for a child, and the one
    /// [`Body::set_sit`] writes `seated` for. Without that flag an object
    /// sitter would be integrated and moved off the seat it was placed on.
    /// `Body::stand_up` gives it back an actor, so the tick runs again.
    #[test]
    fn a_seat_is_not_integrated() {
        let mut pose = login_pose();
        let mut body = Body::new(&pose, serials());
        body.physics_velocity = [2.0, 0.0, 0.0];
        body.set_sit(SitSeat {
            part: Uuid::from_u128(629),
            group_local_id: 117,
            offset: [0.0, 0.0, 0.0],
        });
        assert!(body.is_sitting());
        assert!(body.sitting_on().is_some());
        let stayed = pose.position;
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_000,
        );
        assert_eq!(
            pose.position, stayed,
            "3817: the tick skips a seated presence"
        );
        assert_eq!(body.physics_velocity, [2.0, 0.0, 0.0]);

        // The seat reaches the animator too: `animator_inputs` sets
        // `sitting_on_object` from it, and `determine`'s branch answers before
        // the actor, so the movement stays `Sit`. A body whose seat did not
        // reach the inputs would stand here, which is the fresh animator's own
        // default. `animation.rs`'s `a_seat_holds_sit_against_every_control_flag`
        // drives the branch itself; this proves the body feeds it.
        body.animate(1_100);
        assert_eq!(
            body.animator().current(),
            crate::animation::Movement::Sit,
            "the seat holds the movement"
        );

        body.stand_up();
        assert!(!body.is_sitting() && !body.seated);
        body.step_physics(
            &mut pose,
            21.0,
            256.0,
            256.0,
            crate::frame::FRAME_TIME,
            1_050,
        );
        assert_ne!(
            pose.position, stayed,
            "3417–3418: a sitter gets a new actor"
        );
    }
}
