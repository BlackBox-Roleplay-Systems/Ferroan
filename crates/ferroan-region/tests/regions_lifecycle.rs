#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q690 (P5.75a): the four region-lifecycle remote-admin bodies — delete,
//! close, modify and query — against `fixtures/remote-admin/regions.json`,
//! which `tools/remote-admin-oracle` writes from the pinned C# at Pin10
//! `7dbaf74dd6`: the region the pin's scene manager held (its name, id, estate,
//! `PublicAccess`, `Persistent` and three parcels each with their own owner,
//! group and flags), every recorded request, the reply the pin's own
//! `InvokeXmlRpcMethod` wrote, the lines the pin's logger emitted, and the
//! state the region was in afterwards.
//!
//! Nothing here is compared against a Ferroan round trip. Each case rebuilds
//! the pin's region as a Ferroan frame over a mirrored parcel map, installs a
//! real [`RegionStop`] in the slot the listener carries, drives the recorded
//! request through the real dispatch (`RemoteAdmin::handle`) and compares the
//! reply byte for byte with the pin's.
//!
//! The cases come in pairs where the pin's did: a case whose label ends with
//! the pair's suffix shares its predecessor's region, because the second call
//! has to meet what the first left. The pairing is read off the labels and
//! checked against the methods, so a fixture that grew a third call on one
//! world would compare two first calls and fail rather than pass.
//!
//! Five things the recording carries have no counterpart here, and
//! [docs/found/Q690.md](../../../docs/found/Q690.md) records each: the pin's
//! scene, grid service and event manager log lines (`RegionStop` writes its own
//! at the crate target), the avatar kick a stop sends a region's presences (a
//! mirrored region seats no avatar, so the four cases that carry one are driven
//! as their counterparts and their replies are compared all the same), the
//! region file `RemoveRegion` cleans up (Q689's create writes one and a
//! Ferroan region carries no path to it), `RegionInfo.Persistent` (Ferroan's
//! region config has no such key), and the pin's swap of every `LandData` for a
//! copy in `UpdateLandObject`, which a map mutation answers the same to every
//! caller but this one.
//!
//! Regenerate with `cargo xtask remote-admin generate`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_client::{CapsRegistry, CircuitServer};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_region::config::{RegionConfig, RemoteAdminSettings};
use ferroan_region::create_region::{CreateContext, SceneRegistry};
use ferroan_region::region_stop::{RegionStop, STOP_BOUND};
use ferroan_region::remote_admin::{AdminRegion, RemoteAdmin, Reply, StopSlot};
use ferroan_region::simulation::SimulationState;
use ferroan_scene::TerrainFrame;
use ferroan_scene::frame_health::{FrameHealth, HealthStamps, LOGIN_WINDOW_MS};
use ferroan_scene::parcels::{ParcelBand, ParcelMap, ResetLand, test_parcel_bands};
use serde_json::Value;
use uuid::Uuid;

/// The pin every fixture in this directory is recorded at.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The password every recorded case posts.
const PASSWORD: &str = "s3cret-pass";

/// The suffix the oracle gives the second half of a pair.
const SECOND_CALL: &str = " (second call)";

/// `admin_delete_region`, the one destructive body that also runs the object
/// door (`OpenSimBase.cs` 705).
const DELETE_REGION: &str = "admin_delete_region";

/// `admin_modify_region`, the body the estate store test below drives.
const MODIFY_REGION: &str = "admin_modify_region";

fn fixture() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/remote-admin/regions.json"
    );
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {path}: {error}"));
    let value: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {path}: {error}"));
    // Every file the oracle writes carries the pin it was recorded at, so a
    // fixture left behind by an older pin cannot stand in for the current one.
    assert_eq!(
        value["revision"].as_str(),
        Some(PIN10),
        "{path} is recorded at Pin10"
    );
    value
}

fn settings(password: &str) -> RemoteAdminSettings {
    RemoteAdminSettings {
        enabled: true,
        port: 0,
        bind_ip_address: String::new(),
        access_password: password.to_owned(),
        access_ip_addresses: Vec::new(),
        enabled_methods: "all".to_owned(),
        region_limit: None,
        create_region_enable_voice: None,
        create_region_public: None,
        region_file_template: None,
    }
}

fn hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "an even number of hex digits");
    (0..text.len() / 2)
        .map(|index| u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).expect("a hex pair"))
        .collect()
}

/// The lines the fmt subscriber writes, appended under a lock.
#[derive(Clone)]
struct CapturedLines(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for CapturedLines {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
    type Writer = CapturedLines;

    fn make_writer(&'a self) -> CapturedLines {
        self.clone()
    }
}

/// Install a capturing subscriber as this thread's default and hand back the
/// buffer it writes to.
///
/// Every test in this binary installs one before it drives a body, and not as
/// decoration: a tracing callsite caches its `Interest` process-wide on first
/// registration and the registering thread's default decides it, so a thread
/// holding no default can cache `never` for the whole binary and every later
/// execution of that callsite skips the event even under a live subscriber.
/// `tests/reset_land.rs` records the repro and the fix.
fn capture() -> (tracing::subscriber::DefaultGuard, Arc<Mutex<Vec<u8>>>) {
    let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(CapturedLines(Arc::clone(&lines)))
        .finish();
    (tracing::subscriber::set_default(subscriber), lines)
}

/// The messages the captured run logged at the remote-admin target, in order:
/// the fmt line's own prefix ends at the target, and the message is the pin's
/// text without the `[RADMIN]: ` prefix Q688's convention strips.
fn captured_messages(lines: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(lines)
        .lines()
        .filter_map(|line| {
            line.split_once("ferroan::remote-admin: ")
                .map(|(_, message)| message.to_owned())
        })
        .collect()
}

/// The recorded lines that are the plugin's own, with the prefix stripped the
/// way Q688's convention has it.
///
/// Two kinds of recorded line need work here, and both are asserted to be one of
/// the two kinds so the projection cannot swallow a line this port does answer.
///
/// The pin's catch at 232–239 logs the throw as `Method <name> failed.  Exception
/// <text>` followed by the exception's own trace, and the trace names the
/// oracle's build — its `Program.cs` line numbers, its closure display classes
/// and the `/_/` deterministic source paths — so every edit to the oracle shifts
/// it. The message is compared and the trace is not; `docs/found/Q689.md` records
/// the same frames in `create-region.json` and the regeneration they cost.
///
/// The pin's other five prefixes come from the C# bodies [`RegionStop`] replaces,
/// which logs its own at the crate target from [`RegionStop::stop`], and are
/// dropped: `[SCENE]: `, `[GRID SERVICE]: `, `[EVENT MANAGER]: `, and — only in
/// the two avatar cases — `[PRESENCE SERVICE]: ` and the unbracketed-colon
/// `[Scene] ` login notice. Both avatar lines belong to the kick, and this port
/// does have one: [`RegionStop::stop`]'s no-watch branch runs
/// `SimulationState::kick_every_circuit`, and it is the branch this world's stop
/// takes because it is built with no `kick` watch. But a mirrored region seats no
/// avatar, so that leg tells nobody and writes nothing, and the two prefixes have
/// nothing in the port's output to answer them.
/// [docs/found/Q690.md](../../../docs/found/Q690.md) records that and the
/// seat-the-agent door the recording would need.
fn plugin_lines(case: &Value, label: &str) -> Vec<String> {
    let recorded = case["logs"]
        .as_array()
        .unwrap_or_else(|| panic!("{label}: the recorded logs"));
    let mut kept = Vec::new();
    for line in recorded {
        let line = line
            .as_str()
            .unwrap_or_else(|| panic!("{label}: a log line"));
        let Some(rest) = line.strip_prefix("[RADMIN]: ") else {
            assert!(
                [
                    "[SCENE]: ",
                    "[GRID SERVICE]: ",
                    "[EVENT MANAGER]: ",
                    "[PRESENCE SERVICE]: ",
                    "[Scene] "
                ]
                .iter()
                .any(|prefix| line.starts_with(prefix)),
                "{label}: the recording carries a line this port has no name for: {line:?}"
            );
            continue;
        };
        if let Some(tail) = rest.strip_prefix("Method ") {
            assert!(
                tail.contains(" failed.  Exception "),
                "{label}: the plugin's own RADMIN line is not the pin's catch: {line:?}"
            );
            // Everything from the trace's first frame is the oracle's build.
            let (message, _) = tail.split_once("   at ").unwrap_or((tail, ""));
            kept.push(format!("Method {message}"));
            continue;
        }
        kept.push(rest.to_owned());
    }
    kept
}

fn uuid_of(value: &Value, member: &str, label: &str) -> Uuid {
    let text = value[member]
        .as_str()
        .unwrap_or_else(|| panic!("{label}: a {member}"));
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{label}: the {member} {text}: {error}"))
}

/// The pin's region as a Ferroan parcel map: the recorded seed through
/// [`test_parcel_bands`], each band one column wide so the three parcels keep
/// the seed's local ids 1 to 3. The pin's region is 256 m and this mirror's is
/// 12 m across; no recorded field reads the geometry, so the bands' metre
/// widths carry the seed's order and nothing else.
fn mirror_region(region: &Value, label: &str) -> ParcelMap {
    let seeds = region["parcels"]
        .as_array()
        .unwrap_or_else(|| panic!("{label}: the seed parcels"));
    // An empty or short seed would satisfy every assert below while comparing
    // nothing, so the count is asserted first.
    assert_eq!(
        seeds.len(),
        3,
        "{label}: the fixture's region carries three parcels"
    );
    let mut bands = Vec::new();
    for (index, seed) in seeds.iter().enumerate() {
        bands.push(ParcelBand {
            min_x: (index as i32) * 4,
            max_x: (index as i32 + 1) * 4,
            owner: uuid_of(seed, "owner", label),
            group: uuid_of(seed, "group", label),
            flags: seed["flags"]
                .as_u64()
                .unwrap_or_else(|| panic!("{label}: flags")) as u32,
            name: seed["name"]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: a name"))
                .to_owned(),
        });
    }
    test_parcel_bands(&bands)
}

/// A region config the way `region_stop.rs`'s own tests build one: the ini
/// shape [`RegionConfig::from_configs`] reads, with a listener port nothing
/// binds and a database URI nothing opens, carrying the fixture's own id and
/// name so the stop logs the region the recording named.
fn region_config(id: Uuid, name: &str, label: &str) -> RegionConfig {
    let server = Config::parse(
        "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
         [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
         [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
         [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
         [Map]\nGenerateMaptiles=false\n\
         [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
         ConnectionString=\"Data Source=127.0.0.1;Version=3\"\n",
    )
    .unwrap_or_else(|error| panic!("{label}: the server config: {error:?}"));
    let regions = Config::parse(&format!(
        "[{name}]\nRegionUUID={id}\nLocation=1000,1000\nInternalAddress=127.0.0.1\n\
         InternalPort=9100\nExternalHostName=127.0.0.1\n"
    ))
    .unwrap_or_else(|error| panic!("{label}: the regions config: {error:?}"));
    RegionConfig::from_configs(&server, &regions)
        .unwrap_or_else(|error| panic!("{label}: {error:?}"))
}

fn simulation(config: &RegionConfig, label: &str) -> SimulationState {
    // Nothing admits an agent in these tests, so the receiving end is not held;
    // `SimulationState::new` only stores the sender.
    let (agents, _accepted) = tokio::sync::mpsc::channel(4);
    let caps = CapsRegistry::new("http://127.0.0.1:9")
        .unwrap_or_else(|error| panic!("{label}: {error:?}"));
    SimulationState::new(config, caps, agents)
}

/// One recorded case's world: the frame, the stop installed in the slot the
/// listener carries, the slot itself and the listener that answers the request.
struct World {
    frame: Arc<TerrainFrame>,
    stop: Arc<RegionStop>,
    slot: Arc<StopSlot>,
    admin: RemoteAdmin,
}

fn build(region: &Value, label: &str) -> World {
    let id = uuid_of(region, "id", label);
    let name = region["name"]
        .as_str()
        .unwrap_or_else(|| panic!("{label}: a name"))
        .to_owned();
    let frame = Arc::new(
        TerrainFrame::start_region(None, Some(mirror_region(region, label)))
            .unwrap_or_else(|error| panic!("{label}: {error}")),
    );
    // The stop is a real one and not a stand-in: the two destructive bodies run
    // it, and what it leaves behind — the region out of the manager, the flag
    // set — is the state the recording read.
    let config = region_config(id, &name, label);
    let stop = Arc::new(RegionStop::new(
        id,
        name.clone(),
        Some(Arc::clone(&frame)),
        simulation(&config, label),
        // The three seats this world leaves out, and the reasons differ.
        // `kick` would end the dispatch task that answers this very call, so
        // `RegionStop::stop` tells each session down over its own cancel per
        // `Scene.Close`'s presence loop, which is what docs/found/Q690.md
        // records; `chat` belongs to a stage this world never built; and
        // production's `save` is a sender-only clone of the process's backup
        // writer, which this world has none of.
        None,
        None,
        None,
        STOP_BOUND,
    ));
    let slot = Arc::new(StopSlot::new());
    slot.install(Arc::clone(&stop));
    let admin = RemoteAdmin::new(&settings(PASSWORD))
        .unwrap_or_else(|error| panic!("{label}: {error:?}"))
        .with_region(AdminRegion {
            id,
            name,
            frame: Some(Arc::clone(&frame)),
            stop: Arc::clone(&slot),
        });
    World {
        frame,
        stop,
        slot,
        admin,
    }
}

/// Every recorded case, end to end: the pin's reply byte for byte, the plugin's
/// log lines, the state the region was in afterwards, and the parcels it held.
///
/// The destructive pair is the point of the file. A delete and a close both run
/// the region's stop, and after either the manager holds no scene for the
/// region — which is what the recording's two twice-cases read at their second
/// call, and what [`StopSlot::live`] answers here. A delete additionally runs
/// the object door before it closes, and a close does not; the recording's own
/// instrumentation names that call, so the pair of lines is compared and not
/// read off a count, because every recorded region holds no scene objects and a
/// count would compare 0 with 0. That comparison is a claim about the pin and
/// not about this port; [`only_the_delete_reaches_the_object_door_a_stopped_frame_refuses`]
/// carries the port's half.
#[tokio::test]
async fn the_recorded_region_cases_answer_what_the_pin_answered() {
    let recorded = fixture();
    let region = &recorded["region"];
    let name = region["name"].as_str().expect("a name").to_owned();
    let closed = format!("CloseScene {name}");
    let cases = recorded["cases"].as_array().expect("the cases");
    // An empty or short section would satisfy every assert below while
    // comparing nothing, so the count is asserted first.
    assert_eq!(
        cases.len(),
        59,
        "the fixture carries 59 region-lifecycle cases"
    );

    let (_subscriber, lines) = capture();
    let mut shared: Option<World> = None;
    let mut previous: Option<(&str, &str)> = None;
    for case in cases {
        let label = case["label"].as_str().expect("a label");
        let method = case["method"].as_str().expect("a method");
        // The recording's own safety net. A body that threw past `InvokeXmlRpcMethod`'s
        // catch at 232–239 lands in `threw` instead of in `reply_hex`, so a case that
        // carries one has no reply to compare and the assertion below names it rather
        // than leaving the reply comparison to fail on a missing member.
        let threw = case
            .get("threw")
            .unwrap_or_else(|| panic!("{label}: the recording carries no `threw`"));
        assert!(
            threw.is_null(),
            "{label}: the pinned body threw past the plugin's catch: {threw}"
        );
        let second = label.ends_with(SECOND_CALL);
        let world = if second {
            let (before, before_method) =
                previous.unwrap_or_else(|| panic!("{label}: a second call with no first"));
            assert!(
                !before.ends_with(SECOND_CALL),
                "{label}: three calls share one world and the fixture records no third"
            );
            assert_eq!(before_method, method, "{label}: the pair is not one method");
            shared
                .take()
                .expect("{label}: the pair does not share a world")
        } else {
            build(region, label)
        };
        previous = Some((label, method));

        // The pin's logger, captured for this request only. `handle` is async
        // but this runtime is current-thread, so the body's lines land on the
        // thread that installed the default above.
        lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
        let request = case["request"].as_str().expect("a request");
        let caller = "127.0.0.1".parse().expect("the recorded caller");
        let reply = world.admin.handle(request.as_bytes(), caller, false).await;
        let Reply::Xml { body, cors: true } = reply else {
            panic!(
                "{label}: the pin's answer is the XML reply a found method carries, with the CORS header 1260 adds"
            );
        };
        assert_eq!(
            body,
            hex(case["reply_hex"].as_str().expect("hex")),
            "{label}: the reply the pinned InvokeXmlRpcMethod wrote"
        );
        let captured = {
            let buffer = lines.lock().unwrap_or_else(|poison| poison.into_inner());
            captured_messages(&buffer)
        };
        assert_eq!(
            captured,
            plugin_lines(case, label),
            "{label}: the plugin's log lines"
        );

        // The state the recording read after the call. The pin's two manager
        // lookups read one dictionary, so both are compared against the one
        // flag and against each other.
        let state = &case["state"];
        let in_manager = state["in_manager_by_id"].as_bool().expect("a flag");
        assert_eq!(
            state["in_manager_by_name"].as_bool().expect("a flag"),
            in_manager,
            "{label}: the two lookups read one dictionary"
        );
        assert_eq!(
            world.slot.live(),
            in_manager,
            "{label}: the manager holds the region"
        );
        assert_eq!(
            world.stop.stopping(),
            state["shutting_down"].as_bool().expect("a flag"),
            "{label}: the stop ran"
        );

        // The parcels the region holds afterwards, read through the no-op door
        // the way `tests/reset_land.rs` reads them: the body drops the door's
        // answer, so the store is read behind the request. A stopped frame
        // serves no door, so a case whose stop ran is compared above instead.
        if !state["shutting_down"].as_bool().expect("a flag") {
            let map = world
                .frame
                .reset_land(ResetLand {
                    group: None,
                    music: None,
                    flags: None,
                })
                .expect("the frame serves")
                .wait()
                .await
                .expect("the answer")
                .expect("the region holds a map");
            let expected = state["parcels"].as_array().expect("the parcels");
            assert_eq!(
                map.parcels().len(),
                expected.len(),
                "{label}: the parcel count"
            );
            for (parcel, record) in map.parcels().iter().zip(expected) {
                assert_eq!(
                    parcel.local_id,
                    record["local_id"].as_i64().expect("a local id") as i32,
                    "{label}: local_id"
                );
                assert_eq!(
                    parcel.name,
                    record["name"].as_str().expect("a name"),
                    "{label}: name"
                );
                assert_eq!(
                    parcel.owner.to_string(),
                    record["owner"].as_str().expect("an owner"),
                    "{label}: owner"
                );
                assert_eq!(
                    parcel.group.to_string(),
                    record["group"].as_str().expect("a group"),
                    "{label}: group"
                );
                assert_eq!(
                    parcel.flags,
                    record["flags"].as_u64().expect("flags") as u32,
                    "{label}: flags"
                );
            }
        }

        // The object door, on a world the case itself ran to its end. A pair's
        // second call shares its predecessor's instrumentation, so the list is
        // read per world and not per call, and the second call is left out.
        if !second {
            let application = state["application"].as_array().expect("the application");
            let ran_objects = application.iter().any(|line| {
                line.as_str()
                    .is_some_and(|line| line.starts_with("DeleteAllSceneObjects"))
            });
            if state["shutting_down"].as_bool().expect("a flag") {
                assert!(
                    application
                        .iter()
                        .any(|line| line.as_str() == Some(closed.as_str())),
                    "{label}: the pin closed the scene"
                );
                assert_eq!(
                    ran_objects,
                    method == DELETE_REGION,
                    "{label}: only the delete runs the object door before it closes"
                );
            }
        }
        shared = if second { None } else { Some(world) };
    }
}

/// One `<i4>` member of a serialized reply, as the number it carries.
fn integer_member(reply: &str, member: &str) -> i64 {
    let at = reply
        .find(&format!("<name>{member}</name>"))
        .unwrap_or_else(|| panic!("the reply carries no {member} member"));
    let rest = &reply[at..];
    let start = rest
        .find("<i4>")
        .unwrap_or_else(|| panic!("the {member} member is not an i4"))
        + "<i4>".len();
    let end = start
        + rest[start..]
            .find("</i4>")
            .unwrap_or_else(|| panic!("the {member} member is not closed"));
    rest[start..end]
        .parse()
        .unwrap_or_else(|error| panic!("the {member} member is not a number: {error}"))
}

/// One `<name>X</name>…</member>` block of a serialized reply, verbatim, so a
/// member's markup is compared against a recording and not restated here.
fn member_markup<'a>(reply: &'a str, member: &str) -> &'a str {
    let at = reply
        .find(&format!("<name>{member}</name>"))
        .unwrap_or_else(|| panic!("the reply carries no {member} member"));
    let rest = &reply[at..];
    let end = rest
        .find("</member>")
        .map(|end| end + "</member>".len())
        .unwrap_or_else(|| panic!("the {member} member is not closed"));
    &rest[..end]
}

/// The recording of the pin's own `Scene.GetHealth`, which owns the arithmetic
/// behind the query's two numbers. It is `tools/region-health-oracle`'s
/// fixture, replayed here through the wire rather than through `read_at`.
fn health_fixture() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/region-health/health.json"
    );
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {path}: {error}"));
    let value: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {path}: {error}"));
    // Every file the oracle writes carries the pin it was recorded at, so a
    // fixture left behind by an older pin cannot stand in for the current one.
    assert_eq!(
        value["pin"].as_str(),
        Some(PIN10),
        "{path} is recorded at Pin10"
    );
    value
}

/// The query's `health` and `flags` are the pair the pin's `Scene.GetHealth`
/// recorded for a region whose stamps are all inside their windows, and not the
/// zeros the remote admin's own recording carries.
///
/// Two recordings meet here and the test needs both. `regions.json` answers the
/// query with `health` 0 and `flags` 0, because the oracle's scene never
/// heartbeats, so a body that hardcoded that pair would answer the recorded
/// case and pass a test that only compared against it. `health.json` is the
/// recording of `GetHealth` itself over twenty-three stamp sets, and its
/// `every_stamp_fresh_with_a_login` is the set a live region reads: every stamp
/// inside its window, the login written, the region past its first heartbeat.
/// This stamps the frame under test to that set, drives the query through the
/// real dispatch, and compares the two numbers and the message member against
/// what the two recordings wrote.
///
/// What it does not compare against is `frame.health().read()` on the object
/// under test, which is the frame's arithmetic answering itself and shows only
/// that the query forwards a reading — a body carrying the wrong pair would
/// still agree with it. The cadence that puts the stamps there is the next
/// test's: this one injects the whole stamp set, and
/// [`a_running_region_answers_the_idle_pair_the_pin_recorded`] answers the same
/// query from a region whose own threads write the frame tick and both packet
/// stamps.
#[tokio::test]
async fn the_query_answers_the_health_the_pin_recorded_and_not_the_recording_s_zeros() {
    let recorded = fixture();
    let region = &recorded["region"];
    let cases = recorded["cases"].as_array().expect("the cases");
    // The query case the pin answered by name, the one this test drives.
    let case = cases
        .iter()
        .find(|case| {
            case["method"].as_str() == Some("admin_region_query")
                && case["label"].as_str() == Some("admin_region_query by name")
        })
        .expect("the fixture carries a query by name");
    let label = "the query's health";
    let (_subscriber, _lines) = capture();

    // The remote admin's own recorded answer: the zeros, and the message's
    // markup, which is the empty `<string />` the pin's empty `out string`
    // serializes to.
    let recorded_query = case["reply"].as_str().expect("the recorded reply");
    // The `GetHealth` recording's answer for the stamps a live region holds.
    let health_recording = health_fixture();
    let health_case = health_recording["cases"]
        .as_array()
        .expect("the health cases")
        .iter()
        .find(|case| case["name"].as_str() == Some("every_stamp_fresh_with_a_login"))
        .expect("the health recording carries every stamp fresh with a login");
    let recorded_health = health_case["health"].as_i64().expect("a health");
    let recorded_flags = health_case["flags"].as_i64().expect("flags");
    assert_eq!(
        health_case["message"].as_str(),
        Some(""),
        "{label}: the recorded case carries a message, so the empty markup is not the pin's"
    );
    // The stamp set written below has to be the recorded one, or the pair is
    // compared across two different inputs.
    for field in [
        "first_heartbeat",
        "incoming_unwritten",
        "outgoing_unwritten",
        "login_unwritten",
    ] {
        assert_eq!(
            health_case[field].as_bool(),
            Some(false),
            "{label}: the recorded case does not have {field} clear"
        );
    }
    for field in [
        "frame_age_ms",
        "incoming_age_ms",
        "outgoing_age_ms",
        "login_age_ms",
    ] {
        assert_eq!(
            health_case[field].as_i64(),
            Some(0),
            "{label}: the recorded case does not have {field} at zero"
        );
    }
    // The pair has to differ from the recording's, or a body that hardcoded
    // those would answer both recordings and pass either way.
    assert_ne!(
        recorded_health,
        integer_member(recorded_query, "health"),
        "{label}: the two recordings answer the same health"
    );
    assert_ne!(
        recorded_flags,
        integer_member(recorded_query, "flags"),
        "{label}: the two recordings answer the same flags"
    );

    let world = build(region, label);
    let now = FrameHealth::now();
    world.frame.health().set_stamps(HealthStamps {
        first_heartbeat: false,
        last_frame_tick: now,
        last_incoming: now,
        last_outgoing: now,
        last_login: now,
    });
    let request = case["request"].as_str().expect("a request");
    let caller = "127.0.0.1".parse().expect("the recorded caller");
    let reply = world.admin.handle(request.as_bytes(), caller, false).await;
    let Reply::Xml { body, cors: true } = reply else {
        panic!("{label}: the query answers the XML reply");
    };
    let text = String::from_utf8_lossy(&body);
    assert_eq!(
        integer_member(&text, "health"),
        recorded_health,
        "{label}: the reply does not carry the health the pin recorded for these stamps"
    );
    assert_eq!(
        integer_member(&text, "flags"),
        recorded_flags,
        "{label}: the reply does not carry the flags the pin recorded for these stamps"
    );
    assert_eq!(
        member_markup(&text, "message"),
        member_markup(recorded_query, "message"),
        "{label}: the reply's message member is not the one the pin wrote"
    );
    // The reply the recording wrote is the same shape with zeros in the two
    // numbers, so the shape is compared against it and not restated here.
    assert!(
        text.contains("<name>success</name><value><boolean>1</boolean></value>"),
        "{label}: the recorded query answers success"
    );
    assert!(
        !recorded_query.contains("<name>error</name>"),
        "{label}: the recorded query carries no error member"
    );
}

/// A running region answers the query the way the pin answers an idle one, and
/// from the region's own threads rather than from an injected stamp set: the
/// frame ticks on its own thread and the circuit server's packet-liveness task
/// writes the two packet stamps, so the pair the reply carries is the
/// recording's `every_stamp_fresh_no_login`: health 4 and flags 7. That pair is
/// neither the zeros `regions.json` answers nor the 5 the case above compares,
/// so a body that hardcoded either fails here, and a body that reads
/// `frame.health()` under a region whose packets never move answers 0 and fails
/// here too. The one stamp written below is the login's age, which stands in for
/// the uptime of the host the recording was taken on and not for an activity of
/// this region.
#[tokio::test]
async fn a_running_region_answers_the_idle_pair_the_pin_recorded() {
    let recorded = fixture();
    let region = &recorded["region"];
    let cases = recorded["cases"].as_array().expect("the cases");
    let case = cases
        .iter()
        .find(|case| {
            case["method"].as_str() == Some("admin_region_query")
                && case["label"].as_str() == Some("admin_region_query by name")
        })
        .expect("the fixture carries a query by name");
    let label = "a running region's query";
    let (_subscriber, _lines) = capture();

    // The remote admin's own recorded answer: the zeros, and the message's
    // markup, which is the empty `<string />` the pin's empty `out string`
    // serializes to.
    let recorded_query = case["reply"].as_str().expect("the recorded reply");
    // The `GetHealth` recording's answer for a region nobody has logged into,
    // which is what an idle running region is.
    let health_recording = health_fixture();
    let idle = health_recording["cases"]
        .as_array()
        .expect("the health cases")
        .iter()
        .find(|case| case["name"].as_str() == Some("every_stamp_fresh_no_login"))
        .expect("the health recording carries an idle region with every stamp fresh");
    let recorded_health = idle["health"].as_i64().expect("a health");
    let recorded_flags = idle["flags"].as_i64().expect("flags");
    assert_eq!(
        idle["message"].as_str(),
        Some(""),
        "{label}: the recorded case carries a message, so the empty markup is not the pin's"
    );
    // The recorded case is one with no login inside the window, which is the
    // arm an idle region reads.
    assert_eq!(
        idle["login_unwritten"].as_bool(),
        Some(true),
        "{label}: the recorded case is not one without a login"
    );
    // The pair has to differ from the recording's, or a body that hardcoded
    // those would answer both recordings and pass either way.
    assert_ne!(
        recorded_health,
        integer_member(recorded_query, "health"),
        "{label}: the two recordings answer the same health"
    );
    assert_ne!(
        recorded_flags,
        integer_member(recorded_query, "flags"),
        "{label}: the two recordings answer the same flags"
    );

    let world = build(region, label);
    // The region's own circuit server, with the frame's health attached the way
    // `stage_listeners` attaches it. Nothing connects to it and no datagram
    // moves, so the two packet stamps are the liveness task's and the frame
    // tick is the frame thread's.
    let epoch = FrameHealth::now();
    let circuit = CircuitServer::bind()
        .await
        .unwrap_or_else(|error| panic!("{label}: {error:?}"))
        .with_frame_health(world.frame.health());

    // The frame's first heartbeat and the task's first write of each direction,
    // waited for rather than slept so a loaded host lengthens the wait instead
    // of reddening the test.
    let deadline = Instant::now() + Duration::from_secs(30);
    let started = loop {
        let stamps = world.frame.health().stamps();
        if !stamps.first_heartbeat && stamps.last_incoming > epoch && stamps.last_outgoing > epoch {
            break stamps;
        }
        assert!(
            Instant::now() < deadline,
            "{label}: the region never came up under its own threads"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    // The task iterates and does not only start: the outgoing stamp is rewritten
    // on its own cadence with no datagram in flight.
    let stamp_deadline = Instant::now() + Duration::from_secs(10);
    while world.frame.health().stamps().last_outgoing == started.last_outgoing {
        assert!(
            Instant::now() < stamp_deadline,
            "{label}: the packet liveness task stopped stamping the region"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // The one stamp written, and it is an age rather than an activity. The pin
    // reads the login bonus off `EnvironmentTickCountSubtract(m_LastLogin)`
    // (Scene.cs 6109–6110), which with no login written is the tick since boot,
    // so the recording's idle case answers 4 only on a host past that window —
    // the oracle refuses to record a case below 300000 ms for exactly that
    // reason (Q805). Ferroan's clock epoch is the process's first reading, so a
    // young process reads an unwritten login as recent and answers 5; writing
    // the stamp an age past the window is the recorded host's reading, and the
    // frame tick and both packet stamps stay the region's own, which is what
    // this test is about.
    world
        .frame
        .health()
        .note_login(FrameHealth::now().wrapping_sub(LOGIN_WINDOW_MS + 1));

    let request = case["request"].as_str().expect("a request");
    let caller = "127.0.0.1".parse().expect("the recorded caller");
    let reply = world.admin.handle(request.as_bytes(), caller, false).await;
    let Reply::Xml { body, cors: true } = reply else {
        panic!("{label}: the query answers the XML reply");
    };
    let text = String::from_utf8_lossy(&body);
    assert_eq!(
        integer_member(&text, "health"),
        recorded_health,
        "{label}: a running region does not answer the health the pin recorded for an idle one"
    );
    assert_eq!(
        integer_member(&text, "flags"),
        recorded_flags,
        "{label}: a running region does not answer the flags the pin recorded for an idle one"
    );
    assert_eq!(
        member_markup(&text, "message"),
        member_markup(recorded_query, "message"),
        "{label}: the reply's message member is not the one the pin wrote"
    );
    // The server leaves with the test, and its task leaves with the server.
    drop(circuit);
}

/// The store's shape at the pinned `EstateStore` migration, the same template
/// `tests/create_region.rs` builds. Two test binaries cannot share a const, and
/// this file's estate rows are the only other place in the crate that needs
/// one.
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

/// The seed row's insert, in the column order the store's own create uses. The
/// SQLite `write_estate` only updates, so the row the region is linked to has
/// to exist before the body can write it.
const SEED_SQL: &str = "INSERT INTO estate_settings (
        EstateID, EstateName, AllowLandmark, AllowParcelChanges, AllowSetHome,
        ParentEstateID, BillableFactor, PricePerMeter, RedirectGridX, RedirectGridY,
        UseGlobalTime, FixedSun, SunPosition, AllowVoice, AllowDirectTeleport,
        DenyAnonymous, DenyIdentified, DenyTransacted, AbuseEmailToEstateOwner,
        BlockDwell, EstateSkipScripts, ResetHomeOnTeleport, TaxFree, PublicAccess,
        AbuseEmail, EstateOwner, DenyMinors, AllowEnviromentOverride
    ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28)";

async fn seed_estate(pool: &Pool, estate_id: u32, name: &str, owner: Uuid, public: bool) {
    let defaults = ferroan_scene::default_stored(estate_id);
    let sqlite = pool.sqlite().expect("a SQLite pool");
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
        .bind(i64::from(public))
        .bind(defaults.abuse_email.clone())
        .bind(owner.as_hyphenated().to_string())
        .bind(i64::from(defaults.deny_minors))
        .bind(i64::from(defaults.allow_environment_override))
        .execute(sqlite)
        .await
        .expect("the seed row");
}

/// One recorded `StoreEstateSettings` line, read into the four fields the pin
/// wrote: the estate's id, its name, its owner and the `PublicAccess` it
/// stored.
fn recorded_estate_call(line: &str, label: &str) -> (u32, String, Uuid, bool) {
    let tail = line
        .strip_prefix("StoreEstateSettings id=")
        .unwrap_or_else(|| panic!("{label}: the recorded estate call: {line:?}"));
    let (id, tail) = tail
        .split_once(" name=")
        .unwrap_or_else(|| panic!("{label}: the recorded estate call: {line:?}"));
    let (name, tail) = tail
        .split_once(" owner=")
        .unwrap_or_else(|| panic!("{label}: the recorded estate call: {line:?}"));
    let (owner, public) = tail
        .split_once(" public=")
        .unwrap_or_else(|| panic!("{label}: the recorded estate call: {line:?}"));
    let public = match public {
        "True" => true,
        "False" => false,
        other => panic!("{label}: the recorded public access {other:?}"),
    };
    let id: u32 = id
        .parse()
        .unwrap_or_else(|error| panic!("{label}: the recorded estate id {id}: {error}"));
    let owner = Uuid::parse_str(owner)
        .unwrap_or_else(|error| panic!("{label}: the recorded estate owner {owner}: {error}"));
    (id, name.to_owned(), owner, public)
}

/// `modify_region`'s estate half: the row the pin stored and the one it left.
///
/// Every recorded modify case runs against a store seeded from the fixture's
/// region and linked to it, and the row is read back after the request. Where
/// the recording wrote a `StoreEstateSettings` line, the row carries that
/// line's owner and `PublicAccess`; where the body refused — an unknown region,
/// no region member, a wrong password, and the empty `public` member the pin's
/// `GetBoolean` null-dereferences — the row stands at its seed, which is what
/// keeps a body that wrote before it parsed from passing.
///
/// The one recorded modify case this test leaves out is the non-persistent
/// region: the pin stores only `if (scene.RegionInfo.Persistent)`
/// (`RemoteAdminPlugin.cs` 1095-1096) and Ferroan's region config carries no
/// `persistent` key, so the port writes where the pin does not.
/// [docs/found/Q690.md](../../../docs/found/Q690.md) records it, and the skip
/// below is counted so a fixture that grew a second one cannot pass silently.
#[tokio::test]
async fn the_public_member_reaches_the_estate_store_the_recording_writes() {
    let recorded = fixture();
    let region = &recorded["region"];
    let region_id = uuid_of(region, "id", "the estate store");
    let estate_id = region["estate_id"].as_u64().expect("an estate id") as u32;
    let estate_owner = uuid_of(region, "estate_owner", "the estate store");
    let public = region["public_access"].as_bool().expect("a flag");
    let cases = recorded["cases"].as_array().expect("the cases");
    // An empty or short section would satisfy every assert below while
    // comparing nothing, so the counts are asserted first.
    let modify: Vec<&Value> = cases
        .iter()
        .filter(|case| case["method"].as_str() == Some(MODIFY_REGION))
        .collect();
    assert_eq!(modify.len(), 25, "the fixture carries 25 modify cases");

    let (_subscriber, _lines) = capture();
    let mut stored = 0usize;
    let mut refused = 0usize;
    let mut skipped = 0usize;
    for case in modify.iter() {
        let label = case["label"].as_str().expect("a label").to_owned();
        let state = &case["state"];
        if !state["persistent"].as_bool().expect("a flag") {
            skipped += 1;
            continue;
        }
        let calls: Vec<&str> = state["estate_calls"]
            .as_array()
            .expect("the estate calls")
            .iter()
            .map(|line| line.as_str().expect("an estate call"))
            .collect();
        // The recording's own call names the estate, so the seed carries the
        // name it carries and not one this file invents.
        let recorded_call = match calls.as_slice() {
            [call] => Some(recorded_estate_call(call, &label)),
            [] => None,
            other => panic!("{label}: the recording carries {other:?}"),
        };
        let estate_name = recorded_call
            .as_ref()
            .map_or("Lifecycle Estate", |(_, name, _, _)| name.as_str())
            .to_owned();

        // Q886: the folder is this run's own. The guard names it with the
        // process id, a nanosecond stamp and a sequence, so two runs sharing
        // one `TMPDIR` never reach the same path, and it removes the folder
        // when it drops. A fixed `ferroan-q690-estate-{index}` let the second
        // run's stale removal delete the first's folder while its database was
        // open, and the schema statement then answered `disk I/O error`.
        //
        // The guard is declared before the pool and the closer, so it drops
        // after both, and the closer is taken straight after the connect and
        // before the pool moves into the context below, so all three outlive
        // the body on every path out of it. That is the ordering
        // `docs/TESTING.md`'s scratch-space section asks for and the `caught`
        // pattern the auth and account database tests use, and it is what the
        // failure path needs: an assertion that fails anywhere in the
        // body used to skip the awaited close, and the guard's drop then
        // retried the removal for its five seconds against the pool's open
        // handles and gave up. Windows refuses to delete a file a handle still
        // holds, so there the folder stayed behind; Linux hides it by
        // unlinking a file a handle still holds, which is why the strace of the
        // unfixed test shows `unlinkat` on `estate.sqlite` before any `close`
        // of the descriptor the pool opened it with. `finish` below awaits the
        // close first and only then re-raises the body's own assertion, so the
        // test fails with the assertion's message and not with the folder's.
        let scratch = ferroan_testkit::TempDir::new("ferroan-q690-estate");
        let root = scratch.path().to_path_buf();
        let db_path = root.join("estate.sqlite");
        std::fs::write(&db_path, []).unwrap_or_else(|error| panic!("{label}: {error}"));
        let connection = format!("Data Source={};Version=3", db_path.display());
        let pool = Pool::connect(Backend::Sqlite, &connection)
            .await
            .unwrap_or_else(|error| panic!("{label}: {error:?}"));
        let closer = pool.closer();
        // The body owns what it uses, because `caught` boxes the future as
        // `'static`: the fixture's case and the pin's region are cloned for it,
        // and the pool moves in.
        let case_owned = (*case).clone();
        let region_owned = region.clone();
        // The body returns which of the two outcomes its own assertions
        // established, and the census after the loop counts that answer, so
        // the count records what the body proved, not what the recording's
        // call list predicted before the body ran. A body that panicked
        // answers nothing: `finish` re-raises its assertion instead of
        // returning.
        let outcome = ferroan_testkit::caught(async move {
            {
                let sqlite = pool.sqlite().expect("a SQLite pool");
                for statement in SCHEMA {
                    sqlx::query(statement)
                        .execute(sqlite)
                        .await
                        .unwrap_or_else(|error| panic!("{label}: {error}"));
                }
            }
            seed_estate(&pool, estate_id, &estate_name, estate_owner, public).await;
            ferroan_scene::link_region(&pool, region_id, estate_id)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error:?}"));

            let world = build(&region_owned, &label);
            // The context owns the pool the way `serve` builds it, so the store the
            // body writes is reached through the context and not a second handle.
            let context = Arc::new(CreateContext::new(
                SceneRegistry::new(Vec::new()),
                Some(pool),
                String::new(),
                std::path::PathBuf::new(),
                None,
                None,
                None,
                None,
            ));
            let store = context.estate.as_ref().expect("the store");
            let admin = RemoteAdmin::new(&settings(PASSWORD))
                .unwrap_or_else(|error| panic!("{label}: {error:?}"))
                .with_create_context(Some(Arc::clone(&context)))
                .with_region(AdminRegion {
                    id: region_id,
                    name: region_owned["name"].as_str().expect("a name").to_owned(),
                    frame: Some(Arc::clone(&world.frame)),
                    stop: Arc::clone(&world.slot),
                });

            let request = case_owned["request"].as_str().expect("a request");
            let caller = "127.0.0.1".parse().expect("the recorded caller");
            let reply = admin.handle(request.as_bytes(), caller, false).await;
            let Reply::Xml { body, cors: true } = reply else {
                panic!("{label}: the body answers the XML reply");
            };
            assert_eq!(
                body,
                hex(case_owned["reply_hex"].as_str().expect("hex")),
                "{label}: the reply the pinned InvokeXmlRpcMethod wrote"
            );

            let row = ferroan_scene::load_estate(store, region_id)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error:?}"))
                .expect("{label}: the linked estate is stored");
            let stored_case = match recorded_call {
                Some((id, name, owner, stored_public)) => {
                    assert_eq!(id, estate_id, "{label}: the recording's estate id");
                    assert_eq!(name, row.name, "{label}: the recording's estate name");
                    assert_eq!(owner, row.owner, "{label}: the recording's estate owner");
                    assert_eq!(
                        stored_public, row.public_access,
                        "{label}: the recording's public access"
                    );
                    assert_eq!(
                        stored_public,
                        case_owned["state"]["public_access"]
                            .as_bool()
                            .expect("a flag"),
                        "{label}: the recording's two readings of the estate agree"
                    );
                    true
                }
                None => {
                    assert_eq!(
                        row.public_access, public,
                        "{label}: a refusal leaves the stored estate where it stood"
                    );
                    false
                }
            };
            // `admin` holds an `Arc` clone of the context, so dropping the local
            // drops one reference and leaves the context, and the pool inside it,
            // alive; and a plain drop of a sqlx pool does not wait for its
            // connection tasks either. The three drops run at the end of the
            // body, so the closer below closes a pool no holder still
            // references. A body that panicked never reaches them: `caught`
            // drops the body's state when its own temporary ends, which is
            // before the close below, so the handles are released on the
            // unwind path too.
            drop(world);
            drop(admin);
            drop(context);
            stored_case
        })
        .await;
        // The close is awaited here, after the body has answered and before the
        // guard drops, on the failing path as well as the passing one: the
        // runtime is still the test's own and drives sqlx's connection-return
        // tasks. `finish` then re-raises the body's own assertion once the
        // folder is gone, or reddens the test if the folder survived the close.
        closer.close().await;
        let stored_case = scratch.finish(outcome);
        if stored_case {
            stored += 1;
        } else {
            refused += 1;
        }
    }
    // The census: every modify case is stored, refused or the one non-persistent
    // skip, and the skip and the refusals are the counts this file claims, so a
    // fixture that grew a case cannot pass on the old ones alone.
    assert_eq!(
        stored + refused + skipped,
        modify.len(),
        "every recorded modify case is answered here"
    );
    assert_eq!(skipped, 1, "one recorded region is not persistent");
    assert_eq!(refused, 6, "six recorded modify cases refuse");
    assert_eq!(stored, 18, "eighteen recorded modify cases store");
}

/// One recorded case, by its label.
fn case_by_label(recorded: &Value, label: &str) -> Value {
    recorded["cases"]
        .as_array()
        .expect("the cases")
        .iter()
        .find(|case| case["label"].as_str() == Some(label))
        .unwrap_or_else(|| panic!("the fixture carries no case {label:?}"))
        .clone()
}

/// Only the delete reaches the object door: a stopped frame refuses it, and the
/// refusal is the reply delete gives.
///
/// The recording cannot carry this, and the first test above says why. The pin's
/// scene holds no objects and is running when every case fires, so
/// `objects_before` and `objects_after` are 0 in all 59 and the door leaves no
/// trace in a reply — its only trace is the pin's own instrumentation in
/// `state.application`, which that test reads as a fact about the pin. What no
/// test then witnessed was that this port's delete runs the door
/// (`OpenSimBase.cs` 705) and its close does not (`CloseRegion`, 757–769): a
/// delete body that dropped the call would answer the very `success` the pin
/// answered on every recorded case.
///
/// A stopped frame is the state in which the call is visible from outside, and
/// `tests/remote_admin.rs`'s `the_alert_to_a_stopped_frame_rides_the_catch_shape`
/// is the precedent for reading it this way — the request is either refused at
/// the send or queued and dropped unanswered, and delete's two arms answer the
/// one throw, so the reply does not depend on how the worker's exit interleaves.
/// Close never asks the frame, so on the same stopped frame it answers the
/// recording's own bytes, and the pair is what says the door belongs to delete
/// alone.
#[tokio::test]
async fn only_the_delete_reaches_the_object_door_a_stopped_frame_refuses() {
    let recorded = fixture();
    let region = &recorded["region"];
    let caller = "127.0.0.1".parse().expect("the recorded caller");

    let world = build(region, "the object door's delete");
    world.frame.stop();
    let request = case_by_label(&recorded, "admin_delete_region by name")["request"]
        .as_str()
        .expect("a request")
        .to_owned();
    let Reply::Xml { body, .. } = world.admin.handle(request.as_bytes(), caller, false).await
    else {
        panic!("a stopped frame still answers the dispatch");
    };
    let text = String::from_utf8(body).expect("the reply is utf-8");
    assert!(
        text.contains("the region's scene is not running"),
        "the door's refusal rides the pin's catch at 232–239: {text}"
    );
    assert!(
        text.contains("<name>success</name><value><boolean>0</boolean>"),
        "the refusal answers success 0 and not the pin's success 1: {text}"
    );
    assert!(
        !text.contains("region_name"),
        "the throw carries no members of its own, so the reply names no region: {text}"
    );
    drop(world);

    let world = build(region, "the object door's close");
    world.frame.stop();
    let request = case_by_label(&recorded, "admin_close_region by name")["request"]
        .as_str()
        .expect("a request")
        .to_owned();
    let Reply::Xml { body, .. } = world.admin.handle(request.as_bytes(), caller, false).await
    else {
        panic!("a stopped frame still answers the dispatch");
    };
    assert_eq!(
        body,
        hex(
            case_by_label(&recorded, "admin_close_region by name")["reply_hex"]
                .as_str()
                .expect("hex")
        ),
        "the same stopped frame answers close the recording's bytes, which is what \
         says close never asked the door"
    );
}
