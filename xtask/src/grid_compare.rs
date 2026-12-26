// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask live compare grid --db mysql`: the pinned
//! `GridServiceConnector` and `ferroan-robust` answer the same `POST /grid`
//! forms over copies of one MySQL regions store (Q29f).
//!
//! The run has three phases. A seed phase starts the pinned C# GridServer on
//! one database and posts the seed registrations through its own connector,
//! so the store holds rows the pin wrote (`GridService.cs` RegisterRegion,
//! the `Region_` flag keys and `DefaultRegionFlags` at `GridService.cs`
//! 368–377, over `MySQLRegionData`). The store is then copied: the Rust side's
//! realm table `CREATE TABLE ... LIKE regions` and `INSERT ... SELECT *`, the
//! same copy `cargo xtask grid cross mysql` makes for its second realm. The
//! compare phase starts the C# connector on the `regions` realm and
//! `ferroan-robust` on the copied realm and posts the same form list to both
//! `/grid` endpoints, requiring the same status, the same content type and the
//! same body for every form, and then the same rows in both realm tables with
//! `last_seen` folded (the two sides stamp it a moment apart).
//!
//! The form list is the family's hand-written one (`griduser_forms`,
//! `presence_null_forms` in `form_compare.rs`), modelled on the bodies
//! `fixtures/grid/service.json` recorded from the pin's own handler. It covers
//! the behaviours the Q29f row names — `get_neighbours`, a region lookup by
//! name and `get_region_range` — with the cases that tell a wrong
//! implementation apart: a neighbour box that holds the queried region itself
//! and a hyperlink row, name lookups in another case, a host-bearing name and
//! a refused name, range boxes that snap, widen, invert and miss, the
//! registration refusals, the TB303 size-else branch, the scoped takes and the
//! refused shard header.
//!
//! The store is MySQL because the pin ships Null, MySQL and PostgreSQL
//! RegionData and no SQLite one, and the Rust grid opener serves the Null and
//! MySQL stores only (docs/found/Q29c.md). `--db sqlite` and `--db pgsql` are
//! refused in `live_args.rs` with that reason.
//!
//! The container is the `ferroan-q20-mysql` schema server on 127.0.0.1:13306
//! the other cross-reads use; `cargo xtask schema servers` and the CI live job
//! start it. The database and both realms are named for this process and are
//! dropped when the run ends, on every exit path.

use std::process::ExitCode;

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::Path;

#[cfg(target_os = "linux")]
use crate::form_compare::{Engine, Running};
#[cfg(target_os = "linux")]
use crate::live;
#[cfg(target_os = "linux")]
use crate::repo_root;

/// The database and realm names carry this prefix plus the process id, so two
/// runs on one server cannot collide and a leftover is recognisable.
#[cfg(any(target_os = "linux", test))]
const NAME_PREFIX: &str = "q29fg";
/// The copied realm table the Rust side reads and writes.
#[cfg(target_os = "linux")]
const RUST_REALM: &str = "q29fg_r";
/// The pin's default realm, which the C# side reads and writes.
#[cfg(target_os = "linux")]
const CSHARP_REALM: &str = "regions";
#[cfg(any(target_os = "linux", test))]
const MODULE: &str = "OpenSim.Services.GridService.dll:GridService";
#[cfg(any(target_os = "linux", test))]
const PROVIDER: &str = "OpenSim.Data.MySQL.dll";
#[cfg(any(target_os = "linux", test))]
const CONNECTOR: &str = "GridServiceConnector";
#[cfg(any(target_os = "linux", test))]
const SECTION: &str = "GridService";
#[cfg(target_os = "linux")]
const PATH: &str = "/grid";
/// `GridServiceConnectorLoader.cs` 123 logs this once the connector loaded.
#[cfg(target_os = "linux")]
const LOADED: &str = "GridServiceConnector loaded successfully";

pub(crate) fn compare_mysql() -> ExitCode {
    finish(compare_mysql_inner())
}

fn compare_mysql_inner() -> Result<String, String> {
    // The family's shape (`compare_griduser_inner` in `form_compare.rs`):
    // the entry compiles everywhere and a non-Linux build refuses with a
    // message, so the Windows and macOS `cargo xtask check` runners still
    // build this module.
    #[cfg(target_os = "linux")]
    {
        compare_mysql_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("cargo xtask live compare grid runs on Linux".to_string())
    }
}

fn finish(result: Result<String, String>) -> ExitCode {
    match result {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("live: grid: {error}");
            ExitCode::from(1)
        }
    }
}

/// The database name for this process, already checked.
#[cfg(any(target_os = "linux", test))]
fn database_name() -> String {
    format!("{NAME_PREFIX}_{}", std::process::id())
}

#[cfg(target_os = "linux")]
fn compare_mysql_linux() -> Result<String, String> {
    if let Some(pid) = live::standalone_is_up()? {
        return Err(format!(
            "the harness is already up (pid {pid}); run cargo xtask live down first"
        ));
    }
    let _state = crate::grid_state::claim()?;
    live::ensure_region_built()?;
    let database = database_name();
    if !crate::form_compare::valid_db_name(&database) {
        return Err(format!("refusing database name {database}"));
    }
    // The first statement tells a stopped container from a failed run; it
    // comes before the create, which would fail on the same container with a
    // bare docker error.
    crate::form_compare::docker_mysql("SELECT 1;").map_err(|error| {
        format!("{error}\nstart the schema server first (cargo xtask schema servers)")
    })?;
    // The run directory comes before the database create: from the moment
    // the database exists, every path below must reach the drop at the end
    // of this function, and the directory has no dependency on it.
    let run = live::scratch_run().join("grid-compare");
    fs::create_dir_all(&run)
        .map_err(|error| format!("could not create {}: {error}", run.display()))?;
    crate::form_compare::create_database(Engine::Mysql, &database)?;
    let outcome = (|| {
        let records = seed_and_compare(&database, &run)?;
        let rows = dump(&database, CSHARP_REALM)?;
        let copied = dump(&database, RUST_REALM)?;
        if rows != copied {
            return Err(format!(
                "the two realm tables differ\ncsharp:\n{}\nferroan:\n{}",
                crate::form_compare::clip(&rows),
                crate::form_compare::clip(&copied)
            ));
        }
        let count = rows.lines().count();
        Ok(format!(
            "grid: match ({} http records); both realm tables hold the same {count} rows",
            records
        ))
    })();
    if let Err(error) = crate::form_compare::drop_database(Engine::Mysql, &database) {
        eprintln!("live: grid cleanup {database}: {error}");
    }
    outcome
}

/// The seed phase and the compare phase, sharing one database.
#[cfg(target_os = "linux")]
fn seed_and_compare(database: &str, run: &Path) -> Result<usize, String> {
    // The seed phase: the pin writes the store through its own connector.
    let seed_port = live::allocate_port()?;
    let seed_log = run.join("seed.log");
    let mut seed = start_side(
        "seed",
        seed_port,
        database,
        CSHARP_REALM,
        true,
        &seed_log,
        run,
    )?;
    let seed_result = (|| {
        wait_side(&mut seed, "seed", seed_port, &seed_log)?;
        let mut failures = Vec::new();
        for (label, body) in seed_forms() {
            let reply = crate::form_compare::post_form(seed_port, PATH, &body)?;
            if reply.status != 200 || !reply.body.contains("Success") {
                failures.push(format!(
                    "{label}: {}",
                    crate::form_compare::clip(&reply.body)
                ));
            }
        }
        if !failures.is_empty() {
            return Err(format!(
                "the seed registrations did not all succeed:\n{}\n{}",
                failures.join("\n"),
                crate::form_compare::tail(&seed_log)
            ));
        }
        Ok(())
    })();
    crate::form_compare::stop_running(&mut seed);
    seed_result?;
    // The copy: one store, one copied realm for the Rust side.
    crate::form_compare::docker_mysql_db(
        database,
        &format!(
            "CREATE TABLE {RUST_REALM} LIKE {CSHARP_REALM};\nINSERT INTO {RUST_REALM} SELECT * FROM {CSHARP_REALM};"
        ),
    )?;
    // The compare phase: both sides answer the same forms.
    let csharp_port = live::allocate_port()?;
    let rust_port = live::allocate_port()?;
    let csharp_log = run.join("csharp.log");
    let rust_log = run.join("rust.log");
    let mut csharp = start_side(
        "csharp",
        csharp_port,
        database,
        CSHARP_REALM,
        true,
        &csharp_log,
        run,
    )?;
    // A failed Rust start still stops the C# server above, the way the seed
    // phase stops its side before propagating: an error return must not
    // leave a GridServer holding the database and the port.
    let mut rust = match start_side(
        "ferroan", rust_port, database, RUST_REALM, false, &rust_log, run,
    ) {
        Ok(side) => side,
        Err(error) => {
            crate::form_compare::stop_running(&mut csharp);
            return Err(error);
        }
    };
    let records = (|| {
        wait_side(&mut csharp, "csharp", csharp_port, &csharp_log)?;
        wait_side(&mut rust, "ferroan", rust_port, &rust_log)?;
        let left = sequence(csharp_port, compare_forms())?;
        let right = sequence(rust_port, compare_forms())?;
        if left.len() != right.len() {
            return Err(format!(
                "HTTP count differs: csharp {}, ferroan {}",
                left.len(),
                right.len()
            ));
        }
        for (index, (a, b)) in left.iter().zip(right.iter()).enumerate() {
            if a != b {
                return Err(format!(
                    "HTTP differs at form {}\ncsharp:\n{}\nferroan:\n{}",
                    index + 1,
                    crate::form_compare::clip(a),
                    crate::form_compare::clip(b)
                ));
            }
        }
        Ok(left.len())
    })();
    crate::form_compare::stop_running(&mut csharp);
    crate::form_compare::stop_running(&mut rust);
    records
}

/// One side's server: the pinned GridServer for `csharp`, `ferroan-robust`
/// otherwise, each on its own realm of the one database.
#[cfg(target_os = "linux")]
fn start_side(
    name: &str,
    port: u16,
    database: &str,
    realm: &str,
    csharp: bool,
    log: &Path,
    run: &Path,
) -> Result<Running, String> {
    let empty = run.join(format!("{name}-empty"));
    fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let ini_path = run.join(format!("{name}.ini"));
    let connection = if csharp {
        crate::form_compare::csharp_connection(Engine::Mysql, database)
    } else {
        crate::form_compare::ferroan_connection(Engine::Mysql, database)
    };
    live::write_secret(&ini_path, &side_ini(port, &connection, realm, csharp))?;
    let ini_arg = ini_path.to_str().ok_or("service ini path is not utf-8")?;
    let empty_arg = empty.to_str().ok_or("service config path is not utf-8")?;
    if csharp {
        let binary = live::grid_server_binary();
        if !binary.is_file() {
            return Err("run cargo xtask live build first".to_string());
        }
        crate::form_compare::spawn_running(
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
            log,
            true,
        )
    } else {
        let binary = live::build_binary("ferroan-robust")?;
        crate::form_compare::spawn_running(
            &binary,
            &["--inimaster", ini_arg, "--inidirectory", empty_arg],
            &repo_root(),
            log,
            false,
        )
    }
}

/// Wait for the side to listen, and for the C# loader's line beside it.
#[cfg(target_os = "linux")]
fn wait_side(server: &mut Running, name: &str, port: u16, log: &Path) -> Result<(), String> {
    crate::form_compare::wait_listen(server, name, port, log)?;
    if name != "ferroan" {
        crate::form_compare::wait_for_log(server, log, LOADED)?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn fold_none(body: &str) -> String {
    body.to_string()
}

/// Post one form list and canonicalise every reply.
#[cfg(target_os = "linux")]
fn sequence(port: u16, forms: Vec<(String, bool)>) -> Result<Vec<String>, String> {
    let mut records = Vec::new();
    for (body, shard) in &forms {
        let headers: &[(&str, &str)] = if *shard {
            &[("X-SecondLife-Shard", "fixture")]
        } else {
            &[]
        };
        let reply = crate::form_compare::post_request(port, PATH, "POST", Some(body), headers)?;
        records.push(crate::form_compare::canonical(&reply, fold_none));
    }
    Ok(records)
}

/// Both realm tables, every column but `last_seen`, which the two sides stamp
/// a moment apart. The order is the table's own, with no `ORDER BY` the way
/// the pin's list reads run.
#[cfg(any(target_os = "linux", test))]
fn dump_sql(realm: &str) -> String {
    format!(
        "SELECT uuid, regionHandle, regionName, regionRecvKey, regionSendKey, \
         regionSecret, regionDataURI, serverIP, serverPort, serverURI, locX, locY, \
         locZ, eastOverrideHandle, westOverrideHandle, southOverrideHandle, \
         northOverrideHandle, regionAssetURI, regionAssetRecvKey, regionAssetSendKey, \
         regionUserURI, regionUserRecvKey, regionUserSendKey, regionMapTexture, \
         serverHttpPort, serverRemotingPort, owner_uuid, originUUID, access, ScopeID, \
         sizeX, sizeY, flags, IF(last_seen = 0, 'zero', 'clock'), PrincipalID, Token, \
         parcelMapTexture, viewerLocalAddress FROM `{realm}` ORDER BY uuid;"
    )
}

#[cfg(target_os = "linux")]
fn dump(database: &str, realm: &str) -> Result<String, String> {
    crate::form_compare::docker_mysql_query(database, &dump_sql(realm))
}

/// The one ini both sides share, with the side's connection and realm. The
/// key set is the one `fixtures/grid/service.json` recorded the pin under, so
/// the extra-features pairs both sides answer come from the same reads.
///
/// The two `[ServiceList]` sections differ on purpose. The C# side lists the
/// `GridServiceConnector` handler; the Rust side lists one entry no connector
/// matches. Without any list, `connector::selected`
/// (`crates/ferroan-services/src/connector.rs` 60–64) falls back to section
/// presence, and the `[LoginService]` section the extra-features reads need
/// would then select the login connector, which refuses the start for an ini
/// naming no account or authentication service
/// (`crates/ferroan-services/src/login/startup.rs` 314–319). A list keeps
/// every connector selection false while the grid service, chosen by section
/// presence (`crates/ferroan-robust/src/main.rs` 160), still runs.
#[cfg(any(target_os = "linux", test))]
fn side_ini(port: u16, connection: &str, realm: &str, csharp: bool) -> String {
    let service_list = if csharp {
        format!(
            "[ServiceList]\n    {CONNECTOR} = \"{port}/OpenSim.Server.Handlers.dll:{CONNECTOR}\"\n\n"
        )
    } else {
        "[ServiceList]\n    NothingToServe = \"OpenSim.Server.Handlers.dll:Nothing\"\n\n"
            .to_string()
    };
    format!(
        "[Const]\n    BaseHostname = \"127.0.0.1\"\n    PublicPort = \"{port}\"\n    \
         PrivatePort = \"{port}\"\n    GridName = \"Const Grid Name\"\n\n\
         [Startup]\n    RegistryLocation = \".\"\n    ConsoleHistoryFileEnabled = false\n    \
         EnableRobustSelfsignedCertSupport = false\n    \
         GatekeeperURI = \"http://startup-gate.example.com:8001/\"\n\n\
         [Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         {service_list}\
         [{SECTION}]\n    LocalServiceModule = \"{MODULE}\"\n    \
         StorageProvider = \"{PROVIDER}\"\n    ConnectionString = \"{connection}\"\n    \
         Realm = \"{realm}\"\n    DefaultRegionFlags = \"DefaultRegion\"\n    \
         Region_Ferroan = \"FallbackRegion\"\n    Region_Link_Zone = \"Hyperlink\"\n    \
         ExportSupported = \"\"\n\n\
         [LoginService]\n    \
         SearchURL = \"http://search.example.com/viewer/search\"\n    \
         MapTileURL = \"http://map.example.com/tiles\"\n    \
         DestinationGuide = \"http://guide.example.com/\"\n    \
         SRV_HomeURI = \"http://login-home.example.com/\"\n\n\
         [Hypergrid]\n    GatekeeperURI = \"http://hypergate.example.com:8002/\"\n    \
         GatekeeperURIAlias = \"gate-one.example.com,gate-two.example.com:8080,bad host\"\n    \
         HomeURI = \"http://hg-home.example.com/\"\n    GridName = \"Hypergrid Grid Name\"\n\n\
         [GridInfo]\n    gridnick = \"Info Grid Nick\"\n    \
         GridStatus = \"http://info.example.com/status\"\n\n\
         [GridInfoService]\n    login = \"http://127.0.0.1:9014/\"\n    \
         gridname = \"Ferroan <Test> & \\\"Grid\\\"\"\n    gridnick = \"Ferroan's Nick\"\n    \
         GridStatus = \"http://service.example.com/status\"\n    \
         GridStatusRSS = \"http://service.example.com/rss\"\n\n\
         [GatekeeperService]\n    GatekeeperURIAlias = \"kg-alias.example.com\"\n"
    )
}

/// The registration tail every seed and compare registration carries: the
/// cells `fixtures/grid/service.json` records the pin's own registrations
/// with, down to the `192.0.2.10` test address.
#[cfg(any(target_os = "linux", test))]
const REG_TAIL: &str = "&serverIP=192.0.2.10&serverHttpPort=9000&serverURI=http%3A%2F%2F192.0.2.10%3A9000%2F&serverPort=8002&regionMapTexture=00000000-0000-0000-0000-000000000000&parcelMapTexture=00000000-0000-0000-0000-000000000000&access=13&regionSecret=register-secret&owner_uuid=00000000-0000-4000-8000-0000000000ff&Token=register-token";

/// One registration form over the shared tail.
#[cfg(any(target_os = "linux", test))]
fn reg(scope: &str, uuid: &str, x: i32, y: i32, name: &str) -> String {
    format!(
        "SCOPEID={scope}&VERSIONMIN=1&VERSIONMAX=1&METHOD=register&uuid={uuid}&locX={x}&locY={y}&sizeX=256&sizeY=256&regionName={name}{REG_TAIL}"
    )
}

/// The zero scope every registration but the scoped one carries.
#[cfg(any(target_os = "linux", test))]
const ZERO: &str = "00000000-0000-0000-0000-000000000000";
/// The scope the seeded `Scoped` row is stored under.
#[cfg(any(target_os = "linux", test))]
const SCOPED: &str = "dddddddd-dddd-4000-8000-0000000000f1";

/// The seed topology, posted through the pinned connector so the store holds
/// rows the pin wrote. Every form must answer `Success`.
///
/// The rows give the compare forms their discriminating cases: `Ferroan`
/// carries `FallbackRegion` from the ini key on top of `DefaultRegionFlags`,
/// `Link Zone` sits one region east of `Probe` and carries `Hyperlink`, so a
/// neighbours query that forgets the hyperlink filter answers a row where the
/// pin answers the null document, and every registration also carries
/// `RegionOnline`, so the queried region is always inside its own neighbour
/// box and the self exclusion is what keeps the list at the sibling.
#[cfg(any(target_os = "linux", test))]
fn seed_forms() -> Vec<(&'static str, String)> {
    vec![
        (
            "Ferroan",
            reg(
                ZERO,
                "dddddddd-dddd-4000-8000-000000000001",
                8192,
                8192,
                "Ferroan",
            ),
        ),
        (
            "Ferroan East",
            reg(
                ZERO,
                "dddddddd-dddd-4000-8000-000000000002",
                8448,
                8192,
                "Ferroan%20East",
            ),
        ),
        (
            "Ferroan North",
            reg(
                ZERO,
                "dddddddd-dddd-4000-8000-000000000003",
                8192,
                8448,
                "Ferroan%20North",
            ),
        ),
        (
            "Plain Zone",
            reg(
                ZERO,
                "dddddddd-dddd-4000-8000-000000000008",
                12288,
                12288,
                "Plain%20Zone",
            ),
        ),
        (
            "Probe",
            reg(
                ZERO,
                "dddddddd-dddd-4000-8000-000000000013",
                16384,
                16384,
                "Probe",
            ),
        ),
        (
            "Link Zone",
            reg(
                ZERO,
                "dddddddd-dddd-4000-8000-000000000014",
                16640,
                16384,
                "Link%20Zone",
            ),
        ),
        // The estate-box row. Its Y stays above the pin's HG-link
        // reservation: `RegisterRegion` refuses `RegionLocY <= 4096`
        // (`GridService.cs` 241–243, "coord Y must be higher than 16"), and
        // the first draft of this seed at 1024,1024 drew exactly that
        // refusal from the seed phase.
        (
            "ListDefault",
            reg(
                ZERO,
                "dddddddd-dddd-4000-8000-000000000020",
                1024,
                4352,
                "ListDefault",
            ),
        ),
        (
            "Scoped",
            reg(
                SCOPED,
                "dddddddd-dddd-4000-8000-000000000041",
                45056,
                8704,
                "Scoped",
            ),
        ),
    ]
}

/// The compare form list, posted to both sides in this order. `(body, shard)`;
/// `shard` sends the `X-SecondLife-Shard` header the pin's authenticator
/// refuses with 403 `text/plain` (`ServiceAuth.cs`, recorded by the fixture's
/// "shard refused" step).
#[cfg(any(target_os = "linux", test))]
fn compare_forms() -> Vec<(String, bool)> {
    let mut forms: Vec<(String, bool)> = Vec::new();
    let mut push = |body: String, shard: bool| forms.push((body, shard));
    // The dispatcher's refusals.
    push(
        "METHOD=nope&REGIONID=dddddddd-dddd-4000-8000-000000000001".into(),
        false,
    );
    push(
        "REGIONID=dddddddd-dddd-4000-8000-000000000001".into(),
        false,
    );
    push("METHOD[]=register".into(), false);
    push(String::new(), false);
    // Reads of the seeded rows.
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000001".into(),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID={dddddddd-dddd-4000-8000-000000000001}".into(),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=DDDDDDDD-DDDD-4000-8000-000000000002".into(),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-0000000000f9".into(),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000020".into(),
        false,
    );
    push(
        "METHOD=get_region_by_position&X=12300&Y=12300".into(),
        false,
    );
    push(
        "METHOD=get_region_by_position&X=12288&Y=12288".into(),
        false,
    );
    push(
        "METHOD=get_region_by_position&X=12032&Y=12032".into(),
        false,
    );
    push("METHOD=get_region_by_position&X=abc&Y=99999".into(), false);
    // The neighbours the row names: the box holds the queried region itself
    // and, for Probe, the hyperlink row east of it.
    push(
        "METHOD=get_neighbours&REGIONID=dddddddd-dddd-4000-8000-000000000001".into(),
        false,
    );
    push(
        "METHOD=get_neighbours&REGIONID=dddddddd-dddd-4000-8000-000000000013".into(),
        false,
    );
    push(
        "METHOD=get_neighbours&REGIONID=dddddddd-dddd-4000-8000-000000000002".into(),
        false,
    );
    push(
        "METHOD=get_neighbours&REGIONID=dddddddd-dddd-4000-8000-0000000000f8".into(),
        false,
    );
    // The scoped takes.
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000041".into(),
        false,
    );
    push(
        format!(
            "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000041&SCOPEID={SCOPED}"
        ),
        false,
    );
    push("METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000041&SCOPEID=dddddddd-dddd-4000-8000-0000000000f2".to_string(), false);
    // The name lookups the row names.
    push("METHOD=get_region_by_name&NAME=Ferroan".into(), false);
    push("METHOD=get_region_by_name&NAME=ferroan".into(), false);
    push(
        "METHOD=get_region_by_name&NAME=http%3A%2F%2F0.0.0.0%2FFerroan".into(),
        false,
    );
    push("METHOD=get_region_by_name&NAME=.Ferroan".into(), false);
    push(
        "METHOD=get_region_by_name&NAME=No%20Such%20Region".into(),
        false,
    );
    push("METHOD=get_region_by_name".into(), false);
    push(
        "METHOD=get_localregion_by_name&NAME=Ferroan%20East".into(),
        false,
    );
    push("METHOD=get_regions_by_name&NAME=Ferroan".into(), false);
    push("METHOD=get_regions_by_name&NAME=o&MAX=3".into(), false);
    push(
        "METHOD=get_regions_by_name&NAME[]=Ferroan&NAME[]=Probe".into(),
        false,
    );
    // The map-block range the row names: the ListDefault estate box, its
    // snapped form, a negative corner, junk, inverted and missing fields.
    push("METHOD=get_region_range&SCOPEID=00000000-0000-0000-0000-000000000000&XMIN=0&XMAX=4096&YMIN=4096&YMAX=6144".into(), false);
    push("METHOD=get_region_range&SCOPEID=00000000-0000-0000-0000-000000000000&XMIN=100&XMAX=4100&YMIN=4150&YMAX=6200".into(), false);
    push("METHOD=get_region_range&SCOPEID=00000000-0000-0000-0000-000000000000&XMIN=-300&XMAX=4096&YMIN=-1&YMAX=6144".into(), false);
    push("METHOD=get_region_range&SCOPEID=00000000-0000-0000-0000-000000000000&XMIN=abc&XMAX=99999999999&YMIN=&YMAX=2048".into(), false);
    push("METHOD=get_region_range&SCOPEID=00000000-0000-0000-0000-000000000000&XMIN=4096&XMAX=0&YMIN=6144&YMAX=4096".into(), false);
    push(
        "METHOD=get_region_range&SCOPEID=00000000-0000-0000-0000-000000000000".into(),
        false,
    );
    // The flag lists and the flags scalar.
    push(
        "METHOD=get_default_regions&SCOPEID=00000000-0000-0000-0000-000000000000".into(),
        false,
    );
    push(
        "METHOD=get_default_regions&SCOPEID=dddddddd-dddd-4000-8000-0000000000f2".into(),
        false,
    );
    push(
        "METHOD=get_fallback_regions&SCOPEID=00000000-0000-0000-0000-000000000000&X=1024&Y=1024"
            .into(),
        false,
    );
    push(
        "METHOD=get_hyperlinks&SCOPEID=00000000-0000-0000-0000-000000000000".into(),
        false,
    );
    push("METHOD=get_online_regions&SCOPEID=00000000-0000-0000-0000-000000000000&X=1024&Y=1024&MC=100".into(), false);
    push(
        "METHOD=get_online_regions&SCOPEID=00000000-0000-0000-0000-000000000000&X=1024&Y=1024&MC=3"
            .into(),
        false,
    );
    push(
        "METHOD=get_online_regions&SCOPEID=00000000-0000-0000-0000-000000000000&X=1024&Y=1024"
            .into(),
        false,
    );
    push("METHOD=get_region_flags&SCOPEID=00000000-0000-0000-0000-000000000000&REGIONID=dddddddd-dddd-4000-8000-000000000020".into(), false);
    push("METHOD=get_region_flags&SCOPEID=00000000-0000-0000-0000-000000000000&REGIONID=dddddddd-dddd-4000-8000-0000000000f5".into(), false);
    push(
        "METHOD=get_region_flags&SCOPEID=00000000-0000-0000-0000-000000000000".into(),
        false,
    );
    // The extra features both inis build from the same keys.
    push("METHOD=get_grid_extra_features".into(), false);
    push("METHOD=get_grid_extra_features&SCOPEID=00000000-0000-0000-0000-000000000000&X=1&REGIONID=dddddddd-dddd-4000-8000-000000000020".into(), false);
    // The refused shard header.
    push(
        reg(
            ZERO,
            "dddddddd-dddd-4000-8000-000000000002",
            8448,
            8192,
            "Ferroan%20East",
        ),
        true,
    );
    // The registration refusals.
    push(
        reg(
            ZERO,
            "dddddddd-dddd-4000-8000-000000000052",
            45056,
            8192,
            "Ferroan",
        ),
        false,
    ); // duplicate name
    push(
        reg(
            ZERO,
            "dddddddd-dddd-4000-8000-000000000053",
            8192,
            8192,
            "Overlap",
        ),
        false,
    );
    push(
        reg(
            "00000000-0000-0000-0000-000000000000",
            "00000000-0000-0000-0000-000000000000",
            24576,
            8192,
            "Zero",
        ),
        false,
    );
    push(
        format!(
            "SCOPEID={ZERO}&METHOD=register&uuid=dddddddd-dddd-4000-8000-000000000054&locX=24576&locY=8448&sizeX=256&sizeY=256&regionName=No%20Versions{REG_TAIL}"
        ),
        false,
    );
    push(
        format!(
            "SCOPEID={ZERO}&VERSIONMIN=0&VERSIONMAX=0&METHOD=register&uuid=dddddddd-dddd-4000-8000-000000000055&locX=24576&locY=8704&sizeX=256&sizeY=256&regionName=Zero%20Versions{REG_TAIL}"
        ),
        false,
    );
    push(
        format!(
            "SCOPEID={ZERO}&VERSIONMIN=1&VERSIONMAX=1&METHOD=register&locX=24576&locY=8960&sizeX=256&sizeY=256&regionName=No%20Id{REG_TAIL}"
        ),
        false,
    );
    push(
        format!(
            "SCOPEID={ZERO}&VERSIONMIN=1&VERSIONMAX=1&METHOD=register&uuid=dddddddd-dddd-4000-8000-00000000008d&locX=1,024&locY=8192&sizeX=256&sizeY=256&regionName=Comma{REG_TAIL}"
        ),
        false,
    );
    push(
        format!(
            "SCOPEID={ZERO}&VERSIONMIN=1&VERSIONMAX=1&METHOD=register&uuid=dddddddd-dddd-4000-8000-00000000008e&locX=9999999999&locY=8192&sizeX=256&sizeY=256&regionName=Overflow{REG_TAIL}"
        ),
        false,
    );
    // The HG-link reservation: `RegisterRegion` refuses `RegionLocY <=
    // 4096` before any overlap read (`GridService.cs` 241–243), the check
    // neither service fixture's registrations cross and Rust answers with
    // the same message (`crates/ferroan-services/src/grid/service.rs`
    // 326–332).
    push(
        format!(
            "SCOPEID={ZERO}&VERSIONMIN=1&VERSIONMAX=1&METHOD=register&uuid=dddddddd-dddd-4000-8000-000000000056&locX=24576&locY=2048&sizeX=256&sizeY=256&regionName=Reserved%20Y{REG_TAIL}"
        ),
        false,
    );
    // The TB303 else-branch: sizeX without sizeY.
    push(
        format!(
            "SCOPEID={ZERO}&VERSIONMIN=1&VERSIONMAX=1&METHOD=register&uuid=dddddddd-dddd-4000-8000-000000000031&locX=40960&locY=8192&sizeX=512&regionName=No%20Size%20Y&serverIP=192.0.2.10&serverHttpPort=9000&serverURI=http%3A%2F%2F192.0.2.10%3A9000%2F&serverPort=8002&regionMapTexture=00000000-0000-0000-0000-000000000000&parcelMapTexture=00000000-0000-0000-0000-000000000000&access=13&regionSecret=register-secret&owner_uuid=00000000-0000-4000-8000-0000000000ff&Token=register-token"
        ),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000031".into(),
        false,
    );
    // The mutations: a fresh region, its move, the deregister branches.
    push(
        reg(
            ZERO,
            "dddddddd-dddd-4000-8000-000000000051",
            28672,
            8192,
            "Compare%20Move",
        ),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000051".into(),
        false,
    );
    push(
        reg(
            ZERO,
            "dddddddd-dddd-4000-8000-000000000051",
            28928,
            8192,
            "Compare%20Move",
        ),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000051".into(),
        false,
    );
    push("METHOD=get_region_by_position&X=28950&Y=8300".into(), false);
    push(
        "METHOD=deregister&REGIONID=dddddddd-dddd-4000-8000-000000000051".into(),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000051".into(),
        false,
    );
    push(
        "METHOD=deregister&REGIONID=dddddddd-dddd-4000-8000-0000000000f4".into(),
        false,
    );
    push("METHOD=deregister".into(), false);
    push(
        "METHOD=deregister&REGIONID=dddddddd-dddd-4000-8000-000000000003".into(),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000003".into(),
        false,
    );
    // The untouched rows still answer at the end.
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000001".into(),
        false,
    );
    push(
        "METHOD=get_region_by_uuid&REGIONID=dddddddd-dddd-4000-8000-000000000014".into(),
        false,
    );
    forms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_database_name_is_process_scoped_and_valid() {
        let name = database_name();
        assert!(crate::form_compare::valid_db_name(&name), "{name}");
        assert!(name.starts_with("q29fg_"));
        assert!(name.ends_with(&std::process::id().to_string()));
    }

    #[test]
    fn the_side_ini_gives_each_side_its_realm_and_only_the_csharp_side_the_connector() {
        let csharp = side_ini(9001, "connection-a", "regions", true);
        let rust = side_ini(9002, "connection-b", "q29fg_r", false);
        assert!(csharp.contains("[ServiceList]\n    GridServiceConnector = \"9001/OpenSim.Server.Handlers.dll:GridServiceConnector\""));
        // The Rust side's list carries no connector this build serves: the
        // dummy entry only keeps the section-presence fallback — which would
        // select the login connector and its refusal — off.
        assert!(rust.contains(
            "[ServiceList]\n    NothingToServe = \"OpenSim.Server.Handlers.dll:Nothing\""
        ));
        assert!(!rust.contains("GridServiceConnector ="));
        assert!(csharp.contains("Realm = \"regions\""));
        assert!(rust.contains("Realm = \"q29fg_r\""));
        assert!(csharp.contains("ConnectionString = \"connection-a\""));
        assert!(rust.contains("ConnectionString = \"connection-b\""));
        // The shared key set both sides read: the storage, the flag keys and
        // the extra-features sections.
        for ini in [&csharp, &rust] {
            assert!(
                ini.contains(
                    "LocalServiceModule = \"OpenSim.Services.GridService.dll:GridService\""
                )
            );
            assert!(ini.contains("StorageProvider = \"OpenSim.Data.MySQL.dll\""));
            assert!(ini.contains("DefaultRegionFlags = \"DefaultRegion\""));
            assert!(ini.contains("Region_Ferroan = \"FallbackRegion\""));
            assert!(ini.contains("Region_Link_Zone = \"Hyperlink\""));
            assert!(ini.contains("ExportSupported = \"\""));
            assert!(ini.contains("SearchURL = \"http://search.example.com/viewer/search\""));
            assert!(ini.contains("MapTileURL = \"http://map.example.com/tiles\""));
            assert!(ini.contains("DestinationGuide = \"http://guide.example.com/\""));
            assert!(ini.contains("SRV_HomeURI = \"http://login-home.example.com/\""));
            assert!(ini.contains("GatekeeperURI = \"http://startup-gate.example.com:8001/\""));
            assert!(ini.contains("GatekeeperURI = \"http://hypergate.example.com:8002/\""));
            assert!(ini.contains("GridName = \"Hypergrid Grid Name\""));
            assert!(ini.contains("GridName = \"Const Grid Name\""));
            assert!(ini.contains("gridname = \"Ferroan <Test> & \\\"Grid\\\"\""));
            assert!(ini.contains("gridnick = \"Ferroan's Nick\""));
            assert!(ini.contains("GridStatus = \"http://service.example.com/status\""));
            assert!(ini.contains("GridStatusRSS = \"http://service.example.com/rss\""));
            assert!(ini.contains("GatekeeperURIAlias = \"kg-alias.example.com\""));
            assert!(ini.contains("port = "));
            assert!(ini.contains("bind_ip_address = \"127.0.0.1\""));
        }
        // The ini parses as the loaders read it: every assignment line sits
        // under a section, and no value carries a stray quote pair count that
        // would change the parse.
        for ini in [&csharp, &rust] {
            let mut section = false;
            for line in ini.lines() {
                if line.starts_with('[') {
                    assert!(line.ends_with(']'), "{line}");
                    section = true;
                    continue;
                }
                assert!(section, "a value before any section: {line}");
                if let Some(value) = line.split_once('=') {
                    assert_eq!(
                        value.1.matches('"').count() % 2,
                        0,
                        "odd quote count in {line}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_seed_forms_are_eight_success_registrations_over_one_store() {
        let forms = seed_forms();
        assert_eq!(forms.len(), 8);
        let mut names = Vec::new();
        for (label, body) in &forms {
            assert!(!body.is_empty(), "{label}");
            assert!(body.contains("METHOD=register"), "{label}");
            assert!(body.starts_with("SCOPEID="), "{label}");
            assert!(body.contains("VERSIONMIN=1&VERSIONMAX=1"), "{label}");
            assert!(!body.contains(char::is_whitespace), "{label}");
            names.push(*label);
        }
        assert_eq!(
            names,
            [
                "Ferroan",
                "Ferroan East",
                "Ferroan North",
                "Plain Zone",
                "Probe",
                "Link Zone",
                "ListDefault",
                "Scoped"
            ]
        );
        // The Scoped row is the one non-zero scope, and its neighbours are
        // far from every zero-scope row, so the lists keep them apart.
        let scoped = &forms[7].1;
        assert!(scoped.contains(&format!("SCOPEID={SCOPED}")));
        for body in forms.iter().take(7).map(|(_, body)| body) {
            assert!(body.contains(&format!("SCOPEID={ZERO}")));
        }
        // Probe and Link Zone share the neighbour box: Link Zone sits exactly
        // one region east of Probe, the offset Ferroan East holds for Ferroan.
        let probe = &forms[4].1;
        let link = &forms[5].1;
        assert!(probe.contains("locX=16384&locY=16384"));
        assert!(link.contains("locX=16640&locY=16384"));
    }

    #[test]
    fn the_compare_forms_carry_the_named_behaviours_and_their_distinguishing_cases() {
        let forms = compare_forms();
        // Every form is well formed for the wire: no raw whitespace or
        // control character outside the empty body, and every form except the
        // deliberate "no method", "no region id" and empty-body cases names a
        // METHOD or is a registration refusal shape.
        let mut no_method = 0;
        for (body, shard) in &forms {
            assert!(
                !body.chars().any(char::is_whitespace),
                "whitespace in {body}"
            );
            assert!(!body.chars().any(char::is_control), "control in {body}");
            assert!(!body.contains(&['"', '\''][..]), "quote in {body}");
            if body.is_empty() {
                no_method += 1;
                continue;
            }
            assert!(!body.starts_with('&'), "{body}");
            let _ = shard;
        }
        assert_eq!(no_method, 1, "exactly one empty body");
        let count = |needle: &str| {
            forms
                .iter()
                .filter(|(body, _)| body.contains(needle))
                .count()
        };
        // The three behaviours the row names, each more than once.
        assert_eq!(count("METHOD=get_neighbours"), 4);
        assert_eq!(count("METHOD=get_region_by_name"), 6);
        assert_eq!(count("METHOD=get_regions_by_name"), 3);
        assert_eq!(count("METHOD=get_localregion_by_name"), 1);
        assert_eq!(count("METHOD=get_region_range"), 6);
        // The shard form is the only header-carrying one.
        assert_eq!(forms.iter().filter(|(_, shard)| *shard).count(), 1);
        // The refusals and the mutations are all present: thirteen
        // registrations (the shard form, the nine refusals — the HG-link
        // reservation among them — the TB303 row and the two that move
        // Compare Move) and the four deregister branches.
        assert_eq!(count("METHOD=deregister"), 4);
        assert_eq!(count("METHOD=register"), 13);
        // The duplicate-name refusal re-registers the name the seeded row
        // holds; the shard form re-registers Ferroan East under its header.
        assert_eq!(count("regionName=Ferroan&serverIP"), 1);
        assert_eq!(count("regionName=Ferroan%20East"), 1);
        // The neighbour forms name the seeded ids: Ferroan, Probe, East and
        // a nobody.
        for id in [
            "dddddddd-dddd-4000-8000-000000000001",
            "dddddddd-dddd-4000-8000-000000000013",
            "dddddddd-dddd-4000-8000-000000000002",
            "dddddddd-dddd-4000-8000-0000000000f8",
        ] {
            let needle = format!("METHOD=get_neighbours&REGIONID={id}");
            assert_eq!(count(&needle), 1, "{needle}");
        }
    }

    #[test]
    fn the_dump_folds_the_one_volatile_column_and_orders_by_uuid() {
        let sql = dump_sql("regions");
        assert!(sql.contains("FROM `regions` ORDER BY uuid;"));
        assert!(sql.contains("IF(last_seen = 0, 'zero', 'clock')"));
        // Every column of the version 11 table but `last_seen` itself.
        for column in [
            "uuid",
            "regionHandle",
            "regionName",
            "viewerLocalAddress",
            "parcelMapTexture",
            "PrincipalID",
            "Token",
            "ScopeID",
            "flags",
            "sizeX",
            "sizeY",
            "access",
            "originUUID",
            "owner_uuid",
            "serverRemotingPort",
            "serverHttpPort",
            "regionMapTexture",
            "regionUserSendKey",
            "regionUserRecvKey",
            "regionUserURI",
            "regionAssetSendKey",
            "regionAssetRecvKey",
            "regionAssetURI",
            "northOverrideHandle",
            "southOverrideHandle",
            "westOverrideHandle",
            "eastOverrideHandle",
            "locZ",
            "locY",
            "locX",
            "serverURI",
            "serverPort",
            "serverIP",
            "regionDataURI",
            "regionSecret",
            "regionSendKey",
            "regionRecvKey",
        ] {
            assert!(sql.contains(column), "missing {column}");
        }
        assert!(
            !sql.replace("IF(last_seen = 0, 'zero', 'clock')", "")
                .contains("last_seen")
        );
        let copied = dump_sql("q29fg_r");
        assert!(copied.contains("FROM `q29fg_r` ORDER BY uuid;"));
    }
}
