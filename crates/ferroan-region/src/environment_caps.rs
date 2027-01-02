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
//       `ToCapWLBytes` 703; Initialise 76-92: the gate both names sit behind;
//      SetExtEnvironmentSettings 508-674: the presence test 518-522, the query
//       read 524-547, the two arms 552-577, the map branch 583-632 with its
//       day-asset arm 590-612, the array branch 634-654, the catch 656-663 and
//       the `Error:` body 665-673; SetEnvironmentSettings 721-807: the estate
//       gate 729-733, the presence test 735-740, the two positional refusals
//       742-753, the ENV-1 boundary test 758-774, the store and the refresh
//       776-781, the catch 787-794 and the `Error:` body 796-806)
//   Source/OpenSim.Framework/ViewerEnvironment.cs
//     (ToCapBytes 468-492, ToCapWLBytes 494-511 and DefaultToOSD 551-570)
//   Source/OpenSim.Framework/LLSDxmlEncode.cs
//     (Start 53-61, AddMap 81-84, AddEndMap 86-89, AddArray 97-100,
//      AddEndArray 102-105, AddElem(string, bool) 434-444,
//      AddElem(string, UUID) 656-670, AddElem(string, string) 672-686 and
//      EscapeToXML 764-792)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleStreamHandler.cs
//     (Handle 76-104: the `catch` that answers a throw with a 500)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the scene reads the two gets make and the parcel clear the
// delete runs live in `ferroan-scene` (the frame runs on its own thread, D6),
// and the light-share push the refreshes ask for is `crate::light_share_push`.
// The two setters store an object the handler built rather than one a slot
// answers, so `store_cap_environment` takes it by value and the module's
// `get_region_environment` fallback (1007-1010) is not read on either store.
// Both setters' presence tests carry all three of the pin's disjuncts (518,
// 736), applied by the frame's `seatable_presence`; the two gets keep the null
// test alone (461, 683), as the pin does. `sp.Environment` (742) has none. The module's
// `m_cachedbytes`/`m_cachedWLbytes` memoisation (455-457, `InvalidateCaches`
// 459-466) is not modelled, as Q569b records for the same omission.
// `Retry-After` (464, 686) has no counterpart: `CapAnswer` carries no header
// field. D-Q569f records the seam this row took.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q569f's region half (P5.80f): the two environment capabilities a viewer
//! registers, the five handlers they route to, and the bodies they answer.
//!
//! The pin registers both names in `EnvironmentModule.OnRegisterCaps`
//! (352-369), one `SimpleStreamHandler` per agent under a random path, and
//! Ferroan grants the names in `caps_policy` and dispatches on
//! [`CapExchange::name`] instead — the two splits being one, since a grant is
//! per name and a dispatch is per name here. What each name routes to differs:
//! `processEnv` (372-388) takes `POST` and `GET` and sends everything else to a
//! 405, while `processExtEnv` (390-410) takes `PUT`, `POST`, `GET` and `DELETE`
//! and 405s the rest. All five of the module's handlers are here, and the 405
//! that remains is the pin's own for a method neither switch routes — `OPTIONS`
//! on both names, and `PUT` on `EnvironmentSettings`, which 374-387 sends to the
//! default arm while 392-409 sends `PUT` on the other name to the setter.
//!
//! The five handlers read state on three threads. The presence, the estate
//! gate and the parcel cell belong to the frame ([`ferroan-scene`]'s
//! `environment_caps`), the region environment and `regionID` to the module the
//! region's cap layer already holds, and the row writes and viewer walks to the
//! light-share push. A get therefore costs one frame round trip and one guard, a
//! delete one frame round trip plus the store and the walk, and a setter one
//! frame round trip for its gates plus the store and the walk.
//!
//! The two gets and the delete read no request body; the two setters do, and
//! both are bounded by bounds that were already there. The body is `region.cap-body-bytes`,
//! 8 MiB, charged under the cap-name route by `ferroan_client`'s caps listener
//! before this module sees it, and the day environment the extended setter
//! fetches at 593 is `asset.remote-body`, 16 MiB, reported by
//! `crate::remote_asset`'s own read. Neither owes a new limit id, and
//! [`docs/found/Q569f.md`](../../../docs/found/Q569f.md) records what the two
//! setters do that this port cannot say.

#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, OnceLock};

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapGrantSet, CapService, CapTarget, CapsRegistry};
use ferroan_config::Config;
use ferroan_llsd::{Llsd, to_xml};
use ferroan_scene::{
    SharedEnvironment, TerrainFrame, ViewerEnvironment,
    environment_caps::{
        EnvironmentCapsParcel, EnvironmentCapsQuery, EnvironmentCapsRead,
        EnvironmentCapsRegionWrite, EnvironmentCapsWrite,
    },
};
use ferroan_services::parse_i32;
use uuid::Uuid;

use crate::config::ObjectStore;
use crate::light_share_push;
use crate::region_info_write::parse_body;
use crate::remote_asset::AssetClient;
use crate::staff::StaffGate;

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
/// initialiser: the `-1` a query that does not hold `parcelid` leaves, and the
/// value that takes the region arm at 424 and 471. A key the query does hold is
/// [`parcelid`]'s and not this: an empty, whitespace, overflowing or
/// unparseable value leaves the `0` the pin's `TryParse` writes its `out` with
/// at 420 and 456, and stays on the parcel arm at local id 0.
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

/// What one region's writes need to reach past the frame: the object store the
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
    name: String,
    gate: Arc<OnceLock<StaffGate>>,
    assets: Arc<OnceLock<Option<AssetClient>>>,
    runtime: OnceLock<Runtime>,
}

impl EnvironmentCaps {
    /// A capability with the region's frame, object store and name and no
    /// module yet. `bind` supplies the module and the registry.
    ///
    /// `name` is the region's own, `RegionConfig::name` — the one string the
    /// pin's three failure messages interpolate, from two of its fields:
    /// `caps.RegionName` at 662 and `m_scene.Name` at 772 and 793. Both name
    /// the region and Ferroan has one, so the two collapse into the one field
    /// this struct holds, which is not a divergence and owes no record.
    pub fn new(frame: Option<Arc<TerrainFrame>>, store: Option<ObjectStore>, name: String) -> Self {
        Self {
            frame,
            store,
            name,
            gate: Arc::new(OnceLock::new()),
            assets: Arc::new(OnceLock::new()),
            runtime: OnceLock::new(),
        }
    }

    /// Install the two handles the delete's refresh and every reply's
    /// `regionID` need. Called once, from `serve`, after `stage_workers`.
    pub fn bind(&self, caps: CapsRegistry, environment: SharedEnvironment) {
        let _ = self.runtime.set(Runtime { caps, environment });
    }

    /// The staff gate the two setters' `CanIssueEstateCommand` reads
    /// (`EnvironmentModule.cs` 554 and 729), bound once at startup beside the
    /// estate row's own bind as `EstateChangeInfoCaps::bind_gate` is.
    ///
    /// An unbound gate refuses the region arm of `SetExtEnvironmentSettings` and
    /// all of `SetEnvironmentSettings` with the 501 the unbound module above
    /// answers, and not with a right the cap cannot check. The pin cannot be in
    /// that state: `CanIssueEstateCommand` is `Scene.Permissions`' own
    /// (`SceneBase.cs` 168-169, built unconditionally at `Scene.cs` 1277) and
    /// the module holds its scene from `AddRegion` 108-116. The parcel arm of
    /// the extended setter needs no gate — its right is
    /// `CanEditParcelProperties` at 571, which the frame answers — and it
    /// serves unbound.
    pub fn bind_gate(&self, gate: StaffGate) {
        let _ = self.gate.set(gate);
    }

    /// The asset service `SetExtEnvironmentSettings` 593 fetches the day
    /// environment through, bound once at startup as the region's other asset
    /// clients are.
    ///
    /// `None` is `m_scene.AssetService` null, which `RegionLoaded` 137-142
    /// answers by disabling the whole module and returning before it subscribes
    /// — so the pin registers neither cap and a viewer's write meets the caps
    /// layer's 404, not this handler. Ferroan grants the two names in
    /// `caps_policy` without reading the asset service, so the closest honest
    /// answer here is the 501 above: the write needs a dependency this region
    /// does not have. The two gets and the delete read no asset and serve
    /// unbound, as they do today.
    pub fn bind_assets(&self, assets: Option<AssetClient>) {
        let _ = self.assets.set(assets);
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
            // 393-396: `PUT` and `POST` alike reach `SetExtEnvironmentSettings`
            // 508-674, which stores a cell on the parcel the query named or on
            // the region. The guard is what keeps a `PUT` on `EnvironmentSettings`
            // out of it: `processEnv` 372-388 routes that verb to its 405.
            "PUT" | "POST" if extended => self.set_ext(frame, runtime, &exchange).await,
            "GET" => self.get(frame, runtime, exchange.agent_id).await,
            // 374-377: `processEnv` routes `POST` to `SetEnvironmentSettings`
            // 721-807 and 405s every other verb.
            "POST" => self.set(frame, runtime, &exchange).await,
            // 382-386 and 404-408, the two switches' own default: a 405 with no
            // body and nothing stored. `OPTIONS` reaches it on both names and
            // `PUT` on `EnvironmentSettings` alone, which is the pair that
            // witnesses the two dispatchers routing different verb sets.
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

    /// `SetExtEnvironmentSettings` 508-674: store a cell on one parcel, or on
    /// the region, from a body that is either the `environment` map a viewer
    /// builds or a whole WindLight array.
    ///
    /// The gates run on the frame thread in the pin's order — presence 518, the
    /// two query values 524-546, then the arm's right at 554 or 571 — and the
    /// body is not read until they have answered, because the pin's `try`
    /// begins at 579 and every refusal before it is a `goto Error` that jumps
    /// over it. The store then splits the way the pin's does: `StoreOnRegion`
    /// 619 for the region, `lchannel.StoreEnvironment` 625 for the parcel.
    async fn set_ext(
        &self,
        frame: &Arc<TerrainFrame>,
        runtime: &Runtime,
        exchange: &CapExchange,
    ) -> CapAnswer {
        let region_id = runtime.environment.lock().await.region_id();
        let query = ext_query(exchange);
        // 554 is reached only on the region arm, and 518 and 524-546 answer
        // before it, so the gate is read here for that arm alone and the frame
        // is told `true` for the other two outcomes: it answers the presence and
        // the query first and never consults the flag. An unbound gate refuses
        // this arm with the 501 `bind_gate` documents, and the parcel arm serves.
        let estate = match query {
            EnvironmentCapsQuery::Parsed { parcel, track: _ } if parcel == REGION_PARCEL => {
                match self.gate.get() {
                    Some(gate) => gate.can_issue_estate_command(exchange.agent_id),
                    None => {
                        return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
                    }
                }
            }
            _ => true,
        };
        let pending = match frame.environment_caps_write(exchange.agent_id, query, estate) {
            Ok(pending) => pending,
            Err(error) => return internal(error, "the frame would not take the write"),
        };
        let gate = match pending.wait().await {
            Ok(gate) => gate,
            Err(error) => {
                return internal(error, "the frame could not read the presence");
            }
        };
        let (region, local_id, cell) = match gate {
            EnvironmentCapsWrite::Open {
                region,
                local_id,
                cell,
            } => (region, local_id, cell.map(|cell| *cell)),
            // 518-574, each refusal with the message the pin's own `goto Error`
            // set before it. 518 is the presence test and all three of its
            // disjuncts, applied by the frame's `seatable_presence`; the two gets
            // have no such test to share — 461 and 683 read the null alone — so a
            // child agent and an NPC are refused here and read as present to a
            // get, which is the pin's own split.
            refusal => {
                let message = match refusal {
                    EnvironmentCapsWrite::Absent => COULD_NOT_LOCATE,
                    EnvironmentCapsWrite::Decode => FAILED_TO_DECODE,
                    EnvironmentCapsWrite::Track => TRACK_NOT_SUPPORTED,
                    EnvironmentCapsWrite::Estate => INSUFFICIENT_ESTATE,
                    EnvironmentCapsWrite::Parcel => NO_PARCEL,
                    EnvironmentCapsWrite::Right => NO_PARCEL_RIGHT,
                    EnvironmentCapsWrite::Open { .. } => COULD_NOT_PROCESS,
                };
                // 665-673: 200 with the failure body, on every one of them.
                return status(StatusCode::OK, ext_failure_body(message));
            }
        };
        // 581: `OSDParser.Deserialize(httpRequest.InputStream)`. The body arrives
        // already read and bounded — `region.cap-body-bytes`, 8 MiB, reported by
        // `ferroan_client`'s caps listener for the route the cap is granted
        // under — so no new limit id is owed for it and the row's clause on an
        // outside read is met by the bound that was already there.
        let Some(tree) = parse_body(&exchange.body) else {
            // 582 and 634 both fail on a body that is neither an `OSDMap` nor an
            // `OSDArray`. `Deserialize` answers a bare `OSD` of
            // `OSDType.Unknown` for a truncated or non-LLSD body rather than
            // throwing, which 758-766's ENV-1 note records for the other setter
            // and which is the one parser, so neither branch runs, `success`
            // stays false and the answer is 511's initialiser and not 662's.
            return status(StatusCode::OK, ext_failure_body(COULD_NOT_PROCESS));
        };
        if let Llsd::Map(map) = &tree {
            // 585: `map.TryGetValue("environment", out env)`. A map with no such
            // key runs neither branch and answers the same initialiser.
            let Some(env) = map.get("environment") else {
                return status(StatusCode::OK, ext_failure_body(COULD_NOT_PROCESS));
            };
            // 589-590: `OSDMap evmap = env as OSDMap` answers null for an
            // `environment` that is not a map and 590 dereferences it, so a
            // non-map `environment` throws and 656 catches it. The port
            // reproduces the throw as this failure body and not as a 500: a
            // viewer that sends one is told the settings were not saved either
            // way and not told the body was malformed, which is what 530 and
            // 538 say for a body that will not decode.
            // [TB451](../../../docs/tranquillity-bugs/tb451-the-extended-setter-dereferences-a-null-map.md)
            // carries the defect, and
            // `the_extended_setter_writes_the_five_substitutions_the_pin_makes`
            // drives this arm and compares the body 662 writes.
            let Some(evmap) = env.as_map() else {
                return status(StatusCode::OK, ext_failure_body(&threw_ext(&self.name)));
            };
            // 559 and 576 handed the object over and 587 fills it from a
            // `Clone()` of the default when it is null. The pin's two assignments
            // copy a **reference**, so `FromOSD` below mutates the row or the
            // cell in place and 239 re-assigns the same object; this port holds
            // values, so the seed is a copy and the store keeps its own, which is
            // the sharing divergence
            // `EnvironmentModule::store_on_region`'s document in `ferroan-scene`
            // already records for Q569c and which no caller of either setter can
            // observe.
            let seeded = if region {
                // 559: `VEnv = m_scene.RegionEnvironment`, the module's raw slot
                // and not the `GetRegionEnvironment()` 1007-1010 fallback the two
                // gets read. The two answer the same object whenever a row exists
                // and the same default when one does not, so the difference is
                // only that 587's `Clone()` makes a copy of the default and the
                // getter would hand over the live one.
                runtime
                    .environment
                    .lock()
                    .await
                    .region_environment()
                    .cloned()
            } else {
                cell
            };
            let mut environment = match seeded {
                Some(environment) => environment,
                None => {
                    // 587: `VEnv ??= m_DefaultEnv.Clone()`. A null `m_DefaultEnv`
                    // is the pre-`RegionLoaded` state 151-170 cannot leave the
                    // module in, and 587's null dereference would land in 656's
                    // catch, so the answer is the failure body and not a 500.
                    let held = runtime.environment.lock().await;
                    match held.default_environment() {
                        Some(default) => default.clone_via_osd(),
                        None => {
                            return status(
                                StatusCode::OK,
                                ext_failure_body(&threw_ext(&self.name)),
                            );
                        }
                    }
                }
            };
            if evmap.contains_key("day_asset") && !evmap.contains_key("day_cycle") {
                // 590-612, the day-asset arm: the one place either setter reads
                // a second service. Its 404s — 596-597 for an asset that is null,
                // carries no data or carries an empty one, 610-611 for a body that
                // will not parse, a fetch that throws, or the daycycle read
                // throwing out of 604 and 606 — and the unbound state `bind_assets`
                // documents each answer here and nothing after, so neither of the
                // stores at 619 and 625 runs on a read that threw. A `false` flag is not
                // a refusal: 416-433's refused water, sky or unknown `type` falls
                // out of the `try` and 619 stores it.
                if let Err(answer) = self.day_asset(evmap, &mut environment).await {
                    return answer;
                }
            } else if environment.apply_osd(env).is_err() {
                // 615: `VEnv.FromOSD(env)` — the outer `env` and not `evmap`, so
                // a key the map branch does not read still reaches the cycle. A
                // refusal throws inside the pin's `try` and 656 catches it.
                return status(StatusCode::OK, ext_failure_body(&threw_ext(&self.name)));
            }
            // 617-631: the store, then 630's refresh, then `success = true`.
            if region {
                // 619: `StoreOnRegion(VEnv)`, and the object handed over is the
                // one the handler built and not a slot the module reads back,
                // which is why
                // [`light_share_push::store_cap_environment`] takes it by value.
                // The store is a database round trip and the refresh's spec
                // carries two closures only the region can build, so both run
                // here rather than through the frame's store worker the way
                // Q462's two script setters do; the pin's store completes before
                // its 200 and so does this one.
                if let Err(error) = light_share_push::store_cap_environment(
                    frame,
                    &runtime.caps,
                    &runtime.environment,
                    environment,
                    self.store.as_ref(),
                )
                .await
                {
                    return internal(error, "the region environment could not be stored");
                }
            } else {
                // 625: `lchannel.StoreEnvironment(VEnv)`, the frame's own write
                // and the value-carrying twin of the delete's clear. 2163's
                // version comparison decides 2165's `UpdateLandObject` and 2166's
                // walk, and the frame has already run both; nothing here reads
                // the answer, because 630's refresh is unconditional on this arm
                // and not gated the way the delete's 435 is inside 432's `if`.
                match frame.environment_caps_store_parcel(local_id, environment) {
                    Ok(pending) => match pending.wait().await {
                        Ok(_) => {}
                        Err(error) => {
                            return internal(error, "the parcel environment could not be stored");
                        }
                    },
                    Err(error) => {
                        return internal(error, "the parcel environment could not be stored");
                    }
                }
                if let Err(answer) = refresh(frame, runtime, false).await {
                    return answer;
                }
            }
            // 665-673: the map branch falls out of the `try` and answers here,
            // with `success` and nothing else — no `messageID` and no `regionID`,
            // which 646-653's early body does carry.
            return status(StatusCode::OK, ext_success_body());
        }
        if tree.is_array() {
            // 634-654: a fresh environment, `FromWLOSD`, `StoreOnRegion`, and
            // 646-653's early return. The object is new whatever the slot held,
            // so this arm reads no seed and 587 is not reached.
            let mut fresh = ViewerEnvironment::new();
            if fresh.from_wlosd(&tree).is_err() {
                // 637's throw, caught at 656. 634's test is that the body *is* an
                // array; a malformed one still throws inside `FromWLOSD`.
                return status(StatusCode::OK, ext_failure_body(&threw_ext(&self.name)));
            }
            if let Err(error) = light_share_push::store_cap_environment(
                frame,
                &runtime.caps,
                &runtime.environment,
                fresh,
                self.store.as_ref(),
            )
            .await
            {
                return internal(error, "the region environment could not be stored");
            }
            // 641's `WindlightRefresh(0)` ran inside the store, with the pin's
            // default `forRegion`.
            return status(StatusCode::OK, ext_array_success_body(region_id));
        }
        // 582 and 634 both failed: the body is neither a map nor an array, and
        // `success` is still the 510 initialiser's false.
        status(StatusCode::OK, ext_failure_body(COULD_NOT_PROCESS))
    }

    /// `SetEnvironmentSettings` 721-807: store the region's environment from a
    /// whole WindLight array, the legacy `EnvironmentSettings` POST.
    ///
    /// Its gate order is the extended setter's turned round at the front — the
    /// estate command at 729 before the presence at 735 — and that order is
    /// observable: an agent with no right and no presence is told about the
    /// right here and about the avatar at 520 there. One of its four refusals
    /// has no counterpart — 742's `sp.Environment` is not state this port's
    /// presence map holds. [docs/found/Q569f.md](../../../docs/found/Q569f.md)
    /// records that field's absence for the two gets at 469 and 690 and not for
    /// this one. The 404 at 736-740 is the one refusal of either setter that
    /// carries no body.
    async fn set(
        &self,
        frame: &Arc<TerrainFrame>,
        runtime: &Runtime,
        exchange: &CapExchange,
    ) -> CapAnswer {
        let region_id = runtime.environment.lock().await.region_id();
        // 729: `CanIssueEstateCommand(agentID, false)`, the `ownerCommand`
        // argument's `false` being [`StaffGate::can_issue_estate_command`] and
        // not its owner form.
        match self.gate.get() {
            Some(gate) if gate.can_issue_estate_command(exchange.agent_id) => {}
            Some(_) => {
                return status(
                    StatusCode::OK,
                    region_outcome_body(region_id, false, Some(INSUFFICIENT_ESTATE)),
                );
            }
            None => {
                return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
            }
        }
        // 735-753. 748's lookup is the viewer's own position, resolved the way
        // the gets' `AtPosition` arm resolves it.
        let pending = match frame.environment_caps_region_write(exchange.agent_id) {
            Ok(pending) => pending,
            Err(error) => return internal(error, "the frame would not take the write"),
        };
        let gate = match pending.wait().await {
            Ok(gate) => gate,
            Err(error) => {
                return internal(error, "the frame could not read the presence");
            }
        };
        if let EnvironmentCapsRegionWrite::Cell = gate {
            // 748-752: the parcel the viewer stands on carries a cell of its
            // own, so the region's cannot be written under it.
            return status(
                StatusCode::OK,
                region_outcome_body(region_id, false, Some(PARCEL_HAS_CELL)),
            );
        }
        if let EnvironmentCapsRegionWrite::Absent = gate {
            // 736-740: a 404 with no body, and the `return` leaves 796-806's
            // error block unrun — the one refusal of either setter that is not
            // a 200.
            return status(StatusCode::NOT_FOUND, Vec::new());
        }
        // 756: `OSDParser.Deserialize(request.InputStream)`, bounded as above by
        // `region.cap-body-bytes`.
        //
        // 758-766's ENV-1 note is why the test below is at the boundary and not
        // inside the cycle: `Deserialize` answers `OSDType.Unknown` for a
        // truncated or non-LLSD body rather than throwing, so without it a
        // malformed request reached `FromWLOSD` and was stopped only because the
        // day cycle dereferenced a null array and threw — and that throw was the
        // sole thing keeping 779's `StoreOnRegion` from writing a fresh default
        // over the region's real environment. `parse_body` answering `None` is
        // that `Unknown`, so both refusals take one path and the pin's
        // `env.Type` distinction at 771 survives only in its log line.
        let Some(tree) = parse_body(&exchange.body).filter(|tree| tree.is_array()) else {
            tracing::warn!(
                "the environment settings body was not the LLSD array a WindLight setting is"
            );
            return status(
                StatusCode::OK,
                region_outcome_body(region_id, false, Some(&wrong_format(&self.name))),
            );
        };
        // 776-777: a fresh environment and the whole array into it. The pin
        // replaces `m_scene.RegionEnvironment` at 779 whatever it held, so no
        // seed is read and the default's own slots are untouched.
        let mut environment = ViewerEnvironment::new();
        if environment.from_wlosd(&tree).is_err() {
            // 777's throw, caught at 787-794.
            return status(
                StatusCode::OK,
                region_outcome_body(region_id, false, Some(&threw_region(&self.name))),
            );
        }
        // 779: `StoreOnRegion(VEnv)`, then 781's `WindlightRefresh(0)` with the
        // pin's default `forRegion`, which the store runs.
        if let Err(error) = light_share_push::store_cap_environment(
            frame,
            &runtime.caps,
            &runtime.environment,
            environment,
            self.store.as_ref(),
        )
        .await
        {
            return internal(error, "the region environment could not be stored");
        }
        // 796-806: the success body, the same block every refusal above answers
        // from, and with 646-653 one of the two bodies of these two handlers
        // that carries `messageID`.
        status(StatusCode::OK, region_outcome_body(region_id, true, None))
    }

    /// 590-612: the day-asset arm, and the `Result` that says whether the caller
    /// may go on. The `Err` is one of the pin's two 404s — 596-597 for an asset
    /// that is null, carries no data or carries an empty one, 610-611 for a body
    /// that will not parse, a fetch that throws, or the daycycle read throwing out
    /// of 604 and 606 — or the unbound state [`EnvironmentCaps::bind_assets`]
    /// documents. Each has answered already. The `Ok` is the module discarding
    /// [`ViewerEnvironment::from_asset_osd`]'s flag: a `false` there is 416-433's
    /// refused water, sky or unknown `type`, and 619 stores it all the same.
    async fn day_asset(
        &self,
        evmap: &ferroan_llsd::Map,
        environment: &mut ViewerEnvironment,
    ) -> Result<(), CapAnswer> {
        // 592: `string id = tmp.AsString()`, which types nothing and renders
        // **every** variant a body can carry, so this read is
        // [`Llsd::to_osd_string`] and not [`as_text`]: 603 types `day_name`
        // with `is OSDString` and 592 types nothing. [`Llsd::to_osd_string`] is
        // the conversion `experience_caps.rs` measures against the pin's own
        // `AsString` over every variant its parsers produce. A `<uuid>` element
        // is the variant that decides it: its rendering is the dashed id 593
        // fetches, where [`as_text`] answered nothing and took 594-600's miss
        // for an asset the pin serves. The rest render to text that is not an
        // id and take that miss the same way. The fetch is bounded by
        // `asset.remote-body`, 16 MiB, which is the bound the row names for an
        // outside read and the reason no new limit id is owed for it.
        let Some(text) = evmap.get("day_asset").map(Llsd::to_osd_string) else {
            return Err(status(StatusCode::NOT_FOUND, Vec::new()));
        };
        let Ok(id) = Uuid::parse_str(&text) else {
            return Err(status(StatusCode::NOT_FOUND, Vec::new()));
        };
        let Some(client) = self.assets.get().and_then(|assets| assets.as_ref()) else {
            return Err(status(StatusCode::NOT_IMPLEMENTED, Vec::new()));
        };
        let document = match client.get_asset(id).await {
            Ok(Some(bytes)) if !bytes.is_empty() => bytes,
            Ok(_) => return Err(status(StatusCode::NOT_FOUND, Vec::new())),
            // 596-597's 404, which the port logs where the pin logs nothing:
            // 593's `Get` answers an `AssetBase` or null and has no error arm,
            // so a fetch that failed answers the miss a null asset answers.
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    "the day environment asset could not be fetched"
                );
                return Err(status(StatusCode::NOT_FOUND, Vec::new()));
            }
        };
        // 601: `OSDParser.Deserialize(asset.Data)`. `parse_body` answering `None`
        // is the throw at 601 or the `Unknown` a truncated body gives, and both
        // take the same 404 at 608-611.
        let Some(osd) = parse_body(&document) else {
            return Err(status(StatusCode::NOT_FOUND, Vec::new()));
        };
        // 602-606: `day_name` when it is a string and `null` otherwise. An
        // absent key leaves `TryGetValue`'s `out` at the default null, so the
        // two agree, and `FromAssetOSD`'s `IsNullOrWhiteSpace` test at 435 then
        // declines to rename for an empty one.
        let name = evmap.get("day_name").and_then(as_text);
        // 604 and 606's call, whose throw 608-611 catches into the same 404 and
        // whose flag the module discards. Only the `Err` stops here, and it stops
        // before the caller's store, so the cell the request meant to replace is
        // the cell that stays.
        environment
            .from_asset_osd(name, &osd)
            .map_err(|_| status(StatusCode::NOT_FOUND, Vec::new()))?;
        Ok(())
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

/// 451-458 and 414-422: the query's `parcelid`. Only a key the query does not
/// hold leaves the initialiser's `-1`; one it does hold is parsed here, and text
/// that is not a signed 32-bit integer leaves the `0` the pin's `TryParse`
/// writes its `out` with at 420 and 456.
fn parcelid(exchange: &CapExchange) -> i32 {
    if exchange.query.is_empty() {
        return REGION_PARCEL;
    }
    let Ok(query) = ferroan_http::parse_query_string(&exchange.query) else {
        // The pin's `Query` dictionary is built by its own HTTP layer and never
        // fails, so this is Ferroan's bound on the query text rather than a
        // state the pin has. The key is then unread, and an unread key reads as
        // the absent one at 454.
        tracing::warn!("the environment cap's query would not parse");
        return REGION_PARCEL;
    };
    // 454: `Query.ContainsKey("parcelid")`. The pin's `Query` is a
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
    // 456: `Int32.TryParse(..., out parcelid)`. The `out` is written on failure,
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
    // The same four encoder calls `SetEnvironmentSettings` 796-806 makes with
    // `success` true and no `fail_reason`, so the two bodies are one builder and
    // not two literals that can drift apart.
    region_outcome_body(region, true, None)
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

/// The eight strings the two setters write into `message` (511-573) and
/// `fail_reason` (727-751), each verbatim and each reached by a `goto Error`
/// that answers 200 with the failure body. The three the pin interpolates a
/// region name into are below, as functions.
const COULD_NOT_PROCESS: &str = "Could not process request";
const COULD_NOT_LOCATE: &str = "Could not locate your avatar";
const FAILED_TO_DECODE: &str = "Failed to decode request";
const TRACK_NOT_SUPPORTED: &str = "Environment Track not supported";
const INSUFFICIENT_ESTATE: &str = "Insufficient estate permissions, settings has not been saved.";
const NO_PARCEL: &str = "Could not locate requested parcel";
const NO_PARCEL_RIGHT: &str = "No permission to change parcel environment";
const PARCEL_HAS_CELL: &str = "The parcel where you are has own environment set. You need a updated viewer to change environment";

/// 662's `String.Format`, on `caps.RegionName`.
fn threw_ext(name: &str) -> String {
    format!("ExtEnvironment Set for region {name} has failed, settings not saved.")
}

/// 793's `String.Format`, on `m_scene.Name`.
fn threw_region(name: &str) -> String {
    format!("Environment Set for region {name} has failed, settings not saved.")
}

/// 772's `String.Format`, on `m_scene.Name`.
fn wrong_format(name: &str) -> String {
    format!(
        "Environment settings for region {name} were not in the expected format, settings not saved."
    )
}

/// 524-546: the two query values `SetExtEnvironmentSettings` reads and the
/// three refusals they carry.
///
/// The pin's `Query` is a `Hashtable` built by its own HTTP layer, so 524's
/// `Count > 0` and both `ContainsKey` tests cannot fail the way
/// [`parcelid`]'s `parse_query_string` can here; an unparseable query reads as
/// no keys at all, which takes the region arm exactly as an absent `parcelid`
/// does at 454. [`parcelid`] is not reused because the two disagree on a
/// garbage value: the delete's 420 and the get's 456 let a failed `TryParse`
/// write `0` and stay in the parcel arm, and this setter's 528 and 536 refuse
/// it and `goto Error`,
/// so the same `?parcelid=zz` deletes parcel `0` and refuses to write anything.
fn ext_query(exchange: &CapExchange) -> EnvironmentCapsQuery {
    if exchange.query.is_empty() {
        return EnvironmentCapsQuery::Parsed {
            parcel: REGION_PARCEL,
            track: -1,
        };
    }
    let Ok(query) = ferroan_http::parse_query_string(&exchange.query) else {
        tracing::warn!("the environment cap's query would not parse");
        return EnvironmentCapsQuery::Parsed {
            parcel: REGION_PARCEL,
            track: -1,
        };
    };
    let mut parcel = REGION_PARCEL;
    if let Some(ferroan_http::Field::Str(text)) = query.get("parcelid") {
        // 528: `Int32.TryParse((string)Query["parcelid"], out parcel)`. The
        // cast at 528 is Ferroan's `Field::Str` and not a cast that can throw,
        // so a `name[]` term reads as an absent key as it does at the pin.
        match parse_i32(text) {
            Some(value) => parcel = value,
            None => return EnvironmentCapsQuery::Decode,
        }
    }
    let mut track = -1;
    if let Some(ferroan_http::Field::Str(text)) = query.get("trackno") {
        // 536, the same refusal for the same reason.
        match parse_i32(text) {
            Some(value) => track = value,
            None => return EnvironmentCapsQuery::Decode,
        }
    }
    if track != -1 {
        // 542: the pin supports no track, and says so rather than ignoring it.
        return EnvironmentCapsQuery::Track;
    }
    EnvironmentCapsQuery::Parsed { parcel, track }
}

/// 603's `tmp is OSDString` and nothing else: the string when it is one, and
/// when it is not the `null` 605-606's `else` answers and 606 hands
/// `FromAssetOSD`. An absent `day_name` leaves 602's `TryGetValue` `out` at the
/// default null, which the two agree on. This is `day_name`'s read alone and
/// not 592's: 592 types nothing, renders every variant through
/// [`Llsd::to_osd_string`], and so fetches an asset for a `<uuid>` `day_asset`
/// element that this function answers nothing for.
fn as_text(value: &Llsd) -> Option<&str> {
    match value {
        Llsd::String(text) => Some(text.as_str()),
        _ => None,
    }
}

/// `EscapeToXML` (`LLSDxmlEncode.cs` 764-792): the five substitutions and
/// nothing else. There is no `'` case, and 784's is `case '\\'`, written
/// `&apos;`, which is not what that entity names, so the three messages that
/// interpolate the region name put `&apos;` on the wire where a backslash was
/// and a viewer reads back an apostrophe. The port writes the bytes the pin
/// writes and does not correct it, and
/// [TB452](../../../docs/tranquillity-bugs/tb452-the-xml-writer-writes-a-backslash-as-an-apostrophe.md)
/// carries the defect. No recording witnesses the arm and no test elsewhere in
/// the crate did either: `fixtures/environment-caps/cases.txt` holds no
/// `apos`, no backslash and no apostrophe, the `region=` its rows carry is a
/// UUID and not a name, and neither the eight strings above nor `TEST_REGION`
/// carries one, so `push_escaped` was an identity over every byte any of them
/// compared. `the_extended_setter_writes_the_five_substitutions_the_pin_makes`
/// is the case that carries all six, and with the five arms removed it reddens
/// alone in the crate's lib run.
fn push_escaped(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\\' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
}

/// `AddElem(string, string)` 672-686: an empty or null value is a
/// self-closing element, and the key is appended raw at 674-676 and so is
/// never escaped. Every key below is a literal, so only the value is read.
fn push_string_elem(out: &mut String, key: &str, value: &str) {
    out.push_str("<key>");
    out.push_str(key);
    out.push_str("</key>");
    if value.is_empty() {
        out.push_str("<string />");
    } else {
        out.push_str("<string>");
        push_escaped(out, value);
        out.push_str("</string>");
    }
}

/// `AddMap`/`AddEndMap` (81-90) inside `Start`/`EndToBytes`: the one wrapper
/// every body here is built in.
fn map_body(inner: impl FnOnce(&mut String)) -> Vec<u8> {
    let mut out = String::with_capacity(192);
    out.push_str("<llsd><map>");
    inner(&mut out);
    out.push_str("</map></llsd>");
    out.into_bytes()
}

/// 665-673, `SetExtEnvironmentSettings`' `Error:` block, and the only body the
/// map branch of that handler answers with: `success` and, when it is false,
/// `message`. Neither `messageID` nor `regionID` is in it — 646-653's early
/// body is, and that one only.
fn ext_failure_body(message: &str) -> Vec<u8> {
    map_body(|out| {
        push_bool_elem(out, "success", false);
        push_string_elem(out, "message", message);
    })
}

/// 665-673 with `success` true: the map branch's own fall-out, reached from 631.
fn ext_success_body() -> Vec<u8> {
    map_body(|out| push_bool_elem(out, "success", true))
}

/// 646-653: the array branch's early return, and the only body of either
/// setter that carries `messageID` and `regionID` without going through
/// [`region_outcome_body`]'s failure key.
fn ext_array_success_body(region: Uuid) -> Vec<u8> {
    map_body(|out| {
        out.push_str("<key>messageID</key>");
        push_uuid(out, Uuid::nil());
        out.push_str("<key>regionID</key>");
        push_uuid(out, region);
        push_bool_elem(out, "success", true);
    })
}

/// 796-806, `SetEnvironmentSettings`' `Error:` block: `messageID`, `regionID`,
/// `success`, and `fail_reason` when it is false.
fn region_outcome_body(region: Uuid, success: bool, fail_reason: Option<&str>) -> Vec<u8> {
    map_body(|out| {
        out.push_str("<key>messageID</key>");
        push_uuid(out, Uuid::nil());
        out.push_str("<key>regionID</key>");
        push_uuid(out, region);
        push_bool_elem(out, "success", success);
        if let Some(reason) = fail_reason {
            push_string_elem(out, "fail_reason", reason);
        }
    })
}

/// `AddElem(string, bool)` 434-444: `<boolean>1</boolean>` and
/// `<boolean>0</boolean>`, with the key raw.
fn push_bool_elem(out: &mut String, key: &str, value: bool) {
    out.push_str("<key>");
    out.push_str(key);
    out.push_str("</key><boolean>");
    out.push(if value { '1' } else { '0' });
    out.push_str("</boolean>");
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
    use axum::response::IntoResponse;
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
    /// The region's own name, the one string the three failure bodies the two
    /// setters interpolate it into carry (`caps.RegionName` at 662 and
    /// `m_scene.Name` at 772 and 793). [`module`] builds the module over the
    /// same one, so a body the tests compare is built from the name the rig's
    /// module carries.
    const TEST_REGION: &str = "Q569f seam";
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
    /// region and owned by the region itself.
    fn cover(text: &str) -> ParcelMap {
        cover_owned_by(text, REGION)
    }

    /// [`cover`] with the owner 571's `CanEditParcelProperties` reads. The two
    /// gets and the delete ask no such question, so [`cover`] names the region
    /// and a write test that has to be allowed in names the viewer.
    fn cover_owned_by(text: &str, owner: Uuid) -> ParcelMap {
        let mut map = test_parcel_cover(owner, 0);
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

    /// [`exchange`] carrying `body`, which is what the two setters' 581 and 756
    /// deserialise. The listener bounds it at `region.cap-body-bytes` before the
    /// handler reads it, so a test hands over the bytes a viewer would have sent
    /// and not a length the bound would have refused.
    fn request(name: &str, method: &str, query: &str, agent: Uuid, body: Vec<u8>) -> CapExchange {
        CapExchange {
            body,
            ..exchange(name, method, query, agent)
        }
    }

    /// The bytes a recorded line carries, and the length beside it.
    fn recorded_bytes(kind: &str, pairs: &[(&str, &str)]) -> (Vec<u8>, usize) {
        let (bytes, length) = body(&record(kind, pairs));
        assert_eq!(length, bytes.len(), "{kind}{pairs:?}: the recorded length");
        (bytes, length)
    }

    /// 665-673, `SetExtEnvironmentSettings`' `Error:` block, written out from
    /// the pin's own lines and not from [`ext_failure_body`]. A body compared
    /// against the builder that produced it witnesses nothing, so each of the
    /// four shapes below is a literal here.
    fn pin_ext_failure(message: &str) -> Vec<u8> {
        format!(
            "<llsd><map><key>success</key><boolean>0</boolean><key>message</key>\
             <string>{message}</string></map></llsd>"
        )
        .into_bytes()
    }

    /// 665-673 with `success` true, the map branch's own fall-out from 631.
    const PIN_EXT_SUCCESS: &[u8] =
        b"<llsd><map><key>success</key><boolean>1</boolean></map></llsd>";

    /// 646-653: the array branch's early return, the one body of the extended
    /// setter that carries `messageID` and `regionID`.
    fn pin_ext_array_success() -> Vec<u8> {
        format!(
            "<llsd><map><key>messageID</key><uuid /><key>regionID</key>\
             <uuid>{REGION_TEXT}</uuid><key>success</key><boolean>1</boolean></map></llsd>"
        )
        .into_bytes()
    }

    /// 796-806, `SetEnvironmentSettings`' `Error:` block: `messageID`,
    /// `regionID`, `success`, and `fail_reason` only when it is false.
    fn pin_region_outcome(success: bool, fail_reason: Option<&str>) -> Vec<u8> {
        let mut out = format!(
            "<llsd><map><key>messageID</key><uuid /><key>regionID</key>\
             <uuid>{REGION_TEXT}</uuid><key>success</key><boolean>{}",
            if success { 1 } else { 0 }
        );
        out.push_str("</boolean>");
        if let Some(reason) = fail_reason {
            out.push_str(&format!("<key>fail_reason</key><string>{reason}</string>"));
        }
        out.push_str("</map></llsd>");
        out.into_bytes()
    }

    /// A stored environment against the tree the rig recorded for the write
    /// that produced it, on every key the record witnesses, and on
    /// `env_version` alone by the rule 234-235 states. `StoreOnRegion`
    /// increments the module's counter and writes it into the object before
    /// serialising, while the rig records the tree `FromOSD` left rather than
    /// the one the store wrote, so the two differ on that one key by exactly
    /// the increment — which is what [`assert_stored`] measures rather than
    /// skips.
    /// The tree the rig's cell `name` holds, which is what a parcel seeded with
    /// that cell seeds a write from and what the region's slot holds after
    /// [`loaded_cell_module`].
    fn cell_tree(name: &str) -> Llsd {
        ViewerEnvironment::from_osd_string(&cell(name))
            .expect("the fixture's cell parses")
            .to_osd()
    }

    fn assert_stored(
        before: &Llsd,
        stored: &ViewerEnvironment,
        kind: &str,
        pairs: &[(&str, &str)],
        what: &str,
    ) {
        let (want, _) = recorded_bytes(kind, pairs);
        let recorded = parse_body(&want)
            .unwrap_or_else(|| panic!("{what}: the recorded tree parses"))
            .as_map()
            .unwrap_or_else(|| panic!("{what}: the record is a map"))
            .clone();
        let got = stored
            .to_osd()
            .as_map()
            .unwrap_or_else(|| panic!("{what}: the stored tree is a map"))
            .clone();
        assert_eq!(got.len(), recorded.len(), "{what}: the key count");
        for (key, value) in &recorded {
            if key == "env_version" {
                continue;
            }
            assert_eq!(got.get(key), Some(value), "{what}: {key}");
        }
        let version = |tree: &ferroan_llsd::Map| match tree.get("env_version") {
            Some(Llsd::Integer(value)) => *value,
            other => panic!("{what}: env_version is {other:?}"),
        };
        let before = before
            .as_map()
            .unwrap_or_else(|| panic!("{what}: the pre-write tree is a map"));
        assert_eq!(
            version(&got),
            version(before).wrapping_add(1),
            "{what}: 234-235 stamped the counter over the document"
        );
    }

    /// An enabled module over the rig's region, as the region's loader leaves
    /// it after `Initialise` 76-92. It holds no environment: a fresh module's
    /// two slots are null until the default asset or the stored row fills them,
    /// and neither is reachable without an asset service and a pool.
    fn module() -> EnvironmentModule {
        let mut module = EnvironmentModule::new(REGION, TEST_REGION.to_owned());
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
            god: ferroan_scene::GodController::default(),
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Seam".to_string(),
                last_name: "Test".to_string(),
                title: String::new(),
                visual_params: Vec::new(),
                texture: Vec::new(),
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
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
    /// store, the module and registry `bind` installs after `stage_workers`, the
    /// staff gate that admits [`VIEWER`] and **no asset service**, which is the
    /// one dependency [`EnvironmentCaps::bind_assets`] can leave out and the
    /// day-asset arm is the only reader of.
    fn bound(frame: Arc<TerrainFrame>) -> Arc<EnvironmentCaps> {
        wired(frame, None, gate_for(VIEWER), module())
    }

    /// [`bound`] over the module the caller loaded, so a setter test can hold
    /// the slot the write reads and the row it writes.
    fn wired(
        frame: Arc<TerrainFrame>,
        store: Option<ObjectStore>,
        gate: StaffGate,
        environment: EnvironmentModule,
    ) -> Arc<EnvironmentCaps> {
        wired_with_assets(frame, store, gate, environment, None)
    }

    /// [`wired`] with the asset service [`EnvironmentCaps::bind_assets`]
    /// installs, for a test that reads the day-asset arm. The service goes in
    /// here and not beside the call, because `bind_assets` is a one-shot
    /// `OnceLock::set` and [`wired`] has already spent it on `None` by the time
    /// a caller holds the cap.
    fn wired_with_assets(
        frame: Arc<TerrainFrame>,
        store: Option<ObjectStore>,
        gate: StaffGate,
        environment: EnvironmentModule,
        assets: Option<AssetClient>,
    ) -> Arc<EnvironmentCaps> {
        let caps = Arc::new(EnvironmentCaps::new(
            Some(frame),
            store,
            TEST_REGION.to_string(),
        ));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(environment)),
        );
        caps.bind_gate(gate);
        caps.bind_assets(assets);
        caps
    }

    /// An `ObjectStore` over the temp dir a [`loaded_cell_module`] or a
    /// [`seeded_store`] made, so a test holds the module's slot and the row the
    /// setter writes from one handle.
    fn store_in(dir: &ferroan_testkit::TempDir) -> ObjectStore {
        ObjectStore {
            connection: format!(
                "Data Source={};Version=3",
                dir.path().join("store.db").display()
            ),
            kind: ObjectStoreKind::Sqlite,
        }
    }

    /// The estate command held by `owner` alone.
    fn gate_for(owner: Uuid) -> StaffGate {
        gate_holding(owner, &[])
    }

    /// A `RegionConfig` with no `[Permissions]` section, which
    /// `StaffPermissions::read` answers `Enforce` for — the default module
    /// loads and `serverside_object_permissions` defaults to true — so
    /// `can_issue_estate_command` is the owner-or-manager test below and not
    /// the bypass every agent takes. `managers` are the extra holders, for a
    /// test whose second agent has to reach 735 and not stop at 729's
    /// `CanIssueEstateCommand` first; the owner stays the one the config names.
    fn gate_holding(owner: Uuid, managers: &[Uuid]) -> StaffGate {
        let base = "http://127.0.0.1:9000";
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n[Estates]\nDefaultEstateOwnerUUID={owner}\n"
        ))
        .expect("the fixture server config parses");
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n",
        )
        .expect("the fixture region config parses");
        let config = crate::config::RegionConfig::from_configs(&server, &regions)
            .expect("the fixture region config builds");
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

    /// 372-388 and 390-410 route five verbs and no others, so what is left over
    /// is the pin's own 405 with no body: `PUT` on `EnvironmentSettings`, which
    /// `processEnv` does not match, and `OPTIONS` on both names, which neither
    /// switch routes. Nothing is stored on the way past.
    ///
    /// The three verbs the first-pass review flagged are **not** in this list
    /// any more. `EnvironmentSettings` POST and `ExtEnvironment` PUT and POST
    /// reach `SetEnvironmentSettings` 721-807 and `SetExtEnvironmentSettings`
    /// 508-674, and each of those answers in the tests below.
    #[tokio::test]
    async fn the_verbs_neither_switch_routes_answer_the_pins_405() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let caps = bound(Arc::clone(&frame));
        for (name, method) in [
            (ENVIRONMENT_SETTINGS_CAP, "PUT"),
            (ENVIRONMENT_SETTINGS_CAP, "OPTIONS"),
            (EXT_ENVIRONMENT_CAP, "OPTIONS"),
        ] {
            let answer = caps
                .handle(request(name, method, "parcelid=1", VIEWER, Vec::new()))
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

        // The cell the query named a parcel is still the cell it was seeded
        // with. It is read through the frame thread because
        // `TerrainFrame::parcels()` answers the **load-time** map an edit never
        // moves and would hold the seeded cell whatever the three verbs did.
        let hold = seated(&frame, VIEWER).await;
        let facts = frame
            .environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1))
            .expect("a running frame")
            .wait()
            .await
            .expect("the frame answered");
        let environment = facts
            .parcel_environment
            .expect("the cell the three verbs left behind");
        let (recorded, _) = recorded_bytes(
            "cap ",
            &[("cell", "single"), ("region", REGION_TEXT), ("parcel", "1")],
        );
        assert_eq!(
            to_xml(&environment.to_cap_bytes(REGION, 1)),
            recorded,
            "the three verbs stored nothing on the parcel"
        );
        drop(hold);
    }

    /// `SetExtEnvironmentSettings` 508-674 on the region arm, over both verbs
    /// 394-397 routes to it: the map the rig recorded for this very write goes
    /// in, 665-673's `success` comes out, and the module's slot afterwards holds
    /// the tree the rig recorded for the mutation. 559 seeds the slot and 619
    /// stores it, and the row is written because the cap holds an
    /// [`ObjectStore`].
    #[tokio::test]
    async fn the_extended_setter_stores_the_recorded_environment_on_the_region_arm() {
        let (dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = wired(frame, Some(store_in(&dir)), gate_for(VIEWER), environment);
        let (body, _) = recorded_bytes("setmap ", &[("cell", "single")]);
        for method in ["PUT", "POST"] {
            let before = slot(&caps).await.to_osd();
            let answer = caps
                .handle(request(
                    EXT_ENVIRONMENT_CAP,
                    method,
                    "",
                    VIEWER,
                    body.clone(),
                ))
                .await;
            assert_eq!(
                answer.status,
                StatusCode::OK,
                "{method}: 652-653 answers 200, not the 405 the review found"
            );
            assert_eq!(answer.body, PIN_EXT_SUCCESS, "{method}: 665-673");
            assert_stored(
                &before,
                &slot(&caps).await,
                "storeosd ",
                &[("input", "setmap"), ("cell", "single")],
                &format!("{method}: the region arm's write"),
            );
        }
        drop(hold);
    }

    /// 619 with the store the region has, which is the arm's whole point: 238's
    /// write lands in the row and 239's assignment fills the module's slot from
    /// the object the handler built rather than from one it read back. The row is
    /// read through a second pool on the same file, because the handler closed
    /// its own as [`ObjectStore`] hands it over.
    #[tokio::test]
    async fn the_extended_setter_region_arm_writes_the_row_when_a_store_is_configured() {
        let (_dir, environment) = loaded_cell_module().await;
        let store = store_in(&_dir);
        let connection = store.connection.clone();
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = wired(frame, Some(store), gate_for(VIEWER), environment);
        let (body, _) = recorded_bytes("setmap ", &[("cell", "single")]);
        let answer = caps
            .handle(request(EXT_ENVIRONMENT_CAP, "PUT", "", VIEWER, body))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "PUT: 652-653");
        assert_eq!(answer.body, PIN_EXT_SUCCESS, "PUT: 665-673");
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .expect("the store the handler wrote opens");
        let row = load_region_environment(&pool, REGION)
            .await
            .expect("the row reads");
        pool.close().await;
        let stored = slot(&caps).await;
        assert!(
            !row.is_empty(),
            "238 wrote the row a region arm with a store owes"
        );
        assert_eq!(
            row,
            stored.to_osd_string(),
            "the row is the object 239 assigned, in the notation 238 serialises"
        );
        drop(hold);
    }

    /// 634-653, the array arm: a body that is an `OSDArray` rather than a map
    /// takes 636's **fresh** environment, so 638 replaces the region's rather
    /// than merging into it, and the answer is 646-653's early body — the one
    /// body of these two handlers that carries `messageID` and `regionID` and
    /// has no `fail_reason` key at all.
    #[tokio::test]
    async fn the_extended_setters_array_arm_replaces_the_region_environment() {
        let (dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = wired(frame, Some(store_in(&dir)), gate_for(VIEWER), environment);
        let (body, _) = recorded_bytes("setwl ", &[("cell", "single")]);
        let before = slot(&caps).await.to_osd();
        let answer = caps
            .handle(request(EXT_ENVIRONMENT_CAP, "PUT", "", VIEWER, body))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "PUT: 652-653");
        assert_eq!(answer.body, pin_ext_array_success(), "PUT: 646-653");
        assert_stored(
            &before,
            &slot(&caps).await,
            "storeosd ",
            &[("input", "setwl"), ("cell", "single")],
            "the array arm's write",
        );
        drop(hold);
    }

    /// `SetEnvironmentSettings` 721-807, the legacy POST: 776-779's fresh
    /// environment and the whole array into it, 781's refresh inside the store,
    /// and 796-806's block with `messageID`, `regionID` and `success` and no
    /// `fail_reason`.
    #[tokio::test]
    async fn the_settings_setter_stores_the_whole_array() {
        let (dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = wired(frame, Some(store_in(&dir)), gate_for(VIEWER), environment);
        let (body, _) = recorded_bytes("setwl ", &[("cell", "single")]);
        let before = slot(&caps).await.to_osd();
        let answer = caps
            .handle(request(ENVIRONMENT_SETTINGS_CAP, "POST", "", VIEWER, body))
            .await;
        assert_eq!(
            answer.status,
            StatusCode::OK,
            "POST: 806 answers 200, not the 405 the review found"
        );
        assert_eq!(answer.body, pin_region_outcome(true, None), "POST: 796-806");
        assert_stored(
            &before,
            &slot(&caps).await,
            "storeosd ",
            &[("input", "setwl"), ("cell", "single")],
            "the settings setter's write",
        );
        drop(hold);
    }

    /// 562-577 and 623-630, the parcel arm: 571's right is the parcel's own
    /// owner, 576 seeds from the cell the land channel holds with no estate gate
    /// in front of it, and 625 writes through the frame rather than through an
    /// [`ObjectStore`].
    ///
    /// The witness is the tree the rig recorded for this write and not the
    /// parcel's get body. The two differ on one key, `absorption_config[0]'s
    /// constant_term`, and the difference is the pin's own: 576 hands over the
    /// parsed cell and 615 runs `FromOSD` over the recorded map, whose sky
    /// reader takes `absorption_config[1]` into `abscoefA` a second time, so the
    /// stored cell carries the second coefficient and the cell the rig parsed
    /// from the column does not. The pin's own bug for it is
    /// [TB294](../../../docs/tranquillity-bugs/tb294-the-absorption-config-branch.md),
    /// filed by Q569a, and this test carries the measurement.
    #[tokio::test]
    async fn the_extended_setters_parcel_arm_stores_the_cell_the_rig_recorded() {
        let text = cell("single");
        let frame = frame_with(Some(cover_owned_by(&text, VIEWER)), true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = bound(Arc::clone(&frame));
        let (body, _) = recorded_bytes("setmap ", &[("cell", "single")]);
        let answer = caps
            .handle(request(
                EXT_ENVIRONMENT_CAP,
                "PUT",
                "parcelid=1",
                VIEWER,
                body,
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "PUT: 652-653");
        assert_eq!(answer.body, PIN_EXT_SUCCESS, "PUT: 665-673");
        let facts = frame
            .environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1))
            .expect("a running frame")
            .wait()
            .await
            .expect("the frame answered");
        let environment = facts.parcel_environment.expect("the cell the write stored");
        assert_stored(
            &cell_tree("single"),
            &environment,
            "storeosd ",
            &[("input", "setmap"), ("cell", "single")],
            "the parcel arm's write",
        );
        drop(hold);
    }

    /// 590-612's day-asset arm, and the one dependency [`bind_assets`] can leave
    /// out: an `environment` map carrying `day_asset` and no `day_cycle` reads
    /// 592's id and asks 593's asset service, which a region with none has. The
    /// pin cannot be in that state — `RegionLoaded` 137-142 disables the module
    /// and registers neither cap — so the answer is the 501 the unbound module
    /// gives and not one of 596-597's 404s, which need a service that answered.
    #[tokio::test]
    async fn the_day_asset_arm_answers_501_without_an_asset_service() {
        let (dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = wired(frame, Some(store_in(&dir)), gate_for(VIEWER), environment);
        let body = b"<llsd><map><key>environment</key><map><key>day_asset</key><string>\
                      00000000-0000-0000-0000-000000000000</string></map></map></llsd>"
            .to_vec();
        let answer = caps
            .handle(request(EXT_ENVIRONMENT_CAP, "PUT", "", VIEWER, body))
            .await;
        assert_eq!(
            answer.status,
            StatusCode::NOT_IMPLEMENTED,
            "the asset service is unbound"
        );
        assert!(answer.body.is_empty(), "the 501 carries no body");
        assert_stored_untouched(&caps, "the day-asset arm stored nothing").await;
        drop(hold);
    }

    /// The two day assets the arm below fetches, and the third id the mock serves
    /// nothing for. The pin's 593-601 reads `asset.Data` and tests no type code,
    /// so the mock's own code is not observable and 0 stands for it.
    const THROWING_ASSET: Uuid = Uuid::from_u128(0x569f_0000_0000_4000_8000_0000_0000_00aa);
    const WHOLE_ASSET: Uuid = Uuid::from_u128(0x569f_0000_0000_4000_8000_0000_0000_00bb);

    /// A `daycycle` whose one `frames` entry is a bare integer, so
    /// `ViewerDaycycle.cs` 202's `kvp.Value as OSDMap` answers null and 203
    /// dereferences it. That is 426's throw and the only one of 416-433's three
    /// branches: water and sky answer `false` from 144-151's and 169-176's own
    /// `try`/`catch`, and an unknown `type` falls out of the `if` chain.
    fn throwing_daycycle() -> Vec<u8> {
        b"<llsd><map><key>type</key><string>daycycle</string><key>frames</key>\
          <map><key>Dawn</key><integer>1</integer></map></map></llsd>"
            .to_vec()
    }

    /// A whole day cycle of the shape `ViewerDaycycle.cs` 192-304 admits: one
    /// water frame under `Dawn`, the document's own `name`, and one keyframe in
    /// `tracks[0]`, the four tracks after it left empty so 258's and 282's
    /// `track.Count > 0` add nothing to the sky's lists.
    fn whole_daycycle() -> Vec<u8> {
        b"<llsd><map><key>type</key><string>daycycle</string>\
          <key>frames</key><map><key>Dawn</key><map><key>type</key><string>water</string>\
          <key>scale_above</key><real>0.75</real></map></map>\
          <key>name</key><string>AssetCycle</string>\
          <key>tracks</key><array><array><map><key>key_keyframe</key><real>0.25</real>\
          <key>key_name</key><string>Dawn</string></map></array>\
          <array></array><array></array><array></array><array></array></array>\
          </map></llsd>"
            .to_vec()
    }

    /// The mock asset service the `notecard_drive` and `region_scripts` tests
    /// build, over both ids above and one document each. Every other id is a 404,
    /// which 594-597 would answer as its own.
    async fn mock_day_asset_server(documents: Vec<(Uuid, Vec<u8>)>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let served = Arc::new(documents);
        let app = axum::Router::new().route(
            "/assets/{id}",
            axum::routing::get(
                move |axum::extract::Path(id): axum::extract::Path<String>| {
                    let served = Arc::clone(&served);
                    async move {
                        let Ok(asset) = Uuid::parse_str(&id) else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        let Some(data) = served
                            .iter()
                            .find(|(held, _)| *held == asset)
                            .map(|(_, data)| data)
                        else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        let asset = ferroan_services::Asset {
                            id: asset,
                            name: "day".to_owned(),
                            description: String::new(),
                            type_code: 0,
                            local: false,
                            temporary: false,
                            creator_id: Uuid::nil().to_string(),
                            flags: 0,
                            data: data.clone(),
                            upload_attempts: 0,
                        };
                        (
                            axum::http::StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "text/xml")],
                            ferroan_services::encode_asset(&asset),
                        )
                            .into_response()
                    }
                },
            ),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        base
    }

    fn asset_client(base: &str) -> AssetClient {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        AssetClient::new(base, http).unwrap()
    }

    /// The body 584-590 routes to the day-asset arm: an `environment` map
    /// carrying `day_asset` and no `day_cycle`, with the `day_name` 602-606 reads.
    fn day_asset_request(id: Uuid, day_name: &str) -> CapExchange {
        let body = format!(
            "<llsd><map><key>environment</key><map><key>day_asset</key><string>{id}</string>\
             <key>day_name</key><string>{day_name}</string></map></map></llsd>"
        );
        request(EXT_ENVIRONMENT_CAP, "PUT", "", VIEWER, body.into_bytes())
    }

    /// [`day_asset_request`] with the id in a `<uuid>` element rather than a
    /// `<string>` one, which `ferroan-llsd`'s reader builds a [`Llsd::Uuid`]
    /// from and 592's untyped `AsString` renders back to the dashed id.
    fn day_asset_uuid_request(id: Uuid, day_name: &str) -> CapExchange {
        let body = format!(
            "<llsd><map><key>environment</key><map><key>day_asset</key><uuid>{id}</uuid>\
             <key>day_name</key><string>{day_name}</string></map></map></llsd>"
        );
        request(EXT_ENVIRONMENT_CAP, "PUT", "", VIEWER, body.into_bytes())
    }

    /// 604-611's third 404, and the one the review found: an asset that parses and
    /// whose `daycycle` read throws. `ViewerEnvironment.cs` 426 lets the throw out
    /// of `FromOSD`, 608's catch answers 404 at 610 and `return`s at 611 — before
    /// 619's store — so the environment the request named is the one that stays.
    /// The port copies before it reads, so a 404 here leaves the slot as it was
    /// and does not reproduce the pin's in-place wipe of the live object.
    ///
    /// The second half is the contrast that makes the first a claim about the
    /// throw and not about the arm: the same service serving a whole day cycle
    /// answers 200 and stores, so the 404 is what the `Err` buys and not what any
    /// day asset buys. 425's fresh cycle is why the stored one is the asset's and
    /// not the seed's, and 435-436's rename is why it carries the request's own
    /// `day_name` and not the document's.
    #[tokio::test]
    async fn the_day_asset_arm_answers_404_when_the_daycycle_read_throws() {
        let (dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let base = mock_day_asset_server(vec![
            (THROWING_ASSET, throwing_daycycle()),
            (WHOLE_ASSET, whole_daycycle()),
        ])
        .await;
        let caps = wired_with_assets(
            frame,
            Some(store_in(&dir)),
            gate_for(VIEWER),
            environment,
            Some(asset_client(&base)),
        );

        let answer = caps.handle(day_asset_request(THROWING_ASSET, "Dawn")).await;
        assert_eq!(
            answer.status,
            StatusCode::NOT_FOUND,
            "PUT: 610-611 answers 404 for the throw 426 lets reach 608"
        );
        assert!(answer.body.is_empty(), "PUT: the catch sets no body");
        assert_stored_untouched(&caps, "the throw stored nothing").await;

        let answer = caps.handle(day_asset_request(WHOLE_ASSET, "Dawn")).await;
        assert_eq!(answer.status, StatusCode::OK, "PUT: 652-653");
        assert_eq!(answer.body, PIN_EXT_SUCCESS, "PUT: 665-673");
        let stored = slot(&caps).await.to_osd();
        let cycle = stored
            .as_map()
            .and_then(|map| map.get("day_cycle"))
            .and_then(Llsd::as_map)
            .unwrap_or_else(|| panic!("the stored environment is a day cycle"));
        assert_eq!(
            cycle.get("name"),
            Some(&Llsd::String("Dawn".to_owned())),
            "435-436 renamed the cycle to the request's own day_name, not the \
             document's AssetCycle"
        );
        let frames = cycle
            .get("frames")
            .and_then(Llsd::as_map)
            .unwrap_or_else(|| panic!("the stored cycle holds frames"));
        assert_eq!(
            frames.len(),
            1,
            "425 replaced the seed's cycle with the asset's"
        );
        assert!(
            frames.contains_key("Dawn"),
            "the frame the asset named is the one held, and the seed's `dawn` is not"
        );
        drop(hold);
    }

    /// 592's untyped read end to end, and the divergence the review's last NIT
    /// named. A `<uuid>` `day_asset` element renders through
    /// [`Llsd::to_osd_string`] to the dashed id 593 fetches, so the arm answers
    /// what `the_day_asset_arm_answers_404_when_the_daycycle_read_throws`'s
    /// second half answers for the same asset in a `<string>` element: 652-653's
    /// 200 and 665-673's body, and the asset's own cycle stored under the
    /// request's name. 603's `is OSDString` is `day_name`'s test and not 592's,
    /// and `as_text` at 592 took 594-600's miss for an asset the pin serves.
    ///
    /// The second request is the other half, and the guard against widening the
    /// wrong read: the same asset with the name in a `<uuid>` element stores the
    /// document's own `AssetCycle`, because 603 types it as not-a-string, 606
    /// hands `FromAssetOSD` the `null` and 435-436 declines to rename for it. A
    /// read that rendered every variant would put the uuid's text in `Cycle.Name`
    /// and redden there.
    #[tokio::test]
    async fn the_day_asset_arm_fetches_a_uuid_element_as_it_fetches_a_string() {
        let (dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let base = mock_day_asset_server(vec![(WHOLE_ASSET, whole_daycycle())]).await;
        let caps = wired_with_assets(
            frame,
            Some(store_in(&dir)),
            gate_for(VIEWER),
            environment,
            Some(asset_client(&base)),
        );

        let answer = caps
            .handle(day_asset_uuid_request(WHOLE_ASSET, "Dawn"))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "PUT: 652-653");
        assert_eq!(answer.body, PIN_EXT_SUCCESS, "PUT: 665-673");
        let stored = slot(&caps).await.to_osd();
        let cycle = stored
            .as_map()
            .and_then(|map| map.get("day_cycle"))
            .and_then(Llsd::as_map)
            .unwrap_or_else(|| panic!("the stored environment is a day cycle"));
        assert_eq!(
            cycle.get("name"),
            Some(&Llsd::String("Dawn".to_owned())),
            "435-436 renamed the cycle to the request's own day_name, so 593 \
             fetched the id 592's element rendered"
        );

        let body = format!(
            "<llsd><map><key>environment</key><map><key>day_asset</key>\
             <uuid>{WHOLE_ASSET}</uuid><key>day_name</key>\
             <uuid>00000000-0000-0000-0000-000000000001</uuid></map></map></llsd>"
        );
        let answer = caps
            .handle(request(
                EXT_ENVIRONMENT_CAP,
                "PUT",
                "",
                VIEWER,
                body.into_bytes(),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "PUT: 652-653");
        let stored = slot(&caps).await.to_osd();
        let cycle = stored
            .as_map()
            .and_then(|map| map.get("day_cycle"))
            .and_then(Llsd::as_map)
            .unwrap_or_else(|| panic!("the stored environment is a day cycle"));
        assert_eq!(
            cycle.get("name"),
            Some(&Llsd::String("AssetCycle".to_owned())),
            "603 typed a uuid `day_name` as not-a-string, 606 handed the null \
             and 435-436 left the document's own name standing"
        );
        drop(hold);
    }

    /// A created NPC (Q628's `AddNpc`), which `ScenePresence.cs` 137 turns into
    /// `IsNPC` and which is a **root** presence, so the child half of the
    /// predicate does not reach it and `PresenceType::Npc` is the disjunct that
    /// does.
    const NPC: Uuid = Uuid::from_u128(0x569f_0000_0000_4000_8000_0000_0000_0003);

    /// 518's and 736's second and third disjuncts end to end, over presences the
    /// map holds. `MakeChildAgent` (1789) downgrades the root the login seated
    /// and the create seats a root NPC, so neither is the missing entry 461 and
    /// 683 do refuse: both are admitted to a get and refused by a setter, which
    /// is the split the pin's own two tests make.
    ///
    /// The settings half needs the gate to admit each agent, because 729's estate
    /// command runs before 735 — so the NPC is the owner and the viewer its
    /// manager — while the extended half needs none, 518 being first. Neither
    /// setter stores on the way past, which is the whole of 521's `goto` and
    /// 739's `return`, and each answer is the one its null-presence twin already
    /// carries: 520-521's message on a 200, and the bodyless 404.
    #[tokio::test]
    async fn a_child_agent_and_an_npc_are_refused_by_both_setters_and_store_nothing() {
        let (dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        frame
            .create_npc(ferroan_scene::npc::NpcCreate {
                agent_id: Some(NPC),
                first_name: "Seam".to_owned(),
                last_name: "Npc".to_owned(),
                position: [128.0, 128.0, 25.0],
                owner: VIEWER,
                sense_as_agent: false,
                group_title: String::new(),
                group_id: Uuid::nil(),
                appearance: ferroan_scene::npc::NpcAppearance {
                    outfit: Default::default(),
                    visual_params: vec![7, 7],
                    texture: vec![8],
                    height: 1.9,
                    hover: 0.0,
                },
            })
            .expect("a running frame takes the create")
            .wait()
            .await
            .expect("the frame answered")
            .expect("the shipped [NPC] section leaves the module on and the cap at 40");
        // 1789: the same session's root, downgraded.
        frame.make_child(VIEWER).unwrap().wait().await.unwrap();
        let caps = wired(
            Arc::clone(&frame),
            Some(store_in(&dir)),
            gate_holding(NPC, &[VIEWER]),
            environment,
        );
        let (extended, _) = recorded_bytes("setmap ", &[("cell", "single")]);
        let (settings, _) = recorded_bytes("setwl ", &[("cell", "single")]);

        for agent in [VIEWER, NPC] {
            let answer = caps
                .handle(request(
                    EXT_ENVIRONMENT_CAP,
                    "PUT",
                    "",
                    agent,
                    extended.clone(),
                ))
                .await;
            assert_eq!(
                answer.status,
                StatusCode::OK,
                "{agent} PUT: 652-653 and 673"
            );
            assert_eq!(
                answer.body,
                pin_ext_failure(COULD_NOT_LOCATE),
                "{agent} PUT: 518 refuses a child agent and an NPC and 520-521 carries this"
            );

            let answer = caps
                .handle(request(
                    ENVIRONMENT_SETTINGS_CAP,
                    "POST",
                    "",
                    agent,
                    settings.clone(),
                ))
                .await;
            assert_eq!(
                answer.status,
                StatusCode::NOT_FOUND,
                "{agent} POST: 738 answers 404 and 739's return leaves 796-806 unrun"
            );
            assert!(answer.body.is_empty(), "{agent} POST: no body on a 404");
        }
        assert_stored_untouched(&caps, "neither setter stored").await;
        drop(hold);
    }

    /// 518-574 and 656-673: every refusal the extended setter can reach is a 200
    /// with 665-673's body and the message the pin's own `goto Error` set before
    /// it, and none of them stores. The order is the pin's — the presence at 518,
    /// then the two query reads at 524-546, then the arm's own 554 or 571 — and
    /// the body is the same for all of them, which is why 543's `Open` arm is
    /// unreachable and carries the initialiser's message.
    #[tokio::test]
    async fn the_extended_setters_refusals_are_200_with_the_pins_message() {
        let text = cell("single");
        let frame = frame_with(Some(cover(&text)), true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = bound(Arc::clone(&frame));
        let (body, _) = recorded_bytes("setmap ", &[("cell", "single")]);
        // 571's right test over `cover`, whose parcel belongs to the region and
        // not to the viewer: the frame answers `Right`, and 573's message is the
        // one refusal of the two arms the estate gate cannot produce. 589's null
        // `evmap` throws at 590 and 656 catches it, so the seventh case carries
        // 662's message and not a `COULD_NOT_PROCESS` of its own.
        let threw = threw_ext(TEST_REGION);
        let cases: &[(Uuid, &str, &str, Vec<u8>, &str)] = &[
            (STRANGER, "PUT", "", body.clone(), COULD_NOT_LOCATE),
            (VIEWER, "PUT", "parcelid=zz", body.clone(), FAILED_TO_DECODE),
            (
                VIEWER,
                "PUT",
                "trackno=0",
                body.clone(),
                TRACK_NOT_SUPPORTED,
            ),
            (VIEWER, "PUT", "parcelid=99", body.clone(), NO_PARCEL),
            (VIEWER, "PUT", "parcelid=1", body.clone(), NO_PARCEL_RIGHT),
            (
                VIEWER,
                "PUT",
                "",
                b"<llsd><map><key>other</key></map></llsd>".to_vec(),
                COULD_NOT_PROCESS,
            ),
            (
                VIEWER,
                "PUT",
                "",
                b"<llsd><map><key>environment</key><integer>1</integer></map></llsd>".to_vec(),
                threw.as_str(),
            ),
            (VIEWER, "PUT", "", b"not llsd".to_vec(), COULD_NOT_PROCESS),
        ];
        for (agent, method, query, body, message) in cases {
            let answer = caps
                .handle(request(
                    EXT_ENVIRONMENT_CAP,
                    method,
                    query,
                    *agent,
                    body.clone(),
                ))
                .await;
            assert_eq!(
                answer.status,
                StatusCode::OK,
                "{agent} {method} {query:?}: 652-653 and 673"
            );
            assert_eq!(
                answer.body,
                pin_ext_failure(message),
                "{agent} {method} {query:?}: 665-673 carries {message:?}"
            );
        }
        drop(hold);
    }

    /// 764-792's `EscapeToXML` over 662's `String.Format`: the one response body
    /// any test in this file compares that carries a character the pin
    /// substitutes for, and the reason the five arms are witnessed and not only
    /// cited. Every `message` and `fail_reason` the tests above compare is one of
    /// the eight strings the two setters write, or 662's, 772's and 793's over
    /// `TEST_REGION`, and neither the eight nor `Q569f seam` carries `<`, `>`,
    /// `&`, `"`, `\` or `'`, so without this case `push_escaped` is an identity
    /// function over every byte any other test asserts and a swap of any one
    /// arm's entity reddens nothing else.
    ///
    /// The expected body is written out from the pin's own arms and not from
    /// `push_escaped`, which is the function under test: `<` at 772-773, `>` at
    /// 775-776, `&` at 778-779, `"` at 781-782 and `\` at 784-785, whose entity
    /// is `&apos;` and not what that entity names, so a viewer reads a backslash
    /// back as an apostrophe on both sides and the port writes the pin's bytes
    /// and does not correct it. `'` has no case, so 787-788's `default` passes it
    /// through and a bare apostrophe is legal XML character data.
    ///
    /// The case is 656's catch and not one of the extended setter's `goto
    /// Error` refusals at 521, 531, 539, 545, 557, 568 and 574, each of which
    /// writes one of the eight verbatim strings the two setters share: 589's
    /// `env as OSDMap` is null for the integer value this body carries, 590
    /// dereferences it, and the throw lands in 656 and falls to 665's `Error:`.
    /// Three bodies in the module interpolate a region name into what they
    /// write — 662 here and 772's and 793's in the other setter — and the
    /// region name is the only part of any of them that is not the pin's own
    /// text.
    #[tokio::test]
    async fn the_extended_setter_writes_the_five_substitutions_the_pin_makes() {
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let name = "A<B>C&D\"E\\F'G";
        let caps = Arc::new(EnvironmentCaps::new(
            Some(Arc::clone(&frame)),
            None,
            name.to_string(),
        ));
        caps.bind(
            registry(VIEWER),
            Arc::new(tokio::sync::Mutex::new(module())),
        );
        caps.bind_gate(gate_for(VIEWER));
        caps.bind_assets(None);
        let answer = caps
            .handle(request(
                EXT_ENVIRONMENT_CAP,
                "PUT",
                "",
                VIEWER,
                b"<llsd><map><key>environment</key><integer>1</integer></map></llsd>".to_vec(),
            ))
            .await;
        // 662's format over the name above, then 764-792 over that.
        let escaped = "ExtEnvironment Set for region A&lt;B&gt;C&amp;D&quot;E&apos;F'G \
                       has failed, settings not saved.";
        assert_eq!(answer.status, StatusCode::OK, "673");
        assert_eq!(
            answer.body,
            format!(
                "<llsd><map><key>success</key><boolean>0</boolean>\
                 <key>message</key><string>{escaped}</string></map></llsd>"
            )
            .into_bytes(),
            "665-673 over 764-792"
        );
        drop(hold);
    }

    /// 554 with a gate that refuses: the region arm's one refusal the frame
    /// cannot make on its own, and the reason `bind_gate` documents an unbound
    /// gate as a 501 rather than a right the cap cannot check.
    #[tokio::test]
    async fn the_extended_setter_region_arm_answers_the_pins_estate_refusal() {
        let (_dir, environment) = loaded_cell_module().await;
        let frame = frame_with(None, true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = wired(frame, None, gate_for(STRANGER), environment);
        let (body, _) = recorded_bytes("setmap ", &[("cell", "single")]);
        let answer = caps
            .handle(request(EXT_ENVIRONMENT_CAP, "PUT", "", VIEWER, body))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "PUT: 673");
        assert_eq!(
            answer.body,
            pin_ext_failure(INSUFFICIENT_ESTATE),
            "556: the estate command the agent does not hold"
        );
        drop(hold);
    }

    /// 729-753 and 796-806, `SetEnvironmentSettings`' four refusals. Its gate
    /// order is the extended setter's turned round at the front — the estate
    /// command at 729 before the presence at 735 — so an agent with no right and
    /// no presence is told about the right here and about the avatar at 520
    /// there, and that order is observable. 736-740's 404 is the one refusal of
    /// either setter that carries no body, because its `return` leaves 796-806
    /// unrun.
    #[tokio::test]
    async fn the_settings_setters_refusals_keep_the_pins_order_and_its_404() {
        let text = cell("single");
        let frame = frame_with(Some(cover_owned_by(&text, VIEWER)), true).await;
        let hold = seated(&frame, VIEWER).await;
        let caps = bound(Arc::clone(&frame));
        let (body, _) = recorded_bytes("setwl ", &[("cell", "single")]);

        // 729 before 735: a stranger with no estate command is told about the
        // command and not about the avatar, which is the opposite of 520's order.
        let stranger = caps
            .handle(request(
                ENVIRONMENT_SETTINGS_CAP,
                "POST",
                "",
                STRANGER,
                body.clone(),
            ))
            .await;
        assert_eq!(stranger.status, StatusCode::OK, "POST: 806");
        assert_eq!(
            stranger.body,
            pin_region_outcome(false, Some(INSUFFICIENT_ESTATE)),
            "731: the estate command the agent does not hold"
        );

        // 748-752: the parcel the seated viewer stands on carries a cell of its
        // own, so the region's cannot be written under it.
        let seated_answer = caps
            .handle(request(
                ENVIRONMENT_SETTINGS_CAP,
                "POST",
                "",
                VIEWER,
                body.clone(),
            ))
            .await;
        assert_eq!(seated_answer.status, StatusCode::OK, "POST: 806");
        assert_eq!(
            seated_answer.body,
            pin_region_outcome(false, Some(PARCEL_HAS_CELL)),
            "751: the parcel's own environment"
        );

        // 767-773: a body that is not the array a WindLight setting is, over a
        // region whose parcel holds no cell so that 748-752 does not answer
        // first. 758-766's ENV-1 note is why this is one path and not two —
        // `Deserialize` answers `OSDType.Unknown` for a body that is not LLSD at
        // all, so the pin's `env.Type` distinction at 771 survives only in its
        // log line.
        let plain = frame_with(None, true).await;
        let plain_hold = seated(&plain, VIEWER).await;
        let open = bound(Arc::clone(&plain));
        for body in [
            b"<llsd><map><key>success</key></map></llsd>".to_vec(),
            b"not llsd".to_vec(),
        ] {
            let answer = open
                .handle(request(
                    ENVIRONMENT_SETTINGS_CAP,
                    "POST",
                    "",
                    VIEWER,
                    body.clone(),
                ))
                .await;
            assert_eq!(answer.status, StatusCode::OK, "POST: 806");
            assert_eq!(
                answer.body,
                pin_region_outcome(false, Some(&wrong_format(TEST_REGION))),
                "772: the body was not an array"
            );
        }
        drop(plain_hold);

        // 736-740: a viewer the frame has no presence for, and the one refusal
        // that is not a 200.
        let bare = frame_with(None, true).await;
        let unseated = wired(bare, None, gate_for(VIEWER), module());
        let answer = unseated
            .handle(request(ENVIRONMENT_SETTINGS_CAP, "POST", "", VIEWER, body))
            .await;
        assert_eq!(
            answer.status,
            StatusCode::NOT_FOUND,
            "POST: 738 answers 404 and 739's return leaves 796-806 unrun"
        );
        assert!(answer.body.is_empty(), "POST: no body on a 404");
        drop(hold);
    }

    /// The module's region slot, read through the runtime `bind` installed, for
    /// the two assertions a stored write owes: what it held before and what it
    /// holds after.
    async fn slot(caps: &Arc<EnvironmentCaps>) -> ViewerEnvironment {
        caps.runtime
            .get()
            .expect("the cap was bound")
            .environment
            .lock()
            .await
            .region_environment()
            .expect("the module's region slot")
            .clone()
    }

    /// The slot is still what it was: a refusal at 518-574 or at 593's fetch is
    /// a `goto Error` that jumps over 619's store, and a handler that wrote
    /// before it refused would leave a half-written environment behind.
    async fn assert_stored_untouched(caps: &Arc<EnvironmentCaps>, what: &str) {
        let stored = slot(caps).await;
        let (want, _) = recorded_bytes("osd ", &[("cell", "single")]);
        assert_eq!(
            to_xml(&stored.to_osd()),
            want,
            "{what}: the slot still holds the loaded cell"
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
        let unbound = Arc::new(EnvironmentCaps::new(
            Some(frame),
            None,
            TEST_REGION.to_string(),
        ));
        let bare = Arc::new(EnvironmentCaps::new(None, None, TEST_REGION.to_string()));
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
        let caps = Arc::new(EnvironmentCaps::new(
            Some(Arc::clone(&frame)),
            None,
            TEST_REGION.to_string(),
        ));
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
        let caps = Arc::new(EnvironmentCaps::new(
            Some(Arc::clone(&frame)),
            None,
            TEST_REGION.to_string(),
        ));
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
        let caps = Arc::new(EnvironmentCaps::new(
            Some(Arc::clone(&frame)),
            Some(store),
            TEST_REGION.to_string(),
        ));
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
        let caps = Arc::new(EnvironmentCaps::new(
            Some(Arc::clone(&frame)),
            Some(broken),
            TEST_REGION.to_string(),
        ));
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
    /// setters are the handlers that decide a right (554, 571 and 729) and this
    /// row ports both;
    /// [TB449](../../../docs/tranquillity-bugs/tb449-the-delete-checks-no-right.md)
    /// is the delete's own row, and `docs/found/Q569f.md` records what the
    /// absence of a gate means.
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
        let caps = Arc::new(EnvironmentCaps::new(
            Some(Arc::clone(&frame)),
            None,
            TEST_REGION.to_string(),
        ));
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
        let caps = Arc::new(EnvironmentCaps::new(
            Some(Arc::clone(&frame)),
            None,
            TEST_REGION.to_string(),
        ));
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
