#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The remote-admin create region (P5.75, Q689), checked against
//! `fixtures/remote-admin/create-region.json`, which `tools/remote-admin-oracle`
//! writes from the pinned C# at Pin10 `7dbaf74dd6`.
//!
//! Nothing here is compared against a Ferroan round trip. Every case replays
//! the recorded request through the real listener — the axum router the pin's
//! HTTP path ports — against a world rebuilt from the recording: the seeded
//! scenes become the create context's registry, the estate stub becomes a
//! SQLite store at the pinned `EstateStore` migration, the account stub
//! becomes an HTTP service answering from the recorded seed, and the temp
//! regions directory becomes the create's write target. The reply is compared
//! byte for byte against `reply_hex`, and the side effects against the
//! recorded estate calls, account calls and files.
//!
//! Two details the recording settles for the replay: the estate rows a case's
//! own `CreateNewEstate` call creates are not seeded before the call, or the
//! store would hand the call the next id instead of the recorded one; and the
//! case whose link fails runs without the `estate_map` tables, which is what
//! makes the real `link_region` answer the error the stub's `link_result:
//! false` answered.
//!
//! The log lines the recording carries are not asserted here: they are the
//! pin's operational output, the module emits them under the same texts, and
//! the reply bytes and side effects are the recorded contract.
//!
//! Regenerate with `cargo xtask remote-admin generate`.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ferroan_db::{Backend, Pool};
use ferroan_region::config::RemoteAdminSettings;
use ferroan_region::create_region::{CreateContext, KnownRegion, SceneRegistry};
use ferroan_region::remote_admin::RemoteAdmin;
use serde_json::Value;
use uuid::Uuid;

/// The password every recorded case posts.
const PASSWORD: &str = "s3cret-pass";

fn fixture(name: &str) -> Value {
    let path =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/remote-admin/").to_string() + name;
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"));
    let value: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {path}: {error}"));
    // Every file the oracle writes carries the pin it was recorded at, so a
    // fixture left behind by an older pin cannot stand in for the current one.
    assert_eq!(
        value["revision"].as_str(),
        Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
        "{path} is recorded at Pin10"
    );
    value
}

/// The store's shape at the pinned `EstateStore` migration, the same template
/// `ferroan-scene`'s own estate-store tests build.
const SCHEMA: &[&str] = &[
    "CREATE TABLE migrations (name TEXT, version INTEGER)",
    "INSERT INTO migrations (name, version) VALUES ('migrations', 1)",
    "INSERT INTO migrations (name, version) VALUES ('EstateStore', 13)",
    "CREATE TABLE estate_map (RegionID TEXT, EstateID INTEGER)",
    "CREATE UNIQUE INDEX estate_map_region_id ON estate_map(RegionID)",
    "CREATE TABLE estate_settings (
        EstateID INTEGER PRIMARY KEY,
        EstateName TEXT,
        AllowLandmark INTEGER,
        AllowParcelChanges INTEGER,
        AllowSetHome INTEGER,
        ParentEstateID INTEGER,
        BillableFactor REAL,
        PricePerMeter INTEGER,
        RedirectGridX INTEGER,
        RedirectGridY INTEGER,
        UseGlobalTime INTEGER,
        FixedSun INTEGER,
        SunPosition REAL,
        AllowVoice INTEGER,
        AllowDirectTeleport INTEGER,
        DenyAnonymous INTEGER,
        DenyIdentified INTEGER,
        DenyTransacted INTEGER,
        AbuseEmailToEstateOwner INTEGER,
        BlockDwell INTEGER,
        EstateSkipScripts INTEGER,
        ResetHomeOnTeleport INTEGER,
        TaxFree INTEGER,
        PublicAccess INTEGER,
        AbuseEmail TEXT,
        EstateOwner TEXT,
        DenyMinors INTEGER,
        AllowEnviromentOverride INTEGER
    )",
    "CREATE TABLE estate_managers (EstateID INTEGER, uuid TEXT)",
    "CREATE TABLE estate_users (EstateID INTEGER, uuid TEXT)",
    "CREATE TABLE estate_groups (EstateID INTEGER, uuid TEXT)",
    "CREATE TABLE estate_allowed_experiences (EstateID INTEGER, uuid TEXT)",
    "CREATE TABLE estate_key_experiences (EstateID INTEGER, uuid TEXT)",
    "CREATE TABLE estate_blocked_experiences (EstateID INTEGER, uuid TEXT)",
    "CREATE TABLE estateban (
        EstateID INTEGER,
        bannedUUID TEXT,
        bannedIp TEXT,
        bannedIpHostMask TEXT,
        bannedNameMask TEXT,
        banningUUID TEXT,
        banTime INTEGER
    )",
];

/// One `[RemoteAdmin]` key as written, or absent.
fn optional_config(case: &Value, key: &str) -> Option<String> {
    case["config"][key].as_str().map(str::to_owned)
}

fn settings_for(case: &Value) -> RemoteAdminSettings {
    RemoteAdminSettings {
        enabled: true,
        port: 0,
        bind_ip_address: String::new(),
        access_password: PASSWORD.to_owned(),
        access_ip_addresses: Vec::new(),
        enabled_methods: "all".to_owned(),
        region_limit: optional_config(case, "region_limit"),
        create_region_enable_voice: optional_config(case, "create_region_enable_voice"),
        create_region_public: optional_config(case, "create_region_public"),
        region_file_template: optional_config(case, "region_file_template"),
    }
}

/// The urlencoded body decoded, the `HttpUtility.UrlEncode` rules the grid
/// client applies reversed: `+` is a space and `%xx` is the byte.
fn form_fields(body: &str) -> Vec<(String, String)> {
    body.split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            Some((decode(key), decode(value)))
        })
        .collect()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let high = (bytes[index + 1] as char).to_digit(16);
                let low = (bytes[index + 2] as char).to_digit(16);
                match (high, low) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The account service the recorded seed describes: `getaccount` by `UserID`
/// or by `FirstName` and `LastName`, a found principal or the miss the grid
/// answers.
fn account_reply(seed: &Value, body: &str) -> String {
    let fields = form_fields(body);
    let field = |name: &str| {
        fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    const MISS: &str = "<ServerResponse><result>null</result></ServerResponse>";
    if let Some(user) = field("UserID") {
        let principal = seed["by_id"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|entry| entry["id"].as_str() == Some(user.as_str()))
            .and_then(|entry| entry["principal"].as_str().map(str::to_owned));
        return match principal {
            Some(principal) => format!(
                "<ServerResponse><result type=\"List\"><UserID>{user}</UserID><PrincipalID>{principal}</PrincipalID></result></ServerResponse>"
            ),
            None => MISS.to_owned(),
        };
    }
    let (Some(first), Some(last)) = (field("FirstName"), field("LastName")) else {
        return MISS.to_owned();
    };
    let principal = seed["by_name"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|entry| {
            entry["first"].as_str() == Some(first.as_str())
                && entry["last"].as_str() == Some(last.as_str())
        })
        .and_then(|entry| entry["principal"].as_str().map(str::to_owned));
    match principal {
        Some(principal) => format!(
            "<ServerResponse><result type=\"List\"><PrincipalID>{principal}</PrincipalID></result></ServerResponse>"
        ),
        None => MISS.to_owned(),
    }
}

/// The seed row's insert, in the column order the store's own create uses.
/// The SQLite `write_estate` only updates, and the seed rows do not exist yet.
const SEED_SQL: &str = "INSERT INTO estate_settings (
        EstateID, EstateName, AllowLandmark, AllowParcelChanges, AllowSetHome,
        ParentEstateID, BillableFactor, PricePerMeter, RedirectGridX, RedirectGridY,
        UseGlobalTime, FixedSun, SunPosition, AllowVoice, AllowDirectTeleport,
        DenyAnonymous, DenyIdentified, DenyTransacted, AbuseEmailToEstateOwner,
        BlockDwell, EstateSkipScripts, ResetHomeOnTeleport, TaxFree, PublicAccess,
        AbuseEmail, EstateOwner, DenyMinors, AllowEnviromentOverride
    ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28)";

/// The seed row at the id the recording names, carrying the fresh
/// `EstateSettings` defaults the pin's own create starts from, with the
/// recorded name and owner in place.
async fn seed_estate(store: &Pool, estate_id: u32, name: &str, owner: Uuid) {
    let defaults = ferroan_scene::default_stored(estate_id);
    let sqlite = store.sqlite().expect("a SQLite pool");
    sqlx::query(SEED_SQL)
        .bind(i64::from(estate_id))
        .bind(name)
        .bind(i64::from(defaults.allow_landmark))
        .bind(i64::from(defaults.allow_parcel_changes))
        .bind(i64::from(defaults.allow_set_home))
        .bind(i64::from(defaults.parent_estate_id))
        .bind(f64::from(defaults.billable_factor))
        .bind(i64::from(defaults.price_per_meter))
        .bind(i64::from(defaults.redirect_grid_x))
        .bind(i64::from(defaults.redirect_grid_y))
        .bind(i64::from(defaults.use_global_time))
        .bind(i64::from(defaults.fixed_sun))
        .bind(defaults.sun_position)
        .bind(i64::from(defaults.allow_voice))
        .bind(i64::from(defaults.allow_direct_teleport))
        .bind(i64::from(defaults.deny_anonymous))
        .bind(i64::from(defaults.deny_identified))
        .bind(i64::from(defaults.deny_transacted))
        .bind(i64::from(defaults.abuse_email_to_estate_owner))
        .bind(i64::from(defaults.block_dwell))
        .bind(i64::from(defaults.estate_skip_scripts))
        .bind(i64::from(defaults.reset_home_on_teleport))
        .bind(i64::from(defaults.tax_free))
        .bind(i64::from(defaults.public_access))
        .bind(defaults.abuse_email.clone())
        .bind(owner.as_hyphenated().to_string())
        .bind(i64::from(defaults.deny_minors))
        .bind(i64::from(defaults.allow_environment_override))
        .execute(sqlite)
        .await
        .expect("the seed row");
}

/// The `region_id` member of a reply, which is where the random branch's id
/// lands when the case answers success.
fn region_id_of(text: &str) -> Option<String> {
    let at = text.find("<name>region_id</name>")?;
    let rest = &text[at..];
    let start = rest.find("<string>")? + "<string>".len();
    let end = start + rest[start..].find("</string>")?;
    Some(rest[start..end].to_owned())
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "an even number of hex digits");
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[2 * index..2 * index + 2], 16)
                .unwrap_or_else(|error| panic!("hex byte {index}: {error}"))
        })
        .collect()
}

/// The recorded text with the random id token put back, when the case drew one.
fn substitute(text: &str, generated: Option<&str>) -> String {
    match generated {
        Some(id) => text.replace("<uuid>", id),
        None => text.to_owned(),
    }
}

/// The files under `directory`, relative to it and sorted the way the
/// recording lists them.
fn list_files(directory: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![(directory.to_path_buf(), String::new())];
    while let Some((directory, prefix)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                pending.push((path, format!("{prefix}{name}/")));
            } else {
                found.push(format!("{prefix}{name}"));
            }
        }
    }
    found.sort();
    found
}

/// A v4 id in the shape the recording's `random_uuid` node describes.
fn assert_random_shape(node: &Value, id: &str, label: &str) {
    assert_eq!(
        id.len(),
        node["length"].as_u64().unwrap_or(36) as usize,
        "{label}: the id length"
    );
    assert_eq!(
        id.as_bytes()[14] as char,
        char::from(b'0' + node["version"].as_u64().unwrap_or(4) as u8),
        "{label}: the version nibble"
    );
    let variant = matches!(id.as_bytes()[19], b'8' | b'9' | b'a' | b'b');
    assert_eq!(
        variant,
        node["variant_rfc4122"].as_bool().unwrap_or(true),
        "{label}: the variant nibble"
    );
}

/// Every recorded case: the world rebuilt from it, the request posted through
/// the real listener, and the reply and side effects compared to the recording.
#[tokio::test]
async fn the_pins_create_region_is_the_answer() {
    let recorded = fixture("create-region.json");
    let cases = recorded["cases"].as_array().expect("an array");
    assert!(!cases.is_empty(), "the recording carries cases");
    for case in cases {
        run_case(case).await;
    }
}

async fn run_case(case: &Value) {
    let label = case["label"].as_str().expect("a label").to_owned();
    // The guard removes the folder on drop, so a failed assertion still
    // leaves nothing behind; the body runs under `caught`, the estate pool
    // closes with a real await and the removal is proven on both paths —
    // the pattern `crates/ferroan-services/tests/accounts.rs` sets.
    let dir = ferroan_testkit::TempDir::new("q689-create");
    let root = dir.path().to_path_buf();
    let regions_dir = root.join("Regions");
    std::fs::create_dir_all(&regions_dir).unwrap_or_else(|error| panic!("{label}: {error}"));
    // The sibling directory the `{sibling_file}` token names sits beside the
    // regions directory and is named after it plus the suffix, which is the
    // prefix quirk the case records.
    let sibling_dir = PathBuf::from(format!("{}-evil", regions_dir.display()));
    let request_text = case["request"].as_str().expect("a request").to_owned();
    if request_text.contains("<sibling>") {
        std::fs::create_dir_all(&sibling_dir).unwrap_or_else(|error| panic!("{label}: {error}"));
    }
    let request = request_text
        .replace("<regions>", &regions_dir.display().to_string())
        .replace(
            "<sibling>",
            &sibling_dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
        );

    // The merge cases write over a file the recording carries as it stood.
    if let Some(existing) = case.get("existing_file") {
        let name = existing["name"].as_str().expect("a file name");
        let bytes = unhex(existing["bytes_hex"].as_str().expect("hex bytes"));
        std::fs::write(regions_dir.join(name), bytes)
            .unwrap_or_else(|error| panic!("{label}: {error}"));
    }

    // The account service the recorded seed describes.
    let account_calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let seed = case.get("account_seed").cloned().unwrap_or(Value::Null);
    let seen = Arc::clone(&account_calls);
    let app = axum::Router::new().route(
        "/accounts",
        axum::routing::post(move |body: String| {
            let seen = Arc::clone(&seen);
            let seed = seed.clone();
            async move {
                let reply = account_reply(&seed, &body);
                seen.lock().expect("the capture").push(body);
                (axum::http::StatusCode::OK, reply)
            }
        }),
    );
    let accounts_socket = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    let accounts_uri = format!(
        "http://{}",
        accounts_socket.local_addr().expect("the address")
    );
    tokio::spawn(async move {
        axum::serve(accounts_socket, app)
            .await
            .expect("the account service serves");
    });

    // The registry, seeded the way `main.rs` seeds it from the configuration.
    let mut seeded = Vec::new();
    for scene in case["manager_scenes"].as_array().expect("an array") {
        let endpoint: SocketAddr = scene["endpoint"]
            .as_str()
            .expect("an endpoint")
            .parse()
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        seeded.push(KnownRegion {
            name: scene["name"].as_str().expect("a name").to_owned(),
            id: scene["id"]
                .as_str()
                .expect("an id")
                .parse()
                .expect("an id uuid"),
            loc_x: scene["loc_x"].as_u64().expect("a loc") as u32,
            loc_y: scene["loc_y"].as_u64().expect("a loc") as u32,
            addr: endpoint.ip(),
            port: endpoint.port(),
            scope_id: scene["scope_id"]
                .as_str()
                .expect("a scope")
                .parse()
                .expect("a scope uuid"),
        });
    }

    // The estate store, at the migration the pin's own store carries. The
    // context owns the pool; the seeding and the assertions reach it through
    // the context.
    let db_path = root.join("estate.sqlite");
    std::fs::write(&db_path, []).unwrap_or_else(|error| panic!("{label}: {error}"));
    let connection = format!("Data Source={};Version=3", db_path.display());
    let pool = Pool::connect(Backend::Sqlite, &connection)
        .await
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    let context = Arc::new(CreateContext::new(
        SceneRegistry::new(seeded),
        Some(pool),
        accounts_uri,
        regions_dir.clone(),
        optional_config(case, "region_limit"),
        optional_config(case, "create_region_enable_voice"),
        optional_config(case, "create_region_public"),
        optional_config(case, "region_file_template"),
    ));
    // The handle the cleanup closes the pool through while the body owns
    // its own, and the case the body reads.
    let outcome_context = Arc::clone(&context);
    let case_owned = case.clone();
    let outcome = ferroan_testkit::caught(async move {
        let case = &case_owned;
        let store = context.estate.as_ref().expect("the store");
        let link_works = case["estate_seed"]["link_result"].as_bool().unwrap_or(true);
        for statement in SCHEMA {
            if !link_works && statement.contains("estate_map") {
                continue;
            }
            let sqlite = store.sqlite().expect("a SQLite pool");
            sqlx::query(statement)
                .execute(sqlite)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error}"));
        }
        // The ids the case's own call creates: seeding them would hand the call
        // the next id instead of the recorded one.
        let created_estates: Vec<u32> = case["estate_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|line| line.as_str())
            .filter_map(|line| line.strip_prefix("CreateNewEstate 0 -> "))
            .filter_map(|tail| tail.split(' ').next().and_then(|id| id.parse().ok()))
            .collect();
        if let Some(seed) = case.get("estate_seed") {
            for entry in seed["by_id"].as_array().expect("an array") {
                let estate_id = entry["id"].as_u64().expect("an estate id") as u32;
                if created_estates.contains(&estate_id) {
                    continue;
                }
                let owner = entry["owner"]
                    .as_str()
                    .expect("an owner")
                    .parse()
                    .expect("an owner uuid");
                seed_estate(
                    store,
                    estate_id,
                    entry["name"].as_str().expect("a name"),
                    owner,
                )
                .await;
            }
            if link_works {
                for entry in seed["by_region"].as_array().expect("an array") {
                    let region = entry["region"]
                        .as_str()
                        .expect("a region")
                        .parse()
                        .expect("a uuid");
                    let estate_id = entry["id"].as_u64().expect("an estate id") as u32;
                    ferroan_scene::link_region(store, region, estate_id)
                        .await
                        .unwrap_or_else(|error| panic!("{label}: {error}"));
                }
            }
        }

        let admin = RemoteAdmin::new(&settings_for(case))
            .unwrap_or_else(|error| panic!("{label}: {error}"))
            .with_create_context(Some(Arc::clone(&context)));
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        let url = format!("http://{}", socket.local_addr().expect("the address"));
        tokio::spawn(async move {
            axum::serve(
                socket,
                RemoteAdmin::router(Arc::new(admin))
                    .into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .expect("the listener serves");
        });

        let response = reqwest::Client::new()
            .post(&url)
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .body(request)
            .send()
            .await
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        assert_eq!(response.status().as_u16(), 200, "{label}: the status");
        let reply = response.bytes().await.expect("the reply body").to_vec();

        // The reply, byte for byte: the random branch's id is the only token a
        // run can differ in, and the shape node settles it.
        let generated = if case.get("random_uuid").is_some() {
            let text = String::from_utf8_lossy(&reply).into_owned();
            let id = region_id_of(&text);
            if let Some(id) = &id {
                assert_random_shape(&case["random_uuid"], id, &label);
            }
            id
        } else {
            None
        };
        let compared = match &generated {
            Some(id) => String::from_utf8_lossy(&reply).replace(id.as_str(), "<uuid>"),
            None => String::from_utf8_lossy(&reply).into_owned(),
        };
        let expected = unhex(case["reply_hex"].as_str().expect("hex bytes"));
        assert_eq!(
            compared.as_bytes(),
            expected.as_slice(),
            "{label}: the reply"
        );

        assert_side_effects(
            case,
            &label,
            &context,
            store,
            &account_calls,
            &regions_dir,
            &sibling_dir,
            generated.as_deref(),
        )
        .await;
    })
    .await;
    // Close the owning pool before the cleanup, on success and on the
    // unwind path alike: the runtime is still the test's own and drives
    // sqlx's connection tasks, and the guard's bounded removal then runs
    // with no handle open. `finish` proves the folder is gone, or re-raises
    // the body's own failure once it is.
    if let Some(estate) = outcome_context.estate.as_ref() {
        estate.closer().close().await;
    }
    dir.finish(outcome);
}

/// The recording's side effects: the registry entry, the files, the estate
/// rows and links the recorded calls leave, and the account calls the flow
/// made — same count, same order, same fields.
#[allow(clippy::too_many_arguments)]
async fn assert_side_effects(
    case: &Value,
    label: &str,
    context: &Arc<CreateContext>,
    store: &Pool,
    account_calls: &Arc<Mutex<Vec<String>>>,
    regions_dir: &Path,
    sibling_dir: &Path,
    generated: Option<&str>,
) {
    // The registry.
    if let Some(info) = case["created"]["region_info"].as_object() {
        let name = info["name"].as_str().expect("a name");
        let entry = context
            .registry
            .find_by_name(name)
            .unwrap_or_else(|| panic!("{label}: the created region joined the registry"));
        let expected_id = substitute(info["id"].as_str().expect("an id"), generated);
        if expected_id == "<uuid>" {
            // An error after the create leaves no id in the reply; the shape
            // the recording's node settles is what the entry can be checked
            // against.
            assert_random_shape(&case["random_uuid"], &entry.id.to_string(), label);
        } else {
            assert_eq!(
                entry.id.to_string(),
                expected_id,
                "{label}: the registry id"
            );
        }
        assert_eq!(
            entry.loc_x,
            info["loc_x"].as_u64().expect("a loc") as u32,
            "{label}: the x location"
        );
        assert_eq!(
            entry.loc_y,
            info["loc_y"].as_u64().expect("a loc") as u32,
            "{label}: the y location"
        );
        assert_eq!(
            entry.addr.to_string(),
            info["internal_address"].as_str().expect("an address"),
            "{label}: the address"
        );
        assert_eq!(
            u64::from(entry.port),
            info["internal_port"].as_u64().expect("a port"),
            "{label}: the port"
        );
    } else {
        // Nothing created: the registry holds exactly what it seeded.
        let scenes = case["manager_scenes"].as_array().expect("an array").len();
        assert_eq!(
            context.registry.count(),
            scenes,
            "{label}: the registry is unchanged"
        );
    }

    // The files.
    let expected_files: Vec<String> = case["created"]["files_in_dir"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|name| substitute(name.as_str().expect("a name"), generated))
        .collect();
    assert_eq!(
        list_files(regions_dir),
        expected_files,
        "{label}: the files in the regions directory"
    );
    if let Some(file) = case["created"]["file"].as_object() {
        let name = substitute(file["name"].as_str().expect("a name"), generated);
        // The token sits in the file's text, so the hex decodes first.
        let expected = substitute(
            &String::from_utf8_lossy(&unhex(file["bytes_hex"].as_str().expect("hex bytes"))),
            generated,
        )
        .into_bytes();
        let actual = std::fs::read(regions_dir.join(&name))
            .unwrap_or_else(|error| panic!("{label}: reading {name}: {error}"));
        assert_eq!(actual, expected, "{label}: the region file");
    }
    if let Some(files) = case["created"]["sibling_files"].as_array() {
        let expected: Vec<String> = files
            .iter()
            .map(|name| substitute(name.as_str().expect("a name"), generated))
            .collect();
        assert_eq!(
            list_files(sibling_dir),
            expected,
            "{label}: the sibling files"
        );
    }
    if let Some(file) = case["created"]["sibling_file"].as_object() {
        let name = substitute(file["name"].as_str().expect("a name"), generated);
        let expected = substitute(
            &String::from_utf8_lossy(&unhex(file["bytes_hex"].as_str().expect("hex bytes"))),
            generated,
        )
        .into_bytes();
        let actual = std::fs::read(sibling_dir.join(&name))
            .unwrap_or_else(|error| panic!("{label}: reading {name}: {error}"));
        assert_eq!(actual, expected, "{label}: the sibling file");
    }

    // The estate rows and links the recorded calls leave. The last store for
    // an id is the final state; a link that answered true is a map row.
    let mut stores: BTreeMap<u32, (String, Uuid, bool)> = BTreeMap::new();
    let mut links: Vec<(Uuid, u32)> = Vec::new();
    for line in case["estate_calls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line.as_str())
    {
        if let Some(rest) = line.strip_prefix("StoreEstateSettings ") {
            let id = field_after(rest, "id=");
            let name = field_between(rest, "name=", " owner=");
            let owner = field_between(rest, "owner=", " public=")
                .parse()
                .expect("an owner uuid");
            let public = rest.ends_with("public=True");
            stores.insert(
                id.parse().expect("an estate id"),
                (name.to_owned(), owner, public),
            );
        } else if let Some(rest) = line.strip_prefix("LinkRegion ") {
            let (region_part, tail) = rest.split_once(' ').expect("a region and an id");
            let (id_part, result) = tail.split_once(" -> ").expect("an id and a result");
            let estate_id: u32 = id_part.parse().expect("an estate id");
            if result == "True" {
                let region = if region_part == "<uuid>" {
                    // The drawn id: the reply's `region_id` member when the
                    // case answers success, else the registry entry the create
                    // left, which an error after the create still leaves.
                    let drawn: Option<String> = match generated {
                        Some(id) => Some(id.to_owned()),
                        None => case["created"]["region_info"]["name"]
                            .as_str()
                            .and_then(|name| context.registry.find_by_name(name))
                            .map(|entry| entry.id.to_string()),
                    };
                    drawn
                        .expect("the recorded link names the drawn id")
                        .parse()
                        .expect("a uuid")
                } else {
                    region_part.parse().expect("a uuid")
                };
                links.push((region, estate_id));
            }
        }
    }
    for (estate_id, (name, owner, public)) in stores {
        // The settings columns directly: the failed-link case runs without the
        // `estate_map` tables, and the by-id load reads the map for its
        // regions list.
        let row: Option<(Option<String>, Option<String>, Option<i64>)> = sqlx::query_as(
            "SELECT EstateName, EstateOwner, PublicAccess FROM estate_settings WHERE EstateID = ?1",
        )
        .bind(i64::from(estate_id))
        .fetch_optional(store.sqlite().expect("a SQLite pool"))
        .await
        .unwrap_or_else(|error| panic!("{label}: the estate read: {error}"));
        let (row_name, row_owner, row_public) =
            row.unwrap_or_else(|| panic!("{label}: estate {estate_id} is stored"));
        assert_eq!(
            row_name.as_deref(),
            Some(name.as_str()),
            "{label}: estate {estate_id} name"
        );
        assert_eq!(
            row_owner.and_then(|text| Uuid::parse_str(&text).ok()),
            Some(owner),
            "{label}: estate {estate_id} owner"
        );
        assert_eq!(
            row_public.map(|value| value != 0),
            Some(public),
            "{label}: estate {estate_id} public access"
        );
    }
    if case["estate_seed"]["link_result"].as_bool().unwrap_or(true) {
        for (region, estate_id) in links {
            let row = ferroan_scene::load_estate(store, region)
                .await
                .expect("the estate load")
                .unwrap_or_else(|| panic!("{label}: the link for {region} is stored"));
            assert_eq!(
                row.estate_id, estate_id,
                "{label}: the linked estate of {region}"
            );
        }
    }

    // The account calls: same count, same order, same fields.
    let recorded: Vec<&str> = case["account_calls"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|line| line.as_str().expect("a call"))
        .collect();
    let captured = account_calls.lock().expect("the capture");
    assert_eq!(
        captured.len(),
        recorded.len(),
        "{label}: the account call count"
    );
    for (body, line) in captured.iter().zip(&recorded) {
        let fields = form_fields(body);
        let field = |name: &str| {
            fields
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        assert_eq!(field("METHOD"), "getaccount", "{label}: the method");
        assert_eq!(
            field("ScopeID"),
            field_between(line, "scope=", " ->"),
            "{label}: the scope of {line}"
        );
        if let Some(rest) = line.strip_prefix("GetUserAccount id=") {
            assert_eq!(
                field("UserID"),
                &rest[..rest.find(' ').expect("a space")],
                "{label}: the id of {line}"
            );
        } else if let Some(rest) = line.strip_prefix("GetUserAccount name=") {
            let names = &rest[..rest.find(" scope=").expect("a scope")];
            let mut parts = names.split(' ');
            assert_eq!(
                field("FirstName"),
                parts.next().expect("a first name"),
                "{label}: {line}"
            );
            assert_eq!(
                field("LastName"),
                parts.next().expect("a last name"),
                "{label}: {line}"
            );
        } else {
            panic!("{label}: an unrecorded account call shape: {line}");
        }
    }
}

/// The text of a `key=value` field up to the next space.
fn field_after<'a>(text: &'a str, start: &str) -> &'a str {
    let at = text
        .find(start)
        .unwrap_or_else(|| panic!("a {start} field in {text:?}"))
        + start.len();
    let stop = text[at..].find(' ').unwrap_or(text.len() - at);
    &text[at..at + stop]
}

/// The text between `start` (exclusive of the marker) and the next marker.
fn field_between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let at = text
        .find(start)
        .unwrap_or_else(|| panic!("a {start} field in {text:?}"))
        + start.len();
    let stop = text[at..].find(end).unwrap_or(text.len() - at);
    &text[at..at + stop]
}
