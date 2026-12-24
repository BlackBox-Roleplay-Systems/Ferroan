// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Arguments for `cargo xtask live`.
//!
//! Grid mode takes `--rust <service>,…` and `--db sqlite|mysql|pgsql`.
//! P1.0 serves `assets` on SQLite. MySQL and PostgreSQL stay refused until
//! P1.A1 (#59) provides those stores.

use std::net::Ipv4Addr;
use std::process::ExitCode;

use crate::grid;
use crate::live;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Database {
    Sqlite,
    Mysql,
    Pgsql,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AssetBackend {
    Stock,
    Xasset,
    Fsassets,
}

impl Database {
    pub(crate) fn require_ready(self) -> Result<(), String> {
        match self {
            Database::Sqlite => Ok(()),
            Database::Mysql => {
                Err("mysql needs P1.A1 (#59) before the harness can use it".to_string())
            }
            Database::Pgsql => {
                Err("pgsql needs P1.A1 (#59) before the harness can use it".to_string())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunSpec {
    pub scenario: String,
    pub grid: bool,
    pub ferroan_region: bool,
    pub rust_services: Vec<String>,
    pub db: Database,
    /// When set, each C# region ini selects BasicPhysics. The default omits
    /// the key, so the shipped default stays ubODE. Ferroan has no switch.
    pub basic_physics: bool,
    /// When set, the run brings the harness's second grid up beside the
    /// first (Q37a1a): `--hg` on a grid run. Grid mode only; the default
    /// run starts one grid and costs exactly what it cost before.
    pub hg: bool,
}

impl RunSpec {
    /// The service list `live up grid --region ferroan --rust login` serves
    /// (Q815), as a spec `rust_service_union` can read.
    ///
    /// The persistent grid is not a registered scenario and never reaches
    /// `enforce_flags`, so its scenario is empty; the union reads only
    /// `rust_services`. Building the spec here keeps the persistent form's
    /// seven services the same seven the run's flag sets, instead of a second
    /// list written beside it.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn persistent_rust_login() -> Self {
        Self {
            scenario: String::new(),
            grid: true,
            ferroan_region: true,
            rust_services: vec!["login".to_string()],
            db: Database::Sqlite,
            basic_physics: false,
            hg: false,
        }
    }

    /// True when this grid run serves assets from `ferroan-robust`.
    ///
    /// The caller lives in the Linux harness. Tests compile it too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_assets(&self) -> bool {
        self.rust_services.iter().any(|service| service == "assets")
    }

    /// True when this grid run serves user accounts from `ferroan-robust`.
    ///
    /// The caller lives in the Linux harness. Tests compile it too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_accounts(&self) -> bool {
        self.rust_services
            .iter()
            .any(|service| service == "accounts")
    }

    /// True when this grid run serves authentication from `ferroan-robust`.
    ///
    /// The caller lives in the Linux harness. Tests compile it too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_auth(&self) -> bool {
        self.rust_services.iter().any(|service| service == "auth")
    }

    /// True when this grid run serves grid-user rows from `ferroan-robust`.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_griduser(&self) -> bool {
        self.rust_services
            .iter()
            .any(|service| service == "griduser")
    }

    /// True when this grid run serves agent preferences from `ferroan-robust`.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_agentprefs(&self) -> bool {
        self.rust_services
            .iter()
            .any(|service| service == "agentprefs")
    }

    /// True when this grid run was asked to serve presence from `ferroan-robust`.
    ///
    /// On SQLite the harness leaves presence in the C# process. MySQL and
    /// PostgreSQL share the table, and login stays in C#.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_presence(&self) -> bool {
        self.rust_services
            .iter()
            .any(|service| service == "presence")
    }

    /// True when this grid run serves avatars from `ferroan-robust`.
    ///
    /// The caller lives in the Linux harness. Tests compile it too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_avatar(&self) -> bool {
        self.rust_services.iter().any(|service| service == "avatar")
    }
    /// True when this grid run serves the grid service from `ferroan-robust`.
    ///
    /// The C# services and regions that use the grid service then point at
    /// the Rust process: Robust's `[GridService]` section carries
    /// `GridServerURI` instead of the local module, and every region's
    /// `GridCommon.ini` rewrite sends `GridServerURI` there too.
    /// The caller lives in the Linux harness. Tests compile it too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_grid(&self) -> bool {
        self.rust_services.iter().any(|service| service == "grid")
    }

    /// True when this grid run points the regions' `[Groups]
    /// GroupsServerURI` at `ferroan-robust`.
    ///
    /// The run must already serve groups remotely — a scenario with a parcel
    /// seed or `groups_always` — or the request fails instead of starting a
    /// service nothing points at. The caller lives in the Linux harness;
    /// tests compile it too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_groups(&self) -> bool {
        self.rust_services.iter().any(|service| service == "groups")
    }

    /// True when this grid run points the regions' `[UserProfiles]
    /// ProfileServiceURL` at `ferroan-robust`.
    ///
    /// The C# region's `UserProfileModule` reads that key at `Initialise`
    /// (`UserProfileModule.cs` 290) and stays disabled without it; with it,
    /// the region's profile, pick, classified and note handlers post to the
    /// Rust service. The caller lives in the Linux harness; tests compile it
    /// too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_profiles(&self) -> bool {
        self.rust_services
            .iter()
            .any(|service| service == "profiles")
    }
    /// True when this grid run serves login from `ferroan-robust`.
    ///
    /// Q36g2's decision one: the flag **subsumes** the seven-service wiring
    /// rather than riding beside it. A login the pin's `LLLoginService`
    /// answers reads the account, authentication, grid-user, grid, presence,
    /// avatar and inventory services, and Ferroan's mount refuses a section
    /// carrying fewer than all seven (`ferroan-robust`'s `run()`, the
    /// `required` list), so a run that serves login either configures the
    /// seven or is not a login run. `rust_service_union` below carries the
    /// seven, the reasoning and the one section that is not a flag;
    /// `a_login_run_wires_the_seven_services` pins it. The C# side is wired
    /// to the one Rust process: Robust's `[ServiceList]` drops
    /// `LLLoginServiceInConnector` and its service sections point at the
    /// Rust listener.
    ///
    /// The caller lives in the Linux harness; tests compile it too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_login(&self) -> bool {
        self.rust_services.iter().any(|service| service == "login")
    }

    /// True when this grid run serves inventory from `ferroan-robust`.
    ///
    /// The caller lives in the Linux harness. Tests compile it too.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn rust_inventory(&self) -> bool {
        self.rust_services
            .iter()
            .any(|service| service == "inventory")
    }
}

/// The services one grid run configures, with `--rust login`'s subsumption
/// folded in (Q36g2's decision one,
/// [D-Q36g2-the-login-run-subsumes-the-seven-services](../../docs/decisions/D-Q36g2-the-login-run-subsumes-the-seven-services.md)).
///
/// Six of the seven are `--rust` names, each OR-ed with what the user asked
/// for, so `--rust login` and `--rust login,accounts` wire the same run.
/// Inventory is the one Q28g gave a name after this union was written; a
/// login run carries it with itself all the same, because the mounted login
/// reads its skeleton from that store. One of the seven is not a flag and
/// follows the login on its own:
///
/// - **Presence.** `--rust presence` on SQLite means the opposite of what a
///   login run needs — it deliberately leaves presence in the C# process
///   ([docs/LIVE.md](../../docs/LIVE.md)) — so `rust_presence &&
///   rust_login` is refused by name in `grid.rs::run_linux`, and a login
///   run's presence is this section: the Null provider's, which the mounted
///   login's `LoginAgent`/`LogoutAgent` write and the regions'
///   `PresenceServerURI` and the settle probes read.
/// - **Inventory.** `--rust inventory` (Q28g) names it and `assets::services_ini`
///   writes its section when either that flag or the login is on; the pin
///   refuses an empty skeleton (`LLLoginService.cs` 539–545,
///   `XInventoryService.cs` 349–354) and the account-service divergence
///   that leaves it uncreated is recorded in `docs/found/Q36g2.md`. The
///   regions' `InventoryServerURI` follows the same flag
///   (`grid.rs::region_service_rewrites`), so the store the reply's skeleton
///   names is the one the region reads and the one provisioning posted to.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RustServiceUnion {
    pub accounts: bool,
    pub auth: bool,
    pub avatar: bool,
    pub griduser: bool,
    pub grid: bool,
    /// The login's own `[PresenceService]` section, not the `--rust presence`
    /// flag, which leaves presence in the C# process.
    pub login_presence: bool,
    /// The run's `[InventoryService]` section: the `--rust inventory` flag
    /// (Q28g) or the login, whose reply skeleton is read from that store.
    pub inventory: bool,
}

/// The seven services a run configures: the six flags OR-ed with `login`,
/// and the one section the login carries with itself.
///
/// Pure, and beside the accessors it reads, so the central new behaviour of
/// the flag can be pinned without starting a grid:
/// `a_login_run_wires_the_seven_services` asserts that `--rust login` alone
/// sets all seven, that naming one of them beside it answers the same
/// union, and that a run without the flag is what the user asked for.
/// `grid.rs::run_linux` and `grid_up.rs`'s persistent `--rust login` up (Q815)
/// are its callers, so the two forms wire one set of services.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn rust_service_union(spec: &RunSpec) -> RustServiceUnion {
    let login = spec.rust_login();
    RustServiceUnion {
        accounts: login || spec.rust_accounts(),
        auth: login || spec.rust_auth(),
        avatar: login || spec.rust_avatar(),
        griduser: login || spec.rust_griduser(),
        grid: login || spec.rust_grid(),
        login_presence: login,
        inventory: login || spec.rust_inventory(),
    }
}

pub(crate) fn require_known_services(services: &[String]) -> Result<(), String> {
    for service in services {
        if service != "assets"
            && service != "accounts"
            && service != "auth"
            && service != "griduser"
            && service != "presence"
            && service != "agentprefs"
            && service != "avatar"
            && service != "inventory"
            && service != "grid"
            && service != "groups"
            && service != "profiles"
            && service != "login"
        {
            return Err(format!(
                "{service} is not served by this harness yet; grid --rust wires assets, accounts, auth, griduser, presence, agentprefs, avatar, inventory, grid, groups, profiles and login"
            ));
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    GroupMemberships,
    OwnerLookups,
    Build,
    Up {
        ferroan_assets: bool,
    },
    UpGrid {
        bind: Option<String>,
        /// Q815: `--rust login` on the persistent grid. The seven services it
        /// subsumes run on `ferroan-robust` instead of in the C# Robust
        /// process, and the grid is left up.
        rust_login: bool,
    },
    PersistentGridCheck {
        /// Q815: check the `--rust login` persistent grid instead of the plain
        /// one. The same up, bot logins and down, with the Rust listener in
        /// the report and one more process and listener to prove stopped.
        rust_login: bool,
    },
    Memory {
        bulk: bool,
    },
    Down,
    Run(RunSpec),
    RecordTwice,
    RunningAssets {
        db: Database,
    },
    Compare {
        service: String,
        db: Database,
        backend: AssetBackend,
    },
    Fixture {
        kind: Fixture,
        path: String,
    },
    Diag {
        urls: Vec<String>,
    },
    Gate,
    /// `live experience`: the pinned C# Robust with
    /// `ExperienceServiceConnector` on a MySQL `Experience` store (Q640).
    Experience,
    /// `live hg-pair`: the Pin10-to-Pin10 hypergrid baselines — two HG
    /// grids from the one template, probed, linked both ways and recorded
    /// into `fixtures/hg-baseline/baselines.json` (Q37a1b).
    HgPair {
        write: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fixture {
    ParcelTiming,
    ParcelProperties,
    ObjectCross,
    SeatedCross,
    SeatedSit,
    ScriptTeleport,
    Caps,
    Login,
    RootArrival,
    RegionParity,
    Circuit,
    Arrival,
    Trailing,
}

pub(crate) enum Outcome {
    Exit(ExitCode),
    Usage,
}

#[derive(Debug)]
enum ParseFail {
    Usage,
    Message(String),
}

pub(crate) fn dispatch(args: &[&str]) -> Outcome {
    let (base, args) = match split_port_base(args) {
        Ok(split) => split,
        Err(text) => {
            eprintln!("live: {text}");
            return Outcome::Exit(ExitCode::from(2));
        }
    };
    match parse(&args) {
        Ok(command) => {
            let persistent = matches!(
                command,
                Command::Up { .. } | Command::RunningAssets { .. } | Command::Down
            );
            if let Err(text) = crate::ports::install(base, persistent) {
                eprintln!("live: {text}");
                return Outcome::Exit(ExitCode::from(2));
            }
            Outcome::Exit(execute(command))
        }
        Err(ParseFail::Usage) => Outcome::Usage,
        Err(ParseFail::Message(text)) => {
            eprintln!("live: {text}");
            Outcome::Exit(ExitCode::from(2))
        }
    }
}

fn split_port_base<'a>(args: &[&'a str]) -> Result<(Option<u16>, Vec<&'a str>), String> {
    let mut base = None;
    let mut kept = Vec::with_capacity(args.len());
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--port-base" {
            let value = args
                .get(index + 1)
                .copied()
                .filter(|value| !value.starts_with('-'))
                .ok_or_else(|| "--port-base needs a port".to_string())?;
            let port: u16 = value
                .parse()
                .map_err(|_| "--port-base needs a port".to_string())?;
            if port == 0 {
                return Err("--port-base needs a port from 1024 up".to_string());
            }
            if base.is_some() {
                return Err("--port-base was given twice".to_string());
            }
            base = Some(port);
            index += 2;
            continue;
        }
        kept.push(args[index]);
        index += 1;
    }
    Ok((base, kept))
}

fn execute(command: Command) -> ExitCode {
    match command {
        Command::Build => live::build(),
        Command::GroupMemberships => live::finish(crate::group_memberships::run()),
        Command::OwnerLookups => live::finish(crate::owner_lookups::run()),
        Command::Up { ferroan_assets } => live::up(ferroan_assets),
        Command::UpGrid { bind, rust_login } => {
            let bind = match bind {
                None => Ipv4Addr::LOCALHOST,
                Some(text) => match text.parse::<Ipv4Addr>() {
                    Ok(bind) => bind,
                    Err(_) => {
                        return live::finish(Err("--bind requires an IPv4 address".to_string()));
                    }
                },
            };
            grid::up(bind, rust_login)
        }
        Command::PersistentGridCheck { rust_login } => crate::grid_smoke::run(rust_login),
        Command::Memory { bulk } => grid::memory(bulk),
        Command::Down => live::down(),
        Command::Run(spec) => run_spec(spec),
        Command::RecordTwice => live::record_twice(),
        Command::RunningAssets { db } => match db.require_ready() {
            Ok(()) => live::run_running_assets(),
            Err(error) => live::finish(Err(error)),
        },
        Command::Compare {
            service,
            db,
            backend,
        } => compare_service(&service, db, backend),
        Command::Fixture { kind, path } => fixture(kind, &path),
        Command::Diag { urls } => crate::diag_fetch::run(&urls),
        Command::Gate => crate::gate::run(),
        Command::Experience => crate::experience_live::run(),
        Command::HgPair { write } => live::finish(crate::grid::hg_pair::run(write)),
    }
}

fn run_spec(spec: RunSpec) -> ExitCode {
    if let Err(error) = spec.db.require_ready() {
        return live::finish(Err(error));
    }
    if let Err(error) = crate::nodelay::record() {
        return live::finish(Err(error));
    }
    if !spec.grid {
        if spec.ferroan_region {
            return live::finish(Err("--region ferroan is used with grid mode".to_string()));
        }
        if !spec.rust_services.is_empty() {
            return live::finish(Err("--rust is used with grid mode".to_string()));
        }
        if spec.hg {
            return live::finish(Err("--hg is used with grid mode".to_string()));
        }
        return live::run(&spec.scenario, spec.basic_physics);
    }
    if let Err(error) = require_known_services(&spec.rust_services) {
        return live::finish(Err(error));
    }
    grid::run_with(&spec)
}

fn compare_service(service: &str, db: Database, backend: AssetBackend) -> ExitCode {
    if service == "region" {
        return crate::region_report::compare();
    }
    if backend == AssetBackend::Xasset {
        if service != "assets" {
            return live::finish(Err("--backend xasset is used with live assets".to_string()));
        }
        return match db {
            Database::Sqlite => live::finish(Err("XAssetService has no SQLite plugin".to_string())),
            Database::Mysql => crate::xasset_live::compare(crate::xasset_live::XassetDb::Mysql),
            Database::Pgsql => crate::xasset_live::compare(crate::xasset_live::XassetDb::Pgsql),
        };
    }
    if backend == AssetBackend::Fsassets {
        if service != "assets" {
            return live::finish(Err(
                "--backend fsassets is used with live assets".to_string()
            ));
        }
        return match db {
            Database::Sqlite => {
                live::finish(Err("FSAssetService has no SQLite plugin".to_string()))
            }
            Database::Mysql => crate::fsasset_live::compare(crate::fsasset_live::FsassetDb::Mysql),
            Database::Pgsql => crate::fsasset_live::compare(crate::fsasset_live::FsassetDb::Pgsql),
        };
    }
    if service == "presence" {
        let db = match db {
            Database::Sqlite => crate::form_compare::PresenceDb::Sqlite,
            Database::Mysql => crate::form_compare::PresenceDb::Mysql,
            Database::Pgsql => crate::form_compare::PresenceDb::Pgsql,
        };
        return crate::form_compare::compare_presence(db);
    }
    if service == "grid" {
        // The pin ships Null, MySQL and PostgreSQL RegionData and no SQLite
        // one, and the Rust grid opener serves the Null and MySQL stores only
        // (the PostgreSQL store Q29b added is not wired into it, recorded in
        // docs/found/Q29c.md). The compare therefore needs the MySQL store:
        // one seeded store, copied to each side.
        return match db {
            Database::Sqlite => live::finish(Err(
                "live compare grid needs --db mysql: the pin ships no SQLite RegionData"
                    .to_string(),
            )),
            Database::Mysql => crate::grid_compare::compare_mysql(),
            Database::Pgsql => live::finish(Err(
                "the Rust grid opener serves the Null and MySQL stores; the PostgreSQL regions store is refused (docs/found/Q29c.md)"
                    .to_string(),
            )),
        };
    }
    if (service == "inventory" || service == "inventory-tree") && db != Database::Sqlite {
        return live::finish(Err(format!(
            "live compare {service} needs --db sqlite: both sides read copies of one SQLite store, \
             and the pin's inventory queries carry no ordering clause on any of the three engines, \
             so a list answer's element order is the engine's own and the two sides cannot be held \
             to one answer. `live compare inventory` also holds its 194 forms to the answers \
             fixtures/inventory/service.json recorded, and that fixture carries \"backend\": \
             \"sqlite\". docs/found/Q28g2.md measures the cost and proposes the follow-up."
        )));
    }
    if let Err(error) = db.require_ready() {
        return live::finish(Err(error));
    }
    match service {
        "assets" => crate::assets::compare(),
        "accounts" => crate::accounts::compare(),
        "auth" => crate::auth::compare(),
        "griduser" => crate::form_compare::compare_griduser(),
        "agentprefs" => crate::form_compare::compare_agentprefs(),
        "avatar" => crate::avatar_live::compare(),
        "groups" => crate::form_compare::compare_groups(),
        "inventory" => crate::inventory_compare::compare_inventory(),
        "inventory-tree" => crate::inventory_tree::compare_inventory_tree(),
        "profiles" => crate::profiles_compare::compare_profiles(),
        _ => live::finish(Err(format!(
            "live compare serves assets, accounts, auth, griduser, grid, presence, agentprefs, avatar, groups, inventory, inventory-tree and profiles; {service} is not wired yet"
        ))),
    }
}

fn fixture(kind: Fixture, path: &str) -> ExitCode {
    let path = std::path::Path::new(path);
    match kind {
        Fixture::ParcelTiming => grid::parcel_timing_fixtures(path),
        Fixture::ParcelProperties => grid::parcel_properties_fixtures(path),
        Fixture::ObjectCross => grid::object_cross_fixtures(path),
        Fixture::SeatedCross => grid::seated_cross_fixtures(path),
        Fixture::SeatedSit => grid::seeded_sit_fixtures(path),
        Fixture::ScriptTeleport => grid::script_teleport_fixtures(path),
        Fixture::Caps => live::finish(crate::caps_fixtures::generate(path)),
        Fixture::Login => grid::login_fixtures(path),
        Fixture::RootArrival => grid::root_arrival_fixtures(path),
        Fixture::RegionParity => grid::parity_fixtures(path),
        Fixture::Circuit => live::finish(crate::circuit_fixtures::generate(path)),
        Fixture::Arrival => live::finish(crate::arrival_fixtures::generate(path)),
        Fixture::Trailing => live::finish(crate::trailing_fixtures::generate(path)),
    }
}

fn compare_alias(service: &str, rest: &[&str]) -> Result<Command, ParseFail> {
    let flags = flags(rest)?;
    if flags.running
        || flags.region_ferroan
        || flags.bind.is_some()
        || flags.rust_services.is_some()
        || flags.backend.is_some()
        || flags.basic_physics
        || flags.hg
    {
        return Err(if flags.backend.is_some() {
            ParseFail::Message("--backend is used with live assets".to_string())
        } else {
            ParseFail::Usage
        });
    }
    Ok(Command::Compare {
        service: service.to_string(),
        db: flags.db,
        backend: AssetBackend::Stock,
    })
}

fn parse(args: &[&str]) -> Result<Command, ParseFail> {
    match args {
        ["build"] => Ok(Command::Build),
        ["group-memberships"] => Ok(Command::GroupMemberships),
        ["owner-lookups"] => Ok(Command::OwnerLookups),
        ["up"] => Ok(Command::Up {
            ferroan_assets: false,
        }),
        ["up", "--assets", "ferroan"] => Ok(Command::Up {
            ferroan_assets: true,
        }),
        ["up", "grid", rest @ ..] => {
            let flags = flags(rest)?;
            if flags.running
                || flags.db_set
                || flags.backend.is_some()
                || flags.basic_physics
                || flags.hg
            {
                return Err(ParseFail::Usage);
            }
            if !flags.region_ferroan {
                return Err(ParseFail::Usage);
            }
            // Q815: the persistent grid can serve the login run's seven
            // services on ferroan-robust and stay up. Any other --rust name
            // is refused by name, so the reader learns which one was wrong.
            Ok(Command::UpGrid {
                bind: flags.bind,
                rust_login: persistent_rust_login("up grid", flags.rust_services)?,
            })
        }
        ["persistent-grid-check", rest @ ..] => {
            let flags = flags(rest)?;
            if flags.running
                || flags.region_ferroan
                || flags.bind.is_some()
                || flags.db_set
                || flags.backend.is_some()
                || flags.basic_physics
                || flags.hg
            {
                return Err(ParseFail::Usage);
            }
            Ok(Command::PersistentGridCheck {
                rust_login: persistent_rust_login("persistent-grid-check", flags.rust_services)?,
            })
        }
        ["memory"] => Ok(Command::Memory { bulk: false }),
        ["memory", "--bulk"] => Ok(Command::Memory { bulk: true }),
        ["down"] => Ok(Command::Down),
        ["diag", rest @ ..] => Ok(Command::Diag {
            urls: rest.iter().map(|url| (*url).to_owned()).collect(),
        }),
        ["record-twice"] => Ok(Command::RecordTwice),
        ["gate"] => Ok(Command::Gate),
        ["experience", rest @ ..] => {
            let flags = flags(rest)?;
            if flags.running
                || flags.region_ferroan
                || flags.bind.is_some()
                || flags.rust_services.is_some()
                || flags.backend.is_some()
                || flags.basic_physics
                || flags.hg
            {
                return Err(ParseFail::Usage);
            }
            if flags.db_set && flags.db != Database::Mysql {
                return Err(ParseFail::Message(
                    "the experience service is MySQL only; the pin has no other Experience store"
                        .to_string(),
                ));
            }
            Ok(Command::Experience)
        }
        ["hg-pair"] => Ok(Command::HgPair { write: false }),
        ["hg-pair", "--write"] => Ok(Command::HgPair { write: true }),
        ["hg-pair", ..] => Err(ParseFail::Message(
            "hg-pair takes only --write; it re-records the committed fixture and nothing else"
                .to_string(),
        )),
        ["run", rest @ ..] => parse_run(rest),
        ["compare", service, rest @ ..] => {
            if service.starts_with('-') {
                return Err(ParseFail::Usage);
            }
            let flags = flags(rest)?;
            if flags.running
                || flags.region_ferroan
                || flags.bind.is_some()
                || flags.rust_services.is_some()
                || flags.basic_physics
                || flags.hg
            {
                return Err(ParseFail::Usage);
            }
            if flags.backend.is_some() && *service != "assets" {
                return Err(ParseFail::Message(
                    "--backend is used with live assets".to_string(),
                ));
            }
            if *service == "region" && (flags.db_set || flags.backend.is_some()) {
                return Err(ParseFail::Usage);
            }
            Ok(Command::Compare {
                service: (*service).to_string(),
                db: flags.db,
                backend: flags.backend.unwrap_or(AssetBackend::Stock),
            })
        }
        ["assets", rest @ ..] => {
            let flags = flags(rest)?;
            if flags.running
                || flags.region_ferroan
                || flags.bind.is_some()
                || flags.rust_services.is_some()
                || flags.basic_physics
                || flags.hg
            {
                return Err(ParseFail::Usage);
            }
            Ok(Command::Compare {
                service: "assets".to_string(),
                db: flags.db,
                backend: flags.backend.unwrap_or(AssetBackend::Stock),
            })
        }
        ["auth", rest @ ..] => {
            let flags = flags(rest)?;
            if flags.running
                || flags.region_ferroan
                || flags.bind.is_some()
                || flags.rust_services.is_some()
                || flags.backend.is_some()
                || flags.basic_physics
                || flags.hg
            {
                return Err(if flags.backend.is_some() {
                    ParseFail::Message("--backend is used with live assets".to_string())
                } else {
                    ParseFail::Usage
                });
            }
            Ok(Command::Compare {
                service: "auth".to_string(),
                db: flags.db,
                backend: AssetBackend::Stock,
            })
        }
        ["grid", rest @ ..] => compare_alias("grid", rest),
        ["griduser", rest @ ..] => compare_alias("griduser", rest),
        ["presence", rest @ ..] => compare_alias("presence", rest),
        ["agentprefs", rest @ ..] => compare_alias("agentprefs", rest),
        ["avatar", rest @ ..] => compare_alias("avatar", rest),
        ["accounts", rest @ ..] => {
            let flags = flags(rest)?;
            if flags.running
                || flags.region_ferroan
                || flags.bind.is_some()
                || flags.rust_services.is_some()
                || flags.backend.is_some()
                || flags.basic_physics
                || flags.hg
            {
                return Err(if flags.backend.is_some() {
                    ParseFail::Message("--backend is used with live assets".to_string())
                } else {
                    ParseFail::Usage
                });
            }
            Ok(Command::Compare {
                service: "accounts".to_string(),
                db: flags.db,
                backend: AssetBackend::Stock,
            })
        }
        [name, path] if !name.starts_with('-') && !path.starts_with('-') => {
            let kind = fixture_kind(name).ok_or(ParseFail::Usage)?;
            Ok(Command::Fixture {
                kind,
                path: (*path).to_string(),
            })
        }
        _ => Err(ParseFail::Usage),
    }
}

fn parse_run(args: &[&str]) -> Result<Command, ParseFail> {
    let Some((scenario, rest)) = args.split_first() else {
        return Err(ParseFail::Usage);
    };
    if scenario.starts_with('-') {
        return Err(ParseFail::Usage);
    }
    let (grid, rest) = if rest.first() == Some(&"grid") {
        (true, &rest[1..])
    } else {
        (false, rest)
    };
    let flags = flags(rest)?;
    if flags.bind.is_some() || flags.backend.is_some() {
        return Err(if flags.backend.is_some() {
            ParseFail::Message("--backend is used with live assets".to_string())
        } else {
            ParseFail::Usage
        });
    }
    let policy = ferroan_bot::register::get(scenario)
        .map(|row| row.flags)
        .unwrap_or(ferroan_bot::register::Flags::Any);
    enforce_flags(scenario, policy, grid, &flags)?;
    if flags.running {
        return Ok(Command::RunningAssets { db: flags.db });
    }
    Ok(Command::Run(RunSpec {
        scenario: (*scenario).to_string(),
        grid,
        ferroan_region: flags.region_ferroan,
        rust_services: flags.rust_services.unwrap_or_default(),
        db: flags.db,
        basic_physics: flags.basic_physics,
        hg: flags.hg,
    }))
}

struct Flags {
    region_ferroan: bool,
    bind: Option<String>,
    rust_services: Option<Vec<String>>,
    db: Database,
    db_set: bool,
    running: bool,
    backend: Option<AssetBackend>,
    basic_physics: bool,
    hg: bool,
}

fn enforce_flags(
    scenario: &str,
    policy: ferroan_bot::register::Flags,
    grid: bool,
    flags: &Flags,
) -> Result<(), ParseFail> {
    use ferroan_bot::register::Flags as Policy;
    if flags.running {
        if !matches!(policy, Policy::Assets)
            || grid
            || flags.region_ferroan
            || flags.rust_services.is_some()
            || flags.basic_physics
            || flags.hg
        {
            return Err(ParseFail::Usage);
        }
        return Ok(());
    }
    if matches!(policy, Policy::Pin8OrFerroan) && flags.region_ferroan && !grid {
        return Err(ParseFail::Usage);
    }
    // The Pin8 capture needs basicphysics. The Ferroan compare uses the same
    // scenario on the Ferroan home region and does not select that engine.
    // Child view keeps basicphysics when Ferroan is home. The neighbour stays C#.
    if matches!(policy, Policy::ChildView) {
        if !grid || !flags.basic_physics {
            return Err(ParseFail::Message(format!(
                "use live run {scenario} grid --physics basicphysics for the Pin8 capture"
            )));
        }
        return Ok(());
    }
    // Object cross: the Pin8 capture, or a Ferroan home that sends the linkset
    // to the C# neighbour (Q77). The neighbour stays C# with basicphysics.
    if matches!(policy, Policy::CrossOut) {
        if !grid || !flags.basic_physics {
            return Err(ParseFail::Message(format!(
                "use live run {scenario} grid --physics basicphysics for the Pin8 capture, or add --region ferroan to cross from Ferroan"
            )));
        }
        return Ok(());
    }
    // Child mirror compares the Ferroan neighbour with the Pin8 capture.
    // The home region stays C#. This form does not make that capture.
    if matches!(policy, Policy::ChildMirror) {
        if !grid || !flags.basic_physics || flags.region_ferroan {
            return Err(ParseFail::Message(
                "use live run child-mirror grid --physics basicphysics to compare the Ferroan neighbour with the Pin8 capture"
                    .to_string(),
            ));
        }
        return Ok(());
    }
    if matches!(policy, Policy::ParcelTiming) {
        let pin8 = grid && flags.basic_physics && !flags.region_ferroan;
        let ferroan = grid && flags.region_ferroan && !flags.basic_physics;
        if !pin8 && !ferroan {
            return Err(ParseFail::Message(format!(
                "use live run {scenario} grid --physics basicphysics for the Pin8 capture, or --region ferroan to compare it"
            )));
        }
        return Ok(());
    }
    let restricted = matches!(policy, Policy::Pin8)
        || (matches!(policy, Policy::Pin8OrFerroan) && !flags.region_ferroan);
    if restricted && (!grid || flags.region_ferroan || !flags.basic_physics) {
        return Err(ParseFail::Message(format!(
            "use live run {scenario} grid --physics basicphysics for the Pin8 capture"
        )));
    }
    Ok(())
}

fn flags(args: &[&str]) -> Result<Flags, ParseFail> {
    let mut parsed = Flags {
        region_ferroan: false,
        bind: None,
        rust_services: None,
        db: Database::Sqlite,
        db_set: false,
        running: false,
        backend: None,
        basic_physics: false,
        hg: false,
    };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index];
        match arg {
            "--running" => parsed.running = true,
            "--region" => {
                let value = args.get(index + 1).ok_or(ParseFail::Usage)?;
                if *value != "ferroan" {
                    return Err(ParseFail::Usage);
                }
                parsed.region_ferroan = true;
                index += 1;
            }
            "--bind" => {
                let value = args.get(index + 1).ok_or(ParseFail::Usage)?;
                if value.starts_with('-') {
                    return Err(ParseFail::Usage);
                }
                parsed.bind = Some((*value).to_string());
                index += 1;
            }
            "--rust" => {
                let value = args.get(index + 1).ok_or(ParseFail::Usage)?;
                parsed.rust_services = Some(services(value)?);
                index += 1;
            }
            "--db" => {
                let value = args.get(index + 1).ok_or(ParseFail::Usage)?;
                parsed.db = database(value)?;
                parsed.db_set = true;
                index += 1;
            }
            "--backend" => {
                let value = args.get(index + 1).ok_or(ParseFail::Usage)?;
                parsed.backend = Some(asset_backend(value)?);
                index += 1;
            }
            "--physics" => {
                let value = args.get(index + 1).ok_or(ParseFail::Usage)?;
                if *value != "basicphysics" {
                    return Err(ParseFail::Message(
                        "--physics expects basicphysics".to_string(),
                    ));
                }
                parsed.basic_physics = true;
                index += 1;
            }
            // The harness's second grid (Q37a1a): a switch, not a value.
            "--hg" => parsed.hg = true,
            _ => return Err(ParseFail::Usage),
        }
        index += 1;
    }
    Ok(parsed)
}

fn services(value: &str) -> Result<Vec<String>, ParseFail> {
    if value.starts_with('-') {
        return Err(ParseFail::Usage);
    }
    let mut names = Vec::new();
    for part in value.split(',') {
        let name = part.trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(ParseFail::Usage);
        }
        if !names.iter().any(|have: &String| have == name) {
            names.push(name.to_string());
        }
    }
    if names.is_empty() {
        return Err(ParseFail::Usage);
    }
    Ok(names)
}

/// Q815: the persistent grid serves the login run's seven services and no
/// other `--rust` name. A refusal names what was asked for, so the reader
/// learns which of their services this form does not move yet.
fn persistent_rust_login(command: &str, services: Option<Vec<String>>) -> Result<bool, ParseFail> {
    match services {
        None => Ok(false),
        Some(names) if names == ["login"] => Ok(true),
        Some(names) => Err(ParseFail::Message(format!(
            "live {command} --rust accepts only login; {} is not served by the persistent grid yet",
            names.join(", ")
        ))),
    }
}

fn asset_backend(value: &str) -> Result<AssetBackend, ParseFail> {
    match value {
        "xasset" => Ok(AssetBackend::Xasset),
        "fsassets" => Ok(AssetBackend::Fsassets),
        _ => Err(ParseFail::Message(format!(
            "--backend expects xasset or fsassets; {value} is not served by this harness yet"
        ))),
    }
}

fn database(value: &str) -> Result<Database, ParseFail> {
    match value {
        "sqlite" => Ok(Database::Sqlite),
        "mysql" => Ok(Database::Mysql),
        "pgsql" => Ok(Database::Pgsql),
        _ => Err(ParseFail::Message(
            "--db expects sqlite, mysql or pgsql".to_string(),
        )),
    }
}

fn fixture_kind(name: &str) -> Option<Fixture> {
    Some(match name {
        "parcel-timing-fixtures" => Fixture::ParcelTiming,
        "parcel-properties-fixtures" => Fixture::ParcelProperties,
        "object-cross-fixtures" => Fixture::ObjectCross,
        "seated-cross-fixtures" => Fixture::SeatedCross,
        "seeded-sit-fixtures" => Fixture::SeatedSit,
        "script-teleport-fixtures" => Fixture::ScriptTeleport,
        "caps-fixtures" => Fixture::Caps,
        "login-fixtures" => Fixture::Login,
        "root-arrival-fixtures" => Fixture::RootArrival,
        "region-parity-fixtures" => Fixture::RegionParity,
        "circuit-fixtures" => Fixture::Circuit,
        "arrival-fixtures" => Fixture::Arrival,
        "trailing-fixtures" => Fixture::Trailing,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> RunSpec {
        match parse(args).unwrap() {
            Command::Run(spec) => spec,
            other => panic!("expected a run, got {other:?}"),
        }
    }

    #[test]
    fn grid_rust_assets_parses_in_any_flag_order() {
        let spec = run(&[
            "run", "assets", "grid", "--db", "sqlite", "--rust", "assets", "--region", "ferroan",
        ]);
        assert_eq!(spec.scenario, "assets");
        assert!(spec.grid);
        assert!(spec.ferroan_region);
        assert_eq!(spec.rust_services, vec!["assets".to_string()]);
        assert_eq!(spec.db, Database::Sqlite);
        assert!(spec.rust_assets());
        assert!(!spec.rust_accounts());
        assert!(!spec.rust_auth());
    }

    #[test]
    fn grid_rust_accounts_and_the_pair_parse() {
        let accounts = run(&["run", "login", "grid", "--rust", "accounts"]);
        assert!(accounts.rust_accounts());
        assert!(!accounts.rust_assets());
        let both = run(&["run", "login", "grid", "--rust", "assets,accounts"]);
        assert!(both.rust_assets());
        assert!(both.rust_accounts());
        assert!(!both.rust_auth());
        let auth = run(&["run", "login", "grid", "--rust", "auth"]);
        assert!(auth.rust_auth());
        assert!(!auth.rust_accounts());
        let all = run(&["run", "login", "grid", "--rust", "assets,accounts,auth"]);
        assert!(all.rust_assets() && all.rust_accounts() && all.rust_auth());
        assert!(require_known_services(&both.rust_services).is_ok());
        assert!(require_known_services(&all.rust_services).is_ok());
        let griduser = run(&["run", "hop", "grid", "--rust", "griduser"]);
        assert!(griduser.rust_griduser());
        assert!(!griduser.rust_presence());
        let prefs = run(&["run", "login", "grid", "--rust", "agentprefs"]);
        assert!(prefs.rust_agentprefs());
        let presence = run(&["run", "login", "grid", "--rust", "presence"]);
        assert!(presence.rust_presence());
        assert_eq!(presence.db, Database::Sqlite);
        let avatar = run(&["run", "login", "grid", "--rust", "avatar"]);
        assert!(avatar.rust_avatar());
        assert!(!avatar.rust_accounts());
        assert!(!avatar.rust_auth());
        let groups = run(&["run", "login", "grid", "--rust", "groups"]);
        assert!(groups.rust_groups());
        assert!(!groups.rust_assets());
        let avatar_groups = run(&["run", "login", "grid", "--rust", "avatar,groups"]);
        assert!(avatar_groups.rust_avatar() && avatar_groups.rust_groups());
        let profiles = run(&["run", "login", "grid", "--rust", "profiles"]);
        assert!(profiles.rust_profiles());
        assert!(!profiles.rust_groups());
        let groups_profiles = run(&["run", "login", "grid", "--rust", "groups,profiles"]);
        assert!(groups_profiles.rust_groups() && groups_profiles.rust_profiles());
        // Q28g: inventory joins the list, and its own run does not turn on
        // another service's database.
        let inventory = run(&["run", "login", "grid", "--rust", "inventory"]);
        assert!(inventory.rust_inventory());
        assert!(!inventory.rust_avatar());
        assert!(!inventory.rust_accounts());
        assert!(!inventory.rust_auth());
        let paired = run(&["run", "login", "grid", "--rust", "avatar,inventory"]);
        assert!(paired.rust_avatar() && paired.rust_inventory());
        assert!(require_known_services(&griduser.rust_services).is_ok());
        assert!(require_known_services(&avatar.rust_services).is_ok());
        assert!(require_known_services(&groups.rust_services).is_ok());
        assert!(require_known_services(&avatar_groups.rust_services).is_ok());
        assert!(require_known_services(&profiles.rust_services).is_ok());
        assert!(require_known_services(&groups_profiles.rust_services).is_ok());
        assert!(require_known_services(&inventory.rust_services).is_ok());
        assert!(require_known_services(&paired.rust_services).is_ok());
    }

    #[test]
    fn rust_grid_parses_alone_and_beside_the_other_services() {
        let grid = run(&["run", "login", "grid", "--rust", "grid"]);
        assert!(grid.rust_grid());
        assert!(!grid.rust_accounts());
        assert!(!grid.rust_griduser());
        assert!(!grid.ferroan_region);
        assert!(require_known_services(&grid.rust_services).is_ok());
        let both = run(&[
            "run",
            "login",
            "grid",
            "--region",
            "ferroan",
            "--rust",
            "accounts,grid",
        ]);
        assert!(both.rust_accounts());
        assert!(both.rust_grid());
        assert!(both.ferroan_region);
        assert!(require_known_services(&both.rust_services).is_ok());
        // The refusal message ends on the list's last entry, login (Q36g2),
        // with profiles (Q34f) and groups (Q33f) the entries before it.
        let error = require_known_services(&["neighbour".into()]).expect_err("unknown service");
        assert!(error.contains("groups, profiles and login"));
        assert!(error.starts_with("neighbour is not served"));
    }

    /// Q36g2: `--rust login` parses, is known, and reads as its own flag
    /// beside the seven it subsumes. The union itself is
    /// `rust_service_union`, pinned by `a_login_run_wires_the_seven_services`
    /// below; this test pins the argument half and the refusal's last three
    /// entries, which the list's growth moved twice.
    #[test]
    fn rust_login_parses_alone_and_beside_the_other_services() {
        let login = run(&["run", "login", "grid", "--rust", "login"]);
        assert!(login.rust_login());
        assert!(!login.rust_presence());
        assert!(!login.rust_accounts());
        assert!(!login.ferroan_region);
        assert!(require_known_services(&login.rust_services).is_ok());
        let both = run(&[
            "run",
            "login",
            "grid",
            "--region",
            "ferroan",
            "--rust",
            "login,griduser",
        ]);
        assert!(both.rust_login());
        assert!(both.rust_griduser());
        assert!(both.ferroan_region);
        assert!(require_known_services(&both.rust_services).is_ok());
        // The subsumed flags are the union's answer and not a claim the user
        // named them: `--rust login` alone does not set them on the spec.
        // `rust_service_union` ORs them in, and
        // `a_login_run_wires_the_seven_services` pins the union.
        assert!(!login.rust_grid());
        let error = require_known_services(&["loginn".into()]).expect_err("typo");
        assert!(error.starts_with("loginn is not served"));
    }

    /// Q36g2: the union itself, which is the flag's central behaviour — one
    /// run where `ferroan-robust` serves account, auth, grid user, grid,
    /// avatar, inventory and login, and the C# side points at it. Pinned over
    /// parsed argument lists rather than a grid: `--rust login` alone sets
    /// all seven, naming one of them beside it answers the same union in
    /// either order, and a run without the flag is the user's own list with
    /// neither section following anything. Every assertion is one OR or one
    /// assignment in `rust_service_union`, so dropping any of them reddens
    /// this and not only a live run.
    #[test]
    fn a_login_run_wires_the_seven_services() {
        let alone = rust_service_union(&run(&["run", "login", "grid", "--rust", "login"]));
        assert!(alone.accounts, "accounts is not wired with the login");
        assert!(alone.auth, "auth is not wired with the login");
        assert!(alone.griduser, "griduser is not wired with the login");
        assert!(alone.grid, "grid is not wired with the login");
        assert!(alone.avatar, "avatar is not wired with the login");
        assert!(
            alone.login_presence,
            "the login's presence section is not wired with the login"
        );
        assert!(
            alone.inventory,
            "the login's inventory section is not wired with the login"
        );
        // Naming one of the seven beside the login wires the same run, and
        // the list's order changes nothing: the union is a set, not a tail.
        let named = run(&["run", "login", "grid", "--rust", "login,griduser"]);
        assert_eq!(rust_service_union(&named), alone);
        let reordered = run(&["run", "login", "grid", "--rust", "griduser,login"]);
        assert_eq!(rust_service_union(&reordered), alone);
        // Q815: the persistent grid's `--rust login` reads the same union, so
        // it cannot wire a different set from the run it copies.
        assert_eq!(rust_service_union(&RunSpec::persistent_rust_login()), alone);
        // Without the login the run is what the user asked for: the six
        // flags answer their own names and neither section follows anything.
        let plain = rust_service_union(&run(&["run", "login", "grid", "--rust", "accounts,grid"]));
        assert!(plain.accounts && plain.grid);
        assert!(!plain.auth && !plain.griduser && !plain.avatar);
        assert!(!plain.login_presence && !plain.inventory);
        // Q28g's `--rust inventory` serves inventory on its own, with no
        // login: the union carries the flag as well as the login's own
        // section, and nothing else follows it. A union that read only the
        // login would drop this and take Q28g's flag with it.
        let inventory = rust_service_union(&run(&["run", "login", "grid", "--rust", "inventory"]));
        assert!(inventory.inventory, "--rust inventory is not wired");
        assert!(!inventory.accounts && !inventory.auth && !inventory.griduser);
        assert!(!inventory.grid && !inventory.avatar);
        assert!(!inventory.login_presence);
        // `--rust presence` is not the login's presence: on SQLite it leaves
        // presence in the C# process, the opposite of what a login writing
        // sessions needs, so the pair is refused by name in `run_linux` and
        // the union does not carry it across.
        let presence = rust_service_union(&run(&["run", "login", "grid", "--rust", "presence"]));
        assert!(!presence.login_presence);
        let none = rust_service_union(&run(&["run", "login", "grid"]));
        assert_eq!(
            none,
            RustServiceUnion {
                accounts: false,
                auth: false,
                avatar: false,
                griduser: false,
                grid: false,
                login_presence: false,
                inventory: false,
            }
        );
    }

    #[test]
    fn compare_grid_parses_in_both_spellings_on_any_database() {
        // The dispatch refuses sqlite and pgsql; parsing accepts them so the
        // refusal names the store rather than the syntax.
        for args in [
            vec!["compare", "grid", "--db", "mysql"],
            vec!["grid", "--db", "mysql"],
            vec!["compare", "grid"],
            vec!["grid"],
        ] {
            match parse(&args).unwrap() {
                Command::Compare { service, db, .. } => {
                    assert_eq!(service, "grid");
                    if args.contains(&"--db") {
                        assert_eq!(db, Database::Mysql);
                    } else {
                        assert_eq!(db, Database::Sqlite);
                    }
                }
                other => panic!("expected compare, got {other:?}"),
            }
        }
        assert!(matches!(
            parse(&["grid", "--region", "ferroan"]),
            Err(ParseFail::Usage)
        ));
    }

    #[test]
    fn rust_list_trims_and_drops_duplicates() {
        let spec = run(&["run", "all", "grid", "--rust", "assets, assets"]);
        assert_eq!(spec.rust_services, vec!["assets".to_string()]);
        assert!(!spec.ferroan_region);
        assert_eq!(spec.db, Database::Sqlite);
    }

    #[test]
    fn compare_assets_defaults_to_sqlite() {
        match parse(&["compare", "assets"]).unwrap() {
            Command::Compare {
                service,
                db,
                backend,
            } => {
                assert_eq!(service, "assets");
                assert_eq!(db, Database::Sqlite);
                assert_eq!(backend, AssetBackend::Stock);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["assets", "--db", "pgsql"]).unwrap() {
            Command::Compare {
                service,
                db,
                backend,
            } => {
                assert_eq!(service, "assets");
                assert_eq!(db, Database::Pgsql);
                assert_eq!(backend, AssetBackend::Stock);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["accounts"]).unwrap() {
            Command::Compare {
                service,
                db,
                backend,
            } => {
                assert_eq!(service, "accounts");
                assert_eq!(db, Database::Sqlite);
                assert_eq!(backend, AssetBackend::Stock);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["auth"]).unwrap() {
            Command::Compare { service, db, .. } => {
                assert_eq!(service, "auth");
                assert_eq!(db, Database::Sqlite);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["avatar"]).unwrap() {
            Command::Compare { service, db, .. } => {
                assert_eq!(service, "avatar");
                assert_eq!(db, Database::Sqlite);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["compare", "avatar"]).unwrap() {
            Command::Compare { service, .. } => assert_eq!(service, "avatar"),
            other => panic!("expected compare, got {other:?}"),
        }
        assert!(matches!(
            parse(&["avatar", "--backend", "xasset"]),
            Err(ParseFail::Message(text)) if text.contains("live assets")
        ));
        assert!(require_known_services(&["accounts".into()]).is_ok());
        match parse(&["griduser"]).unwrap() {
            Command::Compare { service, db, .. } => {
                assert_eq!(service, "griduser");
                assert_eq!(db, Database::Sqlite);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["presence", "--db", "mysql"]).unwrap() {
            Command::Compare { service, db, .. } => {
                assert_eq!(service, "presence");
                assert_eq!(db, Database::Mysql);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["compare", "agentprefs"]).unwrap() {
            Command::Compare { service, .. } => assert_eq!(service, "agentprefs"),
            other => panic!("expected compare, got {other:?}"),
        }
    }

    #[test]
    fn basicphysics_is_opt_in_on_a_run() {
        let spec = run(&["run", "walk", "--physics", "basicphysics"]);
        assert!(spec.basic_physics);
        assert!(!spec.grid);
        let grid = run(&[
            "run",
            "walk",
            "grid",
            "--region",
            "ferroan",
            "--physics",
            "basicphysics",
        ]);
        assert!(grid.basic_physics);
        assert!(grid.ferroan_region);
        assert!(!run(&["run", "login", "grid"]).basic_physics);
        assert!(parse(&["run", "walk", "--physics", "ubode"]).is_err());
        assert!(parse(&["compare", "region", "--physics", "basicphysics"]).is_err());
        assert!(
            parse(&[
                "up",
                "grid",
                "--region",
                "ferroan",
                "--physics",
                "basicphysics"
            ])
            .is_err()
        );
    }

    #[test]
    fn hg_is_a_switch_on_grid_runs_and_refused_elsewhere() {
        // The second grid (Q37a1a): `--hg` on a grid run, and nowhere else.
        let spec = run(&["run", "login", "grid", "--hg"]);
        assert!(spec.hg);
        assert!(spec.grid);
        // The default run keeps the flag off, and beside the other grid
        // flags the switch parses in any position.
        assert!(!run(&["run", "login", "grid"]).hg);
        assert!(run(&["run", "login", "grid", "--hg", "--rust", "accounts"]).hg);
        assert!(run(&["run", "login", "grid", "--rust", "accounts", "--hg"]).hg);
        // A standalone run parses the flag for run_spec to refuse; the
        // sweep test carries the per-scenario matrix.
        let standalone = run(&["run", "login", "--hg"]);
        assert!(standalone.hg);
        assert!(!standalone.grid);
        // Every other command that takes flags refuses it at parse time.
        for args in [
            vec!["up", "grid", "--region", "ferroan", "--hg"],
            vec!["experience", "--hg"],
            vec!["compare", "region", "--hg"],
            vec!["assets", "--hg"],
            vec!["auth", "--hg"],
            vec!["accounts", "--hg"],
            vec!["grid", "--hg"],
            vec!["griduser", "--hg"],
            // The running assets form keeps its one shape.
            vec!["run", "assets", "--running", "--hg"],
        ] {
            let parsed = parse(&args);
            assert!(
                matches!(parsed, Err(ParseFail::Usage)),
                "{args:?} should be usage, got {parsed:?}"
            );
        }
        // The running assets form without the flag still parses.
        assert!(matches!(
            parse(&["run", "assets", "--running"]),
            Ok(Command::RunningAssets { .. })
        ));
    }

    #[test]
    fn prim_capture_requires_the_csharp_grid_and_basicphysics() {
        for scenario in [
            "prim-capture",
            "prim-compressed",
            "prim-probes",
            "prim-arrival",
            "material-override",
            "object-properties",
            "object-culling",
            "object-culling-edge",
            "rez-prim",
            "rez-ray",
            "edit-transform",
            "perm-deny",
            "edit-linkset",
            "object-cross",
            "seated-cross",
            "seeded-sit",
            "child-view",
            "child-mirror",
            "store-handoff",
            "prim-load",
            "parcel-timing",
            "parcel-properties",
        ] {
            assert!(parse(&["run", scenario, "grid"]).is_err());
            assert!(parse(&["run", scenario, "grid", "--physics", "ubode"]).is_err());
            assert!(parse(&["run", scenario, "--physics", "basicphysics"]).is_err());
            let ferroan = parse(&[
                "run",
                scenario,
                "grid",
                "--region",
                "ferroan",
                "--physics",
                "basicphysics",
            ]);
            assert_eq!(
                ferroan.is_ok(),
                matches!(
                    scenario,
                    "prim-arrival"
                        | "material-override"
                        | "prim-compressed"
                        | "object-properties"
                        | "child-view"
                        | "object-cross"
                        | "object-culling"
                        | "object-culling-edge"
                        | "rez-prim"
                        | "rez-ray"
                        | "edit-transform"
                        | "perm-deny"
                        | "edit-linkset"
                        | "prim-probes"
                )
            );
            assert!(run(&["run", scenario, "grid", "--physics", "basicphysics"]).basic_physics);
        }
        let ferroan = run(&["run", "parcel-timing", "grid", "--region", "ferroan"]);
        assert!(ferroan.ferroan_region);
        assert!(!ferroan.basic_physics);
        assert!(parse(&["run", "parcel-timing", "grid", "--region", "ferroan"]).is_ok());
        let properties = run(&["run", "parcel-properties", "grid", "--region", "ferroan"]);
        assert!(properties.ferroan_region);
        assert!(!properties.basic_physics);
        assert!(parse(&["run", "parcel-properties", "grid", "--region", "ferroan"]).is_ok());
        let compressed = run(&["run", "prim-compressed", "grid", "--region", "ferroan"]);
        assert!(compressed.ferroan_region);
        assert!(!compressed.basic_physics);
        assert!(parse(&["run", "prim-compressed", "grid", "--region", "ferroan"]).is_ok());
        let probes = run(&["run", "prim-probes", "grid", "--region", "ferroan"]);
        assert!(probes.ferroan_region);
        assert!(!probes.basic_physics);
        assert!(parse(&["run", "prim-probes", "grid", "--region", "ferroan"]).is_ok());
        assert!(parse(&["run", "parcel-hide", "grid"]).is_err());
        assert!(run(&["run", "parcel-hide", "grid", "--physics", "basicphysics"]).basic_physics);
        let hide = run(&["run", "parcel-hide", "grid", "--region", "ferroan"]);
        assert!(hide.ferroan_region);
        assert!(!hide.basic_physics);
        let both = run(&[
            "run",
            "parcel-hide",
            "grid",
            "--region",
            "ferroan",
            "--physics",
            "basicphysics",
        ]);
        assert!(both.ferroan_region);
        assert!(both.basic_physics);
    }

    #[test]
    fn compare_region_takes_no_database() {
        match parse(&["compare", "region"]).unwrap() {
            Command::Compare {
                service,
                db,
                backend,
            } => {
                assert_eq!(service, "region");
                assert_eq!(db, Database::Sqlite);
                assert_eq!(backend, AssetBackend::Stock);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        assert!(parse(&["compare", "region", "--db", "mysql"]).is_err());
        assert!(parse(&["compare", "region", "--backend", "xasset"]).is_err());
    }

    #[test]
    fn existing_live_forms_still_parse() {
        assert!(matches!(parse(&["build"]), Ok(Command::Build)));
        assert!(matches!(parse(&["gate"]), Ok(Command::Gate)));
        assert!(matches!(parse(&["record-twice"]), Ok(Command::RecordTwice)));
        assert!(parse(&["record-twice", "login"]).is_err());
        assert!(matches!(
            parse(&["up"]),
            Ok(Command::Up {
                ferroan_assets: false
            })
        ));
        assert!(matches!(
            parse(&["up", "--assets", "ferroan"]),
            Ok(Command::Up {
                ferroan_assets: true
            })
        ));
        assert!(matches!(
            parse(&["up", "grid", "--region", "ferroan"]),
            Ok(Command::UpGrid {
                bind: None,
                rust_login: false
            })
        ));
        assert!(matches!(
            parse(&[
                "up",
                "grid",
                "--bind",
                "192.0.2.1",
                "--region",
                "ferroan"
            ]),
            Ok(Command::UpGrid {
                bind: Some(bind),
                rust_login: false
            }) if bind == "192.0.2.1"
        ));
        assert!(matches!(
            parse(&[
                "up",
                "grid",
                "--region",
                "ferroan",
                "--rust",
                "login",
                "--bind",
                "192.0.2.1"
            ]),
            Ok(Command::UpGrid {
                bind: Some(bind),
                rust_login: true
            }) if bind == "192.0.2.1"
        ));
        assert!(matches!(parse(&["down"]), Ok(Command::Down)));
        assert!(matches!(
            parse(&["persistent-grid-check"]),
            Ok(Command::PersistentGridCheck { rust_login: false })
        ));
        assert!(matches!(
            parse(&["persistent-grid-check", "--rust", "login"]),
            Ok(Command::PersistentGridCheck { rust_login: true })
        ));
        // The check takes no region, no bind and no other flag: it starts the
        // grid itself and prints what it started.
        assert!(matches!(
            parse(&["persistent-grid-check", "--region", "ferroan"]),
            Err(ParseFail::Usage)
        ));
        assert!(matches!(
            parse(&["persistent-grid-check", "--bind", "192.0.2.1"]),
            Err(ParseFail::Usage)
        ));
        assert!(matches!(
            parse(&["persistent-grid-check", "--rust", "groups"]),
            Err(ParseFail::Message(text)) if text.contains("groups")
        ));
        let (base, kept) =
            split_port_base(&["run", "login", "grid", "--port-base", "20000"]).unwrap();
        assert_eq!(base, Some(20_000));
        assert_eq!(kept, vec!["run", "login", "grid"]);
        let spec = run(&kept);
        assert_eq!(spec.scenario, "login");
        assert!(spec.grid);
        assert!(split_port_base(&["run", "--port-base"]).is_err());
        assert!(split_port_base(&["run", "--port-base", "nope"]).is_err());
        assert!(split_port_base(&["run", "--port-base", "0"]).is_err());
        assert!(split_port_base(&["--port-base", "20000", "--port-base", "21000"]).is_err());
        let spec = run(&["run", "login"]);
        assert!(!spec.grid);
        assert_eq!(spec.scenario, "login");
        let spec = run(&["run", "all", "grid"]);
        assert!(spec.grid);
        assert!(spec.rust_services.is_empty());
        let spec = run(&["run", "caps", "grid", "--region", "ferroan"]);
        assert!(spec.ferroan_region);
        assert!(matches!(
            parse(&["run", "assets", "--running"]),
            Ok(Command::RunningAssets {
                db: Database::Sqlite
            })
        ));
        assert!(matches!(
            parse(&["login-fixtures", "capture"]),
            Ok(Command::Fixture {
                kind: Fixture::Login,
                path
            }) if path == "capture"
        ));
    }

    /// Q815: the persistent grid takes `--rust login` and nothing else, and
    /// says which name it refused rather than printing usage.
    #[test]
    fn the_persistent_grid_refuses_every_rust_service_but_login_by_name() {
        assert!(matches!(
            parse(&["up", "grid", "--region", "ferroan", "--rust", "login"]),
            Ok(Command::UpGrid {
                bind: None,
                rust_login: true
            })
        ));
        // A repeated value is the same union member once, so it still parses.
        assert!(matches!(
            parse(&["up", "grid", "--region", "ferroan", "--rust", "login,login"]),
            Ok(Command::UpGrid {
                rust_login: true,
                ..
            })
        ));
        for name in [
            "assets",
            "accounts",
            "auth",
            "griduser",
            "presence",
            "agentprefs",
            "avatar",
            "inventory",
            "grid",
            "groups",
            "profiles",
        ] {
            let refused = parse(&["up", "grid", "--region", "ferroan", "--rust", name]);
            assert!(
                matches!(&refused, Err(ParseFail::Message(text))
                    if text.contains(name) && text.contains("accepts only login")),
                "--rust {name} was not refused by name: {refused:?}"
            );
        }
        // A refusal names every name it was given, not just the first.
        let refused = parse(&[
            "up",
            "grid",
            "--region",
            "ferroan",
            "--rust",
            "assets,groups",
        ]);
        assert!(
            matches!(&refused, Err(ParseFail::Message(text))
                if text.contains("assets") && text.contains("groups")),
            "{refused:?}"
        );
        // A wrong value is still usage, and so is a missing value.
        assert!(matches!(
            parse(&["up", "grid", "--region", "ferroan", "--rust"]),
            Err(ParseFail::Usage)
        ));
        assert!(matches!(
            parse(&["up", "grid", "--region", "ferroan", "--rust", "-x"]),
            Err(ParseFail::Usage)
        ));
    }

    #[test]
    fn incomplete_flags_are_usage() {
        assert!(parse(&["run"]).is_err());
        assert!(parse(&["run", "all", "grid", "--rust"]).is_err());
        assert!(parse(&["run", "all", "grid", "--rust", "assets,"]).is_err());
        assert!(parse(&["run", "all", "grid", "--region"]).is_err());
        assert!(parse(&["up", "grid"]).is_err());
        assert!(parse(&["compare"]).is_err());
        assert!(parse(&["assets", "grid"]).is_err());
    }

    /// Q640: `live experience` is the MySQL profile only. The bare form and
    /// `--db mysql` parse; any other database names the pin's one store; the
    /// grid-run flags stay usage errors.
    #[test]
    fn experience_takes_only_the_mysql_profile() {
        assert_eq!(parse(&["experience"]).unwrap(), Command::Experience);
        assert_eq!(
            parse(&["experience", "--db", "mysql"]).unwrap(),
            Command::Experience
        );
        for db in ["sqlite", "pgsql"] {
            assert!(matches!(
                parse(&["experience", "--db", db]),
                Err(ParseFail::Message(text)) if text.contains("MySQL only")
            ));
        }
        assert!(matches!(
            parse(&["experience", "--db"]),
            Err(ParseFail::Usage)
        ));
        for flag in [
            vec!["--running"],
            vec!["--region", "ferroan"],
            vec!["--bind", "127.0.0.2"],
            vec!["--rust", "assets"],
            vec!["--backend", "xasset"],
            vec!["--physics", "basicphysics"],
        ] {
            let mut args = vec!["experience"];
            args.extend(flag.iter());
            assert!(
                matches!(parse(&args), Err(ParseFail::Usage)),
                "accepted {args:?}"
            );
        }
    }

    /// Q37a1b: `live hg-pair` is the pair's recording run form; its only
    /// flag is `--write`, and every other token is refused with the message
    /// that says so.
    #[test]
    fn hg_pair_takes_only_write() {
        assert_eq!(
            parse(&["hg-pair"]).unwrap(),
            Command::HgPair { write: false }
        );
        assert_eq!(
            parse(&["hg-pair", "--write"]).unwrap(),
            Command::HgPair { write: true }
        );
        for extra in [
            vec!["--hg"],
            vec!["--write", "--write"],
            vec!["extra"],
            vec!["--db", "mysql"],
        ] {
            let mut args = vec!["hg-pair"];
            args.extend(extra.iter());
            assert!(
                matches!(parse(&args), Err(ParseFail::Message(text)) if text.contains("--write")),
                "accepted {args:?}"
            );
        }
    }

    #[test]
    fn mysql_and_pgsql_name_p1a1_and_unknown_services_are_refused() {
        assert_eq!(
            Database::Mysql.require_ready().unwrap_err(),
            "mysql needs P1.A1 (#59) before the harness can use it"
        );
        assert_eq!(
            Database::Pgsql.require_ready().unwrap_err(),
            "pgsql needs P1.A1 (#59) before the harness can use it"
        );
        assert!(Database::Sqlite.require_ready().is_ok());
        match parse(&["assets", "--backend", "xasset", "--db", "mysql"]).unwrap() {
            Command::Compare {
                service,
                db,
                backend,
            } => {
                assert_eq!(service, "assets");
                assert_eq!(db, Database::Mysql);
                assert_eq!(backend, AssetBackend::Xasset);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["compare", "assets", "--db", "pgsql", "--backend", "xasset"]).unwrap() {
            Command::Compare { db, backend, .. } => {
                assert_eq!(db, Database::Pgsql);
                assert_eq!(backend, AssetBackend::Xasset);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["assets", "--db", "mysql"]).unwrap() {
            Command::Compare { db, backend, .. } => {
                assert_eq!(backend, AssetBackend::Stock);
                assert_eq!(
                    db.require_ready().unwrap_err(),
                    "mysql needs P1.A1 (#59) before the harness can use it"
                );
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["assets", "--backend", "fsassets", "--db", "mysql"]).unwrap() {
            Command::Compare { db, backend, .. } => {
                assert_eq!(db, Database::Mysql);
                assert_eq!(backend, AssetBackend::Fsassets);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        match parse(&["assets", "--backend", "fsassets", "--db", "pgsql"]).unwrap() {
            Command::Compare { db, backend, .. } => {
                assert_eq!(db, Database::Pgsql);
                assert_eq!(backend, AssetBackend::Fsassets);
            }
            other => panic!("expected compare, got {other:?}"),
        }
        let refused = parse(&["assets", "--backend", "legacy"]).unwrap_err();
        assert!(matches!(refused, ParseFail::Message(text) if text.contains("fsassets")));
        assert!(matches!(
            parse(&["accounts", "--backend", "xasset"]),
            Err(ParseFail::Message(text)) if text.contains("live assets")
        ));
        assert!(matches!(
            parse(&["run", "assets", "grid", "--backend", "xasset", "--db", "mysql"]),
            Err(ParseFail::Message(text)) if text.contains("live assets")
        ));
        let error = require_known_services(&["assets".into(), "nope".into()]).unwrap_err();
        assert!(error.contains("nope"));
        assert!(error.contains("assets"));
        // Q28g: `--rust inventory` is served, so it is no longer refused.
        assert!(require_known_services(&["inventory".into()]).is_ok());
        assert!(require_known_services(&["assets".into(), "inventory".into()]).is_ok());
    }

    /// Every scenario's grid / `--region ferroan` / `--physics basicphysics` /
    /// `--hg` / `--running` combinations, recorded before the registration
    /// table.
    #[test]
    fn every_scenario_keeps_its_accepted_flags() {
        const KNOWN: &[&str] = &[
            "login",
            "walk",
            "chat",
            "build",
            "teleport",
            "script-teleport",
            "texture",
            "inventory",
            "assets",
            "all",
            "caps",
            "ferrobot",
            "limits",
            "roots",
            "hop",
            "uploads",
            "avatars",
            "neighbour",
            "report",
            "prim-capture",
            "prim-compressed",
            "prim-probes",
            "prim-arrival",
            "material-override",
            "object-properties",
            "object-culling",
            "object-culling-edge",
            "rez-prim",
            "rez-ray",
            "edit-transform",
            "perm-deny",
            "edit-linkset",
            "object-cross",
            "seated-cross",
            "seeded-sit",
            "child-view",
            "child-mirror",
            "child-teleport",
            "store-handoff",
            "prim-load",
            "parcel-timing",
            "parcel-properties",
            "parcel-empty",
            "parcel-multi",
            "parcel-lone",
            "parcel-legacy",
            "not-a-scenario",
        ];
        for scenario in KNOWN {
            for grid in [false, true] {
                for region in [false, true] {
                    for physics in [false, true] {
                        for running in [false, true] {
                            for hg in [false, true] {
                                expect_flags(scenario, grid, region, physics, running, hg);
                            }
                        }
                    }
                }
            }
        }
    }

    fn expect_flags(
        scenario: &str,
        grid: bool,
        region: bool,
        physics: bool,
        running: bool,
        hg: bool,
    ) {
        let mut args = vec!["run", scenario];
        if grid {
            args.push("grid");
        }
        if region {
            args.extend_from_slice(&["--region", "ferroan"]);
        }
        if physics {
            args.extend_from_slice(&["--physics", "basicphysics"]);
        }
        if hg {
            args.push("--hg");
        }
        if running {
            args.push("--running");
        }
        let parsed = parse(&args);
        let label = args.join(" ");
        if running {
            if scenario == "assets" && !grid && !region && !physics && !hg {
                match parsed {
                    Ok(Command::RunningAssets { db }) => {
                        assert_eq!(db, Database::Sqlite, "{label}")
                    }
                    other => {
                        panic!("{label} should keep the running asset services, got {other:?}")
                    }
                }
            } else {
                assert!(
                    matches!(parsed, Err(ParseFail::Usage)),
                    "{label} should be usage, got {parsed:?}"
                );
            }
            return;
        }
        if matches!(
            scenario,
            "prim-arrival"
                | "material-override"
                | "prim-compressed"
                | "object-properties"
                | "object-culling"
                | "object-culling-edge"
                | "rez-prim"
                | "rez-ray"
                | "edit-transform"
                | "perm-deny"
                | "edit-linkset"
                | "prim-probes"
        ) && region
            && !grid
        {
            assert!(
                matches!(parsed, Err(ParseFail::Usage)),
                "{label} should be usage, got {parsed:?}"
            );
            return;
        }
        if matches!(scenario, "child-view" | "child-teleport") {
            if !grid || !physics {
                match parsed {
                    Err(ParseFail::Message(text)) => assert_eq!(
                        text,
                        format!(
                            "use live run {scenario} grid --physics basicphysics for the Pin8 capture"
                        ),
                        "{label}"
                    ),
                    other => {
                        panic!("{label} should require the child-view grid form, got {other:?}")
                    }
                }
                return;
            }
        } else if scenario == "object-cross" {
            if !grid || !physics {
                match parsed {
                    Err(ParseFail::Message(text)) => assert_eq!(
                        text,
                        "use live run object-cross grid --physics basicphysics for the Pin8 capture, or add --region ferroan to cross from Ferroan",
                        "{label}"
                    ),
                    other => {
                        panic!("{label} should require the object-cross grid form, got {other:?}")
                    }
                }
                return;
            }
        } else if scenario == "child-mirror" {
            if !grid || !physics || region {
                match parsed {
                    Err(ParseFail::Message(text)) => assert_eq!(
                        text,
                        "use live run child-mirror grid --physics basicphysics to compare the Ferroan neighbour with the Pin8 capture",
                        "{label}"
                    ),
                    other => {
                        panic!("{label} should require the child-mirror grid form, got {other:?}")
                    }
                }
                return;
            }
        } else if matches!(scenario, "parcel-timing" | "parcel-properties") {
            let pin8 = grid && physics && !region;
            let ferroan = grid && region && !physics;
            if !pin8 && !ferroan {
                match parsed {
                    Err(ParseFail::Message(text)) => assert_eq!(
                        text,
                        format!(
                            "use live run {scenario} grid --physics basicphysics for the Pin8 capture, or --region ferroan to compare it"
                        ),
                        "{label}"
                    ),
                    other => panic!("{label} should name both forms, got {other:?}"),
                }
                return;
            }
        } else if (matches!(
            scenario,
            "prim-capture" | "seated-cross" | "seeded-sit" | "store-handoff" | "prim-load"
        ) || (matches!(
            scenario,
            "prim-arrival"
                | "material-override"
                | "prim-compressed"
                | "object-properties"
                | "object-culling"
                | "object-culling-edge"
                | "rez-prim"
                | "rez-ray"
                | "edit-transform"
                | "perm-deny"
                | "edit-linkset"
                | "prim-probes"
        ) && !region))
            && (!grid || region || !physics)
        {
            match parsed {
                Err(ParseFail::Message(text)) => assert_eq!(
                    text,
                    format!(
                        "use live run {scenario} grid --physics basicphysics for the Pin8 capture"
                    ),
                    "{label}"
                ),
                other => panic!("{label} should require the Pin8 capture form, got {other:?}"),
            }
            return;
        }
        match parsed {
            Ok(Command::Run(spec)) => {
                assert_eq!(spec.scenario, scenario, "{label}");
                assert_eq!(spec.grid, grid, "{label}");
                assert_eq!(spec.ferroan_region, region, "{label}");
                assert_eq!(spec.basic_physics, physics, "{label}");
                assert_eq!(spec.hg, hg, "{label}");
                assert!(spec.rust_services.is_empty(), "{label}");
                assert_eq!(spec.db, Database::Sqlite, "{label}");
            }
            other => panic!("{label} should parse as a run, got {other:?}"),
        }
    }
}
