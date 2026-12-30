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
// Ported to Rust for Ferroan from:
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (HandlerImprovedInstantMessage 9126-9149 and its registration 8546; HandlerAcceptFriendship 9151-9167 and its registration 8547; HandlerDeclineFriendship 9169-9173 and its registration 8548)
//   Source/OpenSim.Region.CoreModules/Avatar/Friends/FriendsModule.cs (OnInstantMessage 667-696; OnApproveFriendRequest 734-738; OnDenyFriendRequest 775-802)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q914's three doors on the circuit's side: the offer a viewer raises as an
//! instant message, and the accept and the decline that answer it.
//!
//! The same rule the comment above Q758's, Q862's and Q860's rows gives for
//! their bridges applies here — the declarations, the packet arms in the decode
//! chain and the serve loop's select arm are the whole of `circuit.rs`'s edit,
//! and this file is where the row's own methods land. It adds nothing to the
//! engine: all three packets are registered **async** at the pin
//! (`LLClientView.cs` 8546-8548, each `new(handler, true)`), so each runs on the
//! client's `m_asyncPacketProcess` engine and not on the packet thread, and
//! [`State::request_generic_bridge`] in [`super::circuit_presence`] is the one
//! queue and worker this circuit already gives that engine. Q862's row published
//! the admitted-job cap on it as `client.generic-requests`; these three doors are
//! jobs on the same engine under the same cap, and the entry says so.
//!
//! The doors themselves are the region's:
//! `crates/ferroan-region/src/friends.rs` ports `FriendsModule` and the three
//! `Local*` methods its doors answer, and the login-scene closure in
//! `crates/ferroan-region/src/circuit_dispatch.rs` is what calls them.

use super::*;

impl State {
    /// `HandlerImprovedInstantMessage`'s friendship arm (Q914):
    /// `FriendsModule.OnInstantMessage` (667-696 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) for a message whose dialog is
    /// [`DIALOG_FRIENDSHIP_OFFERED`] (38).
    ///
    /// One post for the whole packet. The handler returns `void` and the two
    /// things it can send — the alert at 684 and the message at 966 — both go
    /// out through the frame, so the region answers [`SceneReply::Applied`] and
    /// the extractor below returns nothing for it.
    ///
    /// `from_agent` is `expect.agent_id` and not `AgentData.AgentID`, for the
    /// reason the group chat arm at the (254) decoder gives: `valid_packet_ids`
    /// already matched the packet's own agent id against this circuit, and the
    /// region reads the id the pin's `HandlerImprovedInstantMessage` put in
    /// `im.fromAgentID` (9136), which is that same value. `to_agent` is
    /// `MessageBlock.ToAgentID` (9138) and is a field a sender can put anything
    /// in, as it is at the pin.
    pub(super) fn request_friendship_offer(
        &mut self,
        expect: &CircuitExpect,
        block: &ferroan_protocol::msgs::improved_instant_message::MessageBlock,
    ) -> Result<(), CircuitError> {
        let packet = crate::friends::Packet {
            from_agent: expect.agent_id,
            to_agent: block.to_agent_id,
            // `Utils.BytesToString` (9133), which keeps an embedded NUL and
            // drops one trailing one, the same read the inventory and group
            // chat arms make.
            message: message_str(&block.message),
            from_group: block.from_group,
            // `MessageBlock.Offline != 0` (9143) handed to the constructor's
            // `bool` (`GridInstantMessage.cs` 88-91), so a byte above 1
            // forwards as 1.
            offline: u8::from(block.offline != 0),
            position: block.position.to_array(),
            bucket: block.binary_bucket.clone(),
        };
        self.request_friendship(expect, SceneCall::FriendshipOffer(packet))
    }

    /// `HandlerAcceptFriendship` (Q914), `LLClientView.cs` 9151-9167: the
    /// packet's `TransactionBlock.TransactionID` and nothing else.
    ///
    /// The `FolderData` walk at 9161-9164 collects a `List<UUID>` with no cap and
    /// hands it to `OnApproveFriendRequest`, whose parameter is named
    /// `callingCardFolders` (`FriendsModule.cs` 734) and whose body passes it to
    /// nothing: `AddFriendship` (740-773) reads only `client.AgentId` and
    /// `friendID`, and the calling card it makes at 745 is
    /// `ccm?.CreateCallingCard(client.AgentId, friendID, UUID.Zero)` — the folders
    /// are not an argument to it. A Ferroan region registers no
    /// `ICallingCardModule`, so the null-conditional call is a no-op and the list
    /// has no reader here either. The count is the wire format's and not a bound:
    /// `FolderData` is a variable block list whose count is one byte, so a packet
    /// holds at most 255 of them.
    ///
    /// The field is the transaction id and the parameter it fills is named
    /// `friendID`. The delegate between them is declared
    /// `FriendActionDelegate(IClientAPI remoteClient, UUID transactionID, List<UUID>
    /// callingCardFolders)` (`IClientAPI.cs` 304-305), so the value the module
    /// stores as the friend is the packet's transaction field; `docs/found/Q914.md`
    /// records the two names disagreeing at the pin.
    pub(super) fn request_friendship_accept(
        &mut self,
        expect: &CircuitExpect,
        friend: Uuid,
    ) -> Result<(), CircuitError> {
        self.request_friendship(expect, SceneCall::FriendshipAccept { friend })
    }

    /// `HandlerDeclineFriendship` (Q914), `LLClientView.cs` 9169-9173: the same
    /// field, and `null` for the folders the accept's handler collects.
    pub(super) fn request_friendship_decline(
        &mut self,
        expect: &CircuitExpect,
        friend: Uuid,
    ) -> Result<(), CircuitError> {
        self.request_friendship(expect, SceneCall::FriendshipDecline { friend })
    }

    /// One post onto this circuit's queue, and the way its answer becomes a
    /// packet.
    ///
    /// The extractor is [`State::request_online_notification`]'s and not a copy
    /// of it, because the answer these three doors need is the same one:
    /// `AddFriendship`'s `client.SendAgentOnline(new UUID[] { friendID })` (757)
    /// is a (322) carrying one id, which is the shape
    /// [`SceneReply::PresenceNotifications`] carries and which
    /// [`State::apply_generic_answer`] already writes through
    /// `LLClientView.SendAgentOnline` (3446-3462). The offer and the decline
    /// answer `Applied` and empty lists, so both guards at 142-145 hold their
    /// sends back and the viewer hears nothing, which is what the pin's two
    /// `void` handlers give.
    ///
    /// A region that answers `Missing` — the module is not loaded, or the frame
    /// refused the post — is the pin's own nothing: `OnInstantMessage` and
    /// `OnDenyFriendRequest` raise no event when `OnNewClient` (352-373) never
    /// ran, and `AddFriendship`'s send is inside the branch that found the friend
    /// here.
    fn request_friendship(
        &mut self,
        expect: &CircuitExpect,
        call: SceneCall,
    ) -> Result<(), CircuitError> {
        self.request_generic_bridge(expect, call, |result| match result {
            Ok(SceneReply::PresenceNotifications(notices)) => {
                Some(GenericAnswer::PresenceNotifications(notices))
            }
            _ => None,
        })
    }
}
