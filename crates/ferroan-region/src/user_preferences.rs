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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (9544-9554
//     `HandleUserInfoRequest`, whose `else` at 9549-9553 is the whole of the
//     no-subscriber answer; 4453-4468 `SendUserInfoReply`, the three field
//     choices at 4460-4464 and the `AgentID` at 4457, which is the client's own
//     `m_agentId` and not a parameter; 8569 the registration
//     `UserInfoRequest, new(HandleUserInfoRequest, true)`; 1918-1934
//     `GetUserProfileServerURI`)
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//     (449 and 480 the `OnUserInfoRequest` subscription pair, inside the same
//     `Enabled` test the four (261) reads are registered under, and 1515-1533
//     `UserPreferencesRequest`)
//   Source/OpenSim.Framework/UserProfiles.cs (95-101, the `UserPreferences`
//     model: `UserId`, `IMViaEmail`, `Visible` and `EMail`, whose `EMail` is
//     initialised to `string.Empty`)
//   Source/OpenSim.Server.Handlers/Profiles/UserProfilesHandlers.cs (429-455,
//     the service side of the call, whose `-32604` on a failed request is what
//     `JsonRpcRequestManager.cs` 106-111 turns into the `false` 1523 tests)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The handler keeps the module's branches, their order and its answers, every
// exit included: no subscriber answers `(false, true, "")` and not nothing
// (9549-9553), a blank endpoint answers nothing (1517-1519), a call the service
// refused answers nothing (1523-1528, whose log at 1525 and alert at 1526 are
// both commented out at the pin), and a call that answered sends the three
// fields of the **deserialized** model and not of the one that was built (1530)
// — which is what `SendUserInfoReply`'s three choices then encode. What is
// Ferroan's own is recorded in `docs/found/Q921.md`.
// SPDX-License-Identifier: MIT

use super::profile_writes::{Endpoint, Services};
use super::*;
use ferroan_region::profiles::random_json_id;
use ferroan_services::profiles::UserPreferences;

/// The pin's `HandleUserInfoRequest` `else` (`LLClientView.cs` 9549-9553): the
/// three preferences a region with no subscriber answers, and not nothing.
/// `scene_call.rs` holds the same answer for the same case, because the frame
/// holds no profile connector to ask, and this is the one place the pair is
/// written.
pub(super) fn no_subscriber() -> SceneReply {
    SceneReply::UserInfo {
        im_via_email: false,
        visible: true,
        email: String::new(),
    }
}

/// `UserProfileModule.UserPreferencesRequest` (1515-1533), reached from
/// `LLClientView.HandleUserInfoRequest` (9544-9554) on the viewer's (399)
/// `UserInfoRequest`, which the pin registers async at 8569 and so runs on the
/// client's one `m_asyncPacketProcess` engine — the same queue Q860's four (261)
/// reads and Q861's four writes ride, and the one
/// [`ferroan_client::State::request_user_info`] puts this call on.
///
/// The (399) carries no data the handler reads: `HandleUserInfoRequest` takes
/// `Packet _` and passes the client alone, so the asker is the circuit's own
/// agent and the model's `UserId` is that id (1520). Nothing here compares two
/// ids, and the same-agent check `GenericMessage`'s `valid_packet_ids` runs for
/// the (261) reads has nothing to compare on this packet.
///
/// The gate is [`ProfilesClient::subscribed`], the module's `Enabled` **after**
/// `RegionLoaded`'s third disable (363-380), and not its `registered()` — the
/// `Initialise` half alone. This used to read `registered()` and a comment here
/// argued the two agreed on the answer; they do not, and the review of 30
/// December is right that the argument was wrong. With a valid
/// `[UserProfiles] ProfileServiceURL` and no `[Modules] UserManagementModule`
/// class seeded, 373 logs "UserManagementModule not loaded. Profiles Disabled",
/// 374 clears `Enabled` and 375 returns before 378 subscribes `OnNewClient`, so
/// `OnUserInfoRequest` is never registered, `HandleUserInfoRequest` finds it null
/// and takes its `else` at 9551-9552: the fixed `(false, true, "")` goes out and
/// `GetUserProfileServerURI` (1516) never runs. A `registered()` gate let the
/// request past to 1524 and answered the account's own `EMail` — or nothing at all
/// when the service refused. `ProfilesClient::subscribed()`'s own doc records the
/// divergence and why the other eight handlers still read `registered()`.
pub(super) fn user_preferences_request(services: Services, agent: Uuid) -> SceneAnswer {
    // 9546-9548 and 9549-9553: with no subscriber the pin still answers, and
    // what it answers is a fixed pair — `IMViaEMail` false, `DirectoryVisibility`
    // the literal `"default"`, which `SendUserInfoReply` (4461) derives from
    // `visible` true, and an `EMail` the one-argument `Utils.StringToBytes` turns
    // into no bytes at all. A region with no `[UserProfiles] ProfileServiceURL`,
    // or one with a URL and no user-management module, therefore answers the
    // viewer's profile window with three empty preferences rather than with
    // nothing.
    if !services.profiles().subscribed() {
        return SceneAnswer::Ready(Ok(no_subscriber()));
    }
    SceneAnswer::wait(async move {
        // 1516, through 1918-1934: a local sender posts to the module's own
        // `ProfileServerUri` and a foreign one to the URI the user-agent service
        // holds for that account, and a foreign account whose URI could not be
        // read leaves `serverURI` empty. 1517-1519's `IsNullOrWhiteSpace` is the
        // blank test, and it returns before any packet.
        let target = match services.endpoint(agent).await {
            Endpoint::Local => None,
            Endpoint::Foreign(uri) => Some(uri),
            Endpoint::Blank => return Ok(SceneReply::Missing),
        };
        // 1520-1521: the model is built with the asker's own id and nothing else.
        // `Visible` and `IMViaEmail` take their type's default and `EMail` the
        // `string.Empty` of `UserProfiles.cs` 99, and the serializer drops a
        // member carrying its type's default, so what goes out on the wire is the
        // `UserId` alone — the shape
        // `crates/ferroan-services/src/profiles/wire/members.rs` 487-516's
        // `to_osd` produces for the same four fields.
        let asked = UserPreferences {
            user_id: agent,
            ..UserPreferences::new()
        };
        // 1523: `JsonRpcRequest` answers `false` on an `error` member
        // (`JsonRpcRequestManager.cs` 106-111 and 174-180), and 1524-1528
        // returns with no packet. The log at 1525 and the alert at 1526 are both
        // commented out at the pin, so this row sends nothing and says nothing,
        // which is also what a blank endpoint above does.
        match services
            .profiles()
            .request_members_to(
                target.as_deref(),
                "user_preferences_request",
                &asked,
                &random_json_id(),
            )
            .await
        {
            // 1530 casts the object back, so the three fields are the ones the
            // service answered and not the ones the request carried: the request
            // carried a `UserId` and two defaults, and the reply carries the
            // account's real preferences.
            Ok(answered) => Ok(SceneReply::UserInfo {
                im_via_email: answered.im_via_email,
                visible: answered.visible,
                email: answered.email,
            }),
            Err(_) => Ok(SceneReply::Missing),
        }
    })
}
