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
//   Addons/OpenSim.Addons.Groups/Hypergrid/GroupsServiceHGConnectorModule.cs
//     (Initialise 64-84, Name 86-88, AddRegion 96-106 with its per-client
//      subscription at 105, RegionLoaded's two module handles at 125-126,
//      OnNewClient 160-163 and OnCompleteMovementToRegion 165-179, the
//      firing this module arms; the handler's decision core is hg_groups.rs)
//   Addons/OpenSim.Addons.OfflineIM/OfflineIMRegionModule.cs
//     (Initialise 50-81, the AddRegion registration at 88 and Name 132-135:
//      the offline module's selection gate)
//   Addons/OpenSim.Addons.OfflineIM/Remote/OfflineIMServiceRemoteConnector.cs
//     (the config constructor 56-79, GetMessages 82-119 and MakeRequest
//      162-176: the fetch path this module's client ports)
//   Addons/OpenSim.Addons.OfflineIM/Service/OfflineIMService.cs
//     (GetMessages 99-117, read for the fetch's read-then-delete contract
//      and not re-ported; the compiled pin records it in
//      fixtures/offlineim/service.json)
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs
//     (Initialise 70-88: the transfer module's selection gate; the decision
//      core this module forwards through is Q331's instant_message.rs)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleCompleteAgentMovement 9456-9463, read for the event's firing
//      site: every CompleteAgentMovement whose circuit code matches, with no
//      root-or-child guard and no dedup)
//   Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs
//     (154-158, the loader's `Setup_<Module>` disabled skip)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The Hypergrid groups connector's production wiring (P5.23j, Q756).
//!
//! [`hg_groups`] is the handler's decision core; this module is what makes a
//! running region reach it. The pin loads the connector on `[Groups] Enabled`
//! plus `ServicesConnectorModule` equal to its name, and the loader skips it
//! when `[Modules] Setup_GroupsServiceHGConnectorModule` is `disabled`
//! (`GroupsServiceHGConnectorModule.Initialise` 64–84,
//! `RegionModulesControllerPlugin.cs` 154–158). At `RegionLoaded` the
//! connector takes its two module handles off the scene — the region's
//! `IOfflineIMService` and the `IMessageTransferModule` (125–126) — and
//! subscribes the handler per client (105, 160–163), so every
//! `CompleteAgentMovement` whose circuit code matches raises it
//! (`LLClientView.cs` 9456–9463): a view child's packet and a second root
//! packet raise it too. Ferroan's circuit raises the region's listener per
//! matching packet (`ArrivalConfig::movement`), and this module runs the
//! handler's gates, the fetch and the forwarding for that firing.
//!
//! The two handles come from the config the pin's modules read:
//!
//! - the offline-IM handle: `[Messaging] OfflineMessageModule` equal to
//!   `Offline Message Module V2` (`OfflineIMRegionModule.cs` 50–81, 132–134)
//!   selects the module, and a non-empty `[Messaging] OfflineMessageURL`
//!   selects its remote connector. The client posts `METHOD=GET` with the
//!   `PrincipalID` to `{OfflineMessageURL}/offlineim` exactly as the pin's
//!   `OfflineIMServiceRemoteConnector.GetMessages` (82–119, 162–176) does,
//!   and decodes each answered message with the store's own pinned grammar
//!   (`ferroan_services`' `StoredMessage::from_fields`, the
//!   `OfflineIMDataUtils.GridInstantMessage` reader). An empty URL is a
//!   divergence, not the pin's local-service selection: the pin's
//!   `OfflineIMRegionModule` would open the local store in the region process
//!   there, and opening the grid database from the region is P6.29's and
//!   P6.50's decision (`docs/plans/PHASE6-VOICE-SEARCH-IM.md`: "This row does
//!   not open a SQLite offline store"). With no handle the pin's null-module
//!   gate closes and nothing is fetched, nothing forwarded and nothing
//!   consumed; the startup warns so the empty URL is not silent.
//! - the transfer handle: `[Messaging] MessageTransferModule` set to any name
//!   other than `MessageTransferModule` turns the module off
//!   (`MessageTransferModule.Initialise` 70–89); otherwise the handle carries
//!   the module's `MessageKey` (82).
//!
//! A firing runs the core's gates in the pin's order — the frame's seat for
//! the agent is the pin's `client.SceneAgent is ScenePresence` test (167; a
//! presence the frame has removed is not returned, and the firing's agent has
//! just completed movement), the NPC test (169) is false because a seated NPC
//! gets no viewer circuit (`crates/ferroan-scene`'s `npc.rs`), the circuit
//! word is the accepted login's `teleport_flags` (171–172) — and only an open
//! gate reaches the fetch, so a closed gate never consumes the stored set. The
//! fetch is the service's read-then-delete (`OfflineIMService.cs` 107–117): the
//! first call drains the set and a later one is answered the empty list. Each
//! message of the answer is forwarded through a [`MessageTransfer`] carrying
//! the visitor's own seat as its one presence page: the store keys its rows by
//! the recipient (`store_message` counts and writes `im.toAgentID`), so every
//! answered message is addressed to this visitor and the pin's
//! `GetScenePresence` lookup can find no one else here. The pin's
//! `SendInstantMessage` viewer packet and its XML-RPC grid transport are Q331's
//! later rows, so a send here is the decision core's report, logged beside the
//! message it carried; the pin's callback ignores the result either way.
//!
//! Because the fetch is the only destructive step on this path and the pin's
//! grammar has no read that leaves the rows, it runs only where the forward
//! delivers — [`FORWARD_DELIVERS`]'s question, and today no. So a region
//! configured with the offline module and a URL holds every arrival's fetch
//! back: the gates run, the firing is logged, the stored set stays the
//! visitor's copy, and nothing is forwarded, because a forward that reaches no
//! one would delete what it could not deliver. The row that gives the transfer
//! module its viewer packet or its XML-RPC transport turns the fetch back on;
//! D266 records the withdrawal of the consumption an earlier round booked. The
//! shipped `RegionServerDefaults.ini` leaves `[Messaging]`'s
//! `OfflineMessageModule` and `OfflineMessageURL` commented out (1057–1058), so
//! the default region's gate stays closed and never reaches the fetch at all.
//!
//! The reply bound is the region's existing service-call allowance
//! (`http.response-bytes` at 1 MiB, `docs/limits/http.response-bytes.md`); the
//! pin's connector reads the whole reply. Where the fetch does run, a stored
//! set whose reply crosses the bound is refused after the service has already
//! deleted the rows, logged through the limit's readout, and forwarded as
//! nothing — a Ferroan divergence for the offline-IM delivery rows to revisit,
//! and one more reason the hold-back stands. The channel the circuit fires on
//! is bounded and drops on full: a dropped firing costs nothing today, because
//! no firing fetches, and once the fetch runs again its rows stay for a later
//! arrival, since the service deletes only inside a `GetMessages` that answers
//! them.
//!
//! No new bound of its own: the fetch reply is bounded by the read above and
//! the store's own reads (`offlineim.get-bytes`), each message is bounded
//! again by the transfer module's caps, and the circuit's packet bound is the
//! client crate's.

use uuid::Uuid;

use ferroan_config::Config;
use ferroan_http::{Field, FieldMap};
use ferroan_scene::TerrainFrame;
use ferroan_services::offlineim::{ParseFailure, StoredMessage};

use crate::config::{RegionConfigError, boolean};
use crate::grid::{GridError, service_form};
use crate::hg_groups::{self, Arrival, ArrivalCircuit, ArrivalReport};
use crate::instant_message::{GridInstantMessage, MessageTransfer, SceneAgent};

/// `[Messaging] OfflineMessageModule`'s selecting value: the
/// `OfflineIMRegionModule.Name` (132–134).
const OFFLINE_MODULE: &str = "Offline Message Module V2";
/// `[Messaging] MessageTransferModule`'s selecting value
/// (`MessageTransferModule.cs` 77).
const TRANSFER_MODULE: &str = "MessageTransferModule";
/// The loader's skip key for the connector (`GroupsServiceHGConnectorModule`'s
/// plugin id, read as `Setup_<id>` at `RegionModulesControllerPlugin.cs`
/// 154–158).
const HG_SETUP_KEY: &str = "Setup_GroupsServiceHGConnectorModule";

/// Whether the forwarding half of this path puts a message where the pin's
/// puts it: on the present viewer's circuit through
/// `ScenePresence.ControllingClient.SendInstantMessage`
/// (`MessageTransferModule.cs` 168 for a root and 177 for a child), or on
/// another region over XML-RPC through `SendGridInstantMessageViaXMLRPC` (183).
///
/// `false`, and the two halves that would answer true are Q331's pending rows,
/// not this one's: [`MessageTransfer::send`] answers the pin's decision for a
/// recipient present in this scene and encodes no viewer packet
/// (`instant_message.rs` 42, "The viewer packet is a later row, and it stays
/// unencoded"), and the wiring builds the module with the visitor's own seat as
/// its only presence and no grid transport, so `deliver_grid` finds no region
/// to send to and answers undeliverable.
///
/// The fetch is the only destructive step on this path, and the pin's grammar
/// has no read that leaves the rows behind: the service deletes inside
/// `GetMessages` (`OfflineIMService.cs` 116–117, "Then, delete them") and the
/// connector's `GET` (82–104) is its only read, so a fetch whose forward is a
/// report only destroys the visitor's only copy of every stored message. While
/// the forward cannot deliver, [`HgArrival::on_movement_complete`] therefore
/// holds the fetch back: the gates still run, the firing is logged, and the
/// stored set stays for the row that installs the delivery. That is the
/// independent review's FIX 1 of 15 December 2026, which withdraws the
/// consumption [D266](../../../docs/DECISIONS.md) once booked.
///
/// The row that gives `MessageTransfer` its viewer packet or its XML-RPC
/// transport turns this to `true`; until then no configured region fetches.
const FORWARD_DELIVERS: bool = false;

/// Why the fetch answered nothing. The pin's connector turns a failed request
/// into the empty list; the region logs the failure instead of swallowing it,
/// and forwards nothing either way.
#[derive(Debug, thiserror::Error)]
pub enum ArrivalFetchError {
    /// The service call itself failed: transport, a refused status, or a reply
    /// over the region's bound.
    #[error(transparent)]
    Http(#[from] GridError),
    /// The service answered a message map a pinned parser refuses. The pin's
    /// connector throws here and forwards nothing; the rows are already
    /// deleted, as they are for the transport failure.
    #[error("a stored message the service answered could not be decoded: {0}")]
    Decode(#[from] ParseFailure),
}

/// The pin's `OfflineIMServiceRemoteConnector` (56–176), its `GET` and `STORE`
/// paths: `DELETE` stays with P6.50, and so does the connector's
/// `BasicHttpAuthentication` — the shipped route does not read it.
#[derive(Clone)]
pub struct OfflineImClient {
    endpoint: String,
}

/// What `OfflineIMServiceRemoteConnector.StoreMessage` (121–147) answers.
///
/// The connector's own `ret == null` branch (126–130), whose reason is
/// `"Bad response from server"`, is dead at the pin and is not a variant here.
/// `MakeRequest` answers `ServerUtils.ParseXmlResponse(reply)` (173), which
/// returns an empty dictionary for an empty or undecodable body
/// (`ServerUtils.cs` 509–526) and never null; a transport failure or a non-2xx
/// status **throws** at `WebUtil.cs` 1278 and 1288–1292 instead of answering
/// anything. So the call has exactly three outcomes and the third is the
/// [`Err`](Result::Err) this returns, which the caller sees as the pin's
/// throw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreReply {
    /// `reason = string.Empty; return true;` (145–146). Reached by a `RESULT`
    /// the dictionary does not hold — which is what an empty or undecodable
    /// reply gives — and by any string both of 135's tests miss.
    Saved,
    /// `return false` with the reason at 137–141. 135 is one `||` of two tests
    /// that do not share a rule: `result == "NULL"` is C#'s ordinal string
    /// equality and so case-sensitive, while `result.Equals("false",
    /// InvariantCultureIgnoreCase)` is not. `null` and `Null` are therefore
    /// saves and every case of `false` a refusal, and `REASON` carries the
    /// service's words or the connector's own `"Unknown error"`. The asymmetry
    /// costs the pin nothing, because the only writer of that element is its
    /// own server: `NullResult` (`OfflineIMServiceRobustConnector.cs` 180–184)
    /// writes `NULL` exactly and `BoolResult` 196–216 writes C#'s `True` and
    /// `False`. A service of anyone else's could answer a lowercase `null` and
    /// have its message stored and reported as saved.
    Refused(String),
}

impl OfflineImClient {
    /// `{OfflineMessageURL}/offlineim`, the URL the pin's `MakeRequest` posts
    /// to (162–176, the endpoint at 169).
    pub fn new(base_uri: &str) -> Self {
        Self {
            endpoint: format!("{base_uri}/offlineim"),
        }
    }

    /// The endpoint [`Self::new`] built, so a caller reporting a failed call can
    /// name the destination the way `WebUtil.cs` 1288–1292 names its
    /// `requestUrl` and the caller cannot rebuild it without restating the
    /// service path.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// `OfflineIMServiceRemoteConnector.GetMessages` (82–119): `METHOD=GET`
    /// with the `PrincipalID`, and the reply's `RESULT`. A missing `RESULT`, a
    /// `NULL` spelled exactly so or a `false` in any case, and any non-map
    /// result are the pin's empty list; a map is decoded entry by entry, each value that
    /// is itself a map becoming one message and each other value skipped
    /// (100–103). The service deletes the rows inside this call
    /// (`OfflineIMService.cs` 116–117), so running it destroys the set it
    /// answers: the first caller delivers and a later one is answered the empty
    /// list. That is why [`HgArrival::on_movement_complete`] holds this call
    /// back while [`FORWARD_DELIVERS`] is false. The client is the pin's
    /// connector and is unchanged for the row that installs the delivery.
    pub async fn get_messages(
        &self,
        principal: Uuid,
    ) -> Result<Vec<GridInstantMessage>, ArrivalFetchError> {
        let mut fields = FieldMap::new();
        fields.insert("METHOD".to_string(), Field::Str("GET".to_string()));
        fields.insert("PrincipalID".to_string(), Field::Str(principal.to_string()));
        let reply = service_form(&self.endpoint, &fields).await?;
        Ok(match reply.get("RESULT") {
            Some(Field::Map(list)) => {
                let mut messages = Vec::new();
                for value in list.values() {
                    let Field::Map(message) = value else {
                        // The pin adds only the values that are dictionaries.
                        continue;
                    };
                    messages.push(to_grid_message(&StoredMessage::from_fields(message)?));
                }
                messages
            }
            Some(Field::Str(result)) => {
                // 98's two tests: `NULL` exactly, or `false` in any case.
                // Either is the pin's logged failure; any other string falls
                // through to the empty list exactly as its `if` does.
                if result == "NULL" || result.eq_ignore_ascii_case("false") {
                    let reason = match reply.get("REASON") {
                        Some(Field::Str(text)) => text.clone(),
                        _ => "Unknown error".to_string(),
                    };
                    tracing::debug!(
                        "ferroan-region: offline IM get for {principal} failed: {reason}"
                    );
                }
                Vec::new()
            }
            // A missing `RESULT`, and a result that is neither a map nor a
            // string, answer the empty list.
            _ => Vec::new(),
        })
    }

    /// `OfflineIMServiceRemoteConnector.StoreMessage` (121–147), reached from
    /// `OfflineIMRegionModule.UndeliveredMessage` 225 (Q869): the thirteen
    /// fields of [`StoredMessage::to_fields`] with `METHOD=STORE` appended by
    /// `MakeRequest` (164), posted to the same `{OfflineMessageURL}/offlineim`
    /// endpoint the `GET` uses (169), and the reply's `RESULT` read the same
    /// way — 135's `NULL` exactly and `false` in any case are the two
    /// refusals, and a `RESULT` that is neither a string nor absent falls
    /// through to [`StoreReply::Saved`] exactly as `o.ToString()` does on a
    /// value that is not the string `"NULL"`: `ScanXmlResponse` (`ServerUtils.cs`
    /// 460–493) puts only a string or a nested map in the reply, so no boolean
    /// ever reaches that compare.
    ///
    /// The `Err` is the pin's throw, not a fourth answer: see [`StoreReply`].
    /// The reply bound is the region's existing service-call allowance
    /// (`crate::grid::service_form`), as the `GET`'s is.
    pub async fn store_message(&self, message: &StoredMessage) -> Result<StoreReply, GridError> {
        let mut fields = message.to_fields();
        fields.insert("METHOD".to_string(), Field::Str("STORE".to_string()));
        let reply = service_form(&self.endpoint, &fields).await?;
        let refused = match reply.get("RESULT") {
            Some(Field::Str(result)) => result == "NULL" || result.eq_ignore_ascii_case("false"),
            // A missing `RESULT`, and a result that is not a string: 132's
            // `TryGetValue` fails on the first and 134's `ToString` gives
            // something else on the second, and neither is the pin's refusal.
            _ => false,
        };
        if !refused {
            return Ok(StoreReply::Saved);
        }
        Ok(StoreReply::Refused(match reply.get("REASON") {
            Some(Field::Str(text)) => text.clone(),
            _ => "Unknown error".to_string(),
        }))
    }
}

/// One stored row as the region's message. The fields are the pin's
/// `GridInstantMessage`, read by the same grammar at both ends.
fn to_grid_message(stored: &StoredMessage) -> GridInstantMessage {
    GridInstantMessage {
        from_agent_id: stored.from_agent_id,
        from_agent_name: stored.from_agent_name.clone(),
        to_agent_id: stored.to_agent_id,
        dialog: stored.dialog,
        from_group: stored.from_group,
        message: stored.message.clone(),
        im_session_id: stored.im_session_id,
        offline: stored.offline,
        position: [stored.position.0, stored.position.1, stored.position.2],
        binary_bucket: stored.binary_bucket.clone(),
        parent_estate_id: stored.parent_estate_id,
        region_id: stored.region_id,
        timestamp: stored.timestamp,
    }
}

/// The transfer module's handle: its config gate passed and its `MessageKey`
/// (`MessageTransferModule.cs` 77, 82). The key travels with every outbound
/// message; with no grid transport here it is carried and nothing more.
#[derive(Clone, Debug)]
struct TransferHandle {
    message_key: String,
}

/// What one movement-complete firing of one circuit did, and where it stopped.
///
/// The caller drops the outcome and the wiring logs what an operator needs;
/// the value exists because a stop is otherwise invisible. Every stopped
/// firing leaves the stored set in place — a closed gate never reaches the
/// fetch, and the hold-back ([`FORWARD_DELIVERS`]) stops every firing that
/// would have reached it — so a row count cannot tell the branches apart, and
/// the tests read this instead: a wiring that stopped consulting the gates, or
/// one whose hold-back ran where a gate should have, changes the answer.
#[derive(Clone, Debug, PartialEq)]
pub enum ArrivalOutcome {
    /// The connector's load gate is closed, so the pin's module subscribed no
    /// client and no handler runs for this circuit (105, 160–163).
    ConnectorClosed,
    /// 167: `client.SceneAgent is ScenePresence` fails — the frame carries no
    /// seat for the agent, there is no frame, or the seat query was refused.
    NoSeat,
    /// One of the core's gates (169–173) closed: the NPC test, the circuit or
    /// its `ViaHGLogin` bit, or either module handle.
    GateClosed,
    /// Every gate opened and the fetch was held back, because the forward
    /// delivers nothing yet. The stored set stays the visitor's copy.
    FetchHeld,
    /// The fetch ran and failed: a transport failure, a refused status, a reply
    /// over the region's bound, or a stored document the parser refuses. The
    /// service may already have deleted the rows inside the call it did not
    /// answer, and nothing on this path puts them back.
    FetchFailed,
    /// The fetch answered and the core forwarded it; the report is the core's.
    Fetched(ArrivalReport),
}

/// The region's Hypergrid arrival wiring, read once at startup.
#[derive(Clone)]
pub struct HgArrival {
    /// The connector's load gate: `[Groups] Enabled`, the connector name, and
    /// the loader's skip (`GroupsServiceHGConnectorModule.cs` 64–88,
    /// `RegionModulesControllerPlugin.cs` 154–158). An inactive wiring arms no
    /// listener, exactly as an unloaded module subscribes no client.
    connector: bool,
    /// The transfer module's handle, `None` when its gate is off.
    transfer: Option<TransferHandle>,
    /// The offline-IM handle, `None` when the module is not selected or its
    /// URL is empty (the divergence recorded above).
    offline: Option<OfflineImClient>,
}

impl HgArrival {
    /// The three modules' selection gates, read off the same ini keys the pin
    /// reads. A malformed `[Groups] Enabled` stops startup, as every other
    /// boolean reader here does.
    pub fn from_config(config: &Config) -> Result<Self, RegionConfigError> {
        let connector = boolean(config, "Groups", "Enabled")?
            && config.get("Groups", "ServicesConnectorModule") == Some(hg_groups::NAME)
            && config.get("Modules", HG_SETUP_KEY) != Some("disabled");
        let messaging = config.section_names().any(|name| name == "Messaging");
        let transfer = if messaging
            && config
                .get("Messaging", "MessageTransferModule")
                .is_some_and(|value| value != TRANSFER_MODULE)
        {
            None
        } else {
            Some(TransferHandle {
                message_key: if messaging {
                    config
                        .get("Messaging", "MessageKey")
                        .unwrap_or_default()
                        .to_owned()
                } else {
                    String::new()
                },
            })
        };
        let offline = match config.get("Messaging", "OfflineMessageModule") {
            Some(OFFLINE_MODULE) => match config.get("Messaging", "OfflineMessageURL") {
                Some(url) if !url.is_empty() => Some(OfflineImClient::new(url)),
                _ => {
                    // The pin selects its local service here and opens the
                    // store in the region process (OfflineIMRegionModule.cs
                    // 58–76); Ferroan does not open the grid database from the
                    // region, so the handle stays absent and the warning keeps
                    // the empty URL from being silent. P6.29 and P6.50 own the
                    // selection's other half.
                    tracing::warn!(
                        "ferroan-region: OfflineMessageModule selects the offline module but OfflineMessageURL is empty; the Hypergrid arrival fetch is unavailable until a URL is set"
                    );
                    None
                }
            },
            _ => None,
        };
        if connector {
            tracing::debug!(
                "ferroan-region: Hypergrid arrival wired: offline IM {}, transfer module {}",
                if offline.is_some() {
                    "selected"
                } else {
                    "absent"
                },
                if transfer.is_some() {
                    "selected"
                } else {
                    "absent"
                },
            );
            if offline.is_some() && !FORWARD_DELIVERS {
                // The operator who set both keys is the one whose visitors'
                // stored messages stay put, so the hold-back is said once here
                // rather than only in the per-firing debug line.
                tracing::warn!(
                    "ferroan-region: the Hypergrid arrival is configured with the offline IM service, but its forward reaches no one yet — the transfer module's viewer packet and grid transport are later rows — so arrivals hold their fetch back and the stored messages stay in the offline store"
                );
            }
        }
        Ok(Self {
            connector,
            transfer,
            offline,
        })
    }

    /// Whether the region armed a listener for this circuit's completed
    /// moves: the connector's load gate. An inactive wiring arms none, as the
    /// pin's unloaded module subscribes no client (105).
    pub fn active(&self) -> bool {
        self.connector
    }

    /// The pin's `OnCompleteMovementToRegion` (165–179) with live inputs, for
    /// one movement-complete firing of one circuit. `frame` is the region's
    /// scene, `None` in a test or a region without one; `agent_id` and
    /// `teleport_flags` are the accepted login's, which is what the pin reads
    /// off `GetAgentCircuitData(client.AgentId)` (171).
    ///
    /// The answer says where the firing stopped, or carries the core's report
    /// when the fetch ran ([`ArrivalOutcome`]). Every stop leaves the stored set
    /// in place: a closed gate never reaches the fetch, and the hold-back
    /// ([`FORWARD_DELIVERS`]) stops every firing that would have reached it.
    /// The report is logged here; the caller drops the outcome.
    pub async fn on_movement_complete(
        &self,
        frame: Option<&TerrainFrame>,
        agent_id: Uuid,
        teleport_flags: u32,
    ) -> ArrivalOutcome {
        // An unloaded connector subscribes nothing (105).
        if !self.connector {
            return ArrivalOutcome::ConnectorClosed;
        }
        // 167: `client.SceneAgent is ScenePresence sp`. The frame's seat is
        // the region's presence record for the agent.
        let seat = match frame {
            Some(frame) => match frame.seated(agent_id) {
                Ok(pending) => match pending.wait().await {
                    Ok(seat) => seat,
                    Err(error) => {
                        tracing::debug!("ferroan-region: the arrival seat query failed: {error}");
                        None
                    }
                },
                Err(error) => {
                    tracing::debug!("ferroan-region: the arrival seat query was refused: {error}");
                    None
                }
            },
            None => None,
        };
        let Some(seat) = seat else {
            // The pin's null `SceneAgent`: no presence, no fetch, no forward.
            return ArrivalOutcome::NoSeat;
        };
        // 169: the NPC test. A circuit-carrying agent is a viewer agent — a
        // seated NPC gets no viewer circuit — so a live firing cannot carry
        // one; the core still tests the flag because the row names it.
        // 171–172: the accepted login's circuit data.
        let circuit = ArrivalCircuit {
            agent_id,
            teleport_flags,
        };
        // 173: the two module handles.
        let offline_im = self.offline.is_some();
        let messaging = self.transfer.is_some();
        // The gate the core documents for its caller: a closed gate never
        // reaches the fetch, so the stored set stays in place.
        let probe = Arrival {
            scene_agent: true,
            npc: false,
            circuit: Some(&circuit),
            offline_im,
            messaging,
            messages: None,
        };
        if !hg_groups::reaches_fetch(&probe) {
            return ArrivalOutcome::GateClosed;
        }
        // The hold-back, and the reason it is here rather than at a gate: 175
        // is the pin's destructive step and the only one this path takes. The
        // service deletes the rows inside the `GET` it answers
        // (`OfflineIMService.cs` 116–117) and the connector has no read that
        // leaves them (82–104), so a fetch whose forward reaches no one
        // destroys the visitor's only copy. FIX 1 of the independent review of
        // 15 December 2026; D266's consumption is withdrawn.
        if !FORWARD_DELIVERS {
            tracing::debug!(
                "ferroan-region: the Hypergrid arrival for {agent_id} is held back: its stored messages stay in the offline store because the forward delivers nothing yet"
            );
            return ArrivalOutcome::FetchHeld;
        }
        self.fetch_and_forward(agent_id, seat.child, teleport_flags)
            .await
    }

    /// 175–178 with live inputs: the fetch, the transfer module carrying the
    /// visitor's seat, and the core's forward loop, in the pin's order.
    ///
    /// [`FORWARD_DELIVERS`] gates this from [`HgArrival::on_movement_complete`],
    /// so while it is false no production firing reaches it and
    /// `the_wired_fetch_forwards_the_stored_set` is the only thing that runs
    /// it; the row that installs the delivery flips the constant and the
    /// production path comes back to this method. It is extracted rather than
    /// left inline so that the composition is not unreachable production code
    /// with no coverage while the gate is closed.
    ///
    /// The gates are the caller's: this runs behind `reaches_fetch`, so both
    /// handles are present and the two bindings that say so again are
    /// unreachable. `child` is the frame's seat flag for the agent, the one part
    /// of the seat the transfer module reads. The fetch is this path's
    /// destructive half — the service deletes the rows inside the `GET` it
    /// answers (`OfflineIMService.cs` 116–117) — which is the reason the gate
    /// above it exists.
    pub(crate) async fn fetch_and_forward(
        &self,
        agent_id: Uuid,
        child: bool,
        teleport_flags: u32,
    ) -> ArrivalOutcome {
        let circuit = ArrivalCircuit {
            agent_id,
            teleport_flags,
        };
        let offline_im = self.offline.is_some();
        let messaging = self.transfer.is_some();
        // 175: `GetMessages`. The service deletes the rows inside the call,
        // after it has read them (`OfflineIMService.cs` 107–117), so a fetch
        // that fails on the way back — a refused status, a transport error, a
        // reply over the region's bound, a stored document the parser refuses —
        // can leave the set deleted and undelivered. Nothing on this path puts
        // them back: the connector's `STORE` is P6.50's.
        let Some(client) = self.offline.as_ref() else {
            // Unreachable behind `reaches_fetch`; the binding keeps the types
            // honest without an unwrap on a value the gate just proved.
            return ArrivalOutcome::GateClosed;
        };
        let messages = match client.get_messages(agent_id).await {
            Ok(messages) => messages,
            Err(error) => {
                tracing::error!(
                    "ferroan-region: the Hypergrid arrival fetch for {agent_id} failed: {error}"
                );
                return ArrivalOutcome::FetchFailed;
            }
        };
        // 176–178: forward each message, in the answer's order, through a
        // transfer module carrying the visitor's own seat. The store keys its
        // rows by the recipient, so every answered message is addressed to
        // this visitor; a presence the frame has removed is not returned by
        // the seat query, and the firing's agent has just completed movement.
        let Some(handle) = self.transfer.as_ref() else {
            // Unreachable behind `reaches_fetch`, which tested this handle.
            return ArrivalOutcome::GateClosed;
        };
        let mut transfer = MessageTransfer {
            message_key: handle.message_key.clone(),
            scenes: vec![vec![SceneAgent {
                agent: agent_id,
                child,
                deleted: false,
            }]],
            ..MessageTransfer::default()
        };
        let report = hg_groups::on_complete_movement(
            &Arrival {
                scene_agent: true,
                npc: false,
                circuit: Some(&circuit),
                offline_im,
                messaging,
                messages: Some(&messages),
            },
            &mut transfer,
        );
        if !report.forwarded.is_empty() {
            tracing::info!(
                "ferroan-region: the Hypergrid arrival forwarded {} stored message(s) to {agent_id}",
                report.forwarded.len(),
            );
            for row in &report.forwarded {
                // The pin's callback ignores each send's result; the report is
                // the readout, and a refused cap is logged beside the message
                // that crossed it (the core's `send` reports through diag).
                match &row.send {
                    Ok(send) => tracing::debug!(
                        "ferroan-region: arrival message from {} to {}: delivery {:?}, result {:?}",
                        row.message.from_agent_id,
                        row.message.to_agent_id,
                        send.delivery,
                        send.result,
                    ),
                    Err(error) => tracing::error!(
                        "ferroan-region: the arrival message from {} was refused by the transfer cap: {error:?}",
                        row.message.from_agent_id,
                    ),
                }
            }
        }
        ArrivalOutcome::Fetched(report)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::instant_message::Delivery;
    use ferroan_http::{build_xml_response, post_form};
    use ferroan_scene::Presence;
    use ferroan_services::offlineim::OfflineImHttp;
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// The visitor the stored messages are addressed to, as the store keys
    /// them: `PrincipalID` is the recipient.
    const VISITOR: u128 = 0x756;

    fn uuid(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn base(extra: &str) -> Config {
        Config::parse(&format!(
            "[Groups]\nEnabled=true\nServicesConnectorModule=Groups HG Service Connector\n{extra}"
        ))
        .expect("the ini")
    }

    #[test]
    fn the_connector_gate_reads_the_pins_keys() {
        assert!(
            HgArrival::from_config(&base(""))
                .expect("the config")
                .active()
        );
        for ini in [
            "[Groups]\nEnabled=false\nServicesConnectorModule=Groups HG Service Connector\n",
            "[Groups]\nEnabled=true\nServicesConnectorModule=Some Other Connector\n",
            "[Groups]\nEnabled=true\nServicesConnectorModule=Groups HG Service Connector\n[Modules]\nSetup_GroupsServiceHGConnectorModule=disabled\n",
            "[Network]\nbind_ip_address=127.0.0.1\n",
        ] {
            let config = Config::parse(ini).expect("the ini");
            assert!(
                !HgArrival::from_config(&config)
                    .expect("the config")
                    .active(),
                "{ini}"
            );
        }
    }

    #[test]
    fn a_malformed_groups_enabled_stops_startup() {
        let config = Config::parse(
            "[Groups]\nEnabled=perhaps\nServicesConnectorModule=Groups HG Service Connector\n",
        )
        .expect("the ini");
        assert!(matches!(
            HgArrival::from_config(&config),
            Err(RegionConfigError::Value { .. })
        ));
    }

    #[test]
    fn the_transfer_gate_and_key_follow_the_pins_initialise() {
        // No `[Messaging]` section: the module loads with the default key.
        let wiring = HgArrival::from_config(&base("")).expect("the config");
        assert_eq!(
            wiring.transfer.as_ref().expect("the handle").message_key,
            ""
        );
        // The section without the key loads with the default too.
        let wiring =
            HgArrival::from_config(&base("[Messaging]\nMaxOfflineIMs=25\n")).expect("the config");
        assert_eq!(
            wiring.transfer.as_ref().expect("the handle").message_key,
            ""
        );
        // The key set to the module's own name loads, with the message key.
        let wiring = HgArrival::from_config(&base(
            "[Messaging]\nMessageTransferModule=MessageTransferModule\nMessageKey=k\n",
        ))
        .expect("the config");
        assert_eq!(
            wiring.transfer.as_ref().expect("the handle").message_key,
            "k"
        );
        // Any other name turns the module off.
        let wiring = HgArrival::from_config(&base("[Messaging]\nMessageTransferModule=Other\n"))
            .expect("the config");
        assert!(wiring.transfer.is_none());
    }

    #[test]
    fn the_offline_gate_needs_the_module_name_and_a_url() {
        for extra in [
            "",
            "[Messaging]\nOfflineMessageModule=Other\n",
            "[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL=\n",
        ] {
            let wiring = HgArrival::from_config(&base(extra)).expect("the config");
            assert!(wiring.offline.is_none(), "{extra}");
        }
        let wiring = HgArrival::from_config(&base(
            "[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL=http://127.0.0.1:9\n",
        ))
        .expect("the config");
        assert_eq!(
            wiring.offline.as_ref().expect("the client").endpoint,
            "http://127.0.0.1:9/offlineim"
        );
    }

    /// A stub of the service's route, answering one canned reply body. It is
    /// routed on the path the real service routes, so a client whose endpoint
    /// drifts is answered 404 rather than the canned body on a path nothing
    /// serves.
    async fn stub(body: String) -> (SocketAddr, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let app = axum::Router::new().route(
                "/offlineim",
                axum::routing::post(move || {
                    let body = body.clone();
                    async move {
                        (
                            axum::http::StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "application/xml")],
                            body,
                        )
                    }
                }),
            );
            axum::serve(listener, app).await.unwrap()
        });
        (addr, task)
    }

    fn message_map(id: u128, text: &str) -> FieldMap {
        let mut message = FieldMap::new();
        message.insert("FromAgentID".to_string(), Field::Str(uuid(id).to_string()));
        message.insert("Message".to_string(), Field::Str(text.to_string()));
        message
    }

    fn reply(result: Field) -> String {
        let mut map = FieldMap::new();
        map.insert("RESULT".to_string(), result);
        build_xml_response(&map).expect("the document")
    }

    /// Twelve answered messages in the document's order. A reply that sorted
    /// the `im-N` keys lexicographically would answer `m10` and `m11` between
    /// `m1` and `m2`, so the order test catches it; twelve is the smallest
    /// count whose spellings diverge.
    #[tokio::test]
    async fn the_client_decodes_every_answered_message_in_order() {
        let mut list = FieldMap::new();
        for index in 0..12u128 {
            list.insert(
                format!("im-{index}"),
                Field::Map(message_map(0x100 + index, &format!("m{index}"))),
            );
        }
        let (addr, server) = stub(reply(Field::Map(list))).await;
        let client = OfflineImClient::new(&format!("http://{addr}"));
        let messages = client.get_messages(uuid(VISITOR)).await.expect("the get");
        assert_eq!(
            messages
                .iter()
                .map(|message| message.from_agent_id)
                .collect::<Vec<Uuid>>(),
            (0..12)
                .map(|index| uuid(0x100 + index))
                .collect::<Vec<Uuid>>()
        );
        assert_eq!(
            messages
                .iter()
                .map(|message| message.message.as_str())
                .collect::<Vec<&str>>(),
            [
                "m0", "m1", "m2", "m3", "m4", "m5", "m6", "m7", "m8", "m9", "m10", "m11"
            ]
        );
        server.abort();
    }

    #[tokio::test]
    async fn the_client_reads_every_stored_field() {
        let mut message = FieldMap::new();
        message.insert("BinaryBucket".to_string(), Field::Str("AB CD".to_string()));
        message.insert("Dialog".to_string(), Field::Str("7".to_string()));
        message.insert(
            "FromAgentID".to_string(),
            Field::Str(uuid(0xA1).to_string()),
        );
        message.insert(
            "FromAgentName".to_string(),
            Field::Str("Sender Resident".to_string()),
        );
        message.insert("FromGroup".to_string(), Field::Str("True".to_string()));
        message.insert("SessionID".to_string(), Field::Str(uuid(0xB2).to_string()));
        message.insert("Message".to_string(), Field::Str("hello grid".to_string()));
        message.insert("Offline".to_string(), Field::Str("1".to_string()));
        message.insert("EstateID".to_string(), Field::Str("42".to_string()));
        message.insert(
            "Position".to_string(),
            Field::Str("<1.5, 2.5, 3.5>".to_string()),
        );
        message.insert("RegionID".to_string(), Field::Str(uuid(0xC3).to_string()));
        message.insert(
            "Timestamp".to_string(),
            Field::Str("1700000000".to_string()),
        );
        message.insert(
            "ToAgentID".to_string(),
            Field::Str(uuid(VISITOR).to_string()),
        );
        let mut list = FieldMap::new();
        list.insert("im-0".to_string(), Field::Map(message));
        let (addr, server) = stub(reply(Field::Map(list))).await;
        let client = OfflineImClient::new(&format!("http://{addr}"));
        let messages = client.get_messages(uuid(VISITOR)).await.expect("the get");
        assert_eq!(
            messages,
            vec![GridInstantMessage {
                from_agent_id: uuid(0xA1),
                from_agent_name: "Sender Resident".to_string(),
                to_agent_id: uuid(VISITOR),
                dialog: 7,
                from_group: true,
                message: "hello grid".to_string(),
                im_session_id: uuid(0xB2),
                offline: 1,
                position: [1.5, 2.5, 3.5],
                binary_bucket: vec![0xAB, 0xCD],
                parent_estate_id: 42,
                region_id: uuid(0xC3),
                timestamp: 1_700_000_000,
            }]
        );
        server.abort();
    }

    /// `RESULT` absent, `NULL`, `False` (either case), another string and a
    /// non-map value inside `RESULT` are each the pin's empty answer; a
    /// `RESULT` value that is not a map is skipped beside the maps. The
    /// client's neither-map-nor-string arm is wire-unreachable — the reply
    /// parser reads every non-string result as a map — so it stays a
    /// defensive branch and carries no stub case of its own.
    #[tokio::test]
    async fn the_pin_answers_for_null_false_and_missing_results() {
        for result in [
            Field::Str("NULL".to_string()),
            Field::Str("False".to_string()),
            Field::Str("false".to_string()),
            // `null` is neither `"NULL"` nor a map: the connector's `if` and
            // `else if` both pass it and it answers the empty list.
            Field::Str("null".to_string()),
            Field::Str("Success".to_string()),
        ] {
            let (addr, server) = stub(reply(result.clone())).await;
            let client = OfflineImClient::new(&format!("http://{addr}"));
            assert!(
                client
                    .get_messages(uuid(VISITOR))
                    .await
                    .expect("the get")
                    .is_empty(),
                "{result:?}"
            );
            server.abort();
        }
        // A missing `RESULT` key.
        let (addr, server) =
            stub(build_xml_response(&FieldMap::new()).expect("the document")).await;
        let client = OfflineImClient::new(&format!("http://{addr}"));
        assert!(
            client
                .get_messages(uuid(VISITOR))
                .await
                .expect("the get")
                .is_empty()
        );
        server.abort();
        // A value inside `RESULT` that is not a map is skipped.
        let mut list = FieldMap::new();
        list.insert("im-0".to_string(), Field::Map(message_map(1, "kept")));
        list.insert("im-1".to_string(), Field::Str("skipped".to_string()));
        let (addr, server) = stub(reply(Field::Map(list))).await;
        let client = OfflineImClient::new(&format!("http://{addr}"));
        let messages = client.get_messages(uuid(VISITOR)).await.expect("the get");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].message, "kept");
        server.abort();
    }

    /// 135's two tests do not share a rule, and no reply the pin's own service
    /// writes tells them apart: `NullResult`
    /// (`OfflineIMServiceRobustConnector.cs` 180-184) writes `NULL` exactly and
    /// `BoolResult` 196-216 writes C#'s `True` and `False`. So the compare is
    /// driven here over the spellings a service of anyone else's could answer,
    /// and each half has a case that goes red when the other half's rule is
    /// applied to it: `null` and `Null` are **saves**, because 135's first test
    /// is C#'s ordinal string equality, and `FALSE` is a **refusal**, because
    /// its second is not case-sensitive. The `GET` beside it cannot witness
    /// either half, because every string answers the empty list there and the
    /// compare only chooses a log line.
    #[tokio::test]
    async fn the_store_reads_null_ordinally_and_false_in_any_case() {
        for (result, saved) in [
            ("NULL", false),
            ("null", true),
            ("Null", true),
            ("false", false),
            ("False", false),
            ("FALSE", false),
            ("True", true),
            ("Success", true),
        ] {
            let (addr, server) = stub(reply(Field::Str(result.to_string()))).await;
            let client = OfflineImClient::new(&format!("http://{addr}"));
            let answer = client
                .store_message(&StoredMessage {
                    from_agent_id: uuid(0xA1),
                    to_agent_id: uuid(VISITOR),
                    ..StoredMessage::default()
                })
                .await
                .expect("the store");
            match (saved, answer) {
                (true, StoreReply::Saved) => {}
                (false, StoreReply::Refused(reason)) => {
                    // The reply holds no `REASON`, so 139's own words.
                    assert_eq!(reason, "Unknown error", "{result}");
                }
                (expected, answer) => panic!("{result} answered {answer:?}, saved={expected}"),
            }
            server.abort();
        }
    }

    #[tokio::test]
    async fn a_refused_uuid_fails_the_whole_fetch() {
        let mut message = message_map(1, "kept");
        message.insert(
            "FromAgentID".to_string(),
            Field::Str("not-a-uuid".to_string()),
        );
        let mut list = FieldMap::new();
        list.insert("im-0".to_string(), Field::Map(message));
        let (addr, server) = stub(reply(Field::Map(list))).await;
        let client = OfflineImClient::new(&format!("http://{addr}"));
        assert!(matches!(
            client.get_messages(uuid(VISITOR)).await,
            Err(ArrivalFetchError::Decode(ParseFailure::Guid))
        ));
        server.abort();
    }

    /// A failed service call is an error, not the empty list: the checked
    /// policy refuses the non-2xx status before the body is read, and the
    /// caller distinguishes a failure from an answered empty set. The stub is
    /// live rather than a closed port on purpose — a dropped listener's port
    /// can be re-bound by a concurrent test's stub under parallel runs, and
    /// then the call is answered instead of refused.
    #[tokio::test]
    async fn a_failed_service_call_is_an_error_not_an_empty_list() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let app = axum::Router::new().fallback(|| async {
                (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "no service")
            });
            axum::serve(listener, app).await.unwrap()
        });
        let client = OfflineImClient::new(&format!("http://{addr}"));
        assert!(matches!(
            client.get_messages(uuid(VISITOR)).await,
            Err(ArrivalFetchError::Http(_))
        ));
        server.abort();
    }

    struct World {
        database: PathBuf,
        addr: SocketAddr,
        server: Option<tokio::task::JoinHandle<()>>,
        client: OfflineImClient,
        /// The service's pool drain handle, kept outside the spawned task so
        /// the passing path closes every connection before the folder goes.
        closer: Option<ferroan_db::PoolCloser>,
        /// Ends the serve task's graceful shutdown; the task completes on it.
        shutdown: Option<tokio::sync::oneshot::Sender<()>>,
        /// Declared last, so the panic path's field drops remove the folder
        /// after everything else. `stop` takes it once the pool is drained.
        dir: Option<ferroan_testkit::TempDir>,
    }

    impl Drop for World {
        /// The panic path: cancel the task without a drain. The passing path
        /// goes through `stop`, which joins the task and closes the pool
        /// before the folder is removed and asserted gone.
        fn drop(&mut self) {
            if let Some(server) = &self.server {
                server.abort();
            }
        }
    }

    impl World {
        /// The passing path's teardown, the contract `ferroan-testkit` names:
        /// stop the service and join it, drain its pool with a real await,
        /// then remove the folder and fail when it is still there. On Windows
        /// an open handle makes removal a sharing violation, so the drain is
        /// what lets the guard remove the folder there.
        async fn stop(&mut self) {
            if let Some(shutdown) = self.shutdown.take() {
                let _ = shutdown.send(());
            }
            if let Some(server) = self.server.take() {
                let _ = server.await;
            }
            self.closer
                .take()
                .expect("stop drains the service's pool once")
                .close()
                .await;
            if let Some(dir) = self.dir.take() {
                dir.assert_removed();
            }
        }
    }

    /// The real Robust-side service on a temporary copy of the fixture
    /// schema, so the fetch, the decode and the delete-on-read are the ones
    /// `fixtures/offlineim/service.json` records.
    async fn world() -> World {
        let dir = ferroan_testkit::TempDir::new("ferroan-hg-arrival");
        let database = dir.path().join("IM_Store.db");
        std::fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/IM_Store.db"),
            &database,
        )
        .expect("the schema fixture");
        let service = Config::parse(&format!(
            "[DatabaseService]\nStorageProvider = OpenSim.Data.SQLite.dll\nConnectionString = Data Source={};Version=3\n",
            database.display()
        ))
        .expect("the service ini");
        let http = OfflineImHttp::open(&service).await.expect("the service");
        let closer = http.closer();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(listener, http.into_router())
                .with_graceful_shutdown(async move {
                    let _ = stopped.await;
                })
                .await
                .unwrap()
        });
        let client = OfflineImClient::new(&format!("http://{addr}"));
        World {
            database,
            addr,
            server: Some(server),
            client,
            closer: Some(closer),
            shutdown: Some(shutdown),
            dir: Some(dir),
        }
    }

    /// One stored message through the service's own `STORE` method.
    async fn seed(world: &World, to: Uuid, from: u128, message: &str) {
        let mut fields = FieldMap::new();
        fields.insert("METHOD".to_string(), Field::Str("STORE".to_string()));
        fields.insert("ToAgentID".to_string(), Field::Str(to.to_string()));
        fields.insert(
            "FromAgentID".to_string(),
            Field::Str(uuid(from).to_string()),
        );
        fields.insert(
            "FromAgentName".to_string(),
            Field::Str("Sender Resident".to_string()),
        );
        fields.insert("Message".to_string(), Field::Str(message.to_string()));
        let reply = post_form(&format!("http://{}/offlineim", world.addr), &fields)
            .await
            .expect("the store");
        assert_eq!(
            reply.get("RESULT"),
            Some(&Field::Str("True".to_string())),
            "the store answered {reply:?}"
        );
    }

    /// The rows the store holds for `principal`, read over a second
    /// connection so the read cannot consume them.
    async fn stored_rows(world: &World, principal: Uuid) -> i64 {
        let pool = ferroan_db::open_sqlite_file(&world.database, &["IM_Store"])
            .await
            .expect("the probe pool");
        let (count,) =
            sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM im_offline WHERE PrincipalID = ?")
                .bind(principal.to_string())
                .fetch_one(pool.sqlite().expect("the sqlite pool"))
                .await
                .expect("the count");
        pool.close().await;
        count
    }

    /// The region's wiring pointed at the world's service.
    fn wiring(world: &World) -> HgArrival {
        let config = Config::parse(&format!(
            "[Groups]\nEnabled=true\nServicesConnectorModule=Groups HG Service Connector\n[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL=http://{}\n",
            world.addr
        ))
        .expect("the ini");
        HgArrival::from_config(&config).expect("the config")
    }

    async fn seated_frame(agent: Uuid, child: bool) -> Arc<TerrainFrame> {
        let frame = Arc::new(TerrainFrame::start_without_map().expect("the frame"));
        let pose = Presence {
            position: [128.0, 128.0, 30.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .arrive(agent, pose, [0.0, 1.0, 0.0])
            .expect("the seat")
            .wait()
            .await
            .expect("the frame seated");
        if child {
            frame
                .make_child(agent)
                .expect("the demotion")
                .wait()
                .await
                .expect("the child flag");
        }
        frame
    }

    /// The row's close held back at its one destructive step, end to end
    /// through the real components: an open gate runs the wiring's gates,
    /// answers `ArrivalOutcome::FetchHeld` without fetching, and leaves the
    /// visitor's two rows where they are. The outcome is what names the branch:
    /// a hold-back, a closed gate and a failed fetch all leave the set in place,
    /// so the row count alone cannot tell them apart. The service this world
    /// runs is the one that deletes on a read (`OfflineIMService.cs` 116–117),
    /// and the last two assertions are the control that says so: asked directly,
    /// its `GET` answers both stored documents in order and leaves none behind.
    /// So the two rows that survived the firing survived because no `GET` ran,
    /// not because the store is inert, and a wiring that fetched would drain
    /// them and fail here.
    #[tokio::test]
    async fn an_open_gate_holds_the_fetch_back_and_leaves_the_stored_set() {
        let mut world = world().await;
        seed(&world, uuid(VISITOR), 0xF1, "first").await;
        seed(&world, uuid(VISITOR), 0xF2, "second").await;
        let frame = seated_frame(uuid(VISITOR), false).await;
        assert_eq!(
            wiring(&world)
                .on_movement_complete(
                    Some(frame.as_ref()),
                    uuid(VISITOR),
                    crate::hg_groups::VIA_HG_LOGIN,
                )
                .await,
            ArrivalOutcome::FetchHeld,
            "the open gate did not answer the hold-back"
        );
        assert_eq!(stored_rows(&world, uuid(VISITOR)).await, 2);
        let answered = world
            .client
            .get_messages(uuid(VISITOR))
            .await
            .expect("the get");
        assert_eq!(
            answered
                .iter()
                .map(|row| row.from_agent_id)
                .collect::<Vec<Uuid>>(),
            vec![uuid(0xF1), uuid(0xF2)]
        );
        assert_eq!(
            answered
                .iter()
                .map(|row| row.message.as_str())
                .collect::<Vec<&str>>(),
            ["first", "second"]
        );
        assert_eq!(stored_rows(&world, uuid(VISITOR)).await, 0);
        world.stop().await;
    }

    /// The composition the hold-back gates, driven through the wiring's own
    /// method against the real service: 175–178 end to end, which no production
    /// firing reaches while `FORWARD_DELIVERS` is false. This is the test that
    /// keeps that composition from being unreachable production code with no
    /// coverage — a reversed or dropped forward, a transfer module that does not
    /// carry the visitor's seat, or a fetch that stopped decoding the store's
    /// documents fails here — and it asserts the row's close: both stored
    /// documents forwarded in the list's order, each one reported delivered to
    /// the root the visitor is seated in, and the service's delete-on-read
    /// leaving no row behind.
    #[tokio::test]
    async fn the_wired_fetch_forwards_the_stored_set() {
        let mut world = world().await;
        seed(&world, uuid(VISITOR), 0xF1, "first").await;
        seed(&world, uuid(VISITOR), 0xF2, "second").await;
        let outcome = wiring(&world)
            .fetch_and_forward(uuid(VISITOR), false, crate::hg_groups::VIA_HG_LOGIN)
            .await;
        let ArrivalOutcome::Fetched(report) = outcome else {
            panic!("the composition did not forward: {outcome:?}");
        };
        assert!(report.fetched);
        assert_eq!(report.forwarded.len(), 2);
        assert_eq!(
            report
                .forwarded
                .iter()
                .map(|row| row.message.from_agent_id)
                .collect::<Vec<Uuid>>(),
            vec![uuid(0xF1), uuid(0xF2)]
        );
        assert_eq!(
            report
                .forwarded
                .iter()
                .map(|row| row.message.message.as_str())
                .collect::<Vec<&str>>(),
            ["first", "second"]
        );
        for row in &report.forwarded {
            let send = row.send.as_ref().expect("no cap refused a stored message");
            assert_eq!(send.result, Some(true));
            assert_eq!(send.delivery, Delivery::Root);
        }
        assert_eq!(stored_rows(&world, uuid(VISITOR)).await, 0);
        world.stop().await;
    }

    /// The same composition with the visitor demoted: the transfer module
    /// carries the seat's child flag and the forward answers `Delivery::Child`,
    /// the routing `fixtures/instant-message`'s `child-only` case records at the
    /// pin and which the hold-back keeps off the production path. The rows drain
    /// here too, so this is also the composition's delete on a child seat.
    #[tokio::test]
    async fn the_wired_fetch_forwards_to_a_child_seat() {
        let mut world = world().await;
        seed(&world, uuid(VISITOR), 0xF1, "first").await;
        let outcome = wiring(&world)
            .fetch_and_forward(uuid(VISITOR), true, crate::hg_groups::VIA_HG_LOGIN)
            .await;
        let ArrivalOutcome::Fetched(report) = outcome else {
            panic!("the composition did not forward: {outcome:?}");
        };
        assert_eq!(report.forwarded.len(), 1);
        assert_eq!(
            report.forwarded[0]
                .send
                .as_ref()
                .expect("the send")
                .delivery,
            Delivery::Child
        );
        assert_eq!(stored_rows(&world, uuid(VISITOR)).await, 0);
        world.stop().await;
    }

    /// A demoted seat holds the fetch back the same way: the hold-back is the
    /// forward's and not the seat's, and the frame's child flag is read on the
    /// way to it. The routing that flag decides is the transfer core's own
    /// (`Delivery::Child`, `instant_message.rs` 348–355), which
    /// `fixtures/instant-message`'s `child-only` case records at the pin; this
    /// path cannot reach it while `FORWARD_DELIVERS` is false, and
    /// `the_wired_fetch_forwards_to_a_child_seat` runs it through the method
    /// the gate calls.
    #[tokio::test]
    async fn a_child_seat_holds_the_fetch_back_too() {
        let mut world = world().await;
        seed(&world, uuid(VISITOR), 0xF1, "first").await;
        let frame = seated_frame(uuid(VISITOR), true).await;
        assert_eq!(
            wiring(&world)
                .on_movement_complete(
                    Some(frame.as_ref()),
                    uuid(VISITOR),
                    crate::hg_groups::VIA_HG_LOGIN,
                )
                .await,
            ArrivalOutcome::FetchHeld
        );
        assert_eq!(stored_rows(&world, uuid(VISITOR)).await, 1);
        world.stop().await;
    }

    /// Every closed gate — no frame, an unseated agent, a circuit word without
    /// the bit, the connector off, the transfer module off, the offline module
    /// unselected — stops where the pin's handler stops, forwards nothing and
    /// consumes nothing. The outcome is the part that proves the gate ran: a
    /// closed gate and the hold-back both leave the stored set in place, so the
    /// row count at the end is the same either way, and a wiring that stopped
    /// consulting the gates would answer `FetchHeld` for every configuration
    /// here and fail. The open gate's test is the other half — it answers
    /// `FetchHeld` where these answer a stop, so neither branch can stand in
    /// for the other.
    #[tokio::test]
    async fn a_closed_gate_never_fetches_and_never_consumes() {
        let mut world = world().await;
        seed(&world, uuid(VISITOR), 0xF1, "first").await;
        seed(&world, uuid(VISITOR), 0xF2, "second").await;
        let frame = seated_frame(uuid(VISITOR), false).await;
        let empty = Arc::new(TerrainFrame::start_without_map().expect("the frame"));
        // 167: no scene presence — no frame at all, and a frame without the
        // visitor's seat.
        assert_eq!(
            wiring(&world)
                .on_movement_complete(None, uuid(VISITOR), crate::hg_groups::VIA_HG_LOGIN)
                .await,
            ArrivalOutcome::NoSeat
        );
        assert_eq!(
            wiring(&world)
                .on_movement_complete(
                    Some(empty.as_ref()),
                    uuid(VISITOR),
                    crate::hg_groups::VIA_HG_LOGIN
                )
                .await,
            ArrivalOutcome::NoSeat
        );
        // 172: the word without the bit.
        assert_eq!(
            wiring(&world)
                .on_movement_complete(Some(frame.as_ref()), uuid(VISITOR), 1 << 7)
                .await,
            ArrivalOutcome::GateClosed
        );
        // The connector's load gate.
        let off =
            HgArrival::from_config(&Config::parse("[Groups]\nEnabled=false\n").expect("the ini"))
                .expect("the config");
        assert!(!off.active());
        assert_eq!(
            off.on_movement_complete(
                Some(frame.as_ref()),
                uuid(VISITOR),
                crate::hg_groups::VIA_HG_LOGIN
            )
            .await,
            ArrivalOutcome::ConnectorClosed
        );
        // 173: the transfer module off.
        let no_transfer = HgArrival::from_config(
            &Config::parse(&format!(
                "[Groups]\nEnabled=true\nServicesConnectorModule=Groups HG Service Connector\n[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL=http://{}\nMessageTransferModule=Other\n",
                world.addr
            ))
            .expect("the ini"),
        )
        .expect("the config");
        assert_eq!(
            no_transfer
                .on_movement_complete(
                    Some(frame.as_ref()),
                    uuid(VISITOR),
                    crate::hg_groups::VIA_HG_LOGIN
                )
                .await,
            ArrivalOutcome::GateClosed
        );
        // 173: the offline module unselected.
        let no_offline = HgArrival::from_config(&base("")).expect("the config");
        assert_eq!(
            no_offline
                .on_movement_complete(
                    Some(frame.as_ref()),
                    uuid(VISITOR),
                    crate::hg_groups::VIA_HG_LOGIN
                )
                .await,
            ArrivalOutcome::GateClosed
        );
        assert_eq!(stored_rows(&world, uuid(VISITOR)).await, 2);
        world.stop().await;
    }

    /// A repeat firing holds the fetch back the same way, so the visitor's set
    /// is still whole after two of them and nothing accumulates or drains
    /// between them. The pin's own repeated-firing semantics — the first
    /// `GetMessages` deletes and a later one is answered the empty list
    /// (`OfflineIMService.cs` 116–117, 104–105) — are the service's, read off
    /// the compiled pin's recording by
    /// `the_consumed_column_states_the_pins_observed_delete` in
    /// `tests/hg_arrival_fixtures.rs`; this path runs no fetch to test them
    /// against while the hold-back stands.
    #[tokio::test]
    async fn a_later_firing_leaves_the_stored_set_too() {
        let mut world = world().await;
        seed(&world, uuid(VISITOR), 0xF1, "first").await;
        seed(&world, uuid(VISITOR), 0xF2, "second").await;
        let frame = seated_frame(uuid(VISITOR), false).await;
        for firing in 1..=2 {
            assert_eq!(
                wiring(&world)
                    .on_movement_complete(
                        Some(frame.as_ref()),
                        uuid(VISITOR),
                        crate::hg_groups::VIA_HG_LOGIN,
                    )
                    .await,
                ArrivalOutcome::FetchHeld,
                "firing {firing}"
            );
        }
        assert_eq!(stored_rows(&world, uuid(VISITOR)).await, 2);
        world.stop().await;
    }
}
