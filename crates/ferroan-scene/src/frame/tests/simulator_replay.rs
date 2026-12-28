// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q545's simulator recording against the pin:
//! `fixtures/script-oracle/simulator.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds thirteen sections. The five `shipped-*` sections are
//! the shipped stance — no `[OSSL]` key — with each function's own script, so
//! each refusal names its own level: Moderate for the stats and the two
//! memory calls, High for the version, Severe for the console. `allow-line`
//! reads the per-function `Allow_` lines both ways, `console-disabled` the
//! console's own shipped `false` line, `threats` the Severe ceiling over the
//! row's whole happy path, `stats` and `stats-reported` the forty-one-float
//! lists of the untouched field and of the array the recording installed by
//! reflection over the pin's field, `switch-off-scene` and `switch-off-pure`
//! the master switch off on each gate path, and `console-body` the console's
//! `true` line. The array a real beat publishes is the longer,
//! forty-eight-entry one the jolt-file stats fixture records from the pin's
//! own reporter (`SimStatsReporter.cs` 258, 403); the harness scene here is
//! never active, so no section of this recording can carry that length
//! (Q545), and the handler's half of it rides
//! `the_stats_handler_answers_the_beats_array_length`.
//!
//! The two readings no recording can carry as bytes ride verdicts and the
//! token Q460's `llGetEnv` recording settled. The version text is Ferroan's
//! own bare `Ferroan <version>` (Q435's answer 5, Q460): the section
//! required the pin's text to be the scene's own `GetSimulatorVersion()` and
//! recorded the `<version>` token, and the replay requires its raw text to be
//! [`SIM_VERSION`] before it tokenizes the same way. The two memory readings
//! are the harness processes' own working sets and move: the C# side
//! required positive, bracketed and mutually consistent figures against its
//! own `Util.GetPhysicalMemUse()` across the run and recorded the three
//! verdicts, and the replay re-applies the same rules to its own readings —
//! bracketed by an independent read of this process's `VmRSS` — and compares
//! the verdict lines. The row's oracle clause names the list layout, the
//! console refusal and the memory types; the values are compared nowhere.
//!
//! The working-set reader is Linux-only, so the threats section replays whole
//! on Linux and, off Linux, replays to the gap: the two scene answers arrive
//! and the memory body ends the run with Ferroan's own reader-gap text —
//! the recorded state `docs/found/Q545.md` carries — asserted by substring
//! so the test names the gap and not a wrap of its text. Every other section
//! is platform-independent: the refusals die at the gate before any body
//! runs, and the scene answers carry no reading.
//!
//! The runs' end state is read back from Ferroan's own script thread, not
//! only from the recording: every section test compares the `terminated=`
//! stop against the outcome and kill note Ferroan answers, and the run state
//! and leftover queue depth through the thread's observation seam — the
//! finishing sections' held session against the recorded `state` and `queue`
//! lines, the killing sections' released session against the `state Killed`,
//! `on-run-queue false` and `queue 0` death lines. The `status` record's
//! enable fields have no Ferroan read-back, so
//! `every_recorded_run_figure_is_compared` holds every figure of every
//! section on the recording's side.

use super::*;
use ferroan_scripting::scene_ids::{
    SCENE_GET_REGION_STATS, SCENE_GET_SIM_STATS, SCENE_GET_SIMULATOR_VERSION,
};
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const SIM_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and its last note.
const SIM_WAIT: Duration = Duration::from_secs(60);

/// The part and the item the replay drives, the `0x<qid>0_` pair the
/// sibling ossl rows' replays carry.
const SIM_PART: u128 = 0x5450_0001;
const SIM_ITEM: u128 = 0x5450_0011;

/// The ini's `[Startup]` base: the frame's physics start reads it, as the
/// creation replay's does. Every section's own keys are appended from the
/// recording's lines.
const SIM_BASE_INI: &str =
    "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// Ferroan's own version text — the bare `Ferroan <version>` Q435's answer 5
/// records and Q460's `llGetEnv` row installed, the text the fresh
/// `SimulatorGeo` default carries and the region's config overrides.
const SIM_VERSION: &str = concat!("Ferroan ", env!("CARGO_PKG_VERSION"));

/// The memory verdicts' slack, the C# side's own figure: a working set moves
/// under the host's load, so the bracket is wide. A fabricated figure, a
/// zero and the machine's total memory all read outside it; a swapped
/// bytes/KB pair does not — the pair then holds one number — so the swap's
/// witness is the consistency verdict.
#[cfg(target_os = "linux")]
const SIM_MEMORY_SLACK: i64 = 1024 * 1024 * 1024;

/// The consistency verdict's drift bound — the C# side's own
/// `SimulatorMemoryDriftBytes`: the two memory calls are adjacent lines of
/// one state entry, and 64 MiB is generous for the churn of that window and
/// small enough that a bytes/KB swap, whose residual is the working set
/// itself, reads past it on any host that runs this harness.
#[cfg(target_os = "linux")]
const SIM_MEMORY_DRIFT: i64 = 64 * 1024 * 1024;

/// The pin's `int.MaxValue`, the clamp both memory answers carry
/// (`LSLSystemAPI.cs` 11850 and 11861), which only the Linux threats replay
/// reads: off Linux the memories never answer.
#[cfg(target_os = "linux")]
const SIM_INT_MAX: i64 = i32::MAX as i64;

/// The master switch's own stop text: the pin's bare `Check()` throws it
/// (`OsslGate.cs` 115-119), the upstream "funtions" typo and all.
const SIM_SWITCH_OFF_REFUSAL: &str = "OSSL Permission Error: All unsafe OSSL funtions disabled";

/// The shipped stance's five refusals: each function's own name and level in
/// the gate's threat text (`OsslGate.cs` 208-212), the two spaces after
/// "denied" and all. A binding that read the wrong level, or the wrong
/// function's name, answers a different text and fails here.
const SIM_SHIPPED_STATS_REFUSAL: &str = "OSSL Permission Error: osGetRegionStats \
     permission denied.  Allowed threat level is VeryLow but function threat \
     level is Moderate";
const SIM_SHIPPED_VERSION_REFUSAL: &str = "OSSL Permission Error: osGetSimulatorVersion \
     permission denied.  Allowed threat level is VeryLow but function threat \
     level is High";
const SIM_SHIPPED_MEMORY_REFUSAL: &str = "OSSL Permission Error: osGetSimulatorMemory \
     permission denied.  Allowed threat level is VeryLow but function threat \
     level is Moderate";
const SIM_SHIPPED_MEMORY_KB_REFUSAL: &str = "OSSL Permission Error: osGetSimulatorMemoryKB \
     permission denied.  Allowed threat level is VeryLow but function threat \
     level is Moderate";
const SIM_SHIPPED_CONSOLE_REFUSAL: &str = "OSSL Permission Error: osConsoleCommand \
     permission denied.  Allowed threat level is VeryLow but function threat \
     level is Severe";

/// The `Allow_<fn> = false` refusal (`OsslGate.cs` 213-215), the stats
/// function's on the allow-line section.
const SIM_STATS_DISABLED: &str =
    "OSSL Permission Error: osGetRegionStats disabled in region configuration";

/// The same refusal on the console's own shipped line.
const SIM_CONSOLE_DISABLED: &str =
    "OSSL Permission Error: osConsoleCommand disabled in region configuration";

/// One recorded section. Every field is `Option` or empty because the
/// sections do not all carry the same lines, and
/// `the_recording_is_what_the_row_names` asserts which ones each must hold.
struct SimSection {
    name: String,
    engine: Option<String>,
    ossl: Vec<String>,
    active: Option<String>,
    script: Option<String>,
    asset: Option<String>,
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    status: Option<String>,
    on_run_queue: Option<String>,
    queue: Option<usize>,
    /// The threats section's verdict and figure lines, in recorded order:
    /// `stats-len`, `version`, the three memory verdicts and the three
    /// console lines. Empty for every other section.
    verdicts: Vec<(String, String)>,
}

impl SimSection {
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

    /// One of the threats section's verdict or figure lines.
    fn verdict(&self, key: &str) -> Option<&str> {
        self.verdicts
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

/// The recording and its pin constant, the digest over the recording checked
/// on every read: thirteen sections in the order the oracle runs them.
struct SimRecording {
    sections: Vec<SimSection>,
    viewer_array_size: Option<String>,
}

impl SimRecording {
    fn section(&self, name: &str) -> &SimSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn new_section() -> SimSection {
    SimSection {
        name: String::new(),
        engine: None,
        ossl: Vec::new(),
        active: None,
        script: None,
        asset: None,
        says: Vec::new(),
        state: None,
        status: None,
        on_run_queue: None,
        queue: None,
        verdicts: Vec::new(),
    }
}

fn sim_recording() -> SimRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/simulator.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/simulator.sha256");
    assert_eq!(
        sim_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<SimSection> = Vec::new();
    let mut viewer_array_size = None;
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a simulator.txt line has no key: {line}"));
        match key {
            "pin" => assert_eq!(rest, SIM_PIN, "simulator.txt is not at the pin"),
            "constant" => {
                let (name, value) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a constant line has no value: {line}"));
                assert_eq!(name, "viewer-array-size", "an unknown constant: {line}");
                assert!(
                    viewer_array_size.is_none(),
                    "the recording holds two viewer-array-size constants"
                );
                viewer_array_size = Some(value.to_owned());
            }
            "section" => {
                sections.push(new_section());
                sections.last_mut().expect("a section was just pushed").name = rest.to_owned();
            }
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "simulator.txt was not recorded on the pinned Phlox engine"
                );
                current(&mut sections).engine = Some(rest.to_owned());
            }
            "ossl" => current(&mut sections).ossl.push(rest.to_owned()),
            "active" => current(&mut sections).active = Some(rest.to_owned()),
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
            "stats-len"
            | "version"
            | "memory-live-positive"
            | "memory-live-bracket"
            | "memory-live-kb-consistent"
            | "console-test-fake"
            | "console-can-run"
            | "console-answer" => current(&mut sections)
                .verdicts
                .push((key.to_owned(), rest.to_owned())),
            other => panic!("an unknown simulator.txt line key: {other}"),
        }
    }
    assert!(!sections.is_empty(), "simulator.txt holds no section");
    SimRecording {
        sections,
        viewer_array_size,
    }
}

fn current(sections: &mut [SimSection]) -> &mut SimSection {
    sections
        .last_mut()
        .expect("a simulator.txt line before any section")
}

// ── The frame the replay drives ──────────────────────────────────────────────

/// The replay's one part, holding one stored running LSL item.
fn sim_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SIM_PART);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(SIM_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// The section's keys as one region ini: the `[Startup]` base and the
/// `[OSSL]` lines. The "(shipped)" marker carries no key and adds nothing.
fn sim_ini(section: &SimSection) -> String {
    let mut ini = String::from(SIM_BASE_INI);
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
    ini
}

/// The `[OSSL]` section's keys of one region ini, in order, each as
/// `name = value` — the same reading `OsslGate::new` makes, written out so
/// the recording's `ossl` lines and the Rust config can be compared, as the
/// creation replay's does. An ini with no `[OSSL]` section is the shipped
/// stance, which is what the oracle records as `(shipped)`.
fn sim_ossl_keys(ini: &str) -> Vec<String> {
    let mut in_ossl = false;
    let mut keys = Vec::new();
    for line in ini.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_ossl = line == "[OSSL]";
            continue;
        }
        if in_ossl && let Some((name, value)) = line.split_once('=') {
            keys.push(format!("{} = {}", name.trim(), value.trim()));
        }
    }
    if keys.is_empty() {
        keys.push("(shipped)".to_owned());
    }
    keys
}

/// A frame holding the replay's part, opened on the section's ini. The
/// geometry stays the fresh default: the version the region's start installs
/// from its config is the config's own text, and the replay records the
/// token, so the frame's fresh `Ferroan <version>` is the text
/// [`SIM_VERSION`] holds.
fn sim_frame(section: &SimSection) -> TerrainFrame {
    let ini = sim_ini(section);
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![sim_part()],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(&ini).expect("the region ini parses"),
    )
    .expect("the frame opens")
}

/// The region start of the replay's item through the frame, as the production
/// region start runs it, with the notes the sink carried until it went quiet.
fn start_sim(
    frame: &TerrainFrame,
    asset: &str,
    source: &str,
) -> (RegionScriptOutcome, Vec<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(SIM_ITEM),
        part_id: Uuid::from_u128(SIM_PART),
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
    let mut wait = SIM_WAIT;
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
fn assert_says(what: &str, got: &[HostSay], recorded: &SimSection) {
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
fn assert_stop(section: &SimSection, source: &str, refusal: &str) -> String {
    assert_eq!(
        section.script.as_deref(),
        Some(sim_sha256(source.as_bytes()).as_str()),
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
fn sim_session(frame: &TerrainFrame) -> Option<(String, usize)> {
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the frame's worker started no script thread");
    thread
        .session_state(Uuid::from_u128(SIM_ITEM))
        .expect("the thread answers the read-back")
        .map(|state| (state.runstate.name().to_owned(), state.queue.len()))
}

/// The finishing sections' comparison against Ferroan's own run: the held
/// session answers the recording's `state` and `queue` lines — the run state
/// by name, the leftover queue depth by count.
fn assert_run_settled(section: &SimSection, frame: &TerrainFrame) {
    let (runstate, queue) = sim_session(frame).unwrap_or_else(|| {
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
fn assert_session_released(section: &SimSection, frame: &TerrainFrame) {
    let held = sim_session(frame);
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

fn sim_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One scene call driven straight at the frame's handler, the way the bridge
/// drives it (D181), with the arguments the call carries.
fn sim_call_answer(frame: &TerrainFrame, func: i32, args: SceneArgs) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                owner: SceneOwner::Part(Uuid::from_u128(SIM_PART)),
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                item: None,
                args,
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(SIM_WAIT).expect("the frame did not answer")
}

/// The `i + 0.5` element's exact `F` text: F's own loop — halve from 2,
/// double down to 1 — over the f32, then the significand times 2^23 and the
/// exponent less 23, the arithmetic both engines' scripts run. The values are
/// exact in f32 and the loop loses no bit, so the text is the element's own
/// and a reordered slot or a wrong install reads differently.
fn exact_half(index: usize) -> String {
    let mut value = index as f32 + 0.5;
    let mut exponent: i32 = 0;
    while value >= 2.0 {
        value /= 2.0;
        exponent += 1;
    }
    while value < 1.0 {
        value *= 2.0;
        exponent -= 1;
    }
    let significand = (value * 8388608.0) as i64;
    format!("+{significand}p{}", exponent - 23)
}

// ── The working set's own reader, test side ──────────────────────────────────

/// This process's resident set in bytes, read straight from the kernel's
/// `VmRSS` line — independent of the body's reader, which is the thing under
/// test, so the bracket witness cannot agree with a broken reader by sharing
/// its code. A Linux test host has the file; a host without it fails the
/// threats replay loudly rather than skipping a verdict.
#[cfg(target_os = "linux")]
fn sim_proc_working_set() -> Option<i64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("VmRSS:") else {
            continue;
        };
        let kib: u64 = rest.split_whitespace().next()?.parse().ok()?;
        return i64::try_from(kib.checked_mul(1024)?).ok();
    }
    None
}

/// The recording's channel-0 says, in order, as text.
fn assert_says_text(section: &SimSection, want: &[&str]) {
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

// ── The recording's own shape ────────────────────────────────────────────────

/// What the row names, on the recording's side: the thirteen sections in the
/// oracle's order, the engine every section carries, the config lines each
/// stance runs under, the script hash of each source, thirteen distinct
/// asset keys, and — the row's own distinctions — that the five refusals name
/// five different texts, the untouched and the published arrays record
/// different lists, and the verdict lines hold what the run proved.
#[test]
fn the_recording_is_what_the_row_names() {
    let recording = sim_recording();
    let names: Vec<&str> = recording
        .sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "shipped-stats",
            "shipped-version",
            "shipped-memory",
            "shipped-memory-kb",
            "shipped-console",
            "allow-line",
            "console-disabled",
            "threats",
            "stats",
            "stats-reported",
            "switch-off-scene",
            "switch-off-pure",
            "console-body",
        ],
        "the recording's sections are not the row's thirteen"
    );

    // The pin's own array length, and the array the port publishes: the
    // recorded forty-one is the pin's `ViewerArraySize` (SimStats.cs 150),
    // and Ferroan's report carries the same forty-one viewer slots.
    assert_eq!(
        recording.viewer_array_size.as_deref(),
        Some(
            ferroan_scripting::VIEWER_STAT_IDS
                .len()
                .to_string()
                .as_str()
        ),
        "the recording's viewer-array-size is not the array length the port publishes"
    );

    for section in &recording.sections {
        assert_eq!(
            section.engine.as_deref(),
            Some("InWorldz.Phlox"),
            "the {} section was not recorded on Phlox",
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
    let stats_refused =
        include_str!("../../../../../fixtures/script-oracle/simulator-stats-refused.lsl");
    let version_refused =
        include_str!("../../../../../fixtures/script-oracle/simulator-version-refused.lsl");
    let memory_refused =
        include_str!("../../../../../fixtures/script-oracle/simulator-memory-refused.lsl");
    let memory_kb_refused =
        include_str!("../../../../../fixtures/script-oracle/simulator-memory-kb-refused.lsl");
    let console_refused =
        include_str!("../../../../../fixtures/script-oracle/simulator-console-refused.lsl");
    let allow = include_str!("../../../../../fixtures/script-oracle/simulator-allow.lsl");
    let threats = include_str!("../../../../../fixtures/script-oracle/simulator-threats.lsl");
    let stats = include_str!("../../../../../fixtures/script-oracle/simulator-stats.lsl");
    let console_body =
        include_str!("../../../../../fixtures/script-oracle/simulator-console-body.lsl");
    for (name, source) in [
        ("shipped-stats", stats_refused),
        ("shipped-version", version_refused),
        ("shipped-memory", memory_refused),
        ("shipped-memory-kb", memory_kb_refused),
        ("shipped-console", console_refused),
        ("allow-line", allow),
        ("console-disabled", console_refused),
        ("threats", threats),
        ("stats", stats),
        ("stats-reported", stats),
        ("switch-off-scene", stats_refused),
        ("switch-off-pure", memory_refused),
        ("console-body", console_body),
    ] {
        assert_eq!(
            recording.section(name).script.as_deref(),
            Some(sim_sha256(source.as_bytes()).as_str()),
            "the {name} section is not the recording of its source"
        );
    }

    // Thirteen distinct asset keys: the loader's bytecode cache is keyed on
    // it, and a gate's stop shout names its own section's key.
    let mut assets: Vec<&str> = recording
        .sections
        .iter()
        .map(|section| section.asset_key())
        .collect();
    let distinct = assets.len();
    assets.sort_unstable();
    assets.dedup();
    assert_eq!(assets.len(), distinct, "two sections share an asset key");

    // The stances: the five shipped sections carry no key at all, the rest
    // the lines the replay's ini sets, and every ini is exactly the
    // recording's lines.
    let shipped = [
        "shipped-stats",
        "shipped-version",
        "shipped-memory",
        "shipped-memory-kb",
        "shipped-console",
    ];
    for name in shipped {
        let section = recording.section(name);
        assert_eq!(
            section.ossl,
            vec!["(shipped)".to_string()],
            "the {name} section is not the shipped stance"
        );
        assert_eq!(
            sim_ossl_keys(&sim_ini(section)),
            section.ossl,
            "the {name} section's ini does not carry the recording's lines"
        );
        assert!(
            section.active.is_none(),
            "the {name} section records an active line"
        );
    }
    for (name, want) in [
        (
            "allow-line",
            vec![
                "Allow_osGetSimulatorVersion = true".to_string(),
                "Allow_osGetRegionStats = false".to_string(),
            ],
        ),
        (
            "console-disabled",
            vec!["Allow_osConsoleCommand = false".to_string()],
        ),
        (
            "threats",
            vec!["OSFunctionThreatLevel = Severe".to_string()],
        ),
        (
            "stats",
            vec!["OSFunctionThreatLevel = Moderate".to_string()],
        ),
        (
            "stats-reported",
            vec!["OSFunctionThreatLevel = Moderate".to_string()],
        ),
        (
            "switch-off-scene",
            vec!["AllowOSFunctions = false".to_string()],
        ),
        (
            "switch-off-pure",
            vec!["AllowOSFunctions = false".to_string()],
        ),
        (
            "console-body",
            vec!["Allow_osConsoleCommand = true".to_string()],
        ),
    ] {
        let section = recording.section(name);
        assert_eq!(
            section.ossl, want,
            "the {name} section's ossl lines are not the set's"
        );
        assert_eq!(
            sim_ossl_keys(&sim_ini(section)),
            section.ossl,
            "the {name} section's ini does not carry the recording's lines"
        );
    }

    // The three sections that read the stats array record the scene
    // inactive: the heartbeat returns at once on an inactive scene
    // (`SimStatsReporter.cs` 248-251), so the array is the untouched one or
    // the reflection-installed one.
    for name in ["threats", "stats", "stats-reported"] {
        assert_eq!(
            recording.section(name).active.as_deref(),
            Some("false"),
            "the {name} section does not record an inactive scene"
        );
    }

    // The five refusals are five different texts, each naming its own
    // function and level: a binding that read the wrong function's line or
    // the wrong level answers a text the recording does not hold.
    let refusals: Vec<String> = shipped
        .iter()
        .map(|name| {
            recording
                .section(name)
                .terminated()
                .unwrap_or_else(|| panic!("the {name} section records no stop"))
                .to_owned()
        })
        .collect();
    for (index, refusal) in refusals.iter().enumerate() {
        for other in refusals.iter().skip(index + 1) {
            assert_ne!(refusal, other, "two shipped refusals are the same text");
        }
    }
    for (refusal, function, level) in [
        (&refusals[0], "osGetRegionStats", "Moderate"),
        (&refusals[1], "osGetSimulatorVersion", "High"),
        (&refusals[2], "osGetSimulatorMemory", "Moderate"),
        (&refusals[3], "osGetSimulatorMemoryKB", "Moderate"),
        (&refusals[4], "osConsoleCommand", "Severe"),
    ] {
        assert!(
            refusal.contains(function) && refusal.contains(level),
            "a shipped refusal is not the {function} function's {level} text: {refusal}"
        );
    }

    // The allow-line section: the allowed call's proof line and the refused
    // call's stop, the `false` line's own text.
    let allow_section = recording.section("allow-line");
    assert_says_text(allow_section, &["before", "version-ok=[1]"]);
    assert_eq!(
        allow_section.terminated(),
        Some(SIM_STATS_DISABLED),
        "the allow-line section's stop is not the `false` line's refusal"
    );

    // The console-disabled section: the shipped line's own refusal, beside
    // the shipped stance's.
    let console_disabled = recording.section("console-disabled");
    assert_says_text(console_disabled, &["before"]);
    assert_eq!(
        console_disabled.terminated(),
        Some(SIM_CONSOLE_DISABLED),
        "the console-disabled section's stop is not the line's refusal"
    );
    assert_ne!(
        console_disabled.terminated(),
        Some(refusals[4].as_str()),
        "the console's line refusal and its threat refusal are the same text"
    );

    // The console-body section: the allowed call answers 1 between the two
    // marker lines.
    assert_says_text(
        recording.section("console-body"),
        &["before", "cmd=[1]", "after"],
    );

    // The stats sections: forty-three lines each — the length, the
    // forty-one floats and "done" — and the two arrays record different
    // lists, so a replay that answered one array for both sections fails.
    let untouched = recording.section("stats");
    let reported = recording.section("stats-reported");
    assert_eq!(
        untouched.says.len(),
        43,
        "the stats section is not forty-three lines"
    );
    assert_eq!(
        reported.says.len(),
        43,
        "the stats-reported section is not forty-three lines"
    );
    assert_ne!(
        untouched.says, reported.says,
        "the two arrays record the same list"
    );
    let elements: Vec<&str> = untouched
        .says
        .iter()
        .map(|(_, bytes)| std::str::from_utf8(bytes).expect("the recorded says are UTF-8"))
        .collect();
    assert_eq!(
        elements[0], "stats-len 41",
        "the untouched list's length is not 41"
    );
    for (index, element) in elements.iter().skip(1).take(41).enumerate() {
        assert_eq!(
            *element,
            format!("stats-{index} +0"),
            "the untouched list is not zeros"
        );
    }
    assert_eq!(elements[42], "done");
    let reported_elements: Vec<&str> = reported
        .says
        .iter()
        .map(|(_, bytes)| std::str::from_utf8(bytes).expect("the recorded says are UTF-8"))
        .collect();
    assert_eq!(
        reported_elements[0], "stats-len 41",
        "the reported list's length is not 41"
    );
    for (index, element) in reported_elements.iter().skip(1).take(41).enumerate() {
        assert_eq!(
            *element,
            format!("stats-{index} {}", exact_half(index)),
            "the reported list is not the installed i + 0.5 array"
        );
    }
    assert_eq!(reported_elements[42], "done");

    // The threats section's verdicts: the length and the token, the three
    // memory verdicts and the console's three lines, and nothing else.
    let threats = recording.section("threats");
    assert!(
        threats.says.is_empty(),
        "the threats section records says: the readings are the process's own"
    );
    assert_eq!(threats.verdict("stats-len"), Some("41"));
    assert_eq!(threats.verdict("version"), Some("<version>"));
    for key in [
        "memory-live-positive",
        "memory-live-bracket",
        "memory-live-kb-consistent",
        "console-test-fake",
        "console-can-run",
    ] {
        assert_eq!(
            threats.verdict(key),
            Some("true"),
            "the threats section's {key} verdict is not the proof"
        );
    }
    assert_eq!(threats.verdict("console-answer"), Some("1"));
    assert_eq!(
        threats.verdicts.len(),
        8,
        "the threats section holds {} verdict lines, not the eight the run proves",
        threats.verdicts.len()
    );
    assert!(
        threats.status.is_none() && threats.on_run_queue.is_none(),
        "the threats section carries a run record the verdicts do not"
    );

    // The kill sections' stops are shouts on DEBUG_CHANNEL naming the
    // section's own asset, and the finish sections say no such line.
    let killing = [
        "shipped-stats",
        "shipped-version",
        "shipped-memory",
        "shipped-memory-kb",
        "shipped-console",
        "allow-line",
        "console-disabled",
        "switch-off-scene",
        "switch-off-pure",
    ];
    for name in killing {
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
    for name in ["threats", "stats", "stats-reported", "console-body"] {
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

/// The whole run record of every section, on the recording's side: every
/// field of the `status` line (`SchedulerHarness.StatusOf`) for the nine
/// killing and three finishing sections, and the `state`, `on-run-queue` and
/// `queue` lines beside them. The section tests compare Ferroan's own
/// read-back — the held session's run state and queue depth, the released
/// session — against the `state` and `queue` lines, and the outcome and kill
/// note against `terminated=`; the `status` record's enable fields
/// (`Found`, `Enabled`, `GeneralEnable`, `LocalDisable`) and the
/// `on-run-queue` line have no Ferroan read-back seam, so every figure is
/// asserted here against what the pin's run leaves, as the grid-info and
/// creation replays hold theirs — a figure the C# side recorded and neither
/// side read would pass silently.
#[test]
fn every_recorded_run_figure_is_compared() {
    let recording = sim_recording();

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
    for name in ["stats", "stats-reported", "console-body"] {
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

    // The nine killing sections: the gate's stop, disabled, nothing queued,
    // terminated with the refusal each section's own replay test compares
    // Ferroan's outcome against.
    for (name, terminated) in [
        ("shipped-stats", SIM_SHIPPED_STATS_REFUSAL),
        ("shipped-version", SIM_SHIPPED_VERSION_REFUSAL),
        ("shipped-memory", SIM_SHIPPED_MEMORY_REFUSAL),
        ("shipped-memory-kb", SIM_SHIPPED_MEMORY_KB_REFUSAL),
        ("shipped-console", SIM_SHIPPED_CONSOLE_REFUSAL),
        ("allow-line", SIM_STATS_DISABLED),
        ("console-disabled", SIM_CONSOLE_DISABLED),
        ("switch-off-scene", SIM_SWITCH_OFF_REFUSAL),
        ("switch-off-pure", SIM_SWITCH_OFF_REFUSAL),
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

    // The threats section: the settled run without the `status` and
    // `on-run-queue` lines the wallclock sections also drop — the verdicts
    // carry what the run proved.
    let threats = recording.section("threats");
    assert_eq!(
        threats.state.as_deref(),
        Some("Waiting"),
        "the threats section's state is not the pin's"
    );
    assert_eq!(
        threats.queue,
        Some(0),
        "the threats section left events queued"
    );
}

// ── The replay ───────────────────────────────────────────────────────────────

/// The shipped stance's five sections through the region-start path: each
/// function's own script dies on its own call with the gate's threat-level
/// text naming that function and level, byte for byte, and the kill shout
/// names the section's own asset.
#[test]
fn the_shipped_stance_refuses_each_function_at_its_own_level() {
    let recording = sim_recording();
    for (name, source, refusal) in [
        (
            "shipped-stats",
            include_str!("../../../../../fixtures/script-oracle/simulator-stats-refused.lsl"),
            SIM_SHIPPED_STATS_REFUSAL,
        ),
        (
            "shipped-version",
            include_str!("../../../../../fixtures/script-oracle/simulator-version-refused.lsl"),
            SIM_SHIPPED_VERSION_REFUSAL,
        ),
        (
            "shipped-memory",
            include_str!("../../../../../fixtures/script-oracle/simulator-memory-refused.lsl"),
            SIM_SHIPPED_MEMORY_REFUSAL,
        ),
        (
            "shipped-memory-kb",
            include_str!("../../../../../fixtures/script-oracle/simulator-memory-kb-refused.lsl"),
            SIM_SHIPPED_MEMORY_KB_REFUSAL,
        ),
        (
            "shipped-console",
            include_str!("../../../../../fixtures/script-oracle/simulator-console-refused.lsl"),
            SIM_SHIPPED_CONSOLE_REFUSAL,
        ),
    ] {
        let section = recording.section(name);
        let stop = assert_stop(section, source, refusal);

        let frame = sim_frame(section);
        let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
        assert_eq!(
            outcome,
            RegionScriptOutcome::Refused(stop.clone()),
            "the {name} section did not stop the script with the gate's text"
        );
        assert!(
            matches!(notes.last(), Some(RegionNote::Killed { message }) if message == &stop),
            "the {name} section's last note is not the pin's stop: {notes:?}"
        );
        assert_says(name, &sink_says(&notes), section);
        assert_session_released(section, &frame);
    }
}

/// The allow-line section through the region-start path: the version call
/// answers under its `true` line at the shipped maximum and the stats call
/// dies under its `false` one with the pin's disabled text, the proof line
/// said before the refusal.
#[test]
fn the_allow_line_section_matches_the_phlox_recording() {
    let recording = sim_recording();
    let section = recording.section("allow-line");
    let source = include_str!("../../../../../fixtures/script-oracle/simulator-allow.lsl");
    let stop = assert_stop(section, source, SIM_STATS_DISABLED);

    let frame = sim_frame(section);
    let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
    assert_eq!(
        outcome,
        RegionScriptOutcome::Refused(stop.clone()),
        "the `false` line did not stop the script with the gate's text"
    );
    let says = sink_says(&notes);
    assert_says("allow-line", &says, section);
    assert_eq!(
        says.first().map(|say| say.message.clone()),
        Some(b"before".to_vec()),
        "the allowed section did not say its marker first"
    );
    assert_eq!(
        says.get(1).map(|say| say.message.clone()),
        Some(b"version-ok=[1]".to_vec()),
        "the allowed version call did not answer before the refusal"
    );
    assert_session_released(section, &frame);
}

/// The console-disabled section through the region-start path: the console's
/// own shipped line, `false`, refuses with the disabled text — the row's
/// named refusal under the line that produces it.
#[test]
fn the_console_disabled_section_matches_the_phlox_recording() {
    let recording = sim_recording();
    let section = recording.section("console-disabled");
    let source =
        include_str!("../../../../../fixtures/script-oracle/simulator-console-refused.lsl");
    let stop = assert_stop(section, source, SIM_CONSOLE_DISABLED);

    let frame = sim_frame(section);
    let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
    assert_eq!(
        outcome,
        RegionScriptOutcome::Refused(stop.clone()),
        "the console's `false` line did not stop the script"
    );
    assert_says("console-disabled", &sink_says(&notes), section);
    assert_session_released(section, &frame);
}

/// The master switch off, on both gate paths: the stats call dies in the
/// generated arm's master-switch test before the frame is asked, and the
/// memory call in its body's own `OsslCheck`, both with the bare `Check()`'s
/// text.
#[test]
fn the_master_switch_refuses_both_gate_paths() {
    let recording = sim_recording();
    for (name, source) in [
        (
            "switch-off-scene",
            include_str!("../../../../../fixtures/script-oracle/simulator-stats-refused.lsl"),
        ),
        (
            "switch-off-pure",
            include_str!("../../../../../fixtures/script-oracle/simulator-memory-refused.lsl"),
        ),
    ] {
        let section = recording.section(name);
        let stop = assert_stop(section, source, SIM_SWITCH_OFF_REFUSAL);

        let frame = sim_frame(section);
        let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
        assert_eq!(
            outcome,
            RegionScriptOutcome::Refused(stop.clone()),
            "the {name} section did not stop with the master switch's text"
        );
        assert!(
            matches!(notes.last(), Some(RegionNote::Killed { message }) if message == &stop),
            "the {name} section's last note is not the pin's stop: {notes:?}"
        );
        assert_says(name, &sink_says(&notes), section);
        assert_session_released(section, &frame);
    }
}

/// The console-body section through the region-start path: the console's
/// `true` line at the shipped maximum lets the call reach the pin's console
/// branch, which answers 1 and runs nothing — on the pin's side the harness's
/// no-op test fake, on this one no console at all — every line said, the run
/// settled.
#[test]
fn the_console_body_section_matches_the_phlox_recording() {
    let recording = sim_recording();
    let section = recording.section("console-body");
    let source = include_str!("../../../../../fixtures/script-oracle/simulator-console-body.lsl");
    assert_eq!(
        section.script.as_deref(),
        Some(sim_sha256(source.as_bytes()).as_str()),
        "the console-body section is not the recording of its source"
    );

    let frame = sim_frame(section);
    let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the console-body section did not start: {outcome:?}"
    );
    assert_says("console-body", &sink_says(&notes), section);
    assert_run_settled(section, &frame);
}

/// The stats section through the region-start path: the untouched array as
/// the row's list layout — the length, then the forty-one floats of the
/// zeros the pin's field starts at, then "done", every byte the pin said.
#[test]
fn the_stats_section_replays_the_untouched_array() {
    let recording = sim_recording();
    let section = recording.section("stats");
    let source = include_str!("../../../../../fixtures/script-oracle/simulator-stats.lsl");
    assert_eq!(
        section.script.as_deref(),
        Some(sim_sha256(source.as_bytes()).as_str()),
        "the stats section is not the recording of its source"
    );

    let frame = sim_frame(section);
    // The untouched array: a fresh frame has published nothing, and the
    // harness scene is never active, so the pin's reporter never republished
    // either. Installing `None` keeps the section deterministic, as the
    // region-identity replay's untouched section does.
    frame
        .set_reported_stats(None)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the reported stats did not clear");
    let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the stats section did not start: {outcome:?}"
    );
    assert_says("stats", &sink_says(&notes), section);
    assert_run_settled(section, &frame);
}

/// The stats-reported section through the region-start path: the array a
/// published beat leaves, installed the way the recording installed its own
/// — every slot `i + 0.5f`, so a wrong index, a dropped element or a
/// reordered slot reads differently on both sides.
#[test]
fn the_stats_reported_section_replays_the_installed_array() {
    let recording = sim_recording();
    let section = recording.section("stats-reported");
    let source = include_str!("../../../../../fixtures/script-oracle/simulator-stats.lsl");
    assert_eq!(
        section.script.as_deref(),
        Some(sim_sha256(source.as_bytes()).as_str()),
        "the stats-reported section is not the recording of its source"
    );

    let mut values = [0.0f32; ferroan_scripting::VIEWER_STAT_IDS.len()];
    for (index, value) in values.iter_mut().enumerate() {
        *value = index as f32 + 0.5;
    }
    let frame = sim_frame(section);
    frame
        .set_reported_stats(Some(values.to_vec()))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the reported stats did not install");
    let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the stats-reported section did not start: {outcome:?}"
    );
    assert_says("stats-reported", &sink_says(&notes), section);
    assert_run_settled(section, &frame);
}

/// The handler's answer at the length a published beat leaves (Q545): the
/// pin's field is the beat's `StatsIndex.ArraySize` (48) entries after the
/// first beat on an active scene (`SimStatsReporter.cs` 258, 403 at Pin10
/// `7dbaf74dd6`), and `osGetRegionStats` copies the field whole
/// (`LSLSystemAPI.cs` 11796-11803), so a region that has beaten answers
/// forty-eight floats and a script indexing `STATS_SCRIPT_NPCS` (47,
/// `LSL_Constants.cs` 900) reads the NPC slot instead of past the list. The
/// script-oracle recording cannot carry this — the harness scene is never
/// active, so the pin's heartbeat returns at once (`SimStatsReporter.cs`
/// 248-251) and never republishes — so the pin's real published array is
/// recorded in the jolt-file stats fixture instead, and the beat that writes
/// it is witnessed by `the_beat_leaves_the_array_ll_get_sim_stats_indexes`
/// in `sim_stats.rs`; this test witnesses the handler's half: the stored
/// array comes back whole, at its own length, element for element. The
/// installed and expected length is the fixture's `array_length` read
/// through `crate::sim_stats::pin_stats_shape`, not the constant the beat
/// writes with, so the handler answers at the length the pin's own reporter
/// published rather than at a length Ferroan agrees with itself about
/// (Q545's first-pass review check 4).
///
/// The per-code half rides the same installed frame: `llGetSimStats` reads
/// one code of the stored array under the pin's own bounds
/// (`LSLSystemAPI.cs` 16955-16969 at Pin10 `7dbaf74dd6`), so the three
/// internal codes the recording's `StatsIndex` names answer the installed
/// element at the recording's own positions, a code past the array and a
/// negative code answer the out-of-range zero — a handler whose bound is
/// still the forty-one viewer slots answers 0 at all three internal codes
/// and fails here (Q545's merge-round self-review check 4, 19 Dec 2026).
#[test]
fn the_stats_handler_answers_the_beats_array_length() {
    let recording = sim_recording();
    let section = recording.section("stats-reported");
    let frame = sim_frame(section);
    let shape = crate::sim_stats::pin_stats_shape();
    let mut values: Vec<f32> = Vec::with_capacity(shape.array_length);
    for index in 0..shape.array_length {
        values.push(index as f32 + 0.5);
    }
    frame
        .set_reported_stats(Some(values.clone()))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the reported stats did not install");
    match sim_call_answer(&frame, SCENE_GET_REGION_STATS, SceneArgs::default()) {
        SceneAnswer::Value(SceneValue::List(list)) => {
            assert_eq!(
                list.len(),
                shape.array_length,
                "the beaten list is not the array the beat publishes"
            );
            for (index, value) in list.iter().enumerate() {
                assert_eq!(
                    *value,
                    ListValue::Float(values[index]),
                    "the beaten list's element {index} is not the installed one"
                );
            }
        }
        other => panic!("the beaten osGetRegionStats did not answer a list: {other:?}"),
    }

    // The per-code half on the same installed frame: the recording's own
    // `StatsIndex` positions for the three internal codes answer the
    // installed element there, a code one past the array answers the
    // out-of-range zero, and the pin's first bound — the negative code —
    // answers the same zero (`LSLSystemAPI.cs` 16955-16969). A handler
    // whose bound is still the forty-one viewer slots answers 0 at all
    // three internal codes and fails on the first one.
    assert!(
        shape.internal_lines_per_second_slot < shape.frame_dilation_2_slot
            && shape.frame_dilation_2_slot < shape.npcs_slot
            && shape.npcs_slot < shape.array_length,
        "the recording's internal slots are not ordered inside the published array"
    );
    let codes = [
        (
            shape.internal_lines_per_second_slot,
            values[shape.internal_lines_per_second_slot],
        ),
        (
            shape.frame_dilation_2_slot,
            values[shape.frame_dilation_2_slot],
        ),
        (shape.npcs_slot, values[shape.npcs_slot]),
        (shape.array_length, 0.0),
    ];
    for (code, want) in codes {
        let answer = sim_call_answer(
            &frame,
            SCENE_GET_SIM_STATS,
            SceneArgs {
                ints: vec![code as i32],
                ..SceneArgs::default()
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Float(want)),
            "llGetSimStats({code}) on the beaten frame answered {answer:?}, not the installed element"
        );
    }
    let answer = sim_call_answer(
        &frame,
        SCENE_GET_SIM_STATS,
        SceneArgs {
            ints: vec![-1],
            ..SceneArgs::default()
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Float(0.0)),
        "llGetSimStats(-1) on the beaten frame answered {answer:?}, not the pin's zero"
    );
}

/// The threats section through the region-start path on Linux: the five
/// calls answer under the Severe ceiling, the two scene answers are the
/// recording's figures and token, and the two memories carry the same three
/// verdicts the pin's run proved — applied here to this process's own
/// readings, bracketed by the test side's own `/proc` read.
#[cfg(target_os = "linux")]
#[test]
fn the_threats_section_matches_the_phlox_recording() {
    let recording = sim_recording();
    let section = recording.section("threats");
    let source = include_str!("../../../../../fixtures/script-oracle/simulator-threats.lsl");
    assert_eq!(
        section.script.as_deref(),
        Some(sim_sha256(source.as_bytes()).as_str()),
        "the threats section is not the recording of its source"
    );

    let frame = sim_frame(section);
    frame
        .set_reported_stats(None)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the reported stats did not clear");

    // The readings' travel across the run, bracketing them — the test
    // side's own read, not the body's.
    let before = sim_proc_working_set().expect("the test host has no /proc working set");
    let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
    let after = sim_proc_working_set().expect("the test host has no /proc working set");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the threats section did not start: {outcome:?}"
    );

    let says = sink_says(&notes);
    assert_eq!(
        says.len(),
        6,
        "the threats run said {} lines, the pin's script says six",
        says.len()
    );
    for (index, say) in says.iter().enumerate() {
        assert_eq!(
            say.channel, 0,
            "the threats run's line {index} is on channel {}",
            say.channel
        );
    }
    let lines: Vec<String> = says
        .iter()
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();

    // The stats length: the recording's figure, the untouched array's.
    let len = lines[0].strip_prefix("stats-len ").unwrap_or_else(|| {
        panic!(
            "the threats run's first line is not the length: {}",
            lines[0]
        )
    });
    assert_eq!(
        Some(len),
        section.verdict("stats-len"),
        "the stats list's length is not the recording's"
    );

    // The version: Ferroan's own text, then the token both sides carry.
    let version = lines[1].strip_prefix("version ").unwrap_or_else(|| {
        panic!(
            "the threats run's second line is not the version: {}",
            lines[1]
        )
    });
    assert_eq!(
        version, SIM_VERSION,
        "the threats run's version is not Ferroan's own"
    );
    assert_eq!(
        section.verdict("version"),
        Some("<version>"),
        "the threats section does not carry the version token"
    );

    // The two memories: the same verdict rules the pin's run applied to its
    // own bracket, here over this process's readings.
    let mem: i64 = lines[2]
        .strip_prefix("mem ")
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| panic!("the threats run's mem line is not a reading: {}", lines[2]));
    let memkb: i64 = lines[3]
        .strip_prefix("memkb ")
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| {
            panic!(
                "the threats run's memkb line is not a reading: {}",
                lines[3]
            )
        });
    let positive = mem > 0 && memkb > 0;
    let lo = before.min(after) - SIM_MEMORY_SLACK;
    let hi = before.max(after) + SIM_MEMORY_SLACK;
    let bracket = (mem == SIM_INT_MAX || (mem >= lo && mem <= hi))
        && (memkb == SIM_INT_MAX || (memkb * 1024 >= lo && memkb * 1024 <= hi + 1024));
    let consistent = mem == SIM_INT_MAX
        || memkb == SIM_INT_MAX
        || (memkb * 1024 - mem).abs() <= SIM_MEMORY_DRIFT + 1024;
    for (key, verdict) in [
        ("memory-live-positive", positive),
        ("memory-live-bracket", bracket),
        ("memory-live-kb-consistent", consistent),
    ] {
        assert!(
            verdict,
            "the {key} verdict is false: mem={mem}, memkb={memkb}, the bracket [{lo}, {hi}] over this process's own readings"
        );
        assert_eq!(
            section.verdict(key),
            Some("true"),
            "the threats section's {key} line is not the pin's verdict"
        );
    }

    // The console: the recording's answer — Ferroan runs nothing because it
    // holds no console, the pin ran nothing because its harness console is a
    // no-op test fake — and the pin's two branch proofs the recording holds.
    assert_eq!(
        lines[4],
        format!(
            "cmd {}",
            section
                .verdict("console-answer")
                .expect("no console answer")
        ),
        "the console's answer is not the recording's"
    );
    assert_eq!(
        section.verdict("console-test-fake"),
        Some("true"),
        "the threats section does not hold the pin's test-fake proof"
    );
    assert_eq!(
        section.verdict("console-can-run"),
        Some("true"),
        "the threats section does not hold the pin's can-run proof"
    );
    assert_eq!(lines[5], "done", "the threats run did not finish");
    assert_run_settled(section, &frame);
}

/// The threats section off Linux: the two scene answers arrive, then the
/// memory body ends the run with Ferroan's own reader-gap text — the state
/// `docs/found/Q545.md` records, the pin's reading having no counterpart on
/// a host with no `/proc`. The verdicts belong to the Linux replay above;
/// this holds the gap is the gap and not a fabricated figure. The end is
/// the start's answer, not a sink note: the gap throws inside the first
/// drive, and a first drive's fault hands the says it made to the sink once
/// and answers the fault itself as the start's refusal —
/// [`RegionNote::Fault`] is a held session's later drives' shape, and a
/// start that faults in its first drive is never held.
#[cfg(not(target_os = "linux"))]
#[test]
fn the_memory_calls_answer_the_reader_gap_off_linux() {
    let recording = sim_recording();
    let section = recording.section("threats");
    let source = include_str!("../../../../../fixtures/script-oracle/simulator-threats.lsl");
    assert_eq!(
        section.script.as_deref(),
        Some(sim_sha256(source.as_bytes()).as_str()),
        "the threats section is not the recording of its source"
    );

    let frame = sim_frame(section);
    let (outcome, notes) = start_sim(&frame, section.asset_key(), source);
    let says = sink_says(&notes);
    assert_eq!(
        says.len(),
        2,
        "the threats run said {} lines before the gap: the two scene answers are all the script says before the memory call, and a swallowed throw would say six or a kill the shout",
        says.len()
    );
    let first = String::from_utf8_lossy(&says[0].message);
    let len = first
        .strip_prefix("stats-len ")
        .unwrap_or_else(|| panic!("the threats run's first line is not the length: {first}"));
    assert_eq!(
        Some(len),
        section.verdict("stats-len"),
        "the stats list's length is not the recording's"
    );
    let second = String::from_utf8_lossy(&says[1].message);
    let version = second
        .strip_prefix("version ")
        .unwrap_or_else(|| panic!("the threats run's second line is not the version: {second}"));
    assert_eq!(
        version, SIM_VERSION,
        "the threats run's version is not Ferroan's own"
    );

    // The run ended on the reader gap: the first drive's fault is the
    // start's answer, carrying the gap's text, and the session went with
    // it — a start that faults in its first drive is never held.
    match &outcome {
        RegionScriptOutcome::Refused(message) => assert!(
            message.contains("working set"),
            "the run did not end on the reader gap: {message}"
        ),
        other => panic!("the threats run's start answered {other:?}, not the reader gap's refusal"),
    }
    assert!(
        sim_session(&frame).is_none(),
        "the gap's end left the session held"
    );
}

/// The two scene handlers answered straight through the bridge on their own
/// frames — the values the sections above compare as script text, at the call
/// itself: the Severe frame's untouched forty-one zeros and Ferroan's own
/// version text, the shipped frame's two refusals, and the reported frame's
/// installed array element for element.
#[test]
fn the_frame_answers_the_two_scene_calls_through_the_bridge() {
    let recording = sim_recording();

    // The threats frame: the Severe ceiling over both calls, the untouched
    // array.
    let threats = sim_frame(recording.section("threats"));
    threats
        .set_reported_stats(None)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the reported stats did not clear");
    match sim_call_answer(&threats, SCENE_GET_REGION_STATS, SceneArgs::default()) {
        SceneAnswer::Value(SceneValue::List(values)) => {
            assert_eq!(
                values.len(),
                ferroan_scripting::VIEWER_STAT_IDS.len(),
                "the untouched list is not the array's length"
            );
            for (index, value) in values.iter().enumerate() {
                assert_eq!(
                    *value,
                    ListValue::Float(0.0),
                    "the untouched list's element {index} is not zero"
                );
            }
        }
        other => panic!("osGetRegionStats did not answer a list: {other:?}"),
    }
    match sim_call_answer(&threats, SCENE_GET_SIMULATOR_VERSION, SceneArgs::default()) {
        SceneAnswer::Value(SceneValue::Text(text)) => assert_eq!(
            text,
            SIM_VERSION.as_bytes().to_vec(),
            "the version answer is not Ferroan's own text"
        ),
        other => panic!("osGetSimulatorVersion did not answer a text: {other:?}"),
    }

    // The shipped frame: both calls refused with the gate's own texts.
    let shipped = sim_frame(recording.section("shipped-stats"));
    match sim_call_answer(&shipped, SCENE_GET_REGION_STATS, SceneArgs::default()) {
        SceneAnswer::Failed(text) => assert_eq!(
            text, SIM_SHIPPED_STATS_REFUSAL,
            "the shipped stance refused the stats with the wrong text"
        ),
        other => panic!("the shipped stance answered the stats: {other:?}"),
    }
    match sim_call_answer(&shipped, SCENE_GET_SIMULATOR_VERSION, SceneArgs::default()) {
        SceneAnswer::Failed(text) => assert_eq!(
            text, SIM_SHIPPED_VERSION_REFUSAL,
            "the shipped stance refused the version with the wrong text"
        ),
        other => panic!("the shipped stance answered the version: {other:?}"),
    }

    // The reported frame: the installed array, element for element.
    let mut values = [0.0f32; ferroan_scripting::VIEWER_STAT_IDS.len()];
    for (index, value) in values.iter_mut().enumerate() {
        *value = index as f32 + 0.5;
    }
    let reported = sim_frame(recording.section("stats-reported"));
    reported
        .set_reported_stats(Some(values.to_vec()))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the reported stats did not install");
    match sim_call_answer(&reported, SCENE_GET_REGION_STATS, SceneArgs::default()) {
        SceneAnswer::Value(SceneValue::List(list)) => {
            assert_eq!(
                list.len(),
                ferroan_scripting::VIEWER_STAT_IDS.len(),
                "the reported list is not the array's length"
            );
            for (index, value) in list.iter().enumerate() {
                assert_eq!(
                    *value,
                    ListValue::Float(index as f32 + 0.5),
                    "the reported list's element {index} is not the installed one"
                );
            }
        }
        other => panic!("the reported osGetRegionStats did not answer a list: {other:?}"),
    }
}
