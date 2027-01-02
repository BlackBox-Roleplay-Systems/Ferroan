// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q541 (P4.G21.2) the forced link and count calls on the frame, replayed from
//! the pin's own recording: `osForceCreateLink`, `osForceBreakLink`,
//! `osForceBreakAllLinks`, `osGetLinkNumber`, `osGetPrimCount` in both forms
//! and `osGetSittingAvatarsCount` in both (`LSLSystemAPI.cs` 12631-12649,
//! 14038-14044, 14183, 14186-14200 at Pin10 `7dbaf74dd6`).
//!
//! `fixtures/script-oracle/forced-link.txt` carries seven sections. Four run to
//! the end over the create, break, break-all and counts tables with the
//! script's own permission absent and the forced calls skipping it; the counts
//! section seats one avatar on the child of its two-prim linkset before the
//! script starts, so every count is answered with a sitter present
//! (`ForcedLink.cs` 406-421, the pin's own `SeatedAvatarLinkTests.cs` 45-59
//! recipe). Three record a stance in which the gate refuses: the three estate
//! forms the region ships, the master switch off, and a maximum threat below
//! the writes' `VeryLow`. In all three the first forced write is what stops the
//! script, and the ungated counts said before it are the proof that the `gate=none`
//! forms answer under a stance that refuses everything else — one in `shipped`
//! and one in `threat`, four in `switch-off`, `osGetLinkNumber` standing in none
//! of the three because its body opens with the bare master switch
//! (`LSLSystemAPI.cs` 14040) and would stop before saying anything.
//!
//! Every fact is a return value the pin's script said on channel 0 beside its
//! case name, so the compare is the pin's own words: the whole said stream,
//! channel and order included, byte for byte. That stream carries the link
//! structure the recording has no line for — `llGetNumberOfPrims`,
//! `osGetPrimCount`, `osGetLinkNumber` and `osGetSittingAvatarsCount` read it
//! back inside the says, and a handler that moved the wrong prim could not say
//! the same numbers. The stop's shout is in the stream too, on the debug
//! channel, naming the section's asset key: the pin's kill text
//! (`link-object-message.txt` and `creation.txt` carry the same shape), which
//! is why the set records the asset beside every script.
//!
//! Where the recorder itself asserts a post-condition the replay asserts it
//! back through the frame — the create section's two-prim caller group and the
//! target inside it (`ForcedLink.cs` 347-350), the break-all section's one-prim
//! caller group (390-391), and the shipped section's untouched linkset
//! (462-464) — because those are the pin's facts about the scene and not the
//! script's words about them.
//!
//! The parse ties the recording to itself before any of it is driven: the
//! digest, the pin, the engine, the seven section names in their recorded
//! order, each section's script hash against the `.lsl` the tool wrote beside
//! the recording, each section's asset against the set's pinned id family, and
//! the three stances against the `[OSSL]` lines the set configured. The eight
//! calls and both of the doubled forms are then required to appear in those
//! seven sources, so the coverage the row's brief asks for is a measured claim
//! and not a reading of the module.
//!
//! `forced-link.sha256` covers the recording; the seven `.lsl` inputs and their
//! `-cases.txt` tables are the tool's own manifest
//! (`ForcedLink.cs` 100-116), and `tests/script_oracle_digests.rs` covers the
//! digest without an edit.

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote};
use std::time::{Duration, Instant};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const FL_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The frozen clock's base, nonzero as the link and notecard replays' are, so
/// every wake is an offset from it and proves itself.
const FL_T0: u64 = 5_000;

/// How long a settle loop waits for the run. The pin's own cap is its virtual
/// clock's ten minutes (`ForcedLink.cs` 636); this waits on a loaded host's
/// wall clock, as the link replay's does.
const FL_WAIT: Duration = Duration::from_secs(60);

/// The quiesce window after the settle: nothing more reaches a sink, so a line
/// that arrives late arrives after the compare and fails it.
const FL_QUIET: Duration = Duration::from_millis(300);

/// The pacing of the settle loops: a pump every two milliseconds.
const FL_TICK: Duration = Duration::from_millis(2);

/// The settle loop's clock step, in virtual milliseconds. 100 ms is what wakes
/// the create's `ScriptSleep(1000)` (`LSLSystemAPI.cs` 6876) inside a handful
/// of passes.
const FL_STEP: u64 = 100;

/// The recording's section count.
const FL_SECTIONS: usize = 7;

/// The `[Startup]` the region's ini always carries and a frame cannot open
/// without: `[Startup] physics = Jolt` and no `[Jolt]` keys
/// (`frame.rs`'s `default_jolt_config`). The four open sections' config is this
/// and nothing else, which is the pin's harness stance — `FlChatHarness` adds
/// an empty `[Chat]` section and no `[OSSL]` one, so its gate reads no key and
/// takes its own defaults (`OsslGate.cs` 94, 96).
const FL_OPEN_INI: &str = "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The set's pinned id family (`ForcedLink.cs` 121-130): four-digit blocks per
/// family, so a prim, a script item, an asset and the sitter never share one
/// number. Each is the low 32 bits of a UUID whose leading 16 hex digits are
/// the set's prefix, and the item and asset the replay rezzes under are the
/// recording's own lines rather than these constants.
const FL_PRIM_BASE: u128 = 0x0541_1000;
const FL_ITEM_BASE: u128 = 0x0541_2000;
const FL_ASSET_BASE: u128 = 0x0541_3000;

/// The seated avatar of the counts section, pinned by the set at
/// `FlId(4, 1)` (`ForcedLink.cs` 132-136) and named `Q541 Sitter` by the
/// presence's own formatting (`ScenePresence.cs` 1200-1202).
const FL_SITTER: u128 = 0x0541_4001;
const FL_SITTER_FIRST: &str = "Q541";
const FL_SITTER_LAST: &str = "Sitter";

/// The prim names the set gives its prims (`ForcedLink.cs` 138-146).
/// `osGetLinkNumber` resolves a name through the group, so a section whose part
/// carried no name would answer -1 where the pin answered a link number.
const FL_ROOT_NAME: &str = "Q541Root";
const FL_CHILD_NAME: &str = "Q541Child";
const FL_GRAND_NAME: &str = "Q541Grand";
const FL_TARGET_NAME: &str = "Q541Target";

/// The owner every prim of every set carries (`Program.cs` 33, which
/// `FlAddPrim` 537-538 hands the pin's constructor), and the owner mask it sets
/// at 543 so `CreateLinkCore`'s read of `RootPart.OwnerMask & Modify` on both
/// objects (6857-6860) finds the bit.
const FL_OWNER: u128 = 0x2222;

/// The three estate-form lines the region ships for the writes
/// (`osslDefaultEnable.ini` 98, 99 and 159, with `osslParcelO` and `osslParcelOG`
/// both empty at 62-63 so each expands to the estate form). Nobody in the
/// harness can satisfy one: the gate reads the script item's owner
/// (`OsslGate.cs` 216), which is `FL_OWNER`, while the harness's estate owner is
/// a random UUID (`SceneHelpers.cs` 157-158) and its manager list is empty
/// (`EstateSettings.cs` 251, 310-312), so the estate arms at 229-232 both fall
/// through and the CREATORUUID bit is clear at 240.
const FL_SHIPPED_OSSL: [&str; 3] = [
    "Allow_osForceBreakAllLinks = ESTATE_MANAGER,ESTATE_OWNER",
    "Allow_osForceBreakLink = ESTATE_MANAGER,ESTATE_OWNER",
    "Allow_osForceCreateLink = ESTATE_MANAGER,ESTATE_OWNER",
];

/// The master switch off (`OsslGate.cs` 94, 115-119).
const FL_SWITCH_OFF_OSSL: [&str; 1] = ["AllowOSFunctions = false"];

/// A maximum threat below the writes' `VeryLow` (`IOSSL_Api.cs` 70;
/// `OsslGate.cs` 96-107 and 208-212). The four count forms answer under it and
/// the write does not: `level <= m_maxThreatLevel` is false at 210, `functionControl`
/// is `THREATLEVEL` alone (142) so the arm returns the threat text at 211.
const FL_THREAT_OSSL: [&str; 1] = ["OSFunctionThreatLevel = None"];

/// The three stances' refusals of the same write, as the throw carries them and
/// not as the reason alone. The pin raises `Prefix() + "OSSL Permission Error:
/// " + why` for a reason and throws `Prefix() + "OSSL Permission Error: All
/// unsafe OSSL funtions disabled"` for the switch as its own literal
/// (`OsslGate.cs` 121-128), and Ferroan's `OsslGate::check_call` wraps a reason
/// the same way and throws the switch's literal as it is (`ossl_gate.rs`
/// 526-547), so the two answer one string either way. `Prefix()` is empty on
/// both sides because the region ships `PermissionErrorToOwner = false`
/// (`osslDefaultEnable.ini` 23). The write's function is `osForceCreateLink` in
/// all three stopped sections (`ForcedLink.cs` 247, 259 and 270), and the pin's
/// kill shout spells the whole of it out — `Script error: Script <asset>
/// encountered a problem and was stopped: <this>` — which is what the shout
/// compare below reads, as `link_object_message_replay.rs` 179-184 does for its
/// own two.
const FL_SHIPPED_REFUSAL: &str = "OSSL Permission Error: osForceCreateLink permission denied";

/// The gate's threat-level refusal of that write under `None`
/// (`OsslGate.cs` 210-211), with `ThreatLevel`'s own spelling of the two levels.
const FL_THREAT_REFUSAL: &str = "OSSL Permission Error: osForceCreateLink permission denied.  Allowed threat level is None but function threat level is VeryLow";

/// The master switch's refusal, the upstream "funtions" typo and all
/// (`OsslGate.cs` 118 and 124), which is what the switch-off section's stop
/// names: the switch's own literal, prefix included once, where a reason's wrap
/// would add the same prefix to a text that does not carry it.
const FL_SWITCH_OFF_REFUSAL: &str = "OSSL Permission Error: All unsafe OSSL funtions disabled";

// The seven sources the recording is of, from the tool's own manifest.
const FL_SRC_CREATE: &str =
    include_str!("../../../../../fixtures/script-oracle/forced-link-create.lsl");
const FL_SRC_BREAK: &str =
    include_str!("../../../../../fixtures/script-oracle/forced-link-break.lsl");
const FL_SRC_BREAK_ALL: &str =
    include_str!("../../../../../fixtures/script-oracle/forced-link-break-all.lsl");
const FL_SRC_COUNTS: &str =
    include_str!("../../../../../fixtures/script-oracle/forced-link-counts.lsl");
const FL_SRC_SHIPPED: &str =
    include_str!("../../../../../fixtures/script-oracle/forced-link-shipped.lsl");
const FL_SRC_SWITCH_OFF: &str =
    include_str!("../../../../../fixtures/script-oracle/forced-link-switch-off.lsl");
const FL_SRC_THREAT: &str =
    include_str!("../../../../../fixtures/script-oracle/forced-link-threat.lsl");

// ── The recording ────────────────────────────────────────────────────────────

/// One recorded section: the stance it ran under, the script and asset it
/// rezzed, and every line the pin's script said with its channel, in fire
/// order, beside the run record the stopped sections carry.
struct FlSection {
    name: String,
    ossl: Vec<String>,
    script: String,
    asset: Uuid,
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    status: Option<String>,
    on_run_queue: Option<String>,
    queue: usize,
}

impl FlSection {
    /// Whether the gate stopped this section: only a stopped section records a
    /// run state, a status and the run queue (`ForcedLink.cs` 706-711).
    fn stopped(&self) -> bool {
        self.status.is_some()
    }

    /// The section's channel-0 lines, in order.
    fn ch0(&self) -> Vec<&[u8]> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == 0)
            .map(|(_, message)| message.as_slice())
            .collect()
    }

    /// The section's debug-channel lines, in order.
    fn shouts(&self) -> Vec<&[u8]> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == DEBUG_CHANNEL)
            .map(|(_, message)| message.as_slice())
            .collect()
    }

    /// The stop text the recording's own `status` line carries after
    /// ` terminated=` (`ForcedLink.cs` 709 writes it there), which is what a
    /// region start whose gate stopped the script answers with.
    fn stop_text(&self) -> Option<&str> {
        self.status
            .as_deref()
            .and_then(|status| status.split_once(" terminated=").map(|(_, text)| text))
    }

    /// The refusal this section's own three stopped-section constants name, so
    /// the start below is compared against the recording rather than against a
    /// second spelling of it.
    fn refusal(&self) -> &'static str {
        match self.name.as_str() {
            "shipped" => FL_SHIPPED_REFUSAL,
            "switch-off" => FL_SWITCH_OFF_REFUSAL,
            "threat" => FL_THREAT_REFUSAL,
            other => panic!("the {other} section is not one the gate stops"),
        }
    }
}

fn fl_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Lowercase hex, the tool's own `Hex`, decoded. The ASCII half of the guard is
/// what makes the two-byte slices below land on character boundaries: the text
/// is a fixture's, so a byte index is the only index it may be sliced by.
fn fl_hex(text: &str, what: &str) -> Vec<u8> {
    assert!(
        text.is_ascii() && text.len().is_multiple_of(2),
        "the {what} is not an even run of hex digits: {text}"
    );
    (0..text.len() / 2)
        .map(|i| {
            u8::from_str_radix(&text[2 * i..2 * i + 2], 16)
                .unwrap_or_else(|error| panic!("the {what} is not hex: {text}: {error}"))
        })
        .collect()
}

/// The whole recording, checked against itself: the digest, the pin, the engine,
/// the seven sections in their recorded order, and every line's shape.
fn fl_recording() -> Vec<FlSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/forced-link.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/forced-link.sha256");
    assert_eq!(
        fl_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<FlSection> = Vec::new();
    let mut pinned = false;
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a forced-link.txt line has no key: {line}"));
        match key {
            "pin" => {
                assert!(!pinned, "the recording pins twice");
                assert_eq!(rest, FL_PIN, "forced-link.txt is not at the pin");
                pinned = true;
            }
            "section" => {
                sections.push(FlSection {
                    name: rest.to_owned(),
                    ossl: Vec::new(),
                    script: String::new(),
                    asset: Uuid::nil(),
                    says: Vec::new(),
                    state: None,
                    status: None,
                    on_run_queue: None,
                    queue: 0,
                });
            }
            "engine" => assert_eq!(
                rest, "InWorldz.Phlox",
                "forced-link.txt was not recorded on the pinned Phlox engine"
            ),
            "ossl" => fl_current(&mut sections).ossl.push(rest.to_owned()),
            "script" => fl_current(&mut sections).script = rest.to_owned(),
            "asset" => {
                fl_current(&mut sections).asset = Uuid::parse_str(rest)
                    .unwrap_or_else(|error| panic!("the recording's asset is not a UUID: {error}"))
            }
            "said" => {
                let (channel, hex) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a said line has no hex: {line}"));
                let channel: i32 = channel
                    .parse()
                    .unwrap_or_else(|error| panic!("the said channel is not a number: {error}"));
                fl_current(&mut sections)
                    .says
                    .push((channel, fl_hex(hex, "said line")));
            }
            "state" => fl_current(&mut sections).state = Some(rest.to_owned()),
            "status" => fl_current(&mut sections).status = Some(rest.to_owned()),
            "on-run-queue" => fl_current(&mut sections).on_run_queue = Some(rest.to_owned()),
            "queue" => {
                let count: usize = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("the queue count is not a number: {error}"));
                fl_current(&mut sections).queue = count;
            }
            other => panic!("forced-link.txt holds an unrecognised {other} line: {line}"),
        }
    }
    assert!(pinned, "the recording opens with no pin line");
    sections
}

/// The section a line belongs to, panicking on a line before the first section.
fn fl_current(sections: &mut [FlSection]) -> &mut FlSection {
    sections
        .last_mut()
        .expect("a forced-link.txt line precedes the first section")
}

/// The section by name.
fn fl_section<'a>(sections: &'a [FlSection], name: &str) -> &'a FlSection {
    sections
        .iter()
        .find(|found| found.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

/// The recording's shape as a whole: seven sections in the set's own order,
/// each one the recording of the source this test drives, each under the asset
/// the set pinned for it, and the three stances the set configured.
#[test]
fn the_recording_is_the_set_s_own() {
    let sections = fl_recording();
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "create",
            "break",
            "break-all",
            "counts",
            "shipped",
            "switch-off",
            "threat"
        ],
        "the recording's sections are not the set's seven, in their recorded order"
    );
    assert_eq!(sections.len(), FL_SECTIONS, "the section count moved");

    for (index, section) in sections.iter().enumerate() {
        // The set rezzes every section under `FlAsset(index + 1)`
        // (`ForcedLink.cs` 344, 368, 387, 424, 454, 483 and 509), and the pin's
        // stop shout names that asset, so the line is the tie between the
        // recording and the script the replay drives.
        let want_asset = Uuid::from_u128(FL_ASSET_BASE + (index as u128) + 1);
        assert_eq!(
            section.asset, want_asset,
            "the {} section rezzed under an asset outside the set's pinned family",
            section.name
        );
        let source = fl_source(&section.name);
        assert_eq!(
            section.script,
            fl_sha256(source.as_bytes()),
            "the {} section is not the recording of this source",
            section.name
        );
    }

    // The stances. The four open sections carry no `ossl` line at all, which is
    // the pin's harness reading no `[OSSL]` key and taking the gate's defaults;
    // the three stopped ones carry exactly what the set configured.
    let stance: &[(&str, &[&str])] = &[
        ("create", &[]),
        ("break", &[]),
        ("break-all", &[]),
        ("counts", &[]),
        ("shipped", &FL_SHIPPED_OSSL),
        ("switch-off", &FL_SWITCH_OFF_OSSL),
        ("threat", &FL_THREAT_OSSL),
    ];
    for (name, lines) in stance {
        let section = fl_section(&sections, name);
        let got: Vec<&str> = section.ossl.iter().map(String::as_str).collect();
        assert_eq!(got, *lines, "the {name} section's stance moved");
    }

    // The stopped sections record the stop the gate made, and the recorder
    // already required all three of its facts (`ForcedLink.cs` 688-691), so a
    // recording that fails here was not written by the run this replay is of.
    for name in ["shipped", "switch-off", "threat"] {
        let section = fl_section(&sections, name);
        let status = section
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {name} section records no stop"));
        assert!(
            status.contains("RunState=Killed") && status.contains("GeneralEnable=False"),
            "the {name} section's script is not killed: {status}"
        );
        assert_eq!(section.state.as_deref(), Some("Killed"));
        assert_eq!(
            section.on_run_queue.as_deref(),
            Some("false"),
            "the {name} section's script is still on the run queue"
        );
        // The stop's shout, naming the section's own asset key.
        let refusal = section.refusal();
        // The status line's own ` terminated=` text, which is where the same
        // refusal is written for the reader and which the region start below
        // answers with (`region_scripts.rs` 634-637).
        assert_eq!(
            section.stop_text(),
            Some(refusal),
            "the {name} section's status does not carry the refusal its shout names"
        );
        let want = format!(
            "Script error: Script {} encountered a problem and was stopped: {refusal}",
            section.asset
        );
        let got = section.shouts();
        assert_eq!(
            got.len(),
            1,
            "the {name} section shouted {} debug-channel lines, not the stop's one",
            got.len()
        );
        assert_eq!(
            got[0],
            want.as_bytes(),
            "the {name} section's stop shout is not the gate's refusal"
        );
    }

    // The open sections rest: every one of the recorder's own requirements at
    // 693-702, read back off the recording.
    for name in ["create", "break", "break-all", "counts"] {
        let section = fl_section(&sections, name);
        assert!(!section.stopped(), "the {name} section stopped");
        assert!(
            !section.says.is_empty(),
            "the {name} section said nothing, so it recorded no run"
        );
        for (channel, _) in &section.says {
            assert!(
                *channel == 0 || *channel == DEBUG_CHANNEL,
                "the {name} section said on channel {channel}"
            );
        }
    }
}

/// The eight calls and both of the doubled forms, required to appear in the
/// seven sources the recording is of. This is the row's brief — each call, both
/// forms where there are two, and the counts with an avatar seated — read off
/// the reference's own scripts and not off the module under test.
#[test]
fn the_seven_sources_carry_every_form_the_row_owns() {
    let forms: &[(&str, &str, usize)] = &[
        ("osForceCreateLink", FL_SRC_CREATE, 1),
        ("osForceBreakLink", FL_SRC_BREAK, 1),
        ("osForceBreakAllLinks", FL_SRC_BREAK_ALL, 1),
        ("osGetLinkNumber", FL_SRC_COUNTS, 1),
        ("osGetPrimCount()", FL_SRC_COUNTS, 1),
        ("osGetPrimCount(\"", FL_SRC_COUNTS, 1),
        ("osGetSittingAvatarsCount()", FL_SRC_COUNTS, 1),
        ("osGetSittingAvatarsCount(\"", FL_SRC_COUNTS, 1),
    ];
    for (form, source, minimum) in forms {
        let count = source.matches(*form).count();
        assert!(
            count >= *minimum,
            "no source says {form} at least {minimum} time(s); the counting found {count}"
        );
    }
    // The write appears in the three stance sections too, as the call the gate
    // refuses; the counts the stance refuses are the four `gate=none` forms.
    for (name, source) in [
        ("shipped", FL_SRC_SHIPPED),
        ("switch-off", FL_SRC_SWITCH_OFF),
        ("threat", FL_SRC_THREAT),
    ] {
        assert!(
            source.contains("osForceCreateLink"),
            "the {name} section carries no forced write for the gate to refuse"
        );
    }
    // The counts with an avatar seated: the counts source addresses the seated
    // one's link number by name, which only resolves with a sitter present
    // (`SceneObjectGroup.cs` 6918-6931's sitting tail).
    assert!(
        FL_SRC_COUNTS.contains(&format!(
            "osGetLinkNumber(\"{FL_SITTER_FIRST} {FL_SITTER_LAST}\")"
        )),
        "the counts section never asks for the sitter's link number"
    );
}

/// The section's source, by name.
fn fl_source(name: &str) -> &'static str {
    match name {
        "create" => FL_SRC_CREATE,
        "break" => FL_SRC_BREAK,
        "break-all" => FL_SRC_BREAK_ALL,
        "counts" => FL_SRC_COUNTS,
        "shipped" => FL_SRC_SHIPPED,
        "switch-off" => FL_SRC_SWITCH_OFF,
        "threat" => FL_SRC_THREAT,
        other => panic!("no source is known for {other}"),
    }
}

// ── The scene ────────────────────────────────────────────────────────────────

/// One prim of a section's scene.
struct FlPrim {
    uuid: u128,
    name: &'static str,
}

/// One section's scene before the run: the prims in the recorder's root-first
/// order, the groups they stand in (each a list of prim indices, root first),
/// the index of the prim carrying the script, and the index the section seats an
/// avatar on, if it seats one.
struct FlLayout {
    prims: Vec<FlPrim>,
    groups: Vec<Vec<usize>>,
    carrier: usize,
    seat: Option<usize>,
    item: u128,
}

impl FlLayout {
    fn prim(&self, index: usize) -> Uuid {
        Uuid::from_u128(self.prims[index].uuid)
    }
}

/// The section's scene, from the set's own layouts (`ForcedLink.cs` 331-515).
/// The uuids are the set's pinned ones and the item is the one it rezzed under,
/// so the script the recording is of runs on the part the recording's ids name.
fn fl_layout(name: &str) -> FlLayout {
    let prim = |n: u128| FL_PRIM_BASE + n;
    let item = |n: u128| FL_ITEM_BASE + n;
    match name {
        // Two solos, the caller's and a target eight metres off it.
        "create" => FlLayout {
            prims: vec![
                FlPrim {
                    uuid: prim(1),
                    name: FL_ROOT_NAME,
                },
                FlPrim {
                    uuid: prim(2),
                    name: FL_TARGET_NAME,
                },
            ],
            groups: vec![vec![0], vec![1]],
            carrier: 0,
            seat: None,
            item: item(1),
        },
        // Three prims pre-linked, root, child and grandchild.
        "break" => FlLayout {
            prims: vec![
                FlPrim {
                    uuid: prim(3),
                    name: FL_ROOT_NAME,
                },
                FlPrim {
                    uuid: prim(4),
                    name: FL_CHILD_NAME,
                },
                FlPrim {
                    uuid: prim(5),
                    name: FL_GRAND_NAME,
                },
            ],
            groups: vec![vec![0, 1, 2]],
            carrier: 0,
            seat: None,
            item: item(2),
        },
        "break-all" => FlLayout {
            prims: vec![
                FlPrim {
                    uuid: prim(6),
                    name: FL_ROOT_NAME,
                },
                FlPrim {
                    uuid: prim(7),
                    name: FL_CHILD_NAME,
                },
                FlPrim {
                    uuid: prim(8),
                    name: FL_GRAND_NAME,
                },
            ],
            groups: vec![vec![0, 1, 2]],
            carrier: 0,
            seat: None,
            item: item(3),
        },
        // Two prims linked, one avatar seated on the child before the run.
        "counts" => FlLayout {
            prims: vec![
                FlPrim {
                    uuid: prim(9),
                    name: FL_ROOT_NAME,
                },
                FlPrim {
                    uuid: prim(10),
                    name: FL_CHILD_NAME,
                },
            ],
            groups: vec![vec![0, 1]],
            carrier: 0,
            seat: Some(1),
            item: item(4),
        },
        "shipped" => FlLayout {
            prims: vec![
                FlPrim {
                    uuid: prim(11),
                    name: FL_ROOT_NAME,
                },
                FlPrim {
                    uuid: prim(12),
                    name: FL_TARGET_NAME,
                },
            ],
            groups: vec![vec![0], vec![1]],
            carrier: 0,
            seat: None,
            item: item(5),
        },
        "switch-off" => FlLayout {
            prims: vec![
                FlPrim {
                    uuid: prim(13),
                    name: FL_ROOT_NAME,
                },
                FlPrim {
                    uuid: prim(14),
                    name: FL_TARGET_NAME,
                },
            ],
            groups: vec![vec![0], vec![1]],
            carrier: 0,
            seat: None,
            item: item(6),
        },
        "threat" => FlLayout {
            prims: vec![
                FlPrim {
                    uuid: prim(15),
                    name: FL_ROOT_NAME,
                },
                FlPrim {
                    uuid: prim(16),
                    name: FL_TARGET_NAME,
                },
            ],
            groups: vec![vec![0], vec![1]],
            carrier: 0,
            seat: None,
            item: item(7),
        },
        other => panic!("no layout is known for {other}"),
    }
}

/// One stored part: a blank part at the section's uuid, name and owner, the
/// pin's part default owner mask, the layout's link number, and the script item
/// the set rezzed. The owner mask carries the modify bit
/// `CreateLinkCore` 6857-6860 reads on both roots, and `lu`'s link replay
/// sets it for the same reason.
///
/// The base mask is set for a second, less obvious reason. `blank_part()`
/// (`xml_read.rs` 1025-1049) leaves `base_mask` at 0, and a stored part's own
/// value comes off its row (`objects.rs` 1028, written back out at `xml.rs`
/// 443), so a test-built part carries neither. Every group merge ends in
/// `LinkPartsToGroup`'s child-mask adjust (`link.rs` 555-559 through
/// 616-636 and `prim_flags.rs` 316-319), which multiplies by it: each child
/// takes `root_owner & part.base_mask` (677) and the root keeps only
/// `(owner_mask & PERM_MOVE) | ((new_owner | folded) & !PERM_MOVE)` over a
/// `new_owner` already cut by every part's base mask (667-670, 683-684). A zero
/// base mask therefore strips `PERM_MODIFY` from every child and leaves the
/// root `PERM_MOVE` alone, and the section's next forced write is refused at
/// 6857-6860 for a permission reason the pin's own run never met. The value is
/// the one `script_rez.rs` 1867 and 1890 assert on a rezzed root, and the
/// sibling `frame/tests/forced_link_refusals.rs` 69-89 installs the same value
/// on the parts it builds.
fn fl_part(prim: &FlPrim, link_num: i32, item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(prim.uuid);
    part.name = prim.name.to_owned();
    part.owner_id = Uuid::from_u128(FL_OWNER);
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.base_mask = ferroan_types::PERM_ALL_EFFECTIVE;
    part.link_num = link_num;
    if let Some(item_id) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item_id);
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// One stored group, the root first as the recorder's layouts hold them.
fn fl_group(parts: Vec<ObjectPart>) -> ObjectGroup {
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// The frame holding the section's scene, opened on the config its stance
/// records. `open_scene` builds the gate from this same config
/// (`frame/scene_open.rs` 192, which is the production path's wiring through
/// `frame/run.rs` 382), so the `[OSSL]` lines the section recorded are the ones
/// its gate reads.
///
/// `collidable_prims` is off, as the two replays that seat take it: the
/// recorder's harness is a `SchedulerHarness` on a `BasicScene` that overrides
/// no `SitAvatar` (`SceneHelpers.cs` 331-341), so the pin's sit answers the base
/// 0 and seats through the direct path. Collidable, this same blank part is
/// placed as a zero-scale box body, the sit ray answers the ignore status for
/// geometry it cannot test and the pin drops that status bare
/// (`agent_info_replay.rs` 564-589 records the whole reading, and
/// `identity_getters_replay.rs` 381-395 takes the flag for the same reason).
fn fl_frame(layout: &FlLayout, ossl: &[String]) -> TerrainFrame {
    let ini = if ossl.is_empty() {
        FL_OPEN_INI.to_owned()
    } else {
        format!(
            "[Startup]\nphysics = Jolt\n[OSSL]\n{}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
            ossl.join("\n")
        )
    };
    let mut parts: Vec<ObjectPart> = Vec::with_capacity(layout.prims.len());
    for (index, prim) in layout.prims.iter().enumerate() {
        let item = if index == layout.carrier {
            Some(layout.item)
        } else {
            None
        };
        // A solo's root numbers 0 (`SceneObjectGroup.SetRootPart` 2889-2901) and
        // a linked set's root 1 with its children 2 up, the shape the recorder
        // pins at `FlRequireLinkset` 574-577 and the link replay's layouts hold.
        let link_num = {
            let group = layout
                .groups
                .iter()
                .find(|members| members.contains(&index))
                .unwrap_or_else(|| panic!("prim {index} stands in no group of its layout"));
            let rank = group
                .iter()
                .position(|found| *found == index)
                .expect("the prim is in the group just found");
            if group.len() == 1 { 0 } else { rank as i32 + 1 }
        };
        parts.push(fl_part(prim, link_num, item));
    }
    let mut groups: Vec<ObjectGroup> = Vec::new();
    for members in &layout.groups {
        groups.push(fl_group(
            members.iter().map(|index| parts[*index].clone()).collect(),
        ));
    }
    let config = Config::parse(&ini).expect("the section's ini parses");
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        PhysicsScaleLimits::default(),
        false,
        true,
        String::new(),
        config,
    )
    .unwrap_or_else(|error| panic!("the frame did not open: {error}"))
}

// ── The session ──────────────────────────────────────────────────────────────

/// One running session: the sink's end, what it has said, and how it ended.
struct FlSession {
    notes: std::sync::mpsc::Receiver<RegionNote>,
    says: Vec<(i32, Vec<u8>)>,
    faults: Vec<String>,
    killed: Option<String>,
}

impl FlSession {
    /// The session's channel-0 lines, in order.
    fn ch0(&self) -> Vec<&[u8]> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == 0)
            .map(|(_, message)| message.as_slice())
            .collect()
    }

    /// How the session ended, if it did: the kill's own text, or a fault.
    fn ended(&self) -> Option<&str> {
        self.killed
            .as_deref()
            .or_else(|| self.faults.first().map(String::as_str))
    }

    /// Every note the sink has already handed over.
    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(batch) => self
                    .says
                    .extend(batch.into_iter().map(|say| (say.channel, say.message))),
                RegionNote::Ran(_) => {}
                RegionNote::Fault(text) => self.faults.push(text),
                RegionNote::Killed { message } => self.killed = Some(message),
            }
        }
    }

    /// The session's says as text, for a failure message.
    fn text(&self) -> Vec<String> {
        self.says
            .iter()
            .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
            .collect()
    }
}

/// The region start of the section's one script, through the production entry
/// and under the recording's own asset key, which the gate's stop shout names.
///
/// A section the gate stopped does not answer `Started`: the stop lands while
/// the start is still waiting on the script, so the pending resolves to
/// `Refused` carrying the gate's own text (`region_scripts.rs` 634-637 turns
/// the wait's answer into that variant), and that is the shape
/// `frame.rs` 39611-39622 pins for the same start under `AllowOSFunctions =
/// false`. The refusal is compared against the recording's own ` terminated=`
/// text and not against a second spelling of it, so the three stopped sections
/// below prove the gate stopped the script for the reason the pin recorded.
/// The says each of them made before the stop are already in the sink, which
/// the start does not own.
fn fl_start(
    frame: &TerrainFrame,
    section: &FlSection,
    part: Uuid,
    item: u128,
    asset: Uuid,
    source: &str,
) -> FlSession {
    let name = section.name.as_str();
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let script_item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: asset,
    };
    let outcome = frame
        .start_region_script(script_item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    if section.stopped() {
        let stop = section
            .stop_text()
            .unwrap_or_else(|| panic!("the {name} section stopped and records no stop text"));
        assert_eq!(
            stop,
            section.refusal(),
            "the {name} section's recorded stop is not the refusal its shout names"
        );
        assert_eq!(
            outcome,
            RegionScriptOutcome::Refused(stop.to_owned()),
            "the {name} script did not stop at the gate with the pin's text"
        );
    } else {
        assert!(
            matches!(outcome, RegionScriptOutcome::Started { .. }),
            "the {name} script did not start: {outcome:?}"
        );
    }
    FlSession {
        notes: rx,
        says: Vec::new(),
        faults: Vec::new(),
        killed: None,
    }
}

/// One pump at the frozen clock's current reading.
fn fl_pump(thread: &Arc<ScriptThread>, now: &mut u64) {
    let report = thread.set_region_clock(Some(*now)).expect("the pump runs");
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
}

/// Seat one viewer on a part, the presence the oracle's
/// `SceneHelpers.AddScenePresence` plus `HandleAgentRequestSit` give
/// (`ForcedLink.cs` 411-421 does the same three steps and asserts the same
/// `ParentID != 0`), by the recipe `identity_getters_replay.rs` 506-535 already
/// proves: the sit lands through the viewer pipeline's `AgentRequestSit` door,
/// the engine branch answers false because the frame's scene places no body
/// (`fl_frame`'s doc), and the position fallback at `ScenePresence.cs` 3516
/// seats. The pose is the pin's own — one metre along and one metre across the
/// seat (`SeatedAvatarLinkTests.cs` 56) — and with the blank part's own
/// `group_position` and `offset` both at the origin (`xml_read.rs` 1050-1051)
/// and its `SitActiveRange` default of 0, the 10 m bound at 3513-3514 is the
/// only distance the sit reads. `wait_frames` lets the inbound queue drain
/// before the region start posts, so the seat is on the part before the first
/// case reads it.
fn fl_seat(frame: &TerrainFrame, on: Uuid) {
    let agent = Uuid::from_u128(FL_SITTER);
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: FL_SITTER_FIRST.to_owned(),
            last_name: FL_SITTER_LAST.to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at([1.0, 1.0, 0.0]));
    // Stage 3 of the pin's login (`SceneHelpers.cs` 546-560): the constructor
    // leaves `IsChildAgent` set at `ScenePresence.cs` 1185 and `CompleteMovement`
    // clears it through `MakeRootAgent` at 1484, so the pose alone seats a child
    // and the sitter below has to be the root the recording's section seats.
    frame.set_child(agent, false).unwrap();
    frame.sit_request(agent, on, [0.0, 0.0, 0.0]).unwrap();
    wait_frames(frame, 1);
}

// ── The drive ────────────────────────────────────────────────────────────────

/// One section's whole replay: the scene under the recording's ids, the seat
/// where the section seats one, the region start, the settle on the stepped
/// frozen clock, the quiesce, and the compares — the said stream byte for byte
/// with its channels and its order, the run record, and the post-conditions the
/// recorder itself asserts.
fn fl_run_section(name: &'static str) {
    let sections = fl_recording();
    let section = fl_section(&sections, name);
    let layout = fl_layout(name);
    let source = fl_source(name);
    assert_eq!(
        section.script,
        fl_sha256(source.as_bytes()),
        "the {name} section is not the recording of this source"
    );

    let frame = fl_frame(&layout, &section.ossl);
    // The module-less harness's edit answer: `NoModule` answers true before any
    // rule (docs/found/Q507.md), as the pin's `CanEditObject` does where no
    // permissions module is registered. No forced call reads it — that is the
    // point of the row — and the section sets it anyway so the scene the pin
    // built and the scene this drives are the same scene.
    frame
        .set_edit_permissions(PermissionMode::NoModule)
        .unwrap()
        .blocking_wait()
        .unwrap();

    let thread = frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame started a script thread");
    let mut now = FL_T0;
    thread
        .set_region_clock(Some(now))
        .expect("the clock freezes");

    if let Some(index) = layout.seat {
        fl_seat(&frame, layout.prim(index));
    }

    let mut session = fl_start(
        &frame,
        section,
        layout.prim(layout.carrier),
        layout.item,
        section.asset,
        source,
    );

    // The settle, on the recorder's own predicate (`ForcedLink.cs` 673-677): a
    // resting section is done when its channel-0 stream reaches the recorded
    // length and its run state reads Waiting — the state this drives is checked
    // below, and the clock is what the loop steps to reach it — while a stopped
    // one is done at the kill and not at a say count, since the gate stops the
    // script before the case after the refused write can say anything.
    let want = section.ch0().len();
    let deadline = Instant::now() + FL_WAIT;
    loop {
        session.drain();
        let done = if section.stopped() {
            session.ended().is_some()
        } else {
            session.ch0().len() >= want
        };
        if done {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the {name} section did not settle: {} channel-0 of {} line(s) {:?}, ended with {:?}",
            session.ch0().len(),
            want,
            session.text(),
            session.ended()
        );
        now += FL_STEP;
        fl_pump(&thread, &mut now);
        std::thread::sleep(FL_TICK);
    }

    // The quiesce: a step past the last wake, a pump, and a short window in
    // which anything that still arrives lands in the compares below rather than
    // after them.
    now += FL_STEP * 5;
    fl_pump(&thread, &mut now);
    let quiet = Instant::now() + FL_QUIET;
    while Instant::now() < quiet {
        session.drain();
        std::thread::sleep(Duration::from_millis(10));
    }

    // The said stream: every line of the section, channel and order included,
    // byte for byte. This is the whole of the row's witness — the eight calls'
    // answers are these lines.
    let got = &session.says;
    assert_eq!(
        got.len(),
        section.says.len(),
        "the {name} section said {} lines, the pin recorded {}: Ferroan {:?}, the pin {:?}",
        got.len(),
        section.says.len(),
        session.text(),
        section
            .says
            .iter()
            .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
            .collect::<Vec<_>>()
    );
    for (index, ((got_channel, got_line), (want_channel, want_line))) in
        got.iter().zip(&section.says).enumerate()
    {
        assert_eq!(
            got_channel, want_channel,
            "line {index} of the {name} section arrived on another channel"
        );
        assert_eq!(
            got_line,
            want_line,
            "line {index} of the {name} section: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(got_line),
            String::from_utf8_lossy(want_line)
        );
    }

    // The run record. A stopped section's session is no longer held, which is
    // the pin's own `RunState=Killed` and `IsOnRunQueue == false`
    // (`ForcedLink.cs` 689 and 691) read from the other side (`thread.rs`
    // 456-466); a resting one is Waiting (`ForcedLink.cs` 695) with the
    // recorded `queue` line (712) behind it and no wake left.
    let state = thread
        .session_state(Uuid::from_u128(layout.item))
        .expect("the state reads");
    if section.stopped() {
        assert!(
            state.is_none(),
            "the {} script is still held after the gate stopped it",
            name
        );
        let end = session
            .ended()
            .unwrap_or_else(|| panic!("the {name} script did not stop"));
        let refusal = section.refusal();
        assert!(
            end.contains(refusal),
            "the {name} script stopped for another reason: {end}"
        );
        assert!(
            session.faults.is_empty(),
            "the {name} script faulted rather than stopping at the gate: {:?}",
            session.faults
        );
    } else {
        assert!(
            session.ended().is_none(),
            "the {name} script stopped: {:?}",
            session.ended()
        );
        let state = state.unwrap_or_else(|| panic!("the {name} script is not held"));
        assert_eq!(
            state.runstate.name(),
            "Waiting",
            "the {} script's run state",
            name
        );
        assert_eq!(
            state.queue.len(),
            section.queue,
            "the {} script's queue",
            name
        );
        assert_eq!(state.wake, None, "the resting {} script left a wake", name);
    }

    // The structure, where the recorder asserts one. These are the pin's facts
    // about the scene and not the script's words about them, so they are read
    // back through the frame rather than trusted to the says.
    let root = layout.prim(layout.carrier);
    match name {
        "create" => {
            // `ForcedLink.cs` 347-350 requires two facts and no more: the
            // caller's group holds two prims, and the target is in the same
            // group as the caller. Which group survives is not one of them —
            // the section's last write passes `parent == 0`
            // (`forced-link-create.lsl` 16, `LSLSystemAPI.cs` 6862-6863), so the
            // target's group is the one that stays and the target is its root
            // at 1 with the caller its child at 2. The recording's last two
            // says are those two numbers (`zero-parent-target-name 1`,
            // `zero-parent-host-name 2`), and the two asserts below read them
            // back off the structure rather than trusting the words.
            assert_eq!(
                fl_group_size(&frame, root),
                2,
                "the create section's caller group"
            );
            assert_eq!(
                fl_root_of(&frame, layout.prim(1)),
                fl_root_of(&frame, root),
                "the target is not in the caller's group"
            );
            assert_eq!(
                fl_link_num(&frame, layout.prim(1)),
                1,
                "the target did not survive as its own group's root"
            );
            assert_eq!(
                fl_link_num(&frame, root),
                2,
                "the caller did not become the surviving group's child"
            );
        }
        "break-all" => {
            // `ForcedLink.cs` 390-391: the caller's group holds one prim.
            assert_eq!(
                fl_group_size(&frame, root),
                1,
                "the break-all section's caller group"
            );
        }
        "shipped" | "switch-off" | "threat" => {
            // `ForcedLink.cs` 462, 487 and 513: each refused write left the
            // caller alone. Only `shipped` (464) also requires the target to
            // have stayed outside the caller's group, so only it asserts that.
            assert_eq!(
                fl_group_size(&frame, root),
                1,
                "the {name} section's caller group"
            );
            if name == "shipped" {
                assert_eq!(
                    fl_root_of(&frame, layout.prim(1)),
                    layout.prim(1),
                    "the shipped section's refused write moved the target"
                );
            }
        }
        "counts" => {
            // The seat survives the run: a forced call stands no sitter up
            // where YEngine's does (`LSL_Api.cs` 5045-5047, 5091-5093; D124),
            // and the section's own counts say 1 beside it.
            assert_eq!(
                fl_group_size(&frame, root),
                2,
                "the counts section's linkset"
            );
            assert_eq!(
                fl_link_num(&frame, layout.prim(1)),
                2,
                "the child's link number"
            );
        }
        _ => {}
    }
}

/// A part's link number, read back through the frame.
fn fl_link_num(frame: &TerrainFrame, uuid: Uuid) -> i32 {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .objects
        .part_link_num(local)
        .unwrap_or_else(|| panic!("the part {uuid} has no link number"))
}

/// The uuid of the part's group root, read back through the frame.
fn fl_root_of(frame: &TerrainFrame, uuid: Uuid) -> Uuid {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let root = frame
        .objects
        .root_local(local)
        .unwrap_or_else(|| panic!("the part {uuid} has no root"));
    frame
        .objects
        .part_uuid(root)
        .unwrap_or_else(|| panic!("the root of {uuid} has no uuid"))
}

/// How many prims stand in the part's group, read back through the frame — the
/// number `osGetPrimCount` answers (`SceneObjectGroup.PrimCount` 620-624).
fn fl_group_size(frame: &TerrainFrame, uuid: Uuid) -> usize {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let root = frame
        .objects
        .root_local(local)
        .unwrap_or_else(|| panic!("the part {uuid} has no root"));
    frame
        .objects
        .group_local_ids(root)
        .unwrap_or_else(|| panic!("the root of {uuid} holds no group"))
        .len()
}

// ── The sections ─────────────────────────────────────────────────────────────

/// The create table: fifteen cases over two solos, the caller linking its target
/// into its own group and then into the other's, which is `CreateLinkCore`'s
/// `parent` branch at 6862-6863 read from both sides.
#[test]
fn the_create_section_replays() {
    fl_run_section("create");
}

/// The break table: fourteen cases over three pre-linked prims, every branch of
/// `BreakLinkCore` 6899-6955 in one run.
#[test]
fn the_break_section_replays() {
    fl_run_section("break");
}

/// The break-all table: ten cases over three pre-linked prims and the single
/// `osForceBreakAllLinks()` at `forced-link-break-all.lsl` 8. The six reads
/// after it witness what the core's real delink left — the caller a solo whose
/// `llGetNumberOfPrims` and `osGetPrimCount` both say 1, both child names gone
/// at -1, the root's own link number back at 0 — and the two count forms answer
/// 0 over a group with no sitter. The section makes that one call and no more,
/// so the `PrimCount < 2` silence a second call on the solo it leaves would owe
/// (6990) is proved by `frame/tests/forced_link_refusals.rs`'s solo scene and
/// not by this recording.
#[test]
fn the_break_all_section_replays() {
    fl_run_section("break-all");
}

/// The counts table over a two-prim linkset with one avatar seated on its
/// child: eighteen cases, all eight calls and both of the doubled forms, with a
/// sitter present so every count is answered against one.
#[test]
fn the_counts_section_replays_with_a_sitter_seated() {
    fl_run_section("counts");
}

/// The shipped stance: the three `Allow_` lines the region ships, under which
/// the first ungated count answers and the first forced write is refused and
/// stops the script.
#[test]
fn the_shipped_section_stops_at_the_first_write() {
    fl_run_section("shipped");
}

/// The master switch off: the four `gate=none` counts still answer, because the
/// pin's four bodies carry no `OsslCheck()` line at all (14182, 14185, 14192,
/// 14195), and the write stops the script at the per-call `Check`'s own
/// master-switch throw (`OsslGate.cs` 121-124) before its threat test runs.
#[test]
fn the_switch_off_section_answers_the_four_counts_and_stops() {
    fl_run_section("switch-off");
}

/// A maximum threat below the writes' `VeryLow`: the counts answer, the write is
/// refused by the threat arm at 208-212 and stops the script.
#[test]
fn the_threat_section_stops_at_the_first_write() {
    fl_run_section("threat");
}
