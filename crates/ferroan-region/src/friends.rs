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
//   Source/OpenSim.Region.CoreModules/Avatar/Friends/FriendsModule.cs (UserFriendData 53-69; m_Friends 86; OnNewClient 352-373; CacheFriends 383-406; OnClientClosed 408-427; LocateClientObject 574-587; OnInstantMessage 667-696; ForwardFriendshipOffer 698-726; GetFriendshipRequesterName 728-732; OnApproveFriendRequest 734-738; AddFriendship 740-773; OnDenyFriendRequest 775-802; LocalFriendshipOffered 960-971; LocalFriendshipApproved 973-994; LocalFriendshipDenied 996-1010; GetFriendsFromCache 1079-1088; GetFriend 948-956; UpdateLocalCache 1096-1109; GetFriendsFromService 1111-1114; RecacheFriends 1116-1125; AreFriendsCached 1127-1131; StoreBackwards 1139-1142; StoreFriendships 1144-1148; DeleteFriendship 1150-1155)
//   Source/OpenSim.Services.Connectors/Friends/FriendsServicesConnector.cs (Initialise 62-81; GetFriends 86-94; GetFriends 96-104; the shared GetFriends 106-156; StoreFriend 158-196; Delete 198-206; Delete 208-216; Delete 218-250)
//   Source/OpenSim.Services.Interfaces/IFriendsService.cs (FriendInfo's dictionary constructor 51-66)
//   Source/OpenSim.Framework/GridInstantMessage.cs (the twelve-argument constructor 74-103 and the eight-argument one 105-112)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (HandlerImprovedInstantMessage 9126-9149; SendAgentAlertMessage 3232-3244; SendInstantMessage 1167-1256; SendAgentOnline 3446-3462; Name 451)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's friends module (Q914): the friendship offer a viewer raises as
//! an instant message, and the accept and the decline that answer it.
//!
//! [`FriendsModule`] (`FriendsModule.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) is one of the pin's shared
//! region modules and subscribes four scene events at `AddRegion` (202-216)
//! and six per client at `OnNewClient` (352-373). Three of those six
//! are the doors this file ports, in the order Q914's brief gives them:
//!
//! | door | pin | the packet that reaches it |
//! | --- | --- | --- |
//! | the offer | `OnInstantMessage` (667-696) | `ImprovedInstantMessage` (19) whose `MessageBlock.Dialog` is 38 |
//! | the accept | `OnApproveFriendRequest` (734-738) → `AddFriendship` (740-773) | `AcceptFriendship` (297) |
//! | the decline | `OnDenyFriendRequest` (775-802) | `DeclineFriendship` (298) |
//!
//! The other two — `OnTerminateFriendship` → `RemoveFriendship` (804-832) and
//! `OnGrantUserRights` → `GrantRights` (891-946) — are **not** here, and the
//! reason is one thing rather than two: each of them answers the *friend*, who
//! is a second viewer on a second circuit, with a packet the frame's feed
//! carries no variant for. `LocalFriendshipTerminated` (1012-1026) sends the
//! friend a `TerminateFriendship` (300) and `LocalGrantRights` (1028-1054)
//! sends them `AgentOnline`/`AgentOffline` (322/323) and a `ChangeUserRights`
//! (321). The sixth, `OnFindAgent` → `FindFriend` (834-889), is not here either;
//! it answers the *requester* rather than the friend, so the reason above does
//! not reach it, and it is a search rather than a notification. An instant
//! message needs no such variant — [`TerrainFrame::send_instant_message`]
//! already carries one to a named agent, which is how
//! [`crate::instant_message_door`] and [`crate::group_chat`] reach a viewer that
//! is not the caller — so the three doors above are whole and the two below
//! would need a send the frame does not expose. Q914's brief names that split.
//!
//! # What a door reaches
//!
//! Every one of the three runs off the frame thread, on the shape
//! [`crate::presence_bridge`] set for Q862 and [`crate::group_bridge`] before
//! it: the login-scene closure answers a [`SceneAnswer::wait`], the friends
//! service is asked from that task, and the packets the pin's client sends go
//! out either through the answer (a 322 on the caller's own circuit) or through
//! the frame (an instant message to the friend, an agent alert to the caller).
//! D39 keeps the frame thread off both an HTTP call and a wait on one.
//!
//! # The cache
//!
//! `m_Friends` (86) is a per-region dictionary of each seated agent's friend
//! list with a refcount, filled synchronously at `OnNewClient` (372) — the pin's
//! own comment at 365-371 says why it is not async, and [`FriendsCache::begin`]
//! keeps the reason: a door that read the list before it arrived would answer
//! from an empty one. [`FriendsCache`] is that dictionary. The lock the pin
//! holds across `GetFriendsFromService` (1123) cannot be held across an `await`
//! here, so the fetch happens between two holds. The window that opens is not
//! the one a reader might expect: a second call for an agent the cache does not
//! yet hold finds the entry the first call inserted, raises the refcount and
//! answers `false` without fetching, so it reads a still empty list where the
//! pin's second caller blocks on the lock and then sees the filled one. That is
//! `CacheFriends`' own contract (383-406) and what a child agent's arrival does,
//! and [`FriendsCache::begin`] keeps it; what closes the window is the fill at
//! arrival, not anything a door can do.
//!
//! # What is not here
//!
//! - **The cross-region leg.** `ForwardFriendshipOffer` (710-720),
//!   `AddFriendship` (762-770), `OnDenyFriendRequest` (789-797) and
//!   `RemoveFriendship` (822-829) each fall through to
//!   `PresenceService.GetAgents` and then to `FriendsSimConnector`'s
//!   `friendship_offered`/`_approved`/`_denied`/`_terminated` forms when the
//!   friend holds no presence here. [`crate::presence_bridge`] shows the
//!   presence half is reachable; the forward half needs
//!   `GridService.GetRegionByUUID` and a connector that posts to the *other
//!   region's* server URI, and Q914's brief makes "both avatars in one region"
//!   the first part. A friend who is not here is therefore counted and the
//!   message dropped, which [`Outcome`] reports rather than hides. On the accept
//!   the drop is wider than the message: when the friend holds presence on
//!   another region the pin sends the **acceptor** a (322) of their own at 770,
//!   and [`Outcome::NotHere`] carries no notices, so the acceptor hears nothing
//!   on the one path where it would have.
//! - **The calling-card trio** (`OfferCallingCard` 301, `AcceptCallingCard`
//!   302, `DeclineCallingCard` 303, `CallingCardModule.cs`). `AddFriendship`'s
//!   `ccm?.CreateCallingCard` (745) is a null-conditional call and a
//!   Ferroan region registers no `ICallingCardModule`, so it is a no-op here —
//!   faithful to a region that does not load that module and a narrowing
//!   against a stock pin that does.
//! - **The login-time paths.** `SendFriendsOnlineIfNeeded` (452-500),
//!   `StatusChange` (594-621) and `OnMakeRootAgent` (335-350) are the online
//!   notices a friend list owes at login, and they belong with the
//!   `requestonlinenotification` route Q862 built.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ferroan_client::friends::{
    DIALOG_FRIENDSHIP_ACCEPTED, DIALOG_FRIENDSHIP_DECLINED, DIALOG_FRIENDSHIP_OFFERED, Packet,
};
use ferroan_client::{SceneAnswer, ScenePresenceNotifications, SceneReply};
use ferroan_config::Config;
use ferroan_http::{Field, FieldMap};
use ferroan_scene::TerrainFrame;
use ferroan_scene::instant_message::{OutboundMessage, viewer_message};
use uuid::Uuid;

use crate::config::{RegionConfigError, check_uri, value};
use crate::grid::{service_fields, service_form_text};

// The three dialogs live on the circuit's side, as the group chat session's four
// do (`crate::group_chat`), because the circuit is what reads a dialog off a
// packet: `ferroan_client::friends::DIALOG_FRIENDSHIP_OFFERED` (38),
// `_ACCEPTED` (39) and `_DECLINED` (40), each measured by reflecting the
// deployed `OpenMetaverse.InstantMessageDialog` rather than read from a name.
// That enum stops at 42 (`StopTyping`), so **there is no `FriendshipTerminated`**
// — which is why `LocalFriendshipTerminated` (1012-1026) sends the friend a
// `TerminateFriendship` packet and not a message.

/// `FriendRights.CanSeeOnline`: 1, measured on the same assembly
/// (`OpenMetaverse.FriendRights`, an `Int32` enum of four). The other three are
/// `None` 0, `CanSeeOnMap` 2 and `CanModifyObjects` 4.
pub const FRIEND_RIGHTS_CAN_SEE_ONLINE: i32 = 1;
/// `FriendRights.None`: 0, measured as above. `StoreBackwards` (1139-1142)
/// writes the backwards half of an offer with it, the pin's comment at 689-690
/// giving the reason: the relation is stored "in case the other is not online",
/// and it carries no rights until the offerer accepts and `StoreFriendships`
/// (1144-1148) writes both halves with `CanSeeOnline`.
///
/// The backwards row is what makes an offer visible to the one it was sent to.
/// The store answers `TheirFlags` from the *reverse* row and from nothing else
/// (`crates/ferroan-services/src/friends/store.rs` 134, the pin's own join), so
/// after `StoreBackwards` the offerer appears on the friend's list with
/// `their_flags == -1` — no reverse row yet — and that is the mark
/// `SendFriendsOnlineIfNeeded` (473-476) and `StatusChange` (603-605) read as an
/// outstanding offer and re-send at login.
pub const FRIEND_RIGHTS_NONE: i32 = 0;

/// `FriendsModule.cs` 684, the alert a viewer gets for offering someone who is
/// already on their list. `SendAgentAlertMessage(text, false)`
/// (`LLClientView.cs` 3232-3244), so non-modal.
pub const ALERT_ALREADY_A_FRIEND: &str = "This person is already your friend. Please delete it first if you want to reestablish the friendship.";

/// `GetFriendshipRequesterName` (728-732)'s other branch: the name a null
/// account leaves the offer's sender under.
pub const NAME_UNKNOWN: &str = "Unknown";

/// One row of a `getfriends` reply, as `FriendInfo`'s dictionary constructor
/// (`IFriendsService.cs` 51-66 at Pin10) builds it.
///
/// A field that is absent, null or not a number leaves the default the
/// constructor set first: `PrincipalID` `UUID.Zero`, `Friend` the empty string,
/// `MyFlags` `FriendRights.None` (0) and `TheirFlags` **0**.
///
/// `their_flags` is not a flag the module ever wrote. The service answers it
/// from the reverse row and from nothing else, so a row reads `-1` while the
/// other half has written nothing back — the mark of an outstanding offer
/// (`SendFriendsOnlineIfNeeded` 473-476, `StatusChange` 603-605) — and reads
/// `0` only once a reverse row exists whose `Flags` is `FriendRights.None`. The
/// two are different answers and a reader of a fixture has to keep them apart.
///
/// `friend` is the reply's text and is not checked here. The pin's own walks
/// compare it as text (`GetFriend` 948-956 matches `fi.Friend ==
/// friendID.ToString()`) and only `StatusNotify` (623-665) parses it, at 629,
/// so a row whose text is not a uuid stays a row and is skipped where the pin
/// skips it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendRow {
    /// `PrincipalID`, the owner of the list this row sits in.
    pub principal_id: Uuid,
    /// `Friend`, the other half of the relation, as text.
    pub friend: String,
    /// `MyFlags`, what the owner of this list grants the other half.
    pub my_flags: i32,
    /// `TheirFlags`, what the other half grants the owner of this list.
    pub their_flags: i32,
}

impl FriendRow {
    /// `FriendInfo`'s dictionary constructor (51-66), one row of a reply's map.
    fn from_fields(info: &FieldMap) -> Self {
        let principal_id = match info.get("PrincipalID") {
            Some(Field::Str(text)) => Uuid::parse_str(text).unwrap_or(Uuid::nil()),
            _ => Uuid::nil(),
        };
        // `tmpo.ToString()` for a `Dictionary<string, object>` value is C#'s
        // `Object.ToString`, and `ServerUtils.ParseXmlResponse` answers text,
        // lists and maps only (`ServerUtils.cs` 509-526). A row whose `Friend` is
        // anything but text reads as the empty string here, which is what
        // `Friend = string.Empty` at 57 leaves it.
        let friend = match info.get("Friend") {
            Some(Field::Str(text)) => text.clone(),
            _ => String::new(),
        };
        Self {
            principal_id,
            friend,
            my_flags: parse_flags(info, "MyFlags"),
            their_flags: parse_flags(info, "TheirFlags"),
        }
    }
}

/// `Int32.TryParse(tmpo.ToString(), out MyFlags)` (61-62) and the same at
/// 64-65: a field that is absent, null or not a number leaves the default the
/// constructor set at 60 and 63. C#'s `TryParse` reads an optional sign, digits
/// and nothing else, in one culture and with no thousands separator, so this is
/// [`i32::from_str`] and not a looser read.
fn parse_flags(info: &FieldMap, key: &str) -> i32 {
    match info.get(key) {
        Some(Field::Str(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// The region's friends-service connector: `FriendsServicesConnector`
/// (`FriendsServicesConnector.cs` at Pin10) over `[FriendsService]
/// FriendsServerURI`, reached from `FriendsModule` through the scene's
/// `IFriendsService` (`FriendsModule.cs` 118-127).
///
/// The pin's connector **throws** when the section is absent (65-69) or its URI
/// is empty (74-78), and `InitModule` (168-192) turns that into a `Connector
/// load error` that stops the region. Ferroan answers the same two shapes with
/// a connector that is off, which is the shape [`crate::profiles::ProfilesClient`]
/// already takes for `[UserProfiles]` and the only one that leaves a region
/// whose ini names no friends service starting. Every door below tests
/// [`FriendsClient::registered`] and answers the pin's null service on it:
/// nothing is stored, nothing is sent and the caller hears nothing. That
/// narrowing is recorded in `docs/found/Q914.md`.
#[derive(Clone, Default)]
pub struct FriendsClient {
    source: Option<Source>,
}

#[derive(Clone)]
struct Source {
    /// `m_ServerURI + "/friends"` (109, 166, 221), the URI all three posting
    /// methods build. `m_ServerURI` is the configured text with a trailing slash
    /// trimmed (54) for the constructor and as it stands for `Initialise` (62-81);
    /// [`crate::profiles::ProfilesClient`] settles on the parsed form and this
    /// does the same, so the two connectors spell the endpoint alike.
    endpoint: String,
}

impl FriendsClient {
    /// The module's two gates, in the order the pin meets them.
    ///
    /// `[Modules] FriendsModule` (152-166): `Initialise` reads the key with
    /// `"FriendsModule"` as its default and loads the module only when the text
    /// equals `Name`, which is that same word (228-231). So an absent key loads
    /// the module and a key naming anything else — including the empty string,
    /// which `GetString` answers as itself — does not. This is a different rule
    /// from the one `RegionConfig::presence_module` carries, whose key is
    /// `Setup_PresenceModule` and whose three branches
    /// [`crate::config::setup_module_enabled`] reads; the pin's two modules are
    /// gated by two different keys with two different defaults.
    ///
    /// `[FriendsService] FriendsServerURI` (62-81), and the two shapes are not
    /// one. **No section, and an empty URI, leave the connector off** — which is
    /// Ferroan's answer to the pin's two throws at 65-69 and 74-78, and the
    /// narrowing this file documents. **A URI that is present and will not parse
    /// is a config error** and stops the region, through `check_uri` and
    /// `reqwest::Url::parse` as [`crate::profiles::ProfilesClient`] does for the
    /// same key shape; that is the pin's own outcome, since `InitModule` (168-192)
    /// turns the connector's throw into a `Connector load error` and the region
    /// does not start.
    pub fn from_config(config: &Config) -> Result<Self, RegionConfigError> {
        if !config
            .get("Modules", "FriendsModule")
            .is_none_or(|name| name == "FriendsModule")
        {
            return Ok(Self::default());
        }
        if !config.section_names().any(|name| name == "FriendsService") {
            return Ok(Self::default());
        }
        let uri = config
            .get("FriendsService", "FriendsServerURI")
            .unwrap_or("")
            .trim();
        if uri.is_empty() {
            return Ok(Self::default());
        }
        check_uri(uri).map_err(|why| value("FriendsService", "FriendsServerURI", why))?;
        let parsed = reqwest::Url::parse(uri).map_err(|_| {
            value(
                "FriendsService",
                "FriendsServerURI",
                "expected an HTTP service URI",
            )
        })?;
        Ok(Self {
            source: Some(Source {
                endpoint: format!("{}/friends", parsed.as_str().trim_end_matches('/')),
            }),
        })
    }

    /// The module's own gate, which `OnNewClient` (352-373) is only reached
    /// through: `FriendsModule.Initialise` (152-166) loads the module when
    /// `[Modules] FriendsModule` names it and `InitModule` (168-192) then
    /// requires the connector. A region that names no friends service has the
    /// module's throw and no doors at all.
    pub fn registered(&self) -> bool {
        self.source.is_some()
    }

    /// `GetFriends(UUID PrincipalID)` (86-94) and the shared walk it calls
    /// (106-156): `PRINCIPALID` and `METHOD=getfriends`, then one row per map
    /// value the reply held, in document order.
    ///
    /// Every failure the pin catches answers the empty array, and so does this:
    /// a call that threw (149-152), a reply that was empty (114), a body that
    /// would not parse (116-118's `ParseXmlResponse` null), and a `result` of
    /// the word `null` (120-123). The difference the pin keeps and this cannot
    /// is between "the service answered and there are no friends" and "the
    /// service could not be reached"; both are `vec![]` at 141 and at 154, and
    /// a door that re-reads the list afterwards cannot tell them apart either.
    ///
    /// The row count needs no bound of its own, on the arithmetic
    /// `PresenceClient::get_agents` works out: the reply body is already held to
    /// `MAX_SERVICE_REPLY`, one MiB, and a readout goes out with it. A row is at
    /// least four elements and the shortest one that yields a uuid is about
    /// a hundred bytes, so under ten thousand fit one reply and each becomes one
    /// [`FriendRow`]. `GetFriend` (948-956) is a linear scan over them, which
    /// is the pin's own `foreach` and stays quadratic here for the same reason
    /// [`crate::presence_bridge::split`] does: the order is what a reader
    /// reads.
    pub async fn get_friends(&self, principal: Uuid) -> Vec<FriendRow> {
        let Some(source) = &self.source else {
            return Vec::new();
        };
        let mut fields = service_fields("getfriends");
        fields.insert("PRINCIPALID".into(), Field::Str(principal.to_string()));
        let text = match service_form_text(&source.endpoint, &fields).await {
            Ok(text) => text,
            Err(error) => {
                // 149-152: the catch, and the empty array it falls through to
                // at 154.
                tracing::warn!("ferroan-region: friends getfriends call failed: {error}");
                return Vec::new();
            }
        };
        if text.is_empty() {
            // 114: the reply arrived and held nothing, so 116-118 is never
            // reached and 154 answers.
            return Vec::new();
        }
        let Ok(reply) = ferroan_http::parse_xml_response(&text) else {
            // `ParseXmlResponse`'s null (509-526), which 118's guard turns into
            // the log at 143-145 and the empty array at 154.
            tracing::warn!("ferroan-region: friends getfriends reply did not parse");
            return Vec::new();
        };
        if let Some(Field::Str(result)) = reply.get("result")
            && result.eq_ignore_ascii_case("null")
        {
            // 120-123: `.ToLower()` at 120, so the comparison takes one case.
            return Vec::new();
        }
        let mut rows = Vec::new();
        for value in reply.values() {
            let Field::Map(info) = value else {
                // 135-137: an element that is not a dictionary is logged and
                // skipped, and the walk goes on.
                continue;
            };
            rows.push(FriendRow::from_fields(info));
        }
        rows
    }

    /// `StoreFriend(string PrincipalID, string Friend, int flags)` (158-196):
    /// `ToKeyValuePairs` of the three, plus `METHOD=storefriend`.
    ///
    /// The pin's `Boolean.TryParse` of the reply's `Result` (184) is the
    /// only thing that answers here, and .NET's `bool.TryParse` reads `true`
    /// and `false` and nothing else — so a service that answers the word
    /// `Success` reads as `false`. It does not matter on this path: all four of
    /// the module's callers discard the answer, `StoreRights` (1133-1137)
    /// returning its own `true` and `DeleteFriendship` (1150-1155) its own. The
    /// boolean is returned because the connector returns one, and no door here
    /// reads it.
    pub async fn store_friend(&self, principal: Uuid, friend: Uuid, flags: i32) -> bool {
        let Some(source) = &self.source else {
            return false;
        };
        let mut fields = service_fields("storefriend");
        fields.insert("PrincipalID".into(), Field::Str(principal.to_string()));
        fields.insert("Friend".into(), Field::Str(friend.to_string()));
        fields.insert("MyFlags".into(), Field::Str(flags.to_string()));
        Self::post_bool(source, &fields, "storefriend").await
    }

    /// `Delete(UUID PrincipalID, string Friend)` (208-216) and the shared walk
    /// (218-250): `PRINCIPALID`, `FRIEND` and `METHOD=deletefriend`. The
    /// friend is text on the wire and a uuid here, because the module's only
    /// caller passes `exfriendID.ToString()` (1152) and `agentID.ToString()`
    /// (1153).
    pub async fn delete_friend(&self, principal: Uuid, friend: Uuid) -> bool {
        let Some(source) = &self.source else {
            return false;
        };
        let mut fields = service_fields("deletefriend");
        fields.insert("PRINCIPALID".into(), Field::Str(principal.to_string()));
        fields.insert("FRIEND".into(), Field::Str(friend.to_string()));
        Self::post_bool(source, &fields, "deletefriend").await
    }

    /// The reply half the two write forms share (177-194 and 232-249, which are
    /// the same shape line for line): an empty reply is a `false` at 191-194 and
    /// 246-249, a body that will not parse is a `false`, and a `Result` that
    /// `Boolean.TryParse` will not read is a `false` with the flag left at its
    /// default at 183 and 238.
    async fn post_bool(source: &Source, fields: &FieldMap, method: &str) -> bool {
        let text = match service_form_text(&source.endpoint, fields).await {
            Ok(text) => text,
            Err(error) => {
                // 167-175 and 222-230: the try and its catch, which logs and
                // returns false.
                tracing::warn!("ferroan-region: friends {method} call failed: {error}");
                return false;
            }
        };
        if text.is_empty() {
            return false;
        }
        let Ok(reply) = ferroan_http::parse_xml_response(&text) else {
            return false;
        };
        let Some(Field::Str(result)) = reply.get("result") else {
            return false;
        };
        // `Boolean.TryParse` (184 and 239), whose grammar this repository has
        // already probed on the .NET 10 the pin ships and
        // [`ferroan_services::parse_bool`] carries: NUL and every white-space
        // character trimmed from both ends in any interleaving, the words `true`
        // and `false` in any case, and nothing else — no leading plus and no
        // surrounding text. A reply it will not read leaves the out parameter at
        // 183 and 238 holding the `false` it was initialised to.
        ferroan_services::parse_bool(result).unwrap_or(false)
    }
}

/// `FriendsModule.UserFriendData` (53-69): one seated agent's list, and the
/// count of clients holding it.
///
/// The pin's first field, `PrincipalID` (55), is not here. `CacheFriends` sets
/// it to the agent's own id (397) and the readers of it are
/// `StatusChange` (594-621) and the online-friends walk, neither of which Q914's
/// first part ports; a field nothing reads would be a field a later part has to
/// remember to add back, and the agent it would name is the dictionary's key.
#[derive(Clone, Debug)]
struct UserFriendData {
    friends: Vec<FriendRow>,
    refcount: u32,
}

/// `FriendsModule.m_Friends` (86), the region's friend lists.
///
/// The pin holds one `lock (m_Friends)` over the whole dictionary and calls the
/// service inside it (1123), which blocks every other thread for the length of
/// an HTTP call. This holds the lock only over the dictionary: the fetch runs
/// between two holds, because a `std::sync::Mutex` guard cannot cross an
/// `await` and a tokio task that blocked one would stall the region's runtime.
/// The window it opens is a second caller for an agent the dictionary does not
/// yet hold: the first inserts and fetches, the second finds the entry, raises
/// the refcount and answers `false` without fetching, and reads a still empty
/// list where the pin's second caller waits on the lock and then sees the filled
/// one. [`FriendsCache::begin`] keeps that shape because it is `CacheFriends`'
/// own (383-406) and a child agent's arrival needs it; the fill at arrival in
/// `serve_agent` is what keeps the window shut in practice.
#[derive(Default)]
pub struct FriendsCache {
    users: HashMap<Uuid, UserFriendData>,
}

impl FriendsCache {
    /// `CacheFriends` (383-406) with the fetch taken out: an agent already held
    /// has its refcount raised and answers `false`, and a new one is entered
    /// with an empty list and answers `true`. The pin fills the list inside the
    /// lock (398); the caller fills it with [`Self::install`] once the service
    /// has answered, which is the only part of the method that cannot run here.
    ///
    /// The refcount is what `OnClientClosed` (408-427) spends, and it is the
    /// reason a second viewer logging in as an agent already seated does not
    /// drop the first one's list.
    pub fn begin(&mut self, agent: Uuid) -> bool {
        match self.users.get_mut(&agent) {
            Some(data) => {
                data.refcount = data.refcount.saturating_add(1);
                false
            }
            None => {
                self.users.insert(
                    agent,
                    UserFriendData {
                        friends: Vec::new(),
                        refcount: 1,
                    },
                );
                true
            }
        }
    }

    /// The list `CacheFriends` (398) and `RecacheFriends` (1123) write in. An
    /// agent the cache has since dropped is not re-entered, which is the pin's
    /// `TryGetValue` guard at 1121-1124 answering nothing.
    pub fn install(&mut self, agent: Uuid, friends: Vec<FriendRow>) {
        if let Some(data) = self.users.get_mut(&agent) {
            data.friends = friends;
        }
    }

    /// `OnClientClosed`'s half of the dictionary (418-424): the refcount comes
    /// down and the entry goes when the last client holding it leaves.
    pub fn release(&mut self, agent: Uuid) {
        let Some(data) = self.users.get_mut(&agent) else {
            return;
        };
        if data.refcount <= 1 {
            self.users.remove(&agent);
        } else {
            data.refcount -= 1;
        }
    }

    /// `GetFriendsFromCache` (1079-1088): the list, or the empty one for an
    /// agent the cache does not hold. A clone, because the pin hands out the
    /// array behind its lock and reads it without holding it again
    /// (`GetFriend` 948-956 is called from doors that have released it).
    pub fn get_friends(&self, agent: Uuid) -> Vec<FriendRow> {
        self.users
            .get(&agent)
            .map(|data| data.friends.clone())
            .unwrap_or_default()
    }

    /// `AreFriendsCached` (1127-1131).
    pub fn is_cached(&self, agent: Uuid) -> bool {
        self.users.contains_key(&agent)
    }

    /// `UpdateLocalCache` (1096-1109): the rights the *friend's* copy of the
    /// relation now carries. It reads the friend's list, finds the requester's
    /// row and writes `TheirFlags`; it does not touch the requester's own list,
    /// which is what makes the name confusing at the pin and is kept here.
    /// Q914's part does not call it — `LocalGrantRights` (1047) is the only
    /// caller and that door is not ported — and it is here because
    /// [`Friendships::accept`] and the decline leave the rows the service holds
    /// as the only record, and a later part that ports `GrantRights` needs the
    /// write to be the pin's.
    pub fn update_local_cache(&mut self, user: Uuid, friend: Uuid, rights: i32) {
        let Some(data) = self.users.get_mut(&user) else {
            return;
        };
        let text = friend.to_string();
        if let Some(row) = data.friends.iter_mut().find(|row| row.friend == text) {
            row.their_flags = rights;
        }
    }

    /// `GetFriend` (948-956): the row whose `Friend` is `friend`'s text, in the
    /// list's own order. The pin's `foreach` takes the first match and this
    /// does the same, so a list the service answered with two rows for one id
    /// reads the same on both sides.
    pub fn get_friend(&self, agent: Uuid, friend: Uuid) -> Option<FriendRow> {
        let text = friend.to_string();
        self.get_friends(agent)
            .into_iter()
            .find(|row| row.friend == text)
    }
}

/// What one door did. A door's answer is not a packet — the pin's three handlers
/// return `void` — so this is the record a test and a readout read, and every
/// variant is a branch the pin has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `OnInstantMessage` (682-687): the pair is already on the offerer's list,
    /// the alert went to them and the offer was not stored or forwarded.
    AlreadyFriends,
    /// `LocalFriendshipOffered` (960-971) and its two siblings answered true:
    /// the friend holds a presence here and the message or packet went to them.
    DeliveredLocally,
    /// The friend holds no presence here. The pin asks presence and forwards to
    /// the other region; that leg is not ported, so nothing was sent and the
    /// service rows this door wrote before it stand.
    NotHere,
    /// `[FriendsService]` names no service, so the module the pin would have
    /// failed to load is not loaded and no door ran.
    NoService,
}

/// One region's friends module: the connector, the cache and the three doors.
///
/// The pin's `FriendsModule` is a shared module over every scene it was added
/// to (`m_Scenes`, 73) and `LocateClientObject` (574-587) walks them; a
/// Ferroan region has one frame, so [`Friendships`] holds the connector and the
/// cache and takes the frame as an argument. [`Outcome::NotHere`] is therefore
/// also the answer for "here, on another region of this grid", which is the
/// same question the pin's walk answers by not finding it.
#[derive(Clone)]
pub struct Friendships {
    client: FriendsClient,
    cache: Arc<Mutex<FriendsCache>>,
    accounts: crate::grid::LaneAccountNames,
    region_id: Uuid,
    parent_estate_id: u32,
}

impl Friendships {
    /// The region's own three pieces, as `dispatch_circuits` builds them.
    ///
    /// `accounts` is `World.UserAccountService`, which `GetFriendshipRequesterName`
    /// (728-732) reads and which `FriendsModule.UserAccountService` (135-138)
    /// reaches through the scene. An empty `[UserAccountService]` URI leaves
    /// [`crate::grid::LaneAccountNames::new`] with the pin's null service, and
    /// every offer then carries [`NAME_UNKNOWN`] — the pin's own answer for a
    /// null account at 731.
    pub fn new(
        client: FriendsClient,
        cache: Arc<Mutex<FriendsCache>>,
        accounts: crate::grid::LaneAccountNames,
        region_id: Uuid,
    ) -> Self {
        Self {
            client,
            cache,
            accounts,
            region_id,
            // `scene.RegionInfo.EstateSettings.ParentEstateID`
            // (`GridInstantMessage.cs` 97). A stock region carries 1, the value
            // `ferroan_scene::region_info::EstateInfo` defaults to and the value
            // `crates/ferroan-region/src/group_chat.rs` stamps for the same
            // field on the same constructor.
            parent_estate_id: ferroan_scene::region_info::EstateInfo::default().parent_estate_id,
        }
    }

    /// The module's gate, which every one of the three doors tests first.
    pub fn registered(&self) -> bool {
        self.client.registered()
    }

    /// `CacheFriends` (383-406) whole: the refcount half from
    /// [`FriendsCache::begin`] and the fetch from
    /// [`FriendsClient::get_friends`], which the pin runs inside the lock at
    /// 398 and this runs between two holds.
    ///
    /// `OnNewClient` (372) calls this for every client that is not an `INPC`,
    /// and the pin's comment at 365-371 says it must not be async: code after
    /// it can outrun it and read a still-empty list. A Ferroan login is already
    /// async and the doors read the cache through this same mutex, so the
    /// ordering the comment wants is the one a caller gets by awaiting this
    /// before it admits the circuit.
    pub async fn cache_friends(&self, agent: Uuid) -> bool {
        let fetched = {
            let mut cache = self.cache.lock_for_read();
            cache.begin(agent)
        };
        if !fetched {
            return false;
        }
        let friends = self.client.get_friends(agent).await;
        self.cache.lock_for_write().install(agent, friends);
        true
    }

    /// `GetFriendsFromCache` (1079-1088): the list the cache holds for one
    /// agent, and the empty one for an agent it does not hold.
    ///
    /// The pin's method is `public virtual` and its readers are `OnInstantMessage`
    /// (678), `StatusChange` (596) and `GetRightsGrantedByFriend` (240-252); the
    /// first is ported and reads through [`FriendsCache::get_friend`], so this is
    /// the whole of the list and not a second route to it. A test reads it to
    /// witness what `RecacheFriends` (748) left behind.
    pub fn cached_friends(&self, agent: Uuid) -> Vec<FriendRow> {
        self.cache.lock_for_read().get_friends(agent)
    }

    /// `OnClientClosed`'s dictionary half (418-424). `m_OnlineFriendsCache`'s
    /// removal at 419 belongs with `StatusChange`, which is not ported.
    pub fn client_closed(&self, agent: Uuid) {
        self.cache.lock_for_write().release(agent);
    }

    /// **The offer.** `FriendsModule.OnInstantMessage` (667-696), which is
    /// reached from `HandlerImprovedInstantMessage` (9126-9149) raising
    /// `OnInstantMessage` — the subscription `OnNewClient` makes at 354, the
    /// first of the six, and the one every client holds.
    ///
    /// The order is the pin's and every step of it is observable:
    ///
    /// 1. 678-687 — the offerer's own list is read and a row for `to` ends it
    ///    with an alert. `GetFriendsFromCache` answers the empty array for an
    ///    agent the cache does not hold (1087), so an offer from a viewer whose
    ///    list was never cached is not stopped here; that is the pin's shape
    ///    too, and [`Friendships::cache_friends`] at login is what keeps it
    ///    rare.
    /// 2. 691 — `StoreBackwards(friendID, principalID)`, which is
    ///    `StoreFriend(friendID, principalID, 0)` (1139-1142): the relation is
    ///    written backwards first, with no rights, "in case the other is not
    ///    online". It lands on the *friend's* list, and because the store reads
    ///    `TheirFlags` from the reverse row it puts the offerer there marked
    ///    `-1` — an outstanding offer — until the acceptor accepts and
    ///    `StoreFriendships` writes both halves back.
    /// 3. 694 — `ForwardFriendshipOffer`, which rewrites two fields of the
    ///    message (702-703) and then tries the local sim (706), the grid
    ///    (710-720, not ported) and gives up returning false (725).
    ///
    /// The message the friend receives is the packet's own with those two
    /// fields replaced, `imSessionID` set to the offerer's id and the three the
    /// pin's scene constructor stamps (74-103) filled from this region: the
    /// estate's parent, the region's uuid and the epoch seconds.
    pub async fn offer(&self, frame: &TerrainFrame, offer: &Packet) -> Outcome {
        if !self.client.registered() {
            return Outcome::NoService;
        }
        let stamp = self.stamp(frame).await;
        // 678-687.
        if self
            .cache
            .lock_for_read()
            .get_friend(offer.from_agent, offer.to_agent)
            .is_some()
        {
            // `SendAgentAlertMessage(text, false)`: non-modal, and the frame's
            // `ViewerAlert::Dialog` is that send (`LLClientView.cs`
            // 3232-3244), which stamps the receiving viewer's own agent id and
            // applies the "/" rule `ferroan_client::agent_alert` writes.
            self.alert(frame, offer.from_agent, ALERT_ALREADY_A_FRIEND);
            return Outcome::AlreadyFriends;
        }
        // 691: StoreBackwards(friendID, principalID) — the friend first, and
        // with no rights.
        self.client
            .store_friend(offer.to_agent, offer.from_agent, FRIEND_RIGHTS_NONE)
            .await;
        // 694: ForwardFriendshipOffer.
        let name = self.requester_name(offer.from_agent).await;
        self.forward_offer(frame, offer, &name, &stamp).await
    }

    /// `ForwardFriendshipOffer` (698-726) with the grid leg left out.
    ///
    /// 702-703 rewrite the message before anything reads it: `imSessionID`
    /// becomes `fromAgentID`, the hack the pin's own comment describes, and
    /// `fromAgentName` becomes the account's name for the requester rather than
    /// the name the viewer's packet carried. [`Packet`] therefore carries
    /// neither field.
    async fn forward_offer(
        &self,
        frame: &TerrainFrame,
        offer: &Packet,
        name: &str,
        stamp: &Stamp,
    ) -> Outcome {
        // 706: LocalFriendshipOffered(friendID, im), which is 960-971 — the
        // presence gate and `SendInstantMessage(im)`.
        let message = self.offer_message(offer, name, stamp);
        if self.deliver_message(frame, offer.to_agent, &message).await {
            return Outcome::DeliveredLocally;
        }
        // 710-720 is the grid leg: PresenceService.GetAgents, then
        // GridService.GetRegionByUUID, then FriendsSimConnector.FriendshipOffered.
        // 725 answers false and the caller does nothing with it.
        Outcome::NotHere
    }

    /// The `ImprovedInstantMessage` the friend hears: the packet's own fields
    /// with the two 702-703 rewrites and the three the scene constructor stamps.
    fn offer_message(
        &self,
        offer: &Packet,
        name: &str,
        stamp: &Stamp,
    ) -> ferroan_protocol::msgs::ImprovedInstantMessage {
        let message = OutboundMessage {
            from_agent_id: offer.from_agent,
            // 703: the account's name for the offerer, not the packet's.
            from_agent_name: name.to_owned(),
            to_agent_id: offer.to_agent,
            dialog: DIALOG_FRIENDSHIP_OFFERED,
            from_group: offer.from_group,
            message: offer.message.clone(),
            // 702: the offerer's own id, so the acceptor's reply can name the
            // offerer without carrying state.
            im_session_id: offer.from_agent,
            offline: offer.offline,
            position: offer.position,
            binary_bucket: offer.bucket.clone(),
            parent_estate_id: stamp.parent_estate_id,
            region_id: stamp.region_id,
            timestamp: stamp.timestamp,
        };
        viewer_message(&message)
    }

    /// **The accept.** `FriendsModule.OnApproveFriendRequest` (734-738), which
    /// `HandlerAcceptFriendship` (`LLClientView.cs` 9151-9167) raises, and
    /// `AddFriendship` (740-773) it calls.
    ///
    /// `friend` is the packet's `TransactionBlock.TransactionID` and not a field
    /// named for a friend: the handler reads that one field (9159) and the
    /// delegate that carries it is declared
    /// `FriendActionDelegate(IClientAPI remoteClient, UUID transactionID, List<UUID>
    /// callingCardFolders)` (`IClientAPI.cs` 304-305), while
    /// `OnApproveFriendRequest`'s own parameter is named `friendID` (734) and is
    /// passed straight to `AddFriendship`. The two names disagree at the pin and
    /// the value stored is the transaction field; `docs/found/Q914.md` records
    /// it.
    ///
    /// `callingCardFolders` — the `FolderData` list the handler collects with no
    /// cap (9161-9164) — is dropped, because its only reader is the
    /// `ICallingCardModule` this region does not register.
    ///
    /// The order is the pin's: store both directions (742), the calling card
    /// (745, a no-op here), re-read the acceptor's list (748), notify the
    /// friend (755), and only then tell the acceptor the friend is online (757).
    /// The last is the one a reader expects first and the one the pin does last,
    /// and the answer the caller's circuit sends is that packet and nothing
    /// else.
    pub async fn accept(
        &self,
        frame: &TerrainFrame,
        agent: Uuid,
        friend: Uuid,
    ) -> (Outcome, ScenePresenceNotifications) {
        let none = ScenePresenceNotifications {
            online: Vec::new(),
            offline: Vec::new(),
        };
        if !self.client.registered() {
            return (Outcome::NoService, none);
        }
        let stamp = self.stamp(frame).await;
        // 742: StoreFriendships(agentID, friendID) — both directions, each with
        // CanSeeOnline.
        self.store_friendships(agent, friend).await;
        // 745: ccm?.CreateCallingCard(agentID, friendID, UUID.Zero). A
        // Ferroan region registers no ICallingCardModule, so the null-conditional
        // call is a no-op.
        // 748: RecacheFriends(client).
        self.recache(agent).await;
        // 755: LocalFriendshipApproved(agentID, client.Name, friendID), which is
        // 973-994 — the message to the friend, the friend's own calling card,
        // and the friend's list re-read.
        let name = self.client_name(agent).await;
        let message =
            self.response_message(agent, &name, friend, DIALOG_FRIENDSHIP_ACCEPTED, &stamp);
        let delivered = self.deliver_message(frame, friend, &message).await;
        if delivered {
            // 987: RecacheFriends(friendClient) — the friend's list, re-read.
            self.recache(friend).await;
        }
        if !delivered {
            // 762-770 is the grid leg, but 770 is not part of the forwarding:
            // 757's send sits inside the local branch's `if` and 770 sends the
            // same (322) again on the grid branch, after `FriendshipApproved` at
            // 769. `!delivered` here is the pin's "not on this scene", which the
            // pin answers with those two branches and this port has one arm for,
            // so the acceptor hears nothing on either — including the one where
            // the friend holds presence on another region and the pin does send.
            // The cross-region bullet in this file's header records the loss.
            return (Outcome::NotHere, none);
        }
        // 757: client.SendAgentOnline(new UUID[] { friendID }) — the acceptor's
        // own circuit, which the answer carries. The friend is **not** told
        // here: `LocalFriendshipApproved` sends them a message and no
        // `SendAgentOnline`, so the friend learns of the friendship from the
        // message alone and this is the one side that gets a packet.
        (
            Outcome::DeliveredLocally,
            ScenePresenceNotifications {
                online: vec![friend],
                offline: Vec::new(),
            },
        )
    }

    /// **The decline.** `FriendsModule.OnDenyFriendRequest` (775-802), which
    /// `HandlerDeclineFriendship` (`LLClientView.cs` 9169-9173) raises with
    /// `null` for the calling-card folders.
    ///
    /// `DeleteFriendship` (1150-1155) removes both directions and returns its
    /// own `true` whatever the service answered, so nothing below reads an
    /// answer and no alert is raised on a failure. The message to the friend is
    /// `LocalFriendshipDenied` (996-1010), which is the accept's with dialog 40
    /// and no calling card and no re-read of the friend's list.
    ///
    /// The decline answers no packet: the pin sends the caller nothing and the
    /// friend a message, so the notifications are empty and the caller's circuit
    /// queues nothing.
    pub async fn decline(
        &self,
        frame: &TerrainFrame,
        agent: Uuid,
        friend: Uuid,
    ) -> (Outcome, ScenePresenceNotifications) {
        let none = ScenePresenceNotifications {
            online: Vec::new(),
            offline: Vec::new(),
        };
        if !self.client.registered() {
            return (Outcome::NoService, none);
        }
        let stamp = self.stamp(frame).await;
        // 779: DeleteFriendship(agentID, friendID).
        self.delete_friendship(agent, friend).await;
        // 786: LocalFriendshipDenied(agentID, client.Name, friendID).
        let name = self.client_name(agent).await;
        let message =
            self.response_message(agent, &name, friend, DIALOG_FRIENDSHIP_DECLINED, &stamp);
        if self.deliver_message(frame, friend, &message).await {
            return (Outcome::DeliveredLocally, none);
        }
        // 789-801 is the grid leg including its else, and 799's warning is the
        // only thing it adds when the region cannot be found.
        (Outcome::NotHere, none)
    }

    /// `StoreFriendships` (1144-1148): both directions, each with
    /// `FriendRights.CanSeeOnline`. The two calls are sequential at the pin and
    /// their answers are discarded, so a failure of the first does not stop the
    /// second.
    async fn store_friendships(&self, agent: Uuid, friend: Uuid) {
        self.client
            .store_friend(agent, friend, FRIEND_RIGHTS_CAN_SEE_ONLINE)
            .await;
        self.client
            .store_friend(friend, agent, FRIEND_RIGHTS_CAN_SEE_ONLINE)
            .await;
    }

    /// `DeleteFriendship` (1150-1155): both directions, and a `true` the pin's
    /// own body supplies rather than the service's answer.
    async fn delete_friendship(&self, agent: Uuid, friend: Uuid) -> bool {
        self.client.delete_friend(agent, friend).await;
        self.client.delete_friend(friend, agent).await;
        // 1154: `return true`, whatever either call answered.
        true
    }

    /// `RecacheFriends` (1116-1125): re-read the list for one agent, and write
    /// it only if the cache holds them. An agent it does not hold is left alone,
    /// which is the pin's `TryGetValue` guard.
    async fn recache(&self, agent: Uuid) {
        if !self.cache.lock_for_read().is_cached(agent) {
            return;
        }
        let friends = self.client.get_friends(agent).await;
        self.cache.lock_for_write().install(agent, friends);
    }

    /// `GetFriendshipRequesterName` (728-732): the account service's answer for
    /// the offerer, joined with one space, and [`NAME_UNKNOWN`] for a null
    /// account.
    async fn requester_name(&self, agent: Uuid) -> String {
        self.joined_name(agent).await
    }

    /// `LLClientView.Name` (451), `FirstName + " " + LastName`, which
    /// `AddFriendship` (755) and `OnDenyFriendRequest` (786) pass as the
    /// message's `fromAgentName`.
    ///
    /// The pin reads this off the client, whose two names came from the same
    /// account at login, and this asks the account. The two disagree for a
    /// viewer whose account the service cannot answer while their circuit is
    /// open: the pin still has their login name and this answers
    /// [`NAME_UNKNOWN`]. `docs/found/Q914.md` records the narrowing.
    async fn client_name(&self, agent: Uuid) -> String {
        self.joined_name(agent).await
    }

    /// `account.FirstName + " " + LastName` (731), the one join both names above
    /// come to, and [`NAME_UNKNOWN`] for the account the service did not answer.
    async fn joined_name(&self, agent: Uuid) -> String {
        match self.account_name(agent).await {
            Some((first, last)) => format!("{first} {last}"),
            None => NAME_UNKNOWN.to_owned(),
        }
    }

    /// `UserAccountService.GetUserAccount(UUID.Zero, agentID)` (730), the scope
    /// the pin passes. A failed call is the pin's null account, which
    /// [`crate::grid::LaneAccountNames`] already answers as `None` rather than
    /// as an error, so the two branches above are one.
    async fn account_name(&self, agent: Uuid) -> Option<(String, String)> {
        use ferroan_scene::name_requests::AccountNames;
        self.accounts.name_by_key(Uuid::nil(), agent).await
    }

    /// The three fields the pin's scene constructor stamps
    /// (`GridInstantMessage.cs` 95-102), read at the moment the message is
    /// built and not once at startup: the estate's parent is a setting an
    /// estate owner can change and the timestamp is the constructor's own
    /// `Util.UnixTimeSinceEpoch()` (101-102).
    ///
    /// The parent is asked of the frame per message through
    /// [`TerrainFrame::region_info_state`], the read [`crate::group_chat::FrameEstate`]
    /// makes for the same field on the same constructor, because the region holds
    /// the model and the module does not. A frame that does not answer is the one
    /// case the pin has none of — its request channel is closed only while the
    /// region is stopping — and the group chat line is dropped there; a
    /// friendship message is not, because dropping it would leave a stored
    /// relation and no notice, so the value [`Friendships::new`] took stands in
    /// and the miss is logged.
    async fn stamp(&self, frame: &TerrainFrame) -> Stamp {
        let parent = match frame.region_info_state() {
            Ok(pending) => match pending.wait().await {
                Ok((model, _)) => model.estate.parent_estate_id,
                Err(error) => {
                    tracing::debug!(
                        "ferroan-region: a friendship message took the startup estate parent, the frame did not answer: {error}"
                    );
                    self.parent_estate_id
                }
            },
            Err(error) => {
                tracing::debug!(
                    "ferroan-region: a friendship message took the startup estate parent, the frame did not answer: {error}"
                );
                self.parent_estate_id
            }
        };
        Stamp::now(self.region_id, parent)
    }

    /// `LocalFriendshipOffered`'s gate (961-963) and the send at 966: the
    /// friend holds a presence here and the message goes to them.
    ///
    /// [`TerrainFrame::seated`] is `LocateClientObject`'s presence half (580)
    /// and [`TerrainFrame::send_instant_message`] is `SendInstantMessage`
    /// (1167-1256) onto that agent's circuit, the pair
    /// [`crate::instant_message_door`] already runs for `llInstantMessage`. A
    /// seat that cannot be read is the pin's exception and answers false, so
    /// the offer is `NotHere` and nothing is sent.
    async fn deliver_message(
        &self,
        frame: &TerrainFrame,
        to: Uuid,
        message: &ferroan_protocol::msgs::ImprovedInstantMessage,
    ) -> bool {
        let seat = match frame.seated(to) {
            Ok(seat) => seat,
            Err(_) => return false,
        };
        // `seated` answers a `Pending` over a oneshot, and this runs on a spawned
        // answer and not on a thread of its own, so the wait is the async one.
        // `crates/ferroan-region/src/instant_message_door.rs` 292-294 blocks the
        // same read from its own worker thread; the two answer the same question
        // and only one of them is allowed to stop a thread.
        let Ok(Some(_)) = seat.wait().await else {
            return false;
        };
        frame
            .send_instant_message(to, Box::new(message.clone()), None)
            .is_ok()
    }

    /// `SendAgentAlertMessage` through the frame's own alert request. The
    /// recipient is the caller, whose circuit is open, so a frame that refuses
    /// the post is a region that is stopping and there is nothing to report.
    fn alert(&self, frame: &TerrainFrame, agent: Uuid, text: &str) {
        let _ = frame.viewer_alert(
            agent,
            ferroan_scene::ViewerAlert::Dialog(text.to_owned(), false),
        );
    }

    /// The accept's and the decline's message: `LocalFriendshipApproved`
    /// (977-981) and `LocalFriendshipDenied` (1000-1004), which are the same
    /// eight-argument `GridInstantMessage` constructor with a different dialog
    /// byte.
    ///
    /// The constructor at 105-112 chains to 74-103 with `fromGroup` false, the
    /// session the two ids XOR to, an empty bucket and `addTimestamp` true. Its
    /// sixth argument is the **message**, and both callers pass `userID.ToString()`
    /// — the *sender's own* uuid as text, not a sentence and not the recipient's.
    /// That is what the viewer receives and it is kept.
    fn response_message(
        &self,
        from: Uuid,
        from_name: &str,
        to: Uuid,
        dialog: u8,
        stamp: &Stamp,
    ) -> ferroan_protocol::msgs::ImprovedInstantMessage {
        let message = OutboundMessage {
            from_agent_id: from,
            from_agent_name: from_name.to_owned(),
            to_agent_id: to,
            dialog,
            from_group: false,
            // 980 and 1003: `userID.ToString()`, the sender's own id.
            message: from.to_string(),
            // 110: `_fromAgentID ^ _toAgentID`, the session the two ids XOR to.
            im_session_id: Uuid::nil(),
            offline: 0,
            position: [0.0; 3],
            binary_bucket: Vec::new(),
            parent_estate_id: stamp.parent_estate_id,
            region_id: stamp.region_id,
            timestamp: stamp.timestamp,
        };
        // `viewer_message` applies the same rule at `LLClientView.cs` 1198: a nil
        // session is the XOR of the two ids, which is what 110 asks for.
        viewer_message(&message)
    }
}

/// The login-scene closure's arm for one offer: [`Friendships::offer`] on a
/// spawned answer, the shape [`crate::presence_bridge::presence_notifications`]
/// set for Q862.
///
/// The answer carries no packet. `OnInstantMessage` (667-696) returns `void`,
/// the alert at 684 went out through the frame and so did the message at 966,
/// and the caller's circuit has nothing to write — which is why
/// [`SceneReply::Applied`] is the answer and not a refusal: a refused post tells
/// the circuit the frame did not take the request, and the frame took it.
pub fn friendship_offer(
    module: Arc<Friendships>,
    frame: Arc<TerrainFrame>,
    offer: Packet,
) -> SceneAnswer {
    SceneAnswer::wait(async move {
        let outcome = module.offer(&frame, &offer).await;
        tracing::debug!(
            "ferroan-region: the friendship offer from {} ended in {outcome:?}",
            offer.from_agent
        );
        Ok(SceneReply::Applied)
    })
}

/// The login-scene closure's arm for one accept: [`Friendships::accept`], whose
/// answer is the (322) the acceptor's own circuit writes.
///
/// `HandlerAcceptFriendship` is registered async at `LLClientView.cs` 8547
/// (`new(HandlerAcceptFriendship, true)`), so at the pin this handler runs on
/// the client's `m_asyncPacketProcess` engine and not on the packet thread, and
/// the engine a Ferroan circuit gives its bridges is where it runs here.
pub fn friendship_accept(
    module: Arc<Friendships>,
    frame: Arc<TerrainFrame>,
    agent: Uuid,
    friend: Uuid,
) -> SceneAnswer {
    SceneAnswer::wait(async move {
        let (outcome, notices) = module.accept(&frame, agent, friend).await;
        tracing::debug!(
            "ferroan-region: the friendship accept of {friend} by {agent} ended in {outcome:?}"
        );
        Ok(SceneReply::PresenceNotifications(notices))
    })
}

/// The login-scene closure's arm for one decline: [`Friendships::decline`],
/// which answers no packet — `OnDenyFriendRequest` (775-802) returns `void`,
/// sends the caller nothing and the message at 1004 goes out through the frame.
/// The notifications are empty, so the circuit's two `Count > 0` guards hold
/// both sends back exactly as they do for Q862's empty lists.
pub fn friendship_decline(
    module: Arc<Friendships>,
    frame: Arc<TerrainFrame>,
    agent: Uuid,
    friend: Uuid,
) -> SceneAnswer {
    SceneAnswer::wait(async move {
        let (outcome, notices) = module.decline(&frame, agent, friend).await;
        tracing::debug!(
            "ferroan-region: the friendship decline of {friend} by {agent} ended in {outcome:?}"
        );
        Ok(SceneReply::PresenceNotifications(notices))
    })
}

/// The three fields the pin's scene constructor stamps into every message
/// (`GridInstantMessage.cs` 95-102 at Pin10) and that a region outside the
/// frame cannot read: the estate's parent, the region's uuid and the epoch
/// seconds.
#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub parent_estate_id: u32,
    pub region_id: Uuid,
    pub timestamp: u32,
}

impl Stamp {
    /// `(uint)Util.UnixTimeSinceEpoch()` (102), the C# `int` truncation of the
    /// seconds since the epoch cast to the wire's `uint`.
    pub fn now(region_id: Uuid, parent_estate_id: u32) -> Self {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_secs())
            .unwrap_or(0);
        Self {
            parent_estate_id,
            region_id,
            timestamp: u32::try_from(seconds).unwrap_or(u32::MAX),
        }
    }
}

/// The lock helper, so a door reads `self.cache.lock_for_read()` and the two
/// spellings do not drift.
trait CacheLock {
    fn lock_for_read(&self) -> std::sync::MutexGuard<'_, FriendsCache>;
    fn lock_for_write(&self) -> std::sync::MutexGuard<'_, FriendsCache>;
}

impl CacheLock for Arc<Mutex<FriendsCache>> {
    fn lock_for_read(&self) -> std::sync::MutexGuard<'_, FriendsCache> {
        // A poisoned lock is a door that panicked while holding it, and the
        // list behind it is still the list. The region's other caches take the
        // same stance: the state locks in
        // `crates/ferroan-client/src/circuit.rs` all spell it
        // `unwrap_or_else(|poison| poison.into_inner())`, which is why a panic
        // in one serve task does not take the next one's list with it.
        self.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    fn lock_for_write(&self) -> std::sync::MutexGuard<'_, FriendsCache> {
        self.lock().unwrap_or_else(|poison| poison.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    use ferroan_scene::region_info::{EstateInfo, RegionInfoModel};

    /// The parent the frame is set to answer, deliberately not the one
    /// [`Friendships::new`] takes at the region's start, so a stamp carrying it
    /// can only have come off the frame.
    const LIVE_PARENT: u32 = 4242;

    /// The region's own uuid, which [`Stamp::now`] carries unchanged.
    const REGION: Uuid = Uuid::from_u128(0x914_0010);

    /// A module over a connector registered nowhere, which is all [`stamp`]
    /// needs: the estate parent comes off the frame and the region off the
    /// constructor.
    fn module() -> Friendships {
        Friendships::new(
            FriendsClient::default(),
            Arc::new(Mutex::new(FriendsCache::default())),
            crate::grid::LaneAccountNames::new(""),
            REGION,
        )
    }

    async fn frame_with(parent_estate_id: u32) -> Arc<TerrainFrame> {
        let frame = Arc::new(TerrainFrame::with_objects(None, Arc::new(vec![]), None).unwrap());
        frame
            .set_region_info_model(RegionInfoModel {
                estate: EstateInfo {
                    parent_estate_id,
                    ..Default::default()
                },
                ..Default::default()
            })
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// **A live frame answers the parent, and 97 stamps it per message.** The
    /// doors' own cases in `crates/ferroan-region/tests/friendships.rs` witness
    /// this through a delivered message; here the same read is witnessed on
    /// [`stamp`] itself, so the two arms below have a witness each.
    #[tokio::test]
    async fn the_message_carries_the_estate_parent_the_frame_answers() {
        let frame = frame_with(LIVE_PARENT).await;
        let stamp = module().stamp(&frame).await;
        assert_eq!(stamp.parent_estate_id, LIVE_PARENT, "off the frame");
        assert_eq!(stamp.region_id, REGION, "and the region's own");
    }

    /// **A frame that refuses the read leaves the startup parent.** The pin has
    /// no case of one, which is why the miss is ours:
    /// `GridInstantMessage.cs` 97 reads `scene.RegionInfo.EstateSettings.ParentEstateID`
    /// off a scene that is always up. The frame that refuses is a stopped one —
    /// [`TerrainFrame::request`] answers [`ferroan_scene::TerrainError::Stopped`]
    /// once the worker has returned — and a stopped frame also refuses `seated`,
    /// so no door delivers a message to assert on and this direct call is the
    /// only witness the fallback arm has. The frame carries [`LIVE_PARENT`]
    /// before it stops, so the value below is the startup constant and not an
    /// answer the frame gave.
    ///
    /// [`TerrainFrame::stop`] only posts the request, so the case waits for the
    /// worker to be **gone** before it reads, with the same bound-on-tries shape
    /// `src/main.rs` uses for a stopped frame. Without the wait the case is a
    /// race between [`Friendships::stamp`]'s two `Err` arms: a read posted while
    /// the worker is still draining is accepted and then never answered, so the
    /// fallback comes from the answer's dropped sender rather than from the
    /// refused send, and both arms answer the same value. Only a refused send
    /// says the loop returned.
    #[tokio::test]
    async fn a_frame_that_refuses_the_read_leaves_the_startup_parent() {
        let frame = frame_with(LIVE_PARENT).await;
        frame.stop();
        let mut refused = false;
        for _ in 0..400 {
            if frame.region_info_state().is_err() {
                refused = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(refused, "the frame's worker never left its run loop");

        let stamp = module().stamp(&frame).await;
        assert_eq!(
            stamp.parent_estate_id,
            ferroan_scene::region_info::EstateInfo::default().parent_estate_id,
            "the refused read answered the startup parent, not the frame's {LIVE_PARENT}"
        );
    }

    /// **The six shapes the connector reads, and the two producers of its one
    /// error.** `[Modules] FriendsModule` (152-166) loads the module when the
    /// key is absent or names `FriendsModule`, and not otherwise;
    /// `FriendsServicesConnector.Initialise` (62-81) throws at 65-69 with no
    /// `[FriendsService]` section and at 74-78 with an empty URI, and
    /// `InitModule` (168-192) turns either throw into a region that does not
    /// start. Ferroan's answer to both is an off connector, which is the
    /// narrowing this file's header records, and a URI that is present and will
    /// not parse is the one shape that stops the region here too. `tests/friendships.rs`
    /// witnesses the open shape against a real service and the off shape through
    /// all three doors; the gate itself is what these six assert. The last of
    /// the six is not the pin's. `check_uri` and the `Url::parse` behind it are
    /// two producers of the same `Value`, a URI that will not parse reaches both
    /// and they answer it with the same text, so only a URI that parses and is
    /// still refused tells the two lines apart.
    #[test]
    fn the_connector_opens_for_a_service_uri_and_for_nothing_else() {
        /// A URI the pin's own two guards would pass.
        const SERVICE: &str = "http://127.0.0.1:914/";

        /// Whether `config` opens the connector. [`FriendsClient`] is not
        /// `Debug`, so the four shapes below go through here rather than through
        /// an `expect` that would have to print one, and the fifth and sixth
        /// assert the error itself.
        fn opens(config: &Config) -> bool {
            match FriendsClient::from_config(config) {
                Ok(client) => client.registered(),
                Err(why) => {
                    panic!("only an unparseable URI is an error, and this is not one: {why}")
                }
            }
        }

        let mut config = Config::default();
        config.set("FriendsService", "FriendsServerURI", SERVICE);
        assert!(
            opens(&config),
            "a section and a URI are the whole of 65-69 and 74-78, so the connector opens"
        );

        let mut names_another = Config::default();
        names_another.set(
            "Modules",
            "FriendsModule",
            "OpenSim.Region.CoreModules.Avatar.Friends.OtherModule",
        );
        names_another.set("FriendsService", "FriendsServerURI", SERVICE);
        assert!(
            !opens(&names_another),
            "152-166 loads the module only when the key names it, so a key naming \
             another class leaves the connector off with a section present"
        );

        let mut no_section = Config::default();
        no_section.set("Modules", "FriendsModule", "FriendsModule");
        assert!(
            !opens(&no_section),
            "an absent section is the pin's throw at 65-69 and an off connector here"
        );

        let mut blank_uri = Config::default();
        blank_uri.set("FriendsService", "FriendsServerURI", "   ");
        assert!(
            !opens(&blank_uri),
            "a blank URI trims to empty, which is the pin's throw at 74-78 and an \
             off connector here"
        );

        let mut unparseable = Config::default();
        unparseable.set("FriendsService", "FriendsServerURI", "not a uri");
        match FriendsClient::from_config(&unparseable) {
            Err(RegionConfigError::Value { section, key, .. }) => {
                assert_eq!(section, "FriendsService", "the section it names");
                assert_eq!(key, "FriendsServerURI", "and the key inside it");
            }
            Err(why) => panic!(
                "a present URI that will not parse is a config error, but not the \
                 one that names the key it refused: {why}"
            ),
            Ok(_) => panic!(
                "a URI that is present and will not parse stops the region, as \
                 InitModule (168-192) does on the pin's throw, so no connector opens"
            ),
        }

        // The sixth shape, and the only one that is not the pin's: a URI that
        // parses and is still refused. `check_uri` and the parse below it are
        // two producers of the same error and answer a URI that will not parse
        // with the same text, so this is the shape that tells them apart.
        let mut with_query = Config::default();
        with_query.set(
            "FriendsService",
            "FriendsServerURI",
            "http://127.0.0.1:914/?x=1",
        );
        match FriendsClient::from_config(&with_query) {
            Err(RegionConfigError::Value { reason, .. }) => assert_eq!(
                reason, "expected an HTTP service URI without credentials, query or fragment",
                "`Url::parse` accepts a query, so this is the reason only `check_uri` gives"
            ),
            Err(why) => panic!("a URI that parses but is refused is still a config error: {why}"),
            Ok(_) => panic!(
                "`check_uri` refuses a query before `Url::parse` gets its turn, so no \
                 connector opens"
            ),
        }
    }
}
