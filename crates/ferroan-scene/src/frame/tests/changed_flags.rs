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
