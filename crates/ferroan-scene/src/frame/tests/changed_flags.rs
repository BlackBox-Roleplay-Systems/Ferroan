// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q848's `changed` flags on the frame-to-script channel, driven the way
//! `changed_replay` drives Q507's SCALE case: through the region-start path the
//! production region start runs, so the write is a real script's own call and
//! not a method this crate's test reaches into.
//!
//! Each section is one script whose `changed()` handler says the mask it is
//! handed and whose `state_entry` performs the write. The write therefore runs
//! the whole path — the engine's binding, the bridge, the frame's scene-call
//! dispatch arm, the production writer and `Scene::post_part_changed` — and the
//! mask that comes back is the one the pin's setter would have fired. The
//! start's own arrival change (1024, `PhloxExecutionScheduler.ArrivalChange`)
//! sits in every section's queue ahead of the write's, as `changed.txt` shows,
//! so a section expects the entry, `changed 1024`, then the write's mask.
//!
//! The last three sections write the other way: the edit is a viewer's
//! appearance packet and not a script call, so it goes through
//! [`TerrainFrame::prim_appearance`], the frame's inbound door and the post the
//! region's `SceneCall` arm queues (`ferroan-region/src/scene_call.rs`). That
//! door is the only one SHAPE's raiser has, and it lands on the same scene the
//! six sections above post on, so their three masks are witnessed on the same
//! channel and by the same handler.
//!
//! The last three sections write a third way: a viewer's drag, through
//! [`TerrainFrame::object_grab_update`], on a group whose script runs on one end
//! or the other. Those are Q859's row and not Q848's — one of the three owes
//! `Changed.POSITION` from the drag's own raiser, and the other two witness the
//! subscription mask that decides whether the drag is admitted at all — and
//! they sit here because a packet-door frame is the only place this crate can
//! drive a real script's `changed` handler end to end.
//!
//! **What these sections do and do not witness.** This crate holds no recording
//! of the flags below: the masks are the pin's `Changed` enum
//! (`SceneObjectPart.cs` 47-65 at Pin10 `7dbaf74dd6`) read off the setter each
//! write belongs to, and [`crate::changed`] cites that setter line by line. So
//! what a section proves is the wiring and the mask the frame posts, and the
//! values rest on the pin's code rather than on a run of it. A section owes a
//! count, and the count is met before its sink is settled and the stream
//! required to end there: a frame that posted on every call rather than on every
//! stored one would say one too many, and a loop that stopped at the count would
//! never read it. Both halves of that rule are witnessed on the viewer's door as
//! well as the script's: the texture section that stores nothing owes no
//! `changed` line at all.

use super::*;
use crate::AppearanceEdit;
use crate::objects::ObjectShape;
use crate::prim_appearance::shape_fields;
use ferroan_scripting::RegionNote;
use ferroan_types::{Color4, TextureEntry, TextureFaceSet};

/// The part and item ids of these sections.
const FLAG_ROOT_UUID: u128 = 0x0848_0001;
const FLAG_ITEM: u128 = 0x0848_0002;

/// The agent the viewer's appearance sections drive as, and the texture id the
/// texture section writes. Both sit in this row's own `0x0848_` block.
const FLAG_AGENT: u128 = 0x0848_0004;
const FLAG_WRITTEN_TEXTURE: u128 = 0x0848_0005;

/// The start's own changed mask, which every section carries ahead of the
/// write's (`changed.txt`'s second said line).
const ARRIVAL_MASK: &str = "changed 1024";

/// How many says every section owes: its own entry line, the start's arrival
/// mask and the write's.
const SAYS_PER_SECTION: usize = 3;

/// How many a section whose write stores nothing owes: its own entry line and
/// the start's arrival mask, and no `changed` line. The stream is then required
/// to end there, which is what makes the absence a witness rather than a gap.
const SAYS_PER_SECTION_WITHOUT_A_CHANGED: usize = 2;

/// One stored part holding the section's running LSL item.
fn flag_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(FLAG_ROOT_UUID);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(FLAG_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// The same part, owned by [`FLAG_AGENT`] and carrying the owner masks that
/// answer the pin's `CanEditObject`: the three viewer sections post an edit
/// through a gate a script's own write never reaches, and the gate reads the
/// owner, the owner mask's modify bit and the move bit that marks the linkset
/// unlocked (`src/object_permissions.rs`'s `object_mask` over
/// `LinksetPermissions::from_parts` in `src/client_flags.rs`).
/// `PERM_ALL_AND_EXPORT` is the mask a full-permission prim carries, and the
/// item's permissions stay at `blank_item`'s `ITEM_PERM`, which narrows nothing.
fn flag_part_owned() -> ObjectPart {
    let mut part = flag_part();
    part.owner_id = Uuid::from_u128(FLAG_AGENT);
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.base_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part
}

/// Every note the sink has already handed over, as `changed_replay`'s drain
/// reads them: a synchronous drive leaves its notes in the channel before its
/// reply, so a drain follows one that is complete.
fn drain_ready_notes(rx: &mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
    let mut says = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(batch) => says.extend(batch),
            RegionNote::Ran(_) => {}
            other => panic!("the sink got {other:?}"),
        }
    }
    says
}

/// How long a section's remaining says may take to arrive. The pin's
/// `ScriptSleep(200)` behind an entry write parks the session until the region
/// clock passes it, so a section is waited for rather than read at a fixed
/// point; `texture_replay`'s `start_tx_script` and `texture_animation_replay`'s
/// `start_ta_script` set the same 30 seconds for the same sleep.
const SECTION_WAIT: Duration = Duration::from_secs(30);

/// How long the sink must stay quiet once a section owes its says, and the
/// stream is then read for length. A count alone is not a proof of absence: a
/// frame that posted on every call rather than on every stored change queues
/// its extra changed event in the same drive as the first, and a loop that
/// stops at the count never reads it. The extra post is queued beside the one
/// it duplicates, so a window this long is well past it.
const SETTLE_WAIT: Duration = Duration::from_secs(5);

/// The frame and the section's sink: the region start every section runs,
/// whether its write is the script's own call or a viewer's appearance packet.
/// The part carries the section's running LSL item, so the start's arrival
/// change and the write's post both have a session to reach.
fn started_section(script: &str, part: ObjectPart) -> (TerrainFrame, mpsc::Receiver<RegionNote>) {
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .unwrap();

    let item = RegionScriptItem {
        item_id: Uuid::from_u128(FLAG_ITEM),
        part_id: Uuid::from_u128(FLAG_ROOT_UUID),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(item, script.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    (frame, rx)
}

/// The pump every section runs after its start: the script thread's handle, the
/// drain of whatever the start left queued and the clock set that resumes a
/// session parked on the pin's `ScriptSleep(200)`, then a wait for `at_least`
/// says. A write that ends in that sleep leaves its queued changed events riding
/// the resume drive, so the count — not the drain's readout — is what a compare
/// rests on.
fn pump_start(
    frame: &TerrainFrame,
    rx: &mpsc::Receiver<RegionNote>,
    at_least: usize,
) -> Vec<HostSay> {
    let thread = frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread");
    let mut all = drain_ready_notes(rx);
    let report = thread.set_region_clock(None).unwrap();
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    all.extend(drain_ready_notes(rx));
    await_says(rx, &mut all, at_least);
    all
}

/// Wait until `all` holds `expected` says, or the section's wait runs out.
fn await_says(rx: &mpsc::Receiver<RegionNote>, all: &mut Vec<HostSay>, expected: usize) {
    let deadline = Instant::now() + SECTION_WAIT;
    while all.len() < expected {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "the section said {} of {expected} says within {} seconds",
            all.len(),
            SECTION_WAIT.as_secs()
        );
        match rx.recv_timeout(left) {
            Ok(RegionNote::Says(batch)) => all.extend(batch),
            Ok(RegionNote::Ran(_)) => {}
            Ok(other) => panic!("the sink got {other:?}"),
            Err(error) => panic!("the section stopped after {} says: {error}", all.len()),
        }
    }
}

/// The count is met, so the sink is settled and the stream required to end
/// there: a write that posts when it stored nothing says one too many, and the
/// compare sees the extra line rather than a loop discarding it.
fn settle(rx: &mpsc::Receiver<RegionNote>, all: &mut Vec<HostSay>) {
    let settle = Instant::now() + SETTLE_WAIT;
    while let Ok(note) = rx.recv_timeout(settle.saturating_duration_since(Instant::now())) {
        match note {
            RegionNote::Says(batch) => all.extend(batch),
            RegionNote::Ran(_) => {}
            other => panic!("the sink got {other:?}"),
        }
    }
}

/// Run one section whose write is the script's own call and answer with its
/// whole say stream: the start's own lines, the pump for whatever the start left
/// queued, then a wait for the `expected` says the section owes.
fn run_section(script: &str, expected: usize) -> Vec<HostSay> {
    let (frame, rx) = started_section(script, flag_part());
    let mut all = pump_start(&frame, &rx, expected);
    settle(&rx, &mut all);
    assert_eq!(
        all.len(),
        expected,
        "the section said {} says and owes {expected}",
        all.len()
    );
    all
}

/// Run one section whose write is a viewer's appearance packet. The start runs
/// and is pumped to its own two says first, so the edit's mask cannot arrive
/// ahead of them; the agent then attaches and logs in, which is what gives the
/// pin's `CanEditObject` gate a presence to read, and the edit goes through
/// [`TerrainFrame::prim_appearance`] — the frame's inbound door, the one that
/// reaches `Scene::apply_appearances`, and the post the region's `SceneCall` arm
/// queues for a viewer's `ObjectShape`, `ObjectImage` or `ObjectExtraParams`.
/// The write lands on the scene the frame thread owns and posts through the same
/// `Scene::post_part_changed` the six sections above post through, into the same
/// handler.
fn run_appearance_section(
    script: &str,
    edit: impl FnOnce(u32, &ObjectShape) -> Vec<AppearanceEdit>,
    expected: usize,
) -> Vec<HostSay> {
    let (frame, rx) = started_section(script, flag_part_owned());
    let mut all = pump_start(&frame, &rx, expected - 1);
    let agent = Uuid::from_u128(FLAG_AGENT);
    attach(&frame, agent);
    login(&frame, agent, pose_at([128.0, 128.0, 25.0]));
    let stored = &frame.stored_groups()[0].parts[0];
    let edits = edit(stored.local_id, &stored.shape);
    frame
        .prim_appearance(agent, edits)
        .expect("the inbound door took the appearance edit");
    await_says(&rx, &mut all, expected);
    settle(&rx, &mut all);
    assert_eq!(
        all.len(),
        expected,
        "the section said {} says and owes {expected}",
        all.len()
    );
    all
}

/// The messages of a say stream, as text, for a compare and a failure message.
fn messages(says: &[HostSay]) -> Vec<String> {
    says.iter()
        .map(|say| {
            assert_eq!(
                say.channel, 0,
                "the section said on channel {}",
                say.channel
            );
            String::from_utf8_lossy(&say.message).into_owned()
        })
        .collect()
}

/// The handler's source, shared by every section so the sections differ only by
/// the line inside `state_entry`.
fn section(body: &str) -> String {
    format!(
        "default\n{{\n    state_entry()\n    {{\n        llSay(0, \"entry\");\n{body}    }}\n    changed(integer c)\n    {{\n        llSay(0, \"changed \" + (string)(c));\n    }}\n}}\n"
    )
}

/// `llSetColor` on face zero raises `Changed.COLOR` (2): the pin's
/// `SetColor` reaches `UpdateTextureEntry` through `SetFaceColorAlpha`'s two
/// branches (`SceneObjectPart.cs` 3993 and 4022), which accumulate the RGBA
/// compare into `Changed.COLOR` and fire it once (5345, 5381).
#[test]
fn a_colour_write_raises_changed_color() {
    let script = section("        llSetColor(<1.0, 0.0, 0.0>, 0);\n");
    let got = messages(&run_section(&script, SAYS_PER_SECTION));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 2".to_owned()
        ],
        "a colour write did not raise COLOR and only COLOR"
    );
}

/// `llSetAlpha` on face zero raises `Changed.COLOR` too, as the pin's `SetAlpha`
/// calls `UpdateTextureEntry` directly (`LSLSystemAPI.cs` 7279 and 7297) and the
/// RGBA compare is the same one.
#[test]
fn an_alpha_write_raises_changed_color() {
    let script = section("        llSetAlpha(0.5, 0);\n");
    let got = messages(&run_section(&script, SAYS_PER_SECTION));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 2".to_owned()
        ],
        "an alpha write did not raise COLOR and only COLOR"
    );
}

/// A colour write that stores nothing raises nothing. The pin's
/// `UpdateTextureEntry` returns before it fires when its accumulated flags are
/// zero (`SceneObjectPart.cs` 5369-5370), so the second of two identical writes
/// is silent: this section says the colour line once, for the write that landed.
/// A frame that posted on every call rather than on every stored change says it
/// twice.
#[test]
fn a_colour_write_that_stores_nothing_raises_no_changed() {
    let script = section(
        "        llSetColor(<1.0, 0.0, 0.0>, 0);\n        llSetColor(<1.0, 0.0, 0.0>, 0);\n",
    );
    let got = messages(&run_section(&script, SAYS_PER_SECTION));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 2".to_owned()
        ],
        "an unchanged colour write raised a second COLOR"
    );
}

/// `llSetTexture` raises `Changed.TEXTURE` (16): the pin's `SetTexture` compares
/// the texture ids itself and calls `UpdateTextureEntry` only when something
/// changed (`LSLSystemAPI.cs` 7235-7249), whose per-face texture-id compare
/// folds into TEXTURE (5336). This is also the one section whose write ends in
/// the pin's `ScriptSleep(200)` (`LSLSystemAPI.cs` 9522-9526), so its three says
/// arrive across the resume drive the sleep leaves the session parked on.
#[test]
fn a_texture_write_raises_changed_texture() {
    let script = section("        llSetTexture(\"11111111-2222-3333-4444-555555555555\", 0);\n");
    let got = messages(&run_section(&script, SAYS_PER_SECTION));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 16".to_owned()
        ],
        "a texture write did not raise TEXTURE and only TEXTURE"
    );
}

/// `llSetPrimMediaParams` raises `Changed.MEDIA` (2048): the pin's walk stores
/// the entry through `IMoapModule.SetMediaEntry`, whose body fires the flag
/// after the write (`MoapModule.cs` 191-200), and the frame posts it on that
/// write's success. The rules are the `PRIM_MEDIA_*` code and its value
/// (`SlConst.cs` 249-263) and face zero is inside the blank part's six sides.
/// The pin's own body opens with `ScriptSleep(1000)` (`LSLSystemAPI.cs` 14880),
/// so the section's say rides the resume drive that sleep leaves behind, as the
/// texture section's does.
#[test]
fn a_media_write_raises_changed_media() {
    let script = section(
        "        llSetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL, \"https://q848.example/s\"]);\n",
    );
    let got = messages(&run_section(&script, SAYS_PER_SECTION));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 2048".to_owned()
        ],
        "a media write did not raise MEDIA and only MEDIA"
    );
}

/// `llSetLinkRenderMaterial` raises `Changed.MATERIAL` (4096) on the part whose
/// override changed. The pin's body runs the same `SetPartRenderMaterial` per
/// link part (`LSLSystemAPI.cs` 21753-21762), and both of its raisers sit behind
/// the write that changed something (`LSL_Api.cs` 21901, `LSLSystemAPI.cs`
/// 19887). The material is named as a key, which the pin's
/// `RenderMaterialKeyOrName` resolves with no inventory item behind it
/// (`LSLSystemAPI.cs` 19866-19878), and `ALL_SIDES` writes every side of the
/// blank part's six. Its 0.2 s delay rides the resume drive as well.
#[test]
fn a_render_material_write_raises_changed_material() {
    let script = section(
        "        llSetLinkRenderMaterial(0, \"08480003-0000-0000-0000-000000000000\", ALL_SIDES);\n",
    );
    let got = messages(&run_section(&script, SAYS_PER_SECTION));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 4096".to_owned()
        ],
        "a render-material write did not raise MATERIAL and only MATERIAL"
    );
}

/// `llSetRenderMaterial` raises the same `Changed.MATERIAL` (4096) through the
/// other of the two doors the single part's override is written by
/// (`LSLSystemAPI.cs` 19773-19780). Both doors land in the body that answers
/// the pin's `SetPartRenderMaterial`, and its raiser sits behind the write that
/// changed something (`LSL_Api.cs` 21900-21901), so a face that already carries
/// the material says nothing here as there.
///
/// The body's other caller, `llRenderMaterial`, is not driven here and cannot
/// be: the pinned engine's `builtins.txt` does not declare it, so a Ferroan
/// script that calls it does not compile (docs/found/Q505.md).
#[test]
fn a_single_part_render_material_write_raises_changed_material() {
    let script = section(
        "        llSetRenderMaterial(\"08480003-0000-0000-0000-000000000000\", ALL_SIDES);\n",
    );
    let got = messages(&run_section(&script, SAYS_PER_SECTION));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 4096".to_owned()
        ],
        "a single-part render-material write did not raise MATERIAL and only MATERIAL"
    );
}

/// One texture entry whose face zero carries the given id and colour, as the
/// viewer's `ObjectImage` block does when it writes one face. The other sides
/// inherit the default face, so the compare reads the written value at every
/// side and turns on exactly the two fields each case names; `prim_appearance`'s
/// own module builds the same entry for the four-way unit compare of that
/// mask.
fn texture_entry(texture_id: Uuid, rgba: (f32, f32, f32, f32)) -> Vec<u8> {
    let mut entry = TextureEntry::new(texture_id);
    entry
        .apply_face(
            0,
            &TextureFaceSet {
                texture_id: Some(texture_id),
                rgba: Some(Color4::from_floats(rgba.0, rgba.1, rgba.2, rgba.3)),
                ..TextureFaceSet::default()
            },
        )
        .expect("face zero is below the entry's face limit");
    entry.to_bytes()
}

/// A viewer's shape block raises `Changed.SHAPE` (4), and it does so through the
/// door no script call reaches: `UpdateShape` fires the flag unconditionally
/// ahead of `ScheduleFullUpdate` (`SceneObjectPart.cs` 5239-5241 at Pin10
/// `7dbaf74dd6`), and a shape block only ever arrives from the viewer's
/// `ObjectShape` packet, which the region queues as `Inbound::PrimAppearance`.
/// The fields below are the ones the part already holds, so this is also the
/// case the pin does not compare: an edit that compared before firing would post
/// nothing here and the section would say one line too few.
#[test]
fn a_viewer_shape_edit_raises_changed_shape() {
    let script = section("");
    let got = messages(&run_appearance_section(
        &script,
        |local_id, shape| {
            vec![AppearanceEdit::Shape {
                local_id,
                fields: shape_fields(shape),
            }]
        },
        SAYS_PER_SECTION,
    ));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 4".to_owned()
        ],
        "a viewer shape edit did not raise SHAPE and only SHAPE"
    );
}

/// A viewer's texture block raises `Changed.TEXTURE` (16) and `Changed.COLOR`
/// (2) as **one** post carrying 18, not as two: the pin's `UpdateTextureEntry`
/// accumulates both compares into one local across every side and fires once
/// (`SceneObjectPart.cs` 5336, 5345, 5348, 5381). The written entry differs from
/// the stored one in both fields the compare reads — the id and the colour — so
/// both bits are set, and the section's stream carries the pair as a single
/// number. A frame that posted the two flags separately would say one line too
/// many here.
#[test]
fn a_viewer_texture_edit_raises_texture_and_colour_as_one_mask() {
    let script = section("");
    let bytes = texture_entry(Uuid::from_u128(FLAG_WRITTEN_TEXTURE), (1.0, 0.0, 0.0, 1.0));
    let got = messages(&run_appearance_section(
        &script,
        move |local_id, _shape| {
            vec![AppearanceEdit::Texture {
                local_id,
                bytes: bytes.clone(),
            }]
        },
        SAYS_PER_SECTION,
    ));
    assert_eq!(
        got,
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 18".to_owned()
        ],
        "a viewer texture edit did not raise TEXTURE and COLOR as one mask"
    );
}

/// A viewer's texture block that carries the entry the part already stores posts
/// nothing. The pin's `UpdateTextureEntry` returns before it fires when its
/// accumulated flags are zero (`SceneObjectPart.cs` 5369-5370), and the frame's
/// post sits behind that zero, so the section owes its two start says and no
/// third. This is the viewer door's half of the rule the colour sections carry
/// for the script's: a frame that posted on every call rather than on every
/// stored change says one line too many, and the settle below reads it rather
/// than the count's loop discarding it.
#[test]
fn a_viewer_texture_edit_that_stores_nothing_raises_no_changed() {
    let script = section("");
    // The very bytes `blank_part` stores, so the compare reads equal ids and
    // equal colours at every side and the pin's early return is the one taken.
    let stored = crate::objects::DEFAULT_BOX_TEXTURE.to_vec();
    let got = messages(&run_appearance_section(
        &script,
        move |local_id, _shape| {
            vec![AppearanceEdit::Texture {
                local_id,
                bytes: stored.clone(),
            }]
        },
        SAYS_PER_SECTION_WITHOUT_A_CHANGED,
    ));
    assert_eq!(
        got,
        vec!["entry".to_owned(), ARRIVAL_MASK.to_owned()],
        "a viewer texture edit that stored nothing raised a changed event"
    );
}

// ── The viewer's drag ────────────────────────────────────────────────────────

/// The child the drag section's script runs on, the group's place, the place the
/// packet asks the root for, the child's offset from the root, and the clock the
/// drag's touch window is measured against. The places and the age are the ones
/// `scene_grab_movement`'s drag cases carry, so one file's figures do not drift
/// from the other's; the child's id sits in this row's own `0x0848_` block.
const FLAG_CHILD_UUID: u128 = 0x0848_0006;
const FLAG_DRAG_AT: [f32; 3] = [120.0, 64.0, 25.0];
const FLAG_DRAG_TO: [f32; 3] = [123.0, 64.0, 25.0];
const FLAG_DRAG_CHILD_OFFSET: [f32; 3] = [6.0, 0.0, 0.0];
const FLAG_DRAG_AGE_MS: i64 = 10_000;

/// One owned part at the given uuid and place, carrying the viewer masks that
/// answer `CanMoveObject` and, for the child, the running item.
fn flag_drag_part(uuid: u128, at: [f32; 3], scripted: bool) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.owner_id = Uuid::from_u128(FLAG_AGENT);
    part.base_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.group_position = at;
    if scripted {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(FLAG_ITEM);
        row.inv_type = INV_TYPE_LSL;
        // The asset type, and not only the inventory type: `script_item_ids`,
        // which the grab path's subscription read walks, filters the part's rows
        // on `ASSET_TYPE_LSL_TEXT` (`stored_scene.rs`'s `lsl_item_ids`), so a row
        // carrying only `INV_TYPE_LSL` reads as a part with no script and both
        // subscription cases below would pass on an empty mask.
        row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// The section's group, as `root_scripted` says which end holds the running
/// item: the two subscription cases put it on the root the packet grabs, since
/// `GrabMovement`'s refusal at 4929–4934 reads the grabbed part and the root,
/// and the position-event case puts it on a child the root's move has to tell —
/// the shape the finding names, and the shape that witnesses the walk at
/// `SceneObjectGroup.cs` 991–996, a frame posting to the root alone satisfying a
/// root-scripted section and leaving a child silent.
fn flag_drag_parts(root_scripted: bool) -> Vec<ObjectPart> {
    let root = flag_drag_part(FLAG_ROOT_UUID, FLAG_DRAG_AT, root_scripted);
    let mut child = flag_drag_part(
        FLAG_CHILD_UUID,
        [
            FLAG_DRAG_AT[0] + FLAG_DRAG_CHILD_OFFSET[0],
            FLAG_DRAG_AT[1],
            FLAG_DRAG_AT[2],
        ],
        !root_scripted,
    );
    child.parent_id = 1;
    vec![root, child]
}

/// The frame the drag sections run on, and the reason it is not
/// [`started_section`]'s: a drag is admitted by `CanMoveObject`, which matches
/// the agent against the parcel, so the frame carries `test_cover`'s parcel and
/// the jolt config `scene_grab_movement`'s builder passes. The appearance
/// sections above never reach that gate, and their frame carries no parcel.
fn flag_drag_frame(root_scripted: bool) -> TerrainFrame {
    let owner = Uuid::from_u128(FLAG_AGENT);
    let flags = 1 | 2 | 8 | (1 << 13) | (1 << 27) | (1 << 29);
    let parcels = crate::parcels::ParcelMap::test_cover(owner, flags);
    TerrainFrame::with_object_settings(
        None,
        Some(parcels),
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: flag_drag_parts(root_scripted),
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        default_jolt_config().expect("the jolt config"),
    )
    .expect("the frame opened")
}

/// One drag section, started and seated, and its first two says. The start runs
/// and is pumped to its own pair so the drag's cannot arrive ahead of them; the
/// agent then attaches and logs in, which is what gives `CanMoveObject` a
/// presence and the parcel an owner to match; and the clock goes a window's age
/// ahead, as `scene_grab_movement` puts its own, so the drag is measured on the
/// movement and not on how long the frame has been building. The item runs on
/// whichever end `root_scripted` names.
fn flag_drag_section(
    script: &str,
    root_scripted: bool,
) -> (TerrainFrame, mpsc::Receiver<RegionNote>, Vec<HostSay>) {
    let frame = flag_drag_frame(root_scripted);
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(FLAG_ITEM),
        part_id: Uuid::from_u128(if root_scripted {
            FLAG_ROOT_UUID
        } else {
            FLAG_CHILD_UUID
        }),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(item, script.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let all = pump_start(&frame, &rx, SAYS_PER_SECTION - 1);
    let agent = Uuid::from_u128(FLAG_AGENT);
    attach(&frame, agent);
    login(&frame, agent, pose_at([128.0, 128.0, 25.0]));
    wait_frames(&frame, 3);
    frame.set_collision_clock_override(Some(FLAG_DRAG_AGE_MS));
    (frame, rx, all)
}

/// The owner's drag on the group's root, through the same inbound door the
/// region's decode arm posts, and the frames that drain it.
fn flag_drag(agent: Uuid, frame: &TerrainFrame, at: [f32; 3]) {
    frame
        .object_grab_update(agent, Uuid::from_u128(FLAG_ROOT_UUID), at, None)
        .expect("the grab update door took the post");
    wait_frames(frame, 3);
}

/// The root's stored group position, which is the place the drag either wrote
/// or refused to.
fn flag_drag_pose(frame: &TerrainFrame) -> [f32; 3] {
    let root = frame
        .objects
        .local_of_uuid(Uuid::from_u128(FLAG_ROOT_UUID))
        .expect("the frame stored the root");
    frame
        .objects
        .script_part(root)
        .expect("the root is live")
        .group_position
}

/// A drag tells every part of the group, including one the dragger never
/// touched. The pin gates the event on the root having moved
/// (`SceneObjectGroup.cs` 972, at the `1e-3f` its `ApproxEquals` carries) and
/// then walks `m_parts.GetArray()` firing `Changed.POSITION` (32768) on each
/// part (991–996). Ferroan's drag offered the viewers their updates and posted
/// nothing at all, so a child listening for `changed` heard nothing while its
/// unscripted root moved three metres under it. The section below is that child:
/// the script runs on the child, the packet drags the root, and the mask the
/// child is handed is the position's.
///
/// The root's own post is dropped rather than refused. It holds no item and so
/// no session, which is the pin's `ScriptEvents & scriptEvents.changed` at 993
/// read the way [`Scene::post_part_changed`] records it (D256): the frame posts
/// to every part of the group and delivery decides.
#[test]
fn a_drag_raises_changed_position_on_a_scripted_child() {
    let (frame, rx, mut all) = flag_drag_section(&section(""), false);
    let agent = Uuid::from_u128(FLAG_AGENT);

    flag_drag(agent, &frame, FLAG_DRAG_TO);

    await_says(&rx, &mut all, SAYS_PER_SECTION);
    settle(&rx, &mut all);
    assert_eq!(
        all.len(),
        SAYS_PER_SECTION,
        "the section said {} says and owes {SAYS_PER_SECTION}",
        all.len()
    );
    assert_eq!(
        messages(&all),
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 32768".to_owned()
        ],
        "a drag on an unscripted root did not tell the scripted child its group moved"
    );
    assert_eq!(
        flag_drag_pose(&frame),
        FLAG_DRAG_TO,
        "the move the child was told about did not happen"
    );
}

/// A script that declares no touch does not hold the drag. This is the finding's
/// other direction and the one the inventory-presence test got wrong: `holds_anytouch`
/// now reads the word the script thread published for the item's session, so a
/// state declaring `changed` and nothing of the touch family subscribes to no
/// touch and its group is dragged exactly as an unscripted one is. The pin asks
/// the same question at 4930 — `ScriptEvents & scriptEvents.anytouch`, the OR of
/// the three bits at `SceneObjectGroup.cs` 155 — and a state that declares none
/// of them answers false there too.
#[test]
fn a_root_declaring_only_changed_is_still_dragged() {
    let (frame, rx, mut all) = flag_drag_section(&section(""), true);
    let agent = Uuid::from_u128(FLAG_AGENT);
    assert_eq!(
        flag_drag_pose(&frame),
        FLAG_DRAG_AT,
        "the group did not start at home"
    );

    flag_drag(agent, &frame, FLAG_DRAG_TO);

    await_says(&rx, &mut all, SAYS_PER_SECTION);
    settle(&rx, &mut all);
    assert_eq!(
        messages(&all),
        vec![
            "entry".to_owned(),
            ARRIVAL_MASK.to_owned(),
            "changed 32768".to_owned()
        ],
        "a script declaring no touch held the drag, or its own move raised nothing"
    );
    assert_eq!(
        flag_drag_pose(&frame),
        FLAG_DRAG_TO,
        "the drag moved nothing"
    );
}

/// [`section`]'s handler with a `touch_start` beside `changed`, which is the
/// whole difference between the two subscription cases below. The script engine
/// derives the word a session declares from the handlers its state names, so
/// this one declares the touch bit and `section("")`'s does not, and that is
/// the only thing the two tests differ in.
const FLAG_TOUCH_SECTION: &str = r#"default
{
    state_entry()
    {
        llSay(0, "entry");
    }
    touch_start(integer total)
    {
        llSay(0, "touch");
    }
    changed(integer c)
    {
        llSay(0, "changed " + (string)(c));
    }
}
"#;

/// A script declaring `touch_start` holds the drag, and re-stamps the window
/// while it does. `SceneObjectGroup.cs` 4929–4934 refuses the move on the
/// grabbed part's or the root's `anytouch` and writes `lastTouchTime` at 4932
/// as it does, so the section's group stays home and the sink stays quiet: the
/// refusal posts nothing, as a move that stored nothing does not. The re-stamp
/// is the second half of the pin's step and the reason the window closes rather
/// than stays open — `the_touch_window_closes_at_250_ms_past_a_touch_timestamp`
/// in `scene_grab_movement` measures it from the timestamp this writes.
#[test]
fn a_root_declaring_touch_start_holds_the_drag_and_re_stamps() {
    let (frame, rx, mut all) = flag_drag_section(FLAG_TOUCH_SECTION, true);
    let agent = Uuid::from_u128(FLAG_AGENT);
    let root = frame
        .objects
        .local_of_uuid(Uuid::from_u128(FLAG_ROOT_UUID))
        .expect("the frame stored the root");
    assert_eq!(
        frame.objects.last_touch(root),
        0,
        "the group's window is already open, or this proves nothing"
    );

    flag_drag(agent, &frame, FLAG_DRAG_TO);
    settle(&rx, &mut all);

    assert_eq!(
        flag_drag_pose(&frame),
        FLAG_DRAG_AT,
        "a script holding `touch_start` did not hold the drag"
    );
    assert_ne!(
        frame.objects.last_touch(root),
        0,
        "the refusal did not re-stamp the window 4932 writes"
    );
    assert_eq!(
        messages(&all),
        vec!["entry".to_owned(), ARRIVAL_MASK.to_owned()],
        "the refused drag said something it should not have"
    );
}
