// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q544's grid names and URIs recording against the pin:
//! `fixtures/script-oracle/grid-info.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds six sections. `shipped` is the shipped stance, no
//! `[OSSL]` key at all, on the test scene's own `SceneGridInfo` — the one
//! `Scene.cs` 948 builds from the scene's empty config and
//! `RegionInfo.ServerURI` (`SceneHelpers.cs` 151) — on which the two
//! ungated names answer the pin's defaults and the first Moderate call dies
//! with the gate's threat-level refusal. `threat`, `configured` and
//! `lowercase-key` raise the maximum to `Moderate` so the six calls answer:
//! the shipped defaults, a configured `SceneGridInfo` whose two name sections
//! exercise the later-section-overwrites rule and whose two URIs exercise the
//! `OSHHTPHost` normalization (lower-casing, the trailing slash, the default
//! port), and the constructor's lowercase `gridname` fallback. `allow-line`
//! reads the per-function `Allow_` line both ways, and `switch-off` is the
//! master switch off, on which the two names still answer — the
//! `gate=none` markers' stance — and the gated call dies with the bare
//! `Check()`'s text.
//!
//! Every section records the config it ran under — the `ossl` lines, the
//! `service` lines of the `[GridInfoService]` keys, the `gridinfo` lines of
//! the scene grid config it installed and the `server-uri` the harness's
//! scene carries — and the replay rebuilds the frame's config from those
//! lines alone, resolves [`crate::grid_info::GridInfo`] from it the way the
//! region crate resolves it (`crates/ferroan-region/src/main.rs`), installs
//! it through [`TerrainFrame::set_grid_info`] and drives the recorded script
//! through `start_region_script`. The pin splits the readings across two
//! config sources — the scene's grid config and the engine's `[OSSL]` and
//! `[GridInfoService]` — and the merged ini is the same readings: the three
//! key families never read each other's sections.
//!
//! The rules the recording cannot carry are tested beside the replay: the
//! DNS step the pin's `GridInfo` constructor runs and Ferroan skips
//! (`grid_info.rs`'s header and `docs/found/Q544.md`), and the estate-form
//! `Allow_` grants the shipped ini carries, which `NoWorld` refuses for every
//! caller under D229 — the recording holds the `true` and `false` forms the
//! gate reads without a world.
//!
//! The runs' end state is read back from Ferroan's own script thread, not
//! only from the recording: every section test compares the `terminated=`
//! stop against the outcome and kill note Ferroan answers, and the run state
//! and leftover queue depth through the thread's observation seam — the
//! finishing sections' held session against the recorded `state` and `queue`
//! lines, the killing sections' released session against the `state Killed`,
//! `on-run-queue false` and `queue 0` death lines, a kill leaving nothing
//! held, runnable, on the run queue or queued. The `status` record's enable
//! fields have no Ferroan read-back, so `every_recorded_run_figure_is_compared`
//! holds every figure of every section on the recording's side.

use super::*;
use ferroan_scripting::scene_ids::{
    SCENE_GET_GRID_CUSTOM, SCENE_GET_GRID_GATEKEEPER_URI, SCENE_GET_GRID_HOME_URI,
    SCENE_GET_GRID_LOGIN_URI, SCENE_GET_GRID_NAME, SCENE_GET_GRID_NICK,
};
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const GRID_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and its last note.
const GRID_WAIT: Duration = Duration::from_secs(60);

/// The part and the item the replay drives. The oracle rezzes with the item
/// id its own harness draws, which the recording does not carry; the part's
/// UUID is what the region start's owner resolves to.
const GRID_PART: u128 = 0x5440_0001;
const GRID_ITEM: u128 = 0x5440_0011;

/// The ini's `[Startup]` base: the frame's physics start reads it, as the
/// creation replay's does. Every section's own keys are appended from the
/// recording's lines.
const GRID_BASE_INI: &str =
    "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The harness scene's server URI (`SceneHelpers.cs` 151), which the
/// recording ties every section on its `server-uri` line: the `default_uri`
/// the pin's `GridInfo` constructor falls back to and the replay resolves
/// from.
const GRID_SERVER_URI: &str = "http://127.0.0.1:9000/";

/// The server URI's normalization: the `OSHHTPHost` `URI` of
/// `http://127.0.0.1:9000/` — the trailing slash cut, the host and port kept.
const GRID_SERVER_URI_ANSWER: &str = "http://127.0.0.1:9000";

/// The pin's default grid name (`GridInfo.cs` 474-475).
const GRID_DEFAULT_NAME: &str = "Another bad configured grid";

/// The master switch's own stop text: the pin's bare `Check()` throws it
/// (`OsslGate.cs` 115-119), the upstream "funtions" typo and all.
const GRID_SWITCH_OFF_REFUSAL: &str = "OSSL Permission Error: All unsafe OSSL funtions disabled";

/// The shipped stance's refusal of `osGetGridHomeURI`: `Test`'s reason
/// (`OsslGate.cs` 208-212) inside `Check`'s wrap (121-128), with the reason's
/// own two spaces after "denied".
const GRID_SHIPPED_REFUSAL: &str = "OSSL Permission Error: osGetGridHomeURI \
     permission denied.  Allowed threat level is VeryLow but function threat \
     level is Moderate";

/// The `Allow_<fn> = false` refusal (`OsslGate.cs` 213-215).
const GRID_CUSTOM_DISABLED: &str =
    "OSSL Permission Error: osGetGridCustom disabled in region configuration";

/// One recorded section. Every field is `Option` or empty because the
/// sections do not all carry the same lines, and
/// `the_recording_is_what_the_row_names` asserts which ones each must hold.
struct GridSection {
    name: String,
    engine: Option<String>,
    ossl: Vec<String>,
    service: Vec<(String, String)>,
    gridinfo: Vec<(String, String, String)>,
    server_uri: Option<String>,
    script: Option<String>,
    asset: Option<String>,
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    status: Option<String>,
    on_run_queue: Option<String>,
    queue: Option<usize>,
}

impl GridSection {
    /// The recorded `terminated=` text of a stop, as the pin's status record
    /// carries it (`SchedulerHarness.StatusOf`).
    fn terminated(&self) -> Option<&str> {
        self.status
            .as_deref()?
            .split_once(" terminated=")
            .map(|(_, text)| text)
    }

    /// The asset key the oracle rezzed this section with, which the replay
    /// drives the recorded key on so the two runs' stops name the same key.
    fn asset_key(&self) -> &str {
        self.asset
            .as_deref()
            .unwrap_or_else(|| panic!("the {} section records no asset key", self.name))
    }

    /// The section's server URI, tied to the harness's own constant.
    fn server_uri(&self) -> &str {
        self.server_uri
            .as_deref()
            .unwrap_or_else(|| panic!("the {} section records no server-uri", self.name))
    }
}

/// The recording, its digest and its three input files, every tie checked:
/// the digest over the recording, the pin, the engine and the shape — six
/// sections in the order the oracle runs them.
struct GridRecording {
    sections: Vec<GridSection>,
}

impl GridRecording {
    fn section(&self, name: &str) -> &GridSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn new_section() -> GridSection {
    GridSection {
        name: String::new(),
        engine: None,
        ossl: Vec::new(),
        service: Vec::new(),
        gridinfo: Vec::new(),
        server_uri: None,
        script: None,
        asset: None,
        says: Vec::new(),
        state: None,
        status: None,
        on_run_queue: None,
        queue: None,
    }
}

fn grid_recording() -> GridRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/grid-info.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/grid-info.sha256");
    assert_eq!(
        grid_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<GridSection> = Vec::new();
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a grid-info.txt line has no key: {line}"));
        match key {
            "pin" => assert_eq!(rest, GRID_PIN, "grid-info.txt is not at the pin"),
            "section" => {
                sections.push(new_section());
                sections.last_mut().expect("a section was just pushed").name = rest.to_owned();
            }
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "grid-info.txt was not recorded on the pinned Phlox engine"
                );
                current(&mut sections).engine = Some(rest.to_owned());
            }
            "ossl" => current(&mut sections).ossl.push(rest.to_owned()),
            "service" => {
                let (name, value) = rest
                    .split_once(" = ")
                    .unwrap_or_else(|| panic!("a service line has no value: {line}"));
                current(&mut sections)
                    .service
                    .push((name.to_owned(), value.to_owned()));
            }
            "gridinfo" => {
                let (head, value) = rest
                    .split_once(" = ")
                    .unwrap_or_else(|| panic!("a gridinfo line has no value: {line}"));
                let (grid_section, grid_key) = head
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a gridinfo line has no key: {line}"));
                current(&mut sections).gridinfo.push((
                    grid_section.to_owned(),
                    grid_key.to_owned(),
                    value.to_owned(),
                ));
            }
            "server-uri" => current(&mut sections).server_uri = Some(rest.to_owned()),
            "script" => current(&mut sections).script = Some(rest.to_owned()),
            "asset" => current(&mut sections).asset = Some(rest.to_owned()),
            "said" => {
                let (channel, hex) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a said line has no hex: {line}"));
                let channel: i32 = channel
                    .parse()
                    .unwrap_or_else(|error| panic!("a said channel is not a number: {error}"));
                current(&mut sections).says.push((channel, hex_decode(hex)));
            }
            "state" => current(&mut sections).state = Some(rest.to_owned()),
            "status" => current(&mut sections).status = Some(rest.to_owned()),
            "on-run-queue" => current(&mut sections).on_run_queue = Some(rest.to_owned()),
            "queue" => {
                let count: usize = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("a queue count is not a number: {error}"));
                current(&mut sections).queue = Some(count);
            }
            other => panic!("an unknown grid-info.txt line key: {other}"),
        }
    }
    assert!(!sections.is_empty(), "grid-info.txt holds no section");
    GridRecording { sections }
}

fn current(sections: &mut [GridSection]) -> &mut GridSection {
    sections
        .last_mut()
        .expect("a grid-info.txt line before any section")
}

// ── The frame the replay drives ──────────────────────────────────────────────

/// The replay's one part, holding one stored running LSL item.
fn grid_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(GRID_PART);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(GRID_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// The section's keys as one region ini: the `[Startup]` base, the `[OSSL]`
/// lines, the `[GridInfoService]` lines and the `gridinfo` lines grouped by
/// their own sections. The "(shipped)" marker carries no key and adds nothing.
fn grid_ini(section: &GridSection) -> String {
    let mut ini = String::from(GRID_BASE_INI);
    let mut ossl = false;
    for line in &section.ossl {
        if line == "(shipped)" {
            continue;
        }
        if !ossl {
            ini.push_str("[OSSL]\n");
            ossl = true;
        }
        ini.push_str(line);
        ini.push('\n');
    }
    if !section.service.is_empty() {
        ini.push_str("[GridInfoService]\n");
        for (key, value) in &section.service {
            ini.push_str(key);
            ini.push_str(" = ");
            ini.push_str(value);
            ini.push('\n');
        }
    }
    let mut open: Option<String> = None;
    for (grid_section, key, value) in &section.gridinfo {
        if open.as_deref() != Some(grid_section.as_str()) {
            ini.push('[');
            ini.push_str(grid_section);
            ini.push_str("]\n");
            open = Some(grid_section.clone());
        }
        ini.push_str(key);
        ini.push_str(" = ");
        ini.push_str(value);
        ini.push('\n');
    }
    ini
}

/// A frame holding the replay's part, opened on the section's ini and given
/// the grid identity the region crate would resolve: [`GridInfo::from_config`]
/// over the same ini and the section's recorded `server-uri`, installed
/// through `set_grid_info` before the first script (the production order:
/// `load_terrain` installs it before logins, and the scripts start after).
fn grid_frame(section: &GridSection) -> TerrainFrame {
    let ini = grid_ini(section);
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![grid_part()],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(&ini).expect("the region ini parses"),
    )
    .expect("the frame opens");
    let config = Config::parse(&ini).expect("the region ini parses");
    let info = crate::grid_info::GridInfo::from_config(&config, section.server_uri());
    frame
        .set_grid_info(info)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the grid identity installs");
    frame
}

/// The region start of the replay's item through the frame, as the production
/// region start runs it, with the notes the sink carried until it went quiet.
fn start_grid(
    frame: &TerrainFrame,
    asset: &str,
    source: &str,
) -> (RegionScriptOutcome, Vec<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(GRID_ITEM),
        part_id: Uuid::from_u128(GRID_PART),
        asset_id: Uuid::parse_str(asset).expect("the recorded asset is a key"),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered");
    let mut notes = Vec::new();
    let mut wait = GRID_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = Duration::from_millis(250);
    }
    (outcome, notes)
}

/// The say lines the sink carried, in order. The pin's kill shout rides here
/// too, as the say it is: one chat message on `DEBUG_CHANNEL`.
fn sink_says(notes: &[RegionNote]) -> Vec<HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// Every said line against the recording's, byte for byte, channel and all.
fn assert_says(what: &str, got: &[HostSay], recorded: &GridSection) {
    assert_eq!(
        got.len(),
        recorded.says.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.says.len()
    );
    for (index, (got, want)) in got.iter().zip(&recorded.says).enumerate() {
        assert_eq!(
            got.channel, want.0,
            "the {what} section's line {index} is on channel {}, the pin recorded {}",
            got.channel, want.0
        );
        assert_eq!(
            &got.message,
            &want.1,
            "the {what} section's line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&got.message),
            String::from_utf8_lossy(&want.1)
        );
    }
}

/// The recording is of the source this test drives, and the stop the pin
/// recorded is the gate's — with the script killed and off the run queue —
/// and returns the recorded terminated text.
fn assert_stop(section: &GridSection, source: &str, refusal: &str) -> String {
    assert_eq!(
        section.script.as_deref(),
        Some(grid_sha256(source.as_bytes()).as_str()),
        "the {} section is not the recording of this source",
        section.name
    );
    let terminated = section
        .terminated()
        .unwrap_or_else(|| panic!("the {} section records no stop", section.name))
        .to_owned();
    assert_eq!(
        terminated, refusal,
        "the {} section's stop is not the gate's refusal",
        section.name
    );
    let status = section
        .status
        .as_deref()
        .unwrap_or_else(|| panic!("the {} section records no status", section.name));
    assert!(
        status.contains("RunState=Killed") && status.contains("GeneralEnable=False"),
        "the {} section's script is not killed: {status}",
        section.name
    );
    assert_eq!(
        section.on_run_queue.as_deref(),
        Some("false"),
        "the {} section's script is still on the run queue",
        section.name
    );
    assert_eq!(section.queue, Some(0), "the pin's run left events queued");
    terminated
}

/// Ferroan's own read-back of what the run left on its script thread: the
/// held session's run state by name and its posted queue's depth, or `None`
/// when the run released the session. The pin's harness reads the same facts
/// off its own scheduler (`SchedulerHarness.RunStateOf`, the posted
/// `EventQueue` count, `IsOnRunQueue`); Ferroan answers the run-queue and
/// queued-events half of those with one fact — a released session is off the
/// run queue and holds no events, and a held one is read between executes,
/// so it rests.
fn grid_session(frame: &TerrainFrame) -> Option<(String, usize)> {
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the frame's worker started no script thread");
    thread
        .session_state(Uuid::from_u128(GRID_ITEM))
        .expect("the thread answers the read-back")
        .map(|state| (state.runstate.name().to_owned(), state.queue.len()))
}

/// The finishing sections' comparison against Ferroan's own run: the held
/// session answers the recording's `state` and `queue` lines — the run state
/// by name, the leftover queue depth by count — as the timer replay reads
/// its session state back (`timer_run.rs`'s closing comparison).
fn assert_run_settled(section: &GridSection, frame: &TerrainFrame) {
    let (runstate, queue) = grid_session(frame).unwrap_or_else(|| {
        panic!(
            "the {} section's Ferroan run left no held session",
            section.name
        )
    });
    assert_eq!(
        Some(runstate.as_str()),
        section.state.as_deref(),
        "the {} section's Ferroan run state is not the recorded one",
        section.name
    );
    assert_eq!(
        Some(queue),
        section.queue,
        "the {} section's Ferroan run left a different queue depth",
        section.name
    );
}

/// The killing sections' comparison against Ferroan's own run: the gate's
/// kill releases the session, so nothing stays held — Ferroan's answer to
/// the recording's `state Killed`, `on-run-queue false` and `queue 0` death
/// lines, a dead script leaving nothing runnable, on the run queue or
/// queued.
fn assert_session_released(section: &GridSection, frame: &TerrainFrame) {
    let held = grid_session(frame);
    assert!(
        held.is_none(),
        "the {} section's recording says the script died and left nothing, and Ferroan still holds it: {held:?}",
        section.name
    );
}

/// One `status` record's fields, in the order the pin writes them
/// (`SchedulerHarness.StatusOf`): `Found`, `RunState`, `Enabled`,
/// `GeneralEnable`, `LocalDisable`, `queued` and `terminated`. The terminated
/// text carries spaces of its own, so it is split off before the rest is
/// split on the space between fields.
fn status_fields(status: &str) -> Vec<(&str, &str)> {
    let (head, terminated) = status
        .split_once(" terminated=")
        .unwrap_or_else(|| panic!("the status record carries no terminated field: {status}"));
    let mut fields: Vec<(&str, &str)> = head
        .split(' ')
        .map(|word| {
            let (name, value) = word
                .split_once('=')
                .unwrap_or_else(|| panic!("the status field {word} has no ="));
            (name, value)
        })
        .collect();
    fields.push(("terminated", terminated));
    fields
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is hex"))
        .collect()
}

fn grid_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One scene call driven straight at the frame's handler, the way the bridge
/// drives it (D181), with the arguments the call carries.
fn grid_call_answer(frame: &TerrainFrame, func: i32, args: SceneArgs) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                owner: SceneOwner::Part(Uuid::from_u128(GRID_PART)),
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                item: None,
                args,
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(GRID_WAIT)
        .expect("the frame did not answer")
}

fn grid_text(answer: SceneAnswer, what: &str) -> Vec<u8> {
    match answer {
        SceneAnswer::Value(SceneValue::Text(text)) => text,
        other => panic!("{what} did not answer a text: {other:?}"),
    }
}

// ── The recording's own shape ────────────────────────────────────────────────

/// What the row names, on the recording's side: the six sections in the
/// oracle's order, the engine and the server URI every section carries, the
/// config lines each stance runs under, the script hash of each source, six
/// distinct asset keys, and — the row's own distinctions — that the shipped
/// defaults, the configured values, the normalized URIs, the lowercase key,
/// the two `Allow_` forms and the switch-off answers are all recorded as
/// **different** text, not as the same text twice.
#[test]
fn the_recording_is_what_the_row_names() {
    let recording = grid_recording();
    let names: Vec<&str> = recording
        .sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "shipped",
            "threat",
            "configured",
            "lowercase-key",
            "allow-line",
            "switch-off"
        ],
        "the recording's sections are not the row's six"
    );

    let gated = include_str!("../../../../../fixtures/script-oracle/grid-info-gated.lsl");
    let all = include_str!("../../../../../fixtures/script-oracle/grid-info-all.lsl");
    let allow = include_str!("../../../../../fixtures/script-oracle/grid-info-allow.lsl");

    for section in &recording.sections {
        assert_eq!(
            section.engine.as_deref(),
            Some("InWorldz.Phlox"),
            "the {} section was not recorded on Phlox",
            section.name
        );
        assert_eq!(
            section.server_uri(),
            GRID_SERVER_URI,
            "the {} section's server-uri is not the harness scene's",
            section.name
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events queued",
            section.name
        );
    }

    // The script each section rezzed, tied to the fixture file it came from.
    for (name, source) in [
        ("shipped", gated),
        ("threat", all),
        ("configured", all),
        ("lowercase-key", all),
        ("allow-line", allow),
        ("switch-off", gated),
    ] {
        assert_eq!(
            recording.section(name).script.as_deref(),
            Some(grid_sha256(source.as_bytes()).as_str()),
            "the {name} section is not the recording of its source"
        );
    }

    // Six distinct asset keys: the loader's bytecode cache is keyed on it.
    let mut assets: Vec<&str> = recording
        .sections
        .iter()
        .map(|section| section.asset_key())
        .collect();
    let distinct = assets.len();
    assets.sort_unstable();
    assets.dedup();
    assert_eq!(assets.len(), distinct, "two sections share an asset key");

    // The shipped stance: no `[OSSL]` key, no `[GridInfoService]`, no scene
    // grid config — and the defaults' answers with the first refusal.
    let shipped = recording.section("shipped");
    assert_eq!(shipped.ossl, vec!["(shipped)".to_string()]);
    assert!(shipped.service.is_empty() && shipped.gridinfo.is_empty());
    assert_says_text(
        shipped,
        &["before", &format!("name=[{GRID_DEFAULT_NAME}]"), "nick=[]"],
    );
    assert_eq!(
        shipped.terminated(),
        Some(GRID_SHIPPED_REFUSAL),
        "the shipped section's stop is not the threat-level refusal"
    );

    // The threat stance: the ceiling the four gated calls need, and the
    // `[GridInfoService]` section — the `login` key's raw value with its
    // trailing slash, which a normalizing binding would drop.
    let threat = recording.section("threat");
    assert_eq!(
        threat.ossl,
        vec!["OSFunctionThreatLevel = Moderate".to_string()]
    );
    assert_eq!(
        threat.service,
        vec![
            (
                "login".to_string(),
                "http://login.ferroan.test:9001/".to_string()
            ),
            (
                "ferroan-grid-key".to_string(),
                "grid-custom-value".to_string()
            ),
        ],
        "the threat section's [GridInfoService] lines are not the set's"
    );
    assert_says_text(
        threat,
        &[
            &format!("name=[{GRID_DEFAULT_NAME}]"),
            "nick=[]",
            &format!("home=[{GRID_SERVER_URI_ANSWER}]"),
            &format!("gatekeeper=[{GRID_SERVER_URI_ANSWER}]"),
            "login=[http://login.ferroan.test:9001/]",
            "custom=[grid-custom-value]",
            "absent=[]",
            "empty=[]",
            "done",
        ],
    );

    // The configured stance: the five grid config lines, the later name
    // section winning, the nick, and both URIs normalized — the home's
    // lower-cased, scheme-kept `https://localhost:8080` and the
    // gatekeeper's default-port `http://127.0.0.1:80`.
    let configured = recording.section("configured");
    assert_eq!(
        configured.gridinfo,
        vec![
            (
                "SimulatorFeatures".to_string(),
                "GridName".to_string(),
                "Simulator Features Name".to_string()
            ),
            (
                "GridInfo".to_string(),
                "GridName".to_string(),
                "GridInfo Name".to_string()
            ),
            (
                "GridInfo".to_string(),
                "GridNick".to_string(),
                "Grid Nick".to_string()
            ),
            (
                "Const".to_string(),
                "HomeURI".to_string(),
                "HTTPS://LocalHost:8080/".to_string()
            ),
            (
                "Const".to_string(),
                "GatekeeperURI".to_string(),
                "127.0.0.1".to_string()
            ),
        ],
        "the configured section's gridinfo lines are not the set's"
    );
    assert_says_text(
        configured,
        &[
            "name=[Simulator Features Name]",
            "nick=[Grid Nick]",
            "home=[https://localhost:8080]",
            "gatekeeper=[http://127.0.0.1:80]",
            "login=[http://login.ferroan.test:9001/]",
            "custom=[grid-custom-value]",
            "absent=[]",
            "empty=[]",
            "done",
        ],
    );

    // The lowercase-key stance: the constructor's `gridname` fallback and
    // no `[GridInfoService]` at all — every config read answers empty.
    let lowercase = recording.section("lowercase-key");
    assert_eq!(
        lowercase.gridinfo,
        vec![(
            "GridInfo".to_string(),
            "gridname".to_string(),
            "Lowercase Key Grid".to_string()
        )],
        "the lowercase-key section's gridinfo lines are not the set's"
    );
    assert!(lowercase.service.is_empty());
    assert_says_text(
        lowercase,
        &[
            "name=[Lowercase Key Grid]",
            "nick=[]",
            &format!("home=[{GRID_SERVER_URI_ANSWER}]"),
            &format!("gatekeeper=[{GRID_SERVER_URI_ANSWER}]"),
            "login=[]",
            "custom=[]",
            "absent=[]",
            "empty=[]",
            "done",
        ],
    );

    // The allow-line stance: the two per-function lines, the allowed call's
    // answer beside the refused one's stop.
    let allow = recording.section("allow-line");
    assert_eq!(
        allow.ossl,
        vec![
            "Allow_osGetGridHomeURI = true".to_string(),
            "Allow_osGetGridCustom = false".to_string(),
        ],
        "the allow-line section's ossl lines are not the set's"
    );
    assert_says_text(
        allow,
        &["before", &format!("home=[{GRID_SERVER_URI_ANSWER}]")],
    );
    assert_eq!(
        allow.terminated(),
        Some(GRID_CUSTOM_DISABLED),
        "the allow-line section's stop is not the `false` line's refusal"
    );

    // The switch-off stance: the master switch off, the two names answered —
    // the `gate=none` markers' stance — and the gated call dead with the
    // bare `Check()`'s text.
    let switch_off = recording.section("switch-off");
    assert_eq!(
        switch_off.ossl,
        vec!["AllowOSFunctions = false".to_string()]
    );
    assert_says_text(
        switch_off,
        &["before", &format!("name=[{GRID_DEFAULT_NAME}]"), "nick=[]"],
    );
    assert_eq!(
        switch_off.terminated(),
        Some(GRID_SWITCH_OFF_REFUSAL),
        "the switch-off section's stop is not the master switch's text"
    );

    // The kill sections' stops are shouts on DEBUG_CHANNEL naming the
    // section's own asset, and the finish sections say no such line.
    for name in ["shipped", "allow-line", "switch-off"] {
        let section = recording.section(name);
        let shout = section
            .says
            .last()
            .unwrap_or_else(|| panic!("the {name} section recorded no says"));
        assert_eq!(
            shout.0, 2147483647,
            "the {name} section's stop is not a shout"
        );
        let text = String::from_utf8_lossy(&shout.1);
        assert!(
            text.contains(section.asset_key()) && text.contains("stopped: "),
            "the {name} section's shout does not name its asset: {text}"
        );
    }
    for name in ["threat", "configured", "lowercase-key"] {
        assert!(
            recording
                .section(name)
                .says
                .iter()
                .all(|(channel, _)| *channel == 0),
            "the {name} section carried a shout off channel 0"
        );
    }
}

/// The recording's channel-0 says, in order, as text.
fn assert_says_text(section: &GridSection, want: &[&str]) {
    let channel_zero: Vec<&str> = section
        .says
        .iter()
        .filter(|(channel, _)| *channel == 0)
        .map(|(_, bytes)| std::str::from_utf8(bytes).expect("the recorded says are UTF-8"))
        .collect();
    assert_eq!(
        channel_zero.as_slice(),
        want,
        "the {} section's says",
        section.name
    );
}

/// The whole run record of all six sections, on the recording's side: every
/// field of the `status` line (`SchedulerHarness.StatusOf`), and the `state`,
/// `on-run-queue` and `queue` lines beside it. The section tests compare
/// Ferroan's own read-back — the held session's run state and queue depth,
/// the released session — against the `state` and `queue` lines, and the
/// outcome and kill note against `terminated=`; the `status` record's enable
/// fields (`Found`, `Enabled`, `GeneralEnable`, `LocalDisable`) and the
/// `on-run-queue` line have no Ferroan read-back seam, so every figure is
/// asserted here against what the pin's run leaves, as the creation replay's
/// `every_recorded_run_figure_is_compared` does for its seven sections — a
/// figure the C# side recorded and neither side read would pass silently.
#[test]
fn every_recorded_run_figure_is_compared() {
    let recording = grid_recording();

    // The three finishing sections: a settled script, enabled, with nothing
    // terminated and nothing queued.
    let settled: Vec<(&str, &str)> = vec![
        ("Found", "True"),
        ("RunState", "Waiting"),
        ("Enabled", "True"),
        ("GeneralEnable", "True"),
        ("LocalDisable", "None"),
        ("queued", "0"),
        ("terminated", "-"),
    ];
    for name in ["threat", "configured", "lowercase-key"] {
        let section = recording.section(name);
        let status = section
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {name} section records no status"));
        assert_eq!(
            status_fields(status),
            settled,
            "the {name} section's status record is not what a finished script leaves: {status}"
        );
        assert_eq!(
            section.state.as_deref(),
            Some("Waiting"),
            "the {name} section's state is not the pin's"
        );
        assert_eq!(
            section.on_run_queue.as_deref(),
            Some("false"),
            "the {name} section's run-queue line is not the pin's"
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {name} section left events queued"
        );
    }

    // The three killing sections: the gate's stop, disabled, nothing queued,
    // terminated with the refusal each section's own `assert_stop` compares
    // Ferroan's outcome against.
    for (name, terminated) in [
        ("shipped", GRID_SHIPPED_REFUSAL),
        ("allow-line", GRID_CUSTOM_DISABLED),
        ("switch-off", GRID_SWITCH_OFF_REFUSAL),
    ] {
        let section = recording.section(name);
        let status = section
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {name} section records no status"));
        let mut want: Vec<(&str, &str)> = vec![
            ("Found", "True"),
            ("RunState", "Killed"),
            ("Enabled", "False"),
            ("GeneralEnable", "False"),
            ("LocalDisable", "None"),
            ("queued", "0"),
        ];
        want.push(("terminated", terminated));
        assert_eq!(
            status_fields(status),
            want,
            "the {name} section's status record is not what the gate's stop leaves: {status}"
        );
        assert_eq!(
            section.state.as_deref(),
            Some("Killed"),
            "the {name} section's state is not the pin's"
        );
        assert_eq!(
            section.on_run_queue.as_deref(),
            Some("false"),
            "the {name} section's run-queue line is not the pin's"
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {name} section left events queued"
        );
    }
}

// ── The replay ───────────────────────────────────────────────────────────────

/// The shipped stance through the region-start path: the two names answer the
/// pin's defaults through the bridge, and `osGetGridHomeURI` stops the script
/// with the gate's threat-level refusal, byte for byte.
#[test]
fn the_shipped_section_matches_the_phlox_recording() {
    let recording = grid_recording();
    let section = recording.section("shipped");
    let source = include_str!("../../../../../fixtures/script-oracle/grid-info-gated.lsl");
    let stop = assert_stop(section, source, GRID_SHIPPED_REFUSAL);

    let frame = grid_frame(section);
    let (outcome, notes) = start_grid(&frame, section.asset_key(), source);
    // The note's borrow comes first: the outcome assert moves `stop` into
    // the expected refusal.
    assert!(
        matches!(notes.last(), Some(RegionNote::Killed { message }) if message == &stop),
        "the last note is not the pin's stop: {notes:?}"
    );
    assert_eq!(
        outcome,
        RegionScriptOutcome::Refused(stop),
        "the shipped stance did not stop the script with the gate's text"
    );
    assert_says("shipped", &sink_says(&notes), section);
    assert_session_released(section, &frame);
}

/// The threat stance through the region-start path: all six calls answer —
/// the two names, both URIs from the server-URI fallback, the raw `login`
/// value, the custom key present, absent and empty.
#[test]
fn the_threat_section_matches_the_phlox_recording() {
    let recording = grid_recording();
    let section = recording.section("threat");
    let source = include_str!("../../../../../fixtures/script-oracle/grid-info-all.lsl");
    assert_eq!(
        section.script.as_deref(),
        Some(grid_sha256(source.as_bytes()).as_str()),
        "the threat section is not the recording of grid-info-all.lsl"
    );

    let frame = grid_frame(section);
    let (outcome, notes) = start_grid(&frame, section.asset_key(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the threat section did not start: {outcome:?}"
    );
    assert_says("threat", &sink_says(&notes), section);
    assert_run_settled(section, &frame);
}

/// The configured stance through the region-start path: the later name
/// section winning, the nick, and both URIs normalized — the replay's own
/// `GridInfo::from_config` resolving the recorded lines to the recorded
/// answers.
#[test]
fn the_configured_section_matches_the_phlox_recording() {
    let recording = grid_recording();
    let section = recording.section("configured");
    let source = include_str!("../../../../../fixtures/script-oracle/grid-info-all.lsl");

    let frame = grid_frame(section);
    let (outcome, notes) = start_grid(&frame, section.asset_key(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the configured section did not start: {outcome:?}"
    );
    assert_says("configured", &sink_says(&notes), section);
    assert_run_settled(section, &frame);
}

/// The lowercase-key stance through the region-start path: the constructor's
/// `gridname` fallback and every config read answering empty with no
/// `[GridInfoService]` section.
#[test]
fn the_lowercase_key_section_matches_the_phlox_recording() {
    let recording = grid_recording();
    let section = recording.section("lowercase-key");
    let source = include_str!("../../../../../fixtures/script-oracle/grid-info-all.lsl");

    let frame = grid_frame(section);
    let (outcome, notes) = start_grid(&frame, section.asset_key(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the lowercase-key section did not start: {outcome:?}"
    );
    assert_says("lowercase-key", &sink_says(&notes), section);
    assert_run_settled(section, &frame);
}

/// The allow-line stance through the region-start path: `true` answers the
/// home at the shipped threat maximum and `false` stops the custom call with
/// the pin's text, the allowed line said before the refusal.
#[test]
fn the_allow_line_section_matches_the_phlox_recording() {
    let recording = grid_recording();
    let section = recording.section("allow-line");
    let source = include_str!("../../../../../fixtures/script-oracle/grid-info-allow.lsl");
    let stop = assert_stop(section, source, GRID_CUSTOM_DISABLED);

    let frame = grid_frame(section);
    let (outcome, notes) = start_grid(&frame, section.asset_key(), source);
    assert_eq!(
        outcome,
        RegionScriptOutcome::Refused(stop),
        "the `false` line did not stop the script with the gate's text"
    );
    let says = sink_says(&notes);
    assert_says("allow-line", &says, section);
    assert_eq!(
        says.first().map(|say| say.message.clone()),
        Some(b"before".to_vec()),
        "the allowed call did not run before the refusal"
    );
    assert_session_released(section, &frame);
}

/// The switch-off stance through the region-start path: the master switch
/// off, the two names answered through their `gate=none` bindings and the
/// gated call dead with the bare `Check()`'s text.
#[test]
fn the_switch_off_section_matches_the_phlox_recording() {
    let recording = grid_recording();
    let section = recording.section("switch-off");
    let source = include_str!("../../../../../fixtures/script-oracle/grid-info-gated.lsl");
    let stop = assert_stop(section, source, GRID_SWITCH_OFF_REFUSAL);

    let frame = grid_frame(section);
    let (outcome, notes) = start_grid(&frame, section.asset_key(), source);
    assert_eq!(
        outcome,
        RegionScriptOutcome::Refused(stop),
        "the switch-off stance did not stop the script with the master switch's text"
    );
    assert_says("switch-off", &sink_says(&notes), section);
    assert_session_released(section, &frame);
}

/// The six handlers answered straight through the bridge on the configured
/// frame — the values the section above compares as script text, at the call
/// itself — and the shipped frame's refusals: the four gated calls dead with
/// the gate's text and the two names answered.
#[test]
fn the_frame_answers_the_six_calls_through_the_bridge() {
    let recording = grid_recording();
    let configured = recording.section("configured");
    let frame = grid_frame(configured);

    assert_eq!(
        grid_text(
            grid_call_answer(&frame, SCENE_GET_GRID_NAME, SceneArgs::default()),
            "osGetGridName"
        ),
        b"Simulator Features Name".to_vec()
    );
    assert_eq!(
        grid_text(
            grid_call_answer(&frame, SCENE_GET_GRID_NICK, SceneArgs::default()),
            "osGetGridNick"
        ),
        b"Grid Nick".to_vec()
    );
    assert_eq!(
        grid_text(
            grid_call_answer(&frame, SCENE_GET_GRID_HOME_URI, SceneArgs::default()),
            "osGetGridHomeURI"
        ),
        b"https://localhost:8080".to_vec()
    );
    assert_eq!(
        grid_text(
            grid_call_answer(&frame, SCENE_GET_GRID_GATEKEEPER_URI, SceneArgs::default()),
            "osGetGridGatekeeperURI"
        ),
        b"http://127.0.0.1:80".to_vec()
    );
    assert_eq!(
        grid_text(
            grid_call_answer(&frame, SCENE_GET_GRID_LOGIN_URI, SceneArgs::default()),
            "osGetGridLoginURI"
        ),
        b"http://login.ferroan.test:9001/".to_vec()
    );
    assert_eq!(
        grid_text(
            grid_call_answer(
                &frame,
                SCENE_GET_GRID_CUSTOM,
                SceneArgs {
                    texts: vec![b"ferroan-grid-key".to_vec()],
                    ..SceneArgs::default()
                },
            ),
            "osGetGridCustom"
        ),
        b"grid-custom-value".to_vec()
    );
    // The empty key the body's own guard answers, and the absent key the
    // lookup answers empty.
    assert_eq!(
        grid_text(
            grid_call_answer(
                &frame,
                SCENE_GET_GRID_CUSTOM,
                SceneArgs {
                    texts: vec![Vec::new()],
                    ..SceneArgs::default()
                },
            ),
            "osGetGridCustom (empty key)"
        ),
        b"".to_vec()
    );
    assert_eq!(
        grid_text(
            grid_call_answer(
                &frame,
                SCENE_GET_GRID_CUSTOM,
                SceneArgs {
                    texts: vec![b"absent-key".to_vec()],
                    ..SceneArgs::default()
                },
            ),
            "osGetGridCustom (absent key)"
        ),
        b"".to_vec()
    );

    // The shipped stance: the two names answer, the four gated calls are
    // refused with the gate's text.
    let shipped = grid_frame(recording.section("shipped"));
    assert_eq!(
        grid_text(
            grid_call_answer(&shipped, SCENE_GET_GRID_NAME, SceneArgs::default()),
            "osGetGridName (shipped)"
        ),
        GRID_DEFAULT_NAME.as_bytes().to_vec()
    );
    assert_eq!(
        grid_text(
            grid_call_answer(&shipped, SCENE_GET_GRID_NICK, SceneArgs::default()),
            "osGetGridNick (shipped)"
        ),
        b"".to_vec()
    );
    for (func, name) in [
        (SCENE_GET_GRID_HOME_URI, "osGetGridHomeURI"),
        (SCENE_GET_GRID_LOGIN_URI, "osGetGridLoginURI"),
        (SCENE_GET_GRID_GATEKEEPER_URI, "osGetGridGatekeeperURI"),
        (SCENE_GET_GRID_CUSTOM, "osGetGridCustom"),
    ] {
        let args = if func == SCENE_GET_GRID_CUSTOM {
            SceneArgs {
                texts: vec![b"ferroan-grid-key".to_vec()],
                ..SceneArgs::default()
            }
        } else {
            SceneArgs::default()
        };
        match grid_call_answer(&shipped, func, args) {
            SceneAnswer::Failed(text) => assert!(
                text.starts_with("OSSL Permission Error: ") && text.contains(name),
                "the shipped stance refused {name} with the wrong text: {text}"
            ),
            other => panic!("the shipped stance answered {name} instead of refusing it: {other:?}"),
        }
    }
}
