// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q36b: `LLLoginService`'s constructor, its admission, its `SetLevel` and
//! its three console commands, against the flow recordings.
//!
//! Every comparison here is against a file `cargo xtask login flow generate`
//! wrote by constructing the pin's real `LLLoginService` at
//! OpenSim-NGC/OpenSim-Tranquillity @
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` with six `DispatchProxy`
//! recorders over its protected fields (`fixtures/login/flow`); none is
//! against a Ferroan round trip. The recordings carry the pin's outputs
//! *and* the inputs its stubs were configured with, so each case below
//! feeds Ferroan the same inputs and compares only its outputs.
//!
//! The row's admission stops at `LLLoginService.cs` 522, where the pin's
//! does not: the inventory gate (524–533), the skeleton fetch (539–546) and
//! the presence `LoginAgent` (548–562) are P1.13c's. The recording runs
//! past that line, so a case whose recorded sequence reaches
//! `IInventoryService` is one the pin answered *after* 522 — Ferroan
//! answers [`Admitted`] there and its call sequence is compared against
//! the recording's prefix. That is the boundary the row names, checked
//! rather than assumed: the prefix ends at the last call the row ports,
//! and no case is compared against a shorter one.
//!
//! The god-kill is the one send the recording captures from the wire, so
//! `god-kill-request.xml` is the pin's own body and is compared member by
//! member, tag included.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ferroan_config::Config;
use ferroan_services::login::{
    AccountRow, Admission, AuthToken, FailedLoginResponse, Failure, GodKillOutcome as Outcome,
    GodKillSender, GridUserInfoRow, LLLoginService, LoginFuture, LoginRequest, LoginStores,
    RegionRow, Session, god_kill, god_kill_body, god_kill_fields, startup,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

// The fixtures.

fn flow_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/login/flow")
}

fn recording(name: &str) -> serde_json::Value {
    let path = flow_root().join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} cannot be read: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is not JSON: {error}"))
}

fn cases(name: &str) -> Vec<serde_json::Value> {
    let document = recording(name);
    let revision = document["revision"]
        .as_str()
        .unwrap_or_else(|| panic!("{name} carries no revision"));
    assert_eq!(
        revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "{name} was recorded at another pin"
    );
    document["cases"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("{name} carries no cases"))
}

fn text_of(value: &serde_json::Value, key: &str) -> String {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("no {key} in the recording"))
        .to_string()
}

/// One recorded field as the text Ferroan holds it. The recording renders a
/// boolean as a JSON boolean and every other field as a string, a null as
/// the string "null" for the two compiled patterns and as JSON null for
/// `m_messageKey`.
fn field_text(value: &serde_json::Value, name: &str, id: &str) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Bool(flag) => flag.to_string(),
        serde_json::Value::Number(number) => number.to_string(),
        // The pin's `m_messageKey` is null when [Messaging] holds no key
        // (LLLoginService.cs 233–235); Ferroan holds the empty string, which
        // is what "no key" means to a sender that omits the member.
        serde_json::Value::Null => String::new(),
        other => panic!("{id}: {name} is recorded as {other}, which is not a field"),
    }
}

fn uuid_of(value: &serde_json::Value, key: &str) -> Uuid {
    Uuid::parse_str(&text_of(value, key))
        .unwrap_or_else(|error| panic!("{key} is not a UUID: {error}"))
}

/// The request one recorded case drove, as the connector built it.
fn request_of(case: &serde_json::Value) -> LoginRequest {
    let request = &case["request"];
    let peer: SocketAddr = request["client_ip"]
        .as_str()
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| panic!("client_ip is not a socket address"));
    LoginRequest {
        first: text_of(request, "first_name"),
        last: text_of(request, "last_name"),
        passwd: text_of(request, "passwd"),
        start_location: text_of(request, "start"),
        scope_id: uuid_of(request, "scope_id"),
        client_version: text_of(request, "client_version"),
        channel: text_of(request, "channel"),
        mac: text_of(request, "mac"),
        id0: text_of(request, "id0"),
        // The oracle drives one address, so the socket and its address are
        // the same value here; `Appended` adds nothing to it.
        client_ip: peer,
        viewer_source: peer.ip(),
    }
}

/// The pin's recorded call, with the one marker Ferroan's store cannot
/// reproduce: `IAuthenticationService` declares `Authenticate` twice
/// (67 and 68) and [`LoginStores::authenticate`] is the four-argument one,
/// so the `out realID=` the pin's overload carries out is stripped from the
/// recording and its presence asserted separately.
fn comparable(call: &str) -> String {
    match call.find(", out realID=") {
        Some(at) => format!("{})", &call[..at]),
        None => call.to_string(),
    }
}

fn recorded_out_marker(call: &str) -> bool {
    call.contains(", out realID=")
}

// The store: the recording's stubs, answering what the case configured and
// rendering the signature the recording carries.

struct Store {
    calls: Mutex<Vec<String>>,
    account: Option<AccountRow>,
    refuses: bool,
    token: AuthToken,
    grid_user: Option<GridUserInfoRow>,
    region: Option<RegionRow>,
    sessions: Vec<Session>,
}

impl Store {
    fn from_case(case: &serde_json::Value, server_uri: String) -> Self {
        let stubs = &case["stubs"];
        let account = &stubs["account"];
        let refuses = account["refuses"].as_bool().unwrap_or(false);
        let found = account["found"].as_bool().unwrap_or(false);
        let auth = &stubs["auth"];
        let grid_user = &stubs["grid_user"];
        let region = &stubs["region"];
        Self {
            calls: Mutex::new(Vec::new()),
            account: found.then(|| AccountRow {
                principal_id: uuid_of(account, "principal"),
                scope_id: uuid_of(account, "scope"),
                user_level: account["level"].as_i64().unwrap_or_default() as i32,
            }),
            refuses,
            token: AuthToken {
                token: text_of(auth, "token"),
                real_id: uuid_of(auth, "real_id"),
            },
            // The recording carries `null: true` and nothing else for the one case
            // whose record is null, which is the pin's `guinfo is not null` at 502
            // and 511, and `null` is the word the region stub's block already uses
            // for a null answer; every other case answers a row and carries no such
            // field, so the default is the row and the thirty-six beside it are read
            // exactly as before.
            grid_user: if grid_user["null"].as_bool().unwrap_or(false) {
                None
            } else {
                Some(GridUserInfoRow {
                    online: grid_user["online"].as_bool().unwrap_or(false),
                    last_region: uuid_of(grid_user, "last_region"),
                    last_position: text_of(grid_user, "last_position"),
                    last_look: text_of(grid_user, "last_look_at"),
                })
            },
            region: match region["answered"].as_bool().unwrap_or(false) {
                false => None,
                true if region["null"].as_bool().unwrap_or(false) => None,
                true => Some(RegionRow { server_uri }),
            },
            sessions: (0..stubs["presence"]["sessions"].as_u64().unwrap_or_default())
                .map(|_| Session {
                    user_id: "00000000-0000-4000-8000-0000000000aa".to_string(),
                })
                .collect(),
        }
    }

    fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn note(&self, line: String) {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(line);
    }
}

impl LoginStores for Store {
    fn user_account(
        &self,
        scope: Uuid,
        first: &str,
        last: &str,
    ) -> LoginFuture<'_, Result<Option<AccountRow>, Failure>> {
        self.note(format!(
            "IUserAccountService.GetUserAccount({scope}, \"{first}\", \"{last}\")"
        ));
        let answer = if self.refuses {
            Err(Failure)
        } else {
            Ok(self.account.clone())
        };
        Box::pin(std::future::ready(answer))
    }

    fn authenticate(
        &self,
        principal: Uuid,
        passwd: &str,
        lifetime: i32,
    ) -> LoginFuture<'_, Result<AuthToken, Failure>> {
        self.note(format!(
            "IAuthenticationService.Authenticate({principal}, \"{passwd}\", {lifetime})"
        ));
        Box::pin(std::future::ready(Ok(self.token.clone())))
    }

    fn grid_user_info(
        &self,
        principal: &str,
    ) -> LoginFuture<'_, Result<Option<GridUserInfoRow>, Failure>> {
        self.note(format!("IGridUserService.GetGridUserInfo(\"{principal}\")"));
        Box::pin(std::future::ready(Ok(self.grid_user.clone())))
    }

    fn logged_out(
        &self,
        principal: &str,
        scope: Uuid,
        region: Uuid,
        position: &str,
        look: &str,
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        self.note(format!(
            "IGridUserService.LoggedOut(\"{principal}\", {scope}, {region}, ({position}), ({look}))"
        ));
        Box::pin(std::future::ready(Ok(true)))
    }

    fn region_by_uuid(
        &self,
        scope: Uuid,
        region: Uuid,
    ) -> LoginFuture<'_, Result<Option<RegionRow>, Failure>> {
        self.note(format!("IGridService.GetRegionByUUID({scope}, {region})"));
        Box::pin(std::future::ready(Ok(self.region.clone())))
    }

    fn presence_agents(
        &self,
        users: &[String],
    ) -> LoginFuture<'_, Result<Option<Vec<Session>>, Failure>> {
        let listed: Vec<String> = users.iter().map(|user| format!("\"{user}\"")).collect();
        self.note(format!(
            "IPresenceService.GetAgents([{}])",
            listed.join(", ")
        ));
        Box::pin(std::future::ready(Ok(Some(self.sessions.clone()))))
    }

    fn presence_logout(&self, session: Uuid) -> LoginFuture<'_, Result<bool, Failure>> {
        // The recording normalises `UUID.Random()`'s session at 367 the same
        // way, because a random id cannot be compared.
        let spelling = if session.get_version_num() == 4 {
            "session=<uuid-v4>".to_string()
        } else {
            format!("session=<not-v4>{session}")
        };
        self.note(format!("IPresenceService.LogoutAgent({spelling})"));
        Box::pin(std::future::ready(Ok(true)))
    }
}

/// The sender the god-kill is recorded through. The pin's real send is a
/// POST the oracle's loopback listener captures; this records the same body
/// and answers what a region that accepted it answers.
struct Sender {
    posts: Mutex<Vec<(String, Vec<u8>)>>,
    outcome: Outcome,
}

impl Sender {
    fn new(outcome: Outcome) -> Arc<Self> {
        Arc::new(Self {
            posts: Mutex::new(Vec::new()),
            outcome,
        })
    }

    fn log(&self) -> Vec<(String, Vec<u8>)> {
        self.posts.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl GodKillSender for Sender {
    fn send<'a>(&'a self, url: &'a str, body: &'a [u8]) -> LoginFuture<'a, Outcome> {
        self.posts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((url.to_string(), body.to_vec()));
        let outcome = self.outcome.clone();
        Box::pin(std::future::ready(outcome))
    }
}

/// The service one recorded case built, through the production constructor.
/// The service the recording's own case built. Ferroan reads the same ini text,
/// and the rows the ini format could not carry go in through [`Config::set`],
/// which is the step the oracle took on the loaded config source before the
/// pin's constructor read them.
async fn service_for(
    case: &serde_json::Value,
    store: Arc<Store>,
    sender: Arc<Sender>,
) -> LLLoginService {
    let mut config = Config::parse(&text_of(case, "config"))
        .unwrap_or_else(|error| panic!("the recorded config does not parse: {error}"));
    for (section, key, value) in memory_rows(case) {
        config.set(&section, &key, &value);
    }
    let http = reqwest::Client::new();
    let opened = startup::open(&config, &http)
        .await
        .unwrap_or_else(|error| panic!("the recorded config refuses: {error}"));
    LLLoginService::new(opened, store, sender)
}

/// The config rows a case installed on the source rather than wrote into the
/// ini text, because the format is line-based and Nini-core refuses a line
/// feed inside a value. Empty for every case but the escaping one; the
/// recording carries the rows as `config_memory` beside the text.
fn memory_rows(case: &serde_json::Value) -> Vec<(String, String, String)> {
    let Some(rows) = case["config_memory"].as_array() else {
        return Vec::new();
    };
    rows.iter()
        .map(|row| {
            (
                text_of(row, "section"),
                text_of(row, "key"),
                text_of(row, "value"),
            )
        })
        .collect()
}

// The startup recording.

/// The pin's protected field that carries what [`Startup`] holds. The three
/// the recording reports as a compiled pattern or a plugin slot are not
/// [`Startup`]'s and are compared by their own tests below.
/// One of the twenty-one reads, as a function of what [`startup::reads`]
/// answered. An alias because the array's own type is past clippy's
/// complexity threshold and the alias names what it holds.
type FieldRead = fn(&startup::Startup) -> String;

const FIELD_TO_FIELD: [(&str, FieldRead); 21] = [
    ("m_RequireInventory", |s| s.require_inventory.to_string()),
    ("m_MinLoginLevel", |s| s.min_login_level.to_string()),
    ("m_GatekeeperURL", |s| s.gatekeeper_url.clone()),
    ("m_AllowRemoteSetLoginLevel", |s| {
        s.allow_remote_set_login_level.to_string()
    }),
    ("m_MapTileURL", |s| s.map_tile_url.clone()),
    ("m_ProfileURL", |s| s.profile_url.clone()),
    ("m_OpenIDURL", |s| s.open_id_url.clone()),
    ("m_SearchURL", |s| s.search_url.clone()),
    ("m_AgentAppearanceServiceURL", |s| {
        s.agent_appearance_service_url.clone()
    }),
    ("m_Currency", |s| s.currency.clone()),
    ("m_ClassifiedFee", |s| s.classified_fee.clone()),
    ("m_MaxAgentGroups", |s| s.max_agent_groups.to_string()),
    ("m_DestinationGuide", |s| s.destination_guide.clone()),
    ("m_AvatarPicker", |s| s.avatar_picker.clone()),
    ("m_DeniedMacs", |s| s.denied_macs.clone()),
    ("m_DeniedID0s", |s| s.denied_id0s.clone()),
    ("m_MessageUrl", |s| s.message_url.clone()),
    ("m_DSTZone", |s| s.dst_zone.clone()),
    ("m_allowDuplicatePresences", |s| {
        s.allow_duplicate_presences.to_string()
    }),
    ("m_messageKey", |s| s.message_key.clone()),
    ("m_allowLoginFallbackToAnyRegion", |s| {
        s.allow_login_fallback_to_any_region.to_string()
    }),
];

#[tokio::test]
async fn the_startup_reads_match_the_recording() {
    let mut checked = 0;
    for case in cases("startup.json") {
        let id = text_of(&case, "id");
        if case.get("threw").is_some() {
            // The four refusing cases are checked beside them, below.
            continue;
        }
        let config_text = text_of(&case, "config");
        let config = Config::parse(&config_text)
            .unwrap_or_else(|error| panic!("{id}: the recorded config does not parse: {error}"));
        let opened = startup::open(&config, &reqwest::Client::new())
            .await
            .unwrap_or_else(|error| panic!("{id}: the recorded config refuses: {error}"));
        let fields = &case["fields"];
        let mut compared = 0;
        for (name, read) in FIELD_TO_FIELD {
            let recorded = field_text(&fields[name], name, &id);
            assert_eq!(
                read(&opened),
                recorded,
                "{id}: {name} is not what the pin's constructor left in it"
            );
            compared += 1;
        }
        assert_eq!(
            compared,
            FIELD_TO_FIELD.len(),
            "{id}: not every field the recording carries was compared"
        );

        // The welcome message the constructor leaves when no `MessageUrl` is
        // set: the configured text or `DEFAULT_WELCOME_MESSAGE` at 121, and
        // the 193 replacement over whichever answered (191). The four
        // `welcome-*` cases configure a URL and belong to the download test,
        // which answers them from a listener of its own.
        if !text_of(&case, "config").contains("MessageUrl") {
            let stored = opened.welcome_message.as_bytes();
            assert_eq!(
                case["welcome_bytes"].as_u64(),
                Some(stored.len() as u64),
                "{id}: the stored message is not the length the pin stored"
            );
            assert_eq!(
                text_of(&case, "welcome_sha256"),
                sha256_of(stored),
                "{id}: the stored message is not the bytes the pin stored"
            );
            assert_eq!(
                case["welcome_truncated"].as_bool(),
                Some(opened.welcome_message.chars().count() > 256),
                "{id}: the recording's truncation flag does not follow its own rule"
            );
            assert_eq!(
                text_of(&case, "welcome_text"),
                opened.welcome_message,
                "{id}: the configured or default welcome message differs, so the default or the 193 replacement is wrong"
            );
            // The same text from the half that opens no connection: the pin's
            // constructor left this field filled whether or not a download ran
            // (121, 190–193), so `reads` owes the recording's answer too and
            // not an empty one.
            let read = startup::reads(&config)
                .unwrap_or_else(|error| panic!("{id}: the recorded config refuses: {error}"));
            assert_eq!(
                read.welcome_message,
                text_of(&case, "welcome_text"),
                "{id}: the half that opens no connection did not answer the welcome message the pin stored"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 15, "the startup recording changed shape");
}

/// The cases whose refusal text is .NET's own and whose point is the order of
/// the reads rather than the words: `missing-service-specs-with-a-bad-level`
/// puts `GetInt` at 123 in front of the throw at 237, and
/// `bad-groups-after-the-download` puts the download at 174–193 in front of
/// `[Groups]` at 198–201. Both are compared in their own tests, and neither is
/// compared word for word here: the pin's is `Int32.Parse`'s and carries the
/// value, Ferroan's names the key.
const ORDERING_CASES: &[&str] = &[
    "missing-service-specs-with-a-bad-level",
    "bad-groups-after-the-download",
];

#[tokio::test]
async fn the_constructor_refusals_match_the_recording() {
    for case in cases("startup.json") {
        let id = text_of(&case, "id");
        let Some(threw) = case.get("threw").and_then(|value| value.as_str()) else {
            continue;
        };
        // The recording carries the type beside the text, and the two refusal
        // cases the pin throws `Exception` from are compared on it. A row the
        // pin throws another type from is one Ferroan's own text cannot match
        // word for word, and `the_required_key_check_runs_where_the_pin_puts_it`
        // is the test that covers it.
        let (kind, message) = threw
            .split_once(": ")
            .unwrap_or_else(|| panic!("{id}: the recording carries no exception text"));
        assert!(
            kind == "Exception" || ORDERING_CASES.contains(&id.as_str()),
            "{id}: the pin threw a {kind}, which no test here compares"
        );
        if kind != "Exception" {
            continue;
        }
        let config_text = text_of(&case, "config");
        let config = Config::parse(&config_text).unwrap_or_else(|error| panic!("{id}: {error}"));
        let error = startup::reads(&config)
            .err()
            .unwrap_or_else(|| panic!("{id}: the pin threw and Ferroan did not"));
        assert!(
            error.to_string().contains(message),
            "{id}: the pin threw {message:?} and Ferroan said {error:?}"
        );
    }
}

/// 236–238 is the last read the constructor makes, after `GetInt` at 123 and
/// after the download at 174–193, so a config carrying another faulty read
/// throws that one. The recording is the proof of the pin's half: the case
/// below carries no account service **and** a `MinLoginLevel` that will not
/// parse, and the pin threw a `FormatException` over it and never reached the
/// throw at 237.
#[tokio::test]
async fn the_required_key_check_runs_where_the_pin_puts_it() {
    let case = cases("startup.json")
        .into_iter()
        .find(|case| text_of(case, "id") == "missing-service-specs-with-a-bad-level")
        .expect("the startup recording lost the ordering case");
    let threw = text_of(&case, "threw");
    assert!(
        threw.starts_with("FormatException"),
        "the pin did not refuse over the faulty read: {threw}"
    );
    assert!(
        threw.contains("not-a-number"),
        "the pin's refusal names no value: {threw}"
    );
    assert!(
        !threw.contains("missing service specifications"),
        "the pin reached 237, so this case proves nothing about the order"
    );

    // Ferroan reports the faulty read, not the missing key.
    let config = Config::parse(&text_of(&case, "config"))
        .unwrap_or_else(|error| panic!("the recorded config does not parse: {error}"));
    let error = startup::reads(&config)
        .err()
        .unwrap_or_else(|| panic!("a faulty read must refuse the constructor"));
    let report = error.to_string();
    assert!(
        !report.contains("missing service specifications"),
        "Ferroan checked 236 before 123 and hid the faulty read: {report}"
    );
    assert!(
        report.contains("MinLoginLevel"),
        "the refusal names no key: {report}"
    );
    // The two texts are not the same words: the pin's is .NET's `Int32.Parse`
    // and carries the value, and Ferroan's names the key. What the ordering
    // puts in front of the operator is which read failed, and that is what
    // this compares; the wording is not a wire format and is not matched.

    // And the download at 174–193 runs before 236–238 too, so a config that
    // names no service still makes the GET the pin made before it threw. The
    // recording cannot show this — a constructor that throws records no
    // welcome fields — so the listener counts what it answers.
    let (port, handle, hits, _heads) = welcome_server().await;
    let downloading = format!(
        "[LoginService]\nAuthenticationService = <oracle-assembly>\nMessageUrl = http://127.0.0.1:{port}/greeting.txt\n"
    );
    let config = Config::parse(&downloading).expect("the config parses");
    let error = startup::open(&config, &reqwest::Client::new())
        .await
        .expect_err("a config that names no service must still refuse");
    assert!(
        error.to_string().contains("missing service specifications"),
        "the refusal is not the one 237 throws: {error}"
    );
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "the download at 174–193 did not run before the refusal at 236–238"
    );
    handle.abort();
}

/// The download at 174–193 is not merely before the required-key check at
/// 236–238: `DSTZone` (195), `[Groups] MaxAgentGroups` (198–201),
/// `[PresenceService] AllowDuplicatePresences` (209–213) and `[Messaging]
/// MessageKey` (233–235) all come after it, so a config carrying a faulty read
/// in any of those makes the GET first and reports the error after. The
/// recording is the proof of the pin's half: `bad-groups-after-the-download`
/// carries a `MessageUrl` and a `MaxAgentGroups` that will not parse, the pin
/// threw a `FormatException` over the value, and `downloads` is 1. A
/// constructor that throws stores no welcome field, so the listener's count is
/// the only thing that can show the GET ran, which is why the member is
/// recorded for every case and not only for the four that download.
/// The startup cases whose `MessageUrl` names a listener the oracle started and
/// that answers, so the recording's `downloads` is 1 for them and 0 for the
/// fifteen that configure no URL, refuse before 174, or point at a dead root.
const DOWNLOADS_ANSWER: &[&str] = &[
    "welcome-downloaded",
    "welcome-download-empty",
    "welcome-download-oversized",
    "bad-groups-after-the-download",
];

#[tokio::test]
async fn the_download_runs_before_the_reads_that_follow_it() {
    let case = cases("startup.json")
        .into_iter()
        .find(|case| text_of(case, "id") == "bad-groups-after-the-download")
        .expect("the startup recording lost the ordering case");
    let threw = text_of(&case, "threw");
    assert!(
        threw.starts_with("FormatException"),
        "the pin did not refuse over the faulty read: {threw}"
    );
    assert!(
        threw.contains("not-a-number"),
        "the pin's refusal names no value: {threw}"
    );
    assert_eq!(
        case["downloads"].as_u64(),
        Some(1),
        "the pin made no GET at 174–193 before the read at 198–201"
    );

    // The member counts what it says, across every case. The four that answer
    // are named rather than read out of the config text, because
    // `welcome-download-failed` points `MessageUrl` at the same shape of
    // loopback URL on a port nothing listens on: the text cannot tell a listener
    // from a dead root, and the recording's own count is what says which is
    // which. The other fifteen configure no `MessageUrl` at all, or refuse
    // before 174.
    let mut counted = 0;
    for entry in cases("startup.json") {
        let id = text_of(&entry, "id");
        let want = if DOWNLOADS_ANSWER.contains(&id.as_str()) {
            1
        } else {
            0
        };
        assert_eq!(
            entry["downloads"].as_u64(),
            Some(want),
            "{id}: the recording's download count does not follow its own config"
        );
        counted += 1;
    }
    assert_eq!(counted, 19, "the startup recording changed shape");
    assert_eq!(
        DOWNLOADS_ANSWER.len(),
        4,
        "the cases the recording says downloaded changed count"
    );

    // And Ferroan makes the GET too: the same config against a listener of this
    // test's own, which counts what it answers.
    let (port, handle, hits, _heads) = welcome_server().await;
    let text = format!(
        "[LoginService]\nUserAccountService = <oracle-assembly>\nAuthenticationService = <oracle-assembly>\nMessageUrl = http://127.0.0.1:{port}/greeting.txt\n[Groups]\nMaxAgentGroups = not-a-number\n"
    );
    let config = Config::parse(&text).expect("the config parses");
    let error = startup::open(&config, &reqwest::Client::new())
        .await
        .expect_err("a faulty read must refuse the constructor");
    let report = error.to_string();
    assert!(
        report.contains("MaxAgentGroups"),
        "the refusal names no key: {report}"
    );
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "the download at 174–193 did not run before the read at 198–201"
    );
    handle.abort();
}

#[tokio::test]
async fn the_client_patterns_are_off_when_the_pin_could_not_compile_them() {
    // LLLoginService.cs 144–172: a pattern that will not compile is logged
    // and the field left null, so the rule stays off and the login is not
    // refused. The recording says so for `bad-client-regex`, where both
    // patterns fail and the constructor still completes.
    let case = cases("startup.json")
        .into_iter()
        .find(|case| text_of(case, "id") == "bad-client-regex")
        .expect("the startup recording lost its bad-client-regex case");
    assert!(case.get("threw").is_none(), "the pin did not refuse");
    assert_eq!(
        case["fields"]["m_AllowedClientsRegex"].as_str(),
        Some("null"),
        "the pin left the allowed pattern null"
    );
    assert_eq!(
        case["fields"]["m_DeniedClientsRegex"].as_str(),
        Some("null"),
        "the pin left the denied pattern null"
    );
    let config = Config::parse(&text_of(&case, "config")).expect("the recorded config");
    let opened = startup::reads(&config)
        .expect("a pattern that will not compile must not refuse the constructor");
    assert!(
        opened.allowed_clients.is_none(),
        "Ferroan compiled a pattern the pin could not"
    );
    assert!(
        opened.denied_clients.is_none(),
        "Ferroan compiled a denied pattern the pin could not"
    );

    // And the two cases that do carry a pattern compile one apiece, which is
    // the other half of the same rule.
    for id in ["every-key", "access-control-section"] {
        let case = cases("startup.json")
            .into_iter()
            .find(|case| text_of(case, "id") == id)
            .unwrap_or_else(|| panic!("the startup recording lost {id}"));
        assert_eq!(
            case["fields"]["m_AllowedClientsRegex"].as_str(),
            Some("Regex"),
            "{id}: the pin compiled the allowed pattern"
        );
        let config = Config::parse(&text_of(&case, "config")).expect("the recorded config");
        let opened = startup::reads(&config).expect("{id}: the recorded config refuses");
        assert!(
            opened.allowed_clients.is_some(),
            "{id}: Ferroan left the pattern the pin compiled"
        );
    }
}

// The welcome download, against a listener of this test's own.

/// A loopback server answering the bodies the recording describes, and the
/// port it listens on. The handle is aborted when the test ends, so nothing
/// is left running behind it. The fourth element is every request head the
/// listener received, verbatim, for the test that compares a header the pin
/// posted with the header Ferroan writes.
async fn welcome_server() -> (
    u16,
    tokio::task::JoinHandle<()>,
    Arc<AtomicUsize>,
    Arc<Mutex<Vec<String>>>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the loopback listener");
    let port = listener
        .local_addr()
        .expect("the listener's address")
        .port();
    // How many requests the listener answered, so the download's position
    // against the constructor's last read is checked rather than cited.
    let hits = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&hits);
    // And the heads themselves, which the god-kill test reads back.
    let heads = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&heads);
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut head = Vec::new();
            let mut buffer = [0u8; 1024];
            // The request head only: the oracle's four bodies are served from
            // memory and none of them asks for more.
            while !head.windows(4).any(|window| window == b"\r\n\r\n") {
                match tokio::io::AsyncReadExt::read(&mut socket, &mut buffer).await {
                    Ok(0) | Err(_) => break,
                    // Only the n bytes that arrived — the buffer's rest is
                    // NULs or the previous chunk's, and a split head must not
                    // fuse the request line's tokens the path match reads.
                    Ok(n) => head.extend_from_slice(&buffer[..n]),
                }
                if head.len() > 8192 {
                    break;
                }
            }
            counted.fetch_add(1, Ordering::SeqCst);
            captured
                .lock()
                .expect("the head list")
                .push(String::from_utf8_lossy(&head).into_owned());
            let path = head
                .split(|byte| *byte == b' ')
                .nth(1)
                .map(|part| {
                    String::from_utf8_lossy(part)
                        .trim_end_matches(['\r', '\n'])
                        .to_string()
                })
                .unwrap_or_default();
            let body: Vec<u8> = match path.as_str() {
                // The two-character escape the operator writes, which 193
                // turns into a newline.
                "/greeting.txt" => b"Hello\\nWorld\\n".to_vec(),
                "/empty.txt" => Vec::new(),
                "/big.txt" => vec![b'x'; 1024 * 1024 + 1],
                _ => Vec::new(),
            };
            let mut response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            response.extend_from_slice(&body);
            let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, &response).await;
            let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
        }
    });
    (port, handle, hits, heads)
}

/// A loopback port nothing listens on, for the download that cannot connect.
fn dead_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let port = listener.local_addr().expect("its address").port();
    drop(listener);
    port
}

fn sha256_of(bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(bytes);
    format!("{:x}", digest.finalize())
}

#[tokio::test]
async fn the_welcome_download_matches_the_recording() {
    let (port, handle, _hits, _heads) = welcome_server().await;
    let dead = dead_port();
    download_cases(port, dead).await;
    handle.abort();
}

async fn download_cases(port: u16, dead: u16) {
    for case in cases("startup.json") {
        let id = text_of(&case, "id");
        if !id.starts_with("welcome-") {
            continue;
        }
        let host = if id == "welcome-download-failed" {
            format!("127.0.0.1:{dead}")
        } else {
            format!("127.0.0.1:{port}")
        };
        let configured = text_of(&case, "config").replace("127.0.0.1:<port>", &host);
        let config = Config::parse(&configured)
            .unwrap_or_else(|error| panic!("{id}: the recorded config does not parse: {error}"));
        let opened = startup::open(&config, &reqwest::Client::new())
            .await
            .unwrap_or_else(|error| panic!("{id}: the recorded config refuses: {error}"));
        let stored = opened.welcome_message.as_bytes();

        // The pin has no bound, so the oversized body is stored whole;
        // Ferroan refuses it under `login.welcome-bytes` and falls back to
        // the configured text, which is the departure docs/LIMITS.md names
        // and the bounds test below checks. It is answered before the
        // length and digest below, which are the pin's and not Ferroan's.
        if id == "welcome-download-oversized" {
            assert_eq!(
                case["welcome_bytes"].as_u64(),
                Some(1024 * 1024 + 1),
                "the oversized case is no longer oversized"
            );
            assert_eq!(
                opened.welcome_message, "Configured welcome",
                "Ferroan stored a body past its own bound"
            );
            continue;
        }

        // The byte length and the digest are the recording's, over the
        // message the pin stored after 193's replacement.
        assert_eq!(
            case["welcome_bytes"].as_u64(),
            Some(stored.len() as u64),
            "{id}: the stored message is not the length the pin stored"
        );
        assert_eq!(
            text_of(&case, "welcome_sha256"),
            sha256_of(stored),
            "{id}: the stored message is not the bytes the pin stored"
        );
        assert_eq!(
            case["welcome_truncated"].as_bool(),
            Some(opened.welcome_message.chars().count() > 256),
            "{id}: the recording's truncation flag does not follow its own rule"
        );

        let recorded = text_of(&case, "welcome_text");
        assert_eq!(
            opened.welcome_message, recorded,
            "{id}: the message differs"
        );
        let head = case["welcome_head"]
            .as_str()
            .expect("the recording carries a head");
        let tail = case["welcome_tail"]
            .as_str()
            .expect("the recording carries a tail");
        assert!(recorded.starts_with(head), "{id}: the head does not match");
        assert!(recorded.ends_with(tail), "{id}: the tail does not match");
    }
}

// The admission.

/// The eight failed replies the recording can name, and the line each is
/// answered at. The last two are answered past the row's 522, so a case
/// whose recorded reply is one of them and whose sequence reaches the
/// inventory service is one Ferroan answers with [`Admitted`].
fn named_reply(name: &str) -> Option<fn() -> FailedLoginResponse> {
    type Constructor = fn() -> FailedLoginResponse;
    let statics: [(&str, Constructor); 8] = [
        (
            "LLFailedLoginResponse.UserProblem",
            FailedLoginResponse::user_problem,
        ),
        (
            "LLFailedLoginResponse.GridProblem",
            FailedLoginResponse::grid_problem,
        ),
        (
            "LLFailedLoginResponse.InventoryProblem",
            FailedLoginResponse::inventory_problem,
        ),
        (
            "LLFailedLoginResponse.DeadRegionProblem",
            FailedLoginResponse::dead_region_problem,
        ),
        (
            "LLFailedLoginResponse.LoginBlockedProblem",
            FailedLoginResponse::login_blocked_problem,
        ),
        (
            "LLFailedLoginResponse.UnverifiedAccountProblem",
            FailedLoginResponse::unverified_account_problem,
        ),
        (
            "LLFailedLoginResponse.AlreadyLoggedInProblem",
            FailedLoginResponse::already_logged_in_problem,
        ),
        (
            "LLFailedLoginResponse.InternalError",
            FailedLoginResponse::internal_error,
        ),
    ];
    statics
        .iter()
        .find(|(recorded, _)| *recorded == name)
        .map(|(_, constructor)| *constructor)
}

/// The POST count the recording carries for one case, and why.
fn recorded_posts(case: &serde_json::Value) -> usize {
    case["http"]
        .as_array()
        .map(|posts| posts.len())
        .unwrap_or(0)
}

#[tokio::test]
async fn the_admission_matches_the_recording() {
    let mut compared = 0;
    let mut passed = 0;
    for case in cases("admission.json") {
        let id = text_of(&case, "id");
        // SetLevel answers a Hashtable and the console case answers no reply
        // at all; both are recorded beside the admission and checked in their
        // own tests below.
        let name = text_of(&case, "reply");
        if !name.starts_with("LLFailedLoginResponse.") {
            continue;
        }
        let recorded: Vec<String> = case["calls"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|call| call.as_str().expect("a call is a string").to_string())
            .collect();
        // The pin's own reply, and the call the row does not port.
        let boundary = recorded
            .iter()
            .position(|call| call.starts_with("IInventoryService."));

        // The region's URI is a loopback root the recording masks; Ferroan's
        // sender is a seam, so the port it is handed is this test's own.
        let server_uri = "http://127.0.0.1:9/".to_string();
        let store = Arc::new(Store::from_case(&case, server_uri.clone()));
        let sender = Sender::new(Outcome::Delivered);
        let service = service_for(&case, store.clone(), sender.clone()).await;
        let admission = service.admit(&request_of(&case)).await;

        // The call sequence, against the recording's prefix.
        let expected: Vec<String> = match boundary {
            Some(at) => recorded[..at].iter().map(|call| comparable(call)).collect(),
            None => recorded.iter().map(|call| comparable(call)).collect(),
        };
        assert_eq!(
            store.log(),
            expected,
            "{id}: the admission did not make the calls the pin made, in its order"
        );

        // The admission calls the four-argument overload, whose `out realID`
        // Ferroan's one method does not carry; `set_level_matches_the_
        // recording` asserts the other half, that SetLevel calls the
        // three-argument one.
        for call in &recorded {
            if call.starts_with("IAuthenticationService.Authenticate(") {
                assert!(
                    recorded_out_marker(call),
                    "{id}: the admission did not call the four-argument overload"
                );
            }
        }

        // The reply.
        let constructor =
            named_reply(&name).unwrap_or_else(|| panic!("{id}: the recording names no reply"));
        match boundary {
            // The pin answered past 522, so the row's admission passed.
            Some(_) => {
                assert!(
                    matches!(admission, Admission::Admitted(_)),
                    "{id}: the pin answered {name} past 522 and Ferroan refused it inside"
                );
                passed += 1;
            }
            None => {
                // The catch at 691–696 is its own variant, not a
                // `Refused` carrying the same reply: the caller answers
                // `InternalError` through [`Admission::refusal`] either way,
                // but the two are not the same state and the recording names
                // which one the pin reached.
                if name == "LLFailedLoginResponse.InternalError" {
                    assert!(
                        matches!(admission, Admission::InternalError),
                        "{id}: the pin reached the catch at 691–696 and Ferroan did not"
                    );
                } else {
                    let Admission::Refused(reply) = &admission else {
                        panic!("{id}: the pin answered {name} and Ferroan did not refuse");
                    };
                    assert_eq!(
                        *reply,
                        constructor(),
                        "{id}: the reply is not the one the pin answered"
                    );
                }
                compared += 1;
            }
        }

        // The god-kill's POST. The recording captures what arrived at its
        // loopback listener, so a send the pin could not complete leaves the
        // list empty: `live-session-null-region` has no region and therefore
        // no URI, and `live-session-dead-region`'s region answers a loopback
        // root nothing listens on. Ferroan's sender is the seam the row
        // documents, so it records the attempt either way and the admission
        // is compared above; only the two cases whose POST reached the pin's
        // listener are compared byte for byte.
        let posts = sender.log();
        let dead_region = id == "live-session-dead-region";
        let expected_posts = match recorded_posts(&case) {
            0 if dead_region => 1,
            captured => captured,
        };
        assert_eq!(
            posts.len(),
            expected_posts,
            "{id}: the god-kill was posted {} time(s), the recording expected {}",
            posts.len(),
            expected_posts
        );
        if let Some((url, body)) = posts.first().filter(|_| recorded_posts(&case) > 0) {
            let captured = posted(&case, 0);
            assert_eq!(
                mask_port(url),
                text_of(&captured, "target"),
                "{id}: the god-kill went somewhere else"
            );
            // The recording fixes the body's timestamp, which is the wall
            // clock the pin's connector wrote (LLLoginService.cs 1259); its
            // own normalisation substitutes it once. Ferroan's is substituted
            // the same way, so the comparison is over everything else.
            let mut mine = members_of(body);
            let recorded = recorded_members(&case, 0);
            let theirs = recorded
                .iter()
                .find(|member| member.starts_with("timestamp="))
                .cloned()
                .expect("the recording's body carries no timestamp");
            for entry in &mut mine {
                if entry.starts_with("timestamp=") {
                    *entry = theirs.clone();
                }
            }
            assert_eq!(
                mine, recorded,
                "{id}: the posted body is not the one the pin posted"
            );
            assert_eq!(
                body.len() as u64,
                captured["bytes"].as_u64().expect("the byte count"),
                "{id}: the posted body is not the length the pin posted"
            );
        }
    }
    // Thirty-seven cases: twenty-nine the admission answers, seven SetLevel and
    // one console (both in their own tests below), and of the twenty-nine eleven
    // reach the inventory service the row does not port, leaving eighteen
    // compared whole. The two of those beyond the fifteen the recording had
    // before are `braced-token` and `urn-token`, which the pin refuses at 489
    // because OpenMetaverse's `UUID.TryParse` takes the dashed and the plain
    // 32-hex forms and not the braced or the `urn:uuid:` ones. The third beyond
    // them is `live-session-message-key-controls`, whose POST is compared here
    // and byte for byte in `every_posted_god_kill_body_is_the_pin_s`. The
    // tenth is `live-session-nil-last-region`, which reaches the inventory
    // service because 511's `!LastRegionID.IsZero()` fails on a record whose
    // region is nil and the login goes on past the branch: the pin answered
    // `InventoryProblem` and made no `LoggedOut` call, and Ferroan admitted.
    // The eleventh is `live-session-null-grid-user`, which reaches it because
    // 502's and 511's `guinfo is not null` fails on a record that is not there
    // and both branches are skipped whole: the pin made four calls and no
    // fifth — `GetUserAccount`, `Authenticate`, `GetGridUserInfo`, then the
    // inventory skeleton, with no presence call because the branch's guard
    // fails before `presence_agents` is reached — answered
    // `InventoryProblem`, posted no god-kill and made no `LoggedOut` call, and
    // Ferroan admitted.
    assert_eq!(compared, 18, "the recording's refusal cases changed count");
    assert_eq!(passed, 11, "the recording's past-522 cases changed count");
}

#[test]
fn the_god_kill_body_matches_the_capture() {
    // The capture is the pin's own body, re-rendered from the members its
    // connector wrote, so it carries the tag the serializer picked for each.
    let path = flow_root().join("god-kill-request.xml");
    let captured = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} cannot be read: {error}", path.display()));
    let want = members_of_text(&captured);
    assert_eq!(want.len(), 18, "the capture carries the wrong member count");
    assert_eq!(
        method_of_text(&captured),
        "grid_instant_message",
        "the capture names another method"
    );

    // The same body Ferroan writes, with the capture's own identifiers.
    let agent = Uuid::parse_str("00000000-0000-4000-8000-0000000000aa").expect("the agent");
    let scope = Uuid::parse_str("00000000-0000-4000-8000-0000000000bb").expect("the scope");
    let wrote = god_kill_body(agent, scope, 1_796_000_000, "grid-key");
    assert_eq!(
        members_of(&wrote),
        want,
        "Ferroan's god-kill body is not the body the pin posted"
    );

    // Byte for byte, envelope included. The capture is the pin's body
    // re-rendered, so the newlines in the file are the fixture writer's and
    // not the wire's; with them removed it is what the pin POSTed, and the
    // length it names is the recording's own `bytes` for the keyed case.
    let flat: Vec<u8> = captured
        .bytes()
        .filter(|byte| !matches!(byte, b'\r' | b'\n'))
        .collect();
    assert!(
        !wrote.contains(&b'\r') && !wrote.contains(&b'\n'),
        "Ferroan's body carries a line break the pin's does not"
    );
    assert_eq!(wrote, flat, "Ferroan's body is not the body the pin posted");
    let keyed = cases("admission.json")
        .into_iter()
        .find(|case| text_of(case, "id") == "live-session")
        .expect("the admission recording lost its live-session case");
    assert_eq!(
        wrote.len() as u64,
        posted(&keyed, 0)["bytes"]
            .as_u64()
            .expect("the recording carries no byte count"),
        "the capture and the recording disagree about the keyed body's length"
    );

    // The one member the connector adds, and the one the serializer writes
    // as an integer: every other member is a string.
    let tags: BTreeMap<String, String> = god_kill_fields(agent, scope, 1_796_000_000, "grid-key")
        .into_iter()
        .map(|(name, _, tag)| (name, tag.to_string()))
        .collect();
    assert_eq!(tags.len(), 18, "the field list changed length");
    assert_eq!(tags["region_handle"], "i4", "region_handle is not an i4");
    for (name, tag) in &tags {
        if name != "region_handle" {
            assert_eq!(tag, "string", "{name} is not a string");
        }
    }

    // And the unkeyed body the recording's second POST carries: seventeen
    // members, and no `message_key` at all.
    let unkeyed = god_kill_fields(agent, scope, 1_796_000_000, "");
    assert_eq!(unkeyed.len(), 17, "the unkeyed field list changed length");
    assert!(
        !unkeyed.iter().any(|(name, _, _)| name == "message_key"),
        "the unkeyed body still carries a message key"
    );
}

/// The same POSTs a second time, as the writer emitted them and not as a
/// document reads them. `god-kill.json` exists because the rendering
/// `god-kill-request.xml` comes from reads every value through `InnerText`,
/// which decodes a character reference back to the character it names, so it
/// cannot tell `&#xD;` from a carriage return — the one distinction the
/// escaping case is about. Its key carries a carriage return, a line feed, a
/// tab, a vertical tab, a form feed, a NUL, a DEL, a no-break space and the
/// three entity characters, and the pin posts the first three raw, spells the
/// middle three `&#xB;`, `&#xC;` and `&#x0;`, and leaves the DEL and the
/// no-break space raw. Ferroan's body is rebuilt from the recorded inputs and
/// compared byte for byte, envelope included.
#[test]
fn every_posted_god_kill_body_is_the_pin_s() {
    let rows = cases("god-kill.json");
    assert_eq!(
        rows.len(),
        3,
        "the recording's god-kill cases changed count"
    );
    // The three ids are the three cases `admission.json` records a POST for,
    // and `the_admission_matches_the_recording` compares Ferroan's own posted
    // body against that recording's member list and byte count through the
    // real service, so the length this file names is checked there as well.
    for case in &rows {
        let id = text_of(case, "id");
        let want = case["body"]
            .as_str()
            .unwrap_or_else(|| panic!("{id}: the recording carries no body"))
            .as_bytes();

        let wrote = recorded_request(case);
        assert_eq!(
            wrote.len() as u64,
            case["folded_bytes"]
                .as_u64()
                .expect("the recording carries no folded byte count"),
            "{id}: the folded body is not the length the recording names"
        );
        assert_eq!(
            wrote, want,
            "{id}: Ferroan's body is not the body the pin posted"
        );
        assert_eq!(
            sha256_of(&wrote),
            text_of(case, "sha256"),
            "{id}: the body's digest is not the one the recording names"
        );
    }

    // The escaping case is the one the file is for, and it is the only one
    // whose key carries a character the writer escapes: asserted here so a
    // recording that lost its controls cannot pass by carrying three plain
    // keys.
    let controls = rows
        .iter()
        .find(|case| text_of(case, "id") == "live-session-message-key-controls")
        .expect("the recording lost the escaping case");
    let key = text_of(controls, "message_key");
    for expected in [
        '\r', '\n', '\t', '\u{b}', '\u{c}', '\u{0}', '\u{7f}', '\u{a0}', '&', '<', '>',
    ] {
        assert!(
            key.contains(expected),
            "the escaping case's key no longer carries {expected:?}"
        );
    }
    // The whole member as the pin spelled it, which is what the byte comparison
    // above reduces to for this case: the letters fix each character's
    // position, so a writer that moved one, dropped one or spelled one
    // differently differs here and not only in a length.
    let body = text_of(controls, "body");
    let spelled = [
        (
            "A\rB\nC\tD",
            "the carriage return, the line feed and the tab raw",
        ),
        ("D&#xB;E", "the vertical tab as an uppercase reference"),
        ("E&#xC;F", "the form feed as an uppercase reference"),
        ("F&#x0;G", "the NUL as an uppercase reference"),
        ("G\u{7f}H", "the DEL raw"),
        ("H\u{a0}I", "the no-break space raw"),
        ("I&amp;J&lt;K&gt;L", "the three entities"),
    ];
    for (text, why) in spelled {
        assert!(
            body.contains(text),
            "the pin's body no longer holds {text:?} ({why})"
        );
    }
}

/// The key the pin read, as the input and not as its own output: the recording
/// carries it from the service's field, so feeding it back is the port's job
/// and not a round trip through the capture.
fn recorded_key(case: &serde_json::Value) -> String {
    let id = text_of(case, "id");
    match &case["message_key"] {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(text) => text.clone(),
        other => panic!("{id}: message_key is recorded as {other}, which is not a key"),
    }
}

/// The body Ferroan writes for one recorded row, from the row's own inputs and
/// not from the row's own body.
fn recorded_request(case: &serde_json::Value) -> Vec<u8> {
    let id = text_of(case, "id");
    let stamp: u32 = text_of(case, "timestamp")
        .parse()
        .unwrap_or_else(|error| panic!("{id}: the recorded timestamp is not a number: {error}"));
    god_kill_body(
        uuid_of(case, "agent"),
        uuid_of(case, "scope"),
        stamp,
        &recorded_key(case),
    )
}

/// One header's value out of a request head, by name and case-insensitively.
fn head_value(head: &str, name: &str) -> Option<String> {
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_string())
}

/// The head the pin's POST carried and the head Ferroan's send writes. The
/// writer is `XmlRpcRequest.Send` inside the pinned `Library/xmlrpc.dll`, a
/// binary and not source in the tree, so no reading of the connector settles
/// its media type: `god-kill.json` carries what the listener received and this
/// drives Ferroan's own [`god_kill::send`] at a loopback and compares the two.
/// The body is the one the test above compares byte for byte, so head and body
/// are measured on one request and not on two.
#[tokio::test]
async fn the_god_kill_head_carries_the_media_type_the_pin_posted() {
    let rows = cases("god-kill.json");
    assert_eq!(
        rows.len(),
        3,
        "the recording's god-kill cases changed count"
    );
    let (port, handle, _hits, heads) = welcome_server().await;
    let client = reqwest::Client::new();
    for case in &rows {
        let id = text_of(case, "id");
        assert!(
            !text_of(case, "content_type").is_empty(),
            "{id}: the recording carries no media type for the pin's POST"
        );
        let url = format!("http://127.0.0.1:{port}/grid_instant_message");
        // The listener answers with an empty body, which parses as no answer;
        // the request head is what this test is about, and the send's own
        // outcome is the one the connector discards (LLLoginService.cs 1270).
        let _ = god_kill::send(&client, &url, &recorded_request(case)).await;
    }
    handle.abort();
    // The server pushes a head before it answers, so a send that returned has
    // one already; the wait is for a task the runtime has not run yet, and it
    // is bounded so a POST that never arrives fails the test rather than
    // hanging it.
    let mut seen = Vec::new();
    for _ in 0..200 {
        seen = heads.lock().expect("the captured heads").clone();
        if seen.len() >= rows.len() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(
        seen.len(),
        rows.len(),
        "the loopback did not see one POST per recorded case"
    );
    for (head, case) in seen.iter().zip(rows.iter()) {
        let id = text_of(case, "id");
        let sent = head_value(head, "content-type")
            .unwrap_or_else(|| panic!("{id}: Ferroan's request head carried no Content-Type"));
        assert_eq!(
            sent,
            text_of(case, "content_type"),
            "{id}: the media type Ferroan posts is not the one the pin posted"
        );
    }
}

// SetLevel and the console.

fn recorded_success(case: &serde_json::Value) -> bool {
    let name = text_of(case, "reply");
    let inner = name
        .strip_prefix("Hashtable{")
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or_else(|| panic!("{} is not a Hashtable recording", case["id"]));
    let value = inner
        .split_once('=')
        .unwrap_or_else(|| panic!("{inner} carries no key"))
        .1;
    // LLLoginService.cs 305–308 seeds `["success"] = "false"`, a string, and
    // 349 overwrites it with `true`, a bool; the recording renders both.
    match value {
        "True" | "true" => true,
        "False" | "false" => false,
        other => panic!("the recorded success is neither a bool nor its string: {other}"),
    }
}

#[tokio::test]
async fn set_level_matches_the_recording() {
    let mut checked = 0;
    for case in cases("admission.json") {
        let name = text_of(&case, "reply");
        if !name.starts_with("Hashtable") {
            continue;
        }
        let id = text_of(&case, "id");
        let recorded: Vec<String> = case["calls"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|call| call.as_str().expect("a call is a string").to_string())
            .collect();
        let store = Arc::new(Store::from_case(&case, "http://127.0.0.1:9/".to_string()));
        let sender = Sender::new(Outcome::Delivered);
        let service = service_for(&case, store.clone(), sender).await;
        let request = request_of(&case);
        let level = 137;
        let answered = service
            .set_level(&request.first, &request.last, &request.passwd, level)
            .await;

        assert_eq!(
            store.log(),
            recorded
                .iter()
                .map(|call| comparable(call))
                .collect::<Vec<_>>(),
            "{id}: SetLevel did not make the calls the pin made"
        );
        // The three-argument overload at 333 carries no `out realID`, and the
        // password goes as it came: 330's "We don't support clear passwords
        // here" is the absence of the admission's `$1$` strip.
        for call in &recorded {
            if call.starts_with("IAuthenticationService.Authenticate(") {
                assert!(
                    !recorded_out_marker(call),
                    "{id}: SetLevel called the four-argument overload"
                );
                assert!(
                    call.contains("\"secret\""),
                    "{id}: SetLevel hashed the password the pin passed through"
                );
            }
        }

        let members = match &answered {
            ferroan_http::XmlValue::Struct(table) => table.clone(),
            other => panic!("{id}: SetLevel answered {other:?}"),
        };
        let (key, value) = members
            .first()
            .unwrap_or_else(|| panic!("{id}: SetLevel answered no members"));
        assert_eq!(
            key, "success",
            "{id}: SetLevel's only member is not success"
        );
        let want = recorded_success(&case);
        if want {
            assert!(
                matches!(value, ferroan_http::XmlValue::Bool(true)),
                "{id}: the pin's success is a bool and Ferroan answered {value:?}"
            );
        } else {
            assert!(
                matches!(value, ferroan_http::XmlValue::Text(text) if text == "false"),
                "{id}: the pin's failure is the string \"false\" and Ferroan answered {value:?}"
            );
        }
        // 347: `m_MinLoginLevel = level` is the only thing SetLevel stores and
        // the reply does not carry it, so the recording carries the stored
        // value beside the reply and this is the reading of it. A drive the pin
        // refuses leaves the configured value alone, which the recording shows
        // beside the refusal, and 450 admits or refuses on this field, so what
        // SetLevel leaves in it is observable behaviour and not an internal.
        // Without this the assignment has no mutation that kills it.
        let stored = case
            .get("min_login_level")
            .and_then(|field| field.as_str())
            .unwrap_or_else(|| panic!("{id}: the recording carries no stored level"));
        assert_eq!(
            service.min_login_level().to_string(),
            stored,
            "{id}: SetLevel left the stored level where the pin's 347 does not"
        );
        checked += 1;
    }
    assert_eq!(checked, 7, "the recording's SetLevel cases changed count");
}

#[tokio::test]
async fn the_console_commands_match_the_recording() {
    let case = cases("admission.json")
        .into_iter()
        .find(|case| text_of(case, "reply") == "console")
        .expect("the recording lost its console case");
    let id = text_of(&case, "id");

    // The three commands the constructor registered (289–293).
    let registered: Vec<String> = case["commands"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|line| line.as_str().expect("a command is a string").to_string())
        .collect();
    assert_eq!(
        registered.len(),
        3,
        "{id}: the pin registered other commands"
    );
    for wanted in ["login level", "login reset", "login text"] {
        assert!(
            registered.iter().any(|line| line.contains(wanted)),
            "{id}: the pin did not register {wanted}"
        );
    }

    let store = Arc::new(Store::from_case(&case, "http://127.0.0.1:9/".to_string()));
    let sender = Sender::new(Outcome::Delivered);
    let service = service_for(&case, store, sender).await;

    // The oracle echoes each command it dispatches and captures what the
    // pin wrote to its console beside it.
    let console: Vec<String> = case["console"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|line| {
            line.as_str()
                .expect("a console line is a string")
                .to_string()
        })
        .collect();
    let mut index = 0;
    let mut dispatched = 0;
    while index < console.len() {
        if !console[index].starts_with("--- ") {
            panic!(
                "{id}: the console transcript lost its order at {:?}",
                console[index]
            );
        }
        let argv: Vec<&str> = console[index]["--- ".len()..]
            .split(' ')
            .filter(|part| !part.is_empty())
            .collect();
        index += 1;
        if argv.first().is_some_and(|part| *part == "state") {
            // The oracle's own dump of the service's state, not a command.
            // Every value it names is read out of the recording rather than
            // hardcoded, and `min_login_level` is the field the admission's
            // level rule (450) reads and the two commands above changed, so a
            // console write nothing can observe is a red line here.
            let mut state: Vec<(String, String)> = Vec::new();
            while index < console.len() && !console[index].starts_with("--- ") {
                let (key, value) = console[index].split_once('=').unwrap_or_else(|| {
                    panic!("{id}: the state line {:?} carries no key", console[index])
                });
                state.push((key.to_string(), value.to_string()));
                index += 1;
            }
            assert!(!state.is_empty(), "{id}: the recording dumped no state");
            for (key, value) in &state {
                let number = |what: &str| {
                    value
                        .parse::<i64>()
                        .unwrap_or_else(|error| panic!("{id}: {what} is not a number: {error}"))
                };
                match key.as_str() {
                    "welcome" => assert_eq!(
                        service.welcome_message(),
                        *value,
                        "{id}: 1219–1222 prints what was typed and then replaces it"
                    ),
                    "welcome_length" => assert_eq!(
                        service.welcome_message().chars().count() as i64,
                        number("welcome_length"),
                        "{id}: the stored message is not the length the recording names"
                    ),
                    "min_login_level" => assert_eq!(
                        service.min_login_level() as i64,
                        number("min_login_level"),
                        "{id}: the level the commands left is not the one the recording reads"
                    ),
                    other => {
                        panic!("{id}: the recording dumps {other}, which Ferroan does not expose")
                    }
                }
            }
            break;
        }
        let outcome = service.command(&argv);
        dispatched += 1;
        let mut written = 0;
        while index < console.len() && !console[index].starts_with("--- ") {
            assert!(
                !outcome.lines.is_empty(),
                "{id}: the pin wrote a line and Ferroan wrote none"
            );
            assert_eq!(
                outcome.lines[written], console[index],
                "{id}: the console line for {:?} differs",
                argv
            );
            written += 1;
            index += 1;
        }
        assert_eq!(
            written,
            outcome.lines.len(),
            "{id}: Ferroan wrote {} line(s) and the pin wrote {written}",
            outcome.lines.len()
        );
    }
    assert_eq!(dispatched, 7, "{id}: the oracle dispatched other commands");
}

// The Ferroan-side bounds the recording cannot reach.

#[tokio::test]
async fn the_ferroan_side_bounds_refuse_what_the_pin_stores_whole() {
    // The pin has no bound on the welcome download, so `big.txt`'s
    // megabyte-plus-one is stored (LLLoginService.cs 174–193). Ferroan
    // measures the body chunk by chunk and refuses it under
    // `login.welcome-bytes`, falling back to the configured text.
    let (port, handle, _hits, _heads) = welcome_server().await;
    let text = text_of(
        &cases("startup.json")
            .into_iter()
            .find(|case| text_of(case, "id") == "welcome-download-oversized")
            .expect("the startup recording lost its oversized case"),
        "config",
    )
    .replace("127.0.0.1:<port>", &format!("127.0.0.1:{port}"));
    let config = Config::parse(&text).expect("the recorded config");
    let opened = startup::open(&config, &reqwest::Client::new())
        .await
        .expect("the bound refuses the download and falls back, not the constructor");
    assert_eq!(
        opened.welcome_message, "Configured welcome",
        "Ferroan stored a body past login.welcome-bytes"
    );
    handle.abort();

    // The access-control bound is per key, so one long list does not crowd
    // out three short ones (D249); the recording's four texts are all short.
    // The row names all four keys, and the bound is per key and not summed,
    // so each is measured on its own beside three short ones.
    let mut long = String::new();
    for _ in 0..(64 * 1024 / 4) {
        long.push_str("aaaa:");
    }
    assert!(
        long.len() > 64 * 1024,
        "the test text is not past the bound"
    );
    for key in [
        "AllowedClients",
        "DeniedClients",
        "DeniedMacs",
        "DeniedID0s",
    ] {
        // The other three are short, so one long text does not crowd them
        // out; the key under test is not also written short, because Nini
        // keeps the first of a repeated key and the long one would never be
        // read at all.
        let short = [
            ("AllowedClients", "viewer"),
            ("DeniedClients", "viewer"),
            ("DeniedMacs", "02:00:00:00:00:aa"),
            ("DeniedID0s", "id0-01"),
        ]
        .into_iter()
        .filter(|(name, _)| *name != key)
        .map(|(name, value)| format!("{name} = {value}\n"))
        .collect::<String>();
        let bounded = format!(
            "[LoginService]\nUserAccountService = <oracle-assembly>\nAuthenticationService = <oracle-assembly>\n{short}{key} = {long}\n"
        );
        let config = Config::parse(&bounded)
            .unwrap_or_else(|error| panic!("{key}: the config does not parse: {error}"));
        let error = startup::reads(&config)
            .err()
            .unwrap_or_else(|| panic!("{key}: a 64 Ki+1 access-control text must be refused"));
        let report = error.to_string();
        assert!(
            report.contains("65536-byte bound"),
            "{key}: the refusal does not name the bound it breached: {report}"
        );
        assert!(
            report.contains(key),
            "{key}: the refusal does not name the key: {report}"
        );
    }

    // And all four short together are not refused. Their total is under the
    // bound either way, so this case cannot tell a per-key bound from a summed
    // one, and neither can the case after it: a summed bound refuses the first
    // key the module reads, whatever key the loop above is testing.
    let summed = "[LoginService]\nUserAccountService = <oracle-assembly>\nAuthenticationService = <oracle-assembly>\nAllowedClients = viewer\nDeniedClients = viewer\nDeniedMacs = 02:00:00:00:00:aa\nDeniedID0s = id0-01\n";
    let config = Config::parse(summed).expect("the config parses");
    let opened =
        startup::reads(&config).expect("four short texts must not be refused for their total");
    assert!(opened.allowed_clients.is_some() && opened.denied_clients.is_some());

    // Four texts each under the bound and four times it together. **This case
    // is not what sees the summed half of the rule**, and the measurement is
    // the one `docs/found/Q36b.md` carries: both summed shapes — the four
    // charged twice over and the four charged once — are killed by `the
    // refusal does not name the key`, which is the loop above's own assertion
    // and not this case's, so under that mutation the loop fails first and
    // this case is never reached. What this case alone sees is a *tightened*
    // per-key cap: of the battery's six mutations `quarter-cap` is the one
    // killed by this assertion, `four texts each under the bound are read
    // whole together`. Each text is 60,000 bytes, twelve thousand
    // five-character runs, under the 65,536 the per-key bound allows and under
    // the 65,536 the pattern parse allows once its four-character prefix is
    // counted; four of them together are 240,000.
    let four = "aaaa:".repeat(12_000);
    assert!(
        four.len() == 60_000,
        "the text is not the length the comment names"
    );
    assert!(
        four.len() < 64 * 1024,
        "the four texts are not each under the bound"
    );
    assert!(
        4 * four.len() > 64 * 1024,
        "the four texts together are not past the bound"
    );
    let together = format!(
        "[LoginService]\nUserAccountService = <oracle-assembly>\nAuthenticationService = <oracle-assembly>\nAllowedClients = {four}\nDeniedClients = {four}\nDeniedMacs = {four}\nDeniedID0s = {four}\n"
    );
    let config = Config::parse(&together).expect("the config parses");
    let four_together =
        startup::reads(&config).expect("four texts each under the bound are read whole together");
    assert_eq!(
        four_together.denied_macs, four,
        "a text under the bound was cut because three others were long too"
    );
    assert_eq!(
        four_together.denied_id0s, four,
        "the fourth text was cut with the other three"
    );
    assert!(
        four_together.allowed_clients.is_some() && four_together.denied_clients.is_some(),
        "a pattern under the bound compiled to nothing"
    );
    // The report goes out under the id docs/LIMITS.md's row names, and the
    // constant the code reports is the one the catalog carries.
    assert_eq!(
        ferroan_diag::LOGIN_ACCESS_CONTROL_BYTES,
        "login.access-control-bytes"
    );
    assert_eq!(ferroan_diag::LOGIN_WELCOME_BYTES, "login.welcome-bytes");
    assert_eq!(startup::WELCOME_BYTE_CAP, 1024 * 1024);
}

// The wire helpers.

/// A loopback port replaced by the token the recording uses, so the URI the
/// sender was handed can be compared with the one the pin was.
fn mask_port(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    let bytes = url.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index..].starts_with(b"127.0.0.1:") {
            out.push_str("127.0.0.1:<port>");
            index += "127.0.0.1:".len();
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            continue;
        }
        out.push(bytes[index] as char);
        index += 1;
    }
    out
}

/// The members of an XML-RPC call the pin posted, in the ordinal order the
/// recording folds them into: `name=tag:value`.
fn members_of(body: &[u8]) -> Vec<String> {
    let text = String::from_utf8(body.to_vec()).expect("the body is UTF-8");
    members_of_text(&text)
}

fn members_of_text(text: &str) -> Vec<String> {
    let mut members: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("<member><name>") {
        rest = &rest[at + "<member><name>".len()..];
        let name = between(rest, "</name><value><");
        rest = &rest[name.1..];
        let tag = between(rest, ">");
        let value = &rest[tag.1..];
        let close = format!("</{}>", tag.0);
        let end = value
            .find(&close)
            .unwrap_or_else(|| panic!("a {} member does not close", tag.0));
        members.push(format!("{}={}:{}", name.0, tag.0, &value[..end]));
        rest = &value[end + close.len()..];
    }
    members.sort();
    members
}

fn method_of_text(text: &str) -> String {
    let after = text
        .find("<methodName>")
        .map(|at| &text[at + "<methodName>".len()..])
        .expect("the body names no method");
    between(after, "</methodName>").0.to_string()
}

fn between(text: &str, end: &str) -> (String, usize) {
    let stop = text
        .find(end)
        .unwrap_or_else(|| panic!("no {end:?} in the recorded body"));
    (text[..stop].to_string(), stop + end.len())
}

/// One recorded POST. The oracle carries each exchange as JSON text inside
/// the array, the shape its own writer produces, so it is parsed here.
fn posted(case: &serde_json::Value, index: usize) -> serde_json::Value {
    let entry = &case["http"][index];
    let text = entry
        .as_str()
        .unwrap_or_else(|| panic!("{}: the recorded POST is not text", case["id"]));
    serde_json::from_str(text)
        .unwrap_or_else(|error| panic!("{}: the recorded POST does not parse: {error}", case["id"]))
}

fn recorded_members(case: &serde_json::Value, index: usize) -> Vec<String> {
    posted(case, index)["members"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|member| member.as_str().expect("a member is a string").to_string())
        .collect()
}
