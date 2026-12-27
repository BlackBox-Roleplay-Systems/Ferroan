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
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Framework/RegionInfo.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneManager.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `admin_create_region` body (P5.75, Q689): `XmlRpcCreateRegionMethod`,
//! `RemoteAdminPlugin.cs` 696–939 at Pin10 `7dbaf74dd6`, with the estate flow
//! behind it (`EstateDataService` through the pin's `EstateStore` code) and the
//! region file writer it calls (`RegionInfo.SaveRegionToFile` 885–906 and
//! `WriteNiniConfig` 811–883).
//!
//! The flow runs in the pin's order and answers the pin's messages, every one
//! of them from `fixtures/remote-admin/create-region.json`, which
//! `tools/remote-admin-oracle` recorded from the pinned C#: 72 cases covering
//! the success path, the file write and its path rules, every parameter check
//! and converter, the collisions, the capacity limit, the estate branches, the
//! flag reads and the UUID, IP and integer-conversion edges. The conversions
//! carry the recorded .NET texts — the converter, Nini, `IPAddress.Parse` and
//! `UUID` constructor answers `ini.json`'s probes capture from the pin — so a
//! wrong input answers exactly what the pin answers, and the unit tests drive
//! the port over those recorded texts.
//!
//! # What the created region is
//!
//! The pin creates and starts a live scene (901–905). Ferroan's created region
//! is a [`SceneRegistry`] entry — the thing the collision checks read — plus
//! the estate rows and the region file the method writes. There is no scene,
//! no module set, no grid registration and no parcel land; every divergence
//! that follows from that, and the others this row takes, are recorded in
//! [docs/found/Q689.md](../../../docs/found/Q689.md).
//!
//! # The request lock
//!
//! `m_requestLock` (703) serialises creates. [`CreateContext::create_lock`] is
//! that lock: held from after the entry log to the end of the body, across the
//! store, account-service and file writes, as the pin holds it across the
//! scene creation. The registry's own mutex is taken per lookup and never
//! across an await.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use uuid::Uuid;

use ferroan_db::Pool;
use ferroan_diag::{self, Kind, REGION_FILE_BYTES};

use crate::remote_admin::Value;

/// The tracing target the listener and its methods log under.
const LOG: &str = "ferroan::remote-admin";

/// .NET's null-reference text, which the pin's flow answers when it touches a
/// null it did not expect: a null `EstateDataService` at `GetEstates` (835), a
/// null `CurrentOrFirstScene` at `.UserAccountService` (847, 860), a null name
/// at the connector's `.ToString()` (`UserAccountServicesConnector.cs` 98; the
/// nil member reads are at 856–857), and the null directory that
/// `Path.GetDirectoryName` answers for a rooted path at `StartsWith` (803–804).
/// `auth.json` records the same text for the nil first parameter, and Q688
/// already answers it there.
pub const NULL_REFERENCE: &str = "Object reference not set to an instance of an object.";

/// The template the pin's `GetString` default answers when
/// `region_file_template` is absent (813).
const DEFAULT_TEMPLATE: &str = "{0}x{1}-{2}.ini";

/// `String.Format`'s refusal for an index past the argument list, probed on
/// the pinned runtime (`{9}` with five arguments).
const FORMAT_INDEX: &str = "Index (zero based) must be greater than or equal to zero and less than the size of the argument list.";

/// The `IPEndPoint.Port` setter's range refusal, probed on the pinned runtime.
const PORT_RANGE: &str =
    "Specified argument was out of the range of valid values. (Parameter 'value')";

/// `IPAddress.Parse`'s refusal text, which `create-region.json` records for
/// "the bad listen ip throws the parser's format error" and `ini.json`'s
/// `ip_probes` record for every refused text the port's parse drives.
const BAD_IP: &str = "An invalid IP address was specified.";

/// The `UUID` string constructor's refusal, which `create-region.json` records
/// for "the bad region id throws the uuid constructor error" and
/// `ini.json`'s `uuid_probes` record for every malformed shape.
const BAD_UUID: &str = "Invalid UUID";

/// Bytes one existing region persistence file may hold
/// (`region.region-file-bytes`).
///
/// The pin's `SaveRegionToFile` load (`RegionInfo.cs` 885–906) reads the whole
/// file with no cap, and its empty catch answers a load failure with a fresh
/// source. Ferroan reads one byte past this cap so the buffer cannot grow
/// further, and a file past the cap refuses the call under the id rather than
/// merging: the merge re-emits every byte it read, and the bound keeps the
/// retained bytes finite. The value is `config.ini-bytes`'s — the same Nini
/// text at the same cap. [docs/found/Q689.md](../../../docs/found/Q689.md)
/// records the divergence.
pub const MAX_REGION_FILE_BYTES: usize = 16 * 1024 * 1024;

/// One scene the pin's `SceneManager` holds, as the collision checks read it:
/// the fields `RegionInfo` feeds into the recorded messages (750–776) and the
/// scope the estate branch's account lookup uses (848, 861).
#[derive(Clone, Debug)]
pub struct KnownRegion {
    pub name: String,
    pub id: Uuid,
    pub loc_x: u32,
    pub loc_y: u32,
    pub addr: IpAddr,
    pub port: u16,
    pub scope_id: Uuid,
}

/// The scenes the process holds. The pin's `SceneManager.Scenes` is an
/// insertion-ordered list with dictionary lookups beside it (SceneManager.cs
/// 100–170); a Ferroan region process starts with the one region its
/// configuration names, and a created region joins the end, so the order and
/// the linear scans match. A lock per operation, never held across an await.
#[derive(Default)]
pub struct SceneRegistry {
    regions: Mutex<Vec<KnownRegion>>,
}

impl SceneRegistry {
    /// A registry seeded with `regions`, in the order they were added.
    pub fn new(regions: Vec<KnownRegion>) -> Self {
        Self {
            regions: Mutex::new(regions),
        }
    }

    /// `Scenes.Count` (718).
    pub fn count(&self) -> usize {
        let regions = self
            .regions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        regions.len()
    }

    /// `CurrentOrFirstScene` (846, 859): the first scene added, which is the
    /// one the pin's admin calls see because no request made another current.
    pub fn first(&self) -> Option<KnownRegion> {
        let regions = self
            .regions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        regions.first().cloned()
    }

    /// `TryGetScene(string)` (751): the name dictionary, whose comparer is the
    /// default and so ordinal (DoubleDictionaryThreadAbortSafe.cs).
    pub fn find_by_name(&self, name: &str) -> Option<KnownRegion> {
        let regions = self
            .regions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        regions.iter().find(|region| region.name == name).cloned()
    }

    /// `TryGetScene(UUID)` (728): the id dictionary.
    pub fn find_by_id(&self, id: Uuid) -> Option<KnownRegion> {
        let regions = self
            .regions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        regions.iter().find(|region| region.id == id).cloned()
    }

    /// `TryGetScene(uint, uint)` (757): the location scan, linear in the pin.
    pub fn find_by_location(&self, loc_x: u32, loc_y: u32) -> Option<KnownRegion> {
        let regions = self
            .regions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        regions
            .iter()
            .find(|region| region.loc_x == loc_x && region.loc_y == loc_y)
            .cloned()
    }

    /// `Scenes.Add`: the entry joins the end of the list.
    pub fn add(&self, region: KnownRegion) {
        let mut regions = self
            .regions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        regions.push(region);
    }
}

/// What [`admin_create_region`] holds beside the request: the registry, the
/// request lock, the estate store, the account service's URI and the regions
/// directory, with the four `[RemoteAdmin]` keys as written, because the pin
/// reads and converts them per call (705–707, 813) and an unreadable value is
/// a per-call failure, not a startup one.
pub struct CreateContext {
    /// The scenes the collision checks read and the created region joins.
    pub registry: SceneRegistry,
    /// `m_requestLock` (703).
    create_lock: tokio::sync::Mutex<()>,
    /// `m_application.EstateDataService` (835). `None` is the null service the
    /// pin answers with its null-reference text: no estate store configured,
    /// or one that would not open (docs/found/Q689.md).
    pub estate: Option<Pool>,
    /// The account service the estate owner lookup posts to
    /// (`currentOrFirst.UserAccountService`, 847, 860). An empty URI is a miss,
    /// which the flow reads as "not found".
    pub accounts_uri: String,
    /// `regionConfigPath` (785–795): the config directory's `Regions`, or the
    /// `Startup.regionload_regionsdir` override, the same value the region's
    /// own files load from.
    pub regions_dir: PathBuf,
    /// `[RemoteAdmin] region_limit`, as written (705). Absent is the code
    /// default 0, which switches the capacity check off.
    pub region_limit: Option<String>,
    /// `[RemoteAdmin] create_region_enable_voice`, as written (706).
    pub enable_voice: Option<String>,
    /// `[RemoteAdmin] create_region_public`, as written (707).
    pub public: Option<String>,
    /// `[RemoteAdmin] region_file_template`, as written (813).
    pub file_template: Option<String>,
}

impl CreateContext {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        registry: SceneRegistry,
        estate: Option<Pool>,
        accounts_uri: String,
        regions_dir: PathBuf,
        region_limit: Option<String>,
        enable_voice: Option<String>,
        public: Option<String>,
        file_template: Option<String>,
    ) -> Self {
        Self {
            registry,
            create_lock: tokio::sync::Mutex::new(()),
            estate,
            accounts_uri,
            regions_dir,
            region_limit,
            enable_voice,
            public,
            file_template,
        }
    }

    /// `m_requestLock` (`RemoteAdminPlugin.cs` 54), the one lock the plugin takes
    /// around every region-administration body that mutates: 703 for create, and
    /// 974, 1027 and 1085 for Q690's delete, close and modify. It is one static
    /// for the plugin, so those four serialise against each other and a slow
    /// close holds the other three off; `XmlRpcRegionQueryMethod` (1934–1961)
    /// takes no lock and reads the region's health while one runs.
    ///
    /// [`crate::remote_admin::RemoteAdmin`] reaches it through this context, so a
    /// listener that can serve `admin_create_region` takes it for all four.
    pub(crate) fn request_lock(&self) -> &tokio::sync::Mutex<()> {
        &self.create_lock
    }
}

/// `XmlRpcCreateRegionMethod` (696–939), in the pin's order, answering the
/// pin's messages. `members` is the request struct the auth already checked,
/// and `data` is the reply's member list, which the string and integer
/// parameter checks push `accepted` false into before they refuse (2431–2458).
/// `Ok` carries the success members the body pushes at 933–935.
pub(crate) async fn admin_create_region(
    ctx: &CreateContext,
    members: &[(String, Value)],
    data: &mut Vec<(String, Value)>,
) -> Result<Vec<(String, Value)>, String> {
    // 698: the entry log runs before the request lock.
    tracing::info!(target: LOG, "[RADMIN]: CreateRegion: new request");
    // 703: one create at a time, held across the body exactly as the pin holds
    // `m_requestLock` across its own.
    let _guard = ctx.create_lock.lock().await;

    // 705–707: the configuration keys, read and converted per call. Nini's
    // GetInt and GetBoolean have their own rules, recorded in
    // `fixtures/remote-admin/ini.json`, and an unreadable value throws here —
    // after the entry log, before anything else the method does.
    let region_limit = match ctx.region_limit.as_deref() {
        None => 0,
        Some(text) => nini_get_int(text)?,
    };
    let voice_default = match ctx.enable_voice.as_deref() {
        None => false,
        Some(text) => nini_get_bool(text)?,
    };
    let public_default = match ctx.public.as_deref() {
        None => true,
        Some(text) => nini_get_bool(text)?,
    };

    // 709–715: the string parameters first, then the integers, in that order —
    // a case missing both answers the string message (the recording's
    // "string before integer" ordering case).
    let checked = check_strings(
        members,
        data,
        &[
            "region_name",
            "listen_ip",
            "external_address",
            "estate_name",
        ],
    )?;
    let [region_name, listen_ip, external_host, estate_name] = <[&str; 4]>::try_from(checked)
        .map_err(|_| "internal: the checked strings do not match the names asked")?;
    check_integers(members, data, &["region_x", "region_y", "listen_port"])?;

    // 717–720: the capacity check, when a limit is set. The pin compares the
    // scene count as an `int` against the limit, so a negative limit refuses
    // every create, and the check runs before the id and the collisions.
    if region_limit != 0
        && i64::try_from(ctx.registry.count()).unwrap_or(i64::MAX) >= i64::from(region_limit)
    {
        return Err(format!(
            "cannot instantiate new region, server capacity {region_limit} already reached; delete regions first"
        ));
    }

    // 722–739: the requested id, or a random one. The guard is the pin's own
    // shape: the key present and the value not null and not empty. A non-string
    // member is the `(string)` cast fault inside `IsNullOrEmpty`, and a nil or
    // empty member takes the random branch with the pin's debug log.
    let nil = Value::Nil;
    let region_id = match member(members, "region_id") {
        Some(Value::String(text)) if !text.is_empty() => {
            let id = parse_pin_uuid(text)?;
            if let Some(scene) = ctx.registry.find_by_id(id) {
                return Err(format!(
                    "region UUID already in use by region {0}, UUID {1}, <{2},{3}>",
                    scene.name, scene.id, scene.loc_x, scene.loc_y
                ));
            }
            id
        }
        None | Some(Value::Nil) | Some(Value::String(_)) => {
            let id = Uuid::new_v4();
            tracing::debug!(target: LOG, "[RADMIN] CreateRegion: new region UUID {id}");
            id
        }
        Some(other) => return Err(cast_string(other)),
    };

    // 741–747: the RegionInfo fields. The location conversions are the pin's
    // `Convert.ToUInt32`, with its recorded rounding and its recorded
    // overflow and cast texts.
    let loc_x = convert_to_u32(member(members, "region_x").unwrap_or(&nil))?;
    let loc_y = convert_to_u32(member(members, "region_y").unwrap_or(&nil))?;

    // 750–755: the name collision.
    if let Some(scene) = ctx.registry.find_by_name(region_name) {
        return Err(format!(
            "region name already in use by region {0}, UUID {1}, <{2},{3}>",
            scene.name, scene.id, scene.loc_x, scene.loc_y
        ));
    }

    // 757–762: the location collision.
    if let Some(scene) = ctx.registry.find_by_location(loc_x, loc_y) {
        return Err(format!(
            "region location <{0},{1}> already in use by region {2}, UUID {3}, <{4},{5}>",
            loc_x, loc_y, scene.name, scene.id, scene.loc_x, scene.loc_y
        ));
    }

    // 764–776: the endpoint. The pin then tests the endpoint for a collision
    // (769–776), and that test is dead: `TryGetScene(IPEndPoint)` compares with
    // `InternalEndPoint.Equals(ipEndPoint.Address)`, which binds
    // `Equals(object)` and is always false, so a duplicate endpoint creates a
    // second region — the recording's "the duplicate endpoint does not collide"
    // case is the witness, and the bug is recorded under
    // docs/tranquillity-bugs. The parse, the port conversion and the zero
    // check all run, in the pin's order: the port setter's range refusal comes
    // before the zero test.
    let addr = parse_pin_ip(listen_ip)?;
    let port = u16::try_from(convert_to_i32(
        member(members, "listen_port").unwrap_or(&nil),
    )?)
    .map_err(|_| PORT_RANGE.to_owned())?;
    if port == 0 {
        return Err("listen_port is 0".to_owned());
    }

    // 778: the external host name. The string parameter check above already
    // made it a non-empty string.

    // 780–830: persist or not. `Convert.ToBoolean` of a missing member is the
    // null it answers false for, so an absent `persist` is volatile (829).
    let persist = convert_to_bool(member(members, "persist").unwrap_or(&nil))?;
    if persist {
        let region_ini_path = match member(members, "region_file") {
            // 811–821: the template branch, with the name sanitisation and the
            // five arguments in the pin's order.
            None => {
                let template = ctx.file_template.as_deref().unwrap_or(DEFAULT_TEMPLATE);
                let sanitized = region_name.replace([' ', ':', '/'], "_");
                let file = format_template(
                    template,
                    &[
                        loc_x.to_string(),
                        loc_y.to_string(),
                        region_id.to_string(),
                        port.to_string(),
                        sanitized,
                    ],
                )?;
                ctx.regions_dir.join(file)
            }
            // `Path.Combine(dir, null)` is the recorded ArgumentNullException.
            Some(Value::Nil) => return Err("Value cannot be null. (Parameter 'path2')".to_owned()),
            // 799–808: the named file, inside the regions directory by the
            // pin's string-prefix test.
            Some(Value::String(file)) => resolve_region_file(&ctx.regions_dir, file)?,
            Some(other) => return Err(cast_string(other)),
        };
        tracing::debug!(
            target: LOG,
            "[RADMIN] CreateRegion: persisting region {region_id} to {}",
            region_ini_path.display()
        );
        // 823: `SaveRegionToFile("dynamic region", path)` — the description is
        // never used; the writer takes the section name from the region name.
        save_region_to_file(
            &region_ini_path,
            region_name,
            region_entries(region_id, loc_x, loc_y, addr, port, external_host),
        )?;
    }

    // 833–899: the estate. `GetEstates` on a null service is the pin's
    // null-reference text; a store error answers as its own message, which is
    // the pin's driver-text class (docs/found/Q689.md).
    let pool = ctx.estate.as_ref().ok_or(NULL_REFERENCE)?;
    let estate_ids = ferroan_scene::estates_by_name(pool, estate_name)
        .await
        .map_err(|error| error.to_string())?;
    let mut estate = if estate_ids.is_empty() {
        // 837–884: a new estate. The owner resolution reads the first scene's
        // scope (848, 861); with no scenes at all the pin's
        // `CurrentOrFirstScene.UserAccountService` is its null reference.
        let current = ctx.registry.first().ok_or(NULL_REFERENCE)?;
        let user_id = if let Some(value) = member(members, "estate_owner_uuid") {
            // 840–849: the explicit uuid, which wins over the names. A nil
            // member is the null the `UUID` constructor refuses with
            // "Invalid UUID", and the existence check is the account service.
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Nil => String::new(),
                other => return Err(cast_string(other)),
            };
            let id = parse_pin_uuid(&text)?;
            if !crate::grid::user_exists(&ctx.accounts_uri, current.scope_id, id).await {
                return Err("Specified user was not found.".to_owned());
            }
            id
        } else if member(members, "estate_owner_first").is_some()
            && member(members, "estate_owner_last").is_some()
        {
            // 853–869: the name lookup. The pin's single `&` evaluates both
            // `ContainsKey` tests, so only one key present takes the else
            // below; and a null name reaches the connector's `.ToString()`,
            // which is the null reference there. A failed call answers a null
            // account in the connector's catch, which the flow reads as a miss.
            let first = nullable_string(members, "estate_owner_first")?;
            let last = nullable_string(members, "estate_owner_last")?;
            let (Some(first), Some(last)) = (first, last) else {
                return Err(NULL_REFERENCE.to_owned());
            };
            match crate::grid::account_principal_by_name(
                &ctx.accounts_uri,
                current.scope_id,
                &first,
                &last,
            )
            .await
            {
                Ok(Some(principal)) => principal,
                Ok(None) | Err(_) => return Err("Specified user was not found.".to_owned()),
            }
        } else {
            return Err("Estate owner details not provided.".to_owned());
        };

        // 876–884: create, name, owner, store, link. The store runs before the
        // link, so a failed link leaves the estate row behind — the recording's
        // "the failed link is refused after the estate is stored" case.
        let mut created = ferroan_scene::create_new_estate(pool)
            .await
            .map_err(|error| error.to_string())?;
        created.name = estate_name.to_owned();
        created.owner = user_id;
        ferroan_scene::write_estate(pool, &created)
            .await
            .map_err(|error| error.to_string())?;
        if ferroan_scene::link_region(pool, region_id, created.estate_id)
            .await
            .is_err()
        {
            return Err("Failed to join estate.".to_owned());
        }
        created
    } else {
        // 886–898: the existing estate. The region's own row is the fresh
        // `EstateSettings` of a created region — id 0 — which the comparison
        // sends to the reload-and-link branch, exactly as the recording's
        // "GetEstates TestEstate -> [777]" cases show.
        let estate_id = *estate_ids.first().ok_or(NULL_REFERENCE)?;
        let loaded = ferroan_scene::load_estate(pool, region_id)
            .await
            .map_err(|error| error.to_string())?
            .unwrap_or_else(|| ferroan_scene::default_stored(0));
        if loaded.estate_id != estate_id {
            // 891–897: the region is in another estate, or none. The MySQL
            // store answers null for a missing id here, which the pin turns
            // into a null reference at the store below; Ferroan substitutes the
            // fresh defaults under the linked id (docs/found/Q689.md).
            let wanted = ferroan_scene::load_estate_by_id(pool, estate_id)
                .await
                .map_err(|error| error.to_string())?
                .unwrap_or_else(|| ferroan_scene::default_stored(estate_id));
            if ferroan_scene::link_region(pool, region_id, estate_id)
                .await
                .is_err()
            {
                return Err("Failed to join estate.".to_owned());
            }
            wanted
        } else {
            loaded
        }
    };

    // 901–905, the divergence: the pin creates and starts a live scene here.
    // Ferroan's created region is the registry entry below — no scene, no
    // modules, no grid registration, no parcel land (docs/found/Q689.md) — so
    // what joins the registry is everything the collision checks and later
    // rows read. The scope id stays the zero id the pin's fresh `RegionInfo`
    // leaves; this flow never reads the new entry's scope.
    ctx.registry.add(KnownRegion {
        name: region_name.to_owned(),
        id: region_id,
        loc_x,
        loc_y,
        addr,
        port,
        scope_id: Uuid::nil(),
    });

    // 909–910: the public flag, then the estate store again. The flag read is
    // the plugin's own `GetBoolean` (2507–2528), not Nini's: the words true/t/1
    // and false/f/0 case-insensitively, anything else the configured default,
    // and a nil member the null its `.ToLower()` faults on.
    estate.public_access = plugin_get_bool(members, "public", public_default)?;
    ferroan_scene::write_estate(pool, &estate)
        .await
        .map_err(|error| error.to_string())?;

    // 913–925: voice. The flag is read exactly as the pin reads it — a member
    // of another type is the cast fault — and then the pin's loop runs over
    // the created scene's parcels. The oracle's own recording answers
    // `parcels: []` for every create case: a freshly created scene carries no
    // parcels, so the pin's loop runs over the empty set, and a Ferroan
    // created region (a registry entry, not a scene) carries none either. The
    // bits it would set are `ParcelFlags.AllowVoiceChat | UseEstateVoiceChan`
    // (536870912 | 1073741824) through `UpdateLandObject`; there is nothing to
    // update here (docs/found/Q689.md).
    if plugin_get_bool(members, "enable_voice", voice_default)? {
        // The pin's loop (917–924) ORs the two voice bits onto every parcel
        // of the scene it just created — the recording's voice case shows the
        // created stub scene's parcel coming back with them set. The region
        // created here has no scene and a registry entry carries no parcels,
        // so there is nothing to run over and no state the bits could show
        // in, and the reply carries none of them either way
        // (docs/found/Q689.md).
    }

    // 927–931: the heightmap. `LoadHeightmap` (2665–2698) logs first, then
    // finds the scene it was just given and asks for its terrain module. The
    // scene the recording's stub builds carries none, so the pin's throw at
    // 2678 is the answer the fixture holds; a region this build creates has
    // no modules either, and the same text answers here. A nil member is the
    // null the log prints as empty before the same throw. The load past the
    // module (2679–2693) is the terrain rows', not this one's.
    if let Some(value) = member(members, "heightmap_file") {
        let file = match value {
            Value::String(text) => text.clone(),
            Value::Nil => String::new(),
            other => return Err(cast_string(other)),
        };
        tracing::info!(target: LOG, "[RADMIN]: Terrain Loading: {file}");
        return Err("terrain module not available".to_owned());
    }

    // 933–937: the success members and the closing log.
    tracing::info!(target: LOG, "[RADMIN]: CreateRegion: request complete");
    Ok(vec![
        ("success".to_owned(), Value::Boolean(true)),
        (
            "region_name".to_owned(),
            Value::String(region_name.to_owned()),
        ),
        ("region_id".to_owned(), Value::String(region_id.to_string())),
    ])
}

/// The struct member under `name`, the `Hashtable` lookup the pin's casts read.
pub(crate) fn member<'a>(members: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    members
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

/// The `(string)` cast fault, whose text names the boxed type (2437).
pub(crate) fn cast_string(value: &Value) -> String {
    format!(
        "Unable to cast object of type '{0}' to type 'System.String'.",
        value.clr_type()
    )
}

/// The `(string)` cast fault for a value the `IConvertible` conversions refuse
/// (the probed `Convert.To*` texts).
fn cast_convertible(value: &Value) -> String {
    format!(
        "Unable to cast object of type '{0}' to type 'System.IConvertible'.",
        value.clr_type()
    )
}

/// `CheckStringParameters` (2431–2446): every name present, not null and not
/// empty, or the refusal the recording answers. A missing or empty name pushes
/// `accepted` false first; a value of another type is the cast fault inside
/// `IsNullOrEmpty`, which pushes nothing.
pub(crate) fn check_strings<'a>(
    members: &'a [(String, Value)],
    data: &mut Vec<(String, Value)>,
    names: &[&str],
) -> Result<Vec<&'a str>, String> {
    let mut checked = Vec::with_capacity(names.len());
    for name in names {
        let value = match members.iter().find(|(key, _)| key == name) {
            None => {
                data.push(("accepted".to_owned(), Value::Boolean(false)));
                return Err(format!("missing string parameter {name}"));
            }
            Some((_, value)) => value,
        };
        match value {
            Value::String(text) if text.is_empty() => {
                data.push(("accepted".to_owned(), Value::Boolean(false)));
                return Err(format!("parameter {name} is empty"));
            }
            Value::Nil => {
                data.push(("accepted".to_owned(), Value::Boolean(false)));
                return Err(format!("parameter {name} is empty"));
            }
            Value::String(text) => checked.push(text.as_str()),
            other => return Err(cast_string(other)),
        }
    }
    Ok(checked)
}

/// `CheckIntegerParams` (2448–2458): presence only — the conversions run later
/// at the fields that read them, with the converters' own texts.
pub(crate) fn check_integers(
    members: &[(String, Value)],
    data: &mut Vec<(String, Value)>,
    names: &[&str],
) -> Result<(), String> {
    for name in names {
        if !members.iter().any(|(key, _)| key == name) {
            data.push(("accepted".to_owned(), Value::Boolean(false)));
            return Err(format!("missing integer parameter {name}"));
        }
    }
    Ok(())
}

/// The plugin's `GetBoolean` (2507–2528): the key absent is the default, a nil
/// member is the null its `.ToLower()` faults on, the words true/t/1 and
/// false/f/0 match case-insensitively, and anything else is the default.
pub(crate) fn plugin_get_bool(
    members: &[(String, Value)],
    name: &str,
    default: bool,
) -> Result<bool, String> {
    match member(members, name) {
        None => Ok(default),
        Some(Value::Nil) => Err(NULL_REFERENCE.to_owned()),
        Some(Value::String(text)) => match text.to_lowercase().as_str() {
            "true" | "t" | "1" => Ok(true),
            "false" | "f" | "0" => Ok(false),
            _ => Ok(default),
        },
        Some(other) => Err(cast_string(other)),
    }
}

/// The member as a string, or `None` for absent and nil — the two the pin's
/// `(string)` cast answers null for.
fn nullable_string(members: &[(String, Value)], name: &str) -> Result<Option<String>, String> {
    match member(members, name) {
        None | Some(Value::Nil) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(other) => Err(cast_string(other)),
    }
}

// The conversions. Every message below is one the probe rounds captured from
// the pinned runtime or the fixture records.

/// Nini's `GetInt` (705): the stored text as an `Int32`, with the recorded
/// refusal texts. Nini trims and parses; `ini.json`'s probes settle the shape.
fn nini_get_int(text: &str) -> Result<i32, String> {
    let (negative, digits) = dotnet_int_digits(text)?;
    let magnitude: i128 = digits.parse().map_err(|_| overflow("Int32"))?;
    let value = if negative { -magnitude } else { magnitude };
    i32::try_from(value).map_err(|_| overflow("Int32"))
}

/// Nini's `GetBoolean` (706–707): the alias lookup, which is exact and
/// case-insensitive on `true` and `false` and answers nothing else — the
/// `ini.json` probes record the refusal text with the stored value inside it.
fn nini_get_bool(text: &str) -> Result<bool, String> {
    match text.to_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!(
            "Alias value not found: {text}. Add it to the Alias property."
        )),
    }
}

/// The integer text the .NET parses take, by the rule the probe rounds
/// measured on the pinned runtime: the leading six ASCII whitespaces —
/// space, tab, LF, CR, FF and VT, and nothing else, the NBSP, EN QUAD,
/// U+3000 and U+2028 wrappers refusing — then the trailing NULs, then the
/// trailing whitespaces again, with no loop: `"5\0"`, `"0\0\0"` and `"5 \0"`
/// parse while `"5\0 "`, `"5\0\t"` and a leading NUL throw (Q33d round 8's
/// probe, and this round's over `Convert.ToUInt32`, the pin's deserializer —
/// which decodes `&#0;` into the member text — and Nini's `GetInt`). An
/// optional sign follows, and ASCII digits only: `int.Parse("1_000")` is the
/// recorded refusal, so no digit separators. The digits come back as text
/// because a value past `i128` still answers the target type's overflow text,
/// which the caller knows.
fn dotnet_int_digits(text: &str) -> Result<(bool, &str), String> {
    let malformed = || format!("The input string '{text}' was not in a correct format.");
    let whitespace = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{0c}' | '\u{0b}');
    let trimmed = text
        .trim_start_matches(whitespace)
        .trim_end_matches('\0')
        .trim_end_matches(whitespace);
    if trimmed.is_empty() {
        return Err(malformed());
    }
    let (negative, digits) = match trimmed.strip_prefix('+') {
        Some(rest) => (false, rest),
        None => match trimmed.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, trimmed),
        },
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(malformed());
    }
    Ok((negative, digits))
}

fn overflow(wide: &str) -> String {
    format!("Value was either too large or too small for a {wide}.")
}

/// `Convert.ToUInt32` (746–747), with the recorded texts: nil is 0, the
/// integers are range-checked, the doubles round half to even and are
/// range-checked (NaN and the infinities overflow), the strings parse as above,
/// the booleans are 1 and 0, a `DateTime` is the invalid-cast text, and every
/// other boxed type is the `IConvertible` cast fault.
pub(crate) fn convert_to_u32(value: &Value) -> Result<u32, String> {
    match value {
        Value::Nil => Ok(0),
        Value::Integer(number) => u32::try_from(*number).map_err(|_| overflow("UInt32")),
        Value::Double(number) => {
            let rounded = number.round_ties_even();
            if rounded.is_nan() || rounded < 0.0 || rounded > u32::MAX as f64 {
                return Err(overflow("UInt32"));
            }
            Ok(rounded as u32)
        }
        Value::Boolean(flag) => Ok(u32::from(*flag)),
        Value::String(text) => {
            let (negative, digits) = dotnet_int_digits(text)?;
            let magnitude: i128 = digits.parse().map_err(|_| overflow("UInt32"))?;
            if negative || magnitude > u32::MAX as i128 {
                return Err(overflow("UInt32"));
            }
            Ok(magnitude as u32)
        }
        Value::DateTime(_) => Err("Invalid cast from 'DateTime' to 'UInt32'.".to_owned()),
        other => Err(cast_convertible(other)),
    }
}

/// `Int32.Parse(string)`, one argument: the text [`dotnet_int_digits`] measured
/// and the two recorded refusals, at the `Int32` range.
///
/// The remote admin's two delayed methods stringify a member and parse it this
/// way — `XmlRpcShutdownMethod` 575 and `XmlRpcRestartMethod` 318 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — and a third read, the restart's
/// `alerts` sum at 310, uses `Convert.ToInt32` on each entry and so is
/// [`convert_to_i32`]'s string arm. The two agree on every text: the
/// one-argument `Int32.Parse` carries `NumberStyles.Integer` and the current
/// culture, which is what [`convert_to_i32`]'s string arm reads, and both name
/// `Int32` in the overflow text. They differ only on a value that is not text,
/// and neither method is handed one — both call `.ToString()` first, so a
/// `<nil/>` member faults on the null reference rather than reaching a parse.
pub(crate) fn parse_int32_text(text: &str) -> Result<i32, String> {
    let (negative, digits) = dotnet_int_digits(text)?;
    let magnitude: i128 = digits.parse().map_err(|_| overflow("Int32"))?;
    let value = if negative { -magnitude } else { magnitude };
    i32::try_from(value).map_err(|_| overflow("Int32"))
}

/// `Convert.ToInt32` (767): the same shape, at the `Int32` range.
fn convert_to_i32(value: &Value) -> Result<i32, String> {
    match value {
        Value::Nil => Ok(0),
        Value::Integer(number) => i32::try_from(*number).map_err(|_| overflow("Int32")),
        Value::Double(number) => {
            let rounded = number.round_ties_even();
            if rounded.is_nan() || rounded < i32::MIN as f64 || rounded > i32::MAX as f64 {
                return Err(overflow("Int32"));
            }
            Ok(rounded as i32)
        }
        Value::Boolean(flag) => Ok(i32::from(*flag)),
        Value::String(text) => {
            let (negative, digits) = dotnet_int_digits(text)?;
            let magnitude: i128 = digits.parse().map_err(|_| overflow("Int32"))?;
            let value = if negative { -magnitude } else { magnitude };
            i32::try_from(value).map_err(|_| overflow("Int32"))
        }
        Value::DateTime(_) => Err("Invalid cast from 'DateTime' to 'Int32'.".to_owned()),
        other => Err(cast_convertible(other)),
    }
}

/// `Convert.ToBoolean` (780): nil is false, the integers and doubles are the
/// non-zero test (so NaN is true, as the probe recorded), the strings are
/// `true` and `false` trimmed and case-insensitive, and the refusals are the
/// recorded texts.
fn convert_to_bool(value: &Value) -> Result<bool, String> {
    match value {
        Value::Nil => Ok(false),
        Value::Boolean(flag) => Ok(*flag),
        Value::Integer(number) => Ok(*number != 0),
        Value::Double(number) => Ok(*number != 0.0),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.eq_ignore_ascii_case("true") {
                return Ok(true);
            }
            if trimmed.eq_ignore_ascii_case("false") {
                return Ok(false);
            }
            Err(format!(
                "String '{text}' was not recognized as a valid Boolean."
            ))
        }
        Value::DateTime(_) => Err("Invalid cast from 'DateTime' to 'Boolean'.".to_owned()),
        other => Err(cast_convertible(other)),
    }
}

/// The `UUID` string constructor (727), by the rules `ini.json`'s
/// `uuid_probes` capture from the pin: plain spaces trimmed off both ends —
/// and nothing else, the tab- and NBSP-wrapped text refusing — then either
/// the hyphenated form, at least 36 characters with exact `-` at 8, 13, 18
/// and 23 and the first 36 characters hex around them, anything past them
/// ignored, or the simple form, the first 32 characters all ASCII hex. The
/// two hex tests differ, as the capture records: the hyphenated form takes
/// the low byte of each character — U+0663 (low byte 0x63, ASCII `c`) and
/// U+0643 (0x43, `C`) both parse and print lowercase — while a character
/// whose low byte is not an ASCII hex digit refuses, and the simple form is
/// ASCII alone. Everything else is "Invalid UUID", including the
/// 31-character run and the U+012D standing at a dash position.
fn parse_pin_uuid(text: &str) -> Result<Uuid, String> {
    let trimmed = text.trim_matches(' ');
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() >= 36
        && chars[8] == '-'
        && chars[13] == '-'
        && chars[18] == '-'
        && chars[23] == '-'
        && let Some(array) =
            low_byte_nibbles(&chars, [(0, 8), (9, 13), (14, 18), (19, 23), (24, 36)])
    {
        return Ok(Uuid::from_bytes(array));
    }
    if chars.len() >= 32 && chars[..32].iter().all(|c| c.is_ascii_hexdigit()) {
        let hex: String = chars[..32].iter().collect();
        return Uuid::parse_str(&hex).map_err(|_| BAD_UUID.to_owned());
    }
    Err(BAD_UUID.to_owned())
}

/// The hyphenated form's low-byte hex rule over the five character ranges: a
/// character passes when its low byte is an ASCII hex digit and takes that
/// digit's value. The thirty-two digits pack two to a byte, in UUID byte
/// order. `None` is the refusal.
fn low_byte_nibbles(chars: &[char], ranges: [(usize, usize); 5]) -> Option<[u8; 16]> {
    let mut nibbles = [0u8; 32];
    let mut index = 0;
    for (start, end) in ranges {
        for &c in &chars[start..end] {
            let byte = (c as u32 & 0xff) as u8;
            let value = match char::from(byte) {
                '0'..='9' => byte - b'0',
                'a'..='f' => byte - b'a' + 10,
                'A'..='F' => byte - b'A' + 10,
                _ => return None,
            };
            nibbles[index] = value;
            index += 1;
        }
    }
    let mut bytes = [0u8; 16];
    for (index, pair) in nibbles.chunks(2).enumerate() {
        bytes[index] = (pair[0] << 4) | pair[1];
    }
    Some(bytes)
}

/// `IPAddress.Parse` (765), by the rules `ini.json`'s `ip_probes` capture
/// from the pin: IPv6 first, with a `%scope` suffix accepted and dropped from
/// the printed address; then the legacy IPv4 form, whose parts take hex
/// (`0x10`), octal (`077`) or decimal bases, whose non-final parts are 8 bits
/// and whose final part takes the rest (so `1.300` is 1.0.1.44 and
/// `1.16777216` is refused); and the recorded refusal for everything else. A
/// `+` sign is refused, as the probe recorded, and trailing spaces are not
/// trimmed.
fn parse_pin_ip(text: &str) -> Result<IpAddr, String> {
    if let Some((head, _scope)) = text.split_once('%')
        && let Ok(address) = head.parse::<Ipv6Addr>()
    {
        return Ok(IpAddr::V6(address));
    }
    if let Ok(address) = text.parse::<Ipv6Addr>() {
        return Ok(IpAddr::V6(address));
    }
    parse_ipv4_legacy(text)
        .map(IpAddr::V4)
        .ok_or_else(|| BAD_IP.to_owned())
}

/// The legacy IPv4 form, one part per octet with the final part taking the
/// remaining width, as the probes recorded.
fn parse_ipv4_legacy(text: &str) -> Option<Ipv4Addr> {
    let parts: Vec<&str> = text.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let count = parts.len();
    let mut value: u64 = 0;
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() || part.starts_with('+') {
            return None;
        }
        let (radix, digits) =
            if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
                (16, hex)
            } else if part.len() > 1 && part.starts_with('0') {
                (8, &part[1..])
            } else {
                (10, *part)
            };
        if digits.is_empty() {
            return None;
        }
        // `from_str_radix` takes no sign, so `-1` and a space inside the part
        // fail here, as the probe's trailing-space case does.
        let parsed = u32::from_str_radix(digits, radix).ok()?;
        if index < count - 1 {
            if parsed > 0xFF {
                return None;
            }
            value |= u64::from(parsed) << (8 * (3 - index));
        } else {
            // The final part takes the width the 8-bit parts leave: 8 bits for
            // four parts, 16 for three, 24 for two, all 32 for one — the probe's
            // `1.300` (24 bits), `1.2.3` (16) and `4294967295` (32) settle it.
            let bits = (5 - count) * 8;
            let limit = if bits >= 32 {
                u64::from(u32::MAX)
            } else {
                (1u64 << bits) - 1
            };
            if u64::from(parsed) > limit {
                return None;
            }
            value |= u64::from(parsed);
        }
    }
    let value = u32::try_from(value).ok()?;
    Some(Ipv4Addr::from(value))
}

/// `Path.GetFullPath` (803, 804): the absolute path with `.` dropped and `..`
/// resolved lexically, clamped at the root, and a relative path resolved
/// against the working directory. The probes recorded `/..` as `/` on the
/// runtime this host runs, and one difference they recorded that this does not
/// carry: .NET keeps a single trailing separator (`/base/` stays `/base/`),
/// which no comparison in this flow reads.
///
/// The root is the host's and never a literal. A path with a root but no drive
/// is not absolute on Windows, so it takes the working directory's drive and
/// replaces its directory: `Path.GetFullPath("/a/b")` answers `D:\a\b` there
/// against the current drive and `/a/b` here. A test that spelled the Unix root
/// into the expectation reddened the windows-latest job, which answered
/// `D:\a\c.ini` for `/a/b/../c.ini`; the tests below build the root from
/// `current_dir`'s own first component instead. A first port here rebuilt the
/// path from the root separator alone, which turned `D:\a\b` into `\a\b` and
/// failed the same job's working-directory join.
fn get_full_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map_or_else(|_| path.to_path_buf(), |cwd| cwd.join(path))
    };
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    let mut prefix: Option<std::ffi::OsString> = None;
    let mut rooted = false;
    for component in absolute.components() {
        match component {
            Component::Prefix(component) => {
                prefix = Some(component.as_os_str().to_os_string());
                rooted = true;
            }
            Component::RootDir => rooted = true,
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            other => parts.push(other.as_os_str().to_owned()),
        }
    }
    // As `normalize_dots` in `crates/ferroan-config/src/load.rs`: the root
    // separator joins the prefix as text, because pushing it with
    // `PathBuf::push` does not sit well against a drive prefix on Windows —
    // this keeps `C:\foo\..\bar` on `C:`.
    let mut out = if let Some(prefix) = prefix {
        let mut text = prefix;
        if rooted {
            text.push(std::path::MAIN_SEPARATOR_STR);
        }
        PathBuf::from(text)
    } else if rooted {
        PathBuf::from(std::path::MAIN_SEPARATOR_STR)
    } else {
        PathBuf::new()
    };
    for part in &parts {
        out.push(part);
    }
    out
}

/// The `region_file` branch (799–808): combine with the regions directory,
/// take the normalized path's directory, and compare it against the normalized
/// regions directory with `String.StartsWith` — a string prefix, which is why
/// the sibling directory the recording captures (`Regions` beside `Regions-evill`)
/// passes and a genuine escape does not. A rooted path with no directory at all
/// is `Path.GetDirectoryName`'s null, and `StartsWith` on it is the pin's null
/// reference.
fn resolve_region_file(regions_dir: &Path, file: &str) -> Result<PathBuf, String> {
    let joined = regions_dir.join(file);
    let full = get_full_path(&joined);
    let requested = full.parent().ok_or(NULL_REFERENCE)?;
    let directory = get_full_path(regions_dir);
    if requested
        .to_string_lossy()
        .starts_with(directory.to_string_lossy().as_ref())
    {
        Ok(joined)
    } else {
        Err("Invalid location for region file.".to_owned())
    }
}

/// `String.Format` (813–820) over the five arguments, for the templates a
/// remote-admin configuration can hold: plain `{0}` to `{4}` items, `{{` and
/// `}}` escapes, and the recorded index refusal for an item past the list. The
/// format specifiers and the malformed-item texts the probe recorded are
/// offset-dependent .NET messages this build does not reproduce; a template
/// using them answers this build's own refusal (docs/found/Q689.md).
fn format_template(template: &str, args: &[String]) -> Result<String, String> {
    let unsupported = || {
        format!("region_file_template {template:?} uses a format item this build does not support")
    };
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '{' if chars.get(index + 1) == Some(&'{') => {
                out.push('{');
                index += 2;
            }
            '}' if chars.get(index + 1) == Some(&'}') => {
                out.push('}');
                index += 2;
            }
            '{' => {
                let mut cursor = index + 1;
                let mut digits = String::new();
                while cursor < chars.len() && chars[cursor].is_ascii_digit() {
                    digits.push(chars[cursor]);
                    cursor += 1;
                }
                if digits.is_empty() || chars.get(cursor) != Some(&'}') {
                    return Err(unsupported());
                }
                let position: usize = digits.parse().map_err(|_| unsupported())?;
                if position > 4 {
                    return Err(FORMAT_INDEX.to_owned());
                }
                out.push_str(&args[position]);
                index = cursor + 1;
            }
            '}' => return Err(unsupported()),
            text => {
                out.push(text);
                index += 1;
            }
        }
    }
    Ok(out)
}

/// The nine keys `WriteNiniConfig` (811–882) writes for a created region: the
/// fresh `RegionInfo`'s other fields all answer their skip conditions — the
/// empty `DataStore`, the 256 sizes, the zero prim bounds, the `-1` per-user
/// cap, the zero linkset and agent caps, the zero scope, the empty region type
/// and the null maptile fields — and `MaxPrims` is the `m_objectCapacity`
/// default. The `False` words are C#'s `bool.ToString()`.
fn region_entries(
    id: Uuid,
    loc_x: u32,
    loc_y: u32,
    addr: IpAddr,
    port: u16,
    external_host: &str,
) -> Vec<(String, String)> {
    vec![
        ("RegionUUID".to_owned(), id.to_string()),
        ("Location".to_owned(), format!("{loc_x},{loc_y}")),
        ("DisallowResidents".to_owned(), "False".to_owned()),
        ("DisallowForeigners".to_owned(), "False".to_owned()),
        ("InternalAddress".to_owned(), addr.to_string()),
        ("InternalPort".to_owned(), port.to_string()),
        ("ExternalHostName".to_owned(), external_host.to_owned()),
        ("ClampPrimSize".to_owned(), "False".to_owned()),
        ("MaxPrims".to_owned(), "15000".to_owned()),
    ]
}

/// `SaveRegionToFile` (885–906): the `.ini` test, the load — bounded by
/// [`MAX_REGION_FILE_BYTES`], a file past the bound refusing under it and
/// every other load failure answering a fresh source — the section replace,
/// and the write. Nini's
/// save form is what the recording's file bytes settle and the probe round
/// confirms: CRLF endings, sections contiguous with no blank lines the file
/// did not already hold, `key = value` lines whatever spacing they were read
/// with, comments and blank lines kept where they stand, and a section the
/// document already holds replaced in place while a new one joins the end.
fn save_region_to_file(
    path: &Path,
    section: &str,
    entries: Vec<(String, String)>,
) -> Result<(), String> {
    if !path.to_string_lossy().to_lowercase().ends_with(".ini") {
        return Err("Invalid file type for region persistence.".to_owned());
    }
    let mut document = match read_existing(path) {
        Existing::Text(text) => NiniDocument::parse(&text),
        Existing::PastTheBound(size) => {
            ferroan_diag::refuse(
                REGION_FILE_BYTES,
                Kind::Hard,
                MAX_REGION_FILE_BYTES as u64,
                size,
                "remote-admin",
            );
            return Err(format!(
                "the region file could not be read: {size} bytes is past the \
                 {} byte bound",
                MAX_REGION_FILE_BYTES
            ));
        }
        // The pin's catch at 894–896 answers any other load failure — a
        // missing file, bytes within the bound that will not decode — with a
        // fresh source; a file past the bound refuses under its own arm.
        Existing::Fresh => NiniDocument::default(),
    };
    document.set_section(section, entries);
    std::fs::write(path, document.render())
        .map_err(|error| format!("the region file could not be written: {error}"))
}

/// What the merge's load of an existing file answers: its text within the
/// bound, a refusal carrying the file's true size once past it, or the fresh
/// source a load failure takes.
enum Existing {
    Text(String),
    PastTheBound(u64),
    Fresh,
}

/// The bounded read: the file's bytes up to one byte past
/// [`MAX_REGION_FILE_BYTES`], so the buffer cannot grow further however large
/// the file is. The bound is on bytes, not on decoding — a file past the cap
/// refuses whatever its bytes spell, because the merge would re-emit them
/// either way — and the refusal carries the file's true size, which the
/// capped read alone no longer shows. Only a file within the cap meets the
/// decode question, and a decode failure there is the load failure the pin's
/// catch answers with a fresh source, and so is this too.
fn read_existing(path: &Path) -> Existing {
    use std::io::Read;
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(_) => return Existing::Fresh,
    };
    let mut bytes = Vec::new();
    let mut taken = (&file).take(MAX_REGION_FILE_BYTES as u64 + 1);
    if taken.read_to_end(&mut bytes).is_err() {
        return Existing::Fresh;
    }
    if bytes.len() > MAX_REGION_FILE_BYTES {
        // The file's true size, not the capped read: the reply and the
        // diagnostic carry how large the file actually is. A metadata failure
        // after a successful read has no size to report but the read's own.
        let size = std::fs::metadata(path)
            .map(|meta| meta.len())
            .unwrap_or(bytes.len() as u64);
        return Existing::PastTheBound(size);
    }
    match std::str::from_utf8(&bytes) {
        Ok(text) => Existing::Text(text.to_owned()),
        Err(_) => Existing::Fresh,
    }
}

/// One parsed Nini document: the lines before the first section, then the
/// sections in file order.
#[derive(Default)]
struct NiniDocument {
    head: Vec<NiniLine>,
    sections: Vec<(String, Vec<NiniLine>)>,
}

enum NiniLine {
    Comment(String),
    Key(String, String),
}

impl NiniDocument {
    /// The line-at-a-time parse. A line that is neither a section header, a
    /// comment, nor a `key = value` pair is dropped; Nini's tolerance for them
    /// is not recorded, and the writer re-emits what it parsed (docs/found/Q689.md).
    fn parse(text: &str) -> Self {
        let mut document = Self::default();
        let mut section: Option<usize> = None;
        let mut lines: Vec<&str> = text.split('\n').collect();
        // The final element of a file that ends in a newline is the split's
        // artifact, not a blank line; a real trailing blank line survives the
        // pop as the `\r` before it.
        if lines.last() == Some(&"") {
            lines.pop();
        }
        for raw in lines {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            let trimmed = raw.trim();
            if trimmed.len() >= 2 && trimmed.starts_with('[') && trimmed.ends_with(']') {
                let name = trimmed[1..trimmed.len() - 1].trim().to_owned();
                document.sections.push((name, Vec::new()));
                section = Some(document.sections.len() - 1);
            } else if trimmed.starts_with(';') || trimmed.starts_with('#') {
                match section {
                    Some(index) => document.sections[index]
                        .1
                        .push(NiniLine::Comment(raw.to_owned())),
                    None => document.head.push(NiniLine::Comment(raw.to_owned())),
                }
            } else if trimmed.is_empty() {
                // Nini keeps a blank line where it stands and the save puts it
                // back (the probe round recorded one inside a section); the
                // empty comment line renders exactly that.
                match section {
                    Some(index) => document.sections[index]
                        .1
                        .push(NiniLine::Comment(raw.to_owned())),
                    None => document.head.push(NiniLine::Comment(raw.to_owned())),
                }
            } else if let Some(at) = trimmed.find('=') {
                let key = trimmed[..at].trim().to_owned();
                if key.is_empty() {
                    continue;
                }
                let value = trimmed[at + 1..].trim().to_owned();
                match section {
                    Some(index) => document.sections[index].1.push(NiniLine::Key(key, value)),
                    None => document.head.push(NiniLine::Key(key, value)),
                }
            }
        }
        document
    }

    /// `Configs.Remove` then `AddConfig` (813–818). The probe round answers
    /// both halves: `AddConfig` over an existing name throws, and a removed
    /// name added again comes back **at the position the original held**, with
    /// the fresh entries replacing the old ones — the recording's
    /// replace-and-keep case is the byte witness. A name the document does not
    /// hold joins the end.
    fn set_section(&mut self, name: &str, entries: Vec<(String, String)>) {
        let lines: Vec<NiniLine> = entries
            .into_iter()
            .map(|(key, value)| NiniLine::Key(key, value))
            .collect();
        if let Some((_, existing)) = self
            .sections
            .iter_mut()
            .find(|(existing_name, _)| existing_name == name)
        {
            existing.clear();
            existing.extend(lines);
        } else {
            self.sections.push((name.to_owned(), lines));
        }
    }

    /// Nini's save form: CRLF endings, no blank lines between sections.
    fn render(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for line in &self.head {
            push_nini_line(&mut out, line);
        }
        for (name, lines) in &self.sections {
            out.extend_from_slice(format!("[{name}]\r\n").as_bytes());
            for line in lines {
                push_nini_line(&mut out, line);
            }
        }
        out
    }
}

fn push_nini_line(out: &mut Vec<u8>, line: &NiniLine) {
    match line {
        NiniLine::Comment(text) => {
            out.extend_from_slice(text.as_bytes());
            out.extend_from_slice(b"\r\n");
        }
        NiniLine::Key(key, value) => {
            out.extend_from_slice(format!("{key} = {value}\r\n").as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The template formatter: the shipped template and the recording's
    /// reversed one, the escapes, and the two refusal texts.
    #[test]
    fn the_template_formats_the_five_arguments_and_refuses_what_it_cannot() {
        let args: Vec<String> = (0..5).map(|index| format!("arg{index}")).collect();
        assert_eq!(
            format_template("{0}x{1}-{2}.ini", &args).unwrap_or_else(|e| panic!("{e}")),
            "arg0xarg1-arg2.ini"
        );
        assert_eq!(
            format_template("{4}-{3}-{2}-{1}-{0}", &args).unwrap_or_else(|e| panic!("{e}")),
            "arg4-arg3-arg2-arg1-arg0"
        );
        assert_eq!(
            format_template("{{0}}", &args).unwrap_or_else(|e| panic!("{e}")),
            "{0}"
        );
        assert_eq!(format_template("{9}", &args), Err(FORMAT_INDEX.to_owned()));
        assert!(format_template("{0:D}", &args).is_err());
        assert!(format_template("{", &args).is_err());
        assert!(format_template("a}b", &args).is_err());
    }

    /// The root this host resolves a rooted path against, read with the host's
    /// own path API: the working directory's drive prefix on Windows, `/`
    /// elsewhere. `Path.GetFullPath` combines a path that has a root but no
    /// drive against the current drive, so a rooted expectation has to follow
    /// the host rather than spell one host's root as a literal. Spelled as text
    /// the way `get_full_path` spells its own root, because pushing the
    /// separator onto a bare drive prefix does not sit well on Windows, and
    /// taken from the same `current_dir` the function joins against, so the two
    /// agree on the prefix whatever the runner's drive is.
    fn host_root() -> PathBuf {
        let cwd = std::env::current_dir().unwrap_or_else(|e| panic!("{e}"));
        let mut text = match cwd.components().next() {
            Some(Component::Prefix(prefix)) => prefix.as_os_str().to_os_string(),
            _ => std::ffi::OsString::new(),
        };
        text.push(std::path::MAIN_SEPARATOR_STR);
        PathBuf::from(text)
    }

    /// `Path.GetFullPath`: lexical normalization, the root clamp and the
    /// working-directory join the probes recorded. Every rooted expectation is
    /// `host_root` plus the normalized remainder and the relative one is the
    /// working directory itself, so the test reads the same on all three CI
    /// hosts; on Windows the first case answers `D:\a\c.ini`, the answer the
    /// job gave while the expectation was a Unix literal.
    #[test]
    fn the_full_path_resolves_lexically_and_clamps_at_the_root() {
        let root = host_root();
        assert!(root.is_absolute(), "the host root has to be a root");
        assert_eq!(
            get_full_path(Path::new("/a/b/../c.ini")),
            root.join("a").join("c.ini")
        );
        assert_eq!(get_full_path(Path::new("/a//b")), root.join("a").join("b"));
        assert_eq!(get_full_path(Path::new("/a/./b")), root.join("a").join("b"));
        assert_eq!(get_full_path(Path::new("/..")), root);
        assert_eq!(get_full_path(Path::new("/base")), root.join("base"));
        let cwd = std::env::current_dir().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(get_full_path(Path::new("a/b/../..")), cwd);
    }

    /// The drive prefix survives the lexical walk and the clamp: `D:\a\b`
    /// resolves on `D:`, not on the bare root the first port rebuilt. These
    /// paths only exist on Windows, where `Component::Prefix` does; on the
    /// other two targets this test compiles to nothing.
    #[cfg(windows)]
    #[test]
    fn the_full_path_keeps_the_drive_prefix_and_clamps_at_it() {
        assert_eq!(
            get_full_path(Path::new("D:\\a\\b\\..\\c.ini")),
            Path::new("D:\\a\\c.ini")
        );
        assert_eq!(get_full_path(Path::new("D:\\base")), Path::new("D:\\base"));
        assert_eq!(get_full_path(Path::new("D:\\..")), Path::new("D:\\"));
    }

    /// The `region_file` branch: inside passes, an escape fails, the sibling
    /// prefix quirk passes (the recording's case), a rooted path outside fails,
    /// and the rooted path with no directory is the null reference.
    #[test]
    fn the_region_file_stays_inside_by_string_prefix() {
        let directory = Path::new("/bin/Regions");
        assert_eq!(
            resolve_region_file(directory, "extra.ini").unwrap_or_else(|e| panic!("{e}")),
            Path::new("/bin/Regions/extra.ini")
        );
        assert_eq!(
            resolve_region_file(directory, "sub/deep.ini").unwrap_or_else(|e| panic!("{e}")),
            Path::new("/bin/Regions/sub/deep.ini")
        );
        assert_eq!(
            resolve_region_file(directory, "/bin/Regions/absolute.ini")
                .unwrap_or_else(|e| panic!("{e}")),
            Path::new("/bin/Regions/absolute.ini")
        );
        // The sibling quirk: the string prefix of `/bin/Regions` matches
        // `/bin/Regions-evill`.
        assert_eq!(
            resolve_region_file(directory, "../Regions-evill/inside.ini")
                .unwrap_or_else(|e| panic!("{e}")),
            Path::new("/bin/Regions/../Regions-evill/inside.ini")
        );
        let refused = resolve_region_file(directory, "../escape.ini")
            .err()
            .unwrap_or_else(|| panic!("an escape must be refused"));
        assert_eq!(refused, "Invalid location for region file.");
        let rooted = resolve_region_file(directory, "/outside.ini")
            .err()
            .unwrap_or_else(|| panic!("a rooted path outside must be refused"));
        assert_eq!(rooted, "Invalid location for region file.");
        let null = resolve_region_file(directory, "/")
            .err()
            .unwrap_or_else(|| panic!("the rooted path with no directory must fault"));
        assert_eq!(null, NULL_REFERENCE);
    }

    /// `Convert.ToUInt32`: every recorded case, including the banker's rounding
    /// and the cast faults.
    #[test]
    fn the_uint32_conversion_answers_what_the_probes_answered() {
        assert_eq!(
            convert_to_u32(&Value::Nil).unwrap_or_else(|e| panic!("{e}")),
            0
        );
        assert_eq!(convert_to_u32(&Value::Integer(-1)), Err(overflow("UInt32")));
        assert_eq!(
            convert_to_u32(&Value::Integer(4294967295)).unwrap_or_else(|e| panic!("{e}")),
            u32::MAX
        );
        assert_eq!(
            convert_to_u32(&Value::Boolean(true)).unwrap_or_else(|e| panic!("{e}")),
            1
        );
        assert_eq!(
            convert_to_u32(&Value::Double(4.5)).unwrap_or_else(|e| panic!("{e}")),
            4
        );
        assert_eq!(
            convert_to_u32(&Value::Double(5.5)).unwrap_or_else(|e| panic!("{e}")),
            6
        );
        assert_eq!(
            convert_to_u32(&Value::Double(-0.5)).unwrap_or_else(|e| panic!("{e}")),
            0
        );
        assert_eq!(
            convert_to_u32(&Value::Double(f64::NAN)),
            Err(overflow("UInt32"))
        );
        assert_eq!(
            convert_to_u32(&Value::Double(-1.5)),
            Err(overflow("UInt32"))
        );
        assert_eq!(
            convert_to_u32(&Value::Double(4294967296.0)),
            Err(overflow("UInt32"))
        );
        assert_eq!(
            convert_to_u32(&Value::String("  -7  ".to_owned())),
            Err(overflow("UInt32"))
        );
        assert_eq!(
            convert_to_u32(&Value::String("+5".to_owned())).unwrap_or_else(|e| panic!("{e}")),
            5
        );
        assert_eq!(
            convert_to_u32(&Value::String("5.0".to_owned())),
            Err("The input string '5.0' was not in a correct format.".to_owned())
        );
        assert_eq!(
            convert_to_u32(&Value::String("0x5".to_owned())),
            Err("The input string '0x5' was not in a correct format.".to_owned())
        );
        assert_eq!(
            convert_to_u32(&Value::String("abc".to_owned())),
            Err("The input string 'abc' was not in a correct format.".to_owned())
        );
        assert_eq!(
            convert_to_u32(&Value::String(String::new())),
            Err("The input string '' was not in a correct format.".to_owned())
        );
        // The wrapper rule the probe rounds measured: the six ASCII
        // whitespaces trim and the Unicode ones refuse, with their own text
        // inside the message.
        assert_eq!(
            convert_to_u32(&Value::String("\t5\n\r\x0C\x0B ".to_owned()))
                .unwrap_or_else(|e| panic!("{e}")),
            5
        );
        assert_eq!(
            convert_to_u32(&Value::String("\u{a0}5\u{a0}".to_owned())),
            Err("The input string '\u{a0}5\u{a0}' was not in a correct format.".to_owned())
        );
        assert_eq!(
            convert_to_u32(&Value::String("\u{3000}5".to_owned())),
            Err("The input string '\u{3000}5' was not in a correct format.".to_owned())
        );
        assert_eq!(
            convert_to_u32(&Value::String("\u{2028}5".to_owned())),
            Err("The input string '\u{2028}5' was not in a correct format.".to_owned())
        );
        assert_eq!(
            convert_to_u32(&Value::DateTime("now".to_owned())),
            Err("Invalid cast from 'DateTime' to 'UInt32'.".to_owned())
        );
        assert_eq!(
            convert_to_u32(&Value::Base64(vec![1])),
            Err(
                "Unable to cast object of type 'System.Byte[]' to type 'System.IConvertible'."
                    .to_owned()
            )
        );
        assert_eq!(
            convert_to_u32(&Value::Endpoint),
            Err("Unable to cast object of type 'System.Net.IPEndPoint' to type 'System.IConvertible'.".to_owned())
        );
    }

    /// `Convert.ToInt32` and `Convert.ToBoolean`, the recorded cases.
    #[test]
    fn the_int32_and_boolean_conversions_answer_what_the_probes_answered() {
        assert_eq!(
            convert_to_i32(&Value::Nil).unwrap_or_else(|e| panic!("{e}")),
            0
        );
        assert_eq!(
            convert_to_i32(&Value::String("  -7  ".to_owned())).unwrap_or_else(|e| panic!("{e}")),
            -7
        );
        assert_eq!(
            convert_to_i32(&Value::String("+2147483648".to_owned())),
            Err(overflow("Int32"))
        );
        assert_eq!(
            convert_to_i32(&Value::Double(-1.5)).unwrap_or_else(|e| panic!("{e}")),
            -2
        );
        assert_eq!(
            convert_to_i32(&Value::Double(2147483647.5)),
            Err(overflow("Int32"))
        );
        assert_eq!(
            convert_to_i32(&Value::DateTime("now".to_owned())),
            Err("Invalid cast from 'DateTime' to 'Int32'.".to_owned())
        );
        assert_eq!(convert_to_i32(&Value::Array(vec![])), Err("Unable to cast object of type 'System.Collections.ArrayList' to type 'System.IConvertible'.".to_owned()));
        // The integer wrapper rule at Int32 width too: the ASCII whitespaces
        // trim, the Unicode ones refuse.
        assert_eq!(
            convert_to_i32(&Value::String("\t 7 \n".to_owned())).unwrap_or_else(|e| panic!("{e}")),
            7
        );
        assert_eq!(
            convert_to_i32(&Value::String("\u{a0}7".to_owned())),
            Err("The input string '\u{a0}7' was not in a correct format.".to_owned())
        );

        assert!(!convert_to_bool(&Value::Nil).unwrap_or_else(|e| panic!("{e}")));
        assert!(convert_to_bool(&Value::Integer(2)).unwrap_or_else(|e| panic!("{e}")));
        assert!(!convert_to_bool(&Value::Double(0.0)).unwrap_or_else(|e| panic!("{e}")));
        assert!(convert_to_bool(&Value::Double(f64::NAN)).unwrap_or_else(|e| panic!("{e}")));
        assert!(
            convert_to_bool(&Value::String("TRUE".to_owned())).unwrap_or_else(|e| panic!("{e}"))
        );
        // The boolean converter's opposite trim rule, which the probe rounds
        // measured beside the integer one's: the Unicode whitespaces trim.
        assert!(
            convert_to_bool(&Value::String("\u{a0}true\u{3000}".to_owned()))
                .unwrap_or_else(|e| panic!("{e}"))
        );
        assert_eq!(
            convert_to_bool(&Value::String("yes".to_owned())),
            Err("String 'yes' was not recognized as a valid Boolean.".to_owned())
        );
        assert_eq!(
            convert_to_bool(&Value::DateTime("now".to_owned())),
            Err("Invalid cast from 'DateTime' to 'Boolean'.".to_owned())
        );
        assert_eq!(
            convert_to_bool(&Value::Struct(vec![])),
            Err("Unable to cast object of type 'System.Collections.Hashtable' to type 'System.IConvertible'.".to_owned())
        );
    }

    /// Nini's `GetInt` and `GetBoolean`, the `ini.json` probe texts.
    #[test]
    fn the_nini_reads_answer_what_the_probes_answered() {
        assert_eq!(nini_get_int("0").unwrap_or_else(|e| panic!("{e}")), 0);
        assert_eq!(
            nini_get_int(" 9000 ").unwrap_or_else(|e| panic!("{e}")),
            9000
        );
        assert_eq!(
            nini_get_int("65536").unwrap_or_else(|e| panic!("{e}")),
            65536
        );
        assert_eq!(nini_get_int("-1").unwrap_or_else(|e| panic!("{e}")), -1);
        assert_eq!(
            nini_get_int("abc"),
            Err("The input string 'abc' was not in a correct format.".to_owned())
        );
        assert_eq!(
            nini_get_int(""),
            Err("The input string '' was not in a correct format.".to_owned())
        );
        assert_eq!(
            nini_get_int("9000.0"),
            Err("The input string '9000.0' was not in a correct format.".to_owned())
        );
        assert_eq!(nini_get_int("99999999999"), Err(overflow("Int32")));
        // The wrapper rule through Nini's read, which the probe rounds
        // measured: the six ASCII whitespaces trim and the Unicode ones
        // refuse with their own text inside the message.
        assert_eq!(
            nini_get_int("\t123\x0B").unwrap_or_else(|e| panic!("{e}")),
            123
        );
        assert_eq!(
            nini_get_int("\u{a0}123\u{a0}"),
            Err("The input string '\u{a0}123\u{a0}' was not in a correct format.".to_owned())
        );
        assert!(nini_get_bool("true").unwrap_or_else(|e| panic!("{e}")));
        assert!(!nini_get_bool("False").unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(
            nini_get_bool("1"),
            Err("Alias value not found: 1. Add it to the Alias property.".to_owned())
        );
        assert_eq!(
            nini_get_bool(" true "),
            Err("Alias value not found:  true . Add it to the Alias property.".to_owned())
        );
        // And the boolean read trims nothing at all, not even the spaces the
        // integer read above trims (the probe rounds measured the NBSP-wrapped
        // word refusing with it inside the message).
        assert_eq!(
            nini_get_bool("\u{a0}true\u{a0}"),
            Err(
                "Alias value not found: \u{a0}true\u{a0}. Add it to the Alias property.".to_owned()
            )
        );
    }

    /// The trailing-NUL half of the integer rule, which the first port
    /// dropped: the strip is the leading six whitespaces, then the trailing
    /// NULs, then the trailing whitespaces again, with no loop — Q33d round
    /// 8's probe over the stored-cell reads, and this round's over the
    /// request and config paths: the pin's deserializer decodes `&#0;` into
    /// the member text, `Convert.ToUInt32("21\0")` answers 21,
    /// `Convert.ToInt32("-5\0")` answers -5, and Nini's `GetInt` takes the
    /// same spellings in memory while refusing `"5\0 "` and a leading NUL
    /// with the runtime's own text inside.
    #[test]
    fn the_integer_parses_take_the_trailing_nul_the_probes_recorded() {
        // The accepts, through both readers the rule serves.
        assert_eq!(
            convert_to_u32(&Value::String("21\u{0}".to_owned())).unwrap_or_else(|e| panic!("{e}")),
            21
        );
        assert_eq!(
            convert_to_u32(&Value::String("5 \u{0}".to_owned())).unwrap_or_else(|e| panic!("{e}")),
            5
        );
        assert_eq!(
            convert_to_i32(&Value::String("-5\u{0}".to_owned())).unwrap_or_else(|e| panic!("{e}")),
            -5
        );
        assert_eq!(
            nini_get_int("21\u{0}").unwrap_or_else(|e| panic!("{e}")),
            21
        );
        assert_eq!(
            nini_get_int("0\u{0}\u{0}\u{0}").unwrap_or_else(|e| panic!("{e}")),
            0
        );
        assert_eq!(nini_get_int("5 \u{0}").unwrap_or_else(|e| panic!("{e}")), 5);
        assert_eq!(
            nini_get_int("-5\u{0}").unwrap_or_else(|e| panic!("{e}")),
            -5
        );
        // The refusals keep the probe's order: a NUL after trailing
        // whitespace or a tab is not stripped, a leading NUL is not
        // stripped, and the Unicode wrappers still refuse.
        assert_eq!(
            convert_to_u32(&Value::String("5\u{0} ".to_owned())),
            Err("The input string '5\u{0} ' was not in a correct format.".to_owned())
        );
        assert_eq!(
            nini_get_int("5\u{0}\t"),
            Err("The input string '5\u{0}\t' was not in a correct format.".to_owned())
        );
        assert_eq!(
            nini_get_int("\u{0}21"),
            Err("The input string '\u{0}21' was not in a correct format.".to_owned())
        );
        assert_eq!(
            nini_get_int("\u{a0}5\u{a0}"),
            Err("The input string '\u{a0}5\u{a0}' was not in a correct format.".to_owned())
        );
        // The six-whitespace and sign faces keep their recorded answers
        // through the new strip order.
        assert_eq!(nini_get_int(" 5 ").unwrap_or_else(|e| panic!("{e}")), 5);
        assert_eq!(nini_get_int("-1").unwrap_or_else(|e| panic!("{e}")), -1);
    }

    /// The remote-admin oracle's `ini.json`: the fixture whose probes record
    /// the pin's own answers to texts — Nini's, the deserializer's and, in
    /// `ip_probes` and `uuid_probes`, `IPAddress.Parse`'s and the `UUID`
    /// string constructor's.
    fn ini_probes(name: &str) -> Vec<serde_json::Value> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/remote-admin/ini.json"
        );
        let text = std::fs::read_to_string(path).expect("the fixture");
        let fixture: serde_json::Value = serde_json::from_str(&text).expect("the fixture parses");
        fixture[name]
            .as_array()
            .unwrap_or_else(|| panic!("{name} is an array"))
            .clone()
    }

    /// One probe's recorded answer: the pin accepted the text and the value
    /// is its `ToString`, or the text refused with the exception's message —
    /// the message the create method's catch writes into the reply.
    fn probe_answer(probe: &serde_json::Value) -> Result<String, String> {
        if probe["ok"].as_bool().expect("ok") {
            Ok(probe["value"].as_str().expect("value").to_owned())
        } else {
            Err(probe["message"].as_str().expect("message").to_owned())
        }
    }

    /// The `UUID` string constructor (727): every text the port's parse must
    /// answer is driven through it and compared with the answer
    /// `ini.json`'s `uuid_probes` record from the pinned constructor — the
    /// space-only trim, the two branches and their different hex alphabets,
    /// the low-byte rule, the exact dash positions and the refusals around
    /// them. The literals a probe round once carried are gone from this file;
    /// the capture is the witness, and a parse that diverges from the
    /// constructor fails a recorded text.
    #[test]
    fn the_uuid_parse_answers_what_the_probes_answered() {
        let probes = ini_probes("uuid_probes");
        assert!(!probes.is_empty(), "the fixture carries no uuid probes");
        for probe in &probes {
            let text = probe["text"].as_str().expect("text");
            let outcome = parse_pin_uuid(text).map(|id| id.to_string());
            assert_eq!(outcome, probe_answer(probe), "{text:?}");
        }
    }

    /// `IPAddress.Parse` (765): the legacy IPv4 rules and the IPv6 forms,
    /// every text compared with the answer `ini.json`'s `ip_probes` record
    /// from the pin's own parse — the hex, octal and decimal part bases, the
    /// final part's width, the `+` and trailing-space refusals, the scope
    /// suffix and the IPv4-mapped spellings. The capture is the witness here
    /// too.
    #[test]
    fn the_ip_parse_answers_what_the_probes_answered() {
        let probes = ini_probes("ip_probes");
        assert!(!probes.is_empty(), "the fixture carries no ip probes");
        for probe in &probes {
            let text = probe["text"].as_str().expect("text");
            let outcome = parse_pin_ip(text).map(|address| address.to_string());
            assert_eq!(outcome, probe_answer(probe), "{text:?}");
        }
    }

    /// The plugin's `GetBoolean` (2507–2528): the words, the default, the nil
    /// fault and the cast fault.
    #[test]
    fn the_plugin_boolean_read_answers_what_the_pin_answers() {
        let members = |entries: Vec<(&str, Value)>| -> Vec<(String, Value)> {
            entries
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect()
        };
        assert!(
            plugin_get_bool(&members(vec![]), "public", true).unwrap_or_else(|e| panic!("{e}"))
        );
        assert!(
            plugin_get_bool(
                &members(vec![("public", Value::String("t".into()))]),
                "public",
                false
            )
            .unwrap_or_else(|e| panic!("{e}"))
        );
        assert!(
            !plugin_get_bool(
                &members(vec![("public", Value::String("0".into()))]),
                "public",
                true
            )
            .unwrap_or_else(|e| panic!("{e}"))
        );
        assert!(
            plugin_get_bool(
                &members(vec![("public", Value::String("TRUE".into()))]),
                "public",
                false
            )
            .unwrap_or_else(|e| panic!("{e}"))
        );
        assert!(
            plugin_get_bool(
                &members(vec![("public", Value::String("yes".into()))]),
                "public",
                true
            )
            .unwrap_or_else(|e| panic!("{e}"))
        );
        assert_eq!(
            plugin_get_bool(&members(vec![("public", Value::Nil)]), "public", true),
            Err(NULL_REFERENCE.to_owned())
        );
        assert_eq!(
            plugin_get_bool(
                &members(vec![("public", Value::Integer(1))]),
                "public",
                true
            ),
            Err("Unable to cast object of type 'System.Int32' to type 'System.String'.".to_owned())
        );
    }

    /// The parameter checks: the refusals, the `accepted` pushes, and the cast
    /// fault that pushes nothing.
    #[test]
    fn the_parameter_checks_answer_what_the_recording_answers() {
        let members = vec![
            (
                "region_name".to_owned(),
                Value::String("NewRegion".to_owned()),
            ),
            ("region_x".to_owned(), Value::Integer(1000)),
        ];
        let mut data = Vec::new();
        let checked = check_strings(
            &members,
            &mut data,
            &[
                "region_name",
                "listen_ip",
                "external_address",
                "estate_name",
            ],
        );
        assert!(checked.is_err());
        assert_eq!(
            checked.err().unwrap_or_default(),
            "missing string parameter listen_ip"
        );
        assert_eq!(data, vec![("accepted".to_owned(), Value::Boolean(false))]);

        let mut data = Vec::new();
        let with_names = vec![
            (
                "region_name".to_owned(),
                Value::String("NewRegion".to_owned()),
            ),
            (
                "listen_ip".to_owned(),
                Value::String("127.0.0.5".to_owned()),
            ),
            (
                "external_address".to_owned(),
                Value::String("new.example.test".to_owned()),
            ),
            ("estate_name".to_owned(), Value::Nil),
        ];
        let checked = check_strings(
            &with_names,
            &mut data,
            &[
                "region_name",
                "listen_ip",
                "external_address",
                "estate_name",
            ],
        );
        assert_eq!(
            checked.err().unwrap_or_default(),
            "parameter estate_name is empty"
        );
        assert_eq!(data.len(), 1);

        let mut data = Vec::new();
        let with_integer = vec![
            (
                "region_name".to_owned(),
                Value::String("NewRegion".to_owned()),
            ),
            ("listen_ip".to_owned(), Value::Integer(5)),
            (
                "external_address".to_owned(),
                Value::String("new.example.test".to_owned()),
            ),
            (
                "estate_name".to_owned(),
                Value::String("TestEstate".to_owned()),
            ),
        ];
        let checked = check_strings(
            &with_integer,
            &mut data,
            &[
                "region_name",
                "listen_ip",
                "external_address",
                "estate_name",
            ],
        );
        assert_eq!(
            checked.err().unwrap_or_default(),
            "Unable to cast object of type 'System.Int32' to type 'System.String'."
        );
        assert!(data.is_empty());

        let mut data = Vec::new();
        assert!(
            check_integers(
                &members,
                &mut data,
                &["region_x", "region_y", "listen_port"]
            )
            .is_err()
        );
        assert_eq!(data, vec![("accepted".to_owned(), Value::Boolean(false))]);
        let all = vec![
            ("region_x".to_owned(), Value::Integer(1)),
            ("region_y".to_owned(), Value::Integer(1)),
            ("listen_port".to_owned(), Value::Integer(1)),
        ];
        let mut data = Vec::new();
        assert!(check_integers(&all, &mut data, &["region_x", "region_y", "listen_port"]).is_ok());
        assert!(data.is_empty());
    }

    /// The nine-key section, in `WriteNiniConfig`'s order.
    #[test]
    fn the_region_section_holds_the_nine_keys_in_order() {
        let entries = region_entries(
            Uuid::parse_str("11111111-2222-4333-8444-555555555555")
                .unwrap_or_else(|e| panic!("{e}")),
            1000,
            1000,
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 5)),
            9002,
            "new.example.test",
        );
        let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "RegionUUID",
                "Location",
                "DisallowResidents",
                "DisallowForeigners",
                "InternalAddress",
                "InternalPort",
                "ExternalHostName",
                "ClampPrimSize",
                "MaxPrims",
            ]
        );
        assert_eq!(entries[1].1, "1000,1000");
        assert_eq!(entries[5].1, "9002");
    }

    /// The writer, against the recording's own bytes: a fresh file, the merge
    /// that keeps the other sections, and the replace that keeps its position.
    #[test]
    fn the_region_file_renders_the_nini_form_the_recording_settled() {
        let directory = std::env::temp_dir().join(format!("q689-nini-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap_or_else(|e| panic!("{e}"));
        let path = directory.join("region.ini");
        let id = Uuid::parse_str("11111111-2222-4333-8444-555555555555")
            .unwrap_or_else(|e| panic!("{e}"));
        let entries = || {
            region_entries(
                id,
                1000,
                1000,
                IpAddr::V4(Ipv4Addr::new(127, 0, 0, 5)),
                9002,
                "new.example.test",
            )
        };
        let head = |section: &str| format!("[{section}]\r\n");

        save_region_to_file(&path, "NewRegion", entries()).unwrap_or_else(|e| panic!("{e}"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            text,
            format!(
                "{}RegionUUID = 11111111-2222-4333-8444-555555555555\r\nLocation = 1000,1000\r\nDisallowResidents = False\r\nDisallowForeigners = False\r\nInternalAddress = 127.0.0.5\r\nInternalPort = 9002\r\nExternalHostName = new.example.test\r\nClampPrimSize = False\r\nMaxPrims = 15000\r\n",
                head("NewRegion")
            )
        );

        // The merge: an existing file keeps its sections and comments, and the
        // new section joins the end.
        std::fs::write(
            &path,
            "[OldRegion]\r\nRegionUUID = 99999999-8888-4777-a666-555555555555\r\nLocation = 7,7\r\n; a comment\r\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        save_region_to_file(&path, "NewRegion", entries()).unwrap_or_else(|e| panic!("{e}"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
        assert!(text.starts_with("[OldRegion]\r\nRegionUUID = 99999999-8888-4777-a666-555555555555\r\nLocation = 7,7\r\n; a comment\r\n[NewRegion]\r\nRegionUUID = 11111111-2222-4333-8444-555555555555\r\n"), "{text}");
        assert!(text.ends_with("MaxPrims = 15000\r\n"), "{text}");

        // The replace: the section the file already holds keeps its position,
        // its old keys gone, and the other sections keep theirs.
        std::fs::write(
            &path,
            "[NewRegion]\r\nOldKey = 1\r\n[OldRegion]\r\nX = 2\r\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        save_region_to_file(&path, "NewRegion", entries()).unwrap_or_else(|e| panic!("{e}"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            text.starts_with(
                "[NewRegion]\r\nRegionUUID = 11111111-2222-4333-8444-555555555555\r\n"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("MaxPrims = 15000\r\n[OldRegion]\r\nX = 2\r\n"),
            "{text}"
        );
        assert!(!text.contains("OldKey"), "{text}");

        std::fs::remove_dir_all(&directory).unwrap_or_else(|e| panic!("{e}"));
    }

    /// The `.ini` test and the fresh-source catch: a non-`.ini` path is the
    /// recorded refusal, and an unreadable existing file does not stop the write.
    #[test]
    fn the_writer_refuses_what_is_not_ini_and_loads_what_it_can() {
        let directory = std::env::temp_dir().join(format!("q689-nini-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap_or_else(|e| panic!("{e}"));
        let id = Uuid::parse_str("11111111-2222-4333-8444-555555555555")
            .unwrap_or_else(|e| panic!("{e}"));
        let entries = || {
            region_entries(
                id,
                1000,
                1000,
                IpAddr::V4(Ipv4Addr::new(127, 0, 0, 5)),
                9002,
                "new.example.test",
            )
        };
        let wrong = directory.join("region.txt");
        assert_eq!(
            save_region_to_file(&wrong, "NewRegion", entries()),
            Err("Invalid file type for region persistence.".to_owned())
        );
        assert!(!wrong.exists());
        // The uppercase extension passes the `ToLower().EndsWith` test.
        let upper = directory.join("REGION.INI");
        save_region_to_file(&upper, "NewRegion", entries()).unwrap_or_else(|e| panic!("{e}"));
        assert!(upper.exists());
        // A file that will not decode is the load failure the pin's catch at
        // 894–896 answers with a fresh source: the write goes ahead and the
        // file carries only the new section.
        std::fs::write(&upper, [0xffu8, 0xfe, 0xfd]).unwrap_or_else(|e| panic!("{e}"));
        save_region_to_file(&upper, "NewRegion", entries()).unwrap_or_else(|e| panic!("{e}"));
        let text = std::fs::read_to_string(&upper).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            text.starts_with("[NewRegion]\r\n")
                && text.contains("RegionUUID = 11111111-2222-4333-8444-555555555555")
                && text.ends_with("MaxPrims = 15000\r\n"),
            "{text}"
        );
        std::fs::remove_dir_all(&directory).unwrap_or_else(|e| panic!("{e}"));
    }

    /// How many times a limit id has refused in this process, read from
    /// `ferroan_diag::metrics()` — the same shape as the groups helper
    /// (`crates/ferroan-region/src/groups.rs`). This is the only test in the
    /// module that moves `region.region-file-bytes`, so its counter delta
    /// cannot race another test's refusal.
    fn limit_hits(id: &str) -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find(|line| {
                line.contains(&format!("limit=\"{id}\"")) && line.contains("action=\"refuse\"")
            })
            .and_then(|line| line.rsplit_once(' '))
            .and_then(|(_, count)| count.parse().ok())
            .unwrap_or(0)
    }

    /// The merge bound, at both of its edges: a file one byte past the cap
    /// refuses under the id and stays untouched, the refusal carries the
    /// file's true size however far past the cap it is, the bound is on bytes
    /// and not on decoding so a file past the cap refuses whatever its bytes
    /// spell, the cap itself is inside it, and a file past the bound never
    /// reaches the write.
    #[test]
    fn the_merge_refuses_one_byte_past_its_bound_and_keeps_the_file() {
        let directory = std::env::temp_dir().join(format!("q689-bound-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap_or_else(|e| panic!("{e}"));
        let path = directory.join("region.ini");
        let id = Uuid::parse_str("11111111-2222-4333-8444-555555555555")
            .unwrap_or_else(|e| panic!("{e}"));
        let entries = || {
            region_entries(
                id,
                1000,
                1000,
                IpAddr::V4(Ipv4Addr::new(127, 0, 0, 5)),
                9002,
                "new.example.test",
            )
        };

        let before = limit_hits(REGION_FILE_BYTES);
        let wide = "x".repeat(MAX_REGION_FILE_BYTES + 1);
        std::fs::write(&path, &wide).unwrap_or_else(|e| panic!("{e}"));
        let refusal = save_region_to_file(&path, "NewRegion", entries())
            .expect_err("the file one byte past the bound must refuse");
        assert!(
            refusal.contains(&MAX_REGION_FILE_BYTES.to_string()),
            "{refusal}"
        );
        assert_eq!(limit_hits(REGION_FILE_BYTES), before + 1);
        // The refusal leaves the file exactly as the caller's predecessor
        // wrote it: no merge, no overwrite.
        assert_eq!(
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}")),
            wide
        );

        // The cap itself is inside the bound, and the byte past it is not.
        std::fs::write(&path, "x".repeat(MAX_REGION_FILE_BYTES)).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(read_existing(&path), Existing::Text(_)));
        std::fs::write(&path, "x".repeat(MAX_REGION_FILE_BYTES + 1))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(read_existing(&path), Existing::PastTheBound(_)));

        // The refusal carries the file's true size, not the capped read the
        // first refusal saw: four KiB past cap plus one.
        let wider = "x".repeat(MAX_REGION_FILE_BYTES + 4096);
        std::fs::write(&path, &wider).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            matches!(read_existing(&path), Existing::PastTheBound(size)
                if size == (MAX_REGION_FILE_BYTES + 4096) as u64),
            "the payload is the file's true size"
        );
        let hits = limit_hits(REGION_FILE_BYTES);
        let refusal = save_region_to_file(&path, "NewRegion", entries())
            .expect_err("the file past the bound must refuse");
        assert!(
            refusal.contains(&(MAX_REGION_FILE_BYTES + 4096).to_string()),
            "{refusal}"
        );
        assert_eq!(limit_hits(REGION_FILE_BYTES), hits + 1);

        // The bound is on bytes, not on decoding: a file past the cap that
        // will not decode is refused too — the merge would re-emit the bytes
        // either way — and leaves the file untouched as the first refusal
        // does. Within the cap, bytes that will not decode stay the fresh
        // source the pin's catch answers, which the writer's invalid case
        // covers.
        let mut invalid = vec![b'x'; MAX_REGION_FILE_BYTES + 1];
        invalid[MAX_REGION_FILE_BYTES / 2] = 0xff;
        std::fs::write(&path, &invalid).unwrap_or_else(|e| panic!("{e}"));
        // A direct witness to the reorder: a decode-first read answers Fresh for
        // this file — the bytes will not decode — while checking the bound on
        // bytes first refuses it under the id. The save below refuses the same
        // file; this pins the load's own answer.
        assert!(
            matches!(read_existing(&path), Existing::PastTheBound(size)
                if size == (MAX_REGION_FILE_BYTES + 1) as u64),
            "an oversized file that will not decode still refuses under the bound"
        );
        let hits = limit_hits(REGION_FILE_BYTES);
        let refusal = save_region_to_file(&path, "NewRegion", entries())
            .expect_err("the invalid file past the bound must refuse");
        assert!(
            refusal.contains(&(MAX_REGION_FILE_BYTES + 1).to_string()),
            "{refusal}"
        );
        assert_eq!(limit_hits(REGION_FILE_BYTES), hits + 1);
        assert_eq!(
            std::fs::read(&path).unwrap_or_else(|e| panic!("{e}")),
            invalid
        );

        std::fs::remove_dir_all(&directory).unwrap_or_else(|e| panic!("{e}"));
    }

    /// The estate store absent: the wiring leaves the context without a pool
    /// when the configured store would not open (docs/found/Q689.md), and the
    /// flow answers the pin's null-reference text at its first store touch —
    /// a state a live pin never reaches, its store built at startup, so the
    /// text is the one `auth.json` records for the same fault.
    #[tokio::test]
    async fn the_create_without_an_estate_store_answers_the_null_reference() {
        let context = CreateContext::new(
            SceneRegistry::new(vec![]),
            None,
            String::new(),
            PathBuf::from("regions"),
            None,
            None,
            None,
            None,
        );
        let members = vec![
            (
                "region_name".to_owned(),
                Value::String("NewRegion".to_owned()),
            ),
            (
                "listen_ip".to_owned(),
                Value::String("127.0.0.5".to_owned()),
            ),
            (
                "external_address".to_owned(),
                Value::String("new.example.test".to_owned()),
            ),
            (
                "estate_name".to_owned(),
                Value::String("TestEstate".to_owned()),
            ),
            ("region_x".to_owned(), Value::Integer(1000)),
            ("region_y".to_owned(), Value::Integer(1000)),
            ("listen_port".to_owned(), Value::Integer(9002)),
        ];
        let mut data = Vec::new();
        let error = admin_create_region(&context, &members, &mut data)
            .await
            .expect_err("the null store must refuse");
        assert_eq!(error, NULL_REFERENCE);
    }
}
