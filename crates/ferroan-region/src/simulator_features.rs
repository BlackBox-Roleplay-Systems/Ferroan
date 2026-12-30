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
//   Source/OpenSim.Region.ClientStack.LindenCaps/SimulatorFeaturesModule.cs
//     (`RegisterCaps` 232–246, `HandleSimulatorFeaturesRequest` 318–358,
//      `Replace` 442–448)
//   Source/OpenSim.Capabilities/Caps.cs (`CapsFlags.TPBR`)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `SimulatorFeatures` capability: the one door a viewer reads the region's
//! feature list through (Q918, the phase 6 plan's P6.47).
//!
//! `RegisterCaps` (232–246) puts one `SimpleStreamHandler` on the name at a
//! path minted from `UUID.Random()`, and the handler behind it (318–358)
//! answers a GET with the region's whole feature map serialised by
//! `OSDParser.SerializeLLSDXmlToBytes` and any other method with a 404 and no
//! body. The map is [`SimulatorFeatures`], the store this row widened, and the
//! serialiser is [`ferroan_llsd::to_xml`], which is the entry point the pin
//! names (docs/found/Q608.md records that this module uses
//! `SerializeLLSDXmlToBytes` and not `SerializeLLSDXmlString`, so an empty
//! element is `<integer></integer>` and not `<integer />`).
//!
//! The handler sets no content type, so the pin's HTTP layer writes
//! `HttpResponse.DefaultContentType` beside the body as it does for every caps
//! answer that names none (`OSHttpServer/HttpResponse.cs` 10; the caps capture
//! manifest records the same value for every answer in
//! `fixtures/caps/manifest.json`).
//!
//! Three legs of the pin's handler have no Ferroan source and are recorded
//! rather than ported:
//!
//! - The `OnSimulatorFeaturesRequest` invocation list (345–353), which every
//!   delegate edits the reply's copy under, is empty here. All four subscribers
//!   at the pin are in `OpenSim.Region.OptionalModules` —
//!   `DTLNSLMoneyModule.cs` 660, `GodNamesModule.cs` 122, `SpecialUIModule.cs`
//!   96 and `CameraOnlyModeModule.cs` 102, with `MaterialsModule.cs` 121 and
//!   `DynamicMenuModule.cs` 99 beside them — and none of those modules is
//!   ported. The one optional-module subscriber Ferroan does carry,
//!   `SampleMoneyModule.cs` 183, takes the module's *store* and publishes
//!   through `AddOpenSimExtraFeature`, which is
//!   [`SimulatorFeatures::add_open_sim_extra_feature`] and not this hook.
//! - `GetGridExtraFeatures` (378–440) fills `OpenSimExtras` from
//!   `scene.GridService.GetExtraFeatures()` and writes `SceneGridInfo`;
//!   Ferroan's region holds no `SceneGridInfo` and does not read a grid's extra
//!   features (docs/found/Q709.md), and the phase 6 plan's P6.28 keeps
//!   `search-server-url` on the scene's own grid info. So the grid's keys
//!   reach the map only from a module that publishes them.
//! - The script-syntax leg (`ReadScriptSyntax` 450–493, the `LSLSyntaxId`
//!   feature at 184–185 and the second cap at 241–245) is the phase 6 plan's
//!   question 11 and waits for a later block.
//!
//! Two of the pin's casts are refusals here rather than faults. 337–343 casts
//! `OpenSimExtras` to `OSDMap` and calls `AsString()` on `destination-guide-url`
//! without a test, so a map holding either the wrong variant throws inside the
//! handler and the HTTP layer answers 500; nothing Ferroan writes can produce
//! either, because [`SimulatorFeatures::add_open_sim_extra_feature`] creates a
//! map and the region's one production publisher writes a string, so both legs
//! read as absent. The same is true of a value the pin's `TryGetValue` at 339
//! would not find.

use std::sync::{Arc, Mutex, OnceLock};

use axum::http::StatusCode;
use uuid::Uuid;

use ferroan_client::{CapAnswer, CapExchange, CapService, CapsRegistry};
use ferroan_llsd::{Llsd, Map, to_xml};
use ferroan_scene::features::{OPEN_SIM_EXTRAS, SimulatorFeatures};

/// `caps.RegisterSimpleHandler("SimulatorFeatures", ...)` (234), at the path
/// `"/" + UUID.Random()` (235).
///
/// The name is granted unconditionally, like `MapLayer`: the pin's
/// `[ClientStack.LindenCaps]` key `Cap_SimulatorFeatures` (`RegionServerDefaults.ini`
/// 965, set to the empty string) has **no reader** anywhere in the pin's own
/// source, so nothing in the configuration decides whether this cap is on and
/// `Initialise` (78–89) reads `[SimulatorFeatures]`, a different section, for
/// two booleans that reach the map and not the grant.
pub const SIMULATOR_FEATURES_CAP: &str = "SimulatorFeatures";

/// `HttpResponse.DefaultContentType` (`OSHttpServer/HttpResponse.cs` 10). The
/// handler sets only `RawBuffer` and `StatusCode` (356–357).
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";

/// `copy["PBRMaterialSwatchEnabled"]` (332), written only under the TPBR flag.
const PBR_MATERIAL_SWATCH_ENABLED: &str = "PBRMaterialSwatchEnabled";
/// `copy["PBRTerrainEnabled"]` (333), written with the one above.
const PBR_TERRAIN_ENABLED: &str = "PBRTerrainEnabled";

/// The extra feature the handler rewrites for the agent (339).
const DESTINATION_GUIDE_URL: &str = "destination-guide-url";
/// The token `Replace` (442–448) substitutes (341).
const USER_ID_PLACEHOLDER: &str = "[USERID]";

/// The reply bound, in bytes of the serialised document.
///
/// Ferroan's own guard and not the pin's: nothing at the pin bounds a
/// SimulatorFeatures reply, and the feature map itself carries no bound and no
/// limit id because that is the pin's shape (docs/decisions/D235). What this
/// bounds is the document one GET copies and writes, and the only thing that
/// can grow it is region code — the default set and the modules that publish
/// extras — so no bound here refuses an insertion the pin accepts. It reports
/// under `region.simulator-features-bytes`.
const MAX_REPLY_BYTES: usize = 2 * 1024 * 1024;

/// The two halves the handler needs, bound together once the region has both.
struct Source {
    features: Arc<Mutex<SimulatorFeatures>>,
    caps: CapsRegistry,
}

/// The region's `SimulatorFeatures` capability, for the caps chain.
#[derive(Default)]
pub struct SimulatorFeaturesCaps {
    source: OnceLock<Source>,
}

impl SimulatorFeaturesCaps {
    /// A service with nothing bound yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Point the handler at the region's feature store and at the registry that
    /// granted this name. Both arrive after construction, and in that order
    /// because neither exists when the caps chain is built: the registry is
    /// built *with* this service in its chain, and the store lives on the
    /// simulation state, which the registry precedes (`startup.rs`).
    /// A second call keeps the first.
    pub fn bind(&self, features: Arc<Mutex<SimulatorFeatures>>, caps: CapsRegistry) {
        let _ = self.source.set(Source { features, caps });
    }

    /// The caps chain's member, in the shape the other region cap modules take
    /// (`estate_access.rs`).
    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// `HandleSimulatorFeaturesRequest` (318–358), in the pin's order.
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != SIMULATOR_FEATURES_CAP {
            return CapAnswer::miss();
        }
        // 322–326: a method other than GET is a 404 with no body, compared
        // ordinally as the pin compares `request.HttpMethod`.
        if exchange.method != "GET" {
            return answer(StatusCode::NOT_FOUND, Vec::new());
        }
        // The pin holds `caps` as a parameter of the handler (318) and its
        // module holds `m_features`, so neither can be missing when a request
        // arrives. Ferroan builds the chain that holds this service before it
        // builds either, so an unbound service is a wiring fault and answers
        // the 501 the other unbound region caps answer rather than reading a
        // map or a flag it cannot reach.
        let Some(source) = self.source.get() else {
            return answer(StatusCode::NOT_IMPLEMENTED, Vec::new());
        };

        let mut copy = {
            let guard = source
                .features
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.deep_copy()
        };

        // 330–334: the two PBR keys are written on the copy and not on the
        // store, so a viewer that did not ask for terrain PBR never sees them
        // and the next viewer that does still gets them.
        if terrain_pbr(&source.caps, &exchange) {
            copy.insert(PBR_MATERIAL_SWATCH_ENABLED.to_owned(), Llsd::Boolean(true));
            copy.insert(PBR_TERRAIN_ENABLED.to_owned(), Llsd::Boolean(true));
        }

        // 336–343: the agent's own id into the destination guide, when the
        // region published one that expects it.
        replace_destination_guide_user(&mut copy, exchange.agent_id);

        // 345–353 is the invocation list the module doc above names as empty.

        let document = Llsd::Map(copy);
        let body = to_xml(&document);
        if body.len() > MAX_REPLY_BYTES {
            ferroan_diag::refuse(
                ferroan_diag::REGION_SIMULATOR_FEATURES_BYTES,
                ferroan_diag::Kind::Hard,
                MAX_REPLY_BYTES as u64,
                body.len() as u64,
                SIMULATOR_FEATURES_CAP,
            );
            return answer(StatusCode::BAD_REQUEST, Vec::new());
        }
        answer(StatusCode::OK, body)
    }
}

/// `CapsFlags.TPBR` for the registration this request came to (330), read off
/// the seed flags the caps registry stores per registration. The bit is set by
/// the seed names `VTPBR` and `VETPBR` (`crates/ferroan-client/src/caps.rs`),
/// and a request whose path no live registration holds — the pin's null `caps`
/// — has the pin's false.
///
/// By path and not by agent, because the pin's handler is a closure over the
/// `Caps` object `RegisterCaps` was handed (`SimulatorFeaturesModule.cs`
/// 232–238) and 330 reads *that* object's flags. One agent can hold two
/// registrations at once — a child reuse registers a second seed
/// (`crates/ferroan-region/src/simulation.rs` 1469) — and each carries its own
/// seed names, so an agent-keyed read answers a viewer that asked for terrain
/// PBR on the second seed with the first seed's flags and drops both keys.
fn terrain_pbr(registry: &CapsRegistry, exchange: &CapExchange) -> bool {
    registry
        .seed_flags_for_path(&exchange.path)
        .is_some_and(|flags| {
            flags
                .supports_terrain_pbr
                .load(std::sync::atomic::Ordering::Acquire)
        })
}

/// 337–343: `Replace(dgl.AsString(), "[USERID]", caps.AgentID.ToString())`,
/// and nothing at all when the map holds no `OpenSimExtras`, holds no
/// `destination-guide-url`, or holds a `destination-guide-url` that is not a
/// string. `Replace` (442–448) is the pin's own helper: an empty URL or one
/// that does not hold the token comes back unchanged, and otherwise every
/// occurrence is replaced.
fn replace_destination_guide_user(copy: &mut Map, agent: Uuid) {
    let Some(Llsd::Map(extras)) = copy.get_mut(OPEN_SIM_EXTRAS) else {
        return;
    };
    let Some(Llsd::String(url)) = extras.get_mut(DESTINATION_GUIDE_URL) else {
        return;
    };
    if url.is_empty() || !url.contains(USER_ID_PLACEHOLDER) {
        return;
    }
    *url = url.replace(USER_ID_PLACEHOLDER, &agent.hyphenated().to_string());
}

/// A caps answer the handler sets no content type on, so the pin's HTTP layer
/// writes [`DEFAULT_MIME`] beside it.
fn answer(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: DEFAULT_MIME.to_owned(),
        body,
        content_range: None,
    }
}
