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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenCaps/EstateChangeInfo.cs
//     (Initialise 55-64, AddRegion 66-72, RegionLoaded 86-105, RegisterCaps
//       123-130 and ProcessRequest 132-196)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (handleEstateChangeInfoCap 2280-2307, whose seven assignments are
//       EstateCapWrite's, and HandleEstateChangeInfo 2216-2278, the UDP path's
//       gate at LLClientView.cs 11265)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleEstateOwnerMessage's `estatechangeinfo` case 11264-11271)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q716's estate flag write, region half: the `EstateChangeInfo` cap and the
//! route for the (260) `estatechangeinfo` packet.
//!
//! The two paths meet at one frame call,
//! [`TerrainFrame::estate_flag_write`], which carries the settings, the
//! environment clear both handlers guard and — on the UDP path alone — the
//! `estateupdateinfo` packet. What lives here is what the pin keeps outside
//! the estate module: the cap's registration gate, its four statuses and its
//! body reads, and the packet's gate.
//!
//! `EstateChangeInfoCapModule.Initialise` (55-64) enables the module when
//! `Cap_EstateChangeInfo` is exactly `"localhost"` — ordinal, case-sensitive,
//! and with neither the external-URL branch nor the `"false"`/`"0"` exclusions
//! `Cap_EstateAccess` carries (`EstateAccess.cs` 54-68). `RegisterCaps`
//! (123-130) then registers one local handler per agent under a random
//! `/{uuid}` path, which is Ferroan's `CapTarget::Local`. A disabled cap has
//! no handler at all: `AddRegion` (66-72) and `RegionLoaded` (86-105) both
//! return before they subscribe, so nothing is registered and the seed names
//! no URL.
//!
//! `ProcessRequest` (132-196) answers, in the pin's order: 404 for a method
//! other than POST (134-138), 401 for an agent the scene holds no presence
//! for or that may not issue estate commands (140-144), 501 for a region with
//! no estate settings (146-150), 400 for a body that will not deserialize or
//! is not a map (152-162) and 200 otherwise (195).
//!
//! The 400 the `catch` at 190-193 answers is **unreachable**, and the recording
//! says so: `OSDMap`'s indexer hands back a default element for a key the map
//! does not carry, so none of the seven reads at 167-175 can throw — not a
//! missing key, not a UUID that is not a UUID, not an Array where a boolean is
//! wanted — and `handleEstateChangeInfoCap` returns `true` unconditionally
//! (2306), so the status after the gate is never a refusal of the write either.
//! The port has no second 400 and [`cap_write`] reads only what a write consumes.
//!
//! Two of those answers have no Ferroan counterpart in the same place, and
//! [docs/found/Q716.md](../../../docs/found/Q716.md) records both:
//!
//! - the 501 at 146-150 asks whether `Scene.RegionInfo` or its
//!   `EstateSettings` is null. A Ferroan region always has the model — it is
//!   the `RegionInfoModel` the frame holds — so the answer there is 501 only
//!   when the region is not wired at all: no frame, or no staff gate bound.
//!   That check moves ahead of the presence lookup, which needs the frame, as
//!   Q616's `DispatchRegionInfo` moves its own 501 for the same reason
//!   (`region_info_write.rs` 817-822).
//! - a frame read that fails is a Ferroan server fault the pin's dictionary
//!   lookup cannot produce, and answers 500, as Q616's and Q718's do.
//!
//! The cap keeps nothing. Its body is bounded before it is read — the caps
//! listener's own 8 MiB (`region.cap-body-bytes`) and the LLSD parsers'
//! parsed-bytes budget — and every value it reads is a boolean, so no new bound
//! and no new limit id belongs to this row.

use std::sync::{Arc, OnceLock};

use axum::http::StatusCode;
use ferroan_client::{
    CapAnswer, CapExchange, CapService, EstateChangeInfoMessage, SceneAnswer, SceneRefused,
    SceneReply,
};
use ferroan_llsd::{Llsd, Map};
use ferroan_scene::TerrainFrame;
use ferroan_scene::estate_flag_write::{EstateCapWrite, EstateFlagInput, EstateFlagWrite};
use uuid::Uuid;

use crate::estate_connector::EstateConnector;
use crate::region_info_write::{osd_bool, parse_body};
use crate::staff::StaffGate;

/// `caps.RegisterSimpleHandler("EstateChangeInfo", ...)` (125), the name the
/// seed carries and the one [`EstateChangeInfoCaps::handle`] answers.
pub const CAP_NAME: &str = "EstateChangeInfo";

/// `HttpResponse.DefaultContentType`, the type every answer carries, as
/// `EstateAccessCapModule` and `RegionInfoWriteCaps` carry theirs.
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";

/// The `EstateChangeInfo` cap: one estate flag write per POST.
///
/// The frame and the gate are both optional and both fail closed, as Q718's
/// `EstateAccessCaps` and Q616's `RegionInfoWriteCaps` are: an unbound cap
/// answers 501 rather than serving a write it cannot land.
pub struct EstateChangeInfoCaps {
    frame: Option<Arc<TerrainFrame>>,
    gate: Arc<OnceLock<StaffGate>>,
    /// The estate connector (Q725) the cap path's completion posts through,
    /// the pin's `TriggerEstateInfoChange` at `EstateManagementModule.cs`
    /// 2304. Bound once at startup beside the gate's bind, and only when the
    /// connector exists — a tokenless region posts nothing, and the unbound
    /// lock reads `None`.
    connector: Arc<OnceLock<Arc<EstateConnector>>>,
}

impl Default for EstateChangeInfoCaps {
    fn default() -> Self {
        Self {
            frame: None,
            gate: Arc::new(OnceLock::new()),
            connector: Arc::new(OnceLock::new()),
        }
    }
}

impl EstateChangeInfoCaps {
    /// A cap with neither wired. [`Self::set_frame`] and the gate's `OnceLock`
    /// fill it in at startup, as `estate_access.rs` and `region_info_write.rs`
    /// are filled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Install the frame this cap's writes land on.
    pub fn set_frame(&mut self, frame: Arc<TerrainFrame>) {
        self.frame = Some(frame);
    }

    /// The staff gate the presence check reads. Bound once at startup, beside
    /// the estate row's own bind.
    pub fn bind_gate(&self, gate: StaffGate) {
        let _ = self.gate.set(gate);
    }

    /// The estate connector (Q725) the completion posts through. Bound once at
    /// startup beside the gate, and only when the connector exists: the
    /// tokenless region — and the module-off region — posts nothing, and the
    /// unbound lock reads `None`, the write's own answer unchanged.
    pub fn bind_connector(&self, connector: Arc<EstateConnector>) {
        let _ = self.connector.set(connector);
    }

    /// The cap service the registry composes, as `EstateAccessCaps::service`
    /// and `RegionInfoWriteCaps::service` are.
    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// `ProcessRequest` (132-196) in the pin's order.
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != CAP_NAME {
            return CapAnswer::miss();
        }
        // 134-138: a method other than POST is 404, and the body is not read.
        if exchange.method != "POST" {
            return status(StatusCode::NOT_FOUND, Vec::new());
        }
        let Some(frame) = &self.frame else {
            // The pin's 146-150 501, moved ahead of the presence lookup for
            // the reason `region_info_write.rs` 817-822 gives: the lookup
            // needs the scene, and an unwired region is the only state here
            // that stands in for a region with no estate settings.
            return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
        };
        // 140, first half: `TryGetScenePresence`. The pin's lookup is a plain
        // dictionary read that cannot fail (`SceneGraph.cs` 1066-1080); the
        // frame's can, when it has stopped, and that is a server fault rather
        // than an absent agent, so it is the 500 the handler's catch gives.
        let present = match frame.presence(exchange.agent_id) {
            Ok(pending) => match pending.wait().await {
                Ok(present) => present,
                Err(error) => {
                    tracing::warn!(
                        error = %error,
                        "the estate change info cap could not read the presence"
                    );
                    return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
                }
            },
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    "the estate change info cap could not ask for the presence"
                );
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
        };
        let Some(gate) = self.gate.get() else {
            // The same 501 as the unwired frame: the region is not up, so it
            // has no estate settings either.
            return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
        };
        // 140, second half: `CanIssueEstateCommand(AgentId, false)`, the
        // manager fold with the owner flag false. An absent presence and a
        // stranger are the same 401, as the pin's single `if` makes them.
        if present.is_none() || !gate.can_issue_estate_command(exchange.agent_id) {
            return status(StatusCode::UNAUTHORIZED, Vec::new());
        }
        // 152-162: the body deserializes per the pin's 15-byte header sniff
        // (`OSDParser.Deserialize`); a parse failure and the `(OSDMap)` cast
        // are the same 400, and `DispatchRegionInfo`'s three-key floor has no
        // counterpart here — this handler reads named keys and counts none.
        let Some(parsed) = parse_body(&exchange.body) else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        let Llsd::Map(map) = &parsed else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        // 164-193: the key reads and the write, inside one `try` whose `catch`
        // sets `ok = false` and so answers 400. **No key read can throw**, and
        // the recording says so: `OSDMap`'s indexer answers a default element
        // for a key the map does not carry, `AsString` on an integer, a binary,
        // a real, a date, a URI, an array and a map does not throw, and
        // `AsUUID` on a string that is not a UUID does not throw either — every
        // `missing` row, every `invoice` row and every `coerce estate_name` and
        // `coerce invoice` row of the `estatechangecap` group answers 200. So
        // the only 400s this handler can answer are the two above, the parse and
        // the cast, and `handleEstateChangeInfoCap` returning `true`
        // unconditionally (2306) means there is no third.
        let write = cap_write(map);
        // 186-188 and 195: the write, then 200. The frame answers once the
        // settings are stored, the environment clear has run and the packet —
        // none on this path — is queued.
        match frame.estate_flag_write(EstateFlagInput::Cap(write)) {
            Ok(pending) => match pending.wait().await {
                Ok(_outcome) => {
                    // The pin's raiser (`EstateManagementModule.cs` 2304,
                    // `TriggerEstateInfoChange` once the settings are stored):
                    // the estate's other regions hear of the flag write
                    // through the connector (Q725). A refusal is logged and
                    // carried on from — the write landed, and the answer is
                    // the pin's 200 either way (2306).
                    if let Some(connector) = self.connector.get()
                        && let Err(error) = connector.on_estate_info_change().await
                    {
                        tracing::warn!(
                            error = %error,
                            "the estate change info cap's write was not sent to the estate"
                        );
                    }
                    status(StatusCode::OK, Vec::new())
                }
                Err(error) => {
                    tracing::warn!(
                        error = %error,
                        "the estate change info cap's write did not land"
                    );
                    status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
                }
            },
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    "the estate change info cap could not queue its write"
                );
                status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
            }
        }
    }
}

/// The seven required keys and the two optional ones, read in the pin's order
/// (`EstateChangeInfo.cs` 167-184).
///
/// `estate_name` is read and thrown away. `handleEstateChangeInfoCap` takes it
/// as its first parameter (2280) and never uses it, which is
/// [docs/plans/PHASE5-LAND-ESTATES-GROUPS.md](../../../plans/PHASE5-LAND-ESTATES-GROUPS.md)
/// 109's "The estate name is not written from this packet"; its read still
/// runs, so a body without it is a 400 like any other required key. The same
/// is true of `invoice`, whose value the cap path never echoes — it sends no
/// packet — but whose read can throw, so it is checked and dropped.
///
/// `sun_hour` and `is_sun_fixed` are commented out at 169-170 and are not
/// read. `override_public_access` (179-180) and `override_environment`
/// (183-184) go through `TryGetValue`, so a body without either is not a
/// refusal: it leaves the `None` the frame resolves against the live estate.
fn cap_write(map: &Map) -> EstateCapWrite {
    EstateCapWrite {
        // 171-175, each `AsBoolean` on the value the key carries: the
        // coercion table `region_info_write`'s `coerce bool` rows measure, and
        // the one every cap in this crate reads through.
        public_access: osd_bool(flag(map, "is_externally_visible")),
        allow_direct_teleport: osd_bool(flag(map, "allow_direct_teleport")),
        deny_anonymous: osd_bool(flag(map, "deny_anonymous")),
        allow_voice: osd_bool(flag(map, "allow_voice_chat")),
        // 176-180: the default is `!EstateSettings.TaxFree` and the key
        // replaces it with its own negation. The frame holds the live estate,
        // so that negation is resolved there and the default is `None`; a body
        // carrying the key sends `!AsBoolean()`.
        tax_free: map
            .get("override_public_access")
            .map(|value| !osd_bool(value)),
        deny_minors: osd_bool(flag(map, "deny_age_unverified")),
        // 182-184: the same `TryGetValue` shape, and its default is the live
        // `AllowEnvironmentOverride`, which is the frame's to resolve too.
        allow_environment_override: map.get("override_environment").map(osd_bool),
    }
}

/// One of the five required booleans' value. A key the body does not carry
/// answers `Undef`, which `osd_bool` reads false (126-127) — and that is the
/// pin's own answer, measured: `OSDMap`'s indexer hands back a default element
/// for a key the map does not carry rather than throwing, so `AsBoolean` on it
/// is false and the seven `missing` rows of the `estatechangecap` group all
/// answer 200 with the missing flag stored false.
fn flag<'a>(map: &'a Map, key: &str) -> &'a Llsd {
    map.get(key).unwrap_or(&Llsd::Undef)
}

fn status(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: DEFAULT_MIME.to_owned(),
        body,
        content_range: None,
    }
}

/// The (260) `estatechangeinfo` request (Q716): the pin's gate and the frame
/// call, in the pin's order.
///
/// `LLClientView.cs` 11264-11271 asks `CanIssueEstateCommand(c.m_agentId,
/// false)` at 11265 before it converts either word, and returns at 11271
/// either way, so a client that may not issue estate commands gets nothing —
/// no write, no packet, no alert and no error. The conversions themselves ran
/// at the circuit, as every other (260) case's do, and a packet whose words
/// will not convert posted nothing already.
pub fn estate_change_write(
    frame: &TerrainFrame,
    staff: &StaffGate,
    agent: Uuid,
    change: EstateChangeInfoMessage,
    connector: Option<Arc<EstateConnector>>,
) -> SceneAnswer {
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    // 2216-2277. The post is made before this returns, as
    // `ferroan_client::LoginScene`'s contract says, so the circuit's
    // `post_scene` — which drops the answer — still leaves the write queued.
    match frame.estate_flag_write(EstateFlagInput::Udp {
        write: EstateFlagWrite::from_parms(change.flags),
        agent,
        invoice: change.invoice,
    }) {
        Ok(pending) => SceneAnswer::wait(async move {
            match pending.wait().await {
                Ok(_outcome) => {
                    // The pin's raiser (`EstateManagementModule.cs` 2275,
                    // `TriggerEstateInfoChange` once the packet is sent):
                    // the estate's other regions hear of the flag write
                    // through the connector (Q725). A refusal is logged and
                    // carried on from — the write landed, and the answer is
                    // Applied either way.
                    if let Some(connector) = connector
                        && let Err(error) = connector.on_estate_info_change().await
                    {
                        tracing::warn!(
                            error = %error,
                            "the estate change info write was not sent to the estate"
                        );
                    }
                    Ok(SceneReply::Applied)
                }
                Err(_error) => Err(SceneRefused),
            }
        }),
        Err(_error) => SceneAnswer::Ready(Err(SceneRefused)),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::estate_connector::{SendJob, connector_with};
    use ferroan_llsd::to_xml;
    use ferroan_scene::Presence;

    /// The ids the oracle's two groups fire with, so a row's label and this
    /// crate's fixture name the same agent.
    const OWNER: Uuid = Uuid::from_u128(0x2a);
    const MANAGER: Uuid = Uuid::from_u128(0x2b);
    const STRANGER: Uuid = Uuid::from_u128(0x2c);
    const INVOICE: Uuid = Uuid::from_u128(0xf1);
    /// An agent the cap's scene has no presence for, so 140's first half refuses.
    const ABSENT: Uuid = Uuid::from_u128(0xf4);

    /// The body the pin's cap reads: all seven required keys, every flag true,
    /// and neither override. `sun_hour` and `is_sun_fixed` are commented out at
    /// 169-170 and are not here.
    fn full_body() -> Map {
        let mut map = Map::new();
        map.insert(
            "estate_name".to_owned(),
            Llsd::String("Ferroan Cap Estate".to_owned()),
        );
        map.insert("invoice".to_owned(), Llsd::Uuid(INVOICE));
        map.insert("is_externally_visible".to_owned(), Llsd::Boolean(true));
        map.insert("allow_direct_teleport".to_owned(), Llsd::Boolean(true));
        map.insert("deny_anonymous".to_owned(), Llsd::Boolean(true));
        map.insert("deny_age_unverified".to_owned(), Llsd::Boolean(true));
        map.insert("allow_voice_chat".to_owned(), Llsd::Boolean(true));
        map
    }

    fn body(map: &Map) -> Vec<u8> {
        to_xml(&Llsd::Map(map.clone()))
    }

    fn presence() -> Presence {
        Presence {
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 16.0,
        }
    }

    async fn frame_with(agent: Option<Uuid>) -> Arc<TerrainFrame> {
        let frame = Arc::new(
            TerrainFrame::start_without_map()
                .expect("a region with no heightmap still starts a frame"),
        );
        if let Some(agent) = agent {
            frame
                .post_login(agent, presence(), agent)
                .unwrap()
                .wait()
                .await
                .unwrap();
        }
        frame
    }

    fn gate_for(owner: Uuid, managers: &[Uuid]) -> StaffGate {
        let base = "http://127.0.0.1:9000";
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n[Estates]\nDefaultEstateOwnerUUID={owner}\n"
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = crate::config::RegionConfig::from_configs(&server, &regions).unwrap();
        let mut gate = StaffGate::from_config(&config);
        gate.apply_store(ferroan_scene::EstateAccess {
            owner: Some(owner),
            managers: managers.to_vec(),
            tax_free: false,
            allow_environment_override: false,
            allow_landmark: true,
            allow_set_home: true,
            allow_voice: true,
            block_dwell: false,
            reset_home_on_teleport: false,
            deny_minors: false,
            deny_anonymous: false,
        });
        gate
    }

    fn cap_set(frame: Option<Arc<TerrainFrame>>, owner: Uuid) -> Arc<EstateChangeInfoCaps> {
        let mut caps = EstateChangeInfoCaps::new();
        if let Some(frame) = frame {
            caps.set_frame(frame);
        }
        caps.bind_gate(gate_for(owner, &[MANAGER]));
        Arc::new(caps)
    }

    fn exchange(agent: Uuid, method: &str, body: Vec<u8>) -> CapExchange {
        CapExchange {
            name: CAP_NAME.to_owned(),
            path: "/fixture".to_owned(),
            method: method.to_owned(),
            query: String::new(),
            range: None,
            body,
            agent_id: agent,
            peer: None,
        }
    }

    /// **No key the body leaves out is a refusal**, and that is the measurement
    /// this row carries rather than an inference. `OSDMap`'s indexer answers a
    /// default element for a key the map does not carry instead of throwing, so
    /// each of the seven reads at 167-175 succeeds on a body that omits it: the
    /// five booleans come out false through `AsBoolean`'s default (126-127) and
    /// `estate_name`'s `AsString()` and `invoice`'s `AsUUID()` answer an empty
    /// string and the nil UUID, which nothing reads. All seven `missing` rows of
    /// the `estatechangecap` group answer 200 and each stores its flag false.
    ///
    /// The port therefore reads only what a write consumes, and the two reads
    /// whose value it discards are not read at all — recorded in
    /// [docs/found/Q716.md](../../../docs/found/Q716.md) as the row's one
    /// departure from the source's text, and safe only because the recording
    /// shows neither can throw on any element the LLSD parsers produce.
    #[test]
    fn a_key_the_body_omits_reads_as_the_default_element_and_not_as_a_refusal() {
        let whole = cap_write(&full_body());
        assert!(whole.public_access);
        assert!(whole.allow_direct_teleport);
        assert!(whole.deny_anonymous);
        assert!(whole.allow_voice);
        assert!(whole.deny_minors);

        for (missing, field) in [
            ("is_externally_visible", "public_access"),
            ("allow_direct_teleport", "allow_direct_teleport"),
            ("deny_anonymous", "deny_anonymous"),
            ("deny_age_unverified", "deny_minors"),
            ("allow_voice_chat", "allow_voice"),
        ] {
            let mut map = full_body();
            assert!(map.contains_key(missing), "the fixture body carries it");
            map.shift_remove(missing);
            let write = cap_write(&map);
            let moved = [
                ("public_access", write.public_access),
                ("allow_direct_teleport", write.allow_direct_teleport),
                ("deny_anonymous", write.deny_anonymous),
                ("allow_voice", write.allow_voice),
                ("deny_minors", write.deny_minors),
            ];
            for (name, value) in moved {
                assert_eq!(
                    value,
                    name != field,
                    "the body without `{missing}` stores `{field}` false and the other four true"
                );
            }
        }

        // The two discarded keys: omitting either changes nothing a write
        // consumes, and the two overrides stay absent with them.
        for missing in ["estate_name", "invoice"] {
            let mut map = full_body();
            map.shift_remove(missing);
            let write = cap_write(&map);
            assert_eq!(write.tax_free, None, "the body without `{missing}`");
            assert_eq!(write.allow_environment_override, None);
            assert!(write.public_access);
        }
    }

    /// The two overrides (176-184) go through `TryGetValue`, so a body without
    /// either is not a refusal and the frame resolves it against the live
    /// estate. What the port carries for them is the *negation* on one and not
    /// the other, because 180 negates `override_public_access` into
    /// `handleEstateChangeInfoCap`'s parameter and 2296 stores it straight into
    /// `TaxFree`, while 184 reads `override_environment` into a parameter 2298
    /// also stores straight. The `override-public` and `override-environment`
    /// rows of the `estatechangecap` group measure both ends of each.
    #[test]
    fn the_two_overrides_are_optional_and_only_one_is_negated() {
        let write = cap_write(&full_body());
        assert_eq!(write.tax_free, None, "179's TryGetValue answered false");
        assert_eq!(write.allow_environment_override, None);

        let mut map = full_body();
        map.insert("override_public_access".to_owned(), Llsd::Boolean(true));
        assert_eq!(cap_write(&map).tax_free, Some(false), "180 negates");
        map.insert("override_public_access".to_owned(), Llsd::Boolean(false));
        assert_eq!(cap_write(&map).tax_free, Some(true));

        let mut map = full_body();
        map.insert("override_environment".to_owned(), Llsd::Boolean(true));
        assert_eq!(
            cap_write(&map).allow_environment_override,
            Some(true),
            "184 does not negate"
        );
        map.insert("override_environment".to_owned(), Llsd::Boolean(false));
        assert_eq!(cap_write(&map).allow_environment_override, Some(false));

        // Both present, and the five required flags still read as the body
        // carries them: the overrides do not displace them.
        let mut map = full_body();
        map.insert("override_public_access".to_owned(), Llsd::Boolean(false));
        map.insert("override_environment".to_owned(), Llsd::Boolean(false));
        map.insert("is_externally_visible".to_owned(), Llsd::Boolean(false));
        let write = cap_write(&map);
        assert!(!write.public_access);
        assert!(write.allow_direct_teleport);
        assert!(write.deny_anonymous);
        assert!(write.allow_voice);
        assert!(write.deny_minors);
        assert_eq!(write.tax_free, Some(true));
        assert_eq!(write.allow_environment_override, Some(false));
    }

    /// `AsBoolean` on every element the LLSD parsers produce, which is the
    /// coercion the five required flags and the two overrides all run through.
    /// The `coerce` rows of the `estatechangecap` group measure the pin's side
    /// of the same table and the `coerce bool` rows of the `coerce` group
    /// measure it directly; this is the port's side, over the elements a body
    /// can carry.
    #[test]
    fn every_element_coerces_as_the_recorded_table_says() {
        for (value, expected) in [
            (Llsd::Boolean(true), true),
            (Llsd::Boolean(false), false),
            (Llsd::Integer(0), false),
            (Llsd::Integer(1), true),
            (Llsd::Integer(-3), true),
            (Llsd::Real(0.0), false),
            (Llsd::Real(-0.0), false),
            (Llsd::Real(f64::NAN), false),
            (Llsd::Real(2.5), true),
            (Llsd::String(String::new()), false),
            (Llsd::String("0".to_owned()), false),
            (Llsd::String("false".to_owned()), false),
            (Llsd::String("False ".to_owned()), true),
            (Llsd::String("true".to_owned()), true),
            (Llsd::String("no".to_owned()), true),
            (Llsd::String("1".to_owned()), true),
            (Llsd::Binary(vec![1]), false),
            (Llsd::Binary(Vec::new()), false),
            (Llsd::Uri("http://x/".to_owned()), false),
            (Llsd::Array(Vec::new()), false),
            (Llsd::Array(vec![Llsd::Integer(0)]), true),
            (Llsd::Map(Map::new()), false),
        ] {
            let described = format!("{value:?}");
            let mut map = full_body();
            map.insert("is_externally_visible".to_owned(), value);
            assert_eq!(
                cap_write(&map).public_access,
                expected,
                "the element {described}"
            );
        }
    }

    /// The statuses that need no body: 404 for a method other than POST
    /// (134-138), which answers before the presence is looked up, 501 for a cap
    /// with no frame (146-150's state, moved ahead of the lookup for the reason
    /// at 162-168) and 501 for a gate the region never bound.
    #[tokio::test]
    async fn the_statuses_that_need_no_body_answer_as_the_pin_does() {
        let frame = frame_with(Some(OWNER)).await;
        let caps = cap_set(Some(frame), OWNER);
        for method in ["GET", "PUT", "HEAD", "DELETE", "POST ", "post"] {
            let answer = caps
                .handle(exchange(OWNER, method, body(&full_body())))
                .await;
            assert!(answer.handled, "{method}");
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method}");
            assert!(answer.body.is_empty(), "{method}");
        }
        // The name is the cap's own: a foreign exchange is a miss, not an
        // answer, so the registry's next service gets it.
        let mut foreign = exchange(OWNER, "POST", body(&full_body()));
        foreign.name = "EstateAccess".to_owned();
        assert!(!caps.handle(foreign).await.handled);

        // An unwired cap: 501 on a POST, because 146-150's state is the only
        // one here that stands in for a region with no estate settings. A GET
        // is still the 404 at 134-138, which the pin answers before the
        // presence lookup at 140 and the estate settings at 146 alike.
        let unwired = cap_set(None, OWNER);
        let answer = unwired
            .handle(exchange(OWNER, "POST", body(&full_body())))
            .await;
        assert_eq!(answer.status, StatusCode::NOT_IMPLEMENTED);
        let answer = unwired.handle(exchange(OWNER, "GET", Vec::new())).await;
        assert_eq!(
            answer.status,
            StatusCode::NOT_FOUND,
            "the method comes first"
        );

        // A gate the region never bound, behind a frame that is wired: the same
        // 501, for the same reason.
        let mut unbound = EstateChangeInfoCaps::new();
        unbound.set_frame(frame_with(Some(OWNER)).await);
        let answer = Arc::new(unbound)
            .handle(exchange(OWNER, "POST", body(&full_body())))
            .await;
        assert_eq!(answer.status, StatusCode::NOT_IMPLEMENTED);
    }

    /// 401, both halves of 140's conjunction: an agent the scene has no presence
    /// for, and one it has but the estate does not admit. The pin's single `if`
    /// makes them the same answer, and so does this.
    #[tokio::test]
    async fn an_absent_presence_and_a_stranger_answer_the_same_401() {
        let body = body(&full_body());
        // No presence at all for the acting agent.
        let frame = frame_with(None).await;
        let answer = cap_set(Some(Arc::clone(&frame)), OWNER)
            .handle(exchange(OWNER, "POST", body.clone()))
            .await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);

        // A presence for a stranger the estate does not admit.
        let frame = frame_with(Some(STRANGER)).await;
        let answer = cap_set(Some(frame), OWNER)
            .handle(exchange(STRANGER, "POST", body.clone()))
            .await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);

        // The nil UUID, which every branch of the gate refuses.
        let frame = frame_with(Some(Uuid::nil())).await;
        let answer = cap_set(Some(frame), OWNER)
            .handle(exchange(Uuid::nil(), "POST", body))
            .await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }

    /// 400 from the body: a body the pin's 15-byte sniff does not parse, and a
    /// body that parses to something other than a map (155's `(OSDMap)` cast).
    #[tokio::test]
    async fn a_body_that_is_not_an_llsd_map_answers_400() {
        let frame = frame_with(Some(OWNER)).await;
        let caps = cap_set(Some(frame), OWNER);
        for (label, payload) in [
            ("empty", Vec::new()),
            ("json", br#"{"estate_name":"x"}"#.to_vec()),
            ("text", b"estate_name".to_vec()),
            ("truncated", b"<llsd><map><key>".to_vec()),
        ] {
            let answer = caps.handle(exchange(OWNER, "POST", payload)).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{label}");
        }
        // An array, which parses and is not a map: the cast at 155 throws.
        let array = to_xml(&Llsd::Array(vec![Llsd::Integer(1)]));
        let answer = caps.handle(exchange(OWNER, "POST", array)).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "an array body");
    }

    /// Every status the pin's handler answers, replayed from the recording.
    /// `fixtures/region-write/cases/estatechangecap.txt` is generated at Pin10
    /// by `cargo xtask region-write generate` from the pin's own
    /// `EstateChangeInfoCapModule` over a `SceneHelpers` scene with the real
    /// permissions module and the real estate module, and digest-pinned by
    /// `fixtures/region-write/digests/estatechangecap.txt`.
    ///
    /// Two claims, and the split is the one the recording makes. The ten leg
    /// rows — the three methods that are not POST, the three agents 140 refuses,
    /// the nulled estate settings and the two bodies that are not a map — are
    /// driven here and compared against the recorded status. The thirty-one
    /// write rows are compared against the two things every one of them carries:
    /// a 200 and a stored write. So a regenerated fixture that turned a write row
    /// into a refusal, or that dropped the store, reddens here. The nine flags
    /// those rows record are **not** compared here:
    /// `every_recorded_cap_row_stores_the_nine_the_pin_stored` below replays all
    /// 79 of them through the handler and compares the nine the pin stored.
    /// `every_element_coerces_as_the_recorded_table_says` and
    /// `the_two_overrides_are_optional_and_only_one_is_negated` carry
    /// `cap_write`'s own claim over the `coerce`, `missing` and `override-*`
    /// rows' shapes, and neither reads the fixture.
    #[tokio::test]
    async fn every_recorded_status_answers_as_the_pin_does() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/region-write/cases/estatechangecap.txt"
        );
        let recorded =
            std::fs::read_to_string(path).unwrap_or_else(|error| panic!("the fixture: {error}"));
        let rows: Vec<(&str, &str)> = recorded
            .lines()
            .filter_map(|line| {
                let rest = line.strip_prefix("estatechangecap ")?;
                let (label, detail) = rest.split_once(" -> ")?;
                Some((label, detail))
            })
            .filter(|(label, _)| *label != "granted")
            .filter(|(label, _)| !label.starts_with("registration "))
            .filter(|(label, _)| !label.starts_with("coerce "))
            .collect();
        fn status_of(detail: &str) -> &str {
            let at = detail
                .find("status=")
                .unwrap_or_else(|| panic!("the row carries no status: {detail}"));
            let code = &detail[at + "status=".len()..];
            let end = code.find(' ').unwrap_or(code.len());
            &code[..end]
        }
        let writes: Vec<(&str, &str)> = rows
            .iter()
            .copied()
            .filter(|(label, _)| {
                !matches!(
                    *label,
                    "get"
                        | "put"
                        | "head"
                        | "no-presence"
                        | "stranger"
                        | "nil"
                        | "no-estate-settings"
                        | "no-estate-settings-get"
                        | "empty-body"
                        | "array-body"
                )
            })
            .collect();
        // 41 status rows: the eight legs below, the two above and the thirty-one
        // writes.
        assert_eq!(rows.len(), 41, "the status rows");
        assert_eq!(writes.len(), 31, "the write rows");
        for (label, detail) in &writes {
            assert_eq!(status_of(detail), "200", "{label}");
            assert!(
                detail.contains("stores=1"),
                "{label}: the write was stored, not refused"
            );
            assert!(
                detail.contains(" order=store"),
                "{label}: 2268 ran; {:?}",
                &detail[detail.find(" order=").unwrap()..]
            );
        }

        let frame = frame_with(Some(OWNER)).await;
        let caps = cap_set(Some(Arc::clone(&frame)), OWNER);
        let body = body(&full_body());
        // Two rows the port cannot answer, because the state that produces them
        // does not exist here. Nulling the region's estate settings leaves
        // `RegionInfo.EstateSettings`'s getter (RegionInfo.cs 213-221) to create
        // a fresh one whose owner is the nil UUID, so the pin's gate at 140's
        // second half refuses and the answer is the 401 rather than the 501 at
        // 148 — which is dead on both counts, the getter never answering null.
        // Ferroan's estate model is built once at startup from the stored row and
        // is never null, so there is no request that reaches either answer; the
        // port's 501 stands for the two states that do exist here, an unwired
        // frame and an unbound gate, and `the_statuses_that_need_no_body_answer_
        // as_the_pin_does` drives them. The recorded answers are asserted rather
        // than dropped, so a pin that changed either reddens.
        for (label, expected) in [
            ("no-estate-settings", "401"),
            ("no-estate-settings-get", "404"),
        ] {
            let detail = rows
                .iter()
                .find(|(other, _)| *other == label)
                .unwrap_or_else(|| panic!("the fixture carries no `{label}` row"))
                .1;
            assert_eq!(status_of(detail), expected, "{label}");
            assert!(
                detail.contains(" presence=True "),
                "{label}: the client is present"
            );
        }

        let legs: [(&str, &str, Uuid, Vec<u8>); 8] = [
            ("get", "GET", OWNER, Vec::new()),
            ("put", "PUT", OWNER, body.clone()),
            ("head", "HEAD", OWNER, Vec::new()),
            ("no-presence", "POST", ABSENT, body.clone()),
            ("stranger", "POST", STRANGER, body.clone()),
            ("nil", "POST", Uuid::nil(), body.clone()),
            ("empty-body", "POST", OWNER, Vec::new()),
            ("array-body", "POST", OWNER, to_xml(&Llsd::Array(vec![]))),
        ];
        for (label, method, acting, payload) in legs {
            let (recorded_label, detail) = rows
                .iter()
                .find(|(other, _)| *other == label)
                .unwrap_or_else(|| panic!("the fixture carries no `{label}` row"));
            let _ = recorded_label;
            assert_eq!(
                method,
                detail
                    .split("method=")
                    .nth(1)
                    .and_then(|rest| rest.split(' ').next())
                    .unwrap(),
                "{label}: the row's method"
            );
            let answer = caps.handle(exchange(acting, method, payload)).await;
            assert!(answer.handled, "{label}");
            assert_eq!(
                answer.status.as_u16(),
                status_of(detail).parse::<u16>().unwrap(),
                "{label}"
            );
        }
    }

    /// The (260) route's gate (11265): an agent the estate does not admit gets
    /// nothing at all — no write, no packet, and an `Applied` answer the
    /// circuit drops, because the pin returns at 11271 without raising the event
    /// and the caller cannot tell a refusal from a write.
    #[tokio::test]
    async fn the_udp_route_refuses_a_stranger_without_asking_the_frame() {
        let frame = frame_with(Some(OWNER)).await;
        let staff = gate_for(OWNER, &[MANAGER]);
        // The word that clears the four bits whose fresh value differs from
        // zero: `PublicAccess` and `AllowDirectTeleport` and `AllowVoice` go
        // false and `TaxFree` goes true, because 2226-2229 stores the negation
        // of bit 0x20.
        let change = EstateChangeInfoMessage {
            invoice: INVOICE,
            flags: 0,
            parms2: 7,
        };
        let answer = estate_change_write(&frame, &staff, STRANGER, change, None);
        match answer {
            SceneAnswer::Ready(Ok(reply)) => {
                assert!(
                    matches!(reply, SceneReply::Applied),
                    "the pin answers Applied"
                )
            }
            other => panic!("the refusal answers Applied, got {other:?}"),
        }
        // The estate is untouched: the write never reached the frame.
        let estate = frame
            .region_info_state()
            .unwrap()
            .wait()
            .await
            .unwrap()
            .0
            .estate;
        assert!(estate.public_access, "the bit was never stored");
        assert!(!estate.tax_free, "and neither was its negation");
        assert!(estate.allow_direct_teleport);
        assert!(estate.allow_voice);

        // The owner and a manager both reach the frame.
        for agent in [OWNER, MANAGER] {
            let answer = estate_change_write(
                &frame,
                &staff,
                agent,
                EstateChangeInfoMessage {
                    invoice: INVOICE,
                    flags: 0,
                    parms2: 7,
                },
                None,
            );
            match answer {
                SceneAnswer::Waiting(_) => {}
                other => panic!("the write is awaited, got {other:?}"),
            }
        }
        let estate = frame
            .region_info_state()
            .unwrap()
            .wait()
            .await
            .unwrap()
            .0
            .estate;
        assert!(!estate.public_access, "the word cleared the bit");
        assert!(estate.tax_free, "and stored its negation");
        assert!(!estate.allow_direct_teleport);
        assert!(!estate.allow_voice);
    }

    /// A frame whose estate carries an id the post can name, so a trigger row's
    /// witness is a value rather than the default zero.
    async fn frame_in_estate(estate_id: u32) -> Arc<TerrainFrame> {
        let frame = seeded_frame(true, true).await;
        let mut model = frame.region_info_state().unwrap().wait().await.unwrap().0;
        model.estate.estate_id = estate_id;
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// The cap's completion raises the estate change (Q725): the pin runs
    /// `TriggerEstateInfoChange` at `EstateManagementModule.cs` 2304,
    /// after the packet is sent, so the 200 answer carries the post and the
    /// job names the estate the write just stored. A write the gate refuses
    /// raises nothing, which the stranger row above already answers for the
    /// scene leg.
    #[tokio::test]
    async fn the_caps_completion_raises_the_estate_change() {
        let frame = frame_in_estate(7).await;
        let caps = cap_set(Some(Arc::clone(&frame)), OWNER);
        let (connector, mut inbox) = connector_with(Arc::clone(&frame), OWNER);
        caps.bind_connector(connector);
        let answer = caps
            .handle(exchange(OWNER, "POST", body(&full_body())))
            .await;
        assert_eq!(answer.status.as_u16(), 200, "the write was admitted");
        assert_eq!(
            inbox.try_recv().expect("the completion queued one send"),
            SendJob::UpdateEstate { estate_id: 7 },
            "the job names the estate the live model carries"
        );
        assert!(inbox.try_recv().is_err(), "one write, one post");
    }

    /// The (260) route's raiser (`EstateManagementModule.cs` 2275) runs after
    /// the write lands and before the `Applied` answer, so a caller that
    /// awaits the answer has seen the post queued. The write is the same one
    /// the refusal row above drives, and the answer is unchanged by the
    /// connector: a refusal to queue is logged and carried on from.
    #[tokio::test]
    async fn the_udp_route_raises_the_estate_change_after_the_write() {
        let frame = frame_in_estate(9).await;
        let staff = gate_for(OWNER, &[MANAGER]);
        let (connector, mut inbox) = connector_with(Arc::clone(&frame), OWNER);
        let change = EstateChangeInfoMessage {
            invoice: INVOICE,
            flags: 0,
            parms2: 7,
        };
        let result = estate_change_write(&frame, &staff, OWNER, change, Some(connector))
            .reply()
            .await;
        assert!(
            matches!(result, Ok(SceneReply::Applied)),
            "the pin answers Applied"
        );
        assert_eq!(
            inbox.try_recv().expect("the raiser queued one send"),
            SendJob::UpdateEstate { estate_id: 9 }
        );
        assert!(inbox.try_recv().is_err(), "one write, one post");

        // The refused route queues nothing: a stranger's write never reaches
        // the frame, so there is no completion to raise from.
        let (connector, mut inbox) = connector_with(Arc::clone(&frame), OWNER);
        let answer = estate_change_write(
            &frame,
            &staff,
            STRANGER,
            EstateChangeInfoMessage {
                invoice: INVOICE,
                flags: 0,
                parms2: 7,
            },
            Some(connector),
        );
        assert!(
            matches!(answer.reply().await, Ok(SceneReply::Applied)),
            "the refusal answers Applied too"
        );
        assert!(inbox.try_recv().is_err(), "a stranger raises nothing");
    }

    /// A frame whose estate starts away from every value the cap's body
    /// stores. A write that assigned nothing would then agree with the
    /// initialiser and pass, which is the vacuity the scene's own write tests
    /// were rewritten to avoid. The two seeds each caller passes are the ones
    /// its own assertions need: see `an_admitted_post_answers_200_and_stores_
    /// the_seven` for what the pair of them rules out.
    async fn seeded_frame(tax_free: bool, allow_environment_override: bool) -> Arc<TerrainFrame> {
        let frame = frame_with(Some(OWNER)).await;
        let mut model = frame.region_info_state().unwrap().wait().await.unwrap().0;
        model.estate.public_access = false;
        model.estate.allow_direct_teleport = false;
        model.estate.deny_anonymous = false;
        model.estate.allow_voice = false;
        model.estate.deny_minors = false;
        // The two keys the handler reads and throws away, and the two the
        // seven do not name: all four keep whatever the seed put here. The
        // five booleans above are seeded false because `full_body` stores true
        // into every one of them.
        model.estate.deny_identified = true;
        model.estate.deny_transacted = true;
        model.estate.tax_free = tax_free;
        model.estate.allow_environment_override = allow_environment_override;
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// The live estate, read back through the frame: the cap's answer carries
    /// no body, so nothing else can say what the write stored.
    async fn estate_of(frame: &TerrainFrame) -> ferroan_scene::region_info::EstateInfo {
        frame
            .region_info_state()
            .unwrap()
            .wait()
            .await
            .unwrap()
            .0
            .estate
    }

    /// An admitted POST end to end: the gate says yes, the body parses, the
    /// seven keys are stored, and the answer is 200 with an empty body and the
    /// layer's own content type.
    ///
    /// `every_recorded_status_answers_as_the_pin_does` drives the handler for
    /// the eight leg rows and compares the recording's thirty-one write rows
    /// against a 200 and a stored write; this drives the handler for a write,
    /// which is the row's own criterion.
    ///
    /// Neither override is in the body, and an absent key is not a refusal:
    /// 179-180 and 183-184 go through `TryGetValue` and each has its own
    /// default. `TaxFree`'s is `!EstateSettings.TaxFree`, so the seeded true is
    /// stored **false** — the flip the recording measures at
    /// `override-public taxfree-before=True present=absent`. `AllowEnvironment-
    /// Override`'s is the live value, so the seeded true stands, at
    /// `override-environment before=True present=absent`. Between the two rows
    /// of this test and the one below, all three candidate rules — negate the
    /// key, keep the estate, flip the estate — are told apart for both fields.
    #[tokio::test]
    async fn an_admitted_post_answers_200_and_stores_the_seven() {
        let frame = seeded_frame(true, true).await;
        let caps = cap_set(Some(Arc::clone(&frame)), OWNER);
        let answer = caps
            .handle(exchange(OWNER, "POST", body(&full_body())))
            .await;
        assert!(answer.handled, "the cap took the request");
        assert_eq!(answer.status.as_u16(), 200, "195's 200");
        assert!(answer.body.is_empty(), "the 200 carries no body");
        assert_eq!(answer.content_type, DEFAULT_MIME, "the layer's own default");

        let estate = estate_of(&frame).await;
        assert!(estate.public_access, "is_externally_visible");
        assert!(estate.allow_direct_teleport, "allow_direct_teleport");
        assert!(estate.deny_anonymous, "deny_anonymous");
        assert!(estate.allow_voice, "allow_voice_chat");
        assert!(estate.deny_minors, "deny_age_unverified");
        assert!(
            !estate.tax_free,
            "176-180's default is !TaxFree, so the absent key flipped the seeded true"
        );
        assert!(
            estate.allow_environment_override,
            "182-184's default is the live value, so the absent key kept the seeded true"
        );
        assert!(estate.deny_identified, "not one of the seven");
        assert!(estate.deny_transacted, "and not one of the seven");
    }

    /// The same handler on a body that carries both overrides: 179-180 stores
    /// `!AsBoolean()` into `TaxFree` and 183-184 stores `AsBoolean()` into
    /// `AllowEnvironmentOverride` with no negation. `cap_write`'s own table is
    /// `the_two_overrides_are_optional_and_only_one_is_negated`; this is that
    /// table run through the handler, the gate and the frame.
    ///
    /// Both keys are true against a seed of false for each field, which is the
    /// combination that tells the two rules apart: a flip would store `true`
    /// into `TaxFree` and a negation would store `false` into
    /// `AllowEnvironmentOverride`. The recording's other four rows are
    /// `override-public taxfree-before=False present=True` and
    /// `override-environment before=True present=False`.
    #[tokio::test]
    async fn the_two_overrides_land_negated_and_plain_through_the_handler() {
        let frame = seeded_frame(false, false).await;
        let caps = cap_set(Some(Arc::clone(&frame)), OWNER);
        let mut map = full_body();
        map.insert("override_public_access".to_owned(), Llsd::Boolean(true));
        map.insert("override_environment".to_owned(), Llsd::Boolean(true));
        let answer = caps.handle(exchange(OWNER, "POST", body(&map))).await;
        assert_eq!(answer.status.as_u16(), 200);
        let estate = estate_of(&frame).await;
        assert!(
            !estate.tax_free,
            "180 stores the negation of a true key, and a flip of the seeded false would be true"
        );
        assert!(
            estate.allow_environment_override,
            "184 stores the key itself and not its negation"
        );
    }
    /// The ten leg rows, which answer before a write and are driven by
    /// `every_recorded_status_answers_as_the_pin_does` for their statuses.
    /// `no-estate-settings` and `no-estate-settings-get` are not replayable
    /// here at all: the pin's null estate is gone by the time 146-150 reads
    /// it, because `RegionInfo.EstateSettings`'s getter (RegionInfo.cs
    /// 213-221) creates one, and Ferroan's estate model is built once at
    /// startup and is never null.
    const LEG_ROWS: [&str; 10] = [
        "get",
        "put",
        "head",
        "no-presence",
        "stranger",
        "nil",
        "no-estate-settings",
        "no-estate-settings-get",
        "empty-body",
        "array-body",
    ];

    /// The nine flags one recorded row stores, under the names the recording
    /// uses.
    struct Nine {
        public: bool,
        taxfree: bool,
        env: bool,
        teleport: bool,
        anon: bool,
        ident: bool,
        transacted: bool,
        voice: bool,
        minors: bool,
    }

    /// The row's `flags=` field, parsed. Every one of the 79 replayed rows
    /// carries all nine, so a row that lost one reddens here rather than
    /// comparing seven and passing.
    fn recorded_nine(label: &str, detail: &str) -> Nine {
        let at = detail
            .find("flags=")
            .unwrap_or_else(|| panic!("{label}: the row carries no flags"));
        let rest = &detail[at + "flags=".len()..];
        let mut found = std::collections::BTreeMap::new();
        for pair in rest.split(' ') {
            if let Some((key, value)) = pair.split_once('=') {
                found.insert(key.to_owned(), value == "True");
            }
        }
        let flag = |key: &str| -> bool {
            *found
                .get(key)
                .unwrap_or_else(|| panic!("{label}: the row records no `{key}`"))
        };
        Nine {
            public: flag("public"),
            taxfree: flag("taxfree"),
            env: flag("env"),
            teleport: flag("teleport"),
            anon: flag("anon"),
            ident: flag("ident"),
            transacted: flag("transacted"),
            voice: flag("voice"),
            minors: flag("minors"),
        }
    }

    /// The 48 `coerce` rows' elements, in the oracle's own order
    /// (`EstateChange.cs` 834-889): the key, the shape's name and the element.
    /// Two shapes carry a different value per key in the oracle — `Integer`,
    /// `Real`, `Binary`, `Array` and `Map` are 1/2.5/`{1}`/`{1}` for the
    /// visible key and 7/1.5/`{1,2}`/`{1,2}` for the two discarded ones — so
    /// the table is keyed by the pair and not by the shape alone.
    ///
    /// The element's exact bytes never reach a stored flag for `estate_name`
    /// and `invoice`, which 167 and 168 read and throw away; that is the
    /// claim those 24 rows carry, and the recorded nine is what witnesses it.
    fn coerce_elements() -> Vec<(&'static str, &'static str, Llsd)> {
        // 833: `new DateTime(2020, 1, 1, 0, 0, 0, DateTimeKind.Utc)`, which is
        // 1577836800 s after the Unix epoch and `Llsd::Date` counts
        // 100-nanosecond ticks from there. A closure and not a binding: three
        // rows carry the date and `Llsd` is not `Copy`.
        let date = || Llsd::Date(15_778_368_000_000_000);
        let one = |value: i32| {
            let mut map = Map::new();
            map.insert("a".to_owned(), Llsd::Integer(value));
            Llsd::Map(map)
        };
        vec![
            ("is_externally_visible", "Boolean", Llsd::Boolean(true)),
            ("is_externally_visible", "Integer0", Llsd::Integer(0)),
            ("is_externally_visible", "Integer", Llsd::Integer(1)),
            (
                "is_externally_visible",
                "String-true",
                Llsd::String("true".to_owned()),
            ),
            (
                "is_externally_visible",
                "String-False-space",
                Llsd::String("False ".to_owned()),
            ),
            (
                "is_externally_visible",
                "String-empty",
                Llsd::String(String::new()),
            ),
            (
                "is_externally_visible",
                "String-zero",
                Llsd::String("0".to_owned()),
            ),
            ("is_externally_visible", "Real-zero", Llsd::Real(0.0)),
            ("is_externally_visible", "Real", Llsd::Real(2.5)),
            ("is_externally_visible", "Binary", Llsd::Binary(vec![1])),
            (
                "is_externally_visible",
                "Binary-empty",
                Llsd::Binary(Vec::new()),
            ),
            (
                "is_externally_visible",
                "Uri",
                Llsd::Uri("http://x/".to_owned()),
            ),
            ("is_externally_visible", "Date", date()),
            (
                "is_externally_visible",
                "Array-empty",
                Llsd::Array(Vec::new()),
            ),
            (
                "is_externally_visible",
                "Array-one",
                Llsd::Array(vec![Llsd::Integer(0)]),
            ),
            ("is_externally_visible", "Map-empty", Llsd::Map(Map::new())),
            ("is_externally_visible", "Map-one", one(0)),
            ("deny_age_unverified", "Integer0", Llsd::Integer(0)),
            (
                "deny_age_unverified",
                "String-no",
                Llsd::String("no".to_owned()),
            ),
            ("deny_age_unverified", "Binary", Llsd::Binary(vec![1])),
            (
                "allow_voice_chat",
                "String-one",
                Llsd::String("1".to_owned()),
            ),
            ("allow_voice_chat", "Integer0", Llsd::Integer(0)),
            (
                "allow_direct_teleport",
                "String-false",
                Llsd::String("false".to_owned()),
            ),
            ("deny_anonymous", "Real-one", Llsd::Real(1.0)),
            ("estate_name", "String", Llsd::String("x".to_owned())),
            ("estate_name", "Integer", Llsd::Integer(7)),
            ("estate_name", "Real", Llsd::Real(1.5)),
            ("estate_name", "Binary", Llsd::Binary(vec![1, 2])),
            ("estate_name", "Binary-empty", Llsd::Binary(Vec::new())),
            ("estate_name", "Date", date()),
            ("estate_name", "Uri", Llsd::Uri("http://x/".to_owned())),
            ("estate_name", "Array", Llsd::Array(vec![Llsd::Integer(1)])),
            ("estate_name", "Map", one(1)),
            ("invoice", "Uuid", Llsd::Uuid(INVOICE)),
            ("invoice", "Uuid-nil", Llsd::Uuid(Uuid::nil())),
            ("invoice", "String-uuid", Llsd::String(INVOICE.to_string())),
            (
                "invoice",
                "String-not-a-uuid",
                Llsd::String("not-a-uuid".to_owned()),
            ),
            ("invoice", "String-empty", Llsd::String(String::new())),
            ("invoice", "String-spaces", Llsd::String("   ".to_owned())),
            (
                "invoice",
                "Binary16",
                // `ChangeInvoice.GetBytes()` at 875. The value is read at 168
                // and thrown away, so the byte order this side's UUID gives is
                // not observable here; the row witnesses that nothing reads it.
                Llsd::Binary(INVOICE.as_bytes().to_vec()),
            ),
            ("invoice", "Binary4", Llsd::Binary(vec![1, 2, 3, 4])),
            ("invoice", "Binary-empty", Llsd::Binary(Vec::new())),
            ("invoice", "Integer", Llsd::Integer(7)),
            ("invoice", "Real", Llsd::Real(1.5)),
            ("invoice", "Date", date()),
            ("invoice", "Uri", Llsd::Uri("http://x/".to_owned())),
            ("invoice", "Array", Llsd::Array(vec![Llsd::Integer(1)])),
            ("invoice", "Map", one(1)),
        ]
    }

    /// One row's body and the two seeds its row carries, rebuilt from the
    /// label the way the oracle rebuilds them.
    fn cap_body_for(label: &str) -> (Map, bool, bool) {
        // 736-738: the full body with one of the seven keys removed.
        if let Some(key) = label.strip_prefix("missing ") {
            let mut map = full_body();
            if map.shift_remove(key).is_none() {
                panic!("`{label}`: the body carries no `{key}` to remove");
            }
            return (map, false, false);
        }
        // 704 and 740 and 779: the full body, posted three times under three
        // names, and the three rows' nine are the same nine.
        if matches!(label, "owner" | "all-true" | "invoice uuid-object") {
            return (full_body(), false, false);
        }
        // 780-784: all five false.
        if label == "all-false" {
            return (all_five(false), false, false);
        }
        // 785-789: one of the five false, the other four true.
        let false_key = match label {
            "externally-visible-false" => Some("is_externally_visible"),
            "direct-teleport-false" => Some("allow_direct_teleport"),
            "deny-anonymous-false" => Some("deny_anonymous"),
            "deny-age-unverified-false" => Some("deny_age_unverified"),
            "voice-chat-false" => Some("allow_voice_chat"),
            _ => None,
        };
        if let Some(key) = false_key {
            let mut map = full_body();
            let element = map
                .get_mut(key)
                .unwrap_or_else(|| panic!("`{label}`: no `{key}` in the body"));
            *element = Llsd::Boolean(false);
            return (map, false, false);
        }
        // 741-776: the three invoice shapes, each on a seven-key map whose
        // estate name is "x" rather than the full body's.
        if let Some(shape) = label
            .strip_prefix("invoice ")
            .filter(|shape| *shape != "uuid-object")
        {
            let element = match shape {
                "string" => Llsd::String(INVOICE.to_string()),
                "binary" => Llsd::Binary(INVOICE.as_bytes().to_vec()),
                "not-a-uuid" => Llsd::String("not-a-uuid".to_owned()),
                other => panic!("`{label}`: no body rebuilt for `{other}`"),
            };
            let mut map = Map::new();
            map.insert("estate_name".to_owned(), Llsd::String("x".to_owned()));
            map.insert("invoice".to_owned(), element);
            for key in [
                "is_externally_visible",
                "allow_direct_teleport",
                "deny_anonymous",
                "deny_age_unverified",
                "allow_voice_chat",
            ] {
                map.insert(key.to_owned(), Llsd::Boolean(true));
            }
            return (map, false, false);
        }
        // 796-821: the two override families, each over the two seeds and the
        // three `present` shapes.
        if let Some(rest) = label.strip_prefix("override-public ") {
            let (before, present) = override_pair(label, rest, "taxfree-before");
            let mut map = full_body();
            if let Some(value) = present {
                map.insert("override_public_access".to_owned(), Llsd::Boolean(value));
            }
            return (map, before, false);
        }
        if let Some(rest) = label.strip_prefix("override-environment ") {
            let (before, present) = override_pair(label, rest, "before");
            let mut map = full_body();
            if let Some(value) = present {
                map.insert("override_environment".to_owned(), Llsd::Boolean(value));
            }
            return (map, false, before);
        }
        // 834-889: the full body with one key replaced by the row's shape.
        if let Some(rest) = label.strip_prefix("coerce ") {
            let (key, shape) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("`{label}`: no shape in the label"));
            let element = coerce_elements()
                .into_iter()
                .find(|(row_key, row_shape, _)| *row_key == key && *row_shape == shape)
                .unwrap_or_else(|| panic!("`{label}`: the table carries no such shape"))
                .2;
            let mut map = full_body();
            map.insert(key.to_owned(), element);
            return (map, false, false);
        }
        panic!("`{label}`: no body rebuilt for this row");
    }

    /// `Full` at 780-789's five-boolean shape: all five the same.
    fn all_five(value: bool) -> Map {
        let mut map = full_body();
        for key in [
            "is_externally_visible",
            "allow_direct_teleport",
            "deny_anonymous",
            "deny_age_unverified",
            "allow_voice_chat",
        ] {
            map.insert(key.to_owned(), Llsd::Boolean(value));
        }
        map
    }

    /// One override family's two readings: the seed the row runs against and
    /// the key's value, `None` for the `present=absent` row.
    fn override_pair(label: &str, rest: &str, before_key: &str) -> (bool, Option<bool>) {
        let before = rest
            .split(' ')
            .find_map(|part| part.strip_prefix(&format!("{before_key}=")))
            .unwrap_or_else(|| panic!("`{label}`: no `{before_key}`"));
        let present = rest
            .split(' ')
            .find_map(|part| part.strip_prefix("present="))
            .unwrap_or_else(|| panic!("`{label}`: no `present`"));
        let before = match before {
            "False" => false,
            "True" => true,
            other => panic!("`{label}`: `{other}` is not a seed"),
        };
        let present = match present {
            "absent" => None,
            "False" => Some(false),
            "True" => Some(true),
            other => panic!("`{label}`: `{other}` is not a present"),
        };
        (before, present)
    }

    /// The cap group's rows replayed through the handler: every recorded row
    /// that carries a write, driven through `caps.handle` as the estate owner,
    /// with all nine recorded `flags=` values compared against the estate read
    /// back through `region_info_state`.
    ///
    /// `every_recorded_status_answers_as_the_pin_does` compares those rows'
    /// recorded status, `stores` and `order` and drives the handler for the
    /// eight leg rows, but never compares a stored flag against the recording,
    /// so the port's cap values were witnessed only by expectations this change
    /// wrote. This is the cap group's answer to the UDP group's
    /// `every_admitted_estatechange_row_stores_the_nine_the_pin_stored`, and
    /// with it the 48 `coerce` rows are replayed too — which is what
    /// `every_element_coerces_as_the_recorded_table_says`'s hand-written table
    /// cannot be: that one reads no fixture.
    ///
    /// The bodies come from `cap_body_for`, which rebuilds each the way the
    /// oracle builds it; the outcome compared is the recording's, so an
    /// element built wrong here reddens on the row rather than passing. The
    /// seeds follow `Post` (610-665), and Ferroan's `EstateInfo` default agrees
    /// with the pin's fresh `EstateSettings` on all four fields no body writes.
    /// The five booleans a body always carries are seeded to the **opposite**
    /// of what the row recorded, which the oracle's fresh settings leave to
    /// chance: a write that assigned nothing would then have to agree with the
    /// seed as well as with the pin.
    #[tokio::test]
    async fn every_recorded_cap_row_stores_the_nine_the_pin_stored() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/region-write/cases/estatechangecap.txt"
        );
        let recorded =
            std::fs::read_to_string(path).unwrap_or_else(|error| panic!("the fixture: {error}"));
        let frame = frame_with(Some(OWNER)).await;
        let caps = cap_set(Some(Arc::clone(&frame)), OWNER);
        let mut rows = 0;
        for line in recorded.lines() {
            let Some(rest) = line.strip_prefix("estatechangecap ") else {
                continue;
            };
            let Some((label, detail)) = rest.split_once(" -> ") else {
                continue;
            };
            if label == "granted" || label.starts_with("registration ") || LEG_ROWS.contains(&label)
            {
                continue;
            }
            let want = recorded_nine(label, detail);
            let (map, tax_free, allow_environment_override) = cap_body_for(label);
            let mut model = frame.region_info_state().unwrap().wait().await.unwrap().0;
            model.estate.public_access = !want.public;
            model.estate.allow_direct_teleport = !want.teleport;
            model.estate.deny_anonymous = !want.anon;
            model.estate.allow_voice = !want.voice;
            model.estate.deny_minors = !want.minors;
            // The two the body may not carry, seeded as the row seeds them.
            model.estate.tax_free = tax_free;
            model.estate.allow_environment_override = allow_environment_override;
            // The two no body names, which the recording holds at the seed.
            model.estate.deny_identified = false;
            model.estate.deny_transacted = false;
            frame
                .set_region_info_model(model)
                .unwrap()
                .wait()
                .await
                .unwrap();

            let answer = caps.handle(exchange(OWNER, "POST", body(&map))).await;
            assert!(answer.handled, "{label}: the cap took the request");
            assert_eq!(answer.status.as_u16(), 200, "{label}");
            assert!(answer.body.is_empty(), "{label}: the 200 carries no body");

            let estate = estate_of(&frame).await;
            for (name, stored, recorded_value) in [
                ("public", estate.public_access, want.public),
                ("taxfree", estate.tax_free, want.taxfree),
                ("env", estate.allow_environment_override, want.env),
                ("teleport", estate.allow_direct_teleport, want.teleport),
                ("anon", estate.deny_anonymous, want.anon),
                ("ident", estate.deny_identified, want.ident),
                ("transacted", estate.deny_transacted, want.transacted),
                ("voice", estate.allow_voice, want.voice),
                ("minors", estate.deny_minors, want.minors),
            ] {
                assert_eq!(
                    stored, recorded_value,
                    "{label}: the pin stored {name}={recorded_value} and the port stored {stored}"
                );
            }
            rows += 1;
        }
        assert_eq!(rows, 79, "every recorded write row replays");
    }
}
