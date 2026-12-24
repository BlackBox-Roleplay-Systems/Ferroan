// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Asset A/B. The region uses the C# asset service, then `ferroan-robust`,
//! through `ferroan-capture http-proxy`. Texture and inventory must pass on
//! both, and the normalized asset HTTP must match.

#[cfg(any(target_os = "linux", test))]
use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
use std::process::ExitCode;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};
#[cfg(target_os = "linux")]
use std::thread;
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

#[cfg(any(target_os = "linux", test))]
use ferroan_capture::{Kind, read_complete_prefix};

#[cfg(target_os = "linux")]
use crate::live;
#[cfg(target_os = "linux")]
use crate::repo_root;

#[cfg(target_os = "linux")]
pub(crate) const KELP: &str = "2a4880b6-b7a3-690a-2049-bfbe38eafb9f";

pub fn compare() -> ExitCode {
    match compare_inner() {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("live: {error}");
            ExitCode::from(1)
        }
    }
}

fn compare_inner() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        compare_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("cargo xtask live assets runs on Linux".to_string())
    }
}

#[cfg(target_os = "linux")]
fn compare_linux() -> Result<String, String> {
    if let Some(pid) = live::standalone_is_up()? {
        return Err(format!(
            "the harness is already up (pid {pid}); run cargo xtask live down first"
        ));
    }
    let _state = crate::grid_state::claim()?;
    live::ensure_region_built()?;
    let seed = seed_database()?;
    let csharp = run_side("csharp", &seed)?;
    let ferroan = run_side("ferroan", &seed)?;
    let left = canonical_http(
        &fs::read(&csharp.capture)
            .map_err(|error| format!("could not read {}: {error}", csharp.capture.display()))?,
    )?;
    let right = canonical_http(
        &fs::read(&ferroan.capture)
            .map_err(|error| format!("could not read {}: {error}", ferroan.capture.display()))?,
    )?;
    if left != right {
        let diff = first_difference(&left, &right);
        return Err(format!(
            "asset HTTP differs\ncsharp: {}\nferroan: {}\n{diff}",
            csharp.capture.display(),
            ferroan.capture.display()
        ));
    }
    Ok(format!(
        "{}\n{}\nassets: match ({} http records)",
        csharp.report,
        ferroan.report,
        left.lines().count()
    ))
}

#[cfg(target_os = "linux")]
struct SideReport {
    report: String,
    capture: PathBuf,
}

#[cfg(target_os = "linux")]
fn run_side(name: &str, seed: &Path) -> Result<SideReport, String> {
    let run = live::scratch_run();
    fs::create_dir_all(&run)
        .map_err(|error| format!("could not create {}: {error}", run.display()))?;
    let database = run.join(format!("assets-{name}.db"));
    fs::copy(seed, &database)
        .map_err(|error| format!("could not copy the asset database: {error}"))?;
    let port = live::allocate_port()?;
    let log = run.join(format!("assets-{name}.log"));
    let mut server = if name == "csharp" {
        start_grid(&database, port, &log, false)?
    } else if name == "ferroan" {
        start_robust(&database, port, &log, false)?
    } else {
        return Err(format!("unknown asset side {name}"));
    };
    wait_service(&mut server, name, port, &log)?;
    let capture = run.join(format!("assets-{name}.cap"));
    let upstream = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let (proxy_port, proxy) = spawn_proxy(upstream, &capture)?;
    let uri = format!("http://127.0.0.1:{proxy_port}");
    println!("live: assets {name} via {uri}");
    let report = live::run_against_assets(&uri, "assets");
    let proxy_result = proxy.finish();
    stop_owned(&mut server);
    proxy_result?;
    let report = report?;
    Ok(SideReport {
        report: format!("assets {name}:\n{report}"),
        capture,
    })
}

#[cfg(target_os = "linux")]
pub(crate) struct Owned {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    stop_on_drop: bool,
    tracked: Option<crate::grid_state::Tracked>,
    container: Option<String>,
    listen_pid: u32,
}

#[cfg(target_os = "linux")]
impl Owned {
    pub(crate) fn pid(&self) -> u32 {
        self.child.id()
    }

    /// The process that serves, which the memory sampler reads.
    pub(crate) fn listen_pid(&self) -> u32 {
        self.listen_pid
    }

    pub(crate) fn detach(mut self) {
        self.stop_on_drop = false;
    }

    /// One console line. The text is not logged: an import line carries the
    /// connection string.
    pub(crate) fn write_console(&mut self, line: &str) -> Result<(), String> {
        let stdin = self.stdin.as_mut().ok_or("the asset console is not open")?;
        std::io::Write::write_all(stdin, line.as_bytes())
            .map_err(|_| "could not write the asset console".to_string())?;
        std::io::Write::flush(stdin)
            .map_err(|_| "could not write the asset console".to_string())?;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
impl Drop for Owned {
    fn drop(&mut self) {
        if self.stop_on_drop {
            stop_owned(self);
        }
    }
}

/// The caller retains this guard until the region and its run state are ready.
#[cfg(target_os = "linux")]
pub(crate) fn start_persistent() -> Result<(Owned, u16), String> {
    let seed = seed_database()?;
    let run = live::scratch_run();
    let database = run.join("assets-live.db");
    // A prior run may have left WAL files beside the database. Replacing only
    // its main file would mix the new seed with those old transactions.
    for suffix in ["", "-wal", "-shm"] {
        let path = run.join(format!("assets-live.db{suffix}"));
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("could not remove {}: {error}", path.display())),
        }
    }
    fs::copy(seed, &database)
        .map_err(|error| format!("could not copy the asset database: {error}"))?;
    let port = live::allocate_port()?;
    let log = run.join("assets-live.log");
    let mut server = start_robust(&database, port, &log, false)?;
    wait_service(&mut server, "ferroan", port, &log)?;
    Ok((server, port))
}

#[cfg(target_os = "linux")]
pub(crate) fn wait_service(
    server: &mut Owned,
    name: &str,
    port: u16,
    log: &Path,
) -> Result<(), String> {
    let started = Instant::now();
    loop {
        if server
            .child
            .try_wait()
            .map_err(|error| format!("could not check {name}: {error}"))?
            .is_some()
        {
            return Err(format!("the {name} asset service exited\n{}", tail(log)));
        }
        if live::require_http_loopback(server.listen_pid, port).is_ok() {
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(60) {
            return Err(format!(
                "the {name} asset service did not listen on 127.0.0.1:{port}\n{}",
                tail(log)
            ));
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// Only the recorded process from this worktree may be stopped by `live down`.
#[cfg(target_os = "linux")]
pub(crate) fn persistent_pid_live(pid: u32, start_time: u64) -> bool {
    if live::process_start_time(pid) != Some(start_time) {
        return false;
    }
    let Ok(bytes) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let args: Vec<_> = bytes.split(|byte| *byte == 0).collect();
    let ini = live::scratch_run().join("robust.ini");
    args.first().is_some_and(|arg| {
        arg.rsplit(|byte| *byte == b'/').next() == Some(b"ferroan-robust".as_slice())
    }) && args
        .windows(2)
        .any(|pair| pair[0] == b"--inimaster" && pair[1] == ini.as_os_str().as_encoded_bytes())
}

#[cfg(target_os = "linux")]
pub(crate) fn stop_persistent(pid: u32, start_time: u64) -> Result<(), String> {
    if !persistent_pid_live(pid, start_time) {
        return Ok(());
    }
    let _ = crate::signal::signal_group(crate::signal::Signal::Term, pid);
    let deadline = Instant::now() + Duration::from_secs(20);
    while persistent_pid_live(pid, start_time) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(100));
    }
    if persistent_pid_live(pid, start_time) {
        let _ = crate::signal::signal_group(crate::signal::Signal::Kill, pid);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while persistent_pid_live(pid, start_time) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(100));
    }
    if persistent_pid_live(pid, start_time) {
        Err(format!("asset service pid {pid} did not exit"))
    } else {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn seed_database() -> Result<PathBuf, String> {
    let run = live::scratch_run();
    fs::create_dir_all(&run)
        .map_err(|error| format!("could not create {}: {error}", run.display()))?;
    let seed = run.join("asset-seed.db");
    if library_texture_stored(&seed)? {
        return Ok(seed);
    }
    let fixture = repo_root().join("fixtures/db/sqlite/AssetStore.db");
    fs::copy(&fixture, &seed)
        .map_err(|error| format!("could not copy {}: {error}", fixture.display()))?;
    let port = live::allocate_port()?;
    let log = run.join("asset-seed.log");
    let mut server = start_robust(&seed, port, &log, true)?;
    let started = Instant::now();
    loop {
        if server
            .child
            .try_wait()
            .map_err(|error| format!("could not check the asset loader: {error}"))?
            .is_some()
        {
            stop_owned(&mut server);
            return Err(format!("the asset loader exited\n{}", tail(&log)));
        }
        if live::require_http_loopback(server.listen_pid, port).is_ok() {
            break;
        }
        if started.elapsed() > Duration::from_secs(180) {
            stop_owned(&mut server);
            return Err(format!(
                "the asset loader did not store the library texture\n{}",
                tail(&log)
            ));
        }
        thread::sleep(Duration::from_millis(200));
    }
    stop_owned(&mut server);
    let _ = Command::new("sqlite3")
        .arg(&seed)
        .arg("PRAGMA wal_checkpoint(TRUNCATE);")
        .output();
    if !library_texture_stored(&seed)? {
        return Err("the library texture disappeared after the loader stopped".to_string());
    }
    Ok(seed)
}

#[cfg(target_os = "linux")]
pub(crate) fn library_texture_stored(database: &Path) -> Result<bool, String> {
    if !database.is_file() {
        return Ok(false);
    }
    let output = Command::new("sqlite3")
        .arg(database)
        .arg(format!(
            "SELECT COUNT(*) FROM assets WHERE UUID = '{KELP}';"
        ))
        .output()
        .map_err(|error| format!("could not query the asset database: {error}"))?;
    if !output.status.success() {
        return Ok(false);
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim() == "1")
}

#[cfg(target_os = "linux")]
fn start_grid(database: &Path, port: u16, log: &Path, load: bool) -> Result<Owned, String> {
    let binary = live::grid_server_binary();
    if !binary.is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    let run = live::scratch_run();
    let empty = run.join("grid-empty");
    fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let ini_path = run.join(if load {
        "grid-seed.ini"
    } else {
        "grid-serve.ini"
    });
    let loader = if load {
        let assets = live::asset_set_path();
        if !assets.is_file() {
            return Err(format!("missing {}", assets.display()));
        }
        format!(
            "    DefaultAssetLoader = \"OpenSim.Framework.AssetLoader.Filesystem.dll\"\n    \
             AssetLoaderArgs = \"{}\"\n",
            assets.display()
        )
    } else {
        "    AssetLoaderEnabled = false\n".to_string()
    };
    let db = database.display();
    let ini = format!(
        "[Const]\n    BaseHostname = \"127.0.0.1\"\n    PublicPort = \"{port}\"\n    \
         PrivatePort = \"{port}\"\n\n[Startup]\n    RegistryLocation = \".\"\n    \
         ConsoleHistoryFileEnabled = false\n    \
         EnableRobustSelfsignedCertSupport = false\n\n[Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         [ServiceList]\n    \
         AssetServiceConnector = \"{port}/OpenSim.Server.Handlers.dll:AssetServiceConnector\"\n\n\
         [DatabaseService]\n    StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={db};Version=3;\"\n\n[AssetService]\n    \
         LocalServiceModule = \"OpenSim.Services.AssetService.dll:AssetService\"\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={db};Version=3;\"\n{loader}"
    );
    live::write_secret(&ini_path, &ini)?;
    spawn_owned(
        &binary,
        &[
            "--inimaster",
            ini_path.to_str().ok_or("grid ini path is not utf-8")?,
            "--inidirectory",
            empty.to_str().ok_or("grid config path is not utf-8")?,
            "--console",
            "basic",
        ],
        binary.parent().unwrap_or(Path::new(".")),
        log,
        true,
        true,
    )
}

#[cfg(target_os = "linux")]
pub(crate) fn seed_library_database() -> Result<PathBuf, String> {
    seed_database()
}

/// Databases one `ferroan-robust` may open for the grid `--rust` services.
///
/// `grid` is a flag, not a database: the grid service runs the Null region
/// store in this process, because the SQLite harness has no region store to
/// share (Q29f).
#[cfg(target_os = "linux")]
pub(crate) struct GridServiceDatabases<'a> {
    pub(crate) asset: Option<&'a Path>,
    pub(crate) account: Option<&'a Path>,
    pub(crate) auth: Option<&'a Path>,
    pub(crate) grid: bool,
    pub(crate) griduser: Option<&'a Path>,
    pub(crate) agentprefs: Option<&'a Path>,
    pub(crate) avatar: Option<&'a Path>,
    pub(crate) groups: Option<&'a Path>,
    /// A copy of the UserProfiles fixture the regions' `ProfileServiceURL`
    /// points at (Q34f). `[UserProfilesService]` alone selects the service.
    pub(crate) profiles: Option<&'a Path>,
    /// A copy of the XInventoryStore fixture the login's reply reads its
    /// inventory sections from (Q36g2), and the store `--rust inventory`
    /// (Q28g) serves. The seventh section the mount requires.
    pub(crate) inventory: Option<&'a Path>,
    /// Presence on the Null provider in this process (Q36g2's decision one).
    /// A flag, not a database: SQLite has no `IPresenceData`, and the sessions
    /// the mounted login's `LoginAgent`/`LogoutAgent` write are the ones the
    /// C# regions' `PresenceServerURI` and the settle probes read.
    pub(crate) presence: bool,
    /// The pin's `inventory/Libraries.xml` and the `[LoginService]` section
    /// that selects the native service (Q36g1's mount, wired by Q36g2).
    /// `None` leaves login off and writes neither `[LibraryService]` nor
    /// `[LoginService]`. The friends service stays unconfigured: the mount
    /// refuses a `FriendsService` key the grid carries no section for, and
    /// the key's absence is the pin's own null path at `LLLoginService.cs`
    /// 658, which skips the fetch and leaves the reply's friends section
    /// empty — the same answer a compare's C# side gives when its own key is
    /// blank.
    pub(crate) login: Option<&'a Path>,
}

/// One `ferroan-robust` for the grid `--rust` services named here.
///
/// An asset database is the seeded library store. An account database is a
/// copy of the UserAccount fixture, not Robust's file. An auth database is a
/// copy of the AuthStore fixture. An avatar database is a copy of the Avatar
/// fixture, not Robust's file. A groups database is the seeded
/// `os_groups_Store` the regions' remote connector posts to: `[Groups]` alone
/// selects the connector in an ini without a connector list, the way the
/// estate and Experience connectors are selected, and a griduser database
/// beside it is what the members read. An inventory database is a copy of the
/// `XInventoryStore` fixture, which the pin ships as an empty schema.
/// Asset-only keeps the ini the harness used before accounts were wired.
#[cfg(target_os = "linux")]
pub(crate) fn start_grid_services(
    databases: GridServiceDatabases<'_>,
    port: u16,
    metrics_port: Option<u16>,
    log: &Path,
    ini_path: &Path,
    docker: bool,
) -> Result<Owned, String> {
    let ini = services_ini(databases, port, metrics_port)?;
    let binary = if docker {
        PathBuf::new()
    } else {
        live::build_binary("ferroan-robust")?
    };
    let empty = ini_path
        .parent()
        .unwrap_or(Path::new("."))
        .join("rust-empty");
    fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    live::write_secret(ini_path, &ini)?;
    let ini_arg = ini_path.to_str().ok_or("service ini path is not utf-8")?;
    let empty_arg = empty.to_str().ok_or("service config path is not utf-8")?;
    let mut server = if docker {
        let workdir = ini_path.parent().ok_or("service ini path has no parent")?;
        let args = vec![
            "--inimaster".to_string(),
            ini_arg.to_string(),
            "--inidirectory".to_string(),
            empty_arg.to_string(),
        ];
        let live_root = live::live_root();
        let logdata = crate::docker::host_log_dir(crate::docker::NAME_ASSETS);
        let mounts = vec![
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
        ];
        let attached = crate::docker::launch(crate::docker::LaunchRequest {
            name: crate::docker::NAME_ASSETS,
            image: crate::docker::ROBUST_IMAGE,
            entrypoint: None,
            args: &args,
            workdir,
            log,
            pipe_stdin: false,
            detach: false,
            mounts: &mounts,
            track: true,
            redact: &[],
        })?;
        owned_from_attached(attached)?
    } else {
        spawn_owned(
            &binary,
            &["--inimaster", ini_arg, "--inidirectory", empty_arg],
            &repo_root(),
            log,
            false,
            true,
        )?
    };
    if let Err(error) = wait_service(&mut server, "ferroan", port, log) {
        stop_owned(&mut server);
        return Err(error);
    }
    Ok(server)
}

/// The `[UserAccountService]` plugin keys `services_ini` appends after
/// `AllowCreateUser`, in the order the C# Robust ini writes them
/// (`xtask/src/grid.rs` 681, 682 and 684), each one gated on the database this
/// process serves. The C# ini writes all three unconditionally in its
/// in-process branch because that Robust has every database; this ini must not
/// name a service its own sections do not open, or `AccountHttp::open_with`
/// refuses the key for want of a handle
/// (`crates/ferroan-services/src/account/open.rs` 127-132) instead of loading
/// the plugin the pin loads at `UserAccountService.cs` 76-82.
///
/// `CreateDefaultAvatarEntries` is written only with `InventoryService`, which
/// is the whole of the pin's reach for it: 841 sits inside the
/// `m_InventoryService != null` test at 827, so a `true` with no inventory
/// handle is never read and would claim a behaviour the process does not have.
/// An inventory handle with no avatar handle is a different case, and the pin
/// serves it. 843 sends an empty `model` to `CreateDefaultAppearanceEntries`
/// (856-983), which builds the six items and the six current-outfit links and
/// then guards its own appearance block with `if (m_AvatarService != null)` at
/// 962; `EstablishAppearance` (985-1033) is the sibling 846 reaches for a
/// non-empty `model`, and 1010 is the only unconditional read of the field.
/// The recording carries the case: `no-avatar-service` in
/// `fixtures/useraccount/service.json` names the flag with `avatar: "none"` and
/// counts 22 folders, 12 items, 6 links and 0 `Avatars` rows. So this ini
/// writes the flag there too, and `create_user` answers it the same way —
/// `account/service.rs` 439 skips the `set_appearance` under
/// `if let Some(avatar)` exactly where the pin skips 962. A run naming a model
/// and no avatar service does reach `EstablishAppearance`, and this build
/// refuses it `StoreError::NoAvatarPlugin`, which is the pin's
/// `NullReferenceException` at 1010 answered as an error; the account row
/// stored at 791 stays either way.
#[cfg(target_os = "linux")]
fn account_plugin_keys(inventory: bool, avatar: bool) -> String {
    let mut keys = String::new();
    if inventory {
        keys.push_str(
            "\n    InventoryService = \"OpenSim.Services.InventoryService.dll:XInventoryService\"",
        );
    }
    if avatar {
        keys.push_str("\n    AvatarService = \"OpenSim.Services.AvatarService.dll:AvatarService\"");
    }
    if inventory {
        keys.push_str("\n    CreateDefaultAvatarEntries = true");
    }
    keys
}

/// The `ferroan-robust` ini for the services `databases` names, built in the
/// order the sections appear in the file. Split out of `start_grid_services`
/// so the grid flag line and the section separators carry a unit test (Q29f).
/// The inventory section carries `AllowDelete`, the value the C# Robust ini
/// in `xtask/src/grid.rs` writes for the same service; a missing key reads as
/// true at the pin (`XInventoryService.cs` 45, read at 77) and
/// `ferroan-services` refuses a value that is not a boolean.
#[cfg(target_os = "linux")]
fn services_ini(
    databases: GridServiceDatabases<'_>,
    port: u16,
    metrics_port: Option<u16>,
) -> Result<String, String> {
    let GridServiceDatabases {
        asset: asset_database,
        account: account_database,
        auth: auth_database,
        grid: grid_service,
        griduser: griduser_database,
        agentprefs: agentprefs_database,
        avatar: avatar_database,
        groups: groups_database,
        profiles: profiles_database,
        inventory: inventory_database,
        presence: presence_service,
        login: login_library,
    } = databases;
    // The three `[UserAccountService]` keys the C# Robust ini sets and this one
    // did not (`xtask/src/grid.rs` 675-685, measured in `docs/found/Q813.md`
    // question 3). Each plugin key is written only when this process serves the
    // service it names, because `AccountHttp::open_with` refuses a key with no
    // handle behind it rather than opening a second pool on the store; the flag
    // names no service, and is written when the inventory key is, which is the
    // whole of `CreateUser`'s reach for it (841 sits inside the
    // `m_InventoryService != null` test at 827, and an empty `model` then takes
    // `CreateDefaultAppearanceEntries`, which guards its own appearance block at
    // 962 and not `EstablishAppearance` at 1010).
    let inventory_plugin = inventory_database.is_some();
    let avatar_plugin = avatar_database.is_some();
    if !grid_service
        && asset_database.is_none()
        && account_database.is_none()
        && auth_database.is_none()
        && griduser_database.is_none()
        && agentprefs_database.is_none()
        && avatar_database.is_none()
        && groups_database.is_none()
        && profiles_database.is_none()
        && inventory_database.is_none()
        && !presence_service
        && login_library.is_none()
    {
        return Err(
            "ferroan-robust needs an asset, account, auth, griduser, agentprefs, avatar, groups, profiles or inventory database, presence, the grid service or the login service"
                .to_string(),
        );
    }
    let mut ini = format!("[Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n");
    if let Some(database) = asset_database {
        let db = database.display();
        ini.push_str(&format!(
            "[AssetService]\n    \
             LocalServiceModule = \"OpenSim.Services.AssetService.dll:AssetService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n"
        ));
    }
    if let Some(database) = account_database {
        if asset_database.is_some() {
            ini.push('\n');
        }
        let db = database.display();
        ini.push_str(&format!(
            "[UserAccountService]\n    \
             LocalServiceModule = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n    \
             AllowCreateUser = true{plugins}\n",
            plugins = account_plugin_keys(inventory_plugin, avatar_plugin)
        ));
    }
    if let Some(database) = auth_database {
        if asset_database.is_some() || account_database.is_some() {
            ini.push('\n');
        }
        let db = database.display();
        ini.push_str(&format!(
            "[AuthenticationService]\n    \
             LocalServiceModule = \"OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n    \
             AllowSetPassword = true\n"
        ));
    }
    if let Some(database) = griduser_database {
        if asset_database.is_some() || account_database.is_some() || auth_database.is_some() {
            ini.push('\n');
        }
        let db = database.display();
        ini.push_str(&format!(
            "[GridUserService]\n    \
             LocalServiceModule = \"OpenSim.Services.UserAccountService.dll:GridUserService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n"
        ));
    }
    if let Some(database) = agentprefs_database {
        if asset_database.is_some()
            || account_database.is_some()
            || auth_database.is_some()
            || griduser_database.is_some()
        {
            ini.push('\n');
        }
        let db = database.display();
        ini.push_str(&format!(
            "[AgentPreferencesService]\n    \
             LocalServiceModule = \"OpenSim.Services.UserAccountService.dll:AgentPreferencesService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n"
        ));
    }
    if let Some(database) = avatar_database {
        if asset_database.is_some()
            || account_database.is_some()
            || auth_database.is_some()
            || griduser_database.is_some()
            || agentprefs_database.is_some()
        {
            ini.push('\n');
        }
        let db = database.display();
        ini.push_str(&format!(
            "[AvatarService]\n    \
             LocalServiceModule = \"OpenSim.Services.AvatarService.dll:AvatarService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n"
        ));
    }
    if grid_service {
        if asset_database.is_some()
            || account_database.is_some()
            || auth_database.is_some()
            || griduser_database.is_some()
            || agentprefs_database.is_some()
            || avatar_database.is_some()
        {
            ini.push('\n');
        }
        // The grid service keeps its registrations in this process: the
        // SQLite harness has no region store to share, and Robust's own
        // `[GridService]` section runs the same Null provider. The flag line
        // is the shared constant, so the home region carries its
        // `DefaultRegion` bit whichever grid service the regions register
        // with (Q29f).
        ini.push_str(&format!(
            "[GridService]\n    \
             LocalServiceModule = \"OpenSim.Services.GridService.dll:GridService\"\n    \
             ;; SQLite has no IRegionData. Null keeps the region table in this process.\n    \
             StorageProvider = \"OpenSim.Data.Null.dll\"\n    \
             {flag}\n",
            flag = crate::grid::GRID_HOME_FLAG_LINE
        ));
    }
    if let Some(database) = groups_database {
        if asset_database.is_some()
            || account_database.is_some()
            || auth_database.is_some()
            || griduser_database.is_some()
            || agentprefs_database.is_some()
            || avatar_database.is_some()
            || grid_service
        {
            ini.push('\n');
        }
        // `[Groups]` alone selects the connector in an ini without a
        // connector list, and the Realm default is the store's own; the
        // SecretKey stays unset, so the region posts without the header and
        // the gate opens, as on a grid whose shipped example leaves it out.
        let db = database.display();
        ini.push_str(&format!(
            "[Groups]\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n"
        ));
    }
    if let Some(database) = profiles_database {
        if asset_database.is_some()
            || account_database.is_some()
            || auth_database.is_some()
            || griduser_database.is_some()
            || agentprefs_database.is_some()
            || avatar_database.is_some()
            || grid_service
            || groups_database.is_some()
        {
            ini.push('\n');
        }
        // `[UserProfilesService]` selects the service in an ini without a
        // connector list, the way `[Groups]` selects the groups connector.
        // `Enabled = true` is the pin's own gate: `UserProfilesConnector.cs`
        // 71-75 returns before the plugin load without it, and the section
        // then registers nothing (`UserProfilesConnector.cs` 67-75). The
        // `UserAccountService` key names the plugin the service loads for
        // the preference email lookups (`UserProfilesService.cs` 49-60);
        // with no `[UserAccountService]` section to read, the open degrades
        // to the settings-error refusal Q34e recorded, exactly as the pin's
        // `LoadPlugin` null does. The database must already be a
        // UserProfiles store; this program creates and migrates neither.
        let db = database.display();
        ini.push_str(&format!(
            "[UserProfilesService]\n    \
             Enabled = true\n    \
             LocalServiceModule = \"OpenSim.Services.UserProfilesService.dll:UserProfilesService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n    \
             UserAccountService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n"
        ));
    }
    // The three sections Q36g2's login adds, appended after the ones above
    // and before `[Monitoring]`. Each takes the same separator the sections
    // above take: `[Network]`'s own block already ends on a blank line, so a
    // section that is first in the file needs none and one that follows
    // another takes exactly one. The sections above spell that out with a
    // per-section `if` over every field before it; these three read the
    // accumulated text instead, which is the same rule and stays correct as
    // the list grows.
    let lead = |text: &str| if text.ends_with("\n\n") { "" } else { "\n" };
    if let Some(database) = inventory_database {
        // `[InventoryService]` selects the service in an ini with no
        // connector list, the way `[Groups]` does, and the login's reply
        // reads its inventory sections from this store (Q36g2). `--rust
        // inventory` (Q28g) points the regions and the login at the same
        // store. `AllowDelete` is the value the C# Robust ini in
        // `xtask/src/grid.rs` writes for the service, and a missing key
        // reads as true at the pin (`XInventoryService.cs` 45, read at 77).
        let db = database.display();
        ini.push_str(lead(&ini));
        ini.push_str(&format!(
            "[InventoryService]\n    \
             LocalServiceModule = \"OpenSim.Services.InventoryService.dll:XInventoryService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source={db};Version=3;\"\n    \
             AllowDelete = true\n"
        ));
    }
    if presence_service {
        // Q36g2's decision one. SQLite has no `IPresenceData`, so the Null
        // provider keeps the sessions in this process — the one the mounted
        // login's `LoginAgent`/`LogoutAgent` write and the C# regions'
        // `PresenceServerURI` and the settle probes read. A second instance
        // anywhere else would print pass lines over divergent state.
        let separator = lead(&ini);
        ini.push_str(separator);
        ini.push_str(
            "[PresenceService]\n    \
             LocalServiceModule = \"OpenSim.Services.PresenceService.dll:PresenceService\"\n    \
             ;; SQLite has no IPresenceData. Null keeps sessions in this process.\n    \
             StorageProvider = \"OpenSim.Data.Null.dll\"\n",
        );
    }
    if let Some(library) = login_library {
        // Q36g1's mount, wired by Q36g2. The two required keys are the
        // pin's own (`LLLoginService.cs` 236–238, checked last); the library
        // key and its section are what the reply's library sections read,
        // and the mount refuses the startup naming the path when the tree
        // will not open rather than serve the LLSD login's `Internal Error`
        // on every account (TB350). The module is the pin's and the only one
        // this build serves. `AllowRemoteSetLoginLevel` stays off, the
        // harness ini's own value, so `set_login_level` answers the gate's
        // `{"success": "false"}`.
        let db = library.display();
        let separator = lead(&ini);
        ini.push_str(separator);
        ini.push_str(&format!(
            "[LibraryService]\n    \
             LibraryName = \"OpenSim Library\"\n    \
             DefaultLibrary = \"{db}\"\n\n\
             [LoginService]\n    \
             LocalServiceModule = \"{module}\"\n    \
             UserAccountService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n    \
             AuthenticationService = \"OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\"\n    \
             LibraryService = \"OpenSim.Services.InventoryService.dll:LibraryService\"\n    \
             WelcomeMessage = \"Welcome, Avatar!\"\n    \
             AllowRemoteSetLoginLevel = \"false\"\n    \
             AllowLoginFallbackToAnyRegion = false\n\n\
             [GridInfoService]\n    \
             login = http://127.0.0.1:{port}/\n    \
             gridname = \"Ferroan Test Grid\"\n    \
             gridnick = \"ferroan\"\n",
            module = ferroan_services::login::PIN_MODULE,
        ));
        // Q816: the grid-info surface moves to `ferroan-robust` with the
        // login. `grid.rs`'s `robust_ini` templates `[GridInfoService]` for
        // C# Robust unconditionally, and this carries the same three values
        // with one difference: `login` names *this* process's port, because
        // that is the URL a Grid Manager is told to log in at and the one
        // whose root the merged dispatch (`BaseHttpServer.cs` 659-693) now
        // answers `get_grid_info` on. The section was unreachable before Q816
        // — `main.rs` refused it beside `[LoginService]` — and
        // `status.rs`'s three simple-stream routes read it, so `/get_grid_info`
        // answers on the printed login URL.
    }
    if let Some(metrics) = metrics_port {
        ini.push_str(&format!(
            "\n[Monitoring]\n    Metrics = true\n    Listen = \"127.0.0.1:{metrics}\"\n"
        ));
    }
    Ok(ini)
}

#[cfg(target_os = "linux")]
fn start_robust(database: &Path, port: u16, log: &Path, load: bool) -> Result<Owned, String> {
    let binary = live::build_binary("ferroan-robust")?;
    let run = live::scratch_run();
    let empty = run.join("grid-empty");
    fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let ini_path = run.join(if load {
        "robust-seed.ini"
    } else {
        "robust.ini"
    });
    let loader = if load {
        let assets = live::asset_set_path();
        if !assets.is_file() {
            return Err(format!("missing {}", assets.display()));
        }
        let text = assets.display().to_string();
        if text.contains('"') {
            return Err("asset set path contains a quote".to_string());
        }
        format!(
            "    DefaultAssetLoader = \"OpenSim.Framework.AssetLoader.Filesystem.dll\"\n    \
             AssetLoaderArgs = \"{text}\"\n"
        )
    } else {
        String::new()
    };
    let db = database.display();
    let ini = format!(
        "[Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n[AssetService]\n    \
         LocalServiceModule = \"OpenSim.Services.AssetService.dll:AssetService\"\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={db};Version=3;\"\n{loader}"
    );
    live::write_secret(&ini_path, &ini)?;
    spawn_owned(
        &binary,
        &[
            "--inimaster",
            ini_path.to_str().ok_or("robust ini path is not utf-8")?,
            "--inidirectory",
            empty.to_str().ok_or("robust config path is not utf-8")?,
        ],
        &repo_root(),
        log,
        false,
        true,
    )
}

#[cfg(target_os = "linux")]
pub(crate) fn spawn_owned(
    binary: &Path,
    args: &[&str],
    cwd: &Path,
    log: &Path,
    pipe_stdin: bool,
    track: bool,
) -> Result<Owned, String> {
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
    if pipe_stdin {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    command.process_group(0);
    let (mut child, tracked) = if track {
        let (child, tracked) = live::spawn_tracked(&mut command, binary, args, cwd)?;
        (child, Some(tracked))
    } else {
        (
            command
                .spawn()
                .map_err(|error| format!("could not start {}: {error}", binary.display()))?,
            None,
        )
    };
    let stdin = child.stdin.take();
    let listen_pid = child.id();
    Ok(Owned {
        child,
        stdin,
        stop_on_drop: true,
        tracked,
        container: None,
        listen_pid,
    })
}

#[cfg(target_os = "linux")]
fn owned_from_attached(attached: crate::docker::Attached) -> Result<Owned, String> {
    let crate::docker::Attached {
        child,
        stdin,
        name,
        listen_pid,
        tracked,
    } = attached;
    Ok(Owned {
        child,
        stdin,
        stop_on_drop: true,
        tracked,
        container: Some(name),
        listen_pid,
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn spawn_proxy(
    upstream: SocketAddr,
    out: &Path,
) -> Result<(u16, crate::live_proxy::Proxies), String> {
    let (addresses, proxies) = crate::live_proxy::Proxies::start(&[(
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        upstream,
        out.to_path_buf(),
    )])?;
    Ok((
        addresses.first().ok_or("asset proxy did not bind")?.port(),
        proxies,
    ))
}

#[cfg(target_os = "linux")]
fn stop_owned(owned: &mut Owned) {
    owned.stop_on_drop = false;
    if let Some(name) = owned.container.take() {
        crate::docker::remove_container(&name);
    }
    if matches!(owned.child.try_wait(), Ok(Some(_))) {
        if let Some(tracked) = owned.tracked.take() {
            let _ = tracked.forget();
        }
        return;
    }
    let pid = owned.child.id();
    drop(owned.stdin.take());
    let _ = crate::signal::signal_group(crate::signal::Signal::Term, pid);
    let started = Instant::now();
    while matches!(owned.child.try_wait(), Ok(None)) && started.elapsed() < Duration::from_secs(20)
    {
        thread::sleep(Duration::from_millis(200));
    }
    if matches!(owned.child.try_wait(), Ok(None)) {
        let _ = crate::signal::signal_group(crate::signal::Signal::Kill, pid);
    }
    let _ = owned.child.wait();
    if let Some(tracked) = owned.tracked.take()
        && let Err(error) = tracked.forget()
    {
        eprintln!("live: asset process cleanup: {error}");
    }
}

#[cfg(all(target_os = "linux", test))]
fn pid_exists(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(target_os = "linux")]
pub(crate) fn tail(path: &Path) -> String {
    let Ok(bytes) = fs::read(path) else {
        return format!("missing {}", path.display());
    };
    let text = String::from_utf8_lossy(&bytes);
    let start = text.len().saturating_sub(2000);
    text[start..].to_string()
}

/// Method, path and body of each asset exchange, with generated ids folded.
#[cfg(any(target_os = "linux", test))]
pub fn canonical_http(bytes: &[u8]) -> Result<String, String> {
    let records = read_complete_prefix(bytes).map_err(|error| error.to_string())?;
    let mut ids = BTreeMap::new();
    let mut next = 1u32;
    let mut lines = Vec::new();
    let mut index = 0;
    while index < records.len() {
        if records[index].kind != Kind::HttpRequest {
            index += 1;
            continue;
        }
        let request = &records[index];
        let response = records
            .get(index + 1)
            .filter(|record| record.kind == Kind::HttpResponse);
        index += if response.is_some() { 2 } else { 1 };
        let (start, body) = split_message(&request.bytes);
        let start = fold_ids(&start, &mut ids, &mut next);
        let body = fold_body(&body, &mut ids, &mut next);
        let status = response
            .map(|record| status_code(&record.bytes))
            .unwrap_or_else(|| "none".to_string());
        let response_body = response
            .map(|record| fold_body(&split_message(&record.bytes).1, &mut ids, &mut next))
            .unwrap_or_default();
        lines.push(format!("{start} -> {status}\n{body}\n{response_body}"));
    }
    if lines.is_empty() {
        return Err("the asset proxy recorded no HTTP".to_string());
    }
    Ok(lines.join("\n"))
}

#[cfg(any(target_os = "linux", test))]
fn split_message(bytes: &[u8]) -> (String, Vec<u8>) {
    let Some(at) = find_crlf_crlf(bytes) else {
        return (
            String::from_utf8_lossy(bytes).trim().to_string(),
            Vec::new(),
        );
    };
    let start = String::from_utf8_lossy(&bytes[..at])
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    (start, bytes[at + 4..].to_vec())
}

#[cfg(any(target_os = "linux", test))]
fn find_crlf_crlf(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

#[cfg(any(target_os = "linux", test))]
fn status_code(bytes: &[u8]) -> String {
    let (start, _) = split_message(bytes);
    start.split_whitespace().nth(1).unwrap_or("?").to_string()
}

#[cfg(any(target_os = "linux", test))]
fn fold_body(body: &[u8], ids: &mut BTreeMap<String, String>, next: &mut u32) -> String {
    match String::from_utf8(body.to_vec()) {
        Ok(text) => fold_ids(&text, ids, next),
        Err(_) => format!("binary {} {:016x}", body.len(), digest(body)),
    }
}

#[cfg(any(target_os = "linux", test))]
fn fold_ids(text: &str, ids: &mut BTreeMap<String, String>, next: &mut u32) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if uuid_at(bytes, index) {
            let key = text[index..index + 36].to_ascii_lowercase();
            let placeholder = ids.entry(key).or_insert_with(|| {
                let value = format!("00000000-0000-4000-8000-{next:012x}");
                *next += 1;
                value
            });
            out.extend_from_slice(placeholder.as_bytes());
            index += 36;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

#[cfg(any(target_os = "linux", test))]
fn uuid_at(bytes: &[u8], start: usize) -> bool {
    if start > 0 && bytes[start - 1].is_ascii_hexdigit() {
        return false;
    }
    let groups = [8usize, 4, 4, 4, 12];
    let mut index = start;
    for (nth, length) in groups.iter().enumerate() {
        if nth > 0 {
            if bytes.get(index) != Some(&b'-') {
                return false;
            }
            index += 1;
        }
        let Some(end) = index.checked_add(*length) else {
            return false;
        };
        if end > bytes.len()
            || !bytes[index..end]
                .iter()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return false;
        }
        index = end;
    }
    !bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_hexdigit())
}

#[cfg(any(target_os = "linux", test))]
fn digest(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(target_os = "linux")]
pub(crate) fn first_difference(left: &str, right: &str) -> String {
    for (index, (one, other)) in left.lines().zip(right.lines()).enumerate() {
        if one != other {
            return format!("first difference at line {index}\ncsharp: {one}\nferroan: {other}");
        }
    }
    format!(
        "different lengths (csharp {} lines, ferroan {} lines)",
        left.lines().count(),
        right.lines().count()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_capture::{Kind, Record, write_capture};

    #[test]
    fn generated_ids_and_headers_fold_to_the_same_exchange() {
        let csharp = capture(
            b"POST /assets/ HTTP/1.1\r\nDate: Mon\r\n\r\n<ID>aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee</ID>",
            b"HTTP/1.1 200 OK\r\nServer: csharp\r\n\r\n<ID>aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee</ID>",
        );
        let ferroan = capture(
            b"POST /assets/ HTTP/1.1\r\nDate: Tue\r\n\r\n<ID>11111111-2222-3333-4444-555555555555</ID>",
            b"HTTP/1.1 200 OK\r\nServer: ferroan\r\n\r\n<ID>11111111-2222-3333-4444-555555555555</ID>",
        );
        assert_eq!(
            canonical_http(&csharp).unwrap(),
            canonical_http(&ferroan).unwrap()
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_failed_start_drops_and_reaps_the_owned_process() {
        let dir = repo_root()
            .join(".scratch")
            .join(format!("asset-process-test-{}", uuid::Uuid::new_v4()));
        let owned = spawn_owned(
            Path::new("/bin/sleep"),
            &["30"],
            &repo_root(),
            &dir.join("child.log"),
            false,
            false,
        )
        .unwrap();
        let pid = owned.pid();
        assert!(pid_exists(pid));
        drop(owned);
        assert!(!pid_exists(pid));
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn persistent_stop_refuses_an_unrelated_process_and_reused_identity() {
        let dir = repo_root()
            .join(".scratch")
            .join(format!("asset-owner-test-{}", uuid::Uuid::new_v4()));
        let mut owned = spawn_owned(
            Path::new("/bin/sleep"),
            &["30"],
            &repo_root(),
            &dir.join("child.log"),
            false,
            false,
        )
        .unwrap();
        let pid = owned.pid();
        let start = live::process_start_time(pid).unwrap();
        stop_persistent(pid, start).unwrap();
        stop_persistent(pid, start + 1).unwrap();
        assert!(owned.child.try_wait().unwrap().is_none());
        drop(owned);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_grid_service_ini_names_the_module_and_the_shared_flag_line() {
        // Grid alone: the ini is the [Network] block and the [GridService]
        // section one blank line apart, no ConnectionString anywhere, and
        // the flag line is the same constant `robust_ini` writes under its
        // local section, so the home region carries its `DefaultRegion` bit
        // whichever grid service it registers with (Q29f).
        let grid_only = services_ini(
            GridServiceDatabases {
                asset: None,
                account: None,
                auth: None,
                grid: true,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: None,
                inventory: None,
                presence: false,
                login: None,
            },
            8080,
            None,
        )
        .unwrap();
        assert!(grid_only.starts_with(
            "[Network]\n    port = 8080\n    bind_ip_address = \"127.0.0.1\"\n\n[GridService]\n"
        ));
        // Q816: the grid-info section belongs to the login form alone, so a
        // grid-only ini carries none and C# Robust keeps the surface.
        assert!(
            !grid_only.contains("[GridInfoService]"),
            "the grid-only ini carries a grid-info section: {grid_only}"
        );
        assert!(
            grid_only
                .contains("LocalServiceModule = \"OpenSim.Services.GridService.dll:GridService\"")
        );
        assert!(grid_only.contains("StorageProvider = \"OpenSim.Data.Null.dll\""));
        // The full emitted line, newline-anchored so the indent counts: the
        // emitter's format string carries the section's four spaces and the
        // constant none, and a doubled indent must not slide past `ends_with`.
        assert!(grid_only.ends_with("\n    Region_Ferroan_Test = \"DefaultRegion\"\n"));
        assert!(!grid_only.contains("ConnectionString"));
        assert!(!grid_only.contains("[Monitoring]"));

        // Behind another service the section separator lands, and metrics
        // follow the grid section.
        let behind = services_ini(
            GridServiceDatabases {
                asset: Some(Path::new("asset.db")),
                account: None,
                auth: None,
                grid: true,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: None,
                inventory: None,
                presence: false,
                login: None,
            },
            8080,
            Some(8081),
        )
        .unwrap();
        assert!(behind.contains("Version=3;\"\n\n[GridService]"));
        assert!(
            behind
                .ends_with("\n[Monitoring]\n    Metrics = true\n    Listen = \"127.0.0.1:8081\"\n")
        );

        // The grid flag alone satisfies the guard that needs at least one
        // service; with nothing named the message still ends on the login,
        // the last of the nine the guard counts (Q36g2 added inventory,
        // presence and the login to it).
        let error = services_ini(
            GridServiceDatabases {
                asset: None,
                account: None,
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: None,
                inventory: None,
                presence: false,
                login: None,
            },
            8080,
            None,
        )
        .expect_err("no service named");
        assert!(error.ends_with("or the login service"));
        assert!(error.contains("the grid service"));
    }

    /// Q36g2: the login's three sections. The seven the mount requires are
    /// the six databases and flags above plus `[InventoryService]`; the
    /// library tree and the `[LoginService]` section carry the pin's module
    /// and its two required keys, and a login alone satisfies the guard.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_login_ini_names_the_seven_sections_the_library_and_the_pin_module() {
        let login = services_ini(
            GridServiceDatabases {
                asset: Some(Path::new("asset.db")),
                account: Some(Path::new("accounts.db")),
                auth: Some(Path::new("auth.db")),
                grid: true,
                griduser: Some(Path::new("griduser.db")),
                agentprefs: None,
                avatar: Some(Path::new("avatar.db")),
                groups: None,
                profiles: None,
                inventory: Some(Path::new("inventory.db")),
                presence: true,
                login: Some(Path::new("Libraries.xml")),
            },
            8080,
            None,
        )
        .unwrap();
        // The seven sections the mount's `required` list names, each present.
        for section in [
            "UserAccountService",
            "AuthenticationService",
            "GridUserService",
            "GridService",
            "PresenceService",
            "AvatarService",
            "InventoryService",
        ] {
            assert!(
                login.contains(&format!("\n[{section}]\n")),
                "the login ini carries no [{section}] section: {login}"
            );
        }
        assert!(login.contains("\n[LibraryService]\n"));
        assert!(login.contains("DefaultLibrary = \"Libraries.xml\""));
        assert!(login.contains("\n[LoginService]\n"));
        // The module the pin's grid ini names, asserted as the literal the
        // pin's own refusal text carries, and the constant the mount compares
        // against pinned to that literal: asserting only the constant would
        // pass on a wrong constant, because `services_ini` writes that same
        // constant into the section this assertion reads.
        assert!(login.contains(
            "LocalServiceModule = \"OpenSim.Services.LLLoginService.dll:LLLoginService\""
        ));
        assert_eq!(
            ferroan_services::login::PIN_MODULE,
            "OpenSim.Services.LLLoginService.dll:LLLoginService"
        );
        // The two required keys, and the gate the harness ini has always
        // carried off.
        assert!(login.contains(
            "UserAccountService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\""
        ));
        assert!(login.contains(
            "AuthenticationService = \"OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService\""
        ));
        assert!(login.contains("AllowRemoteSetLoginLevel = \"false\""));
        // No friends key: the mount refuses one the grid carries no section
        // for, and its absence is the pin's null path at `LLLoginService.cs`
        // 658.
        assert!(
            !login.contains("FriendsService ="),
            "the login ini names a friends service the grid carries no section for: {login}"
        );
        // Q816: the grid-info surface, with the three values `robust_ini`
        // writes and its `login` naming *this* process's port — the URL the
        // report prints as the login URL, and the one whose root answers
        // `get_grid_info` once the merged root dispatch owns `/`.
        assert!(login.contains("\n[GridInfoService]\n"));
        assert!(login.contains("login = http://127.0.0.1:8080/"));
        assert!(login.contains("gridname = \"Ferroan Test Grid\""));
        assert!(login.contains("gridnick = \"ferroan\""));
        // Presence is the Null provider, not a database: SQLite has no
        // IPresenceData, and the sessions stay in this process.
        assert!(login.contains("OpenSim.Services.PresenceService.dll:PresenceService"));
        assert!(!login.contains("ConnectionString = \"Data Source=Presence"));

        // The library alone satisfies the guard that needs at least one
        // service, and writes the library, the login and — from Q816 — the
        // grid-info sections, and nothing else.
        let alone = services_ini(
            GridServiceDatabases {
                asset: None,
                account: None,
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: None,
                inventory: None,
                presence: false,
                login: Some(Path::new("Libraries.xml")),
            },
            8080,
            None,
        )
        .unwrap();
        assert!(alone.starts_with(
            "[Network]\n    port = 8080\n    bind_ip_address = \"127.0.0.1\"\n\n[LibraryService]\n"
        ));
        // The tail is the grid-info section, which Q816 added beside the
        // login: its `login` value is this process's own port, so a Grid
        // Manager pointed at the printed login URL is told to log in where
        // the merged root dispatch answers.
        assert!(alone.ends_with(
            "AllowLoginFallbackToAnyRegion = false\n\n\
             [GridInfoService]\n    \
             login = http://127.0.0.1:8080/\n    \
             gridname = \"Ferroan Test Grid\"\n    \
             gridnick = \"ferroan\"\n"
        ));
    }

    /// Q34f: the profiles database alone writes the `[UserProfilesService]`
    /// section the service opens from — the pin's `Enabled` gate, the plugin
    /// name, the SQLite store and the account plugin key — and the section
    /// separator lands behind another service.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_profiles_ini_names_the_enabled_section_and_the_plugin() {
        let alone = services_ini(
            GridServiceDatabases {
                asset: None,
                account: None,
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: Some(Path::new("profiles.db")),
                inventory: None,
                presence: false,
                login: None,
            },
            8080,
            None,
        )
        .unwrap();
        assert!(alone.starts_with(
            "[Network]\n    port = 8080\n    bind_ip_address = \"127.0.0.1\"\n\n[UserProfilesService]\n"
        ));
        assert!(alone.contains("Enabled = true"));
        assert!(alone.contains(
            "LocalServiceModule = \"OpenSim.Services.UserProfilesService.dll:UserProfilesService\""
        ));
        assert!(alone.contains("StorageProvider = \"OpenSim.Data.SQLite.dll\""));
        assert!(alone.contains("ConnectionString = \"Data Source=profiles.db;Version=3;\""));
        assert!(alone.contains(
            "UserAccountService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\""
        ));

        let behind = services_ini(
            GridServiceDatabases {
                asset: Some(Path::new("asset.db")),
                account: None,
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: Some(Path::new("profiles.db")),
                inventory: None,
                presence: false,
                login: None,
            },
            8080,
            None,
        )
        .unwrap();
        assert!(behind.contains("Version=3;\"\n\n[UserProfilesService]"));
    }

    /// Q28g: `--rust inventory` hands `ferroan-robust` its own copy of the
    /// inventory store, and the section written for it names the in-process
    /// service the C# Robust ini drops.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_rust_inventory_database_writes_its_own_service_section() {
        let inventory = Path::new("/tmp/XInventoryStore.db");
        let alone = services_ini(
            GridServiceDatabases {
                asset: None,
                account: None,
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: None,
                inventory: Some(inventory),
                presence: false,
                login: None,
            },
            4321,
            None,
        )
        .unwrap();
        // Alone, the section follows [Network] with the one blank line and no
        // separator of its own.
        assert_eq!(
            alone,
            "[Network]\n    port = 4321\n    bind_ip_address = \"127.0.0.1\"\n\n\
             [InventoryService]\n    \
             LocalServiceModule = \"OpenSim.Services.InventoryService.dll:XInventoryService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source=/tmp/XInventoryStore.db;Version=3;\"\n    \
             AllowDelete = true\n"
        );

        // With a service above it the separator still appears exactly once,
        // between the two sections and after the one [Network] already took.
        let both = services_ini(
            GridServiceDatabases {
                asset: None,
                account: None,
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: Some(Path::new("/tmp/Avatar.db")),
                groups: None,
                profiles: None,
                inventory: Some(inventory),
                presence: false,
                login: None,
            },
            4321,
            Some(9411),
        )
        .unwrap();
        assert!(both.contains("\n\n[AvatarService]\n"), "{both}");
        assert!(
            both.contains(
                "ConnectionString = \"Data Source=/tmp/Avatar.db;Version=3;\"\n\n\
                 [InventoryService]\n"
            ),
            "{both}"
        );
        assert_eq!(both.matches("[InventoryService]").count(), 1, "{both}");
        assert!(
            both.ends_with(
                "AllowDelete = true\n\n[Monitoring]\n    Metrics = true\n    Listen = \"127.0.0.1:9411\"\n"
            ),
            "{both}"
        );

        // Asset-only keeps the ini the harness used before the other services
        // were wired: no inventory section, and no trailing separator.
        let asset_only = services_ini(
            GridServiceDatabases {
                asset: Some(Path::new("/tmp/Assets.db")),
                account: None,
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: None,
                inventory: None,
                presence: false,
                login: None,
            },
            4321,
            None,
        )
        .unwrap();
        assert!(!asset_only.contains("[InventoryService]"), "{asset_only}");
        assert!(
            asset_only.ends_with("Data Source=/tmp/Assets.db;Version=3;\"\n"),
            "{asset_only}"
        );
    }

    /// Q813b: `--rust accounts,inventory,avatars` writes the three plugin keys
    /// the C# Robust ini sets at `xtask/src/grid.rs` 681-684, each of the two
    /// plugin keys gated on the section that serves the service it names, so a
    /// partial config never hands `AccountHttp::open_with` a key with no handle
    /// behind it, and the flag gated on the inventory section alone, which is
    /// where 827 puts the test that reads it. The five cases are all three,
    /// inventory without avatar, avatar without inventory, the account alone,
    /// and the two services with no account section.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_account_ini_names_the_plugins_the_process_serves() {
        let account = Path::new("/tmp/UserAccounts.db");
        let inventory = Path::new("/tmp/XInventoryStore.db");
        let avatar = Path::new("/tmp/Avatar.db");

        let full = services_ini(
            GridServiceDatabases {
                asset: None,
                account: Some(account),
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: Some(avatar),
                groups: None,
                profiles: None,
                inventory: Some(inventory),
                presence: false,
                login: None,
            },
            4321,
            None,
        )
        .unwrap();
        assert!(
            full.contains(
                "AllowCreateUser = true\n    \
                 InventoryService = \"OpenSim.Services.InventoryService.dll:XInventoryService\"\n    \
                 AvatarService = \"OpenSim.Services.AvatarService.dll:AvatarService\"\n    \
                 CreateDefaultAvatarEntries = true\n"
            ),
            "{full}"
        );

        // Inventory without avatar: the flag lands with it, because 841 reads it
        // inside the 827 inventory test and an empty `model` then takes
        // `CreateDefaultAppearanceEntries`, which guards its own appearance block
        // at 962 and never reaches `EstablishAppearance` at 1010. The recording's
        // `no-avatar-service` case is this configuration and counts 22 folders,
        // 12 items, 6 links and no `Avatars` rows.
        let no_avatar = services_ini(
            GridServiceDatabases {
                asset: None,
                account: Some(account),
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: None,
                inventory: Some(inventory),
                presence: false,
                login: None,
            },
            4321,
            None,
        )
        .unwrap();
        assert!(
            no_avatar.contains(
                "AllowCreateUser = true\n    \
                 InventoryService = \"OpenSim.Services.InventoryService.dll:XInventoryService\"\n    \
                 CreateDefaultAvatarEntries = true\n"
            ),
            "{no_avatar}"
        );
        assert!(!no_avatar.contains("AvatarService = "), "{no_avatar}");

        // Avatar without inventory: the flag does not land either, because 841
        // is inside the 827 inventory test and so never reads it.
        let no_inventory = services_ini(
            GridServiceDatabases {
                asset: None,
                account: Some(account),
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: Some(avatar),
                groups: None,
                profiles: None,
                inventory: None,
                presence: false,
                login: None,
            },
            4321,
            None,
        )
        .unwrap();
        assert!(
            no_inventory.contains(
                "AllowCreateUser = true\n    \
                 AvatarService = \"OpenSim.Services.AvatarService.dll:AvatarService\"\n"
            ),
            "{no_inventory}"
        );
        assert!(
            !no_inventory.contains("CreateDefaultAvatarEntries"),
            "{no_inventory}"
        );

        // Account alone writes no key at all, and the section still ends on the
        // flag line the harness has always carried.
        let alone = services_ini(
            GridServiceDatabases {
                asset: None,
                account: Some(account),
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: None,
                groups: None,
                profiles: None,
                inventory: None,
                presence: false,
                login: None,
            },
            4321,
            None,
        )
        .unwrap();
        assert_eq!(
            alone,
            "[Network]\n    port = 4321\n    bind_ip_address = \"127.0.0.1\"\n\n\
             [UserAccountService]\n    \
             LocalServiceModule = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n    \
             StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
             ConnectionString = \"Data Source=/tmp/UserAccounts.db;Version=3;\"\n    \
             AllowCreateUser = true\n"
        );

        // The two services without the account service: the keys live in the
        // account section, so nothing names them.
        let no_account = services_ini(
            GridServiceDatabases {
                asset: None,
                account: None,
                auth: None,
                grid: false,
                griduser: None,
                agentprefs: None,
                avatar: Some(avatar),
                groups: None,
                profiles: None,
                inventory: Some(inventory),
                presence: false,
                login: None,
            },
            4321,
            None,
        )
        .unwrap();
        assert!(!no_account.contains("[UserAccountService]"), "{no_account}");
        assert!(
            !no_account.contains("CreateDefaultAvatarEntries"),
            "{no_account}"
        );
    }

    fn capture(request: &[u8], response: &[u8]) -> Vec<u8> {
        write_capture(&[
            Record {
                kind: Kind::HttpRequest,
                time_ms: 1,
                bytes: request.to_vec(),
            },
            Record {
                kind: Kind::HttpResponse,
                time_ms: 2,
                bytes: response.to_vec(),
            },
        ])
        .unwrap()
    }
}
