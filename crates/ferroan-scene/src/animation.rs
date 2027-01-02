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
// Copyright (c) 2006-2016, openmetaverse.co
// All rights reserved.
//
// - Redistribution and use in source and binary forms, with or without
//   modification, are permitted provided that the following conditions are met:
//
// - Redistributions of source code must retain the above copyright notice, this
//   list of conditions and the following disclaimer.
// - Neither the name of the openmetaverse.co nor the names
//   of its contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/Animation/ScenePresenceAnimator.cs
//   Source/OpenSim.Region.Framework/Scenes/Animation/AnimationSet.cs
//   Source/OpenSim.Region.Framework/Scenes/Animation/DefaultAvatarAnimations.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs (CopyTo, CopyFrom,
//     RegionHeartbeatEnd)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (NextAnimationSequenceNumber, HandleAgentAnimation)
//   KanikaBreed/OpenSim-Tranquillity @ c401bceecd1684832ae8ba86a31b5ee01a4ded7b
// Q476's rows — the scripted add and remove, the full table's script-path
// lookups and `MovementAnimationOverrides` — follow the same files, plus
//   Source/OpenSim.Region.Framework/Scenes/Animation/MovementAnimationOverrides.cs
// at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// Q981's row — the jumping block's two `Jump` calls, which the animator reports
// rather than performs — follows
//   Source/OpenSim.Region.Framework/Scenes/Animation/ScenePresenceAnimator.cs
//     (DetermineMovementAnimation 433-490: the gate at 435, the press at 449
//     and 465, and the animation-only repeat at 482-485; the file is identical
//     at both pins)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs (Jump 6293-6296, at
//     Pin10 and ten lines lower at Pin9 41f18f983bb2bfc82e033fed410d361ba57d5aa4)
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs (AvatarJump
//     370-377, identical at both pins)
// Movement animation ids from
//   OpenMetaverse/Animations.cs
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The avatar's movement animation: `ScenePresenceAnimator` and its
//! `AnimationSet`, on the frame thread ([D6], [D39]).
//!
//! `DetermineMovementAnimation` (lines 260–570) picks one of the movement
//! states from the held controls, the physics actor's flight, contact and
//! vertical speed, and four timers on the scene clock: a fall shows after
//! 800 ms below -3 m/s, a prejump lasts 450 ms, a jump 1050 ms, and a landing
//! holds for 600, 1500 or 3000 ms by fall speed. The walking stand-in
//! ([D38]) supplies contact: a step on the ground collides, a flying step
//! collides only when it snaps to the ground. Its actor never hovers on a PID.
//!
//! A jump is a fact the animator reports and not something it performs (Q981):
//! the jumping block's two `m_scenePresence.Jump(9.4f)` calls — 449 when the
//! press finishes the animation at once, 465 when the pre-jump delay ends —
//! leave the animator as [`Animator::take_jump_press`], because
//! `ScenePresence.Jump` (`ScenePresence.cs` 6293-6296) is
//! `PhysicsActor?.AvatarJump(impulseZ)` and the actor that answers it is the
//! presence's, which under a characters region is the Jolt character
//! [`crate::frame::character`] owns. The third `Movement::Jump` the block
//! returns (482-485) repeats the animation and is not a press.
//!
//! `UpdateMovementAnimations` (576) runs from `AddNewMovement`, from an
//! `AgentUpdate` that only holds finish-anim, and every second region
//! heartbeat for a root that is not sitting (`RegionHeartbeatEnd`,
//! `ScenePresence.cs` lines 1318–1342). A new state sets the default
//! animation with the next sequence number and the agent as its object,
//! which is when C# sends the animation pack ([`Animator::take_pack_due`]);
//! the frame then queues `AvatarAnimation` for every viewer
//! ([`crate::avatars`]). A viewer's `AgentAnimation` starts and stops the
//! other animations ([`Animator::viewer_change`]), and the script paths of
//! the same two runs do it for a script's calls
//! ([`Animator::add_scripted`] and [`Animator::remove_scripted`], Q476).
//! `MovementAnimationOverrides` — the movement-state overrides a script sets
//! on the presence, created beside the animator (`ScenePresence.cs`
//! 1187-1188 at Pin10) — is ported as [`AnimationOverrides`], the presence
//! state the row's three override calls read and write. What is not ported
//! is the pin's reading of the overrides when a movement state changes:
//! `TrySetMovementAnimation` asks them first
//! (`ScenePresenceAnimator.cs` 207 at Pin10), and Ferroan's animator never
//! does — no recording moves a presence under a script's override, and the
//! gap is recorded in docs/found/Q476.md. Nothing puts the presence in
//! transit or sits it on an object, so those branches are not here.
//!
//! The default-animation table here is the full `avataranimations.xml`
//! table, by the names it gives them and the ids libopenmetaverse's
//! `Animations` gives them.
//!
//! [D6]: ../../../docs/DECISIONS.md
//! [D38]: ../../../docs/DECISIONS.md
//! [D39]: ../../../docs/DECISIONS.md

use ferroan_diag::{Kind, REGION_AGENT_ANIMATIONS, REGION_ANIMATION_OVERRIDES, drop_bound};
use uuid::Uuid;

use crate::motion::{
    CONTROL_AT_NEG, CONTROL_AT_POS, CONTROL_FINISH_ANIM, CONTROL_LEFT_NEG, CONTROL_LEFT_POS,
    CONTROL_NUDGE_AT_NEG, CONTROL_NUDGE_AT_POS, CONTROL_NUDGE_LEFT_NEG, CONTROL_NUDGE_LEFT_POS,
    CONTROL_NUDGE_UP_NEG, CONTROL_NUDGE_UP_POS, CONTROL_TURN_LEFT, CONTROL_TURN_RIGHT,
    CONTROL_UP_NEG, CONTROL_UP_POS,
};

/// `motionControlStates.sitted`.
pub const MOTION_SITTED: u8 = 0;
/// `motionControlStates.flying`.
pub const MOTION_FLYING: u8 = 1;
/// `motionControlStates.falling`.
pub const MOTION_FALLING: u8 = 2;
/// `motionControlStates.prejumping`.
pub const MOTION_PREJUMPING: u8 = 3;
/// `motionControlStates.jumping`.
pub const MOTION_JUMPING: u8 = 4;
/// `motionControlStates.landing`.
pub const MOTION_LANDING: u8 = 5;
/// `motionControlStates.onsurface`, where a new animator starts.
pub const MOTION_ON_SURFACE: u8 = 6;

const FALL_DELAY_MS: i64 = 800;
const PREJUMP_DELAY_MS: i64 = 450;
const JUMP_PERIOD_MS: i64 = 1050;
/// `m_scenePresence.Jump(9.4f)` — the one impulse the jumping block's two
/// press sites pass (`ScenePresenceAnimator.cs` 449 and 465 at Pin10).
/// `AvatarJump` stores the latch and ignores it (`JoltCharacter.cs` 370-377),
/// so the number rides to the frame and no further; it is carried rather than
/// dropped because the pin carries it, and because the frame's law takes it as
/// its argument.
const JUMP_IMPULSE: f32 = 9.4;
/// `RegionHeartbeatEnd` updates on every second heartbeat.
const HEARTBEATS_PER_UPDATE: u32 = 2;

const ANY_XY: u32 = CONTROL_AT_POS
    | CONTROL_NUDGE_AT_POS
    | CONTROL_AT_NEG
    | CONTROL_NUDGE_AT_NEG
    | CONTROL_LEFT_POS
    | CONTROL_NUDGE_LEFT_POS
    | CONTROL_LEFT_NEG
    | CONTROL_NUDGE_LEFT_NEG;
const ANY_XYZ: u32 =
    ANY_XY | CONTROL_UP_POS | CONTROL_NUDGE_UP_POS | CONTROL_UP_NEG | CONTROL_NUDGE_UP_NEG;

/// One movement state, by the name `DetermineMovementAnimation` returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Stand,
    Walk,
    Run,
    Crouch,
    CrouchWalk,
    TurnLeft,
    TurnRight,
    Fly,
    FlySlow,
    Hover,
    HoverUp,
    HoverDown,
    Land,
    SoftLand,
    StandUp,
    PreJump,
    Jump,
    FallDown,
    /// Sitting on the ground. The animation is the presence's sit animation.
    SitGround,
    /// Sitting on an object (`ScenePresence.IsSatOnObject`, `ParentID != 0`).
    /// The animation is the presence's sit animation, which `HandleAgentSit`
    /// resets to the part's `SitAnimation` or `"SIT"`
    /// (`ScenePresence.cs` 3932–3936).
    Sit,
}

impl Movement {
    /// The state's name, as C# compares and logs it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Stand => "STAND",
            Self::Walk => "WALK",
            Self::Run => "RUN",
            Self::Crouch => "CROUCH",
            Self::CrouchWalk => "CROUCHWALK",
            Self::TurnLeft => "TURNLEFT",
            Self::TurnRight => "TURNRIGHT",
            Self::Fly => "FLY",
            Self::FlySlow => "FLYSLOW",
            Self::Hover => "HOVER",
            Self::HoverUp => "HOVER_UP",
            Self::HoverDown => "HOVER_DOWN",
            Self::Land => "LAND",
            Self::SoftLand => "SOFT_LAND",
            Self::StandUp => "STANDUP",
            Self::PreJump => "PREJUMP",
            Self::Jump => "JUMP",
            Self::FallDown => "FALLDOWN",
            Self::SitGround => "SITGROUND",
            Self::Sit => "SIT",
        }
    }
}

/// The full `avataranimations.xml` table — every name the pin's
/// `DefaultAvatarAnimations` loads, in name order — with the ids
/// libopenmetaverse's `Animations` gives them (all 135 cross-checked against
/// the dump of that file's fields at the recorded revision; NOTICE.md). The
/// movement states `TrySetDefaultAnimation` reads are a subset.
const DEFAULT_ANIMATIONS: [(&str, Uuid); 135] = [
    (
        "AIM_L_BOW",
        Uuid::from_u128(0x46bb4359_de38_4ed8_6a22_f1f52fe8f506),
    ),
    (
        "AIM_R_BAZOOKA",
        Uuid::from_u128(0xb5b4a67d_0aee_30d2_72cd_77b333e932ef),
    ),
    (
        "AIM_R_HANDGUN",
        Uuid::from_u128(0x3147d815_6338_b932_f011_16b56d9ac18b),
    ),
    (
        "AIM_R_RIFLE",
        Uuid::from_u128(0xea633413_8006_180a_c3ba_96dd1d756720),
    ),
    (
        "ANGRY_FINGERWAG",
        Uuid::from_u128(0xc1bc7f36_3ba0_d844_f93c_93be945d644f),
    ),
    (
        "ANGRY_TANTRUM",
        Uuid::from_u128(0x11000694_3f41_adc2_606b_eee1d66f3724),
    ),
    (
        "AWAY",
        Uuid::from_u128(0xfd037134_85d4_f241_72c6_4f42164fedee),
    ),
    (
        "BACKFLIP",
        Uuid::from_u128(0xc4ca6188_9127_4f31_0158_23c4e2f93304),
    ),
    (
        "BLOWKISS",
        Uuid::from_u128(0xdb84829b_462c_ee83_1e27_9bbee66bd624),
    ),
    (
        "BOW",
        Uuid::from_u128(0x82e99230_c906_1403_4d9c_3889dd98daba),
    ),
    (
        "BRUSH",
        Uuid::from_u128(0x349a3801_54f9_bf2c_3bd0_1ac89772af01),
    ),
    (
        "BUSY",
        Uuid::from_u128(0xefcf670c_2d18_8128_973a_034ebc806b67),
    ),
    (
        "CLAP",
        Uuid::from_u128(0x9b0c1c4e_8ac7_7969_1494_28c874c4f668),
    ),
    (
        "COURTBOW",
        Uuid::from_u128(0x9ba1c942_08be_e43a_fb29_16ad440efc50),
    ),
    (
        "CROUCH",
        Uuid::from_u128(0x201f3fdf_cb1f_dbec_201f_7333e328ae7c),
    ),
    (
        "CROUCHWALK",
        Uuid::from_u128(0x47f5f6fb_22e5_ae44_f871_73aaaf4a6022),
    ),
    (
        "DANCE1",
        Uuid::from_u128(0xb68a3d7c_de9e_fc87_eec8_543d787e5b0d),
    ),
    (
        "DANCE2",
        Uuid::from_u128(0x928cae18_e31d_76fd_9cc9_2f55160ff818),
    ),
    (
        "DANCE3",
        Uuid::from_u128(0x30047778_10ea_1af7_6881_4db7a3a5a114),
    ),
    (
        "DANCE4",
        Uuid::from_u128(0x951469f4_c7b2_c818_9dee_ad7eea8c30b7),
    ),
    (
        "DANCE5",
        Uuid::from_u128(0x4bd69a1d_1114_a0b4_625f_84e0a5237155),
    ),
    (
        "DANCE6",
        Uuid::from_u128(0xcd28b69b_9c95_bb78_3f94_8d605ff1bb12),
    ),
    (
        "DANCE7",
        Uuid::from_u128(0xa54d8ee2_28bb_80a9_7f0c_7afbbe24a5d6),
    ),
    (
        "DANCE8",
        Uuid::from_u128(0xb0dc417c_1f11_af36_2e80_7e7489fa7cdc),
    ),
    (
        "DEAD",
        Uuid::from_u128(0x57abaae6_1d17_7b1b_5f98_6d11a6411276),
    ),
    (
        "DRINK",
        Uuid::from_u128(0x0f86e355_dd31_a61c_fdb0_3a96b9aad05f),
    ),
    (
        "EXPRESS_AFRAID",
        Uuid::from_u128(0x6b61c8e8_4747_0d75_12d7_e49ff207a4ca),
    ),
    (
        "EXPRESS_AFRAID_EMOTE",
        Uuid::from_u128(0xaa2df84d_cf8f_7218_527b_424a52de766e),
    ),
    (
        "EXPRESS_ANGER",
        Uuid::from_u128(0x5747a48e_073e_c331_f6f3_7c2149613d3e),
    ),
    (
        "EXPRESS_ANGER_EMOTE",
        Uuid::from_u128(0x1a03b575_9634_b62a_5767_3a679e81f4de),
    ),
    (
        "EXPRESS_BORED",
        Uuid::from_u128(0xb906c4ba_703b_1940_32a3_0c7f7d791510),
    ),
    (
        "EXPRESS_BORED_EMOTE",
        Uuid::from_u128(0x214aa6c1_ba6a_4578_f27c_ce7688f61d0d),
    ),
    (
        "EXPRESS_CRY",
        Uuid::from_u128(0x92624d3e_1068_f1aa_a5ec_8244585193ed),
    ),
    (
        "EXPRESS_CRY_EMOTE",
        Uuid::from_u128(0xd535471b_85bf_3b4d_a542_93bea4f59d33),
    ),
    (
        "EXPRESS_DISDAIN",
        Uuid::from_u128(0xd4416ff1_09d3_300f_4183_1b68a19b9fc1),
    ),
    (
        "EXPRESS_EMBARRASED",
        Uuid::from_u128(0x514af488_9051_044a_b3fc_d4dbf76377c6),
    ),
    (
        "EXPRESS_EMBARRASSED_EMOTE",
        Uuid::from_u128(0x0b8c8211_d78c_33e8_fa28_c51a9594e424),
    ),
    (
        "EXPRESS_FROWN",
        Uuid::from_u128(0xfee3df48_fa3d_1015_1e26_a205810e3001),
    ),
    (
        "EXPRESS_KISS",
        Uuid::from_u128(0x1e8d90cc_a84e_e135_884c_7c82c8b03a14),
    ),
    (
        "EXPRESS_LAUGH",
        Uuid::from_u128(0x18b3a4b5_b463_bd48_e4b6_71eaac76c515),
    ),
    (
        "EXPRESS_LAUGH_EMOTE",
        Uuid::from_u128(0x62570842_0950_96f8_341c_809e65110823),
    ),
    (
        "EXPRESS_OPEN_MOUTH",
        Uuid::from_u128(0xd63bc1f9_fc81_9625_a0c6_007176d82eb7),
    ),
    (
        "EXPRESS_REPULSED",
        Uuid::from_u128(0x36f81a92_f076_5893_dc4b_7c3795e487cf),
    ),
    (
        "EXPRESS_REPULSED_EMOTE",
        Uuid::from_u128(0xf76cda94_41d4_a229_2872_e0296e58afe1),
    ),
    (
        "EXPRESS_SAD",
        Uuid::from_u128(0x0eb702e2_cc5a_9a88_56a5_661a55c0676a),
    ),
    (
        "EXPRESS_SAD_EMOTE",
        Uuid::from_u128(0xeb6ebfb2_a4b3_a19c_d388_4dd5c03823f7),
    ),
    (
        "EXPRESS_SHRUG",
        Uuid::from_u128(0x70ea714f_3a97_d742_1b01_590a8fcd1db5),
    ),
    (
        "EXPRESS_SHRUG_EMOTE",
        Uuid::from_u128(0xa351b1bc_cc94_aac2_7bea_a7e6ebad15ef),
    ),
    (
        "EXPRESS_SMILE",
        Uuid::from_u128(0xb7c7c833_e3d3_c4e3_9fc0_131237446312),
    ),
    (
        "EXPRESS_SURPRISE",
        Uuid::from_u128(0x313b9881_4302_73c0_c7d0_0e7a36b6c224),
    ),
    (
        "EXPRESS_SURPRISE_EMOTE",
        Uuid::from_u128(0x728646d9_cc79_08b2_32d6_937f0a835c24),
    ),
    (
        "EXPRESS_TONGUE_OUT",
        Uuid::from_u128(0x835965c6_7f2f_bda2_5deb_2478737f91bf),
    ),
    (
        "EXPRESS_TOOTHSMILE",
        Uuid::from_u128(0xb92ec1a5_e7ce_a76b_2b05_bcdb9311417e),
    ),
    (
        "EXPRESS_WINK",
        Uuid::from_u128(0x869ecdad_a44b_671e_3266_56aef2e3ac2e),
    ),
    (
        "EXPRESS_WINK_EMOTE",
        Uuid::from_u128(0xda020525_4d94_59d6_23d7_81fdebf33148),
    ),
    (
        "EXPRESS_WORRY",
        Uuid::from_u128(0x9f496bd2_589a_709f_16cc_69bf7df1d36c),
    ),
    (
        "EXPRESS_WORRY_EMOTE",
        Uuid::from_u128(0x9c05e5c7_6f07_6ca4_ed5a_b230390c3950),
    ),
    (
        "FALLDOWN",
        Uuid::from_u128(0x666307d9_a860_572d_6fd4_c3ab8865c094),
    ),
    (
        "FEMALE_WALK",
        Uuid::from_u128(0xf5fc7433_043d_e819_8298_f519a119b688),
    ),
    (
        "FIST_PUMP",
        Uuid::from_u128(0x7db00ccd_f380_f3ee_439d_61968ec69c8a),
    ),
    (
        "FLY",
        Uuid::from_u128(0xaec4610c_757f_bc4e_c092_c6e9caf18daf),
    ),
    (
        "FLYSLOW",
        Uuid::from_u128(0x2b5a38b2_5e00_3a97_a495_4c826bc443e6),
    ),
    (
        "HELLO",
        Uuid::from_u128(0x9b29cd61_c45b_5689_ded2_91756b8d76a9),
    ),
    (
        "HOLD_L_BOW",
        Uuid::from_u128(0x8b102617_bcba_037b_86c1_b76219f90c88),
    ),
    (
        "HOLD_R_BAZOOKA",
        Uuid::from_u128(0xef62d355_c815_4816_2474_b1acc21094a6),
    ),
    (
        "HOLD_R_HANDGUN",
        Uuid::from_u128(0xefdc1727_8b8a_c800_4077_975fc27ee2f2),
    ),
    (
        "HOLD_R_RIFLE",
        Uuid::from_u128(0x3d94bad0_c55b_7dcc_8763_033c59405d33),
    ),
    (
        "HOLD_THROW_R",
        Uuid::from_u128(0x7570c7b5_1f22_56dd_56ef_a9168241bbb6),
    ),
    (
        "HOVER",
        Uuid::from_u128(0x4ae8016b_31b9_03bb_c401_b1ea941db41d),
    ),
    (
        "HOVER_DOWN",
        Uuid::from_u128(0x20f063ea_8306_2562_0b07_5c853b37b31e),
    ),
    (
        "HOVER_UP",
        Uuid::from_u128(0x62c5de58_cb33_5743_3d07_9e4cd4352864),
    ),
    (
        "IMPATIENT",
        Uuid::from_u128(0x5ea3991f_c293_392e_6860_91dfa01278a3),
    ),
    (
        "JUMP",
        Uuid::from_u128(0x2305bd75_1ca9_b03b_1faa_b176b8a8c49e),
    ),
    (
        "JUMPFORJOY",
        Uuid::from_u128(0x709ea28e_1573_c023_8bf8_520c8bc637fa),
    ),
    (
        "KICK_ROUNDHOUSE_R",
        Uuid::from_u128(0x49aea43b_5ac3_8a44_b595_96100af0beda),
    ),
    (
        "KISSMYBUTT",
        Uuid::from_u128(0x19999406_3a3a_d58c_a2ac_d72e555dcf51),
    ),
    (
        "LAND",
        Uuid::from_u128(0x7a17b059_12b2_41b1_570a_186368b6aa6f),
    ),
    (
        "LAUGH_SHORT",
        Uuid::from_u128(0xca5b3f14_3194_7a2b_c894_aa699b718d1f),
    ),
    (
        "MOTORCYCLE_SIT",
        Uuid::from_u128(0x08464f78_3a8e_2944_cba5_0c94aff3af29),
    ),
    (
        "MUSCLEBEACH",
        Uuid::from_u128(0x315c3a41_a5f3_0ba4_27da_f893f769e69b),
    ),
    (
        "NO_HEAD",
        Uuid::from_u128(0x5a977ed9_7f72_44e9_4c4c_6e913df8ae74),
    ),
    (
        "NO_UNHAPPY",
        Uuid::from_u128(0xd83fa0e5_97ed_7eb2_e798_7bd006215cb4),
    ),
    (
        "NYANYA",
        Uuid::from_u128(0xf061723d_0a18_754f_66ee_29a44795a32f),
    ),
    (
        "PEACE",
        Uuid::from_u128(0xb312b10e_65ab_a0a4_8b3c_1326ea8e3ed9),
    ),
    (
        "POINT_ME",
        Uuid::from_u128(0x17c024cc_eef2_f6a0_3527_9869876d7752),
    ),
    (
        "POINT_YOU",
        Uuid::from_u128(0xec952cca_61ef_aa3b_2789_4d1344f016de),
    ),
    (
        "PREJUMP",
        Uuid::from_u128(0x7a4e87fe_de39_6fcb_6223_024b00893244),
    ),
    (
        "PUNCH_L",
        Uuid::from_u128(0xf3300ad9_3462_1d07_2044_0fef80062da0),
    ),
    (
        "PUNCH_ONETWO",
        Uuid::from_u128(0xeefc79be_daae_a239_8c04_890f5d23654a),
    ),
    (
        "PUNCH_R",
        Uuid::from_u128(0xc8e42d32_7310_6906_c903_cab5d4a34656),
    ),
    (
        "RPS_COUNTDOWN",
        Uuid::from_u128(0x35db4f7e_28c2_6679_cea9_3ee108f7fc7f),
    ),
    (
        "RPS_PAPER",
        Uuid::from_u128(0x0836b67f_7f7b_f37b_c00a_460dc1521f5a),
    ),
    (
        "RPS_ROCK",
        Uuid::from_u128(0x42dd95d5_0bc6_6392_f650_777304946c0f),
    ),
    (
        "RPS_SCISSORS",
        Uuid::from_u128(0x16803a9f_5140_e042_4d7b_d28ba247c325),
    ),
    (
        "RUN",
        Uuid::from_u128(0x05ddbff8_aaa9_92a1_2b74_8fe77a29b445),
    ),
    (
        "SALUTE",
        Uuid::from_u128(0xcd7668a6_7011_d7e2_ead8_fc69eff1a104),
    ),
    (
        "SHOOT_L_BOW",
        Uuid::from_u128(0xe04d450d_fdb5_0432_fd68_818aaf5935f8),
    ),
    (
        "SHOUT",
        Uuid::from_u128(0x6bd01860_4ebd_127a_bb3d_d1427e8e0c42),
    ),
    // `SIT` is the sit animation once a presence can sit on an object.
    (
        "SIT",
        Uuid::from_u128(0x1a5fe8ac_a804_8a5d_7cbd_56bd83184568),
    ),
    (
        "SIT_FEMALE",
        Uuid::from_u128(0xb1709c8d_ecd3_54a1_4f28_d55ac0840782),
    ),
    (
        "SIT_GENERIC",
        Uuid::from_u128(0x245f3c54_f1c0_bf2e_811f_46d8eeb386e7),
    ),
    (
        "SIT_GROUND",
        Uuid::from_u128(0x1c7600d6_661f_b87b_efe2_d7421eb93c86),
    ),
    (
        "SIT_GROUND_CONSTRAINED",
        Uuid::from_u128(0x1a2bd58e_87ff_0df8_0b4c_53e047b0bb6e),
    ),
    (
        "SIT_TO_STAND",
        Uuid::from_u128(0xa8dee56f_2eae_9e7a_05a2_6fb92b97e21e),
    ),
    (
        "SLEEP",
        Uuid::from_u128(0xf2bed5f9_9d44_39af_b0cd_257b2a17fe40),
    ),
    (
        "SMOKE_IDLE",
        Uuid::from_u128(0xd2f2ee58_8ad1_06c9_d8d3_3827ba31567a),
    ),
    (
        "SMOKE_INHALE",
        Uuid::from_u128(0x6802d553_49da_0778_9f85_1599a2266526),
    ),
    (
        "SMOKE_THROW_DOWN",
        Uuid::from_u128(0x0a9fb970_8b44_9114_d3a9_bf69cfe804d6),
    ),
    (
        "SNAPSHOT",
        Uuid::from_u128(0xeae8905b_271a_99e2_4c0e_31106afd100c),
    ),
    (
        "SOFT_LAND",
        Uuid::from_u128(0xf4f00d6e_b9fe_9292_f4cb_0ae06ea58d57),
    ),
    ("STAND", STAND),
    (
        "STANDUP",
        Uuid::from_u128(0x3da1d753_028a_5446_24f3_9c9b856d9422),
    ),
    (
        "STAND_1",
        Uuid::from_u128(0x15468e00_3400_bb66_cecc_646d7c14458e),
    ),
    (
        "STAND_2",
        Uuid::from_u128(0x370f3a20_6ca6_9971_848c_9a01bc42ae3c),
    ),
    (
        "STAND_3",
        Uuid::from_u128(0x42b46214_4b44_79ae_deb8_0df61424ff4b),
    ),
    (
        "STAND_4",
        Uuid::from_u128(0xf22fed8b_a5ed_2c93_64d5_bdd8b93c889f),
    ),
    (
        "STRETCH",
        Uuid::from_u128(0x80700431_74ec_a008_14f8_77575e73693f),
    ),
    (
        "STRIDE",
        Uuid::from_u128(0x1cb562b0_ba21_2202_efb3_30f82cdf9595),
    ),
    (
        "SURF",
        Uuid::from_u128(0x41426836_7437_7e89_025d_0aa4d10f1d69),
    ),
    (
        "SWORD_STRIKE_R",
        Uuid::from_u128(0x85428680_6bf9_3e64_b489_6f81087c24bd),
    ),
    (
        "TALK",
        Uuid::from_u128(0x5c682a95_6da4_a463_0bf6_0f5b7be129d1),
    ),
    (
        "THROW_R",
        Uuid::from_u128(0xaa134404_7dac_7aca_2cba_435f9db875ca),
    ),
    (
        "TRYON_SHIRT",
        Uuid::from_u128(0x83ff59fe_2346_f236_9009_4e3608af64c1),
    ),
    (
        "TURNBACK_180",
        Uuid::from_u128(0x6883a61a_b27b_5914_a61e_dda118a9ee2c),
    ),
    (
        "TURNLEFT",
        Uuid::from_u128(0x56e0ba0d_4a9f_7f27_6117_32f2ebbf6135),
    ),
    (
        "TURNRIGHT",
        Uuid::from_u128(0x2d6daa51_3192_6794_8e2e_a15f8338ec30),
    ),
    (
        "TURN_180",
        Uuid::from_u128(0x038fcec9_5ebd_8a8e_0e2e_6e71a0a1ac53),
    ),
    (
        "TYPE",
        Uuid::from_u128(0xc541c47f_e0c0_058b_ad1a_d6ae3a4584d9),
    ),
    (
        "WALK",
        Uuid::from_u128(0x6ed24bd8_91aa_4b12_ccc7_c97c857ab4e0),
    ),
    (
        "WHISPER",
        Uuid::from_u128(0x7693f268_06c7_ea71_fa21_2b30d6533f8f),
    ),
    (
        "WHISTLE",
        Uuid::from_u128(0xb1ed7982_c68e_a982_7561_52a88a5298c0),
    ),
    (
        "WINK_HOLLYWOOD",
        Uuid::from_u128(0xc0c4030f_c02b_49de_24ba_2331f43fe41c),
    ),
    (
        "YES_HAPPY",
        Uuid::from_u128(0xb8c8b2a3_9008_1771_3bfc_90924955ab2d),
    ),
    (
        "YES_HEAD",
        Uuid::from_u128(0x15dd911d_be82_2856_26db_27659b142875),
    ),
    (
        "YOGA_FLOAT",
        Uuid::from_u128(0x42ecd00b_9947_a97c_400a_bbc9174c7aeb),
    ),
];

/// Animations a set holds besides the default. `AvatarAnimation` counts its
/// blocks in a byte, so the default and these fit one packet. C# has no cap.
pub const MAX_OTHER_ANIMATIONS: usize = 254;

/// `STAND`, the default a new animation set holds.
pub const STAND: Uuid = Uuid::from_u128(0x2408fe9e_df1d_1d7d_f4ff_1384fa7b350f);

/// `DefaultAvatarAnimations.AnimsUUIDbyName` for the movement states. The
/// lookup is case-sensitive, as `TrySetDefaultAnimation`'s is. The script
/// path's lookup is [`get_default_animation`].
pub fn default_animation(name: &str) -> Option<Uuid> {
    DEFAULT_ANIMATIONS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, id)| *id)
}

/// `DefaultAvatarAnimations.GetDefaultAnimation` (Q476, P4.G9.2): the
/// script path's lookup — the name upper-cased against the table first, as
/// the pin compares `name.ToUpper()` (`DefaultAvatarAnimations.cs` at Pin10),
/// then the id the text parses to when the table holds that id, and nothing
/// otherwise. `AnimationToStart`, `AnimationToStop` and
/// `llSetAnimationOverride` resolve names through it (`LSLSystemAPI.cs`
/// 4701, 4715 and 4829 at Pin10), so a script may name a built-in animation
/// by its UUID text and the pin plays it; a UUID the table does not hold
/// resolves to nothing and the caller's not-found branch answers it. The
/// parse is the pin's own grammar, [`crate::descendents::try_parse_uuid`].
pub fn get_default_animation(name: &str) -> Option<Uuid> {
    let upper = name.to_uppercase();
    if let Some(id) = DEFAULT_ANIMATIONS
        .iter()
        .find(|(known, _)| *known == upper.as_str())
        .map(|(_, id)| *id)
    {
        return Some(id);
    }
    let id = crate::descendents::try_parse_uuid(name)?;
    animation_name(id).is_some().then_some(id)
}

/// `DefaultAvatarAnimations.AnimsNamesbyUUID`: the table's name for an id it
/// holds, `None` for one it does not. The pin's `GetDefaultAnimationName`
/// answers the UUID's own text when the table does not know the id
/// (`DefaultAvatarAnimations.cs` at Pin10), and `llGetAnimationOverride`
/// reads through that rule (`LSLSystemAPI.cs` 4800-4805 at Pin10).
pub fn animation_name(animation: Uuid) -> Option<&'static str> {
    DEFAULT_ANIMATIONS
        .iter()
        .find(|(_, id)| *id == animation)
        .map(|(name, _)| *name)
}

/// `OpenSim.Framework.Animation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anim {
    pub animation: Uuid,
    pub sequence: i32,
    pub object_id: Uuid,
}

impl Anim {
    const STANDING: Self = Self {
        animation: STAND,
        sequence: 1,
        object_id: Uuid::nil(),
    };
}

/// The animator fields `AgentData` carries (`CopyTo`, `CopyFrom`). An
/// outgoing set always has both defaults. An incoming one has what the
/// sender put; a motion state of 0 leaves the animator's. The default is
/// an `AgentData` with none of these fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnimationTransfer {
    pub animations: Vec<Anim>,
    pub default_animation: Option<Anim>,
    pub animation_state: Option<Anim>,
    pub motion_state: u8,
}

/// `AnimationSet`: the default (movement) animation, the implicit default
/// `CopyTo` sends as `animation_state`, and the other playing animations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimationSet {
    default: Anim,
    implicit: Anim,
    others: Vec<Anim>,
}

impl Default for AnimationSet {
    fn default() -> Self {
        Self {
            default: Anim::STANDING,
            implicit: Anim::STANDING,
            others: Vec::new(),
        }
    }
}

impl AnimationSet {
    pub fn default_animation(&self) -> Anim {
        self.default
    }

    pub fn implicit_default(&self) -> Anim {
        self.implicit
    }

    /// The animations besides the default, in the order they were added.
    pub fn others(&self) -> &[Anim] {
        &self.others
    }

    /// `HasAnimation`: the default or any other.
    pub fn has(&self, animation: Uuid) -> bool {
        self.default.animation == animation
            || self.others.iter().any(|anim| anim.animation == animation)
    }

    /// `Add`: false when the set already plays it, or (Ferroan's bound)
    /// already holds [`MAX_OTHER_ANIMATIONS`] others.
    pub fn add(&mut self, animation: Uuid, sequence: i32, object_id: Uuid) -> bool {
        if self.has(animation) {
            return false;
        }
        if self.others.len() >= MAX_OTHER_ANIMATIONS {
            drop_bound(
                REGION_AGENT_ANIMATIONS,
                Kind::Hard,
                MAX_OTHER_ANIMATIONS as u64,
                self.others.len() as u64 + 1,
                "animation-add",
            );
            return false;
        }
        self.others.push(Anim {
            animation,
            sequence,
            object_id,
        });
        true
    }

    /// `Remove`. Removing the default resets it to `STAND`, or with
    /// `allow_no_default` leaves no default (nil, sequence 1), and answers
    /// false either way. Removing another answers true.
    pub fn remove(&mut self, animation: Uuid, allow_no_default: bool) -> bool {
        if self.default.animation == animation {
            if allow_no_default {
                self.default = Anim {
                    animation: Uuid::nil(),
                    sequence: 1,
                    object_id: Uuid::nil(),
                };
            } else {
                self.reset_default();
            }
            return false;
        }
        match self
            .others
            .iter()
            .position(|anim| anim.animation == animation)
        {
            Some(index) => {
                self.others.remove(index);
                true
            }
            None => false,
        }
    }

    /// `Clear`: `STAND` sequence 1 and nothing else. `ResetDefaultAnimation`
    /// keeps the default when it is already `STAND`, sequence and all.
    pub fn clear(&mut self) {
        self.reset_default();
        self.others.clear();
    }

    fn reset_default(&mut self) {
        self.try_set_default("STAND", 1, Uuid::nil());
    }

    /// `SetDefaultAnimation`: a different id replaces the default and the
    /// implicit default; the same id keeps both. Always true.
    pub fn set_default(&mut self, animation: Uuid, sequence: i32, object_id: Uuid) -> bool {
        if self.default.animation != animation {
            self.default = Anim {
                animation,
                sequence,
                object_id,
            };
            self.implicit = self.default;
        }
        true
    }

    /// `SetImplicitDefaultAnimation`, from `CopyFrom` only.
    pub fn set_implicit_default(&mut self, animation: Uuid, sequence: i32, object_id: Uuid) {
        self.implicit = Anim {
            animation,
            sequence,
            object_id,
        };
    }

    /// `TrySetDefaultAnimation`: false for a name the table does not know.
    pub fn try_set_default(&mut self, name: &str, sequence: i32, object_id: Uuid) -> bool {
        match default_animation(name) {
            Some(animation) => self.set_default(animation, sequence, object_id),
            None => false,
        }
    }

    /// `GetArrays`: the default first unless it is nil, then the others.
    pub fn arrays(&self) -> Vec<Anim> {
        let mut out = Vec::with_capacity(self.others.len() + 1);
        if !self.default.animation.is_nil() {
            out.push(self.default);
        }
        out.extend_from_slice(&self.others);
        out
    }

    /// `FromArray`: appends, and answers the highest sequence (0 for none).
    /// Past [`MAX_OTHER_ANIMATIONS`] the rest are dropped, with a readout.
    fn append(&mut self, anims: &[Anim]) -> i32 {
        let room = MAX_OTHER_ANIMATIONS.saturating_sub(self.others.len());
        if anims.len() > room {
            drop_bound(
                REGION_AGENT_ANIMATIONS,
                Kind::Hard,
                MAX_OTHER_ANIMATIONS as u64,
                (self.others.len() + anims.len()) as u64,
                "agent-data",
            );
        }
        let mut highest = 0;
        for anim in anims.iter().take(room) {
            self.others.push(*anim);
            highest = highest.max(anim.sequence);
        }
        highest
    }
}

/// Override entries one presence keeps (Q476). `MovementAnimationOverrides`'
/// dictionary is uncapped at the pin, and a script may set an override per
/// call; Ferroan keeps this many entries per presence and refuses a set past
/// the count with a readout (`region.animation-overrides`). Each state string
/// is a script's own text, bounded by the scene argument's chunk cap before
/// it gets here.
pub const MAX_ANIMATION_OVERRIDES: usize = 64;

/// `MovementAnimationOverrides` (Q476, P4.G9.2): the movement-state
/// overrides a script sets on the presence — `ScenePresence.Overrides`,
/// created beside the animator (`ScenePresence.cs` 1187-1188 at Pin10) — as
/// Ferroan's bounded copy, kept on the frame's presence state. The
/// pin's lock guards its dictionary across threads; the frame owns this state
/// on its own thread (D39) and needs no lock. `TryGetOverriddenAnimation` is
/// not ported: its one reader is `TrySetMovementAnimation`
/// (`ScenePresenceAnimator.cs` 207 at Pin10), and Ferroan's animator does not
/// read the overrides (the module's notes record the gap). `CopyAOPairsFrom`
/// is not ported either: its readers are the teleport riders
/// (`ScenePresence.CopyFrom`, 5407 at Pin10), and no Ferroan path copies
/// overrides between presences yet — docs/found/Q476.md names the gap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnimationOverrides {
    entries: Vec<(String, Uuid)>,
}

impl AnimationOverrides {
    /// `SetOverride`: the zero id clears — every entry for the `"ALL"` state,
    /// that one state otherwise — and a non-zero id replaces the state's
    /// entry or adds it. A set past [`MAX_ANIMATION_OVERRIDES`] entries is
    /// refused with a readout and stores nothing; a replacement of a state
    /// already held is never refused.
    pub fn set_override(&mut self, state: &str, animation: Uuid) {
        if animation.is_nil() {
            if state == "ALL" {
                self.entries.clear();
            } else {
                self.entries.retain(|(known, _)| known != state);
            }
            return;
        }
        match self.entries.iter().position(|(known, _)| known == state) {
            Some(index) => self.entries[index].1 = animation,
            None => {
                if self.entries.len() >= MAX_ANIMATION_OVERRIDES {
                    drop_bound(
                        REGION_ANIMATION_OVERRIDES,
                        Kind::Hard,
                        MAX_ANIMATION_OVERRIDES as u64,
                        self.entries.len() as u64 + 1,
                        "animation-override",
                    );
                    return;
                }
                self.entries.push((state.to_owned(), animation));
            }
        }
    }

    /// `GetOverriddenAnimation`: the state's entry, or the zero id for one
    /// the map does not hold.
    pub fn get_override(&self, state: &str) -> Uuid {
        self.entries
            .iter()
            .find(|(known, _)| known == state)
            .map_or(Uuid::nil(), |(_, animation)| *animation)
    }

    /// `CloneAOPairs`, sorted by state name: the order the recording's `ovr`
    /// lines and the replay's readback compare. The pin answers its
    /// dictionary's own enumeration, which the recorder sorts the same way.
    pub fn sorted_pairs(&self) -> Vec<(String, Uuid)> {
        let mut out = self.entries.clone();
        out.sort_by(|left, right| left.0.cmp(&right.0));
        out
    }
}

/// `LLClientView.NextAnimationSequenceNumber`: a counter from a clock-masked
/// start that skips zero and negatives by starting again.
#[derive(Clone, Copy, Debug)]
struct Sequence(i32);

impl Sequence {
    fn start() -> Self {
        Self(clock_bits() & 0x5f_ffaf)
    }

    fn next(&mut self) -> i32 {
        self.0 = self.0.wrapping_add(1);
        if self.0 <= 0 {
            self.0 = (clock_bits() & 0xaf_ff5f).wrapping_add(1);
        }
        self.0
    }
}

/// `NPCAvatar.NextAnimationSequenceNumber` (`NPCAvatar.cs` 654–658 at Pin10,
/// Q637): a bot's controlling client answers 1 and its setter does nothing, so
/// every sequence number a bot's presence takes — the movement default and
/// every add alike — carries 1 in the pack and nothing is spent from its
/// counter. [`Animator::next_sequence`] is its only reader; the [`Sequence`]
/// above is `LLClientView`'s counter (456) and every other presence's
/// animations take from it.
const BOT_ANIMATION_SEQUENCE: i32 = 1;

/// `Util.GetTimeStampTicks()` stands in as the clock's sub-second part.
fn clock_bits() -> i32 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos())
        .unwrap_or(0);
    i32::try_from(nanos / 100).unwrap_or(0)
}

/// What the animator reads from the presence and its physics actor.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    /// `SitGround`.
    pub sit_ground: bool,
    /// `IsSatOnObject` (`ParentID != 0`, 1019), the first half of
    /// `DetermineMovementAnimation`'s sit gate (277–283). The gate's second
    /// half, `ParentUUID`, names the same sit; Ferroan's sit state stores the
    /// part's uuid, so one flag answers both. A presence seated on an object
    /// keeps the `SIT` movement animation whatever its control flags say.
    pub sitting_on_object: bool,
    /// `AgentControlFlags`.
    pub control_flags: u32,
    /// `PhysicsActor`; none while sitting on the ground.
    pub actor: Option<Actor>,
    /// `AgentControlStopActive`.
    pub stop_active: bool,
    /// `SetAlwaysRun`.
    pub always_run: bool,
    /// `Scene.m_useFlySlow`, `[Startup] enableflyslow` (false as shipped).
    pub fly_slow: bool,
    /// `Environment.TickCount`, here the scene clock.
    pub now_ms: i64,
}

/// The physics actor's flight, contact and vertical speed.
#[derive(Clone, Copy, Debug)]
pub struct Actor {
    pub flying: bool,
    pub colliding: bool,
    pub velocity_z: f32,
}

/// `ScenePresenceAnimator` for one presence.
#[derive(Clone, Debug)]
pub struct Animator {
    set: AnimationSet,
    current: Movement,
    tick_fall: i64,
    tick_land: i64,
    tick_jump: i64,
    jumping: bool,
    falling: bool,
    last_fall_velocity: f32,
    state: u8,
    /// `ScenePresence.sitAnimation`.
    sit_animation: &'static str,
    /// `m_movementAnimationUpdateCounter`.
    heartbeats: u32,
    sequence: Sequence,
    /// `ScenePresence.ControllingClient`'s kind (Q637): true for an `IsNPC`
    /// presence, whose controlling client is the `NPCAvatar` and answers
    /// [`BOT_ANIMATION_SEQUENCE`] at every site that takes a sequence number
    /// instead of spending the counter above.
    bot_client: bool,
    /// The object id of a default the animator sets: the agent.
    owner: Uuid,
    /// C# would have sent the animation pack since the last take.
    pack_due: bool,
    /// The `Jump(9.4f)` the jumping block reported since the last take, with
    /// the impulse it passed, and [`Self::take_jump_press`]'s. A fact the
    /// animator reports and a later door collects, the way [`Self::pack_due`]
    /// is; `determine` writes it and nothing reads it but the take.
    jump_press: Option<f32>,
}

impl Animator {
    pub fn new(owner: Uuid) -> Self {
        Self {
            set: AnimationSet::default(),
            current: Movement::Stand,
            tick_fall: 0,
            tick_land: 0,
            tick_jump: 0,
            jumping: false,
            falling: false,
            last_fall_velocity: 0.0,
            state: MOTION_ON_SURFACE,
            sit_animation: "SIT",
            heartbeats: 0,
            sequence: Sequence::start(),
            bot_client: false,
            owner,
            pack_due: false,
            jump_press: None,
        }
    }

    pub fn set_owner(&mut self, owner: Uuid) {
        self.owner = owner;
    }

    /// `ScenePresence.ControllingClient`'s kind, which the presence's own kind
    /// decides (Q637): an `IsNPC` presence's client is the `NPCAvatar`
    /// (`NPCAvatar.cs` 654–658 at Pin10), whose `NextAnimationSequenceNumber`
    /// answers 1 and whose setter does nothing, so the animator answers the
    /// constant and spends nothing. Every other presence's client is an
    /// `LLClientView`, whose counter climbs from a clock-masked start. The
    /// frame's presence state is the only writer, and it writes both together,
    /// so the flag and the presence cannot drift.
    pub fn set_bot_client(&mut self, bot: bool) {
        self.bot_client = bot;
    }

    /// `m_scenePresence.ControllingClient.NextAnimationSequenceNumber`, the one
    /// expression the pin's sequence sites read: `ScenePresenceAnimator`'s
    /// `AddAnimation` (92) and `TrySetMovementAnimation` (231) at Pin10, both
    /// over the presence's own client. Which of the two numbers it answers is
    /// therefore a property of the presence and not of the door that reached it
    /// (Q637), and a bot's presence answers [`BOT_ANIMATION_SEQUENCE`] without
    /// spending its counter, as the pin's getter reads a field nothing writes.
    fn next_sequence(&mut self) -> i32 {
        if self.bot_client {
            BOT_ANIMATION_SEQUENCE
        } else {
            self.sequence.next()
        }
    }

    pub fn current(&self) -> Movement {
        self.current
    }

    pub fn state(&self) -> u8 {
        self.state
    }

    pub fn animations(&self) -> &AnimationSet {
        &self.set
    }

    /// Whether an animation pack is owed since the last call, and clears it.
    pub fn take_pack_due(&mut self) -> bool {
        std::mem::take(&mut self.pack_due)
    }

    /// The `Jump(9.4f)` reported since the last call, with its impulse, and
    /// clears it (Q981). The jumping block's two press sites
    /// (`ScenePresenceAnimator.cs` 449 and 465 at Pin10) are the only writers,
    /// so the third `Movement::Jump` the block returns at 482-485 — a repeat of
    /// the animation while `jumptime > JUMP_PERIOD`, not a press — reports
    /// nothing, and a key held through the flight reports one press and no
    /// more until the animator lands and starts the block again.
    ///
    /// The frame that collects it is the one that writes the press onto the
    /// presence's character seat, because `ScenePresence.Jump` (`ScenePresence.cs`
    /// 6293-6296) is `PhysicsActor?.AvatarJump(impulseZ)`: a presence with no
    /// actor drops the press, as the pin's null-conditional does. The animator
    /// stamps whether or not a region runs the character leg, so under the stand-in
    /// owner there is no seat to write and the report would sit here until a later
    /// post happened to find one; `frame::character::heartbeat_work` takes it off
    /// every presence there and drops it, which is what the pin's `BasicActor` and
    /// `POSCharacter` do at their empty `AvatarJump`.
    pub fn take_jump_press(&mut self) -> Option<f32> {
        self.jump_press.take()
    }

    /// A reported press dropped without being read (Q981). [`Self::take_jump_press`]
    /// hands the report to the frame that owns the actor; this is the pin's other
    /// half of the round trip. `RemoveFromPhysicalScene` (`ScenePresence.cs`
    /// 1821-1836) nulls `m_physActor` and the scene destroys the
    /// `CharacterVirtual` with it (`JoltScene.cs` 1000-1003), while
    /// `AddToPhysicalScene` (5527-5561) calls `scene.AddAvatar` (5550) for a
    /// fresh one whose `_jumpLatched` (`JoltCharacter.cs` 56) starts false: a
    /// latch the removed actor took is not carried to the new one, so a press the
    /// animator made while that actor was the presence's would be written onto it
    /// at the next post. [`crate::motion::Body::drop_jump_press`] is the
    /// presence's half and names the eight writes that call this;
    /// docs/found/Q981.md has them route by route, and the gate that shuts the
    /// question from the other side is stated with them.
    pub(crate) fn drop_jump_press(&mut self) {
        self.jump_press = None;
    }

    /// `HandleAgentAnimation`: `avnChangeAnim` for each block, then the pack
    /// once (`avnChangeAnim(UUID.Zero, false, true)`), whether or not the set
    /// changed. A start adds the animation with the next sequence number and
    /// no object; the number is taken even when the set already plays it or
    /// is full. A stop removes it. Stopping the default resets it
    /// (`ResetDefaultAnimation`): another default becomes `STAND` with
    /// sequence 1, and a `STAND` default stays as it is, sequence and all.
    /// A nil id changes nothing. The caller refuses a child.
    pub fn viewer_change(&mut self, changes: &[(Uuid, bool)]) {
        for &(animation, start) in changes {
            if animation.is_nil() {
                continue;
            }
            if start {
                let sequence = self.sequence.next();
                self.set.add(animation, sequence, Uuid::nil());
            } else {
                self.set.remove(animation, false);
            }
        }
        self.pack_due = true;
    }

    /// `ScenePresenceAnimator.AddAnimation(animID, objectID)` (81–97 at Pin10)
    /// — the one add, which the LSL animation call (Q476, P4.G9.2) and
    /// `BotManager.StartBotAnimation` (`BotManager.cs` 1515–1524, Q637) both
    /// reach: the sequence number whether or not the set takes the animation —
    /// C# evaluates the argument before `Add` answers false for an id the set
    /// already holds, and the number is spent either way — and the pack owed
    /// when the set takes it. Which number that is belongs to the presence and
    /// not to the door that reached it ([`Self::next_sequence`], Q637): a real
    /// avatar's climbs from a clock-masked start, a bot's answers 1 and spends
    /// nothing, so a seated bot's default and an animation added behind
    /// `StartBotAnimation` carry the same number in the pack the viewers are
    /// sent. The caller refuses a child first: the pin's `IsChildAgent` check
    /// runs before the add (`ScenePresenceAnimator.cs` 81-98 at Pin10), and the
    /// frame's handler answers the pin's granter-absent branch for a child,
    /// which has no counterpart here (docs/found/Q476.md).
    pub fn add_scripted(&mut self, animation: Uuid, object_id: Uuid) -> bool {
        let sequence = self.next_sequence();
        if self.set.add(animation, sequence, object_id) {
            self.pack_due = true;
            true
        } else {
            false
        }
    }

    /// `ScenePresenceAnimator.RemoveAnimation(animID, false)` (Q476,
    /// P4.G9.2) — the stop script path's remove, with the flag the pin's LSL
    /// call passes: no sequence number is taken (C# hands the remove the id
    /// and the flag alone, `ScenePresenceAnimator.cs` 122-139 at Pin10), and
    /// the pack is owed when the set gave one up. Removing the default answers
    /// false either way — the set resets it to `STAND` — and so does an id
    /// the set does not hold. The caller refuses a child first, as
    /// [`Self::add_scripted`] does.
    pub fn remove_scripted(&mut self, animation: Uuid) -> bool {
        if self.set.remove(animation, false) {
            self.pack_due = true;
            true
        } else {
            false
        }
    }

    /// `ResetAnimations` (`MakeChildAgent`). The movement state and the
    /// motion state stay.
    pub fn reset(&mut self) {
        self.set.clear();
    }

    /// `HandleAgentSitOnGround`: the sit animation, then `SITGROUND`.
    pub fn sit_on_ground(&mut self) {
        self.sit_animation = "SIT_GROUND_CONSTRAINED";
        self.set_movement(Movement::SitGround);
    }

    /// `StandUp`: the default sit animation again, then `STAND`. The motion
    /// state is the next update's.
    pub fn stand_up(&mut self) {
        self.sit_animation = "SIT";
        self.set_movement(Movement::Stand);
    }

    /// `HandleAgentSit`'s pair (3932–3936): the sit animation resets to the
    /// part's `SitAnimation` or `"SIT"`, then `SetMovementAnimations("SIT")`.
    /// The part's own name is not stored in Ferroan's part model, so the reset
    /// is always to `"SIT"`; a custom name arrives with the sit-flag scripting
    /// row (docs/found/Q629.md).
    pub fn sit_on_object(&mut self) {
        self.sit_animation = "SIT";
        self.set_movement(Movement::Sit);
    }

    /// `PhysicsSitResponse`'s pair (`ScenePresence.cs` 3785–3790 at Pin10): the
    /// sit animation the status picks — `"SIT_GROUND"` against a wide top,
    /// `"SIT"` otherwise — then `SetMovementAnimations("SIT")`, which plays the
    /// presence's sit animation (`ScenePresenceAnimator.cs` 227–229). The
    /// movement state is `"SIT"` on both, so this differs from
    /// [`Self::sit_on_ground`] (the `HandleAgentSitOnGround` pair, whose state is
    /// `"SITGROUND"` and whose animation is the constrained
    /// `"SIT_GROUND_CONSTRAINED"` at 3948) in the name alone.
    pub fn sit_object_with(&mut self, animation: &'static str) {
        self.sit_animation = animation;
        self.set_movement(Movement::Sit);
    }

    /// The presence's sit animation name, which `PhysicsSitResponse`
    /// (`ScenePresence.cs` 3785–3788 at Pin10) picks from the sit ray's status
    /// and `StandUp` (3431) resets. The pin's own test reads it off the
    /// presence, and this is the readback of the same field. Nothing in a region
    /// reads it — the name reaches the viewer through the animator's own sit
    /// state — so it exists for the test only.
    #[cfg(test)]
    pub(crate) fn sit_animation(&self) -> &'static str {
        self.sit_animation
    }

    /// `SetMovementAnimations`.
    pub fn set_movement(&mut self, movement: Movement) -> bool {
        self.current = movement;
        self.try_set_movement(movement)
    }

    /// `UpdateMovementAnimations`. The answer is whether the actor stops
    /// flying: holding down onto the ground while flying lands.
    pub fn update(&mut self, inputs: &Inputs) -> Update {
        let (next, land) = self.determine(inputs);
        let changed = next != self.current;
        if changed {
            self.current = next;
            self.try_set_movement(next);
        }
        Update { changed, land }
    }

    /// `RegionHeartbeatEnd` for a root: every second call updates, unless
    /// the presence sits on the ground.
    pub fn heartbeat(&mut self, inputs: &Inputs) -> Update {
        self.heartbeats += 1;
        if self.heartbeats < HEARTBEATS_PER_UPDATE {
            return Update::default();
        }
        self.heartbeats = 0;
        if inputs.sit_ground {
            return Update::default();
        }
        self.update(inputs)
    }

    /// `TrySetMovementAnimation` with no override: a sit state plays the sit
    /// animation. A sequence number is taken whether or not the name is known,
    /// and from the presence's controlling client as the pin's takes it (231 at
    /// Pin10) — so a seated bot's sit animation carries the same 1 as an
    /// animation added behind `StartBotAnimation`, and not the clock-masked
    /// number a seated avatar's would (Q637).
    fn try_set_movement(&mut self, movement: Movement) -> bool {
        let name = match movement {
            // `ScenePresenceAnimator.cs` 227–229: `"SIT"` and `"SITGROUND"`
            // both translate to the presence's sit animation.
            Movement::Sit | Movement::SitGround => self.sit_animation,
            other => other.name(),
        };
        let sequence = self.next_sequence();
        if self.set.try_set_default(name, sequence, self.owner) {
            self.pack_due = true;
            true
        } else {
            false
        }
    }

    /// `CopyTo`: the other animations, both defaults and the motion state.
    pub fn transfer(&self) -> AnimationTransfer {
        AnimationTransfer {
            animations: self.set.others.clone(),
            default_animation: Some(self.set.default),
            animation_state: Some(self.set.implicit),
            motion_state: self.state,
        }
    }

    /// `CopyFrom`: reset, then the sent defaults with no object, the other
    /// animations appended, the sequence past the highest number seen, and
    /// the motion state unless it is 0. The counter it reads and writes is
    /// [`Sequence`]'s and not [`Self::next_sequence`]'s, because the path is a
    /// border crossing and an `IsNPC` presence has no viewer circuit and never
    /// becomes a child agent: a bot's animator never runs it, and the set it
    /// receives is a real avatar's.
    pub fn copy_from(&mut self, data: &AnimationTransfer) {
        self.reset();
        let mut highest = self.sequence.next();
        if let Some(anim) = data.default_animation {
            highest = highest.max(anim.sequence);
            self.set
                .set_default(anim.animation, anim.sequence, Uuid::nil());
        }
        if let Some(anim) = data.animation_state {
            highest = highest.max(anim.sequence);
            self.set
                .set_implicit_default(anim.animation, anim.sequence, Uuid::nil());
        }
        highest = highest.max(self.set.append(&data.animations));
        self.sequence = Sequence(highest.wrapping_add(1));
        if data.motion_state != 0 {
            self.state = data.motion_state;
        }
    }

    /// `DetermineMovementAnimation`, with whether the actor stops flying.
    fn determine(&mut self, inputs: &Inputs) -> (Movement, bool) {
        let now = inputs.now_ms;
        if inputs.sit_ground {
            self.state = MOTION_SITTED;
            self.jumping = false;
            self.falling = false;
            return (Movement::SitGround, false);
        }
        // `ScenePresenceAnimator.cs` 277–283: seated on an object, the
        // movement animation stays `SIT` whatever the control flags say.
        if inputs.sitting_on_object {
            self.state = MOTION_SITTED;
            self.jumping = false;
            self.falling = false;
            return (Movement::Sit, false);
        }

        let flags = inputs.control_flags;
        // Nudge up is left out so that it does not jump.
        let held_up = flags & CONTROL_UP_POS != 0;
        let held_down = flags & (CONTROL_UP_NEG | CONTROL_NUDGE_UP_NEG) != 0;
        let held_xy = flags & ANY_XY != 0;
        let (turn_left, turn_right) = if flags & ANY_XYZ != 0 {
            (false, false)
        } else {
            (
                flags & CONTROL_TURN_LEFT != 0,
                flags & CONTROL_TURN_RIGHT != 0,
            )
        };
        let finish = flags & CONTROL_FINISH_ANIM != 0;

        let Some(actor) = inputs.actor else {
            self.jumping = false;
            self.falling = false;
            self.state = MOTION_ON_SURFACE;
            let movement = if held_xy {
                Movement::Walk
            } else {
                Movement::Stand
            };
            return (movement, false);
        };
        let colliding = actor.colliding;

        if actor.flying {
            self.tick_fall = 0;
            self.tick_jump = 0;
            self.jumping = false;
            self.falling = false;
            self.state = MOTION_FLYING;
            let movement = if held_xy {
                if inputs.fly_slow {
                    Movement::FlySlow
                } else {
                    Movement::Fly
                }
            } else if held_up {
                Movement::HoverUp
            } else if held_down {
                if colliding {
                    self.state = MOTION_LANDING;
                    self.tick_land = now;
                    return (Movement::Land, true);
                }
                Movement::HoverDown
            } else {
                Movement::Hover
            };
            return (movement, false);
        } else if colliding && self.state == MOTION_FLYING {
            self.state = MOTION_LANDING;
            self.tick_land = now;
            return (Movement::Land, false);
        }

        if !colliding && self.state != MOTION_JUMPING {
            // The stand-in's actor never hovers on a PID.
            let fall_velocity = actor.velocity_z;
            if fall_velocity < -2.5 {
                self.falling = true;
            }
            if self.tick_fall == 0 || fall_velocity >= -0.5 {
                self.tick_fall = now;
            } else {
                let elapsed = now.wrapping_sub(self.tick_fall);
                if elapsed > FALL_DELAY_MS && fall_velocity < -3.0 {
                    self.state = MOTION_FALLING;
                    self.last_fall_velocity = fall_velocity;
                    return (Movement::FallDown, false);
                }
            }
            // The keys were just released mid-air.
            if self.current == Movement::Walk && !held_xy && !held_down && !held_up {
                return (Movement::Stand, false);
            }
            return (self.current, false);
        }

        self.tick_fall = 0;

        if colliding && held_up && !self.jumping {
            self.jumping = true;
            self.falling = false;
            if !finish {
                self.state = MOTION_PREJUMPING;
                self.tick_jump = now;
                return (Movement::PreJump, false);
            }
            // `m_scenePresence.Jump(9.4f)` (449), after the state at 448 and
            // in the pin's own order: the press finishes the animation at once,
            // so the jump starts here and not 450 ms from now. `AvatarJump`
            // stores the latch and ignores the impulse, so this is a report
            // and the frame collects it.
            self.tick_jump = now - PREJUMP_DELAY_MS - 1;
            self.state = MOTION_JUMPING;
            self.jump_press = Some(JUMP_IMPULSE);
            return (Movement::Jump, false);
        }

        if self.state == MOTION_PREJUMPING {
            if !finish && now.wrapping_sub(self.tick_jump) < PREJUMP_DELAY_MS {
                return (self.current, false);
            }
            self.jumping = true;
            self.state = MOTION_JUMPING;
            // `m_scenePresence.Jump(9.4f)` (465): the pre-jump delay's end,
            // the press every held key reaches.
            self.jump_press = Some(JUMP_IMPULSE);
            return (Movement::Jump, false);
        }

        if self.state == MOTION_JUMPING {
            let jump_time = now.wrapping_sub(self.tick_jump);
            // `jumptime > JUMP_PERIOD * 1.5f` compares as float.
            if jump_time as f32 > JUMP_PERIOD_MS as f32 * 1.5 && colliding {
                self.jumping = false;
                self.falling = false;
                self.tick_land = now;
                self.state = MOTION_LANDING;
                return (Movement::Land, false);
            } else if jump_time > JUMP_PERIOD_MS {
                return (Movement::Jump, false);
            }
            return (self.current, false);
        }

        if self.state == MOTION_FALLING {
            self.falling = false;
            self.state = MOTION_LANDING;
            if !finish {
                let speed_squared = self.last_fall_velocity * self.last_fall_velocity;
                if speed_squared > 300.0 {
                    self.tick_land = now + 3000;
                    return (Movement::StandUp, false);
                }
                if speed_squared > 160.0 {
                    self.tick_land = now + 1500;
                    return (Movement::SoftLand, false);
                }
            }
            self.tick_land = now + 600;
            return (Movement::Land, false);
        }

        if self.state == MOTION_LANDING {
            self.falling = false;
            if !finish && self.tick_land != 0 && self.tick_land > now {
                return (self.current, false);
            }
            self.state = MOTION_ON_SURFACE;
            self.tick_land = 0;
            return (Movement::Stand, false);
        }

        self.state = MOTION_ON_SURFACE;
        self.falling = false;
        if held_xy {
            if held_down {
                return (Movement::CrouchWalk, false);
            }
            // Holding stop keeps the walk or run from starting.
            if !inputs.stop_active {
                let movement = if inputs.always_run {
                    Movement::Run
                } else {
                    Movement::Walk
                };
                return (movement, false);
            }
            return (self.current, false);
        }
        let movement = if held_down {
            Movement::Crouch
        } else if turn_left {
            Movement::TurnLeft
        } else if turn_right {
            Movement::TurnRight
        } else {
            Movement::Stand
        };
        (movement, false)
    }
}

/// One `UpdateMovementAnimations`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Update {
    /// The movement state changed.
    pub changed: bool,
    /// `actor.Flying = false`: the flying avatar held down onto the ground.
    pub land: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: Uuid = Uuid::from_u128(0xa9e17);

    fn ground(control_flags: u32, now_ms: i64) -> Inputs {
        Inputs {
            sit_ground: false,
            sitting_on_object: false,
            control_flags,
            actor: Some(Actor {
                flying: false,
                colliding: true,
                velocity_z: 0.0,
            }),
            stop_active: false,
            always_run: false,
            fly_slow: false,
            now_ms,
        }
    }

    fn air(flying: bool, colliding: bool, velocity_z: f32, flags: u32, now_ms: i64) -> Inputs {
        Inputs {
            actor: Some(Actor {
                flying,
                colliding,
                velocity_z,
            }),
            ..ground(flags, now_ms)
        }
    }

    fn walk_id() -> Uuid {
        default_animation("WALK").unwrap()
    }

    #[test]
    fn a_new_animator_stands_on_the_surface_with_stand_sequence_one() {
        let animator = Animator::new(AGENT);
        assert_eq!(animator.current(), Movement::Stand);
        assert_eq!(animator.state(), MOTION_ON_SURFACE);
        let set = animator.animations();
        assert_eq!(set.default_animation(), Anim::STANDING);
        assert_eq!(set.implicit_default(), Anim::STANDING);
        assert_eq!(set.arrays(), [Anim::STANDING]);
    }

    #[test]
    fn walk_then_release_stands_with_the_next_two_sequence_numbers() {
        let mut animator = Animator::new(AGENT);
        let walk = animator.update(&ground(CONTROL_AT_POS, 1000));
        assert_eq!(
            walk,
            Update {
                changed: true,
                land: false
            }
        );
        assert_eq!(animator.current(), Movement::Walk);
        assert!(animator.take_pack_due());
        let first = animator.animations().default_animation();
        assert_eq!(first.animation, walk_id());
        // The default carries the agent as its object.
        assert_eq!(first.object_id, AGENT);
        assert_eq!(animator.animations().implicit_default(), first);

        // Still held: no change, no pack, no sequence taken.
        assert!(!animator.update(&ground(CONTROL_AT_POS, 1100)).changed);
        assert!(!animator.take_pack_due());

        assert!(animator.update(&ground(0, 1200)).changed);
        let stand = animator.animations().default_animation();
        assert_eq!(stand.animation, STAND);
        assert_eq!(stand.sequence, first.sequence + 1);
        assert_eq!(animator.state(), MOTION_ON_SURFACE);
    }

    /// `DetermineMovementAnimation`'s seat branch (`ScenePresenceAnimator.cs`
    /// 277–283): seated on an object the movement stays `SIT` whatever the
    /// control flags say, and the branch answers before the actor is read, so
    /// a seated presence holding a movement key does not walk. Every non-zero
    /// flag set below would move a standing animator off `Stand`, which is
    /// what tells the branch from the ground-sit one above it and from no
    /// branch at all.
    #[test]
    fn a_seat_holds_sit_against_every_control_flag() {
        for flags in [
            0,
            CONTROL_AT_POS,
            CONTROL_UP_POS,
            CONTROL_AT_POS | CONTROL_TURN_LEFT,
            CONTROL_FINISH_ANIM,
        ] {
            let mut animator = Animator::new(AGENT);
            let seated = Inputs {
                sitting_on_object: true,
                ..ground(flags, 1_000)
            };
            let update = animator.update(&seated);
            assert!(
                update.changed,
                "flags {flags:#x}: the sit is a change from the standing default"
            );
            assert_eq!(animator.current(), Movement::Sit, "flags {flags:#x}");
            assert_eq!(animator.state(), MOTION_SITTED, "flags {flags:#x}");
        }
    }

    #[test]
    fn always_run_runs_and_stop_keeps_the_last_state() {
        let mut animator = Animator::new(AGENT);
        let mut run = ground(CONTROL_AT_POS, 0);
        run.always_run = true;
        animator.update(&run);
        assert_eq!(animator.current(), Movement::Run);
        assert_eq!(
            animator.animations().default_animation().animation,
            default_animation("RUN").unwrap()
        );

        let mut stopped = Animator::new(AGENT);
        let mut held = ground(CONTROL_AT_POS, 0);
        held.stop_active = true;
        assert!(!stopped.update(&held).changed);
        assert_eq!(stopped.current(), Movement::Stand);
    }

    #[test]
    fn crouch_turns_and_crouchwalk_follow_the_controls() {
        let mut animator = Animator::new(AGENT);
        animator.update(&ground(CONTROL_UP_NEG, 0));
        assert_eq!(animator.current(), Movement::Crouch);
        animator.update(&ground(CONTROL_UP_NEG | CONTROL_AT_POS, 0));
        assert_eq!(animator.current(), Movement::CrouchWalk);
        animator.update(&ground(CONTROL_TURN_LEFT, 0));
        assert_eq!(animator.current(), Movement::TurnLeft);
        // A direction key hides the turn.
        animator.update(&ground(CONTROL_TURN_RIGHT | CONTROL_NUDGE_UP_POS, 0));
        assert_eq!(animator.current(), Movement::Stand);
        animator.update(&ground(CONTROL_TURN_RIGHT, 0));
        assert_eq!(animator.current(), Movement::TurnRight);
    }

    #[test]
    fn fly_hover_and_land_on_the_ground() {
        let mut animator = Animator::new(AGENT);
        animator.update(&air(true, false, 0.0, CONTROL_AT_POS, 0));
        assert_eq!(animator.current(), Movement::Fly);
        assert_eq!(animator.state(), MOTION_FLYING);
        animator.update(&air(true, false, 0.0, 0, 0));
        assert_eq!(animator.current(), Movement::Hover);
        animator.update(&air(true, false, 0.0, CONTROL_UP_POS, 0));
        assert_eq!(animator.current(), Movement::HoverUp);
        animator.update(&air(true, false, 0.0, CONTROL_UP_NEG, 0));
        assert_eq!(animator.current(), Movement::HoverDown);

        // Down onto the ground: land, and the actor stops flying.
        let update = animator.update(&air(true, true, 0.0, CONTROL_UP_NEG, 500));
        assert_eq!(
            update,
            Update {
                changed: true,
                land: true
            }
        );
        assert_eq!(animator.current(), Movement::Land);
        assert_eq!(animator.state(), MOTION_LANDING);
        // The land tick is "now", so the next update stands.
        animator.update(&ground(0, 500));
        assert_eq!(animator.current(), Movement::Stand);
        assert_eq!(animator.state(), MOTION_ON_SURFACE);
    }

    /// `[Startup] enableflyslow` plays `FLYSLOW` for a flight with a direction.
    #[test]
    fn enableflyslow_flies_slow() {
        let mut animator = Animator::new(AGENT);
        let mut inputs = air(true, false, 0.0, CONTROL_AT_POS, 0);
        inputs.fly_slow = true;
        animator.update(&inputs);
        assert_eq!(animator.current(), Movement::FlySlow);
        assert_eq!(
            animator.animations().default_animation().animation,
            default_animation("FLYSLOW").unwrap()
        );
        assert_eq!(animator.state(), MOTION_FLYING);
        // No direction still hovers.
        inputs.control_flags = 0;
        animator.update(&inputs);
        assert_eq!(animator.current(), Movement::Hover);
    }

    #[test]
    fn fly_released_onto_the_ground_lands_then_stands() {
        let mut animator = Animator::new(AGENT);
        animator.update(&air(true, false, 0.0, 0, 0));
        assert_eq!(animator.current(), Movement::Hover);
        // Fly off, still in the air: the hover stays until the ground.
        assert!(!animator.update(&air(false, false, 0.0, 0, 100)).changed);
        assert_eq!(animator.state(), MOTION_FLYING);
        let update = animator.update(&ground(0, 200));
        assert_eq!(
            update,
            Update {
                changed: true,
                land: false
            }
        );
        assert_eq!(animator.current(), Movement::Land);
        animator.update(&ground(0, 300));
        assert_eq!(animator.current(), Movement::Stand);
    }

    #[test]
    fn a_long_fast_fall_shows_falldown_then_lands_by_speed() {
        for (speed, landing, hold) in [
            (-5.0, Movement::Land, 600),
            (-13.0, Movement::SoftLand, 1500),
            (-18.0, Movement::StandUp, 3000),
        ] {
            let mut animator = Animator::new(AGENT);
            // The first update in the air starts the fall clock.
            animator.update(&air(false, false, speed, 0, 1000));
            assert_eq!(animator.current(), Movement::Stand);
            assert!(animator.falling);
            // 800 ms is not yet a fall.
            animator.update(&air(false, false, speed, 0, 1800));
            assert_eq!(animator.current(), Movement::Stand, "{speed}");
            animator.update(&air(false, false, speed, 0, 1801));
            assert_eq!(animator.current(), Movement::FallDown, "{speed}");
            assert_eq!(animator.state(), MOTION_FALLING);

            animator.update(&ground(0, 2000));
            assert_eq!(animator.current(), landing, "{speed}");
            assert_eq!(animator.state(), MOTION_LANDING);
            // The landing holds until its tick, then stands.
            animator.update(&ground(0, 1999 + hold));
            assert_eq!(animator.current(), landing, "{speed}");
            animator.update(&ground(0, 2000 + hold));
            assert_eq!(animator.current(), Movement::Stand, "{speed}");
            assert_eq!(animator.state(), MOTION_ON_SURFACE);
        }
    }

    #[test]
    fn a_slow_descent_is_not_a_fall_and_finish_anim_skips_the_hold() {
        let mut animator = Animator::new(AGENT);
        animator.update(&air(false, false, -0.4, 0, 0));
        animator.update(&air(false, false, -0.4, 0, 5000));
        assert_eq!(animator.current(), Movement::Stand);

        let mut animator = Animator::new(AGENT);
        // A fall clock of 0 counts as unset, as `m_animTickFall == 0` does.
        animator.update(&air(false, false, -20.0, 0, 0));
        animator.update(&air(false, false, -20.0, 0, 100));
        assert_eq!(animator.current(), Movement::Stand);
        animator.update(&air(false, false, -20.0, 0, 901));
        assert_eq!(animator.current(), Movement::FallDown);
        animator.update(&ground(CONTROL_FINISH_ANIM, 950));
        assert_eq!(animator.current(), Movement::Land);
        animator.update(&ground(CONTROL_FINISH_ANIM, 951));
        assert_eq!(animator.current(), Movement::Stand);
    }

    #[test]
    fn walking_off_into_the_air_stands() {
        let mut animator = Animator::new(AGENT);
        animator.update(&ground(CONTROL_AT_POS, 0));
        assert_eq!(animator.current(), Movement::Walk);
        // Still held in the air: the walk stays.
        animator.update(&air(false, false, 0.0, CONTROL_AT_POS, 10));
        assert_eq!(animator.current(), Movement::Walk);
        animator.update(&air(false, false, 0.0, 0, 20));
        assert_eq!(animator.current(), Movement::Stand);
    }

    #[test]
    fn prejump_jump_and_land() {
        let mut animator = Animator::new(AGENT);
        animator.update(&ground(CONTROL_UP_POS, 0));
        assert_eq!(animator.current(), Movement::PreJump);
        assert_eq!(animator.state(), MOTION_PREJUMPING);
        animator.update(&ground(CONTROL_UP_POS, 449));
        assert_eq!(animator.current(), Movement::PreJump);
        animator.update(&ground(0, 450));
        assert_eq!(animator.current(), Movement::Jump);
        assert_eq!(animator.state(), MOTION_JUMPING);
        // 1.5 jump periods after the prejump started, on the ground: land.
        animator.update(&ground(0, 1575));
        assert_eq!(animator.current(), Movement::Jump);
        animator.update(&ground(0, 1576));
        assert_eq!(animator.current(), Movement::Land);
        animator.update(&ground(0, 1576));
        assert_eq!(animator.current(), Movement::Stand);

        // Finish-anim skips the prejump.
        let mut animator = Animator::new(AGENT);
        animator.update(&ground(CONTROL_UP_POS | CONTROL_FINISH_ANIM, 0));
        assert_eq!(animator.current(), Movement::Jump);
    }

    #[test]
    fn the_heartbeat_updates_every_second_call_and_not_on_the_ground_sit() {
        let mut animator = Animator::new(AGENT);
        assert!(!animator.heartbeat(&ground(CONTROL_AT_POS, 0)).changed);
        assert_eq!(animator.current(), Movement::Stand);
        assert!(animator.heartbeat(&ground(CONTROL_AT_POS, 0)).changed);
        assert_eq!(animator.current(), Movement::Walk);

        animator.sit_on_ground();
        assert_eq!(animator.current(), Movement::SitGround);
        assert_eq!(
            animator.animations().default_animation().animation,
            default_animation("SIT_GROUND_CONSTRAINED").unwrap()
        );
        let mut seated = ground(CONTROL_AT_POS, 0);
        seated.sit_ground = true;
        seated.actor = None;
        animator.heartbeat(&seated);
        animator.heartbeat(&seated);
        assert_eq!(animator.current(), Movement::SitGround);
        animator.stand_up();
        assert_eq!(animator.current(), Movement::Stand);
        assert_eq!(animator.animations().default_animation().animation, STAND);
    }

    #[test]
    fn a_missing_actor_walks_or_stands_on_the_surface() {
        let mut animator = Animator::new(AGENT);
        let mut inputs = ground(CONTROL_AT_POS, 0);
        inputs.actor = None;
        animator.update(&inputs);
        assert_eq!(animator.current(), Movement::Walk);
        inputs.control_flags = 0;
        animator.update(&inputs);
        assert_eq!(animator.current(), Movement::Stand);
    }

    #[test]
    fn copy_to_carries_the_live_default_and_state() {
        let mut animator = Animator::new(AGENT);
        animator.update(&air(true, false, 0.0, CONTROL_AT_POS, 0));
        let other = Anim {
            animation: Uuid::from_u128(5),
            sequence: 3,
            object_id: Uuid::from_u128(6),
        };
        assert!(
            animator
                .set
                .add(other.animation, other.sequence, other.object_id)
        );
        let sent = animator.transfer();
        let fly = sent.default_animation.unwrap();
        assert_eq!(fly.animation, default_animation("FLY").unwrap());
        assert_eq!(fly.object_id, AGENT);
        assert_eq!(sent.animation_state, Some(fly));
        assert_eq!(sent.animations, [other]);
        assert_eq!(sent.motion_state, MOTION_FLYING);
    }

    #[test]
    fn copy_from_resets_to_stand_and_keeps_the_sequence_for_the_same_default_id() {
        let mut animator = Animator::new(AGENT);
        animator.update(&ground(CONTROL_AT_POS, 0));
        let incoming = Uuid::from_u128(77);
        let implicit = Uuid::from_u128(78);
        let object = Uuid::from_u128(79);
        let extra = Anim {
            animation: Uuid::from_u128(80),
            sequence: 1_000_000_000,
            object_id: object,
        };
        animator.copy_from(&AnimationTransfer {
            animations: vec![extra],
            default_animation: Some(Anim {
                animation: incoming,
                sequence: 7,
                object_id: object,
            }),
            animation_state: Some(Anim {
                animation: implicit,
                sequence: 8,
                object_id: object,
            }),
            motion_state: MOTION_LANDING,
        });
        let set = animator.animations();
        // The defaults lose their object; the others keep theirs.
        assert_eq!(
            set.default_animation(),
            Anim {
                animation: incoming,
                sequence: 7,
                object_id: Uuid::nil()
            }
        );
        assert_eq!(
            set.implicit_default(),
            Anim {
                animation: implicit,
                sequence: 8,
                object_id: Uuid::nil()
            }
        );
        assert_eq!(set.others(), [extra]);
        assert_eq!(animator.state(), MOTION_LANDING);
        // The next number is past the highest one seen: `++nanim`, then the increment.
        assert_eq!(animator.sequence.next(), 1_000_000_002);
        // The movement state is not part of the transfer.
        assert_eq!(animator.current(), Movement::Walk);

        // CopyFrom resets even when nothing came, and keeps the motion state for 0.
        animator.copy_from(&AnimationTransfer {
            animations: Vec::new(),
            default_animation: None,
            animation_state: None,
            motion_state: 0,
        });
        assert_eq!(animator.animations().default_animation(), Anim::STANDING);
        assert_eq!(animator.animations().implicit_default(), Anim::STANDING);
        assert!(animator.animations().others().is_empty());
        assert_eq!(animator.state(), MOTION_LANDING);

        // STAND keeps sequence 1 when the incoming default is STAND.
        animator.copy_from(&AnimationTransfer {
            animations: Vec::new(),
            default_animation: Some(Anim {
                animation: STAND,
                sequence: 99,
                object_id: Uuid::nil(),
            }),
            animation_state: None,
            motion_state: 0,
        });
        assert_eq!(animator.animations().default_animation(), Anim::STANDING);
        assert_eq!(animator.animations().implicit_default(), Anim::STANDING);
    }

    /// Falls for 801 ms at `speed`, lands, and answers the landing.
    fn land_after_falling_at(speed: f32) -> Movement {
        let mut animator = Animator::new(AGENT);
        animator.update(&air(false, false, speed, 0, 1000));
        animator.update(&air(false, false, speed, 0, 1801));
        assert_eq!(animator.current(), Movement::FallDown, "{speed}");
        animator.update(&ground(0, 2000));
        animator.current()
    }

    /// `speed * speed > 300` stands up, `> 160` soft-lands. 160 has an f32
    /// root whose square is exactly 160, so that boundary is pinned on the
    /// value. No f32 squares to exactly 300, so `>` and `>=` agree there and
    /// the two neighbouring roots pin it instead.
    #[test]
    fn the_landing_speed_thresholds_are_strict() {
        let root_160 = 160.0_f32.sqrt();
        assert_eq!(root_160 * root_160, 160.0);
        assert_eq!(land_after_falling_at(-root_160), Movement::Land);
        let above_160 = f32::from_bits(root_160.to_bits() + 1);
        assert_eq!(land_after_falling_at(-above_160), Movement::SoftLand);

        let above_300 = 300.0_f32.sqrt();
        let below_300 = f32::from_bits(above_300.to_bits() - 1);
        assert!(below_300 * below_300 < 300.0 && above_300 * above_300 > 300.0);
        assert_eq!(land_after_falling_at(-below_300), Movement::SoftLand);
        assert_eq!(land_after_falling_at(-above_300), Movement::StandUp);
    }

    /// A fall needs more than 800 ms below -3.0: exactly -3.0 is not one.
    #[test]
    fn a_fall_at_exactly_minus_three_is_not_a_fall() {
        let mut animator = Animator::new(AGENT);
        animator.update(&air(false, false, -3.0, 0, 1000));
        animator.update(&air(false, false, -3.0, 0, 5000));
        assert_eq!(animator.current(), Movement::Stand);
        assert_eq!(animator.state(), MOTION_ON_SURFACE);
    }

    /// A vertical speed of exactly -0.5 restarts the fall clock.
    #[test]
    fn a_vertical_speed_of_minus_half_restarts_the_fall_clock() {
        let mut animator = Animator::new(AGENT);
        animator.update(&air(false, false, -20.0, 0, 1000));
        animator.update(&air(false, false, -0.5, 0, 1500));
        // 400 ms since the restart, 900 ms since the first update.
        animator.update(&air(false, false, -20.0, 0, 1900));
        assert_eq!(animator.current(), Movement::Stand);
        animator.update(&air(false, false, -20.0, 0, 2301));
        assert_eq!(animator.current(), Movement::FallDown);
    }

    /// Jumping, the jump plays once the time since the prejump passes
    /// `JUMP_PERIOD` (1050 ms), not when it reaches it. A returning motion
    /// state leaves the movement at `STAND` with the jump tick unset, so the
    /// answer before 1050 ms is the current movement.
    #[test]
    fn a_jump_plays_only_after_the_jump_period() {
        let mut animator = Animator::new(AGENT);
        animator.copy_from(&AnimationTransfer {
            motion_state: MOTION_JUMPING,
            ..AnimationTransfer::default()
        });
        animator.update(&ground(0, 1050));
        assert_eq!(animator.current(), Movement::Stand);
        assert_eq!(animator.state(), MOTION_JUMPING);
        animator.update(&ground(0, 1051));
        assert_eq!(animator.current(), Movement::Jump);
    }

    /// The finish-anim shortcut puts the jump tick 451 ms back, so the
    /// landing (more than 1575 ms on) comes 1125 ms after it.
    #[test]
    fn a_finish_anim_jump_starts_451_ms_back() {
        let mut animator = Animator::new(AGENT);
        animator.update(&ground(CONTROL_UP_POS | CONTROL_FINISH_ANIM, 0));
        assert_eq!(animator.current(), Movement::Jump);
        animator.update(&ground(0, 1124));
        assert_eq!(animator.current(), Movement::Jump);
        animator.update(&ground(0, 1125));
        assert_eq!(animator.current(), Movement::Land);
    }

    /// The two `m_scenePresence.Jump(9.4f)` sites and the third `Movement::Jump`
    /// that is not a press (Q981). The block reports and the frame collects
    /// ([`Animator::take_jump_press`]), so what it owes the pin is one report per
    /// takeoff: at the end of the pre-jump delay (465) and nowhere else. The
    /// repeat at 482-485 returns the same movement while the jump is still in the
    /// air and reports nothing, and that is what stops a key held through the
    /// flight from hopping again before the animator lets it.
    #[test]
    fn the_prejump_delay_reports_one_press_and_the_repeat_reports_none() {
        let mut animator = Animator::new(AGENT);
        assert_eq!(
            animator.take_jump_press(),
            None,
            "a new animator has pressed nothing"
        );
        animator.update(&ground(CONTROL_UP_POS, 0));
        assert_eq!(animator.current(), Movement::PreJump);
        assert_eq!(
            animator.take_jump_press(),
            None,
            "the prejump is not a press"
        );
        animator.update(&ground(CONTROL_UP_POS, 449));
        assert_eq!(animator.current(), Movement::PreJump);
        assert_eq!(
            animator.take_jump_press(),
            None,
            "449 ms is still inside the delay"
        );

        // The delay's end: the pin's second site (465), the one every held key
        // reaches.
        animator.update(&ground(CONTROL_UP_POS, 450));
        assert_eq!(animator.current(), Movement::Jump);
        // The report is compared against the pin's own number and not against
        // `JUMP_IMPULSE`, which is what both press sites write: comparing the
        // report against the constant compares the impulse against itself, and
        // a constant that had drifted from the pin would still pass here. The
        // next line is the other direction, the constant against the pin's
        // `m_scenePresence.Jump(9.4f)` at 449 and 465.
        assert_eq!(animator.take_jump_press(), Some(9.4));
        assert_eq!(JUMP_IMPULSE, 9.4, "the constant is the pin's literal");
        // Taken, so the frame that collected it leaves nothing behind for the
        // next post to launch a second time.
        assert_eq!(
            animator.take_jump_press(),
            None,
            "the take clears the report"
        );

        // Held through the flight. Neither site rewrites `m_animTickJump` (442
        // and 447 are the only writers), so the jump clock runs from the prejump
        // and not from the launch: the animation repeats once `JUMP_PERIOD` has
        // passed since the prejump began, and the landing comes at 1.5 of them
        // while the actor is still colliding.
        for (now, want) in [
            (451, Movement::Jump),
            (1050, Movement::Jump),
            (1051, Movement::Jump),
            (1575, Movement::Jump),
            (1576, Movement::Land),
        ] {
            animator.update(&ground(CONTROL_UP_POS, now));
            assert_eq!(animator.current(), want, "at {now} ms");
            assert_eq!(
                animator.take_jump_press(),
                None,
                "a held key presses once, not again at {now} ms"
            );
        }
    }

    /// The pin's first site (449): `FINISH_ANIM` skips the prejump, so the press
    /// leaves on the same call that set the state to jumping and not 450 ms from
    /// now. The tick goes back 451 ms, so the delay's end never reports a second
    /// one for the same takeoff.
    #[test]
    fn a_finish_anim_press_reports_at_once_and_not_again() {
        let mut animator = Animator::new(AGENT);
        animator.update(&ground(CONTROL_UP_POS | CONTROL_FINISH_ANIM, 0));
        assert_eq!(animator.current(), Movement::Jump);
        assert_eq!(animator.state(), MOTION_JUMPING);
        // The pin's literal, for the reason the prejump test's comment gives.
        assert_eq!(animator.take_jump_press(), Some(9.4));
        assert_eq!(animator.take_jump_press(), None);

        // Still held with `FINISH_ANIM` through the flight: the jumping branch
        // answers and reports nothing.
        for now in [450, 1124, 1125] {
            animator.update(&ground(CONTROL_UP_POS | CONTROL_FINISH_ANIM, now));
            assert_eq!(animator.take_jump_press(), None, "at {now} ms");
        }
    }

    /// The three gates the pressing branch at 435 sits behind (Q981): a flying
    /// actor answers in the flying region at 341-374, a seat answers before the
    /// actor is even read at 277-283, and an actor off the ground answers in the
    /// falling region at 389-427. None of them reaches the jumping block, so none
    /// of them reports. Nudge up is the pin's own exclusion, written at 298-299:
    /// `heldUp` tests `AGENT_CONTROL_UP_POS` alone, so a nudge does not open the
    /// gate at 435 either.
    #[test]
    fn flying_seated_falling_and_nudge_up_report_no_press() {
        // Flying with Up held: `HoverUp` at 354-357, and the flying branch takes
        // `m_animTickJump` to 0 at 344 on the way.
        let mut flying = Animator::new(AGENT);
        for now in [0, 100, 450, 451, 1501, 2026] {
            flying.update(&air(true, false, 0.0, CONTROL_UP_POS, now));
            assert_eq!(flying.current(), Movement::HoverUp, "at {now} ms");
            assert_eq!(flying.state(), MOTION_FLYING, "at {now} ms");
            assert_eq!(
                flying.take_jump_press(),
                None,
                "flying at {now} ms presses nothing"
            );
        }

        // Seated on an object, and sitting on the ground. Both answer before the
        // actor is read, so the flags cannot reach the jumping block.
        for (sit_ground, sit_object, want) in [
            (true, false, Movement::SitGround),
            (false, true, Movement::Sit),
        ] {
            let mut animator = Animator::new(AGENT);
            let mut inputs = ground(CONTROL_UP_POS, 0);
            inputs.sit_ground = sit_ground;
            inputs.sitting_on_object = sit_object;
            for now in [0, 450, 1501] {
                inputs.now_ms = now;
                animator.update(&inputs);
                assert_eq!(animator.current(), want, "seated at {now} ms");
                assert_eq!(
                    animator.take_jump_press(),
                    None,
                    "seated at {now} ms presses nothing"
                );
            }
        }

        // Off the ground and fast enough to fall: the fall clock starts on the
        // first air sample, 800 ms is not yet a fall, and 801 ms is. Up held the
        // whole way cannot open the gate at 435, because the region above it
        // answers first while the actor is not colliding. The landing is the one
        // sample back on the ground, where the falling branch below the jumping
        // block takes over.
        let mut falling = Animator::new(AGENT);
        for (now, want) in [
            (1000, Movement::Stand),
            (1800, Movement::Stand),
            (1801, Movement::FallDown),
        ] {
            falling.update(&air(false, false, -5.0, CONTROL_UP_POS, now));
            assert_eq!(falling.current(), want, "at {now} ms");
            assert_eq!(
                falling.take_jump_press(),
                None,
                "off the ground at {now} ms presses nothing"
            );
        }
        falling.update(&ground(0, 1802));
        assert_eq!(falling.current(), Movement::Land);
        assert_eq!(
            falling.take_jump_press(),
            None,
            "landing out of a fall presses nothing"
        );

        // Nudge up alone: `heldUp` is false, so the gate at 435 does not open and
        // the block below answers. The movement and the state are the other
        // three cases' assertions and they carry the half of the claim the press
        // alone does not witness: `MOTION_PREJUMPING` is written at one place
        // only, inside that gate, so `MOTION_ON_SURFACE` on every beat is the
        // gate staying shut and not merely a press going unreported.
        let mut nudge = Animator::new(AGENT);
        for now in [0, 450, 1501] {
            nudge.update(&ground(CONTROL_NUDGE_UP_POS, now));
            assert_eq!(nudge.current(), Movement::Stand, "at {now} ms");
            assert_eq!(nudge.state(), MOTION_ON_SURFACE, "at {now} ms");
            assert_eq!(
                nudge.take_jump_press(),
                None,
                "nudge up at {now} ms presses nothing"
            );
        }
    }

    /// `CopyFrom` seeds the highest number from the animator's own next
    /// one, so lower incoming numbers never take the counter back.
    #[test]
    fn copy_from_never_takes_the_sequence_back() {
        let mut animator = Animator::new(AGENT);
        animator.sequence = Sequence(500);
        animator.copy_from(&AnimationTransfer {
            animations: vec![Anim {
                animation: Uuid::from_u128(80),
                sequence: 9,
                object_id: Uuid::nil(),
            }],
            default_animation: Some(Anim {
                animation: walk_id(),
                sequence: 7,
                object_id: Uuid::nil(),
            }),
            animation_state: None,
            motion_state: 0,
        });
        // `nanim` was 501, then `++nanim` makes 502, and the next is 503.
        assert_eq!(animator.sequence.next(), 503);
    }

    /// `region.agent-animations`: 254 others fit, and the 255th add is
    /// dropped with the set unchanged.
    #[test]
    fn an_add_past_the_animation_bound_is_dropped() {
        let mut set = AnimationSet::default();
        for n in 0..MAX_OTHER_ANIMATIONS {
            assert!(set.add(Uuid::from_u128(1_000 + n as u128), 2, Uuid::nil()));
        }
        assert_eq!(set.others().len(), 254);
        let past = Uuid::from_u128(9_999);
        assert!(!set.add(past, 2, Uuid::nil()));
        assert!(!set.has(past));
        assert_eq!(set.others().len(), 254);
        // The default can still change.
        assert!(set.set_default(walk_id(), 3, AGENT));
    }

    /// A returning `UpdateAgent` with 300 others keeps the first 254. The
    /// sequence seed reads only the kept ones, and the defaults and the
    /// motion state still apply.
    #[test]
    fn copy_from_keeps_at_most_the_animation_bound() {
        let mut animator = Animator::new(AGENT);
        animator.sequence = Sequence(10);
        let animations: Vec<Anim> = (0..300)
            .map(|n| Anim {
                animation: Uuid::from_u128(1_000 + n as u128),
                // Only a dropped entry carries a high number.
                sequence: if n < 254 { 20 + n } else { 900_000 },
                object_id: Uuid::nil(),
            })
            .collect();
        let default = Anim {
            animation: walk_id(),
            sequence: 15,
            object_id: Uuid::nil(),
        };
        animator.copy_from(&AnimationTransfer {
            animations: animations.clone(),
            default_animation: Some(default),
            animation_state: Some(default),
            motion_state: MOTION_FLYING,
        });
        let set = animator.animations();
        assert_eq!(set.others(), &animations[..254]);
        assert_eq!(set.default_animation(), default);
        assert_eq!(set.implicit_default(), default);
        assert_eq!(animator.state(), MOTION_FLYING);
        // The highest kept number is 273: `++nanim` makes 274, the next 275.
        assert_eq!(animator.sequence.next(), 275);
    }

    #[test]
    fn the_set_adds_removes_and_lists_as_csharp_does() {
        let mut set = AnimationSet::default();
        let one = Uuid::from_u128(1);
        assert!(set.add(one, 5, Uuid::nil()));
        assert!(!set.add(one, 6, Uuid::nil()));
        assert!(!set.add(STAND, 6, Uuid::nil()));
        assert!(set.has(one) && set.has(STAND));
        assert_eq!(set.arrays().len(), 2);
        // Removing the default resets it and answers false.
        assert!(set.set_default(walk_id(), 9, AGENT));
        assert!(!set.remove(walk_id(), false));
        assert_eq!(set.default_animation(), Anim::STANDING);
        // With no default allowed, the nil default is left out of the arrays.
        assert!(!set.remove(STAND, true));
        assert_eq!(set.default_animation().animation, Uuid::nil());
        assert_eq!(set.arrays().len(), 1);
        assert!(set.remove(one, false));
        assert!(set.arrays().is_empty());
        // An unknown name sets nothing.
        assert!(!set.try_set_default("stand", 2, Uuid::nil()));
    }

    #[test]
    fn the_sequence_skips_zero_and_negatives() {
        let mut sequence = Sequence(i32::MAX);
        assert!(sequence.next() > 0);
        let mut sequence = Sequence(-5);
        assert!(sequence.next() > 0);
        let mut sequence = Sequence(10);
        assert_eq!(sequence.next(), 11);
    }

    /// `HandleAgentAnimation` through `avnChangeAnim`: a start takes the next
    /// number and no object, even when the set already plays it; a stop of
    /// the default plays `STAND` sequence 1; a nil id takes no number; and
    /// the packet owes one pack whatever it changed.
    #[test]
    fn a_viewer_starts_and_stops_animations_with_one_pack_per_packet() {
        let dance = Uuid::from_u128(0xda_0001);
        let wave = Uuid::from_u128(0xda_0002);
        let mut animator = Animator::new(AGENT);
        animator.sequence = Sequence(100);
        animator.viewer_change(&[(dance, true), (Uuid::nil(), true), (dance, true)]);
        assert!(animator.take_pack_due());
        assert!(!animator.take_pack_due());
        assert_eq!(
            animator.animations().others(),
            [Anim {
                animation: dance,
                sequence: 101,
                object_id: Uuid::nil(),
            }]
        );
        // The repeat took 102.
        animator.viewer_change(&[(wave, true)]);
        assert_eq!(animator.animations().others()[1].sequence, 103);
        assert_eq!(animator.animations().arrays()[0], Anim::STANDING);

        animator.update(&ground(CONTROL_AT_POS, 0));
        let walking = animator.animations().default_animation();
        assert_eq!(walking.animation, walk_id());
        assert_eq!(walking.sequence, 104);
        let _ = animator.take_pack_due();
        animator.viewer_change(&[
            (walk_id(), false),
            (dance, false),
            (Uuid::from_u128(5), false),
        ]);
        assert!(animator.take_pack_due());
        assert_eq!(animator.animations().default_animation(), Anim::STANDING);
        assert_eq!(
            animator.animations().arrays(),
            [
                Anim::STANDING,
                Anim {
                    animation: wave,
                    sequence: 103,
                    object_id: Uuid::nil(),
                }
            ]
        );
        // An empty list still owes the pack.
        animator.viewer_change(&[]);
        assert!(animator.take_pack_due());
        assert_eq!(animator.sequence.next(), 105);

        // Stopping a `STAND` default keeps its sequence: the viewer is not
        // told to restart it.
        let mut animator = Animator::new(AGENT);
        animator.sequence = Sequence(200);
        animator.update(&ground(CONTROL_AT_POS, 1_000));
        animator.update(&ground(0, 1_100));
        let stand = animator.animations().default_animation();
        assert_eq!((stand.animation, stand.sequence), (STAND, 202));
        animator.viewer_change(&[(STAND, false)]);
        assert_eq!(animator.animations().default_animation(), stand);
    }

    /// A full set drops the start but still takes its number.
    #[test]
    fn a_start_past_the_bound_takes_a_number_and_adds_nothing() {
        let mut animator = Animator::new(AGENT);
        animator.sequence = Sequence(0);
        let starts: Vec<(Uuid, bool)> = (0..=MAX_OTHER_ANIMATIONS as u128)
            .map(|n| (Uuid::from_u128(1_000 + n), true))
            .collect();
        animator.viewer_change(&starts);
        assert_eq!(animator.animations().others().len(), MAX_OTHER_ANIMATIONS);
        assert_eq!(animator.animations().arrays().len(), 255);
        assert_eq!(animator.sequence.next(), 256);
    }

    /// The override map's own bound (Q476): the pin's dictionary is uncapped
    /// and a script may set an override per call, so Ferroan keeps at most
    /// [`MAX_ANIMATION_OVERRIDES`] entries per presence and refuses a set
    /// past the count with a readout — while a replacement of a state the map
    /// already holds is never refused, the named zero-id removal and the
    /// `"ALL"` reset work at any count, and a refused set stores nothing.
    #[test]
    fn the_override_map_caps_at_its_bound_and_reads_out() {
        let mut overrides = AnimationOverrides::default();
        for n in 0..MAX_ANIMATION_OVERRIDES {
            overrides.set_override(
                &format!("STATE{n:03}"),
                Uuid::from_u128((0x5000 + n) as u128),
            );
        }
        assert_eq!(
            overrides.sorted_pairs().len(),
            MAX_ANIMATION_OVERRIDES,
            "the map did not fill to its bound"
        );
        // A replacement of a held state is never refused, past the bound or
        // not: the entry takes the new id and the count stands.
        overrides.set_override("STATE000", Uuid::from_u128(0x7777));
        assert_eq!(overrides.get_override("STATE000"), Uuid::from_u128(0x7777));
        assert_eq!(overrides.sorted_pairs().len(), MAX_ANIMATION_OVERRIDES);
        // The next new state is refused: the readout, and nothing stored.
        overrides.set_override("TOO-MANY", Uuid::from_u128(0x9999));
        assert_eq!(
            overrides.get_override("TOO-MANY"),
            Uuid::nil(),
            "the refused set stored an entry"
        );
        assert_eq!(overrides.sorted_pairs().len(), MAX_ANIMATION_OVERRIDES);
        assert!(
            ferroan_diag::metrics().contains("region.animation-overrides"),
            "the refused set left no readout"
        );
        // The named removal and the ALL reset work at any count.
        overrides.set_override("STATE001", Uuid::nil());
        assert_eq!(overrides.get_override("STATE001"), Uuid::nil());
        assert_eq!(overrides.get_override("STATE000"), Uuid::from_u128(0x7777));
        assert_eq!(overrides.sorted_pairs().len(), MAX_ANIMATION_OVERRIDES - 1);
        overrides.set_override("ALL", Uuid::nil());
        assert!(
            overrides.sorted_pairs().is_empty(),
            "the ALL reset left entries behind"
        );
    }

    /// The table's own shape: the loader's row count, unique names and
    /// unique ids, in name order. The pin's two dictionaries guarantee the
    /// first two at load — `Add` throws on a duplicate key
    /// (`DefaultAvatarAnimations.cs` 74-75 at Pin10) — and the recording's
    /// `tbl` lines tie every row through the two lookups; this test holds
    /// the shape on Ferroan's side so a mistranscribed row fails before any
    /// section runs.
    #[test]
    fn the_default_animation_table_holds_unique_rows_in_name_order() {
        assert_eq!(
            DEFAULT_ANIMATIONS.len(),
            135,
            "the table is not the loader's row count"
        );
        let names: Vec<&str> = DEFAULT_ANIMATIONS.iter().map(|(name, _)| *name).collect();
        let mut ordered = names.clone();
        ordered.sort_unstable();
        assert_eq!(names, ordered, "the table is not in name order");
        assert!(
            names.windows(2).all(|pair| pair[0] != pair[1]),
            "the table holds a duplicate name"
        );
        let mut ids: Vec<Uuid> = DEFAULT_ANIMATIONS.iter().map(|(_, id)| *id).collect();
        ids.sort_unstable();
        assert!(
            ids.windows(2).all(|pair| pair[0] != pair[1]),
            "the table holds two names under one id"
        );
    }
}
