// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the pinned `POST /grid` observations.
//!
//! `cargo xtask grid service-generate` records the pinned `GridService` and
//! `GridServerPostHandler` on a loopback server over the Null provider and
//! over MySQL into `fixtures/grid/service.json` and `service-mysql.json`.
//! These tests replay the recorded steps — the seed rows through the store the
//! service holds, the POST bodies through the Rust handler on its router, the
//! console commands through [`run_console_command`] on the same service, and
//! each `NAME` form through [`RegionUri::parse`] field by field — and compare
//! the status, the content type, the reply bytes, the console output lines and
//! the parsed fields. The fixture carries the realm and the behavior keys the
//! run used, the ini dump the extra features were built from and the six
//! console registrations the pin's constructor made, so the settings and the
//! command table come from the recording and cannot drift beside it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, header};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_http::MAX_QUERY_BYTES;
use ferroan_services::grid::{
    COMMANDS, FAILURE_XML, GridHttp, GridService, GridSettings, RegionUri, SystemClock,
    run_console_command,
};
use ferroan_services::regions::{MySqlRegionData, NullRegionData, RegionData, RegionStore};
use serde_json::Value;
use tower::ServiceExt;
use uuid::Uuid;

/// The realm the MySQL fixture uses. The pin's migration names `regions` and
/// the fixture's table follows it once; both sides then read only this one, so
/// the shared `regions` table of the cross-read stays untouched.
const REALM: &str = "grid_service";

fn fixture(file: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/grid")
        .join(file);
    let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    assert_eq!(value["suite"].as_str(), Some("grid"));
    value
}

/// The settings the recorded run used, read from the fixture.
fn settings(fixture: &Value) -> GridSettings {
    let config = &fixture["config"];
    GridSettings {
        delete_on_unregister: config["DeleteOnUnregister"].as_str().unwrap() == "true",
        allow_duplicate_names: config["AllowDuplicateNames"].as_str().unwrap() == "true",
        default_region_flags: config["DefaultRegionFlags"].as_str().unwrap().to_owned(),
        region_flags: config
            .as_object()
            .unwrap()
            .iter()
            .filter(|(key, _)| key.starts_with("Region_"))
            .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_owned()))
            .collect(),
        suppress_console_commands: config["SuppressConsoleCommands"]
            .as_str()
            .unwrap_or("false")
            == "true",
        // The recorded run's config carries no `AllowHypergridMapSearch`, so
        // the pin's own default at `GridService.cs` 55 stands: a host-bearing
        // URI in the recorded cases answers as a non-local host with the map
        // search off.
        allow_hypergrid_map_search: config["AllowHypergridMapSearch"]
            .as_str()
            .unwrap_or("false")
            == "true",
    }
}

/// The fixture's lowercase hex, back to bytes.
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("a hex pair")
        })
        .collect()
}

/// The bytes the pin recorded for one step of a fixture.
fn recorded_reply(fixture: &Value, label: &str) -> Vec<u8> {
    for step in fixture["steps"].as_array().unwrap() {
        if step["label"].as_str() == Some(label) {
            return unhex(step["reply"].as_str().unwrap());
        }
    }
    panic!("the fixture has no step {label:?}");
}

#[tokio::test]
async fn null_grid_service_matches_the_pin() {
    let fixture = fixture("service.json");
    assert_eq!(fixture["backend"].as_str(), Some("null"));
    let store: Arc<dyn RegionStore> = Arc::new(NullRegionData::local());
    let http = service_http(&store, &fixture);
    replay(&store, None, "null", &http, &fixture).await;
}

/// The handler the replay posts to: the service and its settings come from
/// the fixture, so the replay drives the same configuration the pin ran with.
fn service_http(store: &Arc<dyn RegionStore>, fixture: &Value) -> GridHttp {
    let service = GridService::<dyn RegionStore, SystemClock>::new(
        Arc::clone(store),
        Arc::new(SystemClock),
        settings(fixture),
        // The extra features come from the `[LoginService]` and section reads
        // of the recorded run; the `get_grid_extra_features` step below reads
        // them back through the same builder the opener uses.
        extra_features_from_fixture(fixture),
    );
    GridHttp::new(Arc::new(service), true)
}

/// The extra-features pairs the recorded run built: the fixture's `ini` dump
/// through [`ferroan_services::grid::extra_features`], the same builder
/// `GridHttp::open` runs, so the replay cannot drift from the recording.
fn extra_features_from_fixture(fixture: &Value) -> Vec<(String, String)> {
    let mut config = Config::default();
    for entry in fixture["ini"].as_array().unwrap() {
        let section = entry[0].as_str().unwrap();
        let key = entry[1].as_str().unwrap();
        let value = entry[2].as_str().unwrap();
        config.set(section, key, value);
    }
    ferroan_services::grid::extra_features(&config)
}

#[tokio::test]
async fn mysql_grid_service_matches_the_pin() {
    let Ok(ado) = std::env::var("FERROAN_REGIONS_ADO_MYSQL") else {
        eprintln!("FERROAN_REGIONS_ADO_MYSQL unset; MySQL grid comparison skipped");
        return;
    };
    let fixture = fixture("service-mysql.json");
    assert_eq!(fixture["backend"].as_str(), Some("mysql"));
    assert_eq!(fixture["realm"].as_str(), Some(REALM));
    let connection = ferroan_connection(&ado);
    let pool = Pool::connect(Backend::Mysql, &connection).await.unwrap();
    let mysql = pool.mysql().expect("a MySQL pool").clone();
    let store: Arc<dyn RegionStore> =
        Arc::new(MySqlRegionData::new(mysql, REALM).expect("the regions store"));
    let http = service_http(&store, &fixture);
    replay(&store, Some(&pool), "mysql", &http, &fixture).await;
}

/// Ferroan refuses `Pooling` and `Maximum Pool Size`; the C# oracle keeps them.
fn ferroan_connection(ado: &str) -> String {
    ado.split(';')
        .filter(|part| {
            let key = part
                .split_once('=')
                .map(|(name, _)| name)
                .unwrap_or(part)
                .trim()
                .to_ascii_lowercase()
                .replace(' ', "");
            key != "pooling" && key != "maximumpoolsize" && !part.trim().is_empty()
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// The console command registrations the recorded run made, compared against
/// [`COMMANDS`] entry by entry, in registration order: the words, the module,
/// the shared flag and the three help strings the pin's `AddCommand` calls
/// carry (`GridService.cs` 92–135). The help XML is rebuilt from the recorded
/// fields, so the table the build registers is pinned by the capture rather
/// than typed twice; the console arm below resolves through this same table.
fn assert_command_registrations(fixture: &Value) {
    let recorded = fixture["consoleCommands"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture records no console commands"));
    assert_eq!(
        recorded.len(),
        COMMANDS.len(),
        "the recording carries {} console registrations, the build {}",
        recorded.len(),
        COMMANDS.len()
    );
    for (index, (entry, command)) in recorded.iter().zip(COMMANDS).enumerate() {
        let label = entry["command"].as_str().unwrap();
        let words: Vec<&str> = label.split(' ').collect();
        assert!(
            command.words.iter().copied().eq(words.iter().copied()),
            "registration {index}: the pin registered {words:?}, the build carries {:?}",
            command.words
        );
        let expected = registration_help_xml(
            entry["module"].as_str().unwrap(),
            entry["shared"].as_bool().unwrap(),
            &words,
            entry["help"].as_str().unwrap(),
            entry["longHelp"].as_str().unwrap(),
            entry["description"].as_str().unwrap(),
        );
        assert_eq!(
            command.help_xml, expected,
            "registration {index} ({label:?}): the help XML"
        );
    }
}

/// The help XML the pin's console renders for one registration, rebuilt from
/// the recorded fields: one `<Level Name="word">` per command word, the
/// `<Command>` at the innermost carrying `Module`, `Shared` — the C# boolean's
/// `True`/`False` — `HelpText`, `LongHelp` and `Description` in that order
/// (`CommandConsole.cs` 556–584). The words are the identifiers the pin
/// spells in `AddCommand`, so no `Name` attribute carries anything to escape.
fn registration_help_xml(
    module: &str,
    shared: bool,
    words: &[&str],
    help: &str,
    long_help: &str,
    description: &str,
) -> String {
    let mut xml = String::new();
    for word in words {
        xml.push_str("<Level Name=\"");
        xml.push_str(word);
        xml.push_str("\">");
    }
    xml.push_str("<Command>");
    for (name, text) in [
        ("Module", module),
        ("Shared", if shared { "True" } else { "False" }),
        ("HelpText", help),
        ("LongHelp", long_help),
        ("Description", description),
    ] {
        xml.push('<');
        xml.push_str(name);
        xml.push('>');
        xml.push_str(&xml_text(text));
        xml.push_str("</");
        xml.push_str(name);
        xml.push('>');
    }
    xml.push_str("</Command>");
    for _ in words {
        xml.push_str("</Level>");
    }
    xml
}

/// `XmlDocument.CreateTextNode`'s text-node escaping: `&`, `<` and `>`, and
/// nothing else — a quote in text is not an attribute delimiter.
fn xml_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

async fn replay(
    store: &Arc<dyn RegionStore>,
    pool: Option<&Pool>,
    backend: &str,
    http: &GridHttp,
    fixture: &Value,
) {
    let router = http.clone().into_router();
    // The boundary the row names is `IsValid`, and not a throw: the pin's
    // `Parse` carries no `throw` and every window read clamps
    // (`region_uri.rs`), so `refused` is expected to stay at zero and a
    // fixture of only accepted names would pass every assertion below while
    // proving nothing about the refusals. `valid` and `invalid` have to be
    // non-zero for the parse to be compared both ways.
    let mut forms = 0usize;
    let mut accepted = 0usize;
    let mut refused = 0usize;
    let mut invalid = 0usize;
    let mut lookups = 0usize;
    let mut console_steps = 0usize;
    let mut throws = 0usize;
    // The table the console arm resolves through comes from the recording,
    // compared before any step runs.
    assert_command_registrations(fixture);
    for step in fixture["steps"].as_array().unwrap() {
        let label = step["label"].as_str().unwrap();
        match step["kind"].as_str().unwrap() {
            "sql" => {
                assert_eq!(backend, "mysql", "{label}: a SQL step on {backend}");
                let pool = pool.expect("a pool for the SQL step");
                sqlx::query(step["sql"].as_str().unwrap())
                    .execute(pool.mysql().expect("a MySQL pool"))
                    .await
                    .unwrap_or_else(|error| {
                        panic!("{label}: the recorded statement failed: {error}")
                    });
            }
            "seed" => {
                let row = RegionData::new(
                    Uuid::parse_str(step["id"].as_str().unwrap()).unwrap(),
                    Uuid::parse_str(step["scope"].as_str().unwrap()).unwrap(),
                    step["name"].as_str().unwrap().to_owned(),
                    step["x"].as_i64().unwrap() as i32,
                    step["y"].as_i64().unwrap() as i32,
                    step["sizeX"].as_i64().unwrap() as i32,
                    step["sizeY"].as_i64().unwrap() as i32,
                    step["data"]
                        .as_object()
                        .unwrap()
                        .iter()
                        .map(|(key, value)| (key.clone(), value.as_str().map(str::to_owned)))
                        .collect::<BTreeMap<_, _>>(),
                );
                let result = store.store(Arc::new(row)).await;
                match &step["result"] {
                    Value::Bool(want) => {
                        let got = result
                            .unwrap_or_else(|error| panic!("{label}: the seed failed: {error}"));
                        assert_eq!(got, *want, "{label}: the seed answered {got}");
                    }
                    // The pin's store threw for this row — the bad flags cell
                    // the int column refuses. The Rust store must fail too;
                    // its error is its own, not the pin's exception name.
                    Value::String(threw) => {
                        assert!(
                            result.is_err(),
                            "{label}: the pin threw {threw} and the Rust seed succeeded"
                        );
                    }
                    other => panic!("{label}: unexpected seed result {other}"),
                }
            }
            "post" => {
                let mut request = Request::post("/grid")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
                if step["shard"].as_bool().unwrap() {
                    request = request.header("X-SecondLife-Shard", "fixture");
                }
                let response = router
                    .clone()
                    .oneshot(
                        request
                            .body(Body::from(step["body"].as_str().unwrap().to_owned()))
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    response.status().as_u16() as u64,
                    step["status"].as_u64().unwrap(),
                    "{label}"
                );
                assert_eq!(
                    response.headers()[header::CONTENT_TYPE],
                    step["contentType"].as_str().unwrap(),
                    "{label}"
                );
                let bytes = to_bytes(response.into_body(), MAX_QUERY_BYTES)
                    .await
                    .unwrap();
                let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
                assert_eq!(hex, step["reply"].as_str().unwrap(), "{label}");
                if step["body"].as_str().unwrap().contains("by_name") {
                    lookups += 1;
                }
            }
            "uri" => {
                forms += 1;
                let name = step["name"].as_str().unwrap();
                match RegionUri::parse(name) {
                    Err(fault) => {
                        refused += 1;
                        let threw = step["threw"].as_str().unwrap_or_else(|| {
                            panic!(
                                "{label}: the pin parsed {name:?} and the Rust parse refused it: {fault}"
                            )
                        });
                        // The oracle records `error.GetType().Name`
                        // (`tools/grid-oracle/ServiceMode.cs` 235), so the value
                        // is a concrete type such as `ArgumentException`, and no
                        // BCL exception type is named `Exception*`: the prefix
                        // this arm used to require could not match a correctly
                        // recorded pin exception, so a form that threw would have
                        // failed the replay against a right answer. What the step
                        // records is that the pin threw and named the type — the
                        // shape the seed arm above reads — and the agreement under
                        // test is the refusal itself, which the unwrap above
                        // already enforces by panicking when the pin parsed the
                        // form and this side refused it. No recorded `uri` form
                        // throws today, so the arm is unreachable from the
                        // committed fixture; the correction is for the next
                        // regeneration that records one.
                        assert!(
                            !threw.is_empty(),
                            "{label}: the pin recorded an empty throw name for {name:?} and the Rust parse refused it: {fault}"
                        );
                    }
                    Ok(uri) => {
                        accepted += 1;
                        assert!(
                            step["threw"].is_null(),
                            "{label}: the pin threw {} for {name:?} and the Rust parse answered",
                            step["threw"]
                        );
                        let is_valid = uri.is_valid();
                        assert_eq!(
                            is_valid,
                            step["valid"].as_bool().unwrap(),
                            "{label}: {name:?} is valid"
                        );
                        if !is_valid {
                            invalid += 1;
                        }
                        assert_eq!(
                            uri.flags,
                            step["flags"].as_u64().unwrap() as u32,
                            "{label}: {name:?} flags"
                        );
                        assert_eq!(
                            uri.schema,
                            step["schema"].as_str().unwrap(),
                            "{label}: {name:?} schema"
                        );
                        assert_eq!(
                            uri.host,
                            step["host"].as_str().unwrap(),
                            "{label}: {name:?} host"
                        );
                        assert_eq!(
                            uri.port,
                            step["port"].as_i64().unwrap() as i32,
                            "{label}: {name:?} port"
                        );
                        assert_eq!(
                            uri.region_name,
                            step["regionName"].as_str().unwrap(),
                            "{label}: {name:?} region name"
                        );
                        assert_eq!(
                            uri.username,
                            step["username"].as_str().unwrap(),
                            "{label}: {name:?} username"
                        );
                        for (field, got, want) in [
                            ("x", uri.x, step["x"].as_i64().unwrap() as i32),
                            ("y", uri.y, step["y"].as_i64().unwrap() as i32),
                            ("z", uri.z, step["z"].as_i64().unwrap() as i32),
                        ] {
                            assert_eq!(got, want, "{label}: {name:?} {field}");
                        }
                        assert_eq!(
                            uri.host_url(),
                            step["hostUrl"].as_str().unwrap(),
                            "{label}: {name:?} host url"
                        );
                        assert_eq!(
                            uri.region_host_port_space_name(),
                            step["regionHostPortSpaceName"].as_str().unwrap(),
                            "{label}: {name:?} space name"
                        );
                        assert_eq!(
                            uri.is_local_grid(),
                            step["isLocalGrid"].as_bool().unwrap(),
                            "{label}: {name:?} is local"
                        );
                    }
                }
            }
            "console" => {
                console_steps += 1;
                let words: Vec<&str> = step["cmd"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|word| word.as_str().unwrap())
                    .collect();
                // The command is the registration whose words spell the head of
                // the array, as `CommandConsole.Resolve` resolves it; the
                // handler receives the words behind them, which is what
                // `ferroan-log` hands the closure.
                let entry = COMMANDS
                    .iter()
                    .find(|entry| {
                        words.len() >= entry.words.len()
                            && entry
                                .words
                                .iter()
                                .enumerate()
                                .all(|(index, word)| *word == words[index])
                    })
                    .unwrap_or_else(|| panic!("{label}: no registered command spells {words:?}"));
                let output =
                    run_console_command(entry.command, http.service(), &words[entry.words.len()..])
                        .await;
                let want: Vec<&str> = step["outputs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|line| line.as_str().unwrap())
                    .collect();
                assert_eq!(output, want, "{label}: the console output");
                if let Some(threw) = step["threw"].as_str() {
                    // The pin's handler threw and the exception escaped the
                    // console dispatcher; Ferroan's closure cannot throw, logs
                    // the failure and answers the rows written before it — the
                    // list compared above. D242 records the type names the pin
                    // threw — the five `Convert.ToInt32` refusals of rows the
                    // Null provider keeps and MySQL refuses
                    // (`KeyNotFoundException`), and the MySQL run's URI-less
                    // row (`NullReferenceException`) — and the comparison below
                    // pins the fixture's throws to those names, so a
                    // regeneration that changed the exception shape turns this
                    // arm red instead of silently re-recording the decision.
                    let expected = match backend {
                        "null" => "KeyNotFoundException",
                        "mysql" => "NullReferenceException",
                        other => panic!("{label}: unknown backend {other}"),
                    };
                    assert_eq!(threw, expected, "{label}: the pin's throw type");
                    throws += 1;
                }
            }
            other => panic!("{label}: unknown step kind {other}"),
        }
    }
    assert!(
        forms > 0 && invalid > 0 && accepted > invalid,
        "the fixture recorded {forms} name forms, {accepted} the pin answered a URI for \
         ({invalid} of them invalid) and {refused} threw"
    );
    assert!(lookups > 0, "the fixture recorded no name-lookup POST step");
    assert!(
        console_steps > 0 && throws > 0,
        "the fixture recorded {console_steps} console steps, {throws} of them past a pin \
         exception"
    );
}

/// `http.query-bytes`: a request body past the cap is refused before the
/// handler reads a field of it, on the Null provider, which needs no container.
/// The pin's handler has no cap and answers the Failure document for a body it
/// cannot parse, so this bound is Ferroan's own and `docs/LIMITS.md` lists it.
/// The two assertions cover two defects: with no cap the body is read and the
/// parser refuses it, which answers Failure with 200, and with the cap and no
/// refusal the status is 413 while no limit id reports, which `docs/LIMITS.md`
/// promises for every bound.
#[tokio::test]
async fn a_grid_body_past_the_query_limit_is_refused() {
    let http = GridHttp::open(&null_config(false)).await.unwrap();
    let body = "x".repeat(MAX_QUERY_BYTES + 1);
    let response = http
        .into_router()
        .oneshot(Request::post("/grid").body(Body::from(body)).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    assert!(
        refused(ferroan_diag::HTTP_QUERY_BYTES),
        "http.query-bytes reported the refusal, and the handler did not read the body"
    );
}

/// The `SuppressConsoleCommands` gate's true arm: the opener builds the
/// service with empty extra features — the pin skips `SetExtraServiceURLs`
/// inside the same guard that skips the six registrations (`GridService.cs`
/// 137–138 over the block at 92–135, the one key the two share) — and the
/// settings carry the key to the console registration gate in the robust
/// process. No fixture sets the key, so the recorded replays only ever see
/// the false arm. The config carries the one section the builder needs
/// (`[LoginService]` present, or `extra_features` answers nothing and the
/// gate would be invisible), and the unsuppressed open beside it answers the
/// pairs the skipped call would have written, so the two arms differ only in
/// the key. An unparsable value refuses the open the way the pin's
/// `GetBoolean` throws on the one it cannot answer.
#[tokio::test]
async fn the_suppressed_console_key_empties_the_extra_features() {
    let mut suppressed = null_config(false);
    suppressed.set("LoginService", "SearchURL", "http://search.example.com/");
    suppressed.set("GridService", "SuppressConsoleCommands", "true");
    let http = GridHttp::open(&suppressed).await.unwrap();
    assert!(
        http.service().settings().suppress_console_commands,
        "the key reaches the settings the registration gate reads"
    );
    assert!(
        http.service().get_extra_features().is_empty(),
        "the suppressed open answers no extra features"
    );

    // The same config without the key: the builder runs and answers the pairs
    // the pin's `SetExtraServiceURLs` writes — SearchURL's, then ExportSupported
    // with the pin's own default (203, the one unconditional key).
    suppressed.set("GridService", "SuppressConsoleCommands", "false");
    let open = GridHttp::open(&suppressed).await.unwrap();
    assert_eq!(
        open.service().get_extra_features(),
        &[
            (
                "search-server-url".to_owned(),
                "http://search.example.com/".to_owned()
            ),
            ("ExportSupported".to_owned(), "true".to_owned()),
        ][..],
        "the unsuppressed open answers the pairs the skipped call writes"
    );

    let mut invalid = null_config(false);
    invalid.set("GridService", "SuppressConsoleCommands", "maybe");
    assert!(
        GridHttp::open(&invalid).await.is_err(),
        "an invalid boolean refuses the open, as the pin's GetBoolean throws"
    );
}

/// `grid.name-bytes` and `grid.search-max`, the two bounds the name lookups
/// carry that the pin does not. The pin answers both — `MAX=1025` recorded a
/// row in the first run of `service-generate` — so neither has a step in the
/// fixture, and these two refusals are checked here with their readouts, the
/// way the body bound above is. The counter is a delta around this test's own
/// requests rather than a presence check: both ids are process-wide and the two
/// assertions share one process with every other test in the binary.
#[tokio::test]
async fn the_name_and_max_bounds_refuse_and_report() {
    let http = GridHttp::open(&null_config(false)).await.unwrap();
    let router = http.into_router();

    let name_before = limit_hits(ferroan_diag::GRID_NAME_BYTES);
    let max_before = limit_hits(ferroan_diag::GRID_SEARCH_MAX);

    // One byte past `MAXIMUM_NAME_BYTES`, 8 KiB.
    let response = router
        .clone()
        .oneshot(
            Request::post("/grid")
                .body(Body::from(format!(
                    "METHOD=get_region_by_name&NAME={}",
                    "a".repeat(8 * 1024 + 1)
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        200,
        "the refusal is a document, not a status"
    );
    let bytes = to_bytes(response.into_body(), MAX_QUERY_BYTES)
        .await
        .unwrap();
    assert_eq!(bytes, FAILURE_XML, "a NAME past the bound");

    // One past `MAXIMUM_SEARCH_RESULTS`, 1,024.
    let response = router
        .clone()
        .oneshot(
            Request::post("/grid")
                .body(Body::from(
                    "METHOD=get_regions_by_name&NAME=Ferroan&MAX=1025",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        200,
        "the refusal is a document, not a status"
    );
    let bytes = to_bytes(response.into_body(), MAX_QUERY_BYTES)
        .await
        .unwrap();
    assert_eq!(bytes, FAILURE_XML, "a MAX past the bound");

    assert_eq!(
        limit_hits(ferroan_diag::GRID_NAME_BYTES),
        name_before + 1,
        "grid.name-bytes reported exactly this test's one refusal"
    );
    assert_eq!(
        limit_hits(ferroan_diag::GRID_SEARCH_MAX),
        max_before + 1,
        "grid.search-max reported exactly this test's one refusal"
    );
}

/// `grid.range-area`, the bound the `get_region_range` box carries that the
/// pin does not: `GetRegionRange` (`GridService.cs` 726–739) reads any four
/// `Int32` coordinates and answers a world box, so the refusal has no step in
/// the fixture, and it is checked here with its readout the way the name and
/// max bounds above are. The coordinates are literals — 1024 by 1024 cells is
/// the last box that answers and one cell wider on x is the first refusal — so
/// the bound's own constant cannot move with this test. The store is the empty
/// local one `GridHttp::open` builds for `!static`, which answers the passing
/// box with the null document rather than a failure.
#[tokio::test]
async fn the_range_area_bound_refuses_and_reports() {
    let http = GridHttp::open(&null_config(false)).await.unwrap();
    let router = http.into_router();
    let before = limit_hits(ferroan_diag::GRID_RANGE_AREA);

    // One cell past the bound on x: 1,049,600 cells.
    let response = router
        .clone()
        .oneshot(
            Request::post("/grid")
                .body(Body::from(
                    "METHOD=get_region_range&XMIN=0&XMAX=262144&YMIN=0&YMAX=261888",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        200,
        "the refusal is a document, not a status"
    );
    let bytes = to_bytes(response.into_body(), MAX_QUERY_BYTES)
        .await
        .unwrap();
    assert_eq!(bytes, FAILURE_XML, "a box one cell past the area bound");

    // The world box: the two extents alone reach 2^32 and the i64 area is
    // far past the bound; the refusal is the same and nothing overflows.
    let response = router
        .clone()
        .oneshot(
            Request::post("/grid")
                .body(Body::from(
                    "METHOD=get_region_range&XMIN=-2147483648&XMAX=2147483647&YMIN=-2147483648&YMAX=2147483647",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = to_bytes(response.into_body(), MAX_QUERY_BYTES)
        .await
        .unwrap();
    assert_eq!(bytes, FAILURE_XML, "the world box");

    // The last box inside the bound answers — from the empty local store, the
    // null document, and not the refusal.
    let response = router
        .oneshot(
            Request::post("/grid")
                .body(Body::from(
                    "METHOD=get_region_range&XMIN=0&XMAX=261888&YMIN=0&YMAX=261888",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = to_bytes(response.into_body(), MAX_QUERY_BYTES)
        .await
        .unwrap();
    assert_ne!(bytes, FAILURE_XML, "1024 by 1024 cells is inside the bound");

    assert_eq!(
        limit_hits(ferroan_diag::GRID_RANGE_AREA),
        before + 2,
        "grid.range-area reported exactly this test's two refusals"
    );
}

/// The refusal count of one limit id, read out of the metrics render and zero
/// when the id has not been hit.
fn limit_hits(id: &str) -> u64 {
    let line = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}}");
    ferroan_diag::metrics()
        .lines()
        .find(|entry| entry.starts_with(&line))
        .and_then(|entry| entry.rsplit(' ').next())
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}

/// `AllowllHTTPRequestIn` in the section, which is where `ServiceAuth.Create`
/// reads it after `[Network]`: the shard header is served instead of refused.
/// The fixture's "shard refused" step covers the other answer, the default.
#[tokio::test]
async fn a_script_header_is_served_when_the_section_allows_it() {
    let mut config = null_config(false);
    config.set("GridService", "AllowllHTTPRequestIn", "true");
    let http = GridHttp::open(&config).await.unwrap();
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/grid")
                .header("X-SecondLife-Shard", "fixture")
                .body(Body::from(
                    "METHOD=get_neighbours&REGIONID=dddddddd-dddd-4000-8000-0000000000f0",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    // The pin's reply to this very request, recorded against a store whose
    // contents cannot change it: serving the header must produce the served
    // document and not the Failure one, and a substring check cannot tell the
    // two apart because both carry `<ServerResponse>`.
    assert_eq!(
        body,
        recorded_reply(&fixture("service.json"), "neighbours of nobody"),
        "the allowed shard header is served the pin's reply, not a Failure"
    );
}

fn null_config(allow_shard: bool) -> Config {
    let mut config = Config::default();
    config.set(
        "GridService",
        "LocalServiceModule",
        "OpenSim.Services.GridService.dll:GridService",
    );
    config.set("GridService", "StorageProvider", "OpenSim.Data.Null.dll");
    config.set("GridService", "ConnectionString", "!static");
    if allow_shard {
        config.set("GridService", "AllowllHTTPRequestIn", "true");
    }
    config
}

/// One limit id's readout counter, as `docs/LIMITS.md` promises for every
/// bound.
fn refused(id: &str) -> bool {
    ferroan_diag::metrics().contains(&format!(
        "ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}}"
    ))
}
