// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q477's object-animation recording against the pin:
//! `fixtures/script-oracle/object-animation.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the
//! entry the production region start runs and the entry the bridge's part
//! owner serves (D39).
//!
//! The recording holds two sections, one script each: the inventory
//! section's cases — the empty read, the duplicate start the pin refuses,
//! the case-folding stop, the start that lands in the freed slot and the
//! order that shows it, the hex-named entry whose name parses as a
//! different key (a parse that succeeded answers without the name scan, so
//! the entry stands), the stops by the dashed and the simple uuid spelling,
//! the nil uuid, and the refusals over the emptied collection — and the
//! linkset section's cases, the script in the child answering its own list
//! with the root's seeded entry recorded before and after.
//!
//! The rules no recording can carry are tested beside the replays, on the
//! frame's own request channel, feed and rez path: the gone part's
//! null-host answers in both owner shapes, the rezzed script's own-part
//! owner, the animations-only word a landed start offers the viewers (and
//! the refusals' nothing), and the attachment's escalated word. The pin's
//! default-avatar fallback for an inventory miss is not carried (its data
//! is viewer-derived material AGENTS.md section 3 bars); the miss starts
//! nothing here, and docs/found/Q477.md records the divergence — the
//! recording's started names all resolve, so no recorded case depends on
//! it.
//!
//! `object-animation.lsl` and `object-animation-linkset.lsl` are the two
//! scripts, the two `*-cases.txt` the name and expression of every case;
//! the recording's own `script` lines tie each section to its script and
//! the said lines, and `object-animation.sha256` covers the recording.

use super::*;
use crate::entity_queue::{ANIMATIONS, FULL_UPDATE_WITH_ANIM};
use crate::objects::InventoryItem;
use crate::terse::ViewerUpdate;
use ferroan_scripting::{ListValue, RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const OBJ_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a frame answer or the say note.
const OBJ_WAIT: Duration = Duration::from_secs(30);

/// The recorded part ids and item ids of the replay (ObjectAnimation
/// `.cs`), distinct from every other set's.
const OBJ_INV_PART_UUID: u128 = 0x4770_0001;
const OBJ_LINK_ROOT_UUID: u128 = 0x4770_0002;
const OBJ_LINK_CHILD_UUID: u128 = 0x4770_0003;
const OBJ_AGENT: u128 = 0x4770_0021;
const OBJ_INV_ITEM: u128 = 0x4770_0011;
const OBJ_CHILD_ITEM: u128 = 0x4770_0013;

/// The owner every recorded part carries (Program.cs `Owner`).
const OBJ_OWNER: u128 = 0x2222;

/// The animation assets and the inventory items that carry them.
const OBJ_WALK_ASSET: u128 = 0x4770_00a1;
const OBJ_SIT_ASSET: u128 = 0x4770_00a2;
const OBJ_RUN_ASSET: u128 = 0x4770_00a3;
const OBJ_HOP_ASSET: u128 = 0x4770_00a4;
const OBJ_HEX_ASSET: u128 = 0x4770_00a5;
const OBJ_CHILD_SIT_ASSET: u128 = 0x4770_00a6;
const OBJ_CHILD_RUN_ASSET: u128 = 0x4770_00a7;
const OBJ_ROOT_WALK_ASSET: u128 = 0x4770_00a8;

const OBJ_WALK_ITEM: u128 = 0x4770_00b1;
const OBJ_SIT_ITEM: u128 = 0x4770_00b2;
const OBJ_RUN_ITEM: u128 = 0x4770_00b3;
const OBJ_HOP_ITEM: u128 = 0x4770_00b4;
const OBJ_HEX_ITEM: u128 = 0x4770_00b5;
const OBJ_CHILD_SIT_ITEM: u128 = 0x4770_00b6;
const OBJ_CHILD_RUN_ITEM: u128 = 0x4770_00b7;

/// The inventory item whose name is a uuid's simple spelling: the entry
/// plays under its own asset id while its name parses as a different key.
const OBJ_HEX_NAME: &str = "3c59f7fe9dc847f98aafa9dd1fbc3bef";

/// The root's seeded animation name (ObjectAnimation.cs `ObjRootWalkName`).
const OBJ_ROOT_WALK_NAME: &str = "Q477RootWalk";

/// `AssetType.Animation` — the item's asset type (libopenmetaverse
/// `Enums.cs`, "Animation" = 20), which the resolution compares against.
/// Hardcoded here rather than imported from the handler's constant: a
/// replay that built the item from the same constant would agree with a
/// wrong value while real inventory rows never resolve.
const OBJ_ASSET_TYPE_ANIMATION: i32 = 20;

/// `InventoryType.Animation` — the item's inventory type (= 19). The
/// resolution the recording pins reads the asset type and the name alone.
const OBJ_INV_TYPE_ANIMATION: i32 = 19;

/// `AssetType.Texture` — 0, the value the probe
/// (`tools/object-animation-oracle`) measures, which the wrong-type item
/// below carries: the name it holds resolves to nothing at the Animation
/// type, so the start is refused.
const OBJ_ASSET_TYPE_TEXTURE: i32 = 0;

/// The item whose name sits at another asset type: a start of its name is
/// the type half of the pin's filter refusing an item the name half matches.
const OBJ_WRONG_TYPE_ITEM: u128 = 0x4770_00b8;
const OBJ_WRONG_TYPE_ASSET: u128 = 0x4770_00a9;
const OBJ_WRONG_TYPE_NAME: &str = "Q477Type";

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_section(sections: &mut [ObjSection]) -> &mut ObjSection {
    sections
        .last_mut()
        .expect("an object-animation.txt line before any section")
}

/// One recorded section: its name, its said bytes in case order, the root's
/// names the linkset section records around its run, and the queue the run
/// left.
struct ObjSection {
    name: String,
    says: Vec<Vec<u8>>,
    root_before: Option<String>,
    root_after: Option<String>,
    queue: Option<usize>,
}

/// The recording and its four input files, every tie checked: the digest
/// over the recording, the pin, the engine, each section's script hash
/// against its own fixture script, and the shape — two sections in the
/// order the oracle runs them, one said line per case per section, an empty
/// queue, and the linkset's root-names reads around its run only.
struct ObjRecording {
    inventory_script: &'static str,
    inventory_cases: Vec<(String, String)>,
    linkset_script: &'static str,
    linkset_cases: Vec<(String, String)>,
    sections: Vec<ObjSection>,
}

impl ObjRecording {
    fn section(&self, name: &str) -> &ObjSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn parse_cases(text: &str) -> Vec<(String, String)> {
    let cases: Vec<(String, String)> = text
        .lines()
        .map(|line| {
            let (name, expr) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            (name.to_owned(), expr.to_owned())
        })
        .collect();
    assert!(!cases.is_empty(), "the case list is empty");
    cases
}

fn obj_recording() -> ObjRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/object-animation.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/object-animation.sha256");
    assert_eq!(
        obj_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let inventory_script =
        include_str!("../../../../../fixtures/script-oracle/object-animation.lsl");
    let inventory_hash = obj_sha256(inventory_script.as_bytes());
    let inventory_cases = parse_cases(include_str!(
        "../../../../../fixtures/script-oracle/object-animation-cases.txt"
    ));
    let linkset_script =
        include_str!("../../../../../fixtures/script-oracle/object-animation-linkset.lsl");
    let linkset_hash = obj_sha256(linkset_script.as_bytes());
    let linkset_cases = parse_cases(include_str!(
        "../../../../../fixtures/script-oracle/object-animation-linkset-cases.txt"
    ));

    let mut sections: Vec<ObjSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(OBJ_PIN),
                    "object-animation.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(
                    name == "inventory" || name == "linkset",
                    "the recording holds an unknown section {name}"
                );
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(ObjSection {
                    name: name.to_owned(),
                    says: Vec::new(),
                    root_before: None,
                    root_after: None,
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "object-animation.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                let section = current_section(&mut sections).name.clone();
                let want = if section == "inventory" {
                    &inventory_hash
                } else {
                    &linkset_hash
                };
                assert_eq!(
                    hash, want,
                    "the {} section is not the recording of its own script",
                    section
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("prim") => {
                // The part lines, two shapes: the inventory section's
                // `prim <uuid> owner <uuid>`, and the linkset section's
                // `prim root <uuid> owner <uuid>` and `prim child <uuid>
                // owner <uuid>`. The word after `prim` is the role only in
                // the linkset's two shapes; in the inventory's it is the
                // uuid, and a uuid is never `root` or `child`.
                let first = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no uuid"));
                let (want, what, uuid) = match first {
                    "root" => (
                        OBJ_LINK_ROOT_UUID,
                        "root",
                        words
                            .next()
                            .unwrap_or_else(|| panic!("a root prim line has no uuid")),
                    ),
                    "child" => (
                        OBJ_LINK_CHILD_UUID,
                        "child",
                        words
                            .next()
                            .unwrap_or_else(|| panic!("a child prim line has no uuid")),
                    ),
                    other => (OBJ_INV_PART_UUID, "prim", other),
                };
                assert_eq!(
                    uuid,
                    Uuid::from_u128(want).to_string(),
                    "the {} is not the recorded one",
                    what
                );
                assert_eq!(words.next(), Some("owner"), "a prim line has no owner word");
                let owner = Uuid::from_u128(OBJ_OWNER).to_string();
                assert_eq!(
                    words.next(),
                    Some(owner.as_str()),
                    "the {}'s owner is not the recorded one",
                    what
                );
                assert!(words.next().is_none(), "a prim line has extra words");
            }
            Some("root-names") => {
                let when = words
                    .next()
                    .unwrap_or_else(|| panic!("a root-names line has no before or after"));
                assert!(
                    when == "before" || when == "after",
                    "a root-names line is neither before nor after: {line}"
                );
                // The names are comma-joined and carry no spaces; the empty
                // dump is the empty text.
                let names: String = words.collect::<Vec<_>>().join(" ");
                let section = current_section(&mut sections);
                assert_eq!(
                    section.name, "linkset",
                    "a root-names read is recorded outside the linkset section"
                );
                if when == "before" {
                    assert!(
                        section.root_before.is_none(),
                        "the root's names are recorded before twice"
                    );
                    section.root_before = Some(names);
                } else {
                    assert!(
                        section.root_after.is_none(),
                        "the root's names are recorded after twice"
                    );
                    section.root_after = Some(names);
                }
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = hex_decode(words.next().expect("a said line has no hex"));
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
            _ => panic!("unknown line in object-animation.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        2,
        "the recording holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["inventory", "linkset"],
        "the recording's sections are not the two the oracle runs"
    );
    let counts = [inventory_cases.len(), linkset_cases.len()];
    for (index, section) in sections.iter().enumerate() {
        assert_eq!(
            section.says.len(),
            counts[index],
            "the {} section recorded {} says for {} cases",
            section.name,
            section.says.len(),
            counts[index]
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
    }
    let linkset = &sections[1];
    assert!(
        linkset.root_before.is_some() && linkset.root_after.is_some(),
        "the linkset section does not record the root's names around its run"
    );
    assert!(
        sections[0].root_before.is_none() && sections[0].root_after.is_none(),
        "a root-names read is recorded outside the linkset section"
    );
    ObjRecording {
        inventory_script,
        inventory_cases,
        linkset_script,
        linkset_cases,
        sections,
    }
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

fn obj_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
/// One stored part for the replay: a blank part with the given uuid, link
/// number, inventory items and seeded animation list.
fn obj_part(
    uuid: Uuid,
    link_num: i32,
    items: Vec<InventoryItem>,
    animations: Option<Vec<crate::ObjectAnimation>>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.link_num = link_num;
    part.items = items;
    part.animations = animations;
    part
}

/// The running LSL item of one replay.
fn obj_lsl_item(item: u128) -> InventoryItem {
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    row
}

/// One animation item of a replay: the name the by-name cases start and the
/// asset id the recording's uuid cases stop by, at the pinned ids.
fn obj_anim_item(item: u128, asset: u128, name: &str) -> InventoryItem {
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = OBJ_INV_TYPE_ANIMATION;
    row.asset_type = OBJ_ASSET_TYPE_ANIMATION;
    row.name = name.to_owned();
    row.asset_id = Uuid::from_u128(asset);
    row
}

/// The inventory section's part: the five animation items and the script.
fn obj_inventory_items() -> Vec<InventoryItem> {
    vec![
        obj_anim_item(OBJ_WALK_ITEM, OBJ_WALK_ASSET, "Q477Walk"),
        obj_anim_item(OBJ_SIT_ITEM, OBJ_SIT_ASSET, "Q477Sit"),
        obj_anim_item(OBJ_RUN_ITEM, OBJ_RUN_ASSET, "Q477Run"),
        obj_anim_item(OBJ_HOP_ITEM, OBJ_HOP_ASSET, "Q477Hop"),
        obj_anim_item(OBJ_HEX_ITEM, OBJ_HEX_ASSET, OBJ_HEX_NAME),
        obj_lsl_item(OBJ_INV_ITEM),
    ]
}

/// The linkset section's child: its two animation items and the script.
fn obj_child_items() -> Vec<InventoryItem> {
    vec![
        obj_anim_item(OBJ_CHILD_SIT_ITEM, OBJ_CHILD_SIT_ASSET, "Q477ChildSit"),
        obj_anim_item(OBJ_CHILD_RUN_ITEM, OBJ_CHILD_RUN_ASSET, "Q477ChildRun"),
        obj_lsl_item(OBJ_CHILD_ITEM),
    ]
}

/// A frame holding one group with the given parts.
fn obj_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
    )
    .expect("the frame builds")
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes (the scale replay's own shape — the production path
/// the bridge's part owner serves).
fn start_obj_script(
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
        .expect("the frame is running")
        .blocking_wait()
        .expect("the region start answered");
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
    let notes = match rx.recv_timeout(OBJ_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// One scene call on the frame's request channel — the bridge's own shape —
/// and the answer the frame's loop gave (the scale replay's own helper).
fn call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(OBJ_WAIT).expect("the frame did not answer")
}

/// One start or stop call's arguments.
fn text_call(func: i32, owner: SceneOwner, text: &str) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner,
        item: None,
        args: SceneArgs {
            texts: vec![text.as_bytes().to_vec()],
            ..SceneArgs::default()
        },
    }
}

/// The replay's read of one part's animation names: the stored scene's own
/// read, after the run's writes landed. The frame loop revises no animation
/// state, so the direct read the tests beside the replays already make of
/// the stored scene is the settled state.
fn read_names(frame: &TerrainFrame, uuid: Uuid) -> Vec<String> {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .objects
        .object_animation_names(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
}

/// Every said line against the recording, byte for byte, each one named by
/// its case (the scale replay's own compare).
fn assert_says(what: &str, cases: &[(String, String)], got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    assert_eq!(
        got.len(),
        cases.len(),
        "the {what} section's says do not line up with the case list"
    );
    for (((name, _expr), say), want) in cases.iter().zip(got).zip(recorded) {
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

/// The viewer the delivery tests attach: the material test's rooted shape —
/// attach, handshake, login and reuse — so the presence is a logged-in
/// viewer and the frame's viewer order carries it.
fn obj_viewer(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame
        .attach(agent, link)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the attach answered");
    seeds.store(true, Ordering::Release);
    frame
        .handshake_reply(agent, 0x7)
        .expect("the handshake answered");
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
    reuse(frame, agent);
    wait_frames(frame, 2);
    feed
}

// ── The replays ─────────────────────────────────────────────────────────────

/// The inventory section: the prim's own list through the whole sequence —
/// the duplicate start, the case fold, the freed slot's reuse, the hex name
/// that parses as a different key and the scan it skips, both uuid
/// spellings, the nil key, and the refusals over the emptied collection. A
/// handler that appended instead of reusing the freed slot, scanned after a
/// successful parse, folded case wrongly, or answered the empty list for a
/// part that plays something, fails here by case name.
#[test]
fn the_inventory_section_matches_the_phlox_recording() {
    let recording = obj_recording();
    let section = recording.section("inventory");
    let uuid = Uuid::from_u128(OBJ_INV_PART_UUID);
    let frame = obj_frame(vec![obj_part(uuid, 1, obj_inventory_items(), None)]);
    let (says, notes) = start_obj_script(&frame, uuid, OBJ_INV_ITEM, recording.inventory_script);
    assert_says(
        "inventory",
        &recording.inventory_cases,
        &says,
        &section.says,
    );
    assert_says(
        "inventory sink",
        &recording.inventory_cases,
        &notes,
        &section.says,
    );
    // The final state, read back through the stored scene: the last case's
    // answer already says the empty list, and the materialized part agrees.
    assert_eq!(read_names(&frame, uuid), Vec::<String>::new());
}

/// The linkset section: the script's part is the child, and the pin's
/// `m_host` is the part itself — the child answers its own list, and the
/// root's seeded entry is recorded before and after the run. An owner that
/// resolved to the root, a write that hit the group, or a name scan that
/// reached across the linkset fails here.
#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let recording = obj_recording();
    let section = recording.section("linkset");
    let root_uuid = Uuid::from_u128(OBJ_LINK_ROOT_UUID);
    let child_uuid = Uuid::from_u128(OBJ_LINK_CHILD_UUID);
    let root = obj_part(
        root_uuid,
        1,
        vec![],
        Some(vec![crate::ObjectAnimation {
            id: Uuid::from_u128(OBJ_ROOT_WALK_ASSET),
            name: OBJ_ROOT_WALK_NAME.to_owned(),
            sequence: 41,
        }]),
    );
    let child = obj_part(child_uuid, 2, obj_child_items(), None);
    let frame = obj_frame(vec![root, child]);
    // The root's seeded entry reads as the recording's `root-names before`
    // line: the fixture and the recording agree before the run starts.
    let want_before = section
        .root_before
        .as_deref()
        .expect("the linkset section records the root's names before the run");
    let before = read_names(&frame, root_uuid);
    assert_eq!(
        before,
        names_text(want_before),
        "the root's names before the run are not the recording's"
    );

    let (says, notes) =
        start_obj_script(&frame, child_uuid, OBJ_CHILD_ITEM, recording.linkset_script);
    assert_says("linkset", &recording.linkset_cases, &says, &section.says);
    assert_says(
        "linkset sink",
        &recording.linkset_cases,
        &notes,
        &section.says,
    );

    let want_after = section
        .root_after
        .as_deref()
        .expect("the linkset section records the root's names after the run");
    let after = read_names(&frame, root_uuid);
    assert_eq!(
        after,
        names_text(want_after),
        "the root's names after the run are not the recording's"
    );
    // The child's final list, read back through the stored scene: the last
    // case's answer already says it, and the materialized part agrees.
    assert_eq!(
        read_names(&frame, child_uuid),
        vec!["Q477ChildRun".to_owned()]
    );
}

/// The recording's comma-joined name text as the read answers it.
fn names_text(names: &str) -> Vec<String> {
    if names.is_empty() {
        Vec::new()
    } else {
        names.split(',').map(|name| name.to_owned()).collect()
    }
}

/// The pin's null-host rule (D181) that no recording can carry: a scene call
/// whose part is gone — the owner names no live part, in either owner shape —
/// answers what the pin's null host answers (`LSLSystemAPI.cs` 16987-16990,
/// 17001, 17012): the read the empty list and the writes nothing. The live
/// part beside it carries the seed and the inventory the gone part's calls
/// name, so a handler that resolved the gone owner to the live part fails
/// both the read and the write compares.
#[test]
fn a_gone_part_answers_the_pins_null_host() {
    let live = Uuid::from_u128(OBJ_INV_PART_UUID);
    let gone = Uuid::from_u128(OBJ_LINK_ROOT_UUID);
    let frame = obj_frame(vec![obj_part(
        live,
        1,
        obj_inventory_items(),
        Some(vec![crate::ObjectAnimation {
            id: Uuid::from_u128(OBJ_SIT_ASSET),
            name: "Q477Sit".to_owned(),
            sequence: 41,
        }]),
    )]);

    // The read on a UUID no part carries: the null host's empty list, through
    // both owner shapes.
    for owner in [SceneOwner::Part(gone), SceneOwner::Local(4242)] {
        let answer = call(
            &frame,
            SceneCall {
                func: SCENE_GET_OBJECT_ANIMATION_NAMES,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item: None,
                args: SceneArgs::default(),
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::List(Vec::new())),
            "the gone part's read is not the pin's null host"
        );
    }

    // The start on the gone UUID: the null host's nothing, and the live
    // part's own list untouched — the name resolves against the live part's
    // inventory, and a misresolved owner would add it.
    let answer = call(
        &frame,
        text_call(
            SCENE_START_OBJECT_ANIMATION,
            SceneOwner::Part(gone),
            "Q477Walk",
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone part's start is not the pin's null host"
    );
    assert_eq!(
        read_names(&frame, live),
        vec!["Q477Sit".to_owned()],
        "the gone part's start touched the live part"
    );

    // The stop on the gone UUID: the same nothing, and the seed stands — a
    // misresolved owner would remove it.
    let answer = call(
        &frame,
        text_call(
            SCENE_STOP_OBJECT_ANIMATION,
            SceneOwner::Part(gone),
            "Q477Sit",
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone part's stop is not the pin's null host"
    );
    assert_eq!(
        read_names(&frame, live),
        vec!["Q477Sit".to_owned()],
        "the gone part's stop touched the live part"
    );
}

/// The rezzed script's scene context (D181): the thread's `Command::Rez`
/// runs the script's drive under `SceneOwner::Local(routing.object)` — the
/// part's local id — and the recording cannot carry the path (the oracle
/// rezzes through the region's own entry). This drives the frame's rez path
/// on the linkset's child: the start lands on the child's own list, the
/// stop on the same, and the root's seeded entry stands. Each run drives
/// one scene call and says a marker — the rez path keeps the first chat as
/// the run's say, and the write is proven by the frame's own reads.
#[test]
fn a_rezzed_script_answers_its_own_part() {
    let root_uuid = Uuid::from_u128(OBJ_LINK_ROOT_UUID);
    let child_uuid = Uuid::from_u128(OBJ_LINK_CHILD_UUID);
    let frame = obj_frame(vec![
        obj_part(
            root_uuid,
            1,
            vec![],
            Some(vec![crate::ObjectAnimation {
                id: Uuid::from_u128(OBJ_ROOT_WALK_ASSET),
                name: OBJ_ROOT_WALK_NAME.to_owned(),
                sequence: 41,
            }]),
        ),
        obj_part(child_uuid, 2, obj_child_items(), None),
    ]);
    let child_local = frame
        .objects
        .local_id_of_uuid(child_uuid)
        .expect("the frame holds the child");
    let start_source = b"default\n\
        {\n\
            state_entry()\n\
            {\n\
                llStartObjectAnimation(\"Q477ChildSit\");\n\
                llSay(0, \"started\");\n\
            }\n\
        }\n";
    let stop_source = b"default\n\
        {\n\
            state_entry()\n\
            {\n\
                llStopObjectAnimation(\"Q477ChildSit\");\n\
                llSay(0, \"stopped\");\n\
            }\n\
        }\n";
    let routing = RezRouting {
        object: u64::from(child_local),
        flags: 0,
        layout: shipped_layout(),
    };
    match frame
        .rez_script(21, start_source, true, routing.clone())
        .unwrap()
        .blocking_wait()
        .unwrap()
    {
        Ok(_) => {}
        Err(error) => panic!("the start rez did not run: {error:?}"),
    }
    assert_eq!(
        read_names(&frame, child_uuid),
        vec!["Q477ChildSit".to_owned()],
        "the rezzed script's start did not land on its own part"
    );
    match frame
        .rez_script(22, stop_source, true, routing)
        .unwrap()
        .blocking_wait()
        .unwrap()
    {
        Ok(_) => {}
        Err(error) => panic!("the stop rez did not run: {error:?}"),
    }
    assert_eq!(
        read_names(&frame, child_uuid),
        Vec::<String>::new(),
        "the rezzed script's stop did not land on its own part"
    );
    assert_eq!(
        read_names(&frame, root_uuid),
        vec![OBJ_ROOT_WALK_NAME.to_owned()],
        "the child's rez runs touched the root"
    );
}

/// The wire half of a landed start (Q477, `ScheduleUpdate`'s word): the
/// viewer's feed takes the part with the animations-only word, the dequeue
/// reserves `24 + 20 * count` (the collection read, even though the blank
/// root's mesh-flags gate skips the packet), and no entity update rides. A
/// handler that offered the full word, or offered nothing, fails here.
#[test]
fn an_animation_start_offers_the_viewers_the_animations_word() {
    let live = Uuid::from_u128(OBJ_INV_PART_UUID);
    let frame = obj_frame(vec![obj_part(live, 1, obj_inventory_items(), None)]);
    let feed = obj_viewer(&frame, Uuid::from_u128(OBJ_AGENT));
    // Whatever the arrival queued drains first, so the write's word is the
    // only update the feed holds afterwards.
    while feed.take_update().is_some() {}
    let answer = call(
        &frame,
        text_call(
            SCENE_START_OBJECT_ANIMATION,
            SceneOwner::Part(live),
            "Q477Walk",
        ),
    );
    assert!(matches!(answer, SceneAnswer::Value(SceneValue::Void)));
    // The dequeue with the viewer's animation support on: the reservation
    // reads the part's collection, and the blank root's mesh-flags gate
    // skips the packet (`LLClientView.cs` 5196-5203, 5698-5700).
    let Some(ViewerUpdate::Full {
        queued,
        part,
        animations,
        animation_count,
        ..
    }) = feed.take_update_for_viewer(true, false)
    else {
        panic!("the start offered no update to the viewer");
    };
    assert_eq!(part.uuid, live, "the start offered another part");
    assert_eq!(
        queued.flags, ANIMATIONS,
        "the start's word is not the animations-only word"
    );
    assert_eq!(
        animation_count,
        Some(1),
        "the dequeue did not reserve the one animation"
    );
    assert_eq!(
        animations, None,
        "the packet rode a root without the mesh-flags entry"
    );
    assert!(
        !feed.has_updates(),
        "the start offered the viewer more than the one word"
    );
}

/// The wire half of a stop that lands on the last animation (Q477): the
/// pin's `RemoveAnimation` empties the dictionaries and leaves them
/// non-null (`SceneObjectPart.cs` 6042-6076), so `ScheduleUpdate` still
/// schedules — it strips the animations bit only for a null collection
/// (3471-3482) — and the dequeue still reads the emptied collection: the
/// word stays the animations-only word, the reservation count is 0 rather
/// than None, and on a root with the mesh-flags entry the emptied list
/// itself rides the word (`LLClientView.cs` 5196-5203, 5698-5700, where
/// `GetAnimations` answers 0 for the empty dictionary, 6096-6115). A
/// handler that offered nothing after the stop, or a dequeue that treated
/// the emptied collection as no collection, fails here. The region drain's
/// `the_emptied_collection_still_charges_the_reservation_and_sends_the_zero_count_packet`
/// takes this exact payload to the wire.
#[test]
fn stopping_the_last_animation_offers_the_word_with_the_emptied_collection() {
    let live = Uuid::from_u128(OBJ_INV_PART_UUID);
    let mut part = obj_part(
        live,
        1,
        obj_inventory_items(),
        Some(vec![crate::ObjectAnimation {
            id: Uuid::from_u128(OBJ_WALK_ASSET),
            name: "Q477Walk".to_owned(),
            sequence: 1,
        }]),
    );
    // A root with the mesh-flags entry, the shape the stored-arrival
    // fixture carries, so the dequeue's packet gate reads the collection.
    part.shape.extra_params = vec![1, 0x70, 0, 4, 0, 0, 0, 1, 0, 0, 0];
    let frame = obj_frame(vec![part]);
    let feed = obj_viewer(&frame, Uuid::from_u128(OBJ_AGENT));
    // Whatever the arrival queued drains first, so the stop's word is the
    // only update the feed holds afterwards.
    while feed.take_update().is_some() {}
    let answer = call(
        &frame,
        text_call(
            SCENE_STOP_OBJECT_ANIMATION,
            SceneOwner::Part(live),
            "Q477Walk",
        ),
    );
    assert!(matches!(answer, SceneAnswer::Value(SceneValue::Void)));
    assert!(
        read_names(&frame, live).is_empty(),
        "the stop left the entry playing"
    );
    // The dequeue with the viewer's animation support on: the reservation
    // reads the emptied collection as a zero count, and the mesh-flags
    // entry lets the emptied list ride the word.
    let Some(ViewerUpdate::Full {
        queued,
        part: offered,
        animations,
        animation_count,
        ..
    }) = feed.take_update_for_viewer(true, false)
    else {
        panic!("the stop offered no update to the viewer");
    };
    assert_eq!(offered.uuid, live, "the stop offered another part");
    assert_eq!(
        queued.flags, ANIMATIONS,
        "the stop's word is not the animations-only word"
    );
    assert_eq!(
        animation_count,
        Some(0),
        "the dequeue did not read the emptied collection as a zero count"
    );
    assert_eq!(
        animations.as_deref(),
        Some(&[][..]),
        "the emptied collection did not ride the word on a mesh-flags root"
    );
    assert!(
        !feed.has_updates(),
        "the stop offered the viewer more than the one word"
    );
}

/// The refusals' nothing: a start whose name the inventory does not resolve
/// and a stop of a name not playing offer no update at all — the pin's
/// `AddAnimation` and `RemoveAnimation` answer false without scheduling, so
/// the feed holds nothing after them.
#[test]
fn a_refused_start_or_stop_offers_nothing() {
    let live = Uuid::from_u128(OBJ_INV_PART_UUID);
    let frame = obj_frame(vec![obj_part(live, 1, obj_inventory_items(), None)]);
    let feed = obj_viewer(&frame, Uuid::from_u128(OBJ_AGENT));
    while feed.take_update().is_some() {}
    for (func, text) in [
        (SCENE_START_OBJECT_ANIMATION, "Q477Nope"),
        // The resolution is the pin's ordinal one (`GetInventoryItem`'s
        // `StringComparison.Ordinal`): a name that differs from the item
        // only in case resolves to nothing and the start is refused, where
        // a folded resolution would play `Q477Walk`. The recording cannot
        // carry a miss start — the harness holds no avataranimations.xml,
        // so the pin's fallback would fault the run — and this is the miss
        // the pin's own chain takes to its refusal.
        (SCENE_START_OBJECT_ANIMATION, "q477walk"),
        (SCENE_STOP_OBJECT_ANIMATION, "Q477Nope"),
        (SCENE_STOP_OBJECT_ANIMATION, "   "),
        (SCENE_STOP_OBJECT_ANIMATION, "not-a-uuid"),
    ] {
        let answer = call(&frame, text_call(func, SceneOwner::Part(live), text));
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the refusal {func} {text} is not the pin's void"
        );
        assert!(
            feed.take_update().is_none(),
            "the refusal {func} {text} offered the viewer an update"
        );
    }
    assert!(!feed.has_updates());
    assert_eq!(
        read_names(&frame, live),
        Vec::<String>::new(),
        "a refusal touched the part's list"
    );
}

/// The asset-type half of the pin's filter (`GetInventoryItem`,
/// `SceneObjectPartInventory.cs` 1174-1188: `item.Type == type &&
/// name.Equals(item.Name, StringComparison.Ordinal)`, the type being the
/// `AssetType.Animation` `llStartObjectAnimation` passes): an item that
/// carries the name at another asset type is not an animation, the start
/// resolves to nothing and is refused. Every item the recording and the
/// oracle plant is at the Animation type, so no recorded case can tell a
/// type-blind filter apart — this is the case that does, and the wrong type
/// is the probe's measured `AssetType.Texture`.
#[test]
fn a_start_of_a_name_at_another_asset_type_is_refused() {
    let live = Uuid::from_u128(OBJ_INV_PART_UUID);
    let mut items = obj_inventory_items();
    let mut wrong = obj_anim_item(
        OBJ_WRONG_TYPE_ITEM,
        OBJ_WRONG_TYPE_ASSET,
        OBJ_WRONG_TYPE_NAME,
    );
    wrong.asset_type = OBJ_ASSET_TYPE_TEXTURE;
    items.push(wrong);
    let frame = obj_frame(vec![obj_part(live, 1, items, None)]);
    let feed = obj_viewer(&frame, Uuid::from_u128(OBJ_AGENT));
    while feed.take_update().is_some() {}
    let answer = call(
        &frame,
        text_call(
            SCENE_START_OBJECT_ANIMATION,
            SceneOwner::Part(live),
            OBJ_WRONG_TYPE_NAME,
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the wrong-type start is not the pin's void"
    );
    assert!(
        feed.take_update().is_none(),
        "the wrong-type start offered the viewer an update"
    );
    assert!(!feed.has_updates());
    assert_eq!(
        read_names(&frame, live),
        Vec::<String>::new(),
        "the wrong-type start touched the part's list"
    );
}

/// The attachment's escalation (`SceneObjectPart.cs` 3492-3496): a group
/// the pin treats as an attachment takes `FullUpdatewithAnim`, the word the
/// frame's attachment offer already carries. The animations-only word stays
/// for every other group.
#[test]
fn an_attachment_escalates_the_word_to_the_full_anim_word() {
    let live = Uuid::from_u128(OBJ_INV_PART_UUID);
    let frame = obj_frame(vec![obj_part(live, 1, obj_inventory_items(), None)]);
    let local = frame
        .objects
        .local_id_of_uuid(live)
        .expect("the frame holds the part");
    frame.objects.set_attachment(local, 1);
    let feed = obj_viewer(&frame, Uuid::from_u128(OBJ_AGENT));
    while feed.take_update().is_some() {}
    let answer = call(
        &frame,
        text_call(
            SCENE_START_OBJECT_ANIMATION,
            SceneOwner::Part(live),
            "Q477Walk",
        ),
    );
    assert!(matches!(answer, SceneAnswer::Value(SceneValue::Void)));
    let Some(ViewerUpdate::Full { queued, part, .. }) = feed.take_update() else {
        panic!("the attachment's start offered no update to the viewer");
    };
    assert_eq!(
        part.uuid, live,
        "the attachment's start offered another part"
    );
    assert_eq!(
        queued.flags, FULL_UPDATE_WITH_ANIM,
        "the attachment's word is not the escalated one"
    );
    assert!(
        !feed.has_updates(),
        "the attachment's start offered more than the one word"
    );
}

/// The list answer's shape through the bridge: the names ride as text list
/// elements, in the dictionary's enumeration order — the shape
/// `llGetObjectAnimationNames` answers (`LSLSystemAPI.cs` 16985-16993) and
/// the LSL list the replayed script's `llGetListLength` and
/// `llDumpList2String` read.
#[test]
fn the_names_read_answers_the_list_in_order() {
    let live = Uuid::from_u128(OBJ_INV_PART_UUID);
    let frame = obj_frame(vec![obj_part(live, 1, obj_inventory_items(), None)]);
    call(
        &frame,
        text_call(
            SCENE_START_OBJECT_ANIMATION,
            SceneOwner::Part(live),
            "Q477Walk",
        ),
    );
    call(
        &frame,
        text_call(
            SCENE_START_OBJECT_ANIMATION,
            SceneOwner::Part(live),
            "Q477Sit",
        ),
    );
    let answer = call(
        &frame,
        SceneCall {
            func: SCENE_GET_OBJECT_ANIMATION_NAMES,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs::default(),
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::List(vec![
            ListValue::Text(b"Q477Walk".to_vec()),
            ListValue::Text(b"Q477Sit".to_vec()),
        ])),
        "the names read is not the ordered list"
    );
}
