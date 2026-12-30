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
//   OpenMetaverse.InstantMessageDialog, measured by reflection on the UtopiaSkye.OpenMetaverse 1.2.9 assembly the pin links (version 1.2.0.0), whose source is not copied; the pin declares no InstantMessageDialog.cs and no file of that name is under its Source/ (see the note on each constant, and notice/q914-friends-module-and-connector.md)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (HandlerImprovedInstantMessage 9126-9149; HandlerAcceptFriendship 9151-9167; HandlerDeclineFriendship 9169-9173)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The friendship dialogs and the offer packet (Q914), which is the shape Q753
//! put the group chat session's four in: the constants and the packet live on
//! the circuit's side, because the circuit is what reads a dialog off a packet
//! and the region is what answers one. [`crate::group_chat`] holds
//! `DIALOG_SESSION_ADD` and its `Packet` for the same reason.
//!
//! The three doors live in `crates/ferroan-region/src/friends.rs`, which ports
//! `FriendsModule` (`FriendsModule.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`); this file carries only what both
//! sides have to agree on.

/// `InstantMessageDialog.FriendshipOffered`: 38.
///
/// Measured by reflecting the deployed enumeration rather than read from a
/// name, the rule `crates/ferroan-client/README.md` gives for this one:
/// `OpenMetaverse.InstantMessageDialog` in the `UtopiaSkye.OpenMetaverse` 1.2.9
/// package the pin links (assembly version 1.2.0.0) is a `Byte` enum of 40
/// members and these are three of them. The enum stops at 42 (`StopTyping`), so
/// **there is no `FriendshipTerminated`** — which is why
/// `FriendsModule.LocalFriendshipTerminated` (1012-1026) sends the friend a
/// `TerminateFriendship` packet and not a message, and why Q914's first part
/// stops short of that door.
pub const DIALOG_FRIENDSHIP_OFFERED: u8 = 38;
/// `InstantMessageDialog.FriendshipAccepted`: 39, measured as above.
/// `FriendsModule.LocalFriendshipApproved` (980) writes it.
pub const DIALOG_FRIENDSHIP_ACCEPTED: u8 = 39;
/// `InstantMessageDialog.FriendshipDeclined`: 40, measured as above.
/// `FriendsModule.LocalFriendshipDenied` (1003) writes it.
pub const DIALOG_FRIENDSHIP_DECLINED: u8 = 40;

/// One `ImprovedInstantMessage` (254) carrying a friendship offer, as
/// `HandlerImprovedInstantMessage` (`LLClientView.cs` 9126-9149 at Pin10) builds
/// its `GridInstantMessage` from the packet's two blocks and
/// `FriendsModule.OnInstantMessage` (667-696) reads it.
///
/// `MessageBlock.ID` and `MessageBlock.FromAgentName` are **not** here, and the
/// reason is `ForwardFriendshipOffer` (698-726), which overwrites both before
/// anything reads them: 702 puts the offerer's own id in the session — the hack
/// the pin's comment at 700-701 describes, "so that we don't have to keep state
/// (transactionID/imSessionID)" — and 703 replaces the name with the account
/// service's answer for the offerer. A packet that carried either would carry a
/// value one of which is always overwritten.
///
/// The three fields the pin's scene constructor stamps
/// (`GridInstantMessage.cs` 95-102) are the region's to read and are not here,
/// as they are not for the group chat packet either.
#[derive(Clone, Debug)]
pub struct Packet {
    /// `AgentData.AgentID` (9136): the offerer. The circuit's own same-agent
    /// check ran on it before this arm, as it does for every message
    /// `Packet.ValidIDs` covers.
    pub from_agent: uuid::Uuid,
    /// `MessageBlock.ToAgentID` (9138): the one the offer is raised to.
    pub to_agent: uuid::Uuid,
    /// `Utils.BytesToString(MessageBlock.Message)` (9133): the offer's text,
    /// which keeps an embedded NUL and drops one trailing one.
    pub message: String,
    /// `MessageBlock.FromGroup` (9140).
    pub from_group: bool,
    /// `MessageBlock.Offline != 0` (9143), as the constructor's `bool`
    /// (`GridInstantMessage.cs` 88-91) takes it: a byte above 1 forwards as 1
    /// and the raw byte never reaches the wire.
    pub offline: u8,
    /// `MessageBlock.Position` (9144).
    pub position: [f32; 3],
    /// `MessageBlock.BinaryBucket` (9145).
    pub bucket: Vec<u8>,
}
