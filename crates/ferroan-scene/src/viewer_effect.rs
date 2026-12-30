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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//     (ProcessViewerEffect 493-529, ShouldSendDiscardableEffect 531-534)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (ForEachScenePresence 1472-1488)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse.EffectType, the pin's UtopiaSkye.OpenMetaverse 1.2.9
//     assembly — Beam 7, LookAt 14. The enum is not in the pin's source tree;
//     REFERENCES.md lists libopenmetaverse
//     a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b as the OpenMetaverse build
//     Tranquillity ships, and the two values were read off that assembly.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `ViewerEffect`, the beams a builder's edit tool leaves and the marker
//! another avatar's name points at.
//!
//! One viewer sends the packet and the other viewers near the sender see the
//! effect. The pin's walk is [`ProcessViewerEffect`]
//! (`Scene.PacketHandlers.cs` 493-529), reached from
//! `LLClientView.HandleViewerEffect` (9026-9048) through the `OnViewerEffect`
//! event `Scene` subscribes at `Scene.cs` 3720, and its reply is
//! `LLClientView.SendViewerEffect` (3367-3378) on the `Task` category.
//!
//! Two rules decide who is served, and both live here rather than in the
//! frame's walk so a test can read them without a scene:
//!
//! - **The discardable test** (496, 509-510). An effect is discardable when a
//!   viewer may drop it, and the whole packet is discardable only when every
//!   effect in it is a [`BEAM`] or a [`LOOK_AT`]. The flag starts true and one
//!   effect of any other type clears it, so a single non-discardable effect
//!   makes every beam in that same packet go to everyone.
//! - **The distance test** ([`within_10_metres_squared`], 531-534). A
//!   discardable packet reaches a viewer only when that viewer's *camera* is
//!   within 100 square metres of the *sender's* body. The two sides are not
//!   interchangeable: the pin's first argument is the recipient's
//!   `CameraPosition` and its second the sender's `AbsolutePosition`.
//!
//! The sender is never served, however near it is — `sp.ControllingClient.AgentId
//! != remoteClient.AgentId` at 517.
//!
//! The blocks themselves are the pin's own and are not redefined here:
//! `HandleViewerEffect` copies each `EffectBlock`'s six fields into a
//! `ViewerEffectEventHandlerArg` (9036-9044) and `ProcessViewerEffect` copies
//! them back out into a fresh block (500-507), field for field and in the same
//! order, so the array the recipients read is the array the sender wrote. The
//! port moves the decoded blocks into the reply and holds them once behind an
//! `Arc`, the pin's one `effectBlockArray` (497) handed to every recipient at
//! 523.

/// `OpenMetaverse.EffectType.Beam`: the line a builder's edit tool leaves.
pub const BEAM: u8 = 7;

/// `OpenMetaverse.EffectType.LookAt`: the marker another avatar's name points
/// at. With [`BEAM`] these are the two discardable types, 509.
pub const LOOK_AT: u8 = 14;

/// One `ViewerEffectPacket.EffectBlock` — the block's six fields under the
/// names the template gives them (`message_template.msg` 8495-8501). This is
/// the type the circuit's post, the frame's walk and the reply all speak, so
/// the pin's copy into a `ViewerEffectEventHandlerArg` (9036-9044) and its copy
/// back out (500-507) are one move here and cannot drop a field.
pub type Block = ferroan_protocol::msgs::viewer_effect::Effect;

/// The square-metre bound `ShouldSendDiscardableEffect` 533 compares against:
/// `Vector3.DistanceSquared(...) < 100`, ten metres, strict.
pub const SERVED_SQUARED: f32 = 100.0;

/// `ProcessViewerEffect` 496-510: whether the whole packet is discardable.
///
/// An empty packet is discardable, the flag's own initial value: the pin's
/// `foreach` runs no iteration, leaves the flag true and still calls
/// `SendViewerEffect` with a zero-length array (523).
pub fn discardable(effects: &[Block]) -> bool {
    effects
        .iter()
        .all(|effect| effect.type_ == BEAM || effect.type_ == LOOK_AT)
}

/// `ShouldSendDiscardableEffect` 531-534:
/// `Vector3.DistanceSquared(other.CameraPosition, thisClient.SceneAgent.AbsolutePosition) < 100`.
///
/// The arguments are in the pin's order — the recipient's camera against the
/// sender's body — and the comparison is strict, so a viewer exactly ten metres
/// from the sender is not served. [`crate::sound::distance_squared`] is the
/// pinned `Vector3.DistanceSquared`, in `float`.
///
/// The walk asks this only about a discardable packet; an undiscardable one is
/// served to every other viewer with no distance test at all (519-520,
/// `!discardableEffects ||`).
pub fn within_10_metres_squared(recipient_camera: [f32; 3], sender_position: [f32; 3]) -> bool {
    crate::sound::distance_squared(recipient_camera, sender_position) < SERVED_SQUARED
}

/// The reply one served viewer gets: the sender's blocks over a fresh packet,
/// as `SendViewerEffect` 3367-3378 builds it.
///
/// The pin takes the packet from `PacketPool.Instance.GetPacket` and leaves the
/// two `AgentData` assignments commented out (3371-3372), so nothing of the
/// sender's identity goes out and the circuit stamps no session either. The pool
/// cannot hand back a stale one for this type: `ReturnPacket` (195-229) names
/// four types and returns immediately for every other, `ViewerEffect` among
/// them, so nothing of this type ever enters the pool and `GetPacket` (112-142)
/// always takes its `!pool.ContainsKey(type)` branch and builds fresh (123,
/// 128). Ferroan builds a fresh packet too, so the zeros both sides send are the
/// pin's own answer and not a divergence — and they are the one field no viewer
/// reads.
pub fn reply(effects: &[Block]) -> ferroan_protocol::msgs::ViewerEffect {
    ferroan_protocol::msgs::ViewerEffect {
        effect: effects.to_vec(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// One block of the given type. The other five fields are the ones the
    /// pin's recorded packet carries, so a test that reads a block back can
    /// compare the whole thing rather than the type byte alone.
    fn block(type_: u8) -> Block {
        Block {
            id: Uuid::from_u128(11),
            agent_id: Uuid::from_u128(12),
            type_,
            duration: 1.5,
            color: vec![0xa5, 0xa5, 0xa5, 0xa5],
            type_data: vec![0x03, 0x11, 0x22, 0x33],
        }
    }

    /// A type byte that is neither discardable type: the one the pin's recorded
    /// `ViewerEffect` fixture carries (`fixtures/oracle/packet/ViewerEffect.bin`),
    /// which is not one of the two 509 names and so stands for every other type
    /// a viewer can send.
    const OTHER: u8 = 42;

    /// 509: the flag is true only while every effect in the packet is a beam
    /// or a look-at.
    #[test]
    fn a_packet_of_only_beams_and_look_ats_is_discardable() {
        assert!(discardable(&[]), "the pin's flag starts true");
        assert!(discardable(&[block(BEAM)]));
        assert!(discardable(&[block(LOOK_AT)]));
        assert!(discardable(&[block(BEAM), block(LOOK_AT), block(BEAM)]));
    }

    /// 509-510: one effect of any other type clears the flag for the whole
    /// packet, so the beams sharing it with that effect go to everyone too.
    #[test]
    fn one_effect_of_another_type_clears_the_flag_for_the_whole_packet() {
        assert!(!discardable(&[block(OTHER)]));
        assert!(!discardable(&[block(BEAM), block(OTHER)]));
        assert!(!discardable(&[block(OTHER), block(BEAM)]));
        assert!(!discardable(&[
            block(BEAM),
            block(LOOK_AT),
            block(OTHER),
            block(BEAM)
        ]));
    }

    /// 533: `DistanceSquared(...) < 100`, strict. A viewer exactly ten metres
    /// from the sender is not served, and one metre nearer is.
    #[test]
    fn the_distance_test_is_strict_at_ten_metres() {
        let sender = [128.0f32, 128.0, 25.0];
        assert!(within_10_metres_squared(sender, sender), "on top of it");
        // The 3-4-5 triple: three metres along X and four along Y, so five.
        assert!(within_10_metres_squared([131.0, 132.0, 25.0], sender));
        assert!(
            !within_10_metres_squared([138.0, 128.0, 25.0], sender),
            "exactly ten metres is the bound, and the bound is strict"
        );
        assert!(!within_10_metres_squared([138.000_1, 128.0, 25.0], sender));
        assert!(!within_10_metres_squared([228.0, 128.0, 25.0], sender));
    }

    /// The test reads the two points it is given and nothing else: a body at
    /// the sender's own position is served and one a kilometre away is not, so
    /// a port that compared against a fixed point or ignored an argument fails.
    ///
    /// `Vector3.DistanceSquared` is symmetric, so no test of this function can
    /// witness *which* of the four points the walk passes — the recipient's
    /// camera against the sender's body, rather than their two bodies or their
    /// two cameras. `frame::tests::viewer_effect` witnesses that, by placing
    /// the four points so the two readings disagree.
    #[test]
    fn the_distance_test_compares_the_two_points_it_is_given() {
        assert!(within_10_metres_squared([0.0, 0.0, 0.0], [9.0, 0.0, 0.0]));
        assert!(!within_10_metres_squared([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]));
        // Each axis on its own, so a port that dropped one cannot pass.
        assert!(within_10_metres_squared([0.0, 0.0, 0.0], [0.0, 9.0, 0.0]));
        assert!(!within_10_metres_squared([0.0, 0.0, 0.0], [0.0, 10.0, 0.0]));
        assert!(within_10_metres_squared([0.0, 0.0, 0.0], [0.0, 0.0, 9.0]));
        assert!(!within_10_metres_squared([0.0, 0.0, 0.0], [0.0, 0.0, 10.0]));
    }

    /// 523: the reply carries the sender's blocks in packet order and no
    /// identity — the pin's two `AgentData` assignments are commented out
    /// (3371-3372), so both uuids go out as zeros however the sender's were
    /// filled in.
    #[test]
    fn the_reply_carries_the_blocks_and_no_identity() {
        let blocks = vec![block(BEAM), block(LOOK_AT)];
        let packet = reply(&blocks);
        assert_eq!(packet.effect, blocks, "the blocks came back changed");
        assert_eq!(packet.agent_data.agent_id, Uuid::nil());
        assert_eq!(packet.agent_data.session_id, Uuid::nil());
        assert!(reply(&[]).effect.is_empty());
    }
}
