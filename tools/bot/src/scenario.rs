// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Scenarios for `cargo xtask live run`. Each check uses a reply from the
//! region. The caller starts and stops the region and supplies the accounts.

mod animations;
mod bakes;
pub use animations::steps as animation_steps;
mod attach;
pub mod child_teleport;
pub mod child_view;
mod edit_linkset;
mod edit_transform;
mod first_hour;
mod first_hour_inventory;
mod first_hour_objects;
mod group_activate;
mod material_override;
#[path = "object_cross.rs"]
mod object_cross;
mod object_culling;
mod object_culling_edge;
mod object_properties;
mod observer;
mod parcel_hide;
mod parcel_properties;
pub mod perm_deny;
mod physics_course;
mod prim_arrival;
mod rez_prim;
mod rez_ray;
mod script_local_teleport;
mod script_teleport;
#[path = "seated_cross.rs"]
mod seated_cross;
#[path = "seeded_sit.rs"]
mod seeded_sit;
mod set_appearance;
mod temp_objects;
use observer::{ObservedAvatar, ObserverSession};
pub use parcel_properties::parcel_properties;

use std::future::Future;
use std::net::SocketAddr;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ferroan_llsd::{Llsd, from_xml, to_xml};
use ferroan_protocol::Msg;
use ferroan_protocol::msgs::{
    AvatarAppearance, ObjectUpdate, ObjectUpdateCached, ObjectUpdateCompressed,
    RequestMultipleObjects, UUIDNameRequest, request_multiple_objects, uuid_name_request,
};
use glam::Vec3;
use uuid::Uuid;

use crate::login::{self, LoginRequest, LoginResponse};
use crate::register::Bot;
use crate::session::{Agent, PrimTrace, Session};
use crate::world::{self, SeenObject};

const HANDSHAKE: Duration = Duration::from_secs(30);
const STEP: Duration = Duration::from_millis(100);
/// The bytes one HTTP reply may be, and the bound [`read_capped`] reads every
/// reply in this module and its `bakes` child under.
///
/// It was already 8 MiB and was already compared against, but *after*
/// `Response::bytes()` had buffered the whole body, so it decided which reply was
/// accepted and not how much of one was held. `bakes.rs` held a second copy of
/// the same number for its own read; both are this one now, and both report
/// through `ferroan_diag::BOT_CAP_BODY`.
const BODY_LIMIT: usize = 8 * 1024 * 1024;
const UPLOAD_NAME: &str = "Ferroan Harness Texture";

/// Number of parts in the persisted Pin8 prim-update capture scene.
pub const PRIM_CAPTURE_COUNT: usize = 8;
/// The compressed capture adds a spinning child, an 86-byte legacy particle
/// root and an 87-byte new-particle root on a disposable copy of that scene.
pub const COMPRESSED_STORE_PARTS: usize = PRIM_CAPTURE_COUNT + 3;
/// The probe capture adds one physical root on that same disposable copy.
/// It stays a full update. The compressed capture does not add it.
pub const PROBE_STORE_PARTS: usize = COMPRESSED_STORE_PARTS + 1;
pub const PRIM_LOAD_COUNT: usize = 500;
pub const HANDOFF_TASK_BPS: f32 = 512_000.0;

/// Called with the account's principal before [`login::login`].
///
/// The harness installs this. A nil id is refused by the caller, and the hook
/// itself must not log in.
pub type LoginGate =
    Arc<dyn Fn(Uuid) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> + Send + Sync>;

/// Called with the account's principal at a [`Moment`] of that login. The
/// harness takes its `online` memory points here. The hook must return
/// quickly and must not log in or out.
pub type AfterLogin = Arc<dyn Fn(Uuid, Moment) + Send + Sync>;

/// When [`Harness::after_login`] runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// The login reached the region: the circuit is ready and the arrival
    /// handshake is done.
    Login,
    /// A stored-prim run's viewer has received every stored part, before it
    /// logs out.
    Scene,
    /// Both `roots` bots are in and have been driven for [`SETTLE`], before
    /// either logs out.
    Settled,
}

/// How long `roots` drives both bots before its [`Moment::Settled`] hook.
pub const SETTLE: Duration = Duration::from_secs(2);

/// One account the region already has. The password is not printed.
pub struct Account {
    pub first_name: String,
    pub last_name: String,
    pub password: String,
    /// GridUser and Presence key. Nil is refused before login.
    pub principal_id: Uuid,
}

/// A region next to the one [`Harness::region_id`] names.
///
/// `x` and `y` are map tiles. The handle is [`region_handle`].
pub struct Neighbour {
    pub region_id: Uuid,
    pub x: u32,
    pub y: u32,
    pub home_x: u32,
    pub home_y: u32,
    /// Expected resting avatar centre at the one-way hop destination.
    pub hop_landing_z: f32,
}

/// A second shirt the grid seeded before the walker logged in (Q937 FIX 3).
///
/// Two ids and neither is drawn: the harness chose both, posted the asset under
/// one and added the item under the other, and checked each answer. The step
/// that wears it then compares the resolved pair against these two, so the pair
/// it checks is a pair nothing in the region could have invented by copying the
/// item the avatar already wears.
///
/// The point of the second shirt is the **asset** half. A wearable item whose
/// asset is a texture would still satisfy the pin's copy:
/// `AvatarFactoryModule.cs` 966 reads the inventory item and 970 copies its
/// `AssetID` without looking at the type, so a region can answer the exact pair
/// it was given while the shirt slot points at an image. The seeded asset is
/// clothing type 5 and is built from the pin's own `LLWearable` document, so a
/// region that answers with the asset the account already wore is wrong and the
/// step says so.
#[derive(Clone, Copy, Debug)]
pub struct SeededShirt {
    /// The inventory item's id, the one `ADDITEM` named and the one the
    /// region's wearables update must list in the shirt slot.
    pub item: Uuid,
    /// The asset id stored on that item, the one `POST /assets` named and the
    /// one the region's wearables update must resolve it to.
    pub asset: Uuid,
}

/// What `live run` knows about the region. Passwords stay out of `Debug`.
pub struct Harness {
    pub login_uri: String,
    pub region_id: Uuid,
    pub owner: Account,
    pub chat: Account,
    pub texture: Vec<u8>,
    pub library_texture: Uuid,
    /// HTTP exchanges recorded while [`run`] is in progress.
    pub http_trace: std::sync::Arc<crate::trace::HttpTrace>,
    /// Region stdout. Logout is confirmed here when `LogoutReply` is dropped.
    pub region_log: std::path::PathBuf,
    /// Require the viewer's wire acknowledgement; do not accept a server log.
    pub require_logout_reply: bool,
    /// Set by grid mode. Standalone leaves this empty, and `all` then stays
    /// the seven names from the registration table.
    pub neighbour: Option<Neighbour>,
    /// Presence and GridUser listener. Robust in grid mode, the region in
    /// standalone. The hook reads it; the login itself uses [`Harness::login_uri`].
    pub service_probe: String,
    /// Runs before every [`enter`]. The harness waits for the account to settle.
    pub before_login: LoginGate,
    /// Runs at the end of every [`enter`] that succeeded, and once more when a
    /// stored-prim run has the whole scene. `None` does nothing.
    pub after_login: Option<AfterLogin>,
    /// Region metrics listener. Set for the Ferroan `roots` scenario.
    /// The C# region leaves this empty.
    pub metrics: Option<String>,
    /// Visual-parameter bytes the avatar service stored before login.
    /// `None` only requires a non-empty parameter block.
    pub stored_visual_params: Option<Vec<u8>>,
    /// The home region is Ferroan (`--region ferroan`). `object-cross` then
    /// stops at the eastbound arrival: the crossing back is P2.10c.
    pub home_ferroan: bool,
    /// The home region's remote console, which the grid harness sets for the
    /// Ferroan side of `script-teleport`: the bot issues `teleport home`
    /// through it once the scene has settled. The C# side is triggered by
    /// the capture patch's probe module instead and leaves this `None`.
    pub home_console: Option<RegionConsole>,
    /// Every session this run's logins issued, per principal (Q808).
    /// [`enter_prepared`] records each login reply's session; the grid
    /// harness's post-run settle reads the ledger to tell a presence row
    /// this run left behind from one an earlier run or another user left,
    /// and to recover at most one leftover Presence row per user per run.
    /// A run shares one ledger across every bot run it makes.
    pub login_sessions: std::sync::Arc<crate::session_ledger::SessionLedger>,
    /// What a scripted-object set's scripts must say, from which object, and
    /// where that object stands (Q895, row P4.20d3c).
    /// [`crate::scripted_objects::witness`] waits for every pair, so an object
    /// whose script never started is reported as a failure of the set-up and not
    /// as a result of the test, and a line heard from an object the set does not
    /// name is not a start. The position is what makes an out-of-range object
    /// reachable: the pin bounds chat by distance, so the witness walks to the
    /// objects that stay silent where they stand rather than reporting a set-up
    /// failure that is only a long way off. Empty for every run that installed
    /// no set, and the caller that fills it in calls the witness once per leg
    /// rather than from [`run`]: a sequence scenario reaches `run` once per
    /// scenario of its selection, and `run_bot` is reached once per leg too, so
    /// the one registered row that sets `login_probe` — `login`, `register.rs`
    /// 589-602, guard `grid.rs` 2090 — runs the witness twice and every other
    /// row once, though the report carries one witness line either way.
    pub scripted_witnesses: Vec<crate::scripted_objects::Expected>,
    /// The second shirt the grid seeded for a first-hour walk (Q937 FIX 3):
    /// the inventory item and the asset on it, both ids the run chose. Set by
    /// `grid.rs`'s `run_bot` from the seed it made before any region started;
    /// `None` on every other run, and the first-hour walk's clothes step is
    /// then `Unready` rather than a failure of the region.
    pub shirt: Option<SeededShirt>,
}

/// The home region's remote console: its HTTP base, the console user and the
/// password. Both are synthetic test credentials the harness generates, and
/// the scenario reads the command's answer line from `/ReadResponses`.
pub struct RegionConsole {
    pub url: String,
    pub user: String,
    pub pass: String,
}

/// Region handle from map tiles, as `Util.RegionGridLocToHandle` packs it.
pub fn region_handle(x: u32, y: u32) -> u64 {
    (u64::from(x) << 40) | (u64::from(y) << 8)
}

/// The scenarios `all` runs, in order.
pub fn names() -> &'static [&'static str] {
    crate::register::names()
}

pub fn selection(name: &str) -> Option<&'static [&'static str]> {
    crate::register::selection(name)
}

/// Run the named scenario, or every scenario when `name` is `all`.
/// The returned text is the report. An error is a report that failed.
pub async fn run(name: &str, harness: &Harness) -> Result<String, String> {
    harness.http_trace.scope(run_traced(name, harness)).await
}

async fn run_traced(name: &str, harness: &Harness) -> Result<String, String> {
    if !world::is_j2c(&harness.texture) {
        return Err("the texture does not start with a JPEG 2000 codestream".to_string());
    }
    let http = login::http_client().map_err(|error| error.to_string())?;
    match crate::register::get(name).map(|row| row.bot) {
        Some(Bot::Caps) => {
            let (mut session, login) = enter(&http, harness, &harness.owner, "last").await?;
            let line = crate::caps_probe::run(&http, &mut session, &login.seed_capability).await?;
            leave(harness, &mut session, &harness.owner).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::Neighbour) => {
            let line = teleport_neighbour(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::Hop) => {
            let line = teleport_hop(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::Roots) => {
            let line = roots_scenario(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::Uploads) => {
            let line = uploads_scenario(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::ObjectCross) => object_cross::run(&http, harness).await,
        Some(Bot::Attach) => attach::run(&http, harness).await,
        Some(Bot::SeatedCross) => seated_cross::run(&http, harness).await,
        Some(Bot::SeatedSit) => seeded_sit::run(&http, harness).await,
        Some(Bot::PrimArrival) => prim_arrival::run(&http, harness).await,
        Some(Bot::MaterialOverride) => material_override::run(&http, harness).await,
        Some(Bot::ObjectProperties) => object_properties::run(&http, harness).await,
        Some(Bot::ObjectCulling) => object_culling::run(&http, harness).await,
        Some(Bot::ObjectCullingEdge) => object_culling_edge::run(&http, harness).await,
        Some(Bot::RezPrim) => rez_prim::run(&http, harness).await,
        Some(Bot::RezRay) => rez_ray::run(&http, harness).await,
        Some(Bot::EditTransform) => edit_transform::run(&http, harness).await,
        Some(Bot::EditLinkset) => edit_linkset::run(&http, harness).await,
        Some(Bot::PermDeny) => perm_deny::run(&http, harness).await,
        Some(Bot::PhysicsCourse) => physics_course::run(&http, harness).await,
        Some(Bot::TempObjects) => temp_objects::run(&http, harness).await,
        Some(Bot::FirstHour) => first_hour::run(&http, harness).await,
        Some(Bot::LocalTeleport) => script_local_teleport::run(name, &http, harness).await,
        Some(Bot::Probes) => probes_scenario(&http, harness).await,
        Some(Bot::Stored(kind)) => {
            let (count, throttle, handoff) = match kind {
                crate::register::Stored::Load => (
                    PRIM_LOAD_COUNT,
                    ArrivalThrottle::Task(PrimTrace::Load),
                    true,
                ),
                crate::register::Stored::Handoff => (
                    PRIM_CAPTURE_COUNT,
                    ArrivalThrottle::Task(PrimTrace::Arrival(HANDOFF_TASK_BPS)),
                    true,
                ),
                crate::register::Stored::Capture => {
                    let count = if crate::register::get(name).is_some_and(|row| row.viewer_cache) {
                        COMPRESSED_STORE_PARTS
                    } else {
                        PRIM_CAPTURE_COUNT
                    };
                    (count, ArrivalThrottle::Default, false)
                }
            };
            let (mut session, _) =
                enter_with_throttle(&http, harness, &harness.owner, "last", throttle).await?;
            let result = wait_for_stored_prims(&mut session, count).await;
            if result.is_ok()
                && let Some(hook) = &harness.after_login
            {
                hook(harness.owner.principal_id, Moment::Scene);
            }
            let logout = leave(harness, &mut session, &harness.owner).await;
            result?;
            logout?;
            if handoff {
                let records = session
                    .take_arrival_records()
                    .ok_or("missing handoff viewer capture")?;
                let bytes = ferroan_capture::write_capture(&records).map_err(|e| e.to_string())?;
                std::fs::write(harness.region_log.with_extension("viewer.cap"), bytes)
                    .map_err(|e| e.to_string())?;
            }
            let received = if crate::register::get(name).is_some_and(|row| row.viewer_cache) {
                "stored prim updates"
            } else {
                "distinct full prim updates"
            };
            Ok(format!(
                "{name}: viewer received {count} {received}\nlive: run passed"
            ))
        }
        Some(Bot::Avatars) => {
            let line = avatars_scenario(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::Animations) => {
            let line = animations::run(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::ParcelHide) => {
            let line = parcel_hide::run(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::Bakes) => {
            let line = bakes::run(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::SetAppearance) => {
            let line = set_appearance::run(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::GroupActivate) => {
            let line = group_activate::run(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(Bot::ScriptTeleport) => {
            let line = script_teleport::run(&http, harness).await?;
            Ok(format!("{line}\nlive: run passed"))
        }
        Some(
            Bot::Login
            | Bot::Walk
            | Bot::Chat
            | Bot::Build
            | Bot::Teleport
            | Bot::Texture
            | Bot::Inventory
            | Bot::All
            | Bot::Assets,
        ) => run_selected(name, harness, &http).await,
        Some(
            Bot::ChildView
            | Bot::ChildTeleport
            | Bot::ParcelTiming
            | Bot::ParcelProperties
            | Bot::ParcelOverlay
            | Bot::Limits
            | Bot::Report
            | Bot::Ferrobot,
        )
        | None => Err(crate::register::bot_unknown(name)),
    }
}

async fn run_selected(
    name: &str,
    harness: &Harness,
    http: &reqwest::Client,
) -> Result<String, String> {
    let Some(names) = selection(name) else {
        return Err(crate::register::bot_unknown(name));
    };
    let mut lines = Vec::new();
    for scenario in names {
        let step = match crate::register::get(scenario).map(|row| row.bot) {
            Some(Bot::Login) => login_scenario(http, harness).await,
            Some(Bot::Walk) => walk_scenario(http, harness).await,
            Some(Bot::Chat) => chat_scenario(http, harness).await,
            Some(Bot::Build) => build_scenario(http, harness).await,
            Some(Bot::Teleport) => teleport_scenario(http, harness).await,
            Some(Bot::Texture) => texture_scenario(http, harness).await,
            Some(Bot::Inventory) => inventory_scenario(http, harness).await,
            _ => Err(format!("unknown scenario {scenario}")),
        };
        step.map(|line| lines.push(line)).map_err(|error| {
            lines.push(format!("{scenario}: fail ({error})"));
            lines.join("\n")
        })?;
    }
    if crate::register::get(name).is_some_and(|row| row.bot == Bot::All)
        && harness.neighbour.is_some()
    {
        teleport_neighbour(http, harness)
            .await
            .map(|line| lines.push(line))
            .map_err(|error| {
                lines.push(format!("teleport neighbour: fail ({error})"));
                lines.join("\n")
            })?;
    }
    lines.push("live: run passed".to_string());
    Ok(lines.join("\n"))
}

/// Observe control and limited Land on two fresh circuits, including the late initial-data gate.
pub async fn parcel_timing(harness: &Harness) -> Result<String, String> {
    let http = login::http_client().map_err(|e| e.to_string())?;
    for (account, rate) in [(&harness.owner, 512_000.0), (&harness.chat, 8_000.0)] {
        let (mut session, _) =
            enter_with_throttle(&http, harness, account, "last", ArrivalThrottle::Land(rate))
                .await?;
        let result = async {
            if session.region_id() != Some(harness.region_id) {
                return Err("parcel timing viewer arrived on another region".into());
            }
            let observation = Duration::from_secs(2);
            session
                .drive(observation)
                .await
                .map_err(|e| e.to_string())?;
            if rate == 8_000.0 {
                session.set_land_rate(Some(512_000.0));
                session
                    .send_throttles(None)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            receive_overlay(&mut session, 4).await?;
            // Continue acknowledging through the delayed initial-data gate and its Land drain.
            session.drive(observation).await.map_err(|e| e.to_string())
        }
        .await;
        let logout = leave(harness, &mut session, account).await;
        result.and(logout)?;
    }
    Ok("parcel-timing: captured two fresh circuits through logout".into())
}

/// Receive each test account's unredacted ParcelData bodies on a separate circuit.
pub async fn parcel_overlays(harness: &Harness, count: usize) -> Result<[Vec<u8>; 2], String> {
    if !matches!(count, 4 | 16) {
        return Err("parcel capture expects four or sixteen packets".into());
    }
    let http = login::http_client().map_err(|e| e.to_string())?;
    let mut captures = [Vec::new(), Vec::new()];
    for (out, account) in captures.iter_mut().zip([&harness.owner, &harness.chat]) {
        let (mut session, login) = enter(&http, harness, account, "last").await?;
        let result = if session.region_id() == Some(harness.region_id)
            && login.agent_id == account.principal_id
        {
            receive_overlay(&mut session, count).await
        } else {
            Err("parcel capture arrived on the wrong region or account".into())
        };
        let logout = leave(harness, &mut session, account).await;
        *out = result?;
        logout?;
    }
    Ok(captures)
}

async fn receive_overlay(session: &mut Session, count: usize) -> Result<Vec<u8>, String> {
    use ferroan_protocol::{Writer, msgs::ParcelOverlay};
    let mut bodies = vec![None; count];
    let mut received = 0;
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        session.drive(STEP).await.map_err(|e| e.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if packet.id != ParcelOverlay::ID {
                continue;
            }
            let msg = packet
                .decode::<ParcelOverlay>()
                .map_err(|e| e.to_string())?;
            let seq = msg.parcel_data.sequence_id;
            let mut check = Writer::new();
            msg.encode_body(&mut check);
            if check.buf != packet.body || msg.parcel_data.data.len() != 1024 {
                return Err(format!("ParcelOverlay {seq}: invalid captured body"));
            }
            let slot = usize::try_from(seq)
                .ok()
                .and_then(|i| bodies.get_mut(i))
                .ok_or_else(|| format!("out-of-range ParcelOverlay sequence {seq}"))?;
            if let Some(original) = slot {
                if original != &packet.body {
                    return Err(format!("conflicting ParcelOverlay {seq}"));
                }
            } else {
                *slot = Some(packet.body);
                received += 1;
            }
        }
        if received == count {
            return Ok(bodies.into_iter().flatten().flatten().collect());
        }
    }
    Err(format!(
        "viewer received {received} of {count} ParcelOverlay packets"
    ))
}

/// Wait for the full set of fixture parts, including the linked child.
async fn wait_for_stored_prims(session: &mut Session, count: usize) -> Result<(), String> {
    let mut ids = std::collections::BTreeSet::new();
    let deadline = std::time::Instant::now()
        + Duration::from_secs(if count == PRIM_LOAD_COUNT { 60 } else { 15 });
    while std::time::Instant::now() < deadline {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if packet.id == ObjectUpdate::ID {
                let update = packet
                    .decode::<ObjectUpdate>()
                    .map_err(|error| error.to_string())?;
                for block in update.object_data {
                    if block.p_code != 47 {
                        ids.insert(block.full_id);
                        if ids.len() > count {
                            return Err("unexpected extra stored prim".into());
                        }
                    }
                }
            }
            if packet.id == ObjectUpdateCompressed::ID {
                let update = packet
                    .decode::<ObjectUpdateCompressed>()
                    .map_err(|error| error.to_string())?;
                for block in update.object_data {
                    let bytes = block
                        .data
                        .get(..16)
                        .ok_or("compressed prim update is shorter than a UUID")?;
                    let id = Uuid::from_slice(bytes).map_err(|error| error.to_string())?;
                    ids.insert(id);
                    if ids.len() > count {
                        return Err("unexpected extra stored prim".into());
                    }
                }
            }
        }
        if ids.len() == count {
            return Ok(());
        }
    }
    Err(format!(
        "expected {count} stored prims, received {}",
        ids.len()
    ))
}

/// The empty-cache bit (value 2) is clear. Cachable parts arrive as `ObjectUpdateCached`.
/// The animated mesh and the physical root arrive as full updates. Each probed
/// local id is then named in one `RequestMultipleObjects`, and the region
/// answers with `ObjectUpdateCompressed`.
async fn probes_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let probes = COMPRESSED_STORE_PARTS - 1;
    let full_count = PROBE_STORE_PARTS - probes;
    let row = crate::register::get("prim-probes").ok_or("prim-probes is not registered")?;
    let flags = crate::session::handshake_flags(row.cache_empty);
    let (mut session, _) = enter_prepared(
        http,
        harness,
        &harness.owner,
        "last",
        ArrivalThrottle::Default,
        |session| session.set_handshake_flags(flags),
    )
    .await?;
    let result = wait_for_probes_and_request(&mut session, probes, full_count).await;
    let logout = leave(harness, &mut session, &harness.owner).await;
    result?;
    logout?;
    Ok(format!(
        "prim-probes: viewer received {probes} cached probes and {full_count} full prims, requested each probe, and received the compressed replies\nlive: run passed"
    ))
}

async fn wait_for_probes_and_request(
    session: &mut Session,
    probes: usize,
    full_count: usize,
) -> Result<(), String> {
    let mut probed = std::collections::BTreeSet::new();
    let mut full = std::collections::BTreeSet::new();
    let mut compressed = std::collections::BTreeSet::new();
    let mut requested = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while std::time::Instant::now() < deadline {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if packet.id == ObjectUpdateCached::ID {
                let update = packet
                    .decode::<ObjectUpdateCached>()
                    .map_err(|error| error.to_string())?;
                for block in update.object_data {
                    probed.insert(block.id);
                }
            } else if packet.id == ObjectUpdate::ID {
                let update = packet
                    .decode::<ObjectUpdate>()
                    .map_err(|error| error.to_string())?;
                for block in update.object_data {
                    if block.p_code != 47 {
                        full.insert(block.id);
                    }
                }
            } else if requested && packet.id == ObjectUpdateCompressed::ID {
                let update = packet
                    .decode::<ObjectUpdateCompressed>()
                    .map_err(|error| error.to_string())?;
                for block in update.object_data {
                    let bytes = block
                        .data
                        .get(16..20)
                        .ok_or("compressed prim update is shorter than a local id")?;
                    let id = u32::from_le_bytes(
                        bytes
                            .try_into()
                            .map_err(|_| "compressed prim update is shorter than a local id")?,
                    );
                    compressed.insert(id);
                }
            }
        }
        if !requested && probed.len() == probes && full.len() == full_count {
            if probed.intersection(&full).next().is_some() {
                return Err("a full prim was also probed".into());
            }
            let agent = session.agent();
            let mut request = RequestMultipleObjects::default();
            request.agent_data.agent_id = agent.agent_id;
            request.agent_data.session_id = agent.session_id;
            request.object_data = probed
                .iter()
                .map(|id| request_multiple_objects::ObjectData {
                    cache_miss_type: 0,
                    id: *id,
                })
                .collect();
            session
                .send(&request, true)
                .await
                .map_err(|error| error.to_string())?;
            requested = true;
        }
        if requested && probed.iter().all(|id| compressed.contains(id)) {
            return Ok(());
        }
    }
    Err(format!(
        "expected {probes} probes, {full_count} full prims and their compressed replies; saw {} probes, {} full and {} compressed",
        probed.len(),
        full.len(),
        compressed.len()
    ))
}

async fn login_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut session, _) = enter(http, harness, &harness.owner, "last").await?;
    let region = session.region_id().ok_or("the handshake set no region")?;
    if region != harness.region_id {
        let _ = leave(harness, &mut session, &harness.owner).await;
        return Err(format!("region {region}"));
    }
    if let Err(error) = require_avatar(
        &mut session,
        &harness.owner,
        harness.stored_visual_params.as_deref(),
    )
    .await
    {
        let _ = leave(harness, &mut session, &harness.owner).await;
        return Err(error);
    }
    leave(harness, &mut session, &harness.owner).await?;
    Ok("login: pass".to_string())
}

/// The avatar is not a cloud: one avatar `ObjectUpdate` and one unbaked
/// `AvatarAppearance` for this agent, on this login circuit. When `stored`
/// is set, those visual-parameter bytes have to be the stored appearance.
async fn require_avatar(
    session: &mut Session,
    account: &Account,
    stored: Option<&[u8]>,
) -> Result<(), String> {
    let agent = session.agent().agent_id;
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let mut saw_object = false;
    let mut saw_appearance = false;
    while std::time::Instant::now() < deadline && !(saw_object && saw_appearance) {
        session
            .drive(Duration::from_millis(200))
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if packet.id == ObjectUpdate::ID
                && let Ok(message) = packet.decode::<ObjectUpdate>()
            {
                saw_object |= message.object_data.iter().any(|object| {
                    object.p_code == 47
                        && object.material == 4
                        && object.full_id == agent
                        && object.object_data.len() == 76
                        && name_has(&object.name_value, &account.first_name)
                        && name_has(&object.name_value, &account.last_name)
                });
            }
            if packet.id == AvatarAppearance::ID
                && let Ok(message) = packet.decode::<AvatarAppearance>()
            {
                let params: Vec<u8> = message
                    .visual_param
                    .iter()
                    .map(|param| param.param_value)
                    .collect();
                let params_match = match stored {
                    Some(expected) => params.as_slice() == expected,
                    None => !params.is_empty(),
                };
                saw_appearance |= message.sender.id == agent
                    && params_match
                    && !message.object_data.texture_entry.is_empty()
                    && message.appearance_data.is_empty()
                    && message.appearance_hover.len() == 1;
            }
        }
    }
    if !saw_object || !saw_appearance {
        return Err(format!(
            "avatar appearance missing (object {saw_object}, appearance {saw_appearance})"
        ));
    }
    Ok(())
}

fn name_has(bytes: &[u8], name: &str) -> bool {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end])
        .map(|text| text.contains(name))
        .unwrap_or(false)
}

/// The current circuit's root-arrival data. Session identity stays private to
/// the test harness and must not be printed or included in public reports.
pub struct RootArrival {
    pub agent_id: Uuid,
    pub session_id: Uuid,
    pub region_id: Uuid,
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub region_handle: u64,
}

/// Inspect service state after the actual arrival and before logout. Continue
/// driving the circuit during the bounded observer, then attempt logout even
/// when the observer fails. Ordinary scenarios do not need a service observer.
pub async fn run_login_observed<F, Fut>(harness: &Harness, observe: F) -> Result<String, String>
where
    F: FnOnce(RootArrival) -> Fut,
    Fut: std::future::Future<Output = Result<String, String>>,
{
    harness.http_trace.scope(async {
        let http = login::http_client().map_err(|error| error.to_string())?;
        let (mut session, _) = enter(&http, harness, &harness.owner, "last").await?;
        let observed = async {
            let region = session.region_id().ok_or("the handshake set no region")?;
            if region != harness.region_id { return Err("arrival region differs from the test region".to_owned()); }
            let mut arrival = None;
            while let Some(packet) = session.poll_inbox() {
                if packet.id == ferroan_protocol::msgs::AgentMovementComplete::ID {
                    let message = packet.decode::<ferroan_protocol::msgs::AgentMovementComplete>().map_err(|_| "invalid arrival message")?;
                    if message.agent_data.agent_id == session.agent().agent_id && message.agent_data.session_id == session.agent().session_id {
                        arrival = Some(message);
                    }
                }
            }
            let arrival = arrival.ok_or("the ready circuit has no current arrival message")?;
            let future = observe(RootArrival {
                agent_id: arrival.agent_data.agent_id,
                session_id: arrival.agent_data.session_id,
                region_id: region,
                position: arrival.data.position.to_array(),
                look_at: arrival.data.look_at.to_array(),
                region_handle: arrival.data.region_handle,
            });
            tokio::pin!(future);
            let deadline = tokio::time::sleep(Duration::from_secs(15));
            tokio::pin!(deadline);
            loop {
                tokio::select! {
                    result = &mut future => break result,
                    _ = &mut deadline => break Err("online service observer exceeded fifteen seconds".to_owned()),
                    result = session.drive(STEP) => { result.map_err(|error| error.to_string())?; while session.poll_inbox().is_some() {} }
                }
            }
        }.await;
        let logout = leave(harness, &mut session, &harness.owner).await;
        match (observed, logout) {
            (Ok(line), Ok(())) => Ok(format!("login: pass\n{line}\nlive: run passed")),
            (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
            (Err(error), Err(logout)) => Err(format!("{error}\nlogout: {logout}")),
        }
    }).await
}

async fn enter_observed_pair(
    http: &reqwest::Client,
    harness: &Harness,
    first: &Account,
    second: &Account,
) -> Result<(ObserverSession, ObserverSession), String> {
    let (session, _) = enter(http, harness, first, "last").await?;
    let mut observer = ObserverSession::new(session, second.principal_id);
    let (login, observation) = observer.during(enter(http, harness, second, "last")).await;
    let error = match (login, observation) {
        (Ok((session, _)), Ok(())) => {
            return Ok((observer, ObserverSession::new(session, first.principal_id)));
        }
        (Ok((mut session, _)), Err(error)) => {
            let _ = leave(harness, &mut session, second).await;
            error
        }
        (Err(error), observed) => observed.err().unwrap_or(error),
    };
    let _ = leave(harness, &mut observer.session, first).await;
    Err(error)
}

/// The staying viewer must witness the walker leaving on the same circuit.
/// Drive and log out both accounts even if a movement assertion failed.
async fn finish_observed_walk(
    harness: &Harness,
    mut watcher: ObserverSession,
    watcher_account: &Account,
    mut walker: ObserverSession,
    walker_account: &Account,
    check: Result<(), String>,
    check_minimap: bool,
) -> Result<(ObservedAvatar, usize), String> {
    let early = watcher.seen.peer_kills();
    let walker_id = watcher.seen.local_id;
    let mut leaving_kills = walker
        .seen
        .killed
        .iter()
        .filter(|&&id| Some(id) == walker_id)
        .count();
    let (left, observation) = watcher
        .during(leave_observing_before_request(
            harness,
            &mut walker.session,
            walker_account,
            |packet| {
                leaving_kills += world::killed(packet)
                    .iter()
                    .filter(|&&id| Some(id) == walker_id)
                    .count();
            },
        ))
        .await;
    drop(walker); // The leaving circuit ends at logout (D70).
    let departure = async {
        check?;
        observation?;
        left?;
        if early != 0 {
            return Err("observer saw the walker killed before logout".into());
        }
        watcher.seen.coarse = None;
        let alone = |view: &ObservedAvatar| {
            !check_minimap
                || view
                    .dots_match(
                        watcher_account.principal_id,
                        walker_account.principal_id,
                        &[watcher_account.principal_id],
                    )
                    .is_ok()
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !(watcher.seen.peer_kills() != 0 && alone(&watcher.seen))
            && std::time::Instant::now() < deadline
        {
            watcher.step().await?;
        }
        if watcher.seen.peer_kills() == 0 {
            return Err(format!(
                "no KillObject for the walker's local id {:?}",
                watcher.seen.local_id
            ));
        }
        // Observe late duplicate kills on the circuit that stays in the region.
        let settle = std::time::Instant::now() + Duration::from_millis(500);
        while std::time::Instant::now() < settle {
            watcher.step().await?;
        }
        watcher.seen.check_departure(leaving_kills)?;
        if check_minimap {
            watcher.seen.dots_match(
                watcher_account.principal_id,
                walker_account.principal_id,
                &[watcher_account.principal_id],
            )?;
        }
        Ok(())
    }
    .await;
    let logout = leave(harness, &mut watcher.session, watcher_account).await;
    departure?;
    logout?;
    Ok((watcher.seen, leaving_kills))
}

async fn walk_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut walker, mut watcher) =
        enter_observed_pair(http, harness, &harness.owner, &harness.chat).await?;
    let moved = observed_forward(&mut walker, &mut watcher).await;
    let (seen, leaving_kills) = finish_observed_walk(
        harness,
        watcher,
        &harness.chat,
        walker,
        &harness.owner,
        moved,
        false,
    )
    .await?;
    Ok(format!(
        "walk: pass (forward movement, observer kills={}, leaving viewer kills={leaving_kills})",
        seen.peer_kills()
    ))
}

async fn observed_forward(
    walker: &mut ObserverSession,
    watcher: &mut ObserverSession,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let (arrival, look, peer_start) = loop {
        walker.step().await?;
        watcher.step().await?;
        if let (Some((pos, look)), Some(_), Some(peer)) = (
            walker.seen.arrival,
            walker.seen.own_position,
            watcher.seen.position,
        ) {
            break (pos, look, peer);
        }
        if std::time::Instant::now() >= deadline {
            return Err("no walker arrival or matching full avatar update".into());
        }
    };
    let facing = world::facing_look(look);
    let forward = world::horizontal_forward(facing);
    let advanced = |pos: Vec3, start: Vec3| {
        Vec3::new(pos.x - start.x, pos.y - start.y, 0.0).dot(forward) >= 1.0
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let mut latest = walker.seen.own_position.unwrap_or(arrival);
    watcher.seen.peer_terse = None;
    loop {
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "forward walk timed out: own {arrival:?} to {latest:?}, observer {peer_start:?} to {:?}",
                watcher.seen.peer_terse
            ));
        }
        let update = world::agent_update(
            walker.session.agent(),
            latest,
            facing,
            world::CONTROL_AT_POS,
        );
        walker
            .session
            .send(&update, false)
            .await
            .map_err(|e| e.to_string())?;
        walker.step().await?;
        watcher.step().await?;
        latest = walker.seen.own_position.unwrap_or(latest);
        if advanced(latest, arrival)
            && watcher
                .seen
                .peer_terse
                .is_some_and(|p| advanced(p, peer_start))
        {
            break;
        }
    }
    let stop = world::agent_update(walker.session.agent(), latest, facing, 0);
    walker
        .session
        .send(&stop, false)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

async fn chat_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    const SAY: &str = "ferroan harness chat";
    const DEBUG: &str = "ferroan harness debug";
    let (mut listener, _) = enter(http, harness, &harness.chat, "last").await?;
    let (mut speaker, _) = enter(http, harness, &harness.owner, "last").await?;
    let speaker_id = speaker.agent();
    for (channel, text) in [(0, SAY), (i32::MAX, DEBUG)] {
        let mut chat = world::say(speaker_id, text);
        chat.chat_data.channel = channel;
        speaker
            .send(&chat, true)
            .await
            .map_err(|error| error.to_string())?;
    }
    let mut heard_say = false;
    let mut heard_debug = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        speaker
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        listener
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = listener.poll_inbox() {
            if let Some((name, source, chat_type, message)) = world::chat_heard(&packet)
                && source == speaker_id.agent_id
                && name.contains("Test")
                && name.contains("User")
            {
                heard_say |= chat_type == world::CHAT_SAY && message == SAY;
                heard_debug |= chat_type == 6 && message == DEBUG;
            }
        }
        if heard_say && heard_debug {
            break;
        }
    }
    let speaker_out = leave(harness, &mut speaker, &harness.owner).await;
    let listener_out = leave(harness, &mut listener, &harness.chat).await;
    if !heard_say {
        return Err("the second bot did not hear the say on channel 0".to_string());
    }
    if !heard_debug {
        return Err("the second bot did not hear type 6 on DEBUG_CHANNEL".to_string());
    }
    speaker_out?;
    listener_out?;
    Ok("chat: pass".to_string())
}

/// Both harness accounts in the region at once. No chat is sent or required.
async fn roots_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut chat, _) = enter(http, harness, &harness.chat, "last").await?;
    refuse_chat(&mut chat)?;
    let owner_login = enter(http, harness, &harness.owner, "last");
    tokio::pin!(owner_login);
    let owner_result = loop {
        tokio::select! {
            result = &mut owner_login => break result,
            step = chat.drive(STEP) => {
                step.map_err(|error| error.to_string())?;
                refuse_chat(&mut chat)?;
            }
        }
    };
    let (mut owner, _) = match owner_result {
        Ok(pair) => pair,
        Err(error) => {
            let _ = leave(harness, &mut chat, &harness.chat).await;
            return Err(error);
        }
    };
    refuse_chat(&mut owner)?;
    refuse_chat(&mut chat)?;
    if let Some(hook) = &harness.after_login {
        if let Err(error) = drive_both(&mut chat, &mut owner, SETTLE).await {
            let _ = leave_while_driving(harness, &mut chat, &harness.chat, &mut owner).await;
            let _ = leave(harness, &mut owner, &harness.owner).await;
            return Err(error);
        }
        hook(harness.owner.principal_id, Moment::Settled);
    }
    if let Some(metrics) = &harness.metrics {
        let mut sessions: [&mut Session; 2] = [&mut chat, &mut owner];
        if let Err(error) = await_root_agents(http, metrics, 2, &mut sessions).await {
            let _ = leave_while_driving(harness, &mut chat, &harness.chat, &mut owner).await;
            let _ = leave(harness, &mut owner, &harness.owner).await;
            return Err(error);
        }
    }
    leave_while_driving(harness, &mut chat, &harness.chat, &mut owner).await?;
    if let Some(metrics) = &harness.metrics {
        let mut sessions: [&mut Session; 1] = [&mut owner];
        await_root_agents(http, metrics, 1, &mut sessions).await?;
    }
    leave(harness, &mut owner, &harness.owner).await?;
    if let Some(metrics) = &harness.metrics {
        await_root_agents(http, metrics, 0, &mut []).await?;
    }
    Ok("roots: pass".to_string())
}

/// Both harness accounts upload one texture while they are in the region together.
async fn uploads_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut owner, owner_login) = enter(http, harness, &harness.owner, "last").await?;
    let Some(owner_folder) = textures_folder(&owner_login) else {
        let _ = leave(harness, &mut owner, &harness.owner).await;
        return Err("the owner login reply has no Textures folder".to_string());
    };
    let chat_login = enter(http, harness, &harness.chat, "last");
    tokio::pin!(chat_login);
    let chat_result = loop {
        tokio::select! {
            result = &mut chat_login => break result,
            step = owner.drive(STEP) => {
                step.map_err(|error| error.to_string())?;
            }
        }
    };
    let (mut chat, chat_login) = match chat_result {
        Ok(pair) => pair,
        Err(error) => {
            let _ = leave(harness, &mut owner, &harness.owner).await;
            return Err(error);
        }
    };
    let Some(chat_folder) = textures_folder(&chat_login) else {
        let _ = leave(harness, &mut chat, &harness.chat).await;
        let _ = leave(harness, &mut owner, &harness.owner).await;
        return Err("the second login reply has no Textures folder".to_string());
    };
    let owner_upload = upload_texture(http, &owner, owner_folder, &harness.texture).await;
    if let Err(error) = owner.drive(STEP).await {
        let _ = leave(harness, &mut chat, &harness.chat).await;
        let _ = leave(harness, &mut owner, &harness.owner).await;
        return Err(error.to_string());
    }
    let chat_upload = upload_texture(http, &chat, chat_folder, &harness.texture).await;
    let owner_asset = match owner_upload {
        Ok(asset) => asset,
        Err(error) => {
            let _ = leave(harness, &mut chat, &harness.chat).await;
            let _ = leave(harness, &mut owner, &harness.owner).await;
            return Err(format!("owner upload: {error}"));
        }
    };
    let chat_asset = match chat_upload {
        Ok(asset) => asset,
        Err(error) => {
            let _ = leave(harness, &mut chat, &harness.chat).await;
            let _ = leave(harness, &mut owner, &harness.owner).await;
            return Err(format!("second upload: {error}"));
        }
    };
    if owner_asset == chat_asset {
        let _ = leave(harness, &mut chat, &harness.chat).await;
        let _ = leave(harness, &mut owner, &harness.owner).await;
        return Err("both uploads returned the same asset".to_string());
    }
    let owner_bytes = fetch_texture(http, &owner, owner_asset).await;
    let chat_bytes = fetch_texture(http, &chat, chat_asset).await;
    let chat_out = leave(harness, &mut chat, &harness.chat).await;
    let owner_out = leave(harness, &mut owner, &harness.owner).await;
    let owner_bytes = owner_bytes?;
    let chat_bytes = chat_bytes?;
    chat_out?;
    owner_out?;
    if owner_bytes != harness.texture || chat_bytes != harness.texture {
        return Err(format!(
            "uploaded bytes came back as {} and {}, sent {}",
            owner_bytes.len(),
            chat_bytes.len(),
            harness.texture.len()
        ));
    }
    Ok(format!(
        "uploads: pass ({} bytes, two avatars)",
        harness.texture.len()
    ))
}

/// Both harness accounts in the region together. Each bot gets the other's
/// full avatar `ObjectUpdate` and `AvatarAppearance`: the one already there
/// when the other arrives, the newcomer once its initial data is sent. Then
/// the second bot walks east and stops: on both minimaps
/// (`CoarseLocationUpdate`) its dot follows, and each dot ends at the cell of
/// the position that bot last saw. When the second bot leaves, the first
/// gets `KillObject` for the local id it saw, and its minimap lists only
/// itself.
async fn avatars_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut owner, mut chat) =
        enter_observed_pair(http, harness, &harness.owner, &harness.chat).await?;
    let checked = check_avatars(harness, &mut owner, &mut chat).await;
    let (owner_saw, _) = finish_observed_walk(
        harness,
        owner,
        &harness.owner,
        chat,
        &harness.chat,
        checked,
        true,
    )
    .await?;
    let cells = |cells: &[(u8, u8)]| {
        cells
            .iter()
            .map(|(x, y)| format!("{x},{y}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    Ok(format!(
        "avatars: pass (each bot saw the other's local id, appearance and minimap dot and got its name; the unknown id was answered only from the cached miss; the dot followed a walk; KillObject and no dot on leave)\nminimap: the owner saw the second bot's dot at {}",
        cells(&owner_saw.other_cells)
    ))
}

async fn check_avatars(
    harness: &Harness,
    owner: &mut ObserverSession,
    chat: &mut ObserverSession,
) -> Result<(), String> {
    let owner_id = harness.owner.principal_id;
    let chat_id = harness.chat.principal_id;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !(owner.seen.seen() && chat.seen.seen()) && std::time::Instant::now() < deadline {
        owner.step().await?;
        chat.step().await?;
    }
    let early_kill = [owner.seen.local_id, chat.seen.local_id]
        .into_iter()
        .flatten()
        .any(|id| owner.seen.killed.contains(&id) || chat.seen.killed.contains(&id));
    if !(owner.seen.seen() && chat.seen.seen()) || early_kill {
        if early_kill {
            return Err("an avatar was killed while both were in the region".to_string());
        }
        return Err(format!(
            "the bots did not see each other (owner saw full {:?}, appearance {}; second bot saw full {:?}, appearance {})",
            owner.seen.local_id,
            owner.seen.seen(),
            chat.seen.local_id,
            chat.seen.seen()
        ));
    }
    let walked = walk_east(chat, owner).await;
    let dots = walked.and_then(|start| {
        owner.seen.dots_match(owner_id, chat_id, &[owner_id, chat_id])?;
        chat.seen.dots_match(chat_id, owner_id, &[owner_id, chat_id])?;
        let from = (start.x as i32) as u8;
        let walked_to = |cells: &[(u8, u8)]| cells.last().map(|(x, _)| *x);
        let far = |cell: Option<u8>| cell.is_some_and(|x| x >= from.saturating_add(2));
        if !far(walked_to(&owner.seen.other_cells)) || !far(walked_to(&chat.seen.own_cells)) {
            return Err(format!(
                "the walking bot's dot did not follow it east of cell {from} (owner saw cells {:?}, second bot saw its own at {:?})",
                owner.seen.other_cells, chat.seen.own_cells
            ));
        }
        Ok(())
    });
    dots.map_err(|e| format!("minimap: {e}"))?;
    exchange_names(harness, owner, chat).await
}

/// The walking bot goes east under forward control until it is 2.5 m from
/// where it stood, or eight seconds pass, then stops. After a second at rest
/// both bots wait for their next minimap update, which the region sends
/// every 50 frames (about 4.5 s). Both circuits are driven throughout.
/// Returns where the walk started.
async fn walk_east(
    walker: &mut ObserverSession,
    watcher: &mut ObserverSession,
) -> Result<Vec3, String> {
    let start = walker
        .seen
        .own_position
        .ok_or("the walking bot has not seen its own avatar")?;
    let facing = glam::Quat::IDENTITY;
    let mut latest = start;
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    while std::time::Instant::now() < deadline && latest.x - start.x < 2.5 {
        let update = world::agent_update(
            walker.session.agent(),
            latest,
            facing,
            world::CONTROL_AT_POS,
        );
        walker
            .session
            .send(&update, false)
            .await
            .map_err(|error| error.to_string())?;
        walker.step().await?;
        watcher.step().await?;
        latest = walker.seen.own_position.unwrap_or(latest);
    }
    if latest.x - start.x < 2.5 {
        return Err(format!(
            "the walking bot stayed near {:.1},{:.1} under forward control",
            latest.x, latest.y
        ));
    }
    let stopped = std::time::Instant::now();
    let settle = stopped + Duration::from_secs(1);
    let deadline = stopped + Duration::from_secs(12);
    let mut fresh = false;
    while std::time::Instant::now() < deadline {
        if !fresh && std::time::Instant::now() >= settle {
            // Only a list made after the walker stopped counts.
            walker.seen.coarse = None;
            watcher.seen.coarse = None;
            fresh = true;
        }
        if fresh && walker.seen.coarse.is_some() && watcher.seen.coarse.is_some() {
            break;
        }
        // `AgentUpdate` is unreliable: repeat the stop as a viewer does.
        let stop = world::agent_update(walker.session.agent(), latest, facing, 0);
        walker
            .session
            .send(&stop, false)
            .await
            .map_err(|error| error.to_string())?;
        walker.step().await?;
        watcher.step().await?;
        latest = walker.seen.own_position.unwrap_or(latest);
    }
    Ok(start)
}

/// An id no harness grid has: `UUIDNameRequest` for it gets no reply.
pub const UNKNOWN_NAME_ID: Uuid = Uuid::from_u128(0x0f0e_0d0c_0b0a_4984_8984_0102_0304_0506);

fn name_request(ids: &[Uuid]) -> UUIDNameRequest {
    let mut request = UUIDNameRequest::default();
    for id in ids {
        request
            .uuid_name_block
            .push(uuid_name_request::UUIDNameBlock { id: *id });
    }
    request
}

/// Each bot asks for the other's name and for [`UNKNOWN_NAME_ID`], in one
/// `UUIDNameRequest`. Each must get one `UUIDNameReply` with the other's
/// account names. The first request for the unknown id to be looked up gets
/// no reply; the other bot's may come after that miss is cached and then
/// gets `Unknown` and the id (TB89), so at most one of the two is answered,
/// only that way. Then the owner asks for the unknown id again and must get
/// `Unknown` and the id from the cached miss.
async fn exchange_names(
    harness: &Harness,
    owner: &mut ObserverSession,
    chat: &mut ObserverSession,
) -> Result<(), String> {
    let owner_id = harness.owner.principal_id;
    let chat_id = harness.chat.principal_id;
    owner
        .session
        .send(&name_request(&[chat_id, UNKNOWN_NAME_ID]), true)
        .await
        .map_err(|error| error.to_string())?;
    chat.session
        .send(&name_request(&[owner_id, UNKNOWN_NAME_ID]), true)
        .await
        .map_err(|error| error.to_string())?;
    let mut settle_until = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    loop {
        owner.step().await?;
        chat.step().await?;
        unknown_answers(&owner.seen, &chat.seen, 1)?;
        let both = !owner.seen.named(chat_id).is_empty() && !chat.seen.named(owner_id).is_empty();
        match settle_until {
            None if both => {
                settle_until = Some(std::time::Instant::now() + Duration::from_secs(1));
            }
            Some(until) if std::time::Instant::now() >= until => break,
            _ => {}
        }
        if settle_until.is_none() && std::time::Instant::now() >= deadline {
            return Err(format!(
                "UUIDNameReply did not name the other bot (owner got {:?}, second bot got {:?})",
                owner.seen.names, chat.seen.names
            ));
        }
    }
    for (saw, other, account) in [
        (&owner.seen, chat_id, &harness.chat),
        (&chat.seen, owner_id, &harness.owner),
    ] {
        let named = saw.named(other);
        let want = (account.first_name.clone(), account.last_name.clone());
        if named != [want.clone()] {
            return Err(format!(
                "UUIDNameReply named {other} as {named:?}, not once as {want:?}"
            ));
        }
    }
    let before = owner.seen.named(UNKNOWN_NAME_ID).len();
    owner
        .session
        .send(&name_request(&[UNKNOWN_NAME_ID]), true)
        .await
        .map_err(|error| error.to_string())?;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while owner.seen.named(UNKNOWN_NAME_ID).len() == before && std::time::Instant::now() < deadline
    {
        owner.step().await?;
        chat.step().await?;
    }
    if owner.seen.named(UNKNOWN_NAME_ID).len() != before + 1 {
        return Err(format!(
            "the second request for the unknown id got {:?}, not Unknown and the id from the cached miss",
            owner.seen.named(UNKNOWN_NAME_ID)
        ));
    }
    unknown_answers(&owner.seen, &chat.seen, 2)
}

/// Every reply for [`UNKNOWN_NAME_ID`] is `Unknown` and the id, and the two
/// bots got at most `most` of them.
fn unknown_answers(
    owner: &ObservedAvatar,
    chat: &ObservedAvatar,
    most: usize,
) -> Result<(), String> {
    let want = ("Unknown".to_string(), UNKNOWN_NAME_ID.to_string());
    let answers: Vec<_> = owner
        .named(UNKNOWN_NAME_ID)
        .into_iter()
        .chain(chat.named(UNKNOWN_NAME_ID))
        .collect();
    if answers.len() > most || answers.iter().any(|answer| *answer != want) {
        return Err(format!(
            "the region answered the unknown id {answers:?}; at most {most} reply, each Unknown and the id"
        ));
    }
    Ok(())
}

/// Drive both circuits for `span`, refusing any chat either one hears.
async fn drive_both(
    first: &mut Session,
    second: &mut Session,
    span: Duration,
) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + span;
    while tokio::time::Instant::now() < deadline {
        // In turn, so neither drive is cancelled part way.
        first
            .drive(STEP / 2)
            .await
            .map_err(|error| error.to_string())?;
        second
            .drive(STEP / 2)
            .await
            .map_err(|error| error.to_string())?;
        refuse_chat(first)?;
        refuse_chat(second)?;
    }
    Ok(())
}

fn refuse_chat(session: &mut Session) -> Result<(), String> {
    while let Some(packet) = session.poll_inbox() {
        if world::chat_heard(&packet).is_some() {
            return Err("the region sent ChatFromSimulator".to_string());
        }
    }
    Ok(())
}

async fn await_root_agents(
    http: &reqwest::Client,
    metrics: &str,
    want: u64,
    sessions: &mut [&mut Session],
) -> Result<(), String> {
    let root = format!("ferroan_region_root_agents {want}\n");
    let circuits = format!("ferroan_region_circuits {want}\n");
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let url = format!("{}/metrics", metrics.trim_end_matches('/'));
    loop {
        let response = http
            .get(&url)
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map_err(|error| format!("metrics: {error}"))?;
        if !response.status().is_success() {
            return Err(format!("metrics status {}", response.status()));
        }
        let body = response
            .text()
            .await
            .map_err(|error| format!("metrics: {error}"))?;
        if body.contains(&root)
            && body.contains(&circuits)
            && body.contains("ferroan_region_child_agents 0\n")
        {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "ferroan_region_root_agents was not {want} with child agents 0"
            ));
        }
        if sessions.is_empty() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        for session in sessions.iter_mut() {
            session
                .drive(STEP)
                .await
                .map_err(|error| error.to_string())?;
            refuse_chat(session)?;
        }
    }
}

async fn leave_while_driving(
    harness: &Harness,
    leaving: &mut Session,
    account: &Account,
    staying: &mut Session,
) -> Result<(), String> {
    let logout = leave(harness, leaving, account);
    tokio::pin!(logout);
    loop {
        tokio::select! {
            result = &mut logout => return result,
            step = staying.drive(STEP) => {
                step.map_err(|error| error.to_string())?;
                refuse_chat(staying)?;
            }
        }
    }
}

async fn build_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut owner, _) = enter(http, harness, &harness.owner, "last").await?;
    let (mut other, _) = enter(http, harness, &harness.chat, "last").await?;
    let owner_agent = owner.agent();
    let stand = world::agent_update(
        owner_agent,
        Vec3::new(128.0, 128.0, 24.0),
        glam::Quat::IDENTITY,
        0,
    );
    owner
        .send(&stand, true)
        .await
        .map_err(|error| error.to_string())?;
    let other_agent = other.agent();
    let other_stand = world::agent_update(
        other_agent,
        Vec3::new(128.0, 128.0, 24.0),
        glam::Quat::IDENTITY,
        0,
    );
    other
        .send(&other_stand, true)
        .await
        .map_err(|error| error.to_string())?;
    let scale = Vec3::new(0.5, 0.5, 0.5);
    let place = Vec3::new(128.0, 130.0, 22.0);
    let prim = world::box_at(owner_agent, place, scale);
    owner
        .send(&prim, true)
        .await
        .map_err(|error| error.to_string())?;
    let seen = wait_object(&mut owner, &mut other, |object| {
        object.pcode == world::PCODE_PRIM
            && near_vec(object.scale, [scale.x, scale.y, scale.z], 0.15)
    })
    .await
    .map_err(|failure| failure.message)?;
    let renamed = "Ferroan Harness Prim";
    let name = world::rename(owner_agent, seen.local_id, renamed);
    owner
        .send(&name, true)
        .await
        .map_err(|error| error.to_string())?;
    wait_name(&mut owner, &mut other, seen.full_id, renamed).await?;
    let moved = Vec3::new(140.0, 130.0, 22.0);
    let scaled = Vec3::new(1.5, 0.5, 2.0);
    let position = world::transform(owner_agent, seen.local_id, world::UPDATE_POSITION, moved);
    let sized = world::transform(owner_agent, seen.local_id, world::UPDATE_SCALE, scaled);
    owner
        .send(&position, true)
        .await
        .map_err(|error| error.to_string())?;
    owner
        .send(&sized, true)
        .await
        .map_err(|error| error.to_string())?;
    let updated = wait_object(&mut owner, &mut other, |object| {
        object.full_id == seen.full_id
            && near_vec(object.position, [moved.x, moved.y, moved.z], 1.0)
            && near_vec(object.scale, [scaled.x, scaled.y, scaled.z], 0.15)
    })
    .await
    .map_err(|failure| failure.message)?;
    let delete = world::delete_object(owner_agent, updated.local_id);
    owner
        .send(&delete, true)
        .await
        .map_err(|error| error.to_string())?;
    wait_kill(&mut owner, &mut other, updated.local_id).await?;
    leave(harness, &mut owner, &harness.owner).await?;
    leave(harness, &mut other, &harness.chat).await?;
    Ok("build: pass".to_string())
}

const CROSS: Duration = Duration::from_secs(45);
const ARRIVE_AT: Vec3 = Vec3::new(128.0, 128.0, 30.0);

async fn teleport_neighbour(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let neighbour = harness
        .neighbour
        .as_ref()
        .ok_or("neighbour teleport needs a grid-mode harness")?;
    let (session, _) = enter(http, harness, &harness.owner, "last").await?;
    // Circuits the source region kept as children. The return hop reuses
    // one instead of sending a second UseCircuitCode.
    let mut parked: Vec<Session> = Vec::new();
    let away = match cross_to(
        http,
        session,
        region_handle(neighbour.x, neighbour.y),
        &mut parked,
        None,
    )
    .await
    {
        Ok(session) => session,
        Err(error) => return Err(error),
    };
    if away.region_id() != Some(neighbour.region_id) {
        return Err(format!(
            "landed in {:?}, expected {}",
            away.region_id(),
            neighbour.region_id
        ));
    }
    let home = cross_to(
        http,
        away,
        region_handle(neighbour.home_x, neighbour.home_y),
        &mut parked,
        None,
    )
    .await?;
    if home.region_id() != Some(harness.region_id) {
        return Err(format!(
            "returned to {:?}, expected {}",
            home.region_id(),
            harness.region_id
        ));
    }
    let mut home = home;
    leave(harness, &mut home, &harness.owner).await?;
    // Child circuits stay open until the regions are stopped. LogoutRequest
    // on them would close an agent that is no longer root there.
    drop(parked);
    Ok(format!(
        "teleport neighbour: pass ({},{} and back)",
        neighbour.x, neighbour.y
    ))
}

/// One hop onto the neighbour. The source keeps the child circuit.
/// The return hop is a separate check. Logout waits until the destination
/// avatar has stopped moving vertically, so both hop runs store the landing.
async fn teleport_hop(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let neighbour = harness
        .neighbour
        .as_ref()
        .ok_or("neighbour hop needs a grid-mode harness")?;
    let (session, _) = enter(http, harness, &harness.owner, "last").await?;
    let mut parked: Vec<Session> = Vec::new();
    let mut landing = HopLanding::new(neighbour.hop_landing_z);
    let away = cross_to(
        http,
        session,
        region_handle(neighbour.x, neighbour.y),
        &mut parked,
        Some(&mut landing),
    )
    .await?;
    if away.region_id() != Some(neighbour.region_id) {
        return Err(format!(
            "landed in {:?}, expected {}",
            away.region_id(),
            neighbour.region_id
        ));
    }
    let mut away = away;
    wait_for_hop_landing(&mut away, &mut parked, landing).await?;
    leave(harness, &mut away, &harness.owner).await?;
    drop(parked);
    Ok(format!(
        "teleport hop: pass ({},{})",
        neighbour.x, neighbour.y
    ))
}

/// Pin9 may suppress a slow position change within 5 cm of the last send
/// (ScenePresence.cs 4060, 4122–4126). Allow that distance around the
/// expected resting centre when looking for the landing on the wire.
const HOP_LANDING_TOLERANCE: f32 = 0.05;
const HOP_STILL_MOTION: f32 = 0.0005;
const HOP_QUIET: Duration = Duration::from_millis(400);
const HOP_STILL_LIMIT_MS: u64 = 5_000;
const HOP_STILL_LIMIT: Duration = Duration::from_millis(HOP_STILL_LIMIT_MS);

struct HopLanding {
    expected_z: f32,
    local_id: Option<u32>,
    last_z: Option<f32>,
    /// Height and time at the start of the current quiet interval.
    quiet_from: Option<(f32, Instant)>,
}

impl HopLanding {
    fn new(expected_z: f32) -> Self {
        Self {
            expected_z,
            local_id: None,
            last_z: None,
            quiet_from: None,
        }
    }

    fn observe(&mut self, packet: &ferroan_protocol::IncomingPacket, owner: Uuid, now: Instant) {
        for object in world::objects_in(packet) {
            if object.full_id == owner && object.pcode == world::PCODE_AVATAR {
                if self.local_id != Some(object.local_id) {
                    self.quiet_from = None;
                }
                self.local_id = Some(object.local_id);
                self.sample(object.position[2], now);
            }
        }
        for (id, avatar, position) in world::terse_in(packet) {
            if avatar && self.local_id == Some(id) {
                self.sample(position.z, now);
            }
        }
    }

    fn sample(&mut self, z: f32, now: Instant) {
        self.last_z = Some(z);
        if !z.is_finite() || (z - self.expected_z).abs() > HOP_LANDING_TOLERANCE {
            self.quiet_from = None;
        } else if !self
            .quiet_from
            .is_some_and(|(start_z, _)| (z - start_z).abs() <= HOP_STILL_MOTION)
        {
            self.quiet_from = Some((z, now));
        }
    }

    fn settled(&self, now: Instant) -> bool {
        self.quiet_from
            .is_some_and(|(_, since)| now.duration_since(since) >= HOP_QUIET)
    }
}

/// Drive the destination until the avatar has landed, then the caller logs out.
///
/// Pin9 writes `LastPosition` twice on a cross. `ActivityDetector.OnMakeRootAgent`
/// queues `DoOnMakeRootAgent`, which stores `AbsolutePosition` when that
/// delegate runs (`ActivityDetector.cs` 72–91 at `41f18f983bb2bfc82e033fed410d361ba57d5aa4`),
/// and `OnConnectionClose` stores it again (100–119). Logging out during the
/// fall makes the two servers sample different instants. `ScenePresence.Update`
/// sends no slow move of `POSITION_SMALLTOLERANCE` 0.05 m or less (4060,
/// 4122–4126), so this wait can only see the motion the region still sends.
/// The child circuit stays up for the same reason the hop parked it.
async fn wait_for_hop_landing(
    away: &mut Session,
    parked: &mut Vec<Session>,
    mut landing: HopLanding,
) -> Result<(), String> {
    let agent = away.agent().agent_id;
    let started = Instant::now();
    loop {
        while let Some(packet) = away.poll_inbox() {
            if let Some(reason) = world::teleport_failure(&packet) {
                return Err(format!("teleport failed: {reason}"));
            }
            landing.observe(&packet, agent, Instant::now());
        }
        let now = Instant::now();
        let elapsed = now.duration_since(started);
        if elapsed >= HOP_STILL_LIMIT {
            ferroan_diag::refuse(
                ferroan_diag::BOT_HOP_STILL,
                ferroan_diag::Kind::Hard,
                HOP_STILL_LIMIT_MS,
                u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
                "bot",
            );
            return Err(format!(
                "no confirmed owner landing before bot.hop-still (local ID {:?}, last Z {:?}, expected {})",
                landing.local_id, landing.last_z, landing.expected_z
            ));
        }
        if landing.settled(now) {
            return Ok(());
        }
        let (destination, ()) = tokio::join!(
            away.drive(STEP.min(HOP_STILL_LIMIT - elapsed)),
            drive_parked(parked)
        );
        destination.map_err(|error| error.to_string())?;
    }
}

/// `TeleportLocationRequest`, then the destination circuit.
///
/// The bot polls the source event queue. A destination we have not seen
/// is opened with `UseCircuitCode` when `EnableSimulator` or
/// `TeleportFinish` names `handle`. `CompleteAgentMovement` waits until
/// `TeleportFinish`. The hop is done when the destination sends
/// `AgentMovementComplete`. The source circuit is parked: Tranquillity
/// keeps that child, and a later hop to the same address sends
/// `CompleteAgentMovement` on it instead of a second `UseCircuitCode`.
/// A UDP `TeleportFinish` is accepted as well. Nothing is logged out here.
async fn cross_to(
    http: &reqwest::Client,
    from: Session,
    handle: u64,
    parked: &mut Vec<Session>,
    landing: Option<&mut HopLanding>,
) -> Result<Session, String> {
    cross_to_seeded(http, from, handle, parked, landing)
        .await
        .map(|(session, _)| session)
}

/// [`cross_to`], and the seed capability `TeleportFinish` named.
async fn cross_to_seeded(
    http: &reqwest::Client,
    mut from: Session,
    handle: u64,
    parked: &mut Vec<Session>,
    landing: Option<&mut HopLanding>,
) -> Result<(Session, String), String> {
    let request = world::teleport_to(from.agent(), handle, ARRIVE_AT);
    from.send(&request, true)
        .await
        .map_err(|error| error.to_string())?;
    cross_arrival(http, from, handle, parked, landing).await
}

/// The wait half of [`cross_to_seeded`], shared with the server-initiated
/// teleport: a region that starts the teleport itself sends the same
/// transfer without a request, so `script-teleport` waits from the arrival
/// onward and never sends one. The event-queue hint, the destination
/// circuit and the root resume are the same in both.
async fn cross_arrival(
    http: &reqwest::Client,
    mut from: Session,
    handle: u64,
    parked: &mut Vec<Session>,
    landing: Option<&mut HopLanding>,
) -> Result<(Session, String), String> {
    let eq_url = from.caps().get("EventQueueGet").cloned();
    let deadline = std::time::Instant::now() + CROSS;
    let mut ack = None;
    let mut dest: Option<Dest> = None;
    let mut pending_seed: Option<(SocketAddr, String)> = None;
    let mut next: Option<Session> = None;
    let mut failed = None;
    let mut polling = eq_url.is_some();
    let mut poll = AbortPoll::default();
    if let Some(url) = &eq_url {
        poll.spawn(http, url, ack);
    }

    while failed.is_none() && !crossing_ready(&dest) && std::time::Instant::now() < deadline {
        from.drive(STEP).await.map_err(|error| error.to_string())?;
        drive_parked(parked).await;
        if let Some(session) = next.as_mut() {
            session
                .drive(STEP)
                .await
                .map_err(|error| error.to_string())?;
        }
        let opened = next.as_ref().map(Session::sim_addr);
        note_udp(
            &mut from,
            handle,
            &mut dest,
            &mut pending_seed,
            &mut failed,
            opened,
        )?;
        if poll.is_finished() {
            let Some(task) = poll.take() else {
                return Err("event-queue poll finished without a task".to_string());
            };
            match task.await {
                Ok(Ok(batch)) => {
                    ack = Some(batch.id);
                    for event in batch.events {
                        if let Some(hint) = crate::caps::crossing_hint(&event.message, &event.body)
                        {
                            apply_hint(&mut dest, &mut pending_seed, &hint, handle, opened)?;
                        }
                    }
                }
                // A refused poll and an answered-empty one alike: this loop
                // wants the crossing hint, not proof of the queue's contents.
                Ok(Err(
                    crate::caps::EqPollError::Retry | crate::caps::EqPollError::Unreachable,
                )) => {}
                Ok(Err(crate::caps::EqPollError::Stop)) => polling = false,
                Ok(Err(crate::caps::EqPollError::Fatal(text))) => return Err(text),
                Err(_) => return Err("event queue poll stopped".to_string()),
            }
            if polling && let Some(url) = &eq_url {
                poll.spawn(http, url, ack);
            }
        }
        open_destination(&mut next, &dest, from.agent(), parked).await?;
    }
    drop(poll);

    if let Some(reason) = failed {
        return Err(format!("teleport failed: {reason}"));
    }
    let Some(dest) = dest.filter(|dest| dest.finish) else {
        return Err(format!("no TeleportFinish for handle {handle}"));
    };
    if dest.seed.is_empty() {
        return Err("TeleportFinish has no seed capability".to_string());
    }
    let Some(mut next) = next else {
        return Err("no circuit for the destination".to_string());
    };
    if next.movement_sent() {
        next.resume_as_root(http, &dest.seed, HANDSHAKE)
            .await
            .map_err(|error| error.to_string())?;
    } else {
        next.run_until_ready(http, &dest.seed, HANDSHAKE)
            .await
            .map_err(|error| error.to_string())?;
    }
    // `CompleteAgentMovement` is sent before this returns.
    // Tranquillity V2 is still inside `UpdateAgent` until the destination
    // has made this avatar root.
    // Starting the return hop before `AgentMovementComplete` aborts it.
    wait_for_arrival(&mut from, &mut next, deadline, landing).await?;
    parked.push(from);
    Ok((next, dest.seed))
}

/// Keep child circuits answering pings. A dead socket is dropped so the
/// next hop can open a new one.
async fn drive_parked(parked: &mut Vec<Session>) {
    let mut index = 0;
    while index < parked.len() {
        if parked[index].drive(STEP).await.is_err() {
            parked.swap_remove(index);
        } else {
            index += 1;
        }
    }
}

/// The destination is in the scene when `AgentMovementComplete` arrives.
/// A `TeleportFailed` on the source circuit is the hop failing.
async fn wait_for_arrival(
    from: &mut Session,
    next: &mut Session,
    deadline: std::time::Instant,
    mut landing: Option<&mut HopLanding>,
) -> Result<(), String> {
    let mut source_open = true;
    loop {
        let failed = take_failure(from, source_open);
        let mut arrived = false;
        while let Some(packet) = next.poll_inbox() {
            if let Some(landing) = landing.as_deref_mut() {
                landing.observe(&packet, next.agent().agent_id, Instant::now());
            }
            if packet.id == ferroan_protocol::msgs::AgentMovementComplete::ID {
                arrived = true;
            }
        }
        if let Some(reason) = failed {
            return Err(format!("teleport failed: {reason}"));
        }
        if arrived {
            // The destination sets the root flag at the start of MakeRoot and
            // only then sends this packet. Scene.IncomingUpdateChildAgent polls
            // that flag every 250ms before replying to the source's UpdateAgent.
            // An immediate return can make the presence a child again before
            // that poll observes root. Retain this bounded grace for that C#
            // race even with a proxy timeout long enough for event queues.
            // Source: Scene.cs / ScenePresence.cs, Tranquillity 8583218.
            let settle = std::time::Instant::now() + Duration::from_secs(1);
            while std::time::Instant::now() < settle {
                let was_open = source_open;
                if source_open && from.drive(STEP).await.is_err() {
                    source_open = false;
                }
                next.drive(STEP).await.map_err(|error| error.to_string())?;
                if let Some(reason) = take_failure(from, was_open) {
                    return Err(format!("teleport failed: {reason}"));
                }
            }
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err("no AgentMovementComplete on the destination".to_string());
        }
        if source_open && from.drive(STEP).await.is_err() {
            source_open = false;
        }
        next.drive(STEP).await.map_err(|error| error.to_string())?;
    }
}

struct Dest {
    addr: SocketAddr,
    seed: String,
    finish: bool,
}

fn take_failure(session: &mut Session, open: bool) -> Option<String> {
    if !open {
        return None;
    }
    let mut failed = None;
    while let Some(packet) = session.poll_inbox() {
        if let Some(reason) = world::teleport_failure(&packet) {
            failed = Some(reason);
        }
    }
    failed
}

fn crossing_ready(dest: &Option<Dest>) -> bool {
    dest.as_ref()
        .is_some_and(|dest| dest.finish && !dest.seed.is_empty())
}

fn note_udp(
    session: &mut Session,
    handle: u64,
    dest: &mut Option<Dest>,
    pending_seed: &mut Option<(SocketAddr, String)>,
    failed: &mut Option<String>,
    opened: Option<SocketAddr>,
) -> Result<(), String> {
    while let Some(packet) = session.poll_inbox() {
        if let Some(reason) = world::teleport_failure(&packet) {
            *failed = Some(reason);
        }
        if let Some(arrival) = world::teleport_arrival(&packet) {
            let hint = crate::caps::CrossingHint {
                ip: arrival.sim_ip,
                port: arrival.sim_port,
                handle: Some(arrival.region_handle),
                seed: if arrival.seed_capability.is_empty() {
                    None
                } else {
                    Some(arrival.seed_capability)
                },
                finish: true,
            };
            apply_hint(dest, pending_seed, &hint, handle, opened)?;
        }
    }
    Ok(())
}

/// Remember a destination only when its handle is the one we requested.
/// A seed that arrives first is kept until that handle is known.
fn apply_hint(
    dest: &mut Option<Dest>,
    pending_seed: &mut Option<(SocketAddr, String)>,
    hint: &crate::caps::CrossingHint,
    wanted: u64,
    opened: Option<SocketAddr>,
) -> Result<(), String> {
    let addr = SocketAddr::from((std::net::Ipv4Addr::from(hint.ip), hint.port));
    if let Some(handle) = hint.handle {
        if handle != wanted {
            return Ok(());
        }
        if opened.is_some_and(|opened| opened != addr) {
            return Err("destination hint changed after its circuit was opened".to_string());
        }
        let remembered = pending_seed
            .as_ref()
            .filter(|(pending, _)| *pending == addr)
            .map(|(_, seed)| seed.clone());
        if remembered.is_some() {
            *pending_seed = None;
        }
        let seed = hint
            .seed
            .clone()
            .filter(|seed| !seed.is_empty())
            .or(remembered)
            .unwrap_or_default();
        if let Some(existing) = dest.as_mut().filter(|existing| existing.addr == addr) {
            if !seed.is_empty() {
                existing.seed = seed;
            }
            existing.finish |= hint.finish;
            return Ok(());
        }
        if dest.as_ref().is_some_and(|existing| existing.finish) {
            return Ok(());
        }
        *dest = Some(Dest {
            addr,
            seed,
            finish: hint.finish,
        });
        return Ok(());
    }
    let Some(seed) = hint.seed.clone().filter(|seed| !seed.is_empty()) else {
        return Ok(());
    };
    if let Some(existing) = dest.as_mut().filter(|dest| dest.addr == addr) {
        existing.seed = seed;
    } else {
        *pending_seed = Some((addr, seed));
    }
    Ok(())
}

async fn open_destination(
    next: &mut Option<Session>,
    dest: &Option<Dest>,
    agent: Agent,
    parked: &mut Vec<Session>,
) -> Result<(), String> {
    let Some(dest) = dest else {
        return Ok(());
    };
    if let Some(next) = next {
        if next.sim_addr() != dest.addr {
            return Err("destination differs from its open circuit".to_string());
        }
        return Ok(());
    }
    if let Some(index) = parked
        .iter()
        .position(|session| session.sim_addr() == dest.addr)
    {
        *next = Some(parked.swap_remove(index));
        return Ok(());
    }
    *next = Some(
        Session::connect(dest.addr, agent)
            .await
            .map_err(|error| error.to_string())?,
    );
    Ok(())
}

/// One event-queue poll. Drop aborts it, including on an early return.
#[derive(Default)]
struct AbortPoll {
    task: Option<tokio::task::JoinHandle<Result<crate::caps::EqBatch, crate::caps::EqPollError>>>,
}

impl Drop for AbortPoll {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl AbortPoll {
    fn spawn(&mut self, http: &reqwest::Client, url: &str, ack: Option<i32>) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        let http = http.clone();
        let url = url.to_owned();
        self.task = Some(tokio::spawn(async move {
            crate::caps::poll_event_queue(&http, &url, ack).await
        }));
    }

    fn is_finished(&self) -> bool {
        self.task.as_ref().is_some_and(|task| task.is_finished())
    }

    fn take(
        &mut self,
    ) -> Option<tokio::task::JoinHandle<Result<crate::caps::EqBatch, crate::caps::EqPollError>>>
    {
        self.task.take()
    }
}

async fn teleport_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut session, _) = enter(http, harness, &harness.owner, "last").await?;
    let agent = session.agent();
    let mut start = None;
    let mut handle = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline && (start.is_none() || handle.is_none()) {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if packet.id == ferroan_protocol::msgs::AgentMovementComplete::ID {
                start = world::movement_position(&packet).or(start);
                if let Some((_, seen)) = world::movement_look(&packet) {
                    handle = Some(seen);
                }
            }
        }
    }
    let (Some(start), Some(handle)) = (start, handle) else {
        let _ = leave(harness, &mut session, &harness.owner).await;
        return Err("no AgentMovementComplete".to_string());
    };
    let target = Vec3::new(40.0, 200.0, 30.0);
    let request = world::teleport_to(agent, handle, target);
    session
        .send(&request, true)
        .await
        .map_err(|error| error.to_string())?;
    let mut landed = None;
    let mut failed = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while landed.is_none() && failed.is_none() && std::time::Instant::now() < deadline {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if let Some(position) = world::teleport_landed(&packet) {
                landed = Some(position);
            }
            if let Some(reason) = world::teleport_failure(&packet) {
                failed = Some(reason);
            }
        }
    }
    let logged_out = leave(harness, &mut session, &harness.owner).await;
    if let Some(reason) = failed {
        return Err(format!("teleport failed: {reason}"));
    }
    let Some(landed) = landed else {
        return Err(format!("no TeleportLocal (region handle {handle})"));
    };
    let horizontal = (landed.x - target.x).hypot(landed.y - target.y);
    let travelled = (landed.x - start.x).hypot(landed.y - start.y);
    if horizontal > 5.0 || travelled < 20.0 {
        return Err(format!(
            "landed at {:.1},{:.1},{:.1}, target {:.1},{:.1},{:.1}",
            landed.x, landed.y, landed.z, target.x, target.y, target.z
        ));
    }
    logged_out?;
    Ok(format!(
        "teleport: pass ({:.1},{:.1},{:.1})",
        landed.x, landed.y, landed.z
    ))
}

async fn texture_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut session, login) = enter(http, harness, &harness.owner, "last").await?;
    let folder = textures_folder(&login).ok_or("the login reply has no Textures folder")?;
    let uploaded = upload_texture(http, &session, folder, &harness.texture).await?;
    let fetched = fetch_texture(http, &session, uploaded).await?;
    if fetched != harness.texture {
        let _ = leave(harness, &mut session, &harness.owner).await;
        return Err(format!(
            "uploaded texture came back as {} bytes, sent {}",
            fetched.len(),
            harness.texture.len()
        ));
    }
    let library = fetch_texture(http, &session, harness.library_texture).await?;
    leave(harness, &mut session, &harness.owner).await?;
    if !world::is_j2c(&fetched) || !world::is_j2c(&library) {
        return Err("a fetched texture is not a JPEG 2000 codestream".to_string());
    }
    Ok(format!(
        "texture: pass (upload {} bytes, library {} bytes)",
        fetched.len(),
        library.len()
    ))
}

async fn inventory_scenario(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut session, login) = enter(http, harness, &harness.owner, "last").await?;
    let root = login.inventory_root;
    if root.is_nil() {
        let _ = leave(harness, &mut session, &harness.owner).await;
        return Err("the login reply has no inventory root".to_string());
    }
    let folder = textures_folder(&login).ok_or("the login reply has no Textures folder")?;
    let item = upload_texture(http, &session, folder, &harness.texture).await?;
    let reply = fetch_folder(http, &session, folder, session.agent().agent_id).await?;
    leave(harness, &mut session, &harness.owner).await?;
    if !llsd_has_uuid(&reply, folder) || !llsd_has_text(&reply, UPLOAD_NAME) {
        return Err("the folder fetch did not return the uploaded item".to_string());
    }
    if !llsd_has_uuid(&reply, item) && !llsd_has_text(&reply, &item.to_string()) {
        return Err("the folder fetch did not return the new asset".to_string());
    }
    Ok("inventory: pass".to_string())
}

pub(crate) async fn enter(
    http: &reqwest::Client,
    harness: &Harness,
    account: &Account,
    start: &str,
) -> Result<(Session, LoginResponse), String> {
    enter_with_throttle(http, harness, account, start, ArrivalThrottle::Default).await
}

enum ArrivalThrottle {
    Default,
    Task(PrimTrace),
    Land(f32),
}

async fn enter_with_throttle(
    http: &reqwest::Client,
    harness: &Harness,
    account: &Account,
    start: &str,
    throttle: ArrivalThrottle,
) -> Result<(Session, LoginResponse), String> {
    enter_prepared(http, harness, account, start, throttle, |_| {}).await
}

async fn enter_prepared(
    http: &reqwest::Client,
    harness: &Harness,
    account: &Account,
    start: &str,
    throttle: ArrivalThrottle,
    prepare: impl FnOnce(&mut Session),
) -> Result<(Session, LoginResponse), String> {
    if account.principal_id.is_nil() {
        return Err("the account has no principal id".to_string());
    }
    (harness.before_login)(account.principal_id).await?;
    let response = login::login(
        http,
        &LoginRequest {
            login_uri: harness.login_uri.clone(),
            username: format!("{} {}", account.first_name, account.last_name),
            password: account.password.clone(),
            start: start.to_owned(),
        },
    )
    .await
    .map_err(|error| error.to_string())?;
    // Q808: the session is issued by the reply above, and the region may
    // already hold its presence row even when a later step of this entry
    // fails, so the ledger records it here rather than at a successful end.
    harness
        .login_sessions
        .record(account.principal_id, response.session_id);
    if response.seed_capability.is_empty() {
        return Err("the login reply has no seed capability".to_string());
    }
    let sim = SocketAddr::from((response.sim_ip, response.sim_port));
    let mut session = Session::connect(
        sim,
        Agent {
            agent_id: response.agent_id,
            session_id: response.session_id,
            circuit_code: response.circuit_code,
        },
    )
    .await
    .map_err(|error| error.to_string())?;
    match throttle {
        ArrivalThrottle::Default => {}
        ArrivalThrottle::Task(trace) => session.capture_prim_arrival(trace),
        ArrivalThrottle::Land(rate) => session.set_land_rate(Some(rate)),
    }
    prepare(&mut session);
    session
        .run_until_ready(http, &response.seed_capability, HANDSHAKE)
        .await
        .map_err(|error| error.to_string())?;
    crate::redact_scan::scan_login(
        &account.password,
        &response.session_id.to_string(),
        &response.secure_session_id.to_string(),
        &response.seed_capability,
        &harness.region_log,
    )?;
    if let Some(hook) = &harness.after_login {
        hook(account.principal_id, Moment::Login);
    }
    Ok((session, response))
}

pub(crate) async fn leave(
    harness: &Harness,
    session: &mut Session,
    account: &Account,
) -> Result<(), String> {
    leave_observing_before_request(harness, session, account, |_| {}).await
}

async fn leave_observing_before_request(
    harness: &Harness,
    session: &mut Session,
    account: &Account,
    mut record: impl FnMut(&ferroan_protocol::IncomingPacket),
) -> Result<(), String> {
    // LogoutReply is queued on the task throttle. The outgoing loop sleeps
    // while that queue is idle, and closing the agent then clears the queue,
    // so the reply is often never sent. HandleLogout logs the request before
    // that. An idle gap still gives the reply a chance to win the race.
    let name = format!("{} {}", account.first_name, account.last_name);
    let logged_before = logout_requests(&harness.region_log, &name)?;
    let started = std::time::Instant::now();
    let before = session.received();
    let deadline = started + Duration::from_secs(8);
    let mut quiet_since = None;
    while std::time::Instant::now() < deadline {
        let seen = session.received();
        session
            .drive(Duration::from_millis(200))
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            record(&packet);
        }
        if session.received() == seen {
            let since = quiet_since.unwrap_or_else(std::time::Instant::now);
            quiet_since = Some(since);
            if since.elapsed() >= Duration::from_millis(400) {
                break;
            }
        } else {
            quiet_since = None;
        }
    }
    // Stop recording when we send LogoutRequest. Pin8 can send its departing
    // viewer a kill for its own avatar during teardown (TB87).
    let logout = session.logout(Duration::from_secs(2)).await;
    if logout.is_ok() {
        return Ok(());
    }
    if harness.require_logout_reply {
        return Err("logout: timed out waiting for LogoutReply".to_string());
    }
    let log_deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        if logout_requests(&harness.region_log, &name)? > logged_before {
            return Ok(());
        }
        if std::time::Instant::now() >= log_deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let quiet_ms = quiet_since.map_or(0, |since| since.elapsed().as_millis());
    Err(format!(
        "logout: timed out waiting for logout (settled {}ms, quiet {quiet_ms}ms, {} datagrams, no log line for {name})",
        started.elapsed().as_millis(),
        session.received() - before
    ))
}

/// `HandleLogout` writes this before it queues `LogoutReply`.
fn logout_requests(path: &Path, name: &str) -> Result<usize, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let needle = format!("Got a logout request for {name} ");
    Ok(text.matches(&needle).count())
}

/// Why a two-circuit object wait did not agree, and the evidence it kept.
///
/// A prim one circuit saw and the other did not is still a prim the region
/// made, and its local id is the only handle on it. Returning only the message
/// threw that id away, so a run whose confirmation timed out could not delete
/// what it had created and left the piece standing in the region. The failure
/// travels with the one piece that is uniquely identified, and the caller both
/// fails the confirmation and cleans up with it. A circuit that errored on its
/// drive ends the wait the same way a timeout does, for the same reason: the
/// error is the verdict and the id is still the region's prim. The error exit
/// runs only after the wait has read both circuits' inboxes into the
/// accumulator, so a prim the failed drive queued before it broke is counted
/// in the state this decision reads like any other.
#[derive(Debug)]
pub(crate) struct ObjectWait {
    /// What went wrong, in the words the run reports.
    pub message: String,
    /// The object one circuit matched and the two did not agree on, when the
    /// wait saw exactly one distinct prim. `None` when neither circuit matched
    /// or when it matched more than one, because then no single id is the one
    /// the caller meant and deleting either would be a guess.
    pub partial: Option<SeenObject>,
}

impl ObjectWait {
    /// The failure a two-circuit wait ends on, with the one prim it can still
    /// name.
    ///
    /// Both ways out carry the same partial: the fifteen seconds running out,
    /// and a circuit erroring on its drive. The error is why the confirmation
    /// failed and the id is still a prim the region made, so both travel beside
    /// each other. A wait that dropped the partial on its error exits handed the
    /// caller a failure with nothing to delete, and the piece stood in the
    /// region after a run that had been given the only handle on it.
    fn ended(
        message: impl Into<String>,
        distinct: &WaitMatches,
        from_owner: Option<SeenObject>,
        from_other: Option<SeenObject>,
    ) -> Self {
        Self {
            message: message.into(),
            partial: distinct.partial(from_owner, from_other),
        }
    }
}

/// The distinct prims a two-circuit object wait matched, in constant space.
///
/// The wait reads packets the region chose for fifteen seconds, so keeping every
/// matched id would be keeping an unbounded number of them - the same objection
/// `collect_known` answers with `bot.known-prims`, over an eight-second drain
/// built from full updates too. The decision the ids feed needs no more than
/// "exactly one" or "more than one", and that is one id and one flag, so the
/// accumulator stops the growth instead of capping it: there is no bound to
/// register and no limit id to leave a readout under, because nothing here can
/// grow past any size.
#[derive(Debug, Default)]
struct WaitMatches {
    /// The first distinct id, or `None` if neither circuit matched.
    one: Option<Uuid>,
    /// Set once a second distinct id arrives. Never set while `one` is `None`.
    many: bool,
}

impl WaitMatches {
    fn note(&mut self, id: Uuid) {
        match self.one {
            None => self.one = Some(id),
            Some(seen) if seen != id => self.many = true,
            Some(_) => {}
        }
    }

    /// The piece to delete when a two-circuit object wait ended, on a timeout or
    /// on a circuit erroring its drive.
    ///
    /// `None` unless exactly one distinct prim matched, because then no single id
    /// is the one the caller meant and deleting either would be a guess. A prim
    /// one circuit saw and the other did not is still a prim the region made, and
    /// its local id is the only handle on it, so dropping it - which is what this
    /// wait used to do - leaves a timed-out piece standing in the region after a
    /// run that failed and was required to delete it.
    fn partial(
        &self,
        from_owner: Option<SeenObject>,
        from_other: Option<SeenObject>,
    ) -> Option<SeenObject> {
        if self.one.is_some() && !self.many {
            from_owner.or(from_other)
        } else {
            None
        }
    }
}

/// Read everything one circuit has received into the match state.
///
/// Run after every drive, errored or not: a drive that fails can still have
/// queued the updates it received before the datagram that broke it, and those
/// are prims the region made whose local id is the only handle the caller has
/// on them.
fn drain_inbox<F>(
    session: &mut Session,
    pred: &mut F,
    distinct: &mut WaitMatches,
    matched: &mut Option<SeenObject>,
) where
    F: FnMut(SeenObject) -> bool,
{
    while let Some(packet) = session.poll_inbox() {
        for object in world::objects_in(&packet) {
            if pred(object) {
                distinct.note(object.full_id);
                *matched = Some(object);
            }
        }
    }
}

async fn wait_object<F>(
    owner: &mut Session,
    other: &mut Session,
    mut pred: F,
) -> Result<SeenObject, ObjectWait>
where
    F: FnMut(SeenObject) -> bool,
{
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let mut from_owner = None;
    let mut from_other = None;
    // Every distinct prim either circuit matched, so a timeout can tell "the
    // region made one prim and one circuit missed it" from "the predicate
    // matches several prims and none of them is the one to delete". Held in a
    // constant-size accumulator and not in a set of ids: the ids are whatever
    // the region sends, and fifteen seconds of full updates is no bounded
    // number of them.
    let mut distinct = WaitMatches::default();
    while std::time::Instant::now() < deadline {
        // Each circuit is driven and then read before the next one is driven,
        // and a drive that errors is kept rather than returned on the spot:
        // the same drive can queue the updates it received into its inbox and
        // then fail on a later datagram. Both inboxes are therefore read into
        // the match state first, and the failure is only then handed back,
        // with the partial the complete state yields. Returning inside the
        // error exit would leave a prim the failing circuit queued before it
        // broke sitting unread in its inbox - a piece the caller cannot then
        // delete, or a second match the one-match test cannot see.
        let owner_drive = owner.drive(STEP).await;
        drain_inbox(owner, &mut pred, &mut distinct, &mut from_owner);
        if let Err(error) = owner_drive {
            drain_inbox(other, &mut pred, &mut distinct, &mut from_other);
            return Err(ObjectWait::ended(
                error.to_string(),
                &distinct,
                from_owner,
                from_other,
            ));
        }
        let other_drive = other.drive(STEP).await;
        drain_inbox(other, &mut pred, &mut distinct, &mut from_other);
        if let Err(error) = other_drive {
            return Err(ObjectWait::ended(
                error.to_string(),
                &distinct,
                from_owner,
                from_other,
            ));
        }
        if let (Some(left), Some(right)) = (from_owner, from_other)
            && left.full_id == right.full_id
            && near_vec(left.position, right.position, 0.5)
            && near_vec(left.scale, right.scale, 0.15)
        {
            return Ok(left);
        }
    }
    let seen = match (from_owner, from_other) {
        (Some(left), Some(right)) => format!(
            "the two bots did not see the same object update: {} at {:?} against {} at {:?}",
            left.full_id, left.position, right.full_id, right.position
        ),
        (Some(_), None) => "the owner saw the object and the other bot did not".to_string(),
        (None, Some(_)) => "the other bot saw the object and the owner did not".to_string(),
        (None, None) => "the two bots did not see the same object update".to_string(),
    };
    Err(ObjectWait::ended(seen, &distinct, from_owner, from_other))
}

async fn wait_name(
    owner: &mut Session,
    other: &mut Session,
    object_id: Uuid,
    expected: &str,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut owner_named = false;
    let mut other_named = false;
    let mut last_request = std::time::Instant::now() - Duration::from_secs(1);
    while std::time::Instant::now() < deadline {
        if last_request.elapsed() >= Duration::from_secs(1) {
            let ask_owner = world::request_properties(owner.agent(), object_id);
            owner
                .send(&ask_owner, true)
                .await
                .map_err(|error| error.to_string())?;
            let ask_other = world::request_properties(other.agent(), object_id);
            other
                .send(&ask_other, true)
                .await
                .map_err(|error| error.to_string())?;
            last_request = std::time::Instant::now();
        }
        owner.drive(STEP).await.map_err(|error| error.to_string())?;
        other.drive(STEP).await.map_err(|error| error.to_string())?;
        while let Some(packet) = owner.poll_inbox() {
            if world::property_name(&packet, object_id).as_deref() == Some(expected) {
                owner_named = true;
            }
        }
        while let Some(packet) = other.poll_inbox() {
            if world::property_name(&packet, object_id).as_deref() == Some(expected) {
                other_named = true;
            }
        }
        if owner_named && other_named {
            return Ok(());
        }
    }
    Err(format!(
        "object name {expected} was not on both bots (owner {owner_named}, other {other_named})"
    ))
}

async fn wait_kill(owner: &mut Session, other: &mut Session, local_id: u32) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut owner_saw = false;
    let mut other_saw = false;
    while std::time::Instant::now() < deadline {
        owner.drive(STEP).await.map_err(|error| error.to_string())?;
        other.drive(STEP).await.map_err(|error| error.to_string())?;
        while let Some(packet) = owner.poll_inbox() {
            if world::killed(&packet).contains(&local_id) {
                owner_saw = true;
            }
        }
        while let Some(packet) = other.poll_inbox() {
            if world::killed(&packet).contains(&local_id) {
                other_saw = true;
            }
        }
        if owner_saw && other_saw {
            return Ok(());
        }
    }
    Err("KillObject did not reach both bots".to_string())
}

fn textures_folder(login: &LoginResponse) -> Option<Uuid> {
    for folder in login.raw.get("inventory-skeleton").as_array() {
        let name = folder.get("name").as_str().trim_matches('"');
        if name == "Textures" {
            let id = folder.get("folder_id").as_uuid();
            if !id.is_nil() {
                return Some(id);
            }
        }
    }
    None
}

async fn upload_texture(
    http: &reqwest::Client,
    session: &Session,
    folder: Uuid,
    texture: &[u8],
) -> Result<Uuid, String> {
    let Some(url) = session.caps().get("NewFileAgentInventory") else {
        return Err("the seed has no NewFileAgentInventory".to_string());
    };
    let mut request = Llsd::new_map();
    request.insert("asset_type", "texture");
    request.insert("inventory_type", "texture");
    request.insert("name", UPLOAD_NAME);
    request.insert("description", "synthetic harness upload");
    request.insert("folder_id", folder);
    request.insert("texture_folder_id", folder);
    request.insert("next_owner_mask", Llsd::Integer(0x0008_e000));
    request.insert("group_mask", Llsd::Integer(0));
    request.insert("everyone_mask", Llsd::Integer(0));
    let offered = post_llsd(http, url, &request).await?;
    if offered.get("state").as_str() == "error" {
        return Err(format!(
            "upload refused: {}",
            offered.get("error").get("message").as_str()
        ));
    }
    let uploader = offered.get("uploader").as_str();
    if uploader.is_empty() {
        return Err(format!("upload state {}", offered.get("state").as_str()));
    }
    let completed = post_bytes_llsd(http, uploader, texture).await?;
    if completed.get("state").as_str() != "complete" {
        return Err(format!(
            "upload finished as {}: {}",
            completed.get("state").as_str(),
            completed.get("error").get("message").as_str()
        ));
    }
    let asset = completed.get("new_asset").as_uuid();
    if asset.is_nil() {
        return Err("the upload reply has no new asset".to_string());
    }
    Ok(asset)
}

async fn fetch_texture(
    http: &reqwest::Client,
    session: &Session,
    asset: Uuid,
) -> Result<Vec<u8>, String> {
    let Some(url) = session.caps().get("GetTexture") else {
        return Err("the seed has no GetTexture".to_string());
    };
    let target = if url.contains('?') {
        format!("{url}&texture_id={asset}")
    } else {
        format!("{url}?texture_id={asset}")
    };
    let mut last = "no reply".to_string();
    for _ in 0..5 {
        match get_bytes(http, &target).await {
            Ok(bytes) if world::is_j2c(&bytes) => return Ok(bytes),
            Ok(bytes) => last = format!("reply is {} bytes and is not a codestream", bytes.len()),
            Err(error) => last = error,
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    Err(last)
}

async fn fetch_folder(
    http: &reqwest::Client,
    session: &Session,
    folder: Uuid,
    owner: Uuid,
) -> Result<Llsd, String> {
    let Some(url) = session.caps().get("FetchInventoryDescendents2") else {
        return Err("the seed has no FetchInventoryDescendents2".to_string());
    };
    let mut one = Llsd::new_map();
    one.insert("folder_id", folder);
    one.insert("owner_id", owner);
    one.insert("fetch_folders", Llsd::Integer(1));
    one.insert("fetch_items", Llsd::Integer(1));
    one.insert("sort_order", Llsd::Integer(0));
    let mut folders = Llsd::new_array();
    folders.push(one);
    let mut request = Llsd::new_map();
    request.insert("folders", folders);
    post_llsd(http, url, &request).await
}

/// Read one HTTP reply under [`BODY_LIMIT`], and turn a refusal into the error
/// the caller's own wording carries.
///
/// `Response::bytes()` buffers the whole body, so the length check the three
/// callers below used to make after it decided which reply was accepted and not
/// how much of one was held: a region behind a proxy sends no `Content-Length`,
/// and the four fetch steps' witness is a folder listing posted to a URL the
/// region named, so a listing large enough to matter reached memory before the
/// bound ran. [`crate::body::read_limited`] checks a declared length first and
/// then every chunk, and dropping the response at the limit drops the read with
/// it -- which is also what makes the bound work on a reply that declares
/// nothing, the case a chunked reply from a proxy is.
///
/// `what` is the word each caller's own errors already carried, and the refusal
/// is recorded under one id for all of them, because the bound is one bound and
/// a readout that named the call site would say which of the four crossed it
/// rather than how far past the limit the reply went. `bakes.rs`'s exchange is
/// the fourth caller and reads through this one too.
async fn read_capped(response: reqwest::Response, what: &str) -> Result<Vec<u8>, String> {
    match crate::body::read_limited(response, BODY_LIMIT).await {
        Ok(bytes) => Ok(bytes),
        Err(crate::body::BodyError::Transport) => Err(format!("{what} reply interrupted")),
        Err(crate::body::BodyError::TooLarge(got)) => {
            ferroan_diag::refuse(
                ferroan_diag::BOT_CAP_BODY,
                ferroan_diag::Kind::Hard,
                BODY_LIMIT as u64,
                got as u64,
                "bot",
            );
            Err(format!(
                "{what} reply is {got} bytes, past the {BODY_LIMIT} byte bound"
            ))
        }
    }
}

async fn post_llsd(http: &reqwest::Client, url: &str, body: &Llsd) -> Result<Llsd, String> {
    let xml = to_xml(body);
    let response = http
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/llsd+xml")
        .header(reqwest::header::ACCEPT, "application/llsd+xml")
        .body(xml.clone())
        .send()
        .await
        .map_err(|error| error.without_url().to_string())?;
    let status = response.status();
    let response_type = content_type(&response);
    let bytes = read_capped(response, "cap").await?;
    crate::trace::note_exchange(crate::trace::Exchange {
        method: "POST",
        url,
        request_type: Some("application/llsd+xml"),
        accept: Some("application/llsd+xml"),
        request_body: &xml,
        status: status.as_u16(),
        response_type: response_type.as_deref(),
        response_body: &bytes,
    });
    if !status.is_success() {
        return Err(format!("cap status {}", status.as_u16()));
    }
    from_xml(&bytes).map_err(|error| error.to_string())
}

async fn post_bytes_llsd(http: &reqwest::Client, url: &str, body: &[u8]) -> Result<Llsd, String> {
    let response = http
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
        .body(body.to_vec())
        .send()
        .await
        .map_err(|error| error.without_url().to_string())?;
    let status = response.status();
    let response_type = content_type(&response);
    let bytes = read_capped(response, "upload").await?;
    crate::trace::note_exchange(crate::trace::Exchange {
        method: "POST",
        url,
        request_type: Some("application/octet-stream"),
        accept: None,
        request_body: body,
        status: status.as_u16(),
        response_type: response_type.as_deref(),
        response_body: &bytes,
    });
    if !status.is_success() {
        return Err(format!("upload status {}", status.as_u16()));
    }
    from_xml(&bytes).map_err(|error| error.to_string())
}

async fn get_bytes(http: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|error| error.without_url().to_string())?;
    let status = response.status();
    let response_type = content_type(&response);
    let bytes = read_capped(response, "texture").await?;
    crate::trace::note_exchange(crate::trace::Exchange {
        method: "GET",
        url,
        request_type: None,
        accept: None,
        request_body: b"",
        status: status.as_u16(),
        response_type: response_type.as_deref(),
        response_body: &bytes,
    });
    if !status.is_success() {
        return Err(format!("texture status {}", status.as_u16()));
    }
    Ok(bytes)
}

fn content_type(response: &reqwest::Response) -> Option<String> {
    response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn llsd_has_text(value: &Llsd, needle: &str) -> bool {
    match value {
        Llsd::String(text) | Llsd::Uri(text) => text.contains(needle),
        Llsd::Array(items) => items.iter().any(|item| llsd_has_text(item, needle)),
        Llsd::Map(map) => map.values().any(|item| llsd_has_text(item, needle)),
        _ => false,
    }
}

fn llsd_has_uuid(value: &Llsd, id: Uuid) -> bool {
    match value {
        Llsd::Uuid(found) => *found == id,
        Llsd::String(text) => text.eq_ignore_ascii_case(&id.to_string()),
        Llsd::Array(items) => items.iter().any(|item| llsd_has_uuid(item, id)),
        Llsd::Map(map) => map.values().any(|item| llsd_has_uuid(item, id)),
        _ => false,
    }
}

fn near_vec(left: [f32; 3], right: [f32; 3], epsilon: f32) -> bool {
    (left[0] - right[0]).abs() <= epsilon
        && (left[1] - right[1]).abs() <= epsilon
        && (left[2] - right[2]).abs() <= epsilon
}

/// How many times `ferroan_diag` has recorded one bound's `action` since the
/// process started, or zero when nothing has recorded it.
///
/// The registry is global and every bound in the workspace reports through it, so
/// a test that refuses a bound reads its row before and after and asserts a delta
/// rather than an absolute.
#[cfg(test)]
fn limit_hits(limit: &str, action: &str) -> u64 {
    let row = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&row))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// The three tests that move `bot.known-prims`'s counter take this, one at a time.
///
/// [`limit_hits`] reads a registry that is process-global and that every bound in
/// the workspace reports through, so a delta measured inside one bracket counts
/// every other test's refusal of that same id which lands in it. One test reads a
/// delta of this id and two drive the refusal without reading one -- the walk at
/// its bound and the crossing of it, both in `first_hour` -- and keeping the
/// readers apart, which [`limit_hits`]'s own note is about, keeps a reader from
/// another reader and not from a driver: libtest runs a crate's tests on several
/// threads, so a driver landing inside the reader's bracket reddens it with a
/// refusal it did not cause.
///
/// Measured and not reasoned. The overflow-checks profile of
/// `cargo test -p ferroan-bot --lib` failed
/// `the_known_prim_drain_counts_prims_and_refuses_past_its_bound` at
/// `edit_transform.rs` 411 with `left: 2` and `right: 1`, the right-hand side
/// being the count already in the registry when the bracket opened: one refusal
/// had landed before it and one landed inside it. The test's own two calls can
/// produce neither -- the first fills the set to exactly the bound and the second
/// meets a prim it already holds -- so both are another thread's. Ten debug runs
/// of the same library passed 234 of 234 each, so the window is narrow and the
/// profile's timing is what opened it.
///
/// A lock and not a filter over the two drivers, because each is measuring
/// something the refusal is part of and neither can stop recording the one it
/// exists to record. The guard is `cfg(test)` and no production call reaches it.
#[cfg(test)]
fn bound_guard() -> std::sync::MutexGuard<'static, ()> {
    static BOUND: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // A poisoned guard means an earlier holder of it panicked, which is that
    // holder's own failure to report and not a reason to lose this test's.
    BOUND
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn a_logout_log_line_counts_only_that_avatar() {
        let dir = ferroan_testkit::TempDir::new("ferroan-logout");
        let path = dir.path().join("logout.log");
        std::fs::write(
            &path,
            "[CLIENT]: Got a logout request for Test User in Ferroan Test\n\
             [CLIENT]: Got a logout request for Chat Bot in Ferroan Test\n\
             [CLIENT]: Got a logout request for Test User in Ferroan Test\n",
        )
        .unwrap();
        assert_eq!(logout_requests(&path, "Test User").unwrap(), 2);
        assert_eq!(logout_requests(&path, "Chat Bot").unwrap(), 1);
        assert_eq!(logout_requests(&path, "Other User").unwrap(), 0);
    }

    #[test]
    fn hop_requires_an_owner_sample_at_landing_height_before_silence_counts() {
        let start = Instant::now();
        let later = start + HOP_QUIET;
        let mut landing = HopLanding::new(26.032);
        assert!(!landing.settled(later));
        landing.sample(30.0, start);
        landing.sample(29.0, later);
        assert!(!landing.settled(later + HOP_STILL_LIMIT));
        landing.sample(26.031, later);
        landing.sample(26.032, later + STEP);
        landing.sample(26.0322, later + 2 * STEP);
        assert!(!landing.settled(later + HOP_QUIET));
        assert!(landing.settled(later + STEP + HOP_QUIET));
        landing.sample(28.0, later + 2 * HOP_QUIET);
        assert!(!landing.settled(later + HOP_STILL_LIMIT));
    }

    #[test]
    fn hop_ignores_another_avatars_terse_before_and_after_owner_identification() {
        use ferroan_capture::{Kind, read_capture};
        use ferroan_protocol::parse_packet;
        let owner = Uuid::from_u128(0x4f0c8d2e_7a51_4b8e_9c3d_2e6f1a0b7c55);
        let packets: Vec<_> = read_capture(include_bytes!("../../../fixtures/avatars/avatars.cap"))
            .unwrap()
            .into_iter()
            .filter(|r| r.kind == Kind::UdpOut)
            .map(|r| parse_packet(&r.bytes).unwrap())
            .collect();
        let (full, own) = packets
            .iter()
            .find_map(|p| {
                world::objects_in(p)
                    .into_iter()
                    .find(|o| o.full_id == owner)
                    .map(|o| (p, o))
            })
            .unwrap();
        let other = packets
            .iter()
            .find(|p| {
                let blocks = world::terse_in(p);
                blocks.iter().any(|(_, avatar, _)| *avatar)
                    && blocks.iter().all(|(id, _, _)| *id != own.local_id)
            })
            .unwrap();
        let now = Instant::now();
        let mut landing = HopLanding::new(own.position[2]);
        landing.observe(other, owner, now);
        assert!(landing.local_id.is_none());
        assert!(!landing.settled(now + HOP_QUIET));
        landing.observe(full, owner, now);
        assert_eq!(landing.local_id, Some(own.local_id));
        landing.observe(other, owner, now + STEP);
        assert_eq!(landing.last_z, Some(own.position[2]));
        assert!(landing.settled(now + HOP_QUIET));
    }

    #[test]
    fn all_expands_and_a_single_name_does_not() {
        assert_eq!(selection("all").unwrap().len(), 7);
        assert_eq!(selection("login").unwrap(), &["login"]);
        assert_eq!(selection("assets").unwrap(), &["texture", "inventory"]);
        assert!(selection("capture").is_none());
        assert!(selection("neighbour").is_none());
        assert!(selection("hop").is_none());
    }

    #[test]
    fn event_queue_names_the_neighbour_before_teleport_finish() {
        let handle = region_handle(1001, 1000);
        let handle_b64 = base64::engine::general_purpose::STANDARD.encode(handle.to_be_bytes());
        let ip_b64 = base64::engine::general_purpose::STANDARD.encode([127, 0, 0, 1]);
        let doc = format!(
            "<llsd><map>\
             <key>events</key><array>\
             <map><key>message</key><string>EnableSimulator</string><key>body</key><map>\
             <key>SimulatorInfo</key><array><map>\
             <key>Handle</key><binary>{handle_b64}</binary>\
             <key>IP</key><binary>{ip_b64}</binary>\
             <key>Port</key><integer>39405</integer>\
             </map></array></map></map>\
             <map><key>message</key><string>EstablishAgentCommunication</string><key>body</key><map>\
             <key>agent-id</key><uuid>4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55</uuid>\
             <key>sim-ip-and-port</key><string>127.0.0.1:39405</string>\
             <key>seed-capability</key><string>http://127.0.0.1:39405/CAPS/seed</string>\
             </map></map>\
             <map><key>message</key><string>TeleportFinish</string><key>body</key><map>\
             <key>Info</key><array><map>\
             <key>SimIP</key><binary>{ip_b64}</binary>\
             <key>SimPort</key><integer>39405</integer>\
             <key>RegionHandle</key><binary>{handle_b64}</binary>\
             <key>SeedCapability</key><string>http://127.0.0.1:39405/CAPS/seed</string>\
             </map></array></map></map>\
             </array>\
             <key>id</key><integer>7</integer>\
             </map></llsd>"
        );
        let batch = crate::caps::parse_event_queue(doc.as_bytes()).unwrap();
        assert_eq!(batch.id, 7);
        assert_eq!(batch.events.len(), 3);
        let enable =
            crate::caps::crossing_hint(&batch.events[0].message, &batch.events[0].body).unwrap();
        assert_eq!(enable.ip, [127, 0, 0, 1]);
        assert_eq!(enable.port, 39405);
        assert_eq!(enable.handle, Some(handle));
        assert!(!enable.finish);
        let establish =
            crate::caps::crossing_hint(&batch.events[1].message, &batch.events[1].body).unwrap();
        assert_eq!(establish.handle, None);
        assert_eq!(
            establish.seed.as_deref(),
            Some("http://127.0.0.1:39405/CAPS/seed")
        );
        let finish =
            crate::caps::crossing_hint(&batch.events[2].message, &batch.events[2].body).unwrap();
        assert!(finish.finish);
        assert_eq!(finish.handle, Some(handle));

        let mut dest = None;
        let mut pending = None;
        apply_hint(&mut dest, &mut pending, &establish, handle, None).unwrap();
        assert!(dest.is_none());
        assert!(pending.is_some());
        apply_hint(&mut dest, &mut pending, &enable, handle, None).unwrap();
        let opened = dest.as_ref().unwrap();
        assert_eq!(opened.addr, "127.0.0.1:39405".parse().unwrap());
        assert_eq!(opened.seed, "http://127.0.0.1:39405/CAPS/seed");
        assert!(!opened.finish);
        assert!(pending.is_none());
        apply_hint(&mut dest, &mut pending, &finish, handle, None).unwrap();
        assert!(crossing_ready(&dest));

        let other = region_handle(1002, 1000);
        let mut ignored = crate::caps::CrossingHint {
            handle: Some(other),
            finish: false,
            seed: None,
            ..enable
        };
        ignored.ip = [127, 0, 0, 2];
        ignored.port = 9;
        apply_hint(&mut dest, &mut pending, &ignored, handle, None).unwrap();
        assert_eq!(
            dest.as_ref().unwrap().addr,
            "127.0.0.1:39405".parse().unwrap()
        );
        assert!(crate::caps::crossing_hint("ParcelProperties", &batch.events[0].body).is_none());
    }

    #[tokio::test]
    async fn a_destination_hint_cannot_retarget_an_open_circuit() {
        let first = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let second = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let first_addr = first.local_addr().unwrap();
        let second_addr = second.local_addr().unwrap();
        let handle = region_handle(1001, 1000);
        let mut hint = crate::caps::CrossingHint {
            ip: [127, 0, 0, 1],
            port: first_addr.port(),
            handle: Some(handle),
            seed: None,
            finish: false,
        };
        let mut dest = None;
        let mut pending = None;
        apply_hint(&mut dest, &mut pending, &hint, handle, None).unwrap();
        let agent = Agent {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            circuit_code: 42,
        };
        let mut next = None;
        open_destination(&mut next, &dest, agent, &mut Vec::new())
            .await
            .unwrap();
        hint.port = second_addr.port();
        hint.seed = Some("http://127.0.0.1/new-seed".to_string());
        hint.finish = true;
        assert!(
            apply_hint(
                &mut dest,
                &mut pending,
                &hint,
                handle,
                next.as_ref().map(Session::sim_addr)
            )
            .is_err()
        );
        assert_eq!(dest.as_ref().unwrap().addr, first_addr);
        assert_eq!(next.as_ref().unwrap().sim_addr(), first_addr);
        assert!(!crossing_ready(&dest));

        // The circuit-opening boundary also rejects inconsistent state.
        dest.as_mut().unwrap().addr = second_addr;
        assert!(
            open_destination(&mut next, &dest, agent, &mut Vec::new())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn the_return_hop_reuses_a_parked_circuit() {
        let home = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let home_addr = home.local_addr().unwrap();
        let agent = Agent {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            circuit_code: 42,
        };
        let parked_session = Session::connect(home_addr, agent).await.unwrap();
        let local = parked_session.local_addr().unwrap();
        let mut parked = vec![parked_session];
        let mut next = None;
        let dest = Some(Dest {
            addr: home_addr,
            seed: "http://127.0.0.1/seed".to_string(),
            finish: true,
        });
        open_destination(&mut next, &dest, agent, &mut parked)
            .await
            .unwrap();
        assert!(parked.is_empty());
        let next = next.expect("parked session");
        assert_eq!(next.local_addr().unwrap(), local);
        assert_eq!(next.sim_addr(), home_addr);

        let other = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let other_addr = other.local_addr().unwrap();
        let mut fresh = None;
        let dest = Some(Dest {
            addr: other_addr,
            seed: String::new(),
            finish: false,
        });
        let mut parked = Vec::new();
        open_destination(&mut fresh, &dest, agent, &mut parked)
            .await
            .unwrap();
        let fresh = fresh.expect("new circuit");
        assert_ne!(fresh.local_addr().unwrap(), local);
        assert!(!fresh.movement_sent());
    }

    #[test]
    fn region_handle_packs_map_tiles() {
        // Util.RegionGridLocToHandle: X << 40 | Y << 8.
        assert_eq!(region_handle(1000, 1000), (1000_u64 << 40) | (1000 << 8));
        assert_eq!(region_handle(1001, 1000), (1001_u64 << 40) | (1000 << 8));
    }

    #[test]
    fn the_report_path_does_not_need_a_password_in_the_name_list() {
        let names = selection("all").unwrap();
        assert!(names.contains(&"chat"));
        assert!(names.contains(&"inventory"));
    }

    /// Q808: a login reply's session reaches the harness ledger through the
    /// real `enter_prepared`. The stub serves the pinned success reply with
    /// its seed capability pointed at loopback port 1 — nothing can listen
    /// there, so the seed request is refused at once and the entry stops in
    /// `run_until_ready`, directly after the record, without waiting on the
    /// 30-second handshake: a reply refused before recording proves nothing,
    /// and a fully successful entry would need a live UDP region. The second
    /// phase serves the pinned refused reply and asserts the ledger stays
    /// empty — a refused reply must not be recorded.
    #[tokio::test]
    async fn enter_prepared_records_the_reply_session_before_the_handshake() {
        async fn serve(body: Vec<u8>) -> (String, tokio::task::JoinHandle<()>) {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}/", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.unwrap();
                let _ = crate::body::read_http_request(&mut sock).await;
                let mut reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                reply.extend_from_slice(&body);
                use tokio::io::AsyncWriteExt as _;
                sock.write_all(&reply).await.unwrap();
                sock.shutdown().await.unwrap();
            });
            (base, server)
        }
        let principal = Uuid::from_u128(0x808_0000_0000_0000_0000_0000_0000_00d1);
        let account = || Account {
            first_name: "Fixture".into(),
            last_name: "Resident".into(),
            password: "fixture-password".into(),
            principal_id: principal,
        };
        let ledger = std::sync::Arc::new(crate::session_ledger::SessionLedger::new());
        let dir = ferroan_testkit::TempDir::new("ferroan-q808-record");
        let fixture = |name: &str| {
            std::fs::read(format!(
                "{}/../../fixtures/login/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap()
        };
        let success = String::from_utf8(fixture("reply-success.xml")).unwrap();
        // Point the seed capability at loopback port 1: the entry stops in
        // run_until_ready directly after the record.
        let seed = success
            .find("seed_capability")
            .expect("the fixture carries one");
        let open = seed + success[seed..].find("<string>").expect("a value") + "<string>".len();
        let close = open + success[open..].find("</string>").expect("its end");
        let refused_seed = "http://127.0.0.1:1/CAPS/00000000000040008000000000000006/";
        let success = format!("{}{refused_seed}{}", &success[..open], &success[close..]);
        let refused = fixture("reply-refused.xml");

        let (base, server) = serve(success.into_bytes()).await;
        let harness = Harness {
            login_uri: base,
            region_id: Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01),
            owner: account(),
            chat: Account {
                first_name: "Chat".into(),
                last_name: "Bot".into(),
                password: "fixture-password".into(),
                principal_id: Uuid::from_u128(0x808_0000_0000_0000_0000_0000_0000_00d2),
            },
            texture: Vec::new(),
            library_texture: Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0010),
            http_trace: crate::trace::HttpTrace::new(),
            region_log: dir.path().join("region.log"),
            require_logout_reply: false,
            neighbour: None,
            service_probe: String::new(),
            before_login: std::sync::Arc::new(|_principal| {
                Box::pin(async { Ok::<(), String>(()) })
            }),
            after_login: None,
            metrics: None,
            stored_visual_params: None,
            home_ferroan: false,
            home_console: None,
            login_sessions: std::sync::Arc::clone(&ledger),
            scripted_witnesses: Vec::new(),
            shirt: None,
        };
        let error = enter_prepared(
            &crate::login::http_client().unwrap(),
            &harness,
            &account(),
            "last",
            ArrivalThrottle::Default,
            |_| {},
        )
        .await
        .err()
        .expect("the refused seed must stop the entry");
        assert!(!error.is_empty(), "{error}");
        let issued = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0002);
        assert_eq!(
            ledger.sessions_for(principal),
            vec![issued],
            "the reply's session must reach the ledger"
        );
        server.abort();

        let (base, server) = serve(refused).await;
        let harness = Harness {
            login_uri: base,
            ..harness
        };
        let error = enter_prepared(
            &crate::login::http_client().unwrap(),
            &harness,
            &account(),
            "last",
            ArrivalThrottle::Default,
            |_| {},
        )
        .await
        .err()
        .expect("a refused reply must stop the entry");
        assert!(!error.is_empty(), "{error}");
        assert_eq!(
            ledger.sessions_for(principal),
            vec![issued],
            "a refused reply must not be recorded"
        );
        server.abort();
    }

    /// A timed-out wait keeps the one prim it can name and drops the guess. The
    /// cleanup deletes what it is handed, so a partial that was dropped left the
    /// piece standing after a run that had to delete it, and a partial that was
    /// guessed would have deleted a prim nobody confirmed.
    ///
    /// The accumulator keeps one id and a flag and not the set of ids, so the case
    /// a set got right for free - a region that resends the same prim every poll
    /// for fifteen seconds - has to be driven here rather than assumed: five notes
    /// of one id are one distinct prim, and the wait still hands it back.
    #[test]
    fn a_timed_out_wait_keeps_one_known_prim_and_drops_a_guess() {
        let prim = |local_id: u32| SeenObject {
            local_id,
            full_id: Uuid::from_u128(u128::from(local_id)),
            position: [0.0; 3],
            scale: [0.0; 3],
            pcode: world::PCODE_PRIM,
            rotation: [0.0, 0.0, 0.0, 1.0],
        };
        let matched = |ids: &[u32]| {
            let mut matches = WaitMatches::default();
            for id in ids {
                matches.note(Uuid::from_u128(u128::from(*id)));
            }
            matches
        };

        // The owner saw it and the watcher did not, and then the other way round.
        // Either way the confirmation still fails and the id is the piece to
        // delete.
        for (seen, other) in [(Some(prim(727)), None), (None, Some(prim(727)))] {
            assert_eq!(
                matched(&[7])
                    .partial(seen, other)
                    .map(|found| found.local_id),
                Some(727),
                "one circuit saw the prim and the other did not"
            );
        }
        // Five full updates of one prim are one distinct prim.
        assert_eq!(
            matched(&[7, 7, 7, 7, 7])
                .partial(Some(prim(727)), None)
                .map(|found| found.local_id),
            Some(727),
            "a repeated id is not a second prim"
        );
        // Neither circuit matched: there is nothing to delete.
        assert_eq!(matched(&[]).partial(None, None), None);
        // Two distinct prims matched, so no single id is the one the caller meant.
        assert_eq!(
            matched(&[7, 8]).partial(Some(prim(727)), Some(prim(728))),
            None,
            "a guess is not a partial match"
        );
        // And neither did three, nor the second distinct id arriving after a
        // repeat of the first: the flag is what stops the guess, not the count.
        assert_eq!(
            matched(&[7, 8, 9]).partial(Some(prim(727)), Some(prim(728))),
            None,
            "a third prim is still no single id"
        );
        assert_eq!(
            matched(&[7, 7, 8]).partial(Some(prim(727)), Some(prim(728))),
            None,
            "a repeat before the second prim does not make one distinct"
        );
    }

    /// A session connected to a socket of this test's own, standing in for the
    /// region. `Session::connect` binds a circuit and sends `UseCircuitCode` at
    /// the address it is handed, and nothing has to answer for that circuit to
    /// exist and to receive.
    async fn loopback_session() -> (Session, tokio::net::UdpSocket) {
        let sim = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let session = Session::connect(
            sim.local_addr().unwrap(),
            Agent {
                agent_id: Uuid::from_u128(1),
                session_id: Uuid::from_u128(2),
                circuit_code: 42,
            },
        )
        .await
        .unwrap();
        (session, sim)
    }

    /// One full update for a prim of `local_id`, from the region's socket to the
    /// session's, in the shape `world::objects_in` reads back: a 60-byte object
    /// data block carries the position as three floats at its head.
    async fn send_full_update(
        sim: &tokio::net::UdpSocket,
        peer: SocketAddr,
        local_id: u32,
        sequence: u32,
    ) {
        use ferroan_protocol::msgs::object_update::ObjectData;
        let mut packed = vec![0u8; 60];
        packed[0..4].copy_from_slice(&128.0f32.to_le_bytes());
        packed[4..8].copy_from_slice(&128.0f32.to_le_bytes());
        packed[8..12].copy_from_slice(&25.2f32.to_le_bytes());
        let mut object = ObjectUpdate::default();
        object.object_data.push(ObjectData {
            id: local_id,
            full_id: Uuid::from_u128(u128::from(local_id)),
            p_code: world::PCODE_PRIM,
            scale: Vec3::new(1.0, 2.0, 0.4),
            object_data: packed,
            ..ObjectData::default()
        });
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(&object, sequence, true, false, &[], &mut bytes).unwrap();
        sim.send_to(&bytes, peer).await.unwrap();
    }

    /// The two prims a course wait names, and nothing else: the flood below is
    /// made of prims outside this pair, so a circuit that fills its capture and
    /// errors cannot also match.
    fn a_course_prim(object: SeenObject) -> bool {
        object.pcode == world::PCODE_PRIM && (object.local_id == 727 || object.local_id == 728)
    }

    /// Fill one circuit's armed capture up to its bound and leave one more update
    /// on the wire, so that circuit's next receive is the capture-full error the
    /// review forced. Every packet is a prim [`a_course_prim`] refuses, so
    /// filling the capture cannot also match the wait and turn two prims into a
    /// guess.
    ///
    /// The flood goes a chunk at a time with the circuit drained between chunks.
    /// Sent whole, the kernel drops datagrams once the receive queue is full and
    /// the capture never reaches its bound: what has to fill is the capture and
    /// not the queue. The last one is left undrained, because the error is raised
    /// on a receive and an empty queue would only run the wait out.
    async fn flood_past_the_capture(
        sim: &tokio::net::UdpSocket,
        peer: SocketAddr,
        watcher: &mut Session,
    ) {
        let bound = crate::session::OBSERVER_HISTORY as u32;
        let mut index = 0u32;
        while index < bound {
            let end = (index + 32).min(bound);
            while index < end {
                send_full_update(sim, peer, 9000 + index, 500 + index).await;
                index += 1;
            }
            watcher.drive(STEP).await.unwrap();
        }
        send_full_update(sim, peer, 9000 + index, 500 + index).await;
    }

    /// Fill one circuit's armed capture to one below its bound, then leave a
    /// matching update and one refused datagram undrained on the wire, so that
    /// circuit's next receive queues the matching update into its inbox and
    /// then fails on the datagram after it: the packet sequence in which one
    /// drive both queues and errors, which is the sequence the review's probe
    /// forced.
    ///
    /// The flood itself is [`flood_past_the_capture`]'s one packet short, so
    /// the matching update's record is the capture's last and the refused
    /// datagram after it is the one that finds the capture full. Both are left
    /// undrained because the error is raised on a receive and an empty queue
    /// would only run the wait out, and the chunks drain between sends for the
    /// same reason the sibling flood's do: sent whole, the kernel drops
    /// datagrams once the receive queue is full.
    async fn flood_one_below_and_queue_a_match(
        sim: &tokio::net::UdpSocket,
        peer: SocketAddr,
        watcher: &mut Session,
    ) {
        let bound = crate::session::OBSERVER_HISTORY as u32;
        let mut index = 0u32;
        while index < bound - 1 {
            let end = (index + 32).min(bound - 1);
            while index < end {
                send_full_update(sim, peer, 9000 + index, 500 + index).await;
                index += 1;
            }
            watcher.drive(STEP).await.unwrap();
        }
        // The matching prim, then the datagram that overflows the capture. The
        // sequences continue the flood's, so both are newer than everything the
        // circuit has seen: the prim is dispatched into the inbox on the first
        // receive and the next receive is the error.
        send_full_update(sim, peer, 728, 500 + index).await;
        send_full_update(sim, peer, 9000 + index, 501 + index).await;
    }

    /// Drive the wait far enough that a fifteen-second run cannot pass for it.
    async fn drive_to_the_error(owner: &mut Session, watcher: &mut Session) -> ObjectWait {
        tokio::time::timeout(
            Duration::from_secs(30),
            wait_object(owner, watcher, a_course_prim),
        )
        .await
        .expect("the circuit error ends the wait and not its fifteen seconds")
        .expect_err("a capture-full error fails the confirmation")
    }

    /// A circuit error keeps the prim the wait had already matched, exactly as a
    /// timeout does.
    ///
    /// The review's probe: the owner matched local id 727, the watcher's next
    /// receive returned its capture-full error, and the confirmation came back
    /// with no id at all - so the course's cleanup list omitted the piece the
    /// region had made and its owner was never asked to delete it. The timeout
    /// exit beside these two kept the id and they dropped it.
    ///
    /// Driven over a real circuit and not over the accumulator, because the
    /// defect was in the exit and not in the decision the exit takes. The
    /// watcher's capture is filled to its bound and one update is left on the
    /// wire, so its first receive is the error; the owner's prim is waiting on
    /// its own circuit at the same time. The assertion on the message is what
    /// stops a timeout, which keeps the same id, from passing for it.
    #[tokio::test]
    async fn a_circuit_error_keeps_the_prim_the_wait_already_matched() {
        let (mut owner, owner_sim) = loopback_session().await;
        let (mut watcher, watcher_sim) = loopback_session().await;
        watcher.capture_prim_arrival(PrimTrace::Arrival(8000.0));
        let watcher_addr = watcher.local_addr().unwrap();
        flood_past_the_capture(&watcher_sim, watcher_addr, &mut watcher).await;
        send_full_update(&owner_sim, owner.local_addr().unwrap(), 727, 11).await;
        let failure = drive_to_the_error(&mut owner, &mut watcher).await;
        assert!(
            failure.message.contains("prim arrival capture is full"),
            "the wait has to end on the circuit error and not on a timeout, which keeps \
             the same id and would answer this test without the fix: {}",
            failure.message
        );
        assert_eq!(
            failure.partial.map(|found| found.local_id),
            Some(727),
            "the prim the owner matched travels beside the error"
        );
    }

    /// The same exit still drops a guess. Preserving the id on an error must not
    /// preserve one when two distinct prims matched, because then no single id is
    /// the one the caller meant and deleting either would be a guess.
    #[tokio::test]
    async fn a_circuit_error_still_drops_a_guess() {
        let (mut owner, owner_sim) = loopback_session().await;
        let (mut watcher, watcher_sim) = loopback_session().await;
        watcher.capture_prim_arrival(PrimTrace::Arrival(8000.0));
        let watcher_addr = watcher.local_addr().unwrap();
        flood_past_the_capture(&watcher_sim, watcher_addr, &mut watcher).await;
        send_full_update(&owner_sim, owner.local_addr().unwrap(), 727, 11).await;
        send_full_update(&owner_sim, owner.local_addr().unwrap(), 728, 12).await;
        let failure = drive_to_the_error(&mut owner, &mut watcher).await;
        assert!(
            failure.message.contains("prim arrival capture is full"),
            "the wait has to end on the circuit error: {}",
            failure.message
        );
        assert_eq!(
            failure.partial, None,
            "two distinct prims are no single id, on an error exit as on a timeout"
        );
    }

    /// A prim the failing circuit queued before its error travels with the
    /// error, exactly as a prim the wait had already matched does.
    ///
    /// The review's first probe: the watcher's drive received the matching
    /// update into its inbox and then failed on the datagram after it, in the
    /// same call, and the error exit built the cleanup result before reading
    /// that circuit's inbox - so 728 sat unread in it and the wait came back
    /// with no id at all, leaving the prim standing in the region after a run
    /// that had been required to delete it. The owner sees nothing here, so
    /// the queued prim is the only evidence there is.
    #[tokio::test]
    async fn a_circuit_error_keeps_the_prim_queued_on_the_failing_circuit() {
        let (mut owner, _owner_sim) = loopback_session().await;
        let (mut watcher, watcher_sim) = loopback_session().await;
        watcher.capture_prim_arrival(PrimTrace::Arrival(8000.0));
        let watcher_addr = watcher.local_addr().unwrap();
        flood_one_below_and_queue_a_match(&watcher_sim, watcher_addr, &mut watcher).await;
        let failure = drive_to_the_error(&mut owner, &mut watcher).await;
        assert!(
            failure.message.contains("prim arrival capture is full"),
            "the wait has to end on the circuit error and not on a timeout, which \
             keeps no id and would answer this test without the fix: {}",
            failure.message
        );
        assert_eq!(
            failure.partial.map(|found| found.local_id),
            Some(728),
            "the prim the failing circuit queued before the error travels beside it"
        );
    }

    /// The same exit still drops a guess when the queued prim is the second
    /// distinct one.
    ///
    /// The review's second probe: the owner matched 727 and the failing
    /// circuit queued 728 before its error, and an exit that reads neither
    /// inbox came back with 727 as the unique match - the owner a deletion
    /// target despite two distinct prims, the second never mentioned. With
    /// both inboxes read into the match state the wait sees two distinct prims
    /// and drops the guess, as the timeout exit does.
    #[tokio::test]
    async fn a_circuit_error_drops_the_guess_when_the_queued_prim_is_the_second() {
        let (mut owner, owner_sim) = loopback_session().await;
        let (mut watcher, watcher_sim) = loopback_session().await;
        watcher.capture_prim_arrival(PrimTrace::Arrival(8000.0));
        let watcher_addr = watcher.local_addr().unwrap();
        flood_one_below_and_queue_a_match(&watcher_sim, watcher_addr, &mut watcher).await;
        send_full_update(&owner_sim, owner.local_addr().unwrap(), 727, 11).await;
        let failure = drive_to_the_error(&mut owner, &mut watcher).await;
        assert!(
            failure.message.contains("prim arrival capture is full"),
            "the wait has to end on the circuit error: {}",
            failure.message
        );
        assert_eq!(
            failure.partial, None,
            "two distinct prims are no single id, even when the second was queued \
             on the circuit that failed"
        );
    }

    /// The bytes the bounded-body tests below write, and the piece they write them
    /// in.
    ///
    /// Eight times the limit and not a little over it: the finding is that a reply
    /// past the limit is buffered **whole** before its length is compared with it,
    /// so a body one chunk over the limit is refused at the same point either way
    /// and witnesses nothing.
    const BODY_TOTAL: usize = 64 * 1024 * 1024;
    const BODY_CHUNK: usize = 64 * 1024;

    /// A reply of [`BODY_TOTAL`] bytes with **no declared length**, written in
    /// [`BODY_CHUNK`] pieces and closed, and a counter of the bytes that reached
    /// the socket.
    ///
    /// Chunked framing and no `Content-Length`, which is the shape the finding is
    /// about. A reply that declares its length is refused by
    /// [`crate::body::read_limited`]'s first check without a byte being read, and
    /// what `Response::bytes()` buffers whole is the body whose length is unknown
    /// until its last chunk arrives -- which is also what a region behind a proxy
    /// sends, and the case `read_limited`'s chunk loop exists for.
    ///
    /// The counter is what the test reads. The refusal's own words say which limit
    /// was crossed; the count says **when** -- a client that stopped reading at the
    /// limit leaves the server writing into a socket nobody drains, and a client
    /// that read the whole body lets the server finish it. It also says which of
    /// the two bounds fired: a refusal at the declared-length check writes no body
    /// at all, and a test that could not tell the two apart would pass on the
    /// easier of them.
    async fn undeclared_body() -> (
        String,
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
        tokio::task::JoinHandle<()>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port is free");
        let url = format!(
            "http://{}/CAPS/00000000000040008000000000000006/FetchInventoryDescendents2/",
            listener.local_addr().unwrap()
        );
        let written = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = std::sync::Arc::clone(&written);
        let task = tokio::spawn(async move {
            let head: &[u8] = b"HTTP/1.1 200 OK\r\n\
                              Content-Type: application/llsd+xml\r\n\
                              Transfer-Encoding: chunked\r\n\
                              Connection: close\r\n\r\n";
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let _ = crate::body::read_http_request(&mut sock).await;
                let chunk = vec![b'x'; BODY_CHUNK];
                let frame = format!("{BODY_CHUNK:x}\r\n").into_bytes();
                let mut total = 0usize;
                if sock.write_all(head).await.is_ok() {
                    while total < BODY_TOTAL {
                        let mut piece = frame.clone();
                        piece.extend_from_slice(&chunk);
                        piece.extend_from_slice(b"\r\n");
                        if sock.write_all(&piece).await.is_err() {
                            // The client stopped reading at the limit and dropped the
                            // response, which is the fact this counter exists to
                            // record.
                            break;
                        }
                        total += BODY_CHUNK;
                        counted.fetch_add(BODY_CHUNK, std::sync::atomic::Ordering::Relaxed);
                    }
                    let _ = sock.write_all(b"0\r\n\r\n").await;
                }
                let _ = sock.shutdown().await;
            }
        });
        (url, written, task)
    }

    /// The three claims a bounded read has to carry, and the only three a refusal
    /// and a byte count can settle.
    ///
    /// The first is that the limit is the one named: a reply refused for being
    /// `BODY_TOTAL` bytes names the length of the body it had already buffered and
    /// not the bound, which is the same defect in a different dress. The second is
    /// that a body was read at all, so that the two bounds are told apart and the
    /// easier one cannot stand in for the streaming one. The third is the memory
    /// claim, and it is the count and not the message that proves it.
    fn assert_read_against_the_limit(what: &str, error: &str, written: usize) {
        assert!(
            error.contains(&BODY_LIMIT.to_string()),
            "{what} refused with {error:?} after {written} bytes were written, and the bytes it names are not the limit it read against"
        );
        assert!(
            written >= BODY_CHUNK,
            "{what} was refused before a single body byte was written ({written}), so the bound that fired was the declared-length check and not the one under test: the stub declares no length"
        );
        assert!(
            written <= BODY_LIMIT * 2,
            "{what} read the whole {} byte body before refusing it, so the bound was applied after the read and not while it: {} bytes reached the socket",
            BODY_TOTAL,
            written
        );
    }

    /// The bound's readout, which neither the words nor the byte count above
    /// carry: a limit hit has to leave a row in `ferroan_diag`'s registry, and a
    /// bound that refuses without reporting is a bound the readout cannot see.
    ///
    /// A delta and not an absolute, for the reason [`limit_hits`] gives -- the
    /// registry is process-global and every bound in the workspace reports
    /// through it. `before` is the count taken before the call, and another of
    /// the three tests below can land inside the bracket and refuse the same id,
    /// which can only raise `after`; the assertion is therefore `>` and not `==`,
    /// and the three tests need no [`bound_guard`] between them for that reason.
    fn assert_reported(what: &str, before: u64) {
        let after = limit_hits(ferroan_diag::BOT_CAP_BODY, "refuse");
        assert!(
            after > before,
            "{what} refused a reply past the {BODY_LIMIT} byte bound and reported \
             nothing under `{}`: {} hits before the call and {} after",
            ferroan_diag::BOT_CAP_BODY,
            before,
            after
        );
    }

    /// A capability post whose reply declares no length is bounded while it is
    /// read, not after.
    ///
    /// The review's sixth finding: `post_llsd` collected the entire response and
    /// then compared its length with [`BODY_LIMIT`], so a large folder listing --
    /// the four fetch steps' own witness, posted to a URL a region named -- could
    /// exhaust memory before the check ran. The bounded reader at
    /// [`crate::body::read_limited`] already handles both the declared and the
    /// undeclared case, and this is the undeclared one.
    #[tokio::test]
    async fn a_capability_post_is_bounded_while_its_reply_is_read() {
        let (url, written, server) = undeclared_body().await;
        let http = crate::login::http_client().expect("a client builds");
        let before = limit_hits(ferroan_diag::BOT_CAP_BODY, "refuse");
        let reply = post_llsd(&http, &url, &Llsd::new_map()).await;
        let wrote = written.load(std::sync::atomic::Ordering::Relaxed);
        server.abort();
        assert_read_against_the_limit(
            "a capability post",
            &reply.expect_err("a 64 MiB reply past an 8 MiB limit is refused"),
            wrote,
        );
        assert_reported("a capability post", before);
    }

    /// The same bound on the upload post, which shares the shape and not the
    /// caller.
    ///
    /// `post_bytes_llsd` is the texture upload's completion poll, and it collected
    /// its reply with the same `bytes()` call and the same check after it. Three
    /// call sites, one defect, and a fix applied to the one the review names would
    /// leave the other two buffering a region's reply whole.
    #[tokio::test]
    async fn an_upload_post_is_bounded_while_its_reply_is_read() {
        let (url, written, server) = undeclared_body().await;
        let http = crate::login::http_client().expect("a client builds");
        let before = limit_hits(ferroan_diag::BOT_CAP_BODY, "refuse");
        let reply = post_bytes_llsd(&http, &url, b"<request/>").await;
        let wrote = written.load(std::sync::atomic::Ordering::Relaxed);
        server.abort();
        assert_read_against_the_limit(
            "an upload post",
            &reply.expect_err("a 64 MiB reply past an 8 MiB limit is refused"),
            wrote,
        );
        assert_reported("an upload post", before);
    }

    /// The same bound on the capability get, which is the one the texture walk
    /// posts five times in a row.
    ///
    /// `get_bytes` is `fetch_texture`'s read and it retries five times on every
    /// failure (`scenario.rs` 2849-2857), so an unbounded reply here is not one
    /// buffer but five -- and the loop's own bound is a count of attempts and not a
    /// count of bytes.
    #[tokio::test]
    async fn a_capability_get_is_bounded_while_its_reply_is_read() {
        let (url, written, server) = undeclared_body().await;
        let http = crate::login::http_client().expect("a client builds");
        let before = limit_hits(ferroan_diag::BOT_CAP_BODY, "refuse");
        let reply = get_bytes(&http, &url).await;
        let wrote = written.load(std::sync::atomic::Ordering::Relaxed);
        server.abort();
        assert_read_against_the_limit(
            "a capability get",
            &reply.expect_err("a 64 MiB reply past an 8 MiB limit is refused"),
            wrote,
        );
        assert_reported("a capability get", before);
    }
}
