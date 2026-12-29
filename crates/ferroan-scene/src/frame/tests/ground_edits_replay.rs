// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q458's ground-edits recording against the pin:
//! `fixtures/script-oracle/ground-edits.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds five sections. The three texture sections run one
//! script — the four initial corner reads, four corner sets with readbacks,
//! the named inventory item, the missing name, the parsed zero UUID, the
//! corner-7 clamp on a set and the -1 and 99 clamps on a get — into parts
//! owned by the estate's owner, by one of its managers, and by a stranger
//! who is neither, so the gate (`EstateSettings.IsEstateManagerOrOwner`,
//! `EstateSettings.cs` 376-379) is proved both ways and the stranger's
//! section carries the pin's refusal interleaved: a `ShoutError` on
//! DEBUG_CHANNEL before each readback, each readback answering the untouched
//! corner. The two modify sections run one brush script — 29 `llModifyLand`
//! calls (actions 0-5 against brushes 0-3, then the five byte-cast cases)
//! each followed by 17 `llGround` reads around the part — on the filled
//! terrain with the part's owner a stranger: the allow section's parcel
//! carries `AllowTerraform`, every brush paints and the readbacks carry the
//! painted heights; the deny section's parcel carries no flag, the stranger
//! is neither its owner nor estate staff, and every readback answers the
//! untouched fill. The brush reaches the reads through the frame's drain
//! hook (`frame/run.rs`, right after the answered request): a handler that
//! painted inside the call, or a loop that drained after the next call,
//! reads the pre-paint height and fails here.
//!
//! Every said line is compared byte for byte with its channel — 0 for the
//! cases and 2147483647 for the refusals — in arrival order, each channel-0
//! line named by its case from the two `-cases.txt` files, so an answer one
//! ulp off, a clamp taken to a different bound, a gate that let the stranger
//! through or refused the manager, a corner written to the wrong slot, a
//! zero-UUID text stored raw instead of mapped to the corner's default, a
//! brush dropped by the cooldown or refused by the parcel all fail the
//! compare. The rules the recording cannot carry are tested beside the
//! replay: the gone part's null-host answers, the frame's refused
//! argument-less calls, the gate and the setter fold on manual calls, the
//! brush queue's cap on the probe's pushes, and the script brush's patches
//! at an open viewer through the frame's own terrain feed.
//!
//! `ground-edits-texture.lsl` and `ground-edits-modify.lsl` are the scripts
//! the recording is of, and the recording's own `script` lines tie each
//! section to its script; `ground-edits.sha256` covers the recording.
//!
//! Two pin tail steps have no frame-side seam and are recorded as
//! divergences, not cases (docs/found/Q458.md): `RegionSettings.Save()`
//! (`LSLSystemAPI.cs` 21539) writes a row the frame never reaches, and
//! `TriggerEstateToolsSunUpdate` (21541) has no subscriber at the pin
//! (`EventManager.cs` 2938-2948, none anywhere in the tree).

use super::*;
use ferroan_scripting::{RanEvent, RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const GROUND_EDITS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest a section's run waits for its completion note. The modify
/// sections' 29 half-second sleeps and 493 scene calls run under the
/// scheduler's own loop after the first drive; the wait is generous because
/// a loaded box stretches every drive, and the debug profile's paints are
/// the slowest.
const GROUND_EDITS_WAIT: Duration = Duration::from_secs(300);

/// The recording's ids, the C# set's own block (`GroundEdits.cs`): the
/// estate, the stranger, the parcel's owner, the five parts, the four
/// initial corner textures, the two set values the manual calls write, the
/// named item's two ids, the type-filter notecard's two ids, and the five
/// script items of the replay.
const GE_LORD: u128 = 0x458_0001;
const GE_MANAGER: u128 = 0x458_0002;
const GE_STRANGER: u128 = 0x458_0003;
const GE_LANDLORD: u128 = 0x458_0004;
const GE_PART_OWNER: u128 = 0x458_0011;
const GE_PART_MANAGER: u128 = 0x458_0012;
const GE_PART_DENIED: u128 = 0x458_0013;
const GE_PART_ALLOW: u128 = 0x458_0014;
const GE_PART_DENY: u128 = 0x458_0015;
const GE_INIT0: u128 = 0x458_0021;
const GE_INIT1: u128 = 0x458_0022;
const GE_INIT2: u128 = 0x458_0023;
const GE_INIT3: u128 = 0x458_0024;
const GE_SET0: u128 = 0x458_0031;
const GE_SET4: u128 = 0x458_0035;
const GE_NAMED_ASSET: u128 = 0x458_0041;
const GE_NAMED_ITEM: u128 = 0x458_0042;
const GE_NOTECARD_ASSET: u128 = 0x458_0043;
const GE_NOTECARD_ITEM: u128 = 0x458_0044;
const GE_ITEM_TEXTURE_OWNER: u128 = 0x458_0051;
const GE_ITEM_TEXTURE_MANAGER: u128 = 0x458_0052;
const GE_ITEM_TEXTURE_DENIED: u128 = 0x458_0053;
const GE_ITEM_MODIFY_ALLOW: u128 = 0x458_0054;
const GE_ITEM_MODIFY_DENY: u128 = 0x458_0055;

/// The part's place, as the oracle sets it (GroundEdits.cs): the fractional
/// parts put the center read on one triangle of its cell, and the brush
/// centers on the part's X and Y with the part's Z as Flatten's target.
const GE_PART_AT: [f32; 3] = [100.25, 100.75, 33.5];

/// The named item's name, as the oracle plants it.
const GE_NAMED_TEXTURE: &str = "My Ground Texture";

/// The missing name, as the oracle plants it — and the exact name of the
/// notecard the set carries beside the texture, so the resolve's type
/// conjunct is observable (`GroundEdits.cs` `GeMissingTexture`).
const GE_MISSING_TEXTURE: &str = "No Such Texture";

/// The refusal the pin's `ShoutError` carries, with the engine's prefix:
/// `LSLSystemAPI.cs` 658-663 over 21518.
const GE_REFUSAL: &str = "Script error: llSetGroundTexture: requires estate manager permissions";

/// The filled terrain's cell height, as the oracle fills it (GroundEdits.cs
/// `GeTerrainHeight`, the pin's own recipe): every term an exact multiple of
/// 1/16 below 2^8, so every cell is the same float on both sides.
fn terrain_cell(x: i32, y: i32) -> f32 {
    0.5 * x as f32 + 0.25 * y as f32 + 0.0625 * ((x * x + y * y) % 16) as f32
}

/// The 256×256 filled heightmap the modify sections run over, Y outer as the
/// stored scene holds it.
fn terrain_map() -> Heightmap {
    let mut cells = Vec::with_capacity(256 * 256);
    for y in 0..256i32 {
        for x in 0..256i32 {
            cells.push(terrain_cell(x, y));
        }
    }
    Heightmap::from_cells(256, 256, cells)
}

// ── The recording ────────────────────────────────────────────────────────────

/// One recorded section: its name, its said lines in arrival order with
/// their own channel, and the queue the run left.
struct GroundEditsSection {
    name: String,
    says: Vec<(i32, Vec<u8>)>,
    queue: Option<usize>,
}

/// The recording and its input files, every tie checked: the digest over the
/// recording, the pin, the engine, the script hash per section against the
/// script it ran, the shape — five sections in the order the oracle runs
/// them, the texture sections' 14 cases and the modify sections' 493 named
/// by the two case lists, the stranger's eight refusals interleaved where
/// the pin's `ShoutError` runs them — and an empty queue.
struct GroundEditsRecording {
    texture_script: &'static str,
    modify_script: &'static str,
    sections: Vec<GroundEditsSection>,
}

impl GroundEditsRecording {
    fn section(&self, name: &str) -> &GroundEditsSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }

    /// The channel-0 lines' case names, in order.
    fn case_names(says: &[(i32, Vec<u8>)]) -> Vec<String> {
        says.iter()
            .filter(|(channel, _)| *channel == 0)
            .map(|(_, message)| {
                let text = String::from_utf8_lossy(message);
                text.split(' ').next().unwrap_or_default().to_owned()
            })
            .collect()
    }
}

fn ground_edits_recording() -> GroundEditsRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/ground-edits.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/ground-edits.sha256");
    assert_eq!(
        ground_edits_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let texture_script =
        include_str!("../../../../../fixtures/script-oracle/ground-edits-texture.lsl");
    let modify_script =
        include_str!("../../../../../fixtures/script-oracle/ground-edits-modify.lsl");
    let texture_hash = ground_edits_sha256(texture_script.as_bytes());
    let modify_hash = ground_edits_sha256(modify_script.as_bytes());
    let texture_cases = ground_edits_cases("ground-edits-texture-cases.txt");
    let modify_cases = ground_edits_cases("ground-edits-modify-cases.txt");
    assert_eq!(
        texture_cases.len(),
        14,
        "the texture case list is not 14 cases"
    );
    assert_eq!(
        modify_cases.len(),
        493,
        "the modify case list is not 29 brushes by 17 reads"
    );

    let mut sections: Vec<GroundEditsSection> = Vec::new();
    let mut script_hashes: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(GROUND_EDITS_PIN),
                    "ground-edits.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(GroundEditsSection {
                    name: name.to_owned(),
                    says: Vec::new(),
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "ground-edits.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert!(words.next().is_none(), "a script line has extra words");
                let name = sections
                    .last()
                    .unwrap_or_else(|| panic!("a script line before any section"))
                    .name
                    .clone();
                script_hashes.push((name, hash.to_owned()));
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert!(
                    channel == 0 || channel == ferroan_scripting::DEBUG_CHANNEL,
                    "the recording holds a say on channel {channel}"
                );
                sections
                    .last_mut()
                    .expect("a ground-edits.txt line before any section")
                    .says
                    .push((channel, bytes));
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                sections
                    .last_mut()
                    .expect("a ground-edits.txt line before any section")
                    .queue = Some(count);
            }
            _ => panic!("unknown line in ground-edits.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        5,
        "the recording holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "texture_owner",
            "texture_manager",
            "texture_denied",
            "modify_allow",
            "modify_denied"
        ],
        "the recording's sections are not the five ground-edits states"
    );
    for (name, hash) in &script_hashes {
        let texture = name.starts_with("texture");
        assert_eq!(
            hash,
            if texture { &texture_hash } else { &modify_hash },
            "the {name} section is not the recording of its script"
        );
    }
    assert_eq!(script_hashes.len(), 5, "a section carries no script line");
    for section in &sections {
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
        let says = &section.says;
        if section.name.starts_with("modify") {
            assert_eq!(
                says.len(),
                modify_cases.len(),
                "the {} section recorded {} says for {} cases",
                section.name,
                says.len(),
                modify_cases.len()
            );
            assert!(
                says.iter().all(|(channel, _)| *channel == 0),
                "the {} section said on a channel other than 0",
                section.name
            );
            assert_eq!(
                GroundEditsRecording::case_names(says),
                case_name_list(&modify_cases),
                "the {} section's case names are not the case list's",
                section.name
            );
        } else if section.name == "texture_denied" {
            // The stranger's run: every case's readback, each refused set
            // preceded by the refusal, in the pin's order.
            assert_eq!(
                says.len(),
                22,
                "the denied section holds {} says",
                says.len()
            );
            let channels: Vec<i32> = says.iter().map(|(channel, _)| *channel).collect();
            let mut want = Vec::new();
            for (index, (case, _)) in texture_cases.iter().enumerate() {
                if (4..=11).contains(&index) {
                    want.push(ferroan_scripting::DEBUG_CHANNEL);
                }
                let _ = case;
                want.push(0);
            }
            assert_eq!(
                channels, want,
                "the denied section's channels are not the refusal interleave"
            );
            for (channel, message) in says {
                if *channel == ferroan_scripting::DEBUG_CHANNEL {
                    assert_eq!(
                        &String::from_utf8_lossy(message),
                        &String::from_utf8_lossy(GE_REFUSAL.as_bytes()),
                        "the denied section's refusal is not the pin's"
                    );
                }
            }
            assert_eq!(
                GroundEditsRecording::case_names(says),
                case_name_list(&texture_cases),
                "the denied section's case names are not the case list's"
            );
        } else {
            assert_eq!(
                says.len(),
                texture_cases.len(),
                "the {} section recorded {} says for {} cases",
                section.name,
                says.len(),
                texture_cases.len()
            );
            assert!(
                says.iter().all(|(channel, _)| *channel == 0),
                "the {} section said on a channel other than 0",
                section.name
            );
            assert_eq!(
                GroundEditsRecording::case_names(says),
                case_name_list(&texture_cases),
                "the {} section's case names are not the case list's",
                section.name
            );
        }
    }
    GroundEditsRecording {
        texture_script,
        modify_script,
        sections,
    }
}

fn ground_edits_cases(file: &str) -> Vec<(String, String)> {
    let text = match file {
        "ground-edits-texture-cases.txt" => {
            include_str!("../../../../../fixtures/script-oracle/ground-edits-texture-cases.txt")
        }
        "ground-edits-modify-cases.txt" => {
            include_str!("../../../../../fixtures/script-oracle/ground-edits-modify-cases.txt")
        }
        other => panic!("unknown case file {other}"),
    };
    text.lines()
        .map(|line| {
            let (name, expr) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            (name.to_owned(), expr.to_owned())
        })
        .collect()
}

fn case_name_list(cases: &[(String, String)]) -> Vec<String> {
    cases.iter().map(|(name, _)| name.clone()).collect()
}

// ── The frame ────────────────────────────────────────────────────────────────

/// The parcel map every section runs under: one parcel over the region owned
/// by the landlord, carrying `AllowTerraform` when the section allows it,
/// and the estate the recording pins — Lord owns it, Manager manages it
/// (`EstateSettings.cs` 376-379's fold, which the parcel map's
/// `is_estate_staff` already is). The cover's own estate is the landlord's
/// with no managers; the replacement rides before the frame takes the map.
fn ground_edits_parcels(allow_terraform: bool) -> crate::parcels::ParcelMap {
    let map = crate::parcels::test_parcel_cover(
        Uuid::from_u128(GE_LANDLORD),
        if allow_terraform {
            crate::parcels::edit::flags::ALLOW_TERRAFORM
        } else {
            0
        },
    );
    map.set_estate(
        Some(Uuid::from_u128(GE_LORD)),
        vec![Uuid::from_u128(GE_MANAGER)],
        false,
    );
    map
}

/// One stored part for the replay: a blank part with the given uuid, owned
/// by `owner` at the recording's place, holding the running LSL item when it
/// names one and the named texture item when it asks for one.
fn ground_edits_part(uuid: Uuid, owner: Uuid, item: Option<u128>, named: bool) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = owner;
    part.group_position = GE_PART_AT;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    if named {
        // The type-filter probe, ahead of the named item exactly as the
        // oracle plants it: a notecard carrying the missing name's exact
        // text, so set_missing's resolve meets a name whose item is not a
        // texture. The handler's `asset_type` conjunct skips it and the
        // corner keeps its value, as the pin's silent return does; a handler
        // that dropped the conjunct resolves this item and writes its asset,
        // and the readback fails. `AssetType.Notecard` is 7 in the
        // OpenMetaverse 1.2.9 the oracle builds against, measured off the
        // built OpenMetaverse.Types.dll; the inv_type stays the blank's,
        // as below, which no read in the handler checks. The name is unique,
        // so it collides with neither the texture below — the pin's task
        // inventory renames a collision and would drop the texture from the
        // resolve entirely (GroundEdits.cs `FindAvailableInventoryName`).
        let mut notecard = crate::xml::blank_item(1);
        notecard.item_id = Uuid::from_u128(GE_NOTECARD_ITEM);
        notecard.name = GE_MISSING_TEXTURE.to_owned();
        notecard.asset_id = Uuid::from_u128(GE_NOTECARD_ASSET);
        notecard.asset_type = 7;
        part.items.push(notecard);
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(GE_NAMED_ITEM);
        row.name = GE_NAMED_TEXTURE.to_owned();
        row.asset_id = Uuid::from_u128(GE_NAMED_ASSET);
        // `AssetType.Texture` (0) — the type `FindInventoryItem` matches
        // (LSLSystemAPI.cs 19519-19527); the inv_type stays the blank's,
        // which no read in the handler checks.
        row.asset_type = 0;
        part.items.push(row);
    }
    part
}

/// A frame holding one group with the given parts over the given terrain and
/// parcels, the recording's four corner textures installed, and — when the
/// section runs brushes — the baked baseline the fill copied (the pin's
/// `Heightmap.MakeCopy`, adopted before `TerrainModule.AddRegion`).
fn ground_edits_frame(
    parts: Vec<ObjectPart>,
    allow_terraform: bool,
    textures: [Uuid; 4],
    map: Option<Heightmap>,
    baked: bool,
) -> TerrainFrame {
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .unwrap();
    let frame = TerrainFrame::with_object_settings(
        map,
        Some(ground_edits_parcels(allow_terraform)),
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .unwrap();
    frame
        .set_terrain_settings(crate::terrain_handshake::TerrainSettings {
            textures,
            ..Default::default()
        })
        .unwrap()
        .blocking_wait()
        .unwrap();
    if baked {
        frame
            .set_baked_terrain(terrain_map())
            .unwrap()
            .blocking_wait()
            .unwrap();
    }
    frame
}

/// The recording's initial corner textures.
fn ground_edits_init_textures() -> [Uuid; 4] {
    [
        Uuid::from_u128(GE_INIT0),
        Uuid::from_u128(GE_INIT1),
        Uuid::from_u128(GE_INIT2),
        Uuid::from_u128(GE_INIT3),
    ]
}

// ── The run ──────────────────────────────────────────────────────────────────

/// The region start of one stored item through the frame, and every said
/// line the run made: the first drive's answer and the whole run from the
/// sink. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39). The first drive stops at its
/// work bound (`script.region-start-slices`, `START_SAYS` says), so the
/// modify sections' 493 lines run on under the scheduler's own loop and the
/// sink carries them; the run ends with the `state_entry` completion in a
/// [`RegionNote::Ran`], and every drive hands its says before its ran list,
/// which leaves the run whole by the time the completion arrives.
fn start_ground_edits_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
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
    let answer = match outcome {
        RegionScriptOutcome::Started { says, .. } => says,
        other => panic!("the section did not start: {other:?}"),
    };
    let mut run: Vec<HostSay> = Vec::new();
    let mut finished = false;
    let deadline = Instant::now() + GROUND_EDITS_WAIT;
    while !finished {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(RegionNote::Says(says)) => run.extend(says),
            Ok(RegionNote::Ran(ran)) => {
                finished = ran
                    .iter()
                    .any(|&(event, ran_ok)| event == RanEvent::StateEntry && ran_ok);
            }
            Ok(other) => panic!("the sink got {other:?}"),
            Err(error) => panic!(
                "the section's start did not finish within {GROUND_EDITS_WAIT:?}: {error}, \
                 after {} said lines",
                run.len()
            ),
        }
    }
    (answer, run)
}

/// Every said line against the recording, byte for byte with its channel:
/// the answer, the channel and the order are all the pin's, and the first
/// drive's answer is the head of the run.
fn assert_ground_edits_says(
    what: &str,
    recorded: &[(i32, Vec<u8>)],
    answer: &[HostSay],
    run: &[HostSay],
) {
    assert!(
        run.starts_with(answer),
        "the {what} section's answer is not the head of its run: the answer holds {} lines, the run {}",
        answer.len(),
        run.len()
    );
    assert_eq!(
        run.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        run.len(),
        recorded.len()
    );
    for (index, ((want_channel, want), say)) in recorded.iter().zip(run).enumerate() {
        assert_eq!(
            say.channel, *want_channel,
            "line {index} of the {what} section said on channel {}, the pin recorded {}",
            say.channel, want_channel
        );
        assert_eq!(
            &say.message,
            want,
            "line {index} of the {what} section: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn ground_edits_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(GROUND_EDITS_WAIT)
        .expect("the frame did not answer")
}

/// One scene call of the three, in the shape the bindings send.
fn ground_edits_scene_call(
    func: i32,
    owner: SceneOwner,
    ints: Vec<i32>,
    texts: Vec<Vec<u8>>,
) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner,
        item: None,
        args: SceneArgs {
            ints,
            texts,
            ..SceneArgs::default()
        },
    }
}

// ── The five sections ────────────────────────────────────────────────────────

/// The estate owner's texture section: every corner set lands on its corner
/// and reads back — the named item through the inventory fallback, the
/// missing name silent, the parsed zero mapped to the corner's default, the
/// corner-7 set clamped onto corner 3, and the two get clamps reading the
/// corners the clamps name.
#[test]
fn the_texture_owner_section_matches_the_phlox_recording() {
    let recording = ground_edits_recording();
    let section = recording.section("texture_owner");
    let uuid = Uuid::from_u128(GE_PART_OWNER);
    let frame = ground_edits_frame(
        vec![ground_edits_part(
            uuid,
            Uuid::from_u128(GE_LORD),
            Some(GE_ITEM_TEXTURE_OWNER),
            true,
        )],
        false,
        ground_edits_init_textures(),
        None,
        false,
    );
    let (answer, run) = start_ground_edits_script(
        &frame,
        uuid,
        GE_ITEM_TEXTURE_OWNER,
        recording.texture_script,
    );
    assert_ground_edits_says("texture_owner", &section.says, &answer, &run);
}

/// The estate manager's texture section: the same script, the same answers —
/// the gate admits the manager (`l_EstateManagers`, `EstateSettings.cs`
/// 251-257), so a gate that read the owner alone fails here on the first
/// refused set.
#[test]
fn the_texture_manager_section_matches_the_phlox_recording() {
    let recording = ground_edits_recording();
    let section = recording.section("texture_manager");
    let uuid = Uuid::from_u128(GE_PART_MANAGER);
    let frame = ground_edits_frame(
        vec![ground_edits_part(
            uuid,
            Uuid::from_u128(GE_MANAGER),
            Some(GE_ITEM_TEXTURE_MANAGER),
            true,
        )],
        false,
        ground_edits_init_textures(),
        None,
        false,
    );
    let (answer, run) = start_ground_edits_script(
        &frame,
        uuid,
        GE_ITEM_TEXTURE_MANAGER,
        recording.texture_script,
    );
    assert_ground_edits_says("texture_manager", &section.says, &answer, &run);
}

/// The stranger's texture section: the gate refuses every set with the
/// pin's `ShoutError` on DEBUG_CHANNEL, spoken before each readback, and
/// every readback answers the untouched initial corner. A gate that let the
/// stranger through, that shouted on channel 0, that paused the call, or
/// that wrote the zero or the default on a refusal all fail here — as does
/// a refusal spoken after the readback.
#[test]
fn the_texture_denied_section_matches_the_phlox_recording() {
    let recording = ground_edits_recording();
    let section = recording.section("texture_denied");
    let uuid = Uuid::from_u128(GE_PART_DENIED);
    let frame = ground_edits_frame(
        vec![ground_edits_part(
            uuid,
            Uuid::from_u128(GE_STRANGER),
            Some(GE_ITEM_TEXTURE_DENIED),
            true,
        )],
        false,
        ground_edits_init_textures(),
        None,
        false,
    );
    let (answer, run) = start_ground_edits_script(
        &frame,
        uuid,
        GE_ITEM_TEXTURE_DENIED,
        recording.texture_script,
    );
    assert_ground_edits_says("texture_denied", &section.says, &answer, &run);
}

/// The allow section: the stranger's every brush paints — the parcel's
/// `AllowTerraform` is the only admission the stranger has — and the 17
/// reads around each brush carry the painted heights: the footprints grow
/// with the brush (the flatten cases' 7, 11, 15 and 17 changed reads), the
/// unknown action 6 and the wrapped 255 change nothing, 256 wraps to
/// Flatten, brush 256 wraps to 0 and brush -1 wraps to 255's size>2 arm, and
/// the Revert cases walk the painted cells back to the baked baseline. A
/// handler that painted inside the call before the answer, a loop that
/// drained after the next call, a cooldown that swallowed a brush, an
/// admission that read the parcel's owner instead of the flags, or a limit
/// clamp that fired all fail here by byte.
#[test]
fn the_modify_allow_section_matches_the_phlox_recording() {
    let recording = ground_edits_recording();
    let section = recording.section("modify_allow");
    let uuid = Uuid::from_u128(GE_PART_ALLOW);
    let frame = ground_edits_frame(
        vec![ground_edits_part(
            uuid,
            Uuid::from_u128(GE_STRANGER),
            Some(GE_ITEM_MODIFY_ALLOW),
            false,
        )],
        true,
        crate::terrain_handshake::TerrainSettings::default().textures,
        Some(terrain_map()),
        true,
    );
    let (answer, run) =
        start_ground_edits_script(&frame, uuid, GE_ITEM_MODIFY_ALLOW, recording.modify_script);
    assert_ground_edits_says("modify_allow", &section.says, &answer, &run);
}

/// The deny section: the stranger is neither the parcel's owner nor estate
/// staff and the parcel carries no flag, so `CanTerraformLand`
/// (`PermissionsModule.cs` 2029-2073) answers false for every cell, the
/// module's `allowed` stays false, and every readback of every brush answers
/// the untouched fill — the same 493 lines the fill alone makes. A brush
/// that painted anyway, a read that saw a stale map, or an admission fold
/// that read the part's owner against the parcel's group all fail here.
#[test]
fn the_modify_denied_section_matches_the_phlox_recording() {
    let recording = ground_edits_recording();
    let section = recording.section("modify_denied");
    let uuid = Uuid::from_u128(GE_PART_DENY);
    let frame = ground_edits_frame(
        vec![ground_edits_part(
            uuid,
            Uuid::from_u128(GE_STRANGER),
            Some(GE_ITEM_MODIFY_DENY),
            false,
        )],
        false,
        crate::terrain_handshake::TerrainSettings::default().textures,
        Some(terrain_map()),
        true,
    );
    let (answer, run) =
        start_ground_edits_script(&frame, uuid, GE_ITEM_MODIFY_DENY, recording.modify_script);
    assert_ground_edits_says("modify_denied", &section.says, &answer, &run);
}

// ── The rules the recording cannot carry ─────────────────────────────────────

/// The pin's null-host rule (`LSLSystemAPI.cs` 21513, 6721-6722) that no
/// recording can carry: a scene call whose part is gone. `llSetGroundTexture`
/// returns before its gate — the refusal is the estate's answer about a host,
/// and a host-less call gets nothing at all; `llModifyLand`'s null host ends
/// it silently (Phlox's catch swallows the null reference into a warning
/// log); and `llGetGroundTexture` has no host check to fail — the body reads
/// neither `m_host` nor the caller (22328-22343), so the gone part answers
/// the setting like a live one, the clamped corner's text.
#[test]
fn a_gone_part_answers_the_pins_null_host() {
    let live = Uuid::from_u128(GE_PART_OWNER);
    let gone = Uuid::from_u128(0x458_0009);
    let frame = ground_edits_frame(
        vec![ground_edits_part(
            live,
            Uuid::from_u128(GE_LORD),
            None,
            false,
        )],
        false,
        ground_edits_init_textures(),
        None,
        false,
    );

    // The gone part's modify: the void, and no brush on the queue — the
    // answer carries nothing and the frame's next terrain read stands.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_MODIFY_LAND,
            SceneOwner::Part(gone),
            vec![1, 3],
            Vec::new(),
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));

    // The gone part's set: the void without the refusal — the gate never
    // runs, as 21513's null-host return precedes it.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Part(gone),
            vec![0],
            vec![b"00000000-0000-0000-0000-0000045800031".to_vec()],
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));

    // The gone part's get: the setting's own answer, corner 0's initial
    // texture — no host check exists to refuse.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(gone),
            vec![0],
            Vec::new(),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Text(
            Uuid::from_u128(GE_INIT0).to_string().into_bytes()
        )),
        "the gone part's get did not answer the setting"
    );

    // The same on a local id no live part carries: through the other owner
    // shape's resolution, the modify and the set both end silently.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_MODIFY_LAND,
            SceneOwner::Local(4242),
            vec![1, 3],
            Vec::new(),
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Local(4242),
            vec![0],
            Vec::new(),
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
}

/// The gate and the setter's fold on manual calls — the rules the recording
/// carries only through the scripts: the refusal is the `ValueDelayed` shape
/// with the cut, prefixed shout and no pause (`sleep_ms` 0, the 15 ms chat
/// throttle not modelled, scene.rs 343-360); the admitted set stores and the
/// get reads back; the parsed zero maps to the corner's default; the named
/// item resolves through the inventory; the missing name stores nothing; and
/// the corners clamp on both sides.
#[test]
fn the_gate_and_the_setter_fold_on_manual_calls() {
    let lord = Uuid::from_u128(GE_PART_OWNER);
    let stranger = Uuid::from_u128(GE_PART_DENIED);
    let frame = ground_edits_frame(
        vec![
            ground_edits_part(lord, Uuid::from_u128(GE_LORD), None, true),
            ground_edits_part(stranger, Uuid::from_u128(GE_STRANGER), None, true),
        ],
        false,
        ground_edits_init_textures(),
        None,
        false,
    );
    let set0 = Uuid::from_u128(GE_SET0).to_string();

    // The stranger: the refusal, the void's value and no pause.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Part(stranger),
            vec![0],
            vec![set0.as_bytes().to_vec()],
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 0,
            shout: Some(GE_REFUSAL.to_owned()),
        },
        "the stranger's set is not the pin's refusal"
    );

    // The refusal wrote nothing: corner 0 still answers the initial.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(stranger),
            vec![0],
            Vec::new(),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Text(
            Uuid::from_u128(GE_INIT0).to_string().into_bytes()
        )),
        "the refused set wrote the corner"
    );

    // The owner's set lands on its own corner: corner 0 holds SET0 while
    // corner 3 still answers its initial — a handler that wrote every corner
    // fails here, and so does a get that read corner 99 unclamped.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![0],
            vec![set0.as_bytes().to_vec()],
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![99],
            Vec::new(),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Text(
            Uuid::from_u128(GE_INIT3).to_string().into_bytes()
        )),
        "corner 99 did not clamp onto corner 3"
    );
    // The set's clamp: corner 7 lands on corner 3, as SET4, and the get's
    // lower clamp reads corner 0 — which holds the set above, not the
    // initial.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![7],
            vec![Uuid::from_u128(GE_SET4).to_string().as_bytes().to_vec()],
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![3],
            Vec::new(),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Text(
            Uuid::from_u128(GE_SET4).to_string().into_bytes()
        )),
        "the corner-7 set did not clamp onto corner 3"
    );
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![-1],
            Vec::new(),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Text(set0.as_bytes().to_vec())),
        "corner -1 did not clamp onto corner 0, which holds the set above"
    );

    // The parsed zero: the setter's own map to the corner's default
    // (RegionSettings.cs 238), read back as the default's text.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![1],
            vec![b"00000000-0000-0000-0000-000000000000".to_vec()],
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![1],
            Vec::new(),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Text(
            // The pin's own corner-1 default, `DEFAULT_TERRAIN_TEXTURE_2`
            // (`RegionSettings.cs` 110), hardcoded so this assertion fails
            // independently of `DEFAULT_TEXTURES`: the recording's `set_zero`
            // and `settings.rs`'s writer test pin corner 0, and nothing else
            // pins corner 1, so the literal-not-constant discipline the writer
            // test uses for corner 0 is what lets this one diverge and fail.
            b"abb783e6-3e93-26c0-248a-247666855da3".to_vec()
        )),
        "the parsed zero did not store the corner's default"
    );

    // The named item: the inventory fallback resolves the name under
    // AssetType.Texture to the item's asset, and the corner reads it back.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![2],
            vec![GE_NAMED_TEXTURE.as_bytes().to_vec()],
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![2],
            Vec::new(),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Text(
            Uuid::from_u128(GE_NAMED_ASSET).to_string().into_bytes()
        )),
        "the named item did not resolve to its asset"
    );

    // The missing name: the set plants a notecard carrying this exact name,
    // so the resolve's type conjunct is observable — the pin skips the
    // notecard and returns silently, and the corner keeps the value the
    // clamped set above left on it; a handler that dropped the conjunct
    // resolves the notecard and writes its asset here, and one that wrote
    // the zero or the default on a true miss answers other text.
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![3],
            vec![GE_MISSING_TEXTURE.as_bytes().to_vec()],
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![3],
            Vec::new(),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Text(
            Uuid::from_u128(GE_SET4).to_string().into_bytes()
        )),
        "the missing name wrote the corner"
    );
}

/// The argument-less calls the generated arms cannot produce are refused as
/// internal mismatches, on all three functions: the `Failed` answer stops
/// the script the way the pin's internal refusals do, and names the function.
#[test]
fn an_argument_less_call_is_refused() {
    let lord = Uuid::from_u128(GE_PART_OWNER);
    let frame = ground_edits_frame(
        vec![ground_edits_part(
            lord,
            Uuid::from_u128(GE_LORD),
            None,
            true,
        )],
        false,
        ground_edits_init_textures(),
        None,
        false,
    );
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_MODIFY_LAND,
            SceneOwner::Part(lord),
            Vec::new(),
            Vec::new(),
        ),
    );
    assert!(
        matches!(&answer, SceneAnswer::Failed(text) if text.contains("llModifyLand")),
        "the argument-less modify was not refused: {answer:?}"
    );
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_SET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            vec![0],
            Vec::new(),
        ),
    );
    assert!(
        matches!(&answer, SceneAnswer::Failed(text) if text.contains("llSetGroundTexture")),
        "the argument-less set was not refused: {answer:?}"
    );
    let answer = ground_edits_call(
        &frame,
        ground_edits_scene_call(
            SCENE_GET_GROUND_TEXTURE,
            SceneOwner::Part(lord),
            Vec::new(),
            Vec::new(),
        ),
    );
    assert!(
        matches!(&answer, SceneAnswer::Failed(text) if text.contains("llGetGroundTexture")),
        "the argument-less get was not refused: {answer:?}"
    );
}

/// The queue's own boundary — `script.modify-land-brushes`, the cap the
/// recording cannot carry: the pin has no queue (`llModifyLand` runs
/// `ModifyTerrain` to completion on the script's own thread, the limits
/// row), and the real path never fills Ferroan's — the loop drains right
/// after every answered request and one call is in flight per thread, so
/// a single answered call leaves at most one brush waiting. The probe
/// pushes 20 brushes through the handler's own cap path and the answer
/// carries the queue's shape: 16 wait and 4 are refused, and the counter's
/// exact delta of 4 is the report's proof — a cap that held fewer, refused
/// nothing or stopped reporting changes it. The map then proves the shape
/// end to end: the first queued brush paints its place and the four past
/// the cap never reach the heightmap. Places 1-15 stand at the fill too,
/// but by the pin's own cooldown — the 20 ms silent drop (1369-1370) that
/// the recording's spaced brushes each prove paints — so the cap's two
/// claims are the counts and the counter, and the map reads: place 0
/// painted, places 16-19 never did.
#[test]
fn the_brush_cap_refuses_past_sixteen_and_reports() {
    let _limits = crate::parcels::limits_lock();
    // The allow section's admission without its part: the parcel carries
    // `AllowTerraform`, the only admission the brush owner has, and the
    // baked baseline the estate clamp reads. No part is needed — the probe
    // posts brushes the handler's shape would post, with the owner the
    // admission fold reads.
    let frame = ground_edits_frame(
        Vec::new(),
        true,
        crate::terrain_handshake::TerrainSettings::default().textures,
        Some(terrain_map()),
        true,
    );
    // The probe's twenty places, 8 m apart on the north line: the 4.0 m
    // brush's footprint never reaches the next place, so every read below
    // names exactly one brush.
    let place = |index: usize| (32.0 + index as f32 * 8.0, 128.0);
    let read = |index: usize| {
        let (x, y) = place(index);
        frame.ground(x, y).unwrap().blocking_wait().unwrap()
    };
    let before = crate::parcels::limit_hits(ferroan_diag::SCRIPT_MODIFY_LAND_BRUSHES, "refuse");
    let baseline: Vec<f32> = (0..20).map(&read).collect();
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptBrushProbe {
            owner: Uuid::from_u128(GE_STRANGER),
            pushes: 20,
            reply: tx,
        })
        .expect("the frame is running");
    let (queued, refused) = rx
        .recv_timeout(GROUND_EDITS_WAIT)
        .expect("the frame did not answer the probe");
    assert_eq!(
        (queued, refused),
        (16, 4),
        "the cap did not hold sixteen brushes and refuse the rest"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::SCRIPT_MODIFY_LAND_BRUSHES, "refuse") - before,
        4,
        "the four refusals did not each report the bound"
    );
    // The drain ran before the loop answered the next request, so these
    // reads see the map the queued brushes left.
    assert!(
        read(0) > baseline[0],
        "the first queued brush did not reach the heightmap: the fill was {}",
        baseline[0]
    );
    for (index, want) in baseline.iter().enumerate().skip(16) {
        assert_eq!(
            read(index),
            *want,
            "the brush past the cap reached the heightmap at place {index}"
        );
    }
}

/// Q458's live clause on the Ferroan side: the script's brush reaches an
/// open viewer as its `LayerData` patches, through the frame's own terrain
/// feed — the drain hook's paint tainting the map, the check's walk finding
/// the patches and the viewer's feed carrying them, the same fold Q624's
/// viewer-packet test proves from the packet side. The script here is the
/// pin's raise at brush 3 — the module's size>2 arm, the 4.0 m brush — at
/// the Q624 test's own center, over the estate owner's parcel: the estate
/// override admits the part's owner whatever the flags say.
#[test]
fn a_script_brush_reaches_the_open_viewer_as_its_layer_patches() {
    let estate = Uuid::from_u128(0x458_00A1);
    let part_uuid = Uuid::from_u128(0x458_00A2);
    let item = 0x458_00A3u128;
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .unwrap();
    let mut part = crate::xml::blank_part();
    part.uuid = part_uuid;
    part.owner_id = estate;
    part.group_position = [128.0, 128.0, 20.0];
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    let frame = TerrainFrame::with_object_settings(
        Some(Heightmap::from_cells(256, 256, vec![21.0; 256 * 256])),
        Some(crate::parcels::test_parcel_cover(estate, 0)),
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .unwrap();
    let (_local_id, feed, _seeds) = attach(&frame, estate);
    let script = "default {\n    state_entry()\n    {\n        llModifyLand(1, 3);\n        llSay(0, \"brushed\");\n    }\n}\n";
    let (_answer, run) = start_ground_edits_script(&frame, part_uuid, item, script);
    assert_eq!(run.len(), 1, "the script did not say its one line");
    assert_eq!(String::from_utf8_lossy(&run[0].message), "brushed");
    wait_frames(&frame, 5);
    let layers = feed.take_terrain_patches(usize::MAX);
    assert_eq!(
        layers.len(),
        4,
        "the script brush's four patches, as the viewer packet's brush makes"
    );
    for layer in &layers {
        // The layer type the pin computes for a region map
        // (`LLClientView.cs` 1800-1801: `Land`, not `LandExtended`).
        assert_eq!(layer.kind, 0x4c);
        assert!(!layer.data.is_empty(), "the patch carries a body");
    }
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn ground_edits_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
