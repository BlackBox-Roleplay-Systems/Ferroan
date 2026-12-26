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
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (OnRegisterCaps 352-369: the two registrations and the random path each
//       gets; processEnv 372-388 and processExtEnv 390-410: the verb dispatch
//       and the 405 both take on a method the switch does not route;
//      DeleteExtEnvironmentSettings 412-447: the query read 414-422, the region
//       arm 424-428, the parcel arm 429-437 and the success body 439-446;
//      GetExtEnvironmentSettings 449-506: the query read 451-458, the presence
//       test 460-466, the estate gate and the parcel lookup 475-480, the
//       default reply 481-487 and `ToCapBytes` 490; GetEnvironmentSettings
//       676-719: the presence test 682-688, the estate gate and the positional
//       lookup 694-700, the `GetRegionEnvironment` fallback 701 and
//       `ToCapWLBytes` 703; Initialise 76-92: the gate both names sit behind)
//   Source/OpenSim.Framework/ViewerEnvironment.cs
//     (ToCapBytes 468-492, ToCapWLBytes 494-511 and DefaultToOSD 551-570)
//   Source/OpenSim.Framework/LLSDxmlEncode.cs
//     (Start 53-61, AddMap 81-84, AddEndMap 86-89, AddArray 97-100,
//      AddEndArray 102-105, AddElem(string, bool) 434-444 and
//      AddElem(string, UUID) 656-670)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleStreamHandler.cs
//     (Handle 76-104: the `catch` that answers a throw with a 500)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the scene reads the two gets make and the parcel clear the
// delete runs live in `ferroan-scene` (the frame runs on its own thread, D6),
// and the light-share push the two refreshes ask for is
// `crate::light_share_push`. The module's `m_cachedbytes`/`m_cachedWLbytes`
// memoisation (455-457, `InvalidateCaches` 459-466) is not modelled, as
// Q569b records for the same omission. `Retry-After` (464, 686) has no counterpart:
// `CapAnswer` carries no header field. The module's two write methods
// (`SetEnvironmentSettings` 721-807 and `SetExtEnvironmentSettings` 508-674) are
// not this row's: the pin routes `POST` and `PUT` to them, stores the cell and
// answers 200, and this port answers 405, which is the pin's own
// status for a method its switch does not route and a divergence on a route the
// pin has. D-Q569f records it.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q569f's region half (P5.80f): the two environment capabilities a viewer
//! registers, the three handlers they route to, and the bodies they answer.
//!
//! The pin registers both names in `EnvironmentModule.OnRegisterCaps`
//! (352-369), one `SimpleStreamHandler` per agent under a random path, and
//! Ferroan grants the names in `caps_policy` and dispatches on
//! [`CapExchange::name`] instead — the two splits being one, since a grant is
//! per name and a dispatch is per name here. What each name routes to differs:
//! `processEnv` (372-388) takes `GET` and sends everything else to a 405, while
//! `processExtEnv` (390-410) takes `GET`, `PUT`, `POST` and `DELETE` and 405s
//! the rest. Of the module's five handlers this row delivers the two gets and
//! the delete; its two write methods, which the pin routes to its own setters
//! and answers 200, answer 405 here — a divergence on a route the pin has — and
//! [`docs/found/Q569f.md`](../../../docs/found/Q569f.md) carries the seam.
//!
//! The three handlers read state on three threads. The presence, the estate
//! gate and the parcel cell belong to the frame ([`ferroan-scene`]'s
//! `environment_caps`), the region environment and `regionID` to the module the
//! region's cap layer already holds, and the delete's row write and viewer walk
//! to the light-share push. A get therefore costs one frame round trip and one
//! guard, and a delete one frame round trip plus the store and the walk.
//!
//! Nothing here reads a request body: the two gets take no body and the delete
//! takes only its query, so the size and depth bounds a body needs belong to
//! the writes and are owed with them.

use std::sync::{Arc, OnceLock};

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapGrantSet, CapService, CapTarget, CapsRegistry};
use ferroan_config::Config;
use ferroan_llsd::to_xml;
use ferroan_scene::{
    SharedEnvironment, TerrainFrame, ViewerEnvironment,
    environment_caps::{EnvironmentCapsParcel, EnvironmentCapsRead},
};
use ferroan_services::parse_i32;
use uuid::Uuid;

use crate::config::ObjectStore;
use crate::light_share_push;

/// `OnRegisterCaps` 356: the region's environment cap, whose `GET` answers the
/// environment of the parcel the asking viewer stands on.
pub const ENVIRONMENT_SETTINGS_CAP: &str = "EnvironmentSettings";
/// 364: the extended cap, whose `GET` takes a `parcelid` and whose `DELETE`
/// clears one parcel's environment or the region's.
pub const EXT_ENVIRONMENT_CAP: &str = "ExtEnvironment";

/// The section `Initialise` 78 reads, and the one both registrations sit behind.
const SECTION: &str = "ClientStack.LindenCaps";

/// `HttpResponse.DefaultContentType`
/// (`OSHttpServer/HttpResponse.cs` 10). Neither the module nor
/// `SimpleStreamHandler.Handle` 76-104 sets a type on any path below, so the
/// pin's layer writes its own default on the 200, the 405, the 500 and the 503
/// alike.
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";

/// `DeleteExtEnvironmentSettings` 414 and `GetExtEnvironmentSettings` 451
/// initialiser: the `parcelid` an absent, empty or unparseable query value
/// leaves, and the value that takes the region arm at 424 and 471.
const REGION_PARCEL: i32 = -1;

/// The two names `EnvironmentModule.OnRegisterCaps` 352-369 registers, and
/// nothing else.
///
/// Both sit behind the module's `Initialise` 76-92, which enables the
/// whole module only when `Cap_EnvironmentSettings` is exactly `localhost` —
/// ordinal and case-sensitive, with neither the external-URL branch the asset
/// caps carry nor the `false`/`0` exclusions `Cap_EstateAccess` takes — and
/// `AddRegion` 108-116 returns before it subscribes on a disabled module, so a
/// module that never enabled registers no handler for either name. The shipped
/// `RegionServerDefaults.ini` 926 sets the key to `localhost`, and its own
/// comment there records that the key also controls the `ExtEnvironment` cap,
/// which is why one gate admits both.
pub fn grant(grants: &mut CapGrantSet, config: &Config) {
    if config.get(SECTION, "Cap_EnvironmentSettings").unwrap_or("") != "localhost" {
        return;
    }
    grants.grant(ENVIRONMENT_SETTINGS_CAP, CapTarget::Local);
    grants.grant(EXT_ENVIRONMENT_CAP, CapTarget::Local);
}

/// What one region's delete needs to reach past the frame: the object store the
/// region's row is written to, and the module and registry the light-share push
/// closes over.
struct Runtime {
    caps: CapsRegistry,
    environment: SharedEnvironment,
}

/// The region's two environment capabilities.
///
/// The frame is held from construction, as [`object_media`](crate::object_media)
/// holds its own, because `caps_policy` grants the names and the seed a viewer
/// asks for is answered before the region is up. The module and the registry are
/// bound once, after `stage_workers`, which is the stage that builds the
/// simulation the module lives in; until then the cap answers 501 and serves
/// nothing, as the estate caps do until their gates bind, and the listener does
/// not serve until after that.
pub struct EnvironmentCaps {
    frame: Option<Arc<TerrainFrame>>,
    store: Option<ObjectStore>,
    runtime: OnceLock<Runtime>,
}

impl EnvironmentCaps {
    /// A capability with the region's frame and object store and no module yet.
    /// `bind` supplies the module and the registry.
    pub fn new(frame: Option<Arc<TerrainFrame>>, store: Option<ObjectStore>) -> Self {
        Self {
            frame,
            store,
            runtime: OnceLock::new(),
        }
    }

    /// Install the two handles the delete's refresh and every reply's
    /// `regionID` need. Called once, from `serve`, after `stage_workers`.
    pub fn bind(&self, caps: CapsRegistry, environment: SharedEnvironment) {
        let _ = self.runtime.set(Runtime { caps, environment });
    }

    /// The capability handler for the region's caps chain.
    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// 352-410: which handler each name's verb reaches.
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != ENVIRONMENT_SETTINGS_CAP && exchange.name != EXT_ENVIRONMENT_CAP {
            return CapAnswer::miss();
        }
        let Some(frame) = self.frame.as_ref() else {
            // The pin's module holds its scene and registers only from
            // `OnRegisterCaps`, which `AddRegion` 108-116 calls once the scene
            // exists, so there is no state in which the pin answers here. This
            // is the region not being up, and it takes the 501
            // `estate_change_info.rs` gives the same gap.
            return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
        };
        let Some(runtime) = self.runtime.get() else {
            return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
        };
        let extended = exchange.name == EXT_ENVIRONMENT_CAP;
        match exchange.method.as_str() {
            "GET" if extended => self.get_ext(frame, runtime, &exchange).await,
            "DELETE" if extended => self.delete(frame, runtime, &exchange).await,
            "GET" => self.get(frame, runtime, exchange.agent_id).await,
            // `processEnv` 372-388 routes `POST` to `SetEnvironmentSettings`
            // and `processExtEnv` 390-410 routes `PUT` and `POST` to
            // `SetExtEnvironmentSettings`. Neither setter is this row's, and
            // the answer they fall to here is the pin's own for a method its
            // switch does not route (382-386, 404-408): a 405 with no body and
            // nothing stored. That is a divergence and not a claim about a
            // route the pin has — the pin would answer its setter — and
            // `docs/found/Q569f.md` carries it with the rest of the seam.
            _ => status(StatusCode::METHOD_NOT_ALLOWED, Vec::new()),
        }
    }

    /// `GetEnvironmentSettings` 676-719: the viewer's own environment, then the
    /// parcel it stands on, then the region's.
    ///
    /// This handler takes no query (676: the signature has no request) and looks
    /// the parcel up by the asking viewer's position at 696, so the key is
    /// [`EnvironmentCapsParcel::AtPosition`] and the estate gate at 694 runs
    /// inside the frame read with it.
    async fn get(&self, frame: &Arc<TerrainFrame>, runtime: &Runtime, agent: Uuid) -> CapAnswer {
        let region_id = runtime.environment.lock().await.region_id();
        let facts = match read_facts(frame, agent, EnvironmentCapsParcel::AtPosition).await {
            Ok(facts) => facts,
            Err(answer) => return answer,
        };
        if facts.absent {
            // 682-688. The pin adds `Retry-After: 5` at 686 and
            // `CapAnswer` (`ferroan-client`'s) carries no header field, so the
            // status is the whole of what a viewer here receives;
            // `docs/found/Q569f.md` records the omission.
            return status(StatusCode::SERVICE_UNAVAILABLE, Vec::new());
        }
        // 694-700 read inside the frame. 701's `VEnv ??= GetRegionEnvironment()`
        // is the module's own two slots, in the pin's order.
        let chosen = match facts.parcel_environment {
            Some(environment) => Some(environment),
            None => runtime
                .environment
                .lock()
                .await
                .get_region_environment()
                .cloned(),
        };
        let Some(environment) = chosen else {
            // `GetRegionEnvironment` 1007-1010 answers null before the store
            // resolves `m_DefaultEnv`, and 703's `VEnv.ToCapWLBytes` on a null
            // throws out of the handler for `SimpleStreamHandler.Handle` 98-101
            // to turn into a 500 with no body.
            return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
        };
        // 703: `ToCapWLBytes(UUID.Zero, regionID)`.
        match environment.to_cap_wl_bytes(Uuid::nil(), region_id) {
            Ok(tree) => status(StatusCode::OK, to_xml(&tree)),
            Err(error) => {
                // The pin's `ToWLOSD` leaves a C# null in slot 3 when a water
                // track names a frame the dictionary does not hold: the `if`/
                // `else` at `ViewerDaycycle.cs` 129-136 falls out of the lookup
                // at 132-133 without an assignment, and `ViewerEnvironment.cs`
                // 125 seeds all four slots with null. The port refuses that tree
                // instead of answering it, and what the pin's writer answers on a
                // null is not read here.
                // The 704-714 `envBytes is null` arm is not reachable from either
                // serializer, which answer bytes or throw and never null, so
                // Ferroan has no body to build for it.
                tracing::warn!(
                    error = %error,
                    "the environment cap could not serialize a water track"
                );
                status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
            }
        }
    }

    /// `GetExtEnvironmentSettings` 449-506: a named parcel's environment, or
    /// the region's when the query names no parcel.
    async fn get_ext(
        &self,
        frame: &Arc<TerrainFrame>,
        runtime: &Runtime,
        exchange: &CapExchange,
    ) -> CapAnswer {
        let parcel = parcelid(exchange);
        let region_id = runtime.environment.lock().await.region_id();
        // 471 answers the region arm before 475's estate gate, so a `-1` query
        // reads no cell and no flag; the frame's read is told which arm to take
        // rather than asked to work it out.
        let key = if parcel == REGION_PARCEL {
            EnvironmentCapsParcel::Region
        } else {
            EnvironmentCapsParcel::Id(parcel)
        };
        let facts = match read_facts(frame, exchange.agent_id, key).await {
            Ok(facts) => facts,
            Err(answer) => return answer,
        };
        if facts.absent {
            // 460-466, and the same missing `Retry-After` as 686.
            return status(StatusCode::SERVICE_UNAVAILABLE, Vec::new());
        }
        if parcel == REGION_PARCEL {
            // 472: `GetRegionEnvironment()`. A null here reaches 490's
            // `VEnv.ToCapBytes` and throws, as 703 does above.
            let Some(environment) = runtime
                .environment
                .lock()
                .await
                .get_region_environment()
                .cloned()
            else {
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            };
            // 490: `ToCapBytes(regionID, parcelid)`, and the `parcelid` the
            // query gave is `-1` on this arm, so both `parcel_id` keys the body
            // carries are `-1` (481, 484).
            return status(
                StatusCode::OK,
                to_xml(&environment.to_cap_bytes(region_id, parcel)),
            );
        }
        // 475-480 read inside the frame: the gate at 475 and the lookup at 477.
        let Some(environment) = facts.parcel_environment else {
            // 481-487: no cell answers `DefaultToOSD(regionID, parcelid)` and
            // returns, before 490 runs. `parcelid` is never `-1` here — the arm
            // above took it — so both `parcel_id` keys are the real local id.
            return status(
                StatusCode::OK,
                to_xml(&ViewerEnvironment::default_to_osd(region_id, parcel)),
            );
        };
        status(
            StatusCode::OK,
            to_xml(&environment.to_cap_bytes(region_id, parcel)),
        )
    }

    /// `DeleteExtEnvironmentSettings` 412-447: clear the region's environment,
    /// or one parcel's.
    async fn delete(
        &self,
        frame: &Arc<TerrainFrame>,
        runtime: &Runtime,
        exchange: &CapExchange,
    ) -> CapAnswer {
        let parcel = parcelid(exchange);
        let region_id = runtime.environment.lock().await.region_id();
        if parcel == REGION_PARCEL {
            // 424-428: `StoreOnRegion(null)` and then `WindlightRefresh(0)`
            // with the pin's default `forRegion`. The store is the module's own
            // 222-248, which carries no `Enabled` guard — unlike
            // `ResetEnvironmentSettings` 250-257, whose guard 252-253 this is not,
            // and the reason `light_share_push::reset_environment` is not reused here.
            if let Err(error) = light_share_push::delete_region_environment(
                frame,
                &runtime.caps,
                &runtime.environment,
                self.store.as_ref(),
            )
            .await
            {
                return internal(error, "the region environment could not be stored");
            }
        } else {
            // 429-437. The frame clears the cell, writes the row and walks the
            // viewers standing on the parcel: `LandObject.StoreEnvironment`
            // 2152-2168's null assignment, its `-1` version, `UpdateLandObject`
            // at 2165 and `SendLandUpdateToAvatarsOverMe` at 2166. A parcel the
            // land channel does not hold leaves both null and nothing runs, and
            // the body below still answers (439 is outside the `if`).
            let outcome = match frame.environment_caps_delete(parcel) {
                Ok(pending) => match pending.wait().await {
                    Ok(outcome) => outcome,
                    Err(error) => {
                        return internal(error, "the parcel environment could not be cleared");
                    }
                },
                Err(error) => {
                    return internal(error, "the parcel environment could not be cleared");
                }
            };
            if outcome.found {
                // 435: `WindlightRefresh(0, false)` — the parcel arm's walk is
                // not for the region.
                if let Err(answer) = refresh(frame, runtime, false).await {
                    return answer;
                }
            }
        }
        // 439-446: the success body, on every path this handler has.
        status(StatusCode::OK, success_body(region_id))
    }
}

/// One frame read end to end, and the 500 a frame this region has stopped
/// answers. The pin reads `m_scene` directly on its own thread and has no state
/// in which the read fails, so what a caller here meets is a region that is not
/// serving.
async fn read_facts(
    frame: &Arc<TerrainFrame>,
    agent: Uuid,
    parcel: EnvironmentCapsParcel,
) -> Result<EnvironmentCapsRead, CapAnswer> {
    let pending = match frame.environment_caps_read(agent, parcel) {
        Ok(pending) => pending,
        Err(error) => return Err(internal(error, "the frame would not take the read")),
    };
    match pending.wait().await {
        Ok(facts) => Ok(facts),
        Err(error) => Err(internal(error, "the frame could not read the presence")),
    }
}

/// The parcel arm's refresh (435), and its 500.
async fn refresh(
    frame: &Arc<TerrainFrame>,
    runtime: &Runtime,
    for_region: bool,
) -> Result<(), CapAnswer> {
    light_share_push::windlight_refresh(frame, &runtime.caps, &runtime.environment, 0, for_region)
        .await
        .map(|_| ())
        .map_err(|error| internal(error, "the light-share walk could not run"))
}

/// A fault the pin answers by throwing, with the line the pin's own handler
/// logs it on.
fn internal(error: impl std::fmt::Display, what: &'static str) -> CapAnswer {
    tracing::warn!(error = %error, "{what}");
    status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
}

/// 451-458 and 414-422: the query's `parcelid`, and the `-1` an absent or empty
/// one leaves.
fn parcelid(exchange: &CapExchange) -> i32 {
    if exchange.query.is_empty() {
        return REGION_PARCEL;
    }
    let Ok(query) = ferroan_http::parse_query_string(&exchange.query) else {
        // The pin's `Query` dictionary is built by its own HTTP layer and never
        // fails, so this is Ferroan's bound on the query text rather than a
        // state the pin has. The key is then unread, and an unread key reads as
        // the absent one at 455.
        tracing::warn!("the environment cap's query would not parse");
        return REGION_PARCEL;
    };
    // 455: `Query.ContainsKey("parcelid")`. The pin's `Query` is a
    // `Hashtable` (`IOSHttpRequest.cs` 49), so a key it does not hold reads as
    // absent and `parcelid` keeps the initialiser's `-1`. `ferroan_http`'s
    // parser collects a `name[]` term into a `Field::List` under the bare name,
    // which the pin would hold under the key `parcelid[]` and therefore not
    // find; only a plain `Field::Str` is read here, so `?parcelid[]=7` takes
    // the region arm as it does at the pin. A repeated plain key is the other
    // half of the same shape: `ferroan_http` keeps the first value and the
    // pin's `Hashtable` holds one, so both name one parcel.
    let Some(ferroan_http::Field::Str(text)) = query.get("parcelid") else {
        return REGION_PARCEL;
    };
    // 457: `Int32.TryParse(..., out parcelid)`. The `out` is written on failure,
    // so text that is not a signed 32-bit integer leaves `0` and not the `-1`
    // the initialiser at 451 set: a garbage `parcelid` names local parcel `0`
    // and the handler stays in the parcel arm. The parse is
    // `ferroan_services::parse_i32`'s and not `str::trim()`'s, because the two
    // trim different sets. The pin's parser takes U+0009-U+000D and U+0020 at the
    // front and NULs and then that same set at the back, and refuses every other
    // whitespace character, so `?parcelid=<U+00A0>7` reads as the `0` the `out` is
    // written with here exactly as it does at the pin, where a Rust `trim()` would
    // have read parcel 7 and sent the get and the delete to different parcels.
    // `experience_caps.rs` takes the same helper for the same reason, and the set
    // is the one `fixtures/friends/dotnet-parse.json` records under
    // `integer_cases`, probed from the pin's own parser.
    parse_i32(text).unwrap_or(0)
}

/// `DeleteExtEnvironmentSettings` 439-446: the success body, built with
/// `LLSDxmlEncode2` and not the OSD parser.
///
/// `messageID` is `UUID.Zero` at 441 and so a self-closing `<uuid />`
/// (`LLSDxmlEncode.AddElem(string, UUID)` 662-663), `regionID` the module's own
/// field, and `success` the literal `true` at 443, which
/// `AddElem(string, bool)` 434-444 writes as `<boolean>1</boolean>`. The form
/// and the wrapper `EndToBytes` closes are the ones
/// `tools/environment-caps-oracle` recorded from the pinned assemblies; the
/// zero-id branch is the one `tools/parcel-id-oracle` recorded for the same
/// encoder.
fn success_body(region: Uuid) -> Vec<u8> {
    let mut out = String::with_capacity(128);
    out.push_str("<llsd><map><key>messageID</key><uuid /><key>regionID</key>");
    push_uuid(&mut out, region);
    out.push_str("<key>success</key><boolean>1</boolean></map></llsd>");
    out.into_bytes()
}

/// `LLSDxmlEncode.AddElem(string, UUID)` 662-663: the zero id is a
/// self-closing element, and any other is escaped text. A region uuid is
/// hyphens and hex, which carries nothing `EscapeToXML` escapes, so the escape
/// is the pin's and not reproduced here.
fn push_uuid(out: &mut String, value: Uuid) {
    if value.is_nil() {
        out.push_str("<uuid />");
    } else {
        out.push_str("<uuid>");
        out.push_str(&value.to_string());
        out.push_str("</uuid>");
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_db::{Backend, Pool};
    use ferroan_scene::{
        AvatarLook, AvatarPacket, DeleteRights, EnvironmentModule, ObjectStoreKind, Presence,
        ViewerLink, load_region_environment,
        parcels::{ParcelMap, test_parcel_cover},
        store_region_environment,
        terse::ViewerFeed,
    };

    /// The rig's region id, so every body compared below names the uuid the pin
    /// was given.
    const REGION: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
    const REGION_TEXT: &str = "11111111-1111-1111-1111-111111111111";
    const VIEWER: Uuid = Uuid::from_u128(0x569f_0000_0000_4000_8000_0000_0000_0001);
    /// A viewer the frame has no presence for.
    const STRANGER: Uuid = Uuid::from_u128(0x569f_0000_0000_4000_8000_0000_0000_0002);

    const CASES: &str = include_str!("../../../fixtures/environment-caps/cases.txt");
    const MODULE_CASES: &str = include_str!("../../../fixtures/environment-module/module.json");

    /// The recorded line of `kind` whose `key=value` pairs all match. `kind`
    /// carries its trailing space, because `cap` is a prefix of `capcache`.
    fn record(kind: &str, pairs: &[(&str, &str)]) -> String {
        for line in CASES.lines() {
            if !line.starts_with(kind) {
                continue;
            }
            let head = line.split(" bytes=").next().unwrap_or(line);
            let matched = pairs
                .iter()
                .all(|(key, value)| head.contains(&format!("{key}={value}")));
            if matched {
                return line.to_owned();
            }
        }
        panic!("the fixture carries no {kind}record matching {pairs:?}");
    }

    /// The body a [`record`] returned and the length the rig recorded beside
    /// it, both compared: the length is what makes a body carrying a newline
    /// visible here rather than in a diff.
    fn body(line: &str) -> (Vec<u8>, usize) {
        let (_, bytes) = line
            .split_once(" bytes=")
            .unwrap_or_else(|| panic!("the record {line} carries no body"));
        let head = line.split(" bytes=").next().unwrap_or(line);
        let prefix = "len=";
        let length = head
            .split(' ')
            .find_map(|field| field.strip_prefix(prefix))
            .and_then(|text| text.parse().ok())
            .unwrap_or_else(|| panic!("the record {line} carries no length"));
        (bytes.as_bytes().to_vec(), length)
    }

    /// The cell the rig recorded under `name`, the text the parcel's
    /// `environment` column holds. The rig records no length beside a
    /// cell, because a cell is the input and not a reply, so this reads
    /// the body and not [`body`].
    fn cell(name: &str) -> String {
        let line = record("cell ", &[("name", name)]);
        let (_, text) = line
            .split_once(" bytes=")
            .unwrap_or_else(|| panic!("the cell record for {name} carries no body"));
        text.to_owned()
    }

    /// The light-share block the pin recorded for the environment the rig's
    /// `cell single` holds. The module fixture's cell-row case stores that
    /// cell's own text under the same region id, so the two fixtures' records
    /// describe one environment, and the block is a capture of its bytes and
    /// not a restatement of the port's conversion.
    fn recorded_light_share_block() -> Vec<u8> {
        let fixture: serde_json::Value =
            serde_json::from_str(MODULE_CASES).expect("the module fixture parses");
        let case = fixture["cases"]
            .as_array()
            .expect("the fixture holds cases")
            .iter()
            .find(|case| case["spec"]["name"].as_str() == Some("lightshare-cell-row"))
            .unwrap_or_else(|| panic!("the fixture holds the cell-row case"));
        let entry = case["observed"]["light_share"]
            .as_array()
            .expect("the case observed the light-share surface")
            .iter()
            .find(|entry| entry["kind"].as_str() == Some("block"))
            .expect("the case recorded the block");
        let hex = entry["block"][0]
            .as_str()
            .expect("the block is recorded as hex");
        (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("the record is hex"))
            .collect()
    }

    /// One region's one parcel, carrying `text` at version 3, over a 256 m
    /// region.
    fn cover(text: &str) -> ParcelMap {
        let mut map = test_parcel_cover(REGION, 0);
        let mut parcel = map.parcels()[0].clone();
        parcel.environment = Some(text.to_owned());
        parcel.environment_version = 3;
        map = map
            .replaced(parcel.local_id, parcel)
            .expect("the parcel `test_parcel_cover` seeded");
        map.update_geometry(None);
        map
    }

    fn exchange(name: &str, method: &str, query: &str, agent: Uuid) -> CapExchange {
        CapExchange {
            name: name.to_owned(),
            path: "/fixture".to_owned(),
            method: method.to_owned(),
            query: query.to_owned(),
            range: None,
            body: Vec::new(),
            agent_id: agent,
            peer: None,
        }
    }

    /// An enabled module over the rig's region, as the region's loader leaves
    /// it after `Initialise` 76-92. It holds no environment: a fresh module's
    /// two slots are null until the default asset or the stored row fills them,
    /// and neither is reachable without an asset service and a pool.
    fn module() -> EnvironmentModule {
        let mut module = EnvironmentModule::new(REGION, "Q569f seam".to_owned());
        module.initialise(Some("localhost"));
        assert!(module.enabled(), "the cap gate enables on localhost");
        module
    }

    fn registry(agent: Uuid) -> CapsRegistry {
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        caps.register_agent(&format!("/CAPS/{}/0000/", agent.as_simple()), agent)
            .unwrap();
        caps
    }

    /// A frame over `map` with the estate flag the two gets' parcel reads are
    /// gated on (475, 694). The flag is false in a fresh `EstateInfo`, so a
    /// test that expects a cell to be read has to ask for it.
    async fn frame_with(map: Option<ParcelMap>, allow_override: bool) -> Arc<TerrainFrame> {
        let frame = Arc::new(
            TerrainFrame::start_region(None, map)
                .expect("a region with no heightmap still starts a frame"),
        );
        let mut model = frame.region_info_state().unwrap().wait().await.unwrap().0;
        model.estate.allow_environment_override = allow_override;
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// Seat one viewer the way the login flow leaves it: a feed attached with
    /// an open circuit and a root presence at the region's middle, over the one
    /// parcel a cover seeds. The hold is returned because the circuit closes
    /// with it.
    async fn seated(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            rights: DeleteRights::default(),
            viewer_god: false,
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                first_name: "Seam".to_string(),
                last_name: "Test".to_string(),
                title: String::new(),
                visual_params: Vec::new(),
                texture: Vec::new(),
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        let pose = Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .arrive(agent, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        feed
    }

    /// A cap wired the way `serve` leaves it: the region's frame, no object
    /// store, and the module and registry `bind` installs after `stage_workers`.
    fn bound(frame: Arc<TerrainFrame>) -> Arc<EnvironmentCaps> {
        let caps = Arc::new(EnvironmentCaps::new(Some(frame), None));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(module())),
        );
        caps
    }

    /// Assert one answer against one recorded body and the length beside it.
    fn assert_body(answer: &CapAnswer, kind: &str, pairs: &[(&str, &str)], what: &str) {
        assert_eq!(answer.status, StatusCode::OK, "{what}");
        let (want, length) = body(&record(kind, pairs));
        assert_eq!(answer.body, want, "{what}: the body differs");
        assert_eq!(length, want.len(), "{what}: the recorded length");
        assert_eq!(
            answer.content_type, DEFAULT_MIME,
            "{what}: the layer's own default type"
        );
    }

    /// The `GenericMessage` packets a feed holds, in queue order.
    fn generic_messages(feed: &ViewerFeed) -> Vec<ferroan_protocol::msgs::GenericMessage> {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::GenericMessage(message) => Some(*message),
                _ => None,
            })
            .collect()
    }

    /// A store holding the region's environment row: a copy of the region's own
    /// seed store, the fixture `light_share_push`'s completion tests open, with
    /// a row `store_on_region` wrote for the rig's region and the module that
    /// stored it. The stored environment is the rig's `cell single`, whose text
    /// the module fixture's cell-row case stores under the same region id, so
    /// the block the delete tests compare is the pin's record of this very
    /// environment; the version `store_on_region` stamps over the document's is
    /// not in the block. The temp dir removes itself with the test.
    async fn seeded_store() -> (ferroan_testkit::TempDir, ObjectStore, EnvironmentModule) {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-environment-caps");
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join("regionstore/objects.db");
        std::fs::copy(source, dir.path().join("store.db"))
            .unwrap_or_else(|error| panic!("the seed store copied: {error}"));
        let connection = format!(
            "Data Source={};Version=3",
            dir.path().join("store.db").display()
        );
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        let mut environment =
            ViewerEnvironment::from_osd_string(&cell("single")).expect("the fixture's cell parses");
        let mut module = module();
        module.store_on_region(&pool, Some(&mut environment)).await;
        assert!(
            !load_region_environment(&pool, REGION)
                .await
                .expect("the seeded store reads")
                .is_empty(),
            "the seed wrote the region's row"
        );
        pool.close().await;
        (dir, store, module)
    }

    /// A module whose region slot holds the rig's `cell single`, loaded the way
    /// the region's loader leaves it: the temp store's row is the cell's own
    /// text and `region_loaded` parses it, so the slot's environment carries
    /// the cell's `env_version` and the two gets below answer the bodies the
    /// pin recorded for that text. A `store_on_region` seed would stamp the
    /// module's counter over the document's version and differ in that one
    /// field. The temp dir removes itself with the test.
    async fn loaded_cell_module() -> (ferroan_testkit::TempDir, EnvironmentModule) {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-environment-caps");
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join("regionstore/objects.db");
        std::fs::copy(source, dir.path().join("store.db"))
            .unwrap_or_else(|error| panic!("the seed store copied: {error}"));
        let connection = format!(
            "Data Source={};Version=3",
            dir.path().join("store.db").display()
        );
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        store_region_environment(&pool, REGION, &cell("single"))
            .await
            .unwrap();
        let mut module = module();
        module
            .region_loaded(Some(&pool), |_uuid| std::future::ready(None))
            .await
            .unwrap();
        pool.close().await;
        (dir, module)
    }

    /// **The decision D-Q569f records, as a measurement.** The two write verbs
    /// answer the pin's own unrouted-method 405 — `processEnv` 382-386 and
    /// `processExtEnv` 404-408 — with no body and the layer's default content
    /// type, and they store nothing: the cell on the parcel the query named is
    /// still there afterwards and the module still holds no region row. A
    /// half-written environment is the one outcome the row forbids, and the
    /// 405 is what leaves none.
    ///
    /// The pin would answer its setters here, so this is a divergence and not a
    /// claim about the pin; `docs/found/Q569f.md` carries it with the bounds the
    /// writes will owe.
    #[tokio::test]
    async fn the_write_verbs_answer_the_pins_unrouted_method() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let caps = bound(Arc::clone(&frame));
        for (name, method) in [
            (ENVIRONMENT_SETTINGS_CAP, "POST"),
            (EXT_ENVIRONMENT_CAP, "PUT"),
            (EXT_ENVIRONMENT_CAP, "POST"),
            (EXT_ENVIRONMENT_CAP, "OPTIONS"),
        ] {
            let answer = caps
                .handle(exchange(name, method, "parcelid=1", VIEWER))
                .await;
            assert!(answer.handled, "{name} {method} is this cap's, not a miss");
            assert_eq!(
                answer.status,
                StatusCode::METHOD_NOT_ALLOWED,
                "{name} {method}: 382-386 and 404-408"
            );
            assert!(answer.body.is_empty(), "{name} {method}: no body");
            assert_eq!(answer.content_type, DEFAULT_MIME, "{name} {method}");
        }

        // 424-428 and 222-248 ran nothing: the region's row is still empty and
        // the parcel still holds the cell the request named. The cell is read
        // through the frame thread and compared byte for byte, because
        // `TerrainFrame::parcels()` answers the **load-time** map an edit never
        // moves and would hold the seeded cell whatever the four verbs did.
        let hold = seated(&frame, VIEWER).await;
        let facts = frame
            .environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1))
            .expect("a running frame")
            .wait()
            .await
            .expect("the frame answered");
        let environment = facts
            .parcel_environment
            .expect("the cell the four verbs left behind");
        let (recorded, length) = body(&record(
            "cap ",
            &[("cell", "single"), ("region", REGION_TEXT), ("parcel", "1")],
        ));
        assert_eq!(
            to_xml(&environment.to_cap_bytes(REGION, 1)),
            recorded,
            "the writes stored nothing on the parcel"
        );
        assert_eq!(length, recorded.len(), "the recorded length is the body's");
        drop(hold);
        let runtime = caps.runtime.get().expect("the cap was bound");
        assert!(
            runtime
                .environment
                .lock()
                .await
                .get_region_environment()
                .is_none(),
            "the writes stored nothing on the region"
        );
    }

    /// 352-369 registers the two names and nothing else, so a third name is not
    /// this handler's and the chain falls through to the next service rather
    /// than meeting a status of its own.
    #[tokio::test]
    async fn a_name_this_module_does_not_register_misses() {
        let frame = frame_with(None, false).await;
        let caps = bound(frame);
        for name in ["Windlight", "Environment", ""] {
            let answer = caps.handle(exchange(name, "GET", "", VIEWER)).await;
            assert!(
                !answer.handled,
                "{name:?} is not one of the two names at 356 and 364"
            );
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{name:?}");
        }
    }

    /// The cap is granted and built before the module and the registry exist —
    /// `caps_policy` answers a seed before the region is up, and `bind` runs
    /// after `stage_workers` — so every verb in that window answers the 501
    /// `estate_change_info.rs` gives the same gap, with no body.
    #[tokio::test]
    async fn an_unwired_region_answers_501_on_every_verb() {
        let frame = frame_with(None, false).await;
        let unbound = Arc::new(EnvironmentCaps::new(Some(frame), None));
        let bare = Arc::new(EnvironmentCaps::new(None, None));
        for caps in [bare, unbound] {
            for (name, method) in [
                (ENVIRONMENT_SETTINGS_CAP, "GET"),
                (ENVIRONMENT_SETTINGS_CAP, "POST"),
                (EXT_ENVIRONMENT_CAP, "GET"),
                (EXT_ENVIRONMENT_CAP, "PUT"),
                (EXT_ENVIRONMENT_CAP, "DELETE"),
            ] {
                let answer = caps
                    .handle(exchange(name, method, "parcelid=1", VIEWER))
                    .await;
                assert_eq!(
                    answer.status,
                    StatusCode::NOT_IMPLEMENTED,
                    "{name} {method} before `bind`"
                );
                assert!(answer.body.is_empty(), "{name} {method}");
            }
        }
    }

    /// 460-466 and 682-688: the presence test runs before the estate gate and
    /// before the lookup, and both gets answer it with a 503. `Retry-After: 5`
    /// (686) has no counterpart — `CapAnswer` carries no header field — so the
    /// status is the whole of what a viewer here receives, and
    /// `docs/found/Q569f.md` records the omission.
    #[tokio::test]
    async fn an_absent_viewer_answers_503_on_both_gets() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let caps = bound(frame);
        for (name, query) in [
            (ENVIRONMENT_SETTINGS_CAP, ""),
            (EXT_ENVIRONMENT_CAP, "parcelid=1"),
        ] {
            let answer = caps.handle(exchange(name, "GET", query, STRANGER)).await;
            assert_eq!(
                answer.status,
                StatusCode::SERVICE_UNAVAILABLE,
                "{name} {query}"
            );
            assert!(answer.body.is_empty(), "{name} {query}");
        }
    }

    /// `GetEnvironmentSettings` 701-703 and `GetExtEnvironmentSettings`
    /// 472, 490: with neither the parcel's cell nor the module's row holding an
    /// environment, the pin calls a serializing method on a null and throws out
    /// of the handler, which `SimpleStreamHandler.Handle` 98-101 catches into a
    /// 500 with no body. A fresh module holds neither.
    #[tokio::test]
    async fn a_null_environment_answers_500_on_both_gets() {
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = bound(frame);
        for (name, query) in [(ENVIRONMENT_SETTINGS_CAP, ""), (EXT_ENVIRONMENT_CAP, "")] {
            let answer = caps.handle(exchange(name, "GET", query, VIEWER)).await;
            assert_eq!(
                answer.status,
                StatusCode::INTERNAL_SERVER_ERROR,
                "{name} {query}"
            );
            assert!(answer.body.is_empty(), "{name} {query}");
        }
        drop(hold);
    }

    /// 481-487: a parcel the land channel does not hold answers
    /// `DefaultToOSD(regionID, parcelid)` and returns, before 490 runs. The
    /// body carries the local id in both of its `parcel_id` keys, which is what
    /// separates this arm from the region arm's.
    #[tokio::test]
    async fn the_parcel_get_answers_the_default_body_for_a_parcel_with_no_cell() {
        let frame = frame_with(Some(cover(&cell("single"))), true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = bound(frame);
        for parcel in [0, 7] {
            let text = parcel.to_string();
            let answer = caps
                .handle(exchange(
                    EXT_ENVIRONMENT_CAP,
                    "GET",
                    format!("parcelid={text}").as_str(),
                    VIEWER,
                ))
                .await;
            assert_body(
                &answer,
                "default ",
                &[("region", REGION_TEXT), ("parcel", text.as_str())],
                &format!("parcel {parcel} holds no cell"),
            );
        }
        drop(hold);
    }

    /// 477-479 and 490: the parcel behind the estate flag holds a cell, and the
    /// answer is the body the pin's `ToCapBytes(regionID, parcelID)` recorded
    /// from that same cell.
    #[tokio::test]
    async fn the_parcel_get_answers_the_cells_body() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = bound(frame);
        let answer = caps
            .handle(exchange(EXT_ENVIRONMENT_CAP, "GET", "parcelid=1", VIEWER))
            .await;
        assert_body(
            &answer,
            "cap ",
            &[("cell", "single"), ("region", REGION_TEXT), ("parcel", "1")],
            "the parcel's cell",
        );
        drop(hold);
    }

    /// 696-703: the `EnvironmentSettings` get takes no query, looks the parcel
    /// up under the viewer's own position and answers `ToCapWLBytes` — the
    /// water form, not the cap form. The viewer stands at [128, 128] over the
    /// one parcel a cover seeds.
    #[tokio::test]
    async fn the_settings_get_answers_the_water_body() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = bound(frame);
        let answer = caps
            .handle(exchange(ENVIRONMENT_SETTINGS_CAP, "GET", "", VIEWER))
            .await;
        assert_body(
            &answer,
            "capwl ",
            &[("cell", "single")],
            "the viewer's own environment",
        );
        drop(hold);
    }

    /// 471-472 and 490: the query names no parcel, so the get reads the
    /// module's region slot — not any parcel's cell — and answers the body the
    /// pin's `ToCapBytes(regionID, -1)` recorded for the environment that slot
    /// holds. The slot is the rig's cell through `region_loaded`, so the
    /// environment carries the cell's `env_version` and the body is the
    /// recorded body of this very text.
    #[tokio::test]
    async fn the_region_arm_get_answers_the_modules_recorded_body() {
        let (_dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = Arc::new(EnvironmentCaps::new(Some(Arc::clone(&frame)), None));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(environment)),
        );
        let answer = caps
            .handle(exchange(EXT_ENVIRONMENT_CAP, "GET", "", VIEWER))
            .await;
        assert_body(
            &answer,
            "cap ",
            &[
                ("cell", "single"),
                ("region", REGION_TEXT),
                ("parcel", "-1"),
            ],
            "the region arm's get",
        );
        drop(hold);
    }

    /// 694-703: the viewer stands over a parcel the land channel holds with no
    /// cell, so 701's `VEnv ??= GetRegionEnvironment()` falls to the module's
    /// region slot, and 703 answers `ToCapWLBytes` of that environment with the
    /// pin's `UUID.Zero` message. The water form of the recorded cell, and the
    /// fallback's own witness: the cell path above takes 697's branch and never
    /// reaches the slot.
    #[tokio::test]
    async fn the_settings_get_falls_to_the_modules_water_body_over_a_parcel_with_no_cell() {
        let mut map = test_parcel_cover(REGION, 0);
        map.update_geometry(None);
        let frame = frame_with(Some(map), true).await;
        let (_dir, environment) = loaded_cell_module().await;
        let hold = seated(&frame, VIEWER).await;
        let caps = Arc::new(EnvironmentCaps::new(Some(Arc::clone(&frame)), None));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(environment)),
        );
        let answer = caps
            .handle(exchange(ENVIRONMENT_SETTINGS_CAP, "GET", "", VIEWER))
            .await;
        assert_body(
            &answer,
            "capwl ",
            &[
                ("cell", "single"),
                ("message", "00000000-0000-0000-0000-000000000000"),
                ("region", REGION_TEXT),
            ],
            "the settings get's fallback to the region slot",
        );
        drop(hold);
    }

    /// 424-428 and 439-446: the region arm stores the null row and walks the
    /// region, and the answer is the success body `LLSDxmlEncode2` builds. The
    /// object store is `None` here, so the row is not written and the handler
    /// says so on the log — the pin's 426 writes it, and
    /// `light_share_push::delete_region_environment`'s document records which
    /// half that leaves. The store the region has, and the store whose pool
    /// will not open, are the two tests below.
    #[tokio::test]
    async fn the_region_delete_answers_the_success_body() {
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = bound(frame);
        let answer = caps
            .handle(exchange(EXT_ENVIRONMENT_CAP, "DELETE", "", VIEWER))
            .await;
        assert_body(
            &answer,
            "delete ",
            &[("region", REGION_TEXT)],
            "the region's delete",
        );
        drop(hold);
    }

    /// 424-428 with the store the region has: the delete removes the row
    /// (226-231's null branch), the module stops answering it from
    /// `get_region_environment` (1007-1010 reads the nulled slot, and a fresh
    /// module's default is null too), and 427's walk reaches the seated viewer
    /// as the reset — `MakeLightShareData` (857-860) reads the region
    /// environment directly, so the null store's walk is `WindlightReset` and
    /// not the environment's block. The row is read back through a second pool
    /// on the same file, because the handler closed its own.
    #[tokio::test]
    async fn the_region_delete_with_a_store_removes_the_row_and_walks_a_reset() {
        let (_dir, store, environment) = seeded_store().await;
        let connection = store.connection.clone();
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = Arc::new(EnvironmentCaps::new(Some(Arc::clone(&frame)), Some(store)));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(environment)),
        );
        let answer = caps
            .handle(exchange(EXT_ENVIRONMENT_CAP, "DELETE", "", VIEWER))
            .await;
        assert_body(
            &answer,
            "delete ",
            &[("region", REGION_TEXT)],
            "the region's delete with a store",
        );
        let runtime = caps.runtime.get().expect("the cap was bound");
        assert!(
            runtime
                .environment
                .lock()
                .await
                .get_region_environment()
                .is_none(),
            "229-230 nulled the environment the module answers"
        );
        let messages = generic_messages(&hold);
        assert_eq!(messages.len(), 1, "427's walk reached the seated viewer");
        assert_eq!(messages[0].method_data.method, b"WindlightReset\0".to_vec());
        assert!(
            messages[0].param_list.is_empty(),
            "the reset carries no block"
        );
        drop(hold);
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        assert_eq!(
            load_region_environment(&pool, REGION)
                .await
                .expect("the store reads"),
            "",
            "226-228 removed the row"
        );
        pool.close().await;
    }

    /// The same handler's failure arm, which `bound`'s `None` store cannot
    /// reach: a store IS configured and its pool will not open — a directory
    /// under the temp dir that is never created, the condition
    /// `light_share_push`'s worker test builds, and `ferroan_db::Pool::open`
    /// runs with `create_if_missing(false)`, so nothing is written behind the
    /// test's back. 426's store cannot run, so the row stays, the module keeps
    /// answering it, and 427's walk runs regardless and answers the
    /// environment rather than the reset. The block it sends is compared
    /// against the bytes the pin recorded for this environment — the module
    /// fixture's cell-row case — and not against a conversion this test
    /// recomputes from the code under test, which a stale, wrong or empty
    /// block would pass. The answer is still the success body: 439-446 sits
    /// outside the `if` at 424, and the pin's delete answers 200 whatever its
    /// store did.
    #[tokio::test]
    async fn the_region_delete_with_a_store_that_will_not_open_keeps_the_row_and_walks_it() {
        let (dir, good, environment) = seeded_store().await;
        let broken = ObjectStore {
            connection: format!(
                "Data Source={};Version=3",
                dir.path().join("no-such-dir").join("store.db").display()
            ),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = Arc::new(EnvironmentCaps::new(Some(Arc::clone(&frame)), Some(broken)));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(environment)),
        );
        let answer = caps
            .handle(exchange(EXT_ENVIRONMENT_CAP, "DELETE", "", VIEWER))
            .await;
        assert_body(
            &answer,
            "delete ",
            &[("region", REGION_TEXT)],
            "the region's delete with a store that will not open",
        );
        let runtime = caps.runtime.get().expect("the cap was bound");
        assert!(
            runtime
                .environment
                .lock()
                .await
                .get_region_environment()
                .is_some(),
            "the store that ran nothing left the environment answering"
        );
        let messages = generic_messages(&hold);
        assert_eq!(messages.len(), 1, "427's walk ran whatever the store did");
        assert_eq!(messages[0].method_data.method, b"Windlight\0".to_vec());
        assert_eq!(
            messages[0].param_list.len(),
            1,
            "the walk carries the environment's block"
        );
        let sent = &messages[0].param_list[0].parameter;
        assert_eq!(
            sent.len(),
            ferroan_scene::light_share::LIGHT_SHARE_BLOCK_LEN,
            "the pin's block length"
        );
        assert_eq!(
            sent,
            &recorded_light_share_block(),
            "the walk sent the block the pin recorded for this environment"
        );
        // The pin's maxAltitude offset, and the value the recording's own tail
        // carries: a field-level witness beside the byte comparison above.
        assert_eq!(sent[244..246], 1605u16.to_le_bytes());
        drop(hold);
        let pool = Pool::open(Backend::Sqlite, &good.connection, &["RegionStore"])
            .await
            .unwrap();
        assert!(
            !load_region_environment(&pool, REGION)
                .await
                .expect("the store reads")
                .is_empty(),
            "the store that could not open left the row"
        );
        pool.close().await;
    }

    /// 412-447 checks no right and no presence: `agentID` is a parameter the
    /// body never reads, and the only test inside is 432's `land is not null`.
    /// So the delete answers 200 and its success body to a viewer the frame has
    /// no presence for, and still clears the parcel the query names. The two
    /// setters are the handlers that decide a right (554, 571 and 729) and they are not
    /// this row's; `docs/found/Q569f.md` records what the delete's absence of
    /// one means.
    #[tokio::test]
    async fn the_parcel_delete_answers_200_without_a_presence_and_clears() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let caps = bound(Arc::clone(&frame));
        let answer = caps
            .handle(exchange(
                EXT_ENVIRONMENT_CAP,
                "DELETE",
                "parcelid=1",
                STRANGER,
            ))
            .await;
        assert_body(
            &answer,
            "delete ",
            &[("region", REGION_TEXT)],
            "the parcel's delete",
        );
        // The clear is read back the way a viewer reads it and not through
        // `TerrainFrame::parcels()`, which answers the **load-time** map a
        // parcel edit never moves and so would hold the seeded cell whatever
        // the delete did. The version, the stored row and the walk are
        // `ferroan-scene`'s `frame/tests/environment_caps.rs`, which drives the
        // scene directly.
        let hold = seated(&frame, VIEWER).await;
        let facts = frame
            .environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1))
            .expect("a running frame")
            .wait()
            .await
            .expect("the frame answered");
        assert!(
            facts.parcel_environment.is_none(),
            "434's `StoreEnvironment(null)` ran even for a viewer with no presence"
        );
        drop(hold);
    }

    /// 429-437 with the viewer the walk can reach: the local id the query names
    /// is held, so 434's `StoreEnvironment(null)` runs and 435's
    /// `WindlightRefresh(0, false)` follows it. The walk's block is the
    /// module's stored environment and not the parcel's cell —
    /// `MakeLightShareData` (857-860) reads `m_scene.RegionEnvironment` and
    /// builds null from it — so the seed is the module's row, and the expected
    /// bytes are the pin's record of this very environment, the same capture
    /// the region arm's walk is compared against. The viewer is seated before
    /// the delete because the walk runs inside it: a viewer seated after it
    /// sees nothing, and the gate at 431-432 stays unobserved.
    #[tokio::test]
    async fn the_parcel_delete_walks_a_viewer_seated_before_it() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let (_dir, _store, environment) = seeded_store().await;
        let hold = seated(&frame, VIEWER).await;
        let caps = Arc::new(EnvironmentCaps::new(Some(Arc::clone(&frame)), None));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(environment)),
        );
        let answer = caps
            .handle(exchange(
                EXT_ENVIRONMENT_CAP,
                "DELETE",
                "parcelid=1",
                VIEWER,
            ))
            .await;
        assert_body(
            &answer,
            "delete ",
            &[("region", REGION_TEXT)],
            "the held parcel's delete",
        );
        let messages = generic_messages(&hold);
        assert_eq!(messages.len(), 1, "435's walk reached the seated viewer");
        assert_eq!(messages[0].method_data.method, b"Windlight\0".to_vec());
        assert_eq!(
            messages[0].param_list.len(),
            1,
            "the walk carries the module's environment"
        );
        let sent = &messages[0].param_list[0].parameter;
        assert_eq!(
            sent.len(),
            ferroan_scene::light_share::LIGHT_SHARE_BLOCK_LEN,
            "the pin's block length"
        );
        assert_eq!(
            sent,
            &recorded_light_share_block(),
            "the walk sent the block the pin recorded for the module's environment"
        );
        // The pin's maxAltitude offset, and the value the recording's own tail
        // carries: a field-level witness beside the byte comparison above.
        assert_eq!(sent[244..246], 1605u16.to_le_bytes());
        drop(hold);
    }

    /// 431-432's false side and 435's gate with it: the local id the query
    /// names is one the land channel does not hold, so neither 434 nor 435
    /// runs and the success body still answers — 439-446 sits outside the
    /// `if`. The viewer is seated before the delete over the module's stored
    /// environment, so the empty feed is the gate's witness and not the
    /// walk's: a refresh that ran for a parcel nobody holds would carry the
    /// recorded block to this viewer.
    #[tokio::test]
    async fn a_parcel_the_land_channel_does_not_hold_deletes_without_a_walk() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let (_dir, _store, environment) = seeded_store().await;
        let hold = seated(&frame, VIEWER).await;
        let caps = Arc::new(EnvironmentCaps::new(Some(Arc::clone(&frame)), None));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(environment)),
        );
        let answer = caps
            .handle(exchange(
                EXT_ENVIRONMENT_CAP,
                "DELETE",
                "parcelid=2",
                VIEWER,
            ))
            .await;
        assert_body(
            &answer,
            "delete ",
            &[("region", REGION_TEXT)],
            "the unheld parcel's delete",
        );
        let messages = generic_messages(&hold);
        assert!(
            messages.is_empty(),
            "431-432's gate kept 435's walk from running, and the feed holds {} messages",
            messages.len()
        );
        drop(hold);
    }

    /// 451-458 and 414-422, the query read both arms share. The pin's `Query` is a
    /// `Hashtable` (`IOSHttpRequest.cs` 49) and `Int32.TryParse`'s `out` is
    /// written on failure, so the four shapes below each answer a different
    /// parcel id and none of them panics.
    #[test]
    fn the_query_reads_the_parcel_id_the_pins_dictionary_would_hold() {
        // One field past the parser's bound, which reports through
        // `http.fields` and leaves the key unread — the pin's own dictionary is
        // built by its HTTP layer and never fails, so this is Ferroan's bound
        // and not a state the pin has.
        let mut over = String::new();
        for index in 0..=ferroan_http::MAX_FIELDS {
            if index > 0 {
                over.push('&');
            }
            over.push_str(&format!("k{index}=1"));
        }
        assert!(
            ferroan_http::parse_query_string(&over).is_err(),
            "one field past the bound is the parser's refusal, not a query"
        );
        for (query, want) in [
            ("", REGION_PARCEL),
            ("other=7", REGION_PARCEL),
            ("parcelid[]=7", REGION_PARCEL),
            ("parcelid=", 0),
            ("parcelid=abc", 0),
            ("parcelid=99999999999", 0),
            (over.as_str(), REGION_PARCEL),
            ("parcelid=7", 7),
            ("parcelid=007", 7),
            ("parcelid=+7", 7),
            ("parcelid= 7 ", 7),
            // The three whitespace characters the pin's parser refuses and Rust's
            // `trim()` strips: each reads as the `0` the `TryParse` `out` is
            // written with, so the parcel arm takes local parcel 0 and not the
            // parcel the digits name.
            ("parcelid=\u{a0}7", 0),
            ("parcelid=7\u{a0}", 0),
            ("parcelid=\u{3000}7", 0),
            ("parcelid=\u{85}7", 0),
            ("parcelid=-1", REGION_PARCEL),
            ("parcelid=7&parcelid=8", 7),
        ] {
            let got = parcelid(&exchange(EXT_ENVIRONMENT_CAP, "GET", query, VIEWER));
            assert_eq!(got, want, "the query {query:?}");
        }
    }

    /// 414 and 451's initialiser, and the arm each id takes: `-1` is the region
    /// arm at 424 and 471 and every other id is the parcel arm at 429 and 473.
    /// The garbage value above lands on `0`, which is the parcel arm and not
    /// the region one, and that is the difference the initialiser's `-1` and
    /// `TryParse`'s `out` make together.
    #[test]
    fn the_region_arm_is_taken_only_by_minus_one() {
        for (query, region) in [
            ("", true),
            ("parcelid=-1", true),
            ("other=7", true),
            ("parcelid=0", false),
            ("parcelid=abc", false),
            ("parcelid=1", false),
        ] {
            let got = parcelid(&exchange(EXT_ENVIRONMENT_CAP, "GET", query, VIEWER));
            assert_eq!(
                got == REGION_PARCEL,
                region,
                "the query {query:?} takes the region arm"
            );
        }
    }

    /// `Initialise` 76-92 gates the whole module on `[ClientStack.LindenCaps]`'s
    /// `Cap_EnvironmentSettings` reading exactly `localhost`, and
    /// `caps_policy::cap_grants` is where that gate becomes the seed the viewer's
    /// cap list carries. This is the wiring test for the `grant` call and the only
    /// one: every other test here builds its own `CapExchange` and calls `handle`,
    /// so a grant that admitted `LOCALHOST`, that read a prefix, or that granted
    /// one of the two names and not the other would pass all of them. The row
    /// closes on the two cap URLs resolving for a viewer that asked for either
    /// name, and this is the leg that resolves them.
    #[test]
    fn the_two_names_are_granted_only_by_the_exactly_localhost_word() {
        for (text, granted) in [
            (
                "[Startup]\n[ClientStack.LindenCaps]\nCap_EnvironmentSettings=localhost\n",
                true,
            ),
            ("[Startup]\n", false),
            ("[Startup]\n[ClientStack.LindenCaps]\n", false),
            (
                "[Startup]\n[ClientStack.LindenCaps]\nCap_EnvironmentSettings=LOCALHOST\n",
                false,
            ),
            (
                "[Startup]\n[ClientStack.LindenCaps]\n\
                 Cap_EnvironmentSettings=localhost.localdomain\n",
                false,
            ),
            (
                "[Startup]\n[ClientStack.LindenCaps]\nCap_EnvironmentSettings=false\n",
                false,
            ),
        ] {
            let grants = crate::caps_policy::cap_grants(&Config::parse(text).unwrap()).unwrap();
            assert_eq!(
                grants.contains(ENVIRONMENT_SETTINGS_CAP),
                granted,
                "EnvironmentSettings for {text:?}"
            );
            assert_eq!(
                grants.contains(EXT_ENVIRONMENT_CAP),
                granted,
                "ExtEnvironment for {text:?}"
            );
        }
    }
}
