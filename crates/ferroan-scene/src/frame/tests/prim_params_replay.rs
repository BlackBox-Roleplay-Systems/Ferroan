// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q501's prim-params walk against the pin:
//! `fixtures/script-oracle/prim-params.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds three sections, one per host state: the lone prim with
//! the script in it, the linkset with the script in the root, and the same
//! linkset with the script in the child. Every case's answer is the script's
//! own exact text — the shared exact-text V and F renderers and the shared
//! bit-exact list renderers R and Q — said with `llSay` on channel 0, and the
//! four ShoutError lines ride the debug channel (2147483647) in the order the
//! pin spoke them, three of them the walk's stops and the fourth the
//! projector's missing texture, each beside the case whose call ran it, so an
//! answer one ulp off, a clamp taken to a different bound, a cap at the wrong
//! limit, a rule that landed on the wrong part, a walk that stopped at the
//! wrong rule or shouted the wrong rule number, all fail the compare byte for
//! byte. The rotation writes ride the bit-exact `box-rot`/`root-rot`/
//! `child-rot` direct reads the recording carries around each run, compared
//! with `to_bits()` — LSL exposes no exact rotation text, so the ulp forms
//! `PRIM_ROT_LOCAL`'s raw store and `PRIM_ROTATION`'s normalise-then-offset
//! cannot ride the say channel. The scene-side lines after each run — the
//! scale, the world position, the three texts as UTF-8 hex and the text
//! colour's four components — are the reads the script cannot make of a part
//! that is not its host, and the bit-exact record of what the caps, the
//! clamps and the conversions left stored.
//!
//! `prim-params.lsl` is the script the recording is of and
//! `prim-params-cases.txt` the name and expression of every case; the
//! recording's own `script` line ties the two to the said lines, and
//! `prim-params.sha256` covers the recording.
//!
//! The rules the recording cannot carry are tested beside the replay — the
//! gone host's null-host answers (D181), which a recording cannot drive
//! because a part derezzed before its script rezzes never runs it at all, and
//! the walks' bounds (Q501's review round: the setter's application cap, the
//! getter's answer charge and its read cap), which no recording reaches
//! because the widest captured selection answers under the budget and no
//! captured script applies or reads fifty-two thousand rules — and the walk's
//! own shapes (the rule counter, the stops, the re-point, the count tables
//! and the conversions) by the module's unit tests beside
//! [`crate::prim_params`].

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PRIM_PARAMS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const PRIM_PARAMS_WAIT: Duration = Duration::from_secs(30);

/// The debug channel the walk's `ShoutError` lines speak on (SlConst.cs 77).
const PP_DEBUG_CHANNEL: i32 = 2147483647;

/// The recorded part ids and item ids of the replay, distinct per section.
const PP_BOX_UUID: u128 = 0x5010_0001;
const PP_ROOT_UUID: u128 = 0x5010_0002;
const PP_CHILD_UUID: u128 = 0x5010_0003;
const PP_ITEM_BOX: u128 = 0x5010_0011;
const PP_ITEM_ROOT: u128 = 0x5010_0012;
const PP_ITEM_CHILD: u128 = 0x5010_0013;

/// The bound tests' 20-prim group's UUID base, distinct from every recorded
/// id above and from the position replay's ids.
const PP_BOUND_UUID_BASE: u128 = 0x5010_0200;

/// The placements (PrimParams.cs `PPAt`, `PPRootRot` and `PPChildOffset`):
/// the box and the linkset root at a region-centre position the case moves
/// stay inside, the root turned 180 degrees about Z — exact, and the same
/// turn Position.cs's linkset section uses — and the child offset from it.
const PP_AT: [f32; 3] = [128.0, 128.0, 30.0];
const PP_ROOT_ROT: [f32; 4] = [0.0, 0.0, 1.0, 0.0];
const PP_CHILD_OFFSET: [f32; 3] = [4.0, 0.0, 0.0];

/// The flat ground under every section (PrimParams.cs runs on the same
/// SceneHelpers ground the position sections do): no case reads it, and the
/// root's 10 m cap moves stay far above it.
const PP_GROUND: f32 = 20.0;

/// Identity: the rotation the box and the child start at.
const PP_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The part's default floating-text colour: the pin's `m_textColorArgb`
/// starts at `0xFF000000`, opaque black (`SceneObjectPart.cs` 362), and the
/// recording's initial text triple reads it.
const PP_DEFAULT_COLOR: u32 = 0xFF00_0000;

/// The default box's scale, and the two creation paths that carry it. The
/// box section's part is built from `PrimitiveBaseShape.Default` directly,
/// which is `CreateBox()` with `SetScale(0.5f)` applied
/// (`PrimitiveBaseShape.cs` 315-323), so its initial scale reads answer
/// half a metre; the linkset parts come through `SceneHelpers.CreateSceneObjectPart`,
/// which builds from the same default shape but overrides `Scale` with
/// `(1, 1, 1)` (`SceneHelpers.cs` 668), so theirs answer the whole metre.
/// The recording's `scale_initial` and `get_size` says tell the two apart.
const PP_DEFAULT_BOX_SCALE: [f32; 3] = [0.5, 0.5, 0.5];
const PP_UNIT_SCALE: [f32; 3] = [1.0, 1.0, 1.0];

/// One part's stored state after its section's run, as the recording's
/// scene-side lines name it.
#[derive(Clone, Debug, Default)]
struct PPState {
    scale: Option<[f32; 3]>,
    pos: Option<[f32; 3]>,
    name: Option<Vec<u8>>,
    desc: Option<Vec<u8>>,
    text: Option<Vec<u8>>,
    color: Option<[f32; 4]>,
}

/// One recorded section: its name, its said lines in the order they fired
/// with their channels, the rotation reads around its run, and the per-part
/// scene state after it.
struct PPSection {
    name: String,
    says: Vec<(i32, Vec<u8>)>,
    rots: Vec<(String, [f32; 4])>,
    states: Vec<(String, PPState)>,
}

impl PPSection {
    fn rot(&self, what: &str) -> [f32; 4] {
        self.rots
            .iter()
            .find(|(label, _)| label == what)
            .unwrap_or_else(|| panic!("the {} section records no {what} line", self.name))
            .1
    }

    fn state(&self, label: &str) -> &PPState {
        self.states
            .iter()
            .find(|(name, _)| name == label)
            .map(|(_, state)| state)
            .unwrap_or_else(|| panic!("the {} section records no {label} state", self.name))
    }
}

/// The recording and its two input files, every tie checked: the digest over
/// the recording, the pin, the engine, the script hash per section, and the
/// shape — three sections in the order the oracle runs them, one said line
/// per case per section plus the four debug-channel shouts, the rotation reads
/// around every run and the scene state after it.
fn prim_params_recording() -> PrimParamsRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/prim-params.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/prim-params.sha256");
    assert_eq!(
        pp_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/prim-params.lsl");
    let script_hash = pp_sha256(script.as_bytes());
    let cases_text = include_str!("../../../../../fixtures/script-oracle/prim-params-cases.txt");
    let cases: Vec<(String, String)> = cases_text
        .lines()
        .map(|line| {
            let (name, expr) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            (name.to_owned(), expr.to_owned())
        })
        .collect();
    assert!(!cases.is_empty(), "the case list is empty");

    let mut sections: Vec<PPSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(PRIM_PARAMS_PIN),
                    "prim-params.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(PPSection {
                    name: name.to_owned(),
                    says: Vec::new(),
                    rots: Vec::new(),
                    states: Vec::new(),
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "prim-params.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash, script_hash,
                    "a prim-params.txt section is not the recording of prim-params.lsl"
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = pp_hex(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert!(
                    channel == 0 || channel == PP_DEBUG_CHANNEL,
                    "the recording holds a say on channel {channel}"
                );
                current_pp_section(&mut sections)
                    .says
                    .push((channel, bytes));
            }
            Some(word) if word.ends_with("-rot") => {
                let when = words
                    .next()
                    .unwrap_or_else(|| panic!("a {word} line has no timing"));
                let value = pp_rot_quad(&mut words, word);
                assert!(
                    when == "before" || when == "after",
                    "a {word} line has no timing"
                );
                current_pp_section(&mut sections)
                    .rots
                    .push((format!("{word} {when}"), value));
            }
            Some(word) => {
                // The scene-side lines: `<label>-<kind> after <values>`, the
                // label the part the line reads and the kind the field.
                let (label, kind) = word
                    .split_once('-')
                    .unwrap_or_else(|| panic!("unknown line in prim-params.txt: {line}"));
                assert_eq!(
                    words.next(),
                    Some("after"),
                    "a {word} line does not read the state after the run"
                );
                let section = current_pp_section(&mut sections);
                let index = match section.states.iter().position(|(name, _)| name == label) {
                    Some(index) => index,
                    None => {
                        section.states.push((label.to_owned(), PPState::default()));
                        section.states.len() - 1
                    }
                };
                let state = &mut section.states[index].1;
                match kind {
                    "scale" => state.scale = Some(pp_vec3(&mut words, word)),
                    "pos" => state.pos = Some(pp_vec3(&mut words, word)),
                    "name" => {
                        state.name = Some(pp_hex(words.next().expect("a name line has no hex")))
                    }
                    "desc" => {
                        state.desc = Some(pp_hex(words.next().expect("a desc line has no hex")))
                    }
                    "text" => {
                        state.text = Some(pp_hex(words.next().expect("a text line has no hex")))
                    }
                    "textcolor" => state.color = Some(pp_quad4(&mut words, word)),
                    other => panic!("unknown {other} line in prim-params.txt: {line}"),
                }
                assert!(words.next().is_none(), "a {word} line has extra words");
            }
            None => panic!("an empty line in prim-params.txt"),
        }
    }

    assert_eq!(
        sections.len(),
        3,
        "the recording holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["box", "linkset-root", "linkset-child"],
        "the recording's sections are not the three host states"
    );
    for section in &sections {
        let debug = section
            .says
            .iter()
            .filter(|(channel, _)| *channel == PP_DEBUG_CHANNEL)
            .count();
        assert_eq!(
            debug, 4,
            "the {} section recorded {debug} debug-channel lines; the run shouts four, \
             three of them the walk's stops and the fourth the projector's missing texture",
            section.name
        );
        let said = section.says.len() - debug;
        assert_eq!(
            said,
            cases.len(),
            "the {} section recorded {said} channel-0 says for {} cases",
            section.name,
            cases.len()
        );
    }
    let box_section = &sections[0];
    assert_eq!(
        box_section.rots.len(),
        2,
        "the box section records {} rotation lines",
        box_section.rots.len()
    );
    assert_eq!(
        box_section.states.len(),
        1,
        "the box section records two part states"
    );
    for section in sections.iter().skip(1) {
        assert_eq!(
            section.rots.len(),
            4,
            "the {} section records {} rotation lines",
            section.name,
            section.rots.len()
        );
        assert_eq!(
            section.states.len(),
            2,
            "the {} section records two part states",
            section.name
        );
    }
    for section in &sections {
        let labels: Vec<&str> = section
            .states
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        let want: &[&str] = if section.name == "box" {
            &["box"]
        } else {
            &["root", "child"]
        };
        assert_eq!(
            labels, want,
            "the {} section's states are wrong",
            section.name
        );
        for (label, state) in &section.states {
            assert!(
                state.scale.is_some()
                    && state.pos.is_some()
                    && state.name.is_some()
                    && state.desc.is_some()
                    && state.text.is_some()
                    && state.color.is_some(),
                "the {} section's {} state is missing a field",
                section.name,
                label
            );
        }
    }
    PrimParamsRecording { script, sections }
}

/// The recording and its script.
struct PrimParamsRecording {
    script: &'static str,
    sections: Vec<PPSection>,
}

impl PrimParamsRecording {
    fn section(&self, name: &str) -> &PPSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_pp_section(sections: &mut [PPSection]) -> &mut PPSection {
    sections
        .last_mut()
        .expect("a prim-params.txt line before any section")
}

/// One stored part for the replay: a blank part with the given uuid, name and
/// link number at the given group position and rotation, the child's offset,
/// the scale its creation path in the pin gives it (the default box's half
/// metre, the linkset parts' whole metre — `PP_DEFAULT_BOX_SCALE` and
/// `PP_UNIT_SCALE`), the pin's default text colour, and one running LSL item
/// when it names one. The eight arguments are the pin's own creation facts
/// for a part, one argument each; the crate's other many-argument builders
/// carry the same scoped allow.
#[allow(clippy::too_many_arguments)]
fn pp_part(
    uuid: Uuid,
    name: &str,
    at: [f32; 3],
    rotation: [f32; 4],
    offset: [f32; 3],
    scale: [f32; 3],
    link_num: i32,
    item: Option<u128>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.name = name.to_owned();
    part.group_position = at;
    part.rotation = rotation;
    part.offset = offset;
    part.link_num = link_num;
    // The part starts from Ferroan's default box and only `scale` is
    // overridden, which is what the pin's harness does: it rez's
    // `PrimitiveBaseShape.Default` (`PrimitiveBaseShape.cs` 315-322 at Pin10,
    // `CreateBox()` with `_pathScaleX` and `_pathScaleY` 100, the Straight
    // path curve and the Square profile, then `SetScale(0.5f)`), and the
    // recording's three sections each answer the pin's 1 for the box scales,
    // so all three harnesses hand the script that same default.
    // `crate::objects::default_box` is the shape Ferroan gives a persisted
    // part with no shape row (`objects.rs` 939 and 2629). `blank_part`'s is
    // zeroed field for field, which no Q501 case reads and Q502's first shape
    // case does: the box branch of `PRIM_TYPE` answers
    // `1 - (PathScaleX / 100 - 1)`, so a zeroed scale byte reads 2 where the
    // pin's 100 reads 1.
    part.shape = crate::objects::default_box();
    part.shape.scale = scale;
    // The part is full-perm for its owner, which is the pin's own default and
    // not a choice this harness makes: `SceneObjectPart` initialises
    // `_ownerMask` to `PermissionMask.All | PermissionMask.Export`
    // (`SceneObjectPart.cs` 556 at Pin10) and `PrimParams.cs` never assigns it,
    // unlike `ObjectDetails.cs` 511-512, which does because that set is about
    // the masks. `AssetKeyIfFullPerm` reads `OwnerMask` alone, and
    // `ConditionalTextureNameOrUUID` (`LSLSystemAPI.cs` 9552-9562) answers the
    // key on a full-perm object and `NULL_KEY` otherwise, so a zeroed mask
    // would turn Q502's two sculpt cases and its `projector_on` read into a
    // nil key the recording does not carry.
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.color = PP_DEFAULT_COLOR;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding one group with the given parts over the flat terrain and
/// the one-parcel cover, as the position replay's frame does.
fn pp_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![PP_GROUND; 256 * 256]);
    let parcels = crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0);
    TerrainFrame::with_object_settings(
        Some(map),
        Some(parcels),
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
        default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes, as the position replay's start does.
fn start_pp_script(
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
    let notes = match rx.recv_timeout(PRIM_PARAMS_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// The replay's read of one part's stored state, through the stored scene's
/// own reads: the pose and the scale through the same layers the scene calls
/// resolve through, and the two labels and the text through the view with the
/// admitted-part overlays applied — the read `prim_param_read` takes.
fn pp_state(frame: &TerrainFrame, uuid: Uuid) -> PPState {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let pose = frame
        .objects
        .part_pose(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live"));
    let scale = frame
        .objects
        .part_scale(local)
        .unwrap_or_else(|| panic!("the part {uuid} carries no scale"));
    let view = frame
        .objects
        .view(local)
        .unwrap_or_else(|| panic!("the part {uuid} has no view"));
    let part = frame.objects.with_edits(view.part);
    PPState {
        scale: Some(scale),
        pos: Some(pose.world_position),
        name: Some(part.name.as_bytes().to_vec()),
        desc: Some(part.description.as_bytes().to_vec()),
        text: Some(part.text.as_bytes().to_vec()),
        color: Some([
            ((part.color >> 16) & 0xFF) as f32 / 255.0,
            ((part.color >> 8) & 0xFF) as f32 / 255.0,
            (part.color & 0xFF) as f32 / 255.0,
            ((part.color >> 24) & 0xFF) as f32 / 255.0,
        ]),
    }
}

/// Every said line against the recording in the order the pin spoke them: the
/// channel and the bytes both, the debug-channel shouts sitting beside the
/// case says they belong to. A say on the wrong channel, an answer of the
/// wrong bytes, or a shout spoken after the say that follows it fails the
/// compare.
fn assert_pp_said(what: &str, recorded: &[(i32, Vec<u8>)], got: &[HostSay]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, (channel, want))) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, *channel,
            "the {what} say {index} rode channel {}, the pin recorded {}",
            say.channel, channel
        );
        assert_eq!(
            &say.message,
            want,
            "the {what} say {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// One part's stored state against the recording's scene-side lines, field by
/// field, every float bit for bit and every text byte for byte.
fn assert_pp_state(what: &str, want: &PPState, got: &PPState) {
    let want_scale = want.scale.expect("the recording's scale");
    let got_scale = got.scale.expect("the replay's scale");
    assert!(
        pp_same_vec3(got_scale, want_scale),
        "the {what} scale is {}, the recording's is {}",
        pp_vec_text(got_scale),
        pp_vec_text(want_scale)
    );
    let want_pos = want.pos.expect("the recording's position");
    let got_pos = got.pos.expect("the replay's position");
    assert!(
        pp_same_vec3(got_pos, want_pos),
        "the {what} position is {}, the recording's is {}",
        pp_vec_text(got_pos),
        pp_vec_text(want_pos)
    );
    for (field, want_bytes, got_bytes) in [
        ("name", &want.name, &got.name),
        ("description", &want.desc, &got.desc),
        ("text", &want.text, &got.text),
    ] {
        assert_eq!(
            got_bytes.as_deref(),
            want_bytes.as_deref(),
            "the {what} {field} is {:?}, the recording's is {:?}",
            got_bytes.as_deref().map(String::from_utf8_lossy),
            want_bytes.as_deref().map(String::from_utf8_lossy),
        );
    }
    let want_color = want.color.expect("the recording's text colour");
    let got_color = got.color.expect("the replay's text colour");
    for (index, (got_channel, want_channel)) in got_color.iter().zip(want_color.iter()).enumerate()
    {
        assert!(
            pp_same_float(*got_channel, *want_channel),
            "the {what} text colour component {index} is {got_channel}, the recording's is {want_channel}"
        );
    }
}

/// The box section: the lone prim with the script in it as the group's root
/// and its own host. Every rule on the part itself rides the say channel —
/// the clamps and the caps (the size's [0.01, 64], the root's 10 m move),
/// the walk's three stops with their exact shout texts and rule numbers, the
/// six link selectors on a one-prim group, the fast and non-fast forms, the
/// conversion edges of the text rule — and the state the run left rides the
/// scene-side lines, the three caps' stored texts bit for bit. The box's
/// rotation after the run is the last rotation write's store: `PRIM_ROT_LOCAL`
/// on a root, the raw value the setter's actor branch reads back.
#[test]
fn the_box_section_matches_the_phlox_recording() {
    let recording = prim_params_recording();
    let section = recording.section("box");
    let uuid = Uuid::from_u128(PP_BOX_UUID);
    let frame = pp_frame(vec![pp_part(
        uuid,
        "PPPrim",
        PP_AT,
        PP_IDENTITY,
        [0.0; 3],
        PP_DEFAULT_BOX_SCALE,
        1,
        Some(PP_ITEM_BOX),
    )]);
    let before = read_pp_rot(&frame, uuid);
    assert!(
        pp_same_rot(before, section.rot("box-rot before")),
        "the box's rotation before the run is {}, the recording's is {}",
        pp_rot_text(before),
        pp_rot_text(section.rot("box-rot before"))
    );
    let (says, notes) = start_pp_script(&frame, uuid, PP_ITEM_BOX, recording.script);
    assert_pp_said("box", &section.says, &says);
    assert_pp_said("box sink", &section.says, &notes);
    let after = read_pp_rot(&frame, uuid);
    assert!(
        pp_same_rot(after, section.rot("box-rot after")),
        "the box's rotation after the run is {}, the recording's is {}",
        pp_rot_text(after),
        pp_rot_text(section.rot("box-rot after"))
    );
    assert_pp_state("box", section.state("box"), &pp_state(&frame, uuid));
}

/// The linkset-root section: the script in the group's root. The link target
/// mid-list re-points the rules after it at the prims link 2 selects and
/// moves only the child; the child's offset cap stops a 300 m target at the
/// child's 256 m; the ordered get list reads each rule for every prim before
/// the next rule, root first; and the link selectors tell the host apart from
/// the child by what each of them changes. The root's and the child's
/// rotations before and after are the replay's four bit-exact compares.
#[test]
fn the_linkset_root_section_matches_the_phlox_recording() {
    let recording = prim_params_recording();
    let section = recording.section("linkset-root");
    let root_uuid = Uuid::from_u128(PP_ROOT_UUID);
    let child_uuid = Uuid::from_u128(PP_CHILD_UUID);
    let frame = pp_frame(vec![
        pp_part(
            root_uuid,
            "PPRoot",
            PP_AT,
            PP_ROOT_ROT,
            [0.0; 3],
            PP_UNIT_SCALE,
            1,
            Some(PP_ITEM_ROOT),
        ),
        pp_part(
            child_uuid,
            "PPChild",
            PP_AT,
            PP_IDENTITY,
            PP_CHILD_OFFSET,
            PP_UNIT_SCALE,
            2,
            None,
        ),
    ]);
    let before_root = read_pp_rot(&frame, root_uuid);
    let before_child = read_pp_rot(&frame, child_uuid);
    assert!(
        pp_same_rot(before_root, section.rot("root-rot before")),
        "the root's rotation before the run is {}, the recording's is {}",
        pp_rot_text(before_root),
        pp_rot_text(section.rot("root-rot before"))
    );
    assert!(
        pp_same_rot(before_child, section.rot("child-rot before")),
        "the child's rotation before the run is {}, the recording's is {}",
        pp_rot_text(before_child),
        pp_rot_text(section.rot("child-rot before"))
    );
    let (says, notes) = start_pp_script(&frame, root_uuid, PP_ITEM_ROOT, recording.script);
    assert_pp_said("linkset-root", &section.says, &says);
    assert_pp_said("linkset-root sink", &section.says, &notes);
    let after_root = read_pp_rot(&frame, root_uuid);
    let after_child = read_pp_rot(&frame, child_uuid);
    assert!(
        pp_same_rot(after_root, section.rot("root-rot after")),
        "the root's rotation after the run is {}, the recording's is {}",
        pp_rot_text(after_root),
        pp_rot_text(section.rot("root-rot after"))
    );
    assert!(
        pp_same_rot(after_child, section.rot("child-rot after")),
        "the child's rotation after the run is {}, the recording's is {}",
        pp_rot_text(after_child),
        pp_rot_text(section.rot("child-rot after"))
    );
    assert_pp_state("root", section.state("root"), &pp_state(&frame, root_uuid));
    assert_pp_state(
        "child",
        section.state("child"),
        &pp_state(&frame, child_uuid),
    );
}

/// The linkset-child section: the same two prims with the script in the
/// group's child, so the same cases tell the host resolution apart by name.
/// The child answers its own local position and rotation and the root's;
/// `PRIM_POSITION` on the child moves its offset within the 256 m cap; the
/// child's `PRIM_ROTATION` takes the root's 180-degree turn times the value
/// given; and `PRIM_ROT_LOCAL` on the child stores the setter's normalise of
/// the raw value, the root storing the raw value itself.
#[test]
fn the_linkset_child_section_matches_the_phlox_recording() {
    let recording = prim_params_recording();
    let section = recording.section("linkset-child");
    let root_uuid = Uuid::from_u128(PP_ROOT_UUID);
    let child_uuid = Uuid::from_u128(PP_CHILD_UUID);
    let frame = pp_frame(vec![
        pp_part(
            root_uuid,
            "PPRoot",
            PP_AT,
            PP_ROOT_ROT,
            [0.0; 3],
            PP_UNIT_SCALE,
            1,
            None,
        ),
        pp_part(
            child_uuid,
            "PPChild",
            PP_AT,
            PP_IDENTITY,
            PP_CHILD_OFFSET,
            PP_UNIT_SCALE,
            2,
            Some(PP_ITEM_CHILD),
        ),
    ]);
    let before_root = read_pp_rot(&frame, root_uuid);
    let before_child = read_pp_rot(&frame, child_uuid);
    assert!(
        pp_same_rot(before_root, section.rot("root-rot before")),
        "the root's rotation before the run is {}, the recording's is {}",
        pp_rot_text(before_root),
        pp_rot_text(section.rot("root-rot before"))
    );
    assert!(
        pp_same_rot(before_child, section.rot("child-rot before")),
        "the child's rotation before the run is {}, the recording's is {}",
        pp_rot_text(before_child),
        pp_rot_text(section.rot("child-rot before"))
    );
    let (says, notes) = start_pp_script(&frame, child_uuid, PP_ITEM_CHILD, recording.script);
    assert_pp_said("linkset-child", &section.says, &says);
    assert_pp_said("linkset-child sink", &section.says, &notes);
    let after_root = read_pp_rot(&frame, root_uuid);
    let after_child = read_pp_rot(&frame, child_uuid);
    assert!(
        pp_same_rot(after_root, section.rot("root-rot after")),
        "the root's rotation after the run is {}, the recording's is {}",
        pp_rot_text(after_root),
        pp_rot_text(section.rot("root-rot after"))
    );
    assert!(
        pp_same_rot(after_child, section.rot("child-rot after")),
        "the child's rotation after the run is {}, the recording's is {}",
        pp_rot_text(after_child),
        pp_rot_text(section.rot("child-rot after"))
    );
    assert_pp_state("root", section.state("root"), &pp_state(&frame, root_uuid));
    assert_pp_state(
        "child",
        section.state("child"),
        &pp_state(&frame, child_uuid),
    );
}

/// One scene call on the frame's request channel — the bridge's own shape —
/// and the answer the frame's loop gave, as the position replay's does.
fn pp_scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(PRIM_PARAMS_WAIT)
        .expect("the frame did not answer")
}

/// The pin's null-host rule (D181, Q432c) that no recording can carry: a
/// scene call whose part is gone answers what the pin's null host answers —
/// the two setters nothing at all (7010, 7023), the two getters the empty
/// list (7017, 7037) — with a live part beside them whose own state the
/// calls must leave untouched. The harness cannot drive it from a recording:
/// a part derezzed before its script rezzes never runs the script at all.
#[test]
fn a_gone_host_answers_the_pins_null_host() {
    let live = Uuid::from_u128(PP_BOX_UUID);
    let gone = Uuid::from_u128(PP_CHILD_UUID);
    let frame = pp_frame(vec![pp_part(
        live,
        "PPPrim",
        PP_AT,
        PP_IDENTITY,
        [0.0; 3],
        PP_UNIT_SCALE,
        1,
        None,
    )]);
    let rules = vec![ListValue::Int(crate::prim_params::PRIM_SIZE)];

    // The setter on a UUID no part carries: nothing, and the live part's
    // state untouched.
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs {
                lists: vec![rules.clone()],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone host's setter is not the pin's null host"
    );
    assert_eq!(
        pp_state(&frame, live).scale,
        Some([1.0, 1.0, 1.0]),
        "the gone host's setter touched the live part"
    );

    // The getter on the other owner shape's gone local id: the empty list.
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Local(5010),
            item: None,
            args: SceneArgs {
                lists: vec![rules.clone()],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::List(Vec::new())),
        "the gone host's getter is not the pin's null host"
    );

    // The link forms on the gone host: nothing for the setter, the empty
    // list for the getter, whatever the link number.
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_LINK_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs {
                ints: vec![-1],
                lists: vec![rules],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone host's link setter is not the pin's null host"
    );
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_LINK_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs {
                ints: vec![-1],
                lists: vec![vec![ListValue::Int(crate::prim_params::PRIM_NAME)]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::List(Vec::new())),
        "the gone host's link getter is not the pin's null host"
    );
    assert_eq!(
        pp_state(&frame, live).name.as_deref(),
        Some("PPPrim".as_bytes()),
        "the gone host's calls touched the live part"
    );
}

/// The bound tests' linkset: a 20-prim group, the root and 19 children, all
/// over the flat terrain at the replay's own position. The group exists to
/// give the walks a selection wide enough to charge; no case reads a value
/// the placement decides.
fn pp_bound_group() -> Vec<ObjectPart> {
    (0..20)
        .map(|index| {
            pp_part(
                Uuid::from_u128(PP_BOUND_UUID_BASE + index as u128),
                "PPBound",
                PP_AT,
                PP_IDENTITY,
                if index == 0 {
                    [0.0; 3]
                } else {
                    PP_CHILD_OFFSET
                },
                PP_UNIT_SCALE,
                index + 1,
                None,
            )
        })
        .collect()
}

/// The setter walk's application cap through the frame's own answer (Q501's
/// review round): the walk counts its rule × prim applications and the rule
/// that would carry it past `script.prim-params-set-applies` does not run —
/// the call is refused on that id with the count it would have taken, and
/// the rules before it stay applied as the walk's stop leaves them. The
/// harness cannot reach the cap from a recording: no captured script applies
/// fifty-two thousand rules, and the pin caps no walk (docs/found/Q501.md).
#[test]
fn the_setter_answer_refuses_past_the_application_cap() {
    // 52,429 rules over the 20-prim group: the first names every part, the
    // 52,428 skip it (a PRIM_SIZE whose value is no vector, so the frame's
    // writer answers nothing and the test measures the walk's own count),
    // and the 52,429th would take the walk to 1,048,580 applications — past
    // the 2^20 cap — so it does not run.
    let mut rules: Vec<ListValue> = vec![
        ListValue::Int(crate::prim_params::PRIM_NAME),
        ListValue::Text(b"Capped".to_vec()),
    ];
    rules.extend((0..52_428).flat_map(|_| {
        [
            ListValue::Int(crate::prim_params::PRIM_SIZE),
            ListValue::Int(0),
        ]
    }));
    let frame = pp_frame(pp_bound_group());
    let host = Uuid::from_u128(PP_BOUND_UUID_BASE);
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::SCRIPT_PRIM_PARAMS_SET_APPLIES,
    );
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_LINK_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(host),
            item: None,
            args: SceneArgs {
                ints: vec![-1],
                lists: vec![rules],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("prim-params setter walk past its application cap".into()),
        "the capped setter is not the frame's refusal"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_PRIM_PARAMS_SET_APPLIES
        ) - before,
        1,
        "the capped setter did not report the refusal on its id"
    );
    assert_eq!(
        pp_state(&frame, host).name.as_deref(),
        Some("Capped".as_bytes()),
        "the capped setter did not keep the rules before it applied"
    );
}

/// The getter walk's answer-side charge through the frame's own answer (Q501's
/// review round): the walk charges the answers it appends under
/// `script.scene-list-bytes` with the encoder's own accounting as it
/// appends them, so a rule list whose answers would pass the budget is
/// refused before the frame builds the rest, with the encoder's own refusal
/// text riding the call. The harness cannot reach the budget from a
/// recording: the widest captured selection answers under the budget.
///
/// The refusal's readout is part of the witness: the charge that stops the
/// walk reports on `script.scene-list-bytes` itself (the frame's `Refused`
/// arm stays silent so one over-budget call leaves one readout), and the
/// counter is process-global — so this test takes the crate's limits lock in
/// turn with the two unit tests that also drive a refusing walk, and the
/// delta is the one report this call's charge made.
#[test]
fn the_getter_answer_refuses_past_the_list_budget() {
    // 900 position rules over the 20-prim group: 18,000 answers of one entry
    // each, and the charge passes the 1,048,576-byte budget at answer 16,385.
    let rules: Vec<ListValue> = (0..900)
        .map(|_| ListValue::Int(crate::prim_params::PRIM_POSITION))
        .collect();
    let frame = pp_frame(pp_bound_group());
    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::SCRIPT_SCENE_LIST_BYTES,
    );
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_LINK_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(PP_BOUND_UUID_BASE)),
            item: None,
            args: SceneArgs {
                ints: vec![-1],
                lists: vec![rules],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("scene list answer is past its budget".into()),
        "the over-budget getter is not the encoder's refusal"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_SCENE_LIST_BYTES
        ) - before,
        1,
        "the over-budget getter did not report the refusal on its id"
    );
}

/// The refusal's control: the same walk one rule-short of the budget answers
/// in full — 800 position rules over the 20-prim group, 16,000 answers of
/// one entry each, every one the prim's world position. A charge that
/// refused everything, or a walk that built the whole list before charging,
/// fails one of the two bound tests.
#[test]
fn the_getter_answer_answers_under_the_list_budget() {
    let rules: Vec<ListValue> = (0..800)
        .map(|_| ListValue::Int(crate::prim_params::PRIM_POSITION))
        .collect();
    let frame = pp_frame(pp_bound_group());
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_LINK_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(PP_BOUND_UUID_BASE)),
            item: None,
            args: SceneArgs {
                ints: vec![-1],
                lists: vec![rules],
                ..SceneArgs::default()
            },
        },
    );
    let SceneAnswer::Value(SceneValue::List(out)) = answer else {
        panic!("the under-budget getter did not answer its list: {answer:?}");
    };
    assert_eq!(out.len(), 16_000, "the getter answered the wrong count");
    assert!(
        out.iter().all(|item| matches!(item, ListValue::Vector(_))),
        "the getter answered a shape the position rule does not give"
    );
}

/// The getter walk's read cap through the frame's own answer (Q501's review
/// round): the byte charge bounds the answers built, and a rule the reader
/// does not answer builds none — a per-face rule like `PRIM_COLOR` contributes
/// no entry — so the walk counts its reads and stops on
/// `script.prim-params-get-reads`: the call is refused on that id with the
/// count it would have taken. The harness cannot reach the cap from a
/// recording: no captured script reads fifty-two thousand non-answering rules.
#[test]
fn the_getter_answer_refuses_past_the_read_cap() {
    // 52,429 PRIM_COLOR rules over the 20-prim group: the first 52,428 rules
    // read the group's 1,048,560 reads and the byte charge never trips, and
    // the 52,429th would take the reads to 1,048,580, past the 2^20 cap, so
    // it does not run.
    let rules: Vec<ListValue> = (0..52_429)
        .flat_map(|_| {
            [
                ListValue::Int(crate::prim_params::PRIM_COLOR),
                ListValue::Int(0),
            ]
        })
        .collect();
    let frame = pp_frame(pp_bound_group());
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::SCRIPT_PRIM_PARAMS_GET_READS,
    );
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_LINK_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(PP_BOUND_UUID_BASE)),
            item: None,
            args: SceneArgs {
                ints: vec![-1],
                lists: vec![rules],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("prim-params getter walk past its read cap".into()),
        "the capped getter is not the frame's refusal"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_PRIM_PARAMS_GET_READS
        ) - before,
        1,
        "the capped getter did not report the refusal on its id"
    );
}

/// The part's local rotation through the stored scene's own pose read, the
/// same read the recording's rotation lines name.
fn read_pp_rot(frame: &TerrainFrame, uuid: Uuid) -> [f32; 4] {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .objects
        .part_pose(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
        .local_rotation
}

/// One rotation as text, for a failure message.
fn pp_rot_text(rot: [f32; 4]) -> String {
    format!("({}, {}, {}, {})", rot[0], rot[1], rot[2], rot[3])
}

/// Bit equality of two rotations, every NaN equal to every NaN: the
/// recording's text cannot tell one NaN from another.
fn pp_same_rot(got: [f32; 4], want: [f32; 4]) -> bool {
    got.into_iter().zip(want).all(|(g, w)| pp_same_float(g, w))
}

fn pp_same_vec3(got: [f32; 3], want: [f32; 3]) -> bool {
    got.into_iter().zip(want).all(|(g, w)| pp_same_float(g, w))
}

fn pp_same_float(left: f32, right: f32) -> bool {
    (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
}

fn pp_vec_text(value: [f32; 3]) -> String {
    format!("({}, {}, {})", value[0], value[1], value[2])
}

/// The three values of one `*-scale` or `*-pos` line. The tool writes them
/// with its `F` — the .NET round-trip text — and every one of those texts
/// parses back to the exact float it names.
fn pp_vec3<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 3] {
    let mut value = [0f32; 3];
    for (index, slot) in value.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("a {what} line has no value {index}"));
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("a {what} value is not a number: {word}: {error}"));
    }
    value
}

/// The four values of one `*-textcolor` line.
fn pp_quad4<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 4] {
    let mut value = [0f32; 4];
    for (index, slot) in value.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("a {what} line has no value {index}"));
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("a {what} value is not a number: {word}: {error}"));
    }
    value
}

/// The four values of one `box-rot`, `root-rot` or `child-rot` line, in the
/// recording's order.
fn pp_rot_quad<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 4] {
    let mut rot = [0f32; 4];
    for (index, slot) in rot.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("a {what} line has no value {index}"));
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("a {what} value is not a number: {word}: {error}"));
    }
    assert!(words.next().is_none(), "a {what} line has extra words");
    rot
}

fn pp_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn pp_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
