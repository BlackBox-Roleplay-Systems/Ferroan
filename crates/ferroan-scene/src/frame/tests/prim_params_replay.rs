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
//! The recording holds ten sections. The first three are one per host state:
//! the lone prim with the script in it, the linkset with the script in the
//! root, and the same linkset with the script in the child, all three running
//! `prim-params.lsl` and its one case list. The next four are Q502's first
//! review round, each with a script of its own and a harness of its own, because
//! each witnesses something the 93-case script cannot leave visible on one part:
//! `flexi-curve` turns the root flexible and leaves it there and turns the
//! child flexible and then back to straight, so the two parts answer different
//! path curves under the `*-pathcurve` lines and the child's phantom bit
//! outlives its own turn-off under `*-phantom`; `slice-stamp` slices a child
//! from a script in the root and records `root-rezzed-stamp`, because a slice
//! on the pin moves no rez clock and a shape edit does; and
//! `type-throw-int` and `type-throw-vector` run a `PRIM_TYPE` whose conversion
//! leaves the syscall, so each records the kill — the say before the call, the
//! shout `TerminateWithError` makes, the dead script's own `status` line and
//! that it is off the run queue — and never the say after it. The last three are
//! the second review round's, on the two conversion boundaries a trim answers
//! the other way from and on a diagnostic a rule spoke before the throw that
//! stopped the script: `type-throw-hole` hands case 0's hole shape a
//! nonbreaking space and a zero, which the pin's `Convert.ToInt32` refuses, and
//! records a kill as the two above do; `type-carry-hollow` hands the hollow a
//! zero and a NUL, which the same conversion carries at the end of a number, and
//! records the say after the call and no kill — the two rows part in opposite
//! directions; and `type-throw-projector` puts a projector rule naming a texture
//! the prim does not carry immediately before the `PRIM_TYPE` whose shape code
//! is not a number, in one setter list, and records the warning the pin spoke
//! inside the call ahead of the kill that follows it. Every case's
//! answer is the script's own exact text — the shared exact-text V and F
//! renderers and the shared bit-exact list renderers R and Q — said with
//! `llSay` on channel 0, and the four ShoutError lines ride the debug channel
//! (2147483647) in the order the pin spoke them, three of them the walk's stops
//! and the fourth the projector's missing texture, each beside the case whose
//! call ran it, so an answer one ulp off, a clamp taken to a different bound, a
//! cap at the wrong limit, a rule that landed on the wrong part, a walk that
//! stopped at the wrong rule or shouted the wrong rule number, all fail the
//! compare byte for byte. The rotation writes ride the bit-exact
//! `box-rot`/`root-rot`/`child-rot` direct reads the recording carries around
//! each run, compared with `to_bits()` — LSL exposes no exact rotation text, so
//! the ulp forms `PRIM_ROT_LOCAL`'s raw store and `PRIM_ROTATION`'s
//! normalise-then-offset cannot ride the say channel. The scene-side lines
//! after each run — the scale, the world position, the three texts as UTF-8
//! hex, the text colour's four components, the path curve and the phantom bit —
//! are the reads the script cannot make of a part that is not its host, and the
//! bit-exact record of what the caps, the clamps and the conversions left
//! stored.
//!
//! Each section's host part also carries the pair the C# set seeds on it — a
//! texture named `PPNamedTexture` and a same-named notecard decoy ahead of
//! it (`pp_seed_host`) — so the `projector_name_found` case resolves its
//! texture by name through the inventory's own lookup, the one branch of
//! `resolve_texture_arg` the recording's UUID and miss cases cannot reach.
//! The case's said line carries the pin's own read-back of the resolved row:
//! the projector getter renders the stored asset id as the name of the
//! inventory row that holds it (`ConditionalTextureNameOrUUID`,
//! `LSLSystemAPI.cs` 9552-9562), so the line witnesses that the resolution
//! ran and that the render follows the pin — and cannot tell the texture's
//! asset id from the decoy's, both rows answering their one name. The two
//! resolver tests at the file's end witness what the said line cannot: the
//! returned id itself, over the type filter and over the order the walk is
//! given. The recording's head carries the four inventory-type values the
//! seeded rows write.
//!
//! `prim-params.lsl` is the script the first three sections are of and
//! `prim-params-cases.txt` the name and expression of every case; the
//! review-round sections carry scripts of their own —
//! `prim-params-flexi-curve.lsl`, `prim-params-slice-stamp.lsl`,
//! `prim-params-throw-int.lsl`, `prim-params-throw-vector.lsl`,
//! `prim-params-throw-hole.lsl`, `prim-params-carry-hollow.lsl` and
//! `prim-params-throw-projector.lsl` — and no case list. The recording's own
//! `script` line ties every section to its source by
//! hash, which the parse checks section by section, and `prim-params.sha256`
//! covers the recording.
//!
//! The rules the recording cannot carry are tested beside the replay — the
//! gone host's null-host answers (D181), which a recording cannot drive
//! because a part derezzed before its script rezzes never runs it at all, and
//! the walks' bounds (Q501's review round: the setter's application cap, the
//! getter's answer charge and its read cap; Q504's review round: the setter's
//! shout cap), which no recording reaches because the widest captured selection
//! answers under the budget and no captured script applies or reads fifty-two
//! thousand rules or misses a name a thousand times in one call — and the walk's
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

/// The review rounds' own sections' part and item ids, in the same family past
/// the first three's. The pin's harness picks its own for each of them and
/// records none of them — except the script's asset key on the sections whose
/// kill shout names it (`PhloxExecutionScheduler.cs` 3452-3476), so those carry
/// the pin's own key into the replay (`pp_throw_start`) and the others need no
/// id the recording does not hold.
const PP_FLEXI_ROOT_UUID: u128 = 0x5010_0006;
const PP_FLEXI_CHILD_UUID: u128 = 0x5010_0007;
const PP_FLEXI_ROOT_ITEM: u128 = 0x5010_0016;
const PP_SLICE_ROOT_UUID: u128 = 0x5010_0008;
const PP_SLICE_CHILD_UUID: u128 = 0x5010_0009;
const PP_SLICE_ROOT_ITEM: u128 = 0x5010_0017;
const PP_THROW_INT_UUID: u128 = 0x5010_0004;
const PP_THROW_INT_ITEM: u128 = 0x5010_0014;
const PP_THROW_VECTOR_UUID: u128 = 0x5010_0005;
const PP_THROW_VECTOR_ITEM: u128 = 0x5010_0015;
const PP_THROW_HOLE_UUID: u128 = 0x5010_000a;
const PP_THROW_HOLE_ITEM: u128 = 0x5010_0018;
const PP_CARRY_HOLLOW_UUID: u128 = 0x5010_000b;
const PP_CARRY_HOLLOW_ITEM: u128 = 0x5010_0019;
const PP_THROW_PROJECTOR_UUID: u128 = 0x5010_000c;
const PP_THROW_PROJECTOR_ITEM: u128 = 0x5010_001a;

/// The throw sections' own script asset keys (PrimParams.cs `PPThrowIntAsset`,
/// `PPThrowVectorAsset`, `PPThrowHoleAsset` and `PPThrowProjectorAsset`), in the
/// set's 50200000 family. These are the only ids the pin's harness does not
/// randomise: `TerminateWithError` names the asset in the shout it makes, so the
/// replay must run the script under the same key or its shout says a different
/// UUID than the recording's. The carrying section names nothing, so its own key
/// rides no line and the replay runs it under the nil one.
const PP_THROW_INT_ASSET: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0021;
const PP_THROW_VECTOR_ASSET: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0023;
const PP_THROW_HOLE_ASSET: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0025;
const PP_THROW_PROJECTOR_ASSET: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0029;

/// The bound tests' 20-prim group's UUID base, distinct from every recorded
/// id above and from the position replay's ids.
const PP_BOUND_UUID_BASE: u128 = 0x5010_0200;

/// The seeded pair on each section's host part (PrimParams.cs
/// `SeedPPNamedTexturePair`): the texture `projector_name_found` resolves by
/// name and the same-named notecard decoy ahead of it. The ids extend the
/// set's own 50200000 family, and the recording carries none of them: the
/// case's said line renders the resolved row's name through the pin's
/// read-back and never an id. The rows' type columns are not restated here —
/// they take the recording's head values.
const PP_SEED_TEXTURE_ASSET: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0003;
const PP_SEED_DECOY_ASSET: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0004;
const PP_SEED_TEXTURE_ITEM: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0011;
const PP_SEED_DECOY_ITEM: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0012;
const PP_SEED_TEXTURE_NAME: &str = "PPNamedTexture";

/// The order witness's own second same-named texture: a row no recording and
/// no case names, in the set's id family past the seeded pair's. The
/// resolver tests insert it beside the pair to tell the walk's first hit
/// from its last.
const PP_SECOND_TEXTURE_ASSET: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0005;
const PP_SECOND_TEXTURE_ITEM: u128 = 0x5020_0000_0000_4000_8000_0000_0000_0013;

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
    /// The part's path curve, by the pin's own `Extrusion` name
    /// (`PrimitiveBaseShape.cs` 68-74: `Straight` 16, `Curve1` 32, `Curve2` 48,
    /// `Flexible` 128). Neither the script nor any getter reads it —
    /// `getScriptPrimType` (8759-8793) answers `Straight` and `Flexible` alike —
    /// so the review round's two curve witnesses ride this line and nothing else
    /// can see them.
    pathcurve: Option<String>,
    /// The part's phantom bit, the only flag of the set whose script-visible
    /// reader is `llGetStatus`'s bit 16 and which turning flexible off never
    /// clears.
    phantom: Option<bool>,
}

/// One recorded section: its name, the hash of the script it ran, its said lines
/// in the order they fired with their channels, the rotation reads around its
/// run, the per-part scene state after it, and — on the sections that need them —
/// the script's asset key, the dead script's status, and the two facts about the
/// root's rez clock a slice witnesses.
struct PPSection {
    name: String,
    script: String,
    says: Vec<(i32, Vec<u8>)>,
    rots: Vec<(String, [f32; 4])>,
    states: Vec<(String, PPState)>,
    asset: Option<Uuid>,
    status: Option<String>,
    on_run_queue: Option<bool>,
    queue: Option<usize>,
    rezzed_stamp: Option<bool>,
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

    /// The dead script's `terminated=` text — the exception's own message and
    /// nothing else — out of the status line a throw section records. This is
    /// the text the pin's `TerminateWithError` carried, and the text Ferroan's
    /// `Refused` answer must carry with it.
    fn stop_text(&self) -> String {
        let status = self
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {} section records no status", self.name));
        status
            .split_once(" terminated=")
            .unwrap_or_else(|| {
                panic!(
                    "the {} section's status carries no terminate: {status}",
                    self.name
                )
            })
            .1
            .to_owned()
    }
}

/// The recording and its input files, every tie checked: the digest over the
/// recording, the pin, the engine, the script hash of every section against its
/// own source, the head's four inventory-type values, and the shape — every
/// section in the order the oracle runs them, the first three with one said line
/// per case per section plus the four debug-channel shouts, the rotation reads
/// around every run of the first three and the scene state after it, and the
/// review rounds' sections with the says each one holds and, where the pin
/// stopped the script, the kill and the status beside them.
fn prim_params_recording() -> PrimParamsRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/prim-params.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/prim-params.sha256");
    assert_eq!(
        pp_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/prim-params.lsl");
    let flexi_curve =
        include_str!("../../../../../fixtures/script-oracle/prim-params-flexi-curve.lsl");
    let slice_stamp =
        include_str!("../../../../../fixtures/script-oracle/prim-params-slice-stamp.lsl");
    let throw_int = include_str!("../../../../../fixtures/script-oracle/prim-params-throw-int.lsl");
    let throw_vector =
        include_str!("../../../../../fixtures/script-oracle/prim-params-throw-vector.lsl");
    let throw_hole =
        include_str!("../../../../../fixtures/script-oracle/prim-params-throw-hole.lsl");
    let carry_hollow =
        include_str!("../../../../../fixtures/script-oracle/prim-params-carry-hollow.lsl");
    let throw_projector =
        include_str!("../../../../../fixtures/script-oracle/prim-params-throw-projector.lsl");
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

    let mut atype_texture: Option<i32> = None;
    let mut atype_notecard: Option<i32> = None;
    let mut itype_texture: Option<i32> = None;
    let mut itype_notecard: Option<i32> = None;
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
                    script: String::new(),
                    says: Vec::new(),
                    rots: Vec::new(),
                    states: Vec::new(),
                    asset: None,
                    status: None,
                    on_run_queue: None,
                    queue: None,
                    rezzed_stamp: None,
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
                current_pp_section(&mut sections).script = hash.to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
            }
            // The two throw sections' own lines. `status` carries the pin's
            // harness reading of the dead script verbatim, spaces and all, so it
            // is taken as the rest of the line and not as words.
            Some("asset") => {
                let key = words
                    .next()
                    .unwrap_or_else(|| panic!("an asset line has no key"));
                let key = Uuid::parse_str(key)
                    .unwrap_or_else(|error| panic!("the asset is not a UUID: {error}"));
                assert!(words.next().is_none(), "an asset line has extra words");
                let section = current_pp_section(&mut sections);
                assert!(
                    section.asset.is_none(),
                    "the {} section records two asset lines",
                    section.name
                );
                section.asset = Some(key);
            }
            Some("status") => {
                let rest = line
                    .split_once(' ')
                    .map(|(_, rest)| rest)
                    .unwrap_or_else(|| panic!("a status line has no text"));
                current_pp_section(&mut sections).status = Some(rest.to_owned());
            }
            Some("on-run-queue") => {
                let value = words
                    .next()
                    .unwrap_or_else(|| panic!("an on-run-queue line has no boolean"));
                let value = pp_bool(value, "on-run-queue");
                assert!(
                    words.next().is_none(),
                    "an on-run-queue line has extra words"
                );
                current_pp_section(&mut sections).on_run_queue = Some(value);
            }
            Some("queue") => {
                let value = words
                    .next()
                    .unwrap_or_else(|| panic!("a queue line has no count"));
                let count: usize = value.parse().unwrap_or_else(|error| {
                    panic!("a queue count is not a number: {value}: {error}")
                });
                assert!(words.next().is_none(), "a queue line has extra words");
                current_pp_section(&mut sections).queue = Some(count);
            }
            Some(prefix @ ("atype" | "itype")) => {
                let kind = words
                    .next()
                    .unwrap_or_else(|| panic!("an {prefix} line has no enum name"));
                let value = words
                    .next()
                    .unwrap_or_else(|| panic!("an {prefix} line has no value"));
                let value: i32 = value.parse().unwrap_or_else(|error| {
                    panic!("an {prefix} value is not a number: {value}: {error}")
                });
                assert!(words.next().is_none(), "an {prefix} line has extra words");
                match (prefix, kind) {
                    ("atype", "texture") => {
                        assert!(
                            atype_texture.is_none(),
                            "the recording holds two atype texture lines"
                        );
                        atype_texture = Some(value);
                    }
                    ("atype", "notecard") => {
                        assert!(
                            atype_notecard.is_none(),
                            "the recording holds two atype notecard lines"
                        );
                        atype_notecard = Some(value);
                    }
                    ("itype", "texture") => {
                        assert!(
                            itype_texture.is_none(),
                            "the recording holds two itype texture lines"
                        );
                        itype_texture = Some(value);
                    }
                    ("itype", "notecard") => {
                        assert!(
                            itype_notecard.is_none(),
                            "the recording holds two itype notecard lines"
                        );
                        itype_notecard = Some(value);
                    }
                    (_, other) => panic!("the recording holds an unknown {prefix} {other}"),
                }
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
            Some(word) if word.ends_with("-rezzed-stamp") => {
                // The slice section's one line that is not a part's state: whether
                // the run moved the root's rez clock. A stamp's own value is the
                // wall clock and no two runs answer the same one, so the recording
                // carries the boolean and not the tick, and the replay compares
                // its own clock the same way.
                let value = words
                    .next()
                    .unwrap_or_else(|| panic!("a {word} line has no boolean"));
                let value = pp_bool(value, word);
                assert!(words.next().is_none(), "a {word} line has extra words");
                let section = current_pp_section(&mut sections);
                assert!(
                    section.rezzed_stamp.is_none(),
                    "the {} section records two rezzed-stamp lines",
                    section.name
                );
                section.rezzed_stamp = Some(value);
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
                    "pathcurve" => {
                        // The set spells the curve through the pin's own
                        // `Extrusion` (`PrimitiveBaseShape.cs` 68-74), so the
                        // line carries the name and not the stored byte.
                        state.pathcurve = Some(
                            words
                                .next()
                                .unwrap_or_else(|| panic!("a {word} line has no extrusion name"))
                                .to_owned(),
                        );
                    }
                    "phantom" => {
                        let value = words
                            .next()
                            .unwrap_or_else(|| panic!("a {word} line has no boolean"));
                        state.phantom = Some(pp_bool(value, word));
                    }
                    other => panic!("unknown {other} line in prim-params.txt: {line}"),
                }
                assert!(words.next().is_none(), "a {word} line has extra words");
            }
            None => panic!("an empty line in prim-params.txt"),
        }
    }

    assert_eq!(
        sections.len(),
        10,
        "the recording holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "box",
            "linkset-root",
            "linkset-child",
            "flexi-curve",
            "slice-stamp",
            "type-throw-int",
            "type-throw-vector",
            "type-throw-hole",
            "type-carry-hollow",
            "type-throw-projector",
        ],
        "the recording's sections are not the three host states and the review \
         rounds' seven runs, in the order the oracle runs them"
    );

    // Every section is the recording of the source the set ships for it, which
    // is what ties the review-round sections to their own scripts and not to
    // `prim-params.lsl`.
    for (section, source) in sections.iter().zip([
        script,
        script,
        script,
        flexi_curve,
        slice_stamp,
        throw_int,
        throw_vector,
        throw_hole,
        carry_hollow,
        throw_projector,
    ]) {
        assert_eq!(
            section.script,
            pp_sha256(source.as_bytes()),
            "the {} section is not the recording of its own script",
            section.name
        );
    }

    // The three host-state sections run the case list, and the four debug-channel
    // lines they carry are the walk's three stops and the projector's missing
    // texture: no shape case of the list shouts, `type_sculpt_unknown_name` and
    // `type_sculpt_nil_after_box` included, because case 7's sculpt helper
    // (8930-8962) returns silently on a nil map id.
    for section in sections.iter().take(3) {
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
        "the box section records one part state"
    );
    for section in sections.iter().skip(1).take(2) {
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
        let want: &[&str] = match section.name.as_str() {
            "box" => &["box"],
            "linkset-root" | "linkset-child" | "flexi-curve" => &["root", "child"],
            "slice-stamp" => &["child"],
            _ => &[],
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
                    && state.color.is_some()
                    && state.pathcurve.is_some()
                    && state.phantom.is_some(),
                "the {} section's {} state is missing a field",
                section.name,
                label
            );
        }
    }

    // The two runs that reach their end say their script's one line and shout
    // nothing, and carry no rotation reads: neither writes a rotation.
    for section in sections.iter().skip(3).take(2) {
        assert_eq!(
            section.rots.len(),
            0,
            "the {} section records {} rotation lines",
            section.name,
            section.rots.len()
        );
        assert_eq!(
            section.says.len(),
            1,
            "the {} section said {} lines, not its script's one",
            section.name,
            section.says.len()
        );
        assert_eq!(
            section.says[0].0, 0,
            "the {} section's one line did not ride channel 0",
            section.name
        );
    }
    // The slice section's own witness: whether the run moved the root's rez
    // clock. The recorder reads it before and after, so a section that carries no
    // line here was not written by the run this replay is of.
    assert!(
        sections[4].rezzed_stamp.is_some(),
        "the slice-stamp section records no root-rezzed-stamp line"
    );
    assert_eq!(
        sections[4].rezzed_stamp,
        Some(false),
        "the pin's `UpdateSlice` (SceneObjectPart.cs 5244-5289) sets no Rezzed, \
         so a slice on a child does not restart the root's autoreturn clock the \
         way a shape edit does; the recording says it moved"
    );
    for section in sections
        .iter()
        .filter(|section| section.name != "slice-stamp")
    {
        assert!(
            section.rezzed_stamp.is_none(),
            "the {} section slices nothing and records a rezzed stamp",
            section.name
        );
    }

    // The carrying section: the pin read the hollow, wrote the shape and let the
    // script run on to its next statement, so the section holds both of the
    // script's says on channel 0 and nothing about the script's death. It is the
    // review's row that parts the other way from the four below, and a recording
    // that carried a status here would be a kill the pin never made.
    let carrying = pp_section_named(&sections, "type-carry-hollow");
    assert!(
        carrying.status.is_none()
            && carrying.asset.is_none()
            && carrying.on_run_queue.is_none()
            && carrying.queue.is_none(),
        "the {} section records the death of a script the pin did not stop",
        carrying.name
    );
    assert_eq!(
        carrying.says.len(),
        2,
        "the {} section said {} lines, not the one before the call and the one \
         after it",
        carrying.name,
        carrying.says.len()
    );
    for (channel, _) in &carrying.says {
        assert_eq!(
            *channel, 0,
            "the {} section said on channel {channel}, not on channel 0",
            carrying.name
        );
    }

    // The four sections whose conversion left the syscall: the script the pin
    // stopped, under the asset key its own kill shout names, off the run queue,
    // with the say after the call never made. The `terminated=` text the status
    // line carries is the .NET exception's own and the tests below compare it
    // against Ferroan's, so it is not restated here.
    for name in [
        "type-throw-int",
        "type-throw-vector",
        "type-throw-hole",
        "type-throw-projector",
    ] {
        let section = pp_section_named(&sections, name);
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
            section.on_run_queue,
            Some(false),
            "the {} section's script is still on the run queue",
            section.name
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section's script left something on the run queue",
            section.name
        );
        assert!(
            section.asset.is_some(),
            "the {} section records no asset, so its kill shout names nothing",
            section.name
        );
        assert!(
            section.says.len() >= 2,
            "the {} section said {} lines, not the say before the call and the \
             kill's shout",
            section.name,
            section.says.len()
        );
        assert_eq!(
            section.says[0].0, 0,
            "the {} section's first line is not the say before the call",
            section.name
        );
        // The kill is the last line the run spoke, whatever rode ahead of it.
        let kill = section.says.len() - 1;
        assert_eq!(
            section.says[kill].0, PP_DEBUG_CHANNEL,
            "the {} section's kill shout did not ride the debug channel",
            section.name
        );
        // The pin's own two lines agree: the shout `TerminateWithError` speaks
        // carries the same text the status line's `terminated=` reads, so the two
        // together witness the exception's text and not one spelling of it.
        let shout = String::from_utf8_lossy(&section.says[kill].1).into_owned();
        let message = shout
            .rsplit_once(" stopped: ")
            .unwrap_or_else(|| {
                panic!(
                    "the {} section's kill shout is not the stop's: {shout}",
                    section.name
                )
            })
            .1
            .to_owned();
        assert!(
            status.contains(&format!("terminated={message}")),
            "the {} section's status does not carry the text its kill shout speaks",
            section.name
        );
    }

    // The review's third row: the projector rule's warning is a line of its own,
    // spoken inside the call and ahead of the throw that stopped the script, so
    // the section holds three lines and the one between the say and the kill is
    // not the stop's. The bytes are the tests below's business; this holds the
    // shape, because a setter that answered the throw alone would record two.
    let projector = pp_section_named(&sections, "type-throw-projector");
    assert_eq!(
        projector.says.len(),
        3,
        "the {} section said {} lines, not the say before the call, the warning \
         the projector rule spoke and the kill's shout",
        projector.name,
        projector.says.len()
    );
    assert_eq!(
        projector.says[1].0, PP_DEBUG_CHANNEL,
        "the {} section's warning did not ride the debug channel",
        projector.name
    );
    assert!(
        !String::from_utf8_lossy(&projector.says[1].1).contains(" stopped: "),
        "the {} section's first shout is the kill's and not the warning the \
         projector rule spoke before the throw",
        projector.name
    );
    // The seeded pair's two asset-type values are the pin's own enum reads
    // and the replay's rows write them: the texture's must be the constant
    // `resolve_texture_arg` filters on, or the found case would answer the
    // miss, and the decoy's must differ from it, or the decoy would pass the
    // filter and the resolver tests' expected id would be the decoy's.
    assert_eq!(
        atype_texture,
        Some(ASSET_TYPE_TEXTURE),
        "the pin's recorded AssetType.Texture is not the i32 frame.rs filters the inventory's asset_type on"
    );
    assert_ne!(
        atype_notecard, atype_texture,
        "the pin's recorded AssetType.Notecard equals AssetType.Texture; the seeded decoy would pass the type filter"
    );
    PrimParamsRecording {
        script,
        flexi_curve,
        slice_stamp,
        throw_int,
        throw_vector,
        throw_hole,
        carry_hollow,
        throw_projector,
        atype_texture: atype_texture.expect("the recording carries no atype texture line"),
        atype_notecard: atype_notecard.expect("the recording carries no atype notecard line"),
        itype_texture: itype_texture.expect("the recording carries no itype texture line"),
        itype_notecard: itype_notecard.expect("the recording carries no itype notecard line"),
        sections,
    }
}

/// One section of the parse by name. The shape assertions above pin the names
/// and their order, so this only answers the ones the tests below reach for.
fn pp_section_named<'a>(sections: &'a [PPSection], name: &str) -> &'a PPSection {
    sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

/// The recording, the scripts its sections ran and the head's four
/// inventory-type values. The review rounds' runs are tied to their sections by
/// the `script` line above each, which the parse checks against these sources.
struct PrimParamsRecording {
    script: &'static str,
    flexi_curve: &'static str,
    slice_stamp: &'static str,
    throw_int: &'static str,
    throw_vector: &'static str,
    throw_hole: &'static str,
    carry_hollow: &'static str,
    throw_projector: &'static str,
    atype_texture: i32,
    atype_notecard: i32,
    itype_texture: i32,
    itype_notecard: i32,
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
/// carry the same scoped allow. The three section tests apply `pp_seed_host`
/// to the host part beside it, as the C# set seeds each host after it is
/// created.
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

/// The pair the C# set seeds on each section's host part
/// (`SeedPPNamedTexturePair`, PrimParams.cs): the texture the
/// `projector_name_found` case resolves by name, and the same-named notecard
/// decoy ahead of it, in the C#'s own seed order. Both type columns take the
/// recording's head values, the ids are the set's own, and the fields the
/// lookup reads are all the rows carry — the pin's `TaskInventoryItem` holds
/// more, and nothing this replay answers reads it.
///
/// What the pair witnesses splits by what can tell the two rows apart. The
/// recording's found case witnesses the resolution end to end: the pin stores
/// the resolved texture's asset id, and its projector getter renders the
/// stored id as the name of the row holding it (`ConditionalTextureNameOrUUID`,
/// `LSLSystemAPI.cs` 9552-9562, whose `InventoryName` reverse lookup at
/// 7176-7188 takes no type column), so the case's said line refuses a
/// resolver that misses the name and a getter that renders the stored key.
/// It cannot witness the type gate: a resolver that dropped the gate would
/// store the decoy's asset id, and the read-back would render the decoy's
/// name — the same string. The two resolver tests at the file's end witness
/// the gate and the walk's order on the returned id itself, which no said
/// line carries.
fn pp_seed_rows(recording: &PrimParamsRecording) -> Vec<InventoryItem> {
    let mut decoy = crate::xml::blank_item(1);
    decoy.item_id = Uuid::from_u128(PP_SEED_DECOY_ITEM);
    decoy.asset_id = Uuid::from_u128(PP_SEED_DECOY_ASSET);
    decoy.name = PP_SEED_TEXTURE_NAME.to_owned();
    decoy.inv_type = recording.itype_notecard;
    decoy.asset_type = recording.atype_notecard;
    let mut texture = crate::xml::blank_item(1);
    texture.item_id = Uuid::from_u128(PP_SEED_TEXTURE_ITEM);
    texture.asset_id = Uuid::from_u128(PP_SEED_TEXTURE_ASSET);
    texture.name = PP_SEED_TEXTURE_NAME.to_owned();
    texture.inv_type = recording.itype_texture;
    texture.asset_type = recording.atype_texture;
    vec![decoy, texture]
}

/// The pair on the host part, as the C# set seeds each host after it is
/// created. The C# pair goes in through `RestoreInventoryItems`
/// (`SceneObjectPartInventory.cs` 1117), which carries no name check, because
/// `AddInventoryItem`'s name resolution renames a collision (`990`, `1011`)
/// and the two must share the name to be a pair.
fn pp_seed_host(part: &mut ObjectPart, recording: &PrimParamsRecording) {
    part.items.extend(pp_seed_rows(recording));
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

/// The region start of one stored item that the pin's own syscall threw out of,
/// for the two throw sections. The script stops where the exception left the
/// syscall, so the outcome is the kill's refusal and the notes carry the say
/// before the call, the shout `TerminateWithError` makes on the debug channel,
/// and then the kill itself — the loop ends on that note rather than on a count,
/// because a dead session's notes are the drive's and the kill's and nothing
/// else. The asset key is the section's own, which is what the shout names.
fn pp_throw_start(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    asset: Uuid,
    source: &str,
) -> (Vec<HostSay>, String, String) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: asset,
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
    let refused = match outcome {
        RegionScriptOutcome::Refused(text) => text,
        other => panic!("the throw section did not stop the script: {other:?}"),
    };
    let mut says = Vec::new();
    loop {
        match rx.recv_timeout(PRIM_PARAMS_WAIT) {
            Ok(RegionNote::Says(mut notes)) => says.append(&mut notes),
            Ok(RegionNote::Killed { message }) => return (says, refused, message),
            Ok(other) => panic!("the sink got {other:?}"),
            Err(error) => panic!("the kill note never arrived: {error}"),
        }
    }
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
        pathcurve: Some(pp_extrusion_name(part.shape.path_curve)),
        phantom: Some(part.flags & crate::prim_flags::PHANTOM != 0),
    }
}

/// The pin's own `Extrusion` name for a stored path curve
/// (`PrimitiveBaseShape.cs` 68-74), which is what the recording's `-pathcurve`
/// line spells. A curve outside the four is a Ferroan bug, not a spelling
/// difference, so it fails here rather than reading as a name.
fn pp_extrusion_name(curve: u8) -> String {
    let name = match curve {
        16 => "Straight",
        32 => "Curve1",
        48 => "Curve2",
        128 => "Flexible",
        other => panic!("the stored path curve {other} is not one of the pin's four"),
    };
    name.to_owned()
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
    let want_curve = want
        .pathcurve
        .as_deref()
        .expect("the recording's path curve");
    let got_curve = got.pathcurve.as_deref().expect("the replay's path curve");
    assert_eq!(
        got_curve, want_curve,
        "the {what} path curve is {got_curve}, the recording's is {want_curve}"
    );
    assert_eq!(
        got.phantom, want.phantom,
        "the {what} phantom bit is {:?}, the recording's is {:?}",
        got.phantom, want.phantom
    );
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
    let mut part = pp_part(
        uuid,
        "PPPrim",
        PP_AT,
        PP_IDENTITY,
        [0.0; 3],
        PP_DEFAULT_BOX_SCALE,
        1,
        Some(PP_ITEM_BOX),
    );
    pp_seed_host(&mut part, &recording);
    let frame = pp_frame(vec![part]);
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
    let mut root = pp_part(
        root_uuid,
        "PPRoot",
        PP_AT,
        PP_ROOT_ROT,
        [0.0; 3],
        PP_UNIT_SCALE,
        1,
        Some(PP_ITEM_ROOT),
    );
    pp_seed_host(&mut root, &recording);
    let frame = pp_frame(vec![
        root,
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
    let mut child = pp_part(
        child_uuid,
        "PPChild",
        PP_AT,
        PP_IDENTITY,
        PP_CHILD_OFFSET,
        PP_UNIT_SCALE,
        2,
        Some(PP_ITEM_CHILD),
    );
    pp_seed_host(&mut child, &recording);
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
        child,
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

/// The review round's flexible-curve run (Q502's FIX 3 and FIX 5): the root
/// turned flexible and left there, the child turned flexible and then back to
/// straight, over the same two-prim linkset the two linkset sections run. Neither
/// curve is script-visible — `getScriptPrimType` (8759-8793) answers `Straight`
/// and `Flexible` alike — so the recording's two `*-pathcurve` lines are the only
/// read that tells the two parts apart, and the child's `*-phantom` is the
/// witness that the pin never clears the bit 8128 set: the child turns flexible
/// off and keeps it.
#[test]
fn the_flexi_curve_section_matches_the_phlox_recording() {
    let recording = prim_params_recording();
    let section = recording.section("flexi-curve");
    let root_uuid = Uuid::from_u128(PP_FLEXI_ROOT_UUID);
    let child_uuid = Uuid::from_u128(PP_FLEXI_CHILD_UUID);
    // No seeded texture pair: `AddPPLinkset` for this section seeds nothing, and
    // no rule of the run resolves a name.
    let frame = pp_frame(vec![
        pp_part(
            root_uuid,
            "PPRoot",
            PP_AT,
            PP_ROOT_ROT,
            [0.0; 3],
            PP_UNIT_SCALE,
            1,
            Some(PP_FLEXI_ROOT_ITEM),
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
    let (says, notes) =
        start_pp_script(&frame, root_uuid, PP_FLEXI_ROOT_ITEM, recording.flexi_curve);
    assert_pp_said("flexi-curve", &section.says, &says);
    assert_pp_said("flexi-curve sink", &section.says, &notes);
    assert_pp_state("root", section.state("root"), &pp_state(&frame, root_uuid));
    assert_pp_state(
        "child",
        section.state("child"),
        &pp_state(&frame, child_uuid),
    );
}

/// The review round's slice run (Q502's FIX 4): `PRIM_SLICE` on a child from a
/// script in the root, so the part the write lands on is not the root's.
/// `UpdateSlice` (`SceneObjectPart.cs` 5244-5289) sets no `Rezzed` and fires no
/// changed event, while `UpdateShape` stamps the root's at 5236-5237 — and the
/// recording carries a boolean rather than the clock, because a stamp's own value
/// is the wall clock and no two runs answer the same one. The replay reads the
/// root's clock before and after and compares the boolean the run left, which is
/// the same fact the recording holds and not a restatement of it.
#[test]
fn the_slice_stamp_section_matches_the_phlox_recording() {
    let recording = prim_params_recording();
    let section = recording.section("slice-stamp");
    let root_uuid = Uuid::from_u128(PP_SLICE_ROOT_UUID);
    let child_uuid = Uuid::from_u128(PP_SLICE_CHILD_UUID);
    let frame = pp_frame(vec![
        pp_part(
            root_uuid,
            "PPRoot",
            PP_AT,
            PP_ROOT_ROT,
            [0.0; 3],
            PP_UNIT_SCALE,
            1,
            Some(PP_SLICE_ROOT_ITEM),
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
    let root_local = frame
        .objects
        .local_id_of_uuid(root_uuid)
        .expect("the root is live");
    let before = frame.objects.rezzed_for_test(root_local);
    let (says, notes) =
        start_pp_script(&frame, root_uuid, PP_SLICE_ROOT_ITEM, recording.slice_stamp);
    assert_pp_said("slice-stamp", &section.says, &says);
    assert_pp_said("slice-stamp sink", &section.says, &notes);
    let after = frame.objects.rezzed_for_test(root_local);
    assert_eq!(
        section.rezzed_stamp,
        Some(after != before),
        "the replay {} the root's rez clock and the pin's slice did not",
        if after != before { "moved" } else { "left" }
    );
    assert_pp_state(
        "child",
        section.state("child"),
        &pp_state(&frame, child_uuid),
    );
}

/// The review round's first throw run (Q502's FIX 2): `PRIM_TYPE`'s
/// `Convert.ToInt32` on a string that is not a number. The pin's case
/// (`LSLSystemAPI.cs` 8395-8486) carries no `try`/`catch`, so the
/// `FormatException` left the syscall, `SyscallShim.Call` rethrew it
/// (`SyscallShim.cs` 1218-1228) and the scheduler stopped the script
/// (`PhloxExecutionScheduler.cs` 1441-1449) — the say after the call never ran,
/// and neither did any later rule. The recording holds the pin's own exception
/// text twice, once in the shout `TerminateWithError` makes and once in the dead
/// script's `terminated=`, and this compares Ferroan's refusal and its kill note
/// against both.
#[test]
fn the_type_throw_int_section_matches_the_phlox_recording() {
    pp_throw_section(
        "type-throw-int",
        PP_THROW_INT_UUID,
        PP_THROW_INT_ITEM,
        PP_THROW_INT_ASSET,
    )
}

/// The review round's second throw run (Q502's FIX 2): the `(Vector3)` cast on a
/// cut that is not a vector, with the rule at its full length so the throw is the
/// conversion and not the pin's `break` on a short remainder — which
/// `type_short_box` already holds as a skip. The cast fails at 8409, after the
/// shape code at 8398 and the hole shape at 8408 and before any shape write, so
/// the part is untouched here as it is in the first.
#[test]
fn the_type_throw_vector_section_matches_the_phlox_recording() {
    pp_throw_section(
        "type-throw-vector",
        PP_THROW_VECTOR_UUID,
        PP_THROW_VECTOR_ITEM,
        PP_THROW_VECTOR_ASSET,
    )
}

/// The second review round's hole-shape run: case 0's hole shape
/// (8408) carrying the string `llUnescapeURL("%C2%A00")` answers — a
/// nonbreaking space and a zero, which `Uri.UnescapeDataString` (16026) decodes
/// and `Convert.ToInt32` refuses. The script dies where `type-throw-int` dies,
/// and a setter that trimmed the text before it parsed would carry the zero,
/// write the shape and say the line after the call.
#[test]
fn the_type_throw_hole_section_matches_the_phlox_recording() {
    pp_throw_section(
        "type-throw-hole",
        PP_THROW_HOLE_UUID,
        PP_THROW_HOLE_ITEM,
        PP_THROW_HOLE_ASSET,
    )
}

/// The second review round's carrying run: the hollow of case 0
/// (8410) carrying `llUnescapeURL("0%00")`, a zero and a NUL, which the pin's
/// `Convert.ToDouble` takes at the end of a number. The shape write runs and the
/// script says the line after the call, so this is the row that parts the other
/// way from the four kills: a setter whose grammar refuses the NUL would answer
/// it with a kill of its own and the recording would hold two says where the pin
/// spoke none.
#[test]
fn the_type_carry_hollow_section_matches_the_phlox_recording() {
    let recording = prim_params_recording();
    let section = recording.section("type-carry-hollow");
    let uuid = Uuid::from_u128(PP_CARRY_HOLLOW_UUID);
    let frame = pp_frame(vec![pp_part(
        uuid,
        "PPPrim",
        PP_AT,
        PP_IDENTITY,
        [0.0; 3],
        PP_DEFAULT_BOX_SCALE,
        1,
        Some(PP_CARRY_HOLLOW_ITEM),
    )]);
    let (says, notes) = start_pp_script(&frame, uuid, PP_CARRY_HOLLOW_ITEM, recording.carry_hollow);
    assert_pp_said("type-carry-hollow", &section.says, &says);
    assert_pp_said("type-carry-hollow sink", &section.says, &notes);
}

/// The second review round's projector run: a projector rule
/// naming a texture the prim does not carry, immediately before the `PRIM_TYPE`
/// whose shape code is not a number, in one setter list. The pin's
/// `PrimSetProjector` (7693-7721) resolves the name through
/// `FindInventoryItem`, finds no row, shouts `Could not find texture` through
/// the debug channel (7701 into 662) and returns without writing, the walk runs
/// on to 8398 and the conversion throws there. The recording holds the warning
/// and the kill in that order, so a setter that answered the throw alone would
/// drop the diagnostic it had already issued.
#[test]
fn the_type_throw_projector_section_matches_the_phlox_recording() {
    pp_throw_section(
        "type-throw-projector",
        PP_THROW_PROJECTOR_UUID,
        PP_THROW_PROJECTOR_ITEM,
        PP_THROW_PROJECTOR_ASSET,
    )
}

/// One throw section against the recording: the script's asset key is the
/// section's own, because the kill shout names it, and the run's three answers
/// are the says, the refusal and the kill's text. All three must be the pin's —
/// the two texts are the .NET exception's own, and the say after the call is
/// absent from the recording because it never ran. A section whose rule spoke
/// before the throw carries that shout among the says, ahead of the kill's.
fn pp_throw_section(name: &str, part_uuid: u128, item: u128, asset: u128) {
    let recording = prim_params_recording();
    let section = recording.section(name);
    let uuid = Uuid::from_u128(part_uuid);
    let asset = Uuid::from_u128(asset);
    let frame = pp_frame(vec![pp_part(
        uuid,
        "PPPrim",
        PP_AT,
        PP_IDENTITY,
        [0.0; 3],
        PP_DEFAULT_BOX_SCALE,
        1,
        Some(item),
    )]);
    let source = match name {
        "type-throw-int" => recording.throw_int,
        "type-throw-vector" => recording.throw_vector,
        "type-throw-hole" => recording.throw_hole,
        "type-throw-projector" => recording.throw_projector,
        other => panic!("the {other} section does not throw"),
    };
    let (says, refused, killed) = pp_throw_start(&frame, uuid, item, asset, source);
    assert_eq!(
        refused,
        section.stop_text(),
        "the {name} script's refusal is not the exception the pin's status carries"
    );
    assert_eq!(
        killed,
        section.stop_text(),
        "the {name} script's kill is not the exception the pin's status carries"
    );
    assert_eq!(
        asset,
        section.asset.expect("the section records its asset"),
        "the replay's asset constant is not the asset the {name} section's kill \
         shout names, so its shout says a different key than the pin's"
    );
    assert_pp_said(name, &section.says, &says);
    // The conversion that threw is the first read of the case (8398 for the
    // string, 8409 for the cast), before `SetPrimitiveShapeParamsCommon` writes
    // anything, so the part keeps the shape it was rezzed with.
    let state = pp_state(&frame, uuid);
    assert_eq!(
        state.pathcurve.as_deref(),
        Some("Straight"),
        "the {name} run wrote the part's path curve before it threw"
    );
    assert_eq!(
        state.phantom,
        Some(false),
        "the {name} run set the part's phantom flag before it threw"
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

/// The groups the frame would save right now, drained the way the region's own
/// backup writer drains it: everything due, forced, over the flat terrain's
/// clock. The camera replay's `part_camera_backup` is the same figure over a
/// frame built with different settings, and this is the second reader of it.
fn pp_backup(frame: &TerrainFrame) -> crate::persist::PreparedBackup {
    frame.objects.collect_backup(
        i64::MAX,
        &crate::persist::BackupPolicy {
            use_backup: true,
            periodic: true,
            every_n_frames: 200,
            min_ticks: 1,
            max_ticks: 1,
        },
        true,
        true,
        &mut || 0,
    )
}

/// The review's persistence witness: a clean box that takes `PRIM_TYPE` case 7's
/// sculpt miss, which stores the curve and marks no group. The review asks for
/// the two outcomes a clean, already-backed-up box tells apart — the live curve
/// preserved, the group left out of the store — and no said line carries either.
/// The pin's helper returns at 8942 without speaking, so the walk answers the
/// void and the recording's own read-back is a getter (`WTypeSculptNil`'s
/// `GP([9])`) the miss leaves alone; whether the group reaches the store is a
/// fact about `ProcessBackup`'s gate, which no script can read. The frame is
/// built with nothing to save, so the first backup answers empty and a second
/// one can only answer with a group this write put there.
#[test]
fn a_quiet_curve_write_leaves_a_clean_box_out_of_the_next_backup() {
    let uuid = Uuid::from_u128(PP_BOX_UUID);
    let frame = pp_frame(vec![pp_part(
        uuid,
        "PPPrim",
        PP_AT,
        PP_IDENTITY,
        [0.0; 3],
        PP_DEFAULT_BOX_SCALE,
        1,
        None,
    )]);
    // The frame as built must hold nothing to save, or the assertion after the
    // write would be measuring the admission rather than the row.
    assert!(
        pp_backup(&frame).batch.save.is_empty(),
        "the frame admits a group dirty before any write ran, so this test cannot tell the quiet curve's silence from an admission's"
    );
    // `WTypeSculptNil`'s second rule: case 7 on a name no inventory row carries,
    // so `resolve_texture_arg` answers the miss the helper's `return` follows.
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(uuid),
            item: None,
            args: SceneArgs {
                lists: vec![vec![
                    ListValue::Int(crate::prim_params::PRIM_TYPE),
                    ListValue::Int(7),
                    ListValue::Text(b"PPNoSuchTexture".to_vec()),
                    ListValue::Int(1),
                ]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the sculpt miss does not answer the pin's void, which the helper's silent 8942 return leaves the walk to"
    );
    // The first outcome: 8481's assignment survived the `return`, so the box
    // keeps a tube's curve over its old profile.
    assert_eq!(
        pp_state(&frame, uuid).pathcurve.as_deref(),
        Some("Curve1"),
        "the sculpt miss left the box's path curve alone, but 8481 assigned Curve1 before the helper's 8942 return"
    );
    // The second outcome, and the one the edit's own flag decides: `UpdateShape`
    // is the only writer of `HasGroupChanged` (5239), so a root this write did
    // not stamp stays out of the dirty set and the next backup takes nothing.
    assert!(
        pp_backup(&frame).batch.save.is_empty(),
        "the quiet curve write collected a group into a save of its own; the pin's case-7 miss runs no `UpdateShape`, so `ProcessBackup`'s `HasGroupChanged` gate (SceneObjectGroup.cs 3291) leaves the box out"
    );
    // The control, which is what tells the two outcomes apart from a write that
    // stored nothing at all: an edit that dirty the group the way a description
    // change would, and the backup then carries that edit beside the curve the
    // quiet write left. The stored part takes the byte either way.
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .expect("the box is live");
    assert!(
        frame
            .objects
            .set_text(local, None, Some("PPQuietCurve".to_owned())),
        "the dirtying edit was refused"
    );
    let saved = pp_backup(&frame);
    let part = saved
        .batch
        .save
        .iter()
        .flat_map(|group| group.parts.iter())
        .find(|part| part.uuid == uuid)
        .unwrap_or_else(|| {
            panic!(
                "the backup carries no part for the box; it saved {} groups",
                saved.batch.save.len()
            )
        });
    assert_eq!(
        part.shape.path_curve,
        crate::prim_appearance::PATH_CURVE1,
        "the backup lost the curve the quiet write stored, so the byte reached neither the live shape nor the store"
    );
    assert_eq!(
        part.description, "PPQuietCurve",
        "the backup does not carry the edit that dirty the group, so it is not of the part as it stands"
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

/// `count` collision-sound rules, each naming a sound no inventory holds: the
/// pin's miss (`PrimSetCollisionSound`'s `ShoutError`, 9895-9899), which the
/// frame's writer answers as a line and stores the rule's volume past. The
/// name is distinct per rule so a collection that reordered or dropped one
/// reads as the wrong text rather than a duplicate.
fn pp_shout_rules(count: usize) -> Vec<ListValue> {
    let mut rules = Vec::with_capacity(count * 3);
    for index in 0..count {
        rules.push(ListValue::Int(crate::prim_params::PRIM_COLLISION_SOUND));
        rules.push(ListValue::Text(format!("bell {index}").into_bytes()));
        rules.push(ListValue::Float(0.5));
    }
    rules
}

/// The setter walk's shout cap, both sides of it, through the frame's own
/// answer (Q504's review round): the answer now carries every line the pin
/// spoke inside the call rather than the first of them, so the walk collects
/// `script.prim-params-set-shouts` of those lines and counts every miss past
/// that. The host-alone form of the call selects one part, so the miss count is
/// the rule count and the walk stays far below its own application bound —
/// which is what makes these two the shout cap's witness and not the cap above's.
/// The harness cannot reach either from a recording: no captured script misses
/// a thousand times in one call, and the pin holds no lines at all, speaking
/// each inside the rule that raised it (docs/found/Q504.md).
///
/// At the cap the call is not refused. The block one answer holds is the cap
/// times the pin's own chat cut, which is the bound, and every line rides it.
/// One rule past refuses on that id with the count the walk met, and the walk
/// ran to its end anyway — the cap bounds the answer and not the work — which
/// the name the last rule writes is the witness of.
#[test]
fn the_setter_answer_holds_every_line_up_to_its_shout_cap() {
    let cap = crate::prim_params::PRIM_PARAMS_SET_SHOUT_CAP;
    let frame = pp_frame(pp_bound_group());
    let host = Uuid::from_u128(PP_BOUND_UUID_BASE);
    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::SCRIPT_PRIM_PARAMS_SET_SHOUTS,
    );
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(host),
            item: None,
            args: SceneArgs {
                lists: vec![pp_shout_rules(cap as usize)],
                ..SceneArgs::default()
            },
        },
    );
    match answer {
        SceneAnswer::ValueSpoken {
            value,
            sleep_ms,
            shouts,
        } => {
            assert_eq!(value, SceneValue::Void, "the setter answered a value");
            assert_eq!(sleep_ms, 0, "the setter's answer sleeps");
            assert_eq!(
                shouts.len(),
                cap as usize,
                "the answer did not carry every line the pin spoke"
            );
            let first = "Script error: Could not find sound 'bell 0'";
            let last = format!("Script error: Could not find sound 'bell {}'", cap - 1);
            assert_eq!(
                shouts.first().map(String::as_str),
                Some(first),
                "the first line is not the rule the walk met first"
            );
            assert_eq!(
                shouts.last().map(String::as_str),
                Some(last.as_str()),
                "the last line is not the rule the walk ended on"
            );
        }
        other => panic!("the setter at its cap is not the frame's spoken answer: {other:?}"),
    }
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_PRIM_PARAMS_SET_SHOUTS
        ) - before,
        0,
        "a setter at its cap reported a refusal it did not hit"
    );
}

/// The refusal side of the pair above: one rule past the cap, and the count the
/// readout names is the one the walk met rather than the cap.
#[test]
fn the_setter_answer_refuses_past_the_shout_cap() {
    let cap = crate::prim_params::PRIM_PARAMS_SET_SHOUT_CAP;
    let mut rules = pp_shout_rules(cap as usize + 1);
    // The rule the walk ends on, past every miss: a name write the refusal
    // cannot have stopped, so the part carries it however the call answers.
    rules.push(ListValue::Int(crate::prim_params::PRIM_NAME));
    rules.push(ListValue::Text(b"Past the cap".to_vec()));
    let frame = pp_frame(pp_bound_group());
    let host = Uuid::from_u128(PP_BOUND_UUID_BASE);
    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::SCRIPT_PRIM_PARAMS_SET_SHOUTS,
    );
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(host),
            item: None,
            args: SceneArgs {
                lists: vec![rules],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("prim-params setter walk past its shout cap".into()),
        "the setter past its cap is not the frame's refusal"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_PRIM_PARAMS_SET_SHOUTS
        ) - before,
        1,
        "the capped setter did not report the refusal on its id"
    );
    assert_eq!(
        pp_state(&frame, host).name.as_deref(),
        Some("Past the cap".as_bytes()),
        "the capped setter stopped the walk instead of the collection"
    );
}

/// The review's own reproduction (Q504's FIX, its second clause): two
/// collision-sound misses and then a `PRIM_TYPE` whose type-code conversion the
/// pin's `Convert.ToInt32` refuses (8398), all in one list. The pin spoke both
/// misses inside the rules that raised them and only then let the exception out
/// of the syscall, so both diagnostics precede the termination, and the answer
/// carries both ahead of the kill's text on `FailedSpoken`. The shape this
/// replaces carried the first line and posted the rest, and a thrown rule posted
/// them nowhere — the script the kill terminates holds no item to receive them —
/// so the second miss was lost. The call carries no item, which is the rezzed
/// script's shape the clause names beside it: under the posted repeat that lost
/// every line past the first with a warning instead.
///
/// The kill's own text is the recording's and not this run's: `type-throw-int`'s
/// own `terminated=` line, which the pin's `TerminateWithError` carried and
/// which `the_type_throw_int_section_matches_the_phlox_recording` already binds
/// the lone answer to. The list runs that same throwing rule alone first, so
/// what this witnesses is that the misses ride ahead of the kill's text and
/// leave it alone, with both halves able to fail: the tie to the recording when
/// the rule's own refusal drifts from the pin, and the answer when the misses
/// stop riding it. Taking the text from the alone run instead would have
/// compared the implementation to itself and could never have failed.
#[test]
fn the_setter_answer_carries_every_miss_ahead_of_a_later_throws_kill() {
    let frame = pp_frame(pp_bound_group());
    let host = Uuid::from_u128(PP_BOUND_UUID_BASE);
    // `type-throw-int`'s rule: the string where the type code is read, so the
    // conversion throws at the rule's first read and the walk ends before any
    // shape write.
    let throwing = || {
        vec![
            ListValue::Int(crate::prim_params::PRIM_TYPE),
            ListValue::Text(b"abc".to_vec()),
            ListValue::Int(0),
            ListValue::Vector([0.5, 0.5, 0.5]),
            ListValue::Float(0.0),
            ListValue::Vector([0.0; 3]),
            ListValue::Vector([0.0; 3]),
            ListValue::Vector([0.0; 3]),
        ]
    };
    let alone = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(host),
            item: None,
            args: SceneArgs {
                lists: vec![throwing()],
                ..SceneArgs::default()
            },
        },
    );
    let SceneAnswer::Failed(text) = alone else {
        panic!("the throwing rule alone did not refuse the call: {alone:?}")
    };
    // The recording's own text for the same rule, which is what the compared
    // shape carries: the pin's `TerminateWithError` line for `type-throw-int`,
    // read out of the capture rather than written a second time here.
    let expected: std::borrow::Cow<'static, str> = prim_params_recording()
        .section("type-throw-int")
        .stop_text()
        .into();
    assert_eq!(
        text, expected,
        "the throwing rule's own refusal is not the text the pin's status carries"
    );
    let mut rules = pp_shout_rules(2);
    rules.extend(throwing());
    let answer = pp_scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIMITIVE_PARAMS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(host),
            item: None,
            args: SceneArgs {
                lists: vec![rules],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::FailedSpoken {
            shouts: vec![
                "Script error: Could not find sound 'bell 0'".to_owned(),
                "Script error: Could not find sound 'bell 1'".to_owned(),
            ],
            message: expected,
        },
        "the two misses did not ride the refusal ahead of the kill 8398 raises"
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
/// does not answer builds none, so the walk counts its reads and stops on
/// `script.prim-params-get-reads`: the call is refused on that id with the
/// count it would have taken. The harness cannot reach the cap from a
/// recording: no captured script reads fifty-two thousand non-answering rules.
///
/// **The rule below has to be one that answers nothing, and since Q503 says a
/// face rule is no longer one.** `PRIM_COLOR`'s read arm landed with Q503 and
/// answers one colour per face the selection names — two entries per face
/// across the group's 20 prims, so the 16,384-entry charge refuses at the
/// 410th rule — which puts the answer budget in front of the read cap for
/// every rule that answers anything. The cap is therefore reachable only
/// through a rule whose reader refuses its argument. A vector where the face
/// goes is that rule: `read_lenient_int` answers `None`, the arm returns
/// before it reads the part's face, and the walk still counts the rule's
/// reads over the group.
#[test]
fn the_getter_answer_refuses_past_the_read_cap() {
    // 52,429 PRIM_COLOR rules over the 20-prim group, each naming a vector
    // where the face goes: the first 52,428 rules read the group's 1,048,560
    // reads and answer nothing, so the byte charge never trips, and the
    // 52,429th would take the reads to 1,048,580, past the 2^20 cap, so it
    // does not run.
    let rules: Vec<ListValue> = (0..52_429)
        .flat_map(|_| {
            [
                ListValue::Int(crate::prim_params::PRIM_COLOR),
                ListValue::Vector([1.0, 0.0, 0.0]),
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

/// The found branch's answer over the seeded pair: the texture's asset id,
/// not the same-named notecard decoy's ahead of it and not a miss. The
/// recording's found case cannot witness this — the pin's read-back renders
/// the stored id as the holding row's name and both rows answer their one
/// name (`ConditionalTextureNameOrUUID`, `LSLSystemAPI.cs` 9552-9562) — so
/// the test asserts the returned id itself. A resolver that dropped the
/// `ASSET_TYPE_TEXTURE` comparison answers the decoy's id, and one that
/// inverted the name comparison answers a miss; the recording's said line
/// shows neither.
#[test]
fn the_resolver_answers_the_named_texture_s_id_over_the_same_named_decoy() {
    let recording = prim_params_recording();
    let items = pp_seed_rows(&recording);
    assert!(
        matches!(
            resolve_texture_arg(&items, PP_SEED_TEXTURE_NAME),
            TextureArg::Id(id) if id == Uuid::from_u128(PP_SEED_TEXTURE_ASSET)
        ),
        "the resolver did not answer the seeded texture's asset id over its same-named decoy"
    );
}

/// The walk's order: the resolver answers the first texture hit in the order
/// it is given, as `FindInventoryItem` answers the first hit in its
/// enumeration order (`LSLSystemAPI.cs` 19519-19527) — not the last hit and
/// not one particular row. The second same-named texture is the tests' own
/// row; no recording or case names it.
#[test]
fn the_resolver_takes_the_first_texture_hit_in_the_order_it_is_given() {
    let recording = prim_params_recording();
    let mut items = pp_seed_rows(&recording);
    let mut second = items[1].clone();
    second.item_id = Uuid::from_u128(PP_SECOND_TEXTURE_ITEM);
    second.asset_id = Uuid::from_u128(PP_SECOND_TEXTURE_ASSET);
    items.push(second);
    assert!(
        matches!(
            resolve_texture_arg(&items, PP_SEED_TEXTURE_NAME),
            TextureArg::Id(id) if id == Uuid::from_u128(PP_SEED_TEXTURE_ASSET)
        ),
        "the resolver did not take the seeded texture, the first hit in the pair's order"
    );
    items.reverse();
    assert!(
        matches!(
            resolve_texture_arg(&items, PP_SEED_TEXTURE_NAME),
            TextureArg::Id(id) if id == Uuid::from_u128(PP_SECOND_TEXTURE_ASSET)
        ),
        "the resolver did not follow the reversed order to its first hit"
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

/// A `true` or `false` word, as the recording's two boolean lines spell one:
/// the phantom bit and the slice section's rez-clock witness.
fn pp_bool(word: &str, what: &str) -> bool {
    match word {
        "true" => true,
        "false" => false,
        other => panic!("a {what} line carries {other}, not a boolean"),
    }
}

fn pp_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
