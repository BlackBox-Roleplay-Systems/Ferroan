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
//   Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs
//     (GetRegionRange 425-474, GetRegionByUUID 219-249)
//   Source/OpenSim.Services.Interfaces/IGridService.cs
//     (GridRegion.ToKeyValuePairs 411-439, the dictionary constructor 326-409)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateConnector.cs
//     (SendToEstate 144-189, the region-row read behind
//     [`region_server_by_uuid`], Q725)
//   Source/OpenSim.Server.Base/ProtocolVersions.cs
//   Read with Source/OpenSim.Server.Handlers/Grid/GridServerPostHandler.cs
//     (GetRegionRange 414-461, which answers the range)
//   and Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Grid/RegionGridServiceConnector.cs
//   Source/OpenSim.Services.Connectors/Presence/PresenceServicesConnector.cs
//   Source/OpenSim.Services.Connectors/GridUser/GridUserServicesConnector.cs
//     (GetGridUserInfo 150-161)
//   Source/OpenSim.Framework/GridInfo.cs (OSHHTPHost URI normalization)
//   Source/OpenSim.Framework/WebUtil.cs (SynchronousRestFormsRequester)
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Presence/PresenceDetector.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/GridUser/ActivityDetector.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (VerifyUserPresence)
//   Source/OpenSim.Services.Interfaces/IGridUserService.cs (GridUserInfo,
//     the Home* fields at 39-41 and their read at 58-63)
//   Source/OpenSim.Region.Framework/Scenes/Scene.LoginArrivals.cs
//   Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs (GetUserAccount)
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
//   (account names and the GridUser UserID read at c401bceecd1684832ae8ba86a31b5ee01a4ded7b)
// The getaccount locality field follows Source/OpenSim.Services.Interfaces/IUserAccountService.cs
// at c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// The by-name lookup behind [`account_principal_by_name`] (Q689) follows the
// same connector's `GetUserAccount(scopeID, firstName, lastName)` at 89-102
// and `UserAccount.PrincipalID`'s `UUID.TryParse` in
// Source/OpenSim.Services.Interfaces/IUserAccountService.cs at 133-134, at
// Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// The search behind [`account_search`] (Q920) follows the same connector's
// `GetUserAccounts(UUID, string)` at 133-194 — the query over raw at 142, the
// transport catch at 160-163, the `"null"` result at 171-174 and the walk over
// the reply's values at 180-187 — with the `query` key it posts read at
// Source/OpenSim.Server.Handlers/UserAccounts/UserAccountServerPostHandler.cs
// 166 and the server's own zero-row answer at 179-182, at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// The grid range read and the dictionary constructor it mirrors follow
// OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// (Pin10, docs/REFERENCES.md). The home read behind [`GridHomeSource`] follows
// the same revision's
// Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
// (TeleportHome 1679-1757) and the zero-scope region lookup it makes.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Region registration, presence verification and logout through C# Robust.
//! Transport has a 30 second deadline and ferroan-http's bounded XML reader.
//! Registration is not retried: startup fails when it is refused or
//! unconfirmed. Serve-end Presence logout retries a transport failure up to
//! [`LOGOUT_ATTEMPTS`] times (Q269): the pinned side makes one best-effort
//! attempt and ignores the result, so one dropped POST would leave the
//! session row until the next login or a region restart.

mod neighbours;
pub use neighbours::{VisibleNeighbour, VisibleNeighbours};

use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::time::Duration;

use ferroan_client::{
    HomeFailedRead, HomeInfo, HomeOutcome, HomeSource, LandmarkRegionOutcome, LandmarkRegionSource,
    MapBlockRow, REGION_SIZE, TeleportNameOutcome, TeleportNameSource,
};
use ferroan_diag::{
    Action, GRID_NAME_SEARCH_ROWS, Hit, Kind, NEIGHBOUR_DNS, REGION_AVATAR_PICKER_ROWS,
    REGION_PRESENCE_LOGOUT, drop_bound, hit,
};
use ferroan_http::{Field, FieldMap};
use ferroan_scene::simulator_data::NeighbourRegion;
use uuid::Uuid;

/// A neighbour name is looked up for at most this long. `Dns.GetHostEntry` waits
/// without a timeout. `Util.getEndPoint` keeps a result for 300 seconds.
const NEIGHBOUR_DNS_WAIT: Duration = Duration::from_secs(2);

use crate::config::RegionConfig;
// The pin's number readers trim ASCII whitespace only, measured over seventeen
// code points and recorded with `crate::xmlrpc::trim_pin_whitespace` (Q568).
// `IGridService.cs` 331-352 reads these cells through the same `Convert`
// methods, and one cell it refuses empties the whole range.
use crate::xmlrpc::trim_pin_whitespace;

/// Bytes in one Robust service reply. Every form client in this crate reads its
/// reply through [`ferroan_http::post_form_with`] with this bound, so a service
/// that answers an unbounded document is refused with a readout
/// (`http.response-bytes`) rather than read. The pin's own buffer is 250 MiB
/// (`WebUtil.cs` 298, `MaxResponseContentBufferSize`), so this is a Ferroan
/// tightening; the authentication client (P5.76a2, Q694b) shares it rather than
/// carrying a second figure.
pub(crate) const MAX_SERVICE_REPLY: usize = 1024 * 1024;
/// Account level lookup during admission. A miss or a timeout is not a god.
const ACCOUNT_LEVEL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
/// One (26) avatar-picker search's call to the account service (Q920). The
/// pin's connector posts through `SynchronousRestFormsRequester.MakeRequest`
/// (`UserAccountServicesConnector.cs` 150-153 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), which carries no deadline of its
/// own and so waits on Robust's default; [`service_form`] keeps the same 30
/// seconds for every other connector in this crate and this door's leg is the
/// same call shape as [`get_account`]'s, so it keeps it too. Thirty seconds is
/// not [`ACCOUNT_LEVEL_TIMEOUT`]'s five and is not meant to be: admission gates
/// a login and a miss there is harmless, while a picker search the viewer is
/// waiting on answers from the region's own async engine, which runs one job at a
/// time (`LLClientView.cs` 555, `JobEngine.cs` 71 and 75-81). A tighter deadline
/// here would refuse the (26) sooner and a looser one would hold that engine
/// longer than the pin ever does.
const AVATAR_PICKER_TIMEOUT: Duration = Duration::from_secs(30);
/// Transport attempts one serve-end Presence logout may make (Q269). The
/// pinned C# detector attempts once and ignores the result
/// (`PresenceDetector.cs` 94); a dropped POST leaves the session row until
/// the next login or a region restart. Each attempt keeps the shared 30
/// second transport deadline and opens a fresh connection, so a stalled
/// socket does not carry over to the retry. A refused reply is not retried:
/// it is the service's verdict, and for `logout` the row is already absent.
const LOGOUT_ATTEMPTS: u64 = 3;
/// Pause between Presence logout attempts.
const LOGOUT_RETRY_DELAY: Duration = Duration::from_millis(250);

/// Rows the client reads from a grid name search reply. C#'s handler builds a
/// block for every row the grid service answers, and the cap the handler asks
/// for (20) is not a filter; Ferroan bounds the rows it reads at 256, above the
/// recorded 25-row over-cap case, so a grid service that answers more than the
/// cap does not make the region do unbounded work per viewer search. The bound
/// reports `grid.name-search-rows`.
const MAX_NAME_SEARCH_ROWS: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum GridError {
    #[error(transparent)]
    Http(#[from] ferroan_http::HttpError),
    #[error("grid service refused the request: {message}")]
    Rejected { message: String },
    #[error("grid service reply has no recognized Result")]
    InvalidReply,
    /// The local groups store could not be read. Callers paint group cells as non-member.
    #[error("groups store: {0}")]
    Store(String),
}

#[derive(Clone)]
pub struct PresenceClient {
    endpoint: String,
}

/// One row of a `getagents` reply, as `PresenceServicesConnector.GetAgents`
/// (`PresenceServicesConnector.cs` 302-363 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) builds it from each map value the
/// service answered.
///
/// `user_id` is the reply's text and is **not** checked here: the pin's
/// connector hands back a row whose `UserID` is absent as `null` and its
/// caller's `new UUID(pi.UserID)` (`PresenceModule.cs` 131) is what throws, so
/// the refusal belongs to the caller and not to the read. `region_id` is the
/// reply's `UUID.TryParse`, which leaves the zero uuid when the field is absent
/// or does not parse (`IPresenceService.cs` 41-47). Nothing on this row's path
/// reads `region_id`; it is here because the pin's struct carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresenceRow {
    pub user_id: String,
    pub region_id: Uuid,
}

impl PresenceClient {
    pub fn new(base_uri: &str) -> Self {
        Self {
            endpoint: format!("{base_uri}/presence"),
        }
    }

    /// Scene.VerifyUserPresence checks the returned UserID, not RegionID.
    /// Missing/malformed/failed replies must never authorize admission.
    pub async fn verify(&self, agent_id: Uuid, session_id: Uuid) -> Result<bool, GridError> {
        self.verify_within(agent_id, session_id, std::time::Duration::from_secs(30))
            .await
    }

    /// `timeout` is the caller's remaining CreateAgent budget. Zero does not
    /// mean "no deadline": reqwest treats that as unlimited.
    pub async fn verify_within(
        &self,
        agent_id: Uuid,
        session_id: Uuid,
        timeout: std::time::Duration,
    ) -> Result<bool, GridError> {
        if timeout.is_zero() {
            return Err(GridError::Rejected {
                message: "presence verify budget exhausted".into(),
            });
        }
        let reply = service_form_within(
            &self.endpoint,
            &presence_fields("getagent", session_id),
            timeout,
        )
        .await?;
        match reply.get("result") {
            Some(Field::Map(presence)) => Ok(
                matches!(presence.get("UserID"), Some(Field::Str(user)) if user == &agent_id.to_string()),
            ),
            Some(Field::Str(result)) if result == "null" => Ok(false),
            _ => Err(GridError::InvalidReply),
        }
    }

    /// Scene's PresenceDetector.OnConnectionClose logout (`PresenceDetector.cs`
    /// 89-95). The pinned connector makes one attempt and swallows the
    /// failure (`PresenceServicesConnector.cs` 124-161), and the detector
    /// ignores the bool; Ferroan retries a transport failure on a fresh
    /// connection up to [`LOGOUT_ATTEMPTS`] times and reports the exhausted
    /// bound under `region.presence-logout` (Q269). A refused reply is the
    /// service's verdict — for `logout` the row is already absent
    /// (`PresenceServerPostHandler.cs` 129-143) — and is returned as-is.
    pub async fn logout(&self, session_id: Uuid) -> Result<(), GridError> {
        let fields = presence_fields("logout", session_id);
        let mut attempt = 0;
        loop {
            attempt += 1;
            let posted = service_form(&self.endpoint, &fields)
                .await
                .and_then(|reply| service_result(&reply));
            match posted {
                Ok(()) => return Ok(()),
                Err(error @ GridError::Http(_)) if attempt < LOGOUT_ATTEMPTS => {
                    tracing::warn!(
                        "ferroan-region: presence logout transport failure on attempt {attempt} of {LOGOUT_ATTEMPTS}: {error}; retrying on a fresh connection"
                    );
                    tokio::time::sleep(LOGOUT_RETRY_DELAY).await;
                }
                Err(error) => {
                    if matches!(error, GridError::Http(_)) {
                        ferroan_diag::refuse(
                            REGION_PRESENCE_LOGOUT,
                            Kind::Hard,
                            LOGOUT_ATTEMPTS,
                            attempt,
                            "presence",
                        );
                    }
                    return Err(error);
                }
            }
        }
    }

    /// PresenceDetector.AddRegion and RemoveRegion. The connector sends no SessionID.
    pub async fn logout_region(&self, region_id: Uuid) -> Result<(), GridError> {
        let mut fields = service_fields("logoutregion");
        fields.insert("RegionID".into(), Field::Str(region_id.to_string()));
        service_result(&service_form(&self.endpoint, &fields).await?)
    }

    pub async fn report_agent(&self, session_id: Uuid, region_id: Uuid) -> Result<(), GridError> {
        let mut fields = presence_fields("report", session_id);
        fields.insert("RegionID".into(), Field::Str(region_id.to_string()));
        service_result(&service_form(&self.endpoint, &fields).await?)
    }

    /// `PresenceServicesConnector.GetAgents` (`PresenceServicesConnector.cs`
    /// 302-363 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`): one POST of
    /// `METHOD=getagents` with every requested id as a `uuid[]` term —
    /// `ServerUtils.BuildQueryString` (`ServerUtils.cs` 355-376) writes a
    /// `List<string>` that way, key order and all — and no `SessionID`, which the
    /// pin's `sendData` does not carry either.
    ///
    /// The terms are the caller's text and not a uuid re-spelled. The connector
    /// puts `userIDs` into `sendData["uuids"]` untouched (310) and never parses
    /// one, so `PresenceModule`'s caller's own text is what reaches the service —
    /// including a parameter that is not a uuid, which the caller then throws on
    /// (`PresenceModule.cs` 137) after the call has gone out.
    ///
    /// The answer keeps the connector's two shapes, because they are not the same
    /// thing to the viewer. `None` is `return null` (322-326): a reply that
    /// arrived and was empty. The caller's first `foreach` (129) throws on that,
    /// `HandleGenericMessage`'s catch (`LLClientView.cs` 9008-9012) swallows it
    /// and nothing goes out.
    ///
    /// `Some(vec![])` is every *other* failure, and it is not nothing: the first
    /// loop adds no row, the second (135-140) puts **every requested parameter**
    /// in `offline`, and `SendAgentOffline` (3464-3478) goes out naming them all
    /// — provided every one of them reads as a uuid, since the first that does
    /// not throws out of the handler and sends nothing at all. A
    /// transport error and a non-2xx status both throw out of `MakeRequest`, whose
    /// own catch logs and rethrows (`WebUtil.cs` 1288-1292) into the connector's
    /// catch (328-331), and that leaves `reply` at `string.Empty`, which
    /// `ParseXmlResponse` answers with an empty dictionary — it returns `[]` on an
    /// empty body, on a body that will not parse and on one past its character
    /// cap, and never null (`ServerUtils.cs` 509-526). A `result` of `null` or
    /// `Failure` returns `new PresenceInfo[0]` (339-343). A value that is not a
    /// map is skipped with a debug line (349-356). So the empty body is the one
    /// failure of the four that answers null, and the only one that sends nothing.
    ///
    /// The rows are the reply's map values in document order (347-357), which is
    /// the order the pin's `foreach` over `replyData.Values` reads them.
    ///
    /// The row count needs no bound of its own: the reply body is already held
    /// to `MAX_SERVICE_REPLY`, one MiB, and a readout goes out with it. That body
    /// fixes the arithmetic. The shortest row that yields a uuid is an element of
    /// any name holding nothing but a `UserID` of thirty-six characters, sixty
    /// bytes, so under 17,500 of them fit one reply and each becomes one `Uuid`.
    /// A row that is a map and holds no `UserID` is a handful of bytes and yields
    /// the empty text above, which the caller refuses; a reply of nothing but
    /// those holds some fifteen times as many rows and a few megabytes of
    /// `PresenceRow`, which is the worst amplification here and is linear. The
    /// packets those uuids turn into are held to `MAX_DATAGRAM` by the circuit's
    /// own outbox, which refuses one past it with `udp.datagram`. Neither figure
    /// is a cap: the pin has no row cap either, and one here would silently drop
    /// notifications rather than report them.
    pub async fn get_agents(&self, users: &[String]) -> Option<Vec<PresenceRow>> {
        let mut fields = service_fields("getagents");
        fields.insert("uuids".into(), Field::List(users.to_vec()));
        let text = match service_form_text(&self.endpoint, &fields).await {
            Ok(text) => text,
            Err(error) => {
                // 328-331 catches it and 333-362 answers the empty array. The
                // query string is three constants and uuid text, so what failed
                // is the read and not the encoding.
                tracing::warn!("ferroan-region: presence getagents call failed: {error}");
                return Some(Vec::new());
            }
        };
        if text.is_empty() {
            // 322-326: the reply arrived and held nothing.
            return None;
        }
        // A body that will not parse is `ParseXmlResponse`'s empty dictionary
        // (`ServerUtils.cs` 509-526), so the refused parse is the empty array
        // and not a failure. Ferroan's own parser answers an empty map for a
        // malformed document and a `Limit` for one past its depth.
        let Ok(reply) = ferroan_http::parse_xml_response(&text) else {
            tracing::warn!("ferroan-region: presence getagents reply did not parse");
            return Some(Vec::new());
        };
        if let Some(Field::Str(result)) = reply.get("result")
            && (result == "null" || result == "Failure")
        {
            return Some(Vec::new());
        }
        let mut rows = Vec::new();
        for value in reply.values() {
            let Field::Map(info) = value else { continue };
            // `PresenceInfo`'s constructor (`IPresenceService.cs` 41-47): a key
            // that is absent leaves the field at its default, so a row with no
            // `UserID` reads as the empty string here and as `null` there, and
            // both fail the caller's uuid conversion.
            let user_id = match info.get("UserID") {
                Some(Field::Str(text)) => text.clone(),
                _ => String::new(),
            };
            let region_id = match info.get("RegionID") {
                Some(Field::Str(text)) => Uuid::parse_str(text).unwrap_or(Uuid::nil()),
                _ => Uuid::nil(),
            };
            rows.push(PresenceRow { user_id, region_id });
        }
        Some(rows)
    }
}

#[derive(Clone)]
pub struct GridUserClient {
    endpoint: String,
}

pub struct GridUserLocation {
    pub online: bool,
    pub region_id: Uuid,
    pub position: [f32; 3],
    pub look_at: [f32; 3],
}

/// `GridUserInfo`'s three home fields (IGridUserService.cs 39-41): the stored
/// home region and the position and look-at
/// `EntityTransferModule.TeleportHome` passes to `Teleport` (1753-1754).
/// The zero uuid is "no home set" — the pin tests `HomeRegionID.IsZero()`
/// (1732) — and a zero vector is a cell the pin's `TryParse` refused, not a
/// home at the grid's origin.
pub struct GridUserHome {
    pub region_id: Uuid,
    pub position: [f32; 3],
    pub look_at: [f32; 3],
}

impl GridUserClient {
    pub fn new(base_uri: &str) -> Self {
        Self {
            // GridUserServicesConnector uses OSHHTPHost.URI, unlike Presence's
            // raw configured URI. Configuration rejects nonroot URL paths.
            endpoint: format!("{}/griduser", base_uri.trim_end_matches('/')),
        }
    }

    pub async fn logged_out_region(&self, region_id: Uuid) -> Result<(), GridError> {
        let mut fields =
            position_fields("loggedoutregion", Uuid::nil(), region_id, [0.; 3], [0.; 3])?;
        fields.insert("UserID".into(), Field::Str(String::new()));
        service_result(&service_form(&self.endpoint, &fields).await?)
    }

    /// `GetGridUserInfo`'s `UserID`: a plain id for a resident, a universal
    /// identifier for a visitor. `None` when GridUser has no row.
    pub async fn user_id(&self, agent_id: Uuid) -> Result<Option<String>, GridError> {
        let mut fields = service_fields("getgriduserinfo");
        fields.insert("UserID".into(), Field::Str(agent_id.to_string()));
        let reply = service_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(info)) = reply.get("result") else {
            return Ok(None);
        };
        Ok(match info.get("UserID") {
            Some(Field::Str(value)) => Some(value.clone()),
            _ => None,
        })
    }

    /// `GridUserInfo.Login`, the cell `XmlRpcUserExistsMethod` reads to answer
    /// `lastlogin` (RemoteAdminPlugin.cs 1291-1297 at Pin10 `7dbaf74dd6`).
    /// `None` when GridUser holds no row — the connector's null `GridUserInfo`
    /// (GridUserServicesConnector.cs 220-229), which the method answers with
    /// `lastlogin` 0 and `success` true (1294-1297) — and `Some(0)` for a row
    /// whose `Login` cell is absent or is not one of the two spellings D37
    /// names. Both read as the epoch, which is what the pinned runtime answers
    /// for a user who has never logged in: `GridUserService.ToInfo` leaves
    /// `Login` at `Util.UnixEpoch` when its `Int32.TryParse` of the stored cell
    /// fails (GridUserService.cs 200-203), and `Util.ToUnixTime` of the epoch is
    /// 0 (Util.cs 1157-1161).
    pub async fn login(&self, agent_id: Uuid) -> Result<Option<i32>, GridError> {
        let mut fields = service_fields("getgriduserinfo");
        fields.insert("UserID".into(), Field::Str(agent_id.to_string()));
        let reply = service_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(info)) = reply.get("result") else {
            return Ok(None);
        };
        let Some(Field::Str(cell)) = info.get("Login") else {
            return Ok(Some(0));
        };
        Ok(Some(
            ferroan_services::griduser::parse_general_date(cell).unwrap_or(0),
        ))
    }

    pub async fn location(&self, agent_id: Uuid) -> Result<Option<GridUserLocation>, GridError> {
        let mut fields = service_fields("getgriduserinfo");
        fields.insert("UserID".into(), Field::Str(agent_id.to_string()));
        let reply = service_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(info)) = reply.get("result") else {
            return Ok(None);
        };
        let text = |key: &str| match info.get(key) {
            Some(Field::Str(value)) => value.as_str(),
            _ => "",
        };
        Ok(Some(GridUserLocation {
            online: text("Online").eq_ignore_ascii_case("true"),
            region_id: text("LastRegionID").parse().unwrap_or(Uuid::nil()),
            position: parse_vector(text("LastPosition")).unwrap_or([0.; 3]),
            look_at: parse_vector(text("LastLookAt")).unwrap_or([0.; 3]),
        }))
    }

    /// `GetGridUserInfo`'s `Home*` fields, the read
    /// `EntityTransferModule.TeleportHome` makes (1722) with
    /// `GridUserServicesConnector.GetGridUserInfo` (150-161). The request
    /// is the one [`Self::location`] makes, and a reply with no `result`
    /// map is the connector's null, which the module answers "Your home
    /// region not found" (1728). A cell the pin's `TryParse` refuses
    /// (IGridUserService.cs 58-63) leaves the field at zero. The region
    /// cell reads through [`ferroan_scene::omv_uuid`], the acceptance of
    /// the `UUID.TryParse` the constructor calls on it (58-59): ASCII
    /// space padding reads with its id, and a tab, braced or `urn:uuid:`
    /// spelling stays at zero — the rule [`image`] reads the sibling
    /// texture cells through.
    pub async fn home(&self, agent_id: Uuid) -> Result<Option<GridUserHome>, GridError> {
        let mut fields = service_fields("getgriduserinfo");
        fields.insert("UserID".into(), Field::Str(agent_id.to_string()));
        let reply = service_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(info)) = reply.get("result") else {
            return Ok(None);
        };
        let text = |key: &str| match info.get(key) {
            Some(Field::Str(value)) => value.as_str(),
            _ => "",
        };
        Ok(Some(GridUserHome {
            region_id: ferroan_scene::omv_uuid(text("HomeRegionID")),
            position: parse_vector(text("HomePosition")).unwrap_or([0.; 3]),
            look_at: parse_vector(text("HomeLookAt")).unwrap_or([0.; 3]),
        }))
    }

    /// The C# connector does not transmit SessionID. Callers must serialize
    /// admission/cleanup and skip this call for a superseded generation.
    pub async fn logged_out(
        &self,
        agent_id: Uuid,
        region_id: Uuid,
        position: [f32; 3],
        look_at: [f32; 3],
    ) -> Result<(), GridError> {
        let fields = position_fields("loggedout", agent_id, region_id, position, look_at)?;
        service_result(&service_form(&self.endpoint, &fields).await?)
    }

    /// ActivityDetector passes UUID.Zero as session; the remote connector
    /// omits that parameter and writes the known local user's last location.
    pub async fn set_last_position(
        &self,
        agent_id: Uuid,
        region_id: Uuid,
        position: [f32; 3],
        look_at: [f32; 3],
    ) -> Result<(), GridError> {
        let fields = position_fields("setposition", agent_id, region_id, position, look_at)?;
        service_result(&service_form(&self.endpoint, &fields).await?)
    }

    /// `GridUserServicesConnector.SetHome` (`GridUserServicesConnector.cs`
    /// 128-137) posts `METHOD=sethome` and hands the rest to the connector's
    /// shared `Set` (165-170), which writes four fields and no other: `UserID`,
    /// `RegionID`, `Position` and `LookAt`. `HomeID` is the pin's parameter name
    /// in `IGridUserService.SetHome` (`IGridUserService.cs` 125) and
    /// `GridUserService.SetHome` (`GridUserService.cs` 309), on the service
    /// side; it is not a field of this form. `user_id` is the text
    /// `GetUserUUI` answered (`UserManagementModule.cs` 968-987, read at
    /// `LandManagementModule.cs` 2675) and not a parsed `Uuid` — a bare uuid for
    /// a resident of this grid, `uuid;home url;first last` for a visitor of
    /// another — which is the whole of the difference from
    /// [`Self::set_last_position`]; the two methods share every field name and
    /// its order. The pin's `Set` catches every failure and answers false, so an
    /// empty reply, a reply with no `result` and a refused call all reach the
    /// caller as [`GridError`]; the region's worker reads that as the write
    /// having failed, which is the alert the pin speaks.
    pub async fn set_home(
        &self,
        user_id: &str,
        region_id: Uuid,
        position: [f32; 3],
        look_at: [f32; 3],
    ) -> Result<(), GridError> {
        let fields = position_fields_with_user("sethome", user_id, region_id, position, look_at)?;
        service_result(&service_form(&self.endpoint, &fields).await?)
    }
}

fn parse_vector(text: &str) -> Option<[f32; 3]> {
    let text = text.trim().strip_prefix('<')?.strip_suffix('>')?;
    let mut parts = text.split(',');
    let mut values = [0.; 3];
    for value in &mut values {
        *value = parts.next()?.trim().parse::<f32>().ok()?;
        if !value.is_finite() {
            return None;
        }
    }
    parts.next().is_none().then_some(values)
}

/// Presence and GridUser connectors call
/// `SynchronousRestFormsRequester.MakeRequest`, which calls
/// `EnsureSuccessStatusCode`. A non-2xx body must not admit an agent or
/// confirm a logout. Grid register and deregister do not use this function.
pub(crate) async fn service_form(endpoint: &str, fields: &FieldMap) -> Result<FieldMap, GridError> {
    service_form_within(endpoint, fields, std::time::Duration::from_secs(30)).await
}

async fn service_form_within(
    endpoint: &str,
    fields: &FieldMap,
    timeout: std::time::Duration,
) -> Result<FieldMap, GridError> {
    Ok(ferroan_http::post_form_with(
        endpoint,
        fields,
        ferroan_http::FormOptions::checked(timeout, MAX_SERVICE_REPLY),
    )
    .await?)
}

/// [`service_form`] without the parse: the reply text, on the same deadline and
/// the same reply bound. A connector that reads the body's length before parsing
/// it needs the split — `PresenceServicesConnector.GetAgents` checks it at
/// 322-326, where an empty body is its `null` and never reaches
/// `ParseXmlResponse`, and `GroupsServiceRemoteConnector` does the same at
/// 720-721.
pub(crate) async fn service_form_text(
    endpoint: &str,
    fields: &FieldMap,
) -> Result<String, GridError> {
    Ok(ferroan_http::post_form_text(
        endpoint,
        fields,
        ferroan_http::FormOptions::checked(std::time::Duration::from_secs(30), MAX_SERVICE_REPLY),
    )
    .await?)
}

/// `UserAccountServicesConnector.GetUserAccount` posts `METHOD=getaccount` to
/// `{UserAccountServerURI}/accounts`. A missing service, a bad reply, or no
/// `UserLevel` is `None` (not a grid god). The reply body is not logged.
pub(crate) async fn account_user_level(
    uri: &str,
    scope: Uuid,
    agent: Uuid,
) -> Option<crate::staff::AccountLevel> {
    let result = match get_account(uri, scope, agent, ACCOUNT_LEVEL_TIMEOUT).await {
        Ok(Some(result)) => result,
        // A failed call is not a god, the same as a miss.
        Ok(None) | Err(_) => return None,
    };
    let level = match result.get("UserLevel") {
        Some(Field::Str(text)) => text.trim().parse().ok(),
        Some(Field::Int(value)) => Some(*value),
        _ => None,
    }?;
    // UserAccount defaults LocalToGrid to true; a present value uses Boolean.TryParse.
    let local_to_grid = reply_local_to_grid(&result);
    Some(crate::staff::AccountLevel {
        level,
        local_to_grid,
    })
}

/// `UserAccountServicesConnector.GetUserAccount`: the account's first and
/// last name, as `Result<Option<..>, GridError>`. A failed call — a transport
/// error, a non-2xx status or a reply that is not valid utf-8 — is `Err`;
/// C#'s connector catches that, logs it and hands its caller a null account.
/// A missing service or a reply without a `result` map is `Ok(None)`, the C#
/// null account too, whose branch in the 386 handler answers
/// `Unknown`/`Unknown`.
pub async fn account_name(
    uri: &str,
    scope: Uuid,
    agent: Uuid,
) -> Result<Option<(String, String)>, GridError> {
    let Some(result) = get_account(uri, scope, agent, std::time::Duration::from_secs(30)).await?
    else {
        return Ok(None);
    };
    let text = |key: &str| match result.get(key) {
        Some(Field::Str(value)) => value.clone(),
        _ => String::new(),
    };
    Ok(Some((text("FirstName"), text("LastName"))))
}

/// `UserAccountServicesConnector.GetUserAccount(scopeID, agent)` read for the
/// cells Q485's data codes answer — the two names, `Created`, `UserTitle` and
/// `UserFlags` — as `Result<Option<AccountFacts>, GridError>`. The same call
/// and the same failure shape as [`account_name`]: a failed call is `Err`,
/// the C# connector's catch logs and hands its caller a null account; a
/// missing service or a reply without a `result` map is `Ok(None)`, the C#
/// null account too, whose branch in the four codes answers `""`, the epoch,
/// `""` and `"0"` (16801-16803, 4937-4942, 4945-4946 and 5031-5035 at Pin10).
/// The reply body is not logged.
///
/// Public for Q921: `UserProfileModule.GetUserAccountData`'s local leg (1864-1868)
/// is the same `IUserAccountService.GetUserAccount(Scene.RegionInfo.ScopeID,
/// userID)` call, and its cells are the four `ProcessRequest` (128-140) reads —
/// `UserFlags` for the (171)'s flags and for the membership byte's low half,
/// `Created` for the birth text, and `UserTitle` for the membership byte when it
/// has one.
pub async fn account_facts(
    uri: &str,
    scope: Uuid,
    agent: Uuid,
) -> Result<Option<ferroan_scene::name_requests::AccountFacts>, GridError> {
    let Some(result) = get_account(uri, scope, agent, std::time::Duration::from_secs(30)).await?
    else {
        return Ok(None);
    };
    Ok(Some(account_facts_cells(&result)))
}

/// The `result` map's cells, read the way the pin's `UserAccount` dictionary
/// constructor reads them (`IUserAccountService.cs` 126-153 at Pin10) with
/// Ferroan's discipline: a missing or unreadable cell answers the field's
/// zero — `""`, `""`, `0`, `None` and `0` — while the pin's `Convert.ToInt32`
/// throws on a malformed `UserFlags` or `Created` (139-140 and 152-153), and
/// the throw escapes the connector's own try — `SendAndGetReply`'s `new
/// UserAccount` sits outside it (`UserAccountServicesConnector.cs` 364-400) —
/// to the caller's catch: the agent-data body posts the empty answer
/// (16825-16829) and the user-key body the zero key (21036-21040).
/// `docs/found/Q485.md` records the divergence, reachable only from a server
/// that does not write the account service's own integers. The string cells
/// answer `.ToString()`, which the service's strings always survive, and a
/// missing key leaves the pin's field at its default — `null` on the two
/// names, which the name leg's concatenation renders as the empty word (16802)
/// exactly as this does, and `null` on `UserTitle`, which `AccountTypeOf`'s
/// `??` answers `""` exactly as the `None` here does.
fn account_facts_cells(result: &FieldMap) -> ferroan_scene::name_requests::AccountFacts {
    let text = |key: &str| match result.get(key) {
        Some(Field::Str(value)) => value.clone(),
        _ => String::new(),
    };
    let int = |key: &str| match result.get(key) {
        Some(Field::Str(value)) => value.trim().parse::<i32>().ok(),
        Some(Field::Int(value)) => Some(*value),
        _ => None,
    };
    let created = int("Created").unwrap_or_default();
    let flags = int("UserFlags").unwrap_or_default();
    let title = match result.get("UserTitle") {
        Some(Field::Str(value)) => Some(value.clone()),
        _ => None,
    };
    ferroan_scene::name_requests::AccountFacts {
        first: text("FirstName"),
        last: text("LastName"),
        created,
        title,
        flags,
    }
}

/// `UserAccountService.GetUserAccount` is not null. An empty service URI, the
/// zero id, a failed call or a missing account is false. The reply body is
/// not logged.
pub async fn user_exists(uri: &str, scope: Uuid, agent: Uuid) -> bool {
    matches!(
        get_account(uri, scope, agent, std::time::Duration::from_secs(30)).await,
        Ok(Some(_))
    )
}

/// `UserAccountServicesConnector.GetUserAccount(scopeID, firstName, lastName)`
/// (UserAccountServicesConnector.cs 89-102 at Pin10 `7dbaf74dd6`): the same
/// `getaccount` post with `FirstName` and `LastName` in place of `UserID`, and
/// the account's `PrincipalID` — which the create method stores as the estate
/// owner (RemoteAdminPlugin.cs 868). The reply's `PrincipalID` goes through
/// `UUID.TryParse` (IUserAccountService.cs 133-134): a missing or unreadable
/// value is the zero id, as a failed parse leaves it — [`principal_id`] reads
/// the cell the way the pin's own assembly answers, not the way
/// `Uuid::parse_str` does. An empty service URI is
/// a miss and so is a failed call, which the C# connector's catch answers with
/// a null account; the caller reads both as "not found". The reply body is not
/// logged.
pub async fn account_principal_by_name(
    uri: &str,
    scope: Uuid,
    first: &str,
    last: &str,
) -> Result<Option<Uuid>, GridError> {
    Ok(account_row_by_name(uri, scope, first, last)
        .await?
        .map(|row| row.principal))
}

/// What one `getaccount` reply carries that the configured connector's own cache
/// needs from it, over and above the principal ([`account_row_by_name`], Q694d).
///
/// `principal` is the `PrincipalID` cell through `UUID.TryParse`
/// (`IUserAccountService.cs` 133-134), which `RemoteAdminPlugin.cs` 1435 and the
/// reply's `avatar_uuid` carry. `local_to_grid` is the cell
/// `UserAccountCache.Cache` picks the entry's lifetime from — an hour when it is
/// true and two days when it is not (`UserAccountCache.cs` 37-39, 86-91) — and
/// the field defaults to true, so a reply that carries no such cell reads as a
/// local account exactly as the pin's `UserAccount` dictionary constructor (125)
/// leaves it, the field being initialised true at 93. `first` and `last` are the row's
/// own two name cells: `UserAccount.Name` spells them
/// (`IUserAccountService.cs` 102-105) and `Cache` lowercases the spelling into
/// the name cache's key (86, 91), which is why the key is the **reply's** name
/// and not the requested one.
pub struct AccountRow {
    /// The account's `PrincipalID`, through the pin's own parse acceptance.
    pub principal: Uuid,
    /// `UserAccount.LocalToGrid`, which decides the cache entry's lifetime.
    pub local_to_grid: bool,
    /// `UserAccount.FirstName`, as the reply carried it.
    pub first: String,
    /// `UserAccount.LastName`, as the reply carried it.
    pub last: String,
}

impl AccountRow {
    /// The name `UserAccountCache` keys on: `UserAccount.Name`
    /// (`IUserAccountService.cs` 102-105), the reply's two cells joined with a
    /// space and left unmapped: `Cache` maps the spelling into the key (86, 91)
    /// and `AccountNameCache` maps it with the invariant mapping, not
    /// `str::to_lowercase`, whose final-sigma rule merges two names the pin keeps
    /// apart. A row with no name cells spells the one space, a key nothing reads.
    pub fn name_key(&self) -> String {
        format!("{} {}", self.first, self.last)
    }
}

/// [`account_principal_by_name`] over the whole reply row, for the caller that
/// keys a cache on the row's own name and picks an entry's lifetime from its
/// `LocalToGrid` (`RemoteUserAccountServiceConnector.cs` 145-158 into
/// `UserAccountCache.Cache` 76-95). Same post, same timeout, same failure shape:
/// a failed call is `Err` and a missing service or a reply without a `result` map
/// is `Ok(None)`.
pub async fn account_row_by_name(
    uri: &str,
    scope: Uuid,
    first: &str,
    last: &str,
) -> Result<Option<AccountRow>, GridError> {
    let Some(result) =
        get_account_named(uri, scope, first, last, std::time::Duration::from_secs(30)).await?
    else {
        return Ok(None);
    };
    Ok(Some(AccountRow {
        principal: principal_id(&result),
        local_to_grid: reply_local_to_grid(&result),
        first: match result.get("FirstName") {
            Some(Field::Str(value)) => value.clone(),
            _ => String::new(),
        },
        last: match result.get("LastName") {
            Some(Field::Str(value)) => value.clone(),
            _ => String::new(),
        },
    }))
}

/// `UserAccount.LocalToGrid` out of a `getaccount` reply: the field is
/// `true` until the dictionary constructor's `Boolean.TryParse`
/// (`IUserAccountService.cs` 145-146) writes it, which runs only when the cell is
/// there, and a text that is not `True` or `False` leaves it the false the parse
/// writes. The one reading both this and [`account_user_level`] make for the
/// staff gate.
fn reply_local_to_grid(result: &FieldMap) -> bool {
    match result.get("LocalToGrid") {
        None => true,
        Some(Field::Bool(value)) => *value,
        Some(Field::Str(value)) => value.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// The reply's `PrincipalID` cell, read by the pin's `UUID.TryParse`
/// acceptance: the whole text exactly the dashed or compact spelling, in
/// either case, with ASCII space padding on either side
/// ([`ferroan_scene::omv_uuid`], the acceptance the groups module probed over
/// the pin's own OpenMetaverse assemblies — the run `docs/found/Q33e.md`
/// carries, and `omv_uuid_matches_the_probed_tryparse_spellings` pins for the
/// groups module). `Uuid::parse_str` answers a different set in both
/// directions: it reads a braced or `urn:uuid:` cell, which the pin refuses
/// to the zero id, and it refuses the space-padded spelling the pin takes. A
/// missing key or a non-string cell is the zero id, as the `UserAccount`
/// dictionary constructor leaves `PrincipalID` when its `TryParse` never runs.
fn principal_id(result: &FieldMap) -> Uuid {
    match result.get("PrincipalID") {
        Some(Field::Str(text)) => ferroan_scene::omv_uuid(text),
        _ => Uuid::nil(),
    }
}

/// The by-name half of [`get_account`]: the same endpoint, timeout and reply
/// shape, with the name fields the connector posts.
async fn get_account_named(
    uri: &str,
    scope: Uuid,
    first: &str,
    last: &str,
    timeout: Duration,
) -> Result<Option<FieldMap>, GridError> {
    if uri.is_empty() {
        return Ok(None);
    }
    let endpoint = format!("{}/accounts", uri.trim_end_matches('/'));
    let mut fields = service_fields("getaccount");
    fields.insert("ScopeID".into(), Field::Str(scope.to_string()));
    fields.insert("FirstName".into(), Field::Str(first.to_owned()));
    fields.insert("LastName".into(), Field::Str(last.to_owned()));
    let mut reply = service_form_within(&endpoint, &fields, timeout).await?;
    Ok(match reply.shift_remove("result") {
        Some(Field::Map(result)) => Some(result),
        _ => None,
    })
}

/// The `result` map of `METHOD=getaccount`, or `Err` when the call itself
/// failed: a transport error, a non-2xx status or an unreadable reply (a
/// size limit or bytes that are not utf-8). The C# connector's
/// `SendAndGetReply` catches those (`WebUtil.MakeRequest` throws, and
/// `ParseXmlResponse` never does), logs them and answers a null account. A
/// reply without a `result` map is a miss, `Ok(None)`; a malformed XML body
/// parses as an empty map, a miss too, as C#'s `[]` is. The reply body is not
/// logged.
async fn get_account(
    uri: &str,
    scope: Uuid,
    agent: Uuid,
    timeout: std::time::Duration,
) -> Result<Option<FieldMap>, GridError> {
    if uri.is_empty() || agent.is_nil() {
        return Ok(None);
    }
    let endpoint = format!("{}/accounts", uri.trim_end_matches('/'));
    let mut fields = service_fields("getaccount");
    fields.insert("ScopeID".into(), Field::Str(scope.to_string()));
    fields.insert("UserID".into(), Field::Str(agent.to_string()));
    let mut reply = service_form_within(&endpoint, &fields, timeout).await?;
    Ok(match reply.shift_remove("result") {
        Some(Field::Map(result)) => Some(result),
        _ => None,
    })
}

/// The search half of the account connector:
/// `UserAccountServicesConnector.GetUserAccounts(UUID, string)`
/// (`UserAccountServicesConnector.cs` 133-194 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), which Q920's (26) door needs
/// and neither [`get_account`] nor [`get_account_named`] covers — both post
/// `METHOD=getaccount` and answer one user, while this posts
/// `METHOD=getaccounts` and answers a list.
///
/// The query goes over **raw**, neither trimmed nor lower-cased (142), under the
/// lowercase key `query` the server's handler reads at
/// `UserAccountServerPostHandler.cs` 166. `GetUserData` hands it the packet's
/// text unchanged (`UserManagementModule.cs` 287), and the lower-cased form the
/// cache pass matches with (310) is the region's own and not the connector's.
///
/// The three answers a caller can tell apart are the connector's own and are
/// kept apart here. An empty or missing reply is its `null` (154-158) and
/// `GetUserData` skips its account loop on it (288), so that is an empty list
/// and not an error. `result` reading `"null"` (171-174) is the server's answer
/// for zero rows (`UserAccountServerPostHandler.cs` 179-182) and is also an
/// empty list. Anything else in the reply's values that is not a dictionary is
/// logged and skipped (180-187), `result` among them, so this walks the values
/// and keeps the maps rather than reading a keyed block. A transport failure is
/// `Err`, which the caller reads as the connector's own catch (160-163) and not
/// as a refusal: the pin logs it, falls through with an empty reply, parses
/// nothing and answers an empty list, so the cache pass still runs.
///
/// The rows are bounded **here**, at intake, and the caller's bound is
/// `max_rows` — the (26) door's own page size, which is the only one that knows
/// what it will answer with. `MAX_SERVICE_REPLY`, one MiB, bounds what can be
/// read and nothing more: `docs/limits/region.avatar-picker-rows.md` says of this
/// reply that a mebibyte of minimal account fields holds far more than 500 rows,
/// and collecting all of them would build that many `(Uuid, String, String)`
/// triples and a set of their ids per in-flight search — four per circuit under
/// `client.avatar-pickers` — to throw away all but the first few hundred. The
/// connector answers every row it is given and this port does not, so the cut is
/// reported under
/// `region.avatar-picker-rows` with `Action::Drop` and the rows the reply held as
/// its observed value; the assembled list's own cut in `avatar_picker.rs` keeps
/// `Action::Truncate`, and the two are told apart by the action and not by the
/// route, which is the same `"AvatarPickerRequest"` at both.
///
/// Bounding at intake moves no row the (26) answers with. The account pass runs
/// first and the assembled list is cut from its front, so whenever the reply
/// holds at least `max_rows` rows the answer is already the account pass's first
/// `max_rows`; the rows past the bound reach no viewer either way. What changes
/// is only what the region holds while it works, and the `found` set the cache
/// pass deduplicates against is bounded with the rest — which can let a cache row
/// whose id the reply carried past the bound be appended and then cut away, an
/// append the answer never shows.
pub async fn account_search(
    uri: &str,
    scope: Uuid,
    query: &str,
    max_rows: usize,
) -> Result<Vec<(Uuid, String, String)>, GridError> {
    // No account service, the same shape [`get_account`] and
    // [`get_account_named`] take: an empty endpoint is no service and answers
    // nothing rather than posting to a relative URL.
    if uri.is_empty() {
        return Ok(Vec::new());
    }
    let endpoint = format!("{}/accounts", uri.trim_end_matches('/'));
    let mut fields = service_fields("getaccounts");
    fields.insert("ScopeID".into(), Field::Str(scope.to_string()));
    fields.insert("query".into(), Field::Str(query.to_owned()));
    let reply = service_form_within(&endpoint, &fields, AVATAR_PICKER_TIMEOUT).await?;
    if matches!(reply.get("result"), Some(Field::Str(text)) if text == "null") {
        return Ok(Vec::new());
    }
    // Every dictionary in the reply is counted and only the first `max_rows` of
    // them are collected. The count is free — the walk visits every value
    // whatever the bound is — and it is what makes the readout say what the
    // reply held rather than the bound plus one, the shape
    // `regions_by_name`'s bound in this file and `region_info_write::cut_terrain_writes`
    // both avoid in opposite directions: one stops at bound-plus-one because it
    // refuses on the crossing row, and this one keeps going because the rows it
    // does not take are the ones a reader would want the number of.
    let mut rows = Vec::new();
    let mut wanted = 0u64;
    for value in reply.values() {
        let Field::Map(map) = value else {
            continue;
        };
        wanted += 1;
        if rows.len() >= max_rows {
            continue;
        }
        rows.push((
            principal_id(map),
            account_text(map, "FirstName"),
            account_text(map, "LastName"),
        ));
    }
    if wanted > max_rows as u64 {
        drop_bound(
            REGION_AVATAR_PICKER_ROWS,
            Kind::Hard,
            max_rows as u64,
            wanted,
            "AvatarPickerRequest",
        );
    }
    Ok(rows)
}

/// One text cell of an account row, `UserAccount`'s own read of the dictionary
/// the connector builds at `UserAccountServicesConnector.cs` 182. A key the
/// reply does not carry is an empty name and not a refusal: C#'s `null` string
/// reaches `Utils.StringToBytes` as an empty span (`UtilsConversions.cs`
/// 1978-1979) and the (28) writes a length byte of 0 over it, so an account the
/// grid's rows name only partly still goes out with the half it has.
fn account_text(map: &FieldMap, key: &str) -> String {
    match map.get(key) {
        Some(Field::Str(text)) => text.clone(),
        _ => String::new(),
    }
}

/// `UserAccountServicesConnector.StoreUserAccount`
/// (`UserAccountServicesConnector.cs` 311-337): posts `METHOD=setaccount`
/// carrying the account's `ToKeyValuePairs` (`IUserAccountService.cs`
/// 172-199) to `{uri}/accounts`. The connector skips a null cell with a debug
/// log (322-326), so `pairs` holds only the cells the account carries and the
/// two protocol-version fields come from [`service_fields`], in the order the
/// connector's dictionary holds them. The answer is the C#
/// `SendAndGetReply(sendData) != null` (333-336): true when the reply holds a
/// `result` map, false when the reply is empty, unreadable or holds no `result`
/// — the connector's catch answers each of those a null
/// (`UserAccountServicesConnector.cs` 364-400). A transport failure is `Err`,
/// which the create body reads as the same false. An empty `uri` is no service,
/// answered false as the connector's null account is.
pub async fn store_user_account(uri: &str, pairs: &FieldMap) -> Result<bool, GridError> {
    if uri.is_empty() {
        return Ok(false);
    }
    let mut fields = service_fields("setaccount");
    for (key, value) in pairs {
        fields.insert(key.clone(), value.clone());
    }
    let endpoint = format!("{}/accounts", uri.trim_end_matches('/'));
    let reply = service_form_within(&endpoint, &fields, std::time::Duration::from_secs(30)).await?;
    Ok(matches!(reply.get("result"), Some(Field::Map(_))))
}

pub(crate) fn service_fields(method: &str) -> FieldMap {
    FieldMap::from_iter([
        ("VERSIONMIN".into(), Field::Str("1".into())),
        ("VERSIONMAX".into(), Field::Str("1".into())),
        ("METHOD".into(), Field::Str(method.into())),
    ])
}

fn presence_fields(method: &str, session: Uuid) -> FieldMap {
    let mut fields = service_fields(method);
    fields.insert("SessionID".into(), Field::Str(session.to_string()));
    fields
}

fn position_fields(
    method: &str,
    agent: Uuid,
    region: Uuid,
    position: [f32; 3],
    look: [f32; 3],
) -> Result<FieldMap, GridError> {
    position_fields_with_user(method, &agent.to_string(), region, position, look)
}

/// The four fields the connector's shared `Set` writes
/// (`GridUserServicesConnector.cs` 165-170), under its names and in its order.
/// `user` is the text the connector was handed for `UserID`: a parsed uuid for
/// `loggedout` and `setposition`, the empty string for `loggedoutregion` (118-126)
/// and the universal-identifier text for `sethome`.
fn position_fields_with_user(
    method: &str,
    user: &str,
    region: Uuid,
    position: [f32; 3],
    look: [f32; 3],
) -> Result<FieldMap, GridError> {
    let vector = |value: [f32; 3]| {
        format!(
            "<{}, {}, {}>",
            ferroan_services::griduser::format_f32(value[0]),
            ferroan_services::griduser::format_f32(value[1]),
            ferroan_services::griduser::format_f32(value[2])
        )
    };
    let mut fields = service_fields(method);
    for (key, value) in [
        ("UserID", user.to_owned()),
        ("RegionID", region.to_string()),
        ("Position", vector(position)),
        ("LookAt", vector(look)),
    ] {
        fields.insert(key.into(), Field::Str(value));
    }
    Ok(fields)
}

fn service_result(reply: &FieldMap) -> Result<(), GridError> {
    match reply.get("result") {
        Some(Field::Str(result)) if result.eq_ignore_ascii_case("success") => Ok(()),
        Some(Field::Str(result)) if result.eq_ignore_ascii_case("failure") => {
            Err(GridError::Rejected {
                message: "presence/grid-user operation failed".into(),
            })
        }
        _ => Err(GridError::InvalidReply),
    }
}

/// One grid row a hop can address. The region secret is not stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatedRegion {
    pub region_id: Uuid,
    pub name: String,
    pub loc_x: u32,
    pub loc_y: u32,
    pub size_x: u32,
    pub size_y: u32,
    pub server_uri: String,
    pub endpoint: SocketAddr,
}

/// One grid row's server addressing, as `EstateConnector.SendToEstate`
/// reads it (Q725): the `host:port` pair the dedup set holds and the
/// `ServerURI` the estate POST goes to. [`RegionServer::dedup_url`] and
/// [`RegionServer::server_uri`] are the two strings the pin concatenates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionServer {
    /// `ExternalHostName` (IGridService.cs 360-368): the `serverIP` cell as
    /// written, or `127.0.0.1` when the cell is absent. An empty cell stays
    /// empty — the constructor tests presence, not emptiness.
    pub external_host: String,
    /// `HttpPort` (377-381): the `serverHttpPort` cell through
    /// `UInt32.TryParse`. Absent, malformed or negative is the zero the
    /// field starts at.
    pub http_port: u32,
    /// `ServerURI` through the getter (150-161) and the setter (162-178):
    /// the cell as written when it ends in `/`, the cell plus `/` otherwise,
    /// and the built `http://{host}` form when the cell is absent. An empty
    /// cell is `"/"`, not the built form — the setter has already appended
    /// its `/` by the time the getter tests the field. `SendToEstate` posts
    /// `ServerURI + "estate"` (EstateConnector.cs 203-205), so a `"/"` row
    /// is a relative URL the request refuses and `Call`'s catch answers
    /// false (216-219); the pin's observable answer either way is the
    /// discarded one at 185.
    pub server_uri: String,
}

impl RegionServer {
    /// The `ExternalHostName + ":" + HttpPort` pair `SendToEstate` holds in
    /// its `done` set (EstateConnector.cs 182-186), as the pin's plain
    /// string concatenation makes it: no brackets around an IPv6 cell, and
    /// the zero port included.
    pub fn dedup_url(&self) -> String {
        format!("{}:{}", self.external_host, self.http_port)
    }
}

#[derive(Clone)]
pub struct GridClient {
    endpoint: String,
}

impl GridClient {
    pub fn new(config: &RegionConfig) -> Self {
        // The reference appends to serviceURI, not its trimmed m_ServerURI.
        Self::from_base(&config.grid_server_uri)
    }

    pub fn from_base(grid_server_uri: &str) -> Self {
        Self {
            endpoint: format!("{grid_server_uri}/grid"),
        }
    }

    pub async fn register(&self, config: &RegionConfig) -> Result<(), GridError> {
        // GridServicesConnector.RegisterRegion calls MakePostRequest. At Pin5
        // that helper checks the HTTP status (TB10, #438) and the connector
        // returns an error string when the call fails.
        check_result(&grid_form(&self.endpoint, &registration_fields(config)).await?)
    }

    pub async fn deregister(&self, region_id: Uuid) -> Result<(), GridError> {
        // GridServicesConnector.DeregisterRegion calls MakePostRequest (TB10).
        // A failed status is false.
        check_result(&grid_form(&self.endpoint, &deregistration_fields(region_id)).await?)
    }

    /// `GetRegionByPosition`. A missing result map is an unknown region.
    /// A present value that cannot be read is an unknown region too.
    pub async fn region_by_position(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
    ) -> Result<Option<LocatedRegion>, GridError> {
        let mut fields = FieldMap::new();
        for (key, value) in [
            ("SCOPEID", scope.to_string()),
            ("X", x.to_string()),
            ("Y", y.to_string()),
            ("METHOD", "get_region_by_position".to_string()),
        ] {
            fields.insert(key.to_owned(), Field::Str(value));
        }
        let reply = grid_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(region)) = reply.get("result") else {
            return Ok(None);
        };
        let Some(mut located) = parse_located(region) else {
            return Ok(None);
        };
        let Some(host) = located_host(region) else {
            return Ok(None);
        };
        let port = located.endpoint.port();
        located.endpoint = endpoint_for(&host, port).await;
        Ok(Some(located))
    }

    /// `GetRegionByPosition` (GridServicesConnector.cs 257-290) read for the
    /// home region's id alone. `CreateUser` takes `home?.RegionID ?? UUID.Zero`
    /// (`RemoteAdminPlugin.cs` 2596) and nothing else of the region, so this
    /// posts the same form as [`Self::region_by_position`] and reads only the
    /// `result` map's `uuid` — the key the `GridRegion` kvp constructor takes
    /// RegionID from (`IGridService.cs` 328-329) — without resolving the
    /// region's endpoint, which the create flow never contacts. A reply with no
    /// `result` map, a `uuid` cell that is not a string and a `uuid` the
    /// constructor refuses are all the connector's null (285-289); the refusal
    /// is [`ferroan_services::groups::omv_uuid_ctor`]'s and not
    /// `Uuid::parse_str`'s, which reads a braced and a `urn:uuid:` cell the
    /// constructor throws on, as `parse_range_row` already refuses it; a
    /// `result` map with no `uuid` is a region whose RegionID the constructor
    /// leaves at `UUID.Zero` (`IGridService.cs` 258, 328), so that answers
    /// `Some(nil)` and the caller's home falls back rather than reading a miss.
    pub async fn region_id_by_position(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
    ) -> Result<Option<Uuid>, GridError> {
        let mut fields = FieldMap::new();
        for (key, value) in [
            ("SCOPEID", scope.to_string()),
            ("X", x.to_string()),
            ("Y", y.to_string()),
            ("METHOD", "get_region_by_position".to_string()),
        ] {
            fields.insert(key.to_owned(), Field::Str(value));
        }
        let reply = grid_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(region)) = reply.get("result") else {
            return Ok(None);
        };
        match region.get("uuid") {
            None => Ok(Some(Uuid::nil())),
            Some(Field::Str(text)) => Ok(ferroan_services::groups::omv_uuid_ctor(text).ok()),
            Some(_) => Ok(None),
        }
    }

    /// `GetDefaultRegions` (GridServicesConnector.cs 476-523): the ids of the
    /// grid's default regions for a scope, in the reply's order. The connector
    /// posts `SCOPEID` and `METHOD=get_default_regions`, then walks the reply's
    /// TOP-LEVEL values — not those under a `result` — each that is a map
    /// becoming a `GridRegion` whose RegionID is its `uuid`
    /// (`IGridService.cs` 328-329). An empty reply, a reply with no values and
    /// a transport failure are all the connector's empty list (509-522); a
    /// `uuid` the constructor refuses throws out of the walk and the catch
    /// answers the empty list too, the refusal being
    /// [`ferroan_services::groups::omv_uuid_ctor`]'s and not
    /// `Uuid::parse_str`'s, which reads a braced and a `urn:uuid:` cell the
    /// constructor throws on. A map with no `uuid` is a region left at
    /// `UUID.Zero` (`IGridService.cs` 258), so its id is `nil` and the caller's
    /// home falls back.
    pub async fn default_region_ids(&self, scope: Uuid) -> Result<Vec<Uuid>, GridError> {
        let mut fields = FieldMap::new();
        fields.insert("SCOPEID".to_owned(), Field::Str(scope.to_string()));
        fields.insert(
            "METHOD".to_owned(),
            Field::Str("get_default_regions".to_owned()),
        );
        let reply = grid_form(&self.endpoint, &fields).await?;
        let mut ids = Vec::new();
        for value in reply.values() {
            let Field::Map(region) = value else {
                continue;
            };
            match region.get("uuid") {
                None => ids.push(Uuid::nil()),
                Some(Field::Str(text)) => match ferroan_services::groups::omv_uuid_ctor(text) {
                    Ok(id) => ids.push(id),
                    // The constructor throws; the connector's catch answers [].
                    Err(()) => return Ok(Vec::new()),
                },
                Some(_) => return Ok(Vec::new()),
            }
        }
        Ok(ids)
    }

    /// `GetRegionByUUID` (GridServicesConnector.cs 219-249), the read
    /// `EntityTransferModule.TeleportHome` makes for the home region (1742).
    /// The pin passes `UUID.Zero` as the scope, and the grid store reads a
    /// zero scope as "any scope" (`MySQLRegionData.cs` 147-151 drops the
    /// filter), so the caller passes [`Uuid::nil`] as the pin does.
    ///
    /// The handle is not a reply field: `GridRegion.RegionHandle` is
    /// `Util.UIntsToLong(RegionLocX, RegionLocY)` (IGridService.cs 496-499),
    /// so the reply's `locX`/`locY` pack into it — `Convert.ToInt32` on the
    /// cell (331-336), the `(uint)` cast wrapping a negative one as it does
    /// there. A missing result map, an empty reply or a cell that throws is
    /// the connector's null (232-248), which TeleportHome answers "Home
    /// region not found" (1749). Only the handle is read: the rest of the
    /// map describes the home region's server, which the teleport's own hop
    /// resolves from the handle when the destination turns out to be far.
    pub async fn region_handle_by_uuid(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Result<Option<u64>, GridError> {
        let mut fields = FieldMap::new();
        for (key, value) in [
            ("SCOPEID", scope.to_string()),
            ("REGIONID", region_id.to_string()),
            ("METHOD", "get_region_by_uuid".to_string()),
        ] {
            fields.insert(key.to_owned(), Field::Str(value));
        }
        let reply = grid_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(region)) = reply.get("result") else {
            return Ok(None);
        };
        let (Some(x), Some(y)) = (taken_i32(region, "locX", 0), taken_i32(region, "locY", 0))
        else {
            return Ok(None);
        };
        Ok(Some((((x as u32) as u64) << 32) | ((y as u32) as u64)))
    }

    /// `GetRegionByUUID` read as the whole row: the read
    /// `EntityTransferModule.RequestTeleportLandmark` makes for a landmark's
    /// destination (`EntityTransferModule.cs` 1652 at Pin10 `7dbaf74dd6`,
    /// Q482e). The connector, and the three posted fields in their order —
    /// SCOPEID, REGIONID, `METHOD=get_region_by_uuid` — are
    /// [`Self::region_handle_by_uuid`]'s, the handler taking the scope and id
    /// out of the same request (`GridServerPostHandler.cs` 261-273). The reply
    /// is read through [`parse_located`], the reader
    /// [`Self::region_by_position`] uses, so the row carries the rectangle a
    /// landmark's own position is reduced against beside the handle
    /// `GridRegion.RegionHandle` derives from the same cells: `sizeX`/`sizeY`
    /// through the kvp constructor (IGridService.cs 337-345), the location
    /// into `UIntsToLong(RegionLocX, RegionLocY)` (496-499).
    ///
    /// The scope is a parameter because the grid store reads it. The landmark
    /// call passes `UUID.Zero` (1652), which `MySQLRegionData.cs` 147-151
    /// drops the scope filter for, and [`GridLandmarkSource`] passes it as
    /// such.
    ///
    /// A `result` that is not a map — the handler's `"null"` for a region the
    /// grid does not know (`GridServerPostHandler.cs` 279-282), an empty
    /// reply, a cell the kvp constructor throws on — is the connector's null
    /// (229-248), which the landmark leg answers with the pin's own
    /// `SendTeleportFailed("Landmark region not found")`
    /// (`EntityTransferModule.cs` 1656). A transport failure reaches the same
    /// null in the pin and therefore the same sentence, and is
    /// [`LandmarkRegionOutcome::Failed`] here instead: the circuit sends that
    /// same sentence and logs the read, the two told apart in the region's log
    /// and not on the wire. [`LandmarkRegionOutcome`] records which is which.
    ///
    /// A negative `locX`/`locY` is this reader's `None` too, and the pin
    /// teleports to that row: its constructor reads the cell with
    /// `Convert.ToInt32` (IGridService.cs 332-336), which keeps the sign, and
    /// `RegionHandle` casts it to `uint` (496-499), which wraps — the reading
    /// [`Self::region_handle_by_uuid`] takes through `taken_i32`. This leg
    /// needs the rectangle as well as the location, so it reads the whole row
    /// through [`parse_located`], whose `taken_u32` refuses a negative. The
    /// divergence is left standing because `taken_u32` is also
    /// [`Self::region_by_position`]'s and [`Self::region_by_name`]'s.
    ///
    /// The endpoint is resolved the way
    /// [`Self::region_by_position`] resolves it, so a named `serverIP` takes
    /// the same bounded wait `NEIGHBOUR_DNS_WAIT` puts on one; the landmark
    /// leg reads only the handle and the rectangle, but the row carries an
    /// endpoint and one that cannot be resolved is this reader's `None`.
    ///
    /// [`Self::region_handle_by_uuid`] is left exactly as it is: it reads the
    /// handle alone through `taken_i32`, and its own caller in `TeleportHome`
    /// (1742) and its own tests are untouched by this.
    pub async fn region_by_uuid(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Result<Option<LocatedRegion>, GridError> {
        let mut fields = FieldMap::new();
        for (key, value) in [
            ("SCOPEID", scope.to_string()),
            ("REGIONID", region_id.to_string()),
            ("METHOD", "get_region_by_uuid".to_string()),
        ] {
            fields.insert(key.to_owned(), Field::Str(value));
        }
        let reply = grid_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(region)) = reply.get("result") else {
            return Ok(None);
        };
        let Some(mut located) = parse_located(region) else {
            return Ok(None);
        };
        let Some(host) = located_host(region) else {
            return Ok(None);
        };
        let port = located.endpoint.port();
        located.endpoint = endpoint_for(&host, port).await;
        Ok(Some(located))
    }

    /// `GetRegionByUUID` (GridServicesConnector.cs 219-249) read for the
    /// server addressing `EstateConnector.SendToEstate` posts by (Q725):
    /// the `host:port` the dedup set holds and the `ServerURI` the estate
    /// POST goes to. The form is the handle read's — SCOPEID, REGIONID and
    /// `METHOD=get_region_by_uuid` — and so is the null: a missing result
    /// map, an empty reply or a cell the `GridRegion` constructor cannot
    /// read is `None` (the connector's catch, 232-248), which `SendToEstate`
    /// skips without posting (EstateConnector.cs 179-180). The scope is the
    /// base scene's `RegionInfo.ScopeID` (170-171), which the caller passes;
    /// unlike the home read, the pin passes the real scope here, not
    /// `UUID.Zero`.
    pub async fn region_server_by_uuid(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Result<Option<RegionServer>, GridError> {
        let mut fields = FieldMap::new();
        for (key, value) in [
            ("SCOPEID", scope.to_string()),
            ("REGIONID", region_id.to_string()),
            ("METHOD", "get_region_by_uuid".to_string()),
        ] {
            fields.insert(key.to_owned(), Field::Str(value));
        }
        let reply = grid_form(&self.endpoint, &fields).await?;
        let Some(Field::Map(region)) = reply.get("result") else {
            return Ok(None);
        };
        Ok(parse_region_server(region))
    }

    /// `GetRegionByName` (GridServicesConnector.cs 293-327): the region the
    /// grid knows under `name` within `scope`, or `None` — the grid's "no
    /// such region", which `llRequestSimulatorData` (Q460) answers with the
    /// pin's default reply. The connector posts SCOPEID, NAME and METHOD,
    /// parses the reply, and reads a `result` map through the `GridRegion`
    /// kvp constructor (IGridService.cs 326-408); an empty reply, a
    /// `result` that is not a map, a constructor throw and a transport
    /// failure all answer `None`, the way the connector's catch does.
    ///
    /// The body keeps `locX`/`locY` (the metres the wire carries and the
    /// POS answer casts to uint), the response's own `flags` word, `access`
    /// through `ConvertAccessLevelToMaturity` and `regionSecret`. The
    /// constructor also hard-reads `uuid`, `sizeX`, `sizeY`, `regionName`
    /// and `owner_uuid`, and a cell it cannot read fails the whole lookup
    /// there; those reads are ported too, with the range row's own
    /// acceptance ([`parse_range_row`]), so a reply a real grid would
    /// refuse answers `None` here the way the pin's catch answers it
    /// (docs/found/Q460.md).
    pub async fn region_by_name(
        &self,
        scope: Uuid,
        name: &str,
    ) -> Result<Option<NeighbourRegion>, GridError> {
        let mut fields = FieldMap::new();
        for (key, value) in [
            ("SCOPEID", scope.to_string()),
            ("NAME", name.to_string()),
            ("METHOD", "get_region_by_name".to_string()),
        ] {
            fields.insert(key.to_owned(), Field::Str(value));
        }
        let reply = grid_form(&self.endpoint, &fields).await?;
        // `replyData.TryGetValue("result", ...) && tmpo is Dictionary`:
        // a `result` that is not a map — the handler's "null" string for a
        // name the grid does not know, the refusal and the empty reply
        // alike — is no region (GridServerPostHandler.cs 323-340).
        let Some(Field::Map(region)) = reply.get("result") else {
            return Ok(None);
        };
        Ok(parse_neighbour(region))
    }

    /// `GetRegionRange` (GridServicesConnector.cs 425-474): every grid region
    /// whose cell falls in the rectangle, in the order the service listed them.
    ///
    /// The handler answers one `region<i>` map per region, or `result` = "null"
    /// for none (GridServerPostHandler.cs 444-457), so a value that is not a map
    /// is not a row. One row that cannot be read empties the whole answer: the
    /// connector's `try` wraps the loop and its catch answers `[]`
    /// (GridServicesConnector.cs 438-473), which is what the world map sees as
    /// an empty range.
    pub async fn region_range(
        &self,
        scope: Uuid,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    ) -> Result<Vec<MapBlockRow>, GridError> {
        let mut fields = FieldMap::new();
        for (key, value) in [
            ("SCOPEID", scope.to_string()),
            ("XMIN", min_x.to_string()),
            ("XMAX", max_x.to_string()),
            ("YMIN", min_y.to_string()),
            ("YMAX", max_y.to_string()),
            ("METHOD", "get_region_range".to_string()),
        ] {
            fields.insert(key.to_owned(), Field::Str(value));
        }
        let reply = grid_form(&self.endpoint, &fields).await?;
        let mut rows = Vec::new();
        for value in reply.values() {
            let Field::Map(map) = value else {
                continue;
            };
            let Some(row) = parse_range_row(map) else {
                // The connector's catch logs before it answers `[]`
                // (GridServicesConnector.cs 468-473, `m_log.LogDebug` naming the
                // grid URI and the exception), and the sibling `Err` arm in
                // `world_map.rs` 90-102 logs the transport case with
                // `tracing::warn!` and cites the same lines. A row that cannot
                // be read empties the whole range and the world map answers
                // every click with `NonExistent`, so the refusal has to be
                // visible or the map simply goes quiet.
                // The pin's level is debug; this warns, because a reply that
                // arrived and was refused is a different case from one that
                // never did, and because the sibling already set that level for
                // the grid's other refusal. No bound is reported here: the pin
                // counts nothing on this path and there is no cap to report
                // against, so this is a log line and not a `ferroan_diag` id.
                tracing::warn!(
                    scope = %scope,
                    min_x,
                    max_x,
                    min_y,
                    max_y,
                    rows_read = rows.len(),
                    "grid region range row refused: the range is empty"
                );
                return Ok(Vec::new());
            };
            rows.push(row);
        }
        Ok(rows)
    }

    /// `GetRegionsByName` (GridServicesConnector.cs 373-419): the grid's
    /// regions whose name matches the search, in the order the service listed
    /// them, at most `max` of them — the name search asks for 20
    /// (MapSearchModule.cs 122).
    ///
    /// The handler answers one `region<i>` map per region, or `result` =
    /// "null" for none (GridServerPostHandler.cs 371-412), so a value that is
    /// not a map is not a row. One row that cannot be read empties the whole
    /// answer: the connector's `try` wraps the loop and its catch answers
    /// `[]` (GridServicesConnector.cs 384, 412-417), which is what the name
    /// search sees as zero matches.
    pub async fn regions_by_name(
        &self,
        scope: Uuid,
        name: &str,
        max: usize,
    ) -> Result<Vec<MapBlockRow>, GridError> {
        let mut fields = FieldMap::new();
        for (key, value) in [
            ("SCOPEID", scope.to_string()),
            ("NAME", name.to_string()),
            ("MAX", max.to_string()),
            ("METHOD", "get_regions_by_name".to_string()),
        ] {
            fields.insert(key.to_owned(), Field::Str(value));
        }
        let reply = grid_form(&self.endpoint, &fields).await?;
        let mut rows = Vec::new();
        for value in reply.values() {
            let Field::Map(map) = value else {
                continue;
            };
            // Bound the rows read from the reply: C#'s handler builds a block for
            // every row the grid service answers, and the cap the handler asks for
            // (20) is not a filter. Ferroan bounds the rows it reads at 256, above
            // the recorded 25-row over-cap case, so a grid service that answers more
            // than the cap does not make the region do unbounded work per viewer
            // search. The bound reports `grid.name-search-rows`.
            if rows.len() >= MAX_NAME_SEARCH_ROWS {
                hit(&Hit {
                    id: GRID_NAME_SEARCH_ROWS,
                    kind: Kind::Hard,
                    configured: MAX_NAME_SEARCH_ROWS as u64,
                    observed: (MAX_NAME_SEARCH_ROWS + 1) as u64,
                    action: Action::Refuse,
                    route: "MapNameRequest",
                    agent_id: None,
                });
                break;
            }
            let Some(row) = parse_range_row(map) else {
                // The connector's catch logs before it answers `[]`
                // (GridServicesConnector.cs 412-417), and the sibling warn in
                // `world_map.rs` sets the level for the transport case. A row
                // that cannot be read empties the search, so the refusal has
                // to be visible or the search simply finds nothing.
                tracing::warn!(
                    scope = %scope,
                    name = %name,
                    max,
                    rows_read = rows.len(),
                    "grid name search row refused: the search is empty"
                );
                return Ok(Vec::new());
            };
            rows.push(row);
        }
        Ok(rows)
    }
}

/// The region's [`HomeSource`]: `GridUserServicesConnector.GetGridUserInfo`
/// for the `Home*` fields, then `GridServicesConnector.GetRegionByUUID` for
/// the home region's handle — the two reads `EntityTransferModule.TeleportHome`
/// makes (1722, 1742), in the pin's order, with the pin's three refusals
/// (1728, 1738, 1749). A transport failure is [`HomeOutcome::Failed`] naming
/// the read that failed: C#'s connector catches its own exception and answers
/// null, and that null is the stage's own refusal, so the circuit sends the
/// sentence the stage's null reaches. The failed read is logged at `warn`
/// naming the agent and the read, the way the lane simulator's region-by-name
/// catch below logs its own, so an outage leaves a server-log line beside the
/// sentence the viewer hears.
pub struct GridHomeSource {
    grid_user: GridUserClient,
    grid: GridClient,
}

impl GridHomeSource {
    pub fn new(config: &RegionConfig) -> Self {
        Self {
            grid_user: GridUserClient::new(&config.grid_user_server_uri),
            grid: GridClient::new(config),
        }
    }
}

impl HomeSource for GridHomeSource {
    fn home(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = HomeOutcome> + Send + '_>> {
        Box::pin(async move {
            let info = match self.grid_user.home(agent).await {
                Ok(Some(info)) => info,
                // `uinfo == null` (1723-1729).
                Ok(None) => return HomeOutcome::NoUser,
                Err(error) => {
                    // The connector's exception surfaces where the script
                    // engine logs it in C#, so name the agent and the read
                    // here too; the outcome names the read that failed, and
                    // the pin's own null for it is `uinfo == null` (1723).
                    tracing::warn!(agent = %agent, "grid user home read failed: {error}");
                    return HomeOutcome::Failed(HomeFailedRead::UserInfo);
                }
            };
            // `uinfo.HomeRegionID.IsZero()` (1732-1739): the pin's own
            // missing-object sentence, kept verbatim by the circuit.
            if info.region_id.is_nil() {
                return HomeOutcome::NoHomeSet;
            }
            let handle = match self
                .grid
                .region_handle_by_uuid(Uuid::nil(), info.region_id)
                .await
            {
                // `regionInfo == null` (1742-1750).
                Ok(Some(handle)) => handle,
                Ok(None) => return HomeOutcome::NoRegion,
                Err(error) => {
                    tracing::warn!(
                        agent = %agent,
                        region = %info.region_id,
                        "grid region-handle read failed: {error}"
                    );
                    // The same reading one read later: the pin's null for it is
                    // `regionInfo == null` (1743).
                    return HomeOutcome::Failed(HomeFailedRead::Region);
                }
            };
            HomeOutcome::Found(HomeInfo {
                handle,
                position: info.position,
                look_at: info.look_at,
            })
        })
    }
}

/// The region's [`TeleportNameSource`] (Q511): [`GridClient::region_by_name`], the
/// read `Scene.RequestTeleportLocation`'s name overload makes before it
/// reaches the module (`Scene.cs` 5402-5410 at Pin10 `7dbaf74dd6`, through
/// `GridServicesConnector.GetRegionByName` 293-327), with the handle
/// `GridRegion.RegionHandle` derives from the answer. Unlike
/// [`LaneSimulatorGrid`], which blocks the lane worker's thread on the region
/// runtime's handle, nothing blocks here: the circuit runs this future on its
/// own task and the seat carries the answer back, so the client's own transport
/// deadline is the only bound on it.
pub struct GridNameSource {
    grid: GridClient,
}

impl GridNameSource {
    pub fn new(config: &RegionConfig) -> Self {
        Self {
            grid: GridClient::new(config),
        }
    }
}

impl TeleportNameSource for GridNameSource {
    fn region_handle_by_name<'a>(
        &'a self,
        scope: Uuid,
        name: &'a str,
    ) -> Pin<Box<dyn Future<Output = TeleportNameOutcome> + Send + 'a>> {
        Box::pin(async move {
            let region = match self.grid.region_by_name(scope, name).await {
                Ok(region) => region,
                // The connector's exception (GridServicesConnector.cs
                // 320-323, which logs and answers null) reaches the pin's
                // fire-and-forget thread with no catch around
                // `RequestTeleportLocation`, so no `TeleportFailed` goes out
                // and the circuit drops the command the same way. The failure
                // is logged at `warn` naming the scope and the name, the way
                // the lane simulator's own catch and `GridHomeSource`'s do.
                Err(error) => {
                    tracing::warn!(
                        scope = %scope,
                        name,
                        "grid region-by-name read failed: {error}"
                    );
                    return TeleportNameOutcome::Failed;
                }
            };
            // `region is not null` (5408-5410): the handle the module
            // compares, packed from the reply's world location the way
            // `GridRegion.RegionHandle` derives it —
            // `Util.UIntsToLong(RegionLocX, RegionLocY)` (IGridService.cs
            // 496-499) — and the `(uint)` cast a negative wire cell wraps
            // through, the packing `region_handle_by_uuid` already reads.
            let Some(region) = region else {
                // `region is null` (5411-5417): the grid knows no region under
                // the name, which is the zero handle the caller refuses.
                return TeleportNameOutcome::NotFound;
            };
            let handle = (((region.loc_x as u32) as u64) << 32) | ((region.loc_y as u32) as u64);
            if handle == 0 {
                // The pin's own test is the zero handle, not the null region
                // (5411): a region the grid answers at world location (0, 0)
                // packs to zero and is refused the same way, so this mirrors
                // it rather than trusting the null test alone.
                return TeleportNameOutcome::NotFound;
            }
            TeleportNameOutcome::Found(handle)
        })
    }
}

/// The region's [`LandmarkRegionSource`] (Q482e):
/// [`GridClient::region_by_uuid`], the read
/// `EntityTransferModule.RequestTeleportLandmark` makes for a landmark's
/// destination (`EntityTransferModule.cs` 1652 at Pin10 `7dbaf74dd6`), with
/// the handle `GridRegion.RegionHandle` derives from the answer and the
/// rectangle the landmark's own position is reduced against (1660). Unlike
/// [`LaneSimulatorGrid`], nothing blocks here: the circuit runs this future on
/// its own task and the seat carries the answer back, so the client's own
/// transport deadline is the only bound on it.
pub struct GridLandmarkSource {
    grid: GridClient,
}

impl GridLandmarkSource {
    pub fn new(config: &RegionConfig) -> Self {
        Self {
            grid: GridClient::new(config),
        }
    }
}

impl LandmarkRegionSource for GridLandmarkSource {
    fn region_by_uuid(
        &self,
        region_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = LandmarkRegionOutcome> + Send + '_>> {
        Box::pin(async move {
            // The pin's own scope argument (1652): `UUID.Zero`, which the grid
            // store reads as "any scope" (`MySQLRegionData.cs` 147-151). The
            // trait carries no scope because the landmark call is this source's
            // only caller and it passes the null UUID.
            let region = match self.grid.region_by_uuid(Uuid::nil(), region_id).await {
                Ok(region) => region,
                // The connector catches its own transport failure and answers
                // null (`GridServicesConnector.cs` 229-248, the catch at 243
                // and the `return null` at 248), and the module reads a null as
                // the miss at 1653 and answers an outage with
                // `SendTeleportFailed("Landmark region not found")` (1656). This
                // source holds no socket, so it carries the outage as
                // [`LandmarkRegionOutcome::Failed`] and logs it at `warn`
                // naming the region and the read; the circuit's arm sends the
                // miss's own sentence, as the pin does, and the two stay told
                // apart in this log and not on the wire.
                Err(error) => {
                    tracing::warn!(
                        region_id = %region_id,
                        "grid landmark region read failed: {error}"
                    );
                    return LandmarkRegionOutcome::Failed;
                }
            };
            let Some(region) = region else {
                // `info == null` (1653-1658): the grid knows no region under
                // the landmark's id.
                return LandmarkRegionOutcome::NotFound;
            };
            // `GridRegion.RegionHandle` is
            // `Util.UIntsToLong(RegionLocX, RegionLocY)`
            // (`IGridService.cs` 496-499), the packing
            // [`GridClient::region_handle_by_uuid`] reads. The landmark's own
            // handle came from the viewer's asset and not from this row, so the
            // two agree only while the region still sits where the landmark
            // recorded it — which is what `CompareRegionHandles` at 1660 tests,
            // and the circuit reduces from. That call reaches the
            // seven-argument overload (`Util.cs` 484-496), whose `int`
            // `regionX`/`regionY` make its difference signed and not the
            // `RegionInfo` overload's wrapping one.
            //
            // The cells reach this line as `u32`, so a negative `locX` never
            // does: [`GridClient::region_by_uuid`] reads the row through
            // `parse_located`, whose `taken_u32` refuses one and answers the
            // miss, while the pin's constructor keeps the sign and its
            // `(uint)` cast wraps. [`GridNameSource`] carries the same
            // reading through the same shared reader.
            //
            // A zero handle is not refused here, unlike [`GridNameSource`]'s.
            // The pin's name overload tests `regionHandle == 0` and sends its
            // own sentence (`Scene.cs` 5412-5417); the landmark leg reaches the
            // *handle* overload (1662, 1666 into 5430-5451), which tests no
            // handle at all and hands it to `EntityTransferModule.Teleport`
            // (612). A region the grid answers at world location (0, 0) is
            // therefore a destination here, and [`GridHomeSource`] — the other
            // source that goes straight to `teleport_to` — reads its handle the
            // same way.
            let handle = ((region.loc_x as u64) << 32) | (region.loc_y as u64);
            LandmarkRegionOutcome::Found {
                handle,
                world_x: region.loc_x,
                world_y: region.loc_y,
                size_x: region.size_x as f32,
                size_y: region.size_y as f32,
            }
        })
    }
}

/// The production neighbour grid (Q460): [`GridClient::region_by_name`]
/// driven to completion on the lane worker, where the pin's service thread
/// runs its lookup (LSLSystemAPI.cs 16875). The client is async and the
/// lane body is not, and the worker is a plain thread with no runtime of
/// its own, so the call blocks on the region's runtime handle — inside the
/// lane's 35 s deadline, with the client's own 30 s transport deadline
/// answering first. A transport failure is the connector's catch
/// (GridServicesConnector.cs 320-323, which logs and answers null): the
/// lookup fails here as `None`, the body answers the pin's default reply,
/// and the log line names the scope and the name the way the catch does.
#[derive(Clone)]
pub struct LaneSimulatorGrid {
    client: GridClient,
    runtime: tokio::runtime::Handle,
}

impl LaneSimulatorGrid {
    /// The grid client and the runtime whose handle the worker blocks on.
    pub fn new(client: GridClient, runtime: tokio::runtime::Handle) -> Self {
        Self { client, runtime }
    }
}

impl ferroan_scene::simulator_data::SimulatorGrid for LaneSimulatorGrid {
    fn region_by_name(&self, scope_id: Uuid, name: &str) -> Option<NeighbourRegion> {
        match self
            .runtime
            .block_on(self.client.region_by_name(scope_id, name))
        {
            Ok(region) => region,
            Err(error) => {
                tracing::warn!(
                    scope = %scope_id,
                    name,
                    "grid region-by-name lookup failed: {error}"
                );
                None
            }
        }
    }
}

/// The region's user-account reach for Q484b's two requests and `llName2Key`
/// (P4.G9.10b): the pin's `World.UserAccountService` for
/// `LSLSystemAPI.cs` 4916 and 5189-5190 at Pin10, over the same connector the
/// estate owner (`create_region.rs`) and the staff gate read.
///
/// Unlike [`LaneSimulatorGrid`] this does not block a thread: the region's
/// account worker (`account_drive.rs`) is a task on the region's runtime and
/// awaits the future the trait answers, so the client's own 30 s transport
/// deadline is the whole of the wait. A failed call is the pin's null account —
/// `UserAccountServicesConnector`'s catch logs and hands its caller null, and
/// the two requests then answer the owed silence at 4924-4925 and `llName2Key`
/// the zero key — so an `Err` here logs and answers `None` like a miss. The
/// reply body is not logged, as neither the pin's nor this file's other account
/// calls log it.
#[derive(Clone)]
pub struct LaneAccountNames {
    uri: String,
}

impl LaneAccountNames {
    /// The `[UserAccountService] UserAccountServerURI` the region read. An empty
    /// URI is not installed: a region with none has the pin's null service, and
    /// the frame's own `None` reach answers that without spending a request.
    pub fn new(uri: &str) -> Self {
        Self {
            uri: uri.to_owned(),
        }
    }
}

impl ferroan_scene::name_requests::AccountNames for LaneAccountNames {
    fn name_by_key(
        &self,
        scope: Uuid,
        agent: Uuid,
    ) -> ferroan_scene::name_requests::AccountFuture<'_, Option<(String, String)>> {
        let uri = self.uri.clone();
        Box::pin(async move {
            match account_name(&uri, scope, agent).await {
                Ok(name) => name,
                Err(error) => {
                    tracing::warn!(
                        scope = %scope,
                        agent = %agent,
                        "grid account lookup failed: {error}"
                    );
                    None
                }
            }
        })
    }

    fn key_by_name(
        &self,
        scope: Uuid,
        first: &str,
        last: &str,
    ) -> ferroan_scene::name_requests::AccountFuture<'_, Option<Uuid>> {
        let uri = self.uri.clone();
        let first = first.to_owned();
        let last = last.to_owned();
        Box::pin(async move {
            match account_principal_by_name(&uri, scope, &first, &last).await {
                Ok(key) => key,
                Err(error) => {
                    tracing::warn!(
                        scope = %scope,
                        first,
                        last,
                        "grid account-by-name lookup failed: {error}"
                    );
                    None
                }
            }
        })
    }

    fn facts_by_key(
        &self,
        scope: Uuid,
        agent: Uuid,
    ) -> ferroan_scene::name_requests::AccountFuture<
        '_,
        Option<ferroan_scene::name_requests::AccountFacts>,
    > {
        let uri = self.uri.clone();
        Box::pin(async move {
            match account_facts(&uri, scope, agent).await {
                Ok(facts) => facts,
                Err(error) => {
                    tracing::warn!(
                        scope = %scope,
                        agent = %agent,
                        "grid account facts lookup failed: {error}"
                    );
                    None
                }
            }
        })
    }
}

/// `new GridRegion(Dictionary)` (IGridService.cs 326-409), read for the fields
/// `MapBlockFromGridRegion` (WorldMapModule.cs 1110-1140) copies.
///
/// A key that is present but cannot be read is `None`, which empties the range
/// as the connector's catch does. A key that is absent takes the constructor's
/// own default. `uuid` is read and dropped: a block carries no region id.
/// The eight keys the constructor hard-reads and can throw on are `uuid`,
/// `locX`, `locY`, `sizeX`, `sizeY`, `access`, `flags` (357-358) and
/// `owner_uuid` (396-397); `flags` and `owner_uuid` are read and dropped like
/// `uuid`, because a block carries neither. What the constructor reads
/// leniently is not validated: `serverPort` and `serverHttpPort` go through
/// `TryParse` (370-383), the two textures through `UUID.TryParse` (388, 391),
/// and `serverIP`, `serverURI`, `regionSecret`, `Token` and
/// `viewerLocalAddress` are string values the reply's parser only ever yields
/// as strings, so none of them can throw here.
fn parse_range_row(map: &FieldMap) -> Option<MapBlockRow> {
    match map.get("uuid") {
        // `new UUID((string)kvp["uuid"])` (328-329): a malformed id throws.
        // The acceptance is the constructor's and not `Uuid::parse_str`'s: the
        // constructor reads a leading id out of a longer text and refuses a
        // braced or `urn:uuid:` cell outright, where `parse_str` reads both
        // (IGridService.cs 329; the probe behind `omv_uuid_ctor` records the
        // two apart over 78 spellings). A cell the pin throws on empties the
        // whole range through the connector's catch, so this refuses it too.
        None => {}
        Some(Field::Str(text)) => {
            ferroan_services::groups::omv_uuid_ctor(text).ok()?;
        }
        _ => return None,
    }
    let loc_x = taken_i32(map, "locX", 0)?;
    let loc_y = taken_i32(map, "locY", 0)?;
    let mut size_x = taken_i32(map, "sizeX", REGION_SIZE)?;
    // 342-345: the `else` branch assigns RegionSizeX, not RegionSizeY, so a row
    // with no sizeY overwrites a parsed sizeX with 256 and leaves RegionSizeY at
    // its zero default. The fixture's `sizeX-512-without-sizeY` row records it.
    let size_y = if map.contains_key("sizeY") {
        taken_i32(map, "sizeY", 0)?
    } else {
        size_x = REGION_SIZE;
        0
    };
    let name = match map.get("regionName") {
        None => String::new(),
        Some(Field::Str(text)) => text.clone(),
        _ => return None,
    };
    // `Convert.ToByte` (352): decimal, and a value outside 0..=255 is refused.
    let access = match map.get("access") {
        None => 0,
        Some(Field::Str(text)) => {
            u8::try_from(trim_pin_whitespace(text).parse::<i64>().ok()?).ok()?
        }
        _ => return None,
    };
    // `Convert.ToInt32` (357-358), behind the constructor's null test: a
    // malformed flags cell throws, and the connector's catch empties the
    // range, so the row is refused like the other throws. The block copy
    // never carries the flags, and the pin reads them anyway.
    match map.get("flags") {
        None => {}
        Some(Field::Str(text)) => {
            trim_pin_whitespace(text).parse::<i32>().ok()?;
        }
        _ => return None,
    }
    // `new UUID(kvp["owner_uuid"].ToString())` (396-397): the throw the
    // `uuid` key makes on the same malformed id, refused the same way, and by
    // the same constructor acceptance the braced and `urn:uuid:` spellings
    // refuse here as they do there.
    match map.get("owner_uuid") {
        None => {}
        Some(Field::Str(text)) => {
            ferroan_services::groups::omv_uuid_ctor(text).ok()?;
        }
        _ => return None,
    }
    Some(MapBlockRow {
        region_name: name,
        loc_x,
        loc_y,
        size_x,
        size_y,
        access,
        // `UUID.TryParse` (387-391) leaves the field at zero when it fails.
        terrain_image: image(map, "regionMapTexture"),
        parcel_image: image(map, "parcelMapTexture"),
    })
}

/// The same `GridRegion` kvp constructor (IGridService.cs 326-409), read for
/// the fields `llRequestSimulatorData` keeps (Q460): `locX`/`locY` (the
/// metres the POS answer casts to uint), the response's own `flags` word —
/// which Ferroan reads instead of the pin's second `GetRegionFlags` question
/// (LSLSystemAPI.cs 16880; docs/found/Q460.md records the one case the two
/// diverge in) — `access` through `Util.ConvertAccessLevelToMaturity`
/// (Util.cs 2689-2697: at most 13 is 0, at most 21 is 1, anything else 2),
/// and `regionSecret`.
///
/// The throw semantics are the range row's: the eight hard-read keys
/// (`uuid`, `locX`, `locY`, `sizeX`, `sizeY`, `access`, `flags`,
/// `owner_uuid`) refuse a cell the constructor cannot read, and `regionName`
/// takes the range row's own string test. `regionSecret` is kept, so its
/// `(string)` cast (393-394) is too: a value the reply's parser did not
/// yield as a string fails the lookup the way the cast's throw does. The
/// lenient reads stay unvalidated, as in [`parse_range_row`]: the ports
/// `TryParse` never throw, and `Token` and `viewerLocalAddress` are text the
/// body does not read.
fn parse_neighbour(map: &FieldMap) -> Option<NeighbourRegion> {
    match map.get("uuid") {
        // `new UUID((string)kvp["uuid"])` (327-329): the constructor's own
        // acceptance, as in the range row.
        None => {}
        Some(Field::Str(text)) => {
            ferroan_services::groups::omv_uuid_ctor(text).ok()?;
        }
        _ => return None,
    }
    // `Convert.ToInt32` (330-334): the metres, absent as the zero initial.
    let loc_x = taken_i32(map, "locX", 0)?;
    let loc_y = taken_i32(map, "locY", 0)?;
    // `Convert.ToInt32` (336-345): read and refused like the range row's;
    // the body keeps neither size.
    taken_i32(map, "sizeX", REGION_SIZE)?;
    taken_i32(map, "sizeY", REGION_SIZE)?;
    // The `(string)` cast (347-348): refused as a non-string, kept as text
    // the body does not read.
    match map.get("regionName") {
        None | Some(Field::Str(_)) => {}
        _ => return None,
    }
    // `Convert.ToByte` (350-354) then `ConvertAccessLevelToMaturity`: the
    // maturity the RATING answer reads, absent as the zero initial.
    let maturity = match map.get("access") {
        None => 0,
        Some(Field::Str(text)) => {
            let access = u8::try_from(trim_pin_whitespace(text).parse::<i64>().ok()?).ok()?;
            if access <= 13 {
                0
            } else if access <= 21 {
                1
            } else {
                2
            }
        }
        _ => return None,
    };
    // `Convert.ToInt32` (356-357), behind the constructor's null test: a
    // malformed word refuses the lookup like the range row's, and an absent
    // one is the zero the Hyperlink test reads as unset.
    let flags = match map.get("flags") {
        None => 0,
        Some(Field::Str(text)) => trim_pin_whitespace(text).parse::<i32>().ok()?,
        _ => return None,
    };
    // `new UUID(kvp["owner_uuid"].ToString())` (388-389): the throw the
    // `uuid` key makes on the same malformed id, refused the same way.
    match map.get("owner_uuid") {
        None => {}
        Some(Field::Str(text)) => {
            ferroan_services::groups::omv_uuid_ctor(text).ok()?;
        }
        _ => return None,
    }
    // The `(string)` cast (393-394): absent is the empty initial, and a
    // value the parser did not yield as a string fails the lookup.
    let secret = match map.get("regionSecret") {
        None => String::new(),
        Some(Field::Str(text)) => text.clone(),
        _ => return None,
    };
    Some(NeighbourRegion {
        loc_x,
        loc_y,
        flags,
        maturity,
        secret,
    })
}

/// The same `GridRegion` kvp constructor (IGridService.cs 326-409), read for
/// the three cells `EstateConnector.SendToEstate` addresses a post by (Q725):
/// `serverIP` (360-368), `serverHttpPort` (377-381) and `serverURI`
/// (384-385, through the setter at 162-178 and the getter at 150-161).
///
/// The whole constructor's acceptance runs, because the pin's
/// `GetRegionByUUID` wraps it in the `try` whose catch answers null
/// (GridServicesConnector.cs 232-248) and `SendToEstate` skips a null row
/// (EstateConnector.cs 179-180): the eight hard-read keys refuse a cell the
/// constructor cannot read exactly as [`parse_range_row`] and
/// [`parse_neighbour`] refuse it, and the three string cells this parser
/// keeps refuse a value the reply's parser did not yield as a string, the
/// way the `(string)` cast throws there. The two texture cells are
/// `UUID.TryParse` reads the constructor makes and the row does not keep;
/// like [`image`]'s acceptance, they never refuse a cell the reply's parser
/// yields, so this parser does not read them.
///
/// The addressing rules are the pin's own, not [`parse_located`]'s: an empty
/// `serverURI` cell goes through the setter's `value + '/'` to `"/"` (the
/// empty string does not end in `/`), while `parse_located` maps it to the
/// empty string — a row the estate connector would post to as a relative
/// URL, which the request then refuses and `Call`'s catch answers false
/// (EstateConnector.cs 216-219), the observable answer either way. An
/// absent `serverIP` cell is `127.0.0.1` (363) and an empty one stays empty;
/// `serverHttpPort` is `UInt32.TryParse` (377-381), so a malformed cell is
/// the zero the getter's `HttpPort == 0` branch builds with.
fn parse_region_server(map: &FieldMap) -> Option<RegionServer> {
    match map.get("uuid") {
        // `new UUID((string)kvp["uuid"])` (327-329): the constructor's own
        // acceptance, as in the range row and the neighbour.
        None => {}
        Some(Field::Str(text)) => {
            ferroan_services::groups::omv_uuid_ctor(text).ok()?;
        }
        _ => return None,
    }
    // `Convert.ToInt32` (330-345): the metres and the sizes, read and
    // refused like the neighbour's; the row keeps neither.
    taken_i32(map, "locX", 0)?;
    taken_i32(map, "locY", 0)?;
    taken_i32(map, "sizeX", REGION_SIZE)?;
    taken_i32(map, "sizeY", REGION_SIZE)?;
    // The `(string)` cast (347-348) and `Convert.ToByte` (350-354): refused
    // as the neighbour's, kept nowhere.
    match map.get("regionName") {
        None | Some(Field::Str(_)) => {}
        _ => return None,
    }
    match map.get("access") {
        None => {}
        Some(Field::Str(text)) => {
            u8::try_from(trim_pin_whitespace(text).parse::<i64>().ok()?).ok()?;
        }
        _ => return None,
    }
    // `Convert.ToInt32` (356-358), behind the constructor's null test: a
    // malformed word refuses the row like the range row's.
    match map.get("flags") {
        None => {}
        Some(Field::Str(text)) => {
            trim_pin_whitespace(text).parse::<i32>().ok()?;
        }
        _ => return None,
    }
    // `new UUID(kvp["owner_uuid"].ToString())` (396-397): the throw the
    // `uuid` key makes on the same malformed id, refused the same way.
    match map.get("owner_uuid") {
        None => {}
        Some(Field::Str(text)) => {
            ferroan_services::groups::omv_uuid_ctor(text).ok()?;
        }
        _ => return None,
    }
    // The `(string)` cast (393-394): absent is the empty initial, and a
    // value the parser did not yield as a string fails the row.
    match map.get("regionSecret") {
        None | Some(Field::Str(_)) => {}
        _ => return None,
    }
    let external_host = match map.get("serverIP") {
        None => "127.0.0.1".to_owned(),
        Some(Field::Str(text)) => text.clone(),
        _ => return None,
    };
    // `(string)` then `UInt32.TryParse` (377-381): a malformed cell is the
    // zero `TryParse` leaves in `out port`, and an absent key the zero the
    // field starts at. The `(string)` is a hard cast on the constructor's
    // `Dictionary<string, object>` value, so a cell that is not text throws
    // there exactly as it does at the string cells, and the connector's catch
    // answers the row null (GridServicesConnector.cs 232-248) — refused here
    // rather than read as a number. The text is trimmed, as every other numeric
    // read in this parser is — `taken_i32` for the four sizes, and `access` and
    // `flags` above: `TryParse` runs under `NumberStyles.Integer`, which carries
    // leading and trailing white, so `" 9000"` is 9000 in the pin and the zero
    // the getter's `HttpPort == 0` branch builds with here untrimmed, which
    // would move both the built `ServerURI` and the `host:port` the dedup set
    // holds.
    let http_port = match map.get("serverHttpPort") {
        None => 0,
        Some(Field::Str(text)) => trim_pin_whitespace(text).parse::<u32>().unwrap_or(0),
        _ => return None,
    };
    // The setter (162-178) then the getter (150-161): an absent cell leaves
    // `m_serverURI` null and the getter builds the host form; a present cell
    // takes the trailing-`/` rule, and the empty cell becomes `"/"` rather
    // than the built form, because the getter tests the field the setter has
    // already written. A cell the reply carries as null is the absent case and
    // not a third one, which is why `Field::Null` shares this arm rather than
    // falling to the refusal below: the setter's own guard at 163-167 answers a
    // null value with `String.Empty` instead of dereferencing it, and the
    // getter's `IsNullOrEmpty` test at 153 then builds the host form, so
    // refusing the row here would diverge from the pin. No reply can carry one
    // today — the reply parser's `read_children` constructs `Field::Map` and
    // `Field::Str` alone, an empty element being `Field::Str("")` — so the half
    // is a forward guard.
    let server_uri = match map.get("serverURI") {
        None | Some(Field::Null) => built_server_uri(&external_host, http_port),
        Some(Field::Str(text)) if text.is_empty() => "/".to_owned(),
        Some(Field::Str(text)) if text.ends_with('/') => text.clone(),
        Some(Field::Str(text)) => format!("{text}/"),
        _ => return None,
    };
    Some(RegionServer {
        external_host,
        http_port,
        server_uri,
    })
}

/// The getter's built form (IGridService.cs 156-160): `http://` + host,
/// with `:port/` when the port is not zero and `/` when it is.
fn built_server_uri(external_host: &str, http_port: u32) -> String {
    if http_port == 0 {
        format!("http://{external_host}/")
    } else {
        format!("http://{external_host}:{http_port}/")
    }
}

/// One map image key. A missing or malformed id is the zero uuid: the pin
/// reads both through `UUID.TryParse` (IGridService.cs 388, 391), which
/// leaves the field at zero on any cell it refuses rather than reading an id
/// out of it. A braced or `urn:uuid:` spelling is one it refuses and
/// `Uuid::parse_str` does not, so a cell the pin leaves at zero would
/// otherwise be copied into the block's map-image id.
/// [`ferroan_scene::omv_uuid`] is the pin's acceptance.
fn image(map: &FieldMap, key: &str) -> Uuid {
    match map.get(key) {
        Some(Field::Str(text)) => ferroan_scene::omv_uuid(text),
        _ => Uuid::nil(),
    }
}

/// `Convert.ToInt32` with the constructor's own default for an absent key
/// (IGridService.cs 331-340). Unlike [`taken_u32`], a negative position is
/// readable: a region west of the origin is a real row. The trim is the pin's
/// five ASCII whitespace code points, not `str::trim`'s seventeen.
fn taken_i32(map: &FieldMap, key: &str, default: i32) -> Option<i32> {
    match map.get(key) {
        None => Some(default),
        Some(Field::Str(text)) => trim_pin_whitespace(text).parse::<i32>().ok(),
        Some(Field::Int(number)) => Some(*number),
        _ => None,
    }
}

/// A literal address is used as written. A name is looked up for at most two
/// seconds, and an IPv4 answer wins. An empty name is not looked up.
/// `0.0.0.0` is not an endpoint. A timed-out lookup is `region.neighbour-dns`.
async fn endpoint_for(host: &str, port: u16) -> SocketAddr {
    let owned = host.to_owned();
    bounded_endpoint(host, port, async move {
        let addrs = tokio::net::lookup_host((owned.as_str(), port)).await?;
        Ok(addrs.collect())
    })
    .await
}

fn unspecified(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv6Addr::UNSPECIFIED, port))
}

async fn bounded_endpoint(
    host: &str,
    port: u16,
    lookup: impl Future<Output = io::Result<Vec<SocketAddr>>>,
) -> SocketAddr {
    if host.is_empty() {
        return unspecified(port);
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        if ip.is_unspecified() {
            tracing::warn!("neighbour address {host} is not usable");
            return unspecified(port);
        }
        return SocketAddr::from((ip, port));
    }
    if let Ok(ip) = host.parse::<Ipv6Addr>() {
        return SocketAddr::from((ip, port));
    }
    let addrs = match tokio::time::timeout(NEIGHBOUR_DNS_WAIT, lookup).await {
        Ok(Ok(addrs)) => addrs,
        Ok(Err(error)) => {
            tracing::warn!("neighbour DNS failed for {host}: {error}");
            return unspecified(port);
        }
        Err(_elapsed) => {
            let waited = u64::try_from(NEIGHBOUR_DNS_WAIT.as_millis()).unwrap_or(u64::MAX);
            ferroan_diag::refuse(NEIGHBOUR_DNS, Kind::Hard, waited, waited, "neighbour");
            tracing::warn!("neighbour DNS timed out for {host}");
            return unspecified(port);
        }
    };
    if addrs.is_empty() {
        tracing::warn!("neighbour DNS failed for {host}: no address");
        return unspecified(port);
    }
    if let Some(address) = addrs.iter().find(|address| address.is_ipv4()) {
        return *address;
    }
    addrs
        .into_iter()
        .next()
        .unwrap_or_else(|| unspecified(port))
}

fn located_host(map: &FieldMap) -> Option<String> {
    match map.get("serverIP") {
        None => Some("127.0.0.1".to_string()),
        Some(Field::Str(text)) => Some(text.clone()),
        _ => None,
    }
}

fn parse_located(map: &FieldMap) -> Option<LocatedRegion> {
    let region_id = match map.get("uuid") {
        None => Uuid::nil(),
        Some(Field::Str(text)) => Uuid::parse_str(text).ok()?,
        _ => return None,
    };
    let loc_x = taken_u32(map, "locX", 0)?;
    let loc_y = taken_u32(map, "locY", 0)?;
    let size_x = taken_u32(map, "sizeX", 256)?;
    let size_y = taken_u32(map, "sizeY", 256)?;
    let name = match map.get("regionName") {
        None => String::new(),
        Some(Field::Str(text)) => text.clone(),
        _ => return None,
    };
    let server_uri = match map.get("serverURI") {
        None => String::new(),
        Some(Field::Str(text)) if text.is_empty() => String::new(),
        Some(Field::Str(text)) if text.ends_with('/') => text.clone(),
        Some(Field::Str(text)) => format!("{text}/"),
        _ => return None,
    };
    let host = match map.get("serverIP") {
        None => "127.0.0.1",
        Some(Field::Str(text)) if text.is_empty() => "",
        Some(Field::Str(text)) => text.as_str(),
        _ => return None,
    };
    let port = endpoint_port(map)?;
    // The caller resolves a name. A non-address stays unspecified until then.
    let endpoint = match host.parse::<Ipv4Addr>() {
        Ok(ip) => SocketAddr::from((ip, port)),
        Err(_) => host
            .parse::<Ipv6Addr>()
            .map(|ip| SocketAddr::from((ip, port)))
            .unwrap_or_else(|_| SocketAddr::from((Ipv6Addr::UNSPECIFIED, port))),
    };
    Some(LocatedRegion {
        region_id,
        name,
        loc_x,
        loc_y,
        size_x,
        size_y,
        server_uri,
        endpoint,
    })
}

/// Missing uses `default`. A non-integer or a negative value is unreadable.
fn taken_u32(map: &FieldMap, key: &str, default: u32) -> Option<u32> {
    let number = match map.get(key) {
        None => return Some(default),
        Some(Field::Str(text)) => text.parse::<i32>().ok()?,
        Some(Field::Int(number)) => *number,
        _ => return None,
    };
    u32::try_from(number).ok()
}

/// `TryParse` failure is port 0. A port outside 0..=65535 cannot be an endpoint.
fn endpoint_port(map: &FieldMap) -> Option<u16> {
    match map.get("serverPort") {
        None => Some(0),
        Some(Field::Str(text)) => match text.parse::<i32>() {
            Ok(port) => u16::try_from(port).ok(),
            Err(_) => Some(0),
        },
        Some(Field::Int(port)) => u16::try_from(*port).ok(),
        _ => None,
    }
}

/// `MakePostRequest` at Pin5: a non-2xx status is an error.
async fn grid_form(endpoint: &str, fields: &FieldMap) -> Result<FieldMap, ferroan_http::HttpError> {
    ferroan_http::post_form_with(
        endpoint,
        fields,
        ferroan_http::FormOptions::checked(
            std::time::Duration::from_secs(30),
            ferroan_http::MAX_XML_CHARS,
        ),
    )
    .await
}

/// The insertion order is GridServicesConnector followed by GridRegion.
pub fn registration_fields(config: &RegionConfig) -> FieldMap {
    let mut fields = FieldMap::new();
    for (key, value) in [
        ("SCOPEID", config.scope_id.to_string()),
        ("VERSIONMIN", "1".to_string()),
        ("VERSIONMAX", "1".to_string()),
        ("METHOD", "register".to_string()),
        ("uuid", config.id.to_string()),
        ("locX", (u64::from(config.location[0]) * 256).to_string()),
        ("locY", (u64::from(config.location[1]) * 256).to_string()),
        ("sizeX", config.size[0].to_string()),
        ("sizeY", config.size[1].to_string()),
        ("regionName", config.name.clone()),
        ("serverIP", config.external_host.clone()),
        ("serverHttpPort", config.http_bind.port().to_string()),
        ("serverURI", config.server_uri.clone()),
        ("serverPort", config.udp_bind.port().to_string()),
        ("regionMapTexture", Uuid::nil().to_string()),
        ("parcelMapTexture", Uuid::nil().to_string()),
        ("access", "13".to_string()),
        ("regionSecret", config.region_secret.to_string()),
        ("owner_uuid", config.estate_owner.to_string()),
        ("Token", String::new()),
    ] {
        fields.insert(key.to_owned(), Field::Str(value));
    }
    fields
}

pub fn deregistration_fields(region_id: Uuid) -> FieldMap {
    FieldMap::from_iter([
        ("REGIONID".to_owned(), Field::Str(region_id.to_string())),
        ("METHOD".to_owned(), Field::Str("deregister".to_owned())),
    ])
}

fn check_result(reply: &FieldMap) -> Result<(), GridError> {
    match reply.get("Result") {
        Some(Field::Str(result)) if result.eq_ignore_ascii_case("success") => Ok(()),
        Some(Field::Str(result)) if result.eq_ignore_ascii_case("failure") => {
            let message = match reply.get("Message") {
                Some(Field::Str(message)) => message.chars().take(1024).collect(),
                _ => "no reason supplied".to_owned(),
            };
            Err(GridError::Rejected { message })
        }
        _ => Err(GridError::InvalidReply),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Count the refusals one limit id has reported. The diag metrics are a
    /// process-wide counter, so a test snapshots the count before and after to
    /// prove the bound fired exactly once.
    fn limit_refusals(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The same counter under `Action::Drop`, which is what
    /// [`account_search`]'s intake bound reports.
    fn limit_drops(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"drop\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// [`account_search`]'s intake bound: the rows it answers are the caller's
    /// bound and no more, whatever the reply held.
    ///
    /// This is the test that witnesses the bound and not only its readout. The
    /// (26)'s answer cannot: the account pass runs first and the assembled list is
    /// cut from its front, so a reply of 600 rows answers the same 500 rows with
    /// the bound and without it, and `avatar_picker.rs`'s
    /// `the_account_leg_bounds_at_intake_without_moving_a_row` says so of the door.
    /// What the bound buys is the allocation — 600 `(Uuid, String, String)` triples
    /// and a set of their ids instead of 500 — and the only way to see that from
    /// outside is the length this function answers with. Delete the `continue` in
    /// `account_search` and this test reddens on the length while the door's stays
    /// green.
    ///
    /// The bound is the caller's, so the test passes its own figure rather than
    /// reading a constant, and 600 against 500 keeps the two apart: a reply of
    /// exactly the bound is `avatar_picker.rs`'s second test's case.
    #[tokio::test]
    async fn account_search_answers_at_most_the_callers_bound_and_reports_it() {
        use ferroan_http::build_xml_response;

        let before = limit_drops(REGION_AVATAR_PICKER_ROWS);
        let mut reply = FieldMap::new();
        for index in 0..600u32 {
            let mut account = FieldMap::new();
            account.insert(
                "PrincipalID".into(),
                Field::Str(format!("11111111-1111-4111-8111-{index:012}")),
            );
            account.insert("FirstName".into(), Field::Str("Resident".into()));
            account.insert("LastName".into(), Field::Str("Example".into()));
            reply.insert(format!("account{index}"), Field::Map(account));
        }
        // Near a hundred kilobytes, so `MAX_SERVICE_REPLY` is nowhere near firing
        // and what bounds the answer is the caller's figure and not the bytes.
        let body = build_xml_response(&reply).expect("the stub answers LLSD the region reads");
        let served = body.clone();
        let app = axum::Router::new().fallback(move |_body: String| {
            let next = served.clone();
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "text/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });

        let rows = account_search(&base, Uuid::nil(), "", 500)
            .await
            .expect("a reply the connector reads");

        assert_eq!(
            rows.len(),
            500,
            "the reply held 600 rows and the caller's bound is 500, so the leg answers 500 \
             and not every row a megabyte could carry"
        );
        assert_eq!(
            rows.first().map(|row| row.0.to_string()),
            Some("11111111-1111-4111-8111-000000000000".to_owned()),
            "the cut takes from the front, in the reply's own order"
        );
        assert_eq!(
            rows.last().map(|row| row.0.to_string()),
            Some("11111111-1111-4111-8111-000000000499".to_owned()),
            "the last row answered is the bound's own and not the reply's last"
        );
        assert_eq!(
            limit_drops(REGION_AVATAR_PICKER_ROWS) - before,
            1,
            "the cut reported nothing under {} action=drop",
            REGION_AVATAR_PICKER_ROWS
        );
        serving.abort();
    }

    #[tokio::test]
    async fn root_arrival_forms_match_captured_csharp_exchanges() {
        use std::collections::VecDeque;
        use std::sync::{Arc, Mutex};
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/root-arrival/exchanges.json"
        ))
        .unwrap();
        let queue = Arc::new(Mutex::new(VecDeque::from([
            fixture["services"]["presence-report"].clone(),
            fixture["services"]["griduser-setposition"].clone(),
        ])));
        let remaining = queue.clone();
        let app = axum::Router::new().fallback(
            move |method: axum::http::Method,
                  uri: axum::http::Uri,
                  headers: axum::http::HeaderMap,
                  body: String| {
                let captured = queue.lock().unwrap().pop_front().unwrap();
                assert_eq!(method.as_str(), captured["method"].as_str().unwrap());
                assert_eq!(uri.path(), captured["path"].as_str().unwrap());
                assert_eq!(
                    headers["content-type"],
                    captured["request_content_type"].as_str().unwrap()
                );
                assert_eq!(body, captured["request"].as_str().unwrap());
                assert!(!headers.contains_key("content-encoding"));
                assert!(!headers.contains_key("x-content-encoding"));
                async move {
                    (
                        axum::http::StatusCode::from_u16(
                            captured["status"].as_u64().unwrap() as u16
                        )
                        .unwrap(),
                        [(
                            axum::http::header::CONTENT_TYPE,
                            captured["response_content_type"]
                                .as_str()
                                .unwrap()
                                .to_owned(),
                        )],
                        captured["response"].as_str().unwrap().to_owned(),
                    )
                }
            },
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let agent = "00000000-0000-4000-8000-000000000001".parse().unwrap();
        let session = "00000000-0000-4000-8000-000000000004".parse().unwrap();
        let region = "00000000-0000-4000-8000-000000000002".parse().unwrap();
        PresenceClient::new(&base)
            .report_agent(session, region)
            .await
            .unwrap();
        GridUserClient::new(&base)
            .set_last_position(
                agent,
                region,
                // The fixture's own `Position`, whose f32 is `26.059999465942383`
                // and whose shortest spelling is the `26.06` the form carries.
                [128., 128., f32::from_bits(0x41d0_7ae1)],
                [0.; 3],
            )
            .await
            .unwrap();
        assert!(remaining.lock().unwrap().is_empty());
        serving.abort();
    }

    #[tokio::test]
    async fn presence_and_logout_forms_match_captured_csharp_exchanges() {
        use std::collections::VecDeque;
        use std::sync::{Arc, Mutex};
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/region-parity/exchanges.json"
        ))
        .unwrap();
        let selected: VecDeque<_> = [
            "presence-get",
            "griduser-loggedout",
            "presence-logout",
            "presence-missing",
        ]
        .into_iter()
        .map(|name| fixture["services"][name].clone())
        .collect();
        let queue = Arc::new(Mutex::new(selected));
        let remaining = queue.clone();
        let app = axum::Router::new().fallback(
            move |method: axum::http::Method,
                  uri: axum::http::Uri,
                  headers: axum::http::HeaderMap,
                  body: String| {
                let captured = queue.lock().unwrap().pop_front().unwrap();
                assert_eq!(method.as_str(), captured["method"].as_str().unwrap());
                assert_eq!(uri.path(), captured["path"].as_str().unwrap());
                assert_eq!(
                    headers["content-type"],
                    captured["request_content_type"].as_str().unwrap()
                );
                assert_eq!(body, captured["request"].as_str().unwrap());
                async move {
                    (
                        axum::http::StatusCode::from_u16(
                            captured["status"].as_u64().unwrap() as u16
                        )
                        .unwrap(),
                        [(
                            axum::http::header::CONTENT_TYPE,
                            captured["response_content_type"]
                                .as_str()
                                .unwrap()
                                .to_owned(),
                        )],
                        captured["response"].as_str().unwrap().to_owned(),
                    )
                }
            },
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let agent = "00000000-0000-4000-8000-000000000001".parse().unwrap();
        let session = "00000000-0000-4000-8000-000000000004".parse().unwrap();
        let region = "00000000-0000-4000-8000-000000000002".parse().unwrap();
        let presence = PresenceClient::new(&base);
        assert!(presence.verify(agent, session).await.unwrap());
        GridUserClient::new(&base)
            .logged_out(agent, region, [128., 128., 26.033272], [0.; 3])
            .await
            .unwrap();
        presence.logout(session).await.unwrap();
        assert!(!presence.verify(agent, session).await.unwrap());
        assert!(remaining.lock().unwrap().is_empty());
        serving.abort();
    }

    /// Q460: the name lookup reads the pin's recorded envelopes — the full
    /// result map the grid answers a bare name with, and the "null" result a
    /// name that matches nothing answers (fixtures/grid/service-mysql.json,
    /// recorded at Pin10 by the grid cross suite's pinned server). The parsed
    /// fields are the ones `llRequestSimulatorData` keeps: the metres, the
    /// flags word, the access-derived maturity and the secret.
    #[tokio::test]
    async fn region_by_name_reads_the_recorded_envelope() {
        use std::sync::{Arc, Mutex};
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/grid/service-mysql.json"))
                .unwrap();
        assert_eq!(
            fixture["pin"].as_str().unwrap(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the fixture's pin moved"
        );
        let steps = fixture["steps"].as_array().unwrap();
        let found = steps
            .iter()
            .find(|s| s["label"] == "region by a bare name")
            .expect("the fixture records a bare-name lookup");
        let missing = steps
            .iter()
            .find(|s| s["label"] == "region by a name that matches nothing")
            .expect("the fixture records a no-match lookup");
        let decode = |text: &str| -> String {
            String::from_utf8(
                (0..text.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
                    .collect(),
            )
            .unwrap()
        };
        let bodies: Vec<String> = vec![
            decode(found["reply"].as_str().unwrap()),
            decode(missing["reply"].as_str().unwrap()),
        ];
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = Arc::clone(&seen);
        let queued = Arc::new(Mutex::new(bodies));
        let next_bodies = Arc::clone(&queued);
        let app = axum::Router::new().fallback(move |body: String| {
            recorded.lock().unwrap().push(body);
            let next = next_bodies.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridClient {
            endpoint: format!("{base}/grid"),
        };
        let scope = Uuid::parse_str("dddddddd-dddd-4000-8000-000000000001").unwrap();
        let region = client.region_by_name(scope, "Ferroan").await.unwrap();
        assert_eq!(
            region,
            Some(NeighbourRegion {
                loc_x: 32768,
                loc_y: 8192,
                flags: 7,
                // `access` 13: ConvertAccessLevelToMaturity's first step (0).
                maturity: 0,
                secret: "register-secret".to_owned(),
            }),
            "the recorded map did not parse into the fields the body keeps"
        );
        // The request carries the connector's three fields (GridServicesConnector.cs
        // 295-299): the scope, the name and the method.
        let request = seen.lock().unwrap()[0].clone();
        assert!(request.contains("METHOD=get_region_by_name"), "{request}");
        assert!(request.contains("NAME=Ferroan"), "{request}");
        assert!(request.contains(&format!("SCOPEID={scope}")), "{request}");
        // The no-match reply: the connector's null, the body's default answer.
        let none = client.region_by_name(scope, "Nobody Here").await.unwrap();
        assert_eq!(none, None);
        serving.abort();
    }

    /// The constructor's throw semantics on cells the recorded envelopes do
    /// not carry: a malformed `locX`, an access outside the byte, a malformed
    /// flags word, a malformed `uuid` or `owner_uuid`, a malformed `sizeX`
    /// and a non-string `regionSecret` each fail the whole lookup, the way
    /// the constructor's throw reaches the connector's catch; an absent
    /// `flags` or `access` falls back to the field initials the pin keeps
    /// (IGridService.cs 258-266), and a negative `locX` parses as the int the
    /// POS answer casts to uint. The synthetic cells are Ferroan's own — the
    /// recorded fixture carries none of them (docs/found/Q460.md).
    #[test]
    fn parse_neighbour_refuses_the_cells_the_constructor_throws_on() {
        let str_field = |text: &str| Field::Str(text.to_owned());
        let base = [
            ("uuid", "dddddddd-dddd-4000-8000-000000000001"),
            ("locX", "32768"),
            ("locY", "8192"),
            ("sizeX", "256"),
            ("sizeY", "256"),
            ("regionName", "Ferroan"),
            ("flags", "7"),
            ("access", "13"),
            ("regionSecret", "register-secret"),
            ("owner_uuid", "00000000-0000-4000-8000-0000000000ff"),
        ];
        let map_with = |overrides: &[(&str, Field)], drops: &[&str]| {
            let mut map = FieldMap::new();
            for (key, value) in base {
                if !drops.contains(&key) {
                    map.insert((*key).to_owned(), str_field(value));
                }
            }
            for (key, value) in overrides {
                map.insert((*key).to_owned(), value.clone());
            }
            map
        };
        let whole = NeighbourRegion {
            loc_x: 32768,
            loc_y: 8192,
            flags: 7,
            maturity: 0,
            secret: "register-secret".to_owned(),
        };
        assert_eq!(parse_neighbour(&map_with(&[], &[])), Some(whole.clone()));
        // The malformed cells: each refuses the whole lookup.
        for key in [
            "uuid",
            "locX",
            "locY",
            "sizeX",
            "sizeY",
            "flags",
            "owner_uuid",
        ] {
            let mut map = map_with(&[], &[]);
            map.insert(key.to_owned(), str_field("north"));
            assert_eq!(parse_neighbour(&map), None, "a malformed {key} parsed");
        }
        let mut map = map_with(&[], &[]);
        map.insert("regionSecret".to_owned(), Field::List(vec!["a".to_owned()]));
        assert_eq!(
            parse_neighbour(&map),
            None,
            "a non-string regionSecret parsed"
        );
        let mut map = map_with(&[], &[]);
        map.insert("regionName".to_owned(), Field::Int(1));
        assert_eq!(
            parse_neighbour(&map),
            None,
            "a non-string regionName parsed"
        );
        // The access byte: outside 0..=255 the constructor's Convert.ToByte
        // throws; inside it, the maturity boundaries (Util.cs 2689-2697).
        for access in ["300", "-1", "256"] {
            let map = map_with(&[("access", str_field(access))], &[]);
            assert_eq!(parse_neighbour(&map), None, "access {access} parsed");
        }
        for (access, maturity) in [
            ("0", 0),
            ("13", 0),
            ("14", 1),
            ("21", 1),
            ("22", 2),
            ("42", 2),
        ] {
            let map = map_with(&[("access", str_field(access))], &[]);
            assert_eq!(
                parse_neighbour(&map).map(|r| r.maturity),
                Some(maturity),
                "access {access} did not derive maturity {maturity}"
            );
        }
        // The absent cells: the field initials the constructor leaves.
        assert_eq!(
            parse_neighbour(&map_with(&[], &["flags"])),
            Some(NeighbourRegion {
                flags: 0,
                ..whole.clone()
            }),
            "an absent flags did not fall back to zero"
        );
        assert_eq!(
            parse_neighbour(&map_with(&[], &["access", "regionSecret"])),
            Some(NeighbourRegion {
                maturity: 0,
                secret: String::new(),
                ..whole.clone()
            }),
            "an absent access or secret did not fall back to the initials"
        );
        assert_eq!(
            parse_neighbour(&map_with(&[], &["locY"])),
            Some(NeighbourRegion {
                loc_y: 0,
                ..whole.clone()
            }),
            "an absent locY did not fall back to zero"
        );
        // A negative locX parses as the int the POS answer casts to uint.
        assert_eq!(
            parse_neighbour(&map_with(&[("locX", str_field("-256"))], &[])).map(|r| r.loc_x),
            Some(-256)
        );
    }

    /// The estate connector's row read (Q725): the three addressing cells the
    /// `GridRegion` setter and getter produce, and the whole constructor's
    /// acceptance around them. Every cell here is a string, the way the
    /// reply's parser yields it, with one exception: the `Field::Null` row,
    /// which no reply can carry and which is here so the arm that answers it
    /// is guarded rather than merely unreachable.
    #[test]
    fn parse_region_server_reads_the_addressing_cells() {
        let str_field = |text: &str| Field::Str(text.to_owned());
        let base = [
            ("uuid", "dddddddd-dddd-4000-8000-000000000001"),
            ("locX", "32768"),
            ("locY", "8192"),
            ("sizeX", "256"),
            ("sizeY", "256"),
            ("regionName", "Ferroan"),
            ("flags", "7"),
            ("access", "13"),
            ("regionSecret", "register-secret"),
            ("owner_uuid", "00000000-0000-4000-8000-0000000000ff"),
        ];
        let map_with = |overrides: &[(&str, Field)], drops: &[&str]| {
            let mut map = FieldMap::new();
            for (key, value) in base {
                if !drops.contains(&key) {
                    map.insert((*key).to_owned(), str_field(value));
                }
            }
            for (key, value) in overrides {
                map.insert((*key).to_owned(), value.clone());
            }
            map
        };
        // The built form: an absent serverURI cell leaves `m_serverURI` null
        // and the getter builds `http://{host}:{port}/` (150-161).
        let built = parse_region_server(&map_with(
            &[
                ("serverIP", str_field("grid.example")),
                ("serverHttpPort", str_field("8080")),
            ],
            &[],
        ));
        assert_eq!(
            built,
            Some(RegionServer {
                external_host: "grid.example".to_owned(),
                http_port: 8080,
                server_uri: "http://grid.example:8080/".to_owned(),
            })
        );
        // The getter's `HttpPort == 0` branch: no port in the built form.
        assert_eq!(
            parse_region_server(&map_with(&[("serverIP", str_field("grid.example"))], &[]))
                .map(|row| row.server_uri),
            Some("http://grid.example/".to_owned())
        );
        // The setter's rules on a present cell: trailing `/` as written,
        // otherwise `value + '/'` — and the empty cell becomes `"/"`, the
        // rule [`parse_located`]'s empty-string rule does not take
        // (162-178). The empty cell does not fall back to the built form:
        // the getter tests the field the setter has already written.
        for (cell, expected) in [
            ("http://a.example/estate/", "http://a.example/estate/"),
            ("http://a.example/estate", "http://a.example/estate/"),
            ("", "/"),
        ] {
            let map = map_with(
                &[
                    ("serverURI", str_field(cell)),
                    ("serverHttpPort", str_field("8080")),
                ],
                &[],
            );
            assert_eq!(
                parse_region_server(&map).map(|row| row.server_uri),
                Some(expected.to_owned()),
                "the serverURI cell {cell:?} did not take the setter's rule"
            );
        }
        // serverIP: absent is 127.0.0.1 (368), empty stays empty (360-366).
        assert_eq!(
            parse_region_server(&map_with(&[], &["serverIP"])).map(|row| row.external_host),
            Some("127.0.0.1".to_owned())
        );
        assert_eq!(
            parse_region_server(&map_with(&[("serverIP", str_field(""))], &[]))
                .map(|row| row.external_host),
            Some(String::new())
        );
        // serverHttpPort: `UInt32.TryParse` (377-381), so a malformed cell
        // is the zero the field starts at, and so is an absent one.
        for cell in ["north", "-1", "4294967296"] {
            let map = map_with(&[("serverHttpPort", str_field(cell))], &[]);
            assert_eq!(
                parse_region_server(&map).map(|row| row.http_port),
                Some(0),
                "the serverHttpPort cell {cell:?} did not parse to zero"
            );
        }
        // `TryParse` reads under `NumberStyles.Integer`, which carries leading
        // and trailing white, so a padded cell is the number the pin reads and
        // not the zero a malformed cell answers. The trim set is the
        // deserializer's five ASCII spaces, so a tab trims as a space does.
        for cell in [" 9000", "9000 ", "\t9000"] {
            let map = map_with(
                &[
                    ("serverIP", str_field("region.example")),
                    ("serverHttpPort", str_field(cell)),
                ],
                &[],
            );
            let row = parse_region_server(&map).expect("the serverHttpPort cell parsed to a row");
            assert_eq!(row.http_port, 9000, "the serverHttpPort cell {cell:?}");
            // What the trim decides: the built `ServerURI` the connector posts
            // to, and the `host:port` the dedup set holds, which is what stops a
            // second row for the same region from posting twice.
            assert_eq!(row.server_uri, "http://region.example:9000/");
            assert_eq!(row.dedup_url(), "region.example:9000");
        }
        // A cell that is nothing but white is malformed after the trim, as the
        // pin's `TryParse` answers it: the zero, and the zero-port URI.
        let padded = parse_region_server(&map_with(&[("serverHttpPort", str_field("   "))], &[]))
            .expect("a readable row");
        assert_eq!(padded.http_port, 0);
        assert_eq!(padded.server_uri, "http://127.0.0.1/");
        // The empty `serverIP` cell is not the empty `serverURI` cell: it stays
        // empty, so the built form carries no host and the dedup set holds a
        // `:port` with nothing before it. Neither is a refusal — the request is
        // what fails, on a url with no host in it.
        let no_host = parse_region_server(&map_with(
            &[
                ("serverIP", str_field("")),
                ("serverHttpPort", str_field("8080")),
            ],
            &[],
        ))
        .expect("a readable row");
        assert_eq!(no_host.external_host, "");
        assert_eq!(no_host.server_uri, "http://:8080/");
        assert_eq!(no_host.dedup_url(), ":8080");
        // A `serverURI` the reply carries as null is the absent case and not a
        // third one: the pin's setter guards a null value at 163-167 and writes
        // `String.Empty` rather than dereferencing it, so the getter's
        // `IsNullOrEmpty` test builds the host form. Refusing the row here would
        // diverge from the pin. No reply can carry a null today, since the reply
        // parser yields `Field::Map` and `Field::Str` alone, so this is a forward
        // guard in the same place the non-string cells' refusals above are.
        let null_uri = parse_region_server(&map_with(&[("serverURI", Field::Null)], &[]))
            .expect("a null cell is the absent case and reads");
        assert_eq!(null_uri.server_uri, "http://127.0.0.1/");
        // A port above 65535 is still the uint TryParse reads: the getter
        // builds with it and the request fails, as the pin's does.
        assert_eq!(
            parse_region_server(&map_with(&[("serverHttpPort", str_field("65536"))], &[]))
                .map(|row| row.http_port),
            Some(65536)
        );
        // The bare row: every addressing cell absent, the built form
        // answering from the initials.
        let bare = parse_region_server(&map_with(&[], &[])).expect("a readable row");
        assert_eq!(bare.external_host, "127.0.0.1");
        assert_eq!(bare.http_port, 0);
        assert_eq!(bare.server_uri, "http://127.0.0.1/");
        // The dedup pair is the plain concatenation SendToEstate holds
        // (182-186): no brackets around an IPv6 cell, the zero port included.
        let row = parse_region_server(&map_with(
            &[
                ("serverIP", str_field("::1")),
                ("serverHttpPort", str_field("8080")),
            ],
            &[],
        ))
        .expect("a readable row");
        assert_eq!(row.dedup_url(), "::1:8080");
        assert_eq!(bare.dedup_url(), "127.0.0.1:0");
        // The hard cells: each refuses the whole lookup, the way the
        // constructor's throw answers the connector's null (232-248).
        for key in [
            "uuid",
            "locX",
            "locY",
            "sizeX",
            "sizeY",
            "flags",
            "owner_uuid",
        ] {
            let mut map = map_with(&[], &[]);
            map.insert(key.to_owned(), str_field("north"));
            assert_eq!(parse_region_server(&map), None, "a malformed {key} parsed");
        }
        // The string cells the row keeps, and the secret it does not: a
        // non-string fails the `(string)` cast.
        for key in ["regionName", "regionSecret", "serverIP", "serverURI"] {
            let mut map = map_with(&[], &[]);
            map.insert(key.to_owned(), Field::List(vec!["a".to_owned()]));
            assert_eq!(parse_region_server(&map), None, "a non-string {key} parsed");
        }
        // A numeric cell is refused too, and the reason is worth writing down:
        // the `(string)` at 377-381 is a hard cast on the constructor's
        // `Dictionary<string, object>` value, so an int throws there and the
        // connector's catch answers the row null. The reply's parser yields
        // text and maps only, so no peer can send this shape today; the row is
        // here so the tolerance cannot come back untested.
        for cell in [
            Field::Bool(true),
            Field::Int(8080),
            Field::List(vec!["8080".to_owned()]),
        ] {
            let mut map = map_with(&[], &[]);
            map.insert("serverHttpPort".to_owned(), cell);
            assert_eq!(
                parse_region_server(&map),
                None,
                "a non-text serverHttpPort parsed"
            );
        }
        // access is Convert.ToByte (350-354): outside 0..=255 the throw
        // refuses the row, as in the neighbour's read.
        for access in ["300", "-1", "256"] {
            let map = map_with(&[("access", str_field(access))], &[]);
            assert_eq!(parse_region_server(&map), None, "access {access} parsed");
        }
    }

    /// The lane grid drives the client to completion on the worker thread and
    /// answers the connector's catch: a transport failure is `None`, the
    /// body's default reply, not a panic. The call runs from a plain thread —
    /// the lane worker's position — on the runtime's own handle.
    #[test]
    fn the_lane_grid_answers_none_when_the_transport_fails() {
        use ferroan_scene::simulator_data::SimulatorGrid;
        // The production runtime (serve) is multi-threaded with every driver
        // on; the HTTP client inside block_on needs the timers and the IO
        // driver, which a bare current-thread builder leaves off.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let grid = LaneSimulatorGrid::new(
            GridClient::from_base("http://127.0.0.1:1/grid"),
            runtime.handle().clone(),
        );
        assert_eq!(grid.region_by_name(Uuid::nil(), "Ferroan"), None);
    }

    #[tokio::test]
    async fn presence_verification_checks_user_and_never_accepts_missing_or_malformed_replies() {
        use std::collections::VecDeque;
        use std::sync::{Arc, Mutex};
        let owner = Uuid::from_u128(1);
        let session = Uuid::from_u128(2);
        let replies = Arc::new(Mutex::new(VecDeque::from([
            format!(
                "<ServerResponse><result type=\"List\"><UserID>{owner}</UserID><RegionID>{}</RegionID></result></ServerResponse>",
                Uuid::nil()
            ),
            format!(
                "<ServerResponse><result type=\"List\"><UserID>{}</UserID></result></ServerResponse>",
                Uuid::from_u128(3)
            ),
            "<ServerResponse><result>null</result></ServerResponse>".into(),
            "<ServerResponse><Result>Success</Result></ServerResponse>".into(),
            "not XML".into(),
        ])));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let app = axum::Router::new().route(
            "/presence",
            axum::routing::post(move |body: String| {
                seen.lock().unwrap().push(body);
                let reply = replies.lock().unwrap().pop_front().unwrap();
                async move { reply }
            }),
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = PresenceClient::new(&format!("http://{}", socket.local_addr().unwrap()));
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        assert!(client.verify(owner, session).await.unwrap());
        assert!(!client.verify(owner, session).await.unwrap());
        assert!(!client.verify(owner, session).await.unwrap());
        assert!(client.verify(owner, session).await.is_err());
        assert!(client.verify(owner, session).await.is_err());
        serving.abort();
        for request in requests.lock().unwrap().iter() {
            assert_eq!(
                request,
                &format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getagent&SessionID={session}")
            );
        }
    }

    #[tokio::test]
    async fn logout_connectors_send_the_source_fields_and_require_success() {
        use std::sync::{Arc, Mutex};
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            seen.lock().unwrap().push((uri.path().to_owned(), body));
            async { "<ServerResponse><result>Success</result></ServerResponse>" }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let agent = Uuid::from_u128(1);
        let session = Uuid::from_u128(2);
        let region = Uuid::from_u128(3);
        GridUserClient::new(&format!("{base}/"))
            .logged_out(agent, region, [128., 128., 25.], [0.99, 0.042, 0.])
            .await
            .unwrap();
        PresenceClient::new(&base).logout(session).await.unwrap();
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/pin3/login-robustness.json"))
                .unwrap();
        let region_logout = fixture["logout_region"]["region"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        PresenceClient::new(&base)
            .logout_region(region_logout)
            .await
            .unwrap();
        GridUserClient::new(&format!("{base}/"))
            .logged_out(agent, region, [f32::NAN, 128., 25.], [0.99, 0.042, 0.])
            .await
            .unwrap();
        serving.abort();
        let requests = requests.lock().unwrap();
        assert_eq!(requests[0].0, "/griduser");
        assert_eq!(
            requests[0].1,
            format!(
                "VERSIONMIN=1&VERSIONMAX=1&METHOD=loggedout&UserID={agent}&RegionID={region}&Position=%3c128%2c+128%2c+25%3e&LookAt=%3c0.99%2c+0.042%2c+0%3e"
            )
        );
        assert!(!requests[0].1.contains("SessionID"));
        assert_eq!(
            requests[1],
            (
                "/presence".into(),
                format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=logout&SessionID={session}")
            )
        );
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/pin3/login-robustness.json"))
                .unwrap();
        assert_eq!(requests[2].0, "/presence");
        assert_eq!(
            requests[2].1,
            fixture["logout_region"]["calls"][0]["request"]
                .as_str()
                .unwrap()
        );
        for xml in [
            "<ServerResponse><result>Failure</result></ServerResponse>",
            "<ServerResponse><result type=\"List\"><UserID>1</UserID></result></ServerResponse>",
            "<ServerResponse/>",
        ] {
            assert!(service_result(&ferroan_http::parse_xml_response(xml).unwrap()).is_err());
        }
        let nan = position_fields("loggedout", agent, region, [f32::NAN, 0., 0.], [0.; 3])
            .expect("nan logout");
        assert_eq!(
            nan.get("Position"),
            Some(&Field::Str("<NaN, 0, 0>".to_string()))
        );
        let infinite = position_fields(
            "loggedout",
            agent,
            region,
            [f32::INFINITY, f32::NEG_INFINITY, 128.3],
            [0.; 3],
        )
        .expect("infinite logout");
        assert_eq!(
            infinite.get("Position"),
            Some(&Field::Str("<∞, -∞, 128.3>".to_string()))
        );
        assert!(requests[3].1.contains("Position=%3cNaN%2c+128%2c+25%3e"));
        assert_eq!(requests[3].0, "/griduser");
    }

    #[tokio::test]
    async fn service_errors_cannot_authorize_or_confirm_logout() {
        let agent = Uuid::from_u128(1);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri| async move {
            let body = if uri.path() == "/presence" {
                format!("<ServerResponse><result type=\"List\"><UserID>{agent}</UserID></result></ServerResponse>")
            } else {
                "<ServerResponse><result>Success</result></ServerResponse>".into()
            };
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, body)
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        assert!(matches!(
            PresenceClient::new(&base)
                .verify(agent, Uuid::from_u128(2))
                .await,
            Err(GridError::Http(ferroan_http::HttpError::Status {
                status: 500
            }))
        ));
        assert!(matches!(
            GridUserClient::new(&base)
                .logged_out(agent, Uuid::from_u128(3), [0.; 3], [0.; 3])
                .await,
            Err(GridError::Http(ferroan_http::HttpError::Status {
                status: 500
            }))
        ));
        serving.abort();
    }

    /// Read one complete HTTP request: the headers to the blank line, then
    /// the `Content-Length` body. A truncated request reddens instead of
    /// being recorded half.
    async fn read_request(socket: &mut tokio::net::TcpStream) -> String {
        use tokio::io::AsyncReadExt;
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let read = socket.read(&mut chunk).await.unwrap();
            assert!(read > 0, "the client closed before a complete request");
            buffer.extend_from_slice(&chunk[..read]);
            let Some(head_end) = buffer.windows(4).position(|window| window == b"\r\n\r\n") else {
                continue;
            };
            let head = String::from_utf8_lossy(&buffer[..head_end]).to_string();
            let mut length = 0;
            for line in head.lines() {
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            while buffer.len() < head_end + 4 + length {
                let read = socket.read(&mut chunk).await.unwrap();
                assert!(read > 0, "the request body was cut short");
                buffer.extend_from_slice(&chunk[..read]);
            }
            return String::from_utf8_lossy(&buffer).into_owned();
        }
    }

    /// Q269: the CI `live services (grid)` failure. A logout POST that does
    /// not answer leaves the session row, and the pinned detector's single
    /// best-effort attempt cannot recover; the Ferroan side retries the same
    /// failure on a fresh connection. The first two POSTs here are dropped
    /// without a reply and the third succeeds.
    #[tokio::test]
    async fn presence_logout_retries_a_transport_failure_and_succeeds() {
        use std::sync::{Arc, Mutex};
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let serving = tokio::spawn(async move {
            for index in 0..3 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_request(&mut socket).await;
                seen.lock().unwrap().push(request);
                if index < 2 {
                    // No reply: the dropped-socket failure the settle window
                    // used to give up on.
                    drop(socket);
                    continue;
                }
                let body = "<ServerResponse><result>Success</result></ServerResponse>";
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
                drop(socket);
            }
        });
        let session = Uuid::from_u128(4);
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            PresenceClient::new(&base).logout(session).await
        })
        .await
        .expect("the retry bound keeps the logout fast");
        assert!(matches!(result, Ok(())), "{result:?}");
        serving.await.unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3, "two dropped POSTs, then the success");
        for request in requests.iter() {
            assert!(request.starts_with("POST /presence "), "{request}");
            assert!(request.contains("METHOD=logout"), "{request}");
            assert!(
                request.contains(&format!("SessionID={session}")),
                "{request}"
            );
        }
    }

    /// The bound is the readout: three dropped POSTs exhaust the retries,
    /// the logout answers the transport failure, and `region.presence-logout`
    /// reports the exhaustion with the attempts it spent.
    #[tokio::test]
    async fn presence_logout_reports_the_exhausted_bound_after_three_transport_failures() {
        use std::sync::{Arc, Mutex};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let serving = tokio::spawn(async move {
            for _ in 0..3 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_request(&mut socket).await;
                seen.lock().unwrap().push(request);
                drop(socket);
            }
        });
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            PresenceClient::new(&base).logout(Uuid::from_u128(5)).await
        })
        .await
        .expect("an unbounded retry would hang here");
        assert!(matches!(result, Err(GridError::Http(_))), "{result:?}");
        // Assert on the recorded requests before awaiting the server: a
        // logout that stops early leaves the mock waiting for a connection
        // that never comes, and awaiting it would hang the mutant instead of
        // reddening it. The lock is block-scoped: clippy's await-holding-lock
        // follows the binding's scope, not the explicit drop, to the await.
        {
            let requests = requests.lock().unwrap();
            assert_eq!(requests.len(), 3, "the bound stops after three attempts");
        }
        serving.abort();
        let _ = serving.await;
        let report = ferroan_diag::render();
        assert!(
            report.contains(
                "limit region.presence-logout hard refuse configured=3 observed=3 route=presence"
            ),
            "{report}"
        );
    }

    /// A refused reply is the service's verdict, not a transport failure:
    /// `PresenceServerPostHandler.LogoutAgent` answers Failure exactly when
    /// the row is already absent, so the logout returns without a retry.
    #[tokio::test]
    async fn presence_logout_refusal_is_a_verdict_and_is_not_retried() {
        use std::sync::{Arc, Mutex};
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let app = axum::Router::new().fallback(move |body: String| {
            seen.lock().unwrap().push(body);
            async { "<ServerResponse><result>Failure</result></ServerResponse>" }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let session = Uuid::from_u128(6);
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            PresenceClient::new(&base).logout(session).await
        })
        .await
        .expect("a verdict returns without a retry");
        assert!(
            matches!(result, Err(GridError::Rejected { .. })),
            "{result:?}"
        );
        serving.abort();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 1, "a verdict is not retried");
        assert!(requests[0].contains("METHOD=logout"));
        assert!(requests[0].contains(&format!("SessionID={session}")));
    }

    #[tokio::test]
    async fn the_account_lookup_separates_a_failed_call_from_a_miss() {
        use std::collections::VecDeque;
        use std::sync::{Arc, Mutex};
        let scope = Uuid::from_u128(7);
        let agent = Uuid::from_u128(8);
        let replies = Arc::new(Mutex::new(VecDeque::<(u16, String)>::from([
            (
                200,
                "<ServerResponse><result type=\"List\"><FirstName>Ann</FirstName><LastName>Smith</LastName></result></ServerResponse>".into(),
            ),
            (200, "<ServerResponse><result>null</result></ServerResponse>".into()),
            (200, "<ServerResponse/>".into()),
            (200, "not XML".into()),
            (500, "<ServerResponse><result type=\"List\"/></ServerResponse>".into()),
        ])));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let app = axum::Router::new().route(
            "/accounts",
            axum::routing::post(move |body: String| {
                seen.lock().unwrap().push(body);
                let (status, reply) = replies.lock().unwrap().pop_front().unwrap();
                async move { (axum::http::StatusCode::from_u16(status).unwrap(), reply) }
            }),
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        assert!(matches!(
            account_name(&base, scope, agent).await,
            Ok(Some((first, last))) if first == "Ann" && last == "Smith"
        ));
        // C#'s `ParseXmlResponse` never throws: a null result, an empty reply
        // and garbage all hand `GetUserAccount` a null account, a miss that
        // Ferroan answers `Ok(None)` and its callers paint as Unknown/Unknown.
        assert!(matches!(account_name(&base, scope, agent).await, Ok(None)));
        assert!(matches!(account_name(&base, scope, agent).await, Ok(None)));
        assert!(matches!(account_name(&base, scope, agent).await, Ok(None)));
        // A non-2xx status is a failed call: `MakeRequest` throws, the C#
        // connector catches and logs it, and Ferroan returns the error.
        assert!(matches!(
            account_name(&base, scope, agent).await,
            Err(GridError::Http(ferroan_http::HttpError::Status {
                status: 500
            }))
        ));
        serving.abort();
        for request in requests.lock().unwrap().iter() {
            assert_eq!(
                request,
                &format!(
                    "VERSIONMIN=1&VERSIONMAX=1&METHOD=getaccount&ScopeID={scope}&UserID={agent}"
                )
            );
        }
        // A refused connection is the other half of a failed call.
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed = format!("http://{}", socket.local_addr().unwrap());
        drop(socket);
        assert!(matches!(
            account_name(&closed, scope, agent).await,
            Err(GridError::Http(ferroan_http::HttpError::Transport(_)))
        ));
    }

    /// Q485's facts read: the cells the pin's constructor reads, the field's
    /// zero for a missing or malformed one, and the failed call still `Err`
    /// as the name read's is.
    #[tokio::test]
    async fn the_account_facts_read_the_cells_and_default_the_unreadable_ones() {
        use std::collections::VecDeque;
        use std::sync::{Arc, Mutex};
        let scope = Uuid::from_u128(7);
        let agent = Uuid::from_u128(8);
        let replies = Arc::new(Mutex::new(VecDeque::<(u16, String)>::from([
            (
                200,
                "<ServerResponse><result type=\"List\"><FirstName>Ann</FirstName><LastName>Smith</LastName><Created>1000000000</Created><UserTitle>Manager</UserTitle><UserFlags>-8</UserFlags></result></ServerResponse>".into(),
            ),
            (200, "<ServerResponse><result type=\"List\"/></ServerResponse>".into()),
            (
                200,
                "<ServerResponse><result type=\"List\"><Created>soon</Created><UserFlags>twelve</UserFlags></result></ServerResponse>".into(),
            ),
            (500, "<ServerResponse><result type=\"List\"/></ServerResponse>".into()),
        ])));
        let app = axum::Router::new().route(
            "/accounts",
            axum::routing::post(move || {
                let (status, reply) = replies.lock().unwrap().pop_front().unwrap();
                async move { (axum::http::StatusCode::from_u16(status).unwrap(), reply) }
            }),
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let facts = |value: ferroan_scene::name_requests::AccountFacts| Some(value);
        assert_eq!(
            account_facts(&base, scope, agent).await.ok().flatten(),
            facts(ferroan_scene::name_requests::AccountFacts {
                first: "Ann".to_owned(),
                last: "Smith".to_owned(),
                created: 1_000_000_000,
                title: Some("Manager".to_owned()),
                flags: -8,
            })
        );
        // A result map without cells: the fields at their defaults, the keys
        // the constructor's `ContainsKey` guards never run for (126-153).
        assert_eq!(
            account_facts(&base, scope, agent).await.ok().flatten(),
            facts(ferroan_scene::name_requests::AccountFacts {
                first: String::new(),
                last: String::new(),
                created: 0,
                title: None,
                flags: 0,
            })
        );
        // A malformed integer: the pin's `Convert.ToInt32` throws (139-140,
        // 152-153) and the throw escapes the connector's try; Ferroan
        // defaults the cell, which `docs/found/Q485.md` records.
        assert_eq!(
            account_facts(&base, scope, agent).await.ok().flatten(),
            facts(ferroan_scene::name_requests::AccountFacts {
                first: String::new(),
                last: String::new(),
                created: 0,
                title: None,
                flags: 0,
            })
        );
        // A non-2xx status is the failed call for the facts read too.
        assert!(matches!(
            account_facts(&base, scope, agent).await,
            Err(GridError::Http(ferroan_http::HttpError::Status {
                status: 500
            }))
        ));
        serving.abort();
    }

    #[tokio::test]
    async fn user_exists_is_true_only_for_a_result_map() {
        use std::collections::VecDeque;
        use std::sync::{Arc, Mutex};
        let scope = Uuid::from_u128(7);
        let agent = Uuid::from_u128(8);
        let replies = Arc::new(Mutex::new(VecDeque::<(u16, String)>::from([
            (
                200,
                "<ServerResponse><result type=\"List\"><FirstName>Ann</FirstName></result></ServerResponse>".to_string(),
            ),
            (200, "<ServerResponse/>".to_string()),
            (500, "<ServerResponse><result>Success</result></ServerResponse>".to_string()),
        ])));
        let remaining = replies.clone();
        let app = axum::Router::new().route(
            "/accounts",
            axum::routing::post(move || {
                let (status, reply) = replies.lock().unwrap().pop_front().unwrap();
                async move { (axum::http::StatusCode::from_u16(status).unwrap(), reply) }
            }),
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        assert!(user_exists(&base, scope, agent).await);
        // A failed call is false here as in C#, where GetUserAccount returns
        // null and the caller's `!= null` check fails.
        assert!(!user_exists(&base, scope, agent).await);
        assert!(!user_exists(&base, scope, agent).await);
        serving.abort();
        // An empty service URI and the zero id never reach the wire.
        assert!(!user_exists("", scope, agent).await);
        assert!(!user_exists(&base, scope, Uuid::nil()).await);
        assert!(remaining.lock().unwrap().is_empty());
    }

    #[test]
    fn registration_and_deregistration_match_the_csharp_grid_capture() {
        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9000\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://192.0.2.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://192.0.2.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://192.0.2.1:8003\n\
             [Estates]\nDefaultEstateOwnerUUID=00000000-0000-4000-8000-000000000001\n\
             [Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-4000-8000-000000000002\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=192.0.2.1\n",
        )
        .unwrap();
        let mut config = RegionConfig::from_configs(&server, &regions).unwrap();
        // The captured process's generated secret has this fixture placeholder.
        config.region_secret = Uuid::parse_str("00000000-0000-4000-8000-000000000003").unwrap();
        assert_eq!(
            ferroan_http::build_query_string(&registration_fields(&config)).unwrap(),
            include_str!("../../../fixtures/region-login/register.request.txt"),
        );
        assert_eq!(
            ferroan_http::build_query_string(&deregistration_fields(config.id)).unwrap(),
            include_str!("../../../fixtures/region-login/deregister.request.txt"),
        );
        for reply in [
            include_str!("../../../fixtures/region-login/register.response.txt"),
            include_str!("../../../fixtures/region-login/deregister.response.txt"),
        ] {
            check_result(&ferroan_http::parse_xml_response(reply).unwrap()).unwrap();
        }
    }

    #[test]
    fn failed_or_malformed_grid_replies_never_report_registration_success() {
        for xml in [
            "<ServerResponse/>",
            "<ServerResponse><Result>unexpected</Result></ServerResponse>",
            "<ServerResponse><Result type=\"List\"><nested>Success</nested></Result></ServerResponse>",
        ] {
            assert!(check_result(&ferroan_http::parse_xml_response(xml).unwrap()).is_err());
        }
        let fields = ferroan_http::parse_xml_response("<ServerResponse><Result>Failure</Result><Message>Region overlaps another region</Message></ServerResponse>").unwrap();
        assert!(
            matches!(check_result(&fields), Err(GridError::Rejected { message }) if message == "Region overlaps another region")
        );
        let fields = ferroan_http::parse_xml_response(
            "<ServerResponse><Result>Success</Result></ServerResponse>",
        )
        .unwrap();
        assert!(check_result(&fields).is_ok());
    }

    fn status_fixture(caller: &str, status: u16) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../fixtures/http-status/{caller}-{status}.json"));
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// Serves one injected status and records the request body.
    async fn serve_injected(
        fixture: &serde_json::Value,
    ) -> (
        String,
        std::sync::Arc<std::sync::Mutex<String>>,
        tokio::task::JoinHandle<()>,
    ) {
        use std::sync::{Arc, Mutex};
        let status = fixture["injected_response"]["status"].as_u64().unwrap() as u16;
        let body = fixture["injected_response"]["body"]
            .as_str()
            .unwrap()
            .to_owned();
        let mime = fixture["injected_response"]["content_type"]
            .as_str()
            .unwrap()
            .to_owned();
        let seen = Arc::new(Mutex::new(String::new()));
        let record = seen.clone();
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, request: String| {
            let record = record.clone();
            let body = body.clone();
            let mime = mime.clone();
            async move {
                *record.lock().unwrap() = format!("{} {request}", uri.path());
                (
                    axum::http::StatusCode::from_u16(status).unwrap(),
                    [(axum::http::header::CONTENT_TYPE, mime)],
                    body,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (base, seen, serving)
    }

    fn assert_status_result(
        caller: &str,
        status: u16,
        accepted: bool,
        result: Result<(), GridError>,
    ) {
        match result {
            Ok(()) => assert!(accepted, "{caller} {status} accepted a result C# rejected"),
            Err(GridError::Http(ferroan_http::HttpError::Status { status: observed })) => {
                assert!(!accepted, "{caller} {status} rejected a result C# accepted");
                assert_eq!(observed, status, "{caller}");
            }
            other => panic!("{caller} {status}: {other:?}"),
        }
    }

    async fn each_status(caller: &str, mut call: impl AsyncFnMut(&str, u16, &serde_json::Value)) {
        for status in [200, 201, 302, 500] {
            let fixture = status_fixture(caller, status);
            assert_eq!(fixture["caller"], caller);
            assert_eq!(fixture["injected_response"]["status"], status);
            assert!(fixture["injected_response"]["location"].is_null());
            call(caller, status, &fixture).await;
        }
    }

    #[tokio::test]
    async fn grid_register_matches_csharp_checked_status() {
        each_status("grid-register", async |caller, status, fixture| {
            let (base, seen, serving) = serve_injected(fixture).await;
            let agent = "00000000-0000-4000-8000-000000000001";
            let region = "00000000-0000-4000-8000-000000000002";
            let server = ferroan_config::Config::parse(&format!(
                "[Network]\nhttp_listener_port=9000\nbind_ip_address=127.0.0.2\n\
                 [GridService]\nGridServerURI={base}\n\
                 [PresenceService]\nPresenceServerURI={base}\n\
                 [GridUserService]\nGridUserServerURI={base}\n\
                 [Estates]\nDefaultEstateOwnerUUID={agent}\n\
                 [Map]\nGenerateMaptiles=false\n"
            ))
            .unwrap();
            let regions = ferroan_config::Config::parse(&format!(
                "[Fixture Region]\nRegionUUID={region}\nLocation=1000,1000\n\
                 InternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=192.0.2.1\n"
            ))
            .unwrap();
            let result = GridClient::new(&RegionConfig::from_configs(&server, &regions).unwrap())
                .register(&RegionConfig::from_configs(&server, &regions).unwrap())
                .await;
            serving.abort();
            let recorded = seen.lock().unwrap().clone();
            assert!(recorded.starts_with("/grid "), "{recorded}");
            assert!(recorded.contains("METHOD=register"), "{recorded}");
            let accepted = fixture["outcome"]["accepted"].as_bool().unwrap();
            if accepted {
                assert_eq!(fixture["outcome"]["value"], "");
            } else {
                let value = fixture["outcome"]["value"].as_str().unwrap();
                assert!(
                    value.starts_with("Error communicating with the grid service at "),
                    "{value}"
                );
            }
            assert_status_result(caller, status, accepted, result);
        })
        .await;
    }

    #[tokio::test]
    async fn grid_deregister_matches_csharp_checked_status() {
        each_status("grid-deregister", async |caller, status, fixture| {
            let (base, seen, serving) = serve_injected(fixture).await;
            let region = "00000000-0000-4000-8000-000000000002".parse().unwrap();
            let server = ferroan_config::Config::parse(&format!(
                "[Network]\nhttp_listener_port=9000\nbind_ip_address=127.0.0.2\n\
                 [GridService]\nGridServerURI={base}\n\
                 [PresenceService]\nPresenceServerURI={base}\n\
                 [GridUserService]\nGridUserServerURI={base}\n\
                 [Estates]\nDefaultEstateOwnerUUID=00000000-0000-4000-8000-000000000001\n\
                 [Map]\nGenerateMaptiles=false\n"
            ))
            .unwrap();
            let regions = ferroan_config::Config::parse(
                "[Fixture Region]\nRegionUUID=00000000-0000-4000-8000-000000000002\n\
                 Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
                 ExternalHostName=192.0.2.1\n",
            )
            .unwrap();
            let result = GridClient::new(&RegionConfig::from_configs(&server, &regions).unwrap())
                .deregister(region)
                .await;
            serving.abort();
            assert_eq!(
                seen.lock().unwrap().as_str(),
                format!("/grid {}", fixture["request"]["body"].as_str().unwrap())
            );
            let accepted = fixture["outcome"]["accepted"].as_bool().unwrap();
            if accepted {
                assert_eq!(fixture["outcome"]["value"], true);
            } else {
                assert_eq!(fixture["outcome"]["value"], false);
            }
            assert_status_result(caller, status, accepted, result);
        })
        .await;
    }

    /// TB10. Grid register and deregister fixtures reject HTTP 302 and 500.
    /// Register's value is the connector's error string. Deregister's is false.
    #[test]
    fn csharp_make_post_request_rejects_grid_failure_status() {
        for caller in ["grid-register", "grid-deregister"] {
            for status in [302u16, 500] {
                let fixture = status_fixture(caller, status);
                let path = format!("fixtures/http-status/{caller}-{status}.json");
                assert_eq!(
                    fixture["outcome"]["accepted"], false,
                    "TB10: {path} still accepts a non-2xx status. Change crates/ferroan-region/src/grid.rs grid_form and FormStatusPolicy::Checked."
                );
                assert_eq!(fixture["injected_response"]["status"], status);
                assert!(fixture["injected_response"]["location"].is_null());
                if caller == "grid-register" {
                    let value = fixture["outcome"]["value"].as_str().unwrap();
                    assert!(
                        value.starts_with("Error communicating with the grid service at "),
                        "{path}: {value}"
                    );
                } else {
                    assert_eq!(fixture["outcome"]["value"], false, "{path}");
                }
            }
        }
    }

    #[tokio::test]
    async fn presence_getagent_matches_csharp_checked_status() {
        each_status("presence-getagent", async |caller, status, fixture| {
            let (base, seen, serving) = serve_injected(fixture).await;
            let agent = "00000000-0000-4000-8000-000000000001".parse().unwrap();
            let session = "00000000-0000-4000-8000-000000000004".parse().unwrap();
            let result = PresenceClient::new(&base).verify(agent, session).await;
            serving.abort();
            assert_eq!(
                seen.lock().unwrap().as_str(),
                format!("/presence {}", fixture["request"]["body"].as_str().unwrap())
            );
            let accepted = fixture["outcome"]["accepted"].as_bool().unwrap();
            match result {
                Ok(true) => assert!(accepted),
                Err(GridError::Http(ferroan_http::HttpError::Status { status: observed })) => {
                    assert!(!accepted);
                    assert!(fixture["outcome"]["value"].is_null());
                    assert_eq!(observed, status, "{caller}");
                }
                other => panic!("{caller} {status}: {other:?}"),
            }
        })
        .await;
    }

    #[tokio::test]
    async fn presence_getagents_matches_csharp_checked_status() {
        // `PresenceClient::get_agents` (317) is the caller, and this drives the
        // shared checked helper it comes through rather than the connector
        // itself: the fixture's recorded body is parsed and posted again, and
        // what is asserted is the status rule and the one row's shape. C# catches
        // the status failure and returns an empty array; a status error here is
        // that failure, not success. The connector's own query string is
        // asserted end to end in `main.rs`'s
        // `a_recorded_presence_packet_reaches_the_service_and_comes_back_as_the_recorded_notices`,
        // which sends a captured packet to a stub endpoint and reads the form
        // back — the mutation that turned `getagents` into `getagent` and left
        // this test green.
        each_status("presence-getagents", async |caller, status, fixture| {
            let (base, _seen, serving) = serve_injected(fixture).await;
            let fields =
                ferroan_http::parse_query_string(fixture["request"]["body"].as_str().unwrap())
                    .unwrap();
            let result = ferroan_http::post_form_with(
                &format!("{base}/presence"),
                &fields,
                ferroan_http::FormOptions::checked(
                    std::time::Duration::from_secs(5),
                    MAX_SERVICE_REPLY,
                ),
            )
            .await;
            serving.abort();
            let accepted = fixture["outcome"]["accepted"].as_bool().unwrap();
            match result {
                Ok(reply) => {
                    assert!(accepted, "{caller} {status}");
                    let Field::Map(presence) = &reply["presence0"] else {
                        panic!("{caller} {status}: {reply:?}");
                    };
                    assert_eq!(
                        presence.get("UserID"),
                        Some(&Field::Str("00000000-0000-4000-8000-000000000001".into()))
                    );
                }
                Err(ferroan_http::HttpError::Status { status: observed }) => {
                    assert!(!accepted);
                    assert_eq!(fixture["outcome"]["value"].as_array().unwrap().len(), 0);
                    assert_eq!(observed, status);
                }
                other => panic!("{caller} {status}: {other:?}"),
            }
        })
        .await;
    }

    #[tokio::test]
    async fn presence_logout_matches_csharp_checked_status() {
        each_status("presence-logout", async |caller, status, fixture| {
            let (base, seen, serving) = serve_injected(fixture).await;
            let session = "00000000-0000-4000-8000-000000000004".parse().unwrap();
            let result = PresenceClient::new(&base).logout(session).await;
            serving.abort();
            assert_eq!(
                seen.lock().unwrap().as_str(),
                format!("/presence {}", fixture["request"]["body"].as_str().unwrap())
            );
            assert_eq!(fixture["outcome"]["value"], fixture["outcome"]["accepted"]);
            assert_status_result(
                caller,
                status,
                fixture["outcome"]["accepted"].as_bool().unwrap(),
                result,
            );
        })
        .await;
    }

    #[tokio::test]
    async fn presence_report_matches_csharp_checked_status() {
        each_status("presence-report", async |caller, status, fixture| {
            let (base, seen, serving) = serve_injected(fixture).await;
            let session = "00000000-0000-4000-8000-000000000004".parse().unwrap();
            let region = "00000000-0000-4000-8000-000000000002".parse().unwrap();
            let result = PresenceClient::new(&base)
                .report_agent(session, region)
                .await;
            serving.abort();
            assert_eq!(
                seen.lock().unwrap().as_str(),
                format!("/presence {}", fixture["request"]["body"].as_str().unwrap())
            );
            assert_status_result(
                caller,
                status,
                fixture["outcome"]["value"].as_bool().unwrap(),
                result,
            );
        })
        .await;
    }

    #[tokio::test]
    async fn griduser_loggedout_matches_csharp_checked_status() {
        each_status("griduser-loggedout", async |caller, status, fixture| {
            let (base, seen, serving) = serve_injected(fixture).await;
            let agent = "00000000-0000-4000-8000-000000000001".parse().unwrap();
            let region = "00000000-0000-4000-8000-000000000002".parse().unwrap();
            let result = GridUserClient::new(&base)
                .logged_out(agent, region, [128., 128., 25.], [0.; 3])
                .await;
            serving.abort();
            assert_eq!(
                seen.lock().unwrap().as_str(),
                format!("/griduser {}", fixture["request"]["body"].as_str().unwrap())
            );
            assert_status_result(
                caller,
                status,
                fixture["outcome"]["value"].as_bool().unwrap(),
                result,
            );
        })
        .await;
    }

    #[tokio::test]
    async fn griduser_setposition_matches_csharp_checked_status() {
        each_status("griduser-setposition", async |caller, status, fixture| {
            let (base, seen, serving) = serve_injected(fixture).await;
            let agent = "00000000-0000-4000-8000-000000000001".parse().unwrap();
            let region = "00000000-0000-4000-8000-000000000002".parse().unwrap();
            let result = GridUserClient::new(&base)
                .set_last_position(agent, region, [128., 128., 25.], [0.; 3])
                .await;
            serving.abort();
            assert_eq!(
                seen.lock().unwrap().as_str(),
                format!("/griduser {}", fixture["request"]["body"].as_str().unwrap())
            );
            assert_status_result(
                caller,
                status,
                fixture["outcome"]["value"].as_bool().unwrap(),
                result,
            );
        })
        .await;
    }

    /// The `sethome` form against the bytes the pin's connector was captured
    /// sending. `fixtures/http-status/griduser-setposition-200.json` is the HTTP
    /// oracle's capture of `SetLastPosition` over its loopback responder, and
    /// `SetHome` and `SetLastPosition` reach the connector's same `Set`
    /// (`GridUserServicesConnector.cs` 165-170), so the two forms differ in the
    /// method cell and the identifier cell and nowhere else. The arguments here
    /// are the capture's own, so any third cell that differs is a field this
    /// crate invented, dropped or reordered. A resident's identifier is the bare
    /// uuid `GetUserUUI` answers (`UserManagementModule.cs` 968-987); a
    /// visitor's is the three-cell universal identifier, whose `;` the pin's
    /// encoder escapes and whose space becomes `+`.
    #[tokio::test]
    async fn sethome_sends_the_pins_four_fields_and_no_placeholder_identity() {
        use std::sync::{Arc, Mutex};
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            seen.lock().unwrap().push((uri.path().to_owned(), body));
            async { "<ServerResponse><result>Success</result></ServerResponse>" }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let region = "00000000-0000-4000-8000-000000000002".parse().unwrap();
        let resident = "00000000-0000-4000-8000-000000000001";
        let visitor = format!("{resident};hg.example.test;Uxi Visitor");
        for user_id in [resident, visitor.as_str()] {
            GridUserClient::new(&format!("{base}/"))
                .set_home(user_id, region, [128., 128., 25.], [0.; 3])
                .await
                .unwrap();
        }
        serving.abort();
        let captured: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/http-status/griduser-setposition-200.json"
        ))
        .unwrap();
        let sibling = captured["request"]["body"].as_str().unwrap();
        assert!(sibling.contains("METHOD=setposition&"));
        let sethome = sibling.replace("METHOD=setposition&", "METHOD=sethome&");
        let identifier = format!("&UserID={resident}&");
        assert_eq!(sethome.matches(&identifier).count(), 1);
        let visitor_body = sethome.replace(
            &identifier,
            &format!("&UserID={resident}%3bhg.example.test%3bUxi+Visitor&"),
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0], ("/griduser".to_owned(), sethome));
        assert_eq!(requests[1], ("/griduser".to_owned(), visitor_body));
        for (_, body) in requests.iter() {
            assert!(
                !body.contains("HomeID"),
                "the connector's Set writes RegionID, and HomeID is the service's parameter name"
            );
            assert!(
                !body.contains("00000000-0000-0000-0000-000000000000"),
                "no placeholder identity reaches the wire"
            );
        }
    }

    #[tokio::test]
    async fn griduser_getgriduserinfo_matches_csharp_checked_status() {
        each_status(
            "griduser-getgriduserinfo",
            async |caller, status, fixture| {
                let (base, seen, serving) = serve_injected(fixture).await;
                let agent = "00000000-0000-4000-8000-000000000001".parse().unwrap();
                let result = GridUserClient::new(&base).location(agent).await;
                serving.abort();
                assert_eq!(
                    seen.lock().unwrap().as_str(),
                    format!("/griduser {}", fixture["request"]["body"].as_str().unwrap())
                );
                let accepted = fixture["outcome"]["accepted"].as_bool().unwrap();
                match result {
                    Ok(Some(location)) => {
                        assert!(accepted, "{caller}");
                        assert!(location.online);
                        assert_eq!(
                            location.region_id,
                            "00000000-0000-4000-8000-000000000002"
                                .parse::<Uuid>()
                                .unwrap()
                        );
                        assert_eq!(location.position, [128., 128., 25.]);
                    }
                    Err(GridError::Http(ferroan_http::HttpError::Status { status: observed })) => {
                        assert!(!accepted);
                        assert!(fixture["outcome"]["value"].is_null());
                        assert_eq!(observed, status, "{caller}");
                    }
                    Ok(None) => {
                        panic!("{caller} {status}: C# returned a user and Rust returned none")
                    }
                    Err(error) => panic!("{caller} {status}: {error}"),
                }
            },
        )
        .await;
    }

    #[tokio::test]
    async fn region_by_position_reads_a_result_map_and_ignores_a_miss() {
        use std::sync::{Arc, Mutex};
        let seen = Arc::new(Mutex::new(String::new()));
        let recorded = Arc::clone(&seen);
        let region_id = Uuid::from_u128(7);
        let mut region = FieldMap::new();
        for (key, value) in [
            ("uuid", region_id.to_string()),
            ("locX", "256".to_string()),
            ("locY", "512".to_string()),
            ("sizeX", "256".to_string()),
            ("regionName", "Neighbour".to_string()),
            ("serverIP", "127.0.0.1".to_string()),
            ("serverPort", "9100".to_string()),
            ("serverURI", "http://127.0.0.1:9200".to_string()),
            ("regionSecret", "do-not-keep".to_string()),
        ] {
            region.insert(key.to_owned(), Field::Str(value));
        }
        let mut ok = FieldMap::new();
        ok.insert("result".to_owned(), Field::Map(region));
        let ok_xml = ferroan_http::build_xml_response(&ok).unwrap();
        let mut missing = FieldMap::new();
        missing.insert("result".to_owned(), Field::Str("null".to_owned()));
        let missing_xml = ferroan_http::build_xml_response(&missing).unwrap();
        let mut bad = FieldMap::new();
        let mut bad_region = FieldMap::new();
        bad_region.insert("uuid".to_owned(), Field::Str(region_id.to_string()));
        bad_region.insert("sizeX".to_owned(), Field::Str("nope".to_owned()));
        bad.insert("result".to_owned(), Field::Map(bad_region));
        let bad_xml = ferroan_http::build_xml_response(&bad).unwrap();
        let bodies = Arc::new(Mutex::new(vec![ok_xml, missing_xml, bad_xml]));
        let queued = Arc::clone(&bodies);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            *recorded.lock().unwrap() = format!("{} {body}", uri.path());
            let next = queued.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridClient {
            endpoint: format!("{base}/grid"),
        };
        let scope = Uuid::from_u128(3);
        let found = client.region_by_position(scope, 256, 512).await.unwrap();
        let request = seen.lock().unwrap().clone();
        assert!(request.starts_with("/grid "), "{request}");
        assert!(request.contains(&format!("SCOPEID={scope}")), "{request}");
        assert!(request.contains("X=256"), "{request}");
        assert!(request.contains("Y=512"), "{request}");
        assert!(
            request.contains("METHOD=get_region_by_position"),
            "{request}"
        );
        let scope_at = request.find("SCOPEID=").unwrap();
        let x_at = request.find("X=").unwrap();
        let y_at = request.find("Y=").unwrap();
        let method_at = request.find("METHOD=").unwrap();
        assert!(scope_at < x_at && x_at < y_at && y_at < method_at);
        assert_eq!(
            found,
            Some(LocatedRegion {
                region_id,
                name: "Neighbour".to_string(),
                loc_x: 256,
                loc_y: 512,
                size_x: 256,
                size_y: 256,
                server_uri: "http://127.0.0.1:9200/".to_string(),
                endpoint: "127.0.0.1:9100".parse().unwrap(),
            })
        );
        assert!(
            client
                .region_by_position(scope, 1, 2)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            client
                .region_by_position(scope, 1, 2)
                .await
                .unwrap()
                .is_none()
        );
        serving.abort();
    }

    /// The create flow's own home read and its default-region walk, each of
    /// which takes the `uuid` cell the `GridRegion` kvp constructor reads
    /// RegionID from (`IGridService.cs` 328-329). That constructor's acceptance
    /// is probed over 78 spellings and ported by
    /// [`ferroan_services::groups::omv_uuid_ctor`]
    /// (`crates/ferroan-services/src/groups/model.rs` 400-417, 426);
    /// `Uuid::parse_str` answers a **different set in both directions** on this
    /// cell — it reads the braced spelling the constructor throws on, and it
    /// refuses the space-padded spelling the constructor takes — so a client
    /// that used it would home an account on an id the pin's home falls back
    /// from, and carry a default id the connector's answer does not. The two
    /// distinguishing spellings are below, each beside a text both readers
    /// refuse, and the walk's three faces are the list's, the throw's and the
    /// missing cell's.
    #[tokio::test]
    async fn the_home_read_refuses_the_uuid_spellings_the_constructor_throws_on() {
        use std::sync::{Arc, Mutex};
        let recorded = Arc::new(Mutex::new(String::new()));
        let seen = Arc::clone(&recorded);
        let home = Uuid::from_u128(0x3333_3333_4444_4555_8666_7777_7777_7777);
        let default = Uuid::from_u128(0x6666_6666_7777_4666_8888_9999_9999_9999);
        let braced = format!("{{{home}}}");
        let padded = format!(" {home} ");
        // Sixteen characters: fewer than the constructor's 32, so both readers
        // refuse it and the refusal face is not the braced one.
        let short = "3333333344444555";

        // One `result` map per face of `region_id_by_position`'s read: the
        // dashed id, the braced cell the constructor throws on, the padded cell
        // it takes, a text both refuse, and a map with no `uuid` at all.
        let mut bodies = Vec::new();
        for uuid in [
            Some(home.to_string()),
            Some(braced),
            Some(padded),
            Some(short.to_owned()),
            None,
        ] {
            let mut region = FieldMap::new();
            if let Some(text) = uuid {
                region.insert("uuid".to_owned(), Field::Str(text));
            }
            let mut reply = FieldMap::new();
            reply.insert("result".to_owned(), Field::Map(region));
            bodies.push(ferroan_http::build_xml_response(&reply).unwrap());
        }
        // Then two top-level maps per face of `default_region_ids`' walk: a
        // second region's dashed id, its braced cell, and no cell at all.
        for second in [
            Some(default.to_string()),
            Some(format!("{{{default}}}")),
            None,
        ] {
            let mut first = FieldMap::new();
            first.insert("uuid".to_owned(), Field::Str(home.to_string()));
            let mut tail = FieldMap::new();
            if let Some(text) = second {
                tail.insert("uuid".to_owned(), Field::Str(text));
            }
            let mut reply = FieldMap::new();
            reply.insert("alpha".to_owned(), Field::Map(first));
            reply.insert("beta".to_owned(), Field::Map(tail));
            bodies.push(ferroan_http::build_xml_response(&reply).unwrap());
        }

        let queued = Arc::new(Mutex::new(bodies));
        let next = Arc::clone(&queued);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            *seen.lock().unwrap() = format!("{} {body}", uri.path());
            let xml = next.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    xml,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridClient {
            endpoint: format!("{base}/grid"),
        };
        let scope = Uuid::nil();

        // The five `result` faces, in the order the bodies are queued.
        assert_eq!(
            client
                .region_id_by_position(scope, 256_000, 256_000)
                .await
                .unwrap(),
            Some(home),
            "the dashed cell the constructor takes"
        );
        assert_eq!(
            client
                .region_id_by_position(scope, 256_000, 256_000)
                .await
                .unwrap(),
            None,
            "the braced cell the constructor throws on is the connector's null"
        );
        assert_eq!(
            client
                .region_id_by_position(scope, 256_000, 256_000)
                .await
                .unwrap(),
            Some(home),
            "the space-padded cell the constructor takes"
        );
        assert_eq!(
            client
                .region_id_by_position(scope, 256_000, 256_000)
                .await
                .unwrap(),
            None,
            "a text of fewer than 32 characters"
        );
        assert_eq!(
            client
                .region_id_by_position(scope, 256_000, 256_000)
                .await
                .unwrap(),
            Some(Uuid::nil()),
            "a region whose RegionID the constructor leaves at UUID.Zero"
        );

        // The three walk faces. The braced one throws out of the pin's walk, so
        // the connector's catch answers the empty list and not a shorter one.
        assert_eq!(
            client.default_region_ids(scope).await.unwrap(),
            vec![home, default],
            "two dashed cells, in the reply's order"
        );
        assert_eq!(
            client.default_region_ids(scope).await.unwrap(),
            Vec::<Uuid>::new(),
            "the throw empties the whole list"
        );
        assert_eq!(
            client.default_region_ids(scope).await.unwrap(),
            vec![home, Uuid::nil()],
            "a region left at UUID.Zero keeps its place"
        );

        let request = recorded.lock().unwrap().clone();
        assert!(request.starts_with("/grid "), "{request}");
        assert!(request.contains("METHOD=get_default_regions"), "{request}");
        assert!(request.contains(&format!("SCOPEID={scope}")), "{request}");
        serving.abort();
    }

    /// `GetGridUserInfo`'s `Home*` read behind `TeleportHome` (1722): the
    /// form the connector posts, the fields read back out of the map the
    /// pin's `TryParse` reads (IGridUserService.cs 58-63), and the null leg
    /// the module answers "Your home region not found" (1728).
    #[tokio::test]
    async fn home_reads_the_stored_fields_and_a_miss_is_none() {
        use std::sync::{Arc, Mutex};
        let seen = Arc::new(Mutex::new(String::new()));
        let recorded = Arc::clone(&seen);
        let mut info = FieldMap::new();
        info.insert(
            "HomeRegionID".to_owned(),
            Field::Str("00000000-0000-4000-8000-000000000003".to_owned()),
        );
        info.insert(
            "HomePosition".to_owned(),
            Field::Str("<128, 256, 30>".to_owned()),
        );
        info.insert("HomeLookAt".to_owned(), Field::Str("<0, 0, 0>".to_owned()));
        let mut ok = FieldMap::new();
        ok.insert("result".to_owned(), Field::Map(info));
        let ok_xml = ferroan_http::build_xml_response(&ok).unwrap();
        let mut missing = FieldMap::new();
        missing.insert("result".to_owned(), Field::Str("null".to_owned()));
        let missing_xml = ferroan_http::build_xml_response(&missing).unwrap();
        // The `HomeRegionID` cell under the pin's `UUID.TryParse`
        // (IGridUserService.cs 58-59) in the three spellings that tell the
        // rule apart: the braced and `urn:uuid:` cells are ones it refuses,
        // and ASCII space padding is one it trims — the tab probe in
        // tools/grid-oracle/MysqlCross.cs measures the padding, and a tab
        // fails like the garbage cell. The same acceptance `image()` reads
        // the sibling texture cells through.
        let row_xml = |home_region_id: &str| {
            let mut info = FieldMap::new();
            info.insert(
                "HomeRegionID".to_owned(),
                Field::Str(home_region_id.to_owned()),
            );
            let mut map = FieldMap::new();
            map.insert("result".to_owned(), Field::Map(info));
            ferroan_http::build_xml_response(&map).unwrap()
        };
        let bodies = Arc::new(Mutex::new(vec![
            ok_xml,
            row_xml("{00000000-0000-4000-8000-000000000003}"),
            row_xml("urn:uuid:00000000-0000-4000-8000-000000000003"),
            row_xml("  00000000-0000-4000-8000-000000000003  "),
            missing_xml,
        ]));
        let queued = Arc::clone(&bodies);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            *recorded.lock().unwrap() = format!("{} {body}", uri.path());
            let next = queued.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridUserClient {
            endpoint: format!("{base}/griduser"),
        };
        let agent = Uuid::from_u128(11);
        let home = client.home(agent).await.unwrap();
        let request = seen.lock().unwrap().clone();
        assert!(request.starts_with("/griduser "), "{request}");
        assert!(request.contains(&format!("UserID={agent}")), "{request}");
        assert!(request.contains("METHOD=getgriduserinfo"), "{request}");
        let home = home.expect("a home row");
        assert_eq!(
            home.region_id,
            "00000000-0000-4000-8000-000000000003"
                .parse::<Uuid>()
                .unwrap()
        );
        assert_eq!(home.position, [128., 256., 30.]);
        assert_eq!(home.look_at, [0.; 3]);
        // The refused spellings leave the cell at zero — the "Home set not"
        // leg the module answers (1738).
        assert_eq!(
            client.home(agent).await.unwrap().unwrap().region_id,
            Uuid::nil(),
            "a braced cell reads zero"
        );
        assert_eq!(
            client.home(agent).await.unwrap().unwrap().region_id,
            Uuid::nil(),
            "a `urn:uuid:` cell reads zero"
        );
        // The padding is what `UUID.TryParse` trims and what a bare
        // `Uuid::parse_str` refuses: the padded cell reads with its real
        // id, and that is the difference between the two rules.
        assert_eq!(
            client.home(agent).await.unwrap().unwrap().region_id,
            "00000000-0000-4000-8000-000000000003"
                .parse::<Uuid>()
                .unwrap()
        );
        assert!(client.home(agent).await.unwrap().is_none());
        serving.abort();
    }

    /// `GetRegionByUUID` behind `TeleportHome`'s home lookup (1742): the form
    /// the connector posts with the pin's `UUID.Zero` scope, the handle
    /// packed from `locX`/`locY` (`UIntsToLong`, IGridService.cs 496-499),
    /// and the miss leg the module answers "Home region not found" (1749). A
    /// `locX` the constructor's `Convert.ToInt32` throws on is the same miss.
    #[tokio::test]
    async fn region_handle_by_uuid_packs_the_handle_and_ignores_a_miss() {
        use std::sync::{Arc, Mutex};
        let seen = Arc::new(Mutex::new(String::new()));
        let recorded = Arc::clone(&seen);
        let region_id = Uuid::from_u128(7);
        let mut region = FieldMap::new();
        region.insert("uuid".to_owned(), Field::Str(region_id.to_string()));
        region.insert("locX".to_owned(), Field::Str("256".to_owned()));
        region.insert("locY".to_owned(), Field::Str("512".to_owned()));
        let mut ok = FieldMap::new();
        ok.insert("result".to_owned(), Field::Map(region));
        let ok_xml = ferroan_http::build_xml_response(&ok).unwrap();
        let mut missing = FieldMap::new();
        missing.insert("result".to_owned(), Field::Str("null".to_owned()));
        let missing_xml = ferroan_http::build_xml_response(&missing).unwrap();
        let mut bad = FieldMap::new();
        let mut bad_region = FieldMap::new();
        bad_region.insert("uuid".to_owned(), Field::Str(region_id.to_string()));
        bad_region.insert("locX".to_owned(), Field::Str("nope".to_owned()));
        bad.insert("result".to_owned(), Field::Map(bad_region));
        let bad_xml = ferroan_http::build_xml_response(&bad).unwrap();
        let bodies = Arc::new(Mutex::new(vec![ok_xml, missing_xml, bad_xml]));
        let queued = Arc::clone(&bodies);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            *recorded.lock().unwrap() = format!("{} {body}", uri.path());
            let next = queued.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridClient {
            endpoint: format!("{base}/grid"),
        };
        let scope = Uuid::nil();
        let handle = client
            .region_handle_by_uuid(scope, region_id)
            .await
            .unwrap();
        let request = seen.lock().unwrap().clone();
        assert!(request.starts_with("/grid "), "{request}");
        assert!(request.contains(&format!("SCOPEID={scope}")), "{request}");
        assert!(
            request.contains(&format!("REGIONID={region_id}")),
            "{request}"
        );
        assert!(request.contains("METHOD=get_region_by_uuid"), "{request}");
        let scope_at = request.find("SCOPEID=").unwrap();
        let region_at = request.find("REGIONID=").unwrap();
        let method_at = request.find("METHOD=").unwrap();
        assert!(scope_at < region_at && region_at < method_at);
        assert_eq!(handle, Some((256u64 << 32) | 512));
        assert!(
            client
                .region_handle_by_uuid(scope, region_id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            client
                .region_handle_by_uuid(scope, region_id)
                .await
                .unwrap()
                .is_none()
        );
        serving.abort();
    }

    /// `GetRegionByName` behind `Scene.RequestTeleportLocation`'s name
    /// overload (`Scene.cs` 5402-5419 at Pin10), driven through the production
    /// [`GridNameSource`] and not the client alone: the handle is packed from
    /// the reply's world location the way `GridRegion.RegionHandle` derives it
    /// (`Util.UIntsToLong`, IGridService.cs 496-499), a reply the grid answers
    /// at world location (0, 0) packs to **zero** and is refused the same way
    /// the null region is — the pin's own zero-handle test at 5411, which a
    /// null-only test would not reach — a negative wire cell wraps through the
    /// `(uint)` cast rather than panicking or saturating, and a `result` that
    /// is not a map is no region.
    #[tokio::test]
    async fn grid_name_source_packs_the_handle_and_refuses_zero_and_a_miss() {
        use std::sync::{Arc, Mutex};
        let uuid = Field::Str("dddddddd-dddd-4000-8000-000000000001".to_owned());
        let region_at = |x: &str, y: &str| {
            let mut region = FieldMap::new();
            region.insert("uuid".to_owned(), uuid.clone());
            region.insert("locX".to_owned(), Field::Str(x.to_owned()));
            region.insert("locY".to_owned(), Field::Str(y.to_owned()));
            let mut ok = FieldMap::new();
            ok.insert("result".to_owned(), Field::Map(region));
            ferroan_http::build_xml_response(&ok).unwrap()
        };
        let bodies = Arc::new(Mutex::new(vec![
            region_at("256", "512"),
            region_at("0", "0"),
            region_at("-1", "512"),
            {
                let mut missing = FieldMap::new();
                missing.insert("result".to_owned(), Field::Str("null".to_owned()));
                ferroan_http::build_xml_response(&missing).unwrap()
            },
        ]));
        let queued = Arc::clone(&bodies);
        let seen = Arc::new(Mutex::new(String::new()));
        let recorded = Arc::clone(&seen);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            *recorded.lock().unwrap() = format!("{} {body}", uri.path());
            let next = queued.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let source = GridNameSource {
            grid: GridClient {
                endpoint: format!("{base}/grid"),
            },
        };
        let scope = Uuid::from_u128(9);

        assert_eq!(
            source
                .region_handle_by_name(scope, "Neighbour Region")
                .await,
            TeleportNameOutcome::Found((256u64 << 32) | 512),
            "the handle is the reply's world location, packed"
        );
        let request = seen.lock().unwrap().clone();
        assert!(request.starts_with("/grid "), "{request}");
        assert!(request.contains(&format!("SCOPEID={scope}")), "{request}");
        // The form's own encoding of the space, which is what the grid store
        // reads back as a LIKE pattern (`GridServerPostHandler.cs`).
        assert!(request.contains("NAME=Neighbour+Region"), "{request}");
        assert!(request.contains("METHOD=get_region_by_name"), "{request}");
        let scope_at = request.find("SCOPEID=").unwrap();
        let name_at = request.find("NAME=").unwrap();
        let method_at = request.find("METHOD=").unwrap();
        assert!(scope_at < name_at && name_at < method_at);

        assert_eq!(
            source.region_handle_by_name(scope, "At The Origin").await,
            TeleportNameOutcome::NotFound,
            "a region the grid answers at (0, 0) packs to the zero handle"
        );
        assert_eq!(
            source.region_handle_by_name(scope, "Wrapped").await,
            TeleportNameOutcome::Found(((u32::MAX as u64) << 32) | 512),
            "a negative cell wraps through the cast the pin's does"
        );
        assert_eq!(
            source.region_handle_by_name(scope, "NoSuchRegion").await,
            TeleportNameOutcome::NotFound,
            "a `result` that is not a map is no region"
        );
        serving.abort();
    }

    /// A `MakeWriter` collecting everything the subscriber formats, as
    /// `terrain_save`'s capture does, so the failed home read's line is an
    /// observed fact rather than a timing claim.
    #[derive(Clone)]
    struct CapturedLines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// The pin's three `TeleportHome` refusals and its found answer, mapped
    /// from the two connector reads (1722-1753): a null user, a zero home
    /// region, a missing home region, the packed handle, and a failed read —
    /// the case where C#'s exception kills the script and sends no packet,
    /// and the one the home read logs.
    #[tokio::test]
    async fn grid_home_source_maps_the_pins_three_refusals() {
        use std::sync::{Arc, Mutex};
        let seen = Arc::new(Mutex::new(String::new()));
        let recorded = Arc::clone(&seen);
        let bodies = Arc::new(Mutex::new(Vec::<String>::new()));
        let queued = Arc::clone(&bodies);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            *recorded.lock().unwrap() = format!("{} {body}", uri.path());
            let next = queued.lock().unwrap().remove(0);
            // The failed read is a non-2xx: `MakeRequest`'s
            // `EnsureSuccessStatusCode` throws on it, which is the exception
            // TeleportHome lets kill the script (WebUtil.cs, and this module's
            // `service_form` note).
            let status = if next == "error" {
                axum::http::StatusCode::INTERNAL_SERVER_ERROR
            } else {
                axum::http::StatusCode::OK
            };
            async move {
                (
                    status,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let source = GridHomeSource {
            grid_user: GridUserClient {
                endpoint: format!("{base}/griduser"),
            },
            grid: GridClient {
                endpoint: format!("{base}/grid"),
            },
        };
        // This thread's default subscriber, set before the reads run: the
        // current-thread runtime polls `home` here, so the failed read's
        // warn! reaches this capture. A thread-local install rather than a
        // global one, so it stays out of the binary's other tests.
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let capture = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(capture);
        let agent = Uuid::from_u128(11);
        let home_id = Uuid::from_u128(3);
        let user_row = |region: Uuid| {
            let mut info = FieldMap::new();
            info.insert("HomeRegionID".to_owned(), Field::Str(region.to_string()));
            info.insert(
                "HomePosition".to_owned(),
                Field::Str("<128, 256, 30>".to_owned()),
            );
            info.insert("HomeLookAt".to_owned(), Field::Str("<1, 0, 0>".to_owned()));
            let mut row = FieldMap::new();
            row.insert("result".to_owned(), Field::Map(info));
            ferroan_http::build_xml_response(&row).unwrap()
        };
        let null_xml = {
            let mut null = FieldMap::new();
            null.insert("result".to_owned(), Field::Str("null".to_owned()));
            ferroan_http::build_xml_response(&null).unwrap()
        };

        // No GridUser row: "Your home region not found" (1728).
        bodies.lock().unwrap().push(null_xml.clone());
        assert_eq!(source.home(agent).await, HomeOutcome::NoUser);

        // `HomeRegionID.IsZero()`: "Home set not" (1738).
        bodies.lock().unwrap().push(user_row(Uuid::nil()));
        assert_eq!(source.home(agent).await, HomeOutcome::NoHomeSet);

        // The home region is not on the grid: "Home region not found" (1749).
        bodies.lock().unwrap().push(user_row(home_id));
        bodies.lock().unwrap().push(null_xml);
        assert_eq!(source.home(agent).await, HomeOutcome::NoRegion);

        // Both reads answer: the packed handle and the stored pose (1753-1754).
        bodies.lock().unwrap().push(user_row(home_id));
        let mut region = FieldMap::new();
        region.insert("locX".to_owned(), Field::Str("256".to_owned()));
        region.insert("locY".to_owned(), Field::Str("512".to_owned()));
        let mut row = FieldMap::new();
        row.insert("result".to_owned(), Field::Map(region));
        bodies
            .lock()
            .unwrap()
            .push(ferroan_http::build_xml_response(&row).unwrap());
        assert_eq!(
            source.home(agent).await,
            HomeOutcome::Found(HomeInfo {
                handle: (256u64 << 32) | 512,
                position: [128., 256., 30.],
                look_at: [1., 0., 0.],
            })
        );

        // A failed read on the user leg. The pin's connector answers a transport
        // failure with null (`GridUserServicesConnector.cs` 240), which is what
        // 1723's `uinfo == null` tests, so the circuit tells the viewer 1728's
        // sentence and the read is named here rather than on the wire. The
        // error is logged the way the pin's connector exception surfaces where
        // the script engine logs it, so an operator-triggered home teleport that
        // cannot reach the grid leaves this line naming the agent and the read.
        bodies.lock().unwrap().push("error".to_owned());
        assert_eq!(
            source.home(agent).await,
            HomeOutcome::Failed(HomeFailedRead::UserInfo)
        );
        let logged = String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8");
        assert!(
            logged.contains("grid user home read failed"),
            "the failed GridUser home read is logged; captured:\n{logged}"
        );
        assert!(
            logged.contains(&agent.to_string()),
            "the log line names the agent; captured:\n{logged}"
        );

        // The second read's transport failure logs its own line: the home
        // user resolves, the region-handle read does not. Its null is what
        // 1743's `regionInfo == null` tests, so the circuit tells the viewer
        // 1749's sentence and not 1728's — the stage is the difference the
        // region's log keeps and the wire does not.
        bodies.lock().unwrap().push(user_row(home_id));
        bodies.lock().unwrap().push("error".to_owned());
        assert_eq!(
            source.home(agent).await,
            HomeOutcome::Failed(HomeFailedRead::Region)
        );
        let logged = String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8");
        assert!(
            logged.contains("grid region-handle read failed"),
            "the failed region-handle read is logged; captured:\n{logged}"
        );

        serving.abort();
    }

    /// `GetRegionByUUID` behind `EntityTransferModule.RequestTeleportLandmark`
    /// (`EntityTransferModule.cs` 1643-1668 at Pin10), driven through the
    /// production [`GridLandmarkSource`] and not the client alone: the handle
    /// is packed from the reply's world location the way `GridRegion.RegionHandle`
    /// derives it (`Util.UIntsToLong`, `IGridService.cs` 496-499), the
    /// rectangle the landmark's position is reduced against rides beside it
    /// (337-345) with the reader's own default where the reply carries none, a
    /// `result` that is not a map is the connector's null (229-248) and the
    /// module's miss (1653-1657), and a transport failure is
    /// [`LandmarkRegionOutcome::Failed`] with a line in the log naming the
    /// region.
    ///
    /// Two of these are the landmark leg's own and not the name leg's. The
    /// scope posted is `UUID.Zero` because 1652 passes it and not the scope a
    /// caller holds. And a reply at world location (0, 0) answers **Found**
    /// with the zero handle: the pin's name overload tests `regionHandle == 0`
    /// and sends its own sentence (`Scene.cs` 5412-5417), while the landmark
    /// leg reaches the *handle* overload (1662, 1666 into 5430-5451), which
    /// tests no handle at all. Refusing the zero handle here would answer
    /// "Landmark region not found" for a region the pin teleports to.
    ///
    /// One case is a divergence and is asserted as one: a negative `locX`,
    /// which the pin keeps as a signed int and wraps into the handle, is this
    /// reader's miss. See the assertion for which two readers disagree and why
    /// the fix is not taken here.
    #[tokio::test]
    async fn grid_landmark_source_packs_the_handle_and_the_rectangle() {
        use std::sync::{Arc, Mutex};
        let uuid = Field::Str("eeeeeeee-eeee-4000-8000-000000000002".to_owned());
        // The handler answers `rinfo.ToKeyValuePairs()` (`IGridService.cs`
        // 411-438), which always carries `serverIP` and `serverPort`; a cell
        // passed as `None` is one this reader defaults.
        let region_row = |cells: &[(&str, Option<&str>)]| {
            let mut region = FieldMap::new();
            region.insert("uuid".to_owned(), uuid.clone());
            for (key, value) in cells {
                if let Some(value) = value {
                    region.insert((*key).to_owned(), Field::Str((*value).to_owned()));
                }
            }
            let mut ok = FieldMap::new();
            ok.insert("result".to_owned(), Field::Map(region));
            ferroan_http::build_xml_response(&ok).unwrap()
        };
        let null_xml = {
            let mut null = FieldMap::new();
            null.insert("result".to_owned(), Field::Str("null".to_owned()));
            ferroan_http::build_xml_response(&null).unwrap()
        };
        let bodies = Arc::new(Mutex::new(vec![
            region_row(&[
                ("locX", Some("256")),
                ("locY", Some("512")),
                ("sizeX", Some("256")),
                ("sizeY", Some("512")),
                ("serverIP", Some("127.0.0.1")),
                ("serverPort", Some("8002")),
            ]),
            null_xml,
            "error".to_owned(),
            region_row(&[
                ("locX", Some("0")),
                ("locY", Some("0")),
                ("sizeX", Some("256")),
                ("sizeY", Some("256")),
                ("serverIP", Some("127.0.0.1")),
                ("serverPort", Some("8002")),
            ]),
            region_row(&[
                ("locX", Some("-1")),
                ("locY", Some("512")),
                ("sizeX", Some("256")),
                ("sizeY", Some("256")),
                ("serverIP", Some("127.0.0.1")),
                ("serverPort", Some("8002")),
            ]),
            // No `sizeX` and no `sizeY`: `parse_located`'s own defaults, the
            // cells a hand-built reply can omit. The pin's kvp constructor
            // reaches the same 256 for `sizeX` (`IGridService.cs` 339-340) and,
            // through the `sizeY` else-branch's typo recorded as TB303, leaves
            // `RegionSizeY` at its field default rather than setting it — so
            // this case pins Ferroan's reader and not the pin's.
            region_row(&[("locX", Some("256")), ("locY", Some("512"))]),
        ]));
        let queued = Arc::clone(&bodies);
        let seen = Arc::new(Mutex::new(String::new()));
        let recorded = Arc::clone(&seen);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            *recorded.lock().unwrap() = format!("{} {body}", uri.path());
            let next = queued.lock().unwrap().remove(0);
            // The failed read is a non-2xx, which `MakePostRequest`'s status
            // check turns into the error the connector's catch answers null for
            // (GridServicesConnector.cs 231, 243-246).
            let status = if next == "error" {
                axum::http::StatusCode::INTERNAL_SERVER_ERROR
            } else {
                axum::http::StatusCode::OK
            };
            async move {
                (
                    status,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let source = GridLandmarkSource {
            grid: GridClient {
                endpoint: format!("{base}/grid"),
            },
        };
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let capture = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(capture);
        let region_id = Uuid::from_u128(17);

        // The row the landmark leg reduces against: the packed handle, the
        // world location and the size as the rectangle (1660).
        assert_eq!(
            source.region_by_uuid(region_id).await,
            LandmarkRegionOutcome::Found {
                handle: (256u64 << 32) | 512,
                world_x: 256,
                world_y: 512,
                size_x: 256.,
                size_y: 512.,
            },
            "the handle is the reply's world location, packed, and the rectangle rides with it"
        );
        let request = seen.lock().unwrap().clone();
        assert!(request.starts_with("/grid "), "{request}");
        // 1652 passes `UUID.Zero` as the scope, and the grid store reads a zero
        // scope as "any scope" (`MySQLRegionData.cs` 147-151).
        assert!(
            request.contains(&format!("SCOPEID={}", Uuid::nil())),
            "{request}"
        );
        assert!(
            request.contains(&format!("REGIONID={region_id}")),
            "{request}"
        );
        assert!(request.contains("METHOD=get_region_by_uuid"), "{request}");
        let scope_at = request.find("SCOPEID=").unwrap();
        let region_at = request.find("REGIONID=").unwrap();
        let method_at = request.find("METHOD=").unwrap();
        assert!(scope_at < region_at && region_at < method_at);

        // `info == null` (1653-1657): "Landmark region not found".
        assert_eq!(
            source.region_by_uuid(region_id).await,
            LandmarkRegionOutcome::NotFound,
            "a `result` that is not a map is the connector's null"
        );

        // A transport failure: the pin's connector catches it and answers null,
        // so the pin sends the same sentence it sends for a miss (1653-1656).
        // This source holds no socket, so it carries the failure and the log
        // line names the region; the circuit's arm is what sends the sentence.
        assert_eq!(
            source.region_by_uuid(region_id).await,
            LandmarkRegionOutcome::Failed
        );
        let logged = String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8");
        assert!(
            logged.contains("grid landmark region read failed"),
            "the failed landmark read is logged; captured:\n{logged}"
        );
        assert!(
            logged.contains(&region_id.to_string()),
            "the log line names the region; captured:\n{logged}"
        );

        // A region the grid answers at world location (0, 0) packs to the zero
        // handle and is a destination here, where the name leg refuses it
        // (`Scene.cs` 5412).
        assert_eq!(
            source.region_by_uuid(region_id).await,
            LandmarkRegionOutcome::Found {
                handle: 0,
                world_x: 0,
                world_y: 0,
                size_x: 256.,
                size_y: 256.,
            },
            "the landmark leg tests no handle, unlike the name overload"
        );

        // A negative wire cell is **NotFound** here, and the pin teleports to
        // the row: its constructor reads `locX` with `Convert.ToInt32`
        // (IGridService.cs 332), which keeps the sign, and `RegionHandle`
        // casts it to `uint` (496-499), which wraps.
        // `GridClient::region_handle_by_uuid` reads the same two cells through
        // `taken_i32` and wraps as the pin does; this leg reads them through
        // `parse_located`, whose `taken_u32` refuses a negative and so answers
        // the row's miss. The two readers of one wire method disagree, and the
        // rectangle this leg needs is the reason it took the shared reader.
        // Recorded rather than fixed here: `taken_u32` is also
        // `region_by_position`'s and `region_by_name`'s, so widening it changes
        // two other legs' answers and owes its own dispatch.
        assert_eq!(
            source.region_by_uuid(region_id).await,
            LandmarkRegionOutcome::NotFound,
            "a region west of the origin is this reader's miss, not the pin's"
        );

        // No `sizeX` and no `sizeY`: the reader's own 256 defaults.
        assert_eq!(
            source.region_by_uuid(region_id).await,
            LandmarkRegionOutcome::Found {
                handle: (256u64 << 32) | 512,
                world_x: 256,
                world_y: 512,
                size_x: 256.,
                size_y: 256.,
            },
            "a reply with neither size cell reads as a 256 x 256 row"
        );

        serving.abort();
    }

    /// `GetRegionRange` over the wire: the form the connector posts and the
    /// rows read back out of the XML Robust answers, both taken from
    /// `fixtures/world-map`'s recorded envelope. One row the pin's constructor
    /// refuses empties the whole answer, as the connector's catch does.
    #[tokio::test]
    async fn region_range_reads_the_recorded_envelope() {
        use std::sync::{Arc, Mutex};
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/world-map/blocks.json")).unwrap();
        let envelopes: Vec<serde_json::Value> = fixture["envelopes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["query"].is_string())
            .cloned()
            .collect();
        assert!(
            envelopes.len() >= 5,
            "only {} recorded envelopes",
            envelopes.len()
        );
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = Arc::clone(&seen);
        let bodies = Arc::new(Mutex::new(
            envelopes
                .iter()
                .map(|entry| entry["xml"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>(),
        ));
        let queued = Arc::clone(&bodies);
        let app = axum::Router::new().fallback(move |body: String| {
            recorded.lock().unwrap().push(body);
            let next = queued.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridClient {
            endpoint: format!("{base}/grid"),
        };
        for entry in &envelopes {
            let request = entry["request"].as_object().unwrap();
            let scope = Uuid::parse_str(request["SCOPEID"].as_str().unwrap()).unwrap();
            let number = |key: &str| request[key].as_str().unwrap().parse::<i32>().unwrap();
            let rows = client
                .region_range(
                    scope,
                    number("XMIN"),
                    number("XMAX"),
                    number("YMIN"),
                    number("YMAX"),
                )
                .await
                .unwrap();
            let want: Vec<MapBlockRow> = entry["regions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|region| MapBlockRow {
                    region_name: region["region_name"].as_str().unwrap().to_owned(),
                    loc_x: region["loc_x"].as_i64().unwrap() as i32,
                    loc_y: region["loc_y"].as_i64().unwrap() as i32,
                    size_x: region["size_x"].as_i64().unwrap() as i32,
                    size_y: region["size_y"].as_i64().unwrap() as i32,
                    access: region["access"].as_u64().unwrap() as u8,
                    terrain_image: Uuid::parse_str(region["terrain_image"].as_str().unwrap())
                        .unwrap(),
                    parcel_image: Uuid::parse_str(region["parcel_image"].as_str().unwrap())
                        .unwrap(),
                })
                .collect();
            assert_eq!(rows, want, "{}", entry["note"].as_str().unwrap());
        }
        let posted = seen.lock().unwrap().clone();
        assert_eq!(posted.len(), envelopes.len());
        for (body, entry) in posted.iter().zip(&envelopes) {
            assert_eq!(body, entry["query"].as_str().unwrap(), "the posted form");
        }
        serving.abort();
    }

    /// `GetRegionsByName` over the wire: the form the connector posts and the
    /// rows read back out of the XML Robust answers, both taken from
    /// `fixtures/world-map/search.json`'s recorded envelopes, each driven by
    /// the id the recording gives it, so a case the recording holds but no
    /// arm reads fails here. The six characters the handler's original-name
    /// test looks for (MapSearchModule.cs 118) travel through the form as
    /// themselves or as their escapes, a space as `+` and a non-ASCII search
    /// as the lowercase percent-encoding of its UTF-8 bytes; one row the pin's
    /// constructor refuses empties the whole answer, as the connector's catch
    /// does (GridServicesConnector.cs 412-417); and the empty reply — which
    /// the connector's own length guard (400) refuses to parse — answers no
    /// rows, the same zero matches.
    #[tokio::test]
    async fn regions_by_name_reads_the_recorded_envelopes() {
        use std::sync::{Arc, Mutex};
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/world-map/search.json")).unwrap();
        let envelopes: Vec<serde_json::Value> = fixture["envelopes"].as_array().unwrap().to_vec();
        assert_eq!(envelopes.len(), 13, "the envelopes the recording holds");
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let posted = Arc::clone(&seen);
        let bodies = Arc::new(Mutex::new(
            envelopes
                .iter()
                .map(|entry| entry["xml"].as_str().expect("the reply").to_owned())
                .collect::<Vec<_>>(),
        ));
        let queued = Arc::clone(&bodies);
        let app = axum::Router::new().fallback(move |body: String| {
            posted.lock().unwrap().push(body);
            let next = queued.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridClient {
            endpoint: format!("{base}/grid"),
        };
        let scope = Uuid::parse_str(fixture["scope"].as_str().unwrap()).unwrap();
        for entry in &envelopes {
            let id = entry["id"].as_str().expect("an id");
            // The empty-reply case pins no request: the connector never posts
            // for it, the guard being the reply's own length. The call it
            // stands in for carries the search the handler would have run.
            let (asked_scope, name, max) = match entry["request"].as_object() {
                Some(request) => {
                    let scope = Uuid::parse_str(request["SCOPEID"].as_str().unwrap()).unwrap();
                    let name = request["NAME"].as_str().unwrap().to_owned();
                    let max = request["MAX"].as_str().unwrap().parse::<usize>().unwrap();
                    (scope, name, max)
                }
                None => (scope, "abc".to_owned(), 20),
            };
            let rows = client
                .regions_by_name(asked_scope, &name, max)
                .await
                .expect("a reply the client reads");
            let want: Vec<MapBlockRow> = entry["regions"]
                .as_array()
                .map(|regions| {
                    regions
                        .iter()
                        .map(|region| MapBlockRow {
                            region_name: region["region_name"].as_str().unwrap().to_owned(),
                            loc_x: region["loc_x"].as_i64().unwrap() as i32,
                            loc_y: region["loc_y"].as_i64().unwrap() as i32,
                            size_x: region["size_x"].as_i64().unwrap() as i32,
                            size_y: region["size_y"].as_i64().unwrap() as i32,
                            access: region["access"].as_u64().unwrap() as u8,
                            terrain_image: Uuid::parse_str(
                                region["terrain_image"].as_str().unwrap(),
                            )
                            .unwrap(),
                            parcel_image: Uuid::parse_str(region["parcel_image"].as_str().unwrap())
                                .unwrap(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            assert_eq!(rows, want, "{id}: {}", entry["note"].as_str().unwrap());
            if id == "refused-row" {
                // The row the pin's constructor threw on: the recording says
                // so, and the answer above is the catch's empty list.
                assert_eq!(
                    entry["thrown"].as_str().unwrap(),
                    "OverflowException",
                    "the recording's refused row"
                );
            }
        }
        let posted = seen.lock().unwrap().clone();
        assert_eq!(posted.len(), envelopes.len());
        for (body, entry) in posted.iter().zip(&envelopes) {
            let id = entry["id"].as_str().unwrap();
            if let Some(query) = entry["query"].as_str() {
                assert_eq!(body, query, "{id}: the posted form");
            }
        }
        serving.abort();
    }

    /// `grid.name-search-rows` bounds the rows the client reads from a grid
    /// name search reply. C#'s handler builds a block for every row the grid
    /// service answers, and the cap the handler asks for (20) is not a filter;
    /// Ferroan bounds the rows it reads at 256, above the recorded 25-row
    /// over-cap case, so a grid service that answers more than the cap does not
    /// make the region do unbounded work per viewer search.
    #[tokio::test]
    async fn regions_by_name_stops_at_the_bound_and_reports_it() {
        use std::sync::{Arc, Mutex};

        // Snapshot the diag count for the bound before the call.
        let before = limit_refusals(GRID_NAME_SEARCH_ROWS);

        // Build a reply with 300 rows, past the 256 bound. The format matches
        // the grid service's XML-RPC reply: <ServerResponse> with <region0>,
        // <region1>, etc. elements.
        let mut reply = String::from("<?xml version=\"1.0\"?><ServerResponse>");
        for i in 0..300 {
            reply.push_str(&format!(
                "<region{i} type=\"List\">\
                 <uuid>dddddddd-dddd-dddd-dddd-dddddddddddd</uuid>\
                 <locX>0</locX><locY>0</locY>\
                 <sizeX>256</sizeX><sizeY>256</sizeY>\
                 <regionName>Region {i}</regionName>\
                 <serverIP>127.0.0.1</serverIP>\
                 <serverHttpPort>9001</serverHttpPort>\
                 <serverURI>http://127.0.0.1:9001/</serverURI>\
                 <serverPort>9000</serverPort>\
                 <regionMapTexture>11111111-2222-3333-4444-555555555555</regionMapTexture>\
                 <parcelMapTexture>aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee</parcelMapTexture>\
                 <access>13</access>\
                 <regionSecret></regionSecret>\
                 <owner_uuid>00000000-0000-0000-0000-000000000000</owner_uuid>\
                 <Token></Token>\
                 </region{i}>",
                i = i
            ));
        }
        reply.push_str("</ServerResponse>");

        let bodies = Arc::new(Mutex::new(vec![reply]));
        let queued = Arc::clone(&bodies);
        let app = axum::Router::new().fallback(move |_body: String| {
            let next = queued.lock().unwrap().remove(0);
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    next,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridClient {
            endpoint: format!("{base}/grid"),
        };
        let scope = Uuid::nil();

        let rows = client
            .regions_by_name(scope, "test", 20)
            .await
            .expect("a reply the client reads");

        // The client stops at 256 rows, the bound.
        assert_eq!(rows.len(), 256, "the bound stops the read at 256 rows");

        // The bound is reported through ferroan-diag: exactly one hit landed.
        let after = limit_refusals(GRID_NAME_SEARCH_ROWS);
        assert_eq!(
            after - before,
            1,
            "the bound reports exactly one refusal at 257"
        );

        serving.abort();
    }

    /// Every key set `fixtures/world-map` recorded, read the way the connector
    /// reads one: a row of strings out of the XML reply. Two of them carry no
    /// `sizeY`, and `IGridService.cs` 342-345 assigns `RegionSizeX` in that
    /// `else`, so a 512-wide row without a `sizeY` reads back 256 x 0 and the
    /// same row with one reads back 512 x 256; the pair is what tells the
    /// overwrite apart from a plain default. Ten key sets throw in the
    /// constructor and a throw empties the whole range: four malformed cells,
    /// two carrying a leading U+00A0 that `Convert.ToInt32` and
    /// `Convert.ToByte` refuse because they trim the five ASCII whitespace code
    /// points and no more, the two keys the block copy never carries — a
    /// malformed `flags` cell and a malformed `owner_uuid` — and the braced
    /// `uuid` and `owner_uuid` cells, which `new UUID(string)` (329, 397)
    /// refuses where a parser reading the braced form accepts. The braced
    /// `regionMapTexture` and `urn:uuid:` `parcelMapTexture` rows are the other
    /// half and do not throw: `UUID.TryParse` (388, 391) leaves the image at
    /// zero, so a reader that took either spelling would copy an id the pin
    /// never read into the block's map-image field. `tailed-uuid` is the
    /// constructor's other face and the one row that tells it apart from
    /// `TryParse`: a valid id followed by a tail is constructed, the tail
    /// ignored and the region read back as the leading id, where `TryParse`'s
    /// whole-text acceptance would refuse the same cell and empty the range.
    #[test]
    fn a_recorded_key_set_reads_the_row_the_pin_read() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/world-map/blocks.json")).unwrap();
        let mut read = 0;
        let mut refused = 0;
        for entry in fixture["rows"].as_array().unwrap() {
            let Some(pairs) = entry["pairs"].as_object() else {
                continue; // `null-region` is a null region, not a key set
            };
            let mut map = FieldMap::new();
            for (key, value) in pairs {
                map.insert(key.clone(), Field::Str(value.as_str().unwrap().to_owned()));
            }
            let id = entry["id"].as_str().unwrap();
            if entry["parsed"].is_null() {
                assert!(
                    entry["thrown"].is_string(),
                    "{id} was refused with nothing thrown"
                );
                assert!(parse_range_row(&map).is_none(), "{id} threw at the pin");
                refused += 1;
                continue;
            }
            let row = parse_range_row(&map).unwrap_or_else(|| panic!("{id} read at the pin"));
            let parsed = &entry["parsed"];
            let field = |key: &str| parsed[key].as_str().unwrap();
            let number = |key: &str| parsed[key].as_i64().unwrap() as i32;
            assert_eq!(row.region_name, field("region_name"), "{id} name");
            assert_eq!(row.loc_x, number("loc_x"), "{id} locX");
            assert_eq!(row.loc_y, number("loc_y"), "{id} locY");
            assert_eq!(row.size_x, number("size_x"), "{id} sizeX");
            assert_eq!(row.size_y, number("size_y"), "{id} sizeY");
            assert_eq!(
                row.access,
                parsed["access"].as_u64().unwrap() as u8,
                "{id} access"
            );
            assert_eq!(
                row.terrain_image.to_string(),
                field("terrain_image"),
                "{id} terrain"
            );
            assert_eq!(
                row.parcel_image.to_string(),
                field("parcel_image"),
                "{id} parcel"
            );
            read += 1;
        }
        assert!(read >= 22, "only {read} key sets read");
        assert_eq!(refused, 10, "the key sets the constructor throws on");
    }

    #[tokio::test]
    async fn a_dns_name_resolves_to_ipv4_and_an_empty_host_does_not() {
        assert_eq!(
            endpoint_for("localhost", 9100).await,
            "127.0.0.1:9100".parse().unwrap()
        );
        assert_eq!(
            endpoint_for("", 9100).await,
            SocketAddr::from((Ipv6Addr::UNSPECIFIED, 9100))
        );
        assert_eq!(
            endpoint_for("ferroan.invalid", 9100).await,
            SocketAddr::from((Ipv6Addr::UNSPECIFIED, 9100))
        );
        assert_eq!(
            endpoint_for("0.0.0.0", 9100).await,
            SocketAddr::from((Ipv6Addr::UNSPECIFIED, 9100))
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_neighbour_dns_timeout_is_refused() {
        let before = neighbour_dns_refusals();
        let address = bounded_endpoint(
            "stuck.example",
            9100,
            std::future::pending::<std::io::Result<Vec<SocketAddr>>>(),
        )
        .await;
        assert_eq!(address, SocketAddr::from((Ipv6Addr::UNSPECIFIED, 9100)));
        assert!(neighbour_dns_refusals() > before);
    }

    fn neighbour_dns_refusals() -> u64 {
        let prefix = "ferroan_limit_hits_total{limit=\"region.neighbour-dns\",action=\"refuse\"} ";
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
            .unwrap_or(0)
    }

    #[tokio::test]
    async fn region_by_position_resolves_a_dns_name() {
        let mut region = FieldMap::new();
        for (key, value) in [
            ("uuid", Uuid::from_u128(7).to_string()),
            ("locX", "256".to_string()),
            ("locY", "256".to_string()),
            ("serverIP", "localhost".to_string()),
            ("serverPort", "9100".to_string()),
            ("serverURI", "http://localhost:9200".to_string()),
        ] {
            region.insert(key.to_owned(), Field::Str(value));
        }
        let mut ok = FieldMap::new();
        ok.insert("result".to_owned(), Field::Map(region));
        let xml = ferroan_http::build_xml_response(&ok).unwrap();
        let app = axum::Router::new().fallback(move || {
            let xml = xml.clone();
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    xml,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GridClient {
            endpoint: format!("{base}/grid"),
        };
        let found = client
            .region_by_position(Uuid::from_u128(3), 256, 256)
            .await
            .unwrap()
            .unwrap();
        serving.abort();
        assert_eq!(found.endpoint, "127.0.0.1:9100".parse().unwrap());
        assert_eq!(found.server_uri, "http://localhost:9200/");
    }

    /// splitmix64, the generator the other fuzz rounds use: seeded once, so
    /// every run replays the same maps and a finding names its iteration.
    struct FuzzRng(u64);

    impl FuzzRng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    /// Random text from the characters the reply parsers disagree about.
    fn fuzz_text(rng: &mut FuzzRng, max: usize) -> String {
        let len = rng.below(max + 1);
        let mut out = String::with_capacity(len);
        for _ in 0..len {
            match rng.below(6) {
                0 => out.push(char::from(rng.next() as u8)),
                1 => out.push(' '),
                2 => out.push('%'),
                3 => out.push('-'),
                4 => out.push(char::from(b'0' + (rng.next() % 10) as u8)),
                _ => out.push('x'),
            }
        }
        out
    }

    /// One grid reply value: a string from the shapes the parsers reach (uuid
    /// spellings, integers, hosts, ports, empty, junk, huge), or another
    /// `Field` variant the reply never carries and the parsers must still
    /// survive.
    fn fuzz_field(rng: &mut FuzzRng) -> Field {
        match rng.below(10) {
            0 => Field::Str(Uuid::from_u128(rng.next() as u128).to_string()),
            1 => Field::Str(format!("{}", (rng.next() % 385) as i32 - 128)),
            2 => Field::Str(String::new()),
            3 => Field::Str("  ".to_string()),
            4 => Field::Str("http://127.0.0.1:9100/".to_string()),
            5 => Field::Str(fuzz_text(rng, 64)),
            6 => Field::Str("x".repeat(1 + rng.below(100_000))),
            7 => Field::Int((rng.next() % 1_000) as i32 - 500),
            8 => Field::List(vec![fuzz_text(rng, 8)]),
            _ => match rng.below(3) {
                0 => Field::Null,
                1 => Field::Bool(rng.below(2) == 0),
                _ => Field::Uuid(Uuid::from_u128(rng.next() as u128).to_string()),
            },
        }
    }

    /// The estate owner's principal cell, read the pin's way: `UUID.TryParse`'s
    /// acceptance over the probed spellings — the run `docs/found/Q33e.md`
    /// carries, pinned for the groups module by
    /// `omv_uuid_matches_the_probed_tryparse_spellings`. `Uuid::parse_str`
    /// answers a different set in both directions, so the divergent faces are
    /// asserted here: the braced and `urn:uuid:` cells it reads are the zero id
    /// to the pin, and the space-padded spelling the pin takes is what it
    /// refuses. IUserAccountService.cs 133-134.
    #[test]
    fn the_principal_id_cell_reads_the_probed_tryparse_acceptance() {
        let id = "00000000-0000-4000-8000-000000000001";
        let zero = Uuid::nil();
        fn cell(text: Field) -> FieldMap {
            let mut map = FieldMap::new();
            map.insert("PrincipalID".to_owned(), text);
            map
        }
        // Accepted: the dashed and the compact spelling, either case, and
        // ASCII space padding on either side.
        assert_eq!(
            principal_id(&cell(Field::Str(id.to_owned()))),
            Uuid::parse_str(id).unwrap()
        );
        assert_eq!(
            principal_id(&cell(Field::Str(id.to_uppercase()))),
            Uuid::parse_str(&id.to_uppercase()).unwrap()
        );
        assert_eq!(
            principal_id(&cell(Field::Str(
                "00000000000040008000000000000001".to_owned()
            ))),
            Uuid::parse_str(id).unwrap()
        );
        assert_eq!(
            principal_id(&cell(Field::Str(format!(" {id} ")))),
            Uuid::parse_str(id).unwrap()
        );
        // Refused by the pin, read by `Uuid::parse_str` in the first two: the
        // zero id, as a failed parse leaves `PrincipalID`.
        assert_eq!(principal_id(&cell(Field::Str(format!("{{{id}}}")))), zero);
        assert_eq!(
            principal_id(&cell(Field::Str(format!("urn:uuid:{id}")))),
            zero
        );
        // Refused by both: the leading tab, the NBSP wrapper and the Hypergrid
        // tail leave the whole text outside the two spellings.
        assert_eq!(principal_id(&cell(Field::Str(format!("\t{id}\t")))), zero);
        assert_eq!(
            principal_id(&cell(Field::Str(format!("\u{a0}{id}\u{a0}")))),
            zero
        );
        assert_eq!(
            principal_id(&cell(Field::Str(format!("{id};http://grid.example/;Name")))),
            zero
        );
        // A missing key or a non-string cell is the zero id, as the
        // `UserAccount` constructor leaves it when `TryParse` never runs.
        assert_eq!(principal_id(&FieldMap::new()), zero);
        assert_eq!(principal_id(&cell(Field::Int(1))), zero);
        assert_eq!(principal_id(&cell(Field::Uuid(id.to_owned()))), zero);
    }

    /// Seeded fuzz (Q579): the grid reply readers under random maps. A grid
    /// server answers `get_region_by_position` with a result map, and
    /// `parse_located`, `located_host`, `taken_u32` and `endpoint_port` read
    /// it. Every map carries the nine keys the reader knows, sometimes with
    /// the wrong variant, sometimes with text no parser accepts; the readers
    /// must answer `None` or a structurally sound region and never panic.
    #[test]
    fn the_grid_reply_readers_survive_fuzzed_result_maps() {
        let mut rng = FuzzRng(0x0579_0000_0000_0004);
        let keys = [
            "uuid",
            "locX",
            "locY",
            "sizeX",
            "sizeY",
            "regionName",
            "serverIP",
            "serverPort",
            "serverURI",
        ];
        for iteration in 0..5_000usize {
            let mut map = FieldMap::new();
            for key in keys {
                if rng.below(8) == 0 {
                    continue; // a missing key takes the reader's default
                }
                map.insert(key.to_owned(), fuzz_field(&mut rng));
            }
            // An unkeyed entry must not disturb the readers either.
            if rng.below(4) == 0 {
                map.insert(
                    fuzz_text(&mut rng, 12),
                    Field::Str(Uuid::from_u128(rng.next() as u128).to_string()),
                );
            }
            if let Some(region) = parse_located(&map) {
                assert!(
                    region.server_uri.is_empty() || region.server_uri.ends_with('/'),
                    "iteration {iteration}: uri {:?}",
                    region.server_uri
                );
            }
            for key in keys {
                // A missing key answers the default; a wrong variant or junk
                // text answers `None`. Either is a structured answer.
                let _ = taken_u32(&map, key, 7);
            }
            let _ = located_host(&map);
            let _ = endpoint_port(&map);
        }
    }
}
