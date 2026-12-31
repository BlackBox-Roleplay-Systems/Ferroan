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
//   Addons/OpenSim.Addons.OfflineIM/OfflineIMRegionModule.cs
//     (Initialise 50-81 and Name 132-135: the module's selection gate;
//      RegionLoaded 93-111: the transfer module the gate reads back;
//      FindClient 158-167 and UndeliveredMessage 206-241: the dialog filter,
//      the group gate, the store and the sender notice this module ports. The
//      login retrieval at 174-204 is the rest of the row and is not here)
//   Addons/OpenSim.Addons.OfflineIM/Remote/OfflineIMServiceRemoteConnector.cs
//     (StoreMessage 121-147 and MakeRequest 162-176: the store call this
//      module reaches. The client itself is hg_arrival's OfflineImClient, which
//      is the pin's connector and carries the GET beside it)
//   Source/OpenSim.Services.Interfaces/IOfflineIMService.cs
//     (OfflineIMDataUtils.GridInstantMessage(GridInstantMessage) 98-117: the
//      thirteen fields, written by ferroan_services' StoredMessage::to_fields
//      and not restated here)
//   Source/OpenSim.Framework/GridInstantMessage.cs
//     (the eight-argument constructor 105-112 delegating to the twelve 74-103,
//      and the scene block 95-99: every field the notice carries, including the
//      two a null scene leaves at their defaults)
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs
//     (HandleUndeliverableMessage 186-205: the raise this module answers and the
//      callback answer it takes from the dialog; DoSendIMviaXMLRPC's
//      `catch (Exception)`, which is what a throwing store reaches)
//   Source/OpenSim.Framework/WebUtil.cs
//     (SynchronousRestFormsRequester.MakeRequest 1227-1298: `EnsureSuccessStatusCode`
//      at 1278 and the rethrow at 1288-1292, which is why a failed call throws
//      instead of answering null)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's offline-message module (Q869, row P5.115): the **store half** of
//! the pin's `Offline Message Module V2`, installed as the third arm of the
//! instant-message door.
//!
//! A message the transfer module cannot deliver is the pin's
//! `HandleUndeliverableMessage` (`MessageTransferModule.cs` 186-205), which
//! raises `OnUndeliveredMessage` and takes its callback answer from the dialog:
//! `result(true)` for `MessageFromAgent` 0 and `result(false)` for every other
//! one the module holds a handler for. [`crate::instant_message_door`] installs
//! the pin's first arm and counts what the other two would have taken; this
//! module is the second of those two that stands alone.
//!
//! # The gate
//!
//! `OfflineIMRegionModule.Initialise` 50-81 reads `[Messaging]` and turns the
//! module off three ways: the section absent (53-54), `OfflineMessageModule`
//! not equal to its own `Name` — `"Offline Message Module V2"`, 132-135, whose
//! `GetString` default is the empty string, so a region that says nothing selects
//! nothing — and a local store that could not be loaded, 67-72, which logs and
//! returns. A fourth is `RegionLoaded` 93-111 finding no `IMessageTransferModule`,
//! and there the pin does not stay off: `[Messaging] MessageTransferModule` naming
//! a module other than either transfer module's own leaves
//! `MessageTransferModule.Initialise` 70-88 returning at 79 without setting
//! `m_Enabled` and `HGMessageTransferModule.Initialise` 65-77 doing the same at
//! 71, so nothing registers the interface and 100 answers null. 101-108 then
//! unsubscribes 103, clears the scenes 105 and logs at 107 that offline messages
//! are disabled — and holds no `return`, so 109 subscribes to a field that is
//! still null and throws. Nothing catches it: `AddRegionToModules` 486-494 calls
//! `RegionLoaded` in a bare loop, `OpenSimBase.cs` 457 is that call and its
//! nearest `try` is 508-525 around `RegisterRegionWithGrid` alone, and the
//! loader's loop at `LoadRegionsPlugin.cs` 122-131 is bare too, so the region
//! never loads its prims and never registers with the grid.
//! [`docs/tranquillity-bugs/tb476-the-offline-module-throws-instead-of-staying-off.md`]
//! is the entry, and the quiet `None` below is the divergence it records. The
//! question is the scene's and not the key's, so [`crate::config`]'s
//! `TRANSFER_MODULES` holds both names: with the key naming
//! `HGMessageTransferModule` that module selects itself and its `AddRegion`
//! 79-90 registers the interface at 87, so 100 finds one and this module runs.
//! `Messaging::enabled` is narrower and meant to be — it answers whether
//! `MessageTransferModule` itself is on, which is the question Q868's inbound
//! handler asks of it.
//!
//! An empty `OfflineMessageURL` is **not** one of those four. 58-76 is the pin's
//! local-service branch: 65 opens `new OfflineIMService(config)` in the region
//! process, and that store reads the grid database, which a Ferroan region does
//! not — P6.29 and P6.50 own that half
//! (`docs/plans/PHASE6-VOICE-SEARCH-IM.md` section 3). An empty URL is therefore
//! a way the pin does not turn the module off and this does, and a divergence from
//! the pin: the module stays off here and the startup warns, as
//! [`crate::hg_arrival`] warns for the same key it reads — the two are the pin's
//! one module and the pin's one URL, and a region that sets the module without
//! the URL is told once by each.
//!
//! `ForwardOfflineGroupMessages` 79 is read from the same section and defaults to
//! true, the field's own initial at 46. It gates 217-222: with it false a
//! `GroupNotice` 32 or a `GroupInvitation` 3 is not stored, and the other three
//! the filter admits are.
//!
//! # What is stored
//!
//! `UndeliveredMessage` 206-241 admits five dialogs — `MessageFromObject` 19,
//! `MessageFromAgent` 0, `GroupNotice` 32, `GroupInvitation` 3 and
//! `InventoryOffered` 4 — and returns on every other byte. The core module's own
//! filter (`OfflineMessageModule.cs` 226-236, the V1 selection) admits a sixth,
//! `TaskInventoryOffered` 9; V1 is the rest of this row and is not here.
//!
//! The store is the connector's `StoreMessage` 121-147, reached through
//! [`crate::hg_arrival::OfflineImClient::store_message`]: the thirteen fields of
//! `OfflineIMDataUtils.GridInstantMessage` in the pin's own order, `METHOD=STORE`
//! appended, posted to `{OfflineMessageURL}/offlineim`.
//!
//! # The notice
//!
//! 227-240 sends the sender a message of its own, and only for
//! `MessageFromAgent` 0. `FindClient` 158-167 walks the module's scenes for
//! a non-child presence holding `im.fromAgentID` — the **sender**, not the
//! recipient — and returns without sending when there is none.
//!
//! The notice the pin builds swaps the two ids, and that is recorded rather than
//! corrected: `new GridInstantMessage(null, new UUID(im.toAgentID), "System", new
//! UUID(im.fromAgentID), ...)` passes the *recipient* as `fromAgentID` and the
//! *sender* as `toAgentID`, under the name `"System"`. A viewer therefore shows
//! the notice as arriving from the agent who is offline. The eight-argument
//! constructor 105-112 delegates with `_imSessionID = _fromAgentID ^ _toAgentID`
//! and an empty bucket, and its first argument is null, so 95-99's block does not
//! run and `ParentEstateID` and `RegionID` keep their field defaults — 0 and the
//! nil UUID — while `addTimestamp` stamps the clock at 101-102.
//! [`docs/tranquillity-bugs/tb475-the-offline-notice-swaps-the-two-agent-ids.md`]
//! is the entry.
//!
//! # Threading and bounds
//!
//! [`crate::instant_message_door`]'s delivery thread runs this on the
//! `ferroan-instant-message` thread, one message at a time, which is the pin's
//! own serialisation: the connector holds `lock(m_Lock)` across `MakeRequest`
//! 167-171, so two regions' stores never interleave and neither does one region's
//! two. That thread is not an async context, so the request runs on a held
//! [`tokio::runtime::Handle`] with `block_on`, the pattern the region's
//! experience, land-console and grid handles already use. Nothing is spawned per
//! message and no queue is added: the door's `INSTANT_MESSAGE_QUEUE` is the bound
//! on what can be waiting.
//!
//! A call that cannot complete is the pin's **throw**, and it is not a fourth
//! answer. `WebUtil.cs` 1278's `EnsureSuccessStatusCode` and 1288-1292's rethrow
//! leave `StoreMessage` and `UndeliveredMessage`, neither of which catches, and
//! `DoSendIMviaXMLRPC`'s `catch (Exception)` takes it: the pin stores nothing,
//! sends no notice and logs. [`Store::Failed`] is that, and the caller logs it.
//! The connector's own `ret == null` branch 126-130 — whose reason is
//! `"Bad response from server"` — is dead at the pin, because `MakeRequest`
//! answers `ServerUtils.ParseXmlResponse` and never null, and it is not
//! reproduced.
//!
//! What the reply carries is bounded twice and reported under ids that already
//! exist. The reply itself crosses
//! [`crate::grid::service_form`]'s allowance (`http.response-bytes` at 1 MiB),
//! and a `REASON` past it is refused with the whole call. The reason that *is*
//! answered goes into the notice's text at 237-238, and the notice's text is cut
//! on its way to a viewer by [`ferroan_scene::instant_message::viewer_message`]
//! under `im.viewer-message-bytes`, so a megabyte of service words cannot reach a
//! packet. The message stored is the text the door already cut under
//! `script.instant-message-bytes`; the name stored is the one the object record
//! or the bot record holds, uncut, as the pin stores it.
//!
//! The call's deadline is the pin's own and not a bound Ferroan adds.
//! `MakeRequest` passes no `timeoutsecs`, so `WebUtil.cs` 1244 hands
//! `GetNewGlobalHttpClient` a `-1`, and 297's `timeout > 0 ? timeout : 30000`
//! turns that into 30 seconds — the same 30 [`crate::grid::service_form`] checks
//! against, so the region's existing service allowance is the pin's and reports
//! nothing new. What differs is which thread pays for a hang. The pin raises the
//! undelivered message from `DoSendIMviaXMLRPC` (`MessageTransferModule.cs` 466),
//! which runs on one of the three `IMXMLRPCSendWorkers` threads 87 starts, so a
//! store that never answers holds one of those and the grid sends behind it in
//! that engine's queue; here the same hang holds this region's instant-message
//! thread for the same 30 seconds, with the messages behind it in the door's
//! queue.
//!
//! Not here, and open as the rest of the row: the **login retrieval**
//! (`RetrieveInstantMessages` 174-204, which reads the stored set and hands it to
//! the scene's incoming event, sending an `InventoryOffered` straight to the
//! client so the item is not given twice); the core module `OfflineMessageModule`
//! and its JSON `POST /SaveMessage/` store, `UseNewAvnCode`'s `SendReply` with
//! its `Disposition` 1 once-per-user dedupe cleared on logout, and the empty
//! `reply.Message` the pin replaces; `DELETE`; and the connector's
//! `BasicHttpAuthentication` 68-75, which the shipped route does not read.

use ferroan_config::Config;
use ferroan_scene::instant_message::OutboundMessage;
use ferroan_services::offlineim::StoredMessage;
use uuid::Uuid;

use crate::config::{RegionConfigError, TRANSFER_MODULES, boolean_or};
use crate::hg_arrival::{OfflineImClient, StoreReply};

/// `[Messaging] OfflineMessageModule`'s selecting value: the
/// `OfflineIMRegionModule.Name` (132-135). The same key and the same value
/// [`crate::hg_arrival`] reads for the arrival's fetch, which is the pin's one
/// module selecting the pin's one connector.
pub const OFFLINE_MODULE: &str = "Offline Message Module V2";

/// `InstantMessageDialog.MessageFromAgent`: 0. The only dialog that earns a
/// notice (227), and the one `HandleUndeliverableMessage` 196-197 answers
/// `result(true)` for. The number is `crates/ferroan-scene`'s
/// `DIALOG_MESSAGE_FROM_AGENT`, read off the OpenMetaverse package the npc oracle
/// builds against, and the pin's own cast at 227 and 236 is the same byte.
pub const DIALOG_MESSAGE_FROM_AGENT: u8 = 0;
/// `InstantMessageDialog.GroupInvitation`: 3, admitted by 211 and refused by the
/// group gate at 220.
pub const DIALOG_GROUP_INVITATION: u8 = 3;
/// `InstantMessageDialog.InventoryOffered`: 4, admitted by 212. The retrieval
/// sends one of these straight to the client rather than through the scene's
/// event (185-187), which is the retrieval's business and not this module's.
pub const DIALOG_INVENTORY_OFFERED: u8 = 4;
/// `InstantMessageDialog.MessageFromObject`: 19, admitted by 208 and the dialog
/// `llInstantMessage` writes (`crates/ferroan-scene`'s
/// `DIALOG_MESSAGE_FROM_OBJECT`).
pub const DIALOG_MESSAGE_FROM_OBJECT: u8 = 19;
/// `InstantMessageDialog.GroupNotice`: 32, admitted by 210 and refused by the
/// group gate at 219. `fixtures/offlineim/service.json`'s `store group notice`
/// step carries the byte the pin's grammar round-trips.
pub const DIALOG_GROUP_NOTICE: u8 = 32;

/// The five dialogs `UndeliveredMessage` 208-215 admits, in the order the pin
/// tests them. The first test that matches stores; none matching returns at 214.
pub const STORED_DIALOGS: [u8; 5] = [
    DIALOG_MESSAGE_FROM_OBJECT,
    DIALOG_MESSAGE_FROM_AGENT,
    DIALOG_GROUP_NOTICE,
    DIALOG_GROUP_INVITATION,
    DIALOG_INVENTORY_OFFERED,
];

/// The two the group gate at 217-222 refuses when
/// `ForwardOfflineGroupMessages` is false: a `GroupNotice` 32 or a
/// `GroupInvitation` 3.
pub const GROUP_DIALOGS: [u8; 2] = [DIALOG_GROUP_NOTICE, DIALOG_GROUP_INVITATION];

/// `"System"`, the notice's `fromAgentName` (235). It names nobody: the
/// `fromAgentID` beside it is the offline recipient's, which is the swap the
/// module doc records.
const NOTICE_FROM_NAME: &str = "System";

/// What `UndeliveredMessage` 206-241 did with one message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Store {
    /// 208-215's filter or 217-222's group gate returned. Nothing was posted and
    /// no notice goes out, whatever the dialog was.
    Skipped,
    /// `StoreMessage` answered at 225. `success` and `reason` are the pin's two
    /// values and are what 237-238 reads: `"Message saved."` on the first and
    /// `"Message not saved: "` plus the second on the other.
    Answered { success: bool, reason: String },
    /// The call never answered. The pin throws here and its worker's catch logs
    /// it, so nothing is stored and no notice is sent; see the module doc. The
    /// caller logs and drops the message.
    Failed,
}

/// The region's offline-message module: the pin's `OfflineIMRegionModule` with
/// its remote connector, its selection gate passed and its store half installed.
#[derive(Clone)]
pub struct OfflineMessages {
    /// `{OfflineMessageURL}/offlineim`, built by the pin's own connector client.
    client: OfflineImClient,
    /// `m_ForwardOfflineGroupMessages` 46, read at 79 and defaulting to true.
    forward_group: bool,
    /// The region's runtime, held so the delivery thread — which is not an async
    /// context — can run the request. `Handle::current` is the one runtime the
    /// region started (`crates/ferroan-region/src/main.rs` 198), and it outlives
    /// every start.
    runtime: tokio::runtime::Handle,
}

impl OfflineMessages {
    /// The module's selection gate, read off the ini keys the pin reads.
    ///
    /// `None` is the module holding no store: the section absent, the key naming
    /// another module, an empty URL, or no transfer module for `RegionLoaded`
    /// 98-110 to find. Two of the four are where Ferroan and the pin part company
    /// and only one of them warns. The empty URL is the pin's local-service
    /// branch, 58-76, and a Ferroan region has no grid database to open there; it
    /// warns because it is the one an operator can fix. The other is
    /// `RegionLoaded`, which logs at 107 that offline messages are disabled and
    /// then throws at 109 on the null field it had just found, and this returns
    /// quietly instead — TB476,
    /// `docs/tranquillity-bugs/tb476-the-offline-module-throws-instead-of-staying-off.md`,
    /// is the entry — unwarned because what the pin logs there is the moment
    /// before its crash and not a behaviour of its own. The remaining two are a
    /// region that never asked for offline messages.
    /// A malformed `ForwardOfflineGroupMessages` stops startup, as every other
    /// boolean reader in this crate does.
    pub fn from_config(
        config: &Config,
        runtime: tokio::runtime::Handle,
    ) -> Result<Option<Self>, RegionConfigError> {
        let messaging = config.section_names().any(|name| name == "Messaging");
        if !messaging || config.get("Messaging", "OfflineMessageModule") != Some(OFFLINE_MODULE) {
            return Ok(None);
        }
        // `RegionLoaded` 98-110: the addon asks the scene for an
        // `IMessageTransferModule` and stays off only when nothing registered
        // one, which is this key naming a third module — neither of the two
        // whose own `Initialise` selects itself on it. The pin's branch logs at
        // 107 that offline messages are disabled and then throws at 109 on the
        // null it had just found, TB476; the region stays up here.
        if config
            .get("Messaging", "MessageTransferModule")
            .is_some_and(|value| !TRANSFER_MODULES.contains(&value))
        {
            return Ok(None);
        }
        let Some(url) = config
            .get("Messaging", "OfflineMessageURL")
            .filter(|value| !value.is_empty())
        else {
            tracing::warn!(
                "ferroan-region: OfflineMessageModule selects the offline module but OfflineMessageURL is empty; the region does not open the grid database, so undelivered messages are dropped until a URL is set"
            );
            return Ok(None);
        };
        Ok(Some(Self::new(url, config, runtime)?))
    }

    /// The module over one URL, as [`Self::from_config`] builds it. Public so a
    /// test can seat the module without an ini file; the pin's own constructor is
    /// the connector's (56-79), which reads the same two keys.
    pub fn new(
        base_uri: &str,
        config: &Config,
        runtime: tokio::runtime::Handle,
    ) -> Result<Self, RegionConfigError> {
        Ok(Self {
            client: OfflineImClient::new(base_uri),
            forward_group: boolean_or(config, "Messaging", "ForwardOfflineGroupMessages", true)?,
            runtime,
        })
    }

    /// `m_ForwardOfflineGroupMessages` 46, for a caller that reads the gate
    /// rather than running it.
    pub fn forward_offline_group_messages(&self) -> bool {
        self.forward_group
    }

    /// 208-222 as the door asks it before anything else: would this module hold
    /// a message of this dialog at all? [`Self::store`] answers the same question
    /// and then opens a socket; the door asks first so that a dialog it does not
    /// hold costs no presence lookup either.
    ///
    /// The pin's order is the other way round. Its arm 2 looks the recipient up
    /// at `MessageTransferModule.cs` 519 for every undeliverable message and only
    /// then raises the event whose handler runs these gates, so the pin spends one
    /// `GetAgents` on a dialog it goes on to refuse at 208-215. Nothing observable
    /// differs — neither side stores, notifies or delivers a message the module
    /// does not hold — and the pin's arm 2 is not installed here, so the lookup
    /// exists only to decide whether to store.
    pub fn holds(&self, dialog: u8) -> bool {
        admitted(dialog, self.forward_group)
    }

    /// 208-225: the two gates, then the store.
    ///
    /// The gates are answered before any socket is opened, so a dialog the module
    /// does not hold costs nothing ([`admitted`]). The store runs on the caller's
    /// thread through the held runtime; see the module doc for why that is the
    /// pin's own serialisation and not a shortcut.
    pub fn store(&self, message: &OutboundMessage) -> Store {
        if !admitted(message.dialog, self.forward_group) {
            return Store::Skipped;
        }
        let fields = stored(message);
        match self.runtime.block_on(self.client.store_message(&fields)) {
            Ok(StoreReply::Saved) => Store::Answered {
                success: true,
                reason: String::new(),
            },
            Ok(StoreReply::Refused(reason)) => Store::Answered {
                success: false,
                reason,
            },
            // `WebUtil.cs` 1288-1292 rethrows, and nothing between here and
            // `DoSendIMviaXMLRPC`'s catch handles it. The pin reports the throw
            // twice, once naming the URL it was posted to at information level
            // (1290) and once at error in the catch (477); Ferroan says it once,
            // at the level the second uses, and carries the two things neither
            // of the pin's lines can: the destination and the structured error.
            // This is the readout an operator sees at a default log level, so a
            // service that answers 503 no longer leaves the region silent.
            Err(error) => {
                tracing::error!(
                    endpoint = %self.client.endpoint(),
                    to = %message.to_agent_id,
                    error = %error,
                    "ferroan-region: offline message: the store call failed"
                );
                Store::Failed
            }
        }
    }

    /// 233-239: the notice, built whether or not anyone holds the sender. The
    /// caller does the `FindClient` 158-167 search, because only the frame knows
    /// who is seated here, and 230-231's null test answers before the send.
    ///
    /// Every field is the pin's, including the two ids the swap reverses and the
    /// two a null scene leaves alone. The timestamp is the clock at the moment the
    /// notice is built, as 101-102 stamps it, and not the message's own.
    pub fn notice(
        &self,
        message: &OutboundMessage,
        success: bool,
        reason: &str,
    ) -> OutboundMessage {
        let text = if success {
            "User is not logged in. Message saved.".to_owned()
        } else {
            format!("User is not logged in. Message not saved: {reason}")
        };
        OutboundMessage {
            // 234 and 235: the recipient is passed as `fromAgentID` and the
            // sender as `toAgentID`. See the module doc and the bug entry.
            from_agent_id: message.to_agent_id,
            from_agent_name: NOTICE_FROM_NAME.to_owned(),
            to_agent_id: message.from_agent_id,
            dialog: DIALOG_MESSAGE_FROM_AGENT,
            // 239's `false`, which the eight-argument constructor 110 hardcodes
            // for `_fromGroup` whatever the message held.
            from_group: false,
            message: text,
            // 110: `_fromAgentID ^ _toAgentID` of the *swapped* pair, which is
            // the same XOR as the message's own and so the value
            // `viewer_message` computes for a nil session id. Held explicitly
            // because the pin holds it explicitly.
            im_session_id: xor_uuid(message.to_agent_id, message.from_agent_id),
            // 239's `false` mapped by 88-91.
            offline: 0,
            // 239's `new Vector3()`.
            position: [0.0; 3],
            // 110's `Array.Empty<byte>()`, and not the message's bucket: the
            // bucket carries an object's location as a link, and a notice carries
            // no location.
            binary_bucket: Vec::new(),
            // 95-99 runs only for a non-null scene, and 233 passes null, so both
            // keep their field defaults: `uint` 0 and `Guid` empty.
            parent_estate_id: 0,
            region_id: Uuid::nil(),
            timestamp: wire_timestamp(),
        }
    }
}

/// `GridInstantMessage.cs` 105-112's `_fromAgentID ^ _toAgentID`: C#'s `Guid`
/// operator XORs the two 16-byte arrays element for element. The same pairing
/// `crates/ferroan-scene`'s `viewer_message` runs for a nil session id, reached
/// here because the notice's own session id is not nil and so that fallback
/// would not run.
fn xor_uuid(left: Uuid, right: Uuid) -> Uuid {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    Uuid::from_bytes(core::array::from_fn(|index| left[index] ^ right[index]))
}

/// `(uint)Util.UnixTimeSinceEpoch()` (`GridInstantMessage.cs` 102): the C# `int`
/// truncation of the seconds since the epoch, cast to the wire's `uint`.
/// [`crate::script_outbound::now_seconds`] answers `i64` and maps a clock it
/// cannot read to 0, so the conversion is checked; a second it cannot carry is
/// the wire's maximum and not a wrapped one, which the pin's cast would give for
/// a clock reading before 1970 and after 2106 alike. Neither reading is reachable
/// from a running region.
fn wire_timestamp() -> u32 {
    u32::try_from(crate::script_outbound::now_seconds()).unwrap_or(u32::MAX)
}

/// 208-222 as one question: does this dialog reach the store?
///
/// The first half is 208-215's five-way test, which returns on a byte the module
/// does not hold; the second is 217-222, which returns on a group dialog when
/// `m_ForwardOfflineGroupMessages` is false. Both are asked before any socket is
/// opened, and [`OfflineMessages::store`] is the only caller.
pub fn admitted(dialog: u8, forward_group: bool) -> bool {
    if !STORED_DIALOGS.contains(&dialog) {
        return false;
    }
    forward_group || !GROUP_DIALOGS.contains(&dialog)
}

/// The message as `OfflineIMDataUtils.GridInstantMessage(im)` 98-117 writes it:
/// the thirteen fields, in the order the pin inserts them, which
/// [`StoredMessage::to_fields`] answers and `MakeRequest` 164 appends `METHOD`
/// to. The door's `OutboundMessage` and the pin's `GridInstantMessage` carry the
/// same thirteen and no other, so this is a renaming and not a decision; what
/// the two differ in is the bucket, which the object path fills with a location
/// link and the pin stores as it stands.
fn stored(message: &OutboundMessage) -> StoredMessage {
    StoredMessage {
        from_agent_id: message.from_agent_id,
        from_agent_name: message.from_agent_name.clone(),
        to_agent_id: message.to_agent_id,
        dialog: message.dialog,
        from_group: message.from_group,
        message: message.message.clone(),
        im_session_id: message.im_session_id,
        offline: message.offline,
        position: (
            message.position[0],
            message.position[1],
            message.position[2],
        ),
        binary_bucket: message.binary_bucket.clone(),
        parent_estate_id: message.parent_estate_id,
        region_id: message.region_id,
        timestamp: message.timestamp,
    }
}

#[cfg(test)]
mod tests {
    // Unit tests of the two gates, of the notice's fields and of the selection,
    // which is every part of this module a running region does not reach: the
    // region's two producers build dialog 19 and dialog 0, so dialogs 3, 4 and 32
    // and the group gate have no caller here. `tests/offline_message.rs` is the
    // proof the row asks for and it drives the store over a socket.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{
        DIALOG_GROUP_INVITATION, DIALOG_GROUP_NOTICE, DIALOG_INVENTORY_OFFERED,
        DIALOG_MESSAGE_FROM_AGENT, DIALOG_MESSAGE_FROM_OBJECT, OfflineMessages, STORED_DIALOGS,
        admitted, stored,
    };
    use ferroan_config::Config;
    use ferroan_scene::instant_message::OutboundMessage;
    use uuid::Uuid;

    /// The sender the door's own test uses, with the session id changed from the
    /// XOR of the two ids: `viewer_message` falls back to that XOR for a nil
    /// session, so a notice that copied the message's session id instead of
    /// computing 110's would pass a test that reused this value.
    fn message(dialog: u8) -> OutboundMessage {
        OutboundMessage {
            from_agent_id: Uuid::from_u128(0x1111),
            from_agent_name: "Rita Object".to_owned(),
            to_agent_id: Uuid::from_u128(0x2222),
            dialog,
            from_group: false,
            message: "hello".to_owned(),
            im_session_id: Uuid::from_u128(0x9999),
            offline: 1,
            position: [96.0, 96.0, 20.0],
            binary_bucket: b"Region/96/96/20".to_vec(),
            parent_estate_id: 1,
            region_id: Uuid::from_u128(0x4444),
            timestamp: 1_767_000_000,
        }
    }

    fn handle() -> tokio::runtime::Handle {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .handle()
            .clone()
    }

    fn selected(extra: &str) -> Config {
        Config::parse(&format!(
            "[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL=http://127.0.0.1:9\n{extra}"
        ))
        .unwrap()
    }

    fn module(extra: &str) -> OfflineMessages {
        OfflineMessages::new("http://127.0.0.1:9", &selected(extra), handle()).unwrap()
    }

    fn seconds() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    /// 208-215 over every byte a dialog field can hold: the five admitted and
    /// the 251 refused. The enumeration is the whole domain rather than a list of
    /// cases, so a dialog the filter should refuse and the test never named is
    /// caught here and not by a viewer.
    #[test]
    fn the_filter_admits_the_five_and_refuses_every_other_byte() {
        for dialog in 0u8..=u8::MAX {
            let want = [
                DIALOG_MESSAGE_FROM_OBJECT,
                DIALOG_MESSAGE_FROM_AGENT,
                DIALOG_GROUP_NOTICE,
                DIALOG_GROUP_INVITATION,
                DIALOG_INVENTORY_OFFERED,
            ]
            .contains(&dialog);
            assert_eq!(
                admitted(dialog, true),
                want,
                "dialog {dialog}: the pin's five-way test at 208-215"
            );
        }
        assert_eq!(STORED_DIALOGS.len(), 5);
    }

    /// 217-222: with `m_ForwardOfflineGroupMessages` false a `GroupNotice` 32 or
    /// a `GroupInvitation` 3 is not stored, and the other three admitted dialogs
    /// are. The gate is read at 79 and defaults to true, so the true column is
    /// the shipped configuration and the false one the operator's.
    #[test]
    fn the_group_gate_refuses_the_two_group_dialogs_and_only_those() {
        for dialog in [DIALOG_GROUP_NOTICE, DIALOG_GROUP_INVITATION] {
            assert!(admitted(dialog, true), "dialog {dialog} with the gate open");
            assert!(
                !admitted(dialog, false),
                "dialog {dialog} with ForwardOfflineGroupMessages false"
            );
        }
        for dialog in [
            DIALOG_MESSAGE_FROM_OBJECT,
            DIALOG_MESSAGE_FROM_AGENT,
            DIALOG_INVENTORY_OFFERED,
        ] {
            assert!(
                admitted(dialog, false),
                "dialog {dialog} is not a group dialog, so the gate leaves it"
            );
        }
        assert!(module("").forward_offline_group_messages());
        assert!(!module("ForwardOfflineGroupMessages=false\n").forward_offline_group_messages());
        assert!(module("ForwardOfflineGroupMessages=true\n").forward_offline_group_messages());
    }

    /// 233-239 field by field, including the swap. `GridInstantMessage.cs`
    /// 105-112's eight-argument constructor is the whole of the notice's shape:
    /// the recipient passed as `fromAgentID`, the sender as `toAgentID`, `"System"`
    /// as the name, dialog 0, no group, `offline` false, a zero position, an empty
    /// bucket, and — because the first argument is null — 95-99's block skipped,
    /// leaving the estate at 0 and the region at the nil UUID while 101-102 stamps
    /// the clock.
    #[test]
    fn the_notice_carries_the_pins_fields_and_the_swap() {
        let offline = module("");
        let before = seconds();
        for (success, reason, want) in [
            (true, "", "User is not logged in. Message saved."),
            (false, "", "User is not logged in. Message not saved: "),
            (
                false,
                "Number of offline IMs has maxed out",
                "User is not logged in. Message not saved: Number of offline IMs has maxed out",
            ),
        ] {
            let notice = offline.notice(&message(19), success, reason);
            let after = seconds();
            assert_eq!(notice.from_agent_id, Uuid::from_u128(0x2222));
            assert_eq!(notice.to_agent_id, Uuid::from_u128(0x1111));
            assert_eq!(notice.from_agent_name, "System");
            assert_eq!(notice.dialog, DIALOG_MESSAGE_FROM_AGENT);
            assert!(!notice.from_group);
            assert_eq!(notice.message, want);
            // 110: `_fromAgentID ^ _toAgentID` of the swapped pair. 0x2222 ^
            // 0x1111 is 0x3333, and the message's own session id is 0x9999, so
            // this is not the value a copy would have produced.
            assert_eq!(notice.im_session_id, Uuid::from_u128(0x3333));
            assert_eq!(notice.offline, 0);
            assert_eq!(notice.position, [0.0, 0.0, 0.0]);
            assert!(notice.binary_bucket.is_empty());
            assert_eq!(notice.parent_estate_id, 0);
            assert_eq!(notice.region_id, Uuid::nil());
            assert!(
                (before..=after + 1).contains(&u64::from(notice.timestamp)),
                "the notice stamps the clock at 101-102, not the message's 1767000000: {}",
                notice.timestamp
            );
        }
    }

    /// The stored form: the thirteen fields in the order the pin inserts them
    /// (`IOfflineIMService.cs` 104-114), every value the message's own, and
    /// `METHOD` not among them — `MakeRequest` 164 adds that one and the client
    /// adds it after this.
    #[test]
    fn the_stored_form_carries_the_thirteen_fields_in_the_pins_order() {
        let fields = stored(&message(4)).to_fields();
        let keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "BinaryBucket",
                "Dialog",
                "FromAgentID",
                "FromAgentName",
                "FromGroup",
                "SessionID",
                "Message",
                "Offline",
                "EstateID",
                "Position",
                "RegionID",
                "Timestamp",
                "ToAgentID",
            ]
        );
        // `Field::Str` is the only variant the form ever holds: the pin's
        // dictionary values are `string`, `bool.ToString()` and `int.ToString()`,
        // and `ServerUtils.BuildQueryString` renders each with `ToString()`.
        let text = |key: &str| match fields.get(key) {
            Some(ferroan_http::Field::Str(value)) => value.clone(),
            other => panic!("the pin stores {key} as text, this has {other:?}"),
        };
        assert_eq!(
            text("BinaryBucket"),
            "52 65 67 69 6F 6E 2F 39 36 2F 39 36 2F 32 30"
        );
        assert_eq!(text("Dialog"), "4");
        assert_eq!(text("FromAgentID"), "00000000-0000-0000-0000-000000001111");
        assert_eq!(text("FromAgentName"), "Rita Object");
        assert_eq!(text("FromGroup"), "False");
        assert_eq!(text("SessionID"), "00000000-0000-0000-0000-000000009999");
        assert_eq!(text("Message"), "hello");
        assert_eq!(text("Offline"), "1");
        assert_eq!(text("EstateID"), "1");
        assert_eq!(text("Position"), "<96, 96, 20>");
        assert_eq!(text("RegionID"), "00000000-0000-0000-0000-000000004444");
        assert_eq!(text("Timestamp"), "1767000000");
        assert_eq!(text("ToAgentID"), "00000000-0000-0000-0000-000000002222");
    }

    /// `Initialise` 50-81 and `RegionLoaded` 98-110: the four ways the module is
    /// off, and the three ini shapes that leave it on.
    #[test]
    fn the_selection_gate_reads_the_pins_keys() {
        let on = OfflineMessages::from_config(&selected(""), handle()).unwrap();
        assert!(on.is_some());
        // The transfer gate asks the scene and not the key, so both modules that
        // register `IMessageTransferModule` leave this one on: each selects
        // itself on this key (`MessageTransferModule.cs` 77,
        // `HGMessageTransferModule.cs` 68) and registers at 98 and 87
        // respectively, so 100 answers null only for a third name.
        // `Messaging::enabled` asks the narrower question — whether
        // `MessageTransferModule` itself is on — and is false for the second of
        // these two, which is why this gate reads `TRANSFER_MODULES` and not it.
        for name in ["MessageTransferModule", "HGMessageTransferModule"] {
            let config = selected(&format!("MessageTransferModule={name}\n"));
            assert!(
                OfflineMessages::from_config(&config, handle())
                    .unwrap()
                    .is_some(),
                "{name} registers the interface, so 98-110 keeps the module"
            );
        }
        for (ini, why) in [
            (
                "[Network]\nbind_ip_address=127.0.0.1\n",
                "the section absent (53-54)",
            ),
            (
                "[Messaging]\n",
                "the key absent, whose default is the empty string (55-56)",
            ),
            (
                "[Messaging]\nOfflineMessageModule=OfflineMessageModule\n",
                "the core module's name, which is not this module's (55-56)",
            ),
            (
                "[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL=\n",
                "the URL empty, which the pin answers with a local store (58-76)",
            ),
            (
                "[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL=http://127.0.0.1:9\nMessageTransferModule=OtherTransferModule\n",
                "a third module's name, which registers no interface (98-110)",
            ),
        ] {
            let config = Config::parse(ini).unwrap();
            assert!(
                OfflineMessages::from_config(&config, handle())
                    .unwrap()
                    .is_none(),
                "{why}: {ini}"
            );
        }
    }

    /// 79's `GetBoolean` over a value that is not one. Every other boolean reader
    /// in this crate stops startup, and this one does too rather than defaulting
    /// the group gate open on a typo.
    #[test]
    fn a_malformed_forward_gate_stops_startup() {
        let config = Config::parse(
            "[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL=http://127.0.0.1:9\nForwardOfflineGroupMessages=perhaps\n",
        )
        .unwrap();
        assert!(matches!(
            OfflineMessages::from_config(&config, handle()),
            Err(crate::config::RegionConfigError::Value { .. })
        ));
    }
}
