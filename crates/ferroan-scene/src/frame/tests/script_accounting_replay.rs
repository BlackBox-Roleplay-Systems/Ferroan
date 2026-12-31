// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q772's per-item script accounting recording against the pin:
//! `fixtures/script-oracle/scriptaccounting.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the
//! entry the production region start runs and the entry the bridge's part
//! owner serves (D39: the frame owns the scene state, and the script thread
//! blocks for the answer while this frame thread answers its own request
//! loop).
//!
//! The recording holds five sections, each asking the four accounting codes
//! (`llGetObjectDetails` 9, 11, 12 and 10001) beside code 10: a prim
//! carrying a completed filler, the asker and a notecard; the same two
//! scripts split over a linkset's root and child; a prim carrying the asker,
//! a completed filler and a script rezzed with its Running flag off; the
//! asker on one prim asking about a prim with no items; and a script asking
//! a standing avatar with no attachments. Every case's answer is the pin's
//! exact text said with `llSay` on channel 0 — exact integers for the three
//! count codes, and a verdict word for the two codes the reference itself
//! carries no exact value for (`ScriptAccounting.cs` records why) — so a
//! wrong count, an empty list read as a zero element, a root-only sum, a
//! handler answering a constant, or the avatar path falling to its
//! unknown-detail arm all fail the compare byte for byte.
//!
//! The engine-side figures come from the per-item accounting Q772 publishes
//! through the shared run-time state: the group's held sessions' count,
//! their decaying execution time and their VM memory in use, read here
//! while the asking script's own thread is blocked in this call (D181).
//! Code 11's allowance reads the inventory count rather than the engine's
//! held state, and the stopped section — a held-not-running script beside
//! its running asker — is the case that tells the two rules apart.
//!
//! The rules the recording cannot carry are recorded in docs/found/Q772.md.
//! The one this replay is built around: the pin's timeslice is eight
//! opcodes (`PhloxExecutionScheduler.cs` 69), so a script mid its own
//! handler already carries a charged decaying average there, while a
//! Ferroan drive runs the handler to completion and charges after it — so
//! every section that reads code 12 positive carries a filler whose run
//! completed before the asker started, and the verdict rides ground both
//! sides share rather than the slice-granularity divergence.
//!
//! `scriptaccounting.lsl` and its three siblings are the sections' scripts;
//! the recording's own `script` lines tie each section to its file, and
//! `scriptaccounting.sha256` covers the recording. The filler
//! (`scriptaccounting-filler.lsl`) is the empty-`state_entry` script the
//! oracle rez's and pumps to a completed slice; the recording names no item
//! id for any rezzed script, so the replay's own ids stand below, keyed
//! consistently between each stored inventory row and the region start that
//! holds the session.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const ACCOUNTING_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const ACCOUNTING_WAIT: Duration = Duration::from_secs(30);

/// The keys the oracle places (ScriptAccounting.cs): the asker's prim in
/// every section, the empty prim the noscript section asks about, the avatar
/// the avatar section seats, and the linkset's child.
const ACCT_SOURCE: u128 = 0x1111;
const ACCT_EMPTY: u128 = 0x8888;
const ACCT_AVATAR: u128 = 0x5555;
const ACCT_CHILD: u128 = 0x7777;

/// The owner every part carries, as the oracle's part constructor sets it
/// (ObjectDetails.cs `AddDetailsPrim`, the same helper this set's prims are
/// added with).
const ACCT_OWNER: u128 = 0x2222;
const ACCT_OWNER_TEXT: &str = "00000000-0000-0000-0000-000000002222";

/// The fixed item and asset ids the oracle gives the solo prim's notecard
/// and the stopped section's stopped script (ScriptAccounting.cs).
const ACCT_NOTE_ITEM: u128 = 0xa501;
const ACCT_NOTE_ASSET: u128 = 0xa502;
const ACCT_STOPPED_ITEM: u128 = 0xa503;
const ACCT_STOPPED_ASSET: u128 = 0xa504;

/// The replay's own item ids for the scripts it starts. The recording names
/// none — the harness generates the rezzed scripts' ids and the said lines
/// never carry one — so each is the replay's own, keyed once between the
/// stored inventory row and the region start that holds the session.
const ACCT_ITEM_SOLO_FILLER: u128 = 0x7720_0001;
const ACCT_ITEM_SOLO_ASKER: u128 = 0x7720_0002;
const ACCT_ITEM_LINK_FILLER: u128 = 0x7720_0003;
const ACCT_ITEM_LINK_ASKER: u128 = 0x7720_0004;
const ACCT_ITEM_STOPPED_FILLER: u128 = 0x7720_0005;
const ACCT_ITEM_STOPPED_ASKER: u128 = 0x7720_0006;
const ACCT_ITEM_NOSCRIPT_ASKER: u128 = 0x7720_0007;
const ACCT_ITEM_AVATAR_ASKER: u128 = 0x7720_0008;

/// `PrimAt` (tools/script-oracle/Program.cs), the position every section's
/// part and the avatar sit at.
const ACCT_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// The six cases, in the order the oracle's script says them
/// (ScriptAccounting.cs `AccountingCasesFor`): the three integer codes, the
/// three in one list for the order, and the two verdict codes.
const ACCOUNTING_CASES: [&str; 6] = [
    "acc_running_count",
    "acc_total_count",
    "acc_script_memory",
    "acc_counts",
    "acc_script_time",
    "acc_memory_used",
];

/// The five section names, in the order the oracle runs them.
const ACCOUNTING_SECTIONS: [&str; 5] = ["solo", "linkset", "stopped", "noscript", "avatar"];

/// One recorded section: its said bytes in case order, the queue the run
/// left, and the prim state line it carries beside them.
struct AccountingSection {
    name: String,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
    prim_at: Option<[f32; 3]>,
    prim_uuid: Option<String>,
}

impl AccountingSection {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            says: Vec::new(),
            queue: None,
            prim_at: None,
            prim_uuid: None,
        }
    }
}

/// The recording and its digest, every tie checked: the digest over the
/// recording, the pin, the engine, each section's script hash against the
/// file its section maps to, and the shape — five sections in the order the
/// oracle runs them, six said lines per section, an empty queue, and the
/// prim line naming the part the section asks about.
fn accounting_recording() -> Vec<AccountingSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/scriptaccounting.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/scriptaccounting.sha256");
    assert_eq!(
        acct_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<AccountingSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(ACCOUNTING_PIN),
                    "scriptaccounting.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(AccountingSection::new(name));
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "scriptaccounting.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                let section = sections
                    .last()
                    .expect("a scriptaccounting.txt script line before any section");
                assert_eq!(
                    hash,
                    &acct_sha256(section_script(&section.name).as_bytes()),
                    "the {} section is not the recording of its own script",
                    section.name
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("prim") => {
                let uuid = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no key"));
                assert_eq!(words.next(), Some("at"), "a prim line has no `at`");
                let at = [
                    acct_number(&mut words, "prim"),
                    acct_number(&mut words, "prim"),
                    acct_number(&mut words, "prim"),
                ];
                assert!(words.next().is_none(), "a prim line has extra words");
                let section = current_section(&mut sections);
                section.prim_at = Some(at);
                section.prim_uuid = Some(uuid.to_owned());
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = acct_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_section(&mut sections).says.push(bytes);
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_section(&mut sections).queue = Some(count);
            }
            Some("avatar") => {
                let uuid = words.next().expect("an avatar line has no key");
                assert_eq!(
                    uuid,
                    Uuid::from_u128(ACCT_AVATAR).to_string(),
                    "the avatar section seats a key the oracle does not"
                );
                assert!(words.next().is_none(), "an avatar line has extra words");
            }
            other => panic!("an unrecognised scriptaccounting.txt line: {other:?}"),
        }
    }

    // The shape: the five sections in the order the oracle runs them, each
    // saying its six cases and leaving an empty queue, and each prim line
    // naming the part the section asks about — the asker's own prim in every
    // section but the noscript one, whose asker sits on the source prim and
    // asks about the empty one.
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names, ACCOUNTING_SECTIONS,
        "the sections are not the five the oracle runs"
    );
    for (section, name) in sections.iter().zip(ACCOUNTING_SECTIONS) {
        assert_eq!(
            section.says.len(),
            ACCOUNTING_CASES.len(),
            "the {} section recorded {} says for {} cases",
            section.name,
            section.says.len(),
            ACCOUNTING_CASES.len()
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
        assert_eq!(
            section.prim_at,
            Some(ACCT_AT),
            "the {} section's prim is not where the oracle placed it",
            section.name
        );
        let asked = if name == "noscript" {
            ACCT_EMPTY
        } else {
            ACCT_SOURCE
        };
        assert_eq!(
            section.prim_uuid.as_deref(),
            Some(Uuid::from_u128(asked).to_string().as_str()),
            "the {} section's prim line is not the part it asks about",
            section.name
        );
    }
    sections
}

/// Each section's asker script. The solo, linkset and stopped sections share
/// one (the oracle's `AccountingScript`, asked about the source prim); the
/// noscript and avatar sections ask about a different key, so each carries
/// its own text.
fn section_script(name: &str) -> &'static str {
    match name {
        "solo" | "linkset" | "stopped" => {
            include_str!("../../../../../fixtures/script-oracle/scriptaccounting.lsl")
        }
        "noscript" => {
            include_str!("../../../../../fixtures/script-oracle/scriptaccounting-noscript.lsl")
        }
        "avatar" => {
            include_str!("../../../../../fixtures/script-oracle/scriptaccounting-avatar.lsl")
        }
        other => panic!("the recording holds a section {other} the oracle does not run"),
    }
}

/// The filler's source — the empty-`state_entry` script the oracle rez's and
/// pumps to a completed slice in the solo, linkset and stopped sections.
fn filler_script() -> &'static str {
    include_str!("../../../../../fixtures/script-oracle/scriptaccounting-filler.lsl")
}

fn current_section(sections: &mut [AccountingSection]) -> &mut AccountingSection {
    sections
        .last_mut()
        .expect("a scriptaccounting.txt line before any section")
}

/// One number as the harness writes a state line (.NET's round-trip text).
fn acct_number<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> f32 {
    let text = words
        .next()
        .unwrap_or_else(|| panic!("a {what} line has no value"));
    text.parse()
        .unwrap_or_else(|_| panic!("a {what} value is not a number: {text}"))
}

fn acct_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn acct_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The scene state the sections replay ───────────────────────────────────

/// One stored part for the replay: a blank part carrying the oracle's key,
/// name, owner, scale and position, and the inventory rows the section's
/// prim holds in the order the oracle's rez leaves them.
fn acct_part(uuid: u128, name: &str, items: Vec<crate::objects::InventoryItem>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.name = name.to_owned();
    part.shape.scale = [1.0, 1.0, 1.0];
    part.group_position = ACCT_AT;
    part.owner_id = Uuid::from_u128(ACCT_OWNER);
    part.creator_id = ACCT_OWNER_TEXT.to_owned();
    part.last_owner_id = Uuid::from_u128(ACCT_OWNER);
    part.rezzer_id = Uuid::from_u128(ACCT_OWNER);
    part.items = items;
    part
}

/// One running LSL item row, the shape the oracle's rez leaves; `running`
/// false is the stopped section's held-not-running item.
fn acct_lsl_item(item: u128, running: bool) -> crate::objects::InventoryItem {
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = INV_TYPE_LSL;
    row.running = running;
    row
}

/// The notecard row: the pin's `AddNotecard` sets `InvType` from
/// `InventoryType.Notecard`, the value 7 the oracle's own fixtures carry
/// (`client_flags.rs`'s notecard entry), and the fixed item and asset ids
/// ScriptAccounting.cs pins so the run is reproducible.
fn acct_notecard_item() -> crate::objects::InventoryItem {
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(ACCT_NOTE_ITEM);
    row.asset_id = Uuid::from_u128(ACCT_NOTE_ASSET);
    row.inv_type = 7;
    row.name = "acct-note".to_owned();
    row
}

/// The stopped script's row: an LSL item whose Running flag is off, the
/// state the pin's `RezScript` flag overload leaves and the engine holds
/// without a `state_entry` (PhloxExecutionScheduler.cs 395-405). Ferroan's
/// region start refuses it (`StartRegionScript` will not start an item whose
/// flag is off), so no session is ever held for it — which is exactly the
/// held-not-running distinction the section records.
fn acct_stopped_item() -> crate::objects::InventoryItem {
    let mut row = acct_lsl_item(ACCT_STOPPED_ITEM, false);
    row.asset_id = Uuid::from_u128(ACCT_STOPPED_ASSET);
    row.name = "acct-stopped".to_owned();
    row
}

/// A frame holding the given groups. Every section but the noscript one is
/// one group; the noscript section's asker and its empty target are two
/// unlinked prims, so two.
fn acct_frame(groups: Vec<Vec<ObjectPart>>) -> TerrainFrame {
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(
            groups
                .into_iter()
                .map(|parts| ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts,
                })
                .collect::<Vec<_>>(),
        ),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap();
    frame
        .set_allow_god_functions(false)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
}

/// One region start of a stored item through the frame: the answer's says
/// and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command
/// with the part's owner as the scene context, and the scene calls answered
/// here, on the frame thread, in frame order (D39). The note rides only a
/// drive that said something (`hand_says` sends an empty says list as no
/// note), so the filler's start answers its outcome and no note.
fn start_acct_script(
    frame: &TerrainFrame,
    part: u128,
    item: u128,
    source: &str,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: Uuid::from_u128(part),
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
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    let notes = if says.is_empty() {
        Vec::new()
    } else {
        match rx.recv_timeout(ACCOUNTING_WAIT) {
            Ok(RegionNote::Says(says)) => says,
            Ok(other) => panic!("the sink got {other:?}"),
            Err(error) => panic!("no say note arrived: {error}"),
        }
    };
    (says, notes)
}

/// The section's filler: started first and run to a completed drive, which
/// is where its decaying execution time folds in (the thread's slice-end
/// write), and which says nothing — an empty `state_entry` hands over no
/// say note. The asker's start that follows reads this session's folded
/// figure in the group's code-12 sum.
fn start_acct_filler(frame: &TerrainFrame, part: u128, item: u128) {
    let (says, notes) = start_acct_script(frame, part, item, filler_script());
    assert!(
        says.is_empty(),
        "the filler script said {:?}, so the section is not the empty-start shape",
        String::from_utf8_lossy(
            &says
                .first()
                .map(|say| say.message.clone())
                .unwrap_or_default()
        )
    );
    assert!(
        notes.is_empty(),
        "the filler script's start handed over a note"
    );
}

/// Every said line against the recording, byte for byte, each one named by
/// its case: the answer, the channel and the order are all the pin's.
fn assert_says(what: &str, got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    assert_eq!(
        got.len(),
        ACCOUNTING_CASES.len(),
        "the {what} section's says do not line up with the case list"
    );
    for ((name, say), want) in ACCOUNTING_CASES.iter().zip(got).zip(recorded) {
        assert_eq!(say.channel, 0, "the case {name} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "case {name}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// Seat a standing presence with no attachments, the avatar section's.
fn seat_acct(frame: &TerrainFrame, agent: Uuid) {
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: "testfirstname".to_owned(),
            last_name: "testlastname".to_owned(),
            title: String::new(),
            visual_params: vec![0; 40],
            texture: Vec::new(),
            height: 1.8,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at(ACCT_AT));
}

// ── The sections ──────────────────────────────────────────────────────────

/// The solo section: the asker reads its own prim's five codes. The
/// notecard is the filter case — a handler counting every inventory item
/// answers 3 and 393216 where the recording holds 2 and 262144 — and the
/// filler's completed drive carries the positive code-12 verdict, the
/// asker's own figure still zero mid its first drive.
#[test]
fn the_solo_section_matches_the_phlox_recording() {
    let recording = accounting_recording();
    let section = recording
        .iter()
        .find(|section| section.name == "solo")
        .expect("the solo section");
    let frame = acct_frame(vec![vec![acct_part(
        ACCT_SOURCE,
        "AcctSolo",
        vec![
            acct_notecard_item(),
            acct_lsl_item(ACCT_ITEM_SOLO_FILLER, true),
            acct_lsl_item(ACCT_ITEM_SOLO_ASKER, true),
        ],
    )]]);
    start_acct_filler(&frame, ACCT_SOURCE, ACCT_ITEM_SOLO_FILLER);
    let (says, notes) = start_acct_script(
        &frame,
        ACCT_SOURCE,
        ACCT_ITEM_SOLO_ASKER,
        section_script("solo"),
    );
    assert_says("solo", &says, &section.says);
    assert_says("solo sink", &notes, &section.says);
}

/// The linkset section: the asker in the root reads the group's sums, so 9
/// and 10 are 2 and code 11 is 262144 — a handler reading the addressed
/// part alone answers 1 and 131072. The filler sits in the child and is
/// started first, its completed drive feeding the group's code-12 sum.
#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let recording = accounting_recording();
    let section = recording
        .iter()
        .find(|section| section.name == "linkset")
        .expect("the linkset section");
    let mut root = acct_part(
        ACCT_SOURCE,
        "AcctRoot",
        vec![acct_lsl_item(ACCT_ITEM_LINK_ASKER, true)],
    );
    root.link_num = 1;
    let mut child = acct_part(
        ACCT_CHILD,
        "AcctChild",
        vec![acct_lsl_item(ACCT_ITEM_LINK_FILLER, true)],
    );
    child.link_num = 2;
    child.offset = [1.5, -0.75, 0.25];
    let frame = acct_frame(vec![vec![root, child]]);
    start_acct_filler(&frame, ACCT_CHILD, ACCT_ITEM_LINK_FILLER);
    let (says, notes) = start_acct_script(
        &frame,
        ACCT_SOURCE,
        ACCT_ITEM_LINK_ASKER,
        section_script("linkset"),
    );
    assert_says("linkset", &says, &section.says);
    assert_says("linkset sink", &notes, &section.says);
}

/// The stopped section: the asker reads a prim holding three scripts while
/// two run. The stopped item's Running flag is off, no session is held for
/// it and the engine never starts it, so 9 is 2, 10 is 3 and code 11 is
/// 393216 — the held-not-running distinction, which no all-running fixture
/// can show, and the case that tells code 11's inventory reading apart from
/// a held-session count (which would answer 262144 here).
#[test]
fn the_stopped_section_matches_the_phlox_recording() {
    let recording = accounting_recording();
    let section = recording
        .iter()
        .find(|section| section.name == "stopped")
        .expect("the stopped section");
    let frame = acct_frame(vec![vec![acct_part(
        ACCT_SOURCE,
        "AcctStopped",
        vec![
            acct_lsl_item(ACCT_ITEM_STOPPED_FILLER, true),
            acct_stopped_item(),
            acct_lsl_item(ACCT_ITEM_STOPPED_ASKER, true),
        ],
    )]]);
    start_acct_filler(&frame, ACCT_SOURCE, ACCT_ITEM_STOPPED_FILLER);
    let (says, notes) = start_acct_script(
        &frame,
        ACCT_SOURCE,
        ACCT_ITEM_STOPPED_ASKER,
        section_script("stopped"),
    );
    assert_says("stopped", &says, &section.says);
    assert_says("stopped sink", &notes, &section.says);
}

/// The noscript section: the asker sits on one prim and asks about a second
/// that carries no items at all. Every code answers its zero — the zeros
/// kill a handler that answers a constant, and the empty target's group has
/// no held session for the engine-side figures to sum.
#[test]
fn the_noscript_section_matches_the_phlox_recording() {
    let recording = accounting_recording();
    let section = recording
        .iter()
        .find(|section| section.name == "noscript")
        .expect("the noscript section");
    let frame = acct_frame(vec![
        vec![acct_part(
            ACCT_SOURCE,
            "AcctAsker",
            vec![acct_lsl_item(ACCT_ITEM_NOSCRIPT_ASKER, true)],
        )],
        vec![acct_part(ACCT_EMPTY, "AcctEmpty", Vec::new())],
    ]);
    let (says, notes) = start_acct_script(
        &frame,
        ACCT_SOURCE,
        ACCT_ITEM_NOSCRIPT_ASKER,
        section_script("noscript"),
    );
    assert_says("noscript", &says, &section.says);
    assert_says("noscript sink", &notes, &section.says);
}

/// The avatar section: a standing presence with no attachments, asked by a
/// script on a host prim. The avatar path's five codes all answer zero
/// through the empty attachment list — the path answers the codes at all,
/// instead of falling to its default arm's OBJECT_UNKNOWN_DETAIL (-1) the
/// way Ferroan answered them until Q772.
#[test]
fn the_avatar_section_matches_the_phlox_recording() {
    let recording = accounting_recording();
    let section = recording
        .iter()
        .find(|section| section.name == "avatar")
        .expect("the avatar section");
    let agent = Uuid::from_u128(ACCT_AVATAR);
    let frame = acct_frame(vec![vec![acct_part(
        ACCT_SOURCE,
        "AcctAvatarHost",
        vec![acct_lsl_item(ACCT_ITEM_AVATAR_ASKER, true)],
    )]]);
    seat_acct(&frame, agent);
    let (says, notes) = start_acct_script(
        &frame,
        ACCT_SOURCE,
        ACCT_ITEM_AVATAR_ASKER,
        section_script("avatar"),
    );
    assert_says("avatar", &says, &section.says);
    assert_says("avatar sink", &notes, &section.says);
}
