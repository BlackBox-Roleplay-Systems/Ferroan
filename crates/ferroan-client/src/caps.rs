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

// Ported from BunchOfCaps/BunchOfCaps.cs (SeedCapRequest) and
// EventQueue/EventQueueGetModule.cs in Source/OpenSim.Region.ClientStack.LindenCaps,
// and Source/OpenSim.Framework.Servers.HttpServer/{BaseHttpServer,PollServiceHttpRequest}.cs,
// plus OSHttpServer/HttpResponse.cs there (default MIME and error connection close),
// OpenSim-NGC/OpenSim-Tranquillity @ 858321883f5487a5d192d36ea9d7b90fa468310c.
// ObjectAnimation and PBR seed negotiation follow BunchOfCaps.cs at
// KanikaBreed/OpenSim-Tranquillity @ c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// The no-handler content-type branch and the root dispatch follow
// BaseHttpServer.cs at KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Seed discovery and bounded long-poll queues for one accepted agent.
//! Seed method/type checks and OSD.AsString capability lookup follow C#.
//! Activation waiting and client-address checks remain unimplemented; registry
//! lifetime follows the accepted circuit. Empty polls hold 58 seconds then
//! return 502, while removal wakes them with 404. Event delivery advances one
//! id per batch. See event_queue for crossing-marker limitations and bounds.
//! An uploader path granted to one agent is answered for that agent. An
//! unmatched `/uuid` path is still that agent's only when one agent is registered.
//! A path nobody serves is answered by `BaseHttpServer`'s no-handler branch
//! for the request's content type (see `no_handler`); `/` is always 404. A
//! used uploader path takes the no-handler branch; a named cap's miss is 404.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::event_queue::{EventQueue, EventQueueError, PollReply};
use axum::Router;
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use ferroan_http::read_body;
use ferroan_llsd::{Llsd, from_xml, to_xml};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use uuid::Uuid;

const SEED_MIME: &str = "text/html;charset=UTF-8";

/// Inventory and asset bodies, including a mesh fee that carries the model.
/// A seed stays on the smaller limit below. A body past this is
/// `region.cap-body-bytes`.
const CAP_BODY_LIMIT: usize = 8 * 1024 * 1024;

/// A saved-item uploader path, granted by `UploaderRoutes::grant_save` (Q857).
///
/// The pin puts this limit on the handler rather than on the transport:
/// `SimpleBinaryHandler.Handle` takes the whole `InputStream` and answers a
/// bare 413 when its length is past `MaxDataSize`
/// (`SimpleBinaryHandler.cs` 103-107), which `UpdateItemAsset.cs` 131 sets to
/// 10000000 for both agent-inventory savers. The transport therefore has to
/// hand the handler a body **past** its own limit for the handler to be the one
/// that refuses it, so this backstop sits above the limit the cap answers and
/// above the 16 MiB the region's asset service accepts, which is where a saved
/// item's bytes go. A body past this is `region.save-body-bytes`; the cap's own
/// refusal at 10000000 is `region.save-upload-bytes`.
const SAVE_BODY_LIMIT: usize = 16 * 1024 * 1024;

/// The transport bound one granted path carries, and so the limit id a refusal
/// over it reports. The two bounds refuse at different points, so a readout has
/// to name the one that fired rather than one id for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BodyBound {
    /// [`CAP_BODY_LIMIT`], reported as `region.cap-body-bytes`. Every granted
    /// path but a saved item's, and the JSON-RPC POST at `/`.
    Cap,
    /// [`SAVE_BODY_LIMIT`], reported as `region.save-body-bytes`, on the
    /// uploader paths `UploaderRoutes::grant_save` opens.
    Save,
}

impl BodyBound {
    fn limit(self) -> usize {
        match self {
            BodyBound::Cap => CAP_BODY_LIMIT,
            BodyBound::Save => SAVE_BODY_LIMIT,
        }
    }

    fn id(self) -> &'static str {
        match self {
            BodyBound::Cap => ferroan_diag::REGION_CAP_BODY_BYTES,
            BodyBound::Save => ferroan_diag::REGION_SAVE_BODY_BYTES,
        }
    }
}

/// Where a granted capability is answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapTarget {
    /// A path on this region's HTTP listener, allocated when the agent is accepted.
    Local,
    /// Returned in the seed and not handled here.
    External(String),
}

/// Capabilities added beside `EventQueueGet`.
///
/// The seed includes a name only when the client asked for it. An empty set
/// leaves the existing seed and event queue unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapGrantSet {
    grants: Vec<(String, CapTarget)>,
}

impl CapGrantSet {
    pub fn grant(&mut self, name: impl Into<String>, target: CapTarget) {
        let name = name.into();
        if let Some(existing) = self.grants.iter_mut().find(|(found, _)| found == &name) {
            existing.1 = target;
        } else {
            self.grants.push((name, target));
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &CapTarget)> {
        self.grants
            .iter()
            .map(|(name, target)| (name.as_str(), target))
    }

    pub fn contains(&self, name: &str) -> bool {
        self.grants.iter().any(|(found, _)| found == name)
    }
}

/// One request for a local capability, including an uploader path.
#[derive(Clone)]
pub struct CapExchange {
    pub name: String,
    pub path: String,
    pub method: String,
    pub query: String,
    pub range: Option<String>,
    pub body: Vec<u8>,
    pub agent_id: Uuid,
    /// TCP peer of this request, when the listener recorded it.
    pub peer: Option<std::net::IpAddr>,
}

/// The region's answer. `handled: false` takes the no-handler branch.
pub struct CapAnswer {
    pub handled: bool,
    pub status: StatusCode,
    pub content_type: String,
    pub body: Vec<u8>,
    pub content_range: Option<String>,
}

impl CapAnswer {
    pub fn miss() -> Self {
        Self {
            handled: false,
            status: StatusCode::NOT_FOUND,
            content_type: SEED_MIME.to_owned(),
            body: Vec::new(),
            content_range: None,
        }
    }
}

/// Region handler for local capability paths.
pub type CapService =
    Arc<dyn Fn(CapExchange) -> Pin<Box<dyn Future<Output = CapAnswer> + Send>> + Send + Sync>;

/// Seed and poll bodies larger than this are refused. A seed is a short list
/// of capability names.
const SEED_BODY_LIMIT: usize = 64 * 1024;
/// Names in one seed POST. A viewer asks for well under this.
const MAX_SEED_NAMES: usize = 256;
/// One capability name. The bot's names are shorter.
const MAX_SEED_NAME_LEN: usize = 128;
/// Granted caps one agent may hold, counting the named seed caps and every
/// uploader path. Each uploader path stays until that upload is posted or its
/// 120 second timer fires. A further uploader path is refused.
const MAX_AGENT_CAPS: usize = 64;

/// Failure to bind the capability listener.
#[derive(Debug, thiserror::Error)]
pub enum CapsError {
    #[error("caps listen: {0}")]
    Bind(#[from] std::io::Error),
    #[error("invalid capability base URL or seed path")]
    InvalidAddress,
    #[error("this region already has an active capability session")]
    Occupied,
}

#[derive(Clone)]
struct GrantedCap {
    name: String,
    url: String,
    path: Option<String>,
    /// How many bytes the transport reads for this path before it refuses, and
    /// so which limit id that refusal reports. The pin carries the limit on the
    /// handler instead, so a path whose cap answers its own bound reads past
    /// `CAP_BODY_LIMIT` (`BodyBound::Save`).
    body_bound: BodyBound,
}

#[derive(Clone)]
struct CapsState {
    event_queue_url: String,
    queue: EventQueue,
    agent_id: Uuid,
    granted: Vec<GrantedCap>,
    /// `CapsFlags.SentSeeds`: set once a seed request has been answered.
    seeds_sent: Arc<AtomicBool>,
    object_animations: Arc<AtomicBool>,
    /// `CapsFlags.PBR`, set by `VTPBR`, `VETPBR` and `ModifyMaterialParams`
    /// (`BunchOfCaps.cs` 385-408). The material path reads this bit
    /// (docs/found/Q65c3b.md).
    supports_pbr: Arc<AtomicBool>,
    /// `CapsFlags.TPBR`, set by `VTPBR` on a 256 m region and by `VETPBR`
    /// only (`BunchOfCaps.cs` 385-397); `ModifyMaterialParams` sets `PBR`
    /// alone (406-408). The two terrain lines read this bit
    /// (`EstateManagementModule.cs` 640, `LLClientView.cs` 972 and
    /// 13776-13779, docs/found/Q621.md). Ferroan's regions are all
    /// 256 × 256, so the pin's size condition on `VTPBR` is always true
    /// here.
    supports_terrain_pbr: Arc<AtomicBool>,
    /// `CapsFlags.WLEnv`, set by the `EnvironmentSettings` seed name
    /// (`BunchOfCaps.cs` 400-402). The environment module's
    /// `WindlightRefresh` reads the bit through `GetViewerCaps`
    /// (`LLClientView.cs` 13767-13768) and posts the windlight-refresh
    /// event for a viewer that carries it (Q569d). The two names' cap
    /// handlers are P5.80f's and are not registered here: the bit is set
    /// from the name the viewer asked for, not from what the server
    /// registered (`BunchOfCaps.cs` 400-405).
    wl_env: Arc<AtomicBool>,
    /// `CapsFlags.AdvEnv`, set by the `ExtEnvironment` seed name
    /// (`BunchOfCaps.cs` 403-405), read the same way (Q569d).
    adv_env: Arc<AtomicBool>,
    /// `CapsFlags.ScriptEngineChoice` (`Caps.cs` 129-130), set by the
    /// `SetScriptEngine` seed name through `FlagForRequestedCap`
    /// (`BunchOfCaps.cs` 322-323), which the seed loop's `default:` arm applies
    /// (410). `LLClientView.WantsScriptEngines` (3719-3724) reads it off the
    /// viewer's caps and the `ScriptRunningReply` element carries the script's
    /// two engine fields only for a viewer that set it (Q846).
    script_engine_choice: Arc<AtomicBool>,
    /// `ViewerFlags.SentTPBR` (`IClientAPI.cs` 611): the bit
    /// `SendRegionHandshake` sets when it sends the PBR terrain detail
    /// (`LLClientView.cs` 972-982) and `GetViewerCaps` preserves across
    /// rebuilds (13783, docs/found/Q621.md). Ferroan's only send that
    /// carries the PBR set is the terrain write's fan-out, whose builder
    /// notes it (`ferroan-region`'s `light_share_push`); the login send
    /// passes `false` and stays classic, as Q621 records.
    sent_tpbr: Arc<AtomicBool>,
}

#[derive(Clone)]
struct RegisteredCaps {
    seed_path: String,
    events_path: String,
    state: CapsState,
}

/// One agent's generation-specific seed flags, as `CapsRegistry::seed_flags`
/// answers them for the region circuit. The two PBR flags are the pin's two
/// bits: `CapsFlags.PBR`, which `VTPBR`, `VETPBR` and `ModifyMaterialParams`
/// set and the material path reads, and `CapsFlags.TPBR`, which `VTPBR` on a
/// 256 m region and `VETPBR` set and the two terrain lines read
/// (`BunchOfCaps.cs` 385-408, `LLClientView.cs` 13771-13779,
/// docs/found/Q621.md). The two environment flags are the same mapping for
/// the light-share push: `CapsFlags.WLEnv` from `EnvironmentSettings` and
/// `CapsFlags.AdvEnv` from `ExtEnvironment` (`BunchOfCaps.cs` 400-405), read
/// by `GetViewerCaps` (13767-13770) in the environment module's refresh
/// branches (Q569d). `script_engine_choice` is the same mapping for a third
/// reader that is not a light-share push: `CapsFlags.ScriptEngineChoice` from
/// the `SetScriptEngine` seed name (`BunchOfCaps.cs` 322-323, 410), read by
/// `WantsScriptEngines` (`LLClientView.cs` 3719-3724) to decide whether a
/// `ScriptRunningReply` element carries the script's engines (Q846). It is not
/// folded into the viewer's word — `GetViewerCaps` (13760-13786) lists no such
/// `ViewerFlags` bit — so `light_share.rs`'s caps word does not carry it.
/// `sent_tpbr` is not a cap bit: it is the stored
/// `ViewerFlags.SentTPBR` bit `GetViewerCaps` preserves (13783), noted when
/// a handshake fan-out sends the PBR terrain set (`LLClientView.cs`
/// 972-982).
#[derive(Clone, Default)]
pub struct SeedFlags {
    /// `CapsFlags.SentSeeds`: set once a seed request has been answered.
    pub seeds_sent: Arc<AtomicBool>,
    /// `CapsFlags.ObjectAnim`, the `ObjectAnimation` seed name.
    pub object_animations: Arc<AtomicBool>,
    /// `CapsFlags.PBR` (docs/found/Q65c3b.md).
    pub supports_pbr: Arc<AtomicBool>,
    /// `CapsFlags.TPBR` (docs/found/Q621.md).
    pub supports_terrain_pbr: Arc<AtomicBool>,
    /// `CapsFlags.WLEnv`, the `EnvironmentSettings` seed name (Q569d).
    pub wl_env: Arc<AtomicBool>,
    /// `CapsFlags.AdvEnv`, the `ExtEnvironment` seed name (Q569d).
    pub adv_env: Arc<AtomicBool>,
    /// `CapsFlags.ScriptEngineChoice`, the `SetScriptEngine` seed name (Q846).
    pub script_engine_choice: Arc<AtomicBool>,
    /// `ViewerFlags.SentTPBR`, the stored bit `GetViewerCaps` preserves
    /// (Q569d).
    pub sent_tpbr: Arc<AtomicBool>,
}

/// One agent's capabilities on the region HTTP listener.
///
/// Registration uses the seed path supplied by Robust during CreateAgent.
/// The owning circuit removes the routes when the agent leaves. The existing
/// seed and event-queue behavior is shared with [`CapsServer`].
#[derive(Clone)]
pub struct CapsRegistry {
    base_url: String,
    active: Arc<Mutex<Vec<RegisteredCaps>>>,
    grants: CapGrantSet,
    service: Option<CapService>,
}

impl CapsRegistry {
    pub fn new(base_url: &str) -> Result<Self, CapsError> {
        let uri: axum::http::Uri = base_url.parse().map_err(|_| CapsError::InvalidAddress)?;
        if base_url.len() > 2048
            || !matches!(uri.scheme_str(), Some("http" | "https"))
            || uri.authority().is_none()
            || uri.path() != "/"
            || uri.query().is_some()
        {
            return Err(CapsError::InvalidAddress);
        }
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            active: Arc::new(Mutex::new(Vec::new())),
            grants: CapGrantSet::default(),
            service: None,
        })
    }

    /// Seed grants beyond `EventQueueGet`. Local names are answered by `service`.
    pub fn with_grants(
        base_url: &str,
        grants: CapGrantSet,
        service: Option<CapService>,
    ) -> Result<Self, CapsError> {
        let mut registry = Self::new(base_url)?;
        registry.grants = grants;
        registry.service = service;
        Ok(registry)
    }

    pub fn register(&self, seed_path: &str) -> Result<(), CapsError> {
        self.register_agent(seed_path, Uuid::nil())
    }

    pub fn register_agent(&self, seed_path: &str, agent_id: Uuid) -> Result<(), CapsError> {
        if seed_path.len() > 512
            || !seed_path.starts_with("/CAPS/")
            || !seed_path.ends_with("0000/")
            || !seed_path
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-'))
        {
            return Err(CapsError::InvalidAddress);
        }
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if active
            .iter()
            .any(|registered| registered.seed_path == seed_path)
        {
            return Err(CapsError::Occupied);
        }
        let events_path = format!("/CE/{}", Uuid::new_v4());
        let mut granted = Vec::new();
        for (name, target) in self.grants.iter() {
            if name.len() > MAX_SEED_NAME_LEN {
                continue;
            }
            match target {
                CapTarget::Local => {
                    let path = format!("/{}", Uuid::new_v4());
                    granted.push(GrantedCap {
                        name: name.to_owned(),
                        url: format!("{}{path}", self.base_url),
                        path: Some(path),
                        body_bound: BodyBound::Cap,
                    });
                }
                CapTarget::External(url) => {
                    if url.len() > 2048 {
                        continue;
                    }
                    granted.push(GrantedCap {
                        name: name.to_owned(),
                        url: url.clone(),
                        path: None,
                        body_bound: BodyBound::Cap,
                    });
                }
            }
        }
        active.push(RegisteredCaps {
            seed_path: seed_path.to_owned(),
            state: CapsState {
                event_queue_url: format!("{}{events_path}", self.base_url),
                queue: EventQueue::new(),
                agent_id,
                granted,
                seeds_sent: Arc::new(AtomicBool::new(false)),
                object_animations: Arc::default(),
                supports_pbr: Arc::default(),
                supports_terrain_pbr: Arc::default(),
                wl_env: Arc::default(),
                adv_env: Arc::default(),
                script_engine_choice: Arc::default(),
                sent_tpbr: Arc::default(),
            },
            events_path,
        });
        Ok(())
    }

    pub fn clear(&self) {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for registered in active.drain(..) {
            registered.state.queue.close();
        }
    }

    /// The flag a seed answer sets for this agent's registration
    /// (`CapsFlags.SentSeeds`). `None` when the agent has no seed here.
    pub fn seeds_sent(&self, agent_id: Uuid) -> Option<Arc<AtomicBool>> {
        self.seed_flags(agent_id).map(|flags| flags.seeds_sent)
    }

    /// The generation-specific seed flags for the region circuit: the **first**
    /// registration holding the agent.
    ///
    /// First is the right answer for a caller that asks about an agent and not
    /// about a request — the light-share push and the viewer-caps word both do —
    /// and the wrong one for a cap answering a request on a path, because a
    /// child reuse registers a second seed for the same agent
    /// (`crates/ferroan-region/src/simulation.rs` 1469) and the two registrations
    /// carry separate [`CapsState`] flags. A request reads the registration its
    /// own path belongs to, through [`seed_flags_for_path`](Self::seed_flags_for_path).
    pub fn seed_flags(&self, agent_id: Uuid) -> Option<SeedFlags> {
        self.active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .find(|registered| registered.state.agent_id == agent_id)
            .map(flags_of)
    }

    /// The seed flags of the one live registration that owns `path` — its seed
    /// path, its event-queue path, or one of the cap paths it granted.
    ///
    /// `SimulatorFeaturesModule.cs` 232–238 captures the registering `Caps`
    /// object in the handler's closure and 330 reads *that* object's
    /// `CapsFlags.TPBR`, so the flags a cap request reads belong to the
    /// registration the request came to and not to whichever registration the
    /// agent holds first. `register_agent` mints a distinct granted path per
    /// registration (`Uuid::new_v4()`, 405), so the path names the registration
    /// exactly. Both sides go through [`trim_end_slash`], the pin's own
    /// normalisation at `BaseHttpServer.cs` 704 over `Util.cs` 2818–2825: a
    /// seed path is published with its trailing slash
    /// (`CapsUtil.GetCapsSeedPath`, 44–46) and a viewer may ask for a granted
    /// path with one of its own. `None` when no live registration holds the
    /// path, which is the pin's null `caps` and reads as no flag set.
    pub fn seed_flags_for_path(&self, path: &str) -> Option<SeedFlags> {
        let path = trim_end_slash(path);
        self.active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .find(|registered| owns_path(registered, path))
            .map(flags_of)
    }

    /// Close one agent's seed, event queue and granted paths.
    pub fn clear_agent(&self, agent_id: Uuid) {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        active.retain(|registered| {
            if registered.state.agent_id == agent_id {
                registered.state.queue.close();
                false
            } else {
                true
            }
        });
    }

    /// Whether this agent has a registration here — the region's answer to the
    /// pin's `GetActiveClient(agentID) != null` (`GroupsMessagingModule.cs`
    /// 571, 605), which asks whether a live client exists for the agent in this
    /// scene before it queues anything for them (Q753).
    ///
    /// A registration is removed and its queue closed in the same step
    /// ([`clear_agent`](Self::clear_agent), [`clear`](Self::clear)), so an agent
    /// with a registration here has an open queue; an agent whose queue was
    /// closed on its own still answers `true`, and its [`enqueue_for`](Self::enqueue_for)
    /// then answers [`EventQueueError::Closed`].
    pub fn present(&self, agent_id: Uuid) -> bool {
        self.active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .any(|registered| registered.state.agent_id == agent_id)
    }

    /// Queue an event when exactly one agent is registered.
    ///
    /// Zero agents, or more than one, is [`EventQueueError::Closed`]: the
    /// caller would otherwise have to guess which queue to use.
    pub fn enqueue_event(&self, event: Llsd) -> Result<(), EventQueueError> {
        let active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if active.len() != 1 {
            return Err(EventQueueError::Closed);
        }
        active[0].state.queue.enqueue(event)
    }

    /// Queue an event on one agent's event queue.
    ///
    /// A missing agent is [`EventQueueError::Closed`]. The queue is cloned out
    /// of the registry lock before the event is stored.
    pub fn enqueue_for(&self, agent_id: Uuid, event: Llsd) -> Result<(), EventQueueError> {
        let queue = {
            let active = self
                .active
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let Some(registered) = active
                .iter()
                .find(|registered| registered.state.agent_id == agent_id)
            else {
                return Err(EventQueueError::Closed);
            };
            registered.state.queue.clone()
        };
        queue.enqueue(event)
    }

    /// Queue one already-encoded element when exactly one agent is registered.
    /// `caller` is the name a limit readout shows for this enqueue.
    pub fn enqueue_raw(&self, element: &[u8], caller: &str) -> Result<(), EventQueueError> {
        let active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if active.len() != 1 {
            return Err(EventQueueError::Closed);
        }
        active[0].state.queue.enqueue_bytes(element, caller)
    }

    /// Queue one already-encoded element on one agent's event queue.
    ///
    /// A missing agent is [`EventQueueError::Closed`]. The bytes are stored as
    /// the element `GetEvents` writes into the events array. `caller` is the
    /// name a limit readout shows for this enqueue.
    pub fn enqueue_raw_for(
        &self,
        agent_id: Uuid,
        element: &[u8],
        caller: &str,
    ) -> Result<(), EventQueueError> {
        let queue = {
            let active = self
                .active
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let Some(registered) = active
                .iter()
                .find(|registered| registered.state.agent_id == agent_id)
            else {
                return Err(EventQueueError::Closed);
            };
            registered.state.queue.clone()
        };
        queue.enqueue_bytes(element, caller)
    }

    /// Elements waiting on one agent's queue, in enqueue order.
    pub fn queued_events(&self, agent_id: Uuid) -> Result<Vec<Vec<u8>>, EventQueueError> {
        let active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let Some(registered) = active
            .iter()
            .find(|registered| registered.state.agent_id == agent_id)
        else {
            return Err(EventQueueError::Closed);
        };
        Ok(registered.state.queue.queued())
    }

    /// Merge this fallback with the region's more specific simulation routes.
    pub fn router(&self) -> Router {
        Router::new()
            .fallback(registered_caps)
            .with_state(self.clone())
    }

    /// Paths this region can add to one agent after the seed is registered.
    ///
    /// The closure that serves caps does not hold this registry, so granting
    /// an uploader does not keep the registry alive.
    pub fn uploader_routes(&self) -> UploaderRoutes {
        UploaderRoutes {
            active: Some(Arc::clone(&self.active)),
            base_url: self.base_url.clone(),
        }
    }
}

/// Adds and removes one agent's uploader path.
///
/// An inventory completion is a granted cap with an empty name and a bare
/// UUID path. A baked-texture body is `UploadBakedTextureBody` on
/// `/{uuid}-BK`. A path another cap already uses is refused.
///
/// The transport reads a body up to the bound the path was granted with, which
/// is [`BodyBound::Cap`] for every kind but a saved item's, whose cap answers
/// its own bound and so has to be handed the body past it ([`BodyBound::Save`]).
#[derive(Clone, Default)]
pub struct UploaderRoutes {
    active: Option<Arc<Mutex<Vec<RegisteredCaps>>>>,
    base_url: String,
}

impl UploaderRoutes {
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn grant(&self, agent_id: Uuid, path: &str) -> bool {
        if !is_uuid_path(path) {
            return false;
        }
        self.grant_named(agent_id, path, String::new(), BodyBound::Cap)
    }

    /// A saved-item uploader: one of the five names whose delegate hands its
    /// bytes to `UpdateItemAsset.cs` 129-131 — the notecard and the script
    /// (253, 261) Q857 built, and the gesture, settings and material (273, 265,
    /// 269) Q929 adds — whose handler carries `MaxDataSize` 10000000 and answers
    /// a bare 413 above it. The sixth name the block registers, the anim-set
    /// (257), never reaches here: its delegate is one commented-out call
    /// (`UpdateItemAsset.cs` 26-29), so its offer adds no uploader.
    pub fn grant_save(&self, agent_id: Uuid, path: &str) -> bool {
        if !is_uuid_path(path) {
            return false;
        }
        self.grant_named(agent_id, path, String::new(), BodyBound::Save)
    }

    /// Second stage of `UploadBakedTexture`. `path` is `/{uuid}-BK`.
    pub fn grant_baked(&self, agent_id: Uuid, path: &str) -> bool {
        let Some(bare) = path.strip_suffix("-BK") else {
            return false;
        };
        if !is_uuid_path(bare) {
            return false;
        }
        self.grant_named(agent_id, path, BAKED_BODY.to_owned(), BodyBound::Cap)
    }

    pub fn revoke(&self, agent_id: Uuid, path: &str) {
        self.revoke_named(agent_id, path, "");
    }

    pub fn revoke_baked(&self, agent_id: Uuid, path: &str) {
        self.revoke_named(agent_id, path, BAKED_BODY);
    }

    fn grant_named(&self, agent_id: Uuid, path: &str, name: String, body_bound: BodyBound) -> bool {
        let Some(active) = &self.active else {
            return false;
        };
        let mut registrations = active.lock().unwrap_or_else(|poison| poison.into_inner());
        if registrations
            .iter()
            .any(|registered| path_owned(registered, path))
        {
            return false;
        }
        let Some(registered) = registrations
            .iter_mut()
            .find(|registered| registered.state.agent_id == agent_id)
        else {
            return false;
        };
        if registered.state.granted.len() >= MAX_AGENT_CAPS {
            let agent = agent_id.to_string();
            let observed = registered.state.granted.len() as u64 + 1;
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: ferroan_diag::REGION_AGENT_CAPS,
                kind: ferroan_diag::Kind::Hard,
                configured: MAX_AGENT_CAPS as u64,
                observed,
                action: ferroan_diag::Action::Refuse,
                route: "uploader",
                agent_id: Some(&agent),
            });
            return false;
        }
        registered.state.granted.push(GrantedCap {
            name,
            url: format!("{}{path}", self.base_url),
            path: Some(path.to_owned()),
            body_bound,
        });
        true
    }

    fn revoke_named(&self, agent_id: Uuid, path: &str, name: &str) {
        let Some(active) = &self.active else {
            return;
        };
        let mut registrations = active.lock().unwrap_or_else(|poison| poison.into_inner());
        let Some(registered) = registrations
            .iter_mut()
            .find(|registered| registered.state.agent_id == agent_id)
        else {
            return;
        };
        registered
            .state
            .granted
            .retain(|cap| !(cap.name == name && cap.path.as_deref() == Some(path)));
    }
}

fn path_owned(registered: &RegisteredCaps, path: &str) -> bool {
    registered.seed_path == path
        || registered.events_path == path
        || registered
            .state
            .granted
            .iter()
            .any(|cap| cap.path.as_deref() == Some(path))
}

/// The flags of one registration, as clones of its own `Arc`s: a snapshot of
/// the bits that registration's seed has set, and nothing shared with any
/// other registration's.
fn flags_of(registered: &RegisteredCaps) -> SeedFlags {
    SeedFlags {
        seeds_sent: Arc::clone(&registered.state.seeds_sent),
        object_animations: Arc::clone(&registered.state.object_animations),
        supports_pbr: Arc::clone(&registered.state.supports_pbr),
        supports_terrain_pbr: Arc::clone(&registered.state.supports_terrain_pbr),
        wl_env: Arc::clone(&registered.state.wl_env),
        adv_env: Arc::clone(&registered.state.adv_env),
        script_engine_choice: Arc::clone(&registered.state.script_engine_choice),
        sent_tpbr: Arc::clone(&registered.state.sent_tpbr),
    }
}

/// The three routes a request reaches a registration by, with `path` already
/// through [`trim_end_slash`] on both sides. [`path_owned`] above answers the
/// same question for a path that did not come from a request and is therefore
/// compared exactly.
fn owns_path(registered: &RegisteredCaps, path: &str) -> bool {
    trim_end_slash(&registered.seed_path) == path
        || trim_end_slash(&registered.events_path) == path
        || registered.state.granted.iter().any(|cap| {
            cap.path
                .as_deref()
                .is_some_and(|held| trim_end_slash(held) == path)
        })
}

/// `Util.TrimEndSlash` (`OpenSim.Framework/Util.cs` 2818–2825): one trailing
/// slash, and only when what is left is not empty, so `"/"` stays `"/"` and
/// `"//"` becomes `"/"`.
///
/// The pin applies it at `BaseHttpServer.cs` 704 before it looks a handler up,
/// and that is what lets a viewer reach a cap at either spelling of its path:
/// the seed URL Robust publishes ends in a slash (`CapsUtil.GetCapsSeedPath`,
/// 44–46) while `BunchOfCaps.cs` 177 registers the seed handler at the same
/// path without one, and every granted cap path is minted without one
/// (`GetNewCapPath`, 166–169). Ferroan stores the seed path with its slash, as
/// Robust's CreateAgent asks for, so both sides go through this and the two
/// spellings meet in the middle.
fn trim_end_slash(path: &str) -> &str {
    if path.len() > 1 && path.ends_with('/') {
        &path[..path.len() - 1]
    } else {
        path
    }
}

async fn registered_caps(State(registry): State<CapsRegistry>, request: Request) -> Response {
    // 639 compares the **untrimmed** path for `/`, ahead of 704's trim, so a
    // request for `//` is not the root and reaches the lookup below as `/`.
    let is_root = request.uri().path() == "/";
    // 704: `string path = Util.TrimEndSlash(request.UriPath);`, before any
    // handler is looked up.
    let path = trim_end_slash(request.uri().path()).to_owned();
    let (active, service, alone) = {
        let registrations = registry
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let alone = registrations.len() == 1;
        let matched = registrations
            .iter()
            .find(|registered| owns_path(registered, path.as_str()));
        // An upload completes on a UUID path. A path granted to one agent is
        // theirs. A path nobody registered is the remaining agent's only when
        // exactly one agent is registered. With two, guessing would hand one
        // agent's upload to the other.
        let matched = matched
            .cloned()
            .or_else(|| (alone && is_uuid_path(&path)).then(|| registrations[0].clone()));
        (matched, registry.service.clone(), alone)
    };
    // C# checks poll routes before the global OPTIONS handler: 573 in
    // `OnRequest` runs ahead of the `HandleRequest` call, and the OPTIONS
    // branch is inside `HandleRequest` at 621. Every other OPTIONS -- the
    // seed, a granted cap, `/`, a path nobody registered -- is the preflight
    // answer, which 621–635 sends and returns before 704's lookup ever runs,
    // so it is answered here ahead of the dispatch below and not by the
    // handler a granted path would reach.
    if let Some(registered) = &active
        && trim_end_slash(&registered.events_path) == path
    {
        return poll(State(registered.state.clone()), request).await;
    }
    if request.method() == Method::OPTIONS {
        return options();
    }
    if let Some(active) = active {
        if trim_end_slash(&active.seed_path) == path {
            return seed(State(active.state.clone()), request).await;
        }
        let granted = active.state.granted.iter().find(|cap| {
            cap.path
                .as_deref()
                .is_some_and(|held| trim_end_slash(held) == path)
        });
        let named = granted.map(|cap| cap.name.clone());
        // A path nobody granted reads the ordinary cap bound, which is also the
        // bound of the one agent's bare UUID path below.
        let body_bound = granted.map_or(BodyBound::Cap, |cap| cap.body_bound);
        if (named.is_some() || (alone && is_uuid_path(&path)))
            && let Some(service) = service
        {
            return call_cap(
                service,
                active.state.agent_id,
                named.unwrap_or_default(),
                body_bound,
                request,
            )
            .await;
        }
    }
    // An OPTIONS never reaches here: the branch above returns for every one,
    // poll route or not.
    if is_root {
        root(request).await
    } else {
        no_handler(request.headers().get(header::CONTENT_TYPE))
    }
}

/// `BaseHttpServer.HandleRequest` dispatches `/` before any path handler. A
/// region registers no root `GET` handler, so every type reaches its switch,
/// which compares the whole `Content-Type` header. `application/json-rpc`
/// goes to `HandleJsonRpcRequests`, which needs the body to be a JSON object:
/// an object, or a body LitJson refuses with a `JsonException`, is 200 even
/// though no method is registered, and anything else (an empty body, an
/// array) fails its cast to `OSDMap` and `HandleRequest` answers 500. See
/// `json_rpc_root`. The JSON error reply of a 200 is not sent here. Every
/// other type with an empty body, or one that does not parse as XML-RPC,
/// ends in `HandleXmlRpcRequests`' 404 with no body and the connection
/// closed. The XML-RPC methods and `application/llsd+xml` login a full region
/// listener answers at `/` are not served on this listener, so those get
/// that 404.
async fn root(request: Request) -> Response {
    if request
        .headers()
        .get(header::CONTENT_TYPE)
        .map(axum::http::HeaderValue::as_bytes)
        != Some(b"application/json-rpc")
    {
        return response(StatusCode::NOT_FOUND, SEED_MIME, Vec::new());
    }
    let bytes = match read_cap_body(request.into_body(), "json-rpc", BodyBound::Cap).await {
        Ok(bytes) => bytes,
        Err(error) => return error.into_response(),
    };
    response(crate::json_rpc_root::status(&bytes), SEED_MIME, Vec::new())
}

/// `BaseHttpServer.HandleRequest` when no stream handler owns the path. The
/// request's `Content-Type` header, compared as a whole string, picks the
/// branch. None or `text/html` reach `HandleHTTPRequest`, whose 404 carries
/// `GetHTTP404`'s page; that page is not sent here. The LLSD types reach
/// `HandleLLSDRequests`, which answers 404 with no body and closes. Any other
/// type finds no path-based LLSD or HTTP handler on a region and falls out of
/// the switch: 200 with no body and the default content type. A POST to an
/// uploader that has already been used takes this branch.
fn no_handler(content_type: Option<&axum::http::HeaderValue>) -> Response {
    match content_type.map(axum::http::HeaderValue::as_bytes) {
        None
        | Some(
            b"text/html"
            | b"application/llsd+xml"
            | b"application/xml+llsd"
            | b"application/llsd+json",
        ) => response(StatusCode::NOT_FOUND, SEED_MIME, Vec::new()),
        Some(_) => response(StatusCode::OK, SEED_MIME, Vec::new()),
    }
}

/// HTTP seed and event queue on `127.0.0.1`.
///
/// Dropping the server stops the listener.
pub struct CapsServer {
    seed_url: String,
    event_queue_url: String,
    queue: EventQueue,
    shutdown: Option<oneshot::Sender<()>>,
}

impl Drop for CapsServer {
    fn drop(&mut self) {
        self.queue.close();
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
    }
}

impl CapsServer {
    /// Bind `127.0.0.1` on a free port and serve `/seed` and one event queue.
    pub async fn bind() -> Result<Self, CapsError> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let local_addr = listener.local_addr()?;
        let events_path = format!("/CE/{}", Uuid::new_v4());
        let seed_url = format!("http://{local_addr}/seed");
        let event_queue_url = format!("http://{local_addr}{events_path}");
        let state = CapsState {
            event_queue_url: event_queue_url.clone(),
            queue: EventQueue::new(),
            agent_id: Uuid::nil(),
            granted: Vec::new(),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            supports_terrain_pbr: Arc::default(),
            wl_env: Arc::default(),
            adv_env: Arc::default(),
            script_engine_choice: Arc::default(),
            sent_tpbr: Arc::default(),
        };
        let queue = state.queue.clone();
        let app = Router::new()
            .route("/seed", any(seed))
            .route(&events_path, any(poll))
            .with_state(state);
        let (shutdown, shutdown_rx) = oneshot::channel();
        tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await
            {
                eprintln!("ferroan-client: CAPS server stopped: {error}");
            }
        });
        tokio::task::yield_now().await;
        Ok(Self {
            seed_url,
            event_queue_url,
            queue,
            shutdown: Some(shutdown),
        })
    }

    /// URL the bot POSTs in `run_until_ready`.
    pub fn seed_url(&self) -> &str {
        &self.seed_url
    }

    /// `EventQueueGet` URL returned by the seed.
    pub fn event_queue_url(&self) -> &str {
        &self.event_queue_url
    }

    /// Queue an LLSD event for the next poll.
    pub fn enqueue_event(&self, event: Llsd) -> Result<(), EventQueueError> {
        self.queue.enqueue(event)
    }

    /// Queue one already-encoded element for the next poll.
    /// `caller` is the name a limit readout shows for this enqueue.
    pub fn enqueue_raw(&self, element: &[u8], caller: &str) -> Result<(), EventQueueError> {
        self.queue.enqueue_bytes(element, caller)
    }
}

fn is_seed_content_type(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        == Some("application/llsd+xml")
}

async fn seed(State(state): State<CapsState>, request: Request) -> Response {
    // Unreachable from `registered_caps`, which answers every OPTIONS ahead of
    // the dispatch: the pin's 621–635 branch runs before 704's handler lookup,
    // so a preflight never reaches a seed handler either. The guard stays
    // because the unit tests below call this function directly.
    if request.method() == Method::OPTIONS {
        return options();
    }
    if request.method() != Method::POST || !is_seed_content_type(request.headers()) {
        return response(StatusCode::NOT_FOUND, SEED_MIME, Vec::new());
    }
    let bytes = match read_seed_body(request.into_body(), "seed").await {
        Ok(bytes) => bytes,
        Err(error) => return error.into_response(),
    };
    let names = match from_xml(&bytes) {
        Ok(Llsd::Array(names)) => names,
        _ => return response(StatusCode::BAD_REQUEST, SEED_MIME, Vec::new()),
    };
    let want = match wants_event_queue(&names) {
        Ok(want) => want,
        Err(_) => return response(StatusCode::BAD_REQUEST, SEED_MIME, Vec::new()),
    };
    let mut map = Llsd::new_map();
    if want {
        map.insert("EventQueueGet", state.event_queue_url);
    }
    for name in names {
        let text = name.to_osd_string();
        if text == "ObjectAnimation" {
            state.object_animations.store(true, Ordering::Release);
        }
        // The two environment seed names (`BunchOfCaps.cs` 400-405 at Pin10
        // `7dbaf74dd6`, Q569d): `EnvironmentSettings` sets
        // `CapsFlags.WLEnv` and `ExtEnvironment` sets `CapsFlags.AdvEnv`.
        // `GetViewerCaps` folds the two bits into the viewer's word
        // (`LLClientView.cs` 13767-13770) and the environment module's
        // `WindlightRefresh` branches on it (259-288). The names' cap
        // handlers — `processEnv` and `processExtEnv`, registered by
        // `OnRegisterCaps` (EnvironmentModule.cs 352-369) — are P5.80f's: the
        // bits are set from the names the viewer asked for and not from what
        // the server registered, so no handler needs to exist for them here.
        if text == "EnvironmentSettings" {
            state.wl_env.store(true, Ordering::Release);
        }
        if text == "ExtEnvironment" {
            state.adv_env.store(true, Ordering::Release);
        }
        // The pin's two PBR bits (`BunchOfCaps.cs` 385-408): `VTPBR` on a
        // 256 m region and `VETPBR` set `CapsFlags.PBR` and
        // `CapsFlags.TPBR`, and `ModifyMaterialParams` sets `PBR` alone.
        // Ferroan's regions are all 256 × 256, so the pin's size condition
        // on `VTPBR` is always true here. The terrain lines read TPBR
        // (`EstateManagementModule.cs` 640, `LLClientView.cs` 972 and
        // 13776-13779); the material path reads PBR (docs/found/Q65c3b.md).
        // The second RegionHandshake that follows TPBR is not this send.
        if matches!(text.as_str(), "VTPBR" | "VETPBR" | "ModifyMaterialParams") {
            state.supports_pbr.store(true, Ordering::Release);
        }
        if matches!(text.as_str(), "VTPBR" | "VETPBR") {
            state.supports_terrain_pbr.store(true, Ordering::Release);
        }
        // The pin's `default:` arm (`BunchOfCaps.cs` 410) reaches
        // `FlagForRequestedCap` (322-323), which answers
        // `Caps.CapsFlags.ScriptEngineChoice` for one name and no other:
        // `SetScriptEngine`. `LLClientView.WantsScriptEngines` (3719-3724)
        // reads that bit and the script reply then carries the script's two
        // engine fields (`EventQueueGetHandlers.cs` 427-430), which is what
        // `ferroan-scene`'s `get_script_running` asks this registry through the
        // probe the region installs (Q846). The name's own handler is not
        // registered here and needs no URL: the bit is set from the name the
        // viewer asked for, as the three above are.
        if text == "SetScriptEngine" {
            state.script_engine_choice.store(true, Ordering::Release);
        }
        if text == "EventQueueGet" {
            continue;
        }
        if let Some(cap) = state.granted.iter().find(|cap| cap.name == text) {
            map.insert(text, cap.url.clone());
        }
    }
    state.seeds_sent.store(true, Ordering::Release);
    response(StatusCode::OK, SEED_MIME, to_xml(&map))
}

/// Cap name of a baked-texture uploader body (`/{uuid}-BK`).
const BAKED_BODY: &str = "UploadBakedTextureBody";

/// An inventory uploader (empty name) or a baked-texture uploader body. C#
/// removes both once used; every other cap stays registered with the seed.
fn is_uploader_body(name: &str) -> bool {
    name.is_empty() || name == BAKED_BODY
}

fn is_uuid_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    let mut parts = rest.split('-');
    let widths = [8, 4, 4, 4, 12];
    widths.into_iter().all(|width| {
        parts.next().is_some_and(|part| {
            part.len() == width && part.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
    }) && parts.next().is_none()
}

/// A capability body, or a JSON-RPC body at `/`, read up to `bound`'s limit. A
/// larger body is `bound`'s own id for `route`: `region.cap-body-bytes` on
/// every path but a saved item's uploader, `region.save-body-bytes` on that.
async fn read_cap_body(
    body: axum::body::Body,
    route: &str,
    bound: BodyBound,
) -> Result<axum::body::Bytes, ferroan_http::HttpError> {
    let limit = bound.limit();
    match read_body(body, limit).await {
        Ok(bytes) => Ok(bytes),
        Err(error) => {
            if let ferroan_http::HttpError::Limit { .. } = &error {
                // `read_body` reports the bound plus one. It does not know the
                // full length once the read has stopped.
                ferroan_diag::refuse(
                    bound.id(),
                    ferroan_diag::Kind::Hard,
                    limit as u64,
                    (limit as u64).saturating_add(1),
                    route,
                );
            }
            Err(error)
        }
    }
}

/// A saved item's uploader, refused at the transport's bound rather than at the
/// handler's, answered the way that handler answers it (Q880).
///
/// `SimpleBinaryHandler.Handle` (`SimpleBinaryHandler.cs` 88-152) checks its
/// method before it looks at a length, and gives both refusals no body at all:
/// a verb other than POST is a bare 404 (91-95) and a POST whose length is past
/// `MaxDataSize` is a bare 413 (103-107). `HttpError::into_response` answers a
/// `Limit` with a 413 carrying the error's own text and knows no method, so it
/// would put a paragraph in a body the pin leaves empty and would answer a GET
/// with the 413 the handler's own order never reaches. The bound is above
/// `MaxDataSize` on purpose — [`SAVE_BODY_LIMIT`] holds why — so a body that
/// stops here is past the handler's limit too and this is the answer the
/// handler would have given.
///
/// [`SEED_MIME`] is the content type the region's own uploader refusals carry
/// (the `save_plain` behind `fetch_caps.rs`'s uploader gates, `HTML_DEFAULT`),
/// which is .NET's default for a response that sets none (`HttpResponse.cs` 10,
/// read at 262), so a body between the two bounds gets the same bytes from the
/// handler as one past both does from here. The 404 carries no `Connection:
/// close`, the one refusal [`call_cap`] answers without — the same exemption a
/// handler's own 404 gets there.
fn save_uploader_refusal(method: &str) -> Response {
    if method != "POST" {
        return (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, SEED_MIME)],
            Vec::new(),
        )
            .into_response();
    }
    response(StatusCode::PAYLOAD_TOO_LARGE, SEED_MIME, Vec::new())
}

/// A seed or event-queue poll body read up to `SEED_BODY_LIMIT`, reporting a
/// refusal as `region.seed-body-bytes` for `route` the way [`read_cap_body`]
/// reports `region.cap-body-bytes` (Q569d). `region.cap-body-bytes` covers
/// every capability POST other than the seed, and the seed's own bound had no
/// id before this row; the two new environment cap names arrive in the seed
/// request body, which is the bound they are checked against.
async fn read_seed_body(
    body: axum::body::Body,
    route: &str,
) -> Result<axum::body::Bytes, ferroan_http::HttpError> {
    match read_body(body, SEED_BODY_LIMIT).await {
        Ok(bytes) => Ok(bytes),
        Err(error) => {
            if let ferroan_http::HttpError::Limit { .. } = &error {
                ferroan_diag::refuse(
                    ferroan_diag::REGION_SEED_BODY_BYTES,
                    ferroan_diag::Kind::Hard,
                    SEED_BODY_LIMIT as u64,
                    (SEED_BODY_LIMIT as u64).saturating_add(1),
                    route,
                );
            }
            Err(error)
        }
    }
}

async fn call_cap(
    service: CapService,
    agent_id: Uuid,
    name: String,
    body_bound: BodyBound,
    request: Request,
) -> Response {
    let method = request.method().to_string();
    let path = request.uri().path().to_owned();
    let query = request.uri().query().unwrap_or("").to_owned();
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let peer = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|info| info.0.ip());
    let content_type = request.headers().get(header::CONTENT_TYPE).cloned();
    let route = if name.is_empty() {
        "uploader"
    } else {
        name.as_str()
    };
    let bytes = match read_cap_body(request.into_body(), route, body_bound).await {
        Ok(bytes) => bytes,
        Err(error) => {
            // Only a saved item's uploader is answered here, and only for the
            // read stopping: `BodyBound::Save` is carried by the uploader paths
            // `UploaderRoutes::grant_save` opens and by nothing else, so the
            // handler behind one of them is always `SimpleBinaryHandler`.
            if body_bound == BodyBound::Save
                && matches!(error, ferroan_http::HttpError::Limit { .. })
            {
                return save_uploader_refusal(&method);
            }
            return error.into_response();
        }
    };
    let uploader = is_uploader_body(&name);
    let answer = service(CapExchange {
        name,
        path,
        method,
        query,
        range,
        body: bytes.to_vec(),
        agent_id,
        peer,
    })
    .await;
    if !answer.handled {
        // A consumed uploader body is no longer registered in C#, so the
        // request falls to the no-handler branch. A named cap is still
        // registered; its own handler's refusals come back handled, and any
        // other miss keeps the plain 404.
        if uploader {
            return no_handler(content_type.as_ref());
        }
        return response(StatusCode::NOT_FOUND, SEED_MIME, Vec::new());
    }
    let mut response = (
        answer.status,
        [(header::CONTENT_TYPE, answer.content_type)],
        answer.body,
    )
        .into_response();
    if let Some(range) = answer.content_range
        && let Ok(value) = axum::http::HeaderValue::from_str(&range)
    {
        response.headers_mut().insert(header::CONTENT_RANGE, value);
    }
    if !answer.status.is_success() && answer.status != StatusCode::NOT_FOUND {
        response.headers_mut().insert(
            header::CONNECTION,
            axum::http::HeaderValue::from_static("close"),
        );
    }
    response
}

async fn poll(State(state): State<CapsState>, request: Request) -> Response {
    // C# ignores method, MIME, ack/done and even malformed poll bodies.
    // Still bound the incoming bytes rather than accumulating an unlimited body.
    if let Err(error) = read_seed_body(request.into_body(), "poll").await {
        return error.into_response();
    }
    match state.queue.poll().await {
        PollReply::Events(body) => response(StatusCode::OK, "application/xml", body),
        PollReply::Empty => response(StatusCode::BAD_GATEWAY, "text/html", Vec::new()),
        PollReply::Closed => response(StatusCode::NOT_FOUND, "text/html", Vec::new()),
        // Explicit overload policy: at most four simultaneous polls per queue.
        PollReply::Busy => response(StatusCode::SERVICE_UNAVAILABLE, "text/html", Vec::new()),
    }
}

fn response(status: StatusCode, mime: &'static str, body: Vec<u8>) -> Response {
    let mut response = (status, [(header::CONTENT_TYPE, mime)], body).into_response();
    if !status.is_success() {
        response.headers_mut().insert(
            header::CONNECTION,
            axum::http::HeaderValue::from_static("close"),
        );
    }
    response
}

fn options() -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, SEED_MIME),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (
                header::ACCESS_CONTROL_ALLOW_METHODS,
                "GET, POST, DELETE, PUT, OPTIONS",
            ),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type"),
        ],
    )
        .into_response()
}

/// Empty OSD.AsString results and unknown capability names are ignored.
fn wants_event_queue(names: &[Llsd]) -> Result<bool, &'static str> {
    if names.len() > MAX_SEED_NAMES {
        return Err("seed lists too many names");
    }
    let mut want = false;
    for name in names {
        let text = name.to_osd_string();
        if text.len() > MAX_SEED_NAME_LEN {
            return Err("seed name is too long");
        }
        if text == "EventQueueGet" {
            want = true;
        }
    }
    Ok(want)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ferroan_llsd::{Llsd, from_xml, to_xml};

    use super::*;
    use crate::circuit::{CircuitExpect, CircuitServer};

    #[tokio::test(start_paused = true)]
    async fn held_empty_poll_matches_csharp_capture_and_ignores_poll_body() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/caps/manifest.json")).unwrap();
        let fixture = &manifest["exchanges"]["empty-poll"];
        let elapsed = Duration::from_millis(fixture["elapsed_ms"].as_u64().unwrap());
        // The capture includes scheduling/transport overhead. Its whole seconds
        // establish the expected deadline independently of the production HOLD.
        let captured_hold = Duration::from_secs(elapsed.as_secs());
        assert!(elapsed - captured_hold <= Duration::from_millis(250));
        assert_eq!(crate::event_queue::HOLD, captured_hold);
        let state = CapsState {
            event_queue_url: "http://example.invalid/CE/test".into(),
            queue: EventQueue::new(),
            agent_id: Uuid::nil(),
            granted: Vec::new(),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            supports_terrain_pbr: Arc::default(),
            wl_env: Arc::default(),
            adv_env: Arc::default(),
            script_engine_choice: Arc::default(),
            sent_tpbr: Arc::default(),
        };
        // C# treats even OPTIONS and malformed bodies as polls on an EQ route.
        let request = Request::builder()
            .method(Method::OPTIONS)
            .header(header::CONTENT_TYPE, "text/plain")
            .body(axum::body::Body::from("not LLSD"))
            .unwrap();
        let task = tokio::spawn(poll(State(state), request));
        tokio::task::yield_now().await;
        tokio::time::advance(captured_hold - Duration::from_millis(1)).await;
        assert!(!task.is_finished());
        tokio::time::advance(Duration::from_millis(1)).await;
        let response = task.await.unwrap();
        assert_eq!(
            u64::from(response.status().as_u16()),
            fixture["status"].as_u64().unwrap()
        );
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            fixture["response_content_type"].as_str().unwrap()
        );
        assert_eq!(
            response.headers()[header::CONNECTION],
            fixture["response_connection"].as_str().unwrap()
        );
        assert_eq!(
            axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap()
                .as_ref(),
            include_bytes!("../../../fixtures/caps/empty-poll.response.body")
        );
    }

    #[test]
    fn enqueue_raw_queues_only_when_one_agent_is_registered() {
        let element = b"<map><key>Name</key><string>Bob&apos;s Place</string></map>";
        let none = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        assert!(matches!(
            none.enqueue_raw(element, "event-queue"),
            Err(EventQueueError::Closed)
        ));

        let one = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        let agent = Uuid::from_u128(1);
        one.register_agent(&format!("/CAPS/{agent}0000/"), agent)
            .unwrap();
        one.enqueue_raw(element, "event-queue").unwrap();
        assert_eq!(one.queued_events(agent).unwrap(), vec![element.to_vec()]);

        let two = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        two.register_agent(&format!("/CAPS/{first}0000/"), first)
            .unwrap();
        two.register_agent(&format!("/CAPS/{second}0000/"), second)
            .unwrap();
        assert!(matches!(
            two.enqueue_raw(element, "event-queue"),
            Err(EventQueueError::Closed)
        ));
    }

    /// `enqueue_raw_for` forwards its caller into the limit readout. The
    /// high-water latch is shared, so a climb that loses the slot tries again.
    #[test]
    fn parcel_properties_caller_reaches_the_limit_readout() {
        let element = b"<map />";
        let mut readout = String::new();
        for _ in 0..8 {
            ferroan_diag::observe(ferroan_diag::EVENT_QUEUE, 256, 0, "parcel-properties");
            let registry = CapsRegistry::new("http://127.0.0.1:9").unwrap();
            let agent = Uuid::from_u128(1);
            registry
                .register_agent(&format!("/CAPS/{agent}0000/"), agent)
                .unwrap();
            for _ in 0..205 {
                registry
                    .enqueue_raw_for(agent, element, "parcel-properties")
                    .unwrap();
            }
            readout = ferroan_diag::render();
            if readout.contains("route=parcel-properties") {
                return;
            }
        }
        panic!("limit readout did not record route=parcel-properties\n{readout}");
    }

    #[test]
    fn seed_capability_lookup_uses_osd_as_string_and_ignores_unknown_types() {
        assert!(wants_event_queue(&[Llsd::Uri("EventQueueGet".into())]).unwrap());
        assert!(
            !wants_event_queue(&[
                Llsd::Binary(b"EventQueueGet".to_vec()),
                Llsd::Boolean(true),
                Llsd::Boolean(false),
                Llsd::Integer(1),
                Llsd::Real(1.0),
                Llsd::Date(0),
                Llsd::Uuid(Uuid::nil()),
                Llsd::Undef,
                Llsd::new_array(),
                Llsd::new_map(),
            ])
            .unwrap()
        );
    }

    /// The seed names split into the pin's two PBR bits: `VTPBR` (on a
    /// 256 m region) and `VETPBR` set `CapsFlags.PBR` and `CapsFlags.TPBR`
    /// (`BunchOfCaps.cs` 385-397), and `ModifyMaterialParams` sets `PBR`
    /// alone (406-408). The terrain lines read TPBR
    /// (`EstateManagementModule.cs` 640, `LLClientView.cs` 972 and
    /// 13776-13779, docs/found/Q621.md); the material path reads PBR
    /// (docs/found/Q65c3b.md). Both flags are set before the seed is marked
    /// sent, and a name that is neither cap sets neither.
    #[tokio::test]
    async fn the_seed_names_split_the_two_pbr_flags_before_the_seed_is_marked_sent() {
        for (name, want_pbr, want_terrain) in [
            ("VTPBR", true, true),
            ("VETPBR", true, true),
            ("ModifyMaterialParams", true, false),
        ] {
            let state = CapsState {
                event_queue_url: "http://example.invalid/CE/test".into(),
                queue: EventQueue::new(),
                agent_id: Uuid::nil(),
                granted: Vec::new(),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                object_animations: Arc::default(),
                supports_pbr: Arc::default(),
                supports_terrain_pbr: Arc::default(),
                wl_env: Arc::default(),
                adv_env: Arc::default(),
                script_engine_choice: Arc::default(),
                sent_tpbr: Arc::default(),
            };
            let pbr = Arc::clone(&state.supports_pbr);
            let terrain = Arc::clone(&state.supports_terrain_pbr);
            let sent = Arc::clone(&state.seeds_sent);
            let request = Request::builder()
                .method(Method::POST)
                .header(header::CONTENT_TYPE, "application/llsd+xml")
                .body(axum::body::Body::from(name_list(["EventQueueGet", name])))
                .unwrap();
            let response = seed(State(state), request).await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(pbr.load(Ordering::Acquire), want_pbr, "{name}");
            assert_eq!(terrain.load(Ordering::Acquire), want_terrain, "{name}");
            assert!(sent.load(Ordering::Acquire));
            let body = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            let map = from_xml(&body).unwrap();
            assert!(map.get(name).is_undef());
        }
        let state = CapsState {
            event_queue_url: "http://example.invalid/CE/test".into(),
            queue: EventQueue::new(),
            agent_id: Uuid::nil(),
            granted: Vec::new(),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            supports_terrain_pbr: Arc::default(),
            wl_env: Arc::default(),
            adv_env: Arc::default(),
            script_engine_choice: Arc::default(),
            sent_tpbr: Arc::default(),
        };
        let pbr = Arc::clone(&state.supports_pbr);
        let terrain = Arc::clone(&state.supports_terrain_pbr);
        let request = Request::builder()
            .method(Method::POST)
            .header(header::CONTENT_TYPE, "application/llsd+xml")
            .body(axum::body::Body::from(name_list([
                "EventQueueGet",
                "GetTexture",
            ])))
            .unwrap();
        let response = seed(State(state), request).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(!pbr.load(Ordering::Acquire));
        assert!(!terrain.load(Ordering::Acquire));
    }

    /// Q569d: `EnvironmentSettings` and `ExtEnvironment` set the
    /// `WLEnv`/`AdvEnv` bits from the seed name itself
    /// (`BunchOfCaps.cs` 400-405 at Pin10). Their cap handlers are
    /// P5.80f's, so neither name is answered with a URL.
    #[tokio::test]
    async fn the_environment_seed_names_set_the_two_light_share_bits() {
        for (name, want_wl, want_adv) in [
            ("EnvironmentSettings", true, false),
            ("ExtEnvironment", false, true),
        ] {
            let state = CapsState {
                event_queue_url: "http://example.invalid/CE/test".into(),
                queue: EventQueue::new(),
                agent_id: Uuid::nil(),
                granted: Vec::new(),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                object_animations: Arc::default(),
                supports_pbr: Arc::default(),
                supports_terrain_pbr: Arc::default(),
                wl_env: Arc::default(),
                adv_env: Arc::default(),
                script_engine_choice: Arc::default(),
                sent_tpbr: Arc::default(),
            };
            let wl = Arc::clone(&state.wl_env);
            let adv = Arc::clone(&state.adv_env);
            let sent = Arc::clone(&state.seeds_sent);
            let request = Request::builder()
                .method(Method::POST)
                .header(header::CONTENT_TYPE, "application/llsd+xml")
                .body(axum::body::Body::from(name_list(["EventQueueGet", name])))
                .unwrap();
            let response = seed(State(state), request).await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(wl.load(Ordering::Acquire), want_wl, "{name}");
            assert_eq!(adv.load(Ordering::Acquire), want_adv, "{name}");
            assert!(sent.load(Ordering::Acquire));
            let body = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            let map = from_xml(&body).unwrap();
            assert!(map.get(name).is_undef(), "{name}");
        }
        // A seed without either name leaves both bits clear.
        let state = CapsState {
            event_queue_url: "http://example.invalid/CE/test".into(),
            queue: EventQueue::new(),
            agent_id: Uuid::nil(),
            granted: Vec::new(),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            supports_terrain_pbr: Arc::default(),
            wl_env: Arc::default(),
            adv_env: Arc::default(),
            script_engine_choice: Arc::default(),
            sent_tpbr: Arc::default(),
        };
        let wl = Arc::clone(&state.wl_env);
        let adv = Arc::clone(&state.adv_env);
        let request = Request::builder()
            .method(Method::POST)
            .header(header::CONTENT_TYPE, "application/llsd+xml")
            .body(axum::body::Body::from(name_list([
                "EventQueueGet",
                "GetTexture",
            ])))
            .unwrap();
        let response = seed(State(state), request).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(!wl.load(Ordering::Acquire));
        assert!(!adv.load(Ordering::Acquire));
    }

    /// Q846: `SetScriptEngine` sets `CapsFlags.ScriptEngineChoice`, which
    /// `LLClientView.WantsScriptEngines` (3719-3724 at Pin10) reads and the
    /// `ScriptRunningReply` element's two engine fields ride on. The pin applies
    /// it from the seed loop's `default:` arm (`BunchOfCaps.cs` 410) through
    /// `FlagForRequestedCap` (322-323), which compares the name with `==` and so
    /// is case-sensitive and trims nothing — unlike the `Enum.Parse` a
    /// configuration value goes through. The name's own handler is not registered
    /// here and the answer carries no URL for it, as it does for the two
    /// environment names above.
    #[tokio::test]
    async fn the_set_script_engine_seed_name_sets_the_engine_choice_bit() {
        for (name, want) in [
            ("SetScriptEngine", true),
            ("setscriptengine", false),
            ("SETSCRIPTENGINE", false),
            ("SetScriptEngines", false),
            ("SetScriptEngine ", false),
            (" GetScriptEngine", false),
        ] {
            let state = CapsState {
                event_queue_url: "http://example.invalid/CE/test".into(),
                queue: EventQueue::new(),
                agent_id: Uuid::nil(),
                granted: Vec::new(),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                object_animations: Arc::default(),
                supports_pbr: Arc::default(),
                supports_terrain_pbr: Arc::default(),
                wl_env: Arc::default(),
                adv_env: Arc::default(),
                script_engine_choice: Arc::default(),
                sent_tpbr: Arc::default(),
            };
            let engines = Arc::clone(&state.script_engine_choice);
            let sent = Arc::clone(&state.seeds_sent);
            let request = Request::builder()
                .method(Method::POST)
                .header(header::CONTENT_TYPE, "application/llsd+xml")
                .body(axum::body::Body::from(name_list(["EventQueueGet", name])))
                .unwrap();
            let response = seed(State(state), request).await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(engines.load(Ordering::Acquire), want, "{name:?}");
            assert!(sent.load(Ordering::Acquire));
            let body = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            let map = from_xml(&body).unwrap();
            assert!(map.get(name).is_undef(), "{name}");
        }
        // A seed that does not name it leaves the bit clear, so the viewer's
        // reply stays on the five-argument form the pin's `else` builds.
        let state = CapsState {
            event_queue_url: "http://example.invalid/CE/test".into(),
            queue: EventQueue::new(),
            agent_id: Uuid::nil(),
            granted: Vec::new(),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            supports_terrain_pbr: Arc::default(),
            wl_env: Arc::default(),
            adv_env: Arc::default(),
            script_engine_choice: Arc::default(),
            sent_tpbr: Arc::default(),
        };
        let engines = Arc::clone(&state.script_engine_choice);
        let request = Request::builder()
            .method(Method::POST)
            .header(header::CONTENT_TYPE, "application/llsd+xml")
            .body(axum::body::Body::from(name_list([
                "EventQueueGet",
                "GetTexture",
            ])))
            .unwrap();
        assert_eq!(seed(State(state), request).await.status(), StatusCode::OK);
        assert!(!engines.load(Ordering::Acquire));
    }

    /// The bit reaches the region through `CapsRegistry::seed_flags`, which is
    /// the door the region's probe reads (`ferroan-region`'s
    /// `set_script_engines_wanted` install). The other seven fields are mapped
    /// the same way and the light-share push witnesses them; this one witnesses
    /// the mapping's own arm, over a real registration and a real seed.
    #[tokio::test]
    async fn the_engine_choice_bit_reaches_the_region_through_seed_flags() {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let registry = CapsRegistry::new(&base).unwrap();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let path = format!("/CAPS/{}0000/", Uuid::from_u128(21));
        let agent = Uuid::from_u128(21);
        registry.register_agent(&path, agent).unwrap();
        let flags = registry.seed_flags(agent).unwrap();
        assert!(!flags.script_engine_choice.load(Ordering::Acquire));
        let (status, _, _) = post(
            &format!("{}{}", base.trim_end_matches('/'), path),
            "application/llsd+xml",
            name_list(["EventQueueGet", "SetScriptEngine"]),
        )
        .await;
        assert_eq!(status, 200);
        assert!(flags.script_engine_choice.load(Ordering::Acquire));
        assert!(flags.seeds_sent.load(Ordering::Acquire));
        // The other seven are untouched by that seed, so the assertion above is
        // not one field of a word every seed sets.
        assert!(!flags.object_animations.load(Ordering::Acquire));
        assert!(!flags.supports_pbr.load(Ordering::Acquire));
        assert!(!flags.wl_env.load(Ordering::Acquire));
        assert!(!flags.adv_env.load(Ordering::Acquire));
        // An agent the registry holds no seed for answers none, which is the
        // pin's `CapsModule?` null and the probe's `false`.
        assert!(registry.seed_flags(Uuid::from_u128(999)).is_none());
        serving.abort();
    }

    fn seed_body_refuses() -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| {
                let rest = line.strip_prefix(
                    "ferroan_limit_hits_total{limit=\"region.seed-body-bytes\",action=\"refuse\"} ",
                )?;
                rest.trim().parse().ok()
            })
            .unwrap_or(0)
    }

    /// Q569d: the seed bound reports through its own id,
    /// `region.seed-body-bytes`, on both routes that read a body — `seed`
    /// and `poll`.
    #[tokio::test]
    async fn the_seed_body_limit_reports_its_own_id_on_both_routes() {
        let state = CapsState {
            event_queue_url: "http://example.invalid/CE/test".into(),
            queue: EventQueue::new(),
            agent_id: Uuid::nil(),
            granted: Vec::new(),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            supports_terrain_pbr: Arc::default(),
            wl_env: Arc::default(),
            adv_env: Arc::default(),
            script_engine_choice: Arc::default(),
            sent_tpbr: Arc::default(),
        };
        let before = seed_body_refuses();
        let over = Request::builder()
            .method(Method::POST)
            .header(header::CONTENT_TYPE, "application/llsd+xml")
            .body(axum::body::Body::from(vec![b'x'; SEED_BODY_LIMIT + 1]))
            .unwrap();
        let refused = seed(State(state.clone()), over).await;
        assert_eq!(refused.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(seed_body_refuses(), before + 1);
        // The poll body is ignored but still bounded, and reports the same id.
        let over = Request::builder()
            .method(Method::POST)
            .body(axum::body::Body::from(vec![b'x'; SEED_BODY_LIMIT + 1]))
            .unwrap();
        let refused = poll(State(state), over).await;
        assert_eq!(refused.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(seed_body_refuses(), before + 2);
    }

    fn name_list<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
        let mut array = Llsd::new_array();
        for name in names {
            array.push(name);
        }
        to_xml(&array)
    }

    async fn post(url: &str, content_type: &str, body: Vec<u8>) -> (u16, Vec<u8>, Option<String>) {
        let http = ferroan_bot::login::http_client().unwrap();
        let response = http
            .post(url)
            .header("content-type", content_type)
            .body(body)
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let bytes = response.bytes().await.unwrap().to_vec();
        (status, bytes, content_type)
    }

    /// `BaseHttpServer`'s no-handler branch picks the answer by the whole
    /// `Content-Type` header.
    #[tokio::test]
    async fn a_path_nobody_serves_answers_by_content_type() {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let registry = CapsRegistry::new(&format!("{base}/")).unwrap();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let url = format!("{base}/{}-BK", Uuid::from_u128(7));
        for (content_type, status) in [
            ("text/html", 404),
            ("application/llsd+xml", 404),
            ("application/xml+llsd", 404),
            ("application/llsd+json", 404),
            ("application/octet-stream", 200),
            ("text/html; charset=utf-8", 200),
            ("text/xml", 200),
        ] {
            let (seen, bytes, mime) = post(&url, content_type, b"bake".to_vec()).await;
            assert_eq!(seen, status, "{content_type}");
            assert!(bytes.is_empty(), "{content_type}");
            assert_eq!(mime.as_deref(), Some(SEED_MIME), "{content_type}");
        }
        let http = ferroan_bot::login::http_client().unwrap();
        let bare = http.post(&url).body("bake").send().await.unwrap();
        assert_eq!(bare.status().as_u16(), 404);
        // `/` is dispatched before the no-handler branch: an empty body is
        // `HandleXmlRpcRequests`' 404, closed, whatever the type.
        for content_type in ["application/octet-stream", "text/xml", "text/html"] {
            let (seen, bytes, _) = post(&format!("{base}/"), content_type, Vec::new()).await;
            assert_eq!(seen, 404, "{content_type}");
            assert!(bytes.is_empty(), "{content_type}");
        }
        serving.abort();
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// JSON-RPC at `/` is `HandleJsonRpcRequests`: 200 for an object or a
    /// body LitJson refuses, 500 when the cast to `OSDMap` throws. Every
    /// case is a POST to a started C# `BaseHttpServer`
    /// (`fixtures/viewer-bakes/cases.json`, `json_rpc_root`). The JSON
    /// error reply of a 200 is not sent here.
    #[tokio::test]
    async fn json_rpc_at_the_root_answers_as_csharp() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/viewer-bakes/cases.json"))
                .unwrap();
        let cases = fixture["json_rpc_root"].as_array().unwrap();
        assert!(cases.len() > 40);
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let registry = CapsRegistry::new(&format!("{base}/")).unwrap();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let mut statuses = std::collections::BTreeSet::new();
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let body = match case.get("body_hex") {
                Some(hex) => unhex(hex.as_str().unwrap()),
                None => case["body"].as_str().unwrap().as_bytes().to_vec(),
            };
            let want = case["status"].as_u64().unwrap();
            statuses.insert(want);
            assert_eq!(
                crate::json_rpc_root::status(&body).as_u16() as u64,
                want,
                "{name}"
            );
            let (seen, bytes, mime) = post(&format!("{base}/"), "application/json-rpc", body).await;
            assert_eq!(seen as u64, want, "{name}");
            // .NET's `HttpClient` writes the parsed type back with "; ".
            let csharp = case["content_type"].as_str().unwrap().replace("; ", ";");
            assert_eq!(mime.as_deref(), Some(csharp.as_str()), "{name}");
            if want != 200 {
                assert!(bytes.is_empty(), "{name}");
                assert!(case["reply"].as_str().unwrap().is_empty(), "{name}");
            }
        }
        assert_eq!(statuses.into_iter().collect::<Vec<_>>(), [200, 500]);
        serving.abort();
    }

    #[tokio::test]
    async fn registered_seed_uses_the_region_listener_and_expires_with_the_agent() {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let registry = CapsRegistry::new(&base).unwrap();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let path = format!("/CAPS/{}0000/", Uuid::from_u128(10));
        let seed_url = format!("{}{}", base.trim_end_matches('/'), path);
        assert_eq!(
            post(
                &seed_url,
                "application/llsd+xml",
                name_list(["EventQueueGet"])
            )
            .await
            .0,
            404
        );
        registry.register(&path).unwrap();
        let flags = registry.seed_flags(Uuid::nil()).unwrap();
        assert!(!flags.object_animations.load(Ordering::Acquire));
        assert!(matches!(registry.register(&path), Err(CapsError::Occupied)));
        let (status, bytes, _) = post(
            &seed_url,
            "application/llsd+xml",
            name_list(["EventQueueGet", "ObjectAnimation"]),
        )
        .await;
        assert!(flags.object_animations.load(Ordering::Acquire));
        assert_eq!(status, 200);
        let map = from_xml(&bytes).unwrap();
        let events = map.get("EventQueueGet").as_str().to_owned();
        assert!(events.starts_with(&format!("{base}CE/")));
        registry.enqueue_event(Llsd::new_map()).unwrap();
        assert_eq!(
            post(&events, "application/llsd+xml", Vec::new()).await.0,
            200
        );
        registry.clear();
        assert_eq!(
            post(&seed_url, "application/llsd+xml", Vec::new()).await.0,
            404
        );
        assert_eq!(
            post(&events, "application/llsd+xml", Vec::new()).await.0,
            404
        );
        registry.register(&path).unwrap();
        assert_eq!(
            post(
                &seed_url,
                "application/llsd+xml",
                name_list(["EventQueueGet"])
            )
            .await
            .0,
            200
        );
        serving.abort();
    }

    #[tokio::test]
    async fn two_agents_keep_separate_seeds_and_an_unmatched_uuid_is_not_guessed() {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        let service: CapService = Arc::new(move |exchange| {
            let record = Arc::clone(&record);
            Box::pin(async move {
                record
                    .lock()
                    .unwrap()
                    .push((exchange.agent_id, exchange.name, exchange.path));
                CapAnswer {
                    handled: true,
                    status: StatusCode::OK,
                    content_type: SEED_MIME.to_owned(),
                    body: Vec::new(),
                    content_range: None,
                }
            })
        });
        let registry =
            CapsRegistry::with_grants(&base, CapGrantSet::default(), Some(service)).unwrap();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let first_agent = Uuid::from_u128(1);
        let second_agent = Uuid::from_u128(2);
        let first = format!("/CAPS/{}0000/", Uuid::from_u128(10));
        let second = format!("/CAPS/{}0000/", Uuid::from_u128(11));
        registry.register_agent(&first, first_agent).unwrap();
        registry.register_agent(&second, second_agent).unwrap();
        assert!(matches!(
            registry.register_agent(&first, first_agent),
            Err(CapsError::Occupied)
        ));
        assert!(matches!(
            registry.enqueue_event(Llsd::new_map()),
            Err(EventQueueError::Closed)
        ));
        assert!(registry.enqueue_for(first_agent, Llsd::new_map()).is_ok());
        assert!(matches!(
            registry.enqueue_for(Uuid::from_u128(99), Llsd::new_map()),
            Err(EventQueueError::Closed)
        ));
        let upload = format!("/{}", Uuid::new_v4());
        assert_eq!(
            post(
                &format!("{}{}", base.trim_end_matches('/'), upload),
                "application/octet-stream",
                Vec::new()
            )
            .await
            .0,
            // No handler: `BaseHttpServer` answers this type 200. `seen`
            // shows no service call.
            200
        );
        registry.clear_agent(first_agent);
        assert_eq!(
            post(
                &format!("{}{}", base.trim_end_matches('/'), first),
                "application/llsd+xml",
                name_list(["EventQueueGet"])
            )
            .await
            .0,
            404
        );
        assert_eq!(
            post(
                &format!("{}{}", base.trim_end_matches('/'), second),
                "application/llsd+xml",
                name_list(["EventQueueGet"])
            )
            .await
            .0,
            200
        );
        registry.enqueue_event(Llsd::new_map()).unwrap();
        assert_eq!(
            post(
                &format!("{}{}", base.trim_end_matches('/'), upload),
                "application/octet-stream",
                Vec::new()
            )
            .await
            .0,
            200
        );
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen, vec![(second_agent, String::new(), upload)]);
        serving.abort();
    }

    #[tokio::test]
    async fn two_agents_receive_posts_on_the_uploader_path_granted_to_them() {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        let service: CapService = Arc::new(move |exchange| {
            let record = Arc::clone(&record);
            Box::pin(async move {
                record
                    .lock()
                    .unwrap()
                    .push((exchange.agent_id, exchange.path));
                CapAnswer {
                    handled: true,
                    status: StatusCode::OK,
                    content_type: SEED_MIME.to_owned(),
                    body: Vec::new(),
                    content_range: None,
                }
            })
        });
        let registry =
            CapsRegistry::with_grants(&base, CapGrantSet::default(), Some(service)).unwrap();
        let routes = registry.uploader_routes();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let first_agent = Uuid::from_u128(1);
        let second_agent = Uuid::from_u128(2);
        registry
            .register_agent(&format!("/CAPS/{}0000/", Uuid::from_u128(10)), first_agent)
            .unwrap();
        registry
            .register_agent(&format!("/CAPS/{}0000/", Uuid::from_u128(11)), second_agent)
            .unwrap();
        let first_path = format!("/{}", Uuid::new_v4());
        let second_path = format!("/{}", Uuid::new_v4());
        assert!(routes.grant(first_agent, &first_path));
        assert!(routes.grant(second_agent, &second_path));
        assert!(!routes.grant(first_agent, &second_path));
        assert!(!routes.grant(Uuid::from_u128(99), &format!("/{}", Uuid::new_v4())));
        let root = base.trim_end_matches('/');
        assert_eq!(
            post(
                &format!("{root}{first_path}"),
                "application/octet-stream",
                b"a".to_vec()
            )
            .await
            .0,
            200
        );
        assert_eq!(
            post(
                &format!("{root}{second_path}"),
                "application/octet-stream",
                b"b".to_vec()
            )
            .await
            .0,
            200
        );
        let stranger = format!("/{}", Uuid::new_v4());
        assert_eq!(
            post(
                &format!("{root}{stranger}"),
                "application/octet-stream",
                Vec::new()
            )
            .await
            .0,
            // No handler: `BaseHttpServer` answers this type 200. `seen`
            // shows no service call.
            200
        );
        routes.revoke(first_agent, &first_path);
        assert_eq!(
            post(
                &format!("{root}{first_path}"),
                "application/octet-stream",
                Vec::new()
            )
            .await
            .0,
            // No handler: `BaseHttpServer` answers this type 200. `seen`
            // shows no service call.
            200
        );
        assert_eq!(
            post(
                &format!("{root}{second_path}"),
                "application/octet-stream",
                Vec::new()
            )
            .await
            .0,
            200
        );
        let seen = seen.lock().unwrap().clone();
        assert_eq!(
            seen,
            vec![
                (first_agent, first_path),
                (second_agent, second_path.clone()),
                (second_agent, second_path),
            ]
        );
        serving.abort();
    }

    #[tokio::test]
    async fn a_bad_seed_is_refused() {
        let server = CapsServer::bind().await.unwrap();
        let (status, _, _) = post(
            server.seed_url(),
            "text/plain",
            name_list(["EventQueueGet"]),
        )
        .await;
        assert_eq!(status, 404);

        let (status, _, _) = post(
            server.seed_url(),
            "application/llsd+xml",
            to_xml(&Llsd::new_map()),
        )
        .await;
        assert_eq!(status, 400);

        let long = "n".repeat(MAX_SEED_NAME_LEN + 1);
        let (status, _, _) = post(
            server.seed_url(),
            "application/llsd+xml",
            name_list([long.as_str()]),
        )
        .await;
        assert_eq!(status, 400);

        let too_many = vec!["EventQueueGet"; MAX_SEED_NAMES + 1];
        let (status, _, _) = post(
            server.seed_url(),
            "application/llsd+xml",
            name_list(too_many),
        )
        .await;
        assert_eq!(status, 400);

        let (status, _, _) = post(
            server.seed_url(),
            "application/llsd+xml",
            vec![b'x'; SEED_BODY_LIMIT + 1],
        )
        .await;
        assert_eq!(status, 413);

        let http = ferroan_bot::login::http_client().unwrap();
        let response = http.get(server.seed_url()).send().await.unwrap();
        assert_eq!(response.status().as_u16(), 404);
    }

    /// `CapsServer::enqueue_raw` keeps the caller and the next poll returns
    /// the element.
    #[tokio::test]
    async fn enqueue_raw_returns_the_element_on_the_next_poll() {
        let server = CapsServer::bind().await.unwrap();
        let element = b"<map><key>Name</key><string>West</string></map>";
        server.enqueue_raw(element, "parcel-properties").unwrap();
        let (status, body, _) =
            post(server.event_queue_url(), "application/llsd+xml", Vec::new()).await;
        assert_eq!(status, 200);
        assert!(
            body.windows(element.len()).any(|window| window == element),
            "{}",
            String::from_utf8_lossy(&body)
        );
    }

    #[tokio::test]
    async fn the_bot_fetches_the_seed_during_the_handshake() {
        let caps = CapsServer::bind().await.unwrap();
        let circuit = CircuitServer::bind().await.unwrap();
        let addr = circuit.local_addr().unwrap();
        let expect = CircuitExpect {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            generation: Uuid::nil(),
            circuit_code: 42,
            region_id: Uuid::from_u128(9),
        };
        let running =
            tokio::spawn(async move { circuit.serve_one(expect, Duration::from_secs(20)).await });
        let http = ferroan_bot::login::http_client().unwrap();
        let mut session = ferroan_bot::Session::connect(
            addr,
            ferroan_bot::Agent {
                agent_id: expect.agent_id,
                session_id: expect.session_id,
                circuit_code: expect.circuit_code,
            },
        )
        .await
        .unwrap();
        session
            .run_until_ready(&http, caps.seed_url(), Duration::from_secs(8))
            .await
            .unwrap();
        assert_eq!(session.region_id(), Some(expect.region_id));
        assert_eq!(
            session.caps().get("EventQueueGet").map(String::as_str),
            Some(caps.event_queue_url())
        );
        assert_eq!(session.caps().len(), 1);

        session.logout(Duration::from_secs(8)).await.unwrap();
        running.await.unwrap().unwrap();
    }

    fn agent_cap_refuses() -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| {
                let rest = line.strip_prefix(
                    "ferroan_limit_hits_total{limit=\"region.agent-caps\",action=\"refuse\"} ",
                )?;
                rest.trim().parse().ok()
            })
            .unwrap_or(0)
    }

    fn uploader_path(n: u32) -> String {
        format!("/{n:08x}-0000-4000-8000-{n:012x}")
    }

    #[test]
    fn an_agent_past_the_cap_bound_is_refused() {
        let registry = CapsRegistry::new("http://127.0.0.1:9/").unwrap();
        let routes = registry.uploader_routes();
        let agent = Uuid::from_u128(0x21);
        let other = Uuid::from_u128(0x22);
        registry
            .register_agent("/CAPS/000000210000/", agent)
            .unwrap();
        registry
            .register_agent("/CAPS/000000220000/", other)
            .unwrap();
        for n in 0..MAX_AGENT_CAPS as u32 {
            assert!(
                routes.grant(agent, &uploader_path(n)),
                "grant {n} should fit"
            );
        }
        let before = agent_cap_refuses();
        assert!(!routes.grant(agent, &uploader_path(MAX_AGENT_CAPS as u32)));
        assert_eq!(agent_cap_refuses(), before + 1);
        let before = agent_cap_refuses();
        assert!(!routes.grant(agent, "not-a-uuid"));
        assert!(!routes.grant(Uuid::from_u128(0x99), &uploader_path(90)));
        assert!(!routes.grant(agent, &uploader_path(0)));
        assert_eq!(agent_cap_refuses(), before);
        assert!(routes.grant(other, &uploader_path(90)));
    }

    /// The refuse counter `ferroan_diag` carries for one limit id, and 0 before
    /// the first hit of it.
    fn limit_refuses(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.trim().parse().ok())
            .unwrap_or(0)
    }

    /// The serial guard on the two body-bound reporting sites. Both counters are
    /// process-wide and libtest runs these tests in parallel, so every test that
    /// drives a refusal of either — reading its delta or not — takes this guard:
    /// a mover left unguarded reddens the measuring test on one run and greens on
    /// the next. The guard is tokio's because these tests await under it, and a
    /// std guard held across an await is the lint the workspace turns into an
    /// error.
    static BODY_BOUND_GUARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    async fn body_bound_guard() -> tokio::sync::MutexGuard<'static, ()> {
        BODY_BOUND_GUARD.lock().await
    }

    #[tokio::test]
    async fn a_capability_body_past_8_mib_is_refused() {
        let _guard = body_bound_guard().await;
        let service: CapService = Arc::new(|exchange| {
            Box::pin(async move {
                CapAnswer {
                    handled: true,
                    status: StatusCode::OK,
                    content_type: SEED_MIME.to_owned(),
                    body: exchange.body,
                    content_range: None,
                }
            })
        });
        let before = limit_refuses(ferroan_diag::REGION_CAP_BODY_BYTES);
        let over = Request::builder()
            .method(Method::POST)
            .uri("/00000000-0000-4000-8000-000000000001")
            .body(axum::body::Body::from(vec![b'x'; CAP_BODY_LIMIT + 1]))
            .unwrap();
        let refused = call_cap(
            Arc::clone(&service),
            Uuid::nil(),
            String::new(),
            BodyBound::Cap,
            over,
        )
        .await;
        assert_eq!(refused.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(
            limit_refuses(ferroan_diag::REGION_CAP_BODY_BYTES),
            before + 1
        );
        let exact = Request::builder()
            .method(Method::POST)
            .uri("/00000000-0000-4000-8000-000000000001")
            .body(axum::body::Body::from(vec![b'x'; CAP_BODY_LIMIT]))
            .unwrap();
        let accepted = call_cap(
            service,
            Uuid::nil(),
            "NewFileAgentInventory".to_owned(),
            BodyBound::Cap,
            exact,
        )
        .await;
        assert_eq!(accepted.status(), StatusCode::OK);
        assert_eq!(
            limit_refuses(ferroan_diag::REGION_CAP_BODY_BYTES),
            before + 1
        );
    }

    /// A body past the saved item's own transport bound reports that bound's id
    /// and not `region.cap-body-bytes`: the two refuse at different points — the
    /// transport here, the cap's `MaxDataSize` inside the handler — and a readout
    /// has to name the one that fired.
    ///
    /// The answer is the uploader's own and not the transport's (Q880).
    /// `SimpleBinaryHandler.Handle` checks its method before it looks at a length
    /// and gives both refusals no body at all: a POST past `MaxDataSize` is a
    /// bare 413 (103-107), and a verb the handler did not register is a bare 404
    /// (91-95). `HttpError::into_response` would carry the error's own text and
    /// know no method, so the bound sits above the handler's on purpose and the
    /// answer at it has to be the one the handler would have sent. The last
    /// block is the other side of that: the ordinary bound answers no such
    /// handler, and keeps the transport's own 413.
    #[tokio::test]
    async fn a_saved_item_body_past_its_own_bound_reports_its_own_id() {
        let _guard = body_bound_guard().await;
        let service: CapService = Arc::new(|exchange| {
            Box::pin(async move {
                CapAnswer {
                    handled: true,
                    status: StatusCode::OK,
                    content_type: SEED_MIME.to_owned(),
                    body: exchange.body,
                    content_range: None,
                }
            })
        });
        let save_before = limit_refuses(ferroan_diag::REGION_SAVE_BODY_BYTES);
        let cap_before = limit_refuses(ferroan_diag::REGION_CAP_BODY_BYTES);
        let over = |method: Method| {
            Request::builder()
                .method(method)
                .uri("/00000000-0000-4000-8000-000000000002")
                .body(axum::body::Body::from(vec![b'x'; SAVE_BODY_LIMIT + 1]))
                .unwrap()
        };
        let refused = call_cap(
            Arc::clone(&service),
            Uuid::nil(),
            String::new(),
            BodyBound::Save,
            over(Method::POST),
        )
        .await;
        assert_eq!(refused.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let (parts, payload) = refused.into_parts();
        assert_eq!(
            parts
                .headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("text/html;charset=UTF-8"),
            "the content type the handler's own responses carry, spelled out rather \
             than taken from the constant the code under test sends"
        );
        assert_eq!(
            parts
                .headers
                .get(header::CONNECTION)
                .and_then(|value| value.to_str().ok()),
            Some("close"),
            "the one refusal `call_cap` answers with the close, as a handler's 413 is"
        );
        assert!(
            axum::body::to_bytes(payload, 1024)
                .await
                .unwrap()
                .is_empty(),
            "an oversized POST is a bare 413 (`SimpleBinaryHandler.cs` 103-107), and \
             the transport's error text is not what goes out"
        );
        // The method is checked before the length (91-95), so the same body
        // under a verb the handler did not register is the 404 and never the
        // 413 — and it carries no close, the one refusal `call_cap` answers
        // without it.
        let refused = call_cap(
            Arc::clone(&service),
            Uuid::nil(),
            String::new(),
            BodyBound::Save,
            over(Method::GET),
        )
        .await;
        assert_eq!(refused.status(), StatusCode::NOT_FOUND);
        let (parts, payload) = refused.into_parts();
        assert!(
            parts.headers.get(header::CONNECTION).is_none(),
            "the handler's own 404, which `call_cap` answers without the close"
        );
        assert!(
            axum::body::to_bytes(payload, 1024)
                .await
                .unwrap()
                .is_empty(),
            "and bare, as the handler's is"
        );
        assert_eq!(
            limit_refuses(ferroan_diag::REGION_SAVE_BODY_BYTES),
            save_before + 2,
            "both refusals stopped the read at the same bound, and the readout names it"
        );
        assert_eq!(
            limit_refuses(ferroan_diag::REGION_CAP_BODY_BYTES),
            cap_before,
            "the ordinary cap bound is not the one that fired"
        );
        let ordinary = call_cap(
            service,
            Uuid::nil(),
            "NewFileAgentInventory".to_owned(),
            BodyBound::Cap,
            over(Method::GET),
        )
        .await;
        assert_eq!(ordinary.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let (_, payload) = ordinary.into_parts();
        assert!(
            !axum::body::to_bytes(payload, 1024)
                .await
                .unwrap()
                .is_empty(),
            "only the uploader's bound answers the uploader, and an ordinary cap \
             path keeps the transport's own 413 with its text"
        );
    }

    /// The same two answers over the wire, through the router a real listener
    /// serves and not through `call_cap` directly: a POST past the saved item's
    /// transport bound is a bare 413 in the handler's own content type, and a
    /// GET to the same path with the same body is the bare 404 the handler's
    /// order gives before it reads a byte. The path survives the first refusal
    /// because nothing consumed it, which is the handler's own order too (91-107
    /// run ahead of `process`, whose first act is `Stop()`).
    #[tokio::test]
    async fn an_oversized_upload_is_answered_by_the_uploader_over_the_wire() {
        let _guard = body_bound_guard().await;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let service: CapService = Arc::new(|exchange| {
            Box::pin(async move {
                CapAnswer {
                    handled: true,
                    status: StatusCode::OK,
                    content_type: SEED_MIME.to_owned(),
                    body: exchange.body,
                    content_range: None,
                }
            })
        });
        let registry =
            CapsRegistry::with_grants(&base, CapGrantSet::default(), Some(service)).unwrap();
        let routes = registry.uploader_routes();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let agent = Uuid::from_u128(1);
        registry
            .register_agent(&format!("/CAPS/{}0000/", Uuid::from_u128(10)), agent)
            .unwrap();
        let save_path = format!("/{}", Uuid::new_v4());
        assert!(routes.grant_save(agent, &save_path));
        let root = base.trim_end_matches('/');
        let over = vec![b'x'; SAVE_BODY_LIMIT + 1];
        let (status, body, content_type) = post(
            &format!("{root}{save_path}"),
            "application/octet-stream",
            over.clone(),
        )
        .await;
        assert_eq!(
            status, 413,
            "the handler's own status for an oversized POST"
        );
        assert_eq!(
            content_type.as_deref(),
            Some("text/html;charset=UTF-8"),
            "and its own default content type, which no refusal here sets"
        );
        assert!(
            body.is_empty(),
            "a bare 413, with no error text in the body"
        );
        let http = ferroan_bot::login::http_client().unwrap();
        let response = http
            .get(format!("{root}{save_path}"))
            .body(over)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status().as_u16(),
            404,
            "the method is checked before the length, so the same body under a GET \
             is the handler's 404"
        );
        assert!(
            response.bytes().await.unwrap().is_empty(),
            "and bare, with the uploader still waiting behind it"
        );
        serving.abort();
    }

    /// A saved-item uploader path reads past `CAP_BODY_LIMIT`, because the pin
    /// carries `MaxDataSize` on the handler rather than on the transport and the
    /// handler has to be handed the body past its own limit to refuse it
    /// (`SimpleBinaryHandler.cs` 103-107, `UpdateItemAsset.cs` 131). Every other
    /// granted path keeps the ordinary bound, which D67 settled for the
    /// new-file offer.
    #[tokio::test]
    async fn a_saved_item_uploader_reads_past_the_ordinary_cap_bound() {
        let _guard = body_bound_guard().await;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        let service: CapService = Arc::new(move |exchange| {
            let record = Arc::clone(&record);
            Box::pin(async move {
                let length = exchange.body.len();
                record.lock().unwrap().push(length);
                CapAnswer {
                    handled: true,
                    status: StatusCode::OK,
                    content_type: SEED_MIME.to_owned(),
                    body: Vec::new(),
                    content_range: None,
                }
            })
        });
        let registry =
            CapsRegistry::with_grants(&base, CapGrantSet::default(), Some(service)).unwrap();
        let routes = registry.uploader_routes();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let agent = Uuid::from_u128(1);
        registry
            .register_agent(&format!("/CAPS/{}0000/", Uuid::from_u128(10)), agent)
            .unwrap();
        let save_path = format!("/{}", Uuid::new_v4());
        let offer_path = format!("/{}", Uuid::new_v4());
        assert!(routes.grant_save(agent, &save_path));
        assert!(routes.grant(agent, &offer_path));
        let root = base.trim_end_matches('/');
        let between = vec![b'x'; CAP_BODY_LIMIT + 1];
        assert_eq!(
            post(
                &format!("{root}{save_path}"),
                "application/octet-stream",
                between.clone()
            )
            .await
            .0,
            200,
            "a saved item's uploader reads past the ordinary bound"
        );
        assert_eq!(
            post(
                &format!("{root}{offer_path}"),
                "application/octet-stream",
                between
            )
            .await
            .0,
            413,
            "every other granted path keeps it"
        );
        assert_eq!(*seen.lock().unwrap(), vec![CAP_BODY_LIMIT + 1]);
        serving.abort();
    }
}
