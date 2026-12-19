// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! HTTP A/B for the user profiles service (Q34f): the pinned
//! `UserProfilesConnector` on the GridServer and `ferroan-robust`'s
//! `[UserProfilesService]` answer the 61 recorded calls of
//! `fixtures/profiles/service.json` on copies of one seeded store, and the
//! rows the calls leave are compared cell for cell.
//!
//! The forms come from the recording itself, so both sides receive
//! byte-identical bodies and every step runs the case the capture ran against
//! the pin: the envelope refusals before any method runs, the picks
//! create-read-delete cycle, the classifieds writes whose replies stamp the
//! wall clock, the notes, the profile and interests writes, the preference
//! and app-data steps, the depth case and the two typed content types the pin
//! answers with a 404. The six stamped steps are the only values that move
//! between runs — each side stamps its own `DateTime.Now` (the pin at
//! `SQLiteUserProfilesData.cs` 165 and the Rust store at the twin line) — so
//! their two `CreationDate`/`ExpirationDate` numbers are masked and each
//! side's own expiration arithmetic compared, the normalization
//! [`crate::asset_oracle`]'s `compare_captures` applies to the
//! service-verify recording, applied here to the live pair. A wrong duration
//! rule still fails: the arithmetic is the rule's observable. The content
//! types are compared as [`content_type_header`] renders them: the recording
//! captured the pin's header through `HttpClient`'s re-rendering, and the
//! pin's raw default differs from that spelling by one space.
//!
//! The seed is what keeps the comparison from being vacuous: one master store
//! carries an AgentB pick and classified and a B-to-A note written through
//! the Rust store — the way the groups compare seeds its masters, and whose
//! rows the pinned plugin reads, the profiles cross task proving the row form
//! both ways — and both sides copy it before either process starts. The
//! capture's "other" reads (its steps 16 and 28 ask AgentB) then answer those
//! seeded rows on both sides, and the final dump covers them beside every row
//! the 61 calls wrote, so a side that dropped or altered a row the calls never
//! touched fails too.
//!
//! After the calls, each side's store is dumped through the oracle's `dump`
//! mode — `System.Data.SQLite`, the driver the pinned plugin opens, not sqlx —
//! and the two dumps are compared cell for cell with the storage class and the
//! CLR type beside every value, the classifieds clock columns masked and
//! their arithmetic compared per row. The C# side is the pinned GridServer
//! with `UserProfilesServiceConnector` in its `[ServiceList]`, whose handler
//! name the loader logs is the class (`GridServiceConnectorLoader.cs`
//! 93-123); the Rust side is `ferroan-robust` with the `[UserProfilesService]`
//! section that selects its connector. Both sides name the account plugin the
//! profiles service loads for the preference email lookups
//! (`UserProfilesService.cs` 49-60) over copies of the same account fixture,
//! which carries no rows, so the lookups answer the miss on both sides exactly
//! as they did in the recording — but the plugin's storage sits under
//! different sections on the two sides, because robust selects the account
//! connector on the `[UserAccountService]` section's presence while the pin
//! selects connectors from `[ServiceList]` alone: the C# side writes
//! `[UserAccountService]` (the section the pin's `UserAccountServiceBase`
//! reads, `UserAccountServiceBase.cs` 44-62), and the Rust side writes the
//! `[DatabaseService]` fallback both readers honour instead, so the compare
//! runs the profiles connector alone on both. The compare needs
//! `cargo xtask live build` (the pinned GridServer) and the oracle build (the
//! dump), and takes the grid state claim, like the others.

use std::process::ExitCode;

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::Path;

#[cfg(target_os = "linux")]
use crate::form_compare::{
    Running, clip, copy_database, post_body, spawn_running, stop_running, tail, wait_for_log,
    wait_listen,
};
#[cfg(target_os = "linux")]
use crate::live;
#[cfg(target_os = "linux")]
use crate::repo_root;

/// The two agents the recording writes, in the capture's own spelling.
#[cfg(target_os = "linux")]
const AGENT_A: &str = "11111111-1111-4111-8111-111111111111";
#[cfg(target_os = "linux")]
const AGENT_B: &str = "22222222-2222-4222-8222-222222222222";
/// The seed's own ids, a family the recording never names: the pick, the
/// classified, and the parcel and snapshot both rows name.
#[cfg(target_os = "linux")]
const SEED_PICK: &str = "99999999-0000-4000-8000-000000000001";
#[cfg(target_os = "linux")]
const SEED_CLASSIFIED: &str = "99999999-0000-4000-8000-000000000002";
#[cfg(target_os = "linux")]
const SEED_PARCEL: &str = "99999999-0000-4000-8000-000000000003";
#[cfg(target_os = "linux")]
const SEED_SNAPSHOT: &str = "99999999-0000-4000-8000-000000000004";
/// The seed rows' distinguishing values.
#[cfg(target_os = "linux")]
const SEED_PICK_NAME: &str = "Seeded pick";
#[cfg(target_os = "linux")]
const SEED_CLASSIFIED_NAME: &str = "Seeded classified";
#[cfg(target_os = "linux")]
const SEED_NOTE: &str = "Seeded note from B to A";

/// The six tables the oracle's dump reads, in its own order.
#[cfg(any(target_os = "linux", test))]
const DUMP_TABLES: &[&str] = &[
    "classifieds",
    "userdata",
    "usernotes",
    "userpicks",
    "userprofile",
    "usersettings",
];

pub(crate) fn compare_profiles() -> ExitCode {
    finish("profiles", compare_profiles_inner())
}

fn finish(name: &str, result: Result<String, String>) -> ExitCode {
    match result {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("live: {name}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn compare_profiles_inner() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let (http, rows) = compare_profiles_sides()?;
        Ok(format!(
            "profiles: match ({http} http records; {rows} rows compared cell for cell)"
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("cargo xtask live compare profiles runs on Linux".to_string())
    }
}

#[cfg(target_os = "linux")]
fn compare_profiles_sides() -> Result<(usize, usize), String> {
    if let Some(pid) = live::standalone_is_up()? {
        return Err(format!(
            "the harness is already up (pid {pid}); run cargo xtask live down first"
        ));
    }
    let _state = crate::grid_state::claim()?;
    let (oracle_dll, pin) =
        crate::asset_oracle::build_plugin_oracle(&crate::asset_oracle::PROFILES_CROSS)
            .map_err(|code| format!("the profiles oracle build failed: {code:?}"))?;
    let forms = profiles_forms(&pin)?;
    let (profiles_master, accounts_master) = seed_profiles_master()?;
    let csharp = run_profiles_side("csharp", &forms, &profiles_master, &accounts_master)?;
    let ferroan = run_profiles_side("ferroan", &forms, &profiles_master, &accounts_master)?;
    compare_replies(&forms, &csharp, &ferroan)?;
    let csharp_dump = dump_profiles(&oracle_dll, &side_store("csharp"))?;
    let ferroan_dump = dump_profiles(&oracle_dll, &side_store("ferroan"))?;
    let rows = compare_dumps(&csharp_dump, &ferroan_dump)?;
    Ok((forms.len(), rows))
}

/// One recorded call: the body, the shard header and the content type the
/// oracle sent, all three from the fixture's step.
#[cfg(any(target_os = "linux", test))]
struct Form {
    label: String,
    body: String,
    shard: bool,
    request_type: String,
}

/// One side's answer to one form: the status, content type and body the
/// comparison reads. [`crate::form_compare::Reply`] carries the same three;
/// this one exists so the comparison and its tests are host-free.
#[cfg(any(target_os = "linux", test))]
struct Exchange {
    status: u16,
    content_type: String,
    body: String,
}

#[cfg(target_os = "linux")]
impl From<crate::form_compare::Reply> for Exchange {
    fn from(reply: crate::form_compare::Reply) -> Self {
        Self {
            status: reply.status,
            content_type: reply.content_type,
            body: reply.body,
        }
    }
}

/// The 61 recorded calls, in the capture's order, with the capture's own pin
/// and backend checked: a fixture recorded at another revision or over
/// another backend is not this compare's input.
#[cfg(target_os = "linux")]
fn profiles_forms(pin: &str) -> Result<Vec<Form>, String> {
    let path = repo_root().join("fixtures/profiles/service.json");
    if !path.is_file() {
        return Err(format!("missing {}", path.display()));
    }
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let fixture: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
    if fixture["pin"].as_str() != Some(pin) {
        return Err(format!(
            "the capture was recorded at {}, not at {pin}",
            fixture["pin"].as_str().unwrap_or("?")
        ));
    }
    if fixture["backend"].as_str() != Some("sqlite") {
        return Err(format!(
            "the capture records the backend {}, and the compare runs one SQLite store",
            fixture["backend"].as_str().unwrap_or("?")
        ));
    }
    let steps = fixture["steps"]
        .as_array()
        .ok_or("the capture carries no steps")?;
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let at = || format!("step {} of the capture", index + 1);
            Ok(Form {
                label: step["label"]
                    .as_str()
                    .ok_or_else(|| format!("{} carries no label", at()))?
                    .to_string(),
                body: step["body"]
                    .as_str()
                    .ok_or_else(|| format!("{} carries no body", at()))?
                    .to_string(),
                shard: step["shard"]
                    .as_bool()
                    .ok_or_else(|| format!("{} carries no shard flag", at()))?,
                request_type: step["requestType"]
                    .as_str()
                    .ok_or_else(|| format!("{} carries no request type", at()))?
                    .to_string(),
            })
        })
        .collect()
}

/// The two seeded master stores in the run directory: copies of the migrated
/// fixtures with the seed rows written through the Rust store and read back
/// before either side starts, so a master that took no seed fails here with
/// the row that is missing instead of answering an empty store on both sides
/// of the compare.
#[cfg(target_os = "linux")]
fn seed_profiles_master() -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let run = live::scratch_run();
    fs::create_dir_all(&run)
        .map_err(|error| format!("could not create {}: {error}", run.display()))?;
    let profiles_master = run.join("profiles-seed.db");
    copy_database(
        &require_fixture("fixtures/db/sqlite/UserProfiles.db")?,
        &profiles_master,
    )?;
    let accounts_master = run.join("accounts-seed.db");
    copy_database(
        &require_fixture("fixtures/db/sqlite/UserAccount.db")?,
        &accounts_master,
    )?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not build the seed runtime: {error}"))?
        .block_on(async move {
            let pool = ferroan_db::Pool::open(
                ferroan_db::Backend::Sqlite,
                &format!("Data Source={};Version=3;", profiles_master.display()),
                &["UserProfiles"],
            )
            .await
            .map_err(|error| format!("could not open the profiles master: {error}"))?;
            let store = ferroan_services::profiles::ProfilesStore::new(pool)
                .map_err(|error| format!("could not open the profiles store: {error}"))?;
            write_seed(&store).await?;
            verify_seed(&store).await?;
            store.close().await;
            Ok((profiles_master, accounts_master))
        })
}

#[cfg(target_os = "linux")]
fn require_fixture(relative: &str) -> Result<std::path::PathBuf, String> {
    let path = repo_root().join(relative);
    if !path.is_file() {
        return Err(format!("missing {}", path.display()));
    }
    Ok(path)
}

/// The seed rows: one per family the recording's own writes prove the SQLite
/// store inserts into — the pick (`INSERT OR REPLACE`, the capture's step 13
/// and its readback), the classified (step 29 and its readback) and the note
/// (step 36 and its readback). Every value is the seed's own and every id a
/// family the capture never names, so no call can overwrite a seed row and a
/// row the calls never touch still reads distinguishable in both dumps. The
/// classified's flags carry the 365-day expiry rule, the same rule the
/// capture's step 29 runs.
#[cfg(target_os = "linux")]
async fn write_seed(store: &ferroan_services::profiles::ProfilesStore) -> Result<(), String> {
    use ferroan_services::profiles::{UserClassifiedAdd, UserProfileNotes, UserProfilePick};
    let creator = seed_id(AGENT_B, "the seed rows' creator")?;
    let target = seed_id(AGENT_A, "the seed note's target")?;
    let pick = UserProfilePick {
        pick_id: seed_id(SEED_PICK, "the seed pick")?,
        creator_id: creator,
        top_pick: false,
        name: SEED_PICK_NAME.to_string(),
        original_name: "seeded-original".to_string(),
        desc: "seeded description".to_string(),
        parcel_id: seed_id(SEED_PARCEL, "the seed pick's parcel")?,
        snapshot_id: seed_id(SEED_SNAPSHOT, "the seed pick's snapshot")?,
        parcel_name: "seeded parcel".to_string(),
        sim_name: "seeded sim".to_string(),
        global_pos: "<9,9,9>".to_string(),
        gatekeeper: String::new(),
        sort_order: 7,
        enabled: false,
    };
    if !store
        .update_picks_record(&pick)
        .await
        .map_err(|error| format!("could not write the seed pick: {error}"))?
    {
        return Err("the seed pick write refused".to_string());
    }
    let mut classified = UserClassifiedAdd {
        classified_id: seed_id(SEED_CLASSIFIED, "the seed classified")?,
        creator_id: creator,
        // The store stamps both from its clock; the zeros are placeholders.
        creation_date: 0,
        expiration_date: 0,
        category: 3,
        name: SEED_CLASSIFIED_NAME.to_string(),
        description: "seeded classified description".to_string(),
        parcel_id: seed_id(SEED_PARCEL, "the seed classified's parcel")?,
        parent_estate: 0,
        snapshot_id: seed_id(SEED_SNAPSHOT, "the seed classified's snapshot")?,
        sim_name: "seeded sim".to_string(),
        global_pos: "<9,9,9>".to_string(),
        parcel_name: "seeded parcel".to_string(),
        flags: 1,
        price: 99,
    };
    if !store
        .update_classified_record(&mut classified)
        .await
        .map_err(|error| format!("could not write the seed classified: {error}"))?
    {
        return Err("the seed classified write refused".to_string());
    }
    let note = UserProfileNotes {
        user_id: creator,
        target_id: target,
        notes: Some(SEED_NOTE.to_string()),
    };
    if !store
        .update_avatar_notes(&note)
        .await
        .map_err(|error| format!("could not write the seed note: {error}"))?
    {
        return Err("the seed note write refused".to_string());
    }
    Ok(())
}

/// Read every seed row back through the store's own reads. This is the
/// compare's guard against the vacuous match, the groups compare's `verify_seed`
/// for its tables: a row that does not read back names itself and fails the
/// run before either process starts.
#[cfg(target_os = "linux")]
async fn verify_seed(store: &ferroan_services::profiles::ProfilesStore) -> Result<(), String> {
    use ferroan_services::profiles::UserProfileNotes;
    let creator = seed_id(AGENT_B, "the seed rows' creator")?;
    let target = seed_id(AGENT_A, "the seed note's target")?;
    let classified_id = seed_id(SEED_CLASSIFIED, "the seed classified")?;
    let picks = store
        .get_avatar_picks(creator)
        .await
        .map_err(|error| format!("could not read back the seed picks: {error}"))?;
    if !picks
        .iter()
        .any(|pick| pick.pick_uuid.as_deref() == Some(SEED_PICK) && pick.name == SEED_PICK_NAME)
    {
        return Err("the seeded pick did not read back".to_string());
    }
    let classifieds = store
        .get_classified_records(creator)
        .await
        .map_err(|error| format!("could not read back the seed classifieds: {error}"))?;
    if !classifieds.iter().any(|record| {
        record.classified_uuid == classified_id && record.name == SEED_CLASSIFIED_NAME
    }) {
        return Err("the seeded classified did not read back".to_string());
    }
    let mut notes = UserProfileNotes::new(creator, target);
    store
        .get_avatar_notes(&mut notes)
        .await
        .map_err(|error| format!("could not read back the seed note: {error}"))?;
    if notes.notes.as_deref() != Some(SEED_NOTE) {
        return Err("the seeded note did not read back".to_string());
    }
    Ok(())
}

/// One seed id, or the error that names it.
#[cfg(target_os = "linux")]
fn seed_id(text: &str, at: &str) -> Result<uuid::Uuid, String> {
    uuid::Uuid::parse_str(text).map_err(|error| format!("{at} is not a uuid: {error}"))
}

/// The store copy one side ran over, in the run directory.
#[cfg(target_os = "linux")]
fn side_store(name: &str) -> std::path::PathBuf {
    live::scratch_run().join(format!("profiles-{name}.db"))
}

/// One side over its own copies of the two seeded masters: the process, the
/// 61 recorded calls posted to it, and its answers in the capture's order.
#[cfg(target_os = "linux")]
fn run_profiles_side(
    name: &str,
    forms: &[Form],
    profiles_master: &Path,
    accounts_master: &Path,
) -> Result<Vec<Exchange>, String> {
    let run = live::scratch_run();
    fs::create_dir_all(&run)
        .map_err(|error| format!("could not create {}: {error}", run.display()))?;
    copy_database(profiles_master, &side_store(name))?;
    let accounts_copy = run.join(format!("accounts-{name}.db"));
    copy_database(accounts_master, &accounts_copy)?;
    let port = live::allocate_port()?;
    let log = run.join(format!("profiles-{name}.log"));
    let mut server = if name == "csharp" {
        start_profiles_csharp(port, &side_store(name), &accounts_copy, &log)?
    } else if name == "ferroan" {
        start_profiles_robust(port, &side_store(name), &accounts_copy, &log)?
    } else {
        return Err(format!("unknown side {name}"));
    };
    if let Err(error) = wait_listen(&mut server, name, port, &log) {
        stop_running(&mut server);
        return Err(error);
    }
    if name == "csharp"
        && let Err(error) = wait_for_log(
            &mut server,
            &log,
            "UserProfilesConnector loaded successfully",
        )
    {
        stop_running(&mut server);
        return Err(error);
    }
    println!("live: profiles {name} on http://127.0.0.1:{port}");
    let mut exchanges = Vec::new();
    for form in forms {
        let headers: &[(&str, &str)] = if form.shard {
            &[("X-SecondLife-Shard", "fixture")]
        } else {
            &[]
        };
        match post_body(
            port,
            "/",
            "POST",
            Some(&form.body),
            &form.request_type,
            headers,
        ) {
            Ok(reply) => exchanges.push(reply.into()),
            Err(error) => {
                stop_running(&mut server);
                return Err(format!(
                    "form {} ({}) failed: {error}\n{}",
                    exchanges.len() + 1,
                    form.label,
                    tail(&log)
                ));
            }
        }
    }
    stop_running(&mut server);
    Ok(exchanges)
}

/// The pinned GridServer with `UserProfilesServiceConnector` in its
/// `[ServiceList]` and the sections the connector and the service read. The
/// handler name the loader logs is the class after the colon
/// (`GridServiceConnectorLoader.cs` 93-96, 123), not the key, and a plain
/// `{port}/assembly:class` entry passes no config name, so the connector's own
/// default section is the one read (`UserProfilesConnector.cs` 62-69).
#[cfg(target_os = "linux")]
fn start_profiles_csharp(
    port: u16,
    profiles_db: &Path,
    accounts_db: &Path,
    log: &Path,
) -> Result<Running, String> {
    let binary = live::grid_server_binary();
    if !binary.is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    let run = live::scratch_run();
    let empty = run.join("profiles-empty-csharp");
    fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let ini_path = run.join("profiles-csharp.ini");
    let profiles = profiles_section(profiles_db)?;
    let accounts = accounts_section(accounts_db)?;
    let ini = format!(
        "[Const]\n    BaseHostname = \"127.0.0.1\"\n    PublicPort = \"{port}\"\n    \
         PrivatePort = \"{port}\"\n\n[Startup]\n    RegistryLocation = \".\"\n    \
         ConsoleHistoryFileEnabled = false\n    EnableRobustSelfsignedCertSupport = false\n\n\
         [Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         [ServiceList]\n    UserProfilesServiceConnector = \
         \"{port}/OpenSim.Server.Handlers.dll:UserProfilesConnector\"\n\n\
         {profiles}{accounts}",
    );
    live::write_secret(&ini_path, &ini)?;
    spawn_running(
        &binary,
        &[
            "--inimaster",
            ini_path.to_str().ok_or("service ini path is not utf-8")?,
            "--inidirectory",
            empty.to_str().ok_or("service config path is not utf-8")?,
            "--console",
            "basic",
        ],
        binary.parent().unwrap_or(Path::new(".")),
        log,
        true,
    )
}

/// `ferroan-robust` with the `[UserProfilesService]` section that selects its
/// connector — the same section shape the harness's `--rust profiles` writes
/// and the same keys the service reads (`profiles/http.rs`'s open: the
/// section's `Enabled` gate, the module name, the store's provider and
/// connection string, and the account plugin the preference lookups load).
/// The plugin's storage goes under `[DatabaseService]`, not
/// `[UserAccountService]`: robust selects the account connector on that
/// section's presence, and the compare runs the profiles connector alone.
#[cfg(target_os = "linux")]
fn start_profiles_robust(
    port: u16,
    profiles_db: &Path,
    accounts_db: &Path,
    log: &Path,
) -> Result<Running, String> {
    let binary = live::build_binary("ferroan-robust")?;
    let run = live::scratch_run();
    let empty = run.join("profiles-empty-rust");
    fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let ini_path = run.join("profiles-rust.ini");
    let profiles = profiles_section(profiles_db)?;
    let database = database_section(accounts_db)?;
    let ini = format!(
        "[Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         {profiles}{database}",
    );
    live::write_secret(&ini_path, &ini)?;
    spawn_running(
        &binary,
        &[
            "--inimaster",
            ini_path.to_str().ok_or("service ini path is not utf-8")?,
            "--inidirectory",
            empty.to_str().ok_or("service config path is not utf-8")?,
        ],
        &repo_root(),
        log,
        false,
    )
}

/// The `[UserProfilesService]` section both sides read: the connector's
/// `Enabled` gate, the pin's module name, the store over the side's copy of
/// the seeded fixture, and the account plugin key
/// (`UserProfilesService.cs` 49-60). The `Enabled` key is the pin's own gate
/// (`UserProfilesConnector.cs` 71-75): without it the connector loads and
/// registers nothing, and every method answers `-32600` on both sides — equal,
/// and vacuous.
#[cfg(target_os = "linux")]
fn profiles_section(profiles_db: &Path) -> Result<String, String> {
    let db = profiles_db
        .to_str()
        .ok_or("the profiles database path is not utf-8")?;
    Ok(format!(
        "[UserProfilesService]\n    Enabled = true\n    \
         LocalServiceModule = \"OpenSim.Services.UserProfilesService.dll:UserProfilesService\"\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={db};Version=3;\"\n    \
         UserAccountService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n\n"
    ))
}

/// The C# side's `[UserAccountService]` section: the account plugin the
/// profiles service loads reads `StorageProvider`, `ConnectionString` and
/// `Realm` here (`UserAccountServiceBase.cs` 51-62) over the side's copy of
/// the account fixture, which carries no account rows, so the preference
/// steps' email lookups answer the miss on both sides exactly as the recording
/// answered it. On the pin the section is only the plugin's configuration —
/// connectors come from `[ServiceList]` alone, and this ini lists none for
/// accounts.
#[cfg(target_os = "linux")]
fn accounts_section(accounts_db: &Path) -> Result<String, String> {
    let db = accounts_db
        .to_str()
        .ok_or("the account database path is not utf-8")?;
    Ok(format!(
        "[UserAccountService]\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={db};Version=3;\"\n    Realm = \"UserAccounts\"\n"
    ))
}

/// The Rust side's account-plugin storage, under the `[DatabaseService]`
/// fallback instead: robust selects the account connector on the
/// `[UserAccountService]` section's presence, and `open_accounts` reads the
/// very same fallback the pin's base reads before the section's keys
/// (`profiles/http.rs`, `UserAccountServiceBase.cs` 44-55). The realm
/// defaults to `UserAccounts` there, the fixture's own, so the section carries
/// the two storage keys and nothing else.
#[cfg(target_os = "linux")]
fn database_section(accounts_db: &Path) -> Result<String, String> {
    let db = accounts_db
        .to_str()
        .ok_or("the account database path is not utf-8")?;
    Ok(format!(
        "[DatabaseService]\n    \
         StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={db};Version=3;\"\n"
    ))
}

/// One side's store dumped through the oracle's `dump` mode, over
/// `System.Data.SQLite` — the driver the pinned plugin opens, not sqlx
/// (`StoreProbe.cs` 82-156: the six tables, every cell with its storage class
/// and CLR type, the bounds the dump already carries).
#[cfg(target_os = "linux")]
fn dump_profiles(dll: &Path, database: &Path) -> Result<serde_json::Value, String> {
    if !database.is_file() {
        return Err(format!("missing {}", database.display()));
    }
    let ado = format!("Data Source={};Version=3;", database.display());
    let output = crate::dotnet_ci::command("dotnet")
        .arg(dll)
        .arg("dump")
        .env("FERROAN_PROFILES_BACKEND", "sqlite")
        .env("FERROAN_PROFILES_ADO", &ado)
        .output()
        .map_err(|error| format!("could not run the dump: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "the dump failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("the dump did not parse: {error}"))
}

// ---------------------------------------------------------------------------
// The comparisons, pure enough to test on any host.
// ---------------------------------------------------------------------------

/// The raw `Content-Type` header as the recording's pipeline rendered it.
/// `HttpClient`'s `MediaTypeHeaderValue.ToString()` re-renders the media type
/// and its parameters joined with `"; "`, and the oracle recorded that form
/// (`ServiceCases.cs` 227) — while the pin's raw default for the JSON-RPC
/// replies is `text/html;charset=UTF-8` without the space
/// (`OSHttpServer/HttpResponse.cs` 10), and the Rust wire layer answers the recorded
/// spelling (`profiles/wire/rpc.rs`'s `REPLY_CONTENT_TYPE`). The comparison
/// therefore normalizes both sides' raw headers into the recorded spelling
/// before comparing them, which is what demands the same content type the
/// recording demands. The re-render splits on `;`, trims and drops empty
/// parts; none of the headers these two servers answer carries a quoted
/// parameter value, so the simple split is the whole normalization.
#[cfg(any(target_os = "linux", test))]
fn content_type_header(raw: &str) -> String {
    let mut parts: Vec<&str> = raw
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let Some(head) = parts.first() else {
        return String::new();
    };
    let mut rendered = (*head).to_string();
    for part in parts.drain(1..) {
        rendered.push_str("; ");
        rendered.push_str(part);
    }
    rendered
}

/// The two stamp numbers a reply carries, `CreationDate` then
/// `ExpirationDate`, both present or both absent. The oracle's own extraction
/// (`ServiceCases.cs` 248-258) reads the same two keys the same way, and the
/// pin's replies are compact, so the numbers start right after the colon.
#[cfg(any(target_os = "linux", test))]
fn stamps(body: &str) -> Option<(i64, i64)> {
    let creation = stamp_at(body, "\"CreationDate\":")?;
    let expiration = stamp_at(body, "\"ExpirationDate\":")?;
    Some((creation, expiration))
}

#[cfg(any(target_os = "linux", test))]
fn stamp_at(body: &str, key: &str) -> Option<i64> {
    let at = body.find(key)? + key.len();
    let rest = &body[at..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse().ok()
}

/// The two stamp numbers as `0`, so the comparison sees every byte but the
/// wall clock each side stamped — the mask
/// [`crate::asset_oracle`]'s `compare_captures` applies to the service-verify
/// recording, applied here to the live pair.
#[cfg(any(target_os = "linux", test))]
fn mask_stamps(text: &str) -> String {
    let mut masked = text.to_string();
    for key in ["\"CreationDate\":", "\"ExpirationDate\":"] {
        let mut from = 0;
        while let Some(relative) = masked[from..].find(key) {
            let digits = from + relative + key.len();
            let end = digits
                + masked[digits..]
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(masked.len() - digits);
            masked.replace_range(digits..end, "0");
            // The mask is shorter than the number it hides, so the old end can
            // sit past the new end of the string; clamping keeps the next find
            // on the tail, which holds no further copy of the key.
            from = end.min(masked.len());
        }
    }
    masked
}

/// The 61 answers of the two sides against each other: the same status, the
/// same content type as [`content_type_header`] renders it — the spelling the
/// recording's pipeline captured — and the same body beyond the two stamp
/// numbers, whose arithmetic, the duration rule the store applies, must agree.
#[cfg(any(target_os = "linux", test))]
fn compare_replies(
    forms: &[Form],
    csharp: &[Exchange],
    ferroan: &[Exchange],
) -> Result<(), String> {
    if csharp.len() != ferroan.len() {
        return Err(format!(
            "HTTP count differs: csharp {}, ferroan {}",
            csharp.len(),
            ferroan.len()
        ));
    }
    for (index, (left, right)) in csharp.iter().zip(ferroan.iter()).enumerate() {
        let label = forms
            .get(index)
            .map(|form| form.label.as_str())
            .unwrap_or("?");
        let context = format!("step {} ({label})", index + 1);
        if left.status != right.status {
            return Err(format!(
                "{context}: status differs, csharp {} ferroan {}",
                left.status, right.status
            ));
        }
        let left_type = content_type_header(&left.content_type);
        let right_type = content_type_header(&right.content_type);
        if left_type != right_type {
            return Err(format!(
                "{context}: content type differs, csharp {:?} ferroan {:?}",
                left.content_type, right.content_type
            ));
        }
        match (stamps(&left.body), stamps(&right.body)) {
            (Some((left_clock, left_expiration)), Some((right_clock, right_expiration))) => {
                if left_expiration - left_clock != right_expiration - right_clock {
                    return Err(format!(
                        "{context}: the stamp arithmetic differs ({} seconds csharp, {} seconds ferroan)",
                        left_expiration - left_clock,
                        right_expiration - right_clock
                    ));
                }
            }
            (None, None) => {}
            _ => {
                return Err(format!(
                    "{context}: one side's reply carries a stamp and the other does not"
                ));
            }
        }
        let left_masked = mask_stamps(&left.body);
        let right_masked = mask_stamps(&right.body);
        if left_masked != right_masked {
            return Err(format!(
                "{context}: the replies differ beyond the stamps\ncsharp:\n{}\nferroan:\n{}",
                clip(&left_masked),
                clip(&right_masked)
            ));
        }
    }
    Ok(())
}

/// The two dumps against each other, table by table: the same columns, the
/// same rows in the same order, every cell equal with its storage class and
/// its CLR type — and the classifieds clock columns compared by their
/// arithmetic instead of their values, the two runs having stamped them a
/// moment apart. Returns the number of rows compared.
#[cfg(any(target_os = "linux", test))]
fn compare_dumps(csharp: &serde_json::Value, ferroan: &serde_json::Value) -> Result<usize, String> {
    let mut rows = 0;
    for table in DUMP_TABLES {
        let context = format!("the {table} table");
        let left = csharp
            .get(*table)
            .ok_or_else(|| format!("{context}: the csharp dump carries no {table}"))?;
        let right = ferroan
            .get(*table)
            .ok_or_else(|| format!("{context}: the ferroan dump carries no {table}"))?;
        let left_missing = left.get("missing").is_some();
        let right_missing = right.get("missing").is_some();
        if left_missing || right_missing {
            if left_missing && right_missing {
                continue;
            }
            return Err(format!(
                "{context}: one side is missing and the other is not"
            ));
        }
        if left["columns"] != right["columns"] {
            return Err(format!("{context}: the columns differ"));
        }
        if left["truncated_rows"] != right["truncated_rows"] {
            return Err(format!(
                "{context}: one side truncated its rows and the other did not"
            ));
        }
        let left_rows = left["rows"]
            .as_array()
            .ok_or_else(|| format!("{context}: the csharp dump carries no rows"))?;
        let right_rows = right["rows"]
            .as_array()
            .ok_or_else(|| format!("{context}: the ferroan dump carries no rows"))?;
        if left_rows.len() != right_rows.len() {
            return Err(format!(
                "{context}: the row counts differ, csharp {} ferroan {}",
                left_rows.len(),
                right_rows.len()
            ));
        }
        let clocked = *table == "classifieds";
        for (index, (left_row, right_row)) in left_rows.iter().zip(right_rows.iter()).enumerate() {
            compare_row(table, index, left_row, right_row, clocked)?;
            rows += 1;
        }
    }
    Ok(rows)
}

/// One row pair. Every key equal — value, `$types` and `$clr` — except the
/// two classifieds clock columns, whose values differ by the runs' own clock
/// and whose difference must not: the expiration-minus-creation arithmetic is
/// the duration rule's observable, the same rule the reply comparison reads.
#[cfg(any(target_os = "linux", test))]
fn compare_row(
    table: &str,
    index: usize,
    left: &serde_json::Value,
    right: &serde_json::Value,
    clocked: bool,
) -> Result<(), String> {
    let context = format!("the {table} row {index}");
    let left_object = left
        .as_object()
        .ok_or_else(|| format!("{context}: the csharp row is not an object"))?;
    let right_object = right
        .as_object()
        .ok_or_else(|| format!("{context}: the ferroan row is not an object"))?;
    if left_object.len() != right_object.len() {
        return Err(format!("{context}: the key counts differ"));
    }
    for (key, left_value) in left_object {
        let right_value = right_object
            .get(key)
            .ok_or_else(|| format!("{context}: the ferroan row carries no {key}"))?;
        let is_clock = clocked && (key == "creationdate" || key == "expirationdate");
        if is_clock {
            // The value itself is the two runs' clocks; the arithmetic below
            // compares it. The `$types` and `$clr` keys carry these columns'
            // storage class and are compared as whole values here.
            continue;
        }
        if left_value != right_value {
            return Err(format!(
                "{context}: {key} differs, csharp {left_value} ferroan {right_value}"
            ));
        }
    }
    if clocked {
        let left_span = clock_span("csharp", left_object)?;
        let right_span = clock_span("ferroan", right_object)?;
        if left_span.1 - left_span.0 != right_span.1 - right_span.0 {
            return Err(format!(
                "{context}: the stamp arithmetic differs ({} seconds csharp, {} seconds ferroan)",
                left_span.1 - left_span.0,
                right_span.1 - right_span.0
            ));
        }
    }
    Ok(())
}

/// One row's two clock columns as a creation/expiration pair. A dump cell is
/// a number when the column's affinity converted it and the text of one when
/// the column kept it, so both spellings parse.
#[cfg(any(target_os = "linux", test))]
fn clock_span(
    side: &str,
    row: &serde_json::Map<String, serde_json::Value>,
) -> Result<(i64, i64), String> {
    let creation = row
        .get("creationdate")
        .and_then(clock_value)
        .ok_or_else(|| format!("the {side} row carries no creationdate number"))?;
    let expiration = row
        .get("expirationdate")
        .and_then(clock_value)
        .ok_or_else(|| format!("the {side} row carries no expirationdate number"))?;
    Ok((creation, expiration))
}

/// A dump cell's number.
#[cfg(any(target_os = "linux", test))]
fn clock_value(value: &serde_json::Value) -> Option<i64> {
    match value {
        serde_json::Value::Number(number) => number.as_i64(),
        serde_json::Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(label: &str) -> Form {
        Form {
            label: label.to_string(),
            body: String::new(),
            shard: false,
            request_type: "application/json-rpc".to_string(),
        }
    }

    fn exchange(status: u16, content_type: &str, body: &str) -> Exchange {
        Exchange {
            status,
            content_type: content_type.to_string(),
            body: body.to_string(),
        }
    }

    #[test]
    fn the_stamps_read_the_two_numbers_the_pin_stamps() {
        let body = r#"{"id":"1","jsonrpc":"2.0","result":{"CreationDate":1796779901,"ExpirationDate":1828315901}}"#;
        assert_eq!(stamps(body), Some((1796779901, 1828315901)));
        assert_eq!(stamps(r#"{"result":{}}"#), None);
        // One of the two is not a pair.
        assert_eq!(stamps(r#"{"CreationDate":1796779901}"#), None);
        assert_eq!(stamps(r#"{"ExpirationDate":1796779901}"#), None);
    }

    #[test]
    fn the_content_type_normalization_renders_the_recorded_spelling() {
        // The pin's raw default and the recorded spelling normalize alike.
        assert_eq!(
            content_type_header("text/html;charset=UTF-8"),
            "text/html; charset=UTF-8"
        );
        assert_eq!(
            content_type_header("text/html; charset=UTF-8"),
            "text/html; charset=UTF-8"
        );
        // A genuinely different type stays different.
        assert_ne!(
            content_type_header("text/html;charset=UTF-8"),
            content_type_header("text/plain;charset=UTF-8")
        );
        // The empty header stays empty.
        assert_eq!(content_type_header(""), "");
    }

    #[test]
    fn the_mask_hides_only_the_two_stamp_numbers() {
        let body = r#"{"CreationDate":1796779901,"Name":"A shop","ExpirationDate":1828315901}"#;
        assert_eq!(
            mask_stamps(body),
            r#"{"CreationDate":0,"Name":"A shop","ExpirationDate":0}"#
        );
        // A number that is not a stamp stays.
        assert_eq!(
            mask_stamps(r#"{"Price":1796779901}"#),
            r#"{"Price":1796779901}"#
        );
    }

    #[test]
    fn the_reply_comparison_catches_a_different_body() {
        let forms = vec![form("classified_update")];
        // The same stamps apart: equal.
        assert!(
            compare_replies(
                &forms,
                &[exchange(
                    200,
                    "text/html",
                    r#"{"CreationDate":100,"ExpirationDate":200}"#
                )],
                &[exchange(
                    200,
                    "text/html",
                    r#"{"CreationDate":500,"ExpirationDate":600}"#
                )]
            )
            .is_ok()
        );
        // A different arithmetic: the duration rule differs.
        assert!(
            compare_replies(
                &forms,
                &[exchange(
                    200,
                    "text/html",
                    r#"{"CreationDate":100,"ExpirationDate":200}"#
                )],
                &[exchange(
                    200,
                    "text/html",
                    r#"{"CreationDate":500,"ExpirationDate":700}"#
                )]
            )
            .is_err()
        );
        // A different body beyond the stamps.
        assert!(
            compare_replies(
                &forms,
                &[exchange(
                    200,
                    "text/html",
                    r#"{"CreationDate":100,"ExpirationDate":200,"Name":"A shop"}"#
                )],
                &[exchange(
                    200,
                    "text/html",
                    r#"{"CreationDate":500,"ExpirationDate":600,"Name":"B stall"}"#
                )]
            )
            .is_err()
        );
        // One side stamps and the other does not.
        assert!(
            compare_replies(
                &forms,
                &[exchange(
                    200,
                    "text/html",
                    r#"{"CreationDate":100,"ExpirationDate":200}"#
                )],
                &[exchange(200, "text/html", r#"{"Name":"A shop"}"#)]
            )
            .is_err()
        );
        // A different status.
        assert!(
            compare_replies(
                &forms,
                &[exchange(200, "text/html", r#"{"a":1}"#)],
                &[exchange(500, "text/html", r#"{"a":1}"#)]
            )
            .is_err()
        );
        // A different content type: the pin answers the typed steps by the
        // header they were posted with (`BaseHttpServer.cs` 661-666).
        assert!(
            compare_replies(
                &forms,
                &[exchange(404, "text/html", r#"{"a":1}"#)],
                &[exchange(404, "text/plain", r#"{"a":1}"#)]
            )
            .is_err()
        );
        // The spacing the HttpClient rendering introduced is not a difference:
        // the pin's raw default and the recorded spelling normalize alike.
        assert!(
            compare_replies(
                &forms,
                &[exchange(200, "text/html;charset=UTF-8", "{}")],
                &[exchange(200, "text/html; charset=UTF-8", "{}")]
            )
            .is_ok()
        );
        // A different record count.
        assert!(compare_replies(&forms, &[exchange(200, "text/html", "{}")], &[]).is_err());
    }

    /// One dump value: the six tables, the classifieds one carrying the given
    /// rows with the clock columns the pin's migration declares.
    fn dump(rows: serde_json::Value) -> serde_json::Value {
        let mut root = serde_json::Map::new();
        for table in DUMP_TABLES {
            root.insert(
                (*table).to_string(),
                serde_json::json!({"columns": [], "rows": [], "truncated_rows": false}),
            );
        }
        root.insert(
            "classifieds".to_string(),
            serde_json::json!({
                "columns": ["classifieduuid", "creationdate", "expirationdate"],
                "rows": rows,
                "truncated_rows": false,
            }),
        );
        serde_json::Value::Object(root)
    }

    fn classified_row(
        id: &str,
        creation: impl Into<serde_json::Value>,
        expiration: impl Into<serde_json::Value>,
    ) -> serde_json::Value {
        serde_json::json!({
            "classifieduuid": id,
            "creationdate": creation.into(),
            "expirationdate": expiration.into(),
            "$types": {
                "classifieduuid": "text",
                "creationdate": "integer",
                "expirationdate": "integer",
            },
            "$clr": {
                "classifieduuid": "System.String",
                "creationdate": "System.Int64",
                "expirationdate": "System.Int64",
            },
        })
    }

    #[test]
    fn the_dump_comparison_catches_a_different_cell_and_a_different_clock() {
        // The same rows stamped a moment apart, the arithmetic equal.
        assert!(
            compare_dumps(
                &dump(serde_json::json!([classified_row("a", 100, 200)])),
                &dump(serde_json::json!([classified_row("a", 900, 1000)]))
            )
            .is_ok()
        );
        // A different arithmetic.
        assert!(
            compare_dumps(
                &dump(serde_json::json!([classified_row("a", 100, 200)])),
                &dump(serde_json::json!([classified_row("a", 900, 1100)]))
            )
            .is_err()
        );
        // A different cell.
        assert!(
            compare_dumps(
                &dump(serde_json::json!([classified_row("a", 100, 200)])),
                &dump(serde_json::json!([classified_row("b", 900, 1000)]))
            )
            .is_err()
        );
        // A different storage class beside the same value: the clock columns
        // as text the driver did not convert, their `$types` and `$clr` moved.
        assert!(
            compare_dumps(
                &dump(serde_json::json!([classified_row("a", 100, 200)])),
                &dump(serde_json::json!([{
                    "classifieduuid": "a",
                    "creationdate": "900",
                    "expirationdate": "1000",
                    "$types": {
                        "classifieduuid": "text",
                        "creationdate": "text",
                        "expirationdate": "text",
                    },
                    "$clr": {
                        "classifieduuid": "System.String",
                        "creationdate": "System.String",
                        "expirationdate": "System.String",
                    },
                }]))
            )
            .is_err()
        );
        // A row count difference.
        assert!(
            compare_dumps(
                &dump(serde_json::json!([classified_row("a", 100, 200)])),
                &dump(serde_json::json!([
                    classified_row("a", 900, 1000),
                    classified_row("b", 900, 1000),
                ]))
            )
            .is_err()
        );
        // A truncated table on one side only.
        let truncated = {
            let mut value = dump(serde_json::json!([]));
            value["classifieds"]["truncated_rows"] = serde_json::json!(true);
            value
        };
        assert!(compare_dumps(&dump(serde_json::json!([])), &truncated).is_err());
        // A table missing on one side only.
        let one_missing = {
            let mut value = dump(serde_json::json!([]));
            value["usernotes"] = serde_json::json!({"missing": true});
            value
        };
        assert!(compare_dumps(&one_missing, &dump(serde_json::json!([]))).is_err());
        // The same table missing on both sides: nothing to compare, no failure.
        let mut both_missing = dump(serde_json::json!([]));
        both_missing["usernotes"] = serde_json::json!({"missing": true});
        assert!(compare_dumps(&both_missing, &both_missing).is_ok());
    }
}
