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
//   Source/OpenSim.Region.CoreModules/Avatar/Friends/FriendsModule.cs (UserFriendData 53-69; m_Friends 86; OnNewClient 352-373; CacheFriends 383-406; OnClientClosed 408-427; LocateClientObject 574-587; OnInstantMessage 667-696; ForwardFriendshipOffer 698-726; GetFriendshipRequesterName 728-732; OnApproveFriendRequest 734-738; AddFriendship 740-773; OnDenyFriendRequest 775-802; RemoveFriendship 804-832; GrantRights 891-946; GetFriend 948-956; LocalFriendshipOffered 960-971; LocalFriendshipApproved 973-994; LocalFriendshipDenied 996-1010; LocalFriendshipTerminated 1012-1026; LocalGrantRights 1028-1054; GetFriendsFromCache 1079-1088; UpdateLocalCache 1096-1109; GetFriendsFromService 1111-1114; RecacheFriends 1116-1125; AreFriendsCached 1127-1131; StoreRights 1133-1137; StoreBackwards 1139-1142; StoreFriendships 1144-1148; DeleteFriendship 1150-1155)
//   Source/OpenSim.Services.Connectors/Friends/FriendsServicesConnector.cs (Initialise 62-81; GetFriends 86-94; GetFriends 96-104; the shared GetFriends 106-156; StoreFriend 158-196; Delete 198-206; Delete 208-216; Delete 218-250)
//   Source/OpenSim.Services.Interfaces/IFriendsService.cs (FriendInfo's dictionary constructor 51-66)
//   Source/OpenSim.Framework/GridInstantMessage.cs (the twelve-argument constructor 74-103 and the eight-argument one 105-112)
//   Source/OpenSim.Framework/IClientAPI.cs (FriendshipTermination 307 and OnTerminateFriendship 894; GrantUserFriendRights 469 and OnGrantUserRights 997)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (Name 451; SendAlertMessage 3186-3192; SendAgentAlertMessage 3232-3244; SendAgentOnline 3446-3462; SendAgentOffline 3464-3478; SendTerminateFriend 4167-4174; SendInstantMessage 1167-1256; HandlerTerminateFriendship 9175-9181; HandleGrantUserRights 12427-12433; HandlerImprovedInstantMessage 9126-9149; SendChangeUserRights 13438-13452)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's friends module (Q914): the friendship offer a viewer raises as
//! an instant message, and the accept and the decline that answer it.
//!
//! [`FriendsModule`] (`FriendsModule.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) is one of the pin's shared
//! region modules and subscribes four scene events at `AddRegion` (202-216)
//! and six per client at `OnNewClient` (352-373). Five of those six
//! are the doors this file ports, in the order the two briefs give them:
//!
//! | door | pin | the packet that reaches it |
//! | --- | --- | --- |
//! | the offer | `OnInstantMessage` (667-696) | `ImprovedInstantMessage` (254) whose `MessageBlock.Dialog` is 38 |
//! | the accept | `OnApproveFriendRequest` (734-738) → `AddFriendship` (740-773) | `AcceptFriendship` (297) |
//! | the decline | `OnDenyFriendRequest` (775-802) | `DeclineFriendship` (298) |
//! | the termination | `OnTerminateFriendship` (361) → `RemoveFriendship` (804-832) | `TerminateFriendship` (300) |
//! | the rights | `OnGrantUserRights` (362) → `GrantRights` (891-946) | `GrantUserRights` (320) |
//!
//! Q972's two are the pair this header used to name as missing, and the reason
//! they were missing is one thing rather than two: each of them answers the
//! *friend*, who is a second viewer on a second circuit, with a packet the
//! frame's feed carried no variant for. `LocalFriendshipTerminated` (1012-1026)
//! sends the friend a `TerminateFriendship` (300) and `LocalGrantRights`
//! (1028-1054) sends them `AgentOnline`/`AgentOffline` (322/323) and a
//! `ChangeUserRights` (321). [`TerrainFrame::send_viewer_packets`] is that send,
//! and the batch it carries is built here; Q914's brief names the split it
//! follows — the caller's own packet rides the answer and the friend's rides the
//! frame. The sixth, `OnFindAgent` → `FindFriend` (834-889), is still not here;
//! it answers the *requester* rather than the friend, so the reason above does
//! not reach it, and it is a search rather than a notification. An instant
//! message never needed such a variant — [`TerrainFrame::send_instant_message`]
//! already carries one to a named agent, which is how
//! [`crate::instant_message_door`] and [`crate::group_chat`] reach a viewer that
//! is not the caller — so the three doors Q914 ported were whole on their own.
//!
//! # What a door reaches
//!
//! Every one of the five runs off the frame thread, on the shape
//! [`crate::presence_bridge`] set for Q862 and [`crate::group_bridge`] before
//! it: the login-scene closure answers a [`SceneAnswer::wait`], the friends
//! service is asked from that task, and the packets the pin's client sends go
//! out either through the answer (a 322 on the caller's own circuit, a 300 at
//! 812, a 321 at 919) or through the frame (an instant message to the friend, an
//! agent alert to the caller, and Q972's batches to the friend). D39 keeps the
//! frame thread off both an HTTP call and a wait on one.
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
//!   `AddFriendship` (762-770), `OnDenyFriendRequest` (789-797),
//!   `RemoveFriendship` (822-829) and `GrantRights` (929-941) each fall through
//!   to `PresenceService.GetAgents` and then to `FriendsSimConnector`'s
//!   `friendship_offered`/`_approved`/`_denied`/`_terminated`/`grant_rights`
//!   forms when the friend holds no presence here. [`crate::presence_bridge`]
//!   shows the presence half is reachable; the forward half needs
//!   `GridService.GetRegionByUUID` and a connector that posts to the *other
//!   region's* server URI, and Q914's brief makes "both avatars in one region"
//!   the first part. A friend who is not here is therefore counted and the
//!   message dropped, which [`Outcome`] reports rather than hides. On the accept
//!   the drop is wider than the message: when the friend holds presence on
//!   another region the pin sends the **acceptor** a (322) of their own at 770,
//!   and [`Outcome::NotHere`] carries no notices, so the acceptor hears nothing
//!   on the one path where it would have. Q972's two doors drop nothing extra
//!   and gain nothing: both write the asker's packet at 812 and 919 *before*
//!   they look for the friend here, so a friend on another region still hears
//!   from the asker and the region still loses the friend's own leg. [`Outcome`]
//!   names that leg for the five, as `NotHere`.
//! - **The inbound half of that leg, which is the region's own route.** The same
//!   six method names arrive at a region the other way round: `InitModule`
//!   registers `FriendsSimpleRequestHandler` at `FriendsModule.cs` 182-184 on
//!   `[Friends] Port` through `MainServer.Instance.GetHttpServer`, and it serves
//!   `friendship_offered`, `_approved`, `_denied`, `_terminated`, `grant_rights`
//!   and `status` (`FriendsRequestHandler.cs` 109-129) by calling the `Local*`
//!   methods above and answering the `<ServerResponse><RESULT>` form at 276-296,
//!   behind a `POST`-only check (77-81), a null-scene `501` (71-75) and
//!   `ControlPlaneAccess.Authorize` (83-84). Nothing here registers such a route
//!   and nothing reads `[Friends] Port`, so a grid whose friends service
//!   notifies regions directly reaches a Ferroan region that is not listening.
//!   The outbound forward above and this are one leg seen from two sides, and
//!   both belong with the cross-region work rather than with the three doors.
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
use tokio::sync::mpsc;

use ferroan_client::friends::{
    DIALOG_FRIENDSHIP_ACCEPTED, DIALOG_FRIENDSHIP_DECLINED, DIALOG_FRIENDSHIP_OFFERED, Packet,
};
use ferroan_client::{SceneAnswer, ScenePresenceNotifications, SceneReply, SceneResult};
use ferroan_config::Config;
use ferroan_http::{Field, FieldMap};
use ferroan_protocol::msgs::{
    ChangeUserRights, OfflineNotification, OnlineNotification, TerminateFriendship,
    change_user_rights, offline_notification, online_notification, terminate_friendship,
};
use ferroan_scene::instant_message::{OutboundMessage, viewer_message};
use ferroan_scene::{AvatarPacket, TerrainFrame};
use uuid::Uuid;

use crate::config::{RegionConfigError, check_uri, value};
use crate::grid::service_form_text;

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
/// load error` that stops the region; [`FriendsClient::from_config`] returns the
/// same two as a configuration error, which stops a Ferroan region the same way.
/// A region that names no friends service at all is the other case: no
/// `[Modules]` section, or one whose key names another class, leaves the module
/// off with no error, as the pin's `Initialise` (152-166) does. Every door below
/// tests [`FriendsClient::registered`] and answers the pin's null service on it:
/// nothing is stored, nothing is sent and the caller hears nothing.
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
    /// The pin's three gates, in the order it meets them, and the two answers
    /// each one has: a module that is **off**, and a region that **does not
    /// start**.
    ///
    /// `[Modules]` (152-166): `Initialise` reads `config.Configs["Modules"]` and
    /// gates on that section being present, so an ini with no `[Modules]` section
    /// at all never reaches the key and the module stays off with no error. That
    /// is the shape [`crate::map_upload::MapImageService::from_config`] reads at
    /// 412 and the one `MapImageServiceModule.Initialise` (71-77) has. Inside a
    /// present section the key defaults to `"FriendsModule"` and the module loads
    /// only when the text equals `Name`, which is that same word (228-231): an
    /// absent key loads the module and a key naming anything else — including the
    /// empty string, which `GetString` answers as itself — does not. This is a
    /// different rule from the one `RegionConfig::presence_module` carries, whose
    /// key is `Setup_PresenceModule` and whose three branches
    /// [`crate::config::setup_module_enabled`] reads; the pin's two modules are
    /// gated by two different keys with two different defaults.
    ///
    /// `[Friends] Connector` (168-192): `InitModule` reads the key with an
    /// empty-string default and hands the text to
    /// `ServerUtils.LoadPlugin<IFriendsService>` (186-224), which splits it on
    /// `:` (195), takes the assembly from the first field or from the first two
    /// joined with a colon for the `assembly:framework:class` form (200 and 207),
    /// and takes the class from the second field or the third (202 and 209). It
    /// then opens that assembly with `Assembly.LoadFrom` (240) and scans its
    /// public types for one whose name is the class (242-272), so the assembly and
    /// the class resolve **together** and a pair naming no such type is the null
    /// at 278. An absent section, an absent or blank key, and a pair that resolves
    /// to no constructible `IFriendsService` all leave `m_FriendsService` null —
    /// the last two through `LoadPlugin`'s own `return null` at 278 and its
    /// catches at 260-289 — and 187-190 turns that into a `Connector load error`
    /// and a region that does not start. All three are errors here. Ferroan loads
    /// no assembly, so the one pair it can name is the pin's remote one, and a
    /// text naming the local `OpenSim.Services.FriendsService.dll` a standalone
    /// ini ships (`Standalone.ini` 94-95) is the same null and the same error;
    /// that divergence is recorded in `docs/found/Q914.md`. That assembly **with**
    /// the remote class on the end is a mismatched pair for a different reason:
    /// 240 opens the local assembly and 242-272 finds no `FriendsServicesConnector`
    /// in it.
    ///
    /// What 240 opens is a **file**, so the assembly named here is the file the
    /// text names and not the text: the directory part is dropped at the last path
    /// separator of either kind and the remainder is compared with
    /// `OpenSim.Services.Connectors.dll` exactly. `./OpenSim.Services.Connectors.dll:FriendsServicesConnector`
    /// therefore opens the connector the bare name opens and the region starts on
    /// it; comparing the text literally refused it, and a `[Friends] Connector`
    /// error stops the region at `src/config.rs` 1266.
    ///
    /// `[FriendsService] FriendsServerURI` (62-81): the connector's two throws,
    /// no section at 65-69 and an empty URI at 74-78, are caught by
    /// `LoadPlugin`'s handler and leave the service null, so `InitModule` throws
    /// and the region does not start. Both are errors here, and so is a URI that
    /// is present and will not parse, through `check_uri` and `reqwest::Url::parse`
    /// as [`crate::profiles::ProfilesClient`] takes the same key shape.
    pub fn from_config(config: &Config) -> Result<Self, RegionConfigError> {
        // 152-166: no `[Modules]` section, no module, and no error. The section
        // test is what tells an absent section apart from a present one with an
        // absent key, the distinction `Config::get` cannot make on its own.
        if !config.section_names().any(|name| name == "Modules") {
            return Ok(Self::default());
        }
        if config
            .get("Modules", "FriendsModule")
            .unwrap_or("FriendsModule")
            != "FriendsModule"
        {
            return Ok(Self::default());
        }
        // 168-192 and 186-224: the connector `[Friends]` names, and the class
        // `LoadPlugin` resolves it to.
        let connector = config.get("Friends", "Connector").unwrap_or("");
        if connector.trim().is_empty() {
            return Err(value(
                "Friends",
                "Connector",
                "no connector is named, and the module cannot load one",
            ));
        }
        let fields: Vec<&str> = connector.split(':').collect();
        let class = if fields.len() < 3 {
            fields.get(1).copied().unwrap_or("")
        } else {
            fields.get(2).copied().unwrap_or("")
        };
        // 200 and 207: the assembly `LoadPlugin` opens is the first field, and at
        // three or more fields it is the first **two** joined with a colon — the
        // Windows path form, which folds the framework field into the assembly
        // text instead of dropping it. Owned because the joined text is not a
        // slice of `connector`, and this runs once at the region's start.
        // `connector` is not empty here — the blank test above returned — so
        // `split` always yields the first field and neither `unwrap_or` fires.
        let assembly: String = if fields.len() < 3 {
            fields.first().copied().unwrap_or("").to_owned()
        } else {
            format!(
                "{}:{}",
                fields.first().copied().unwrap_or(""),
                fields.get(1).copied().unwrap_or("")
            )
        };
        // 240-278: the assembly is loaded **by the name the text gives it** and
        // its public types are scanned for one whose name is the class, so the
        // two are checked together and a pair that names no such type is the null
        // at 278 and the `Connector load error` at 187. Ferroan loads no
        // assembly, so the one pair it can serve is the pin's remote one:
        // `OpenSim.Services.Connectors.dll` holds `FriendsServicesConnector`
        // (`FriendsServicesConnector.cs` 41), and `OpenSim.Services.FriendsService.dll`
        // holds the local `FriendsService` (`OpenSim.Services.Friends/FriendsService.cs`
        // 37) and no class of that name. The pin's `@` argument form (212-224) is
        // the Windows dynamic-plugin path and Ferroan's connector takes no extra
        // constructor arguments, so a text carrying one is a mismatched pair like
        // any other.
        //
        // What 240 hands the text to is `Assembly.LoadFrom`, and what that opens is
        // a **file**: from the folder holding the assembly the bare name, the
        // dot-relative name, a path into a sub-directory of it and an absolute path
        // all open the same one, measured on .NET 10 and recorded in
        // `docs/found/Q914.md` rather than assumed. So the file the text names is
        // what the pair check compares, and the text's directory part is dropped at
        // the last separator of **either** kind — the text is a Windows path on one
        // host and a POSIX path on another, and the rule must not follow the host,
        // which is also why this is not `Path::file_name`. Whether another folder
        // holds a different file of that name, and every other way to spell a path,
        // is Q952's, which owns the connector choice of every service. The
        // three-field form stays refused because 207 folds the framework field into
        // the text, and the file that leaves still carries a colon no file name has.
        //
        // Both separators are one byte, so the index after a match is a character
        // boundary and the slice cannot panic; a text with no separator at all is
        // the whole of it, which is how the bare name and the three-field form are
        // both read.
        let file = match assembly.rfind(['/', '\\']) {
            Some(byte) => &assembly[byte + 1..],
            None => assembly.as_str(),
        };
        if file != "OpenSim.Services.Connectors.dll" || class.trim() != "FriendsServicesConnector" {
            return Err(value(
                "Friends",
                "Connector",
                "Ferroan loads no assembly; name \
                 OpenSim.Services.Connectors.dll:FriendsServicesConnector",
            ));
        }
        // 62-81: the section the connector itself reads, whose two throws 187-190
        // turns into the same `Connector load error`.
        if !config.section_names().any(|name| name == "FriendsService") {
            return Err(value(
                "FriendsService",
                "FriendsServerURI",
                "the connector's section is absent",
            ));
        }
        let uri = config
            .get("FriendsService", "FriendsServerURI")
            .unwrap_or("")
            .trim();
        if uri.is_empty() {
            return Err(value(
                "FriendsService",
                "FriendsServerURI",
                "no server URI is named in the section",
            ));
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
    /// `[Modules]` names it and `InitModule` (168-192) then requires the
    /// connector. So this is false for a module that is **off** and nothing
    /// else: a connector that was selected and could not initialize makes
    /// [`FriendsClient::from_config`] fail, and a region that failed to start has
    /// no doors to answer through it.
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
        // 88-93: `PRINCIPALID` then `METHOD=getfriends`, in that order and
        // with nothing else. [`crate::grid::service_fields`] adds
        // `VERSIONMIN` and `VERSIONMAX` ahead of `METHOD`, which is right for
        // the account and the grid-user connectors and wrong for this one:
        // `GetFriends(UUID)` (88-93), `StoreFriend` (158-163 over
        // `ToKeyValuePairs` 254-262) and `Delete(UUID, string)` (208-215) each
        // build a dictionary that holds no version field, and
        // `ServerUtils.BuildQueryString` enumerates it in insertion order, so
        // the order is part of the form as well. The stock handler ignores
        // both the extras and the order, which makes this a divergence a
        // viewer cannot see and not a bug it can hit.
        let mut fields = FieldMap::new();
        fields.insert("PRINCIPALID".into(), Field::Str(principal.to_string()));
        fields.insert("METHOD".into(), Field::Str("getfriends".to_owned()));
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
        // 158-163: `PrincipalID`, `Friend` and `MyFlags` from
        // `ToKeyValuePairs` (254-262) and then `METHOD=storefriend`, and no
        // version fields — the form `get_friends` documents.
        let mut fields = FieldMap::new();
        fields.insert("PrincipalID".into(), Field::Str(principal.to_string()));
        fields.insert("Friend".into(), Field::Str(friend.to_string()));
        fields.insert("MyFlags".into(), Field::Str(flags.to_string()));
        fields.insert("METHOD".into(), Field::Str("storefriend".to_owned()));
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
        // 208-215: `PRINCIPALID`, `FRIEND` and then `METHOD=deletefriend`, and
        // no version fields — the form `get_friends` documents.
        let mut fields = FieldMap::new();
        fields.insert("PRINCIPALID".into(), Field::Str(principal.to_string()));
        fields.insert("FRIEND".into(), Field::Str(friend.to_string()));
        fields.insert("METHOD".into(), Field::Str("deletefriend".to_owned()));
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
        // 181 and 236: `ContainsKey("Result")`, capitalised, and a .NET
        // dictionary's `ContainsKey` takes case — so a reply holding a
        // lowercase `result` misses the guard and answers the null response
        // the else at 187-189 and 242-244 logs, and not a `false` read out of
        // `TryParse`. The read at `get_friends` stays lowercase because 120's
        // is: that one is `ContainsKey("result")`.
        let Some(Field::Str(result)) = reply.get("Result") else {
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
/// an HTTP call. This holds the dictionary's lock only over the dictionary — a
/// `std::sync::Mutex` guard cannot cross an `await`, and a tokio task blocked on
/// one would stall the region's runtime — and [`Friendships::fill_order`] is the
/// other half of the pin's lock: one async lock held across the fetch, so the
/// window the two holds around it opened is closed and not merely rare.
///
/// What the split keeps is [`FriendsCache::begin`]'s shape, because that is
/// `CacheFriends`' own (383-406) and a child agent's arrival needs it: an agent
/// already held has its refcount raised and is not fetched again. Inside the
/// lock that is a hit and not a race, since an entry that is there has its list
/// in — which is what lets the offer's duplicate test (678-687) fire on a second
/// arrival for an agent whose first fill has not answered yet.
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
    /// down and the entry goes when the last client holding it leaves. The
    /// answer is **whether it went**, which is what [`Friendships::client_closed`]
    /// spends the login name with; the pin needs no such question because it reads
    /// `client.Name` off the `IClientAPI` the packet brought (`LLClientView.cs`
    /// 451), a name that belongs to the circuit closing and not to the agent.
    ///
    /// An agent the cache does not hold answers `false`: there is nothing to spend
    /// and nothing went.
    pub fn release(&mut self, agent: Uuid) -> bool {
        let Some(data) = self.users.get_mut(&agent) else {
            return false;
        };
        if data.refcount <= 1 {
            self.users.remove(&agent);
            true
        } else {
            data.refcount -= 1;
            false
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

    /// The row `owner`'s list holds for `other`, in place, under the same
    /// first-match rule [`Self::get_friend`] answers with.
    ///
    /// The two writers below need the row itself and not a copy of it, and
    /// [`Self::get_friends`] clones; this is the write-side of the same lookup.
    fn row_mut(&mut self, owner: Uuid, other: Uuid) -> Option<&mut FriendRow> {
        let text = other.to_string();
        let data = self.users.get_mut(&owner)?;
        data.friends.iter_mut().find(|row| row.friend == text)
    }

    /// `GrantRights` 916, `friend.MyFlags = rights`: the value the requester
    /// **grants** the friend, on the requester's own row for them.
    ///
    /// The pin writes into the `FriendInfo` object the array
    /// `GetFriendsFromCache` (1079-1088) handed out, which is the object in the
    /// dictionary, so one write is the whole of it. [`Self::get_friends`] clones,
    /// so a write into a clone would change nothing anybody reads and this writes
    /// the dictionary's own row under a fresh hold.
    ///
    /// Looking the row up again is **more** durable than the pin's write and not
    /// less: the array the pin holds is one `RecacheFriends` (1116-1125) can
    /// replace under it, and a write into a replaced array is a write into a list
    /// nobody reads. A row the list does not hold is nothing written, and 904-905
    /// has already found one, so that is only reachable if a refresh ran between
    /// the two — and there the pin's write is the one that lands nowhere.
    pub fn set_my_flags(&mut self, owner: Uuid, other: Uuid, rights: i32) {
        if let Some(row) = self.row_mut(owner, other) {
            row.my_flags = rights;
        }
    }

    /// `UpdateLocalCache` (1096-1109): `finfo.TheirFlags = rights` (1106) on the
    /// **friend's** row for the requester, which is what the requester granted
    /// them read from the other side of the same relation.
    ///
    /// 1099 holds the dictionary lock and 1101 calls `GetFriendsFromCache` inside
    /// it, which in C# is a second acquisition of a monitor the thread already
    /// holds and not a second lock. One hold is this, and the two lookups the pin
    /// makes — the friend's list and then the row in it — are the one walk below.
    ///
    /// 1102's `friends.Length > 0` and 1105's `finfo is not null` are both
    /// silent and both reachable, and a list the friend holds no entry in is the
    /// ordinary case rather than a rare one: [`Self::row_mut`] answers `None` for
    /// an agent the cache does not hold at all. The pin's write is into an object
    /// that list holds, so it too writes nothing there.
    pub fn set_their_flags(&mut self, owner: Uuid, other: Uuid, rights: i32) {
        if let Some(row) = self.row_mut(owner, other) {
            row.their_flags = rights;
        }
    }
}

/// What one door did. A door's answer is not a packet — the pin's five handlers
/// return `void` — so this is the record a test and a readout read, and every
/// variant is a branch the pin has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `OnInstantMessage` (682-687): the pair is already on the offerer's list,
    /// the alert went to them and the offer was not stored or forwarded.
    AlreadyFriends,
    /// `LocalFriendshipOffered` (960-971), `LocalFriendshipTerminated`
    /// (1012-1026) and `LocalGrantRights` (1028-1054) answered true: the friend
    /// holds a presence here and the message or packet went to them.
    DeliveredLocally,
    /// The friend holds no presence here. The pin asks presence and forwards to
    /// the other region; that leg is not ported, so nothing was sent and the
    /// service rows this door wrote before it stand.
    NotHere,
    /// `[FriendsService]` names no service, so the module the pin would have
    /// failed to load is not loaded and no door ran.
    NoService,
    /// `GrantRights` (899-901): the requester's own list is empty, so the method
    /// returns at 901 before it reads a row, stores a right or writes the (321)
    /// at 919. The pin logs nothing on this branch, and neither does this.
    NoList,
    /// `GrantRights` (904-905, 943-946): `GetFriend` (948-956) found no row for
    /// the friend on the requester's list, so `friend` is null and the method
    /// logs one debug line and returns without storing, without the (321) and
    /// without the local leg. The pin has no second reading of it: the log line
    /// at 945 is the whole of the branch.
    NoFriend,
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
    /// The login names of the clients the module is serving, by agent: the two
    /// parts `LLClientView` holds as `m_firstName` and `m_lastName` and joins at
    /// `Name` (451), which `AddFriendship` (755) and `OnDenyFriendRequest` (786)
    /// read off the packet's own `IClientAPI`.
    ///
    /// The pin needs no registry because the client is an argument; Ferroan's
    /// three doors are reached from the region's login-scene closure, which is
    /// given the agent and not the circuit, so the module holds the name for the
    /// session instead. [`Friendships::cache_friends`] is `OnNewClient`
    /// (352-373) and writes the entry, [`Friendships::client_closed`] is
    /// `OnClientClosed` (408-427) and spends it, and the lifetime is the client's
    /// either way. It is an `Arc` because [`Friendships`] is `Clone` and the
    /// dispatch holds two handles to one module.
    names: Arc<Mutex<HashMap<Uuid, (String, String)>>>,
    /// One ordered worker for the fills and the refreshes, standing in for the
    /// pin's `lock (m_Friends)` (86), which [`FriendsModule`] holds over the
    /// **whole dictionary** and across `GetFriendsFromService` (1123).
    ///
    /// It is one lock and not a lock per agent because that is the reference's:
    /// the pin's dictionary lock is the module's, so a fill for one agent holds
    /// out a fill for another, and per-agent ordering here would let two of them
    /// interleave where the pin serialises them. It is an async lock and not the
    /// pin's monitor because a `std::sync::Mutex` guard cannot cross an `await`
    /// and blocking a tokio task on one would stall the region's runtime; a
    /// `tokio::sync::Mutex` parks the caller instead, which is the same ordering
    /// with none of the thread held.
    ///
    /// What it buys is the whole of [`Self::cache_friends`]'s contract: the pin's
    /// `CacheFriends` (383-406) fills the list **inside** the lock, so a second
    /// caller for an agent the first is still filling waits and then reads the
    /// filled one. Two holds around the fetch — which is what this had before —
    /// let the second caller find the entry, raise the refcount, return `false`
    /// and read a list still empty, and the offer's duplicate test (678-687) is
    /// the door that reads it.
    ///
    /// Nothing here is a new bound. The lock queues one waiter per fill, refresh
    /// or duplicate test asked for and not yet answered, and its three sites are
    /// reached from two kinds of caller, and each kind has its own published
    /// bound. [`Self::recache`], which 748 and 987 reach through the accept, and
    /// the duplicate test in [`Self::offer`] at 678-687, which
    /// `GetFriendsFromCache` (1081) takes on the pin's own lock, are jobs on one
    /// viewer's circuit, and `client.generic-requests` caps those at eight
    /// admitted per circuit. [`Self::cache_friends`] is not one of them: its
    /// caller is [`crate::circuit_dispatch`]'s arrival fill, awaited at
    /// `circuit_dispatch.rs` 1307 before `serve_agent` attaches the viewer, and
    /// `serve_agent` is a task `dispatch` spawns behind the admission gate at 998,
    /// which holds `running.len()` under the `DISPATCH_CAPACITY` 908 hands it.
    /// That capacity is `ADMISSION_QUEUE * 2` (`simulation.rs` 142) on 40 root
    /// agents and 21 bypass roots (`:137-139`), and those two are
    /// `region.root-agents` and `region.root-bypass`. A fill is therefore bounded
    /// by the region's admission and a door by its circuit, neither of them new
    /// and neither owed an id here. The pin's monitor queues its threads the same
    /// way and publishes nothing for it.
    fill_order: Arc<tokio::sync::Mutex<()>>,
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
            // Empty until the first `OnNewClient`; see the field.
            names: Arc::new(Mutex::new(HashMap::new())),
            // Unheld until the first fill or refresh; see the field.
            fill_order: Arc::new(tokio::sync::Mutex::new(())),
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

    /// `OnNewClient` (352-373) whole: the name the module keeps for the session
    /// and `CacheFriends` (383-406), which is the refcount half from
    /// [`FriendsCache::begin`] and the fetch from [`FriendsClient::get_friends`].
    /// The pin runs both halves inside one `lock (m_Friends)` at 398; so does
    /// this, on [`Self::fill_order`], the async stand-in for it.
    ///
    /// `first` and `last` are the two the login carried, which
    /// [`Self::client_name`] joins as `LLClientView.Name` (451) does; the pin has
    /// no equivalent line because `OnNewClient` is handed the `IClientAPI` and
    /// reads `.Name` off it whenever a door asks. A re-entry overwrites, as a
    /// second `OnNewClient` for one agent would hand the module a second client.
    ///
    /// `OnNewClient` (372) calls the cache half for every client that is not an
    /// `INPC`, and the pin's comment at 365-371 says it must not be async: code
    /// after it can outrun it and read a still-empty list. A Ferroan login is
    /// already async, so that ordering comes from two places and this method owes
    /// both — the caller awaits it before it attaches the viewer, and the lock
    /// holds a second arrival for an agent this one is still filling until the
    /// list is in. The name is written before the refcount gate, so an agent the
    /// cache already holds is still named.
    ///
    /// The `false` answered for an agent the cache already holds is
    /// `CacheFriends`' own (383-406) and not a miss: with the fetch inside the
    /// lock, an entry that is there is an entry whose list is in, so the caller
    /// reads a filled one and the offer's duplicate test (678-687) fires. The two
    /// holds this used to run the fetch between published the entry and then
    /// answered, so a second arrival could read the empty list the first had not
    /// yet replaced.
    pub async fn cache_friends(&self, agent: Uuid, first: &str, last: &str) -> bool {
        {
            let mut names = self
                .names
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            names.insert(agent, (first.to_owned(), last.to_owned()));
        }
        // The pin's dictionary lock, held across the fetch as 398 holds it. A
        // second arrival for an agent this one is filling waits here and then
        // finds the list in.
        let _order = self.fill_order.lock().await;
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

    /// `OnClientClosed`'s dictionary half (418-424), and the name half the pin
    /// needs no line for because the client it read `.Name` off is the one being
    /// closed. `m_OnlineFriendsCache`'s removal at 419 belongs with `StatusChange`,
    /// which is not ported.
    ///
    /// The name goes **when the entry goes** and not on the first close. Two
    /// sessions for one agent are the case the refcount exists for
    /// ([`FriendsCache::begin`]'s own reason at 653-655: a second viewer logging
    /// in as an agent already seated must not drop the first one's list), and the
    /// pin survives them without a registry because 451 is a property of the
    /// closing circuit and not of the agent. Spending the name unconditionally
    /// left the registry shorter than the entry: the first of two closes dropped
    /// it while the second session was still served, and that session's accept
    /// (755) and decline (786) then named nobody, because [`Self::client_name`]
    /// answers the empty join for an agent it holds no name for. The pin has no
    /// such answer — its `client` cannot be null — so this is the stand-in's own
    /// contract and the entry's lifetime is the one that matches it.
    pub fn client_closed(&self, agent: Uuid) {
        if self.cache.lock_for_write().release(agent) {
            self.names
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .remove(&agent);
        }
    }

    /// **The offer.** `FriendsModule.OnInstantMessage` (667-696), which is
    /// reached from `HandlerImprovedInstantMessage` (9126-9149) raising
    /// `OnInstantMessage` — the subscription `OnNewClient` makes at 354, the
    /// first of the six, and the one every client holds.
    ///
    /// The order is the pin's and every step of it is observable:
    ///
    /// 1. 678-687 — the offerer's own list is read and a row for `to` ends it
    ///    with an alert. The read is taken on [`Self::fill_order`], because
    ///    `GetFriendsFromCache` takes the pin's dictionary lock at 1081 and
    ///    `RecacheFriends` holds that lock across its service call at 1120: an
    ///    offer raised while a fill or a refresh of that list is outstanding
    ///    waits for the list that was published and not for the one the entry
    ///    was published with. `GetFriendsFromCache` answers the empty array for
    ///    an agent the cache does not hold (1087), so an offer from a viewer
    ///    whose list was never cached is not stopped here; that is the pin's
    ///    shape too, and [`Friendships::cache_friends`] at login is what keeps
    ///    it rare.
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
        // 678-687, and 1081's `lock (m_Friends)` around the read it makes.
        // `GetFriendsFromCache` (1079-1088) takes the dictionary lock that
        // `RecacheFriends` (1120) holds across `GetFriendsFromService`, so an
        // offer raised while a fill or a refresh of the offerer's own list is
        // outstanding waits for it and then reads the list that was published.
        // Read outside the ordering the offer reads the list the entry was
        // published with, misses the pair an accept wrote at 742, and stores zero
        // rights over that row at 691 — a store the pin never reaches, because
        // 682-686 has already returned. The alert below is outside the lock, as
        // the pin's is: 1086 answers and releases before 682 reads the array.
        let already_a_friend = {
            let _order = self.fill_order.lock().await;
            self.cache
                .lock_for_read()
                .get_friend(offer.from_agent, offer.to_agent)
                .is_some()
        };
        if already_a_friend {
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
        // 742: StoreFriendships(agentID, friendID) — both directions, each with
        // CanSeeOnline.
        //
        // The stamp is read **after** these two writes and not before them.
        // `GridInstantMessage`'s constructor stamps the timestamp
        // (`GridInstantMessage.cs` 95-102) and the message is built inside
        // `LocalFriendshipApproved` at 979-980, which 755 reaches only once
        // 742 has returned — so a store that took time is inside the message's
        // own time and not before it, and a reply cannot be stamped with an
        // earlier second than the write that caused it.
        self.store_friendships(agent, friend).await;
        // 745: ccm?.CreateCallingCard(agentID, friendID, UUID.Zero). A
        // Ferroan region registers no ICallingCardModule, so the null-conditional
        // call is a no-op.
        // 748: RecacheFriends(client).
        self.recache(agent).await;
        // 755: LocalFriendshipApproved(agentID, client.Name, friendID), which is
        // 973-994 — the message to the friend, the friend's own calling card,
        // and the friend's list re-read.
        let name = self.client_name(agent);
        let stamp = self.stamp(frame).await;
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
        // 779: DeleteFriendship(agentID, friendID). The stamp is read after it,
        // for the reason `accept` documents: 1002-1003 builds the message inside
        // `LocalFriendshipDenied`, which 786 reaches once 779 has returned.
        self.delete_friendship(agent, friend).await;
        // 786: LocalFriendshipDenied(agentID, client.Name, friendID).
        let name = self.client_name(agent);
        let stamp = self.stamp(frame).await;
        let message =
            self.response_message(agent, &name, friend, DIALOG_FRIENDSHIP_DECLINED, &stamp);
        if self.deliver_message(frame, friend, &message).await {
            return (Outcome::DeliveredLocally, none);
        }
        // 789-801 is the grid leg including its else, and 799's warning is the
        // only thing it adds when the region cannot be found.
        (Outcome::NotHere, none)
    }

    /// **The termination.** `FriendsModule.RemoveFriendship` (804-832), which
    /// `HandlerTerminateFriendship` (`LLClientView.cs` 9175-9181) raises from
    /// `ExBlock.OtherID` and which `OnNewClient` subscribes at 361 for every
    /// client that is not an `INPC`.
    ///
    /// The order is the pin's and every step of it is observable:
    ///
    /// 1. 806 — `DeleteFriendship(agentID, exfriendID)`, both directions, and
    ///    806's `!` tests its answer. The alert at 807 is **unreachable**:
    ///    [`Self::delete_friendship`] ends in `return true` of its own at 1154 and
    ///    reads neither of its two service calls, so no viewer can be sent it. It
    ///    would be the wrong packet on a region that could raise it either way —
    ///    `SendAlertMessage` (`LLClientView.cs` 3186-3192) is a (134) and
    ///    [`Self::alert`] writes `ViewerAlert::Dialog`, the (135) that
    ///    `SendAgentAlertMessage` (3232-3244) makes — which is the divergence the
    ///    entry records rather than ports, for a reader who makes one reachable.
    /// 2. 810 — `RecacheFriends(client)`, with no list guard of its own:
    ///    [`Self::recache`] carries 1122's `TryGetValue`.
    /// 3. 812 — `client.SendTerminateFriend(exfriendID)`, the asker's own (300),
    ///    which the answer carries and the circuit builds.
    /// 4. 819 — `LocalFriendshipTerminated(agentID, exfriendID)`, the friend's
    ///    own (300) through the frame. 820's `return` is the whole of the local
    ///    branch and it runs **before** 822-829 and not after, so a friend found
    ///    here ends the method and a friend on another region does not.
    ///
    /// There is no list guard between 804 and 812 and none on the cache, unlike
    /// [`Self::grant_rights`]'s two, so a viewer whose list was never cached still
    /// removes the relation and still gets its (300). That is what lets the
    /// circuit's side of this door be unconditional on [`Outcome`]: the answer is
    /// `None` only when the module never ran.
    ///
    /// The payload is the door's own `friend` echoed and not a second reading, for
    /// the reason [`Self::accept`]'s (322) is `vec![friend]` and not a presence
    /// walk: the circuit writes the packet on the asker's circuit, where
    /// `AgentData.AgentID` is the asker's own id (4170) and `ExBlock.OtherID` is
    /// this one value.
    ///
    /// # The two halves (Q972's FIX 2)
    ///
    /// This method is the pin's whole door in one call.
    /// [`Self::terminate_asker`] and [`Self::terminate_friend`] are the same door
    /// at the seam the pin's own order draws: 812's `client.SendTerminateFriend`
    /// runs **before** 819 looks for the friend, so a caller that has to put
    /// 812's packet on the wire before the friend's leg can start needs the seam
    /// and not the whole. [`friendship_terminate`] is that caller: it runs the
    /// same two halves and sends 812's reply between them.
    ///
    /// **The two entry points are one body and not two spellings of the order.**
    /// [`Self::terminate_at_seam`] holds 804-832 once and [`Seam`] says whether
    /// the payload 812 produces is handed back or sent, so a swap of the two
    /// halves moves both entry points together — and the recording's comparison,
    /// which drives the wrapper, reads the order this method runs. This is what a
    /// test calls, and the pair it answers is the two halves in the pin's order,
    /// so neither it nor [`Outcome`] moves.
    pub async fn terminate(
        &self,
        frame: &TerrainFrame,
        agent: Uuid,
        friend: Uuid,
    ) -> (Outcome, Option<Uuid>) {
        self.terminate_at_seam(frame, agent, friend, Seam::Returned)
            .await
    }

    /// 804-832 in **one** body, the pin's whole door with 812's payload going
    /// wherever [`Seam`] says.
    ///
    /// This is the only spelling of the door's order, and the reason is the
    /// review's check 4: [`Self::terminate`] and [`friendship_terminate`] were
    /// each a copy of it, the copy the recording's comparison drives being the
    /// wrapper's, so a swap of the two halves inside the other one moved nothing
    /// any recorded case read. The two entry points now differ in one place and
    /// one place only — whether the payload crosses [`Seam::Parts`]'s channel at
    /// 812's position or comes back as the return value.
    ///
    /// Both [`tracing::debug!`] lines run on either arm. Each names a fact about
    /// the door rather than about the caller, neither is read back, and the
    /// wrapper's own copy of them is what made the two bodies drift apart in the
    /// first place.
    async fn terminate_at_seam(
        &self,
        frame: &TerrainFrame,
        agent: Uuid,
        friend: Uuid,
        seam: Seam<'_>,
    ) -> (Outcome, Option<Uuid>) {
        // 804-812, and `None` is the gate alone: a region that never subscribed
        // the handler has no friend's leg worth running, so it answers `Missing`
        // and stops.
        let Some(friend) = self.terminate_asker(agent, friend).await else {
            if let Seam::Parts(parts) = seam {
                let _ = parts.send(Ok(SceneReply::Missing)).await;
            }
            tracing::debug!(
                "ferroan-region: the termination of {friend} by {agent} found no friends module"
            );
            return (Outcome::NoService, None);
        };
        // 812: the asker's own circuit builds the (300) from this payload, and it
        // is available here — before 819 looks for the friend.
        if let Seam::Parts(parts) = seam {
            let _ = parts.send(Ok(SceneReply::TerminateFriend(friend))).await;
        }
        // 819-831: the friend's leg, which the asker's answer no longer waits on.
        // The payload rides it either way, because 812 has already gone out.
        let outcome = self.terminate_friend(frame, agent, friend).await;
        tracing::debug!(
            "ferroan-region: the termination of {friend} by {agent} ended in {outcome:?}"
        );
        (outcome, Some(friend))
    }

    /// 804-812: the **asker's** half of [`Self::terminate`], the pin's method
    /// from its first statement to its `SendTerminateFriend`.
    ///
    /// The answer is the (300)'s payload — the friend 812 names — and `None`
    /// exactly when the module never ran, `registered()` being false for want of
    /// a `[FriendsService]` connector, so 806 wrote nothing and 812 was not
    /// reached. That is the whole of this half's refusals: `RemoveFriendship` has
    /// no list guard and no cache guard, `DeleteFriendship` (1154) answers its
    /// own `true` and `RecacheFriends` (1122) answers nothing, so there is no
    /// second stop for [`Self::grant_rights`]'s two guards to be beside.
    ///
    /// 810's `RecacheFriends(client)` is here and not in [`Self::terminate_friend`]:
    /// it re-reads the **asker's** list, and the friend's re-read at 1020 is
    /// inside the friend's half.
    pub async fn terminate_asker(&self, agent: Uuid, friend: Uuid) -> Option<Uuid> {
        if !self.client.registered() {
            return None;
        }
        // 806: DeleteFriendship(agentID, exfriendID) — both directions, and an
        // answer of `true` the pin's own body supplies.
        self.delete_friendship(agent, friend).await;
        // 810: RecacheFriends(client), the asker's list re-read.
        self.recache(agent).await;
        // 812: client.SendTerminateFriend(exfriendID). The packet is the answer's
        // and the asker's own circuit builds it; this is the point at which it
        // becomes available, and it is available before the friend is looked for.
        Some(friend)
    }

    /// 819-831: the **friend's** half of [`Self::terminate`], which is
    /// `LocalFriendshipTerminated` and the grid leg a miss falls through to.
    ///
    /// [`Outcome::DeliveredLocally`] is 1015's found them, 1018's packet queued
    /// on their feed and 1022's `return true`; [`Outcome::NotHere`] is 1015's
    /// null, which at the pin falls through to 822-831 and here is the leg
    /// **Q980** ports in both directions. A friend signed into another region
    /// therefore hears nothing yet: the asker's own (300) at 812 has gone out
    /// whatever, and the friend's half is the region-to-region call, not a packet
    /// this region can write.
    pub async fn terminate_friend(
        &self,
        frame: &TerrainFrame,
        agent: Uuid,
        friend: Uuid,
    ) -> Outcome {
        if !self.local_terminated(frame, friend, agent).await {
            // 822-831 is the grid leg: `GetAgents`, `GetRegionByUUID` off
            // `m_Scenes[0].RegionInfo.ScopeID` and the connector's
            // `FriendshipTerminated`. Not ported, and the asker's (300) at 812
            // has already gone out, so this is the one branch where the door
            // still answers a payload.
            return Outcome::NotHere;
        }
        Outcome::DeliveredLocally
    }

    /// **The rights.** `FriendsModule.GrantRights` (891-946), which
    /// `HandleGrantUserRights` (`LLClientView.cs` 12427-12433) raises from the
    /// first `Rights` block's `AgentRelated` and `RelatedRights` and which
    /// `OnNewClient` subscribes at 362.
    ///
    /// The order is the pin's:
    ///
    /// 1. 895-897 — one `LogDebug` naming the requester, the new rights and the
    ///    friend, before any read. It is not ported: [`Self::local_grant_rights`]
    ///    and [`Outcome`] carry the same three values and the entry records the
    ///    line.
    /// 2. 899-901 — the requester's own list, and **empty answers here**:
    ///    `GetFriendsFromCache` hands the array out and 900 returns on
    ///    `friends.Length == 0` before a single row is read, with no log line and
    ///    no packet. [`Outcome::NoList`].
    /// 3. 904-905 — `GetFriend(friends, friendID)`, whose `foreach` takes the
    ///    first row whose `Friend` is the friend's text (948-956). Null answers
    ///    943-946: one `LogDebug` at 944 and nothing else. [`Outcome::NoFriend`].
    /// 4. 908-912 — `StoreRights(requester, friendID, rights)` and, on its
    ///    `false`, "Unable to grant rights." — unreachable for the reason
    ///    [`Self::store_rights`] gives.
    /// 5. 915-916 — `int myFlags = friend.MyFlags;` **then** `friend.MyFlags = rights`.
    ///    The read is the requester's row's own `MyFlags`, which is what the
    ///    requester granted them before, and it is what 926 hands the local leg as
    ///    `oldRights`. The write lands on the same row and [`Self::grant_rights`]
    ///    takes both under the pin's one lock.
    /// 6. 919 — `remoteClient.SendChangeUserRights(requester, friendID, rights)`
    ///    under the pin's own comment at 918 ("Always send this back to the
    ///    original client"), and **before** 926's local leg, so the answer carries
    ///    it whether or not the friend is here.
    /// 7. 926-927 — `LocalGrantRights(requester, friendID, myFlags, rights)` and
    ///    927's `return` when it answers true. 929-940 is the grid leg with the
    ///    TODO at 936-937 and the connector's `GrantRights` at 938.
    ///
    /// `requester` is `remoteClient.AgentId` (893) and the region is given the
    /// agent rather than the client, so `agent` is it; the payload echoes
    /// `friend` and `rights` and not the requester, because the circuit that
    /// writes the (321) reads `AgentData.AgentID` off its own `expect` (13442) and
    /// `AgentRelated` needs only the counterparty.
    ///
    /// # The two halves (Q972's FIX 2)
    ///
    /// As with [`Self::terminate`], this method is the pin's whole door in one
    /// call and [`Self::grant_asker`] and [`Self::grant_friend`] are the same
    /// door at the seam its own order draws: 919's `SendChangeUserRights` runs
    /// **before** 926 looks for the friend, under the pin's own comment at 918.
    /// [`friendship_grant_rights`] is that caller: it runs the same two halves
    /// and sends 919's reply between them. **One body and not two spellings of
    /// the order**, for the reason [`Self::terminate_at_seam`] gives, and with
    /// one difference the termination does not have: these two halves cannot be
    /// swapped at all, because 926 takes 915's `myFlags` out of the asker's half.
    /// Its order is therefore witnessed by where 919's part crosses and not by a
    /// swap, and [`Self::grant_at_seam`] is the body both entry points run.
    pub async fn grant_rights(
        &self,
        frame: &TerrainFrame,
        agent: Uuid,
        friend: Uuid,
        rights: i32,
    ) -> (Outcome, Option<(Uuid, i32)>) {
        self.grant_at_seam(frame, agent, friend, rights, Seam::Returned)
            .await
    }

    /// 893-940 in **one** body, the pin's whole door with 919's payload going
    /// wherever [`Seam`] says, and the same arrangement
    /// [`Self::terminate_at_seam`] gives the termination.
    ///
    /// The three stops of the asker's half are the only ones that answer
    /// [`SceneReply::Missing`], and none of them runs the friend's leg; 919 runs
    /// unconditionally once 905 has found a row, so the payload is the same pair
    /// of values however the friend's leg answered.
    async fn grant_at_seam(
        &self,
        frame: &TerrainFrame,
        agent: Uuid,
        friend: Uuid,
        rights: i32,
        seam: Seam<'_>,
    ) -> (Outcome, Option<(Uuid, i32)>) {
        // 893-919. The outcome is read only when the pair is `None`, where it is
        // the pin's own of three stops and none of them runs the friend's leg.
        let (outcome, asker) = self.grant_asker(agent, friend, rights).await;
        let Some((friend, rights, old_rights)) = asker else {
            // 919 was not reached, so the outcome is the pin's own stop and the
            // payload is `None` for all three of them.
            if let Seam::Parts(parts) = seam {
                let _ = parts.send(Ok(SceneReply::Missing)).await;
            }
            tracing::debug!(
                "ferroan-region: the rights grant of {rights} to {friend} by {agent} ended in {outcome:?}"
            );
            return (outcome, None);
        };
        // 919: the requester's own circuit builds the (321) from this pair, and it
        // is available here — before 926 looks for the friend.
        if let Seam::Parts(parts) = seam {
            let _ = parts
                .send(Ok(SceneReply::ChangeUserRights { friend, rights }))
                .await;
        }
        // 926-940: the friend's leg, which the requester's answer no longer waits
        // on. 919 rides the answer on either branch, so the payload is the same
        // pair of values however it answered.
        let delivered = self
            .grant_friend(frame, friend, agent, old_rights, rights)
            .await;
        tracing::debug!(
            "ferroan-region: the rights grant of {rights} to {friend} by {agent} ended in {delivered:?}"
        );
        (delivered, Some((friend, rights)))
    }

    /// 893-919: the **requester's** half of [`Self::grant_rights`], the pin's
    /// method from its first statement to its `SendChangeUserRights`.
    ///
    /// The pair is the one the door's answer carries, with 915's `myFlags`
    /// appended as the third value because 926 needs it and 916 has already
    /// written over the row. It is `Some` exactly on the path that ran 919, and
    /// the [`Outcome`] beside it is read by [`Self::grant_rights`] only when it
    /// is `None`, where it is the pin's own stop: 919 runs unconditionally once
    /// 905 has found a row, so the three stops — [`Outcome::NoService`] at the
    /// gate, [`Outcome::NoList`] at 900-901 and [`Outcome::NoFriend`] at
    /// 904-905 — are the whole of this half, and [`Outcome::NotHere`] and
    /// [`Outcome::DeliveredLocally`] belong to the friend's half. On the sent
    /// path it answers [`Outcome::DeliveredLocally`] for 919's own delivery and
    /// [`Self::grant_rights`] puts the friend's half's outcome in its place.
    ///
    /// The three stops are why the outcome rides beside the pair and not alone:
    /// `NoList` and `NoFriend` both answer [`SceneReply::Missing`] on the
    /// circuit, and the outcome is the only thing that tells 901's return, which
    /// read no row, from 905's, which read one and found no match.
    pub async fn grant_asker(
        &self,
        agent: Uuid,
        friend: Uuid,
        rights: i32,
    ) -> (Outcome, Option<(Uuid, i32, i32)>) {
        if !self.client.registered() {
            return (Outcome::NoService, None);
        }
        // 899: GetFriendsFromCache(requester) and 904: GetFriend on the array it
        // handed out. One hold here where the pin takes the dictionary lock once
        // (1081) and reads the array it returned twice, because the array *is*
        // the guarded thing and a second [`FriendsCache::get_friend`] would clone
        // it again to answer a question the first clone already answers.
        let text = friend.to_string();
        let found = {
            let friends = self.cache.lock_for_read().get_friends(agent);
            // 900-901: `if (friends.Length == 0) return;`. `GetFriendsFromCache`
            // answers `EMPTY_FRIENDS` for an agent the cache does not hold
            // (1087), so a viewer whose list was never cached is stopped here
            // rather than at 904, as at the pin.
            if friends.is_empty() {
                return (Outcome::NoList, None);
            }
            // 904: GetFriend(friends, friendID), the first match and 915's read
            // of `friend.MyFlags` before 916 overwrites it.
            friends
                .iter()
                .find(|row| row.friend == text)
                .map(|row| row.my_flags)
        };
        let Some(old_rights) = found else {
            // 904-905 found nothing, so 942-945 logs the miss and returns: no
            // store, no (321) and no local leg.
            tracing::debug!(
                "ferroan-region: a rights grant named {friend} and {}'s list holds no row for them, so the grant was not stored and the (321) at 919 was not written",
                agent
            );
            return (Outcome::NoFriend, None);
        };
        // 908-912: StoreRights(requester, friendID, rights), whose `false` the
        // pin tests and its own body never answers.
        self.store_rights(agent, friend, rights).await;
        // 916: friend.MyFlags = rights, on the requester's own row. 915 has
        // already read the old value into `old_rights`.
        self.cache
            .lock_for_write()
            .set_my_flags(agent, friend, rights);
        // 919: remoteClient.SendChangeUserRights(requester, friendID, rights).
        // The packet is the answer's and the requester's own circuit builds it;
        // this is the point at which it becomes available, and it is available
        // before the friend is looked for.
        (
            Outcome::DeliveredLocally,
            Some((friend, rights, old_rights)),
        )
    }

    /// 926-940: the **friend's** half of [`Self::grant_rights`], which is
    /// `LocalGrantRights` and the grid leg a miss falls through to.
    ///
    /// [`Outcome::DeliveredLocally`] is 1030's found them, the batch queued and
    /// 1049's `return true`; [`Outcome::NotHere`] is 1030's null, or a batch the
    /// feed refused whole (Q972's FIX 3), which at the pin falls through to
    /// 929-940 and here is the leg **Q980** ports. A friend signed into another
    /// region keeps the `TheirFlags` it had, exactly as it keeps one at the pin,
    /// because 1047's `UpdateLocalCache` runs only inside 1026's local branch —
    /// and the requester's own (321) at 919 has gone out whatever.
    ///
    /// The parameters are [`Self::local_grant_rights`]'s in the same order, so
    /// the hand-over between the two halves reorders nothing; the pin's 926 names
    /// them `userID, friendID, myFlags, rights`.
    pub async fn grant_friend(
        &self,
        frame: &TerrainFrame,
        friend: Uuid,
        requester: Uuid,
        old_rights: i32,
        new_rights: i32,
    ) -> Outcome {
        if self
            .local_grant_rights(frame, friend, requester, old_rights, new_rights)
            .await
        {
            return Outcome::DeliveredLocally;
        }
        // 929-940 is the grid leg, and 938's `GrantRights` is the form the
        // inbound half of this file's header serves.
        Outcome::NotHere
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

    /// `StoreRights` (1133-1137): **one** direction, the requester's own row for
    /// the friend, and a `true` the pin's own body supplies at 1136 rather than
    /// the service's answer — 1135 calls `FriendsService.StoreFriend` and drops
    /// its return. That is why 910's "Unable to grant rights." is unreachable,
    /// the same shape as 807's and for the same reason.
    ///
    /// One call and not [`Self::store_friendships`]'s two: 908 passes the rights
    /// the (320) carried in place of `FriendRights.CanSeeOnline` and writes the
    /// relation one way only, leaving the friend's row for the requester to be
    /// corrected by [`Self::update_local_cache`] at 1047 when the friend is here.
    ///
    /// No new service form. This is the same `POST` [`Self::store_friendships`]
    /// makes twice at 742 through [`FriendsClient::store_friend`], so
    /// `fixtures/friends/` gains nothing and the connector gains no method.
    async fn store_rights(&self, agent: Uuid, friend: Uuid, rights: i32) -> bool {
        self.client.store_friend(agent, friend, rights).await;
        // 1136: `return true`, whatever the call answered.
        true
    }

    /// `RecacheFriends` (1116-1125): re-read the list for one agent, and write
    /// it only if the cache holds them. An agent it does not hold is left alone,
    /// which is the pin's `TryGetValue` guard at 1121-1124.
    ///
    /// On the same lock as the fill and for the same reason: the pin's one call
    /// site is `AddFriendship` (748) inside the module's thread, so two refreshes
    /// for one agent cannot overlap there, and here they can — a second viewer
    /// accepting for an agent the first one's accept is still refreshing would
    /// otherwise install whichever service call answered last and not the one
    /// asked for last. The check is taken **inside** the lock, so a departure
    /// between it and the install cannot leave it answering for an entry that has
    /// since gone; [`FriendsCache::install`] would have refused that write anyway,
    /// and the guard is the pin's.
    async fn recache(&self, agent: Uuid) {
        let _order = self.fill_order.lock().await;
        if !self.cache.lock_for_read().is_cached(agent) {
            return;
        }
        let friends = self.client.get_friends(agent).await;
        self.cache.lock_for_write().install(agent, friends);
    }

    /// `LocalFriendshipTerminated` (1012-1026): the friend's own (300), then a
    /// re-read of their list.
    ///
    /// 1014's `LocateClientObject(exfriendID)` is [`Self::locate`], and 1017's
    /// comment — "the friend in this sim as root agent" — is the gate's.
    ///
    /// 1018 is `friendClient.SendTerminateFriend(userID)`, which is
    /// [`TerrainFrame::send_viewer_packets`] and not a circuit's own `LLClientView`
    /// call: the friend is a second viewer on a second circuit and the region
    /// cannot name it. `AgentData.AgentID` is `m_agentId` (4170) on **the
    /// friend's** circuit, so the region writes the friend's own id and the asker
    /// into `ExBlock.OtherID`; each side names itself and holds the other.
    /// `AgentData.SessionID` is `SessionId` (4171) and the region cannot hold it,
    /// so it goes nil and the circuit's `avatar_payloads` arm stamps the session
    /// it took at `UseCircuitCode`.
    ///
    /// 1020's `RecacheFriends(friendClient)` runs after the send and only when
    /// 1015 found them, so the re-read is **beside** the send and not inside an
    /// answer to it: 1017's `if (friendClient is not null)` is the one gate the
    /// pin puts on both statements, and `sent` is not a second gate. The pin reads
    /// no answer from `SendTerminateFriend` — `OutPacket` (4173) returns nothing —
    /// so at the pin a `LocateClientObject` that found the friend has already
    /// written the (300) onto an outbox that refuses nothing and reaches 1020 with
    /// the friend's list still holding the asker.
    ///
    /// Gating the re-read on the feed's answer is what a port that has an answer
    /// is tempted to read it for, and it is wrong here. [`post_viewer_packets`]
    /// answers `false` for a feed with no room, and by then [`Self::terminate_asker`]
    /// has run 806's `DeleteFriendship` and 810's `RecacheFriends` for the asker,
    /// so the service holds neither row while the **friend's** cached list still
    /// holds the ex-requester. A later `GrantRights` from that ex-friend then
    /// passes 904-905's `GetFriend` against the stale row and 908's `StoreRights`
    /// writes the deleted relation back with the rights just granted — the review
    /// found it that way, filling the friend's feed, ending the friendship,
    /// draining the feed and granting back, and the row came back at rights 7.
    /// 810's re-read is why the asker's own list is not the one that lies: the
    /// friend's is.
    ///
    /// So `sent` gates nothing on this side but the figure it answers with. The
    /// door still answers `NotHere` for a friend who is very much here, which is
    /// the one place this port can say something the pin cannot, and the (300)
    /// itself is preserved behind the refusal like any other batch
    /// (`AvatarPackets::push_batch`), so the friend's viewer hears it when the
    /// circuit reads again rather than never.
    async fn local_terminated(&self, frame: &TerrainFrame, friend: Uuid, asker: Uuid) -> bool {
        if !self.locate(frame, friend).await {
            return false;
        }
        let packet = TerminateFriendship {
            agent_data: terminate_friendship::AgentData {
                agent_id: friend,
                session_id: Uuid::nil(),
            },
            ex_block: terminate_friendship::ExBlock { other_id: asker },
        };
        let sent = post_viewer_packets(
            frame,
            friend,
            vec![AvatarPacket::TerminateFriendship(packet)],
        )
        .await;
        // 1020: RecacheFriends(friendClient). Inside 1015's branch and not inside
        // any answer to 1018's send, which is the branch 1017 opens.
        self.recache(friend).await;
        sent
    }

    /// `LocalGrantRights` (1028-1054): the notice for a CanSeeOnline bit that
    /// moved and the (321) that carries the new value, as **one** post.
    ///
    /// 1030's `LocateClientObject(friendID)` is [`Self::locate`]. 1033's
    /// `changedRights = newRights ^ oldRights` takes `oldRights` from 926's third
    /// argument, the `myFlags` **915 read out of the requester's own row** for the
    /// friend. 915 reads and 916 writes one row, and the order is what makes the
    /// operand safe: nothing here reads the cache before 1047, which lands on the
    /// friend's row for the requester and its `TheirFlags`.
    ///
    /// 1034's `onlineBitChanged` gates on that XOR and not on `newRights` alone,
    /// so a grant that sets CanSeeOnline to the value the row already holds sends
    /// no notice — 1037 then asks the other question, which is whether the *new*
    /// rights carry the bit, and answers `SendAgentOnline` (3446-3462) or
    /// `SendAgentOffline` (3464-3478) with an array of the requester's own id.
    /// Both are reliable and both are `Task` (3460-3461, 3476-3477), which is the
    /// flags 322 and 323 carry.
    ///
    /// 1043's `changedRights != 0` gate makes the whole batch **empty** when
    /// nothing moved: no notice, no (321), and still 1047's `UpdateLocalCache`
    /// and still 1049's `return true`. That is reachable — a viewer granting the
    /// rights the row already holds — and an empty post is the frame taking a
    /// request and writing nothing, which is the same nothing the three
    /// `OutPacket` calls it replaces would have left.
    ///
    /// 1044's `SendChangeUserRights(userID, friendID, newRights)` stamps the
    /// **requester** as `AgentData.AgentID` (13442) on the friend's circuit too,
    /// because `userID` here is the requester; the circuit's own (321) at 919
    /// carries the same value, so the two packets agree on both circuits.
    ///
    /// As with [`Self::local_terminated`], the pin reads no answer from any of the
    /// three sends, so this reads [`post_viewer_packets`]'s one for all of them
    /// and `UpdateLocalCache` runs only when the whole batch was taken.
    ///
    /// That answer is the reason the batch is admitted **whole** and not one
    /// packet at a time, and the reason it matters here and not at the
    /// termination: the two are one update. 916 wrote the new rights into the
    /// requester's row before 926 ran and ungated by any answer, so a repeat of
    /// the same grant reads them back and 1033's XOR is 0 — the lost pair cannot
    /// come back that way. 1047 is the write that can be left behind, and it puts
    /// the new rights in the **friend's** row for the requester, so a batch that
    /// took the notice and lost the (321) left the friend's cache current and the
    /// friend's viewer stale, where a batch refused whole leaves both stale.
    ///
    /// A refusal is not the end of the pair either. The frame's
    /// `Request::ViewerPackets` arm goes through `Scene::send_batch`, so a batch
    /// the bound has no room for is **preserved** in the feed's one slot and
    /// offered back by the next drain that leaves room for it: the original notice
    /// and the original (321) arrive in 1035-1044's order when the viewer's
    /// circuit reads again, behind whatever the queues took in the meantime. The
    /// bound does not move for it — the slot is counted against
    /// [ferroan_scene::MAX_AVATAR_PACKETS] beside the queues, and
    /// `region.avatar-preserved` holds the readout.
    ///
    /// 1047 stays gated on the answer and not on the park. The pin runs it over a
    /// send that answered nothing and this port has an answer, and a batch
    /// preserved is a batch the friend's viewer has not been handed, so the
    /// friend's row for the requester stays where it was until a grant that **is**
    /// taken writes it. What that leaves is one stale figure and no wrong one:
    /// 915 reads the requester's own row's `MyFlags` and 904's `GetFriend` reads
    /// the same list, so nothing ported reads the friend's `TheirFlags` back, and
    /// the review's own repeat of the revocation then runs 1047 over an empty
    /// batch — which is 1043-1049's behaviour at the pin exactly.
    ///
    /// An empty batch is not a refusal and is not posted: 1043's gate leaves
    /// nothing to post when the XOR moved nothing, and it reads as sent so that
    /// 1047 runs over it exactly as 1047 runs at the pin.
    async fn local_grant_rights(
        &self,
        frame: &TerrainFrame,
        friend: Uuid,
        requester: Uuid,
        old_rights: i32,
        new_rights: i32,
    ) -> bool {
        if !self.locate(frame, friend).await {
            return false;
        }
        let changed = old_rights ^ new_rights;
        let mut packets: Vec<AvatarPacket> = Vec::new();
        // 1034-1041: the notice, only when the bit that moved is CanSeeOnline.
        if changed & FRIEND_RIGHTS_CAN_SEE_ONLINE != 0 {
            // 1037-1040: `SendAgentOnline` when the new rights carry the bit and
            // `SendAgentOffline` when they do not, one id in an array either way.
            let notice =
                if new_rights & FRIEND_RIGHTS_CAN_SEE_ONLINE == FRIEND_RIGHTS_CAN_SEE_ONLINE {
                    AvatarPacket::OnlineNotification(OnlineNotification {
                        agent_block: vec![online_notification::AgentBlock {
                            agent_id: requester,
                        }],
                        omitted_trailing_blocks: 0,
                    })
                } else {
                    AvatarPacket::OfflineNotification(OfflineNotification {
                        agent_block: vec![offline_notification::AgentBlock {
                            agent_id: requester,
                        }],
                        omitted_trailing_blocks: 0,
                    })
                };
            packets.push(notice);
        }
        // 1043-1044: the (321), only when something moved at all.
        if changed != 0 {
            packets.push(AvatarPacket::ChangeUserRights(ChangeUserRights {
                agent_data: change_user_rights::AgentData {
                    agent_id: requester,
                },
                rights: vec![change_user_rights::Rights {
                    agent_related: friend,
                    related_rights: new_rights,
                }],
                omitted_trailing_blocks: 0,
            }));
        }
        let sent = if packets.is_empty() {
            true
        } else {
            post_viewer_packets(frame, friend, packets).await
        };
        if sent {
            // 1047: UpdateLocalCache(userID, friendID, newRights), on the
            // friend's row for the requester.
            self.update_local_cache(requester, friend, new_rights);
        }
        sent
    }

    /// `UpdateLocalCache` (1096-1109): the friend's row for the requester, with
    /// the rights the requester just granted.
    ///
    /// 1099's `lock (m_Friends)` and 1101's `GetFriendsFromCache(friendID)` are
    /// **one** hold here, because a C# monitor is reentrant for the thread that
    /// holds it and a `std::sync::Mutex` is not: [`FriendsCache::set_their_flags`]
    /// takes the row's list and the row in one walk. The pin's two silent guards
    /// at 1102 and 1105 are that method answering `None`.
    ///
    /// 1047 is the only call site any ported door reaches, so a friend on another
    /// region keeps the `TheirFlags` it had, exactly as it keeps one at the pin.
    fn update_local_cache(&self, requester: Uuid, friend: Uuid, rights: i32) {
        self.cache
            .lock_for_write()
            .set_their_flags(friend, requester, rights);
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
    /// The two parts are the ones **that login** carried, held by
    /// [`Self::cache_friends`] for the session and spent by [`Self::client_closed`].
    /// They are not a second read of the account: `GetFriendshipRequesterName`
    /// (728-732) is the only reader of the account on any of the three doors, and
    /// it serves the offer alone. The two disagree for a viewer whose account the
    /// service cannot answer while their circuit is open, and there the pin still
    /// names them by their login and so does this.
    ///
    /// An agent the module never saw `OnNewClient` for has no entry, and the pin
    /// has no case of it: its `client` is the packet's own and cannot be null.
    /// The region's dispatch cannot produce one either — `serve_agent` writes the
    /// entry before it admits the circuit and the three doors are reached only
    /// from a served circuit — so a miss is logged and answers the empty join, as
    /// [`ferroan_scene`]'s own `presence_name` answers a presence carrying
    /// neither look, rather than borrowing [`NAME_UNKNOWN`], which 731 reserves
    /// for a null account.
    fn client_name(&self, agent: Uuid) -> String {
        match self
            .names
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&agent)
        {
            Some((first, last)) => format!("{first} {last}"),
            None => {
                tracing::debug!(
                    "ferroan-region: a friendship door named an agent the module serves no client for, so its message carries no name: {agent}"
                );
                String::new()
            }
        }
    }

    /// `account.FirstName + " " + LastName` (731), the offer's name and the only
    /// one of the three doors that reads the account, and [`NAME_UNKNOWN`] for
    /// the account the service did not answer.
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

    /// `LocateClientObject` (574-587): does `to` hold a **root** presence here,
    /// with a viewer feed attached?
    ///
    /// The pin walks `m_Scenes` and each scene's presence collection and answers
    /// `null` for an agent it does not find, for a deleted presence and for a view
    /// child. [`TerrainFrame::seated`] answers the map hit and 580-581's
    /// `!IsChildAgent` in one, and `IsDeleted` has no counterpart: a presence the
    /// frame has deleted has left its map, as `TerrainFrame`'s own root walks
    /// record, so an entry in the map is a live one.
    ///
    /// Every one of the five doors runs this before it writes to a second viewer,
    /// and the pin's own comment on four of the six `Local*` callers says "as root
    /// agent" (965, 978, 1001, 1017); `LocalGrantRights` (1028-1054) carries no
    /// such comment and 1030 calls the same method. A view child holds a viewer
    /// feed of its own here, so without the test the packets go to a presence the
    /// pin answers `null` for and the door answers `DeliveredLocally` on it.
    ///
    /// It was one for Q914's three inside [`Self::deliver_message`] and is written
    /// once here because Q972's two need the same question without the message.
    async fn locate(&self, frame: &TerrainFrame, to: Uuid) -> bool {
        let seat = match frame.seated(to) {
            Ok(seat) => seat,
            Err(_) => return false,
        };
        // `seated` answers a `Pending` over a oneshot, and this runs on a spawned
        // answer and not on a thread of its own, so the wait is the async one.
        // `crates/ferroan-region/src/instant_message_door.rs` 292-294 blocks the
        // same read from its own worker thread; the two answer the same question
        // and only one of them is allowed to stop a thread.
        let Ok(Some(seat)) = seat.wait().await else {
            return false;
        };
        // 581: `!presence.IsChildAgent`.
        !seat.child
    }

    /// `LocalFriendshipOffered`'s gate (961-963) and the send at 966: the
    /// friend holds a **root** presence here and the message goes to them.
    ///
    /// The gate is [`Self::locate`] and the send is
    /// [`TerrainFrame::send_instant_message`], `SendInstantMessage` (1167-1256)
    /// onto that agent's circuit — the pair [`crate::instant_message_door`]
    /// already runs for `llInstantMessage`. A seat that cannot be read is the
    /// pin's exception and answers false, and so does a seat that is a child:
    /// 581's flag is the whole of the gate for all five doors, because the
    /// offer's `NotHere`, the accept's missing (322), the decline's silence, the
    /// termination's missing (300) and the rights' missing notice and (321) are
    /// all this one answer.
    async fn deliver_message(
        &self,
        frame: &TerrainFrame,
        to: Uuid,
        message: &ferroan_protocol::msgs::ImprovedInstantMessage,
    ) -> bool {
        if !self.locate(frame, to).await {
            return false;
        }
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

/// [`TerrainFrame::send_viewer_packets`]'s post and its answer folded into one
/// `bool`, the way the three Q914 doors fold theirs.
///
/// Both errors are the same nothing: a stopped frame refuses the question, and
/// a viewer the registry holds no feed for takes none of the batch. Either way
/// the packets did not reach the feed, which is the one thing the caller reads.
///
/// The answer is **not** the delivery. The feed is the last stop the region can
/// see and `true` means the frame thread queued the whole batch onto it, in the
/// order the module wrote it; what leaves the feed afterwards is the circuit's
/// own outbox, which the pin's `OutPacket` calls also write past.
///
/// Nor is `false` the loss, since Q972's second FIX: the arm this post reaches
/// goes through `Scene::send_batch`, which preserves a batch the bound had no
/// room for in the feed's one slot and offers it back on the next drain that
/// leaves room. So `false` says the viewer has not been handed the batch **yet**.
/// What the two callers do with the figure is one thing and one absence: 1047's
/// cache write waits for a batch the feed took, and 1020's re-read does not wait
/// for anything, which is the first of Q972's two FIXes.
async fn post_viewer_packets(frame: &TerrainFrame, to: Uuid, packets: Vec<AvatarPacket>) -> bool {
    match frame.send_viewer_packets(to, packets) {
        Ok(pending) => matches!(pending.wait().await, Ok(true)),
        Err(_) => false,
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

/// The bound on the parts channel [`friendship_terminate`] and
/// [`friendship_grant_rights`] build, and it is **one**: each of the two doors
/// answers the asker exactly once, with the payload 812's or 919's `Send`
/// produces or with [`SceneReply::Missing`] when the module never ran.
///
/// A channel of one never waits for room, so no readout is due for it and none
/// is added. That is the same reasoning [`ferroan_client::GROUP_ANSWER_PARTS`]
/// gives at three — "the largest number of parts one create can raise, so the
/// driver can never wait for room and a readout would never fire" — and the
/// bound that can be hit is the circuit's queue of requests, which is
/// `client.generic-requests` and already reported.
const FRIENDSHIP_ANSWER_PARTS: usize = 1;

/// Where 812's or 919's payload goes, and the **one** difference between the
/// pin's whole door and the circuit's arm that runs it.
///
/// [`Friendships::terminate`] and [`friendship_terminate`] are the same door, and
/// they were two spellings of its order: the first ran
/// [`Friendships::terminate_asker`] and then [`Friendships::terminate_friend`],
/// the second ran the same two with a `parts.send` between them. The order FIX 2
/// is about was therefore written down twice, and the copy the recording's
/// comparison drives was the wrapper's — a swap of the two halves inside the
/// other one left all sixteen recorded cases green. [`Friendships::terminate_at_seam`]
/// and [`Friendships::grant_at_seam`] are the only spelling of either door, and
/// this enum is the whole of what the two entry points differ in.
#[derive(Clone, Copy)]
enum Seam<'a> {
    /// [`Friendships::terminate`] and [`Friendships::grant_rights`]: the payload
    /// is the method's return value and nothing crosses a channel. This is the
    /// arm a test calls, the cases in `tests/friendships.rs` that call the doors
    /// directly doing so; the region's own caller is [`friendship_terminate`] and
    /// [`friendship_grant_rights`], which take the other arm.
    Returned,
    /// [`friendship_terminate`] and [`friendship_grant_rights`]: the payload
    /// crosses the parts channel **at the seam**, which is FIX 2 and the whole
    /// reason the second entry point exists — 812's and 919's `Send` runs before
    /// the pin looks for the friend, so the asker's packet must not wait behind
    /// that leg.
    Parts(&'a mpsc::Sender<SceneResult>),
}

/// The login-scene closure's arm for one termination: [`Friendships::terminate`]
/// at its two halves, whose answer is the (300) the asker's own circuit writes at
/// 812.
///
/// `HandlerTerminateFriendship` is registered async at `LLClientView.cs` 8549
/// (`new(HandlerTerminateFriendship, true)`), so at the pin this runs on the
/// client's `m_asyncPacketProcess` engine and not on the packet thread, and the
/// engine a Ferroan circuit gives its bridges is where it runs here.
///
/// # Q972's FIX 2, and why this is a parts answer
///
/// [`Friendships::terminate_asker`] runs 804-812 and [`Friendships::terminate_friend`]
/// runs 819-831, and the part goes out **between** them: 812's
/// `client.SendTerminateFriend(exfriendID)` is the pin's last statement before 819
/// looks for the friend's presence, so the requester's (300) is available at that
/// point and not after the friend's leg has read its presence, posted to the
/// frame and recached. A `SceneAnswer::wait` here could only answer when the
/// whole door returned, which held the asker's packet behind the friend's work —
/// the review held the friend's final cache read at the service and watched the
/// requester's socket receive nothing during the hold and the echo after the
/// release.
///
/// The body is [`Friendships::terminate_at_seam`] with [`Seam::Parts`], which is
/// the one thing this arm and [`Friendships::terminate`] differ in: the door's
/// order is written once, in that method, and the recording's comparison walks it
/// through here.
///
/// [`SceneAnswer::Parts`] is the shape the group create uses for the same reason
/// at three parts, and this driver sends one. [`SceneAnswer::parts`] and not
/// [`SceneAnswer::parts_holding_writes`]: neither half of this door writes into
/// the store, which is what the group driver's hold is for. 806's
/// [`Friendships::delete_friendship`] and 916's and 1047's flag writes land in
/// the cache, and a cache row is repaired by the next `RecacheFriends` — 810's
/// and 1020's are both already on the path — where a group row that lost its
/// founder is a duplicate name forever.
///
/// [`Friendships::terminate_friend`]'s [`Outcome`] is traced when it is known and
/// rides nothing: 812 has already gone out either way, so the payload is the same
/// pair of values on both branches and the circuit's extractor drops a
/// [`SceneReply::Missing`] the same way it drops a notification list with both
/// counts at zero.
///
/// [`SceneReply::Missing`] is the module's own gate and nothing else. A region
/// with no `[FriendsService]` never loads the module, so `OnNewClient` (352-373)
/// never subscribes `OnTerminateFriendship` at 361, `TerminateFriendshipHandler`
/// is null at 9180 and the circuit writes no (300) — which is the same nothing a
/// null `IFriendsModule` leaves in `HandleGenericMessage`'s catch. There is no
/// other answer that means "the module ran and sent nothing": 806's guard cannot
/// fail (`DeleteFriendship` 1154 returns its own `true`) and 812 runs
/// unconditionally, so [`Outcome::NotHere`] and [`Outcome::DeliveredLocally`]
/// both carry the friend.
pub fn friendship_terminate(
    module: Arc<Friendships>,
    frame: Arc<TerrainFrame>,
    agent: Uuid,
    friend: Uuid,
) -> SceneAnswer {
    let (parts, answers) = mpsc::channel::<SceneResult>(FRIENDSHIP_ANSWER_PARTS);
    SceneAnswer::parts(
        async move {
            module
                .terminate_at_seam(&frame, agent, friend, Seam::Parts(&parts))
                .await;
        },
        answers,
    )
}

/// The login-scene closure's arm for one rights grant:
/// [`Friendships::grant_rights`] at its two halves, whose answer is the (321) the
/// requester's own circuit writes at 919.
///
/// `HandleGrantUserRights` is registered async at `LLClientView.cs` 8730, so as
/// above this runs on the circuit's bridge engine and not on the packet thread.
///
/// # Q972's FIX 2, and why this is a parts answer
///
/// As with [`friendship_terminate`], and for the pin's own reason: 919's
/// `remoteClient.SendChangeUserRights(requester, friendID, rights)` carries the
/// comment "Always send this back to the original client" and runs **before**
/// 926's `LocalGrantRights` looks for the friend, so
/// [`Friendships::grant_asker`] finishes with the (321) available and
/// [`Friendships::grant_friend`] runs behind it. The three stops of the asker's
/// half are the only ones that answer [`SceneReply::Missing`], and none of them
/// runs the friend's leg.
///
/// The body is [`Friendships::grant_at_seam`] with [`Seam::Parts`], as above. The
/// difference from the termination is the count of guards, not of parts: both
/// doors answer once, and `GrantRights` has three returns before 919 where
/// `RemoveFriendship` has one.
///
/// The payload is the friend and the rights and not the requester, because the
/// circuit reads `AgentData.AgentID` off its own `expect` (13442) and `AgentRelated`
/// is the counterparty; the requester is the agent the packet arrived on. As for
/// the termination, [`SceneReply::Missing`] is the module's gate alone: the three
/// answers that send nothing here — [`Outcome::NoService`], [`Outcome::NoList`],
/// [`Outcome::NoFriend`] — are the pin's three returns before 919, and 919 runs
/// unconditionally once 905 has found a row, so both [`Outcome::NotHere`] and
/// [`Outcome::DeliveredLocally`] carry the pair.
pub fn friendship_grant_rights(
    module: Arc<Friendships>,
    frame: Arc<TerrainFrame>,
    agent: Uuid,
    friend: Uuid,
    rights: i32,
) -> SceneAnswer {
    let (parts, answers) = mpsc::channel::<SceneResult>(FRIENDSHIP_ANSWER_PARTS);
    SceneAnswer::parts(
        async move {
            module
                .grant_at_seam(&frame, agent, friend, rights, Seam::Parts(&parts))
                .await;
        },
        answers,
    )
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

    use std::sync::atomic::{AtomicUsize, Ordering};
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

    /// **The pin's three gates, and the two answers each has.**
    /// `[Modules]` (152-166) gates on the section being present and then on the
    /// key inside it, so an ini with no `[Modules]` section never reaches the key
    /// and the module is off with no error; a present section with no key reads
    /// the default and loads. `[Friends] Connector` (168-192) is read with an
    /// empty-string default and handed to `LoadPlugin` (186-224), which resolves
    /// the assembly from the first `:` field or the first two joined with a colon
    /// (200 and 207) and the class from the second field or the third (202 and
    /// 209), opens that assembly (240), scans its public types for the class
    /// (242-272) and returns null when nothing constructible is found (278, and
    /// its catches at 260-289); 187-190 turns that null into a `Connector load
    /// error`. `[FriendsService]
    /// FriendsServerURI` (62-81) throws at 65-69 with no section and at 74-78
    /// with an empty one, and the same 187-190 catches it. So the shapes below
    /// divide in two: the two that leave the module off, and the ten a selected
    /// connector fails on — every one of them a region that does not start, which
    /// is the outcome the pin reaches by throwing. `tests/friendships.rs`
    /// witnesses the open shape against a real service and the off shape through
    /// all three doors. The last of the ten is not the pin's: `check_uri` and
    /// the `Url::parse` behind it are two producers of the same `Value`, a URI
    /// that will not parse reaches both and they answer it with the same text, so
    /// only a URI that parses and is still refused tells the two lines apart.
    #[test]
    fn the_module_gate_offs_the_connector_and_a_named_one_that_cannot_load_fails() {
        /// A URI the pin's own two guards would pass.
        const SERVICE: &str = "http://127.0.0.1:914/";

        /// The connector `[Friends]` names in the grid's own ini
        /// (`Grid.ini` 60-61), the one Ferroan can load.
        const CONNECTOR: &str = "OpenSim.Services.Connectors.dll:FriendsServicesConnector";

        /// A fully selected connector over `uri`: the module section that reaches
        /// `InitModule`, the connector it names, and the section the connector
        /// itself reads.
        fn selected(uri: &str) -> Config {
            ini(&format!(
                "[Modules]\nFriendsModule = FriendsModule\n\
                 [Friends]\nConnector = {CONNECTOR}\n\
                 [FriendsService]\nFriendsServerURI = {uri}\n"
            ))
        }

        /// An ini text, which is the only way to build a config with one of the
        /// three sections missing: `Config` has no `remove`.
        fn ini(text: &str) -> Config {
            Config::parse(text).expect("the test's own ini")
        }

        /// Whether `config` opens the connector, through the two answers that are
        /// not an error.
        fn opens(config: &Config) -> bool {
            match FriendsClient::from_config(config) {
                Ok(client) => client.registered(),
                Err(why) => panic!(
                    "only a selected connector that cannot initialize is an error, and \
                     this is not one: {why}"
                ),
            }
        }

        /// The `Value` a shape that must stop the region gives, with its section
        /// and key checked and its reason returned for the case that has a reason
        /// of its own.
        fn refuses(config: &Config, section: &str, key: &str) -> String {
            match FriendsClient::from_config(config) {
                Err(RegionConfigError::Value {
                    section: named,
                    key: named_key,
                    reason,
                }) => {
                    assert_eq!(named, section, "the section the error names");
                    assert_eq!(named_key, key, "and the key inside it");
                    reason.to_owned()
                }
                Err(why) => {
                    panic!("the shape is a config error, but not one naming {section}.{key}: {why}")
                }
                Ok(client) => panic!(
                    "a connector the module selected and that cannot initialize stops the \
                     region, as InitModule (187-190) does on the pin's null service, but \
                     this answered registered={}",
                    client.registered()
                ),
            }
        }

        // --- the two shapes that leave the module off ---

        assert!(
            !opens(&ini(&format!(
                "[Friends]\nConnector = {CONNECTOR}\n\
                 [FriendsService]\nFriendsServerURI = {SERVICE}\n"
            ))),
            "152-166 gates on `config.Configs[\"Modules\"]` being present, so a \
             connector and a URI with no `[Modules]` section leave the module off and \
             the region starting"
        );

        let mut names_another = selected(SERVICE);
        names_another.set(
            "Modules",
            "FriendsModule",
            "OpenSim.Region.CoreModules.Avatar.Friends.OtherModule",
        );
        assert!(
            !opens(&names_another),
            "152-166 loads the module only when the key names it, so a key naming \
             another class leaves the connector off with every other key present"
        );

        // --- the ten a selected connector fails on ---

        refuses(
            &ini(&format!(
                "[Modules]\nFriendsModule = FriendsModule\n\
                 [FriendsService]\nFriendsServerURI = {SERVICE}\n"
            )),
            "Friends",
            "Connector",
        );

        let mut blank_connector = selected(SERVICE);
        blank_connector.set("Friends", "Connector", "   ");
        refuses(&blank_connector, "Friends", "Connector");

        let mut local_assembly = selected(SERVICE);
        local_assembly.set(
            "Friends",
            "Connector",
            "OpenSim.Services.FriendsService.dll",
        );
        let reason = refuses(&local_assembly, "Friends", "Connector");
        assert!(
            reason.contains("FriendsServicesConnector"),
            "the standalone ini's bare assembly (Standalone.ini 94-95) resolves to no \
             class, so the error has to name the one Ferroan can load; got {reason:?}"
        );

        let mut wrong_class = selected(SERVICE);
        wrong_class.set(
            "Friends",
            "Connector",
            "OpenSim.Services.Connectors.dll:SomeOtherConnector",
        );
        refuses(&wrong_class, "Friends", "Connector");

        // The assembly and the class are resolved **together**: 240 loads the
        // assembly the text names and 242-272 scans its public types for one
        // whose name is the class, so the local service's assembly carrying the
        // remote connector's class finds no such type and answers the null at
        // 278. Checking the class alone let this through with a valid URI, and a
        // region started on it would have had no connector to call.
        let mut local_assembly_with_the_remote_class = selected(SERVICE);
        local_assembly_with_the_remote_class.set(
            "Friends",
            "Connector",
            "OpenSim.Services.FriendsService.dll:FriendsServicesConnector",
        );
        let reason = refuses(
            &local_assembly_with_the_remote_class,
            "Friends",
            "Connector",
        );
        assert!(
            reason.contains("OpenSim.Services.Connectors.dll"),
            "the error has to name the assembly that holds the class, because 240 \
             opens the one the text names and not the one the class lives in; got \
             {reason:?}"
        );

        // 207 reads the assembly of a three-field text literally as
        // `OpenSim.Services.Connectors.dll:net45` — the Windows path form, with
        // the framework field folded into it — so 240's `LoadFrom` is handed a
        // path no assembly has and throws into the catch at 286, whose null at
        // 289 is the same one 278 answers. The class is right and the pair is
        // not, which is why the class alone was not the test.
        let mut three_fields = selected(SERVICE);
        three_fields.set(
            "Friends",
            "Connector",
            "OpenSim.Services.Connectors.dll:net45:FriendsServicesConnector",
        );
        refuses(&three_fields, "Friends", "Connector");

        refuses(
            &ini(&format!(
                "[Modules]\nFriendsModule = FriendsModule\n\
                 [Friends]\nConnector = {CONNECTOR}\n"
            )),
            "FriendsService",
            "FriendsServerURI",
        );

        let mut blank_uri = selected(SERVICE);
        blank_uri.set("FriendsService", "FriendsServerURI", "   ");
        refuses(&blank_uri, "FriendsService", "FriendsServerURI");

        let mut unparseable = selected(SERVICE);
        unparseable.set("FriendsService", "FriendsServerURI", "not a uri");
        refuses(&unparseable, "FriendsService", "FriendsServerURI");

        // The tenth shape, and the only one that is not the pin's: a URI that
        // parses and is still refused. `check_uri` and the parse below it are two
        // producers of the same error and answer a URI that will not parse with
        // the same text, so this is the shape that tells them apart.
        let mut with_query = selected(SERVICE);
        with_query.set(
            "FriendsService",
            "FriendsServerURI",
            "http://127.0.0.1:914/?x=1",
        );
        assert_eq!(
            refuses(&with_query, "FriendsService", "FriendsServerURI"),
            "expected an HTTP service URI without credentials, query or fragment",
            "`Url::parse` accepts a query, so this is the reason only `check_uri` gives"
        );

        // --- and the shape that opens ---

        assert!(
            opens(&selected(SERVICE)),
            "a module that names itself, a connector Ferroan can load and a URI the \
             connector's two guards pass are the whole of it"
        );
    }

    /// **The assembly is compared by the file its text names, and not by the text.**
    /// `LoadPlugin` splits the connector on `:` (`ServerUtils.cs` 195), takes the
    /// assembly from the first field — or from the first two joined with a colon at
    /// 207, the `assembly:framework:class` form — and hands **that text** to
    /// `Assembly.LoadFrom` at 240, which opens a file: from the directory holding
    /// the assembly the bare name, the dot-relative name and an absolute path to it
    /// open the same file, and 242-272 then scans the types that assembly holds for
    /// one named as the class. So `./OpenSim.Services.Connectors.dll:FriendsServicesConnector`
    /// starts a region on the pin's connector (`FriendsModule.cs` 178 passes the
    /// configured text through unaltered), and a port that compared the text
    /// literally refused it — a `[Friends] Connector` error, which aborts the
    /// region's start at `src/config.rs` 1266 and is the outcome the pin reaches by
    /// throwing at 187-190.
    ///
    /// The rule this table witnesses is the narrower of the two the review could
    /// have asked for: what follows the **last path separator of either kind** is
    /// the file the text names, and that file is compared with
    /// `OpenSim.Services.Connectors.dll` exactly. Whether another directory holds a
    /// different file of that name, and every other way to spell a path, is Q952's
    /// — the connector choice of every service — and is not a finding on this row.
    #[test]
    fn the_connector_assembly_is_compared_by_the_file_its_text_names() {
        /// A URI the pin's own two guards would pass.
        const SERVICE: &str = "http://127.0.0.1:914/";

        /// The class `OpenSim.Services.Connectors.dll` holds
        /// (`FriendsServicesConnector.cs` 41).
        const CLASS: &str = "FriendsServicesConnector";

        /// The assembly that holds it, and the one the grid's own ini names.
        const ASSEMBLY: &str = "OpenSim.Services.Connectors.dll";

        /// The assembly that holds the **local** service instead
        /// (`OpenSim.Services.Friends/FriendsService.cs` 37) and no class of the
        /// remote one, which is what `Standalone.ini` 94-95 names.
        const LOCAL: &str = "OpenSim.Services.FriendsService.dll";

        /// A fully selected connector over [`SERVICE`] naming `connector`: the
        /// module section that reaches `InitModule`, the connector it names, and
        /// the section the connector itself reads.
        fn selected(connector: &str) -> Config {
            Config::parse(&format!(
                "[Modules]\nFriendsModule = FriendsModule\n\
                 [Friends]\nConnector = {connector}\n\
                 [FriendsService]\nFriendsServerURI = {SERVICE}\n"
            ))
            .expect("the test's own ini")
        }

        /// Whether `connector` opens the connector, which is the answer the five
        /// spellings of the file the pin loads must all give.
        fn opens(connector: &str) {
            match FriendsClient::from_config(&selected(connector)) {
                Ok(client) => assert!(
                    client.registered(),
                    "{connector} names the file the pin loads and opens nothing"
                ),
                Err(why) => panic!(
                    "{connector} names the file the pin loads from the directory \
                     holding it, so 240 opens it and the region starts; refused: {why}"
                ),
            }
        }

        /// The `Friends.Connector` refusal `connector` gives, with its section and
        /// key checked and its reason returned.
        fn refuses(connector: &str) -> String {
            match FriendsClient::from_config(&selected(connector)) {
                Err(RegionConfigError::Value {
                    section,
                    key,
                    reason,
                }) => {
                    assert_eq!(section, "Friends", "the section the error names");
                    assert_eq!(key, "Connector", "and the key inside it");
                    reason.to_owned()
                }
                Err(why) => panic!(
                    "{connector} is a config error, but not one naming \
                     Friends.Connector: {why}"
                ),
                Ok(client) => panic!(
                    "{connector} names no file Ferroan loads, yet the region started \
                     on it (registered={})",
                    client.registered()
                ),
            }
        }

        // --- the five spellings of the one file Ferroan can load ---

        for text in [
            ASSEMBLY.to_owned(),
            format!("./{ASSEMBLY}"),
            format!("bin/{ASSEMBLY}"),
            format!("/opt/opensim/bin/{ASSEMBLY}"),
            format!(r"C:\OpenSim\bin\{ASSEMBLY}"),
        ] {
            opens(&format!("{text}:{CLASS}"));
        }

        // --- the same five spellings of another file, of no file, and of a text
        // --- whose last separator leaves nothing behind it ---

        for text in [
            LOCAL.to_owned(),
            format!("./{LOCAL}"),
            format!("/opt/opensim/bin/{LOCAL}"),
            format!(r"C:\OpenSim\bin\{LOCAL}"),
            "./OpenSim.Services.Connectors".to_owned(),
            format!("./{ASSEMBLY}/"),
        ] {
            let reason = refuses(&format!("{text}:{CLASS}"));
            assert!(
                reason.contains(ASSEMBLY),
                "the error has to name the assembly that holds the class, because 240 \
                 opens the file the text names and not the one the class lives in; \
                 {text} gave {reason:?}"
            );
        }

        // --- the three-field form, bare and behind a path ---
        //
        // 207 folds the framework field into the assembly text, so the file 240 is
        // handed still carries the colon and no file name has one. The class is
        // right in all three and the pair is not, which is why the class alone was
        // never the test.

        for text in [
            ASSEMBLY.to_owned(),
            format!("./{ASSEMBLY}"),
            format!(r"C:\OpenSim\bin\{ASSEMBLY}"),
        ] {
            refuses(&format!("{text}:net45:{CLASS}"));
        }

        // --- the right file and the wrong class, bare and behind a path ---

        refuses(&format!("{ASSEMBLY}:SomeOtherConnector"));
        refuses(&format!("./{ASSEMBLY}:SomeOtherConnector"));
    }

    /// A friends endpoint that answers `getfriends` after a delay and counts the
    /// calls, so a case can tell a caller that is **inside** a fetch from one
    /// merely on its way to it.
    ///
    /// The reply is `PackageFriends`' own shape — one `friend<i>` map per row over
    /// [`ferroan_http::build_xml_response`], the same helper
    /// `crates/ferroan-services/src/friends/http.rs` 206-221 builds it with — and
    /// the row's `Friend` is the call's own number as text. Two calls therefore
    /// answer two lists a reader can tell apart, and which of them a cache holds
    /// says which call landed last.
    ///
    /// Nothing is stored and no door is reached here: this is a clock and a
    /// counter, and the store the three doors write is the real one
    /// `tests/friendships.rs` serves.
    struct SlowFriends {
        calls: Arc<AtomicUsize>,
        uri: String,
        serving: Option<tokio::task::JoinHandle<()>>,
    }

    impl SlowFriends {
        /// A listener on a loopback port answering every call after `first` for the
        /// first one and after `later` for the ones behind it.
        async fn start(first: Duration, later: Duration) -> Self {
            let calls = Arc::new(AtomicUsize::new(0));
            let listener =
                tokio::net::TcpListener::bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
                    .await
                    .expect("a loopback port");
            let uri = format!(
                "http://{}",
                listener.local_addr().expect("the bound address")
            );
            let counter = Arc::clone(&calls);
            let router = axum::Router::new().route(
                "/friends",
                axum::routing::post(move || {
                    let counter = Arc::clone(&counter);
                    async move { slow_reply(counter, first, later).await }
                }),
            );
            let serving = tokio::spawn(async move {
                axum::serve(listener, router)
                    .await
                    .expect("the slow friends service served")
            });
            Self {
                calls,
                uri,
                serving: Some(serving),
            }
        }

        /// The URI the connector is pointed at.
        fn uri(&self) -> &str {
            &self.uri
        }

        /// Waits until `n` calls have arrived, or fails after twenty seconds.
        ///
        /// A call is counted **before** its delay, so this returning means the
        /// caller is inside the fetch and holding [`Friendships::fill_order`] —
        /// which is the whole of what the two cases below turn on.
        async fn wait_for_calls(&self, n: usize) {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
            while self.calls.load(Ordering::SeqCst) < n {
                assert!(
                    tokio::time::Instant::now() < deadline,
                    "only {} of {n} calls arrived",
                    self.calls.load(Ordering::SeqCst)
                );
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }

        /// Aborts the listener and joins it, so nothing is still answering while
        /// the case unwinds.
        async fn stop(mut self) {
            if let Some(handle) = self.serving.take() {
                handle.abort();
                let _ = handle.await;
            }
        }
    }

    /// One `getfriends` reply: the call's own number as the row's `Friend`.
    async fn slow_reply(calls: Arc<AtomicUsize>, first: Duration, later: Duration) -> String {
        let number = calls.fetch_add(1, Ordering::SeqCst) + 1;
        tokio::time::sleep(if number == 1 { first } else { later }).await;
        let mut row = FieldMap::new();
        row.insert(
            "PrincipalID".to_owned(),
            Field::Str(Uuid::from_u128(0x914_0500).to_string()),
        );
        row.insert("Friend".to_owned(), Field::Str(number.to_string()));
        row.insert("MyFlags".to_owned(), Field::Str("1".to_owned()));
        row.insert("TheirFlags".to_owned(), Field::Str("-1".to_owned()));
        let mut reply = FieldMap::new();
        reply.insert("friend0".to_owned(), Field::Map(row));
        ferroan_http::build_xml_response(&reply)
            .unwrap_or_else(|error| panic!("the stub's reply did not build: {error}"))
    }

    /// A module over a connector registered against `uri`, and the dictionary it
    /// holds.
    ///
    /// The three keys [`FriendsClient::from_config`] requires are here in full, as
    /// they are in `tests/friendships.rs`'s `module`: `[Modules]` selects the
    /// module, `[Friends]` names the connector and `[FriendsService]` the URI. The
    /// dictionary comes back beside the module because the refresh case below
    /// publishes an entry itself, which is the state `CacheFriends` leaves and the
    /// fetch has not yet answered.
    fn module_over(uri: &str) -> (Friendships, Arc<Mutex<FriendsCache>>) {
        let mut config = Config::default();
        config.set("Modules", "FriendsModule", "FriendsModule");
        config.set(
            "Friends",
            "Connector",
            "OpenSim.Services.Connectors.dll:FriendsServicesConnector",
        );
        config.set("FriendsService", "FriendsServerURI", uri);
        let cache = Arc::new(Mutex::new(FriendsCache::default()));
        (
            Friendships::new(
                FriendsClient::from_config(&config).expect("the connector opens"),
                Arc::clone(&cache),
                crate::grid::LaneAccountNames::new(""),
                REGION,
            ),
            cache,
        )
    }

    /// The `Friend` text of every row the dictionary holds for `agent`, in order —
    /// which for [`SlowFriends`] is the call that installed them.
    fn held_rows(module: &Friendships, agent: Uuid) -> Vec<String> {
        module
            .cached_friends(agent)
            .into_iter()
            .map(|row| row.friend)
            .collect()
    }

    /// **The second arrival waits for the first's fill and reads the list in.**
    ///
    /// `CacheFriends` (383-406) fills the list **inside** the pin's
    /// `lock (m_Friends)` at 398, so a second caller for an agent the first is
    /// still filling waits on that lock and then reads the filled one. Two holds
    /// around the fetch published the entry and then fetched, and the second
    /// caller found the entry, raised the refcount, answered `false` at once and
    /// read a list still empty — which is the window the offer's duplicate test
    /// (678-687) reads, and the reason the pin's comment at 365-371 says the fill
    /// must not be async.
    ///
    /// The delay is what makes the window observable rather than a race: the first
    /// caller is inside its fetch when the second is asked, so code without the
    /// lock answers here every time and code with it waits every time.
    #[tokio::test]
    async fn a_second_arrival_waits_for_the_fill_and_reads_the_list() {
        let slow = SlowFriends::start(Duration::from_millis(400), Duration::ZERO).await;
        let (module, _cache) = module_over(slow.uri());
        let agent = Uuid::from_u128(0x914_0501);

        let filling = tokio::spawn({
            let module = module.clone();
            async move { module.cache_friends(agent, "Oliver", "Viewer").await }
        });
        slow.wait_for_calls(1).await;

        let second = module.cache_friends(agent, "Oliver", "Viewer").await;
        assert!(
            !second,
            "the entry is there, so `CacheFriends` raises its refcount and fetches \
             nothing again"
        );
        assert_eq!(
            held_rows(&module, agent),
            vec!["1".to_owned()],
            "and the list is the first caller's, so the second waited for the fetch \
             instead of answering at the empty entry it found"
        );
        assert!(
            filling.await.expect("the first fill did not panic"),
            "the caller that published the entry is the one that fetched"
        );

        slow.stop().await;
    }

    /// **The name outlives the first of two sessions for one agent.**
    ///
    /// `OnClientClosed` (408-427) spends the dictionary's refcount and removes the
    /// entry when it reaches zero, so a second viewer logged in as an agent already
    /// seated keeps the first one's list until the last session closes — the reason
    /// [`FriendsCache::begin`] raises a refcount at all. The pin needs no line for
    /// the name because it reads `client.Name` (`LLClientView.cs` 451) off the
    /// `IClientAPI` the packet brought, which belongs to the circuit closing and
    /// not to the agent; Ferroan's three doors are reached from a closure the
    /// region gives the agent and not the circuit, so the module holds the name and
    /// its lifetime has to be the entry's.
    ///
    /// Spending the name on the first close left the registry shorter than the
    /// entry, and the surviving session's accept (755) and decline (786) then named
    /// nobody: [`Friendships::client_name`] answers the empty join for an agent it
    /// holds no name for, and the pin has no such answer because its `client`
    /// cannot be null. The witness is the name itself and not a message, because
    /// the door that would carry one needs a frame, a second circuit and a seated
    /// presence, and the defect is between two reads of one registry.
    #[tokio::test]
    async fn the_name_outlives_the_first_of_two_sessions_for_one_agent() {
        let slow = SlowFriends::start(Duration::ZERO, Duration::ZERO).await;
        let (module, cache) = module_over(slow.uri());
        let agent = Uuid::from_u128(0x914_0504);

        assert!(
            module.cache_friends(agent, "Oliver", "Viewer").await,
            "the first arrival publishes the entry and is the one that fetches"
        );
        assert!(
            !module.cache_friends(agent, "Oliver", "Viewer").await,
            "the second arrival raises the refcount and fetches nothing"
        );

        module.client_closed(agent);
        assert!(
            cache.lock_for_read().is_cached(agent),
            "the first of two sessions closing leaves the entry, as 418-424 does"
        );
        assert_eq!(
            module.client_name(agent),
            "Oliver Viewer",
            "and it leaves the name the surviving session's accept (755) and \
             decline (786) read"
        );

        module.client_closed(agent);
        assert!(
            !cache.lock_for_read().is_cached(agent),
            "the last session closing is the one that removes it"
        );
        assert!(
            module.client_name(agent).is_empty(),
            "and the name goes with it, so the next arrival starts clean"
        );

        slow.stop().await;
    }

    /// **Two refreshes for one agent land in the order they were asked for.**
    ///
    /// `RecacheFriends` (1116-1125) runs on the pin's module thread under the same
    /// dictionary lock, so two of them cannot overlap there and the list a reader
    /// gets is the later read. Here they can — a second accept for an agent the
    /// first one's accept is still refreshing — and without the lock the list is
    /// whichever service call **answered** last and not the one **asked for** last.
    ///
    /// The first call is the slow one, which is the asymmetry the case turns on: a
    /// refresh answering behind the first would install at once and be overwritten
    /// by the slow one landing after it.
    #[tokio::test]
    async fn two_refreshes_for_one_agent_land_in_the_order_they_were_asked() {
        let slow = SlowFriends::start(Duration::from_millis(400), Duration::ZERO).await;
        let (module, cache) = module_over(slow.uri());
        let agent = Uuid::from_u128(0x914_0502);
        // The entry `CacheFriends` publishes and whose fetch has not answered: the
        // guard at 1121-1124 is open on it and its list is empty, so whatever
        // lands below is the refresh's and nothing else.
        assert!(
            cache.lock().expect("the cache lock").begin(agent),
            "the entry is new, so the refresh below is the module's first read of it"
        );

        let first = tokio::spawn({
            let module = module.clone();
            async move { module.recache(agent).await }
        });
        slow.wait_for_calls(1).await;
        let second = tokio::spawn({
            let module = module.clone();
            async move { module.recache(agent).await }
        });
        first.await.expect("the first refresh did not panic");
        second.await.expect("the second refresh did not panic");

        assert_eq!(
            held_rows(&module, agent),
            vec!["2".to_owned()],
            "the list is the second refresh's read: the first held the lock across \
             its fetch and installed before the second started, so the later ask is \
             the later install"
        );

        slow.stop().await;
    }

    /// A friends endpoint that is a **store**, and holds one principal's read.
    ///
    /// The stubs above answer a fixed reply and count or record the calls. This
    /// one keeps the rows the module writes and answers a read from them, which
    /// is what an offer's duplicate test (678-687) needs to see: the row an
    /// accept wrote through `StoreFriendships` (742), and the zero-rights row
    /// `StoreBackwards` (691) would put over it. The reply is `PackageFriends`'
    /// own shape (`crates/ferroan-services/src/friends/http.rs` 208-221) — one
    /// `friend<i>` map per row over [`ferroan_http::build_xml_response`], and
    /// `result` = `null` when there are none — with each row's keys the ones
    /// `FriendInfo.ToKeyValuePairs` (254-262) writes and its `TheirFlags` read
    /// from the reverse row, `-1` when there is none, which is the store's own
    /// join (`crates/ferroan-services/src/friends/store.rs` 134).
    ///
    /// The read of one principal waits on a semaphore the case gives a permit to,
    /// so "the refresh is inside its fetch and holding [`Friendships::fill_order`]"
    /// is a state the case reaches and holds rather than a delay it guesses at.
    /// The read is counted **before** it waits, as [`SlowFriends`] counts before
    /// it sleeps, and that count is the whole of what the case below turns on.
    struct HeldFriends {
        state: HeldState,
        uri: String,
        serving: Option<tokio::task::JoinHandle<()>>,
    }

    /// The store's state, cloned into the listener's handler.
    #[derive(Clone)]
    struct HeldState {
        /// Empty until the case opens it, and the held read takes the one permit.
        gate: Arc<tokio::sync::Semaphore>,
        /// The principal whose read is held, in the text the form carries.
        gated: String,
        /// Every read that arrived, held or not, counted before it waits.
        reads: Arc<AtomicUsize>,
        /// Every call that arrived, by its `METHOD`, in the order they arrived.
        calls: Arc<Mutex<Vec<String>>>,
        /// The rows stored so far, as `(PrincipalID, Friend, MyFlags)`.
        rows: Arc<Mutex<Vec<(String, String, i32)>>>,
    }

    /// The reply the module's own friends service gives a write
    /// (`crates/ferroan-services/src/friends/http.rs` 59-60). `Boolean.TryParse`
    /// (184) reads nothing in `Success` and every caller in the module discards
    /// the boolean, so no door turns on it and the case is not about it.
    const STORED: &str =
        "<?xml version=\"1.0\"?><ServerResponse><Result>Success</Result></ServerResponse>";

    impl HeldFriends {
        /// A listener on a loopback port holding the read of `gated`.
        async fn start(gated: Uuid) -> Self {
            let state = HeldState {
                gate: Arc::new(tokio::sync::Semaphore::new(0)),
                gated: gated.to_string(),
                reads: Arc::new(AtomicUsize::new(0)),
                calls: Arc::new(Mutex::new(Vec::new())),
                rows: Arc::new(Mutex::new(Vec::new())),
            };
            let listener =
                tokio::net::TcpListener::bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
                    .await
                    .expect("a loopback port");
            let uri = format!(
                "http://{}",
                listener.local_addr().expect("the bound address")
            );
            let listening = state.clone();
            let router = axum::Router::new().route(
                "/friends",
                axum::routing::post(move |body: String| {
                    let state = listening.clone();
                    async move { held_reply(state, body).await }
                }),
            );
            let serving = tokio::spawn(async move {
                axum::serve(listener, router)
                    .await
                    .expect("the held friends service served")
            });
            Self {
                state,
                uri,
                serving: Some(serving),
            }
        }

        /// The URI the connector is pointed at.
        fn uri(&self) -> &str {
            &self.uri
        }

        /// Lets the held read through, by giving it the permit it is waiting on.
        fn release(&self) {
            self.state.gate.add_permits(1);
        }

        /// Waits until a read has arrived, or fails after twenty seconds.
        async fn wait_for_read(&self) {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
            while self.state.reads.load(Ordering::SeqCst) < 1 {
                assert!(
                    tokio::time::Instant::now() < deadline,
                    "no read arrived, so nothing is holding the ordering lock"
                );
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }

        /// The `METHOD` of every call received, in the order they arrived.
        fn calls(&self) -> Vec<String> {
            self.state
                .calls
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone()
        }

        /// The rights of the row for one pair, and `None` when no call ever
        /// stored it. The **last** write wins, which is what a store replacing a
        /// row does: `store.rs`'s upsert on the pair, and the pin's
        /// `StoreFriend` behind it.
        fn flags_of(&self, principal: Uuid, friend: Uuid) -> Option<i32> {
            let (want_principal, want_friend) = (principal.to_string(), friend.to_string());
            self.state
                .rows
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .rev()
                .find(|(owner, other, _)| *owner == want_principal && *other == want_friend)
                .map(|(_, _, flags)| *flags)
        }

        /// Aborts the listener and joins it, so nothing is still answering while
        /// the case unwinds.
        async fn stop(mut self) {
            if let Some(handle) = self.serving.take() {
                handle.abort();
                let _ = handle.await;
            }
        }
    }

    /// One call against [`HeldState`]: a read answers from the rows and waits on
    /// the gate for one principal, and a store writes a row.
    async fn held_reply(state: HeldState, body: String) -> String {
        let fields = ferroan_http::parse_query_string(&body)
            .unwrap_or_else(|error| panic!("the form did not parse: {error}"));
        let method = form_text(&fields, "METHOD");
        state
            .calls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(method.clone());
        if method == "getfriends" {
            let principal = form_text(&fields, "PRINCIPALID");
            state.reads.fetch_add(1, Ordering::SeqCst);
            if principal == state.gated {
                let _held = state
                    .gate
                    .acquire()
                    .await
                    .expect("the permit the case gave");
            }
            held_package(&state.rows, &principal)
        } else if method == "storefriend" {
            let row = (
                form_text(&fields, "PrincipalID"),
                form_text(&fields, "Friend"),
                form_text(&fields, "MyFlags").parse().unwrap_or(0),
            );
            state
                .rows
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(row);
            STORED.to_owned()
        } else {
            panic!("the module sent a method this store does not answer: {method}");
        }
    }

    /// A form field as C#'s `.ToString()` gives it, and the empty string for one
    /// that is absent — the dictionary miss `ServerUtils.ParseQueryString`'s
    /// callers read, and the same default
    /// `crates/ferroan-services/src/friends/http.rs` 226-239 takes.
    fn form_text(fields: &FieldMap, key: &str) -> String {
        match fields.get(key) {
            Some(Field::Str(text)) => text.clone(),
            _ => String::new(),
        }
    }

    /// `PackageFriends`' reply for one principal's rows: the rows the store holds
    /// for them and no others, one `friend<i>` map each, or `result` = `null`
    /// for none (`http.rs` 208-221).
    fn held_package(rows: &Mutex<Vec<(String, String, i32)>>, principal: &str) -> String {
        let rows = rows
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let mine: Vec<&(String, String, i32)> = rows
            .iter()
            .filter(|(owner, _, _)| owner == principal)
            .collect();
        let mut map = FieldMap::new();
        if mine.is_empty() {
            map.insert("result".to_owned(), Field::Str("null".to_owned()));
        } else {
            for (index, (owner, friend, flags)) in mine.iter().enumerate() {
                let mut row = FieldMap::new();
                row.insert("PrincipalID".to_owned(), Field::Str(owner.clone()));
                row.insert("Friend".to_owned(), Field::Str(friend.clone()));
                row.insert("MyFlags".to_owned(), Field::Str(flags.to_string()));
                // `store.rs` 134's join: the reverse row's flags, `-1` when the
                // reverse row is missing, which is what marks an offer that has
                // not been answered.
                let theirs = rows
                    .iter()
                    .find(|(other_owner, other_friend, _)| {
                        other_owner == friend && other_friend == owner
                    })
                    .map(|(_, _, theirs)| *theirs)
                    .unwrap_or(-1);
                row.insert("TheirFlags".to_owned(), Field::Str(theirs.to_string()));
                map.insert(format!("friend{index}"), Field::Map(row));
            }
        }
        ferroan_http::build_xml_response(&map)
            .unwrap_or_else(|error| panic!("the stub's reply did not build: {error}"))
    }

    /// **An offer from the other viewer waits for the refresh of its list.**
    ///
    /// `RecacheFriends` (1116-1125) holds the pin's `lock (m_Friends)` across
    /// `GetFriendsFromService` (1120-1122), and `GetFriendsFromCache` (1079-1088)
    /// waits on that same lock at 1081 — so an offer raised while a refresh of
    /// the offerer's own list is outstanding cannot read the list the entry was
    /// published with. It waits, then reads the one the accept wrote, finds the
    /// pair, and 682-686 alerts the offerer and returns. `StoreBackwards` (691)
    /// is never reached.
    ///
    /// Without that ordering the offer reads the empty list, stores
    /// `(acceptor, offerer, 0)` over the row 742 had just written at
    /// `CanSeeOnline` — zero rights where the acceptor granted one — and then
    /// finds no presence to forward to, answering `NotHere` for an offer the pin
    /// refuses as already friends. The review saw two service calls and
    /// `NotHere`; this sees three stores and a row at 0.
    ///
    /// The refresh is held with a gate and not a delay, so the offer is raised
    /// while the refresh is **inside** its fetch every time and code with the
    /// ordering waits every time. [`Friendships::recache`] is called directly for
    /// the same reason the refresh case above publishes its entry directly: 987
    /// is its call site, and reaching that would need a seated viewer, which is
    /// `tests/friendships.rs`'s and not this file's witness.
    #[tokio::test]
    async fn an_offer_from_the_other_viewer_waits_for_the_refresh_of_its_list() {
        let acceptor = Uuid::from_u128(0x914_0701);
        let offerer = Uuid::from_u128(0x914_0702);
        let store = HeldFriends::start(offerer).await;
        let (module, cache) = module_over(store.uri());
        let frame = frame_with(LIVE_PARENT).await;
        // The entry `CacheFriends` publishes and whose fetch has not answered, as
        // in the refresh case above: the guard at 1121-1124 is open on it and its
        // list is empty, so the refresh below is the only thing that fills it.
        assert!(
            cache.lock().expect("the cache lock").begin(offerer),
            "the entry is new, so the refresh below is the module's first read of it"
        );

        // 742: the accept writes both halves, each with CanSeeOnline. The offerer
        // holds no presence, so this is the pin's `!delivered` arm and 987 does
        // not run — which is why the refresh below is raised by the case.
        let (accepted, _) = module.accept(&frame, acceptor, offerer).await;
        assert_eq!(
            accepted,
            Outcome::NotHere,
            "no presence for the offerer, so the acceptor hears nothing"
        );
        assert_eq!(
            store.flags_of(acceptor, offerer),
            Some(FRIEND_RIGHTS_CAN_SEE_ONLINE),
            "742 wrote the acceptor's half of the pair"
        );
        assert_eq!(
            store.state.reads.load(Ordering::SeqCst),
            0,
            "748 refreshes the acceptor, who is not cached, so it leaves at the \
             guard at 1121-1124 and reads nothing"
        );

        // 987: the offerer's list, re-read, and held inside its fetch.
        let refresh = tokio::spawn({
            let module = module.clone();
            async move { module.recache(offerer).await }
        });
        store.wait_for_read().await;

        // 678-687, raised by the offerer while that read is outstanding.
        let packet = Packet {
            from_agent: offerer,
            to_agent: acceptor,
            message: "hello".to_owned(),
            from_group: false,
            offline: 0,
            position: [0.0; 3],
            bucket: Vec::new(),
        };
        let mut offered = tokio::spawn({
            let module = module.clone();
            async move { module.offer(&frame, &packet).await }
        });
        assert!(
            tokio::time::timeout(Duration::from_millis(500), &mut offered)
                .await
                .is_err(),
            "the offer answered while the refresh of {}'s list was still inside its \
             fetch, so it read the list the entry was published with and not the \
             one 742 wrote",
            offerer
        );

        store.release();
        let outcome = tokio::time::timeout(Duration::from_secs(20), &mut offered)
            .await
            .expect("the offer answered once the refresh published the list")
            .expect("the offer did not panic");
        refresh.await.expect("the refresh did not panic");
        assert_eq!(
            outcome,
            Outcome::AlreadyFriends,
            "682-686: the pair is on the offerer's list once the refresh lands, so \
             the alert goes out and the offer is not stored or forwarded"
        );
        assert_eq!(
            store.flags_of(acceptor, offerer),
            Some(FRIEND_RIGHTS_CAN_SEE_ONLINE),
            "691 was never reached, so nothing stored zero rights over 742's row"
        );
        assert_eq!(
            store.calls(),
            vec![
                "storefriend".to_owned(),
                "storefriend".to_owned(),
                "getfriends".to_owned(),
            ],
            "the accept's two writes and the refresh's one read, and no store \
             behind the offer"
        );

        store.stop().await;
    }

    /// A connector registered against `uri`, over the same three keys
    /// [`module_over`] sets.
    fn client_over(uri: &str) -> FriendsClient {
        let mut config = Config::default();
        config.set("Modules", "FriendsModule", "FriendsModule");
        config.set(
            "Friends",
            "Connector",
            "OpenSim.Services.Connectors.dll:FriendsServicesConnector",
        );
        config.set("FriendsService", "FriendsServerURI", uri);
        FriendsClient::from_config(&config).expect("the connector opens")
    }

    /// A friends endpoint that answers every call with one fixed reply and
    /// records the keys of the form it was sent, in wire order.
    ///
    /// The reply is a string the case chooses because what the pin reads out of
    /// it is the whole of what [`the_write_reply_key_is_the_pins_capitalised_one`]
    /// turns on, and the recorded keys are the whole of what
    /// [`the_three_friends_forms_carry_the_pins_keys_and_no_version_fields`]
    /// turns on. Nothing is stored and no door is reached here, as with
    /// [`SlowFriends`]: the store the three doors write is the real one
    /// `tests/friendships.rs` serves.
    struct RecordingFriends {
        forms: Arc<Mutex<Vec<Vec<String>>>>,
        uri: String,
        serving: Option<tokio::task::JoinHandle<()>>,
    }

    impl RecordingFriends {
        /// A listener on a loopback port answering every call with `reply`.
        async fn start(reply: &'static str) -> Self {
            let forms: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
            let listener =
                tokio::net::TcpListener::bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
                    .await
                    .expect("a loopback port");
            let uri = format!(
                "http://{}",
                listener.local_addr().expect("the bound address")
            );
            let recorded = Arc::clone(&forms);
            let router = axum::Router::new().route(
                "/friends",
                axum::routing::post(move |body: String| {
                    let recorded = Arc::clone(&recorded);
                    async move {
                        let fields = ferroan_http::parse_query_string(&body)
                            .unwrap_or_else(|error| panic!("the form did not parse: {error}"));
                        recorded
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .push(fields.keys().cloned().collect());
                        reply
                    }
                }),
            );
            let serving = tokio::spawn(async move {
                axum::serve(listener, router)
                    .await
                    .expect("the recording friends service served")
            });
            Self {
                forms,
                uri,
                serving: Some(serving),
            }
        }

        /// The URI the connector is pointed at.
        fn uri(&self) -> &str {
            &self.uri
        }

        /// The keys of every form received, in the order they arrived.
        fn forms(&self) -> Vec<Vec<String>> {
            self.forms
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone()
        }

        /// Aborts the listener and joins it, so nothing is still answering while
        /// the case unwinds.
        async fn stop(mut self) {
            if let Some(handle) = self.serving.take() {
                handle.abort();
                let _ = handle.await;
            }
        }
    }

    /// **The three forms carry the pin's keys, in the pin's order, and no
    /// version fields.**
    ///
    /// `GetFriends(UUID)` (`FriendsServicesConnector.cs` 88-93) writes
    /// `PRINCIPALID` and then `METHOD=getfriends`; `StoreFriend` (158-163)
    /// writes `ToKeyValuePairs`' `PrincipalID`, `Friend` and `MyFlags`
    /// (254-262) and then `METHOD=storefriend`; `Delete(UUID, string)`
    /// (208-215) writes `PRINCIPALID`, `FRIEND` and then `METHOD=deletefriend`.
    /// `ServerUtils.BuildQueryString` enumerates the dictionary in insertion
    /// order, so the order is part of the form too, and none of the three holds
    /// `VERSIONMIN` or `VERSIONMAX` — the two [`crate::grid::service_fields`]
    /// adds ahead of `METHOD` for the account and the grid-user connectors.
    ///
    /// The capitalisation is the pin's own and not a slip: the read and the
    /// delete carry `PRINCIPALID` and the store carries `PrincipalID`, because
    /// 90 and 211 write the former and `ToKeyValuePairs` 257 writes the latter,
    /// and the service reads each under the name it is sent.
    #[tokio::test]
    async fn the_three_friends_forms_carry_the_pins_keys_and_no_version_fields() {
        let stub = RecordingFriends::start(
            "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\"/></ServerResponse>",
        )
        .await;
        let client = client_over(stub.uri());
        assert!(
            client.registered(),
            "the connector opened from the test's three keys"
        );

        let principal = Uuid::from_u128(0x914_0601);
        let friend = Uuid::from_u128(0x914_0602);
        client.get_friends(principal).await;
        client.store_friend(principal, friend, 1).await;
        client.delete_friend(principal, friend).await;

        assert_eq!(
            stub.forms(),
            vec![
                vec!["PRINCIPALID".to_owned(), "METHOD".to_owned()],
                vec![
                    "PrincipalID".to_owned(),
                    "Friend".to_owned(),
                    "MyFlags".to_owned(),
                    "METHOD".to_owned(),
                ],
                vec![
                    "PRINCIPALID".to_owned(),
                    "FRIEND".to_owned(),
                    "METHOD".to_owned(),
                ],
            ],
            "the pin's three forms, key for key and in the order the dictionary \
             holds them, with no `VERSIONMIN` or `VERSIONMAX` on any of them"
        );
        stub.stop().await;
    }

    /// **The write reply's key is the pin's capitalised `Result`, and the read's
    /// stays lowercase.**
    ///
    /// 181 and 236 read `replyData.ContainsKey("Result")`, and a .NET
    /// dictionary's `ContainsKey` takes case, so a reply holding a lowercase
    /// `result` misses the guard and answers the null response the else at
    /// 187-189 and 242-244 logs rather than a `false` read out of `TryParse`.
    /// `GetFriends` keeps the lowercase read because 120's is
    /// `ContainsKey("result")`, which is why this case drives the two write
    /// forms and not the read.
    ///
    /// The third row is the one this repository's own service answers:
    /// `crates/ferroan-services/src/friends/http.rs` 59-60 replies
    /// `<Result>Success</Result>`, and `Boolean.TryParse` reads nothing in that
    /// word, so 183's out parameter stays at the `false` it was initialised to.
    /// Every caller in the module discards the boolean — `StoreFriendships`
    /// (1144-1148) is `void` and `DeleteFriendship` (1150-1155) returns its own
    /// `true` — so no door turns on it, and the case is the line's and not a
    /// behaviour's.
    #[tokio::test]
    async fn the_write_reply_key_is_the_pins_capitalised_one() {
        let principal = Uuid::from_u128(0x914_0603);
        let friend = Uuid::from_u128(0x914_0604);
        for (reply, want, why) in [
            (
                "<?xml version=\"1.0\"?><ServerResponse><Result>true</Result>\
                 </ServerResponse>",
                true,
                "184's `Boolean.TryParse` reads the word, and 239 reads the same \
                 shape on the delete",
            ),
            (
                "<?xml version=\"1.0\"?><ServerResponse><result>true</result>\
                 </ServerResponse>",
                false,
                "181's `ContainsKey(\"Result\")` takes case, so the lowercase key \
                 is the null response at 187-189 and not a `false` out of `TryParse`",
            ),
            (
                "<?xml version=\"1.0\"?><ServerResponse><Result>Success</Result>\
                 </ServerResponse>",
                false,
                "the word is not in `TryParse`'s grammar, so 183's out parameter \
                 stays at the `false` it was initialised to",
            ),
        ] {
            let stub = RecordingFriends::start(reply).await;
            let client = client_over(stub.uri());
            assert_eq!(
                client.store_friend(principal, friend, 1).await,
                want,
                "{why}"
            );
            assert_eq!(
                client.delete_friend(principal, friend).await,
                want,
                "{why}, on the delete's own copy of the same shape at 236-240"
            );
            stub.stop().await;
        }
    }
}
