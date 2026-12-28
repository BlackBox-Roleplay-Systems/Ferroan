// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q537's notecard recording against the pin: `fixtures/script-oracle/make-notecard.txt`,
//! written by `tools/script-oracle` from a real Phlox engine on the Tranquillity
//! pin, replayed here on the Ferroan frame through the region-start path — the
//! entry the production region start runs and the entry the bridge's part owner
//! serves (D39: the frame owns the scene state, and the script thread blocks for
//! the answer while this frame thread answers its own request loop).
//!
//! The recording holds ten sections. `default` is the shipped stance, no
//! `[OSSL]` key at all, on which the gate's own maximum is `VeryLow`
//! (`OsslGate.cs` 91-108, the default at 96) and the call's `OsslCheck(TlHigh, "osMakeNotecard")`
//! (`LSLSystemAPI.cs` 12215) is refused and the script stops. `string`, `list`
//! and `mixed` raise the maximum to `High` and drive the row's three text
//! cases — "a string and a list" — plus the parity list, whose elements spell
//! the way the pin's `GetLSLStringItem` spells them (`LSLList.cs` 437-464).
//! `name-used` makes three calls on one name: the prim keeps the first and the
//! next two take `"made 1"` and `"made 2"`
//! (`SceneObjectPartInventory.cs` 1011-1024). `allow-true` and `allow-false`
//! read the per-function `Allow_` line both ways. `shipped-line` carries the
//! shipped estate-form line, which the harness's random prim owner and the
//! scene's random estate owner (`SceneHelpers.cs` 157-158) answer with the
//! bare refusal (`OsslGate.cs` 241) — Ferroan's `NoWorld` gate (D229) refuses
//! the same. `switch-off` is the master switch off. `cut` drives the
//! over-length body as one source literal: 21,846 three-byte characters,
//! 65,539 bytes of body against the 65,536-byte budget the pin's `osUTF8`
//! cuts at (`OSSL_Api.cs` 2276) — a literal and not a built string because
//! Ferroan's engine charges live bytes against its 131,072 limit and a built
//! string past the budget peaks past it; `docs/found/Q537.md` records the
//! split the pin's own two engines make.
//!
//! # What the replay compares
//!
//! Every refused section: the stop's text against the recording's
//! `terminated=` field, the kill shout's bytes, and that the run left no
//! notecard and no asset job (`OsMakeNotecardTests.cs` asserts the empty
//! inventory on every refused stance). Every allowed section: the run's says,
//! then the inventory the run left, read back the way the pin's own test reads
//! it — the item's name, description, type, inventory type and the five
//! permission masks against the recorded figures, the owner/creator/parent/
//! creation-date relations the pin's assertions establish recomputed here, the
//! item ids distinct and non-zero, and each item's asset against the job the
//! frame queued for it: the type, the requested name, the description, the
//! owner as its creator, and the **whole Linden document's length and SHA-256**
//! — the row's "the notecard text read back" (`OsMakeNotecardTests.cs`
//! `Text`). The digests are the pin's bytes, not Ferroan's rule applied to
//! itself: a body a newline off, a list joined without newlines, a float
//! spelled in Rust's shortest form, a tuple without its spaces, or a cut one
//! character off all read as different digests.
//!
//! Two rules the recording cannot carry are recorded as findings, not
//! compared here: the pin's `AddInventoryItem` triggers
//! `TriggerScriptChangedEvent(Changed.INVENTORY)` (`SceneObjectPartInventory.cs`
//! 1101-1104) and Ferroan delivers no changed event yet, so the recording's
//! scripts carry no `changed` handler — a handler would be silent on one side
//! and run on the other the day the event lands — and the pin's store runs
//! before the item add while Ferroan queues the job first and writes the item
//! either way, the two orders `docs/found/Q537.md` records.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const MAKE_NOTECARD_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and its last note.
const MAKE_NOTECARD_WAIT: Duration = Duration::from_secs(60);

/// The part and the item the replay drives, on this row's own id block. The
/// oracle rezzes with the item id its own harness draws, which the recording
/// does not carry; the part's UUID is what the region start's owner resolves
/// to.
const MAKE_NOTECARD_PART: u128 = 0x5370_0001;
const MAKE_NOTECARD_ITEM: u128 = 0x5370_0011;

/// The asset keys the oracle rezzed each section with (MakeNotecard.cs
/// `MakeNotecardAsset`, one key per section and not one per set: the loader's
/// bytecode cache is a file keyed on the asset id, so a section that rezzed on
/// an earlier section's key would start the earlier section's compiled script
/// and never see its own source). All ten sections record theirs on an
/// `asset` line and the replay drives the recorded key, so a stop's shout
/// compares as bytes and not as a shape.
const MAKE_NOTECARD_ASSET_PREFIX: &str = "00000000-0000-0000-0000-00000537";

/// The region ini the sections run on. `MAKE_NOTECARD_SHIPPED_INI` carries no
/// `[OSSL]` key, which is the shipped stance: the gate's own maximum.
const MAKE_NOTECARD_SHIPPED_INI: &str = "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
const MAKE_NOTECARD_HIGH_INI: &str =
    "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = High\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
const MAKE_NOTECARD_ALLOW_TRUE_INI: &str = "[Startup]\nphysics = Jolt\n[OSSL]\n\
     OSFunctionThreatLevel = VeryLow\nAllow_osMakeNotecard = true\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
const MAKE_NOTECARD_ALLOW_FALSE_INI: &str = "[Startup]\nphysics = Jolt\n[OSSL]\n\
     OSFunctionThreatLevel = VeryLow\nAllow_osMakeNotecard = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
const MAKE_NOTECARD_SHIPPED_LINE_INI: &str = "[Startup]\nphysics = Jolt\n[OSSL]\n\
     Allow_osMakeNotecard = ESTATE_MANAGER,ESTATE_OWNER\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
const MAKE_NOTECARD_SWITCH_OFF_INI: &str =
    "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = High\nAllowOSFunctions = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The gate's four refusals, the pin's own text: the threat level's (with the
/// reason's two spaces after "denied"), the per-function line's, the
/// estate-form line's bare one, and the master switch's — the upstream
/// "funtions" typo and all (`OsslGate.cs` 115-119, 211, 213, 241).
const MAKE_NOTECARD_THREAT_REFUSAL: &str = "OSSL Permission Error: osMakeNotecard \
     permission denied.  Allowed threat level is VeryLow but function threat level is High";
const MAKE_NOTECARD_DISABLED_REFUSAL: &str =
    "OSSL Permission Error: osMakeNotecard disabled in region configuration";
const MAKE_NOTECARD_ROLE_REFUSAL: &str = "OSSL Permission Error: osMakeNotecard permission denied";
const MAKE_NOTECARD_SWITCH_REFUSAL: &str =
    "OSSL Permission Error: All unsafe OSSL funtions disabled";

/// The Linden document's header, the pin's own text
/// (`OsMakeNotecardTests.cs` `Expected`, `OSSL_Api.cs` 2278-2283): written out
/// here and not read from `crate::notecard::HEADER`, so the replay compares
/// the pin's bytes and not Ferroan's copy of them.
const MAKE_NOTECARD_HEADER: &[u8] =
    b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length ";

/// One recorded `card` line's fields, in the order the oracle writes them: the
/// index, the name and description as bytes, the type and inventory type, the
/// five permission masks and the flags, the nine verdicts the pin's assertions
/// establish, and the asset data's length and SHA-256.
struct MakeNotecardCard {
    index: usize,
    name: Vec<u8>,
    description: Vec<u8>,
    kind: i64,
    inv_type: i64,
    base: u32,
    current: u32,
    next: u32,
    everyone: u32,
    group: u32,
    flags: u32,
    verdicts: Vec<String>,
    data_len: usize,
    data_sha: String,
}

/// One recorded section. Every field is `Option` because the refused sections
/// carry no `notecard-name`, `item-ids-ok` or `card` lines, and
/// `the_make_notecard_recording_is_what_the_row_names` asserts which ones each
/// must hold.
struct MakeNotecardSection {
    name: String,
    engine: Option<String>,
    ossl: Vec<String>,
    script: Option<String>,
    asset: Option<String>,
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    status: Option<String>,
    on_run_queue: Option<String>,
    queue: Option<usize>,
    notecards: Option<usize>,
    notecard_name: Option<Vec<u8>>,
    item_ids_ok: Option<String>,
    cards: Vec<MakeNotecardCard>,
}

impl MakeNotecardSection {
    /// The recorded `terminated=` text of a stop, as the pin's status record
    /// carries it (`SchedulerHarness.StatusOf`).
    fn terminated(&self) -> Option<&str> {
        self.status
            .as_deref()?
            .split_once(" terminated=")
            .map(|(_, text)| text)
    }

    /// The asset key the oracle rezzed this section with, which the replay's
    /// own item carries so the two runs' stops name the same key.
    fn asset_key(&self) -> &str {
        self.asset
            .as_deref()
            .unwrap_or_else(|| panic!("the {} section records no asset key", self.name))
    }
}

/// The recording, its digest and the ties between them.
struct MakeNotecardRecording {
    sections: Vec<MakeNotecardSection>,
}

impl MakeNotecardRecording {
    fn section(&self, name: &str) -> &MakeNotecardSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// One section's drive: the frame's answer, the notes the sink carried, the
/// asset jobs the frame queued, and the clock window the item creation dates
/// must fall inside.
struct MakeNotecardRun {
    outcome: RegionScriptOutcome,
    notes: Vec<RegionNote>,
    jobs: Vec<crate::notecard::NotecardAsset>,
    before: u32,
    after: u32,
}

fn new_section() -> MakeNotecardSection {
    MakeNotecardSection {
        name: String::new(),
        engine: None,
        ossl: Vec::new(),
        script: None,
        asset: None,
        says: Vec::new(),
        state: None,
        status: None,
        on_run_queue: None,
        queue: None,
        notecards: None,
        notecard_name: None,
        item_ids_ok: None,
        cards: Vec::new(),
    }
}

fn make_notecard_recording() -> MakeNotecardRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/make-notecard.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/make-notecard.sha256");
    assert_eq!(
        make_notecard_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<MakeNotecardSection> = Vec::new();
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a make-notecard.txt line has no key: {line}"));
        match key {
            "pin" => assert_eq!(
                rest, MAKE_NOTECARD_PIN,
                "make-notecard.txt is not at the pin"
            ),
            "section" => {
                sections.push(new_section());
                sections.last_mut().expect("a section was just pushed").name = rest.to_owned();
            }
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "make-notecard.txt was not recorded on the pinned Phlox engine"
                );
                current(&mut sections).engine = Some(rest.to_owned());
            }
            "ossl" => current(&mut sections).ossl.push(rest.to_owned()),
            "script" => current(&mut sections).script = Some(rest.to_owned()),
            "asset" => current(&mut sections).asset = Some(rest.to_owned()),
            "said" => {
                let (channel, hex) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a said line has no hex: {line}"));
                let channel: i32 = channel
                    .parse()
                    .unwrap_or_else(|error| panic!("the said channel is not a number: {error}"));
                current(&mut sections).says.push((channel, hex_decode(hex)));
            }
            "state" => current(&mut sections).state = Some(rest.to_owned()),
            "status" => current(&mut sections).status = Some(rest.to_owned()),
            "on-run-queue" => current(&mut sections).on_run_queue = Some(rest.to_owned()),
            "queue" => {
                let count: usize = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("the queue count is not a number: {error}"));
                current(&mut sections).queue = Some(count);
            }
            "notecards" => {
                let count: usize = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("the notecard count is not a number: {error}"));
                current(&mut sections).notecards = Some(count);
            }
            "notecard-name" => current(&mut sections).notecard_name = Some(hex_decode(rest)),
            "item-ids-ok" => current(&mut sections).item_ids_ok = Some(rest.to_owned()),
            "card" => current(&mut sections).cards.push(parse_card(line, rest)),
            other => panic!("make-notecard.txt holds an unrecognised {other} line: {line}"),
        }
    }
    MakeNotecardRecording { sections }
}

/// One `card` line's twenty-two words, each in the shape the oracle writes it
/// in: the index, the name and description hex, the two type words, the five
/// masks and the flags, the nine verdicts — all of them the pin's `true`, a
/// verdict the replay recomputes rather than reads — and the data's length and
/// digest.
fn parse_card(line: &str, rest: &str) -> MakeNotecardCard {
    let words: Vec<&str> = rest.split(' ').collect();
    assert_eq!(
        words.len(),
        22,
        "a card line carries {} words, not twenty-two: {line}",
        words.len()
    );
    let number = |word: &str, what: &str| -> u32 {
        word.parse()
            .unwrap_or_else(|error| panic!("the card's {what} [{word}] is not a number: {error}"))
    };
    MakeNotecardCard {
        index: words[0]
            .parse()
            .unwrap_or_else(|error| panic!("the card index is not a number: {error}")),
        name: hex_decode(words[1]),
        description: hex_decode(words[2]),
        kind: words[3]
            .parse()
            .unwrap_or_else(|error| panic!("the card type is not a number: {error}")),
        inv_type: words[4]
            .parse()
            .unwrap_or_else(|error| panic!("the card's inventory type is not a number: {error}")),
        base: number(words[5], "base mask"),
        current: number(words[6], "current mask"),
        next: number(words[7], "next mask"),
        everyone: number(words[8], "everyone mask"),
        group: number(words[9], "group mask"),
        flags: number(words[10], "flags"),
        verdicts: words[11..20]
            .iter()
            .map(|word| (*word).to_owned())
            .collect(),
        data_len: words[20]
            .parse()
            .unwrap_or_else(|error| panic!("the card's data length is not a number: {error}")),
        data_sha: words[21].to_owned(),
    }
}

/// The section the lines after a `section` line belong to.
fn current(sections: &mut [MakeNotecardSection]) -> &mut MakeNotecardSection {
    sections
        .last_mut()
        .expect("a make-notecard.txt line before any section")
}

// ── The frame the replay drives ──────────────────────────────────────────────

/// The replay's one part, holding one stored running LSL item.
fn make_notecard_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(MAKE_NOTECARD_PART);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(MAKE_NOTECARD_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding that part, opened on the region ini the section's gate
/// reads. `open_scene` builds the gate from this same config
/// (`PhloxEngine.Initialise`, `PhloxEngine.cs` 248-251), so the ini is the
/// section's `[OSSL]` keys and nothing else.
fn make_notecard_frame(ini: &str) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![make_notecard_part()],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(ini).expect("the region ini parses"),
    )
    .expect("the frame opens")
}

/// The region start of the replay's item through the frame, as the production
/// region start runs it, with the notes the sink carried until it went quiet
/// and the asset jobs the frame queued onto the region's notecard channel —
/// taken before the run, the way the region's own worker takes it, so a job
/// the handler queued during the run is the replay's to read. `asset` is the
/// key the section the caller replays recorded, so a stop's shout names the
/// key the pin's run named.
fn start_make_notecard(frame: &TerrainFrame, asset: &str, source: &str) -> MakeNotecardRun {
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let before = unix_secs();
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(MAKE_NOTECARD_ITEM),
        part_id: Uuid::from_u128(MAKE_NOTECARD_PART),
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
    let mut wait = MAKE_NOTECARD_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = Duration::from_millis(250);
    }
    let after = unix_secs();
    // The scene calls the script made were answered while it ran — the drain
    // waited out the last of them — so every job the calls queued is here.
    let mut jobs = Vec::new();
    while let Ok(job) = inbox.try_recv() {
        jobs.push(job);
    }
    MakeNotecardRun {
        outcome,
        notes,
        jobs,
        before,
        after,
    }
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
fn assert_says(what: &str, got: &[HostSay], recorded: &MakeNotecardSection) {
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
/// recorded is the gate's — a named function refused for a named reason —
/// with the script killed and off the run queue.
fn assert_stop(section: &MakeNotecardSection, source: &str, refusal: &str) -> String {
    assert_eq!(
        section.script.as_deref(),
        Some(make_notecard_sha256(source.as_bytes()).as_str()),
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
    terminated
}

/// One allowed section's full compare: the drive, the says, then the inventory
/// the run left against the recording's cards and the jobs the frame queued.
fn assert_section(
    section: &MakeNotecardSection,
    ini: &str,
    source: &str,
    wants: usize,
) -> MakeNotecardRun {
    assert_eq!(
        section.script.as_deref(),
        Some(make_notecard_sha256(source.as_bytes()).as_str()),
        "the {} section is not the recording of this source",
        section.name
    );
    let frame = make_notecard_frame(ini);
    let run = start_make_notecard(&frame, section.asset_key(), source);
    assert!(
        matches!(run.outcome, RegionScriptOutcome::Started { .. }),
        "the {} section did not start: {:?}",
        section.name,
        run.outcome
    );
    assert_says(&section.name, &sink_says(&run.notes), section);
    assert_eq!(
        section.state.as_deref(),
        Some("Waiting"),
        "the {} section's state is not the pin's",
        section.name
    );
    assert_eq!(
        section.queue,
        Some(0),
        "the {} section left events queued",
        section.name
    );

    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(MAKE_NOTECARD_PART))
        .unwrap_or_else(|| panic!("no live part carries the replay's part"));
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    let mut items: Vec<&crate::objects::InventoryItem> = part
        .items
        .iter()
        .filter(|item| item.inv_type == crate::notecard::INV_TYPE_NOTECARD)
        .collect();
    // The pin's own read: filtered by the notecard type and sorted by name
    // ordinal (`OsMakeNotecardTests.cs` `Notecards`).
    items.sort_by(|left, right| left.name.cmp(&right.name));
    assert_eq!(
        items.len(),
        section
            .notecards
            .expect("the section records no notecard count"),
        "the {} section left {} notecards in the prim, the pin recorded {}",
        section.name,
        items.len(),
        section
            .notecards
            .expect("the section records no notecard count")
    );
    assert_eq!(wants, items.len(), "the section's own expectation is off");
    // The script's own LSL item is still the prim's.
    assert_eq!(
        part.items
            .iter()
            .filter(|item| item.inv_type == INV_TYPE_LSL)
            .count(),
        1,
        "the {} section's run took the script's own item",
        section.name
    );
    // The item ids distinct and non-zero, the verdict the recording carries.
    assert_eq!(
        section.item_ids_ok.as_deref(),
        Some("true"),
        "the {} section does not record the item-ids verdict",
        section.name
    );
    let mut ids = HashSet::new();
    for item in &items {
        assert!(!item.item_id.is_nil(), "a card carries the nil item id");
        assert!(
            ids.insert(item.item_id),
            "two cards carry one item id in the {} section",
            section.name
        );
    }
    assert_eq!(section.cards.len(), items.len(), "the card lines are short");

    let requested = section
        .notecard_name
        .as_deref()
        .unwrap_or_else(|| panic!("the {} section records no requested name", section.name));
    for (index, (card, item)) in section.cards.iter().zip(items.iter()).enumerate() {
        let what = format!("{} card {index}", section.name);
        assert_eq!(card.index, index, "{what} is out of order");
        assert_eq!(
            item.name.as_bytes(),
            card.name.as_slice(),
            "{what}'s item name is not the pin's"
        );
        assert_eq!(
            item.description.as_bytes(),
            card.description.as_slice(),
            "{what}'s description is not the pin's"
        );
        assert_eq!(
            card.kind,
            i64::from(crate::notecard::ASSET_TYPE_NOTECARD),
            "{what}'s type is not the notecard's"
        );
        assert_eq!(
            card.inv_type,
            i64::from(crate::notecard::INV_TYPE_NOTECARD),
            "{what}'s inventory type is not the notecard's"
        );
        // The pin's own mask assertions (`OsMakeNotecardTests.cs`), as the
        // figures the recording carries: base and current All|Export, next All,
        // everyone, group and flags zero — and Ferroan's item carries the same
        // figures, not merely the same verdicts.
        assert_eq!(
            card.base,
            ferroan_types::PERM_ALL_AND_EXPORT,
            "{what}'s recorded base mask is not All|Export"
        );
        assert_eq!(
            card.current,
            ferroan_types::PERM_ALL_AND_EXPORT,
            "{what}'s recorded current mask is not All|Export"
        );
        assert_eq!(
            card.next,
            ferroan_types::PERM_ALL,
            "{what}'s next mask is not All"
        );
        assert_eq!(card.everyone, 0, "{what} carries a non-zero everyone mask");
        assert_eq!(card.group, 0, "{what} carries a non-zero group mask");
        assert_eq!(card.flags, 0, "{what} carries non-zero flags");
        assert_eq!(item.base_permissions, card.base, "{what}'s base mask moved");
        assert_eq!(
            item.current_permissions, card.current,
            "{what}'s current mask moved"
        );
        assert_eq!(item.next_permissions, card.next, "{what}'s next mask moved");
        assert_eq!(item.everyone_permissions, 0, "{what}'s everyone mask moved");
        assert_eq!(item.group_permissions, 0, "{what}'s group mask moved");
        assert_eq!(item.flags, 0, "{what}'s flags moved");
        // The relations the pin's assertions establish, recomputed here: the
        // owner is the prim's, the creator the owner, the parent part the prim,
        // the creation date inside the run, the asset id non-zero.
        assert_eq!(
            item.owner_id, part.owner_id,
            "{what}'s owner is not the prim's"
        );
        assert_eq!(
            item.creator_id,
            part.owner_id.to_string(),
            "{what}'s creator is not the owner"
        );
        assert_eq!(
            item.parent_part_id, part.uuid,
            "{what}'s parent part is not the prim"
        );
        assert_eq!(item.parent_id, part.uuid, "{what}'s parent is not the prim");
        assert!(
            item.creation_date >= run.before && item.creation_date <= run.after,
            "{} was created at {}, outside the run's {}..{}",
            what,
            item.creation_date,
            run.before,
            run.after
        );
        assert!(!item.asset_id.is_nil(), "{what} carries no asset id");
        // The asset the frame queued for this item: the job's id is the item's,
        // and the job carries the pin's asset facts and the whole document's
        // digest — the text read back.
        let job = run
            .jobs
            .iter()
            .find(|job| job.id == item.asset_id)
            .unwrap_or_else(|| panic!("{what}: no queued asset carries the item's id"));
        assert_eq!(
            job.type_code,
            crate::notecard::ASSET_TYPE_NOTECARD as i8,
            "{what}'s asset is not of the notecard type"
        );
        assert_eq!(
            job.name.as_bytes(),
            requested,
            "{what}'s asset is not named as the call asked"
        );
        assert_eq!(
            job.description.as_bytes(),
            card.description.as_slice(),
            "{what}'s asset description is not the pin's"
        );
        assert_eq!(
            job.creator_id,
            part.owner_id.to_string(),
            "{what}'s asset creator is not the prim owner"
        );
        assert_eq!(
            job.data.len(),
            card.data_len,
            "{what}'s asset data is {} bytes, the pin stored {}",
            job.data.len(),
            card.data_len
        );
        assert_eq!(
            make_notecard_sha256(&job.data),
            card.data_sha,
            "{what}'s asset data is not the pin's bytes"
        );
    }
    assert_eq!(
        run.jobs.len(),
        items.len(),
        "the {} section queued {} asset jobs for {} cards",
        section.name,
        run.jobs.len(),
        items.len()
    );
    run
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

fn make_notecard_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Unix seconds, the unit the pin's `TaskInventoryItem.CreationDate`
/// initializer stamps (`(uint)Util.UnixTimeSinceEpoch()`,
/// `TaskInventoryItem.cs` 175) and Ferroan's handler stamps the same way.
fn unix_secs() -> u32 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|error| panic!("the host clock is before the epoch: {error}"));
    u32::try_from(since.as_secs())
        .unwrap_or_else(|error| panic!("the host clock's seconds do not fit a u32: {error}"))
}

/// The `[OSSL]` section's keys of one region ini, in order, each as
/// `name = value` — the same reading `OsslGate::new` makes, written out so the
/// recording's `ossl` lines and the Rust config can be compared. An ini with no
/// `[OSSL]` section is the shipped stance, which is what the oracle records as
/// `(shipped)` and not as an empty list.
fn ossl_keys(ini: &str) -> Vec<String> {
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

/// The Linden document's parts: the header's decimal length and the body
/// between it and the closing brace (`OSSL_Api.cs` 2278-2284, the shape
/// `OsMakeNotecardTests.cs` `Expected` writes). The header's own number is
/// asserted to count the body's bytes, so a document whose length line and
/// body disagree fails here before any spelling compare.
fn document_parts(data: &[u8]) -> (usize, &[u8]) {
    assert!(
        data.starts_with(MAKE_NOTECARD_HEADER),
        "the document has no Linden header"
    );
    let rest = &data[MAKE_NOTECARD_HEADER.len()..];
    let newline = rest
        .iter()
        .position(|byte| *byte == b'\n')
        .expect("the document has no length line");
    let len: usize = std::str::from_utf8(&rest[..newline])
        .expect("the length is text")
        .parse()
        .expect("the length is a number");
    assert_eq!(
        rest[rest.len() - 1],
        b'}',
        "the document has no closing brace"
    );
    let body = &rest[newline + 1..rest.len() - 1];
    assert_eq!(
        len,
        body.len(),
        "the header counts {len} bytes, the body carries {}",
        body.len()
    );
    (len, body)
}

/// One `status` record's fields, in the order the pin writes them
/// (`SchedulerHarness.StatusOf`): `Found`, `RunState`, `Enabled`,
/// `GeneralEnable`, `LocalDisable`, `queued` and `terminated`. The terminated
/// text carries spaces of its own, so it is split off before the rest is split
/// on the space between fields.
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

// ── The recording's own shape ────────────────────────────────────────────────

/// What the row names, on the recording's side: the ten sections in the
/// oracle's order, the asset key and the engine every section carries, the
/// source each section's script hash ties it to, the `[OSSL]` lines each ran
/// under against the ini the replay opens, and the inventory count each left —
/// zero on every refused stance, the row's cases on the allowed ones.
#[test]
fn the_make_notecard_recording_is_what_the_row_names() {
    let recording = make_notecard_recording();
    let names: Vec<&str> = recording
        .sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "default",
            "string",
            "list",
            "mixed",
            "name-used",
            "allow-true",
            "allow-false",
            "shipped-line",
            "switch-off",
            "cut",
        ],
        "the recording's sections are not the row's ten"
    );

    // One asset key per section, in the oracle's order and all distinct, each
    // tied to the source the section ran.
    let gated = include_str!("../../../../../fixtures/script-oracle/make-notecard-gated.lsl");
    let text = include_str!("../../../../../fixtures/script-oracle/make-notecard-string.lsl");
    let list = include_str!("../../../../../fixtures/script-oracle/make-notecard-list.lsl");
    let mixed = include_str!("../../../../../fixtures/script-oracle/make-notecard-mixed.lsl");
    let used = include_str!("../../../../../fixtures/script-oracle/make-notecard-name.lsl");
    let cut = include_str!("../../../../../fixtures/script-oracle/make-notecard-cut.lsl");
    let sources: [(&str, &str, &[u8]); 10] = [
        ("default", "gated", gated.as_bytes()),
        ("string", "string", text.as_bytes()),
        ("list", "list", list.as_bytes()),
        ("mixed", "mixed", mixed.as_bytes()),
        ("name-used", "name", used.as_bytes()),
        ("allow-true", "string", text.as_bytes()),
        ("allow-false", "gated", gated.as_bytes()),
        ("shipped-line", "gated", gated.as_bytes()),
        ("switch-off", "gated", gated.as_bytes()),
        ("cut", "cut", cut.as_bytes()),
    ];
    let mut assets = Vec::new();
    for (index, (name, script, source)) in sources.iter().enumerate() {
        let section = recording.section(name);
        let want = format!("{MAKE_NOTECARD_ASSET_PREFIX}{:04}", index + 1);
        assert_eq!(
            section.asset.as_deref(),
            Some(want.as_str()),
            "the {name} section's asset is not the key the oracle gives section {}",
            index + 1
        );
        assets.push(section.asset_key().to_owned());
        assert_eq!(
            section.engine.as_deref(),
            Some("InWorldz.Phlox"),
            "the {name} section was not recorded on Phlox"
        );
        assert_eq!(
            section.script.as_deref(),
            Some(make_notecard_sha256(source).as_str()),
            "the {name} section is not the recording of make-notecard-{script}.lsl"
        );
    }
    for (index, asset) in assets.iter().enumerate() {
        for other in &assets[index + 1..] {
            assert_ne!(
                asset, other,
                "two sections carry one asset key, so the oracle's bytecode cache would run one section's script under the other"
            );
        }
    }

    // The `[OSSL]` keys each section ran under, against the region ini the
    // replay opens for it, and the inventory each left.
    for (name, ini, cards, requested) in [
        ("default", MAKE_NOTECARD_SHIPPED_INI, 0usize, None),
        ("string", MAKE_NOTECARD_HIGH_INI, 1, Some("made")),
        ("list", MAKE_NOTECARD_HIGH_INI, 1, Some("made")),
        ("mixed", MAKE_NOTECARD_HIGH_INI, 1, Some("mixed")),
        ("name-used", MAKE_NOTECARD_HIGH_INI, 3, Some("made")),
        ("allow-true", MAKE_NOTECARD_ALLOW_TRUE_INI, 1, Some("made")),
        ("allow-false", MAKE_NOTECARD_ALLOW_FALSE_INI, 0, None),
        ("shipped-line", MAKE_NOTECARD_SHIPPED_LINE_INI, 0, None),
        ("switch-off", MAKE_NOTECARD_SWITCH_OFF_INI, 0, None),
        ("cut", MAKE_NOTECARD_HIGH_INI, 1, Some("made")),
    ] {
        let section = recording.section(name);
        let recorded: Vec<&str> = section.ossl.iter().map(String::as_str).collect();
        assert_eq!(
            recorded,
            ossl_keys(ini),
            "the {name} section's recorded [OSSL] lines are not the keys the replay's ini sets"
        );
        assert_eq!(
            section.notecards,
            Some(cards),
            "the {name} section left {} notecards, the row's case leaves {cards}",
            section.notecards.unwrap_or(usize::MAX)
        );
        if cards == 0 {
            assert!(
                section.notecard_name.is_none()
                    && section.item_ids_ok.is_none()
                    && section.cards.is_empty(),
                "the refused {name} section carries an allowed section's inventory lines"
            );
            assert_eq!(
                section.state.as_deref(),
                Some("Killed"),
                "the refused {name} section's script is not the pin's"
            );
        } else {
            assert_eq!(
                section.state.as_deref(),
                Some("Waiting"),
                "the {name} section's state is not the pin's"
            );
            assert_eq!(
                section.notecard_name.as_deref(),
                requested.map(|name| name.as_bytes()),
                "the {name} section's requested name is not the row's"
            );
            assert_eq!(
                section.item_ids_ok.as_deref(),
                Some("true"),
                "the {name} section does not carry the item-ids verdict"
            );
            assert_eq!(
                section.cards.len(),
                cards,
                "the {name} section holds {} card lines for {cards} cards",
                section.cards.len()
            );
            for card in &section.cards {
                for verdict in &card.verdicts {
                    assert_eq!(
                        verdict, "true",
                        "the {} section's card {} carries a false verdict: {verdict}",
                        name, card.index
                    );
                }
            }
        }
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

    // The name-used section's three cards are the pin's own three names, in
    // the order the pin's test sorts them.
    let used = recording.section("name-used");
    let card_names: Vec<Vec<u8>> = used.cards.iter().map(|card| card.name.clone()).collect();
    assert_eq!(
        card_names,
        [b"made".to_vec(), b"made 1".to_vec(), b"made 2".to_vec(),],
        "the name-used section's cards are not the pin's three names"
    );
}

/// The whole run record of all ten sections: every field of the `status` line
/// and the `state`, `on-run-queue` and `queue` lines beside it. `assert_stop`
/// reads two of the status record's seven fields, so a figure the C# side
/// recorded and Ferroan never answered to would pass — the review rule's
/// "keep every return value the C# side records".
#[test]
fn every_recorded_run_figure_is_compared() {
    let recording = make_notecard_recording();

    let running: Vec<(&str, &str)> = vec![
        ("Found", "True"),
        ("RunState", "Waiting"),
        ("Enabled", "True"),
        ("GeneralEnable", "True"),
        ("LocalDisable", "None"),
        ("queued", "0"),
        ("terminated", "-"),
    ];
    for name in ["string", "list", "mixed", "name-used", "allow-true", "cut"] {
        let section = recording.section(name);
        let status = section
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {name} section records no status"));
        assert_eq!(
            status_fields(status),
            running,
            "the {name} section's status record is not what a running script leaves: {status}"
        );
    }

    let stopped: Vec<(&str, &str)> = vec![
        ("Found", "True"),
        ("RunState", "Killed"),
        ("Enabled", "False"),
        ("GeneralEnable", "False"),
        ("LocalDisable", "None"),
        ("queued", "0"),
    ];
    for (name, terminated) in [
        ("default", MAKE_NOTECARD_THREAT_REFUSAL),
        ("allow-false", MAKE_NOTECARD_DISABLED_REFUSAL),
        ("shipped-line", MAKE_NOTECARD_ROLE_REFUSAL),
        ("switch-off", MAKE_NOTECARD_SWITCH_REFUSAL),
    ] {
        let section = recording.section(name);
        let status = section
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {name} section records no status"));
        let mut want = stopped.clone();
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
    }
}

// ── The gate ─────────────────────────────────────────────────────────────────

/// The four refused stances, each on the frame its section's ini opens: the
/// shipped stance's threat refusal, the per-function line's `false`, the
/// shipped estate-form line's bare refusal — the one Ferroan's `NoWorld` gate
/// (D229) records with it — and the master switch's own text. Every refused
/// run says the script's "before" line and the gate's kill shout and nothing
/// else, stops with the recording's own terminated text, and leaves the prim
/// with no notecard and the asset queue empty (`OsMakeNotecardTests.cs`
/// `TheThreatLevelGateDecides`'s refused half).
#[test]
fn the_refused_sections_stop_with_the_gate_texts() {
    let recording = make_notecard_recording();
    let source = include_str!("../../../../../fixtures/script-oracle/make-notecard-gated.lsl");
    for (name, ini, refusal) in [
        (
            "default",
            MAKE_NOTECARD_SHIPPED_INI,
            MAKE_NOTECARD_THREAT_REFUSAL,
        ),
        (
            "allow-false",
            MAKE_NOTECARD_ALLOW_FALSE_INI,
            MAKE_NOTECARD_DISABLED_REFUSAL,
        ),
        (
            "shipped-line",
            MAKE_NOTECARD_SHIPPED_LINE_INI,
            MAKE_NOTECARD_ROLE_REFUSAL,
        ),
        (
            "switch-off",
            MAKE_NOTECARD_SWITCH_OFF_INI,
            MAKE_NOTECARD_SWITCH_REFUSAL,
        ),
    ] {
        let section = recording.section(name);
        let stop = assert_stop(section, source, refusal);
        let frame = make_notecard_frame(ini);
        let run = start_make_notecard(&frame, section.asset_key(), source);
        assert_eq!(
            run.outcome,
            RegionScriptOutcome::Refused(stop.clone()),
            "the {name} stance did not stop the script with the gate's text"
        );
        assert!(
            matches!(run.notes.last(), Some(RegionNote::Killed { message }) if message == &stop),
            "the {name} stance's last note is not the pin's stop: {:?}",
            run.notes
        );
        assert_says(name, &sink_says(&run.notes), section);
        // "before" ran and "done" never did: the refusal stopped the script at
        // its own call.
        let says = sink_says(&run.notes);
        assert_eq!(
            says.first().map(|say| say.message.clone()),
            Some(b"before".to_vec()),
            "the {name} stance's first line is not the script's before"
        );
        assert!(
            !says.iter().any(|say| say.message.starts_with(b"done")),
            "the {name} stance ran past the refused call"
        );
        let local = frame
            .objects
            .local_id_of_uuid(Uuid::from_u128(MAKE_NOTECARD_PART))
            .expect("no live part carries the replay's part");
        let part = frame.objects.script_part(local).expect("the part is live");
        assert!(
            part.items
                .iter()
                .all(|item| item.inv_type != crate::notecard::INV_TYPE_NOTECARD),
            "the refused {name} stance left a notecard in the prim"
        );
        assert!(
            run.jobs.is_empty(),
            "the refused {name} stance queued an asset"
        );
        assert_eq!(section.queue, Some(0));
    }
}

// ── The row's cases ──────────────────────────────────────────────────────────

/// The text form: `osMakeNotecard("made", "hello\nworld")` at the `High`
/// maximum. The stored document is the pin's own — the contents, the newline
/// the string form adds, the header counting the body's bytes — and the item
/// carries the pin's name, description and masks, as the recording's card
/// line and digest establish.
#[test]
fn the_string_section_matches_the_phlox_recording() {
    let recording = make_notecard_recording();
    let section = recording.section("string");
    let source = include_str!("../../../../../fixtures/script-oracle/make-notecard-string.lsl");
    let run = assert_section(section, MAKE_NOTECARD_HIGH_INI, source, 1);
    assert_eq!(run.jobs.len(), 1);
    // The body the pin stores for this text (`OsMakeNotecardTests.cs`
    // `Expected("hello\nworld\n")`): twelve bytes, the contents and the
    // string form's newline — read off the queued job, not off Ferroan's rule.
    let (len, body) = document_parts(&run.jobs[0].data);
    assert_eq!(len, 12);
    assert_eq!(body, b"hello\nworld\n");
}

/// The list form: every item's LSL string and a newline
/// (`OSSL_Api.cs` 2250-2253), so `["first", "second line", ""]` stores
/// `first\nsecond line\n\n` — the trailing empty item's two newlines are the
/// pin's own shape and the digest carries them.
#[test]
fn the_list_section_matches_the_phlox_recording() {
    let recording = make_notecard_recording();
    let section = recording.section("list");
    let source = include_str!("../../../../../fixtures/script-oracle/make-notecard-list.lsl");
    let run = assert_section(section, MAKE_NOTECARD_HIGH_INI, source, 1);
    let (len, body) = document_parts(&run.jobs[0].data);
    assert_eq!(len, 19);
    assert_eq!(body, b"first\nsecond line\n\n");
}

/// The parity list: a string, two integers, a float, a vector, a rotation and
/// a key. The integers spell in decimal (`iconst` boxes an `int`, so
/// `GetLSLStringItem`'s else branch writes `ToString()`), the float at six
/// fixed decimals, the tuples with their spaces and six decimals
/// (`Encoding.cs` 128-133's `Fixed`), the key as its text — and the whole
/// document's digest is the pin's, so an element spelled any other way fails.
#[test]
fn the_mixed_section_matches_the_phlox_recording() {
    let recording = make_notecard_recording();
    let section = recording.section("mixed");
    let source = include_str!("../../../../../fixtures/script-oracle/make-notecard-mixed.lsl");
    let run = assert_section(section, MAKE_NOTECARD_HIGH_INI, source, 1);
    let (_, body) = document_parts(&run.jobs[0].data);
    assert_eq!(
        body,
        b"a\n1\n-2\n2.500000\n<1.000000, 2.000000, 3.000000>\n\
          <0.000000, 0.000000, 0.000000, 1.000000>\n\
          00000000-0000-4000-8000-000000000001\n",
        "the list's items do not spell the way the pin's GetLSLStringItem spells them"
    );
}

/// The name already used, twice over: the prim keeps the first card's name and
/// the next two take the next free suffixes — `"made"`, `"made 1"`, `"made 2"`
/// (`SceneObjectPartInventory.cs` 1011-1024) — while every asset keeps the
/// name the call asked for. The three jobs are the three calls in order, each
/// tied to its own card's asset id.
#[test]
fn the_name_used_section_takes_the_next_free_names() {
    let recording = make_notecard_recording();
    let section = recording.section("name-used");
    let source = include_str!("../../../../../fixtures/script-oracle/make-notecard-name.lsl");
    let run = assert_section(section, MAKE_NOTECARD_HIGH_INI, source, 3);
    assert_eq!(run.jobs.len(), 3);
    // The queue order is the call order: the first call's card is the first
    // job, and each job's id is its card's.
    let names: Vec<&str> = run.jobs.iter().map(|job| job.name.as_str()).collect();
    assert_eq!(
        names,
        ["made", "made", "made"],
        "an asset took a name the call did not ask for"
    );
}

/// `Allow_osMakeNotecard = true` opens the call at the gate's own maximum
/// (`OsslGate.cs` 214's ALL control), the pin's
/// `TheAllowKeyOpensItForTheOwnerBelowTheThreatLevel`: the `VeryLow` section
/// stores the same one card the `High` string section stores.
#[test]
fn the_allow_line_opens_the_call_below_the_threat_level() {
    let recording = make_notecard_recording();
    let section = recording.section("allow-true");
    let source = include_str!("../../../../../fixtures/script-oracle/make-notecard-string.lsl");
    assert_section(section, MAKE_NOTECARD_ALLOW_TRUE_INI, source, 1);
}

/// The cap: 21,846 three-byte characters as one source literal — 65,538 bytes
/// of contents and 65,539 with the string form's newline — against the
/// 65,536-byte budget the pin's `osUTF8` cuts at (`OSSL_Api.cs` 2276). The cut
/// stops at the last whole character: the count walk's 3-byte check breaks when
/// the next character does not fit (`UtilsConversions.cs` 2491-2492) and the
/// encode walk breaks at the same boundary (2092-2093), so 21,845 three-byte
/// characters — 65,535 bytes — survive, the header counts those, and the
/// document is 74 + 5 + 1 + 65,535 + 1 = 65,616 bytes. The recorded digest is
/// the pin's own bytes for all of it, and byte-identical to what a built body
/// of the same characters would store — which is why the section carries a
/// literal: Ferroan's engine charges live bytes against its 131,072 limit and
/// a built string past the budget peaks past it
/// (`docs/found/Q537.md`).
#[test]
fn the_cut_section_stores_the_capped_text() {
    let recording = make_notecard_recording();
    let section = recording.section("cut");
    let source = include_str!("../../../../../fixtures/script-oracle/make-notecard-cut.lsl");
    let run = assert_section(section, MAKE_NOTECARD_HIGH_INI, source, 1);
    let data = &run.jobs[0].data;
    let (len, cut) = document_parts(data);
    assert_eq!(len, 65_535, "the cut is not the pin's 65,535 bytes");
    assert!(
        cut.chunks(3).all(|chunk| chunk == [0xE6, 0x97, 0xA5]),
        "the cut is not 21,845 whole three-byte characters"
    );
    assert_eq!(data.len(), 65_616, "the document is not the pin's length");
}

/// The region's worker takes the notecard inbox once, as the terrain save and
/// buy workers take theirs: a second take answers `None`, and the frame the
/// replay drove handed its channel over.
#[test]
fn the_asset_queue_is_handed_out_once() {
    let frame = make_notecard_frame(MAKE_NOTECARD_SHIPPED_INI);
    assert!(
        frame.notecard_asset_inbox().is_some(),
        "the frame holds no notecard asset queue"
    );
    assert!(
        frame.notecard_asset_inbox().is_none(),
        "the notecard asset queue was handed out twice"
    );
}

/// The pin's `AddInventoryItem` schedules no full update —
/// `TriggerScriptChangedEvent` reaches scripts only
/// (`SceneObjectPartInventory.cs` 1101-1104), and the aggregate invalidations
/// flip cached aggregates Ferroan does not cache — so a notecard write leaves
/// the part's wire CRC alone and steps the inventory serial once
/// (`m_inventorySerial++`, 1093). The card compares cannot see either: a write
/// that scheduled an update would move the CRC, and one that skipped the serial
/// step would leave it unset. The call goes straight at the frame's request
/// loop, the way the bridge drives it (D181).
#[test]
fn a_notecard_write_schedules_no_full_update() {
    let frame = make_notecard_frame(MAKE_NOTECARD_HIGH_INI);
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(MAKE_NOTECARD_PART))
        .expect("no live part carries the replay's part");
    let crc_before = frame
        .part_state(local)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the part is live")
        .crc;
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_MAKE_NOTECARD,
                owner: SceneOwner::Part(Uuid::from_u128(MAKE_NOTECARD_PART)),
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                item: None,
                args: SceneArgs {
                    texts: vec![b"made".to_vec(), b"hello".to_vec()],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    let answer = rx
        .recv_timeout(MAKE_NOTECARD_WAIT)
        .expect("the frame did not answer");
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the notecard call did not answer void"
    );
    let after = frame
        .part_state(local)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the part is live");
    assert_eq!(
        after.crc, crc_before,
        "a notecard write moved the part's wire CRC: the write scheduled an update the pin never schedules"
    );
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    assert_eq!(
        part.inventory_serial,
        Some(1),
        "the add did not step the inventory serial once"
    );
    let item = part
        .items
        .iter()
        .find(|item| item.inv_type == crate::notecard::INV_TYPE_NOTECARD)
        .expect("no notecard landed on the part");
    let job = inbox.try_recv().expect("no asset job was queued");
    assert_eq!(job.id, item.asset_id, "the queued asset is not the item's");
    // The pin's parameterless `TaskInventoryItem` constructor sets
    // `ScriptRunning = true` (`TaskInventoryItem.cs` 172-176) and
    // `SaveNotecard`'s initializer touches neither `Running` nor
    // `ScriptRunning`, so the pin's notecard items carry it true; a change
    // flipping this to false would diverge from the constructor.
    assert!(
        item.running,
        "a landed notecard item does not carry the pin's constructor's ScriptRunning"
    );
}

/// One direct `SCENE_MAKE_NOTECARD` call through the frame's request loop,
/// the way the bridge drives it (D181), with the frame's answer.
fn drive_make_notecard_call(frame: &TerrainFrame, name: &[u8], contents: &[u8]) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_MAKE_NOTECARD,
                owner: SceneOwner::Part(Uuid::from_u128(MAKE_NOTECARD_PART)),
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                item: None,
                args: SceneArgs {
                    texts: vec![name.to_vec(), contents.to_vec()],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(MAKE_NOTECARD_WAIT)
        .expect("the frame did not answer")
}

/// The bound this row adds: the frame hands each admitted notecard to the
/// region's worker over a channel of [`NOTECARD_ASSET_JOBS`], and a full
/// queue refuses the hand-off — reports the bound through ferroan-diag and
/// drops the job — while the item still lands, the pin's ignored store
/// failure's own outcome (`OSSL_Api.cs` 2286). Sixteen calls fill the
/// channel and the seventeenth refuses; the mutation that skipped the item
/// write or the report on the refused call reddens here.
#[test]
fn a_full_notecard_queue_refuses_the_hand_off_and_the_item_still_lands() {
    let _limits = crate::parcels::limits_lock();
    let frame = make_notecard_frame(MAKE_NOTECARD_HIGH_INI);
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let before = crate::parcels::limit_hits("region.notecard-assets", "refuse");
    for _ in 0..NOTECARD_ASSET_JOBS {
        assert_eq!(
            drive_make_notecard_call(&frame, b"made", b"hello"),
            SceneAnswer::Value(SceneValue::Void),
            "an admitted notecard call did not answer void"
        );
    }
    assert_eq!(
        drive_make_notecard_call(&frame, b"made", b"hello"),
        SceneAnswer::Value(SceneValue::Void),
        "the refused call did not answer void: the pin ignores its store's answer"
    );
    assert!(
        crate::parcels::limit_hits("region.notecard-assets", "refuse") > before,
        "the full queue did not report the bound"
    );
    let mut queued = 0;
    while inbox.try_recv().is_ok() {
        queued += 1;
    }
    assert_eq!(
        queued, NOTECARD_ASSET_JOBS,
        "the channel did not hold exactly the admitted jobs"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(MAKE_NOTECARD_PART))
        .expect("no live part carries the replay's part");
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    let cards: Vec<&str> = part
        .items
        .iter()
        .filter(|item| item.inv_type == crate::notecard::INV_TYPE_NOTECARD)
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(
        cards.len(),
        NOTECARD_ASSET_JOBS + 1,
        "the refused call's item did not land"
    );
    assert_eq!(cards[0], "made");
    assert_eq!(cards[1], "made 1");
    assert_eq!(cards[NOTECARD_ASSET_JOBS], "made 16");
}

/// A closed queue is not the bound: with no asset worker holding the receiver
/// — the region having no asset service URI — the job is dropped with its own
/// log line and the item still lands, and no limit is reported. The mutation
/// that turned this drop into a refusal reddens here.
#[test]
fn a_closed_notecard_queue_drops_the_job_and_the_item_still_lands() {
    let _limits = crate::parcels::limits_lock();
    let frame = make_notecard_frame(MAKE_NOTECARD_HIGH_INI);
    let inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    drop(inbox);
    let before = crate::parcels::limit_hits("region.notecard-assets", "refuse");
    assert_eq!(
        drive_make_notecard_call(&frame, b"made", b"hello"),
        SceneAnswer::Value(SceneValue::Void),
        "the call against a closed queue did not answer void"
    );
    assert_eq!(
        crate::parcels::limit_hits("region.notecard-assets", "refuse"),
        before,
        "a closed queue reported the bound it is not"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(MAKE_NOTECARD_PART))
        .expect("no live part carries the replay's part");
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    assert_eq!(
        part.items
            .iter()
            .filter(|item| item.inv_type == crate::notecard::INV_TYPE_NOTECARD)
            .count(),
        1,
        "the item did not land against the closed queue"
    );
}

/// A frame whose part's script item carries a name: the replay's part seeds
/// its item blank-named (`blank_item`'s `String::new()`), and the pin's
/// empty-name refusal — `FindAvailableInventoryName` answering the request
/// as it is only when the prim holds no empty name (`SceneObjectPartInventory.cs`
/// 1013-1014) — is observable only against a prim that holds none. Against
/// the blank-named part the pin's suffix scan answers `" 1"` and the item
/// lands, which the unit test carries.
fn make_notecard_named_frame(ini: &str) -> TerrainFrame {
    let mut part = make_notecard_part();
    for item in &mut part.items {
        item.name = "script".to_string();
    }
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(ini).expect("the region ini parses"),
    )
    .expect("the frame opens")
}

/// The pin's single refusal and its two producers: an empty request the prim
/// does not hold answers `FindAvailableInventoryName("")` as ""
/// (`SceneObjectPartInventory.cs` 1013-1014) and `AddInventoryItem`'s
/// `if (name.Length == 0) return;` (1074-1076) adds nothing — the asset the
/// pin stored before the add (2286) stays orphaned, the serial does not step,
/// and the call still answers void. The mutation that answered `Some("")` for
/// the empty request reddens here: an item named "" would land.
#[test]
fn an_empty_name_lands_no_item_while_the_asset_job_still_queues() {
    let frame = make_notecard_named_frame(MAKE_NOTECARD_HIGH_INI);
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    assert_eq!(
        drive_make_notecard_call(&frame, b"", b"hello"),
        SceneAnswer::Value(SceneValue::Void),
        "the empty-named call did not answer void"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(MAKE_NOTECARD_PART))
        .expect("no live part carries the replay's part");
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    assert!(
        part.items
            .iter()
            .all(|item| item.inv_type != crate::notecard::INV_TYPE_NOTECARD),
        "the empty-named call landed an item the pin's Length==0 check refuses"
    );
    assert_eq!(
        part.inventory_serial, None,
        "the refused add stepped the inventory serial"
    );
    let job = inbox
        .try_recv()
        .expect("the pin stores the asset before the name check; no job queued");
    assert_eq!(
        job.name, "",
        "the queued asset does not carry the requested name"
    );
}

/// A frame whose part already sits at the task-inventory bound: the replay's
/// part plus enough items to reach [`crate::objects::MAX_TASK_ITEMS`], the
/// number a store load refuses past (`object.task-items`, docs/LIMITS.md).
/// The pin grows a part's task inventory without bound; Ferroan's bound is
/// checked at notecard admission, so the frame opens with the part full.
fn make_notecard_full_frame(ini: &str) -> TerrainFrame {
    let mut part = make_notecard_part();
    for _ in 1..crate::objects::MAX_TASK_ITEMS {
        part.items.push(crate::xml::blank_item(1));
    }
    assert_eq!(
        part.items.len() as u64,
        crate::objects::MAX_TASK_ITEMS,
        "the full frame's part does not sit at the bound"
    );
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(ini).expect("the region ini parses"),
    )
    .expect("the frame opens")
}

/// The pin has no cap: `SaveNotecard` adds a task-inventory item on every
/// call and a script can grow one part without bound (`OSSL_Api.cs`
/// 2286-2317; `SceneObjectPartInventory.cs`'s add has no count check).
/// Ferroan's bound is `object.task-items` — 10,000 items a part, the same
/// number a store load refuses past — checked here at admission, before the
/// asset job queues, so a call against a full part leaves neither the item
/// nor an orphaned asset and answers the same void. The mutation that
/// dropped the check grows the part past the bound and queues the asset
/// silently; the mutation that checked after the queue reddens on the empty
/// inbox.
#[test]
fn a_part_at_the_item_cap_refuses_the_notecard_and_reports_the_bound() {
    let _limits = crate::parcels::limits_lock();
    let frame = make_notecard_full_frame(MAKE_NOTECARD_HIGH_INI);
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let before = crate::parcels::limit_hits("object.task-items", "refuse");
    assert_eq!(
        drive_make_notecard_call(&frame, b"made", b"hello"),
        SceneAnswer::Value(SceneValue::Void),
        "the capped call did not answer void"
    );
    assert!(
        crate::parcels::limit_hits("object.task-items", "refuse") > before,
        "the capped call did not report the bound"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(MAKE_NOTECARD_PART))
        .expect("no live part carries the replay's part");
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    assert_eq!(
        part.items.len() as u64,
        crate::objects::MAX_TASK_ITEMS,
        "the capped call landed an item past the bound"
    );
    assert_eq!(
        part.inventory_serial, None,
        "the refused call stepped the inventory serial"
    );
    assert!(
        inbox.try_recv().is_err(),
        "the refused call queued an asset job past the bound"
    );
}

/// The review FIX's end-to-end route: a list argument whose nested member
/// carries the engine's lone-high-surrogate bytes — the shape `iwInt2Char(55296)`
/// leaves, which `strings.rs`'s `bytes` writes as the three-byte UTF-8-style
/// encoding and `decode_list` carries into `ListValue::Text` as they are —
/// must reach the queued asset spelled the way the pin's own walk spells it:
/// the lone high surrogate consumes the join comma and writes nothing for
/// either, and with four or more counted bytes behind it the pin's card reads
/// `[bc]` + the newline. Measured on the pin's compiled assemblies
/// (tools/script-oracle's Pin10 build; docs/found/Q537.md's probe round):
/// the cut `5b 62 63 5d 0a` inside the document below. The mutation that
/// restored a lossy decode of the nested text reddens here: the replacement
/// characters stay and the comma stays with them.
#[test]
fn a_nested_surrogate_list_form_reaches_the_asset_the_pin_spells() {
    let frame = make_notecard_frame(MAKE_NOTECARD_HIGH_INI);
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_MAKE_NOTECARD_LIST,
                owner: SceneOwner::Part(Uuid::from_u128(MAKE_NOTECARD_PART)),
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                item: None,
                args: SceneArgs {
                    texts: vec![b"made".to_vec()],
                    lists: vec![vec![ListValue::List(vec![
                        ListValue::Text(vec![0xED, 0xA0, 0x80]),
                        ListValue::Text(b"bc".to_vec()),
                    ])]],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    let answer = rx
        .recv_timeout(MAKE_NOTECARD_WAIT)
        .expect("the frame did not answer");
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the list-form call did not answer void"
    );
    let job = inbox
        .try_recv()
        .expect("the list-form call queued no asset job");
    assert_eq!(
        job.name, "made",
        "the queued asset does not carry the requested name"
    );
    // The pin's document for the shape, byte for byte (the probe's case G):
    // the header over `Text length 5`, the cut `5b 62 63 5d 0a` — `[bc]` +
    // the newline, the join comma consumed by the lone high surrogate — and
    // the closing brace.
    assert_eq!(
        job.data,
        b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 5\n[bc]\n}"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(MAKE_NOTECARD_PART))
        .expect("no live part carries the replay's part");
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    assert_eq!(
        part.items
            .iter()
            .filter(|item| item.inv_type == crate::notecard::INV_TYPE_NOTECARD)
            .count(),
        1,
        "the list-form call did not land its item"
    );
}
