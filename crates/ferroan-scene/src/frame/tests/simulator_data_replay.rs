// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q460's (P4.G7.8) simulator-data and environment recording against the pin:
//! `fixtures/script-oracle/simulator-data.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the writes the calls make run here, in
//! frame order).
//!
//! The recording holds four sections. The two `llGetEnv` sections run the same
//! 32-key script plus a closing line on two harnesses: `env-configured` sets
//! the `[Chat]` distances, the `[GridInfoService]` texts and a named grid, and
//! `env-standin` leaves the shipped defaults, where the grid name is `GridInfo`'s
//! stand-in and `llGetEnv` answers "" for it. A handler that reads a distance
//! from the wrong section, that folds the stand-in grid name to the name itself,
//! that answers an unknown key with anything but "", or that matches a key in
//! only one letter case, fails the compare; so does one that answers the engine
//! name or the version texts with anything other than Q435's answers 4 and 5.
//! The volatile answers — the frame counter, the start instant, the up time and
//! the three version texts — are recorded as tokens and normalized here the same
//! way, with Ferroan's own version asserted behind the version token.
//!
//! A token only says the answer had the shape the pin's was, so the three
//! volatile numbers are also checked against the wiring that produces them
//! ([`sim_data_assert_wiring`]): the counter against the run loop's own, the
//! start against the host-clock window the frame was created in, and the up
//! time against the frozen instant minus that start. A mirror the run loop
//! never writes and a start it never stamps both answer `0`, which is all
//! digits and so passes the token compare on its own; each fails one of those
//! three, and so does an up time that read a clock other than the one the
//! frame stamped from.
//!
//! The two `llRequestSimulatorData` sections run the call list one drive at a
//! time, each script in its own frame: the four `DATA_SIM_*` codes for this
//! region plus an unknown code and a mixed-case local name (`sim-local`), and
//! the neighbour legs (`sim-neighbour`) — a plain registered neighbour whose
//! stored flags are RegionOnline-only, a hypergrid neighbour whose secret sends
//! the POS answer to the secret's handle instead of its own metres, and a
//! missing name's default replies. Each section records every script's key line
//! and then its event's line, the order the pin's sleeping script produces; the
//! replay reproduces that order from the sink's transcript, and the unknown-code
//! script's silence after its key line is the no-event answer (16850-16851).
//!
//! `simulator-data.lsl` holds the fifteen scripts the recording is of, each
//! behind a `// == <name> ==` marker line; each section's scripts are tied to
//! their file by the recording's `script` lines, and `simulator-data.sha256`
//! covers the recording. The neighbour facts the replay installs mirror the
//! pin's registration round trip (`RegionData2RegionInfo` rebuilds through the
//! kvp constructor, which derives `Maturity` from the stored `access`), so the
//! mock grid carries the maturities and the secret handle the registered rows
//! held; docs/found/Q460.md records the divergences the recording cannot carry.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const SIM_DATA_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// Ferroan's own version text, the `channel_version` shape Q435's answer 5
/// records `sim_version` and `long_version` carrying.
const SIM_DATA_VERSION: &str = concat!("Ferroan ", env!("CARGO_PKG_VERSION"));

/// The replay's part and item ids, distinct from every other test's.
const SIM_DATA_ROOT: u128 = 0x460_0001;
const SIM_DATA_ITEM: u128 = 0x460_0010;

/// The harness region the recording is of: SceneHelpers' "Unit test region" at
/// tile (1000, 1000), world location (256000, 256000), external host
/// "127.0.0.1" (SceneHelpers.cs 114 and 146-151).
const SIM_DATA_REGION: &str = "Unit test region";
const SIM_DATA_HOST: &str = "127.0.0.1";
const SIM_DATA_WORLD: (u32, u32) = (256_000, 256_000);

/// `RegionFlags.RegionOnline` (RegionFlags.cs) and `RegionFlags.Hyperlink`
/// (512): the registration's merge stores the plain neighbour RegionOnline-only
/// and the hypergrid one Hyperlink plus RegionOnline.
const SIM_DATA_ONLINE: i32 = 1 << 2;
const SIM_DATA_HYPERLINK: i32 = 1 << 9;

/// The neighbours' world locations and the hypergrid secret's handle: the
/// registered rows' coordinates, and `((ulong)SecretLocX << 32) | SecretLocY`
/// the Hyperlink branch reads apart into the POS answer's destination.
const SIM_DATA_PLAIN: (i32, i32) = (256_256, 256_000);
const SIM_DATA_HYPERGRID: (i32, i32) = (256_512, 256_000);
const SIM_DATA_SECRET: u64 = (258_048u64 << 32) | 256_256;
const SIM_DATA_PLAIN_NAME: &str = "NeighbourRegion";
const SIM_DATA_HYPERGRID_NAME: &str = "HypergridNeighbour";

/// The longest a single say may take to reach the sink. The key line rides the
/// resume after the lane answers the facts request; the event's line rides the
/// lane's one-second sleep past it. The unknown-code script's silence is held
/// past that same second, so a wrongly posted event cannot hide inside it.
const SIM_DATA_WAIT: Duration = Duration::from_secs(30);
const SIM_DATA_SETTLE: Duration = Duration::from_millis(500);
const SIM_DATA_NO_EVENT: Duration = Duration::from_millis(2_500);

/// Seconds past the pre-creation host reading the env replay freezes into the
/// verification cell, so `region_up_time` is one exact subtraction and not a
/// bound. An hour out keeps the up time away from zero and away from the
/// window's own width, so an answer that dropped the subtraction or read the
/// call's instant cannot land inside either check.
const SIM_DATA_INJECT_SECS: i64 = 3600;

/// The verification cell's nanosecond text for `SIM_DATA_INJECT_SECS` past a
/// host reading, the shape `TerrainFrame::set_wallclock_override` takes.
fn sim_data_inject_nanos(secs: i64) -> i64 {
    secs.saturating_mul(1_000_000_000)
}

/// One `llRequestSimulatorData` call the run makes, in the recording's call
/// list order: the script's name, its section family, and whether the unknown
/// data code's call raises no event (16850-16851).
struct SimDataCall {
    name: &'static str,
    family: &'static str,
    no_event: bool,
}

const SIM_DATA_CALLS: [SimDataCall; 14] = [
    SimDataCall {
        name: "pos-local",
        family: "local",
        no_event: false,
    },
    SimDataCall {
        name: "status-local",
        family: "local",
        no_event: false,
    },
    SimDataCall {
        name: "rating-local",
        family: "local",
        no_event: false,
    },
    SimDataCall {
        name: "release-local",
        family: "local",
        no_event: false,
    },
    SimDataCall {
        name: "code99",
        family: "local",
        no_event: true,
    },
    SimDataCall {
        name: "case-local",
        family: "local",
        no_event: false,
    },
    SimDataCall {
        name: "pos-neighbour",
        family: "neighbour",
        no_event: false,
    },
    SimDataCall {
        name: "status-neighbour",
        family: "neighbour",
        no_event: false,
    },
    SimDataCall {
        name: "rating-neighbour",
        family: "neighbour",
        no_event: false,
    },
    SimDataCall {
        name: "release-neighbour",
        family: "neighbour",
        no_event: false,
    },
    SimDataCall {
        name: "pos-hypergrid",
        family: "neighbour",
        no_event: false,
    },
    SimDataCall {
        name: "rating-hypergrid",
        family: "neighbour",
        no_event: false,
    },
    SimDataCall {
        name: "status-missing",
        family: "neighbour",
        no_event: false,
    },
    SimDataCall {
        name: "rating-missing",
        family: "neighbour",
        no_event: false,
    },
];

/// The section inis: the chat throttle off as the pin's harness ran it, and
/// the configured section's `[Chat]`, `[GridInfoService]` and grid name. The
/// stand-in section carries none of them, so the config-resolved defaults
/// stand.
const SIM_DATA_INI_SIM: &str =
    "[Startup]\nphysics = Jolt\n[InWorldz.Phlox]\nChatThrottle = false\n";
const SIM_DATA_INI_CONFIGURED: &str = "[Startup]\nphysics = Jolt\n[InWorldz.Phlox]\nChatThrottle = false\n\
     [Chat]\nwhisper_distance = 15\nsay_distance = 22\nshout_distance = 110\n\
     [GridInfoService]\nplatform = unix\ngridmanagement = mgmt.example.net\ngridnick = nick.example.net\n\
     [GridInfo]\nGridName = Example Test Grid\n";

/// The recording's sections, in the order the oracle runs them.
const SIM_DATA_SECTIONS: [&str; 4] = [
    "env-configured",
    "env-standin",
    "sim-local",
    "sim-neighbour",
];

/// One recorded section: its name and its said lines, decoded in order.
struct SimDataSection {
    name: String,
    says: Vec<String>,
}

/// The recording's sections. The script hashes are tied to the `.lsl` inside
/// [`sim_data_recording`] and not carried.
struct SimDataRecording {
    sections: Vec<SimDataSection>,
}

/// The recording and every tie it holds: the digest over it, the pin, the
/// engine, the script hash per name, the section order and each section's
/// said-line count.
fn sim_data_recording() -> SimDataRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/simulator-data.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/simulator-data.sha256");
    assert_eq!(
        sim_data_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut scripts: Vec<(String, String)> = Vec::new();
    let mut sections: Vec<SimDataSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(SIM_DATA_PIN),
                    "simulator-data.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "simulator-data.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no name"))
                    .to_owned();
                let sha = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"))
                    .to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
                scripts.push((name, sha));
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"))
                    .to_owned();
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(SimDataSection {
                    name,
                    says: Vec::new(),
                });
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                assert_eq!(channel, 0, "a said line is not on channel 0");
                let bytes = sim_data_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                sections
                    .last_mut()
                    .expect("a said line before any section")
                    .says
                    .push(String::from_utf8_lossy(&bytes).to_string());
            }
            _ => panic!("unknown line in simulator-data.txt: {line}"),
        }
    }

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names, SIM_DATA_SECTIONS,
        "the recording's sections are not the four of the plan"
    );
    // The env sections carry the 32 key lines and the closing line; the sim
    // sections carry every call's key line and, for every call but the
    // unknown code, its event's line.
    let local_lines = |family: &str| -> usize {
        SIM_DATA_CALLS
            .iter()
            .filter(|call| call.family == family)
            .map(|call| if call.no_event { 1 } else { 2 })
            .sum()
    };
    let expected_counts = [33, 33, local_lines("local"), local_lines("neighbour")];
    for (section, expected) in sections.iter().zip(expected_counts) {
        assert_eq!(
            section.says.len(),
            expected,
            "the {} section said {} lines, the plan holds {}",
            section.name,
            section.says.len(),
            expected
        );
    }

    // The fifteen scripts behind the .lsl markers are the fifteen the
    // recording hashes, in order, by the hash of each script's own text.
    let lsl = sim_data_lsl_scripts();
    assert_eq!(
        lsl.len(),
        scripts.len(),
        "simulator-data.lsl holds {} scripts, the recording hashes {}",
        lsl.len(),
        scripts.len()
    );
    for ((lsl_name, lsl_body), (name, sha)) in lsl.iter().zip(&scripts) {
        assert_eq!(lsl_name, name, "the recording's script order left the .lsl");
        assert_eq!(
            sim_data_sha256(lsl_body.as_bytes()),
            *sha,
            "script {name} is not the recording's"
        );
    }
    SimDataRecording { sections }
}

impl SimDataRecording {
    fn section(&self, name: &str) -> &SimDataSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// The scripts behind `simulator-data.lsl`'s `// == <name> ==` markers, in
/// order, each one's text exactly as the marker block holds it.
fn sim_data_lsl_scripts() -> Vec<(String, String)> {
    let lsl = include_str!("../../../../../fixtures/script-oracle/simulator-data.lsl");
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut name = String::new();
    let mut body = String::new();
    for line in lsl.lines() {
        if let Some(rest) = line.strip_prefix("// == ") {
            if !name.is_empty() {
                parts.push((std::mem::take(&mut name), std::mem::take(&mut body)));
            }
            name = rest
                .strip_suffix(" ==")
                .expect("a marker ends with the name")
                .to_owned();
            continue;
        }
        if !name.is_empty() {
            body.push_str(line);
            body.push('\n');
        }
    }
    assert!(!name.is_empty(), "simulator-data.lsl holds no script");
    parts.push((name, body));
    parts
}

/// One script's source by name, from the .lsl.
fn sim_data_script(name: &str) -> String {
    sim_data_lsl_scripts()
        .into_iter()
        .find(|(script, _)| script == name)
        .unwrap_or_else(|| panic!("simulator-data.lsl holds no {name} script"))
        .1
}

/// The neighbour the mock grid answers, mirroring the registered rows the pin's
/// registration round trip left in its store: the plain neighbour RegionOnline
/// only with the access the constructor derived Maturity 1 from, and the
/// hypergrid one Hyperlink plus RegionOnline, Maturity 2, and the secret's
/// decimal handle the Hyperlink branch reads.
struct SimDataMockGrid;

impl crate::simulator_data::SimulatorGrid for SimDataMockGrid {
    fn region_by_name(
        &self,
        _scope_id: Uuid,
        name: &str,
    ) -> Option<crate::simulator_data::NeighbourRegion> {
        use crate::simulator_data::NeighbourRegion;
        match name {
            SIM_DATA_PLAIN_NAME => Some(NeighbourRegion {
                loc_x: SIM_DATA_PLAIN.0,
                loc_y: SIM_DATA_PLAIN.1,
                flags: SIM_DATA_ONLINE,
                maturity: 1,
                secret: String::new(),
            }),
            SIM_DATA_HYPERGRID_NAME => Some(NeighbourRegion {
                loc_x: SIM_DATA_HYPERGRID.0,
                loc_y: SIM_DATA_HYPERGRID.1,
                flags: SIM_DATA_ONLINE | SIM_DATA_HYPERLINK,
                maturity: 2,
                secret: SIM_DATA_SECRET.to_string(),
            }),
            _ => None,
        }
    }
}

/// A frame holding one running LSL part on the section's ini, with the region
/// facts the recording's harness held installed: the model's name (the local
/// match's target), the world location and host the POS and hostname answers
/// read, and — for the neighbour family — the mock grid.
fn sim_data_frame(ini: &str, with_grid: bool) -> TerrainFrame {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SIM_DATA_ROOT);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(SIM_DATA_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    let group = ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    };
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![group]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(ini).unwrap(),
    )
    .unwrap();
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            sim_name: SIM_DATA_REGION.to_owned(),
            ..Default::default()
        })
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .set_simulator_geo(crate::simulator_data::SimulatorGeo {
            world_loc: SIM_DATA_WORLD,
            external_host: SIM_DATA_HOST.to_owned(),
            ..Default::default()
        })
        .unwrap()
        .blocking_wait()
        .unwrap();
    if with_grid {
        frame
            .set_simulator_grid(Arc::new(SimDataMockGrid))
            .unwrap()
            .blocking_wait()
            .unwrap();
    }
    frame
}

/// One script's region start through the frame and the sink's transcript. The
/// start is the production path's — the frame's `StartRegionScript` handler,
/// the script thread's region-start command, and the scene calls and the lane
/// answered on the frame thread, in frame order (D39).
fn sim_data_start(
    frame: &TerrainFrame,
    source: &str,
) -> (RegionScriptOutcome, mpsc::Receiver<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(SIM_DATA_ITEM),
        part_id: Uuid::from_u128(SIM_DATA_ROOT),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    (outcome, rx)
}

/// The sink's says, in order, up to `expected`, then a silence window that
/// fails on one more. The transcript the recording's said lines are of.
fn sim_data_drain(
    rx: &mpsc::Receiver<RegionNote>,
    expected: usize,
    silence: Duration,
    what: &str,
) -> Vec<String> {
    let mut got = Vec::new();
    while got.len() < expected {
        let note = rx.recv_timeout(SIM_DATA_WAIT).unwrap_or_else(|error| {
            panic!(
                "{what}: the run delivered {} of {expected} says: {error}",
                got.len()
            )
        });
        if let RegionNote::Says(says) = note {
            got.extend(
                says.iter()
                    .map(|say| String::from_utf8_lossy(&say.message).to_string()),
            );
        }
    }
    if let Ok(RegionNote::Says(says)) = rx.recv_timeout(silence) {
        panic!(
            "{what}: a say arrived after the expected {expected}: {:?}",
            says.iter()
                .map(|say| String::from_utf8_lossy(&say.message))
                .collect::<Vec<_>>()
        );
    }
    got
}

/// One Ferroan said line with the recording's volatile tokens put back: the
/// counters reduced to the shape they are checked as, the three version texts
/// to the token both sides normalize to, with Ferroan's own version asserted
/// behind it. Every other line is the engine's own text.
fn sim_data_normalize(line: &str) -> String {
    let (key, value) = match line.split_once(' ') {
        Some((key, value)) => (key, value),
        None => return line.to_owned(),
    };
    let digits = || {
        assert!(
            !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()),
            "the env key {key} answered [{value}], not the number the token stands for"
        );
    };
    match key {
        "frame_number" => {
            digits();
            format!("{key} <frame>")
        }
        "region_start_time" => {
            digits();
            format!("{key} <start>")
        }
        "region_up_time" => {
            digits();
            format!("{key} <up>")
        }
        "sim_version" | "long_version" => {
            assert_eq!(
                value, SIM_DATA_VERSION,
                "the env key {key} is not Ferroan's own version string"
            );
            format!("{key} <version>")
        }
        "short_version" => {
            assert_eq!(
                value,
                env!("CARGO_PKG_VERSION"),
                "the env key short_version is not the crate version"
            );
            format!("{key} <shortver>")
        }
        _ => line.to_owned(),
    }
}

/// The host's wall-clock seconds — the clock the run loop stamps its start
/// from (`Scene::wall_now` reads [`WallNow::now`] with no verification cell
/// installed), taken from the test side as the two ends of the window the
/// stamp must fall inside.
fn sim_data_now_secs() -> i64 {
    WallNow::now().secs
}

/// One env key's raw answer from the sink's transcript, read before
/// [`sim_data_normalize`] replaces the volatile numbers with the recording's
/// tokens. The panic names the key, so a script that stopped saying one and a
/// key that answered text both fail here rather than as a line mismatch.
fn sim_data_env_number(name: &str, says: &[String], key: &str) -> i64 {
    let prefix = format!("{key} ");
    let line = says
        .iter()
        .map(String::as_str)
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("{name}: the script never said {key}"));
    let value = line[prefix.len()..].trim();
    value.parse().unwrap_or_else(|error| {
        panic!("{name}: {key} answered [{value}], not the number the wiring check reads: {error}")
    })
}

/// The wiring the recording's tokens cannot carry: the counter the handler
/// mirrors and the start instant the frame stamped. [`sim_data_normalize`]
/// reduces the three volatile keys to `<frame>`, `<start>` and `<up>` after
/// checking the text is all digits, so a handler reading a mirror the run loop
/// never wrote — `Scene::frame_count` and `Scene::unix_start` left at their
/// initial 0 — answers `0`, `0` and the epoch, every digit, and matches the
/// recording line for line. Each assertion below ties one answer to the state
/// that produces it, and each fails where one of those two writes is missing
/// or fed from the wrong place:
///
/// * the frame has ticked before the script runs, so a counter the loop never
///   mirrored answers 0 and fails `> 0`; the loop's own counter, read two
///   ticks after the call, bounds it from above, which a mirror the loop's
///   count does not feed fails;
/// * the start must lie inside the host-clock window the frame was created in
///   — the window the stamp itself reads — so a start never stamped (0) and a
///   start taken at the call's own instant (an hour out under the frozen
///   cell) both fail;
/// * the up time must be exactly the frozen instant minus that start, so an
///   answer that dropped the subtraction, or that read a clock other than the
///   one the frame stamped from, fails.
fn sim_data_assert_wiring(
    name: &str,
    says: &[String],
    frame: &TerrainFrame,
    window: (i64, i64),
    frozen: i64,
) {
    let counter = sim_data_env_number(name, says, "frame_number");
    let start = sim_data_env_number(name, says, "region_start_time");
    let up = sim_data_env_number(name, says, "region_up_time");
    assert!(
        counter > 0,
        "{name}: frame_number answered {counter}, but the frame had ticked before the script ran, so the handler's mirror of the loop counter was never written"
    );
    // Two ticks past the call, so the loop's own counter has moved on by at
    // least as much as the mirror's reading bounds it.
    wait_frames(frame, 2);
    let loop_count = i64::try_from(frames(frame)).expect("the frame counter fits an i64");
    assert!(
        loop_count >= counter.saturating_add(2),
        "{name}: frame_number answered {counter}, and the loop's own counter was {loop_count} two ticks later"
    );
    let (first, last) = window;
    assert!(
        (first..=last).contains(&start),
        "{name}: region_start_time answered {start}, outside the [{first}, {last}] seconds the frame was created in, so the run loop never stamped its start"
    );
    assert_eq!(
        up,
        frozen.saturating_sub(start),
        "{name}: region_up_time answered {up}, not the frozen instant {frozen} minus the start {start}"
    );
}

/// The two `llGetEnv` sections: the configured harness's `[Chat]`,
/// `[GridInfoService]` and named grid, and the shipped defaults where the grid
/// name is the stand-in. Every key's answer is the engine's, the volatile
/// tokens normalized, and the closing line the script's own — and the three
/// volatile numbers are the frame's own wired state, not merely digits
/// ([`sim_data_assert_wiring`]).
#[test]
fn the_env_sections_match_the_phlox_recording() {
    let recording = sim_data_recording();
    let source = sim_data_script("env");
    for (name, ini) in [
        ("env-configured", SIM_DATA_INI_CONFIGURED),
        ("env-standin", SIM_DATA_INI_SIM),
    ] {
        let section = recording.section(name);
        // The host reading before the frame exists: the run loop stamps its
        // start inside the window this and the reading after the drain bound.
        let before = sim_data_now_secs();
        let frame = sim_data_frame(ini, false);
        // The loop has to have ticked before the script reads its counter, or
        // an unwired mirror and a wired one both answer 0.
        wait_frames(&frame, 1);
        // The verification cell's frozen instant — Q510's seam — so the up
        // time is one exact subtraction and not a bound.
        let frozen = before.saturating_add(SIM_DATA_INJECT_SECS);
        frame.set_wallclock_override(Some(sim_data_inject_nanos(frozen)));
        let (outcome, rx) = sim_data_start(&frame, &source);
        match &outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                finished,
                ..
            } => {
                assert!(ran_state_entry, "{name}: state_entry did not run");
                assert!(
                    finished,
                    "{name}: the env script's start did not run to its end"
                );
            }
            other => panic!("{name}: the section did not start: {other:?}"),
        }
        let got = sim_data_drain(&rx, section.says.len(), SIM_DATA_SETTLE, name);
        // The window's other end, read after the transcript landed: the call
        // that answered the start ran inside it.
        let last = sim_data_now_secs();
        sim_data_assert_wiring(name, &got, &frame, (before, last), frozen);
        let normalized: Vec<String> = got
            .iter()
            .map(String::as_str)
            .map(sim_data_normalize)
            .collect();
        assert_eq!(
            normalized.len(),
            section.says.len(),
            "{name}: Ferroan said {} lines, the pin recorded {}",
            normalized.len(),
            section.says.len()
        );
        for (index, (got, want)) in normalized.iter().zip(&section.says).enumerate() {
            assert_eq!(
                got, want,
                "{name} line {index}: Ferroan [{got}], the pin recorded [{want}]"
            );
        }
    }
}

/// The `sim-local` section: the four `DATA_SIM_*` codes for this region, the
/// unknown code's no-event answer and the local match's case insensitivity,
/// each script in its own frame, one drive at a time. Every key line and event
/// line is the engine's, in the recording's order, and the unknown-code script
/// says nothing past its key line.
#[test]
fn the_sim_local_section_matches_the_phlox_recording() {
    sim_data_replay_section("sim-local", false);
}

/// The `sim-neighbour` section: the plain neighbour's RegionOnline-only flags
/// and access-derived rating, the hypergrid neighbour's secret-handle POS and
/// its ADULT rating, and the missing name's default replies.
#[test]
fn the_sim_neighbour_section_matches_the_phlox_recording() {
    sim_data_replay_section("sim-neighbour", true);
}

/// One sim section's replay: each call's script in its own frame, the sink's
/// transcript compared to the recording's key and event lines in order, and
/// the unknown-code script's silence held past the lane's one-second sleep.
fn sim_data_replay_section(section_name: &str, with_grid: bool) {
    let recording = sim_data_recording();
    let section = recording.section(section_name);
    let family = if section_name == "sim-local" {
        "local"
    } else {
        "neighbour"
    };
    let mut cursor = 0;
    for call in SIM_DATA_CALLS.iter().filter(|call| call.family == family) {
        let frame = sim_data_frame(SIM_DATA_INI_SIM, with_grid);
        let (outcome, rx) = sim_data_start(&frame, &sim_data_script(call.name));
        // The lane call suspends the handler mid-`state_entry` (`lane.rs` 80),
        // so the start's first drive returns before `state_entry` completes and
        // `ran_state_entry` is not yet set. The sink's transcript — the resume's
        // key line and the event's line after the lane's sleep — is what the
        // recording holds, and the drain below is the check.
        match &outcome {
            RegionScriptOutcome::Started { .. } => {}
            other => panic!("{}: the call did not start: {other:?}", call.name),
        }
        // The recording's lines for this call: the key line, then the event's
        // line for every call but the unknown code.
        let want = section.says[cursor].clone();
        cursor += 1;
        let want = if call.no_event {
            vec![want]
        } else {
            let event = section.says[cursor].clone();
            cursor += 1;
            vec![want, event]
        };
        let silence = if call.no_event {
            SIM_DATA_NO_EVENT
        } else {
            SIM_DATA_SETTLE
        };
        let got = sim_data_drain(&rx, want.len(), silence, call.name);
        assert_eq!(
            got, want,
            "{}: Ferroan said {:?}, the pin recorded {:?}",
            call.name, got, want
        );
    }
    assert_eq!(
        cursor,
        section.says.len(),
        "the {section_name} section holds lines the call list does not reach"
    );
}

fn sim_data_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn sim_data_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
