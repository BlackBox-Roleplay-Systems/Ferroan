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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (4453-4468
//     `SendUserInfoReply`, whose three field choices are at 4460-4464 and whose
//     `AgentID` at 4457 is the client's own `m_agentId`; 8569 the registration
//     `UserInfoRequest, new(HandleUserInfoRequest, true)`, the `true` being what
//     puts the handler on `m_asyncPacketProcess` at 555; 9544-9554
//     `HandleUserInfoRequest`, read for the one field it does not read)
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//     (1515-1533 `UserPreferencesRequest`, the caller of the reply above)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse.Types/UtilsConversions.cs (the two `StringToBytes` overloads;
//     the one argument this file's `EMail` goes through caps nothing)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The reply is written field for field in the pin's order, and the two strings
// through the same overload the pin calls: `DirectoryVisibility` from the
// six- or seven-byte literal 4461 derives from `visible`, and `EMail` from the
// one-argument `Utils.StringToBytes(email)` at 4463. What is Ferroan's own is
// the email's bound and its readout, recorded under
// `docs/limits/client.user-info-email-bytes.md` and in `docs/found/Q921.md`.
// SPDX-License-Identifier: MIT

use super::*;

use ferroan_protocol::string_to_bytes_uncapped;
use ferroan_protocol::string_to_bytes_uncapped_within;

/// The `EMail` field's own width. `UserInfoReply`'s `UserData.EMail` is
/// `Variable 2` in `message_template.msg` (8630-8633), so `Writer::var2` writes a
/// little-endian u16 length and the field carries at most 65535 bytes whatever
/// the array behind it holds.
const USER_INFO_EMAIL_MAX: usize = 65535;

impl State {
    /// One (399) `UserInfoRequest`: the scene call its packet decoded to, onto
    /// this circuit's queue for the one worker. The pin registers the packet
    /// async at `LLClientView.cs` 8569, so `HandleUserInfoRequest` (9544-9554)
    /// runs on the client's `m_asyncPacketProcess` engine (555) and not on the
    /// packet thread — the same queue Q860's four (261) reads and Q861's four
    /// writes ride, with the same bound and the same one-at-a-time order, and a
    /// flood of one cannot overtake the other.
    ///
    /// The packet's two ids are not read here. `HandleUserInfoRequest` takes
    /// `Packet _` and passes the client alone, and the region's handler asks for
    /// the circuit's own agent, so nothing in this row compares two ids; the
    /// same-agent check `Packet.ValidIDs` runs for the packet still applies and
    /// still happens before the decode arm.
    pub(super) fn request_user_info(&mut self) -> Result<(), CircuitError> {
        self.enqueue_profile_job(SceneCall::UserInfoRequest)
    }

    /// `LLClientView.SendUserInfoReply` (4453-4468): one (400) carrying the
    /// viewer's own `AgentID` (4457) and the three preferences
    /// `UserProfileModule.UserPreferencesRequest` (1532) hands it.
    ///
    /// `AgentID` is the circuit's agent and not a field of the answer: the pin
    /// writes `m_agentId`, the id the circuit logged in with, and the module
    /// passes no id at all. A profile window therefore always shows the asker's
    /// own three preferences, and the (399) carries no target to ask about.
    ///
    /// `DirectoryVisibility` is `Variable 1` and the two literals 4461 can
    /// produce are six and seven bytes, so the one-argument overload cannot
    /// overflow it and no bound is owed: the cut would never fire, and a bound
    /// whose report can never be reached is a bound that proves nothing.
    /// `EMail` is `Variable 2` and its text comes from the profile service, so
    /// it is bounded and reported under [`ferroan_diag::CLIENT_USER_INFO_EMAIL_BYTES`].
    pub(super) fn send_user_info_reply(
        &mut self,
        expect: &CircuitExpect,
        im_via_email: bool,
        visible: bool,
        email: &str,
    ) -> Result<(), CircuitError> {
        let mut reply = UserInfoReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.user_data.im_via_e_mail = im_via_email;
        reply.user_data.directory_visibility =
            string_to_bytes_uncapped(if visible { "default" } else { "hidden" });
        reply.user_data.e_mail = user_info_email(email);
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }
}

/// The `EMail` of 4463: the one-argument `Utils.StringToBytes`, which sizes its
/// array from the caller's whole text and caps nothing, narrowed to the width
/// `Variable 2` gives the field and reported when the narrowing bites.
///
/// The narrowing changes the allocation and not the wire. `Writer::var2` writes
/// `min(len, 65535)` as the count and then that many bytes, so an array of 70000
/// and the first 65535 of it put the same bytes on the wire; below the width the
/// two agree whole. A text of 65535 bytes or more with no U+0000 in it is the
/// only input that differs from the pin, and there the pin casts a length past
/// u16 and writes a truncated count over a longer array — the same class of
/// mismatch TB354 records for `Variable 1` and `RegionInfo.SimName`. This row
/// cuts and reports rather than reproducing it, which is the decision AGENTS.md
/// §1 asks to be recorded, and no account's email is within four orders of
/// magnitude of the width.
fn user_info_email(email: &str) -> Vec<u8> {
    if email.is_empty() {
        return Vec::new();
    }
    let bytes = email.as_bytes();
    let content = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    // The array the one-argument rule would allocate is `bytes.len() + 1`, and a
    // text that stops at a leading U+0000 allocates none at all
    // (`string_to_bytes_uncapped_within` answers empty for it), so neither is a
    // cut and neither is reported.
    if content > 0 && bytes.len() + 1 > USER_INFO_EMAIL_MAX {
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: ferroan_diag::CLIENT_USER_INFO_EMAIL_BYTES,
            kind: ferroan_diag::Kind::Hard,
            configured: USER_INFO_EMAIL_MAX as u64,
            observed: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            action: ferroan_diag::Action::Truncate,
            route: "profiles",
            agent_id: None,
        });
    }
    string_to_bytes_uncapped_within(email, USER_INFO_EMAIL_MAX)
}
