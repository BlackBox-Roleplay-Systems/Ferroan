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
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY EXPRESS OR
// IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE
// GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER
// IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR
// OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF
// ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Configuration adapted for Ferroan from
//   Source/OpenSim.Server.GridServer/AppData/GridServer.ini.example
//   Source/OpenSim.Server.RegionServer/AppData/config-include/Grid.ini
//   Source/OpenSim.Server.RegionServer/AppData/config-include/GridCommon.ini.example
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
// The configuration files carry the repository's OpenSimulator BSD notice above.
// Process management and capture orchestration are new Ferroan code.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Grid mode: `cargo xtask live run <scenario>|all|neighbour|report grid`.
//!
//! Standalone stays `cargo xtask live run`. This starts Tranquillity's
//! GridServer and two neighbouring regions. Each region uses the shipped
//! `Grid.ini` and `GridCommon.ini`. Service URLs point at `ferroan-capture`
//! proxies. The region HTTP listener is on another loopback address from
//! the address it advertises, so the proxy can bind the advertised port.
//! UDP stays on `127.0.0.1`. Each region has its own working directory, so
//! the relative SQLite files in `SQLiteStandalone.ini` do not collide. The
//! bot logs in on Robust's own public address.
//!
//! `--rust assets` also starts `ferroan-robust` on `127.0.0.1` with the
//! seeded SQLite asset store. C# Robust keeps the other services and drops
//! its asset connector. Each region then gets its own `GridCommon.ini`,
//! copied from the example, whose `AssetServerURI` is that Rust service.
//! `--rust accounts` starts the same process with its own UserAccount
//! SQLite file. C# Robust drops `UserAccountServiceConnector` and points
//! `[LoginService] UserAccountService` at
//! `OpenSim.Services.Connectors.dll:UserAccountServicesConnector`, which
//! reads `[UserAccountService] UserAccountServerURI`. Each region's
//! `UserAccountServerURI` is that same Rust URI. The published example is
//! not edited.
//!
//! `--rust groups` gives that same process the seeded `groups.db` as its
//! `[Groups]` store, and the regions' remote groups connector posts to it;
//! C# Robust drops its groups connector and `[Groups]` section, and a run
//! whose region keeps the local connector refuses the request rather than
//! start a service nothing points at.
//!
//! `--rust profiles` gives that same process a copy of the UserProfiles
//! fixture as its `[UserProfilesService]` store, and each region's
//! `RegionServer.ini` carries `[UserProfiles] ProfileServiceURL` pointing at
//! it — the key `UserProfileModule.cs` 290 reads to enable the module (Q34f).
//! C# Robust serves no profiles connector of its own in this harness, so
//! nothing is dropped there; a Ferroan home region reads no such section and
//! simply ignores it.
//!
//! The ini text follows GridServer.ini.example, Grid.ini and
//! GridCommon.ini.example at Tranquillity `40432e0`. Nothing here edits
//! those files.

#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

use std::fs;
use std::io::Read;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::live;
use crate::live_args::Physics;
use crate::memory;

#[path = "animations_capture.rs"]
mod animations_capture;
#[path = "attach_capture.rs"]
mod attach_capture;
#[path = "avatars_capture.rs"]
mod avatars_capture;
#[path = "bakes_capture.rs"]
mod bakes_capture;
#[path = "child_capture.rs"]
mod child_capture;
#[path = "child_teleport_capture.rs"]
mod child_teleport_capture;
/// The two-server motion comparator over Q830's course (Q834): `cargo xtask
/// live compare-course` reads the two pose-samples recordings one course run
/// writes and judges position, collision plane and the moment of each contact
/// against Q153d's envelope table.
#[path = "course_compare.rs"]
pub(crate) mod course_compare;
#[path = "edit_linkset.rs"]
mod edit_linkset;
#[path = "edit_transform.rs"]
mod edit_transform;
/// The harness's second grid (Q37a1a): `--hg` runs bring an HG Robust, its
/// account and one region of its own up beside the first grid.
#[path = "grid_hg.rs"]
mod grid_hg;
/// The hypergrid pair's recording runs (Q37a1b, Q37a1c): `cargo xtask live
/// hg-pair` and `hg-cross` start the two HG grids from the `grid_hg.rs`
/// template, probe and link them, and each records its own baseline fixture.
#[path = "hg_pair.rs"]
pub(crate) mod hg_pair;
#[path = "grid_capture.rs"]
mod login_capture;
#[path = "grid_probe.rs"]
pub(crate) mod login_probe;
#[path = "material_override.rs"]
mod material_override;
#[path = "object_culling.rs"]
mod object_culling;
#[path = "object_properties.rs"]
mod object_properties;
#[cfg(target_os = "linux")]
#[path = "parcel_capture.rs"]
mod parcel_capture;
#[path = "parcel_hide_capture.rs"]
mod parcel_hide_capture;
#[path = "parcel_properties.rs"]
mod parcel_properties;
#[path = "parcel_timing.rs"]
mod parcel_timing;
#[path = "perm_deny_capture.rs"]
mod perm_deny_capture;
#[path = "prim_arrival.rs"]
mod prim_arrival;
#[path = "rez_prim.rs"]
mod rez_prim;
#[path = "rez_ray.rs"]
mod rez_ray;
#[path = "set_appearance_capture.rs"]
mod set_appearance_capture;
#[path = "temp_objects.rs"]
mod temp_objects;
#[cfg(target_os = "linux")]
use parcel_capture::Seed as ParcelSeed;

#[path = "prim_capture.rs"]
mod prim_capture;
#[cfg(target_os = "linux")]
#[path = "prim_compressed.rs"]
mod prim_compressed;
#[cfg(target_os = "linux")]
#[path = "prim_probes.rs"]
mod prim_probes;
#[cfg(target_os = "linux")]
#[path = "store_handoff.rs"]
mod store_handoff;

#[path = "grid_up.rs"]
mod persistent;

#[cfg(target_os = "linux")]
#[path = "memory_run.rs"]
mod memory_run;

/// `cargo xtask live memory [--bulk]`: memory of the C# and Ferroan region
/// processes on the same scenes with bots logged in, and the C# cost per
/// extra region (P0.10n11).
pub fn memory(bulk: bool) -> std::process::ExitCode {
    #[cfg(target_os = "linux")]
    {
        live::finish(memory_run::run(bulk))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = bulk;
        live::finish(Err("cargo xtask live runs on Linux".to_string()))
    }
}

/// The persistent grid. `rust_login` is Q815's `--rust login`: the seven
/// services it subsumes run on `ferroan-robust` and the grid is left up.
pub fn up(bind: Ipv4Addr, rust_login: bool) -> std::process::ExitCode {
    live::finish(persistent::up(bind, rust_login))
}

#[path = "ferrobot_capture.rs"]
pub(crate) mod ferrobot_capture;

const HOME_NAME: &str = "Ferroan Test";
const NEIGHBOUR_NAME: &str = "Ferroan Neighbour";
const NEIGHBOUR_UUID: &str = "c3e1a9b4-6d27-4f80-91ab-5e8c0d2f7a33";
const HOME_X: u32 = 1000;
const HOME_Y: u32 = 1000;
const NEIGHBOUR_X: u32 = 1001;
const NEIGHBOUR_Y: u32 = 1000;
const ADVERTISED: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 1);
const HOME_BIND: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);
const NEIGHBOUR_BIND: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 3);
const ROBUST_BIND: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 4);
const PROMPT: &str = "GridServer>";
/// The remote console user of the Ferroan live run's home region (Q482c).
/// Its password is the estate's, already on the run's redaction list.
const CONSOLE_USER: &str = "console";

pub fn run_with(spec: &crate::live_args::RunSpec) -> std::process::ExitCode {
    live::finish(run_inner(spec))
}

pub fn parcel_timing_fixtures(directory: &Path) -> std::process::ExitCode {
    live::finish(parcel_timing::extract(directory))
}

pub fn parcel_properties_fixtures(directory: &Path) -> std::process::ExitCode {
    live::finish(parcel_properties::extract(directory, false))
}

pub fn object_cross_fixtures(directory: &Path) -> std::process::ExitCode {
    live::finish(login_capture::object_cross::extract(directory))
}

pub fn seated_cross_fixtures(directory: &Path) -> std::process::ExitCode {
    live::finish(login_capture::seated_cross::extract(directory))
}

pub fn seeded_sit_fixtures(directory: &Path) -> std::process::ExitCode {
    live::finish(login_capture::seeded_sit::extract(directory))
}

pub fn script_teleport_fixtures(directory: &Path) -> std::process::ExitCode {
    live::finish(login_capture::script_teleport::extract(directory))
}

pub fn login_fixtures(directory: &Path) -> std::process::ExitCode {
    live::finish(login_capture::generate(directory))
}

pub fn parity_fixtures(directory: &Path) -> std::process::ExitCode {
    live::finish(login_probe::generate(directory))
}

pub fn root_arrival_fixtures(directory: &Path, second: Option<&Path>) -> std::process::ExitCode {
    live::finish(login_probe::generate_root_arrival(directory, second))
}

fn run_inner(spec: &crate::live_args::RunSpec) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        run_linux(spec, false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = spec;
        Err("cargo xtask live runs on Linux".to_string())
    }
}

/// One region process. `http_bind` is where it listens. Viewers and other
/// regions use `advertised` and `http_port` (the proxy).
struct RegionIni<'a> {
    prim_capture: bool,
    /// Write `SupportViewerObjectsCache = true` even when the store is a
    /// prim capture. The full-update captures leave this clear.
    viewer_cache: bool,
    name: &'a str,
    uuid: &'a str,
    /// `[Estates] DefaultEstateOwnerUUID`: the account this region's estate
    /// belongs to on the grid it serves. The first grid's regions name
    /// [`live::ESTATE_OWNER`]; the second grid's names its own (Q37a1a).
    estate_owner: &'a str,
    x: u32,
    y: u32,
    http_bind: Ipv4Addr,
    udp_bind: Ipv4Addr,
    advertised: Ipv4Addr,
    http_port: u16,
    regions_dir: &'a str,
    public_proxy: u16,
    private_proxy: u16,
    /// The physics selection this region's ini carries (Q153a).
    physics: Physics,
    /// True when this region is the Ferroan one, which reads the pass-through
    /// key and carries no `[Jolt]` section.
    ferroan: bool,
    /// Write `[Startup] PhysicsStepLog = true` (Q909, row P3.15j). The live
    /// harness's own switch for the per-step physics record, and the one key
    /// both servers read: Ferroan's diagnostic resolves it at
    /// `crates/ferroan-scene/src/frame/character.rs` `step_log_from` and the
    /// capture patch's `[PHYSICS STEP]` line reads it out of the same section, so
    /// one run turns the record on for both sides and the two logs pair. Only the
    /// physics course carries it, because only the course compares the two
    /// servers step by step, and no other run's ini keeps the byte it costs.
    step_log: bool,
    password: &'a str,
    /// `[Network] ConsoleUser`/`ConsolePass` for the Ferroan region's remote
    /// console (Q482c). The C# regions never carry it.
    console_pass: Option<&'a str>,
    capture: Option<&'a str>,
}

fn region_server_ini(region: &RegionIni<'_>) -> Result<String, String> {
    plain(region.regions_dir, "regions directory")?;
    plain(region.password, "password")?;
    if let Some(pass) = region.console_pass {
        plain(pass, "console password")?;
    }
    if let Some(capture) = region.capture {
        plain(capture, "capture path")?;
    }
    if region.http_port == 0 || region.public_proxy == 0 || region.private_proxy == 0 {
        return Err("grid mode needs a region port and two Robust proxy ports".to_string());
    }
    // Q153a: the selection's own `[Startup]` lines for this region's kind. A
    // C# region takes both keys the pin reads, `physics` to select the module
    // and `meshing` because `JoltScene.Initialise` throws without it; the
    // Ferroan region takes the `physics` pass-through Q153c reads and no
    // `meshing` key, Ferroan having no mesher choice to set (D109). Empty for
    // the shipped default, so no key appears where none appeared before.
    let physics_line = if region.ferroan {
        region.physics.ferroan_startup_lines()
    } else {
        region.physics.csharp_startup_lines()
    };
    // Q909's switch, on its own line beside the selection's. `[Startup]` is the
    // one section both servers already read by name - the pin's own
    // `UpdateTempCleaningEveryNSeconds` at `Scene.cs` 1159 is a `[Startup]` key,
    // and Ferroan's `[Startup] physics` is the other - so the key belongs here
    // rather than in a section of its own, and an absent key is the record's
    // default off. The C# side reads it through the capture patch, which asks
    // this section by name and takes nothing else from it.
    let step_log_line = if region.step_log {
        "\n    PhysicsStepLog = true"
    } else {
        ""
    };
    // Q482c: the Ferroan home region's remote console, which the bot's
    // `teleport home` trigger speaks. The C# regions never carry it.
    let console_line = match region.console_pass {
        Some(pass) => {
            format!("\n    ConsoleUser = \"{CONSOLE_USER}\"\n    ConsolePass = \"{pass}\"")
        }
        None => String::new(),
    };
    let mut ini = format!(
        r#"[Const]
    BaseHostname = "{advertised}"
    BaseURL = http://${{Const|BaseHostname}}
    PublicPort = "{public_proxy}"
    PrivURL = ${{Const|BaseURL}}
    PrivatePort = "{private_proxy}"

[Startup]
    regionload_regionsdir = "{dir}"{physics_line}{step_log_line}
    ConsoleHistoryFileEnabled = false

[Network]
    http_listener_port = {http_port}
    bind_ip_address = "{http_bind}"
    ControlPlaneTrustedHosts = "{advertised}"{console_line}

[Estates]
    DefaultEstateName = "Ferroan Test Estate"
    DefaultEstateOwnerName = "Test User"
    DefaultEstateOwnerEMail = "test@example.invalid"
    DefaultEstateOwnerUUID = "{owner}"
    DefaultEstateOwnerPassword = "{password}"

[Architecture]
    Include-Architecture = "config-include/Grid.ini"
"#,
        advertised = region.advertised,
        public_proxy = region.public_proxy,
        private_proxy = region.private_proxy,
        dir = region.regions_dir,
        http_port = region.http_port,
        http_bind = region.http_bind,
        owner = region.estate_owner,
        password = region.password,
        console_line = console_line,
        step_log_line = step_log_line,
    );
    // Q153b: the key Pin10's loader names for a build you made yourself, and
    // only for a C# region, where the overlaid library is not one the module
    // has a record of. The Ferroan region links its own Jolt through
    // `oxijolt-sys` and reads no native hash record, so a key written into its
    // config would be one its own physics reader answers for nothing.
    if !region.ferroan {
        ini.push_str(region.physics.csharp_jolt_section());
    }
    if let Some(capture) = region.capture {
        ini.push_str(&format!(
            "\n[ClientStack.LindenUDP]\n    CaptureFile = \"{capture}\"\n"
        ));
        if region.viewer_cache {
            ini.push_str("    SupportViewerObjectsCache = true\n");
        } else if region.prim_capture {
            ini.push_str("    SupportViewerObjectsCache = false\n");
        }
    } else if region.prim_capture {
        // A stored scene without a capture (`live memory`): the bot still
        // counts full updates, so the viewer cache stays off.
        ini.push_str("\n[ClientStack.LindenUDP]\n    SupportViewerObjectsCache = false\n");
    }
    Ok(ini)
}

fn regions_ini(region: &RegionIni<'_>) -> String {
    format!(
        r#"[{name}]
RegionUUID = {uuid}
Location = {x},{y}
InternalAddress = {udp_bind}
InternalPort = {port}
AllowAlternatePorts = False
ExternalHostName = {advertised}
"#,
        name = region.name,
        uuid = region.uuid,
        x = region.x,
        y = region.y,
        advertised = region.advertised,
        udp_bind = region.udp_bind,
        port = region.http_port,
    )
}

struct ServiceUris<'a> {
    asset: Option<&'a str>,
    account: Option<&'a str>,
    auth: Option<&'a str>,
    /// `URI=file:` connection for Robust's groups service. Absent leaves groups off.
    groups: Option<&'a str>,
    /// Remote grid service. Absent keeps the in-process module and the
    /// `GridServiceConnector` handler; set, both give way to
    /// `GridServicesConnector` reading `GridServerURI` (Q29f).
    grid: Option<&'a str>,
    /// Remote grid-user service. Absent keeps the in-process connector.
    griduser: Option<&'a str>,
    /// Remote agent-preferences service. Absent keeps the in-process connector.
    agentprefs: Option<&'a str>,
    /// Remote presence reads. Absent keeps the in-process connector and the
    /// Null provider in this process. With `--rust login` this names
    /// `ferroan-robust`, because the mounted login writes the sessions the
    /// regions and the settle probes read (Q36g2's decision one).
    presence: Option<&'a str>,
    /// Remote avatar service. Absent keeps the in-process connector.
    avatar: Option<&'a str>,
    /// Remote inventory service. Absent keeps the in-process connector and its
    /// `XInventoryInConnector` HTTP handler.
    inventory: Option<&'a str>,
    /// `ferroan-robust` serves login. True drops
    /// `LLLoginServiceInConnector` from `[ServiceList]`, the way the other
    /// `--rust` flags drop their connectors: a process cannot serve the same
    /// root path twice, and the bot logs in at the Rust listener instead
    /// (Q36g2). `[LoginService]` itself stays — without the connector nothing
    /// loads it, and the section's keys are what a run that moves login back
    /// to C# would read.
    login: bool,
}

impl<'a> ServiceUris<'a> {
    fn local() -> Self {
        Self {
            asset: None,
            account: None,
            auth: None,
            groups: None,
            grid: None,
            griduser: None,
            agentprefs: None,
            presence: None,
            avatar: None,
            inventory: None,
            login: false,
        }
    }
}

/// The `[GridService]` region-flag line that gives the home region its
/// `DefaultRegion` bit at registration: `GridService.cs` 368–377 reads
/// `Region_<trimmed name with spaces replaced>` and ORs the parsed flags in.
/// `robust_ini` writes it under the local `[GridService]` section and
/// `start_grid_services` writes the same line under the Rust process's
/// `[GridService]` section, so whichever grid service the regions register
/// with flags the home region the same way. A change here must land in both.
/// The constant carries no indent: each emitter's format string supplies the
/// section's four spaces, so the emitted line stays the four-space ini line
/// the C# Robust section has always carried.
pub(crate) const GRID_HOME_FLAG_LINE: &str = "Region_Ferroan_Test = \"DefaultRegion\"";

fn robust_ini(
    bind: Ipv4Addr,
    public_port: u16,
    private_port: u16,
    database: &str,
    library: &str,
    assets: &str,
    services: ServiceUris<'_>,
) -> Result<String, String> {
    plain(database, "database path")?;
    plain(library, "library path")?;
    plain(assets, "asset set path")?;
    if public_port == 0 || private_port == 0 || public_port == private_port {
        return Err("Robust needs two different ports".to_string());
    }
    // Auth and assets each open a connection and keep it. Sharing one file
    // with the account store makes the next login fail with "database is locked".
    let asset_db = format!("{database}.assets");
    let auth_db = format!("{database}.auth");
    let sqlite =
        |path: &str| format!("Data Source={path};Version=3;Journal Mode=Wal;BusyTimeout=15000;");
    let accounts = sqlite(database);
    let asset_store = sqlite(&asset_db);
    let auth_store = sqlite(&auth_db);
    let (groups_connector, groups_section) = if let Some(connection) = services.groups {
        plain(connection, "groups database")?;
        (
            format!(
                "    GroupsServiceConnector = \"{private_port}/OpenSim.Addons.Groups.dll:GroupsServiceRobustConnector\"\n"
            ),
            format!(
                "[Groups]\n    \
                 StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
                 ConnectionString = \"{connection}\"\n\n"
            ),
        )
    } else {
        (String::new(), String::new())
    };
    let (asset_connector, asset_section) = if let Some(uri) = services.asset {
        service_uri(uri)?;
        (
            String::new(),
            format!("[AssetService]\n    AssetServerURI = \"{uri}\"\n\n"),
        )
    } else {
        (
            format!(
                "    AssetServiceConnector = \"{private_port}/OpenSim.Server.Handlers.dll:AssetServiceConnector\"\n"
            ),
            format!(
                "[AssetService]\n    \
                 LocalServiceModule = \"OpenSim.Services.AssetService.dll:AssetService\"\n    \
                 StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
                 ConnectionString = \"{asset_store}\"\n    \
                 DefaultAssetLoader = \"OpenSim.Framework.AssetLoader.Filesystem.dll\"\n    \
                 AssetLoaderArgs = \"{assets}\"\n\n"
            ),
        )
    };
    // LLLoginService loads IAuthenticationService with (config, userAccountService).
    // AuthenticationServicesConnector has no such constructor, so login stays on
    // PasswordAuthenticationService and opens the same auth.db ferroan-robust
    // serves. The in-process account service loads the one-argument connector.
    // Its SetPassword is a no-op; the harness posts setpassword. The HTTP
    // handler stays omitted so C# does not also listen on /auth.
    let password_module =
        "OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService";
    let remote_auth = "OpenSim.Services.Connectors.dll:AuthenticationServicesConnector";
    let (auth_connector, login_auth, account_auth, remote_auth_uri) = if let Some(uri) =
        services.auth
    {
        service_uri(uri)?;
        (String::new(), password_module, remote_auth, Some(uri))
    } else {
        (
            format!(
                "    AuthenticationServiceConnector = \"{private_port}/OpenSim.Server.Handlers.dll:AuthenticationServiceConnector\"\n"
            ),
            password_module,
            password_module,
            None,
        )
    };
    // AvatarServicesConnector reads AvatarServerURI from [AvatarService].
    // Login and the in-process account service both construct it from one
    // IConfigSource. The ServiceList handler is omitted so C# does not open
    // the avatar file. XBakes stays off.
    let avatar_class = "OpenSim.Services.Connectors.dll:AvatarServicesConnector";
    let local_avatar = "OpenSim.Services.AvatarService.dll:AvatarService";
    let (avatar_connector, avatar_section, avatar_module) = if let Some(uri) = services.avatar {
        service_uri(uri)?;
        (
            String::new(),
            format!("[AvatarService]\n    AvatarServerURI = \"{uri}\"\n\n"),
            avatar_class,
        )
    } else {
        (
            format!(
                "    AvatarServiceConnector = \"{private_port}/OpenSim.Server.Handlers.dll:AvatarServiceConnector\"\n"
            ),
            "[AvatarService]\n    LocalServiceModule = \"OpenSim.Services.AvatarService.dll:AvatarService\"\n\n"
                .to_string(),
            local_avatar,
        )
    };
    // The grid service (Q29f). `GridServicesConnector.Initialise`
    // (GridServicesConnector.cs 62–83) reads `GridServerURI` from the
    // `[GridService]` section and posts to `{uri}/grid`, so a URI replaces
    // the local module, the ServiceList handler and the in-process class
    // references at once. Login (LLLoginService.cs 114 and 248) and the
    // in-process account service (UserAccountService.cs 64–66) both load the
    // key as a plugin class with the one config, so both name the connector
    // when the service is Rust. A remote account section stays without the
    // key: ferroan-robust's account service refuses a set `GridService`
    // (account/open.rs 35–68), and the C# service that would read it does not
    // run when accounts are remote.
    let grid_module = "OpenSim.Services.GridService.dll:GridService";
    let (grid_connector, grid_section, login_grid) = if let Some(uri) = services.grid {
        service_uri(uri)?;
        (
            String::new(),
            format!("[GridService]\n    GridServerURI = \"{uri}\"\n\n"),
            "OpenSim.Services.Connectors.dll:GridServicesConnector",
        )
    } else {
        (
            format!(
                "    GridServiceConnector = \"{private_port}/OpenSim.Server.Handlers.dll:GridServiceConnector\"\n"
            ),
            format!(
                "[GridService]\n    LocalServiceModule = \"{grid_module}\"\n    \
                 ;; SQLite has no IRegionData. Null keeps the region table in this process.\n    \
                 StorageProvider = \"OpenSim.Data.Null.dll\"\n    \
                 {GRID_HOME_FLAG_LINE}\n\n"
            ),
            grid_module,
        )
    };
    // XInventoryServicesConnector reads InventoryServerURI from
    // [InventoryService] (XInventoryServicesConnector.cs 95-129, the read at
    // 104). Login and the account service both load it with the IConfigSource,
    // so one section serves both (LLLoginService.cs 240 and 245,
    // UserAccountService.cs 76-79). The ServiceList handler is dropped so C#
    // does not also listen on /xinventory.
    // AllowDelete belongs to XInventoryService, which this configuration does
    // not construct, so the remote section carries the URI alone.
    let inventory_class = "OpenSim.Services.Connectors.dll:XInventoryServicesConnector";
    let local_inventory = "OpenSim.Services.InventoryService.dll:XInventoryService";
    let (inventory_connector, inventory_section, inventory_module) = if let Some(uri) =
        services.inventory
    {
        service_uri(uri)?;
        (
            String::new(),
            format!("[InventoryService]\n    InventoryServerURI = \"{uri}\"\n\n"),
            inventory_class,
        )
    } else {
        (
            format!(
                "    InventoryInConnector = \"{private_port}/OpenSim.Server.Handlers.dll:XInventoryInConnector\"\n"
            ),
            "[InventoryService]\n    \
             LocalServiceModule = \"OpenSim.Services.InventoryService.dll:XInventoryService\"\n    \
             AllowDelete = true\n\n"
                .to_string(),
            local_inventory,
        )
    };
    // LoginService.UserAccountService and the ServiceList connector are the
    // harness Robust loads of UserAccountService. The connector reads
    // UserAccountServerURI from [UserAccountService]. The account service's
    // GridUserService stays in process: it is a different class in the same
    // DLL. Login's GridUserService moves only when a grid-user URI is set.
    // A remote account section still names AvatarService and InventoryService
    // when those services are Rust: the connector ignores keys it does not
    // read, and login reads the same class.
    let (account_connector, account_section, login_account, allow_set_password) = if let Some(uri) =
        services.account
    {
        service_uri(uri)?;
        let remote_avatar = if services.avatar.is_some() {
            format!("    AvatarService = \"{avatar_module}\"\n")
        } else {
            String::new()
        };
        let remote_inventory = if services.inventory.is_some() {
            format!("    InventoryService = \"{inventory_module}\"\n")
        } else {
            String::new()
        };
        (
            String::new(),
            format!(
                "[UserAccountService]\n    UserAccountServerURI = \"{uri}\"\n{remote_avatar}{remote_inventory}\n"
            ),
            "OpenSim.Services.Connectors.dll:UserAccountServicesConnector",
            "\n    AllowSetPassword = true",
        )
    } else {
        (
            format!(
                "    UserAccountServiceConnector = \"{private_port}/OpenSim.Server.Handlers.dll:UserAccountServiceConnector\"\n"
            ),
            format!(
                "[UserAccountService]\n    \
                 LocalServiceModule = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n    \
                 AuthenticationService = \"{account_auth}\"\n    \
                 PresenceService = \"OpenSim.Services.PresenceService.dll:PresenceService\"\n    \
                 GridService = \"{login_grid}\"\n    \
                 InventoryService = \"{inventory_module}\"\n    \
                 AvatarService = \"{avatar_module}\"\n    \
                 GridUserService = \"OpenSim.Services.UserAccountService.dll:GridUserService\"\n    \
                 CreateDefaultAvatarEntries = true\n\n"
            ),
            "OpenSim.Services.UserAccountService.dll:UserAccountService",
            "",
        )
    };
    let auth_section = if let Some(uri) = remote_auth_uri {
        // start_grid copies the fixture to auth.db beside robust.db. Keep the
        // separator in the string: Path::with_file_name would rewrite a
        // slash-separated path on Windows, and this ini is built in tests
        // there. BusyTimeout only.
        // Journal Mode=Wal would try to change the mode while Ferroan already
        // holds the file.
        let auth_path = shared_auth_path(database);
        plain(&auth_path, "auth database path")?;
        let shared = format!("Data Source={auth_path};Version=3;BusyTimeout=15000;");
        format!(
            "[AuthenticationService]\n    \
             AuthenticationServerURI = \"{uri}\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"{shared}\"\n\n"
        )
    } else {
        format!(
            "[AuthenticationService]\n    \
             LocalServiceModule = \"{password_module}\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"{auth_store}\"{allow_set_password}\n\n"
        )
    };
    let (griduser_connector, griduser_section, login_griduser) = if let Some(uri) =
        services.griduser
    {
        service_uri(uri)?;
        (
            String::new(),
            format!("[GridUserService]\n    GridUserServerURI = \"{uri}\"\n\n"),
            "OpenSim.Services.Connectors.dll:GridUserServicesConnector",
        )
    } else {
        (
            format!(
                "    GridUserServiceConnector = \"{private_port}/OpenSim.Server.Handlers.dll:GridUserServiceConnector\"\n"
            ),
            "\
[GridUserService]
    LocalServiceModule = \"OpenSim.Services.UserAccountService.dll:GridUserService\"

"
            .to_string(),
            "OpenSim.Services.UserAccountService.dll:GridUserService",
        )
    };
    let (prefs_connector, prefs_section) = if let Some(uri) = services.agentprefs {
        service_uri(uri)?;
        (
            String::new(),
            format!("[AgentPreferencesService]\n    AgentPreferencesServerURI = \"{uri}\"\n\n"),
        )
    } else {
        (
            format!(
                "    AgentPreferencesServiceConnector = \"{private_port}/OpenSim.Server.Handlers.dll:AgentPreferencesServiceConnector\"\n"
            ),
            "\
[AgentPreferencesService]
    LocalServiceModule = \"OpenSim.Services.UserAccountService.dll:AgentPreferencesService\"

"
            .to_string(),
        )
    };
    // A presence URI drops the HTTP connector and is what a region reads;
    // the in-process module stays for Robust's own use. Since Q36g2 a
    // `--rust login` run sets it: the mounted login's `LoginAgent` and
    // `LogoutAgent` write the presence service `ferroan-robust` opened, so
    // the regions and the settle probes must read that one and not a second
    // Null instance in this process.
    let login_presence = "OpenSim.Services.PresenceService.dll:PresenceService";
    let (presence_connector, presence_section) = if let Some(uri) = services.presence {
        service_uri(uri)?;
        (
            String::new(),
            format!(
                "[PresenceService]\n    \
                 LocalServiceModule = \"{login_presence}\"\n    \
                 ;; SQLite has no IPresenceData. Null keeps sessions in this process.\n    \
                 StorageProvider = \"OpenSim.Data.Null.dll\"\n    \
                 PresenceServerURI = \"{uri}\"\n\n"
            ),
        )
    } else {
        (
            format!(
                "    PresenceServiceConnector = \"{private_port}/OpenSim.Server.Handlers.dll:PresenceServiceConnector\"\n"
            ),
            "\
[PresenceService]
    LocalServiceModule = \"OpenSim.Services.PresenceService.dll:PresenceService\"
    ;; SQLite has no IPresenceData. Null keeps sessions in this process.
    StorageProvider = \"OpenSim.Data.Null.dll\"

"
            .to_string(),
        )
    };
    // `--rust login` (Q36g2): `ferroan-robust` serves the login connector,
    // so Robust's `[ServiceList]` drops the line the way the other six flags
    // drop theirs. `ferrobot` and `ferroan-bot` then log in at the Rust
    // listener, and the `[LoginService]` section below is inert — with no
    // connector nothing loads it.
    let login_connector = if services.login {
        String::new()
    } else {
        format!(
            "    LLLoginServiceInConnector = \"{public_port}/OpenSim.Server.Handlers.dll:LLLoginServiceInConnector\"\n"
        )
    };
    Ok(format!(
        r#"[Const]
    BaseHostname = "{bind}"
    BaseURL = "http://{bind}"
    PublicPort = "{public_port}"
    PrivatePort = "{private_port}"

[Startup]
    RegistryLocation = "."
    ConsoleHistoryFileEnabled = false
    EnableRobustSelfsignedCertSupport = false
    NoVerifyCertChain = true
    NoVerifyCertHostname = true

[Network]
    port = {private_port}
    bind_ip_address = "{bind}"

[ServiceList]
{asset_connector}{inventory_connector}{grid_connector}    GridInfoServerInConnector = "{public_port}/OpenSim.Server.Handlers.dll:GridInfoServerInConnector"
{auth_connector}{avatar_connector}{login_connector}{presence_connector}{account_connector}{griduser_connector}{prefs_connector}    FriendsServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:FriendsServiceConnector"
    MapAddServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:MapAddServiceConnector"
    MapGetServiceConnector = "{public_port}/OpenSim.Server.Handlers.dll:MapGetServiceConnector"
    MuteListConnector = "{private_port}/OpenSim.Server.Handlers.dll:MuteListServiceConnector"
{groups_connector}
[DatabaseService]
    StorageProvider = "OpenSim.Data.SQLite.dll"
    ConnectionString = "{accounts}"

{asset_section}{inventory_section}{grid_section}{auth_section}{account_section}{griduser_section}{prefs_section}{presence_section}{avatar_section}[FriendsService]
    LocalServiceModule = "OpenSim.Services.FriendsService.dll:FriendsService"

[MuteListService]
    LocalServiceModule = "OpenSim.Services.MuteListService.dll:MuteListService"

[LibraryService]
    LibraryName = "OpenSim Library"
    DefaultLibrary = "{library}"

[LoginService]
    LocalServiceModule = "OpenSim.Services.LLLoginService.dll:LLLoginService"
    UserAccountService = "{login_account}"
    GridUserService = "{login_griduser}"
    AuthenticationService = "{login_auth}"
    InventoryService = "{inventory_module}"
    AvatarService = "{avatar_module}"
    PresenceService = "{login_presence}"
    GridService = "{login_grid}"
    SimulationService = "OpenSim.Services.Connectors.dll:SimulationServiceConnector"
    LibraryService = "OpenSim.Services.InventoryService.dll:LibraryService"
    FriendsService = "OpenSim.Services.FriendsService.dll:FriendsService"
    WelcomeMessage = "Welcome, Avatar!"
    AllowRemoteSetLoginLevel = "false"
    AllowLoginFallbackToAnyRegion = false

{groups_section}[GridInfoService]
    login = http://{bind}:{public_port}/
    gridname = "Ferroan Test Grid"
    gridnick = "ferroan"
"#,
    ))
}

fn service_uri(uri: &str) -> Result<(), String> {
    if uri.is_empty() || uri.contains(['"', '\n', '\r', ' ', ';']) {
        return Err(
            "service URL is empty or contains a space, quote, break or semicolon".to_string(),
        );
    }
    Ok(())
}

/// Point one `key =` assignment at `uri`. Commented lines stay.
pub(crate) fn rewrite_named_server_uri(text: &str, key: &str, uri: &str) -> Result<String, String> {
    service_uri(uri)?;
    let mut found = false;
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        let trimmed = bare.trim();
        let assignment = !trimmed.starts_with(';') && assignment_name(trimmed) == Some(key);
        if assignment {
            if found {
                return Err(format!("GridCommon.ini has more than one {key}"));
            }
            found = true;
            out.push_str("    ");
            out.push_str(key);
            out.push_str(" = \"");
            out.push_str(uri);
            out.push('"');
            out.push_str(&line[bare.len()..]);
        } else {
            out.push_str(line);
        }
    }
    if !found {
        return Err(format!("GridCommon.ini has no {key}"));
    }
    Ok(out)
}

fn assignment_name(trimmed: &str) -> Option<&str> {
    let (name, _) = trimmed.split_once('=')?;
    let name = name.trim();
    if name.is_empty() { None } else { Some(name) }
}

/// `auth.db` in the same directory as Robust's database path.
///
/// The separator stays as written. Live runs are Linux. The unit test passes
/// a slash-separated string on Windows, where `Path` would emit a backslash.
fn shared_auth_path(database: &str) -> String {
    match database.rfind(['/', '\\']) {
        Some(index) => format!("{}auth.db", &database[..=index]),
        None => "auth.db".to_string(),
    }
}

fn plain(value: &str, label: &str) -> Result<(), String> {
    if value.is_empty() || value.contains(['"', '\n', '\r', ';']) {
        Err(format!(
            "{label} is empty or contains a quote, break or semicolon"
        ))
    } else {
        Ok(())
    }
}

fn count_http_requests(bytes: &[u8]) -> Result<usize, String> {
    let records =
        ferroan_capture::read_complete_prefix(bytes).map_err(|error| error.to_string())?;
    Ok(records
        .iter()
        .filter(|record| record.kind == ferroan_capture::Kind::HttpRequest)
        .count())
}

fn contains_secret(bytes: &[u8], secret: &str) -> bool {
    !secret.is_empty()
        && bytes
            .windows(secret.len())
            .any(|window| window == secret.as_bytes())
}

#[cfg(target_os = "linux")]
fn grid_root() -> PathBuf {
    if crate::ports::isolated() {
        crate::ports::run_root().join("grid")
    } else {
        live::live_root().join("grid")
    }
}

#[cfg(target_os = "linux")]
struct Proc {
    child: Child,
    stdin: Option<Box<dyn std::io::Write>>,
    log: PathBuf,
    tracked: crate::grid_state::Tracked,
    detached: bool,
    container: Option<String>,
    listen_pid: u32,
}

#[cfg(target_os = "linux")]
impl Drop for Proc {
    fn drop(&mut self) {
        drop(self.stdin.take());
        if self.detached {
            return;
        }
        if let Some(name) = self.container.take() {
            crate::docker::stop_container(&name);
        }
        stop_child(&mut self.child);
        if let Err(error) = self.tracked.forget() {
            eprintln!("live: grid process cleanup: {error}");
        }
    }
}

/// Indexes of the grid's capture proxies, in the order `run_linux` starts them.
const PROXY_ROBUST_PRIVATE: usize = 0;
const PROXY_ROBUST_PUBLIC: usize = 1;
const PROXY_HOME: usize = 2;
const PROXY_NEIGHBOUR: usize = 3;
/// The capture in front of the Rust presence listener (Q36g2). Only a
/// `--region ferroan --rust login` run starts it, and `upstream_stopping` on
/// an index the run never bound is a no-op, so the stop order can name it
/// unconditionally.
const PROXY_PRESENCE: usize = 4;

/// The proxies in front of home, the neighbour and Robust, in the order
/// `Grid::stop` stops those servers.
const STOP_ORDER: [&[usize]; 3] = [
    &[PROXY_HOME],
    &[PROXY_NEIGHBOUR],
    // The presence capture's upstream is `ferroan-robust`, so it is marked
    // with Robust's own two: home stops first and its stop-time
    // `logoutregion` reaches it while that upstream is still meant to be up.
    &[PROXY_ROBUST_PRIVATE, PROXY_ROBUST_PUBLIC, PROXY_PRESENCE],
];

/// Stop each started server in `STOP_ORDER`, marking its proxies first.
///
/// A server still running may call one already gone (the C# neighbour's
/// CloseAgent to home after the bot logs out of it); that proxy then keeps the
/// request without failing. The mark comes just before the stop, so a refusal
/// while the server is meant to be up still fails the run.
#[cfg(target_os = "linux")]
fn stop_in_order<T>(slots: [&mut Option<T>; 3], proxies: Option<&crate::live_proxy::Proxies>) {
    for (slot, indexes) in slots.into_iter().zip(STOP_ORDER) {
        if slot.is_none() {
            continue;
        }
        if let Some(proxies) = proxies {
            for index in indexes {
                proxies.upstream_stopping(*index);
            }
        }
        drop(slot.take());
    }
}

#[cfg(target_os = "linux")]
struct Grid {
    robust: Option<Proc>,
    home: Option<Proc>,
    neighbour: Option<Proc>,
    rust_assets: Option<crate::assets::Owned>,
    proxies: Option<crate::live_proxy::Proxies>,
    passwords: Vec<String>,
    /// The second grid's HG Robust and region (Q37a1a), when `--hg` asked
    /// for them. Neither carries a proxy or a capture; the region stops
    /// before its Robust, as the first grid's regions stop before theirs.
    hg_robust: Option<Proc>,
    hg_region: Option<Proc>,
    _state: crate::grid_state::Run,
}

#[cfg(target_os = "linux")]
impl Grid {
    fn stop(&mut self) -> Result<(), String> {
        stop_in_order(
            [&mut self.home, &mut self.neighbour, &mut self.robust],
            self.proxies.as_ref(),
        );
        drop(self.hg_region.take());
        drop(self.hg_robust.take());
        drop(self.rust_assets.take());
        self.proxies
            .take()
            .map_or(Ok(()), |proxies| proxies.finish())
    }
}

fn stop_child(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    let pid = child.id();
    let _ = crate::signal::signal_group(crate::signal::Signal::Term, pid);
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if started.elapsed() >= Duration::from_secs(30) => break,
            Ok(None) => thread::sleep(Duration::from_millis(200)),
        }
    }
    let _ = crate::signal::signal_group(crate::signal::Signal::Kill, pid);
    let _ = child.wait();
}

#[cfg(target_os = "linux")]
impl Drop for Grid {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            eprintln!("live: {error}");
        }
    }
}

#[cfg(target_os = "linux")]
fn require_started<'a, T>(slot: &'a Option<T>, what: &str) -> Result<&'a T, String> {
    slot.as_ref()
        .ok_or_else(|| format!("{what} is not started"))
}

#[cfg(target_os = "linux")]
fn require_started_mut<'a, T>(slot: &'a mut Option<T>, what: &str) -> Result<&'a mut T, String> {
    slot.as_mut()
        .ok_or_else(|| format!("{what} is not started"))
}

#[cfg(target_os = "linux")]
pub(crate) fn run_docker(spec: &crate::live_args::RunSpec) -> Result<String, String> {
    run_linux(spec, true)
}

#[cfg(target_os = "linux")]
fn run_linux(spec: &crate::live_args::RunSpec, docker: bool) -> Result<String, String> {
    let scenario = spec.scenario.as_str();
    let ferroan = spec.ferroan_region;
    let rust_assets = spec.rust_assets();
    // Q36g2's decision one (`docs/found/Q36g1.md`'s first recommendation):
    // `--rust login` **subsumes** the seven-service wiring rather than
    // riding beside it. Ferroan's mount refuses a `[LoginService]` section
    // carrying fewer than the seven sections the seam reads, so a run that
    // serves login configures all seven and the C# side points at the one
    // Rust process; a run that does not ask for login is unchanged. The
    // seven are `live_args::rust_service_union`'s and not this function's:
    // the union is pure, carries the reasoning and the one section that is
    // not a flag, and `a_login_run_wires_the_seven_services` pins it.
    // Presence is deliberately not `--rust presence`: that flag on SQLite
    // leaves presence in the C# process, the opposite of what a login
    // writing sessions needs, so login's presence is a section of its own on
    // the Null provider and `rust_login_presence` carries it. Destructured
    // rather than read field by field, so an eighth service in the union is
    // a compile error here and not a silent omission.
    let rust_login = spec.rust_login();
    let crate::live_args::RustServiceUnion {
        accounts: rust_accounts,
        auth: rust_auth,
        avatar: rust_avatar,
        griduser: rust_griduser,
        grid: rust_grid,
        login_presence: rust_login_presence,
        inventory: rust_inventory,
    } = crate::live_args::rust_service_union(spec);
    let rust_agentprefs = spec.rust_agentprefs();
    let rust_presence = spec.rust_presence();
    let rust_groups = spec.rust_groups();
    let rust_profiles = spec.rust_profiles();
    if rust_presence && rust_login {
        return Err(
            "--rust presence on SQLite leaves presence in the C# process; --rust login serves it from ferroan-robust, so the two cannot both be asked for".to_string(),
        );
    }
    if rust_presence && spec.db != crate::live_args::Database::Sqlite {
        return Err(
            "the grid harness starts on sqlite; live compare presence --db mysql or pgsql shares the table"
                .to_string(),
        );
    }
    if spec.hg && docker {
        return Err(
            "the Docker smoke run starts one grid; --hg needs a host run: cargo xtask live run <scenario> grid --hg"
                .to_string(),
        );
    }
    let Some(row) = ferroan_bot::register::get(scenario) else {
        if ferroan {
            return Err(ferroan_bot::register::ferroan_denied());
        }
        return Err(ferroan_bot::register::grid_unknown(scenario));
    };
    if ferroan && matches!(row.ferroan, ferroan_bot::register::Ferroan::Deny) {
        return Err(ferroan_bot::register::ferroan_denied());
    }
    if spec.hg && row.runner == ferroan_bot::register::Runner::Handoff {
        return Err(format!(
            "--hg does not run with the {scenario} scenario: it stops the grid before a second grid starts"
        ));
    }
    if let Some(message) = row.ferroan.require_message()
        && !ferroan
    {
        return Err(message.to_string());
    }
    if let Some(pid) = live::standalone_is_up()? {
        return Err(format!(
            "the harness is already up (pid {pid}); cargo xtask live down stops an interrupted run"
        ));
    }
    let state = crate::grid_state::claim()?;
    live::ensure_region_built()?;
    let seeded = if rust_assets {
        Some(crate::assets::seed_library_database()?)
    } else {
        None
    };
    let ferrobot_binary = if row.runner == ferroan_bot::register::Runner::Ferrobot {
        Some(crate::ferrobot_build::build()?)
    } else {
        None
    };
    let needs_region_metrics = ferroan || row.metrics_always;
    let rust_services = rust_assets
        || rust_accounts
        || rust_auth
        || rust_griduser
        || rust_agentprefs
        || rust_avatar
        || rust_grid
        || rust_groups
        || rust_profiles
        // Redundant while `rust_login` ORs the flags above, and stated
        // anyway: the port the login run allocates is the same one port, and
        // a future flag that drops one of those ORs must not silently stop
        // allocating. `rust_inventory` is the union's seventh — Q28g's
        // `--rust inventory` flag OR-ed with the login — and it is named here
        // for the reason the login is.
        || rust_inventory
        || rust_login;
    let port_count = 6
        + usize::from(rust_services)
        + usize::from(needs_region_metrics)
        + usize::from(rust_services);
    let ports = crate::ports::alloc_grid(port_count)?;
    let robust_public = ports[0];
    let robust_private = ports[1];
    let public_proxy = ports[2];
    let private_proxy = ports[3];
    let home_port = ports[4];
    let neighbour_port = ports[5];
    let rust_port = rust_services.then(|| ports[6]);
    let region_metrics = needs_region_metrics.then(|| ports[6 + usize::from(rust_services)]);
    let robust_metrics = rust_services
        .then(|| ports[6 + usize::from(rust_services) + usize::from(needs_region_metrics)]);
    // The second grid's slots (Q37a1a), allocated only when `--hg` asked
    // for them: a run without `--hg` allocates exactly the ports it always
    // did, and the slots carry no fixture port to rewrite. Taking them moves
    // the dynamic floor past them; a run that does not take them keeps the
    // whole tail for dynamic allocation.
    let hg_ports = if spec.hg {
        Some(crate::ports::alloc_second_grid()?)
    } else {
        None
    };
    let root = grid_root();
    if root.exists() {
        fs::remove_dir_all(&root)
            .map_err(|error| format!("could not clear {}: {error}", root.display()))?;
    }
    fs::create_dir_all(&root)
        .map_err(|error| format!("could not create {}: {error}", root.display()))?;
    crate::ports::write_fixture_ports(&root)?;
    // Parcel timing, and any Ferroan parcel seed, reads memberships from Robust.
    // Other C# parcel scenarios keep the local connector and their region groups.db.
    // With `--rust groups` ferroan-robust serves them instead, on the same seeded
    // file, so the seed runs before either process starts; a run whose region keeps
    // the local connector fails the request rather than start a service nothing
    // points at.
    let remote_groups = ferroan_bot::register::remote_groups(row, ferroan);
    if rust_groups && !remote_groups {
        return Err(format!(
            "--rust groups needs a run whose region serves groups remotely; the {scenario} scenario keeps the region's local connector"
        ));
    }
    let groups_seeded: Option<PathBuf> = if remote_groups {
        let db = root.join("groups.db");
        parcel_capture::seed_memberships(&db)?;
        Some(db)
    } else {
        None
    };
    let estate = live::generate_password()?;
    let chat = live::generate_password()?;
    let mut grid = Grid {
        robust: None,
        home: None,
        neighbour: None,
        rust_assets: None,
        proxies: None,
        passwords: vec![estate.clone(), chat.clone()],
        hg_robust: None,
        hg_region: None,
        _state: state,
    };
    // The address of this run's presence service, which since Q36g2 is
    // `ferroan-robust`'s when the login moved there and C# Robust's private
    // port otherwise. `capture_missing_presence` and the presence capture
    // below read it from here, so one expression names it for both.
    let presence_upstream = match (rust_login_presence, rust_port) {
        (true, Some(port)) => SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        _ => SocketAddr::from((ROBUST_BIND, robust_private)),
    };
    // Q36g2: `--region ferroan --rust login` sends the Ferroan region's
    // presence calls to the Rust listener, where no proxy of the run sits in
    // front of it, so neither `logoutregion` is in a capture and
    // `compare_logout_region` has nothing to read. A capturing proxy in front
    // of that listener witnesses both, and the home region's
    // `PresenceServerURI` is the one thing that moves behind it: the C#
    // neighbour, Robust's own `[PresenceService]`, the settle probes and the
    // bot keep the listener they have always used. Its port comes from the
    // run's dynamic tail, so every other configuration allocates exactly the
    // ports it always did.
    let presence_capture = if ferroan && rust_login_presence {
        Some(root.join("proxy-presence.cap"))
    } else {
        None
    };
    let presence_listen = match &presence_capture {
        Some(_) => Some(SocketAddr::from((ADVERTISED, live::allocate_port()?))),
        None => None,
    };
    // The URI the home region's `PresenceServerURI` rewrite carries: the
    // proxy's own address when this run bound one, and the listener the rest
    // of the run reads otherwise.
    let presence_proxy_uri = presence_listen.map(|address| format!("http://{address}"));
    let captures = ProxyPaths {
        robust_private: root.join("proxy-robust-private.cap"),
        robust_public: root.join("proxy-robust-public.cap"),
        home: root.join("proxy-home.cap"),
        neighbour: root.join("proxy-neighbour.cap"),
        presence: presence_capture.clone(),
    };
    // In the order of PROXY_ROBUST_PRIVATE, PROXY_ROBUST_PUBLIC, PROXY_HOME,
    // PROXY_NEIGHBOUR and PROXY_PRESENCE, which STOP_ORDER uses. The fifth
    // bind exists only for the configuration above, so the indexes below it
    // are the ones every run has.
    let mut binds = vec![
        (
            SocketAddr::from((ADVERTISED, private_proxy)),
            SocketAddr::from((ROBUST_BIND, robust_private)),
            captures.robust_private.clone(),
        ),
        (
            SocketAddr::from((ADVERTISED, public_proxy)),
            SocketAddr::from((ROBUST_BIND, robust_public)),
            captures.robust_public.clone(),
        ),
        (
            SocketAddr::from((ADVERTISED, home_port)),
            SocketAddr::from((HOME_BIND, home_port)),
            captures.home.clone(),
        ),
        (
            SocketAddr::from((ADVERTISED, neighbour_port)),
            SocketAddr::from((NEIGHBOUR_BIND, neighbour_port)),
            captures.neighbour.clone(),
        ),
    ];
    if let (Some(path), Some(listen)) = (presence_capture.clone(), presence_listen) {
        binds.push((listen, presence_upstream, path));
    }
    grid.proxies = Some(start_proxies(&binds)?);
    let udp_relay = if ferroan && row.relay {
        Some(
            require_started(&grid.proxies, "proxies")?
                .block_on(ferrobot_capture::start_udp(
                    SocketAddr::from((ADVERTISED, home_port)),
                    SocketAddr::from((HOME_BIND, home_port)),
                    &root.join("capture-udp.cap"),
                ))?
                .0,
        )
    } else {
        None
    };
    let (
        asset_uri,
        account_uri,
        auth_uri,
        grid_uri,
        griduser_uri,
        agentprefs_uri,
        profiles_uri,
        avatar_uri,
        inventory_uri,
    ) = if let Some(port) = rust_port {
        let uri = format!("http://127.0.0.1:{port}");
        let asset_database = if rust_assets {
            let seed = seeded.as_ref().ok_or("the asset seed was not prepared")?;
            let database = root.join("assets.db");
            fs::copy(seed, &database)
                .map_err(|error| format!("could not copy the asset database: {error}"))?;
            Some(database)
        } else {
            None
        };
        // Q895: the set's source is in the file before `ferroan-robust` opens
        // it further below, so the home region's first fetch of a script asset
        // cannot beat the insert.
        if rust_assets && let Some(name) = spec.scripted.as_deref() {
            install_scripted_assets(&root, true, name)?;
        }
        let account_database = if rust_accounts {
            let fixture = crate::repo_root().join("fixtures/db/sqlite/UserAccount.db");
            if !fixture.is_file() {
                return Err(format!("missing {}", fixture.display()));
            }
            let database = root.join("accounts.db");
            fs::copy(&fixture, &database)
                .map_err(|error| format!("could not copy the account database: {error}"))?;
            Some(database)
        } else {
            None
        };
        let auth_database = if rust_auth {
            let fixture = crate::repo_root().join("fixtures/db/sqlite/AuthStore.db");
            if !fixture.is_file() {
                return Err(format!("missing {}", fixture.display()));
            }
            let database = root.join("auth.db");
            fs::copy(&fixture, &database)
                .map_err(|error| format!("could not copy the auth database: {error}"))?;
            Some(database)
        } else {
            None
        };
        // One griduser file serves both consumers: the `[GridUserService]`
        // section C# login may point at, and the members the groups
        // service reads.
        let griduser_database = if rust_griduser || rust_groups {
            let database = root.join("griduser.db");
            copy_sqlite_fixture("GridUserStore.db", &database)?;
            Some(database)
        } else {
            None
        };
        let agentprefs_database = if rust_agentprefs {
            let database = root.join("agentprefs.db");
            copy_sqlite_fixture("AgentPrefs.db", &database)?;
            Some(database)
        } else {
            None
        };
        let avatar_database = if rust_avatar {
            let database = root.join("avatar.db");
            copy_sqlite_fixture("Avatar.db", &database)?;
            Some(database)
        } else {
            None
        };
        let profiles_database = if rust_profiles {
            let database = root.join("profiles.db");
            copy_sqlite_fixture("UserProfiles.db", &database)?;
            Some(database)
        } else {
            None
        };
        let groups_database = if rust_groups {
            Some(
                groups_seeded
                    .clone()
                    .ok_or("the groups database was not seeded")?,
            )
        } else {
            None
        };
        // The login's seventh section, and the store `--rust inventory`
        // serves (Q28g). `[InventoryService]` selects the service in an ini
        // with no connector list, the way `[Groups]` does, and the reply's
        // inventory skeleton reads this store (Q36g2).
        let inventory_database = if rust_inventory {
            let database = root.join("inventory.db");
            copy_sqlite_fixture("XInventoryStore.db", &database)?;
            Some(database)
        } else {
            None
        };
        let (log_name, ini_name) = if rust_accounts
            || rust_auth
            || rust_griduser
            || rust_agentprefs
            || rust_avatar
            || rust_grid
            || rust_groups
            || rust_profiles
            || rust_inventory
            || rust_login
        {
            ("rust-services.log", "rust-services.ini")
        } else {
            ("assets-ferroan.log", "assets-ferroan.ini")
        };
        // One library tree for both sides of a login compare: the C# Robust's
        // `[LibraryService] DefaultLibrary` names the same file
        // (`start_robust_at`), so the two replies carry the same folders.
        let library_file = live::library_path();
        grid.rust_assets = Some(crate::assets::start_grid_services(
            crate::assets::GridServiceDatabases {
                asset: asset_database.as_deref(),
                account: account_database.as_deref(),
                auth: auth_database.as_deref(),
                // The grid service runs the Null region store: the SQLite
                // harness has no region store to share, and the regions'
                // registrations live in the Rust process either way
                // (Q29f). No database, so no copy.
                grid: rust_grid,
                griduser: griduser_database.as_deref(),
                agentprefs: agentprefs_database.as_deref(),
                avatar: avatar_database.as_deref(),
                groups: groups_database.as_deref(),
                profiles: profiles_database.as_deref(),
                inventory: inventory_database.as_deref(),
                // Presence follows the login (Q36g2's decision one): the
                // Null provider keeps the sessions in this process, which is
                // the one the mounted login writes and the C# regions and
                // the settle probes read. SQLite has no IPresenceData, so
                // this is a flag and not a database.
                presence: rust_login_presence,
                // The library the reply's library sections read, and the
                // section that selects the native login service. `None`
                // leaves login off and writes neither section.
                login: rust_login.then_some(library_file.as_path()),
            },
            port,
            robust_metrics,
            &root.join(log_name),
            &root.join(ini_name),
            docker,
        )?);
        if rust_assets {
            println!("live: rust assets on {uri}");
        }
        if rust_accounts {
            println!("live: rust accounts on {uri}");
        }
        if rust_auth {
            println!("live: rust auth on {uri}");
        }
        if rust_griduser {
            println!("live: rust griduser on {uri}");
        }
        if rust_grid {
            println!("live: rust grid on {uri}");
        }
        if rust_agentprefs {
            println!("live: rust agentprefs on {uri}");
        }
        if rust_avatar {
            println!("live: rust avatar on {uri}");
        }
        if rust_groups {
            println!("live: rust groups on {uri}");
        }
        if rust_profiles {
            println!("live: rust profiles on {uri}");
        }
        if rust_inventory {
            println!("live: rust inventory on {uri}");
        }
        if rust_login {
            println!("live: rust login on {uri}");
            println!(
                "live: login subsumes the seven services; presence, the regions' PresenceServerURI and the settle probes follow it"
            );
        }
        (
            rust_assets.then(|| uri.clone()),
            rust_accounts.then(|| uri.clone()),
            rust_auth.then(|| uri.clone()),
            rust_grid.then(|| uri.clone()),
            rust_griduser.then(|| uri.clone()),
            rust_agentprefs.then(|| uri.clone()),
            rust_profiles.then(|| uri.clone()),
            rust_avatar.then(|| uri.clone()),
            // The inventory store the mounted login reads its skeleton from
            // (Q36g2), and the one `--rust inventory` serves (Q28g). `None`
            // leaves the skeleton on C# Robust, which is where it has always
            // gone; the flag or the login moves the service, the skeleton and
            // both regions' `InventoryServerURI` with it.
            rust_inventory.then_some(uri),
        )
    } else {
        (None, None, None, None, None, None, None, None, None)
    };
    if rust_presence {
        println!("live: presence stays in the C# process (sqlite Null)");
    }
    // C# Robust serves the groups service from the seeded file unless
    // `--rust groups` moved it to ferroan-robust, which opens the same file
    // and serves the connector its `[Groups]` section selected. The seeded
    // file exists exactly when `remote_groups` does, so the arms below are
    // the whole state space.
    let groups_connection = match (remote_groups, rust_groups, groups_seeded.as_deref()) {
        (true, false, Some(db)) => Some(format!("URI=file:{}", db.display())),
        _ => None,
    };
    let groups_uri = match (rust_groups, rust_port) {
        // The regions' remote connector posts to ferroan-robust; its client
        // trims the trailing slash and appends `groups`, as it does the C#
        // Robust URI's.
        (true, Some(port)) => Some(format!("http://127.0.0.1:{port}/")),
        (true, None) => {
            return Err("rust groups did not allocate the services port".to_string());
        }
        (false, _) => remote_groups.then(|| format!("http://{ROBUST_BIND}:{robust_private}/")),
    };
    println!(
        "live: grid Robust on {ROBUST_BIND}:{robust_public} (private {robust_private}), proxies {public_proxy}/{private_proxy}"
    );
    // The one Rust listener the subsumed services and the login share
    // (Q36g2's decision one). It is the same string the service URIs above
    // carry, recomputed rather than moved out of their tuple so the presence
    // rewrite, the settle probes and the bot's `login_uri` can all name it
    // without borrowing one of the eight.
    let rust_uri = rust_port.map(|port| format!("http://127.0.0.1:{port}"));
    // The URI both regions' `GridCommon.ini` rewrite sends `PresenceServerURI`
    // to, and the one the settle probes read Presence from. It is `Some`
    // exactly when `ferroan-robust` carries a `[PresenceService]` section,
    // which since Q36g2 is exactly when login is served from it.
    let region_presence_uri = if rust_login_presence {
        rust_uri.clone()
    } else {
        None
    };
    // The home region's `PresenceServerURI`: the capturing proxy's address
    // when this run bound one (Q36g2), and the listener itself otherwise.
    // Only the home region moves — it is the one whose two `logoutregion`
    // calls `compare_logout_region` reads — so the C# neighbour keeps reading
    // the listener directly, as do Robust's own presence section, the settle
    // probes and the bot.
    let home_presence_uri = match &presence_proxy_uri {
        Some(uri) => Some(uri.clone()),
        None => region_presence_uri.clone(),
    };
    let private_probe_uri = format!("http://{ADVERTISED}:{private_proxy}");
    // Where the settle, the online observation and the bot's own service
    // probes read Presence from. Every probe the `online` tuple feeds is a
    // Presence or GridUser read, so a login that moves retargets all of them
    // (Q36g2's decision one); GridUser keeps its own fallback to Robust's
    // private proxy, which `--rust griduser` and `--rust login` both replace
    // with the Rust listener before it is reached. The probes read the
    // listener itself and not the home region's presence capture: a capture
    // witnesses what the region posted, and a probe has to read the service.
    let presence_probe_uri = region_presence_uri
        .clone()
        .unwrap_or_else(|| private_probe_uri.clone());
    // Where `ferroan-bot` and Ferrobot log in. The row names the Rust
    // listener for both; without `--rust login` the two keep the addresses
    // they have always used, the bot on Robust's own public port and
    // Ferrobot on the public proxy in front of it.
    let bot_login_uri = match (rust_login, rust_uri.as_deref()) {
        (true, Some(uri)) => format!("{uri}/"),
        _ => format!("http://{ROBUST_BIND}:{robust_public}/"),
    };
    let ferrobot_login_uri = match (rust_login, rust_uri.as_deref()) {
        (true, Some(uri)) => format!("{uri}/"),
        _ => format!("http://{ADVERTISED}:{public_proxy}/"),
    };
    // Q895: without `--rust assets` the C# Robust serves assets from its own
    // SQLite store, which it creates when it starts here; the set's rows are in
    // that file first. With the flag the Rust service already has them from
    // above and Robust's `[AssetService]` section is only a URI rewrite.
    if !rust_assets && let Some(name) = spec.scripted.as_deref() {
        install_scripted_assets(&root, false, name)?;
    }
    grid.robust = Some(start_robust(
        &root,
        robust_public,
        robust_private,
        &grid.passwords,
        ServiceUris {
            asset: asset_uri.as_deref(),
            account: account_uri.as_deref(),
            auth: auth_uri.as_deref(),
            groups: groups_connection.as_deref(),
            grid: grid_uri.as_deref(),
            griduser: griduser_uri.as_deref(),
            agentprefs: agentprefs_uri.as_deref(),
            presence: if rust_login_presence {
                rust_uri.as_deref()
            } else {
                None
            },
            avatar: avatar_uri.as_deref(),
            inventory: inventory_uri.as_deref(),
            login: rust_login,
        },
        docker,
    )?);
    if rust_accounts
        || rust_griduser
        || rust_agentprefs
        || rust_avatar
        || rust_grid
        || rust_inventory
        || rust_login
    {
        let log = require_started(&grid.robust, "Robust")?.log.clone();
        let text = fs::read_to_string(&log)
            .map_err(|error| format!("could not read {}: {error}", log.display()))?;
        // Q36g2: the loader logs the same line for every connector it
        // loads (`GridServiceConnectorLoader.cs` 123), so a
        // `LLLoginServiceInConnector` line here witnesses the C# process
        // serving a login the run moved to `ferroan-robust`.
        if rust_login && in_process_connector(&text, "LLLoginServiceInConnector") {
            return Err(
                "C# Robust loaded LLLoginServiceInConnector in process; --rust login requires the connector to be dropped"
                    .to_string(),
            );
        }
        if rust_grid && in_process_connector(&text, "GridServiceConnector") {
            return Err(
                "C# Robust loaded GridServiceConnector in process; --rust grid requires the remote connector"
                    .to_string(),
            );
        }
        if rust_accounts && in_process_user_account(&text) {
            return Err(
                "C# Robust loaded UserAccountService in process; --rust accounts requires the remote connector"
                    .to_string(),
            );
        }
        if rust_griduser && in_process_connector(&text, "GridUserServiceConnector") {
            return Err(
                "C# Robust loaded GridUserServiceConnector in process; --rust griduser requires the remote connector"
                    .to_string(),
            );
        }
        if rust_agentprefs && in_process_connector(&text, "AgentPreferencesServiceConnector") {
            return Err(
                "C# Robust loaded AgentPreferencesServiceConnector in process; --rust agentprefs requires the remote connector"
                    .to_string(),
            );
        }
        if rust_avatar && in_process_avatar(&text) {
            return Err(
                "C# Robust loaded AvatarServiceConnector in process; --rust avatar requires the remote connector"
                    .to_string(),
            );
        }
        if rust_inventory && in_process_connector(&text, "XInventoryInConnector") {
            return Err(
                "C# Robust loaded XInventoryInConnector in process; --rust inventory requires the remote connector"
                    .to_string(),
            );
        }
    }
    provision_account(
        require_started_mut(&mut grid.robust, "Robust")?,
        account_uri.as_deref(),
        auth_uri.as_deref(),
        inventory_uri.as_deref(),
        robust_private,
        AccountSeed {
            first: "Test",
            last: "User",
            password: &estate,
            email: "test@example.invalid",
            uuid: live::ESTATE_OWNER,
        },
        &grid.passwords,
    )?;
    provision_account(
        require_started_mut(&mut grid.robust, "Robust")?,
        account_uri.as_deref(),
        auth_uri.as_deref(),
        inventory_uri.as_deref(),
        robust_private,
        AccountSeed {
            first: "Chat",
            last: "Bot",
            password: &chat,
            email: "chat@example.invalid",
            uuid: live::CHAT_USER,
        },
        &grid.passwords,
    )?;
    // Q937 FIX 3: the second shirt the first hour's `change-clothes` step
    // wears. Both accounts exist and no region has started, so the account
    // service's own default shirt is in the walker's Clothing folder already
    // and the seeded item is the second one in it; the walker has not logged in,
    // so nothing has read the folder yet. Only a first-hour run seeds it,
    // because only that walk wears it, and the two ids go to the bot with the
    // harness's other values.
    let seeded_shirt = if scenario == "first-hour" {
        require_started_mut(&mut grid.robust, "Robust")?;
        seed_second_shirt(
            asset_uri.as_deref(),
            inventory_uri.as_deref(),
            robust_private,
            live::ESTATE_OWNER,
        )
        .inspect_err(|reason| {
            eprintln!("live: the second-shirt seed failed: {reason}");
        })
        .map(Some)?
    } else {
        None
    };
    let publish = live::publish_dir();
    live::copy_example(&publish, "GridCommon.ini")?;
    // Q153b: build or reuse the deterministic library and overlay it over the
    // published region output before any region starts, checking the record on
    // both sides of the copy. Each region's working directory symlinks the
    // publish tree, so one overlay serves the home region and the neighbour.
    // Only a `--physics jolt` run reaches this.
    if spec.physics.is_jolt() {
        crate::jolt_library::overlay_for_run(&crate::repo_root(), &publish)?;
    }
    let source = live::source_dir();
    println!("live: grid region {HOME_NAME} on {HOME_BIND}:{home_port}");
    let home = RegionStart {
        ferroan,
        login_only: ferroan || row.login_only,
        name: HOME_NAME,
        uuid: live::REGION_UUID,
        estate_owner: live::ESTATE_OWNER,
        x: HOME_X,
        y: HOME_Y,
        http_bind: HOME_BIND,
        advertised: ADVERTISED,
        udp_bind: if ferroan && row.relay {
            HOME_BIND
        } else {
            ADVERTISED
        },
        http_port: home_port,
        public_proxy,
        private_proxy,
        // With the Ferrobot relay the relay writes `capture-udp.cap`. Two
        // writers on one path, each at its own offset, overwrote each
        // other's records (the `live images` re-encode failures on
        // AgentUpdate), so the region's own capture goes beside it.
        capture: Some(root.join(if ferroan && row.relay {
            "capture-udp-region.cap"
        } else {
            "capture-udp.cap"
        })),
        asset_uri: asset_uri.clone(),
        account_uri: account_uri.clone(),
        auth_uri: auth_uri.clone(),
        grid_uri: grid_uri.clone(),
        griduser_uri: griduser_uri.clone(),
        agentprefs_uri: agentprefs_uri.clone(),
        profiles_uri: profiles_uri.clone(),
        // Q36g2's decision one: presence follows the login. The mounted
        // login's `LoginAgent`/`LogoutAgent` write the presence service
        // `ferroan-robust` opened, so the home region reads that one and not
        // a second Null instance of its own. Gated on the login's presence
        // section and not on `rust_uri`: a run with `--rust assets` alone
        // has a Rust listener that serves no presence. Under
        // `--region ferroan --rust login` it is the capturing proxy in front
        // of that listener instead (Q36g2), so both of the region's
        // `logoutregion` calls are witnessed.
        presence_uri: home_presence_uri.clone(),
        avatar_uri: avatar_uri.clone(),
        inventory_uri: inventory_uri.clone(),
        metrics_port: region_metrics,
        parcel_seed: ParcelSeed::scenario(scenario),
        store: region_store(row.home_store),
        patch_materials: row.patch_materials,
        viewer_cache: row.viewer_cache,
        probe_parts: scenario == "prim-probes",
        sit_store: scenario == "seeded-sit",
        // Q895: the one start that carries a set. The neighbour, the second
        // grid's region, the memory run's regions and the persistent grid all
        // build their `RegionStart` with `None`, so a set is installed once
        // into the home region and never into a region the scenario did not
        // ask for it.
        scripted: spec.scripted.clone(),
        physics_course: scenario_is_the_physics_course(scenario),
        physics: spec.physics,
        groups_uri: groups_uri.clone(),
        objects_culling: scenario == "object-culling" || scenario == "object-culling-edge",
        // Q482c: the C# home region's probe mirrors llTeleportAgentHome and
        // fires the home leg on its own settle; the Ferroan home region runs
        // the console command the bot triggers instead.
        teleport_probe: if scenario == "script-teleport" && !ferroan {
            Some(TeleportProbeLeg::Home)
        } else {
            None
        },
        remote_console: ferroan && scenario == "script-teleport",
    };
    if row.runner == ferroan_bot::register::Runner::Handoff {
        if docker {
            return Err(format!(
                "{scenario} needs local region processes on the same SQLite file"
            ));
        }
        let report =
            store_handoff::run(home, &root, robust_public, &estate, &chat, &grid.passwords)?;
        grid.stop()?;
        return Ok(report);
    }
    grid.home = Some(start_region(
        &root.join("home"),
        &publish,
        &source,
        &estate,
        &home,
        &grid.passwords,
        docker,
    )?);
    require_started(&grid.proxies, "proxies")?
        .block_on(prepare_neighbour_landing(scenario, &root.join("neighbour")))?;
    println!("live: grid region {NEIGHBOUR_NAME} on {NEIGHBOUR_BIND}:{neighbour_port}");
    grid.neighbour = Some(start_region(
        &root.join("neighbour"),
        &publish,
        &source,
        &estate,
        &RegionStart {
            // child-mirror keeps C# at home and runs this neighbour as Ferroan.
            ferroan: row.name == "child-mirror",
            login_only: row.login_only,
            name: NEIGHBOUR_NAME,
            uuid: NEIGHBOUR_UUID,
            estate_owner: live::ESTATE_OWNER,
            x: NEIGHBOUR_X + u32::from(ParcelSeed::scenario(scenario) == Some(ParcelSeed::Legacy)),
            y: NEIGHBOUR_Y,
            http_bind: NEIGHBOUR_BIND,
            advertised: ADVERTISED,
            udp_bind: ADVERTISED,
            http_port: neighbour_port,
            public_proxy,
            private_proxy,
            // The return hop's TeleportStart and AgentMovementComplete are
            // UDP from this region. Home's capture file does not see them.
            capture: Some(root.join("capture-udp-neighbour.cap")),
            asset_uri: asset_uri.clone(),
            account_uri: account_uri.clone(),
            auth_uri: auth_uri.clone(),
            grid_uri: grid_uri.clone(),
            griduser_uri: griduser_uri.clone(),
            agentprefs_uri: agentprefs_uri.clone(),
            profiles_uri: profiles_uri.clone(),
            // The neighbour reads the same presence service the home region
            // does (Q36g2's decision one): a child agent's session is written
            // by the login either side of a hop.
            presence_uri: region_presence_uri.clone(),
            avatar_uri: avatar_uri.clone(),
            inventory_uri: inventory_uri.clone(),
            metrics_port: None,
            store: region_store(row.neighbour_store),
            patch_materials: false,
            viewer_cache: false,
            probe_parts: false,
            sit_store: false,
            scripted: None,
            physics_course: false,
            parcel_seed: None,
            groups_uri: None,
            // The child-mirror neighbour is the Ferroan region, not the C#
            // build: Q80b made that row's neighbour Ferroan and suppressed the
            // selection for it in the same commit, and the child-mirror policy
            // keeps the home region C# and refuses `--region ferroan`
            // (the ChildMirror arm of `enforce_flags`). The Pin8 capture the
            // row compares against is the C# region's; the neighbour is not it.
            // `physics = basicphysics` is that C# module's key, and the
            // Ferroan reader takes `[Startup] physics` and warns for anything
            // that is not exactly `Jolt` (`jolt_config.rs` 358-366), so a
            // selection the capture does not carry is not written into it.
            // Both non-Jolt fragments are empty for a Ferroan region
            // (`ferroan_startup_lines`), which makes the suppression
            // byte-inert today; it stays because the field now names a
            // selection rather than a boolean, and `region_server_ini` takes
            // the fragment by the region's own kind (Q153a).
            physics: if row.name == "child-mirror" {
                Physics::Shipped
            } else {
                spec.physics
            },
            objects_culling: false,
            // Q482c: the neighbour is the C# build on both sides; its probe
            // fires the within and cross-back legs for the fixture and the
            // Ferroan run alike, crossing back to the home handle.
            teleport_probe: if scenario == "script-teleport" {
                Some(TeleportProbeLeg::Away)
            } else {
                None
            },
            remote_console: false,
        },
        &grid.passwords,
        docker,
    )?);
    // The second grid (Q37a1a), when `--hg` asked for it: its HG Robust,
    // its account and its region, after the first grid is fully up. Its
    // estate password joins the redaction list before anything can print
    // it; the witness lines join the report at the end of the run.
    let hg_witness = if let Some(hg_allocated) = hg_ports.as_deref() {
        let hg_estate = live::generate_password()?;
        grid.passwords.push(hg_estate.clone());
        let second = grid_hg::start_second_grid(
            &root,
            &publish,
            &source,
            hg_allocated,
            &hg_estate,
            &grid.passwords,
        )?;
        grid.hg_robust = Some(second.robust);
        grid.hg_region = Some(second.region);
        second.witness
    } else {
        String::new()
    };
    let home_log = require_started(&grid.home, "home region")?.log.clone();
    let meter = watch_grid(&grid, ferroan, docker)?;
    let stored_appearance = if !ferroan && row.compare == ferroan_bot::register::Compare::Login {
        // Grid Robust listens on 127.0.0.4. The Rust avatar process listens on
        // 127.0.0.1. The compare service also listens on 127.0.0.1.
        let address = if rust_avatar {
            SocketAddr::from((
                Ipv4Addr::LOCALHOST,
                rust_avatar_port(avatar_uri.as_deref())?,
            ))
        } else {
            SocketAddr::from((ROBUST_BIND, robust_private))
        };
        Some(crate::avatar_live::seed_stored_appearance(
            address,
            live::ESTATE_OWNER,
        )?)
    } else {
        None
    };
    if ferroan {
        let extra = docker.then(|| crate::docker::host_log_dir(crate::docker::NAME_HOME));
        ferroan_bot::set_log_redaction_check(true, extra);
    }
    // Q808: one session ledger per invocation, shared by every bot run, so
    // the post-run settles recover at most one leftover Presence row per
    // user per run and the final summary counts every recovery.
    let ledger = std::sync::Arc::new(ferroan_bot::session_ledger::SessionLedger::new());
    let report = if let Some(executable) = ferrobot_binary {
        let private_uri = private_probe_uri.clone();
        let griduser_probe = griduser_uri.as_deref().unwrap_or(private_uri.as_str());
        let harness = live::harness(
            &ferrobot_login_uri,
            &presence_probe_uri,
            griduser_probe,
            &estate,
            &chat,
            &home_log,
        )?;
        let config = crate::ferrobot::Config {
            executable,
            root: root.join("ferrobot"),
            region_name: HOME_NAME.to_string(),
            ferroan,
            udp_capture: root.join("capture-udp.cap"),
            http_captures: vec![captures.robust_public.clone(), captures.home.clone()],
        };
        // The relay carries Ferrobot's circuit only.
        let companion_udp =
            (ferroan && row.relay).then(|| SocketAddr::from((HOME_BIND, home_port)));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        runtime
            .block_on(crate::ferrobot::run_with(&harness, &config, companion_udp))
            .map(|lines| BotReport {
                child: None,
                teleport: None,
                perm: None,
                lines,
                // Read the complete proxy evidence after grid.stop drains it.
                http: Vec::new(),
            })
    } else if row.runner == ferroan_bot::register::Runner::Limits {
        if let Some(message) = row.ferroan.require_message().filter(|_| !ferroan) {
            return Err(message.to_string());
        }
        let Some(metrics_port) = region_metrics else {
            return Err("the limits scenario needs the region metrics listener".to_string());
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|error| format!("could not start limits runtime: {error}"))?;
        let line = runtime.block_on(crate::limits_probe::run(
            &bot_login_uri,
            &estate,
            home_port,
            &format!("http://127.0.0.1:{metrics_port}"),
            &home_log,
            &presence_probe_uri,
        ))?;
        Ok(BotReport {
            child: None,
            teleport: None,
            perm: None,
            lines: line,
            http: Vec::new(),
        })
    } else {
        let status = region_metrics.map(|port| {
            (
                format!("http://{HOME_BIND}:{home_port}"),
                format!("http://127.0.0.1:{port}"),
            )
        });
        let private_uri = private_probe_uri.clone();
        let griduser_probe = griduser_uri.clone().unwrap_or_else(|| private_uri.clone());
        // Q482c: the Ferroan home region's remote console, which the bot's
        // `teleport home` trigger speaks. Only the Ferroan side carries it.
        let console_url = if ferroan && scenario == "script-teleport" {
            Some(format!("http://{HOME_BIND}:{home_port}"))
        } else {
            None
        };
        let console = console_url
            .as_deref()
            .map(|url| (url, CONSOLE_USER, estate.as_str()));
        run_bot(
        scenario,
        &bot_login_uri,
        &estate,
        &chat,
        &home_log,
        ferroan,
        (&presence_probe_uri, &griduser_probe, &root, ferroan, login_probe::LoginLeg::First, spec.physics),
        std::sync::Arc::clone(&ledger),
        status.as_ref().map(|(region, metrics)| (region.as_str(), metrics.as_str())),
        Some(meter.after_login()),
        stored_appearance.as_deref(),
        console,
        spec.scripted.as_deref(),
        seeded_shirt,
    ).and_then(|mut report| {
        if row.login_probe {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()
                .map_err(|error| format!("could not start login probe runtime: {error}"))?;
            // run_bot has already awaited service cleanup after each logout.
            if ferroan {
                if let Some((_, metrics)) = status.as_ref() {
                    let (code, body) = http_get_url(metrics, "/metrics")?;
                    if code != 200 || !body.contains("ferroan_region_root_agents 0\n") {
                        return Err(format!(
                            "metrics after logout: status {code}, root agents were not 0"
                        ));
                    }
                    report.lines.push_str("\nmetrics: root agents 0 after logout");
                }
                // Q833: this arm logs in twice too, and the live online file holds
                // only the last leg to write it. Both legs' observations are
                // copied out here so that what the stand-in answered on the first
                // login survives the run and can be committed as the capture the
                // gate reads for the pair it holds. The Ferroan arm copies the
                // online file alone: its proxy carries no private capture to cut,
                // which is why the C# arm's `snapshot_first_login` is not used.
                login_capture::snapshot_online_leg(&root, "first")?;
                let second = run_bot(scenario, &bot_login_uri, &estate, &chat, &home_log, true, (&presence_probe_uri, &griduser_probe, &root, true, login_probe::LoginLeg::Second, spec.physics), std::sync::Arc::clone(&ledger), None, Some(meter.after_login()), stored_appearance.as_deref(), console, spec.scripted.as_deref(), seeded_shirt)?;
                login_capture::snapshot_online_leg(&root, "second")?;
                report.http.extend(second.http);
                // Q833: the second leg's own arrival line is what witnesses that
                // this login was read against the fixture's second block and on
                // which axes, so it travels into the report instead of being
                // discarded with the rest of the leg's text. The summary under it
                // is unchanged.
                if row.observe_login {
                    let arrival = second.lines.lines()
                        .find(|line| line.starts_with("root arrival:"))
                        .ok_or("the second login's report carries no root-arrival line")?;
                    report.lines.push('\n');
                    report.lines.push_str(arrival);
                }
                report.lines.push_str("\nlogout state: GridUser offline, Presence empty; second login and logout pass");
            }
            // Q833: the C# arm logs in twice too, so that a Ferroan run's
            // second login — which arrives at the row the first one's logout
            // left — is compared with a C# second login and not with a C#
            // first one. Both legs' observations are snapshotted here, because
            // the live online file holds only the last one to write it.
            if !ferroan && row.compare == ferroan_bot::register::Compare::Login {
                login_capture::snapshot_first_login(&root)?;
                if rust_avatar {
                    let owner = uuid::Uuid::parse_str(live::ESTATE_OWNER)
                        .map_err(|_| "estate owner id is not a uuid".to_string())?;
                    avatars_capture::wait_for_owner_appearance(&root.join("capture-udp.cap"), owner)?;
                }
                let second = run_bot(scenario, &bot_login_uri, &estate, &chat, &home_log, false, (&presence_probe_uri, &griduser_probe, &root, false, login_probe::LoginLeg::Second, spec.physics), std::sync::Arc::clone(&ledger), None, Some(meter.after_login()), stored_appearance.as_deref(), console, spec.scripted.as_deref(), seeded_shirt)?;
                report.http.extend(second.http);
                login_capture::snapshot_second_login(&root)?;
                report.lines.push_str("\nsecond login: pass");
            }
            let line = runtime.block_on(login_probe::probe(&format!("http://{ADVERTISED}:{home_port}"), &root, ferroan))?;
            capture_missing_presence(presence_upstream, &root)?;
            report.lines.push('\n'); report.lines.push_str(&line);
        }
        if ferroan && row.inventory_probe {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|error| format!("could not start inventory probe runtime: {error}"))?;
            let line = runtime.block_on(crate::inventory_probe::compare(
                &bot_login_uri,
                &estate,
                &presence_probe_uri,
                &root,
            ))?;
            report.lines.push('\n');
            report.lines.push_str(&line);
        }
        Ok(report)
    })
    };
    let relay_result = if let Some(task) = udp_relay {
        if task.is_finished() {
            require_started(&grid.proxies, "proxies").and_then(|proxies| {
                proxies
                    .block_on(task)
                    .map_err(|error| format!("UDP capture task stopped: {error}"))
                    .and_then(|result| result)
            })
        } else {
            task.abort();
            // Finish cancellation before reading the capture or stopping the
            // runtime, so the relay has released its socket and output file.
            if let Ok(proxies) = require_started(&grid.proxies, "proxies") {
                let _ = proxies.block_on(task);
            }
            Ok(())
        }
    } else {
        Ok(())
    };
    let scrape = scrape_running(ferroan, region_metrics, robust_metrics);
    let smoke_logs = observe_smoke_logs(docker, ferroan, scenario);
    let redaction = if ferroan {
        ferroan_bot::scan_passwords(&[&estate, &chat], &home_log)
    } else {
        Ok(())
    };
    let failed = report.is_err()
        || relay_result.is_err()
        || scrape.is_err()
        || smoke_logs.is_err()
        || redaction.is_err();
    let diag_note = if failed && ferroan {
        collect_diag(region_metrics, robust_metrics)
    } else {
        String::new()
    };
    // Every bot has logged out and the scenario's service checks are done.
    let memory = if failed {
        Ok(Vec::new())
    } else {
        meter
            .last_point("after logout")
            .and_then(|()| meter.lines())
            .map(|mut lines| {
                lines.insert(0, memory::machine_line(&publish));
                lines
            })
            .and_then(|lines| {
                memory::publish_summary(&run_title(spec, docker), &lines)?;
                Ok(lines)
            })
    };
    let griduser_note = griduser_snapshot(scenario, rust_griduser, &root);
    // The grid probe reads the registrations both region kinds left with the
    // Rust service, so it runs before the regions are stopped.
    let grid_note = grid_service_note(grid_uri.as_deref());
    let cleanup = grid.stop();
    // `mut` because the login-position substitution below appends a line to
    // the report the run made (Q36g2).
    let mut report = match (
        report,
        relay_result,
        cleanup,
        scrape,
        smoke_logs,
        redaction,
        memory,
        griduser_note,
        grid_note,
    ) {
        (
            Ok(mut report),
            Ok(()),
            Ok(()),
            Ok(lines),
            Ok(smoke),
            Ok(()),
            Ok(memory),
            Ok(griduser_note),
            Ok(grid_note),
        ) => {
            for line in memory {
                report.lines.push('\n');
                report.lines.push_str(&line);
            }
            if !lines.is_empty() {
                report.lines.push('\n');
                report.lines.push_str(&lines);
            }
            if !smoke.is_empty() {
                report.lines.push('\n');
                report.lines.push_str(&smoke);
            }
            if let Some(line) = griduser_note {
                report.lines.push('\n');
                report.lines.push_str(&line);
            }
            if let Some(line) = grid_note {
                report.lines.push('\n');
                report.lines.push_str(&line);
            }
            if !hg_witness.is_empty() {
                report.lines.push('\n');
                report.lines.push_str(&hg_witness);
            }
            // Q808: the report drains the invocation's shared ledger once —
            // every cleared row's naming line, including one a second bot run
            // recorded (that run's own report lines are replaced by its fixed
            // "second login" line above) — then the summary count they
            // reconcile with.
            for line in login_probe::recovery_readout(&ledger) {
                report.lines.push('\n');
                report.lines.push_str(&line);
            }
            report
        }
        (report, relay, cleanup, scrape, smoke, redaction, memory, griduser_note, grid_note) => {
            let mut parts = [
                report.err(),
                relay.err(),
                cleanup.err(),
                scrape.err(),
                smoke.err(),
                redaction.err(),
                memory.err(),
                griduser_note.err(),
                grid_note.err(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
            // Q808: a recovery recorded before the failure stays visible —
            // the ledger's cleared rows and the count, through the same
            // readout the success report ends with.
            parts.extend(login_probe::recovery_readout(&ledger));
            if !diag_note.is_empty() {
                parts.push(diag_note);
            }
            return Err(parts.join("\n"));
        }
    };
    let proxy_report = proxy_report(&captures, &grid.passwords)?;
    let compare = row.compare;
    if compare == ferroan_bot::register::Compare::Login && !ferroan {
        if rust_griduser {
            // Q36g2: the region posts `setposition` at `GridUserServerURI`,
            // which this run rewrites to the Rust listener, and no proxy of
            // the run sits in front of it — so the capture the check below
            // reads holds no `setposition` record and the run would refuse a
            // login that stored its position correctly. The two witnesses
            // the run does capture are compared instead, and the line says
            // so, because a reader must not take the capture check for
            // having run.
            let line = login_probe::verify_rust_login_position(
                &root.join("root-arrival-online-first.json"),
            )?;
            report.lines.push('\n');
            report.lines.push_str(&line);
        } else {
            // Q833: every C# login run now keeps the first login's pair of
            // files, so this reads the same two whichever avatar ran it, and
            // reads the login the fixture is about rather than the relog.
            login_probe::verify_csharp_first_login(&root)?;
        }
    }
    if compare == ferroan_bot::register::Compare::ParcelTiming {
        let timing = parcel_timing::extract(&root)?;
        Ok(format!("{}\n{timing}", report.lines))
    } else if compare == ferroan_bot::register::Compare::ParcelProperties {
        let properties = parcel_properties::extract(&root, ferroan)?;
        Ok(format!("{}\n{properties}", report.lines))
    } else if compare == ferroan_bot::register::Compare::ObjectCross {
        let capture = if ferroan {
            login_capture::object_cross::compare_ferroan(&root)?
        } else {
            login_capture::object_cross::extract(&root)?
        };
        Ok(format!("{}\n{capture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::SeatedCross {
        let capture = login_capture::seated_cross::extract(&root)?;
        Ok(format!("{}\n{capture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::SeatedSit {
        let capture = login_capture::seeded_sit::extract(&root)?;
        Ok(format!("{}\n{capture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::ScriptTeleport {
        // Q482c: the C# run writes the fixture beside its captures; the
        // Ferroan run compares its own legs against the same constants. The
        // selection goes with it, because the Ferroan home's arrival height
        // follows the `[Startup]` key the harness wrote for it and not one
        // constant (Q924).
        let capture = if ferroan {
            login_capture::script_teleport::compare(&root, spec.physics)?
        } else {
            login_capture::script_teleport::extract(&root)?
        };
        Ok(format!("{}\n{capture}", report.lines))
    } else if let Some(trace) = report.perm {
        let line = perm_deny_capture::finish(&root, &trace, ferroan)?;
        Ok(format!("{}\n{line}", report.lines))
    } else if let Some(seen) = report.teleport {
        let line = child_teleport_capture::finish(&root, &seen, ferroan)?;
        Ok(format!("{}\n{line}", report.lines))
    } else if let Some(observation) = report.child {
        let line = child_capture::finish(&root, &observation, ferroan, row.name == "child-mirror")?;
        Ok(format!("{}\n{line}", report.lines))
    } else if compare == ferroan_bot::register::Compare::PrimCapture {
        let fixture = prim_capture::extract(&root)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::PrimCompressed {
        let fixture = prim_compressed::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::TempObjects {
        // Q892. The C# run judges its own recording and writes the judgement;
        // the Ferroan run judges its own and requires the two to agree. The
        // comparator reads the capture for the order of the flag and the kill
        // and for a second reading of the window, and the judgement is on disk
        // before `finish_capture` runs — the C# arm writes it into the run
        // directory and the Ferroan arm writes its own beside the diff on a
        // mismatch — so a run that fails here still leaves both documents to
        // compare, and the capture's check, redaction and replay are the last
        // thing this arm reports rather than a reason the judgement was never
        // written.
        let fixture = temp_objects::extract(&root, &home_log, ferroan)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!("{}\n{fixture}\n{capture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::FirstHour {
        // Q922. Each side runs alone and reports what its own walk got; the two
        // sides meet in `live compare first-hour`, which is the only place a
        // step can be called a gap, because a gap is a step the reference region
        // answers and Ferroan does not.
        //
        // The recording is kept before the capture is finished, and before
        // anything else this arm can fail on: with no port base both documented
        // runs share one `grid/`, and the next run deletes it at its start, so a
        // recording that is only ever inside `grid/` belongs to whichever side
        // ran last.
        let walked = crate::first_hour::side(&home_log, ferroan)?;
        let kept = crate::first_hour::preserve(&home_log, ferroan)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{walked}\nthe recording is kept at {}\n{capture}",
            report.lines,
            kept.display()
        ))
    } else if compare == ferroan_bot::register::Compare::LocalTeleport {
        // Q893. Both sides run alone and each reports the six fields its own
        // region recorded for its own two legs; for `script-teleport-narrow` the
        // two sides meet in `live compare script-teleport-narrow`, whose verdict
        // is a function of the pair and not of the order the pair is given in.
        // `script-teleport-refuse` runs on this region alone and keeps its
        // recording for the same reason, the pinned region refusing that login
        // before its script door can fire.
        //
        // The recording is kept before the capture is finished and before
        // anything else this arm can fail on, for the reason Q922's arm gives:
        // with no port base both documented runs share one `grid/`, and the next
        // run deletes it at its start. Here the kept folder is named by case as
        // well as by side, so the two cases cannot take each other's.
        let walked = crate::local_teleport::side(&home_log, ferroan, row.name)?;
        let kept = crate::local_teleport::preserve(&home_log, ferroan, row.name)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{walked}\nthe recording is kept at {}\n{capture}",
            report.lines,
            kept.display()
        ))
    } else if compare == ferroan_bot::register::Compare::ObjectProperties {
        let fixture = object_properties::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::ObjectCulling {
        let fixture = object_culling::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::ObjectCullingEdge {
        let fixture = object_culling::extract_edge(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::Bakes {
        let fixture = bakes_capture::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::Attach {
        // Q571g. The C# run writes the fixture and the Ferroan run compares
        // against it, so both sides take this arm and the capture still has to
        // pass check, redact and replay as every other arm's does.
        let fixture = attach_capture::extract(&root, ferroan)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{fixture}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else if compare == ferroan_bot::register::Compare::RezPrim {
        let fixture = rez_prim::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::RezRay {
        let fixture = rez_ray::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::EditTransform {
        let fixture = edit_transform::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::EditLinkset {
        let fixture = edit_linkset::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::PrimProbes {
        let fixture = prim_probes::extract(&root, ferroan)?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::PrimArrival {
        let fixture =
            prim_arrival::extract(&root, &home_log, ferroan).map_err(|e| e.to_string())?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::MaterialOverride {
        let fixture =
            material_override::extract(&root, &home_log, ferroan).map_err(|e| e.to_string())?;
        Ok(format!("{}\n{fixture}", report.lines))
    } else if compare == ferroan_bot::register::Compare::Report {
        // The capture still has to pass check, redact and replay. Its packet
        // counts are not report lines: the two regions do not send the same
        // number of datagrams, and the compare is the lines below.
        live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(report.lines)
    } else if compare == ferroan_bot::register::Compare::Ferrobot {
        let http = ferrobot_capture::http_records(&[
            captures.robust_public.clone(),
            captures.home.clone(),
        ])?;
        let capture =
            live::finish_capture(&root.join("capture-udp.cap"), &http, &[&estate, &chat])?;
        Ok(format!("{}\n{capture}\n{proxy_report}", report.lines))
    } else if ferroan && compare == ferroan_bot::register::Compare::Proxy {
        Ok(format!("{}\n{proxy_report}", report.lines))
    } else if ferroan && compare == ferroan_bot::register::Compare::TwoRoots {
        let comparison = login_capture::compare_two_roots(&root)?;
        Ok(format!("{}\n{comparison}\n{proxy_report}", report.lines))
    } else if ferroan && compare == ferroan_bot::register::Compare::Avatars {
        let roots = login_capture::compare_two_roots(&root)?;
        let comparison = avatars_capture::compare_avatars(&root, spec.physics)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{roots}\n{comparison}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else if ferroan && compare == ferroan_bot::register::Compare::Animations {
        let comparison = animations_capture::compare_animations(&root)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{comparison}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else if ferroan && compare == ferroan_bot::register::Compare::ParcelHide {
        let comparison = parcel_hide_capture::compare(&root, spec.physics)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{comparison}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else if ferroan && compare == ferroan_bot::register::Compare::SetAppearance {
        let comparison = set_appearance_capture::compare(&root)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{comparison}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else if ferroan && compare == ferroan_bot::register::Compare::Chat {
        let comparison = login_capture::compare_local_chat(&root)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{comparison}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else if ferroan && compare == ferroan_bot::register::Compare::Teleport {
        let comparison = login_capture::compare_local_teleport(&root)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{comparison}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else if ferroan && compare == ferroan_bot::register::Compare::Neighbour {
        let comparison =
            login_capture::compare_neighbour_teleport(&root, login_capture::RegionServer::Ferroan)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{comparison}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else if crate::gate::ferroan_finish_without_observation(
        compare,
        ferroan,
        report.child.is_some(),
    ) {
        Err(
            "this Ferroan finish has no recorded observation; cargo xtask live gate checks the manifest"
                .to_string(),
        )
    } else if ferroan {
        // A `--rust grid` run's regions post their register and deregister
        // forms to the Rust service, so the private capture holds neither
        // and the fixture comparison drops those two names (Q29f). The
        // `grid service:` line above witnesses the registrations, and
        // `live compare grid` witnesses that surface against C#.
        let comparison = login_capture::compare(&root, !rust_grid)?;
        let arrival = if compare == ferroan_bot::register::Compare::Login {
            // The same retarget one branch above, and the same capture as the
            // comparison below: `--rust login` sends both regions' Presence
            // report and GridUser `setposition` to the Rust listener. The home
            // region's Presence report is behind the presence capture this run
            // binds, so the comparison reads it from there and still compares
            // it with the C# baseline; the setposition has no proxy in front
            // of it, so the settle probe witnesses it — reading the stored
            // row, comparing its XY axes with the C# baseline and requiring
            // the row to equal the observed arrival — and the comparison's own
            // line names it (Q36g2).
            login_capture::compare_root_arrival(&root, captures.presence.as_deref())?
        } else {
            String::new()
        };
        // Q36g2: under `--region ferroan --rust login` the home region posts
        // its presence behind a capturing proxy in front of the Rust
        // listener, so both `logoutregion` calls are in `proxy-presence.cap`
        // and the comparison reads them there. Every other Ferroan run reads
        // the private capture as it always has, and no configuration answers
        // `not compared` any more.
        let logout_region =
            login_capture::compare_logout_region(&root, captures.presence.as_deref())?;
        Ok(format!(
            "{}\nlogout: LogoutReply\n{comparison}\n{arrival}\n{logout_region}\n{proxy_report}",
            report.lines
        ))
    } else if compare == ferroan_bot::register::Compare::Neighbour {
        let comparison =
            login_capture::compare_neighbour_teleport(&root, login_capture::RegionServer::CSharp)?;
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        Ok(format!(
            "{}\n{comparison}\n{capture}\n{proxy_report}",
            report.lines
        ))
    } else {
        let capture = live::finish_capture(
            &root.join("capture-udp.cap"),
            &report.http,
            &[&estate, &chat],
        )?;
        let appearance = if compare == ferroan_bot::register::Compare::Login {
            let owner = uuid::Uuid::parse_str(live::ESTATE_OWNER)
                .map_err(|_| "estate owner id is not a uuid".to_string())?;
            let path = root.join("capture-udp.cap");
            let digest = avatars_capture::login_appearance_line(&path, owner)?;
            if let Some(stored) = stored_appearance.as_deref() {
                // Q833: the count is the run's login count and not the
                // avatar flag, so both arms of the second-login gate above
                // ask the proof for what they just performed.
                let circuits = login_circuits(*row, ferroan);
                let bodies =
                    avatars_capture::prove_owner_appearance(&path, owner, stored, circuits)?;
                let recorded = bodies
                    .first()
                    .ok_or_else(|| "the login sent no AvatarAppearance body".to_string())?;
                let body_path = live::live_root().join("avatar-login-appearance.body");
                if rust_avatar {
                    let expected = avatars_capture::read_recorded_body(&body_path)?;
                    if recorded != &expected {
                        return Err(
                            "AvatarAppearance body differs from the C# login recorded by cargo xtask live run login grid"
                                .to_string(),
                        );
                    }
                    format!(
                        "{digest}; {circuits} login circuits match the stored appearance and the C# body"
                    )
                } else if rust_accounts || rust_auth || rust_assets {
                    format!("{digest}; stored appearance matches this login")
                } else {
                    fs::create_dir_all(live::live_root()).map_err(|error| {
                        format!("could not create {}: {error}", live::live_root().display())
                    })?;
                    fs::write(&body_path, recorded).map_err(|error| {
                        format!("could not write {}: {error}", body_path.display())
                    })?;
                    format!("{digest}; stored appearance recorded for the C# login")
                }
            } else {
                digest
            }
        } else {
            String::new()
        };
        if appearance.is_empty() {
            Ok(format!("{}\n{capture}\n{proxy_report}", report.lines))
        } else {
            Ok(format!(
                "{}\n{appearance}\n{capture}\n{proxy_report}",
                report.lines
            ))
        }
    }
}

/// How long a server is left after its startup line before the `idle`
/// memory point. QR22 measured the Ferroan region two seconds after
/// initialization completed; the C# servers get the same wait.
const IDLE_SETTLE: Duration = Duration::from_secs(2);

/// Watch every server the grid started and take the `idle` point.
#[cfg(target_os = "linux")]
fn watch_grid(
    grid: &Grid,
    ferroan: bool,
    docker: bool,
) -> Result<std::sync::Arc<memory::Meter>, String> {
    let meter = memory::Meter::new();
    let home = require_started(&grid.home, "home region")?;
    // Host grid runs build the Ferroan servers with the dev profile; `live
    // memory` compares the release build.
    let rust = if docker { "ferroan" } else { "ferroan (debug)" };
    meter.watch(
        "region",
        if ferroan { rust } else { "csharp" },
        home.listen_pid,
    );
    meter.watch(
        "neighbour",
        "csharp",
        require_started(&grid.neighbour, "neighbour region")?.listen_pid,
    );
    meter.watch(
        "robust",
        "csharp",
        require_started(&grid.robust, "Robust")?.listen_pid,
    );
    if let Some(services) = &grid.rust_assets {
        meter.watch("robust", rust, services.listen_pid());
    }
    thread::sleep(IDLE_SETTLE);
    meter.point("idle")?;
    Ok(meter)
}

/// The command line a grid run was started with, for the job summary.
fn run_title(spec: &crate::live_args::RunSpec, docker: bool) -> String {
    let mut title = format!("live run {} grid", spec.scenario);
    if spec.ferroan_region {
        title.push_str(" --region ferroan");
    }
    if !spec.rust_services.is_empty() {
        title.push_str(&format!(" --rust {}", spec.rust_services.join(",")));
    }
    if let Some(flag) = spec.physics.flag() {
        title.push_str(&format!(" --physics {flag}"));
    }
    if !docker && (spec.ferroan_region || !spec.rust_services.is_empty()) {
        title.push_str(" (debug Ferroan builds)");
    }
    title
}

#[cfg(target_os = "linux")]
fn collect_diag(region: Option<u16>, robust: Option<u16>) -> String {
    let dir = live::diag_dir();
    if let Err(error) = fs::create_dir_all(&dir) {
        return format!("diag dir: {error}");
    }
    let mut notes = Vec::new();
    for (name, port) in [("region", region), ("robust", robust)] {
        let Some(port) = port else {
            continue;
        };
        let base = format!("http://127.0.0.1:{port}");
        match http_get_url(&base, "/diag") {
            Ok((200, body)) => {
                let path = dir.join(format!("{name}.txt"));
                match fs::write(&path, body) {
                    Ok(()) => notes.push(format!("{name} diag {}", path.display())),
                    Err(error) => notes.push(format!("{name} diag write: {error}")),
                }
            }
            Ok((code, _)) => notes.push(format!("{name} diag status {code}")),
            Err(error) => notes.push(format!("{name} diag failed: {error}")),
        }
    }
    if notes.is_empty() {
        "diag: no metrics listener".to_owned()
    } else {
        notes.join("; ")
    }
}

#[cfg(target_os = "linux")]
struct ProxyPaths {
    robust_private: PathBuf,
    robust_public: PathBuf,
    home: PathBuf,
    neighbour: PathBuf,
    /// The capture in front of the Rust presence listener (Q36g2), and only
    /// for a `--region ferroan --rust login` run. `None` on every other
    /// configuration, which is why `proxy_report` names it only when it is
    /// there and those runs' line is unchanged.
    presence: Option<PathBuf>,
}

#[cfg(target_os = "linux")]
struct BotReport {
    child: Option<ferroan_bot::scenario::child_view::Observation>,
    teleport: Option<ferroan_bot::scenario::child_teleport::ChildTeleport>,
    perm: Option<ferroan_bot::scenario::perm_deny::Trace>,
    lines: String,
    http: Vec<ferroan_capture::Record>,
}

#[cfg(target_os = "linux")]
fn capture_missing_presence(upstream: SocketAddr, root: &Path) -> Result<(), String> {
    let (addresses, proxy) = crate::live_proxy::Proxies::start(&[(
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        upstream,
        root.join("proxy-presence-missing.cap"),
    )])?;
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(login_probe::missing_presence(&format!(
            "http://{}",
            addresses[0]
        )));
    let finished = proxy.finish();
    match (result, finished) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Err(error), Err(cleanup)) => Err(format!("{error}; {cleanup}")),
    }
}

/// A bounded HTTP GET: five seconds to connect and to read, one megabyte of
/// response. `grid_smoke`'s grid-info probe (Q815) reads through it too.
#[cfg(target_os = "linux")]
pub(crate) fn http_get_url(base: &str, path: &str) -> Result<(u16, String), String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    let host = base
        .strip_prefix("http://")
        .ok_or_else(|| format!("status URL {base} is not http"))?
        .trim_end_matches('/');
    let address: SocketAddr = host
        .parse()
        .map_err(|_| format!("status URL {base} is not host:port"))?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))
        .map_err(|error| format!("could not connect to {address}: {error}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|error| format!("could not time out {address}: {error}"))?;
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("could not write to {address}: {error}"))?;
    let mut bytes = Vec::new();
    stream
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read from {address}: {error}"))?;
    if bytes.len() > 1024 * 1024 {
        return Err(format!("response from {address} exceeds 1 MiB"));
    }
    let text = String::from_utf8_lossy(&bytes);
    let (head, rest) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| format!("short response from {address}"))?;
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| format!("no status from {address}"))?;
    let status = status
        .parse::<u16>()
        .map_err(|_| format!("bad status from {address}"))?;
    let body = if let Some(length) = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())?
    }) {
        rest.get(..length)
            .ok_or_else(|| format!("short body from {address}"))?
            .to_owned()
    } else {
        rest.to_owned()
    };
    Ok((status, body))
}

#[cfg(target_os = "linux")]
async fn status_while_online(region: &str, metrics: &str) -> Result<String, String> {
    let (code, body) = http_get_url(region, "/simstatus")?;
    if code != 200 || body != "OK" {
        return Err(format!("simstatus during login: status {code}"));
    }
    let (code, body) = http_get_url(metrics, "/healthz")?;
    if code != 200 || body != "ok\n" {
        return Err(format!("healthz during login: status {code}"));
    }
    let (code, body) = http_get_url(metrics, "/metrics")?;
    if code != 200 || !body.contains("ferroan_region_root_agents 1\n") {
        return Err("metrics during login: root agents were not 1".to_owned());
    }
    Ok("status: /simstatus OK, /healthz ok, root agents 1".to_owned())
}

#[cfg(target_os = "linux")]
fn scrape_running(
    ferroan: bool,
    region: Option<u16>,
    robust: Option<u16>,
) -> Result<String, String> {
    let mut lines = Vec::new();
    if ferroan && let Some(port) = region {
        lines.push(scrape_one(
            "ferroan-region",
            port,
            "ferroan_region_registered",
        )?);
    }
    if let Some(port) = robust {
        lines.push(scrape_one(
            "ferroan-robust",
            port,
            "ferroan_robust_db_pool_connections",
        )?);
    }
    Ok(lines.join("\n"))
}

#[cfg(target_os = "linux")]
fn observe_smoke_logs(docker: bool, ferroan: bool, scenario: &str) -> Result<String, String> {
    let smoke = ferroan_bot::register::get(scenario).is_some_and(|row| row.smoke_logs);
    if !docker || !ferroan || !smoke || crate::docker::smoke_otlp().is_none() {
        return Ok(String::new());
    }
    let logs = crate::docker::container_logs(crate::docker::NAME_HOME)?;
    require_login_line(&logs, "docker logs")?;
    let compose = crate::docker::compose_region_logs()?;
    require_login_line(&compose, "docker compose logs")?;
    let loki = crate::docker::wait_loki_login()?;
    Ok(format!(
        "smoke logs: docker logs, compose logs, and loki ({loki})"
    ))
}

#[cfg(target_os = "linux")]
fn require_login_line(text: &str, source: &str) -> Result<(), String> {
    let login = text.contains("login accepted");
    let first = text.contains("first_name=Test");
    let last = text.contains("last_name=User");
    if login && first && last {
        return Ok(());
    }
    Err(format!(
        "{source} missing login evidence (login accepted={login}, first_name=Test={first}, last_name=User={last}, {} bytes)",
        text.len()
    ))
}

#[cfg(target_os = "linux")]
fn scrape_one(name: &str, port: u16, marker: &str) -> Result<String, String> {
    let (code, body) = http_get_url(&format!("http://127.0.0.1:{port}"), "/metrics")?;
    if code != 200 || !body.contains(marker) {
        return Err(format!("metrics scrape: {name} failed"));
    }
    println!("metrics scrape: {name} pass");
    Ok(format!("metrics scrape: {name} pass"))
}

/// How many login circuits a run performs, and so how many the estate
/// owner's appearance proof expects to find in the capture. The home region
/// logs in once; a second login follows whenever the row carries the login
/// probe and the arm can take a second one — the Ferroan arm always, and the
/// C# arm on a `Compare::Login` row, which is the only row that carries the
/// probe. Q833 widened the C# arm's second login, and the proof's count read
/// the `--rust avatar` flag and not the run, so a plain C# login run refused
/// the two circuits it had just been told to produce.
#[cfg(target_os = "linux")]
fn login_circuits(row: ferroan_bot::register::Scenario, ferroan: bool) -> usize {
    let second =
        row.login_probe && (ferroan || row.compare == ferroan_bot::register::Compare::Login);
    1 + usize::from(second)
}

#[cfg(target_os = "linux")]
fn rust_avatar_port(uri: Option<&str>) -> Result<u16, String> {
    let uri = uri.ok_or("the rust avatar service has no URI")?;
    let port = uri.rsplit_once(':').map(|(_, port)| port).unwrap_or(uri);
    port.parse::<u16>()
        .map_err(|_| format!("the rust avatar URI has no port: {uri}"))
}

#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn run_bot(
    scenario: &str,
    login_uri: &str,
    estate: &str,
    chat: &str,
    region_log: &Path,
    strict_logout: bool,
    // The physics selection travels inside the `online` tuple, because the
    // arrival comparison reads it to decide which axes the fixture's numbers
    // govern, and the hop's landing height reads it to decide which module the
    // neighbour region ran. It is one fact and not two, so `run_bot` takes it
    // once.
    online: (
        &str,
        &str,
        &Path,
        bool,
        login_probe::LoginLeg,
        crate::live_args::Physics,
    ),
    ledger: std::sync::Arc<ferroan_bot::session_ledger::SessionLedger>,
    status: Option<(&str, &str)>,
    after_login: Option<ferroan_bot::scenario::AfterLogin>,
    stored_visual_params: Option<&[u8]>,
    console: Option<(&str, &str, &str)>,
    // The scripted-object set `--scripted` named (Q895, row P4.20d3c), whose
    // scripts' fixed lines the bot waits for before the scenario runs.
    scripted: Option<&str>,
    // The second shirt the grid seeded for a first-hour walk (Q937 FIX 3): the
    // inventory item's id and the asset id stored on it, both chosen by this
    // run. `None` on every other scenario, which seeds nothing.
    seeded_shirt: Option<ferroan_bot::scenario::SeededShirt>,
) -> Result<BotReport, String> {
    let (private_uri, griduser_uri, directory, ferroan, leg, physics) = online;
    let neighbour_id = uuid::Uuid::parse_str(NEIGHBOUR_UUID)
        .map_err(|_| "the neighbour uuid is not a uuid".to_string())?;
    let mut harness = live::harness(
        login_uri,
        private_uri,
        griduser_uri,
        estate,
        chat,
        region_log,
    )?;
    // Q937 FIX 3: the seeded shirt's two ids, which the first hour's
    // `change-clothes` step wears in place of the item its own texture upload
    // made. The scenario the seed ran for is the scenario the bot reads it in,
    // so a run that seeded one and a run that seeded none cannot disagree.
    harness.shirt = seeded_shirt;
    // Q895: the set's witness entries — line, the object that owes it, and where
    // that object stands — which the witness below waits for before any scenario
    // runs, so an object whose script never started is reported as a failure of
    // the set-up and never as a result of the test.
    if let Some(name) = scripted {
        harness.scripted_witnesses = crate::scripted_objects::load(name)?.witnesses();
    }
    harness.require_logout_reply = strict_logout;
    harness.after_login = after_login;
    harness.stored_visual_params = stored_visual_params.map(|bytes| bytes.to_vec());
    harness.home_ferroan = ferroan;
    // Q808: the run's shared ledger. The bot records every login session
    // into it, and the post-run settles read it back so a leftover Presence
    // row is cleared at most once per user per run.
    harness.login_sessions = std::sync::Arc::clone(&ledger);
    let settle = login_probe::SettleContext {
        ledger: std::sync::Arc::clone(&harness.login_sessions),
        // Q974: the run directory holds the capture the presence calls went
        // through, so a settle that fails names them beside the state it saw.
        directory: Some(directory.to_path_buf()),
    };
    // Q482c: the Ferroan side's home leg is triggered through the region's
    // remote console; the C# side's probe module fires it on its own settle.
    harness.home_console = console.map(|(url, user, pass)| ferroan_bot::scenario::RegionConsole {
        url: url.to_owned(),
        user: user.to_owned(),
        pass: pass.to_owned(),
    });
    if ferroan_bot::register::get(scenario).is_some_and(|row| row.pass_metrics) {
        harness.metrics = status.map(|(_, metrics)| metrics.to_string());
    }
    // Pin9 BasicPhysicsScene.Simulate adds the avatar box height to the
    // 25 m PinHeadIsland peak. Under ubODE, five Pin9 hop pairs stored
    // resting centres of 26.032139–26.032417 m at the same destination.
    let hop_landing_z = if physics.is_basic() {
        25.0 + login_capture::NEIGHBOUR_AVATAR_HEIGHT + login_capture::NEIGHBOUR_PHYSICS_BOX_ADJUST
    } else {
        26.032
    };
    harness.neighbour = Some(ferroan_bot::scenario::Neighbour {
        hop_landing_z,
        region_id: neighbour_id,
        x: NEIGHBOUR_X,
        y: NEIGHBOUR_Y,
        home_x: HOME_X,
        home_y: HOME_Y,
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start tokio: {error}"))?;
    // Q895: the installed set's witness, run here and ahead of every dispatch
    // arm below rather than from `ferroan_bot::scenario::run`, reached once
    // per scenario of a selection. The three arms above the general path build
    // their own report and never
    // reach it at all. Outside the HTTP trace scope on purpose: the witness is the
    // set-up and not the scenario's evidence, and its login would otherwise be
    // recorded as though the scenario had made it.
    //
    // Once per *leg*, so twice for the one row that sets `row.login_probe`, and
    // that row is the one whose comparison counts logins, so the witness has to
    // stay out of the way of every observation that row makes. It does, by two
    // facts, both of them the witness's own (`tools/bot/src/scripted_objects.rs`):
    //
    // It logs in as the chat account and never as the estate owner, so nothing it
    // does is recorded against the principal the comparisons count.
    // `login_capture::verify_login_set_position` (`grid_capture.rs` 246-276) keeps
    // only the `setposition` records whose `UserID` is `live::ESTATE_OWNER` and
    // `avatars_capture::prove_owner_appearance` (`avatars_capture.rs` 1242-1247)
    // refuses a run whose owner circuits are not the `login_circuits` below
    // predicts; and the owner's stored position is the one the pin moves on every
    // arrival and logout (`ActivityDetector.cs` 90-91 and 120-122 at Pin10), so a
    // witness that logged the owner in left it standing at the witness's own feet
    // and the scenario's `enter(…, "last")` started there rather than where the
    // scenario means it to.
    //
    // And it runs *ahead* of the scenario in every leg, so nothing it does lands
    // between a leg's settle and the snapshot cut out of it: `snapshot_first_login`
    // and `snapshot_second_login` (`grid_capture.rs` 1699 and 1724) and
    // `snapshot_online_leg` (1688) hold the leg's own observation.
    // `docs/found/Q895.md` records the run that showed the refusal this replaced.
    let witnessed = if harness.scripted_witnesses.is_empty() {
        String::new()
    } else {
        let line = runtime.block_on(async {
            let http = ferroan_bot::login::http_client().map_err(|error| error.to_string())?;
            ferroan_bot::scripted_objects::witness(&http, &harness).await
        })?;
        format!("{line}\n")
    };
    if ferroan_bot::register::get(scenario)
        .is_some_and(|row| row.bot == ferroan_bot::register::Bot::ChildView)
    {
        let evidence = runtime.block_on(async {
            let observed =
                ferroan_bot::scenario::child_view::run(&harness, HOME_NAME, NEIGHBOUR_NAME).await?;
            login_probe::settle_services_after_run(
                private_uri,
                griduser_uri,
                live::ESTATE_OWNER,
                &settle,
            )
            .await?;
            login_probe::settle_services_after_run(
                private_uri,
                griduser_uri,
                live::CHAT_USER,
                &settle,
            )
            .await?;
            Ok::<_, String>(observed)
        })?;
        let lines = format!(
            "child view: home root walked and logged out; neighbour avatar {}, stored prim {}",
            evidence.avatar.is_some(),
            evidence.prim.is_some()
        );
        return Ok(BotReport {
            lines: format!("{witnessed}{lines}"),
            http: Vec::new(),
            child: Some(evidence),
            teleport: None,
            perm: None,
        });
    }
    if ferroan_bot::register::get(scenario)
        .is_some_and(|row| row.bot == ferroan_bot::register::Bot::ChildTeleport)
    {
        let seen = runtime.block_on(async {
            let seen =
                ferroan_bot::scenario::child_teleport::run(&harness, HOME_NAME, NEIGHBOUR_NAME)
                    .await?;
            login_probe::settle_services_after_run(
                private_uri,
                griduser_uri,
                live::ESTATE_OWNER,
                &settle,
            )
            .await?;
            login_probe::settle_services_after_run(
                private_uri,
                griduser_uri,
                live::CHAT_USER,
                &settle,
            )
            .await?;
            Ok::<_, String>(seen)
        })?;
        let lines = ferroan_bot::scenario::child_teleport::line(&seen)?;
        return Ok(BotReport {
            lines: format!("{witnessed}{lines}"),
            http: Vec::new(),
            child: None,
            teleport: Some(seen),
            perm: None,
        });
    }
    if ferroan_bot::register::get(scenario)
        .is_some_and(|row| row.bot == ferroan_bot::register::Bot::PermDeny)
    {
        let trace = runtime.block_on(async {
            let http = ferroan_bot::login::http_client().map_err(|e| e.to_string())?;
            let trace = ferroan_bot::scenario::perm_deny::observe(&http, &harness).await?;
            login_probe::settle_services_after_run(
                private_uri,
                griduser_uri,
                live::ESTATE_OWNER,
                &settle,
            )
            .await?;
            login_probe::settle_services_after_run(
                private_uri,
                griduser_uri,
                live::CHAT_USER,
                &settle,
            )
            .await?;
            Ok::<_, String>(trace)
        })?;
        let lines = trace.line.clone();
        return Ok(BotReport {
            lines: format!("{witnessed}{lines}"),
            http: Vec::new(),
            child: None,
            teleport: None,
            perm: Some(trace),
        });
    }
    let harness_ref = &harness;
    let lines = runtime.block_on(login_probe::run_scenarios(
        scenario,
        private_uri,
        griduser_uri,
        &settle,
        login_probe::SettleBound::Window(login_probe::SERVICE_DEADLINE),
        |selected| async move {
            let selected_row = ferroan_bot::register::get(selected);
            if selected_row.is_some_and(|row| row.bot == ferroan_bot::register::Bot::ParcelTiming) {
                harness_ref
                    .http_trace
                    .scope(ferroan_bot::scenario::parcel_timing(harness_ref))
                    .await
            } else if selected_row
                .is_some_and(|row| row.bot == ferroan_bot::register::Bot::ParcelProperties)
            {
                harness_ref
                    .http_trace
                    .scope(ferroan_bot::scenario::parcel_properties(harness_ref, true))
                    .await
            } else if selected_row
                .is_some_and(|row| row.bot == ferroan_bot::register::Bot::ParcelHide)
            {
                // The hide seed is installed at region start. The overlay
                // branch below would run for any other parcel seed.
                ferroan_bot::scenario::run(selected, harness_ref).await
            } else if selected_row
                .is_some_and(|row| row.bot == ferroan_bot::register::Bot::LocalTeleport)
            {
                // Q893. The two ban seeds are installed at region start, exactly
                // as the hide seed is, and the scripted store is installed beside
                // them by `--scripted local-teleport`. The overlay branch below
                // would run for both of them and assert a `ParcelOverlay` count
                // that was never measured against either seed.
                ferroan_bot::scenario::run(selected, harness_ref).await
            } else if let Some(seed) = ParcelSeed::scenario(selected) {
                let captures = harness_ref
                    .http_trace
                    .scope(ferroan_bot::scenario::parcel_overlays(
                        harness_ref,
                        seed.packets(),
                    ))
                    .await?;
                for (viewer, bytes) in ["owner", "member"].into_iter().zip(captures) {
                    fs::write(directory.join(format!("{selected}-{viewer}.bin")), bytes)
                        .map_err(|e| e.to_string())?;
                }
                Ok(format!(
                    "{selected}: both viewers received {} ParcelOverlay packets",
                    seed.packets()
                ))
            } else if ferroan_bot::register::get(scenario).is_some_and(|row| row.observe_login) {
                ferroan_bot::scenario::run_login_observed(harness_ref, |arrival| async move {
                    let mut line = login_probe::online(
                        private_uri,
                        griduser_uri,
                        directory,
                        ferroan,
                        arrival,
                        leg,
                        physics,
                    )
                    .await?;
                    if let Some((region, metrics)) = status {
                        line.push('\n');
                        line.push_str(&status_while_online(region, metrics).await?);
                    }
                    Ok(line)
                })
                .await
            } else {
                ferroan_bot::scenario::run(selected, harness_ref).await
            }
        },
    ))?;
    Ok(BotReport {
        child: None,
        teleport: None,
        perm: None,
        lines: format!("{witnessed}{lines}"),
        http: harness.http_trace.records(),
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn start_proxies(
    binds: &[(SocketAddr, SocketAddr, PathBuf)],
) -> Result<crate::live_proxy::Proxies, String> {
    crate::live_proxy::Proxies::start(binds).map(|(_, proxies)| proxies)
}

#[cfg(target_os = "linux")]
fn start_robust(
    root: &Path,
    public_port: u16,
    private_port: u16,
    passwords: &[String],
    services: ServiceUris<'_>,
    docker: bool,
) -> Result<Proc, String> {
    start_robust_at(
        root,
        public_port,
        private_port,
        passwords,
        ROBUST_BIND,
        None,
        services,
        docker,
    )
}

#[cfg(target_os = "linux")]
// Host and container launches share this list; splitting it would duplicate the ini.
#[allow(clippy::too_many_arguments)]
fn start_robust_at(
    root: &Path,
    public_port: u16,
    private_port: u16,
    passwords: &[String],
    bind: Ipv4Addr,
    console: Option<&fs::File>,
    services: ServiceUris<'_>,
    docker: bool,
) -> Result<Proc, String> {
    let binary = live::grid_server_binary();
    if !binary.is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    let database = root.join("robust.db");
    let library = live::library_path();
    let assets = live::asset_set_path();
    if !library.is_file() {
        return Err(format!("missing {}", library.display()));
    }
    if !assets.is_file() {
        return Err(format!("missing {}", assets.display()));
    }
    let ini = robust_ini(
        bind,
        public_port,
        private_port,
        database.to_str().ok_or("database path is not utf-8")?,
        library.to_str().ok_or("library path is not utf-8")?,
        assets.to_str().ok_or("asset set path is not utf-8")?,
        services,
    )?;
    let ini_path = root.join("robust.ini");
    live::write_secret(&ini_path, &ini)?;
    let empty = root.join("robust-empty");
    fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let log = root.join("robust.log");
    let ini_arg = ini_path.to_str().ok_or("robust ini path is not utf-8")?;
    let empty_arg = empty.to_str().ok_or("robust config path is not utf-8")?;
    let mut proc = if docker {
        // grid-start.sh cds to /app and passes --inifile. The harness ini is
        // the master file, so smoke runs the image's dotnet binary with the
        // same --inimaster arguments as the host GridServer.
        let workdir = binary
            .parent()
            .ok_or("the grid publish directory is missing")?;
        let args = vec![
            "/app/OpenSim.Server.GridServer.dll".to_string(),
            "--inimaster".to_string(),
            ini_arg.to_string(),
            "--inidirectory".to_string(),
            empty_arg.to_string(),
            "--console".to_string(),
            "basic".to_string(),
        ];
        let mounts = docker_mounts(crate::docker::NAME_ROBUST)?;
        let secrets: Vec<&str> = passwords.iter().map(String::as_str).collect();
        let attached = crate::docker::launch(crate::docker::LaunchRequest {
            name: crate::docker::NAME_ROBUST,
            image: crate::docker::CSHARP_GRID_IMAGE,
            entrypoint: Some("dotnet"),
            args: &args,
            workdir,
            log: &log,
            pipe_stdin: true,
            detach: false,
            mounts: &mounts,
            track: true,
            redact: &secrets,
        })?;
        proc_from_attached(attached, &log)?
    } else {
        spawn_proc_with_input(
            &binary,
            &[
                "--inimaster",
                ini_arg,
                "--inidirectory",
                empty_arg,
                "--console",
                "basic",
            ],
            binary.parent().unwrap_or(Path::new(".")),
            &log,
            true,
            console,
        )?
    };
    wait_log(
        &mut proc.child,
        &log,
        PROMPT,
        live::START_TIMEOUT,
        passwords,
    )?;
    live::require_listen(proc.listen_pid, bind, public_port)?;
    live::require_listen(proc.listen_pid, bind, private_port)?;
    Ok(proc)
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct AccountSeed<'a> {
    first: &'a str,
    last: &'a str,
    password: &'a str,
    email: &'a str,
    uuid: &'a str,
}

#[cfg(target_os = "linux")]
fn provision_account(
    proc: &mut Proc,
    account_uri: Option<&str>,
    auth_uri: Option<&str>,
    inventory_uri: Option<&str>,
    private_port: u16,
    user: AccountSeed<'_>,
    passwords: &[String],
) -> Result<(), String> {
    if let Some(uri) = account_uri {
        provision_remote_account(uri, auth_uri, inventory_uri, private_port, user)?;
        if live::log_contains(&proc.log, user.password)? {
            return Err("the Robust log contains a password".to_string());
        }
        return Ok(());
    }
    create_account(
        proc,
        user.first,
        user.last,
        user.password,
        user.email,
        user.uuid,
        passwords,
    )?;
    // The in-process account service's auth connector does not store the
    // password. The harness posts it to the Rust service after create user.
    if let Some(uri) = auth_uri {
        store_password(uri, user.uuid, user.password, user.first, user.last)?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn create_account(
    proc: &mut Proc,
    first: &str,
    last: &str,
    password: &str,
    email: &str,
    uuid: &str,
    passwords: &[String],
) -> Result<(), String> {
    let stdin = proc
        .stdin
        .as_mut()
        .ok_or("Robust was started without a console")?;
    // An empty model answer keeps the default appearance. The handler asks
    // when the argument is absent.
    let command = format!("create user {first} {last} {password} {email} {uuid}\n\n");
    use std::io::Write;
    stdin
        .write_all(command.as_bytes())
        .map_err(|error| format!("could not write the create user command: {error}"))?;
    stdin
        .flush()
        .map_err(|error| format!("could not write the create user command: {error}"))?;
    let needle = format!("Account {first} {last} {uuid} created successfully");
    wait_log(
        &mut proc.child,
        &proc.log,
        &needle,
        Duration::from_secs(60),
        passwords,
    )?;
    if live::log_contains(&proc.log, password)? {
        return Err("the Robust log contains a password".to_string());
    }
    Ok(())
}

/// The address a provisioning post goes to: the Rust service the `--rust` flag
/// names, or Robust's private port when it names none.
///
/// Both posts `provision_remote_account` makes use it, because each flag that
/// moves its service to `ferroan-robust` drops the connector that would
/// otherwise answer on Robust's private port: `--rust auth` drops the route to
/// `PasswordAuthenticationService` and `--rust inventory` drops
/// `XInventoryInConnector`. The Rust service binds the loopback address the
/// harness publishes, never `ROBUST_BIND`.
///
/// Since Q813b only the password post reaches the `Some` arm. The
/// `CREATEUSERINVENTORY` post is made on a run that named no Rust inventory
/// service, so its own argument is `None` there and this answers Robust's
/// private port; the authentication post still takes either arm, and the drive
/// test in `mod tests` witnesses both.
#[cfg(target_os = "linux")]
fn rust_service_address(uri: Option<&str>, private_port: u16) -> Result<SocketAddr, String> {
    match uri {
        Some(uri) => Ok(SocketAddr::from((
            Ipv4Addr::LOCALHOST,
            rust_service_port(uri)?,
        ))),
        None => Ok(SocketAddr::from((ROBUST_BIND, private_port))),
    }
}

/// The in-process `create user` command is registered by `UserAccountService`.
/// With the remote connector, the account row is `POST /accounts` and the
/// password is `POST /auth/plain`. The password stays on C# Robust unless
/// `--rust auth` points it at the Rust service.
///
/// The inventory skeleton is a third post only when no Rust inventory service
/// is named. Q813b gave `CreateUser` the inventory plugin, so a run whose
/// `[UserAccountService]` section carries `InventoryService` gets its
/// twenty-two folders from the account row itself: `assets::services_ini`
/// writes that key on the same flag — `--rust inventory` (Q28g) or `--rust
/// login` (Q36g2) — that sets `inventory_uri`, and `ferroan-robust` opens the
/// inventory service that flag names and hands the account service the handle
/// its router holds. A `CREATEUSERINVENTORY` post after it would answer the
/// pin's compact `False`, because `CreateUserInventoryLocked` sets `result`
/// false at 152 and true at 159 only when it created the root
/// (`XInventoryService.cs` 146-159), and the `True` check below would refuse
/// the run. With no Rust inventory service the account service has no handle
/// either, so the skeleton still has to be posted, to Robust's private port
/// where `XInventoryInConnector` answers it. The mounted login refuses an
/// empty skeleton (`LLLoginService.cs` 539–545) and either flag drops Robust's
/// `XInventoryInConnector`, so its private port no longer answers
/// `/xinventory`; both regions' `InventoryServerURI` is rewritten to the one
/// store, so the folder ids the login reply names are the ids the region
/// reads. None of these requests is written to a log.
#[cfg(target_os = "linux")]
fn provision_remote_account(
    account_uri: &str,
    auth_uri: Option<&str>,
    inventory_uri: Option<&str>,
    private_port: u16,
    user: AccountSeed<'_>,
) -> Result<(), String> {
    let AccountSeed {
        first,
        last,
        password,
        email,
        uuid,
    } = user;
    let account_port = rust_service_port(account_uri)?;
    let created = post_form(
        SocketAddr::from((Ipv4Addr::LOCALHOST, account_port)),
        "/accounts",
        &format!(
            "METHOD=createuser&ScopeID=00000000-0000-0000-0000-000000000000&FirstName={first}&LastName={last}&Password={password}&Email={email}&PrincipalID={uuid}"
        ),
    )?;
    if created.contains(password) {
        return Err("the account response contains a password".to_string());
    }
    if !created.contains(uuid) {
        return Err(format!("could not create account {first} {last}"));
    }
    let auth_address = rust_service_address(auth_uri, private_port)?;
    let auth = post_form(
        auth_address,
        "/auth/plain",
        &format!("METHOD=setpassword&PRINCIPAL={uuid}&PASSWORD={password}"),
    )?;
    if auth.contains(password) {
        return Err("the authentication response contains a password".to_string());
    }
    if !auth.contains("Success") {
        return Err(format!("could not store the password for {first} {last}"));
    }
    // The skeleton the account service made, or the one nobody made yet.
    // `services_ini` writes the `InventoryService` key on the same flag that
    // sets `inventory_uri`, so a run naming a Rust inventory service already
    // has its folders and a second creation answers the pin's compact `False`
    // (`XInventoryService.cs` 146-159), which the check below would refuse. A
    // run naming none has the account service with no handle either, so the
    // post still goes, to the one store left that can answer it.
    if inventory_uri.is_none() {
        let inventory_address = rust_service_address(inventory_uri, private_port)?;
        let inventory = post_form(
            inventory_address,
            "/xinventory",
            &format!("METHOD=CREATEUSERINVENTORY&PRINCIPAL={uuid}"),
        )?;
        if !inventory.contains("True") {
            return Err(format!("could not create inventory for {first} {last}"));
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn store_password(
    uri: &str,
    uuid: &str,
    password: &str,
    first: &str,
    last: &str,
) -> Result<(), String> {
    let auth = post_form(
        SocketAddr::from((Ipv4Addr::LOCALHOST, rust_service_port(uri)?)),
        "/auth/plain",
        &format!("METHOD=setpassword&PRINCIPAL={uuid}&PASSWORD={password}"),
    )?;
    if auth.contains(password) {
        return Err("the authentication response contains a password".to_string());
    }
    if !auth.contains("Success") {
        return Err(format!("could not store the password for {first} {last}"));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn rust_service_port(uri: &str) -> Result<u16, String> {
    let rest = uri
        .strip_prefix("http://127.0.0.1:")
        .ok_or("the service URL is not on 127.0.0.1")?;
    rest.parse::<u16>()
        .map_err(|_| "the service URL has no port".to_string())
}

/// The content type a provisioning form carries, and the one
/// `XInventoryServicesConnector`'s `MakePostDicRequest` posts with.
#[cfg(target_os = "linux")]
const FORM_CONTENT: &str = "application/x-www-form-urlencoded";

/// The content type an `AssetBase` document carries. Neither server reads it:
/// `AssetServerPostHandler.cs` 74 builds an `XmlSerializer` and 78 deserializes
/// the raw stream with it, and Ferroan's `/assets` route checks no header, so the
/// value is the one `fsasset_live.rs`'s own asset post already sends.
#[cfg(target_os = "linux")]
const XML_CONTENT: &str = "text/xml";

/// One provisioning post and the body of its reply, as bytes.
///
/// The reply is read through `hg_pair::read_capped` under
/// `live.provision-reply-bytes` rather than to the end of the stream: the
/// service on the other end is a server this harness started, but it is still
/// the only code between `read_to_end` and an allocation nobody bounded, and
/// a provisioning answer is a single document that either parses or does not.
/// The body is returned as bytes and not as text because the asset post's
/// request carries base64 of a binary document and the caller compares the
/// reply against `ferroan_services::asset::encode_string`'s own bytes.
///
/// Q937 generalized this from `post_form`, which kept the same three posts and
/// the same text answer; the split is on the return type alone.
#[cfg(target_os = "linux")]
fn post_bytes(
    address: SocketAddr,
    path: &str,
    content_type: &str,
    body: &[u8],
) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(10))
        .map_err(|error| format!("could not connect to {address}: {error}"))?;
    // OutboundUrlFilter sets NoDelay before connect. This socket exists only
    // after connect; the request write below sees the option.
    stream
        .set_nodelay(true)
        .map_err(|error| format!("could not set TCP_NODELAY: {error}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .map_err(|error| format!("could not set the read timeout: {error}"))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|error| format!("could not set the write timeout: {error}"))?;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("could not write {path}: {error}"))?;
    stream
        .write_all(body)
        .map_err(|error| format!("could not write {path}: {error}"))?;
    let raw = hg_pair::read_capped(
        &mut stream,
        PROVISION_REPLY_BYTES,
        ferroan_diag::LIVE_PROVISION_REPLY_BYTES,
        &format!("{path} reply"),
    )?;
    let Some(split) = raw.windows(4).position(|window| window == b"\r\n\r\n") else {
        return Err(format!("{path} returned no HTTP body"));
    };
    let headers = String::from_utf8_lossy(&raw[..split]);
    let status = headers.lines().next().unwrap_or("");
    if !status.starts_with("HTTP/1.1 200") && !status.starts_with("HTTP/1.0 200") {
        return Err(format!("{path} returned {status}"));
    }
    Ok(raw[split + 4..].to_vec())
}

#[cfg(target_os = "linux")]
fn post_form(address: SocketAddr, path: &str, body: &str) -> Result<String, String> {
    let reply = post_bytes(address, path, FORM_CONTENT, body.as_bytes())?;
    Ok(String::from_utf8_lossy(&reply).into_owned())
}

/// The bound one provisioning reply read is charged against
/// (`docs/limits/live.provision-reply-bytes.md`): the same 1 MiB the hypergrid
/// probe reply carries, read through the same capped reader.
#[cfg(target_os = "linux")]
const PROVISION_REPLY_BYTES: u64 = 1024 * 1024;

/// `ServerUtils.BuildQueryString` for a flat dictionary (`ServerUtils.cs`
/// 355-413): every key and every value through `UrlEncode`, joined with `&`,
/// and a value that is empty written as the bare term — the one place the pin
/// drops the `=` — because both readers turn a bare term back into `string.
/// Empty` (`ServerUtils.ParseQueryString` 293-353 and
/// `ferroan_http::parse_query`). `ferroan_http::url_encode` is the pin's
/// `HttpUtility.UrlEncode`, so a description carrying a space or an `&` goes
/// out the way the connector's own post would send it.
#[cfg(target_os = "linux")]
fn form(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(key, value)| {
            let key = ferroan_http::url_encode(key);
            if value.is_empty() {
                key
            } else {
                format!("{key}={}", ferroan_http::url_encode(value))
            }
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// The text of one element's content, `None` when the element is absent. Used
/// on the two replies a provisioning post answers: `<string>` for the asset
/// service's id and the six fields of a `<folder>`.
#[cfg(target_os = "linux")]
fn xml_text_of<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let start = text.find(&open)? + open.len();
    let close = format!("</{name}>");
    let end = text[start..].find(&close)? + start;
    Some(&text[start..end])
}

/// The content of one element with attributes, `None` when it is absent. The
/// in-connector's `BuildXmlResponse` writes a nested dictionary as the element
/// of its key with a `type="List"` attribute (`ServerUtils.cs`), so a folder
/// reply is `<folder type="List">…</folder>` and not `<folder>…</folder>`.
#[cfg(target_os = "linux")]
fn xml_element_of<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let start = text.find(&open)? + open.len();
    let after = text[start..].find('>')? + start + 1;
    let close = format!("</{name}>");
    let end = text[after..].find(&close)? + after;
    Some(&text[after..end])
}

/// The first `limit` characters of a reply, for an error message. A
/// provisioning answer is bounded at [`PROVISION_REPLY_BYTES`], which is a
/// fine bound on an allocation and a poor one on a line of a run log.
#[cfg(target_os = "linux")]
fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

// Q937 FIX 3: the second shirt. The first hour's `change-clothes` step used to
// wear an item the walk had itself uploaded as a texture, which proves only
// that the region copies whatever asset id the item carries
// (`AvatarFactoryModule.cs` 966-970) and not that it copies the *wearable*
// one. The fix seeds a real clothing item before the walker logs in and the
// step wears that instead.

/// The pin's clothing document the seeded asset is built from: the file
/// `ClothingAssetSet.xml`'s `Shirt` section names, and the document
/// `DefaultAssetLoader` stores as asset
/// `00000000-38f9-1111-024e-222222111110` — the asset the new avatar already
/// wears (`UserAccountService.cs` 931). Read out of the reference checkout at
/// run time and not committed, so the fixture is generated at the pin the row
/// uses and no duplicate of a pin file has to be kept in step with it.
#[cfg(target_os = "linux")]
const SHIRT_DOCUMENT_PATH: &str =
    "Source/OpenSim.Services.InventoryService/AppData/assets/ClothingAssetSet/newshirt.dat";

/// The bound one read of that file is charged against
/// (`docs/limits/live.shirt-document-bytes.md`).
#[cfg(target_os = "linux")]
const SHIRT_DOCUMENT_BYTES: u64 = 64 * 1024;

/// The line the document opens with, and the reason the read is checked rather
/// than trusted: `LLWearable version 22` is what the region decodes, and a
/// clone whose first line is anything else would be posted and stored as an
/// asset nothing can wear.
#[cfg(target_os = "linux")]
const SHIRT_DOCUMENT_HEADER: &str = "LLWearable version 22";

/// The name the seeded document, its asset and its inventory item all carry.
/// The pin's file names itself `New Shirt` on its second line; the brief's
/// "another name line" is that line, and changing it is what makes the seeded
/// asset's bytes differ from the one the avatar already wears.
#[cfg(target_os = "linux")]
const SHIRT_NAME: &str = "Q937 Second Shirt";

/// The parameters block header the seeded document's one changed value sits
/// under. `781` is the pin's first parameter (the tummy thickness); the seeded
/// document gives it `.5` where the file gives `.78`, which is the brief's
/// "one other parameter value".
#[cfg(target_os = "linux")]
const SHIRT_PARAMETERS: &str = "parameters ";

/// The key of that one parameter.
#[cfg(target_os = "linux")]
const SHIRT_PARAMETER: &str = "781";

/// The value the seeded document gives it, where the pin's file gives `.78`.
#[cfg(target_os = "linux")]
const SHIRT_PARAMETER_VALUE: &str = ".5";

/// The seeded asset's `Description`. Nothing this step does reads it; the pin's
/// own `cross` belongs to the fsasset rows this module's other posts write.
#[cfg(target_os = "linux")]
const SHIRT_ASSET_DESCRIPTION: &str = "seeded by the first-hour walk";

/// `AssetType.Clothing`. The asset service stores it and answers with the id;
/// nothing here reads it back, and the item's own `AssetType` is what the
/// region's copy of the pair is checked against on the bot side.
#[cfg(target_os = "linux")]
const SHIRT_ASSET_TYPE: i8 = 5;

/// The seeded asset's `Flags`, spelled `AssetFlags.Normal` and not `0`. The
/// pin's `XmlSerializer` reads a `[Flags]` enum by name and by no other form, in
/// either direction: a body carrying `<Flags>0</Flags>` throws
/// `InvalidOperationException: Instance validation error: '0' is not a valid
/// value for global::OpenSim.Framework.AssetFlags`, and writing a bit with no
/// name back throws the same from `XmlCustomFormatter.FromEnum`, which is the
/// write half TB1 records. The committed witness is
/// `fixtures/asset/asset/texture.xml`, the body `tools/asset-oracle` got from
/// Tranquillity's own `ServerUtils.SerializeResult` at Pin10, whose manifest
/// case records `"flags": 0` beside that text.
///
/// The first live run of this seed posted the number and Robust answered
/// `400 BadRequest` on both legs, out of the `catch` around `xs.Deserialize` at
/// `AssetServerPostHandler.cs` 78-84, which logs nothing. The probe under
/// `.scratch/probe-asset-xml/` isolated the field by swapping it alone in the
/// pin's own fixture body: the number threw, the name read back
/// `Flags Normal = 0` with the document's 597 bytes, the seeded id and `Type 5`.
#[cfg(target_os = "linux")]
const SHIRT_ASSET_FLAGS: &str = "Normal";

/// `FolderType.Clothing`, asked for by `GETFOLDERFORTYPE` and not guessed.
/// Both servers create it with this type and the pin's name:
/// `EnsureSystemFolder(principalID, rootFolder.ID, sysFolders,
/// FolderType.Clothing, "Clothing")` at `XInventoryService.cs` 177 on the C#
/// side, and the `(5, "Clothing")` entry of `SYSTEM_FOLDERS` in
/// `crates/ferroan-services/src/inventory/service.rs` on the Rust one.
#[cfg(target_os = "linux")]
const FOLDER_CLOTHING: i32 = 5;

/// The name both servers give that folder, checked against the reply so a
/// wrong guess cannot file a wearable somewhere the avatar's shirt slot is
/// never looked for.
#[cfg(target_os = "linux")]
const FOLDER_CLOTHING_NAME: &str = "Clothing";

/// `InventoryType.Wearable`, the inventory type a wearable item carries.
#[cfg(target_os = "linux")]
const SHIRT_INV_TYPE: i32 = 18;

/// `WearableType.Shirt` (4), the `Flags` the pin puts on the new avatar's shirt
/// (`UserAccountService.cs` 942) and the slot the bot's wearer check reads.
#[cfg(target_os = "linux")]
const SHIRT_WORN_FLAGS: u32 = 4;

/// `PermissionMask.All` (`Util.cs` 54-91: `0x8e000`, and the comment there
/// records that `All` does not contain `Export`). The pin's default shirt sets
/// all five permission fields to it (`UserAccountService.cs` 937-941).
#[cfg(target_os = "linux")]
const PERMISSION_ALL: u32 = 0x0008_e000;

/// The seeded item's `CreationDate`, in the seconds `int.Parse` reads it as.
/// The pin's `InventoryItemBase` initialises `m_creationDate` to
/// `(int)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalSeconds`
/// (`InventoryItemBase.cs` 391) and `CreateDefaultAppearanceEntries` never
/// assigns it, so the pin's own shirt carries the second it was built. Unix
/// seconds fit an i32 until 2038, which is what the field's own width already
/// promises.
#[cfg(target_os = "linux")]
fn shirt_creation_date() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

/// The `ADDITEM` body for the seeded shirt: the pin's 23 terms in
/// `XInventoryServicesConnector.AddItem`'s order (413-446), with the values
/// `UserAccountService.CreateDefaultAppearanceEntries`'s own shirt carries
/// (930-943) — the five permissions at `PermissionMask.All`, `Flags` at
/// `WearableType.Shirt`, `CreatorId` the owner, no group. The item's `Name`,
/// `Description` and `CreatorData` are the three the pin's shirt leaves at
/// their defaults: the description and the creator data ride as bare terms
/// because `AddItem` writes `??= string.Empty` for them, and a bare term is
/// what both readers turn back into the empty string.
#[cfg(target_os = "linux")]
fn seeded_shirt_form(owner: &str, folder: &str, item: &str, asset: &str) -> String {
    let nil = uuid::Uuid::nil().to_string();
    let all = PERMISSION_ALL.to_string();
    let created = shirt_creation_date();
    form(&[
        ("METHOD", "ADDITEM"),
        ("AssetID", asset),
        ("AssetType", &SHIRT_ASSET_TYPE.to_string()),
        ("Name", SHIRT_NAME),
        ("Owner", owner),
        ("ID", item),
        ("InvType", &SHIRT_INV_TYPE.to_string()),
        ("Folder", folder),
        ("CreatorId", owner),
        ("CreatorData", ""),
        ("Description", ""),
        ("NextPermissions", &all),
        ("CurrentPermissions", &all),
        ("BasePermissions", &all),
        ("EveryOnePermissions", &all),
        ("GroupPermissions", &all),
        ("GroupID", &nil),
        ("GroupOwned", "False"),
        ("SalePrice", "0"),
        ("SaleType", "0"),
        ("Flags", &SHIRT_WORN_FLAGS.to_string()),
        ("CreationDate", &created),
        ("ExperienceID", &nil),
    ])
}

/// The `POST /assets` body for the seeded shirt: the pin's document under an id
/// this run chose, with the name, description, type and flag of the constants
/// above. Split out of [`seed_second_shirt`] so that the test reading the body
/// against the pin's own fixture reads the same expression the run does, and
/// not a second copy of the argument list beside it.
#[cfg(target_os = "linux")]
fn seeded_shirt_asset_body(id: &str, document: &[u8]) -> Vec<u8> {
    crate::fsasset_live::asset_xml(
        id,
        SHIRT_NAME,
        SHIRT_ASSET_DESCRIPTION,
        SHIRT_ASSET_TYPE,
        SHIRT_ASSET_FLAGS,
        document,
    )
}

/// The pin's `newshirt.dat` read at run time and changed in two lines: the
/// name line and one parameter value. Both changes are load-bearing and the
/// function refuses the file rather than posting something it did not read.
#[cfg(target_os = "linux")]
fn second_shirt_bytes() -> Result<Vec<u8>, String> {
    let path = live::source_dir().join(SHIRT_DOCUMENT_PATH);
    let file = fs::File::open(&path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let source = hg_pair::read_capped(
        file,
        SHIRT_DOCUMENT_BYTES,
        ferroan_diag::LIVE_SHIRT_DOCUMENT_BYTES,
        "the pin's newshirt.dat",
    )?;
    let document = second_shirt_document(&source)?;
    // Both figures, because they differ and the difference is the seed's own
    // work: the name line grows and the first parameter's value shrinks, and
    // every other byte is the file's. A line carrying one of the two
    // unlabelled reads as a claim about the file it was read from.
    println!(
        "live: second shirt document from {}, {} source bytes and {} posted bytes",
        path.display(),
        source.len(),
        document.len()
    );
    Ok(document)
}

/// The two-line change itself, split on CRLF so the file's line endings and its
/// final terminator survive the round trip. A document that does not open with
/// the pin's header, that declares no parameters, or whose first parameter is
/// not the one being changed is refused by name: the posted bytes are the only
/// copy of it, and an asset the region cannot decode is a failure the run would
/// only find at the end of the walk.
#[cfg(target_os = "linux")]
fn second_shirt_document(source: &[u8]) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(source)
        .map_err(|_| "the pin's newshirt.dat is not utf-8".to_string())?;
    let mut lines: Vec<String> = text.split("\r\n").map(str::to_owned).collect();
    if lines.first().map(String::as_str) != Some(SHIRT_DOCUMENT_HEADER) {
        return Err(format!(
            "the pin's newshirt.dat does not open with `{SHIRT_DOCUMENT_HEADER}` but with `{}`",
            lines.first().map(String::as_str).unwrap_or("nothing")
        ));
    }
    if lines.len() < 2 {
        return Err("the pin's newshirt.dat carries no name line".to_string());
    }
    lines[1] = SHIRT_NAME.to_owned();
    let Some(index) = lines
        .iter()
        .position(|line| line.starts_with(SHIRT_PARAMETERS))
    else {
        return Err(format!(
            "the pin's newshirt.dat declares no `{}` block",
            SHIRT_PARAMETERS.trim_end()
        ));
    };
    let count: usize = lines[index][SHIRT_PARAMETERS.len()..]
        .trim()
        .parse()
        .map_err(|_| {
            format!(
                "the parameters count `{}` of the pin's newshirt.dat does not parse",
                lines[index]
            )
        })?;
    let first = index + 1;
    // `saturating_add`, because the count comes out of a file: a `parameters` line
    // naming `usize::MAX` parses, and `first + count` would then overflow a bound
    // that is supposed to be refusing it. The overflow-checks profile would turn
    // that into a panic in the middle of a live run's provisioning.
    let block_end = first.saturating_add(count);
    if count == 0 || block_end > lines.len() {
        return Err(format!(
            "the parameters block of the pin's newshirt.dat names {count} parameters and the document carries {} lines after it",
            lines.len().saturating_sub(first)
        ));
    }
    let (key, _) = lines[first].split_once(' ').ok_or_else(|| {
        format!(
            "the first parameter line `{}` of the pin's newshirt.dat carries no value",
            lines[first]
        )
    })?;
    if key != SHIRT_PARAMETER {
        return Err(format!(
            "the pin's first parameter is `{key}` and not `{SHIRT_PARAMETER}`, so the seeded document would change the wrong value"
        ));
    }
    lines[first] = format!("{key} {SHIRT_PARAMETER_VALUE}");
    Ok(lines.join("\r\n").into_bytes())
}

/// The walker's Clothing folder, asked of the inventory service and not
/// guessed: `GETFOLDERFORTYPE&PRINCIPAL=<walker>&TYPE=5` answers
/// `EncodeFolder`'s six fields, and the reply is checked for the type and the
/// name it was asked about before its `ID` is read. The parse is
/// [`folder_reply`]'s, so a test can drive its seven refusals without a socket.
#[cfg(target_os = "linux")]
fn clothing_folder(
    inventory_uri: Option<&str>,
    private_port: u16,
    owner: &str,
) -> Result<uuid::Uuid, String> {
    let address = rust_service_address(inventory_uri, private_port)?;
    let reply = post_form(
        address,
        "/xinventory",
        &form(&[
            ("METHOD", "GETFOLDERFORTYPE"),
            ("PRINCIPAL", owner),
            ("TYPE", &FOLDER_CLOTHING.to_string()),
        ]),
    )?;
    folder_reply(&reply)
}

/// One `GETFOLDERFORTYPE` reply parsed into the folder it names, split out of
/// [`clothing_folder`] for the reason [`seeded_shirt_asset_body`] is split out
/// of [`seed_second_shirt`]: a test reads the expression the run does and not a
/// second copy of it beside a socket.
///
/// Every interpolation a refusal makes goes through [`clip`]. The reply is
/// bounded at [`PROVISION_REPLY_BYTES`] on the read, which `clip`'s own doc
/// calls "a fine bound on an allocation and a poor one on a line of a run log",
/// and six of the seven refusals here had been carrying the whole of it -- a
/// service answering a large folder element turned one refusal into a
/// multi-hundred-kilobyte line and a second copy of the body in memory. The
/// element's own fields take the same clip for the same reason: a long `<Type>`,
/// `<Name>` or `<ID>` is as long a token as a long element. The wrong-`<Type>`
/// and wrong-`<Name>` refusals therefore clip both, and the `<ID>` that is not
/// uuid text clips the field in place of the element, because it names that field
/// back and not the element.
#[cfg(target_os = "linux")]
fn folder_reply(reply: &str) -> Result<uuid::Uuid, String> {
    let element = xml_element_of(reply, "folder").ok_or_else(|| {
        format!(
            "the folder reply carries no <folder> element: {}",
            clip(reply, 240)
        )
    })?;
    let kind = xml_text_of(element, "Type")
        .ok_or_else(|| format!("the folder reply carries no Type: {}", clip(element, 240)))?;
    if kind != FOLDER_CLOTHING.to_string() {
        return Err(format!(
            "the folder reply is type {} and not type {FOLDER_CLOTHING}: {}",
            clip(kind, 240),
            clip(element, 240)
        ));
    }
    let name = xml_text_of(element, "Name")
        .ok_or_else(|| format!("the folder reply carries no Name: {}", clip(element, 240)))?;
    if name != FOLDER_CLOTHING_NAME {
        return Err(format!(
            "the folder reply is named `{}` and not `{FOLDER_CLOTHING_NAME}`: {}",
            clip(name, 240),
            clip(element, 240)
        ));
    }
    let id = xml_text_of(element, "ID")
        .ok_or_else(|| format!("the folder reply carries no ID: {}", clip(element, 240)))?;
    uuid::Uuid::parse_str(id).map_err(|error| {
        format!(
            "the folder reply's ID `{}` is not uuid text: {error}",
            clip(id, 240)
        )
    })
}

/// Seed the second shirt the first hour's `change-clothes` step wears: the
/// asset first and the item on it second, each under an id this run chose, each
/// checked against the service's own answer, and a failure returned as the
/// run's error rather than left for the walk to find.
///
/// The asset is `POST /assets` of the pin's document with its name line and one
/// parameter value changed, and the answer is the `<string>` naming the id
/// (`AssetServerPostHandler.cs` 106-112, `AssetService.Store` 170-189) — checked
/// by reading that element and not by comparing whole documents, because the
/// two servers write the declaration with writers of their own. The item is
/// `METHOD=ADDITEM` under the id, in the folder the service was asked for,
/// carrying that asset, and the answer is `BoolResult(true)`'s `<RESULT>True`.
///
/// Both posts take `rust_service_address`, so the pair lands in whichever store
/// the run's own ini names: Robust's private port where `AssetServiceConnector`
/// and `XInventoryInConnector` answer, or the Rust service where a `--rust`
/// flag moved it. Both run before any region starts and before the walker logs
/// in, so the account's own default shirt is already in the Clothing folder and
/// the seeded item is the second one in it.
#[cfg(target_os = "linux")]
fn seed_second_shirt(
    asset_uri: Option<&str>,
    inventory_uri: Option<&str>,
    private_port: u16,
    owner: &str,
) -> Result<ferroan_bot::scenario::SeededShirt, String> {
    let asset = uuid::Uuid::new_v4();
    let item = uuid::Uuid::new_v4();
    let asset_text = asset.to_string();
    let item_text = item.to_string();
    let document = second_shirt_bytes()?;
    let posted = seeded_shirt_asset_body(&asset_text, &document);
    let stored = post_bytes(
        rust_service_address(asset_uri, private_port)?,
        "/assets",
        XML_CONTENT,
        &posted,
    )?;
    let stored_text = String::from_utf8_lossy(&stored);
    match xml_text_of(&stored_text, "string") {
        Some(text) if text == asset_text => {}
        returned => {
            return Err(format!(
                "the asset service did not name the asset it stored: the answer carries `{}` and not `{asset_text}`",
                returned.map_or_else(|| clip(&stored_text, 240), str::to_owned)
            ));
        }
    }
    let folder = clothing_folder(inventory_uri, private_port, owner)?;
    let folder_text = folder.to_string();
    let added = post_form(
        rust_service_address(inventory_uri, private_port)?,
        "/xinventory",
        &seeded_shirt_form(owner, &folder_text, &item_text, &asset_text),
    )?;
    if !added.contains("<RESULT>True</RESULT>") {
        return Err(format!(
            "the inventory service did not add the second shirt's item {item_text} to the Clothing folder {folder_text}: it answered `{}`",
            clip(&added, 240)
        ));
    }
    println!(
        "live: seeded the second shirt, asset {asset_text} and item {item_text} in folder {folder_text}"
    );
    Ok(ferroan_bot::scenario::SeededShirt { item, asset })
}

fn in_process_user_account(log: &str) -> bool {
    log.contains("UserAccountServiceConnector loaded successfully")
        || log.contains("[USER ACCOUNT SERVICE]")
}

/// The server connector class is not a substring of the client class name.
fn in_process_connector(log: &str, connector: &str) -> bool {
    log.contains(&format!("{connector} loaded successfully"))
}

/// The server connector name is not a substring of the client class
/// `AvatarServicesConnector`.
fn in_process_avatar(log: &str) -> bool {
    log.contains("AvatarServiceConnector loaded successfully")
}

#[cfg(target_os = "linux")]
fn copy_sqlite_fixture(name: &str, dest: &Path) -> Result<(), String> {
    let fixture = crate::repo_root().join(format!("fixtures/db/sqlite/{name}"));
    if !fixture.is_file() {
        return Err(format!("missing {}", fixture.display()));
    }
    fs::copy(&fixture, dest).map(|_| ()).map_err(|error| {
        format!(
            "could not copy {} to {}: {error}",
            fixture.display(),
            dest.display()
        )
    })
}

/// The grid-service probe of a `--rust grid` run (Q29f), taken while both
/// regions are still up.
///
/// The regions registered with the Rust service — `Grid.ini`'s
/// `NetworkConnector` posts the C# regions' registrations to
/// `{GridServerURI}/grid`, and the Ferroan region reads the same key — so the
/// probe reads the topology back through `/grid` and holds the three answers
/// the row names to the pin's own algorithms: `GetNeighbours`
/// (`GridService.cs` 446–480) queries the box `posX-1 .. posX+sizeX+1` over
/// the store and drops the queried region and every `Hyperlink` row;
/// `GetRegionByName` (527–533) hands the name to `GetRegionByURI`
/// (535–586), whose local branch takes it through `GetSpecific` (553). The
/// run this probe serves starts `ferroan-robust` on the Null region store —
/// no database, the registrations living in the Rust process — so the case
/// the name lookup must fold is the pin's Null provider's:
/// `NullRegionData.cs` 67–82, whose line 76 compares with
/// `StringComparison.InvariantCultureIgnoreCase`. The compare's MySQL store
/// folds case through the column's collation rather than through C#
/// (`MySQLRegionData.cs` 84–103, its `where` clause at 86). `GetRegionRange`
/// (726–740) snaps both corners down to multiples of `Constants.RegionSize`
/// and lets the store widen its start by `Constants.MaximumRegionSize`. The
/// wide box must hold both regions and the box that snaps between them must
/// hold the home alone, so an implementation that ignores a corner, forgets
/// the widening or keeps the queried region answers a different list.
///
/// The byte-for-byte equality with the pinned connector over copies of one
/// store is `cargo xtask live compare grid --db mysql`'s job
/// (`grid_compare.rs`); this probe is the wiring evidence in a real run, with
/// the real registrations both region kinds wrote.
#[cfg(target_os = "linux")]
fn grid_service_note(grid_uri: Option<&str>) -> Result<Option<String>, String> {
    let Some(uri) = grid_uri else {
        return Ok(None);
    };
    let port = uri
        .rsplit_once(':')
        .map(|(_, port)| port)
        .unwrap_or(uri)
        .parse::<u16>()
        .map_err(|_| format!("the rust grid URI has no port: {uri}"))?;
    let post = |body: &str| -> Result<String, String> {
        let reply = crate::form_compare::post_form(port, "/grid", body)?;
        if reply.status != 200 || reply.content_type != "application/xml" {
            return Err(format!(
                "grid probe {body}: status {}, content type {}",
                reply.status, reply.content_type
            ));
        }
        Ok(reply.body)
    };
    let check = |body: &str, want: &str, forbid: Option<&str>, what: &str| -> Result<(), String> {
        if !body.contains(want) {
            return Err(format!(
                "grid probe {what}: the answer lacks {want}: {}",
                crate::form_compare::clip(body)
            ));
        }
        if let Some(forbid) = forbid
            && body.contains(forbid)
        {
            return Err(format!(
                "grid probe {what}: the answer carries {forbid}: {}",
                crate::form_compare::clip(body)
            ));
        }
        Ok(())
    };
    let null_document = "<result>null</result>";
    // The two registrations, read back by id.
    let home = post(&format!(
        "METHOD=get_region_by_uuid&REGIONID={}",
        live::REGION_UUID
    ))?;
    check(
        &home,
        &format!("<uuid>{}</uuid>", live::REGION_UUID),
        None,
        "the home region read back by id",
    )?;
    check(
        &home,
        &format!("<regionName>{HOME_NAME}</regionName>"),
        None,
        "the home region name",
    )?;
    let neighbour = post(&format!(
        "METHOD=get_region_by_uuid&REGIONID={NEIGHBOUR_UUID}"
    ))?;
    check(
        &neighbour,
        &format!("<uuid>{NEIGHBOUR_UUID}</uuid>"),
        None,
        "the neighbour region read back by id",
    )?;
    check(
        &neighbour,
        &format!("<regionName>{NEIGHBOUR_NAME}</regionName>"),
        None,
        "the neighbour region name",
    )?;
    // The map-block range boxes come from the stored coordinates, so the
    // probe holds to the pin's metres whatever the run's location is.
    let home_x = xml_int(&home, "locX").ok_or("the home row has no locX")?;
    let home_y = xml_int(&home, "locY").ok_or("the home row has no locY")?;
    let neighbour_x = xml_int(&neighbour, "locX").ok_or("the neighbour row has no locX")?;
    let neighbour_y = xml_int(&neighbour, "locY").ok_or("the neighbour row has no locY")?;
    let east = shifted(home_x, 256, "one region east")?;
    if neighbour_x != east || neighbour_y != home_y {
        return Err(format!(
            "grid probe: the regions are not one region east of each other: home {home_x},{home_y} neighbour {neighbour_x},{neighbour_y}"
        ));
    }
    // The neighbours: the queried region is inside its own box, and the only
    // other row is its sibling.
    let neighbours_home = post(&format!(
        "METHOD=get_neighbours&REGIONID={}",
        live::REGION_UUID
    ))?;
    check(
        &neighbours_home,
        NEIGHBOUR_UUID,
        Some(live::REGION_UUID),
        "the home neighbours",
    )?;
    let neighbours_other = post(&format!("METHOD=get_neighbours&REGIONID={NEIGHBOUR_UUID}"))?;
    check(
        &neighbours_other,
        live::REGION_UUID,
        Some(NEIGHBOUR_UUID),
        "the neighbour's neighbours",
    )?;
    // The name lookups: the exact name, another case, the sibling and a miss.
    let by_name = post("METHOD=get_region_by_name&NAME=Ferroan%20Test")?;
    check(&by_name, live::REGION_UUID, None, "the home region by name")?;
    let by_lower_name = post("METHOD=get_region_by_name&NAME=ferroan%20test")?;
    check(
        &by_lower_name,
        live::REGION_UUID,
        None,
        "the home region by name in another case",
    )?;
    let by_sibling_name = post("METHOD=get_region_by_name&NAME=Ferroan%20Neighbour")?;
    check(
        &by_sibling_name,
        NEIGHBOUR_UUID,
        None,
        "the neighbour region by name",
    )?;
    let by_miss_name = post("METHOD=get_region_by_name&NAME=No%20Such%20Region")?;
    if !by_miss_name.contains(null_document) {
        return Err(format!(
            "grid probe: a name that matches nothing did not answer the null document: {}",
            crate::form_compare::clip(&by_miss_name)
        ));
    }
    // The map-block range: a box around both regions and one that snaps
    // between them.
    let wide = post(&format!(
        "METHOD=get_region_range&XMIN={}&XMAX={}&YMIN={}&YMAX={}",
        shifted(home_x, -512, "the wide box's west corner")?,
        shifted(neighbour_x, 512, "the wide box's east corner")?,
        shifted(home_y, -512, "the wide box's south corner")?,
        shifted(home_y, 512, "the wide box's north corner")?
    ))?;
    check(&wide, NEIGHBOUR_UUID, None, "the wide range box")?;
    check(
        &wide,
        live::REGION_UUID,
        None,
        "the wide range box holds the home",
    )?;
    let narrow = post(&format!(
        "METHOD=get_region_range&XMIN={}&XMAX={}&YMIN={}&YMAX={}",
        shifted(home_x, -128, "the narrow box's west corner")?,
        shifted(home_x, 128, "the narrow box's east corner")?,
        shifted(home_y, -128, "the narrow box's south corner")?,
        shifted(home_y, 512, "the narrow box's north corner")?
    ))?;
    check(
        &narrow,
        live::REGION_UUID,
        Some(NEIGHBOUR_UUID),
        "the narrow range box",
    )?;
    // The flags: `Region_Ferroan_Test` gives the home its `DefaultRegion`
    // bit and every registration adds `RegionOnline` (1 | 4).
    let flags = post(&format!(
        "METHOD=get_region_flags&REGIONID={}",
        live::REGION_UUID
    ))?;
    if !flags.contains("<result>5</result>") {
        return Err(format!(
            "grid probe: the home flags are not DefaultRegion | RegionOnline: {}",
            crate::form_compare::clip(&flags)
        ));
    }
    let line = "grid service: both regions registered with ferroan-robust; neighbours, name lookups, the map-block range and the flags hold the run's topology".to_string();
    println!("{line}");
    Ok(Some(line))
}

/// One box corner from a stored coordinate: the reply's cells are external
/// input, so the offset goes through checked arithmetic and a coordinate the
/// service never stored fails the probe with a message instead of panicking.
#[cfg(target_os = "linux")]
fn shifted(value: i32, offset: i32, what: &str) -> Result<i32, String> {
    value.checked_add(offset).ok_or_else(|| {
        format!(
            "grid probe: the stored coordinate {value} leaves no room for {what} (offset {offset})"
        )
    })
}

/// One integer cell of a region document.
#[cfg(target_os = "linux")]
fn xml_int(body: &str, tag: &str) -> Option<i32> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = body.find(&open)? + open.len();
    let end = body[start..].find(&close)? + start;
    body[start..end].parse().ok()
}

#[cfg(target_os = "linux")]
fn griduser_snapshot(
    scenario: &str,
    rust_griduser: bool,
    root: &Path,
) -> Result<Option<String>, String> {
    if !matches!(scenario, "login" | "hop" | "teleport") {
        return Ok(None);
    }
    let path = if rust_griduser {
        root.join("griduser.db")
    } else {
        root.join("robust.db")
    };
    let rows = folded_griduser_rows(&path)?;
    let user = live::ESTATE_OWNER;
    if !observation_has_principal(&rows, user) {
        return Err(format!("griduser snapshot is missing {user}: {rows}"));
    }
    if scenario == "hop" {
        let saved = live::live_root().join("griduser-hop-csharp.txt");
        if rust_griduser {
            let csharp = read_capped_text(&saved, ferroan_http::MAX_QUERY_BYTES)?;
            compare_griduser_observations(csharp.trim(), &rows, user)?;
        } else if let Err(error) = fs::write(&saved, &rows) {
            return Err(format!(
                "could not record the C# hop griduser row {}: {error}",
                saved.display()
            ));
        }
    }
    let line = format!("griduser rows: {rows}");
    println!("{line}");
    Ok(Some(line))
}

/// `LastPosition` is the sixth selected column.
#[cfg(any(target_os = "linux", test))]
const LAST_POSITION_FIELD: usize = 5;
/// Pin9 `ScenePresence.POSITION_SMALLTOLERANCE` (`ScenePresence.cs` 4060 at
/// `41f18f983bb2bfc82e033fed410d361ba57d5aa4`). `Vector3.ApproxZero` uses `<=`.
/// Once velocity is low, a move this small is not sent (4122–4126), and
/// `ActivityDetector` still stores `AbsolutePosition` on MakeRoot (72–91) and
/// at logout (100–119). The hop wait cannot see that remainder.
#[cfg(any(target_os = "linux", test))]
const HOP_LAST_Z_TOLERANCE: f32 = 0.05;

/// Both hop observations, after clock folding. The estate owner has to be the
/// `UserID` column of a row. Every column is exact, except the owner’s `LastPosition` Z,
/// which may differ by at most [`HOP_LAST_Z_TOLERANCE`]. A different region,
/// user, X, Y or a larger Z gap fails the run.
#[cfg(any(target_os = "linux", test))]
fn compare_griduser_observations(csharp: &str, ferroan: &str, user: &str) -> Result<(), String> {
    if !observation_has_principal(csharp, user) {
        return Err(format!("C# hop griduser row is missing {user}"));
    }
    if !observation_has_principal(ferroan, user) {
        return Err(format!("Ferroan hop griduser row is missing {user}"));
    }
    if !griduser_observations_match(csharp, ferroan, user) {
        return Err(format!(
            "hop griduser rows differ\ncsharp:\n{csharp}\nferroan:\n{ferroan}"
        ));
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn griduser_observations_match(csharp: &str, ferroan: &str, user: &str) -> bool {
    let csharp_rows: Vec<&str> = csharp.split(" ;; ").collect();
    let ferroan_rows: Vec<&str> = ferroan.split(" ;; ").collect();
    if csharp_rows.len() != ferroan_rows.len() {
        return false;
    }
    csharp_rows
        .iter()
        .zip(ferroan_rows.iter())
        .all(|(csharp, ferroan)| griduser_row_matches(csharp, ferroan, user))
}

#[cfg(any(target_os = "linux", test))]
fn griduser_row_matches(csharp: &str, ferroan: &str, user: &str) -> bool {
    if csharp == ferroan {
        return true;
    }
    if csharp.split('|').next() != Some(user) {
        return false;
    }
    let csharp_fields: Vec<&str> = csharp.split('|').collect();
    let ferroan_fields: Vec<&str> = ferroan.split('|').collect();
    if csharp_fields.len() != ferroan_fields.len() || csharp_fields.len() <= LAST_POSITION_FIELD {
        return false;
    }
    csharp_fields
        .iter()
        .zip(ferroan_fields.iter())
        .enumerate()
        .all(|(index, (csharp, ferroan))| {
            if index == LAST_POSITION_FIELD {
                last_position_z_within(csharp, ferroan)
            } else {
                csharp == ferroan
            }
        })
}

/// The characters around Z stay exact. Only the Z token is numeric, and only
/// within [`HOP_LAST_Z_TOLERANCE`]. An unparsable position does not match a
/// different string.
#[cfg(any(target_os = "linux", test))]
fn last_position_z_within(csharp: &str, ferroan: &str) -> bool {
    if csharp == ferroan {
        return true;
    }
    let Some((csharp_prefix, csharp_z, csharp_suffix)) = position_z_parts(csharp) else {
        return false;
    };
    let Some((ferroan_prefix, ferroan_z, ferroan_suffix)) = position_z_parts(ferroan) else {
        return false;
    };
    if csharp_prefix != ferroan_prefix || csharp_suffix != ferroan_suffix {
        return false;
    }
    let Ok(csharp_z) = csharp_z.parse::<f32>() else {
        return false;
    };
    let Ok(ferroan_z) = ferroan_z.parse::<f32>() else {
        return false;
    };
    csharp_z.is_finite()
        && ferroan_z.is_finite()
        && (csharp_z - ferroan_z).abs() <= HOP_LAST_Z_TOLERANCE
}

/// `<x, y, z>` split so X, Y, the spacing and the closing `>` stay in the
/// prefix and suffix. The middle is the Z token with its own surrounding
/// spaces removed.
#[cfg(any(target_os = "linux", test))]
fn position_z_parts(text: &str) -> Option<(&str, &str, &str)> {
    if !text.starts_with('<') || !text.ends_with('>') {
        return None;
    }
    let inner = &text[1..text.len() - 1];
    let comma = inner.rfind(',')?;
    let after = &inner[comma + 1..];
    let z = after.trim();
    if z.is_empty() {
        return None;
    }
    let z_at = after.find(z)?;
    let z_start = 1 + comma + 1 + z_at;
    Some((&text[..z_start], z, &text[z_start + z.len()..]))
}

/// The stored principal is the first column. A prefix, or the same id in a
/// region column, is a different user.
#[cfg(any(target_os = "linux", test))]
fn observation_has_principal(text: &str, user: &str) -> bool {
    text.split(" ;; ")
        .any(|row| row.split('|').next() == Some(user))
}

/// Stop at `cap` bytes. A longer file is refused before the extra bytes are kept.
#[cfg(any(target_os = "linux", test))]
fn read_capped_text(path: &Path, cap: usize) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|error| {
        format!(
            "missing C# hop griduser observation {}: {error}",
            path.display()
        )
    })?;
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let read = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(format!(
                    "could not read C# hop griduser observation {}: {error}",
                    path.display()
                ));
            }
        };
        if out.len().saturating_add(read) > cap {
            return Err(format!(
                "C# hop griduser observation exceeds http.query-bytes ({cap} bytes)"
            ));
        }
        out.extend_from_slice(&buf[..read]);
    }
    String::from_utf8(out).map_err(|_| "C# hop griduser observation is not utf-8".to_string())
}

#[cfg(target_os = "linux")]
fn folded_griduser_rows(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!("missing {}", path.display()));
    }
    let mut command = Command::new("sqlite3");
    command.arg(path).arg("-separator").arg("|").arg(
        "SELECT UserID, IFNULL(HomeRegionID,''), IFNULL(HomePosition,''), IFNULL(HomeLookAt,''), \
             IFNULL(LastRegionID,''), IFNULL(LastPosition,''), IFNULL(LastLookAt,''), \
             IFNULL(Online,''), IFNULL(Login,'0'), IFNULL(Logout,'0') \
             FROM GridUser ORDER BY UserID;",
    );
    let (stdout, stderr, status) = capped_output(&mut command)?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr);
        return Err(stderr.chars().take(300).collect());
    }
    let text = String::from_utf8_lossy(&stdout);
    let rows: Vec<String> = text.lines().map(fold_griduser_row).collect();
    if rows.is_empty() {
        Ok("(none)".to_string())
    } else {
        Ok(rows.join(" ;; "))
    }
}

/// Read both pipes until `http.query-bytes`. Past that, drain and refuse.
#[cfg(target_os = "linux")]
fn capped_output(
    command: &mut Command,
) -> Result<(Vec<u8>, Vec<u8>, std::process::ExitStatus), String> {
    let cap = ferroan_http::MAX_QUERY_BYTES;
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not run command: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "command has no stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "command has no stderr".to_string())?;
    let out_thread = thread::spawn(move || read_capped(stdout, cap));
    let err_thread = thread::spawn(move || read_capped(stderr, cap));
    let status = child
        .wait()
        .map_err(|error| format!("could not wait for command: {error}"))?;
    let stdout = out_thread
        .join()
        .map_err(|_| "stdout reader stopped".to_string())?;
    let stderr = err_thread
        .join()
        .map_err(|_| "stderr reader stopped".to_string())?;
    Ok((stdout?, stderr?, status))
}

#[cfg(target_os = "linux")]
fn read_capped(mut reader: impl Read, cap: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let read = match reader.read(&mut buf) {
            Ok(0) => return Ok(out),
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("could not read command output: {error}")),
        };
        if out.len().saturating_add(read) > cap {
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            return Err(format!("command output exceeds http.query-bytes ({cap})"));
        }
        out.extend_from_slice(&buf[..read]);
    }
}

fn fold_griduser_row(line: &str) -> String {
    let fields: Vec<&str> = line.split('|').collect();
    if fields.len() < 10 {
        return line.to_string();
    }
    let mut out = String::new();
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            out.push('|');
        }
        if index == 8 || index == 9 {
            out.push_str(&fold_stored_clock(field));
        } else {
            out.push_str(field);
        }
    }
    out
}

fn fold_stored_clock(value: &str) -> String {
    match value.parse::<u64>() {
        Ok(0) => "0".to_string(),
        Ok(n) if n >= 1_000_000_000 => "clock".to_string(),
        _ => value.to_string(),
    }
}

#[cfg(target_os = "linux")]
fn region_store(store: ferroan_bot::register::Store) -> RegionStore {
    match store {
        ferroan_bot::register::Store::Standard => RegionStore::Standard,
        ferroan_bot::register::Store::EmptyPrim => RegionStore::EmptyPrimCapture,
        ferroan_bot::register::Store::Prim => RegionStore::PrimFixture,
        ferroan_bot::register::Store::EditPrim => RegionStore::EditPrimFixture,
        ferroan_bot::register::Store::Load => RegionStore::LoadFixture,
    }
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum RegionStore {
    Standard,
    // The object-cross destination accepts a transferred prim into an empty scene.
    EmptyPrimCapture,
    PrimFixture,
    EditPrimFixture,
    LoadFixture,
    Existing,
}

#[cfg(target_os = "linux")]
/// Which server-initiated legs the capture patch's probe module fires in a
/// C# region (Q482c): the home leg's `llTeleportAgentHome` mirror, or the
/// neighbour's within and cross-back mirrors.
#[derive(Clone, Copy)]
enum TeleportProbeLeg {
    Home,
    Away,
}

#[cfg(target_os = "linux")]
struct RegionStart {
    ferroan: bool,
    login_only: bool,
    name: &'static str,
    uuid: &'static str,
    /// `[Estates] DefaultEstateOwnerUUID` for this region's ini: the
    /// account the region's estate belongs to on the grid it serves
    /// (Q37a1a). The first grid's regions name [`live::ESTATE_OWNER`].
    estate_owner: &'static str,
    x: u32,
    y: u32,
    http_bind: Ipv4Addr,
    udp_bind: Ipv4Addr,
    advertised: Ipv4Addr,
    http_port: u16,
    public_proxy: u16,
    private_proxy: u16,
    capture: Option<PathBuf>,
    asset_uri: Option<String>,
    account_uri: Option<String>,
    auth_uri: Option<String>,
    /// Remote grid service target for this region's `GridCommon.ini`
    /// `GridServerURI` rewrite (Q29f). Absent keeps the Robust private port.
    grid_uri: Option<String>,
    griduser_uri: Option<String>,
    agentprefs_uri: Option<String>,
    /// `[UserProfiles] ProfileServiceURL` for this region's `RegionServer.ini`
    /// (Q34f). Absent leaves the key out, and the region's
    /// `UserProfileModule` stays disabled without it (`UserProfileModule.cs`
    /// 288-294).
    profiles_uri: Option<String>,
    presence_uri: Option<String>,
    avatar_uri: Option<String>,
    /// `[InventoryService] InventoryServerURI` for the region. Absent keeps the
    /// published example's value, Robust's private port.
    inventory_uri: Option<String>,
    metrics_port: Option<u16>,
    /// The physics selection `--physics` makes (Q153a).
    physics: Physics,
    store: RegionStore,
    parcel_seed: Option<ParcelSeed>,
    /// Groups Remote Service Connector target. Absent keeps the local connector.
    groups_uri: Option<String>,
    patch_materials: bool,
    /// `[ClientStack.LindenUDP] SupportViewerObjectsCache = true` for the
    /// compressed capture. A prim-store capture otherwise writes false.
    viewer_cache: bool,
    /// `[InterestManagement] ObjectsCullingByDistance`. The capture turns it on.
    objects_culling: bool,
    /// Apply `fixtures/prim-probes/physical.sql` after the compressed extension.
    /// Only the probe scenario sets this. The compressed capture stays at eleven parts.
    probe_parts: bool,
    /// Apply `fixtures/seeded-sit/sit.sql` to the prim store, adding the
    /// seeded sit-target prim. Only `seeded-sit` sets this; the committed
    /// prim-updates store stays at eight parts.
    sit_store: bool,
    /// The scripted-object set `--scripted <set>` names (Q895, row P4.20d3c):
    /// installed into this region's store, under this region's id, before the
    /// region starts. Only the home region's start carries one, and only a grid
    /// run can name a set - the flag is refused outside grid mode by
    /// [`crate::live_args`], and a handed-off store is refused here rather than
    /// written to. A field of the start and not a scenario policy, so it
    /// combines with a scenario's own selection and chooses no dispatch.
    scripted: Option<String>,
    /// Q830: this start is the physics course. The course's witness is the physics
    /// character whatever `--physics` selected, because a run on the walking
    /// stand-in witnesses the walk and not the character the row is about; the gate
    /// asks for the characters line unconditionally rather than mapping the flag
    /// through [`live::expected_pose_owner`].
    physics_course: bool,
    /// The capture patch's `[ScriptTeleportProbe]` module (Q482c): which
    /// server-initiated legs this C# region fires. A Ferroan region never
    /// carries it; the Ferroan home leg comes from the console command.
    teleport_probe: Option<TeleportProbeLeg>,
    /// `[Network] ConsoleUser`/`ConsolePass` on this region's ini, for the
    /// Ferroan run's console-triggered home leg (Q482c).
    remote_console: bool,
}

/// More than one ordinary grid region needs: the memory run's store, build
/// profile and extra regions in the same C# process.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct RegionExtras<'a> {
    /// Copied to `OpenSim.db` in the working directory, for either server,
    /// in place of the committed fixture.
    store: Option<&'a Path>,
    /// Build `ferroan-region` with the release profile.
    release: bool,
    /// More regions in the same C# process, each on its own UDP port.
    more: &'a [ExtraRegion],
}

/// One more region in a C# region process. The HTTP listener is shared.
#[cfg(target_os = "linux")]
struct ExtraRegion {
    name: String,
    uuid: String,
    x: u32,
    y: u32,
    udp_port: u16,
}

#[cfg(target_os = "linux")]
fn start_region(
    cwd: &Path,
    publish: &Path,
    source: &Path,
    password: &str,
    spec: &RegionStart,
    passwords: &[String],
    docker: bool,
) -> Result<Proc, String> {
    start_region_with(
        cwd,
        (publish, source),
        password,
        spec,
        passwords,
        docker,
        &RegionExtras::default(),
    )
}

/// The region's `[UserProfiles]` section for `RegionServer.ini`, which the
/// shipped file carries commented out: `UserProfileModule` reads
/// `ProfileServiceURL` at `Initialise` (`UserProfileModule.cs` 290) and stays
/// disabled without it (288-294), so this line is what turns the module on
/// and points its profile, pick, classified and note handlers at the service
/// (Q34f). The GridCommon.ini rewrite does not carry it: the published
/// example has no such key, and the section belongs to the region's own file.
/// `None` renders as the empty string — the absent section is the module's
/// disabled shape.
#[cfg(any(target_os = "linux", test))]
fn profiles_ini_section(uri: Option<&str>) -> String {
    match uri {
        Some(uri) => format!("\n[UserProfiles]\n    ProfileServiceURL = \"{uri}\"\n"),
        None => String::new(),
    }
}

#[cfg(target_os = "linux")]
fn start_region_with(
    cwd: &Path,
    (publish, source): (&Path, &Path),
    password: &str,
    spec: &RegionStart,
    passwords: &[String],
    docker: bool,
    extras: &RegionExtras<'_>,
) -> Result<Proc, String> {
    if spec.ferroan && !extras.more.is_empty() {
        return Err("ferroan-region runs one region per process".to_string());
    }
    let binary = if spec.ferroan && !docker {
        live::build_binary_with_profile(
            "ferroan-region",
            if extras.release { "release" } else { "dev" },
        )?
    } else if spec.ferroan {
        PathBuf::new()
    } else {
        publish.join("OpenSim.Server.RegionServer")
    };
    if (!docker || !spec.ferroan) && !binary.is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    if spec.store == RegionStore::Existing {
        if !cwd.join("OpenSim.db").is_file() {
            return Err("missing handed-off region store".into());
        }
        // Q895: the handoff's whole witness is that a second region process
        // opens the store the first one wrote. A set installed here would
        // change that store, so the combination is refused rather than
        // quietly skipped - `store-handoff` is the one scenario that reaches
        // this branch (`store_handoff.rs` 399).
        if let Some(name) = &spec.scripted {
            return Err(format!(
                "--scripted {name} cannot be installed into a handed-off region store: \
                 that store belongs to the run that produced it, and writing a set into \
                 it would change what the handoff witnesses"
            ));
        }
    } else {
        prepare_region_cwd(cwd, publish, source)?;
        if let Some(store) = extras.store {
            fs::copy(store, cwd.join("OpenSim.db")).map_err(|error| {
                format!(
                    "could not copy {} to {}: {error}",
                    store.display(),
                    cwd.display()
                )
            })?;
        } else if spec.store == RegionStore::LoadFixture {
            crate::regionstore::seed_prim_load(&cwd.join("OpenSim.db"))?;
        } else if matches!(
            spec.store,
            RegionStore::PrimFixture | RegionStore::EditPrimFixture
        ) {
            fs::copy(
                crate::repo_root().join("fixtures/prim-updates/scene.db"),
                cwd.join("OpenSim.db"),
            )
            .map_err(|error| format!("install prim capture store: {error}"))?;
            if spec.uuid == NEIGHBOUR_UUID {
                // Put the existing Q65a linkset within sight of the west border.
                let sql = format!(
                    "UPDATE prims SET RegionUUID='{NEIGHBOUR_UUID}', GroupPositionX=GroupPositionX-110"
                );
                let status = std::process::Command::new("sqlite3")
                    .arg(cwd.join("OpenSim.db"))
                    .arg(sql)
                    .status()
                    .map_err(|e| e.to_string())?;
                if !status.success() {
                    return Err("could not place the capture prims on the neighbour".into());
                }
            }
            if spec.viewer_cache {
                let sql =
                    fs::File::open(crate::repo_root().join("fixtures/prim-compressed/extend.sql"))
                        .map_err(|error| format!("open compressed store extension: {error}"))?;
                let status = std::process::Command::new("sqlite3")
                    .arg(cwd.join("OpenSim.db"))
                    .stdin(sql)
                    .status()
                    .map_err(|error| format!("extend compressed store: {error}"))?;
                if !status.success() {
                    return Err("could not add the compressed capture parts".into());
                }
                if spec.probe_parts {
                    let sql = fs::File::open(
                        crate::repo_root().join("fixtures/prim-probes/physical.sql"),
                    )
                    .map_err(|error| format!("open probe physical root: {error}"))?;
                    let status = std::process::Command::new("sqlite3")
                        .arg(cwd.join("OpenSim.db"))
                        .stdin(sql)
                        .status()
                        .map_err(|error| format!("add probe physical root: {error}"))?;
                    if !status.success() {
                        return Err("could not add the probe physical root".into());
                    }
                }
            }
            if spec.sit_store {
                let sql = fs::File::open(crate::repo_root().join("fixtures/seeded-sit/sit.sql"))
                    .map_err(|error| format!("open seeded sit store extension: {error}"))?;
                let status = std::process::Command::new("sqlite3")
                    .arg(cwd.join("OpenSim.db"))
                    .stdin(sql)
                    .status()
                    .map_err(|error| format!("add the seeded sit target: {error}"))?;
                if !status.success() {
                    return Err("could not add the seeded sit target".into());
                }
            }
        } else if let Some(seed) = spec.parcel_seed {
            seed.install(cwd)?;
        } else if spec.ferroan {
            install_seeded_region_store(cwd)?;
        }
        if spec.patch_materials {
            material_override::install_store(&cwd.join("OpenSim.db"))?;
        }
        // Q895: last of the store ladder, so the set lands in whichever store
        // this run gave the region and not in one the ladder then replaces.
        if let Some(name) = &spec.scripted {
            install_scripted_store(cwd, name, spec)?;
        }
    }
    let rewrites = region_service_rewrites(spec);
    if !rewrites.is_empty() {
        let refs: Vec<(&str, &str)> = rewrites
            .iter()
            .map(|(key, uri)| (*key, uri.as_str()))
            .collect();
        install_grid_common(cwd, &refs)?;
    }
    let config = cwd.join("config");
    let regions = cwd.join("Regions");
    fs::create_dir_all(&config)
        .map_err(|error| format!("could not create {}: {error}", config.display()))?;
    fs::create_dir_all(&regions)
        .map_err(|error| format!("could not create {}: {error}", regions.display()))?;
    let regions_text = regions
        .to_str()
        .ok_or("regions directory is not utf-8")?
        .to_string();
    let capture_text = match &spec.capture {
        Some(path) => Some(
            path.to_str()
                .ok_or("capture path is not utf-8")?
                .to_string(),
        ),
        None => None,
    };
    let region = RegionIni {
        prim_capture: spec.store != RegionStore::Standard,
        viewer_cache: spec.viewer_cache,
        name: spec.name,
        uuid: spec.uuid,
        estate_owner: spec.estate_owner,
        x: spec.x,
        y: spec.y,
        http_bind: spec.http_bind,
        udp_bind: spec.udp_bind,
        advertised: spec.advertised,
        http_port: spec.http_port,
        regions_dir: &regions_text,
        public_proxy: spec.public_proxy,
        private_proxy: spec.private_proxy,
        password,
        console_pass: if spec.remote_console {
            Some(password)
        } else {
            None
        },
        capture: capture_text.as_deref(),
        physics: spec.physics,
        ferroan: spec.ferroan,
        // Q909's switch rides the scenario and not a flag: `physics_course` is
        // already this start's own marker, Q830's, and the course is the one run
        // whose two servers are compared step by step. Both regions of a grid
        // carry it, the Ferroan home and the C# neighbour alike, which is what
        // makes the pair of logs one record read from two sides.
        step_log: spec.physics_course,
    };
    let mut ini = region_server_ini(&region)?;
    if spec.objects_culling {
        ini.push_str("\n[InterestManagement]\n    ObjectsCullingByDistance = true\n");
    }
    if !spec.ferroan
        && let Some(leg) = spec.teleport_probe
    {
        // Q482c: the capture patch's probe module. The C# region fires the
        // mirrored LSL legs once its first settled root agent appears; the
        // away mode's cross leg targets the home region.
        match leg {
            TeleportProbeLeg::Home => {
                ini.push_str("\n[ScriptTeleportProbe]\n    Mode = home\n");
            }
            TeleportProbeLeg::Away => {
                let handle = ferroan_bot::scenario::region_handle(HOME_X, HOME_Y);
                ini.push_str(&format!(
                    "\n[ScriptTeleportProbe]\n    Mode = away\n    CrossHandle = {handle:016x}\n"
                ));
            }
        }
    }
    if spec.login_only || spec.ferroan {
        // Scene.RegisterRegionWithGrid skips map generation in this supported
        // configuration. Q6 checks login, before Ferroan has terrain/maps.
        // Ferroan refuses to start unless GenerateMaptiles is false.
        ini.push_str("\n[Map]\n    GenerateMaptiles = false\n    MaptileStaticUUID = 00000000-0000-0000-0000-000000000000\n");
    }
    if let Some(port) = spec.metrics_port {
        ini.push_str(&format!(
            "\n[Monitoring]\n    Metrics = true\n    Listen = \"127.0.0.1:{port}\"\n"
        ));
        // Smoke opts in. A normal live run does not export and stays plain text.
        if docker
            && spec.ferroan
            && let Some(endpoint) = crate::docker::smoke_otlp()
        {
            ini.push_str(&format!(
                "    LogFormat = json\n    OtlpEndpoint = \"{endpoint}\"\n"
            ));
        }
    }
    if spec.parcel_seed.is_some() {
        if let Some(uri) = &spec.groups_uri {
            ini.push_str(&format!(
                "\n[Groups]\n    Enabled = true\n    Module = \"Groups Module V2\"\n    ServicesConnectorModule = \"Groups Remote Service Connector\"\n    GroupsServerURI = \"{uri}\"\n"
            ));
        } else {
            ini.push_str("\n[Groups]\n    Enabled = true\n    Module = \"Groups Module V2\"\n    ServicesConnectorModule = \"Groups Local Service Connector\"\n");
        }
    }
    ini.push_str(&profiles_ini_section(spec.profiles_uri.as_deref()));
    live::write_secret(&config.join("RegionServer.ini"), &ini)?;
    let mut definition = regions_ini(&region);
    if spec.parcel_seed == Some(ParcelSeed::Legacy) {
        definition.push_str("SizeX = 512\nSizeY = 512\n");
    }
    for more in extras.more {
        definition.push('\n');
        definition.push_str(&regions_ini(&RegionIni {
            name: &more.name,
            uuid: &more.uuid,
            x: more.x,
            y: more.y,
            http_port: more.udp_port,
            ..region
        }));
    }
    fs::write(regions.join("Regions.ini"), definition)
        .map_err(|error| format!("could not write Regions.ini: {error}"))?;
    let log = cwd.join(match (spec.store, spec.ferroan) {
        (RegionStore::EditPrimFixture | RegionStore::LoadFixture, false) => "region-edit.log",
        (RegionStore::Existing, false) => "region-reference.log",
        _ => "region.log",
    });
    let config_arg = config.to_str().ok_or("region config path is not utf-8")?;
    // Q153a: the region's own Serilog file is appended across starts and
    // nothing truncates it, so measure it before the spawn and let the
    // evidence check below read only what this start appended. Taken after
    // `prepare_region_cwd` has made the directory and before anything writes
    // to it. `run_linux` clears this root once before any region starts
    // (1226-1230), so the home and neighbour starts find nothing here. A
    // `store-handoff` or `prim-load` run then starts a second C# region in the
    // same directory after the first has exited - `RegionStore::Existing` at
    // 4207 skips `prepare_region_cwd` - and there this snapshot does carry the
    // first start's bytes.
    //
    // A Docker region writes its own file somewhere the sweep does not reach, so
    // the snapshot is told about it (Q954). `docker.rs`'s `launch` sets
    // `LOGDIR=/app/logdata` on every container (870), `docker_mounts` below
    // mounts `docker::host_log_dir(name)` (1267-1274) there, and `Program.cs`
    // 126-128 takes the log directory from `LOGDIR` or `"."`, so the container's
    // dated file lands in that host folder and in neither of the two folders
    // `physics_log_dirs` joins. Before this the Docker arm read the process
    // capture alone, and the capture spells the module's line the console's way
    // -- `[ubODE]: ode library configuration`, the colon inside the brackets --
    // while `ODE_MODULE_LINE` asks for the file's way, so a healthy containerized
    // C# neighbour refused its own start. `name` is computed above the snapshot
    // because the extra folder is keyed on it.
    //
    // The window scopes the extra folder as it scopes `cwd`'s own file, because
    // `host_log_dir` sits under the live root, `docker_mounts` only creates it
    // and nothing removes it: it outlives the run across Docker starts exactly as
    // the region's own Serilog file does, so a second start in the same container
    // finds the first one's lines in the same dated file.
    let name = if spec.ferroan {
        crate::docker::NAME_HOME
    } else {
        crate::docker::NAME_NEIGHBOUR
    };
    let extra = if docker {
        vec![crate::docker::host_log_dir(name)]
    } else {
        Vec::new()
    };
    let window = live::snapshot_region_logs(&log, cwd, &extra)?;
    let mut proc = if docker {
        // region-start.sh cds to /app. The prepared working directory holds
        // the harness ini and the config-include links, so the image process
        // uses that directory and the same arguments as the host region.
        let image = if spec.ferroan {
            crate::docker::REGION_IMAGE
        } else {
            crate::docker::CSHARP_REGION_IMAGE
        };
        let mut args = Vec::new();
        if !spec.ferroan {
            args.push("/app/OpenSim.Server.RegionServer.dll".to_string());
        }
        args.push("--inidirectory".to_string());
        args.push(config_arg.to_string());
        args.push("--background".to_string());
        let mounts = docker_mounts(name)?;
        let secrets: Vec<&str> = passwords.iter().map(String::as_str).collect();
        let attached = crate::docker::launch(crate::docker::LaunchRequest {
            name,
            image,
            entrypoint: (!spec.ferroan).then_some("dotnet"),
            args: &args,
            workdir: cwd,
            log: &log,
            pipe_stdin: false,
            detach: false,
            mounts: &mounts,
            track: true,
            redact: &secrets,
        })?;
        proc_from_attached(attached, &log)?
    } else if !spec.ferroan
        && matches!(
            spec.store,
            RegionStore::EditPrimFixture | RegionStore::LoadFixture | RegionStore::Existing
        )
    {
        spawn_proc(
            &binary,
            &["--inidirectory", config_arg, "--console", "basic"],
            cwd,
            &log,
            true,
        )?
    } else {
        spawn_proc(
            &binary,
            &["--inidirectory", config_arg, "--background"],
            cwd,
            &log,
            false,
        )?
    };
    let ready = format!(
        "INITIALIZATION COMPLETE FOR {} - LOGINS ENABLED",
        region.name
    );
    wait_log(
        &mut proc.child,
        &log,
        &ready,
        live::START_TIMEOUT,
        passwords,
    )?;
    for more in extras.more {
        wait_log(
            &mut proc.child,
            &log,
            &format!("INITIALIZATION COMPLETE FOR {} - LOGINS ENABLED", more.name),
            live::START_TIMEOUT,
            passwords,
        )?;
    }
    if spec.physics.is_basic() && !spec.ferroan {
        live::require_basic_physics(&log, cwd, region.name, &window)?;
    }
    // Q954: the shipped selection's C# half. `Shipped` writes no key on either
    // side, so the region reads the pin master's `physics = ubODE` and logs the
    // ubODE module's own library line; the Ferroan region beside it logs the pose
    // owner its own ini resolved to, which the gate below already asks for. The
    // arm is `!spec.ferroan` for the same reason the Basic arm above is: the
    // pose owner is Ferroan's own decision and not a C# one. Before this the C#
    // half of "both servers ran the shipped setting" was an inference from a
    // file neither side read back.
    if spec.physics.is_shipped() && !spec.ferroan {
        live::require_shipped_physics(&log, cwd, region.name, &window)?;
    }
    // Q153a: the C# region must have logged the module's load, the physics
    // value and - past the meshing test, which has no success line of its own -
    // the library the harness overlaid. None of the three is a Ferroan line, so
    // Q842c gives the Ferroan region a witness of its own: the pose owner's
    // decision, which its own ini threw and which the scene logs once when it
    // opens. The two arms are exhaustive over `spec.ferroan`, so a selection
    // that is Jolt is witnessed on whichever side ran it. The Ferroan arm reads
    // the process capture alone - the region's own stdout, truncated at this
    // spawn - so no other region's or an earlier start's file can answer for it
    // (Q842c's fix); the C# arm keeps the windowed sweep of the module's own
    // Serilog lines.
    if spec.physics.is_jolt() {
        if spec.ferroan {
            live::require_ferroan_jolt_physics(&log, region.name)?;
        } else {
            live::require_jolt_physics(&log, cwd, region.name, &window)?;
        }
    }
    // Q830: the pose owner is Ferroan's own decision, made once when the scene
    // opens from the region's ini, and the only run that can witness it is a
    // Ferroan one. A Ferroan run without the line fails.
    //
    // Every Ferroan start asks for it now. Before Q924 the gate asked only the
    // Jolt, BasicPhysics and course starts, on the premise that a run with no
    // `--physics` flag asked the ini no question; the premise was wrong, because
    // the region inherits `physics = ubODE` from the pin's shipped ini master and
    // Q924 put that name among the collision engines. A shipped run therefore
    // resolves to the characters, and an ungated shipped start is how the wrong
    // owner went unread off the log while the arrival height it produces reddened
    // somewhere else.
    //
    // The course is the one start that does not map its flag. `--physics` asks the
    // ini a question and `expected_pose_owner` answers what the region would then
    // log, which is the right witness for a run whose claim is the ini. The course's
    // claim is the character: a stand-in run of it walks the course and proves the
    // walk, so mapping its flag would let a run with no physics at all pass a row
    // about the physics character. It asks for the characters line whatever the flag
    // selected, and a stand-in course run fails here instead of passing.
    if spec.ferroan {
        let (owner, required_by) = if spec.physics_course {
            (
                live::POSE_OWNER_CHARACTERS,
                "the physics course, whatever its ini",
            )
        } else {
            (live::expected_pose_owner(spec.physics), "the run's ini")
        };
        live::require_pose_owner(&log, region.name, owner, required_by)?;
    }
    live::require_listen(proc.listen_pid, region.http_bind, region.http_port)?;
    live::require_udp(proc.listen_pid, region.udp_bind, region.http_port)?;
    Ok(proc)
}

#[cfg(target_os = "linux")]
fn docker_mounts(name: &str) -> Result<Vec<crate::docker::Mount>, String> {
    let live_root = live::live_root();
    fs::create_dir_all(&live_root)
        .map_err(|error| format!("could not create {}: {error}", live_root.display()))?;
    let logdata = crate::docker::host_log_dir(name);
    fs::create_dir_all(&logdata)
        .map_err(|error| format!("could not create {}: {error}", logdata.display()))?;
    Ok(vec![
        crate::docker::Mount {
            host: live_root.clone(),
            container: live_root,
            read_only: false,
        },
        crate::docker::Mount {
            host: logdata,
            container: PathBuf::from("/app/logdata"),
            read_only: false,
        },
    ])
}

#[cfg(target_os = "linux")]
fn proc_from_attached(attached: crate::docker::Attached, log: &Path) -> Result<Proc, String> {
    let crate::docker::Attached {
        child,
        stdin,
        name,
        listen_pid,
        tracked,
    } = attached;
    let tracked = tracked.ok_or("docker grid launch was not recorded")?;
    let listen_pid = if listen_pid == 0 {
        child.id()
    } else {
        listen_pid
    };
    Ok(Proc {
        child,
        stdin: stdin.map(|pipe| Box::new(pipe) as Box<dyn std::io::Write>),
        log: log.to_path_buf(),
        tracked,
        detached: false,
        container: Some(name),
        listen_pid,
    })
}

#[cfg(target_os = "linux")]
fn prepare_region_cwd(cwd: &Path, publish: &Path, source: &Path) -> Result<(), String> {
    fs::create_dir_all(cwd)
        .map_err(|error| format!("could not create {}: {error}", cwd.display()))?;
    // Plugin loading uses Assembly.LoadFrom with a path relative to the
    // working directory, and configDir() is that same directory. Link only
    // published assemblies and static content. maptiles/, MeshCache/, console
    // history, the daily log and other runtime files stay per region.
    let entries = fs::read_dir(publish)
        .map_err(|error| format!("could not read {}: {error}", publish.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("could not read {}: {error}", publish.display()))?;
        let name = entry.file_name();
        let is_dir = entry
            .file_type()
            .map_err(|error| format!("could not read {}: {error}", entry.path().display()))?
            .is_dir();
        if !published_region_entry(&name, is_dir) {
            continue;
        }
        link_path(&cwd.join(name), &entry.path())?;
    }
    if !cwd.join("inventory/Libraries.xml").is_file() {
        let inventory =
            first_file(&[source.join(
                "Source/OpenSim.Services.InventoryService/AppData/inventory/Libraries.xml",
            )])?;
        link_dir(
            &cwd.join("inventory"),
            inventory.parent().ok_or("inventory path has no parent")?,
        )?;
    }
    if !cwd.join("assets/AssetSets.xml").is_file() {
        let assets =
            first_file(&[source
                .join("Source/OpenSim.Services.InventoryService/AppData/assets/AssetSets.xml")])?;
        link_dir(
            &cwd.join("assets"),
            assets.parent().ok_or("asset path has no parent")?,
        )?;
    }
    if !cwd.join("RegionServerDefaults.ini").is_file() {
        return Err(format!(
            "missing {}",
            publish.join("RegionServerDefaults.ini").display()
        ));
    }
    Ok(())
}

/// Q18a checks a standing avatar on both departures. The C# neighbour's
/// default island peaks at 25 m, below the 30 m landing: ubODE can put the
/// avatar into FALLDOWN before the return PUT (Pin8 ScenePresenceAnimator).
/// The seeded floor is the physics capsule, not the visual height: Pin8 adds
/// 0.2 m to the box, so a 29 m seed intersects it and the contact push lifts
/// the arrival through the landing.
#[cfg(target_os = "linux")]
async fn prepare_neighbour_landing(scenario: &str, cwd: &Path) -> Result<(), String> {
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

    if !ferroan_bot::register::get(scenario).is_some_and(|row| row.neighbour_terrain) {
        return Ok(());
    }
    fs::create_dir_all(cwd).map_err(|e| e.to_string())?;
    let db = cwd.join("OpenSim.db");
    fs::copy(
        crate::repo_root().join("fixtures/db/sqlite/RegionStore.db"),
        &db,
    )
    .map_err(|e| format!("copy neighbour store: {e}"))?;

    // TerrainData.FromCompressedTerrainSerializationV2D at Pin8 reads
    // revision 22 as two little-endian dimensions followed by float heights.
    // The height is the capsule floor: visual height plus Pin8's 0.2 m box
    // adjustment, then 5 cm of air under that capsule.
    let floor = login_capture::neighbour_landing_floor(login_capture::NEIGHBOUR_AVATAR_HEIGHT);
    let mut heights = 256_i32.to_le_bytes().repeat(2);
    heights.extend_from_slice(&floor.to_le_bytes().repeat(256 * 256));
    let mut conn = SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(db))
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("INSERT INTO terrain (RegionUUID, Revision, Heightfield) VALUES (?, 22, ?)")
        .bind(NEIGHBOUR_UUID)
        .bind(heights)
        .execute(&mut conn)
        .await
        .map_err(|e| format!("seed neighbour landing terrain: {e}"))?;
    conn.close().await.map_err(|e| e.to_string())
}

/// Copy the committed region-store fixture into this run's directory. The
/// published tree stays without databases. The name is the SQLite file
/// `URI=file:OpenSim.db` opens from the region working directory.
#[cfg(target_os = "linux")]
fn install_seeded_region_store(cwd: &Path) -> Result<(), String> {
    let source = crate::repo_root().join("fixtures/regionstore/objects.db");
    if !source.is_file() {
        return Err(format!("missing {}", source.display()));
    }
    fs::copy(&source, cwd.join("OpenSim.db")).map_err(|error| {
        format!(
            "could not copy {} to {}: {error}",
            source.display(),
            cwd.display()
        )
    })?;
    Ok(())
}

/// Q895: install one scripted-object set into the home region's store, under
/// the home region's id, before the region starts.
///
/// The store ladder in [`start_region_with`] has already chosen the store: a
/// scenario with its own fixture (`fixtures/prim-updates/scene.db`, a parcel
/// seed, the memory run's store) or a Ferroan region's
/// `fixtures/regionstore/objects.db` leaves a file here, and the set's rows go
/// into that copy. A C# region whose scenario installs no store has no file
/// yet, because the pin creates the schema on its first start, so the harness
/// hands it the schema-only store it already hands a C# region in the
/// neighbour-landing case: [`prepare_neighbour_landing`] copies
/// `fixtures/db/sqlite/RegionStore.db` and inserts into it the same way. No
/// committed fixture is written; every row goes into the run's disposable copy
/// under the grid root.
#[cfg(target_os = "linux")]
fn install_scripted_store(cwd: &Path, name: &str, spec: &RegionStart) -> Result<(), String> {
    let db = cwd.join("OpenSim.db");
    if !db.is_file() {
        let schema = crate::repo_root().join("fixtures/db/sqlite/RegionStore.db");
        if !schema.is_file() {
            return Err(format!("missing {}", schema.display()));
        }
        fs::copy(&schema, &db).map_err(|error| {
            format!(
                "could not copy {} to {}: {error}",
                schema.display(),
                db.display()
            )
        })?;
    }
    let set = crate::scripted_objects::load(name)?;
    let region = uuid::Uuid::parse_str(spec.uuid)
        .map_err(|error| format!("the home region id {} is not a uuid: {error}", spec.uuid))?;
    println!("live: scripted objects {name} into {}", db.display());
    crate::scripted_objects::install_region_store(&db, &set, &region)
}

/// Q895: put the set's LSL source into the asset store this run serves assets
/// from, and refuse when that store cannot serve it.
///
/// A Ferroan asset service only runs under `--rust assets`; then the region's
/// `AssetServerURI` is rewritten to it and it serves `<root>/assets.db`, the
/// file this run has just copied from the seeded library. Without the flag the
/// C# Robust keeps its own `[AssetService]` and serves
/// `<root>/robust.db.assets`, which Robust creates when it starts, so the
/// harness creates that file from the committed schema fixture and inserts into
/// it first. Both cases write the same rows and read every one back: a source
/// that is not in the store the region will fetch from is a failure of the
/// set-up, and the run says so here instead of starting a region whose scripts
/// never compile.
#[cfg(target_os = "linux")]
fn install_scripted_assets(root: &Path, rust_assets: bool, name: &str) -> Result<(), String> {
    let set = crate::scripted_objects::load(name)?;
    let store = crate::scripted_objects::asset_store(root, rust_assets);
    crate::scripted_objects::install_assets(&store, &set)
}

/// Static publish output the region opens from its working directory.
/// Runtime names from the pin (`maptiles`, `MeshCache`, `OpenSimConsoleHistory.txt`,
/// `OpenSim.log` and the dated `OpenSim.Server.RegionServerYYYYMMDD.log`) are absent
/// on purpose. A new static publish kind has to be added here.
#[cfg(target_os = "linux")]
fn published_region_entry(name: &std::ffi::OsStr, is_dir: bool) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    if is_dir {
        return matches!(
            name,
            "config-include"
                | "inventory"
                | "assets"
                | "data"
                | "Library"
                | "openmetaverse_data"
                | "runtimes"
                | "Scripts"
        ) || is_dotnet_satellite(name);
    }
    if live::is_sqlite_file(name) || is_region_runtime_file(name) {
        return false;
    }
    name == "OpenSim.Server.RegionServer"
        || matches!(
            Path::new(name).extension().and_then(|ext| ext.to_str()),
            Some(
                "dll"
                    | "pdb"
                    | "so"
                    | "dylib"
                    | "json"
                    | "config"
                    | "xml"
                    | "ini"
                    | "example"
                    | "txt"
                    | "html"
            )
        )
}

#[cfg(target_os = "linux")]
fn is_region_runtime_file(name: &str) -> bool {
    name == "OpenSimConsoleHistory.txt" || name.ends_with(".log") || name.ends_with(".dat")
}

#[cfg(target_os = "linux")]
fn is_dotnet_satellite(name: &str) -> bool {
    let mut parts = name.split('-');
    let Some(language) = parts.next() else {
        return false;
    };
    let region = parts.next();
    language.len() == 2
        && language.bytes().all(|byte| byte.is_ascii_lowercase())
        && parts.next().is_none()
        && region.is_none_or(|region| {
            (2..=8).contains(&region.len())
                && region.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

#[cfg(target_os = "linux")]
fn first_file(paths: &[PathBuf]) -> Result<PathBuf, String> {
    paths
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| {
            format!(
                "missing {}",
                paths
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" or ")
            )
        })
}

/// The `GridCommon.ini` rewrites one region's service URIs need, in the
/// order `install_grid_common` walks them. An absent URI leaves its key at
/// the published example's value, which names Robust's private port.
///
/// The grid entry (Q29f): `Grid.ini`'s `[GridService] NetworkConnector`
/// loads `GridServicesConnector`, which posts to `{GridServerURI}/grid`, and
/// the Ferroan region reads the same key
/// (`crates/ferroan-region/src/config.rs` 607), so both region kinds
/// register with and read from the one service the rewrite names.
///
/// The inventory entry (Q28g): `InventoryServerURI` is read by both region
/// kinds: the C# one through `RemoteXInventoryServiceConnector`, which builds
/// an `XInventoryServicesConnector` over the region's own config
/// (`RemoteXInventoryServiceConnector.cs` 103-106), and the Ferroan one at
/// `crates/ferroan-region/src/config.rs` 581.
#[cfg(target_os = "linux")]
fn region_service_rewrites(spec: &RegionStart) -> Vec<(&'static str, String)> {
    let mut rewrites = Vec::new();
    if let Some(uri) = &spec.asset_uri {
        rewrites.push(("AssetServerURI", uri.clone()));
    }
    if let Some(uri) = &spec.account_uri {
        rewrites.push(("UserAccountServerURI", uri.clone()));
    }
    if let Some(uri) = &spec.auth_uri {
        rewrites.push(("AuthenticationServerURI", uri.clone()));
    }
    if let Some(uri) = &spec.grid_uri {
        rewrites.push(("GridServerURI", uri.clone()));
    }
    if let Some(uri) = &spec.griduser_uri {
        rewrites.push(("GridUserServerURI", uri.clone()));
    }
    if let Some(uri) = &spec.agentprefs_uri {
        rewrites.push(("AgentPreferencesServerURI", uri.clone()));
    }
    if let Some(uri) = &spec.presence_uri {
        rewrites.push(("PresenceServerURI", uri.clone()));
    }
    if let Some(uri) = &spec.avatar_uri {
        rewrites.push(("AvatarServerURI", uri.clone()));
    }
    if let Some(uri) = &spec.inventory_uri {
        rewrites.push(("InventoryServerURI", uri.clone()));
    }
    rewrites
}

/// Replace the published `config-include` link with a region-local copy so
/// one service URI can name `ferroan-robust` without editing the shared tree.
#[cfg(target_os = "linux")]
fn install_grid_common(cwd: &Path, rewrites: &[(&str, &str)]) -> Result<(), String> {
    let linked = cwd.join("config-include");
    let meta = fs::symlink_metadata(&linked)
        .map_err(|error| format!("could not inspect {}: {error}", linked.display()))?;
    if !meta.file_type().is_symlink() {
        return Err(format!(
            "{} is not the published config-include link",
            linked.display()
        ));
    }
    let source = fs::read_link(&linked)
        .map_err(|error| format!("could not read {}: {error}", linked.display()))?;
    let source = if source.is_absolute() {
        source
    } else {
        cwd.join(source)
    };
    let example = fs::read_to_string(source.join("GridCommon.ini")).map_err(|error| {
        format!(
            "could not read {}: {error}",
            source.join("GridCommon.ini").display()
        )
    })?;
    let mut rewritten = example;
    for (key, uri) in rewrites {
        rewritten = rewrite_named_server_uri(&rewritten, key, uri)?;
    }
    fs::remove_file(&linked)
        .map_err(|error| format!("could not replace {}: {error}", linked.display()))?;
    fs::create_dir(&linked)
        .map_err(|error| format!("could not create {}: {error}", linked.display()))?;
    let entries = fs::read_dir(&source)
        .map_err(|error| format!("could not read {}: {error}", source.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("could not read {}: {error}", source.display()))?;
        let name = entry.file_name();
        let dest = linked.join(&name);
        if name == "GridCommon.ini" {
            fs::write(&dest, &rewritten)
                .map_err(|error| format!("could not write {}: {error}", dest.display()))?;
        } else {
            link_path(&dest, &entry.path())?;
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn link_dir(link: &Path, target: &Path) -> Result<(), String> {
    if !target.is_dir() {
        return Err(format!("missing {}", target.display()));
    }
    link_path(link, target)
}

#[cfg(target_os = "linux")]
fn link_path(link: &Path, target: &Path) -> Result<(), String> {
    if link.symlink_metadata().is_ok() {
        fs::remove_file(link)
            .map_err(|error| format!("could not replace {}: {error}", link.display()))?;
    }
    std::os::unix::fs::symlink(target, link).map_err(|error| {
        format!(
            "could not link {} to {}: {error}",
            link.display(),
            target.display()
        )
    })
}

#[cfg(target_os = "linux")]
fn spawn_proc(
    binary: &Path,
    args: &[&str],
    cwd: &Path,
    log: &Path,
    pipe_stdin: bool,
) -> Result<Proc, String> {
    spawn_proc_with_input(binary, args, cwd, log, pipe_stdin, None)
}

#[cfg(target_os = "linux")]
fn spawn_proc_with_input(
    binary: &Path,
    args: &[&str],
    cwd: &Path,
    log: &Path,
    pipe_stdin: bool,
    input: Option<&fs::File>,
) -> Result<Proc, String> {
    use std::os::unix::process::CommandExt;
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    let log_file = fs::File::create(log)
        .map_err(|error| format!("could not create {}: {error}", log.display()))?;
    let err_file = log_file
        .try_clone()
        .map_err(|error| format!("could not open {}: {error}", log.display()))?;
    let mut command = Command::new(binary);
    command
        .args(args)
        .current_dir(cwd)
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(err_file));
    let console = input
        .map(|file| {
            file.try_clone()
                .map_err(|error| format!("could not clone grid console: {error}"))
        })
        .transpose()?;
    if let Some(file) = input {
        command
            .stdin(Stdio::from(file.try_clone().map_err(|error| {
                format!("could not clone grid console: {error}")
            })?));
    } else if pipe_stdin {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let launch = crate::grid_state::prepare_spawn(binary, args, cwd)?;
    launch.configure(&mut command);
    let mut child = match command.process_group(0).spawn() {
        Ok(child) => child,
        Err(error) => {
            launch.cancel()?;
            return Err(format!("could not start {}: {error}", binary.display()));
        }
    };
    let stdin = console
        .map(|file| Box::new(file) as Box<dyn std::io::Write>)
        .or_else(|| {
            child
                .stdin
                .take()
                .map(|pipe| Box::new(pipe) as Box<dyn std::io::Write>)
        });
    let tracked = match launch.record(&child) {
        Ok(tracked) => tracked,
        Err(error) => {
            stop_child(&mut child);
            if child.try_wait().is_ok_and(|status| status.is_some()) {
                launch.cancel()?;
            }
            return Err(error);
        }
    };
    let listen_pid = child.id();
    Ok(Proc {
        child,
        stdin,
        log: log.to_path_buf(),
        tracked,
        detached: false,
        container: None,
        listen_pid,
    })
}

#[cfg(target_os = "linux")]
fn wait_log(
    child: &mut Child,
    log: &Path,
    needle: &str,
    timeout: Duration,
    passwords: &[String],
) -> Result<(), String> {
    let started = Instant::now();
    loop {
        if live::log_contains(log, needle)? {
            return Ok(());
        }
        match child
            .try_wait()
            .map_err(|error| format!("could not wait for the process: {error}"))?
        {
            Some(status) => {
                return Err(format!(
                    "exited ({status}) before {needle}\n{}",
                    tail(log, passwords)
                ));
            }
            None if started.elapsed() >= timeout => {
                return Err(format!(
                    "timed out waiting for {needle}\n{}",
                    tail(log, passwords)
                ));
            }
            None => thread::sleep(Duration::from_millis(200)),
        }
    }
}

#[cfg(target_os = "linux")]
fn tail(log: &Path, passwords: &[String]) -> String {
    let passwords: Vec<_> = passwords.iter().map(String::as_str).collect();
    live::log_tail_secrets(log, &passwords)
}

#[cfg(target_os = "linux")]
fn proxy_report(paths: &ProxyPaths, passwords: &[String]) -> Result<String, String> {
    let private_n = request_count(&paths.robust_private, passwords)?;
    let public_n = request_count(&paths.robust_public, passwords)?;
    let home_n = request_count(&paths.home, passwords)?;
    let neighbour_n = request_count(&paths.neighbour, passwords)?;
    if private_n == 0 {
        return Err(
            "the Robust private proxy recorded no HTTP requests from the regions".to_string(),
        );
    }
    if home_n == 0 && neighbour_n == 0 {
        return Err("neither region proxy recorded an HTTP request".to_string());
    }
    // The presence capture exists only for a `--region ferroan --rust login`
    // run (Q36g2), so naming it here leaves every other run's line as it was
    // and puts the same password check over the fifth capture as the four. A
    // run that bound it and recorded nothing is refused by
    // `compare_logout_region`, which is the check that owns it.
    let presence = match &paths.presence {
        Some(path) => format!(", presence {}", request_count(path, passwords)?),
        None => String::new(),
    };
    Ok(format!(
        "grid http: robust-private {private_n}, robust-public {public_n}, home {home_n}, neighbour {neighbour_n}{presence}"
    ))
}

#[cfg(target_os = "linux")]
fn request_count(path: &Path, passwords: &[String]) -> Result<usize, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    for password in passwords {
        if contains_secret(&bytes, password) {
            return Err(format!(
                "a proxy capture contains a password ({})",
                path.display()
            ));
        }
    }
    count_http_requests(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// Q909: the one scenario whose name turns the per-step physics record on, decided
/// here once and called by the start that installs it. `run_linux` is the only
/// caller and it is `#[cfg(target_os = "linux")]`, so the predicate is gated with
/// it rather than left for a non-linux build to find dead. Its three neighbours in
/// the same literal stay inline: they pick a probe, not a switch that changes what
/// a run writes to disk.
///
/// It sits at the end of the production half and not beside its caller at 1855
/// because the largest citation into that half is 5312, carried by
/// `docs/found/Q153a.md` and `docs/found/Q482c.md`, neither of them a file this
/// branch owns; 1855 itself is cited by nobody, so rewriting it moves nothing.
/// Inserting above 5312 would renumber a record of what another row read, and the
/// end of the half is the one window that moves no citation out of a file this
/// branch does not own.
#[cfg(target_os = "linux")]
fn scenario_is_the_physics_course(scenario: &str) -> bool {
    scenario == "physics-course"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handoff_runner_carries_exactly_the_documented_pair() {
        // The run_linux guard refuses --hg by runner class, and the docs
        // name the scenarios that class carries. This pins the two together:
        // a later row taking the Handoff runner reddens here instead of
        // drifting from the docs unnoticed.
        let handoff: Vec<&str> = ferroan_bot::register::SCENARIOS
            .iter()
            .filter(|scenario| scenario.runner == ferroan_bot::register::Runner::Handoff)
            .map(|scenario| scenario.name)
            .collect();
        assert_eq!(
            handoff,
            ["store-handoff", "prim-load"],
            "the Handoff runner's scenarios drifted from the documented pair"
        );
    }

    #[test]
    fn hop_griduser_comparison_rejects_a_moved_position() {
        let user = "4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55";
        let row = format!(
            "{user}|00000000-0000-0000-0000-000000000000|<0,0,0>|<0,0,0>|c3e1a9b4-6d27-4f80-91ab-5e8c0d2f7a33|<128, 128, 26.031271>|<1, 0, 0>|False|clock|clock"
        );
        assert!(compare_griduser_observations(&row, &row, user).is_ok());
        let moved = row.replace("<128, 128, 26.031271>", "<128, 128, 30>");
        let error = compare_griduser_observations(&row, &moved, user).expect_err("moved");
        assert!(error.contains("differ"), "{error}");
        assert!(compare_griduser_observations("missing table", &row, user).is_err());
        assert!(compare_griduser_observations("(none)", "(none)", user).is_err());
        let prefixed = format!("{user}-extra|00000000-0000-0000-0000-000000000000|<0,0,0>");
        assert!(compare_griduser_observations(&prefixed, &prefixed, user).is_err());
        let other_column = format!(
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa|{user}|<0,0,0>|<0,0,0>|{user}|<128, 128, 26>|<1, 0, 0>|False|clock|clock"
        );
        assert!(compare_griduser_observations(&other_column, &other_column, user).is_err());
        let settled = row.replace("<128, 128, 26.031271>", "<128, 128, 26.032368>");
        assert!(
            compare_griduser_observations(&row, &settled, user).is_ok(),
            "a 1 mm landing gap stays inside POSITION_SMALLTOLERANCE"
        );
        let within = row.replace("<128, 128, 26.031271>", "<128, 128, 26.07>");
        assert!(
            compare_griduser_observations(&row, &within, user).is_ok(),
            "a gap under POSITION_SMALLTOLERANCE still matches"
        );
        let other_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let two_users = format!("{row} ;; {}", row.replace(user, other_id));
        let other_moved = format!("{row} ;; {}", within.replace(user, other_id));
        assert!(compare_griduser_observations(&two_users, &other_moved, user).is_err());
        let owner_moved = format!("{within} ;; {}", row.replace(user, other_id));
        assert!(compare_griduser_observations(&two_users, &owner_moved, user).is_ok());
        let over = row.replace("<128, 128, 26.031271>", "<128, 128, 26.09>");
        let error = compare_griduser_observations(&row, &over, user).expect_err("over");
        assert!(error.contains("differ"), "{error}");
        let shifted = row.replace("<128, 128, 26.031271>", "<129, 128, 26.032368>");
        assert!(compare_griduser_observations(&row, &shifted, user).is_err());
        let spaced = row.replace("<128, 128, 26.031271>", "<128,128, 26.032368>");
        assert!(compare_griduser_observations(&row, &spaced, user).is_err());
        let home = row.replace("|<0,0,0>|", "|<0, 0, 0.01>|");
        assert!(compare_griduser_observations(&row, &home, user).is_err());
        let look = row.replace("|<1, 0, 0>|", "|<1, 0, 0.01>|");
        assert!(compare_griduser_observations(&row, &look, user).is_err());
        let offline = row.replace("|False|", "|True|");
        assert!(compare_griduser_observations(&row, &offline, user).is_err());
        let extra = format!("{row} ;; {row}");
        assert!(compare_griduser_observations(&row, &extra, user).is_err());
        assert_eq!(HOP_LAST_Z_TOLERANCE.to_bits(), 0.05f32.to_bits());
        let dir = ferroan_testkit::TempDir::new("ferroan-q26f");
        let path = dir.path().join("observation.txt");
        std::fs::write(&path, "abcde").unwrap();
        let error = read_capped_text(&path, 4).unwrap_err();
        assert!(error.contains("http.query-bytes"), "{error}");
        assert_eq!(read_capped_text(&path, 5).unwrap(), "abcde");
    }

    /// A stand-in server whose stop finds its upstream gone, as the C#
    /// neighbour's late CloseAgent does. On drop it calls `upstream_was_gone`,
    /// which shares `note_upstream_gone` with `forward`. The stand-in does not
    /// stop the proxy and does not open a socket.
    #[cfg(target_os = "linux")]
    struct LateCaller(ferroan_capture::ProxyStatus);

    #[cfg(target_os = "linux")]
    impl Drop for LateCaller {
        fn drop(&mut self) {
            self.0.upstream_was_gone();
        }
    }

    /// Four proxies, in `run_linux` order: Robust private, Robust public, home,
    /// neighbour. Literal indexes, so a swapped constant shows. The listeners
    /// are bound here and handed to `start_bound`; each proxy is served on an
    /// upstream `start_bound` binds and holds for the life of the proxies, a
    /// service that is there and gives no answer. Nothing after that asks a
    /// host for a port to refuse.
    #[cfg(target_os = "linux")]
    fn grid_proxies(name: &str) -> (crate::live_proxy::Proxies, Vec<PathBuf>) {
        let names = ["private", "public", "home", "neighbour"];
        let paths: Vec<PathBuf> = names
            .iter()
            .map(|which| {
                crate::repo_root().join(".scratch").join(format!(
                    "stop-order-{name}-{which}-{}.cap",
                    uuid::Uuid::new_v4()
                ))
            })
            .collect();
        let listeners: Vec<std::net::TcpListener> = names
            .iter()
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect();
        let (addresses, proxies) =
            crate::live_proxy::Proxies::start_bound(listeners, &paths).unwrap();
        assert_eq!(addresses.len(), names.len());
        (proxies, paths)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn each_server_is_marked_just_before_it_stops() {
        // Each server's stop finds its own upstream gone: all three are marked.
        // Literal indexes, so a swapped constant shows.
        let (proxies, paths) = grid_proxies("own");
        let mut home = Some(LateCaller(proxies.status(2).unwrap()));
        let mut neighbour = Some(LateCaller(proxies.status(3).unwrap()));
        let mut robust = Some(LateCaller(proxies.status(0).unwrap()));
        stop_in_order([&mut home, &mut neighbour, &mut robust], Some(&proxies));
        assert!(home.is_none() && neighbour.is_none() && robust.is_none());
        for index in [2, 3, 0] {
            let status = proxies.status(index).unwrap();
            assert_eq!(status.refused_after_stop(), 1, "proxy {index}");
            assert_eq!(status.failures(), 0, "proxy {index}");
        }
        // Robust's public proxy is marked with the private one. A late refusal
        // there counts; dropping it from STOP_ORDER leaves the mark unset.
        let robust_public = proxies.status(1).unwrap();
        robust_public.upstream_was_gone();
        assert_eq!(robust_public.refused_after_stop(), 1, "proxy 1");
        assert_eq!(robust_public.failures(), 0, "proxy 1");
        proxies.finish().unwrap();
        for path in paths {
            let _ = fs::remove_file(path);
        }
        // Home's stop finds the neighbour gone while that neighbour is meant to be up.
        let (proxies, paths) = grid_proxies("early");
        let mut home = Some(LateCaller(proxies.status(3).unwrap()));
        let mut neighbour: Option<LateCaller> = None;
        let mut robust: Option<LateCaller> = None;
        stop_in_order([&mut home, &mut neighbour, &mut robust], Some(&proxies));
        let neighbour_status = proxies.status(3).unwrap();
        assert_eq!(neighbour_status.failures(), 1);
        assert_eq!(neighbour_status.refused_after_stop(), 0);
        let error = proxies.finish().unwrap_err();
        assert!(error.contains("recorded 1 failure(s)"), "{error}");
        for path in paths {
            let _ = fs::remove_file(path);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn regions_do_not_link_standalone_databases_or_sqlite_sidecars() {
        let root = crate::repo_root()
            .join(".scratch")
            .join(format!("region-cwd-{}", uuid::Uuid::new_v4()));
        let publish = root.join("publish");
        for (directory, file) in [("inventory", "Libraries.xml"), ("assets", "AssetSets.xml")] {
            fs::create_dir_all(publish.join(directory)).unwrap();
            fs::write(publish.join(directory).join(file), b"test").unwrap();
        }
        fs::write(publish.join("RegionServerDefaults.ini"), b"test").unwrap();
        fs::write(publish.join("OpenSim.Region.Framework.dll"), b"assembly").unwrap();
        fs::create_dir_all(publish.join("config-include")).unwrap();
        fs::write(publish.join("config-include/Grid.ini"), b"grid").unwrap();
        fs::create_dir_all(publish.join("de")).unwrap();
        fs::write(publish.join("de/Satellite.resources.dll"), b"sat").unwrap();
        for (directory, bytes) in [
            ("maptiles", "tile.jpg"),
            ("MeshCache", "cntr"),
            ("ScriptEngines", "state"),
            ("Regions", "Regions.ini"),
            ("assetcache", "blob"),
        ] {
            fs::create_dir_all(publish.join(directory)).unwrap();
            fs::write(publish.join(directory).join(bytes), b"shared").unwrap();
        }
        fs::write(publish.join("OpenSimConsoleHistory.txt"), b"shared").unwrap();
        fs::write(
            publish.join("OpenSim.Server.RegionServer20261118.log"),
            b"shared",
        )
        .unwrap();
        fs::write(publish.join("avatar-texture.dat"), b"shared").unwrap();
        let names = [
            "OpenSim.db",
            "OpenSim.db-wal",
            "OpenSim.db-shm",
            "OpenSim.db-journal",
            "auth.db",
            "inventory.db",
        ];
        for name in names {
            fs::write(publish.join(name), b"standalone state").unwrap();
        }
        for region in ["home", "neighbour"] {
            let cwd = root.join(region);
            prepare_region_cwd(&cwd, &publish, &root).unwrap();
            for name in names {
                assert!(
                    cwd.join(name).symlink_metadata().is_err(),
                    "{region}/{name}"
                );
            }
            for name in [
                "maptiles",
                "MeshCache",
                "ScriptEngines",
                "Regions",
                "assetcache",
                "OpenSimConsoleHistory.txt",
                "OpenSim.Server.RegionServer20261118.log",
                "avatar-texture.dat",
            ] {
                assert!(
                    cwd.join(name).symlink_metadata().is_err(),
                    "{region} linked runtime {name}"
                );
            }
            assert_eq!(
                fs::read(cwd.join("OpenSim.Region.Framework.dll")).unwrap(),
                b"assembly"
            );
            assert_eq!(
                fs::read(cwd.join("config-include/Grid.ini")).unwrap(),
                b"grid"
            );
            assert_eq!(
                fs::read(cwd.join("de/Satellite.resources.dll")).unwrap(),
                b"sat"
            );
            fs::create_dir_all(cwd.join("maptiles")).unwrap();
            fs::write(cwd.join("maptiles/own.jpg"), region).unwrap();
            fs::write(cwd.join("OpenSim.db"), region).unwrap();
        }
        assert_eq!(fs::read(root.join("home/OpenSim.db")).unwrap(), b"home");
        assert_eq!(
            fs::read(root.join("neighbour/OpenSim.db")).unwrap(),
            b"neighbour"
        );
        install_seeded_region_store(&root.join("home")).unwrap();
        assert!(root.join("home/OpenSim.db").is_file());
        assert_ne!(
            fs::read(root.join("home/OpenSim.db")).unwrap(),
            b"standalone state"
        );
        assert_eq!(
            fs::read(publish.join("OpenSim.db")).unwrap(),
            b"standalone state"
        );
        assert_eq!(
            fs::read(publish.join("maptiles/tile.jpg")).unwrap(),
            b"shared"
        );
        assert_eq!(
            fs::read(root.join("home/maptiles/own.jpg")).unwrap(),
            b"home"
        );
        assert_eq!(
            fs::read(root.join("neighbour/maptiles/own.jpg")).unwrap(),
            b"neighbour"
        );
        fs::remove_dir_all(root).unwrap();
    }

    fn sample_region<'a>(capture: Option<&'a str>) -> RegionIni<'a> {
        RegionIni {
            prim_capture: false,
            viewer_cache: false,
            name: HOME_NAME,
            uuid: live::REGION_UUID,
            estate_owner: live::ESTATE_OWNER,
            x: HOME_X,
            y: HOME_Y,
            http_bind: HOME_BIND,
            advertised: ADVERTISED,
            udp_bind: ADVERTISED,
            http_port: 9000,
            regions_dir: "ferroan-regions",
            public_proxy: 8002,
            private_proxy: 8003,
            password: "generated-password",
            console_pass: None,
            capture,
            physics: Physics::Shipped,
            ferroan: false,
            step_log: false,
        }
    }

    #[test]
    fn prim_capture_disables_the_cache_in_the_capture_file_section() {
        let mut region = sample_region(Some("capture-udp.cap"));
        region.prim_capture = true;
        let ini = region_server_ini(&region).unwrap();
        assert_eq!(ini.matches("[ClientStack.LindenUDP]").count(), 1);
        assert!(ini.contains("[ClientStack.LindenUDP]\n    CaptureFile = \"capture-udp.cap\"\n    SupportViewerObjectsCache = false"));
    }

    #[test]
    fn the_profiles_ini_section_carries_the_key_the_pin_reads() {
        // The wiring `--rust profiles` turns on with: the section name and
        // the key `UserProfileModule` reads at `Initialise`
        // (`UserProfileModule.cs` 290), byte for byte — a wrong key name
        // leaves the module silently disabled and nothing else in the suite
        // would notice.
        assert_eq!(
            profiles_ini_section(Some("http://127.0.0.1:37197")),
            "\n[UserProfiles]\n    ProfileServiceURL = \"http://127.0.0.1:37197\"\n"
        );
        // The absent section is the module's disabled shape: nothing pushed.
        assert_eq!(profiles_ini_section(None), "");
    }

    #[test]
    fn viewer_cache_stays_on_for_a_prim_store_capture() {
        let mut region = sample_region(Some("capture-udp.cap"));
        region.prim_capture = true;
        region.viewer_cache = true;
        let ini = region_server_ini(&region).unwrap();
        assert_eq!(ini.matches("SupportViewerObjectsCache").count(), 1);
        assert!(ini.contains("[ClientStack.LindenUDP]\n    CaptureFile = \"capture-udp.cap\"\n    SupportViewerObjectsCache = true"));
    }

    #[test]
    fn a_stored_scene_without_a_capture_still_turns_the_viewer_cache_off() {
        let mut region = sample_region(None);
        region.prim_capture = true;
        let ini = region_server_ini(&region).unwrap();
        assert!(
            ini.ends_with("\n[ClientStack.LindenUDP]\n    SupportViewerObjectsCache = false\n")
        );
        assert!(
            !region_server_ini(&sample_region(None))
                .unwrap()
                .contains("ClientStack")
        );
    }

    #[test]
    fn the_region_ini_points_services_at_the_proxy_and_listens_elsewhere() {
        let ini = region_server_ini(&sample_region(Some("ferroan-capture.cap"))).unwrap();
        assert!(ini.contains("Include-Architecture = \"config-include/Grid.ini\""));
        assert!(ini.contains("bind_ip_address = \"127.0.0.2\""));
        assert!(ini.contains("http_listener_port = 9000"));
        assert!(ini.contains("PublicPort = \"8002\""));
        assert!(ini.contains("PrivatePort = \"8003\""));
        assert!(ini.contains("CaptureFile = \"ferroan-capture.cap\""));
        assert!(!ini.contains("physics ="));
        assert!(!ini.contains("ServiceProbe"));
        let mut basic = sample_region(None);
        basic.physics = Physics::Basic;
        let basic_ini = region_server_ini(&basic).unwrap();
        assert!(basic_ini.contains("physics = basicphysics"));
        assert!(
            basic_ini.find("[Startup]").unwrap()
                < basic_ini.find("physics = basicphysics").unwrap()
        );
        assert!(
            basic_ini.find("physics = basicphysics").unwrap()
                < basic_ini.find("ConsoleHistoryFileEnabled").unwrap()
        );
        assert!(ini.contains("DefaultEstateOwnerPassword = \"generated-password\""));
        assert!(!ini.contains("127.0.0.4"));
        let regions = regions_ini(&sample_region(None));
        assert!(regions.contains("Location = 1000,1000"));
        assert!(regions.contains("InternalAddress = 127.0.0.1"));
        assert!(regions.contains("ExternalHostName = 127.0.0.1"));
        assert!(regions.contains("InternalPort = 9000"));
    }

    /// Q153a: the grid writer takes the pins' keys by the region's own kind,
    /// and the *placement* is what is under test here. `live_args.rs`'s
    /// `the_selection_writes_the_pins_own_literals_and_nothing_else` asserts
    /// the strings the enum returns; this asserts the ini this writer
    /// assembles around them, so a key written outside `[Startup]`, a `[Jolt]`
    /// section appended in the wrong place, or the Ferroan region carrying a
    /// key its own physics reader answers for nothing, each fails here.
    #[test]
    fn the_grid_writer_takes_the_pins_keys_by_the_regions_own_kind() {
        // A C# region takes both keys inside `[Startup]`, and the section that
        // lets the loader take a library the module has no record of, placed
        // where the writer puts it: after `[Architecture]` and before the
        // capture file's `[ClientStack.LindenUDP]`.
        let mut csharp = sample_region(Some("capture-udp.cap"));
        csharp.physics = Physics::Jolt;
        let ini = region_server_ini(&csharp).unwrap();
        for key in ["physics = Jolt", "meshing = Meshmerizer"] {
            assert!(ini.contains(key), "no {key}");
            assert_eq!(ini.matches(key).count(), 1, "{key} appears twice");
            assert!(
                ini.find("[Startup]").unwrap() < ini.find(key).unwrap(),
                "{key} sits outside [Startup]"
            );
            assert!(
                ini.find(key).unwrap() < ini.find("[Network]").unwrap(),
                "{key} sits after [Network]"
            );
        }
        assert!(ini.contains("[Jolt]\n    AllowUnrecordedNative = true\n"));
        assert_eq!(ini.matches("[Jolt]").count(), 1);
        assert!(ini.find("[Architecture]").unwrap() < ini.find("[Jolt]").unwrap());
        assert!(
            ini.find("[Jolt]").unwrap() < ini.find("[ClientStack.LindenUDP]").unwrap(),
            "[Jolt] sits after the capture file's section"
        );

        // The Ferroan region takes the pass-through key Q153c reads and nothing
        // else: no meshing key, Ferroan having no mesher choice to set (D109),
        // and no `[Jolt]` section, whose key it links no native to read.
        let mut ferroan = sample_region(Some("capture-udp.cap"));
        ferroan.physics = Physics::Jolt;
        ferroan.ferroan = true;
        let ini = region_server_ini(&ferroan).unwrap();
        assert!(ini.contains("physics = Jolt"));
        assert!(!ini.contains("meshing"));
        assert!(!ini.contains("[Jolt]"));
        assert!(!ini.contains("AllowUnrecordedNative"));
        assert!(ini.find("[Startup]").unwrap() < ini.find("physics = Jolt").unwrap());
        assert!(ini.find("physics = Jolt").unwrap() < ini.find("[Network]").unwrap());

        // The two selections that are not Jolt carry no `[Jolt]` section, which
        // is what they carried before this row, and the shipped default writes
        // no physics key at all.
        for physics in [Physics::Shipped, Physics::Basic] {
            let mut region = sample_region(Some("capture-udp.cap"));
            region.physics = physics;
            let ini = region_server_ini(&region).unwrap();
            assert!(
                !ini.contains("[Jolt]"),
                "{physics:?} carries a [Jolt] section"
            );
            assert!(
                !ini.contains("AllowUnrecordedNative"),
                "{physics:?} carries the unrecorded key"
            );
        }
        let mut shipped = sample_region(Some("capture-udp.cap"));
        shipped.physics = Physics::Shipped;
        let ini = region_server_ini(&shipped).unwrap();
        assert!(!ini.contains("physics ="));
        assert!(!ini.contains("meshing"));
    }

    #[test]
    fn the_step_log_key_reaches_both_servers_and_only_the_physics_course() {
        // Q909's fourth item. The record is one key both sides read out of the
        // same section, so the assertion that matters is that the key is inside
        // `[Startup]` and byte-identical on a C# region and a Ferroan one: a
        // key only one server reads would leave the pair of logs comparing
        // nothing. The absent key is the default off, which is what every other
        // run's ini keeps.
        let mut quiet = sample_region(Some("capture-udp.cap"));
        quiet.physics = Physics::Jolt;
        let ini = region_server_ini(&quiet).unwrap();
        assert!(!ini.contains("PhysicsStepLog"));

        let mut loud = sample_region(Some("capture-udp.cap"));
        loud.physics = Physics::Jolt;
        loud.step_log = true;
        let csharp = region_server_ini(&loud).unwrap();
        loud.ferroan = true;
        let ferroan = region_server_ini(&loud).unwrap();

        let line = "    PhysicsStepLog = true";
        assert!(csharp.contains(line), "a C# region lost the key");
        assert!(ferroan.contains(line), "a Ferroan region lost the key");
        for ini in [&csharp, &ferroan] {
            let start = ini.find("[Startup]").expect("the [Startup] section");
            let network = ini.find("[Network]").expect("the [Network] section");
            let key = ini.find("PhysicsStepLog").expect("the key");
            assert!(start < key && key < network, "the key left [Startup]");
            // One occurrence, not two: a duplicated section would be a second
            // `[Startup]` and the ini's last value would win on one side only.
            assert_eq!(ini.matches("PhysicsStepLog").count(), 1);
        }
        // The section the two sides agree on carries the same bytes for this
        // key, which is the whole point of choosing `[Startup]`.
        assert_eq!(
            csharp
                .split('\n')
                .find(|l| l.trim() == "PhysicsStepLog = true"),
            ferroan
                .split('\n')
                .find(|l| l.trim() == "PhysicsStepLog = true")
        );
    }

    #[test]
    fn the_physics_course_is_the_one_start_that_turns_the_record_on() {
        // Q909's fourth item, and the middle hop of a chain whose last hop the
        // test immediately above witnesses. That one sets `RegionIni.step_log` by
        // hand and proves the key lands inside `[Startup]`, byte-identical on a C#
        // region and a Ferroan one; nothing in the tree proved that a
        // physics-course start sets the field at all, so replacing
        // `spec.physics_course` at 4574 with a literal `false` left the suite
        // green while the course stopped turning the record on, which the crate
        // entry attributes to this test.
        //
        // The fourteenth draw reddened that claim and it is right: a count over
        // the production half proves the source says what the test expects and
        // not that anything runs it. The decision has since left the unreachable
        // half. `run_linux` calls `scenario_is_the_physics_course` at 1855, a
        // pure predicate the test below executes against every name the scenario
        // registry carries, so which scenario turns the record on is a call a
        // test makes and not a string this file greps for.
        //
        // What is left for this witness is the one hop no test can reach: that
        // `start_region_with`, which is `#[cfg(target_os = "linux")]`, refuses to
        // run before a binary is built and spawns a region process, reads the
        // start's field into `step_log` at 4574 and not a literal. Extracting
        // that hop would move 4574 out from under the five citations
        // `docs/found/Q153d.md` carries at 4555, 4631, 4637, 4653 and 4662, in
        // a file this branch otherwise does not touch, so it stays a text
        // witness and the crate entry says so rather than claiming the switch
        // is witnessed end to end.
        //
        // The repository's own answer for a site a test cannot reach is the
        // source-structure witness, in the shape `smtp.rs`'s queue-counting
        // test and Q849's at `frame.rs` 80107 both use.
        //
        // The file is split at its test module, so every count below is over the
        // production half and not over this module: `sample_region` sets
        // `step_log: false` and the test above sets it to `true`, and either
        // would answer a count taken over the whole file. What the witness cannot
        // see is named here rather than left to be found. That the marker is the
        // scenario's name is witnessed below; that `run_linux` is reached at all
        // on a course run is witnessed by the six legs' `region.log` files and by
        // no test; and the key's own bytes are witnessed by the test above.
        let source = include_str!("grid.rs");
        let (production, _) = source
            .split_once("#[cfg(test)]\nmod tests {")
            .expect("the test module this file is split at");
        let squashed: String = production.chars().filter(|c| !c.is_whitespace()).collect();
        let write = "step_log:spec.physics_course,";

        // One write of the field in the production half, and it reads the start's
        // own marker. Both mutations the finding named move one of the assertions
        // below: a literal `false` keeps this count at one and empties the
        // shorthand-free forms further down, and dropping the course condition
        // empties this one.
        assert_eq!(
            squashed.matches(write).count(),
            1,
            "the record's flag is no longer written from the start's own \
             physics-course marker, so a course run may be carrying no key: the \
             install `step_log: spec.physics_course` is not the one write of the \
             field the production half of `grid.rs` has"
        );
        // Two mentions of the field followed by a colon, and no third: its
        // declaration at 299 and that write. A third is a second write, and the
        // tripwire costs nothing here because the two are the only ones the tree
        // has.
        assert_eq!(
            squashed.matches("step_log:").count(),
            2,
            "the record's flag is written from somewhere other than the course's \
             marker, or its field is declared twice: `step_log:` is not the two \
             mentions the production half of `grid.rs` carries"
        );
        // No literal switch on either side, which is the same claim as the first
        // and is what the finding's own mutation makes.
        assert_eq!(
            squashed.matches("step_log:true,").count(),
            0,
            "a start writes the record's flag on as a literal, so a run that is \
             not the course would carry the key and pay the byte it costs"
        );
        assert_eq!(
            squashed.matches("step_log:false,").count(),
            0,
            "a start writes the record's flag off as a literal, so the course \
             would carry no key however the scenario was named"
        );
        // The marker's own source: the course is the one scenario whose name is
        // `physics-course`, so no other start turns the record on and the course
        // does. This is the hop above the one the first assertion witnesses.
        assert_eq!(
            squashed
                .matches("physics_course:scenario_is_the_physics_course(scenario),")
                .count(),
            1,
            "the physics-course marker is no longer derived from the scenario's \
             name, so which start carries the record is decided somewhere this \
             witness does not read"
        );
        // The install sits in the literal immediately before the file's one call
        // of `region_server_ini`, so the flag is set on the struct that is
        // formatted and not on one built elsewhere and dropped.
        assert_eq!(
            squashed.matches("region_server_ini(&").count(),
            1,
            "`region_server_ini` is called from more than one start, so an \
             install on one of them says nothing about the others"
        );
        let at = squashed.find(write).expect("the install of the flag");
        let call = squashed
            .find("letmutini=region_server_ini(&region)?;")
            .expect("the call that formats the ini");
        assert!(
            at < call,
            "the record's flag is installed on a `RegionIni` the formatting call \
             does not read, so the key a course run carries comes from somewhere \
             else"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_course_is_the_one_scenario_the_record_switch_answers_true_to() {
        // Q909: the decision the source witness above pins is executed here, and
        // the expectation is the registry's own and not a list this test repeats.
        // Every name `ferroan_bot::register::SCENARIOS` carries is asked of the
        // predicate `run_linux` calls at 1855, and exactly one may answer `true`:
        // one that answered `true` for a second name would put the record on a run
        // that is not the course and pay the byte the crate entry counts, and one
        // that answered `true` for none would leave the course silent and the
        // comparator reading two empty logs. The five names in the loop are not in
        // the registry, so they are the same claim from the other side: the name is
        // compared and not matched on a separator, a casing, a prefix or a suffix.
        let named: Vec<&str> = ferroan_bot::register::SCENARIOS
            .iter()
            .filter(|scenario| scenario_is_the_physics_course(scenario.name))
            .map(|scenario| scenario.name)
            .collect();
        assert_eq!(
            named,
            ["physics-course"],
            "the record's switch answers true for a scenario the registry does not \
             name as the course, so a run other than the course may carry the key"
        );
        assert!(
            scenario_is_the_physics_course("physics-course"),
            "the one scenario the record is for answers false, so a course run \
             starts with no key and the comparator has nothing on either side"
        );
        for near in [
            "physics_course",
            "Physics-course",
            "physics-course-2",
            "physics-courses",
            "course",
        ] {
            assert!(
                !scenario_is_the_physics_course(near),
                "{near:?} is not the course and answers true, so the switch is \
                 matched on something other than the scenario's own name"
            );
        }
    }
    /// Q954: the shipped selection's C# witness is asked for by one start, in one
    /// place, under one condition - and the repository's own answer for a site no
    /// test can reach is the source-structure witness, in the shape
    /// [`the_physics_course_is_the_one_start_that_turns_the_record_on`] uses.
    ///
    /// `start_region_with` is `#[cfg(target_os = "linux")]`, refuses to run before
    /// a binary is built and spawns a region process, so the arm that asks
    /// `live::require_shipped_physics` cannot be executed by a test. What the
    /// witness below proves is that the source says what this file claims: the
    /// call exists once, its condition is the selection and not Ferroan's side,
    /// and it sits between the ready wait's two neighbours - after the Basic arm
    /// that shares its shape and before the `require_listen` call that ends the
    /// function. The snapshot the same function takes is witnessed with it,
    /// because the arm reads a window that has to carry the Docker mount's log
    /// folder or the gate refuses a containerized region that started healthy.
    /// A count over the production half proves the source and not that anything
    /// runs it; the run that does is the C# leg of Q954's two-server course,
    /// whose `region.log` carries the ubODE library line the predicate reads.
    /// The control that was fired against this witness is [entry 030]'s, and it
    /// is recorded there beside the measurements it controls rather than in the
    /// item's own found-while-working file, which names four other controls and
    /// not this one: `ODE_MODULE_LINE` mutated to a string no region logs, the C#
    /// leg exiting 1 carrying the refusal, the mutated literal confirmed present
    /// in the binary that ran before the run was trusted, and the refusal kept at
    /// `.scratch/logs/control-cs.log`.
    ///
    /// [entry 030]: ../../docs/testing/entries/live-harness/030-the-shipped-course-walks-on-both-servers-and-the-watcher-was-told-a-different-amount-on-each-side-q954.md
    ///
    /// The witness is not gated on Linux although the arm it reads is: it is a
    /// count over this file's text, so on the two platforms CI also builds it
    /// guards the same sentence there and costs nothing.
    #[test]
    fn the_shipped_selection_asks_the_csharp_region_which_engine_it_started() {
        let source = include_str!("grid.rs");
        let (production, _) = source
            .split_once("#[cfg(test)]\nmod tests {")
            .expect("the test module this file is split at");
        let squashed: String = production.chars().filter(|c| !c.is_whitespace()).collect();
        // The whole arm, condition and call together: a mutation that replaces the
        // selection with a literal, that drops `!spec.ferroan` and asks a Ferroan
        // region for a C# module's line, or that drops the call and keeps the
        // condition, each moves one of the counts below.
        let arm = "ifspec.physics.is_shipped()&&!spec.ferroan\
                   {live::require_shipped_physics(&log,cwd,region.name,&window)?;}";
        assert_eq!(
            squashed.matches(arm).count(),
            1,
            "the shipped selection no longer asks one C# region, under one \
             condition, for the engine it started"
        );
        assert_eq!(
            squashed.matches("live::require_shipped_physics(").count(),
            1,
            "the shipped witness is asked for from more than one start, so an \
             install on one of them says nothing about the others"
        );
        assert_eq!(
            squashed.matches("is_shipped()").count(),
            1,
            "the selection is read somewhere this witness does not look, so a \
             start may ask a different question than the one below"
        );
        // The arm sits inside `start_region_with`, after the Basic arm whose shape
        // it copies and before the `require_listen` call that ends the function -
        // which is also after the wait for `INITIALIZATION COMPLETE`, the two wait
        // calls preceding both. The end anchor is spelled with `region.http_bind`
        // because a bare `require_listen` also answers for Robust's two starts
        // further up the file, and the first of those would put this assertion's
        // second half backwards.
        let basic = squashed
            .find("ifspec.physics.is_basic()&&!spec.ferroan")
            .expect("the Basic arm this witness follows");
        let shipped = squashed
            .find("live::require_shipped_physics(")
            .expect("the shipped call");
        let listen = squashed
            .find("live::require_listen(proc.listen_pid,region.http_bind,region.http_port)?;")
            .expect("the call that ends the function");
        let function = squashed
            .find("fnstart_region_with(")
            .expect("the function the arm is installed in");
        assert!(
            function < basic && basic < shipped && shipped < listen,
            "the shipped witness is no longer inside `start_region_with`, between \
             the Basic arm and the end of the function, so it is not the start's \
             own gate"
        );
        // The snapshot the same arm reads its window from carries the Docker
        // mount's host folder as its extra directory, and that folder is
        // `docker::host_log_dir(name)` -- the one `docker_mounts` mounts at
        // `/app/logdata` and `launch` points `LOGDIR` at -- and not an empty
        // slice. Neither half is reachable by a test: `start_region_with` is
        // Linux-only, refuses to run before a binary is built and launches a
        // container. The unit test beside
        // `the_shipped_selection_is_witnessed_on_the_csharp_side` drives the same
        // layout over two temporary folders and shows the gate passing with the
        // extra directory and refusing without it; what that test cannot show is
        // that the grid's own call passes one, because the call needs a container.
        let snapshot = "letextra=ifdocker{vec![crate::docker::host_log_dir(name)]}\
                       else{Vec::new()};\
                       letwindow=live::snapshot_region_logs(&log,cwd,&extra)?;";
        assert_eq!(
            squashed.matches(snapshot).count(),
            1,
            "the snapshot no longer walks the Docker region's mounted log folder \
             beside the two folders `physics_log_dirs` reaches, so a containerized \
             C# region's own Serilog file is never read and its start is refused"
        );
    }

    #[test]
    fn generated_listeners_stay_inside_the_port_base() {
        let base = 25_000u16;
        let home = base + crate::ports::Slot::Home as u16;
        let public = base + crate::ports::Slot::PublicProxy as u16;
        let private = base + crate::ports::Slot::PrivateProxy as u16;
        let robust_public = base + crate::ports::Slot::RobustPublic as u16;
        let robust_private = base + crate::ports::Slot::RobustPrivate as u16;
        let region = RegionIni {
            http_port: home,
            public_proxy: public,
            private_proxy: private,
            ..sample_region(None)
        };
        let ini = region_server_ini(&region).unwrap();
        let regions = regions_ini(&region);
        let robust = robust_ini(
            ROBUST_BIND,
            robust_public,
            robust_private,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris::local(),
        )
        .unwrap();
        let rendered = format!("{ini}\n{regions}\n{robust}");
        let allowed = [home, public, private, robust_public, robust_private];
        assert!(
            crate::ports::ports_outside(&rendered, &allowed).is_empty(),
            "{rendered}"
        );
        let hardcoded = format!("{rendered}\nhttp_listener_port = 9000\n");
        assert_eq!(
            crate::ports::ports_outside(&hardcoded, &allowed),
            vec![9000]
        );
    }

    #[test]
    fn the_robust_ini_binds_its_own_address_and_has_no_password() {
        let ini = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris::local(),
        )
        .unwrap();
        assert!(ini.contains("bind_ip_address = \"127.0.0.4\""));
        assert!(ini.contains("LLLoginServiceInConnector = \"8002/"));
        assert!(ini.contains("GridServiceConnector = \"8003/"));
        // The full emitted line, indent included: the constant carries none,
        // so a stray space in either emitter reddens here.
        assert!(ini.contains("\n    Region_Ferroan_Test = \"DefaultRegion\"\n"));
        assert!(ini.contains(
            "Data Source=ferroan-robust.db;Version=3;Journal Mode=Wal;BusyTimeout=15000;"
        ));
        assert!(ini.contains(
            "Data Source=ferroan-robust.db.assets;Version=3;Journal Mode=Wal;BusyTimeout=15000;"
        ));
        assert!(ini.contains(
            "Data Source=ferroan-robust.db.auth;Version=3;Journal Mode=Wal;BusyTimeout=15000;"
        ));
        assert_eq!(ini.matches("OpenSim.Data.Null.dll").count(), 2);
        assert!(ini.contains("StorageProvider = \"OpenSim.Data.SQLite.dll\""));
        assert!(ini.contains("DefaultLibrary = \"Libraries.xml\""));
        assert!(!ini.contains("password"));
        assert!(plain("bad;path", "database").is_err());
        assert!(ini.contains("AssetServiceConnector"));
        assert!(ini.contains("AssetLoaderArgs = \"AssetSets.xml\""));
    }

    #[test]
    fn a_rust_asset_uri_replaces_robust_local_assets_and_one_gridcommon_line() {
        let ini = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                asset: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(ini.contains("AssetServerURI = \"http://127.0.0.1:9\""));
        assert!(!ini.contains("AssetServiceConnector"));
        assert!(!ini.contains("OpenSim.Services.AssetService.dll:AssetService"));
        assert!(!ini.contains("ferroan-robust.db.assets"));
        assert!(ini.contains("InventoryInConnector"));
        assert!(ini.contains("DefaultLibrary = \"Libraries.xml\""));
        assert!(
            robust_ini(
                ROBUST_BIND,
                8002,
                8003,
                "ferroan-robust.db",
                "Libraries.xml",
                "AssetSets.xml",
                ServiceUris {
                    asset: Some("http://bad uri"),
                    ..ServiceUris::local()
                },
            )
            .is_err()
        );

        let common = "\
[AssetService]\n    \
    AssetServerURI = \"${Const|PrivURL}:${Const|PrivatePort}\"\n\n\
[InventoryService]\n    \
    InventoryServerURI = \"${Const|PrivURL}:${Const|PrivatePort}\"\n\
    ; RegionHGAssetServerURI = ${Const|BaseURL}:${Const|PublicPort}\n";
        let pointed =
            rewrite_named_server_uri(common, "AssetServerURI", "http://127.0.0.1:9").unwrap();
        assert!(pointed.contains("AssetServerURI = \"http://127.0.0.1:9\""));
        assert!(!pointed.contains("${Const|PrivURL}:${Const|PrivatePort}\"\n\n[Inventory"));
        assert!(pointed.contains("InventoryServerURI = \"${Const|PrivURL}:${Const|PrivatePort}\""));
        assert!(pointed.contains("RegionHGAssetServerURI"));
        assert!(
            rewrite_named_server_uri("[AssetService]\n", "AssetServerURI", "http://127.0.0.1:9")
                .is_err()
        );
        let twice = "AssetServerURI = \"a\"\nAssetServerURI = \"b\"\n";
        assert!(rewrite_named_server_uri(twice, "AssetServerURI", "http://127.0.0.1:9").is_err());
    }

    #[test]
    fn a_rust_account_uri_points_login_at_the_remote_connector() {
        let ini = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                account: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(ini.contains("UserAccountServerURI = \"http://127.0.0.1:9\""));
        assert!(ini.contains(
            "UserAccountService = \"OpenSim.Services.Connectors.dll:UserAccountServicesConnector\""
        ));
        assert!(!ini.contains("UserAccountServiceConnector"));
        assert!(!ini.contains("OpenSim.Services.UserAccountService.dll:UserAccountService"));
        assert!(ini.contains("OpenSim.Services.UserAccountService.dll:GridUserService"));
        assert!(ini.contains("AllowSetPassword = true"));
        assert!(ini.contains("AssetServiceConnector"));
        assert!(!ini.contains("CreateDefaultAvatarEntries"));
        assert!(in_process_user_account(
            "[SERVER]: UserAccountServiceConnector loaded successfully"
        ));
        assert!(in_process_user_account(
            "[USER ACCOUNT SERVICE]: Account created successfully"
        ));
        assert!(!in_process_user_account(
            "[SERVER]: GridUserServiceConnector loaded successfully\n[GRID USER SERVICE]: Starting user grid service"
        ));

        let common = "[UserAccountService]\n    UserAccountServerURI = \"${Const|PrivURL}:${Const|PrivatePort}\"\n";
        let pointed =
            rewrite_named_server_uri(common, "UserAccountServerURI", "http://127.0.0.1:9").unwrap();
        assert!(pointed.contains("UserAccountServerURI = \"http://127.0.0.1:9\""));
        assert!(!pointed.contains("${Const|PrivURL}"));

        let both = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                asset: Some("http://127.0.0.1:9"),
                account: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(both.contains("AssetServerURI = \"http://127.0.0.1:9\""));
        assert!(both.contains("UserAccountServerURI = \"http://127.0.0.1:9\""));
        assert!(!both.contains("AssetServiceConnector"));
        assert!(!both.contains("UserAccountServiceConnector"));
    }

    #[test]
    fn a_rust_auth_uri_omits_the_local_handler_and_shares_the_auth_file() {
        let ini = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "scratch/ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                auth: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(ini.contains("AuthenticationServerURI = \"http://127.0.0.1:9\""));
        assert!(ini.contains(
            "AuthenticationService = \"OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\""
        ));
        assert!(ini.contains(
            "AuthenticationService = \"OpenSim.Services.Connectors.dll:AuthenticationServicesConnector\""
        ));
        assert!(ini.contains("Data Source=scratch/auth.db;Version=3;BusyTimeout=15000;"));
        assert!(!ini.contains("AuthenticationServiceConnector"));
        assert!(!ini.contains("LocalServiceModule = \"OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\""));
        assert!(!ini.contains("AllowSetPassword"));
        assert!(!ini.contains("ferroan-robust.db.auth"));
        assert!(ini.contains("UserAccountServiceConnector"));
        let common = "[AuthenticationService]\n    AuthenticationServerURI = \"${Const|PrivURL}:${Const|PrivatePort}\"\n";
        let pointed =
            rewrite_named_server_uri(common, "AuthenticationServerURI", "http://127.0.0.1:9")
                .unwrap();
        assert!(pointed.contains("AuthenticationServerURI = \"http://127.0.0.1:9\""));
        assert!(!pointed.contains("${Const|PrivURL}"));

        let both = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "scratch/ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                account: Some("http://127.0.0.1:9"),
                auth: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(both.contains("UserAccountServerURI = \"http://127.0.0.1:9\""));
        assert!(both.contains("AuthenticationServerURI = \"http://127.0.0.1:9\""));
        assert!(both.contains(
            "AuthenticationService = \"OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\""
        ));
        assert!(both.contains("Data Source=scratch/auth.db;Version=3;BusyTimeout=15000;"));
        assert!(!both.contains("AllowSetPassword"));
        assert!(!both.contains("AuthenticationServicesConnector"));
    }

    #[test]
    fn rust_griduser_and_agentprefs_point_login_at_the_connectors() {
        let ini = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                griduser: Some("http://127.0.0.1:9"),
                agentprefs: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(ini.contains("GridUserServerURI = \"http://127.0.0.1:9\""));
        assert!(ini.contains(
            "GridUserService = \"OpenSim.Services.Connectors.dll:GridUserServicesConnector\""
        ));
        assert!(!ini.contains("GridUserServiceConnector"));
        assert!(ini.contains(
            "GridUserService = \"OpenSim.Services.UserAccountService.dll:GridUserService\""
        ));
        assert!(ini.contains("AgentPreferencesServerURI = \"http://127.0.0.1:9\""));
        assert!(!ini.contains("AgentPreferencesServiceConnector"));
        assert!(ini.contains("PresenceServiceConnector"));
        assert!(ini.contains(
            "PresenceService = \"OpenSim.Services.PresenceService.dll:PresenceService\""
        ));
        assert!(!in_process_connector(
            "GridUserServicesConnector loaded successfully",
            "GridUserServiceConnector"
        ));
        assert!(in_process_connector(
            "GridUserServiceConnector loaded successfully",
            "GridUserServiceConnector"
        ));
        assert_eq!(
            fold_griduser_row(
                "user|home|<0, 0, 0>|<0, 1, 0>|last|<1, 2, 3>|<0, 0, 1>|true|1795324483|0"
            ),
            "user|home|<0, 0, 0>|<0, 1, 0>|last|<1, 2, 3>|<0, 0, 1>|true|clock|0"
        );
    }

    #[test]
    fn a_presence_uri_keeps_login_in_process_and_sqlite_omits_it() {
        let remote = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                presence: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(remote.contains("PresenceServerURI = \"http://127.0.0.1:9\""));
        assert!(!remote.contains("PresenceServiceConnector"));
        assert!(remote.contains(
            "LocalServiceModule = \"OpenSim.Services.PresenceService.dll:PresenceService\""
        ));
        assert!(remote.contains(
            "PresenceService = \"OpenSim.Services.PresenceService.dll:PresenceService\""
        ));
        assert!(remote.contains("GridUserServiceConnector"));
        let local = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris::local(),
        )
        .unwrap();
        assert!(local.contains("PresenceServiceConnector"));
        assert!(!local.contains("PresenceServerURI"));
        assert!(local.contains("GridUserServiceConnector"));
        assert!(local.contains("AgentPreferencesServiceConnector"));
    }

    /// Q36g2: `--rust login` drops `LLLoginServiceInConnector` from Robust's
    /// `[ServiceList]` the way the other six flags drop theirs, and a
    /// presence URI alongside it keeps the regions' read on the one service
    /// the mounted login writes. The `[LoginService]` section stays — with no
    /// connector nothing loads it — so a run that moves login back to C#
    /// reads the keys it has always read.
    #[test]
    fn a_rust_login_run_drops_the_connector_and_keeps_the_section() {
        let remote = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                login: true,
                presence: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(
            !remote.contains("LLLoginServiceInConnector"),
            "Robust still lists the login connector: {remote}"
        );
        // The section's own heading and its module stay: the line the
        // `[ServiceList]` carried is gone, and the section is not.
        assert!(remote.contains("\n[LoginService]\n"));
        assert!(remote.contains(
            "LocalServiceModule = \"OpenSim.Services.LLLoginService.dll:LLLoginService\""
        ));
        assert!(remote.contains("PresenceServerURI = \"http://127.0.0.1:9\""));
        assert!(!remote.contains("PresenceServiceConnector"));
        // Every other connector the subsumed seven drop is still dropped by
        // its own flag, and the ones login does not subsume stay.
        assert!(remote.contains("GridUserServiceConnector"));
        assert!(remote.contains("AgentPreferencesServiceConnector"));
        // The placeholder shares its template line with the connectors after
        // it, so an empty one leaves no blank line behind in `[ServiceList]`.
        // A blank line there is ini the C# loader reads as the end of the
        // section, which would drop every connector after it.
        let listing = remote
            .split_once("InventoryInConnector")
            .map(|(_, rest)| rest)
            // Anchored on the newline and the indent, so the head ends on a
            // whole line and a trailing partial indent cannot read as blank.
            .and_then(|rest| rest.split_once("\n    MuteListConnector"))
            .map(|(head, _)| head)
            .expect("the [ServiceList] connectors");
        assert!(
            !listing.lines().any(|line| line.trim().is_empty()),
            "the dropped login left a blank line in [ServiceList]: {listing}"
        );
        assert!(listing.contains("FriendsServiceConnector"));
        let local = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris::local(),
        )
        .unwrap();
        assert!(local.contains(
            "    LLLoginServiceInConnector = \"8002/OpenSim.Server.Handlers.dll:LLLoginServiceInConnector\"\n"
        ));
    }

    #[test]
    fn a_rust_avatar_uri_points_login_and_accounts_at_the_connector() {
        let ini = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                avatar: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(ini.contains("AvatarServerURI = \"http://127.0.0.1:9\""));
        assert!(ini.contains(
            "AvatarService = \"OpenSim.Services.Connectors.dll:AvatarServicesConnector\""
        ));
        assert_eq!(
            ini.matches("OpenSim.Services.Connectors.dll:AvatarServicesConnector")
                .count(),
            2
        );
        assert!(!ini.contains("AvatarServiceConnector"));
        assert!(
            !ini.contains(
                "LocalServiceModule = \"OpenSim.Services.AvatarService.dll:AvatarService\""
            )
        );
        assert!(!ini.contains("avatar.db"));
        assert!(ini.contains("CreateDefaultAvatarEntries = true"));
        assert!(ini.contains("UserAccountServiceConnector"));
        assert!(in_process_avatar(
            "[SERVER]: AvatarServiceConnector loaded successfully"
        ));
        assert!(!in_process_avatar(
            "[SERVER]: AvatarServicesConnector loaded successfully"
        ));
        let common =
            "[AvatarService]\n    AvatarServerURI = \"${Const|PrivURL}:${Const|PrivatePort}\"\n";
        let pointed =
            rewrite_named_server_uri(common, "AvatarServerURI", "http://127.0.0.1:9").unwrap();
        assert!(pointed.contains("AvatarServerURI = \"http://127.0.0.1:9\""));
        assert!(!pointed.contains("${Const|PrivURL}"));
        assert!(
            rewrite_named_server_uri("[AvatarService]\n", "AvatarServerURI", "http://127.0.0.1:9")
                .is_err()
        );
        let twice = "AvatarServerURI = \"a\"\nAvatarServerURI = \"b\"\n";
        assert!(rewrite_named_server_uri(twice, "AvatarServerURI", "http://127.0.0.1:9").is_err());

        let both = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                account: Some("http://127.0.0.1:9"),
                avatar: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(both.contains("UserAccountServerURI = \"http://127.0.0.1:9\""));
        assert!(both.contains("AvatarServerURI = \"http://127.0.0.1:9\""));
        assert!(both.contains(
            "AvatarService = \"OpenSim.Services.Connectors.dll:AvatarServicesConnector\""
        ));
        assert!(!both.contains("UserAccountServiceConnector"));
        assert!(!both.contains("AvatarServiceConnector"));
        assert!(!both.contains("CreateDefaultAvatarEntries"));
        assert!(!both.contains("avatar.db"));
    }

    /// Q28g: `--rust inventory` points login and the account service at
    /// `XInventoryServicesConnector` and drops the in-process connector, the
    /// way `--rust avatar` does for the avatar service.
    #[test]
    fn a_rust_inventory_uri_points_login_and_accounts_at_the_connector() {
        const CONNECTOR: &str = "OpenSim.Services.Connectors.dll:XInventoryServicesConnector";
        const LOCAL: &str = "OpenSim.Services.InventoryService.dll:XInventoryService";
        let ini = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                inventory: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(ini.contains("InventoryServerURI = \"http://127.0.0.1:9\""));
        assert_eq!(ini.matches(CONNECTOR).count(), 2, "{ini}");
        assert!(!ini.contains("InventoryInConnector"));
        assert!(!ini.contains(LOCAL), "{ini}");
        // AllowDelete belongs to XInventoryService, which this ini no longer
        // constructs, so the remote section carries the URI alone.
        assert!(!ini.contains("AllowDelete"), "{ini}");
        // The check the run makes is on the server connector's own line, which
        // the client class name does not contain.
        assert!(in_process_connector(
            "[SERVER]: XInventoryInConnector loaded successfully",
            "XInventoryInConnector"
        ));
        assert!(!in_process_connector(
            "[SERVER]: XInventoryServicesConnector loaded successfully",
            "XInventoryInConnector"
        ));

        // The local ini keeps all three: the HTTP handler, the service section
        // and the two services that load the class in process.
        let local = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris::local(),
        )
        .unwrap();
        assert!(local.contains("InventoryInConnector"));
        assert!(!local.contains("InventoryServerURI"));
        assert_eq!(local.matches(LOCAL).count(), 3, "{local}");
        assert!(local.contains("AllowDelete = true"));

        // A remote account section names InventoryService too, the way it
        // names AvatarService when that service is Rust.
        let both = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                account: Some("http://127.0.0.1:9"),
                inventory: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(both.contains("UserAccountServerURI = \"http://127.0.0.1:9\""));
        assert_eq!(both.matches(CONNECTOR).count(), 2, "{both}");
        assert!(!both.contains("UserAccountServiceConnector"));
        assert!(!both.contains("InventoryInConnector"));

        // A URI with a space cannot reach the ini: the connector reads it
        // verbatim and would request a broken URL.
        assert!(
            robust_ini(
                ROBUST_BIND,
                8002,
                8003,
                "ferroan-robust.db",
                "Libraries.xml",
                "AssetSets.xml",
                ServiceUris {
                    inventory: Some("http://bad uri"),
                    ..ServiceUris::local()
                },
            )
            .is_err()
        );
    }

    /// A `RegionStart` with no service URI, for the rewrite list's own test.
    #[cfg(target_os = "linux")]
    fn sample_start() -> RegionStart {
        RegionStart {
            ferroan: false,
            login_only: false,
            name: HOME_NAME,
            uuid: live::REGION_UUID,
            estate_owner: live::ESTATE_OWNER,
            x: HOME_X,
            y: HOME_Y,
            http_bind: HOME_BIND,
            advertised: ADVERTISED,
            udp_bind: ADVERTISED,
            http_port: 9000,
            public_proxy: 8002,
            private_proxy: 8003,
            capture: None,
            asset_uri: None,
            account_uri: None,
            auth_uri: None,
            grid_uri: None,
            griduser_uri: None,
            agentprefs_uri: None,
            profiles_uri: None,
            presence_uri: None,
            avatar_uri: None,
            inventory_uri: None,
            metrics_port: None,
            physics: Physics::Shipped,
            store: RegionStore::Standard,
            parcel_seed: None,
            groups_uri: None,
            patch_materials: false,
            viewer_cache: false,
            objects_culling: false,
            probe_parts: false,
            sit_store: false,
            scripted: None,
            physics_course: false,
            teleport_probe: None,
            remote_console: false,
        }
    }

    /// Q28g: dropping Robust's `XInventoryInConnector` leaves the region's
    /// `InventoryServerURI` pointing at a port that no longer answers, so a
    /// Rust inventory URI has to reach the region's own `GridCommon.ini` the
    /// way the other seven service URIs already do.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_rust_inventory_uri_reaches_the_region_rewrite_list() {
        let mut spec = sample_start();
        assert!(region_service_rewrites(&spec).is_empty());

        spec.inventory_uri = Some("http://127.0.0.1:9".to_string());
        let rewrites = region_service_rewrites(&spec);
        let refs: Vec<(&str, &str)> = rewrites
            .iter()
            .map(|(key, uri)| (*key, uri.as_str()))
            .collect();
        assert_eq!(refs, vec![("InventoryServerURI", "http://127.0.0.1:9")]);

        // The published example carries the key once, so the rewrite lands;
        // a second occurrence is refused rather than silently half-applied.
        let common = "[InventoryService]\n    InventoryServerURI = \"${Const|PrivURL}:${Const|PrivatePort}\"\n";
        let pointed =
            rewrite_named_server_uri(common, "InventoryServerURI", "http://127.0.0.1:9").unwrap();
        assert!(
            pointed.contains("InventoryServerURI = \"http://127.0.0.1:9\""),
            "{pointed}"
        );
        assert!(!pointed.contains("${Const|PrivURL}"), "{pointed}");
        assert!(
            rewrite_named_server_uri(
                "[InventoryService]\n",
                "InventoryServerURI",
                "http://127.0.0.1:9"
            )
            .is_err()
        );
        let twice = "InventoryServerURI = \"a\"\nInventoryServerURI = \"b\"\n";
        assert!(
            rewrite_named_server_uri(twice, "InventoryServerURI", "http://127.0.0.1:9").is_err()
        );

        // Every wired service keeps its own key in the list's own order, and
        // an unwired one adds nothing.
        spec.asset_uri = Some("http://127.0.0.1:10".to_string());
        spec.avatar_uri = Some("http://127.0.0.1:11".to_string());
        spec.griduser_uri = Some("http://127.0.0.1:12".to_string());
        let rewrites = region_service_rewrites(&spec);
        let refs: Vec<(&str, &str)> = rewrites
            .iter()
            .map(|(key, uri)| (*key, uri.as_str()))
            .collect();
        assert_eq!(
            refs,
            vec![
                ("AssetServerURI", "http://127.0.0.1:10"),
                ("GridUserServerURI", "http://127.0.0.1:12"),
                ("AvatarServerURI", "http://127.0.0.1:11"),
                ("InventoryServerURI", "http://127.0.0.1:9"),
            ]
        );
    }

    /// Q28g: a provisioning post goes to the Rust service the `--rust` flag
    /// names, or to Robust's private port when it names none, because each flag
    /// that moves its service drops the connector answering on that port. This
    /// test pins the address helper alone — `--rust inventory` alone leaves
    /// `account_uri` unset, so no live run with that flag reaches
    /// `provision_remote_account` at all. Since Q813b the call site makes its
    /// `CREATEUSERINVENTORY` post only on the `None` arm, so the authentication
    /// post is what still reaches `Some` from there; the drive test below
    /// witnesses both halves and reddens on a revert this test cannot see.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_provisioning_post_goes_to_the_rust_service_or_to_robust() {
        // The Rust service binds the loopback address, never Robust's.
        let rust = rust_service_address(Some("http://127.0.0.1:46139"), 36725).unwrap();
        assert_eq!(rust.ip(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0)).ip());
        assert_eq!(rust.port(), 46139);

        // With no URI the post stays where it has always gone.
        let robust = rust_service_address(None, 36725).unwrap();
        assert_eq!(robust.ip(), SocketAddr::from((ROBUST_BIND, 0)).ip());
        assert_eq!(robust.port(), 36725);

        // The two answers differ, so a redirect that quietly kept Robust's
        // address cannot pass for both.
        assert_ne!(rust, robust);

        // A URI the connector could not request is refused rather than parsed
        // into some other address.
        assert!(rust_service_address(Some("http://bad uri"), 36725).is_err());
        assert!(rust_service_address(Some("not a url"), 36725).is_err());
        assert!(rust_service_address(Some("http://127.0.0.1:99999"), 36725).is_err());
        assert!(rust_service_address(Some("http://192.0.2.1:80"), 36725).is_err());
    }

    /// A loopback stub that answers every post with one body and records what
    /// landed on it — the request path and the body. The body answers all
    /// three of `provision_remote_account`'s content checks at once: it
    /// carries the seed's uuid and the words `Success` and `True`, and never
    /// the password.
    #[cfg(target_os = "linux")]
    struct ProvisionStub {
        port: u16,
        taken: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    #[cfg(target_os = "linux")]
    impl Drop for ProvisionStub {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    #[cfg(target_os = "linux")]
    impl ProvisionStub {
        /// Binds `address` on an OS-assigned port and serves until dropped.
        fn bind(address: &str, uuid: &str) -> ProvisionStub {
            use std::io::{Read, Write};
            use std::net::{Shutdown, TcpListener};
            use std::sync::atomic::Ordering;

            let listener = TcpListener::bind(address).unwrap();
            let port = listener.local_addr().unwrap().port();
            listener.set_nonblocking(true).unwrap();
            let body = format!("True Success {uuid}");
            let taken = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let records = std::sync::Arc::clone(&taken);
            let flag = std::sync::Arc::clone(&stop);
            let thread = std::thread::spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            // The same trap `crates/ferroan-region/tests/
                            // script_outbound_door.rs`'s server had and lost on
                            // `checks (windows-latest)`: an accepted stream
                            // inherits the listener's non-blocking mode on
                            // Windows and not on Linux, and a read timeout does
                            // nothing to a non-blocking stream, so the read
                            // below would answer `WouldBlock` and record an
                            // empty request. Linux does not inherit the mode, so
                            // this stub -- gated to Linux whole -- cannot reach
                            // that leg; the line is here so the trap is not
                            // carried into a gate that widens.
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                            let mut bytes = [0_u8; 4096];
                            let read = stream.read(&mut bytes).unwrap_or(0);
                            let text = String::from_utf8_lossy(&bytes[..read]).into_owned();
                            let (head, request_body) =
                                text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
                            let path = head
                                .lines()
                                .next()
                                .and_then(|line| line.split_whitespace().nth(1))
                                .unwrap_or("")
                                .to_string();
                            records
                                .lock()
                                .unwrap()
                                .push((path, request_body.to_string()));
                            let response = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            );
                            let _ = stream.write_all(response.as_bytes());
                            let _ = stream.shutdown(Shutdown::Both);
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            ProvisionStub {
                port,
                taken,
                stop,
                thread: Some(thread),
            }
        }

        /// The posts recorded so far, as `(path, body)` pairs.
        fn posts(&self) -> Vec<(String, String)> {
            self.taken.lock().unwrap().clone()
        }
    }

    /// Q813b: the call site's witness, in both directions. The test above pins
    /// `rust_service_address` alone; this drives `provision_remote_account`
    /// over loopback stubs and asserts what the `CREATEUSERINVENTORY` post does
    /// in each configuration — nothing at all when the run names a Rust
    /// inventory service, because `create_user` made the skeleton and a second
    /// creation answers the pin's compact `False`
    /// (`XInventoryService.cs` 146-159), and the post on Robust's private port
    /// when it names none, where `XInventoryInConnector` still answers it. A
    /// call site that posted unconditionally reddens here on the first half,
    /// and one that dropped the post altogether reddens on the second.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_inventory_provisioning_post_survives_only_where_no_rust_service_is_named() {
        let uuid = "3f1a9c2e-7b4d-4e8a-9c1f-2d6b5a8e0f34";
        let seed = AccountSeed {
            first: "Probe",
            last: "One",
            password: "a-password-no-body-carries",
            email: "probe.one@invalid.test",
            uuid,
        };

        // The inventory URI set: the account and auth posts share one stub, and
        // the two stores that could have taken the skeleton each carry a stub
        // that must stay empty of it.
        let shared = ProvisionStub::bind("127.0.0.1:0", uuid);
        let inventory = ProvisionStub::bind("127.0.0.1:0", uuid);
        let robust = ProvisionStub::bind("127.0.0.4:0", uuid);
        provision_remote_account(
            &format!("http://127.0.0.1:{}", shared.port),
            Some(&format!("http://127.0.0.1:{}", shared.port)),
            Some(&format!("http://127.0.0.1:{}", inventory.port)),
            robust.port,
            seed,
        )
        .unwrap();
        assert!(
            inventory.posts().is_empty(),
            "the account service made the skeleton, so the Rust inventory service took {:?}",
            inventory.posts()
        );
        assert!(
            robust.posts().is_empty(),
            "the run names a Rust inventory service, but Robust's private port took {:?}",
            robust.posts()
        );
        let shared_posts = shared.posts();
        let mut shared_paths: Vec<&str> =
            shared_posts.iter().map(|(path, _)| path.as_str()).collect();
        shared_paths.sort_unstable();
        assert_eq!(
            shared_paths,
            vec!["/accounts", "/auth/plain"],
            "the two posts that remain are the account row and the password"
        );

        // The inventory URI unset: the account service has no inventory handle,
        // so the same post still goes to Robust's private port, where
        // `XInventoryInConnector` has always answered it.
        let shared_unset = ProvisionStub::bind("127.0.0.1:0", uuid);
        let robust_unset = ProvisionStub::bind("127.0.0.4:0", uuid);
        provision_remote_account(
            &format!("http://127.0.0.1:{}", shared_unset.port),
            None,
            None,
            robust_unset.port,
            seed,
        )
        .unwrap();
        let robust_posts = robust_unset.posts();
        let landed = robust_posts
            .iter()
            .find(|(path, _)| path == "/xinventory")
            .unwrap_or_else(|| {
                panic!(
                    "the unset URI dropped the post, and Robust took {robust_posts:?} instead \
                     of the CREATEUSERINVENTORY it is the only store left that can answer"
                )
            });
        assert!(landed.1.contains("METHOD=CREATEUSERINVENTORY"));
        assert!(landed.1.contains(uuid));
        assert!(
            shared_unset
                .posts()
                .iter()
                .all(|(path, _)| path != "/xinventory"),
            "the unset URI did not reach the Rust service"
        );
    }

    #[test]
    fn a_rust_grid_uri_points_login_and_accounts_at_the_connector() {
        // Q29f: the remote section carries `GridServerURI` alone, the
        // ServiceList handler is gone, and both in-process class references
        // name the connector. `GridServicesConnector.Initialise`
        // (GridServicesConnector.cs 62–83) reads the key and posts to
        // `{uri}/grid`.
        let ini = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                grid: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(ini.contains("GridServerURI = \"http://127.0.0.1:9\""));
        assert_eq!(
            ini.matches("OpenSim.Services.Connectors.dll:GridServicesConnector")
                .count(),
            2,
            "login and the in-process account service"
        );
        assert!(!ini.contains("GridServiceConnector ="));
        assert!(
            !ini.contains("LocalServiceModule = \"OpenSim.Services.GridService.dll:GridService\"")
        );
        assert!(!ini.contains("Region_Ferroan_Test"));
        // The local ini keeps the handler, the module, the Null store and the
        // home region's flag line, and names no remote URI.
        let local = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris::local(),
        )
        .unwrap();
        assert!(local.contains(
            "GridServiceConnector = \"8003/OpenSim.Server.Handlers.dll:GridServiceConnector\""
        ));
        assert!(
            local.contains("LocalServiceModule = \"OpenSim.Services.GridService.dll:GridService\"")
        );
        assert!(local.contains("\n    Region_Ferroan_Test = \"DefaultRegion\"\n"));
        assert_eq!(
            local
                .matches("OpenSim.Services.GridService.dll:GridService")
                .count(),
            3,
            "the ServiceList section module, the [GridService] module and login"
        );
        assert!(!local.contains("GridServerURI"));
        // A remote account section stays without the key: ferroan-robust's
        // account service refuses a set `GridService` (account/open.rs
        // 35–68), and the C# service that reads it does not run then.
        let both = robust_ini(
            ROBUST_BIND,
            8002,
            8003,
            "ferroan-robust.db",
            "Libraries.xml",
            "AssetSets.xml",
            ServiceUris {
                account: Some("http://127.0.0.1:9"),
                grid: Some("http://127.0.0.1:9"),
                ..ServiceUris::local()
            },
        )
        .unwrap();
        assert!(both.contains("UserAccountServerURI = \"http://127.0.0.1:9\""));
        assert_eq!(
            both.matches("OpenSim.Services.Connectors.dll:GridServicesConnector")
                .count(),
            1,
            "login only"
        );
        // The URI itself is checked the way every other service URI is.
        assert!(
            robust_ini(
                ROBUST_BIND,
                8002,
                8003,
                "ferroan-robust.db",
                "Libraries.xml",
                "AssetSets.xml",
                ServiceUris {
                    grid: Some("http://127.0.0.1:9 x"),
                    ..ServiceUris::local()
                },
            )
            .is_err()
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_grid_rewrite_list_carries_every_service_uri() {
        // The list `install_grid_common` walks, with Q29f's grid entry in
        // its place after the auth one, and the one rewrite refusal this
        // half owns. It reads no reference checkout: every byte it asserts
        // on is text this test writes, so it runs on any host and witnesses
        // the list and that refusal alone. The published example is the
        // other test's witness, and that one names its skip when there is
        // no checkout to read rather than standing in a typed literal.
        let bare = RegionStart {
            ferroan: false,
            login_only: false,
            name: HOME_NAME,
            uuid: live::REGION_UUID,
            estate_owner: live::ESTATE_OWNER,
            x: HOME_X,
            y: HOME_Y,
            http_bind: HOME_BIND,
            udp_bind: HOME_BIND,
            advertised: ADVERTISED,
            http_port: 9000,
            public_proxy: 9001,
            private_proxy: 9002,
            capture: None,
            asset_uri: None,
            account_uri: None,
            auth_uri: None,
            grid_uri: None,
            griduser_uri: None,
            agentprefs_uri: None,
            profiles_uri: None,
            presence_uri: None,
            avatar_uri: None,
            inventory_uri: None,
            metrics_port: None,
            physics: Physics::Shipped,
            store: RegionStore::Standard,
            parcel_seed: None,
            groups_uri: None,
            patch_materials: false,
            viewer_cache: false,
            objects_culling: false,
            probe_parts: false,
            sit_store: false,
            scripted: None,
            physics_course: false,
            teleport_probe: None,
            remote_console: false,
        };
        assert!(region_service_rewrites(&bare).is_empty());
        let wired = RegionStart {
            asset_uri: Some("http://127.0.0.1:1".into()),
            account_uri: Some("http://127.0.0.1:2".into()),
            auth_uri: Some("http://127.0.0.1:3".into()),
            grid_uri: Some("http://127.0.0.1:9".into()),
            griduser_uri: Some("http://127.0.0.1:4".into()),
            agentprefs_uri: Some("http://127.0.0.1:5".into()),
            presence_uri: Some("http://127.0.0.1:6".into()),
            avatar_uri: Some("http://127.0.0.1:7".into()),
            ..bare
        };
        let rewrites = region_service_rewrites(&wired);
        let keys: Vec<&str> = rewrites.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            keys,
            [
                "AssetServerURI",
                "UserAccountServerURI",
                "AuthenticationServerURI",
                "GridServerURI",
                "GridUserServerURI",
                "AgentPreferencesServerURI",
                "PresenceServerURI",
                "AvatarServerURI",
            ]
        );
        // A commented line is not an assignment, so this text carries no
        // `GridServerURI` at all and the rewrite refuses it for want of the
        // key. The doubled key's refusal is asserted beside the asset and
        // avatar rewrites, which drive the same function.
        assert!(
            rewrite_named_server_uri(
                "; GridServerURI = \"a\"\n",
                "GridServerURI",
                "http://127.0.0.1:9"
            )
            .is_err()
        );
    }

    /// The published example's witness (Q29f): with a reference checkout the
    /// real `GridCommon.ini.example` is read and every assertion runs against
    /// that text — exactly one `GridServerURI` assignment, under
    /// `[GridService]`, and the rewrite landing on that line alone, the
    /// example's other keys carrying the same placeholders and staying
    /// byte-identical.
    ///
    /// With no checkout the test names the skip and runs nothing. A literal
    /// typed here would witness this test's own input rather than the pin's
    /// file, and the run would stay green with the pin never read; the
    /// rewrite list and the commented-line refusal are the other test's, and
    /// they need no checkout, so nothing is lost on a host without one.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_published_example_carries_one_grid_server_uri_under_the_grid_service_section() {
        let reference = match std::env::var_os("FERROAN_REF").filter(|value| !value.is_empty()) {
            Some(reference) => PathBuf::from(reference),
            None => {
                eprintln!(
                    "skipped the published GridCommon.ini.example witness (no reference checkout; FERROAN_REF unset): the one-assignment and section claims are unwitnessed on this host"
                );
                return;
            }
        };
        let path = reference.join("OpenSim-Tranquillity/Source/OpenSim.Server.RegionServer/AppData/config-include/GridCommon.ini.example");
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
        let (count, section) = grid_server_uri_place(&text);
        assert_eq!(
            count, 1,
            "the published example carries one GridServerURI assignment"
        );
        assert_eq!(section, "GridService");
        let pointed = rewrite_named_server_uri(&text, "GridServerURI", "http://127.0.0.1:9")
            .expect("the example's one GridServerURI");
        assert!(pointed.contains("GridServerURI = \"http://127.0.0.1:9\""));
        assert!(!pointed.contains("GridServerURI = \"${Const|PrivURL}"));
        // The rewrite lands on that line alone: the example's other keys
        // carry the same `${Const|...}` placeholders, so a rewrite that
        // touched more than the grid key changes more than one line.
        let before: Vec<&str> = text.lines().collect();
        let after: Vec<&str> = pointed.lines().collect();
        assert_eq!(before.len(), after.len(), "the rewrite keeps every line");
        let changed: Vec<(&str, &str)> = before
            .iter()
            .zip(after.iter())
            .filter(|(old, new)| *old != *new)
            .map(|(old, new)| (*old, *new))
            .collect();
        assert_eq!(changed.len(), 1, "the rewrite changes one line only");
        let (old, new) = changed[0];
        assert!(old.contains("GridServerURI"), "{old}");
        assert!(
            new.contains("GridServerURI = \"http://127.0.0.1:9\""),
            "{new}"
        );
    }

    /// The number of `GridServerURI` assignments in an ini text and the
    /// section the first sits under; a comment line is not an assignment.
    #[cfg(target_os = "linux")]
    fn grid_server_uri_place(text: &str) -> (usize, String) {
        let mut section = String::new();
        let mut count = 0;
        let mut first = String::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() > 1 {
                section = trimmed[1..trimmed.len() - 1].to_string();
            } else if let Some(rest) = trimmed.strip_prefix("GridServerURI")
                && rest.trim_start().starts_with('=')
            {
                count += 1;
                if count == 1 {
                    first = section.clone();
                }
            }
        }
        (count, first)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_probe_boxes_refuse_a_coordinate_that_leaves_no_room() {
        // Q29f's probe fix: the box corners take their offsets through
        // checked arithmetic, so an extreme cell of a reply fails the probe
        // with its message instead of panicking the harness.
        assert_eq!(shifted(1000, 256, "one region east").unwrap(), 1256);
        assert_eq!(
            shifted(1000, -512, "the wide box's west corner").unwrap(),
            488
        );
        let over = shifted(i32::MAX, 256, "one region east");
        assert!(over.is_err());
        let message = over.err().unwrap();
        assert!(message.contains("grid probe:"), "{message}");
        assert!(message.contains("2147483647"), "{message}");
        assert!(shifted(i32::MIN, -512, "the wide box's west corner").is_err());
    }

    #[test]
    fn persistent_grid_config_advertises_and_trusts_its_direct_bind() {
        for bind in [Ipv4Addr::LOCALHOST, Ipv4Addr::new(192, 0, 2, 7)] {
            let mut region = sample_region(None);
            region.http_bind = bind;
            region.udp_bind = bind;
            region.advertised = bind;
            let server = region_server_ini(&region).unwrap();
            assert!(server.contains(&format!("bind_ip_address = \"{bind}\"")));
            assert!(server.contains(&format!("ControlPlaneTrustedHosts = \"{bind}\"")));
            assert!(server.contains(&format!("BaseHostname = \"{bind}\"")));
            let regions = regions_ini(&region);
            assert!(regions.contains(&format!("InternalAddress = {bind}")));
            assert!(regions.contains(&format!("ExternalHostName = {bind}")));
            let robust = robust_ini(
                bind,
                8002,
                8003,
                "grid.db",
                "library.xml",
                "assets.xml",
                ServiceUris::local(),
            )
            .unwrap();
            assert!(robust.contains(&format!("bind_ip_address = \"{bind}\"")));
            assert!(robust.contains(&format!("login = http://{bind}:8002/")));
        }
    }

    #[test]
    fn a_proxy_capture_counts_requests_and_a_secret_is_visible() {
        use ferroan_capture::{Kind, Record, write_capture};
        let bytes = write_capture(&[
            Record {
                kind: Kind::HttpRequest,
                time_ms: 1,
                bytes: b"POST /grid HTTP/1.1\r\n\r\n".to_vec(),
            },
            Record {
                kind: Kind::HttpResponse,
                time_ms: 2,
                bytes: b"HTTP/1.1 200 OK\r\n\r\n".to_vec(),
            },
        ])
        .unwrap();
        assert_eq!(count_http_requests(&bytes).unwrap(), 1);
        assert!(contains_secret(b"create user secret", "secret"));
        assert!(!contains_secret(b"create user", ""));
        assert!(!contains_secret(b"create user", "secret"));
    }

    /// Q833: the appearance proof's circuit count is the run's login count.
    /// The row that carries the login probe is the `login` row, which is a
    /// `Compare::Login` row, so it logs in twice on either arm; a row without
    /// the probe logs in once on either arm. A count read from `--rust avatar`
    /// reddens here on the second pair.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_login_circuit_count_follows_the_runs_logins_and_not_the_avatar_flag() {
        let row = |name: &str| {
            *ferroan_bot::register::SCENARIOS
                .iter()
                .find(|scenario| scenario.name == name)
                .expect("the scenario list carries the row")
        };
        let login = row("login");
        assert!(login.login_probe, "the login row carries the probe");
        assert_eq!(
            login.compare,
            ferroan_bot::register::Compare::Login,
            "the login row is the login comparison"
        );
        assert_eq!(login_circuits(login, true), 2);
        assert_eq!(login_circuits(login, false), 2);

        let walk = row("walk");
        assert!(!walk.login_probe);
        assert_ne!(
            walk.compare,
            ferroan_bot::register::Compare::Login,
            "the walk row is not the login comparison"
        );
        assert_eq!(login_circuits(walk, true), 1);
        assert_eq!(login_circuits(walk, false), 1);
    }

    // -----------------------------------------------------------------------
    // the second shirt the grid seeds (Q937 FIX 3)
    // -----------------------------------------------------------------------

    /// A `newshirt.dat`-shaped document: a header, a body of lines, and CRLF
    /// terminators throughout, which is the shape the pin's file carries and the
    /// shape `second_shirt_document` splits on.
    fn shirt_test_document(header: &str, body: &[&str]) -> Vec<u8> {
        let mut lines = vec![header.to_owned()];
        lines.extend(body.iter().map(|line| (*line).to_owned()));
        lines.join("\r\n").into_bytes()
    }

    /// The pin's `parameters` block with its first parameter, the shape both the
    /// good document and the refusals below are built from.
    const SHIRT_TEST_BODY: [&str; 4] = ["New Shirt", "", "parameters 1", "781 .78"];

    /// The `ADDITEM` body carries the connector's terms in its order, and the values
    /// the pin's own default shirt carries.
    ///
    /// The key list is transcribed from `XInventoryServicesConnector.AddItem` at
    /// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` 413-446 -- the literal keys
    /// of the dictionary it builds, in the order it writes them -- and the values from
    /// `UserAccountService.CreateDefaultAppearanceEntries`'s shirt (930-943) together
    /// with `InventoryItemBase`'s own defaults for the six fields the pin never
    /// assigns. Neither half is decoration. `XInventoryInConnector.BuildItem` reads
    /// the body's keys by name and refuses a required one it cannot find, so a name
    /// that drifts is a seed that fails on both servers at once, and the order is what
    /// `AddItem` writes, which is what a reader comparing two servers' logs reads.
    ///
    /// Every figure below is written out and not read off the constant the form reads,
    /// for the reason the bot's `the_mesh_offer_carries_one_instance_naming_one_mesh`
    /// gives: the form builds the body *from* those constants, so an assertion that
    /// names the same one on both sides is an identity.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_seeded_shirt_form_carries_the_connector_s_terms_in_its_order() {
        let owner = "77c41e39-38f9-f75a-0000-585989bf0001";
        let folder = "00000000-0000-0000-0000-000000000f05";
        let item = "51540000-0000-4000-8000-000000000001";
        let asset = "00000000-38f9-1111-024e-222222111110";
        let posted = seeded_shirt_form(owner, folder, item, asset);
        let terms: Vec<&str> = posted.split('&').collect();
        // A term with no `=` is the whole term, which is the shape `BuildQueryString`
        // gives an empty value. A nested `fn` and not a closure, because a closure's
        // elided output lifetime is a free one of its own and not the input's, and the
        // two ends of this are the same reference.
        fn key_of(term: &str) -> &str {
            match term.split_once('=') {
                Some((key, _)) => key,
                None => term,
            }
        }
        assert_eq!(
            terms.iter().map(|term| key_of(term)).collect::<Vec<_>>(),
            [
                "METHOD",
                "AssetID",
                "AssetType",
                "Name",
                "Owner",
                "ID",
                "InvType",
                "Folder",
                "CreatorId",
                "CreatorData",
                "Description",
                "NextPermissions",
                "CurrentPermissions",
                "BasePermissions",
                "EveryOnePermissions",
                "GroupPermissions",
                "GroupID",
                "GroupOwned",
                "SalePrice",
                "SaleType",
                "Flags",
                "CreationDate",
                "ExperienceID",
            ],
            "the body carries {} terms and not the connector's 23 in its order",
            terms.len()
        );

        let value = |key: &str| {
            terms
                .iter()
                .copied()
                .find_map(|term| match term.split_once('=') {
                    // A bare term is an empty value, which is the one shape
                    // `BuildQueryString` writes without the `=`.
                    None if term == key => Some(""),
                    Some((name, value)) if name == key => Some(value),
                    _ => None,
                })
        };

        // The four ids and the two names, which are the whole of what the seed chose.
        // A uuid and a digit are both inside `ferroan_http::url_encode`'s safe set, so
        // they go out as themselves; the item's name does not, and the encoded form is
        // the claim -- `BuildQueryString` runs every value through `UrlEncode` and the
        // in-connector decodes it back.
        assert_eq!(value("AssetID"), Some(asset));
        assert_eq!(value("Owner"), Some(owner));
        assert_eq!(value("ID"), Some(item));
        assert_eq!(value("Folder"), Some(folder));
        assert_eq!(
            value("CreatorId"),
            Some(owner),
            "the creator is not the owner"
        );
        let encoded = ferroan_http::url_encode(SHIRT_NAME);
        assert_eq!(
            value("Name"),
            Some(encoded.as_str()),
            "the name went out unencoded, or encoded by something other than `UrlEncode`"
        );
        assert!(
            SHIRT_NAME.contains(' '),
            "the seed's name carries no space, so the encoding above proves nothing"
        );

        // The two empty values, which `BuildQueryString` writes as bare terms and both
        // readers turn back into `string.Empty`. `AddItem` writes `??= string.Empty`
        // for each of them (412-414), so this is what the connector posts for a shirt
        // with neither. The term is asserted present as well as empty, because a bare
        // term and a missing key read alike on the far side and only one of them is a
        // shirt the connector was told about.
        assert_eq!(value("CreatorData"), Some(""));
        assert_eq!(value("Description"), Some(""));
        for bare in ["CreatorData", "Description"] {
            assert!(
                terms.iter().any(|term| key_of(term) == bare),
                "{bare} is not in the body at all, so the empty read above is a missing \
                 key and not a bare term"
            );
        }

        // The pin's numbers, each beside the enum member it names.
        assert_eq!(value("METHOD"), Some("ADDITEM"));
        assert_eq!(value("AssetType"), Some("5"), "AssetType.Clothing");
        assert_eq!(value("InvType"), Some("18"), "InventoryType.Wearable");
        assert_eq!(value("Flags"), Some("4"), "WearableType.Shirt");
        assert_eq!(SHIRT_ASSET_TYPE, 5);
        assert_eq!(SHIRT_INV_TYPE, 18);
        assert_eq!(SHIRT_WORN_FLAGS, 4);
        // `PermissionMask.All`, `Util.cs` 54-91: `0x8e000`, and the comment there
        // records that `All` does not contain `Export`. Five fields, at 937-941.
        for key in [
            "NextPermissions",
            "CurrentPermissions",
            "BasePermissions",
            "EveryOnePermissions",
            "GroupPermissions",
        ] {
            assert_eq!(value(key), Some("581632"), "{key} is not 0x8e000");
        }
        assert_eq!(PERMISSION_ALL, 0x0008_e000);

        // The six fields the pin never assigns, at `InventoryItemBase`'s defaults.
        let nil = "00000000-0000-0000-0000-000000000000";
        assert_eq!(value("GroupID"), Some(nil), "a new item has no group");
        assert_eq!(
            value("ExperienceID"),
            Some(nil),
            "a new item has no experience"
        );
        assert_eq!(value("GroupOwned"), Some("False"));
        assert_eq!(value("SalePrice"), Some("0"));
        assert_eq!(value("SaleType"), Some("0"));
        // `CreationDate` is the second the form was built, which is what
        // `m_creationDate`'s own initialiser produces (`InventoryItemBase.cs` 391).
        let created: i64 = value("CreationDate")
            .unwrap_or_else(|| panic!("the body carries no CreationDate"))
            .parse()
            .unwrap_or_else(|error| panic!("the CreationDate does not parse: {error}"));
        assert!(
            created > 1_700_000_000 && created < 4_102_444_800,
            "the CreationDate is {created}, which is outside the seconds an i32 carries \
             and outside any year this grid can be run in"
        );
    }

    /// The pin's `newshirt.dat` changed in exactly two lines and nothing else, and it
    /// is the file the pin's own clothing index names.
    ///
    /// Read out of the reference checkout under `FERROAN_REF` and not typed here, for
    /// the reason `the_published_example_carries_one_grid_server_uri_under_the_grid_service_section`
    /// gives: a document written into the test would witness the test's own input, and
    /// the run would stay green with the pin never read. With no checkout the test
    /// names the skip and runs nothing; the refusal test below needs no checkout and
    /// witnesses the ten refusals either way, and the run itself reads the file through
    /// the same function from `live::source_dir()`, the staged copy of this same pin.
    ///
    /// Two lines and not one, because the seed changes the asset's name and one of its
    /// parameter values. The name is the reason the second shirt is a second shirt: the
    /// pin ships exactly one, `ClothingAssetSet.xml`'s `Shirt` section, and an asset
    /// posted under the same name as the account's own is not distinguishable from it in
    /// a viewer. The parameter is the reason the posted bytes differ from the pin's in a
    /// value the wearable document carries and not only in a label -- `781` is the
    /// first of the ten the file declares, and `.78` is its default.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_second_shirt_document_changes_two_lines_of_the_pin_s_file() {
        let reference = match std::env::var_os("FERROAN_REF").filter(|value| !value.is_empty()) {
            Some(reference) => PathBuf::from(reference),
            None => {
                eprintln!(
                    "skipped the second-shirt document witness (no reference checkout; FERROAN_REF unset): the two-line claim and the index claim are unwitnessed on this host"
                );
                return;
            }
        };
        let path = reference
            .join("OpenSim-Tranquillity")
            .join(SHIRT_DOCUMENT_PATH);
        let source = fs::read(&path)
            .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
        // The bound the run reads the file under, and the file is inside it by better
        // than a factor of a hundred.
        assert!(
            (source.len() as u64) <= SHIRT_DOCUMENT_BYTES,
            "the pin's file is {} bytes and the read is capped at {}",
            source.len(),
            SHIRT_DOCUMENT_BYTES
        );

        let posted = second_shirt_document(&source).expect("the pin's newshirt.dat documents");
        let before: Vec<&str> = std::str::from_utf8(&source)
            .expect("the pin's file is utf-8")
            .split("\r\n")
            .collect();
        let after: Vec<&str> = std::str::from_utf8(&posted)
            .expect("the posted document is utf-8")
            .split("\r\n")
            .collect();
        assert_eq!(
            before[0], SHIRT_DOCUMENT_HEADER,
            "the header the function requires is not the pin's first line"
        );
        assert_eq!(
            after.len(),
            before.len(),
            "the rewrite changed the line count, {} to {}",
            before.len(),
            after.len()
        );
        assert_eq!(
            posted.ends_with(b"\r\n"),
            source.ends_with(b"\r\n"),
            "the rewrite lost or added the file's final terminator"
        );

        let changed: Vec<(usize, &str, &str)> = before
            .iter()
            .zip(&after)
            .enumerate()
            .filter(|(_, (old, new))| *old != *new)
            .map(|(index, (old, new))| (index, *old, *new))
            .collect();
        assert_eq!(
            changed.len(),
            2,
            "the rewrite changed {} line(s), and the seed claims two: {changed:?}",
            changed.len()
        );

        // The name line, which is the document's second.
        assert_eq!(
            changed[0].0, 1,
            "the name line is line {}, not the second",
            changed[0].0
        );
        assert_eq!(
            changed[0].1, "New Shirt",
            "the pin's second line is not the shirt's name"
        );
        assert_eq!(
            changed[0].2, SHIRT_NAME,
            "the name line is not the seed's name"
        );

        // And the parameter line, which is the first after the block's count and the
        // one whose value the seed changes.
        let count_at = before
            .iter()
            .position(|line| line.starts_with(SHIRT_PARAMETERS))
            .expect("the pin's file declares no parameters block");
        assert_eq!(
            changed[1].0,
            count_at + 1,
            "the rewritten line is {} and not the {} the block's count points at",
            changed[1].0,
            count_at + 1
        );
        let (line, rewritten) = (changed[1].1, changed[1].2);
        assert_eq!(
            line.split_once(' ').map(|(key, _)| key),
            Some(SHIRT_PARAMETER),
            "line {} is `{line}`, whose first word is not {SHIRT_PARAMETER}",
            changed[1].0
        );
        assert_eq!(
            rewritten,
            format!("{SHIRT_PARAMETER} {SHIRT_PARAMETER_VALUE}"),
            "the rewritten line is `{rewritten}`, which is not the one value the seed \
             changes"
        );
        assert_ne!(
            line, rewritten,
            "the parameter was rewritten to what it already was"
        );

        // The file is the one the pin's own index names for the shirt, and the asset id
        // this file's `SHIRT_DOCUMENT_PATH` doc claims is the one the index stores.
        let index = fs::read_to_string(
            path.parent()
                .expect("the shirt's directory")
                .join("ClothingAssetSet.xml"),
        )
        .unwrap_or_else(|error| panic!("could not read ClothingAssetSet.xml: {error}"));
        let shirt = xml_element_of(&index, "Section")
            .expect("the pin's clothing index carries no first section");
        assert!(
            shirt.contains("newshirt.dat")
                && shirt.contains("00000000-38f9-1111-024e-222222111110"),
            "the index's first section is not the shirt's, so SHIRT_DOCUMENT_PATH does not \
             name the file the pin loads as that asset: {shirt}"
        );
    }

    /// A document that is not the pin's shirt is refused by name, on every way it can
    /// fail to be one.
    ///
    /// The refusal is the point of reading the file at run time rather than committing a
    /// copy. The posted bytes are the only copy of the document, so a `newshirt.dat`
    /// that had moved, been renamed or gained a block would be posted as something and
    /// the failure would surface at the end of a live walk as an asset the region could
    /// not decode -- or, worse, as a shirt the region stored and never resolved, which
    /// is the one fault the second probe exists to catch and the one it would then
    /// report as the region's. Each refusal names the file and the reason.
    ///
    /// The count of a block is bounded by the document's own line count rather than
    /// trusted, and the sum is saturating: a `parameters` line naming
    /// `18446744073709551615` parses, and the sum of it and the block's offset would
    /// otherwise overflow a bound that exists to refuse it. That case is asserted as an
    /// error and not as one of the two messages below, because a 32-bit target takes
    /// the parse-failure branch for the same input.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_second_shirt_document_refuses_what_is_not_the_pin_s_shirt() {
        let document = |body: &[&str]| shirt_test_document(SHIRT_DOCUMENT_HEADER, body);
        let reason = |bytes: &[u8]| second_shirt_document(bytes).expect_err("refused");

        // Not utf-8, so there is no line to split on.
        assert!(
            reason(b"LLWearable version 22\r\n\xff\xfe\r\nparameters 1\r\n781 .78\r\n")
                .contains("not utf-8")
        );

        // The wrong header. One version up, which is what a pin move would do.
        assert!(
            reason(&shirt_test_document(
                "LLWearable version 21",
                &SHIRT_TEST_BODY
            ))
            .contains(SHIRT_DOCUMENT_HEADER)
        );

        // No name line at all, so there is no second line to change.
        assert!(reason(&shirt_test_document(SHIRT_DOCUMENT_HEADER, &[])).contains("no name line"));

        // No `parameters` block, so there is no first parameter to change.
        assert!(reason(&document(&["New Shirt", "", "textures 1"])).contains("declares no"));

        // A count of zero, which has no first parameter.
        assert!(
            reason(&document(&["New Shirt", "", "parameters 0", "781 .78"]))
                .contains("names 0 parameters")
        );

        // A count past the end of the document.
        assert!(
            reason(&document(&["New Shirt", "", "parameters 10", "781 .78"]))
                .contains("names 10 parameters")
        );

        // A count that parses and is still larger than the sum can carry.
        assert!(
            second_shirt_document(&document(&[
                "New Shirt",
                "",
                "parameters 18446744073709551615",
                "781 .78",
            ]))
            .is_err()
        );

        // A count that does not parse.
        assert!(
            reason(&document(&["New Shirt", "", "parameters ten", "781 .78"]))
                .contains("does not parse")
        );

        // The first parameter is another one, so the rewrite would change a value the
        // seed never meant to.
        assert!(
            reason(&document(&["New Shirt", "", "parameters 1", "782 .78"]))
                .contains(SHIRT_PARAMETER)
        );

        // The first parameter carries no value.
        assert!(
            reason(&document(&["New Shirt", "", "parameters 1", "781"]))
                .contains("carries no value")
        );

        // And the good one, so the ten refusals above are not the only shape the
        // function accepts: the input with the name line and one parameter value
        // changed, and every other line byte-identical.
        let expected = [
            SHIRT_DOCUMENT_HEADER,
            SHIRT_NAME,
            "",
            "parameters 1",
            &format!("{SHIRT_PARAMETER} {SHIRT_PARAMETER_VALUE}"),
        ]
        .join("\r\n");
        let posted =
            second_shirt_document(&document(&SHIRT_TEST_BODY)).expect("the pin's shape documents");
        assert_eq!(
            std::str::from_utf8(&posted).expect("the posted document is utf-8"),
            expected.as_str(),
            "the good document is not the input with two lines changed"
        );
    }

    /// The posted asset body against the pin's own, which is the half of the seed
    /// no test covered. `asset_xml` in `fsasset_live.rs` had been exercised only
    /// against Ferroan's Rust asset service, and that service's `parse_flags`
    /// (`crates/ferroan-services/src/asset/xml.rs` 375-379) reads a `<Flags>`
    /// element as a number *or* as a name, so a body Robust's C# handler refuses
    /// with `400 BadRequest` was indistinguishable there from one it accepts.
    ///
    /// The reference is the committed fixture pair `tools/asset-oracle` generated
    /// at Pin10 by calling Tranquillity's own `ServerUtils.SerializeResult` for
    /// `AssetBase`: `fixtures/asset/manifest.json` names the pin and records the
    /// `asset/texture` case's `"flags": 0`, and `fixtures/asset/asset/texture.xml`
    /// is that asset's body carrying `<Flags>Normal</Flags>`. Neither half of the
    /// pair is decoration. The value says which flag the pin means and the wire
    /// form says the only spelling its deserializer accepts, and this step reads
    /// neither back: the handler 400s on a number and stores the name.
    ///
    /// The element order is compared as well as the names, because the shape is
    /// what the pin's serializer writes and a hand-built body can drift from it
    /// while every value it carries stays right. The document is the pin's first
    /// two lines and nothing else, so the base64 below is `base64` of those 34
    /// bytes and not a figure read back out of the builder.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_seeded_shirt_asset_body_is_the_shape_the_pin_s_serializer_writes() {
        /// The names of the elements a document opens, in order, skipping the
        /// declaration, the closing tags and any attribute text.
        fn open_tags(text: &str) -> Vec<String> {
            let mut names = Vec::new();
            let mut rest = text;
            while let Some(at) = rest.find('<') {
                rest = &rest[at + 1..];
                let end = rest.find(['>', ' ', '/', '\n']);
                let end = end.unwrap_or(rest.len());
                let name = &rest[..end];
                if !name.is_empty()
                    && !name.starts_with('/')
                    && !name.starts_with('?')
                    && !name.starts_with('!')
                {
                    names.push(name.to_string());
                }
            }
            names
        }

        let root = crate::repo_root();
        let manifest: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(root.join("fixtures/asset/manifest.json"))
                .unwrap_or_else(|error| panic!("could not read the asset manifest: {error}")),
        )
        .expect("the asset manifest is json");
        assert_eq!(
            manifest["tranquillity"].as_str(),
            Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
            "the fixture pair was not generated at the pin this row uses"
        );
        let case = manifest["cases"]
            .as_array()
            .expect("the manifest lists cases")
            .iter()
            .find(|case| case["id"].as_str() == Some("asset/texture"))
            .expect("the manifest lists the asset/texture case");
        assert_eq!(
            case["flags"].as_i64(),
            Some(0),
            "the witness case is not the asset whose flags are zero"
        );
        let file = case["file"]
            .as_str()
            .expect("the case names the file its body is in");
        let reference = fs::read_to_string(root.join("fixtures/asset").join(file))
            .unwrap_or_else(|error| panic!("could not read {file}: {error}"));

        let posted = seeded_shirt_asset_body(
            "00000000-9937-1111-024e-222222111199",
            b"LLWearable version 22\r\nNew Shirt\r\n",
        );
        let posted = std::str::from_utf8(&posted).expect("the body is utf-8");

        assert_eq!(
            open_tags(posted),
            open_tags(&reference),
            "the body does not open the elements the pin's own body opens, in its order"
        );
        assert_eq!(
            xml_text_of(posted, "Flags"),
            xml_text_of(&reference, "Flags"),
            "the flags text is not the name the pin's serializer writes for value 0"
        );
        assert_eq!(
            xml_text_of(posted, "Data"),
            Some("TExXZWFyYWJsZSB2ZXJzaW9uIDIyDQpOZXcgU2hpcnQNCg=="),
            "the body does not carry the document it was given"
        );
        assert_eq!(
            xml_text_of(posted, "Type"),
            Some("5"),
            "AssetType.Clothing is 5"
        );
        assert_eq!(
            xml_text_of(posted, "Name"),
            Some(SHIRT_NAME),
            "the body does not carry the name the item will be told it wears"
        );
        for element in ["ID", "Guid"] {
            assert_eq!(
                xml_text_of(posted, element),
                Some("00000000-9937-1111-024e-222222111199"),
                "<{element}> is not the id the body was given: the pin reads FullID \
                 from the nested Guid and ID from the flat element"
            );
        }
    }

    /// Q937's fourth self-review, `check 2`, and the one finding on the harness
    /// side of the wire rather than on it: `clothing_folder` bounded its reply at
    /// `PROVISION_REPLY_BYTES` on the read and then interpolated the whole
    /// `<folder>` element into six of the seven refusals it makes, so a service
    /// answering a large folder element turned one refusal into a
    /// multi-hundred-kilobyte line of the run log and a second copy of the body
    /// in memory. `clip`'s own doc states the rule -- the bound "is a fine bound
    /// on an allocation and a poor one on a line of a run log" -- and the
    /// no-`<folder>` refusal here and the two in `seed_second_shirt` already went
    /// through it.
    ///
    /// The parse is split out of `clothing_folder` so this test reads the
    /// expression the run does, and the good reply is driven first so the split
    /// is witnessed on the success path and not only on the refusals. Every
    /// refusal is driven with 4096 bytes of filler and asked three things: that
    /// its own words open the line, that the line carries a 200-byte run of the
    /// filler -- so a clip landed and the text was not dropped whole -- and that
    /// it is under 700 characters, which no unclipped refusal can be. The
    /// seventh case, the `<ID>` that is not uuid text, is the one the review did
    /// not name and the same shape; it names the field back rather than the
    /// element, so its clip is on the field.
    #[cfg(target_os = "linux")]
    #[test]
    fn every_folder_reply_refusal_carries_a_clip_and_not_the_whole_element() {
        let fat = "x".repeat(4096);
        let folder = "11111111-2222-3333-4444-555555555555";
        let reply_of = |fields: &str| {
            format!("<ServerResponse><folder type=\"List\">{fields}</folder></ServerResponse>")
        };

        let good = reply_of(&format!(
            "<ID>{folder}</ID>\
             <ParentID>00000000-0000-0000-0000-000000000000</ParentID>\
             <Name>{}</Name><Type>5</Type>",
            FOLDER_CLOTHING_NAME
        ));
        assert_eq!(
            folder_reply(&good).unwrap().to_string(),
            folder,
            "the good reply must still answer the folder it names"
        );

        for (what, reply, prefix) in [
            (
                "no <folder> element at all",
                format!("<ServerResponse><note>{fat}</note></ServerResponse>"),
                "the folder reply carries no <folder> element: ",
            ),
            (
                "no <Type>",
                reply_of(&format!(
                    "<Name>{}</Name><Pad>{fat}</Pad>",
                    FOLDER_CLOTHING_NAME
                )),
                "the folder reply carries no Type: ",
            ),
            (
                "a <Type> that is not Clothing's",
                reply_of(&format!("<Type>{fat}</Type>")),
                "the folder reply is type ",
            ),
            (
                "no <Name>",
                reply_of(&format!("<Type>5</Type><Pad>{fat}</Pad>")),
                "the folder reply carries no Name: ",
            ),
            (
                "a <Name> that is not Clothing's",
                reply_of(&format!("<Type>5</Type><Name>{fat}</Name>")),
                "the folder reply is named `",
            ),
            (
                "no <ID>",
                reply_of(&format!(
                    "<Type>5</Type><Name>{}</Name><Pad>{fat}</Pad>",
                    FOLDER_CLOTHING_NAME
                )),
                "the folder reply carries no ID: ",
            ),
            (
                "an <ID> that is not uuid text",
                reply_of(&format!(
                    "<Type>5</Type><Name>{}</Name><ID>{fat}</ID>",
                    FOLDER_CLOTHING_NAME
                )),
                "the folder reply's ID `",
            ),
        ] {
            let error = folder_reply(&reply).unwrap_err();
            let head: String = error.chars().take(60).collect();
            assert!(
                error.starts_with(prefix),
                "{what}: the line opens `{head}` and not `{prefix}`"
            );
            assert!(
                error.contains(&"x".repeat(200)),
                "{what}: no clipped run of the filler is in the line"
            );
            assert!(
                !error.contains(&fat),
                "{what}: the line carries the whole 4096-byte element"
            );
            assert!(
                error.chars().count() <= 700,
                "{what}: the line is {} characters",
                error.chars().count()
            );
        }
    }
}
