// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q469's status, volume-detect, materials and collision-filter replay:
//! `fixtures/script-oracle/status.txt` — the recording `tools/script-oracle`
//! takes at the pin — run on the Ferroan frame and compared line for line.
//!
//! The recording is the row's pass (TASKS.md's P4.G8.6: "each `STATUS_*` bit
//! set and read, volume detect on and off, each material field, and a
//! collision that the filter passes and one it drops. The pass is this row's
//! script-oracle recording at the pin, matched by Ferroan. No live check.").
//! Its seven sections are the seven calls' halves:
//!
//! - `status` and `linkstatus` — `llSetStatus`'s eight independent bit tests
//!   and `llGetStatus`'s exact-word switch, on a solo prim and on a linkset's
//!   two parts, read back through the part's stored flags and fields;
//! - `volume` and `volumelink` — `llVolumeDetect` on and off, the phantom bit
//!   it forces and clears, and the root a child's call addresses;
//! - `materials` — `llGetPhysicsMaterial`'s four fields and
//!   `llSetPhysicsMaterial`'s mask, the attachment refusal and the
//!   out-of-range values the part's setters ignore;
//! - `filter` — `llCollisionFilter`'s packed pair, and the pin's own
//!   `CollisionFilteredOut` answers probed against it;
//! - `passcollide` — `llPassCollisions` and the filter at the collision door:
//!   a collider the destination's filter passes and one it drops, the root
//!   asked through its own filter when the child passes collisions on, and the
//!   case where nothing survives and no event is posted.
//!
//! Every line the recording carries is read, and every one is either compared
//! against the replay or asserted to be the shape a settled script leaves. The
//! state lines come off the frame's own read of the part
//! ([`TerrainFrame::part_status_state`], the stored scene's `script_part`
//! resolution), taken after the sink's drain so the part is read once the script
//! has provably said every line the pin recorded and gone quiet, the say lines
//! byte for byte from that sink, the probes through
//! [`crate::collision_filter::filtered_out`] against the filter the script
//! stored, and the collision events through [`TerrainFrame::script_collision`] —
//! the pin's `CreateColliderArgs` consult and `SendCollisionEvent` routing —
//! whose notifies the test then posts through [`ScriptThread::post_object`], the
//! seam the detected-pose replay posts its touches through. That seam is the
//! test-only one Q469 built; Q928's `crate::frame::scene_collision_detect` is
//! the production one, and the two are not the same code — the seam follows the
//! plain order and reads the destination's `PassCollisions` before asking
//! whether it carries a handler, where the production route asks the handler
//! first as `SceneObjectPart.cs` 2941-2958 does, and
//! [D-Q469-the-collision-door-is-test-only](../../../../docs/decisions/D-Q469-the-collision-door-is-test-only.md)
//! records the difference beside the other seven. The `queue` and
//! `run-state` lines are the pin harness's own two diagnostics, the event-queue
//! depth and `RunStateOf(item)`, and they are asserted to be 0 and `Waiting`
//! rather than compared: the sink's drain answers the same two facts on this
//! side, that the script settled and said nothing further, and
//! `docs/found/Q469.md` records the pair.
//!
//! The recording carries neither the place a part is built at nor whether it
//! is an attachment, and the two build facts the pin's harness sets are named
//! here instead: [`STATUS_ATTACHED`] for the one case whose material write the
//! pin refuses. What the recording does not carry and the replay therefore
//! does not compare is recorded in `docs/found/Q469.md`.

use super::*;
use crate::collision_filter;
use crate::stored_scene::PartStatusState;
use ferroan_scripting::{DetectRecord, DetectVars, ObjectEvent, ObjectPost, RanEvent, RegionNote};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const STATUS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The engine line every section carries: the harness runs the pinned Phlox.
const STATUS_ENGINE: &str = "InWorldz.Phlox";

/// The longest the replay waits for a sink note or a frame answer.
const STATUS_WAIT: Duration = Duration::from_secs(60);

/// The window a side holds open after its expected says, to prove nothing
/// else arrived. The pin's own harness gives its collision drives 300 ms
/// (`Status.cs`'s collide section); this is longer, because a loaded host
/// delays a note rather than dropping it.
const STATUS_QUIET: Duration = Duration::from_secs(2);

/// The recording and its script inputs, read off the tree the run wrote.
const STATUS_FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/script-oracle/");

/// The place the pin's harness builds every part at (`PrimAt`), and the child
/// part's offset from it (`Status.cs`'s `StBuildLink`, which links a second
/// prim 0.5 m along Y from the first).
const STATUS_PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];
const STATUS_CHILD_OFFSET: [f32; 3] = [0.0, 0.5, 0.0];

/// The frozen clock's base, as the detected-pose replay freezes its own.
const STATUS_BASE_MS: u64 = 5_000;

/// The one part the pin's harness builds as an attachment: `mat-attachment`'s
/// table row (`Status.cs` 406, `p.ParentGroup.IsAttachment = true`), which the
/// recording does not carry and `llSetPhysicsMaterial`'s silent refusal turns
/// on. The replay marks it the way Q467's attachment case marks its own.
const STATUS_ATTACHED: [&str; 1] = ["mat-attachment"];

// ── The recording's shapes ───────────────────────────────────────────────────

/// One part's stored flag word as the recording's `flags` line carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StFlags {
    physics: bool,
    phantom: bool,
    volume: bool,
    shadows: bool,
}

/// One part's status fields as the recording's `status` line carries them:
/// the four single-bit fields and the root's axis-lock byte.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StStatus {
    blockgrab: bool,
    die: bool,
    return_at_edge: bool,
    sandbox: bool,
    axes: u8,
}

/// One part's stored collision filter as the recording's `filter` line carries
/// it: the packed type and the stored string's bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StFilter {
    kind: i32,
    name: Vec<u8>,
}

/// One part's four material fields as the recording's `material` line carries
/// them, each as its exact float bits.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StMaterial {
    gravity: u32,
    restitution: u32,
    friction: u32,
    density: u32,
}

/// One `CollisionFilteredOut` probe the recording's `filter` section carries:
/// the index, the key and name it asked with, and the pin's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StProbe {
    index: usize,
    key: Uuid,
    name: Vec<u8>,
    out: bool,
}

/// One collider the recording's collide section drove, as its `drive` line
/// carries it.
#[derive(Clone, Debug, PartialEq)]
struct StDrive {
    index: usize,
    key: Uuid,
    name: Vec<u8>,
    kind: i32,
    pos: [f32; 3],
    grab: [f32; 3],
}

/// One detect record of one posted event, as the recording's `record` lines
/// carry it.
#[derive(Clone, Debug, PartialEq)]
struct StRecord {
    index: usize,
    key: Uuid,
    name: Vec<u8>,
    kind: i32,
    pos: [f32; 3],
    grab: [f32; 3],
    link: i32,
}

/// One side's event trace entry, as the recording's `event`, `detect`,
/// `record` and `arg` lines carry it: the side's tag, the event's own name as
/// the harness spells it, whether its handler ran, the detect count the post
/// carried (`None` where it carried no detect data at all, which is the
/// scheduler's own posts' shape), the posted arguments, and the records.
#[derive(Clone, Debug, PartialEq)]
struct StEvent {
    tag: String,
    kind: String,
    ran: bool,
    count: Option<usize>,
    args: Vec<String>,
    records: Vec<StRecord>,
}

/// One recorded case: a solo part, a linkset's two parts, or a collision
/// case's linkset.
#[derive(Clone, Debug, PartialEq)]
struct StCase {
    key: String,
    root: Uuid,
    child: Option<Uuid>,
    /// The script keys the recording names, in order, each with the SHA-256 of
    /// the tool's own input for it.
    scripts: Vec<(String, String)>,
    /// The collision case's target, root and driven-collider count.
    collide: Option<(Uuid, Uuid, usize)>,
    drives: Vec<StDrive>,
    flags: Vec<(String, StFlags)>,
    status: Vec<(String, StStatus)>,
    filters: Vec<(String, StFilter)>,
    passes: Vec<(String, bool)>,
    materials: Vec<(String, StMaterial)>,
    probes: Vec<StProbe>,
    events: Vec<StEvent>,
    says: Vec<Vec<u8>>,
    queue: Vec<(Option<String>, usize)>,
    run_state: String,
}

impl StCase {
    fn new(key: String, root: Uuid, child: Option<Uuid>) -> Self {
        Self {
            key,
            root,
            child,
            scripts: Vec::new(),
            collide: None,
            drives: Vec::new(),
            flags: Vec::new(),
            status: Vec::new(),
            filters: Vec::new(),
            passes: Vec::new(),
            materials: Vec::new(),
            probes: Vec::new(),
            events: Vec::new(),
            says: Vec::new(),
            queue: Vec::new(),
            run_state: String::new(),
        }
    }
}

/// One recorded section.
#[derive(Clone, Debug, PartialEq)]
struct StSection {
    name: String,
    engine: String,
    cases: Vec<StCase>,
}

/// The parsed recording: the seven sections in the order the oracle ran them.
struct StatusRecording {
    sections: Vec<StSection>,
}

impl StatusRecording {
    fn section(&self, name: &str) -> &StSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

// ── The parse ────────────────────────────────────────────────────────────────

fn status_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn st_text(path: &str) -> String {
    std::fs::read_to_string(format!("{STATUS_FIXTURES}{path}"))
        .unwrap_or_else(|error| panic!("the recording's {path} does not read: {error}"))
}

fn st_number<T: std::str::FromStr>(text: Option<&str>, what: &str) -> T
where
    T::Err: std::fmt::Display,
{
    let text = text.unwrap_or_else(|| panic!("a {what} line holds no number"));
    text.parse()
        .unwrap_or_else(|error| panic!("the {what}'s {text} is not a number: {error}"))
}

fn parse_uuid(text: Option<&str>, what: &str) -> Uuid {
    let text = text.unwrap_or_else(|| panic!("a {what} line holds no uuid"));
    Uuid::parse_str(text)
        .unwrap_or_else(|error| panic!("the {what}'s uuid {text} does not parse: {error}"))
}

fn st_bit(text: Option<&str>, what: &str) -> bool {
    let text = text.unwrap_or_else(|| panic!("a {what} line holds no bit"));
    match text {
        "1" => true,
        "0" => false,
        other => panic!("the {what} is {other}, not a bit"),
    }
}

fn st_word<'a>(words: &mut std::str::Split<'a, char>, what: &str) -> &'a str {
    words
        .next()
        .unwrap_or_else(|| panic!("a {what} line holds no more words"))
}

fn st_hex(text: Option<&str>, what: &str) -> Vec<u8> {
    let text = text.unwrap_or_else(|| panic!("a {what} line holds no hex"));
    assert!(
        text.len().is_multiple_of(2),
        "the {what}'s {text} is not hex pairs"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).unwrap_or_else(|error| {
                panic!("the {what}'s byte in {text} does not parse: {error}")
            })
        })
        .collect()
}

/// One float as the recording writes it: the four little-endian bytes of
/// `BitConverter.GetBytes`, in hex (`Status.cs`'s `StFloatHex`). The bits are
/// what the comparison runs on, so an ulp apart reads as a difference.
fn st_float_hex(text: Option<&str>, what: &str) -> u32 {
    let bytes = st_hex(text, what);
    assert_eq!(bytes.len(), 4, "the {what}'s {bytes:?} is not four bytes");
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// A vector as the recording writes it: three `float.ToString("R")` tokens
/// (`Program.cs`'s `V`), which round-trip to the bits the pin held.
fn st_vec3(words: &mut std::str::Split<'_, char>, what: &str) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = st_number(
            words.next(),
            &format!("{what} vector's {} of 3 numbers", index + 1),
        );
    }
    out
}

/// The `key=value` tokens one state line carries after its part.
fn st_pairs(words: &mut std::str::Split<'_, char>, what: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for token in words.by_ref() {
        let Some((key, value)) = token.split_once('=') else {
            panic!("the {what} line holds {token} where a key=value was expected");
        };
        out.push((key.to_owned(), value.to_owned()));
    }
    out
}

fn st_pair<'a>(pairs: &'a [(String, String)], key: &str, what: &str) -> &'a str {
    pairs
        .iter()
        .find(|(name, _)| name == key)
        .unwrap_or_else(|| panic!("the {what} line holds no {key}"))
        .1
        .as_str()
}

/// The recording and every tie checked: the digest over the recording, the
/// pin, the engine line per section, and the shape — the seven sections in the
/// order `Status.cs`'s `RunStatus` runs them, a script per case, a `Waiting`
/// run state and an empty queue per case, the collide section's drive lines
/// against its driven count, and each side's state lines covering that side.
fn status_recording() -> StatusRecording {
    let text = st_text("status.txt");
    let digest = st_text("status.sha256");
    assert_eq!(
        status_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<StSection> = Vec::new();
    // The event kind each side's `detect` line named. A `record` line carries no
    // kind word of its own, so it attaches to the event the `detect` line above
    // it named rather than founding one of its own.
    let mut detect_kind: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        let head = words
            .next()
            .unwrap_or_else(|| panic!("a blank line joins the recording"));
        match head {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(STATUS_PIN),
                    "status.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "section" => {
                let name = st_word(&mut words, "section");
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(StSection {
                    name: name.to_owned(),
                    engine: String::new(),
                    cases: Vec::new(),
                });
            }
            "engine" => {
                let name = st_word(&mut words, "engine");
                assert!(words.next().is_none(), "an engine line has extra words");
                assert_eq!(name, STATUS_ENGINE, "a section ran another engine");
                current_section(&mut sections).engine = name.to_owned();
            }
            "part" => current_section(&mut sections)
                .cases
                .push(st_part_line(&mut words)),
            "script" => {
                let key = st_word(&mut words, "script").to_owned();
                let hash = st_word(&mut words, "script").to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
                assert_eq!(hash.len(), 64, "the {key} script's hash is not SHA-256");
                let case = current_case(&mut sections);
                assert!(
                    case.scripts.iter().all(|(seen, _)| seen != &key),
                    "the {key} script is recorded twice"
                );
                assert!(
                    key == case.key || key.starts_with(&format!("{}-", case.key)),
                    "the {key} script belongs to no case"
                );
                case.scripts.push((key, hash));
            }
            "collide" => {
                let key = st_word(&mut words, "collide").to_owned();
                assert_eq!(
                    st_word(&mut words, "collide"),
                    "target",
                    "a collide line has no target"
                );
                let target = parse_uuid(words.next(), "collide");
                assert_eq!(
                    st_word(&mut words, "collide"),
                    "root",
                    "a collide line has no root"
                );
                let root = parse_uuid(words.next(), "collide");
                assert_eq!(
                    st_word(&mut words, "collide"),
                    "driven",
                    "a collide line has no driven count"
                );
                let driven = st_number(words.next(), "collide");
                assert!(words.next().is_none(), "a collide line has extra words");
                let case = current_case(&mut sections);
                assert_eq!(case.key, key, "a collide line names another case");
                assert_eq!(
                    case.child,
                    Some(target),
                    "the collide target is not the child"
                );
                assert_eq!(case.root, root, "the collide root is not the part's root");
                case.collide = Some((target, root, driven));
            }
            "drive" => {
                let index = st_number(words.next(), "drive");
                assert_eq!(
                    st_word(&mut words, "drive"),
                    "key",
                    "a drive line has no key"
                );
                let key = parse_uuid(words.next(), "drive");
                assert_eq!(
                    st_word(&mut words, "drive"),
                    "name",
                    "a drive line has no name"
                );
                let name = st_hex(words.next(), "drive name");
                assert_eq!(
                    st_word(&mut words, "drive"),
                    "type",
                    "a drive line has no type"
                );
                let kind = st_number(words.next(), "drive type");
                assert_eq!(
                    st_word(&mut words, "drive"),
                    "pos",
                    "a drive line has no position"
                );
                let pos = st_vec3(&mut words, "drive");
                assert_eq!(
                    st_word(&mut words, "drive"),
                    "grab",
                    "a drive line has no grab"
                );
                let grab = st_vec3(&mut words, "drive");
                assert!(words.next().is_none(), "a drive line has extra words");
                current_case(&mut sections).drives.push(StDrive {
                    index,
                    key,
                    name,
                    kind,
                    pos,
                    grab,
                });
            }
            "flags" => {
                let who = st_word(&mut words, "flags").to_owned();
                let pairs = st_pairs(&mut words, "flags");
                let flags = StFlags {
                    physics: st_bit(Some(st_pair(&pairs, "physics", "flags")), "flags physics"),
                    phantom: st_bit(Some(st_pair(&pairs, "phantom", "flags")), "flags phantom"),
                    volume: st_bit(Some(st_pair(&pairs, "volume", "flags")), "flags volume"),
                    shadows: st_bit(Some(st_pair(&pairs, "shadows", "flags")), "flags shadows"),
                };
                assert_eq!(pairs.len(), 4, "a flags line holds another field");
                current_case(&mut sections).flags.push((who, flags));
            }
            "status" => {
                let who = st_word(&mut words, "status").to_owned();
                let pairs = st_pairs(&mut words, "status");
                let status = StStatus {
                    blockgrab: st_bit(Some(st_pair(&pairs, "blockgrab", "status")), "status"),
                    die: st_bit(Some(st_pair(&pairs, "die", "status")), "status"),
                    return_at_edge: st_bit(Some(st_pair(&pairs, "return", "status")), "status"),
                    sandbox: st_bit(Some(st_pair(&pairs, "sandbox", "status")), "status"),
                    axes: st_number(Some(st_pair(&pairs, "axes", "status")), "status axes"),
                };
                assert_eq!(pairs.len(), 5, "a status line holds another field");
                current_case(&mut sections).status.push((who, status));
            }
            "filter" => {
                let who = st_word(&mut words, "filter").to_owned();
                let pairs = st_pairs(&mut words, "filter");
                let filter = StFilter {
                    kind: st_number(Some(st_pair(&pairs, "type", "filter")), "filter type"),
                    name: st_hex(Some(st_pair(&pairs, "name", "filter")), "filter name"),
                };
                assert_eq!(pairs.len(), 2, "a filter line holds another field");
                current_case(&mut sections).filters.push((who, filter));
            }
            "pass" => {
                let who = st_word(&mut words, "pass").to_owned();
                let pass = st_bit(words.next(), "pass");
                assert!(words.next().is_none(), "a pass line has extra words");
                current_case(&mut sections).passes.push((who, pass));
            }
            "material" => {
                let who = st_word(&mut words, "material").to_owned();
                let pairs = st_pairs(&mut words, "material");
                let material = StMaterial {
                    gravity: st_float_hex(Some(st_pair(&pairs, "gravity", "material")), "material"),
                    restitution: st_float_hex(
                        Some(st_pair(&pairs, "restitution", "material")),
                        "material",
                    ),
                    friction: st_float_hex(
                        Some(st_pair(&pairs, "friction", "material")),
                        "material",
                    ),
                    density: st_float_hex(Some(st_pair(&pairs, "density", "material")), "material"),
                };
                assert_eq!(pairs.len(), 4, "a material line holds another field");
                current_case(&mut sections).materials.push((who, material));
            }
            "probe" => {
                let index = st_number(words.next(), "probe");
                assert_eq!(
                    st_word(&mut words, "probe"),
                    "key",
                    "a probe line has no key"
                );
                let key = parse_uuid(words.next(), "probe");
                assert_eq!(
                    st_word(&mut words, "probe"),
                    "name",
                    "a probe line has no name"
                );
                let name = st_hex(words.next(), "probe name");
                assert_eq!(
                    st_word(&mut words, "probe"),
                    "out",
                    "a probe line has no answer"
                );
                let out = st_bit(words.next(), "probe answer");
                assert!(words.next().is_none(), "a probe line has extra words");
                current_case(&mut sections).probes.push(StProbe {
                    index,
                    key,
                    name,
                    out,
                });
            }
            "said" => {
                let channel: i32 = st_number(words.next(), "said channel");
                let bytes = st_hex(words.next(), "said");
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_case(&mut sections).says.push(bytes);
            }
            "event" => {
                let tag = st_tag(&mut words, "event");
                let kind = st_word(&mut words, "event").to_owned();
                let verdict = st_word(&mut words, "event");
                assert!(
                    matches!(verdict, "ran" | "dropped"),
                    "an event line holds {verdict} for its verdict"
                );
                assert!(words.next().is_none(), "an event line has extra words");
                let case = current_case(&mut sections);
                case.event_mut(&tag, &kind).ran = verdict == "ran";
            }
            "detect" => {
                let tag = st_tag(&mut words, "detect");
                let kind = st_word(&mut words, "detect").to_owned();
                let count = st_number(words.next(), "detect count");
                assert!(words.next().is_none(), "a detect line has extra words");
                let case = current_case(&mut sections);
                case.event_mut(&tag, &kind).count = Some(count);
                detect_kind.insert(tag, kind);
            }
            "arg" => {
                let tag = st_tag(&mut words, "arg");
                let kind = st_word(&mut words, "arg").to_owned();
                let mut args = Vec::new();
                for arg in words.by_ref() {
                    args.push(arg.to_owned());
                }
                assert!(!args.is_empty(), "an arg line holds no argument");
                let case = current_case(&mut sections);
                case.event_mut(&tag, &kind).args = args;
            }
            "record" => {
                let tag = st_tag(&mut words, "record");
                let kind = detect_kind
                    .get(&tag)
                    .cloned()
                    .unwrap_or_else(|| panic!("a {tag} record line follows no detect line"));
                let index = st_number(words.next(), "record index");
                assert_eq!(
                    st_word(&mut words, "record"),
                    "key",
                    "a record line has no key"
                );
                let key = parse_uuid(words.next(), "record");
                assert_eq!(
                    st_word(&mut words, "record"),
                    "name",
                    "a record line has no name"
                );
                let name = st_hex(words.next(), "record name");
                assert_eq!(
                    st_word(&mut words, "record"),
                    "type",
                    "a record line has no type"
                );
                let rtype = st_number(words.next(), "record type");
                assert_eq!(
                    st_word(&mut words, "record"),
                    "pos",
                    "a record line has no position"
                );
                let pos = st_vec3(&mut words, "record");
                assert_eq!(
                    st_word(&mut words, "record"),
                    "grab",
                    "a record line has no grab"
                );
                let grab = st_vec3(&mut words, "record");
                assert_eq!(
                    st_word(&mut words, "record"),
                    "link",
                    "a record line has no link number"
                );
                let link = st_number(words.next(), "record link");
                assert!(words.next().is_none(), "a record line has extra words");
                let case = current_case(&mut sections);
                case.event_mut(&tag, &kind).records.push(StRecord {
                    index,
                    key,
                    name,
                    kind: rtype,
                    pos,
                    grab,
                    link,
                });
            }
            "queue" => {
                // Two shapes. The solo and link sections write their one
                // script's depth with no side name (`queue 0`, `Status.cs`
                // 687 and 753); the collide section writes each side's own tap
                // (`queue child 0`, `queue root 0`, 834-835). Both are the
                // pin's event-queue depth for a settled script, which is the
                // fact Ferroan's drain answers, so both are read and compared.
                let rest: Vec<&str> = words.clone().collect();
                let named = matches!(rest.first().copied(), Some("child") | Some("root"));
                let who = if named {
                    rest.first().map(|side| (*side).to_owned())
                } else {
                    None
                };
                let count = st_number(rest.get(if named { 1 } else { 0 }).copied(), "queue count");
                assert_eq!(
                    rest.len(),
                    if named { 2 } else { 1 },
                    "a queue line has extra words"
                );
                current_case(&mut sections).queue.push((who, count));
            }
            "run-state" => {
                let state = st_word(&mut words, "run-state").to_owned();
                assert!(words.next().is_none(), "a run-state line has extra words");
                current_case(&mut sections).run_state = state;
            }
            other => panic!("the recording holds a {other} line"),
        }
    }

    // The shape, then every tie the sections' own lines carry.
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "status",
            "linkstatus",
            "volume",
            "volumelink",
            "materials",
            "filter",
            "passcollide",
        ],
        "the recording's sections are not the seven Status.cs runs"
    );
    for section in &sections {
        assert_eq!(
            section.engine, STATUS_ENGINE,
            "a section ran another engine"
        );
        assert!(
            !section.cases.is_empty(),
            "the {} section holds no case",
            section.name
        );
        for case in &section.cases {
            assert_eq!(
                case.run_state, "Waiting",
                "the {} case left its script {}",
                case.key, case.run_state
            );
            assert!(
                !case.scripts.is_empty(),
                "the {} case records no script",
                case.key
            );
            for (_, count) in &case.queue {
                assert_eq!(
                    *count, 0,
                    "the {} case left {count} events queued",
                    case.key
                );
            }
            let whos: Vec<&str> = case.flags.iter().map(|(who, _)| who.as_str()).collect();
            for rows in [
                case.status
                    .iter()
                    .map(|(who, _)| who.as_str())
                    .collect::<Vec<_>>(),
                case.filters
                    .iter()
                    .map(|(who, _)| who.as_str())
                    .collect::<Vec<_>>(),
                case.passes
                    .iter()
                    .map(|(who, _)| who.as_str())
                    .collect::<Vec<_>>(),
                case.materials
                    .iter()
                    .map(|(who, _)| who.as_str())
                    .collect::<Vec<_>>(),
            ] {
                assert_eq!(
                    rows, whos,
                    "the {} case's state lines are not its parts' in one order",
                    case.key
                );
            }
            if let Some((_, _, driven)) = case.collide {
                assert_eq!(
                    case.drives.len(),
                    driven,
                    "the {} case drove {driven} colliders and records {} drive lines",
                    case.key,
                    case.drives.len()
                );
                // The trace: the state entry each side ran, then the collision
                // the door raised for the sides it notified. A state entry
                // carries no detect data and no arguments, which is the shape
                // `AppendEvents`' own comment records; a collision carries the
                // count the post named, the arguments it was posted with and
                // one record per detect.
                for event in &case.events {
                    assert!(
                        matches!(event.kind.as_str(), "STATE_ENTRY" | "COLLISION_START"),
                        "the {} case's trace holds a {}",
                        case.key,
                        event.kind
                    );
                    if event.kind == "STATE_ENTRY" {
                        assert!(
                            event.count.is_none()
                                && event.args.is_empty()
                                && event.records.is_empty(),
                            "the {} case's state entry carries detect data",
                            case.key
                        );
                        continue;
                    }
                    let count = event.count.unwrap_or_else(|| {
                        panic!("the {} case's collision holds no count", case.key)
                    });
                    assert_eq!(
                        event.args.len(),
                        1,
                        "the {} case's collision was posted with {} arguments",
                        case.key,
                        event.args.len()
                    );
                    assert_eq!(
                        event.args[0].parse::<usize>(),
                        Ok(count),
                        "the {} case's posted count is not its detect count",
                        case.key
                    );
                    assert_eq!(
                        event.records.len(),
                        count,
                        "the {} case's collision carries {} records under a count of {count}",
                        case.key,
                        event.records.len()
                    );
                    for (index, record) in event.records.iter().enumerate() {
                        assert_eq!(
                            record.index, index,
                            "the {} case's record order slipped",
                            case.key
                        );
                    }
                }
                // Every side the door notified appears in the trace once, and
                // the state entry comes before the collision.
                for tag in [format!("{}-child", case.key), format!("{}-root", case.key)] {
                    let trace: Vec<&str> = case
                        .events
                        .iter()
                        .filter(|event| event.tag == tag)
                        .map(|event| event.kind.as_str())
                        .collect();
                    assert!(
                        trace == ["STATE_ENTRY"] || trace == ["STATE_ENTRY", "COLLISION_START"],
                        "the {tag} side's trace is {trace:?}",
                    );
                }
            }
            for (index, probe) in case.probes.iter().enumerate() {
                assert_eq!(
                    probe.index, index,
                    "the {} case's probe order slipped",
                    case.key
                );
            }
        }
    }
    StatusRecording { sections }
}

impl StCase {
    /// One side's event record, opened on first sight: the recording writes an
    /// `event`, a `detect` and one `record` line per record for a side that
    /// was notified, and nothing at all for a side that was not.
    fn event_mut(&mut self, tag: &str, kind: &str) -> &mut StEvent {
        if !self
            .events
            .iter()
            .any(|event| event.tag == tag && event.kind == kind)
        {
            self.events.push(StEvent {
                tag: tag.to_owned(),
                kind: kind.to_owned(),
                ran: false,
                count: None,
                args: Vec::new(),
                records: Vec::new(),
            });
        }
        self.events
            .iter_mut()
            .find(|event| event.tag == tag && event.kind == kind)
            .expect("the event was just pushed")
    }
}

fn current_section(sections: &mut [StSection]) -> &mut StSection {
    sections
        .last_mut()
        .expect("a status.txt line before any section")
}

fn current_case(sections: &mut [StSection]) -> &mut StCase {
    current_section(sections)
        .cases
        .last_mut()
        .expect("a status.txt line before any part")
}

fn st_part_line(words: &mut std::str::Split<'_, char>) -> StCase {
    let key = st_word(words, "part").to_owned();
    assert_eq!(
        st_word(words, "part"),
        "root",
        "a part line has no root uuid"
    );
    let root = parse_uuid(words.next(), "part");
    let child = match words.next() {
        Some("child") => Some(parse_uuid(words.next(), "part child")),
        None => None,
        Some(other) => panic!("a part line holds {other} after the root uuid"),
    };
    assert!(words.next().is_none(), "a part line has extra words");
    StCase::new(key, root, child)
}

/// A trace line's side tag: `<case key>-child` or `<case key>-root`
/// (`Status.cs`'s `AppendEvents` prefix).
fn st_tag(words: &mut std::str::Split<'_, char>, what: &str) -> String {
    let tag = st_word(words, what).to_owned();
    assert!(
        tag.ends_with("-child") || tag.ends_with("-root"),
        "a {what} line's tag {tag} names no side"
    );
    tag
}

// ── The replay's own shape ───────────────────────────────────────────────────

/// One stored part for the replay: a blank part at the given uuid, name and
/// place, holding one running LSL item when it names one.
fn st_part(
    uuid: Uuid,
    name: &str,
    at: [f32; 3],
    offset: [f32; 3],
    link_num: i32,
    item: Option<Uuid>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.name = name.to_owned();
    part.group_position = at;
    part.offset = offset;
    part.link_num = link_num;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = item;
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// The region ini the frame opens on: the startup keys the detected-pose
/// replay's frame carries, and no zone key — this row reads no clock.
fn st_config() -> Config {
    Config::parse(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .expect("the region ini parses")
}

/// A frame holding one group per recorded part, a linkset's group holding its
/// two parts root-first as the store admits them.
fn st_frame(groups: Vec<Vec<ObjectPart>>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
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
                .collect(),
        ),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        st_config(),
    )
    .expect("the frame opened")
}

/// The item a recorded part's script runs in. The recording's own uuids are
/// the harness's; what the two runs share is the part and the place, and the
/// item is derived from the part's uuid the way every replay here derives it.
fn st_item(uuid: Uuid) -> Uuid {
    Uuid::from_u128(uuid.as_u128() + 0x0100)
}

/// The script the tool wrote for one key, which the recording's `script` line
/// ties to the bytes the pin compiled.
fn st_source(script_key: &str) -> String {
    st_text(&format!("status-{script_key}.lsl"))
}

/// The region start of one recorded item through the frame: the sink's
/// channel, and nothing off the outcome but its variant. The start is the
/// production path's — the frame's own handler, the script thread's
/// region-start command, and the scene calls answered on the frame thread in
/// frame order (D39).
///
/// **The says are proved off the sink and not off the outcome, and the start's
/// two flags are not asserted at all**, because neither is a promise about the
/// start. The engine's windows are timed, "so one drive is at most about 20 ms
/// of script time and a long start goes back to the run queue rather than
/// holding the script thread" (`executor.cpp` 11096-11098, the quanta at
/// 11101), and a drive whose window ran out on a stalled host answers
/// `Started { ran_state_entry: false, finished: false }` with the script
/// thread's own scheduler loop driving it on (`region_start.rs` 251-253). The
/// outcome's `says` are "this drive's `llSay` messages" (`executor.rs` 520)
/// while the sink "was handed the same says, and is handed every later drive's"
/// (`region_start.rs` 247-248), so the sink carries the set the pin's harness
/// recorded and the drain waits `STATUS_WAIT` — 60 s per line — for each of
/// them. A start that never reached `state_entry` says nothing and the drain
/// fails there; a start the scheduler completes later says the same lines and
/// passes. `docs/found/Q546.md` 59 records this flag failing one run in
/// thirty-one at loadavg 48.55 in this crate, and 61 records the fix this
/// function now takes.
fn start_st_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: Uuid,
    source: &str,
) -> mpsc::Receiver<RegionNote> {
    let script_item = RegionScriptItem {
        item_id: item,
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(script_item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    match outcome {
        RegionScriptOutcome::Started { .. } => {}
        other => panic!("the part did not start: {other:?}"),
    }
    rx
}

/// The script thread's handle, as the detected-pose replay takes it: the
/// frozen clock and the posted events run on the thread, as the pin's harness
/// runs them.
fn st_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle answered")
        .expect("the frame's worker started no script thread")
}

/// One part's recorded state against the replay's read of it, field for field
/// and bit for bit.
/// One side's five state lines against the recording's: the flags word, the
/// four single-bit status fields, the filter's packed pair, the pass flag and
/// the four material fields in their bits. `who` is the side the line names
/// (`root` or `child`), which is what the pin's root-addressing rules turn on.
fn assert_state(case: &StCase, who: &str, got: &PartStatusState) {
    let flags = side(&case.flags, "flags", who, &case.key);
    let status = side(&case.status, "status", who, &case.key);
    let filter = side(&case.filters, "filter", who, &case.key);
    let pass = side(&case.passes, "pass", who, &case.key);
    let material = side(&case.materials, "material", who, &case.key);
    let label = format!("the {} {} part's", case.key, who);
    assert_eq!(
        (
            got.flags & crate::prim_flags::PHYSICS != 0,
            got.flags & crate::prim_flags::PHANTOM != 0,
            got.volume_detect,
            got.flags & crate::prim_flags::CAST_SHADOWS != 0,
        ),
        (flags.physics, flags.phantom, flags.volume, flags.shadows),
        "{label} flags are not the recording's"
    );
    assert_eq!(
        (
            got.block_grab,
            got.die_at_edge,
            got.return_at_edge,
            got.status_sandbox,
            got.axis_locks,
        ),
        (
            status.blockgrab,
            status.die,
            status.return_at_edge,
            status.sandbox,
            status.axes,
        ),
        "{label} status fields are not the recording's"
    );
    assert_eq!(
        (
            got.collision_filter_type,
            got.collision_filter_name.as_bytes()
        ),
        (filter.kind, filter.name.as_slice()),
        "{label} collision filter is not the recording's"
    );
    assert_eq!(
        got.pass_collisions, *pass,
        "{label} pass flag is not the recording's"
    );
    assert_eq!(
        (
            got.gravity_modifier.to_bits(),
            got.restitution.to_bits(),
            got.friction.to_bits(),
            got.density.to_bits(),
        ),
        (
            material.gravity,
            material.restitution,
            material.friction,
            material.density,
        ),
        "{label} material fields are not the recording's, in bits"
    );
}

fn side<'a, T>(rows: &'a [(String, T)], kind: &str, who: &str, case: &str) -> &'a T {
    let (_, value) = rows
        .iter()
        .find(|(side, _)| side == who)
        .unwrap_or_else(|| panic!("the {case} {who} side holds no {kind} line"));
    value
}

fn st_state_of(frame: &TerrainFrame, uuid: Uuid) -> PartStatusState {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .part_status_state(local)
        .expect("the read was accepted")
        .blocking_wait()
        .expect("the read answered")
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
}

/// One side's sink drained: the say lines it hands over and the event trace
/// that rode with them. The quiet window after the expected count proves
/// nothing further arrived, so a side that should be silent is proved silent
/// and not merely unchecked.
fn drain_side(rx: &mpsc::Receiver<RegionNote>, want: usize, what: &str) -> StDrain {
    drain_side_from(rx, want, what, StDrain::default())
}

/// [`drain_side`] over a drain that already holds the notes an earlier wait
/// collected, so the collide section's settle before its drive does not cost
/// the trace comparison below the lines the settle already read. The two waits
/// share one channel and one order, and the carried notes are the front of it.
fn drain_side_from(
    rx: &mpsc::Receiver<RegionNote>,
    want: usize,
    what: &str,
    mut got: StDrain,
) -> StDrain {
    while got.says.len() < want {
        let note = rx.recv_timeout(STATUS_WAIT).unwrap_or_else(|error| {
            panic!(
                "only {:?} of the {what} {want} says arrived: {error}",
                got.says
            )
        });
        st_note(note, what, &mut got);
    }
    loop {
        match rx.recv_timeout(STATUS_QUIET) {
            Ok(note) => {
                let before = got.says.len();
                st_note(note, what, &mut got);
                assert_eq!(
                    got.says.len(),
                    before,
                    "the {what} side said {} more lines than the pin recorded: {:?}",
                    got.says.len() - before,
                    &got.says[before..]
                );
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the {what} sink closed"),
        }
    }
    got
}

/// One side's settle: the wait for its state entry to have run to completion,
/// which is the witness that the script's own scene calls have been applied.
///
/// A scene call is synchronous — `scene_invoke` calls `ferroan_scene_call` and
/// blocks the script thread until the frame thread answers (`executor.cpp`
/// 3166, the call at 3189; the binding's own note at
/// `crates/ferroan-scripting/src/bindings/collision_filter.cpp` 19-21) — so a
/// `state_entry` that completed has stored every filter and pass flag the call
/// made, and a drive issued after this note consults the part the pin's harness
/// would have consulted. The note is the drive's own completion list
/// (`ferroan-scripting/src/thread.rs` 441-449), posted when the event ran, and
/// a start the engine's window cut short is driven on by the script thread's
/// own scheduler, so the wait is bounded by `STATUS_WAIT` rather than by the
/// start's two flags: `start_st_script`'s doc names why those are not a promise
/// about the start, and Q546's record at `docs/found/Q546.md` 59 is this flag
/// failing one run in thirty-one under load.
///
/// The notes collected here are the front of the side's trace and are carried
/// into [`drain_side_from`], so the settle costs nothing and proves nothing
/// twice. A side that dropped its state entry panics here rather than driving a
/// part whose calls were never made, which is what [`assert_plain_trace`] would
/// say later with the drive's own failure beside it.
fn settle_side(rx: &mpsc::Receiver<RegionNote>, what: &str) -> StDrain {
    let mut got = StDrain::default();
    while !settled(&got) {
        match rx.recv_timeout(STATUS_WAIT) {
            Ok(note) => {
                let before = got.ran.len();
                st_note(note, what, &mut got);
                assert!(
                    !got.ran[before..]
                        .iter()
                        .any(|(event, completed)| ran_name(*event) == "STATE_ENTRY" && !completed),
                    "{what} dropped its state entry, so the calls it makes were never \
                     applied and a drive would read the defaults"
                );
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let names: Vec<&str> = got.ran.iter().map(|(event, _)| ran_name(*event)).collect();
                panic!(
                    "{what}'s state entry did not complete within {STATUS_WAIT:?}; its trace \
                     so far is {names:?}"
                )
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the {what} sink closed"),
        }
    }
    got
}

/// Whether a side's collected notes hold its state entry completed. The name is
/// the harness's own spelling, as [`assert_trace`] and [`assert_plain_trace`]
/// compare it, so the settle and the comparison cannot disagree about what the
/// first line of a trace is.
fn settled(got: &StDrain) -> bool {
    got.ran
        .iter()
        .any(|(event, completed)| *completed && ran_name(*event) == "STATE_ENTRY")
}

/// One side's drained sink: its say lines and its event completions.
#[derive(Default)]
struct StDrain {
    says: Vec<Vec<u8>>,
    ran: Vec<(RanEvent, bool)>,
}

/// The event's name as the harness spells it on the recording's trace lines:
/// `Status.cs`'s `AppendEvents` writes `d.Type`, the completion list's own
/// event name. Only the two this row's scripts produce are compared; the rest
/// are named here so a trace comparison cannot pass on a name nobody read.
fn ran_name(event: RanEvent) -> &'static str {
    match event {
        RanEvent::StateEntry => "STATE_ENTRY",
        RanEvent::StateExit => "STATE_EXIT",
        RanEvent::Changed => "CHANGED",
        RanEvent::Timer => "TIMER",
        RanEvent::Listen => "LISTEN",
        RanEvent::RemoteData => "REMOTE_DATA",
        RanEvent::TouchStart => "TOUCH_START",
        RanEvent::Touch => "TOUCH",
        RanEvent::TouchEnd => "TOUCH_END",
        RanEvent::CollisionStart => "COLLISION_START",
        RanEvent::Collision => "COLLISION",
        RanEvent::CollisionEnd => "COLLISION_END",
        RanEvent::LandCollisionStart => "LAND_COLLISION_START",
        RanEvent::LandCollision => "LAND_COLLISION",
        RanEvent::LandCollisionEnd => "LAND_COLLISION_END",
        RanEvent::Dataserver => "DATASERVER",
        // Q475's, which arrived on the merge this row's replay landed on: the
        // row's own scripts never post a control event, and the arm is here for
        // the same reason the rest are, so a variant the engine grows cannot
        // reach a trace comparison unnamed.
        RanEvent::Control => "CONTROL",
        RanEvent::Email => "EMAIL",
        RanEvent::OnRez => "ON_REZ",
        RanEvent::LinkMessage => "LINK_MESSAGE",
        // Q372's, which arrived on the merge this round lands on and is the
        // second time a variant main grew has left this match non-exhaustive:
        // the row's own scripts never run one, and the arm is here for the same
        // reason the rest are, so a variant the engine grows cannot reach a
        // trace comparison unnamed. The word is the pin's own —
        // `SupportedEventList.cs` 34 at Pin10 7dbaf74dd6 spells the event
        // `HTTP_RESPONSE`, which is also what `events.rs`'s `kind_names`
        // carries for the post, so the two vocabularies agree.
        RanEvent::HttpResponse => "HTTP_RESPONSE",
        // Q450c's, which arrived on the merge this round lands on and is the
        // third time a variant main grew has left this match non-exhaustive:
        // the row's own scripts never post one, and the arm is here for the
        // same reason the rest are, so a variant the engine grows cannot reach
        // a trace comparison unnamed. The word is the pin's own —
        // `SupportedEventList.cs` 47 at Pin10 7dbaf74dd6 spells the event
        // `OBJECT_REZ`, which is also what `events.rs`'s post-payload name
        // carries for it, so the two vocabularies agree, as the second
        // break's arm did.
        RanEvent::ObjectRez => "OBJECT_REZ",
        // Q440's, which arrived on the merge this round lands on and is the
        // fourth time a variant has left this match non-exhaustive, and the
        // first the row's own variant caused rather than one main grew: the
        // row's own scripts never post one, and the arm is here for the same
        // reason the rest are, so a variant the engine grows cannot reach a
        // trace comparison unnamed. The word is the pin's own —
        // `SupportedEventList.cs` 60 at Pin10 7dbaf74dd6 spells the event
        // `LINKSET_DATA`, which is also what `events.rs`'s post-payload name
        // carries for it, so the two vocabularies agree, as the third break's
        // arm did.
        RanEvent::LinksetData => "LINKSET_DATA",
        // Q474's two damage events, which arrived on the merge this round lands
        // on. Unlike the control, http-response and object-rez variants above —
        // which main grew between rounds — these two are the merging row's own,
        // and they leave the match non-exhaustive for the same reason the rest
        // were added: an arm is here so a variant the engine grows cannot reach
        // a trace comparison unnamed, and this row's own scripts never post a
        // damage event. The words are the pin's own —
        // `SupportedEventList.cs` 67-68 at Pin10 7dbaf74dd6 spell the events
        // `ON_DAMAGE` and `FINAL_DAMAGE`, which is also what `events.rs`'s
        // `DamageEventKind::kind_names` and `executor.rs`'s `RanEvent` `Display`
        // carry, so the two vocabularies agree, as every arm above does.
        RanEvent::OnDamage => "ON_DAMAGE",
        RanEvent::FinalDamage => "FINAL_DAMAGE",
        // Q809's, which this row's own variant left the match non-exhaustive —
        // the break after the two damage ones, and the second the row's own
        // caused. This row's scripts never post one, and the arm is here for the
        // same reason the rest are, so a variant the engine grows cannot reach a
        // trace comparison unnamed. The word is the pin's own —
        // `SupportedEventList.cs` 50 at Pin10 7dbaf74dd6 spells the event
        // `RUN_TIME_PERMISSIONS`, which is also what `events.rs`'s
        // post-payload name and `executor.rs`'s `RanEvent` display carry for
        // it, so the three vocabularies agree, as the damage arms' did.
        RanEvent::RunTimePermissions => "RUN_TIME_PERMISSIONS",
        // Q478's, which this row's own variant left the match non-exhaustive —
        // the break after Q809's, and the third the row's own commits caused
        // rather than one main grew. No script of this file posts one, but the
        // row's own replay does: `attach_replay.rs`'s granted, worn-hud and
        // temp-granted sections wear a group, the pin posts the event from
        // `TriggerOnAttach` (AttachmentsModule.cs 743), and the drain waits on
        // this arm's completion rather than on the start alone. The word is the
        // pin's own — `SupportedEventList.cs` 26 at Pin10 7dbaf74dd6 spells the
        // event `ATTACH`, which is also what `events.rs`'s post-payload name and
        // `executor.rs`'s `RanEvent` display carry for it, so the three
        // vocabularies agree, as the permission arm's did.
        RanEvent::Attach => "ATTACH",
        // Q466's four target events, which this row adds. Unlike the control,
        // http-response, object-rez and linkset-data variants above — which
        // main grew between rounds — these four are the merging row's own, and
        // they leave the match non-exhaustive for the same reason the rest were
        // added: an arm is here so a variant the engine grows cannot reach a
        // trace comparison unnamed, and this row's own replay scripts do not
        // post a target event either. The words are the pin's own —
        // `SupportedEventList.cs` 24, 25, 45 and 46 at Pin10 7dbaf74dd6 spell
        // the events `AT_ROT_TARGET`, `AT_TARGET`, `NOT_AT_ROT_TARGET` and
        // `NOT_AT_TARGET`, which is also what `events.rs`'s `TargetEvent::name`
        // and `executor.rs`'s `RanEvent` `Display` carry, so the two
        // vocabularies agree, as every arm above does.
        RanEvent::AtTarget => "AT_TARGET",
        RanEvent::NotAtTarget => "NOT_AT_TARGET",
        RanEvent::AtRotTarget => "AT_ROT_TARGET",
        RanEvent::NotAtRotTarget => "NOT_AT_ROT_TARGET",
        // Q844a's, which this row's own variant left the match non-exhaustive:
        // the URL ran event is the row's own, and no script of this file calls
        // `llRequestURL`, so nothing here posts one and the arm carries no
        // section. It is here for the same reason the rest are, so a variant the
        // engine grows cannot reach a trace comparison unnamed. The word is the
        // pin's own — `SupportedEventList.cs` 35 at Pin10 7dbaf74dd6 spells the
        // event `HTTP_REQUEST`, which is also what `events.rs`'s post-payload
        // name and `executor.rs`'s `RanEvent` `Display` carry for it, so the
        // three vocabularies agree, as the attach arm's did.
        RanEvent::HttpRequest => "HTTP_REQUEST",
        // Q845's two sweep events, which this row's own variants left the match
        // non-exhaustive: the break after Q844a's, and the first the sensor row
        // causes. No script of this file posts one — the sweep that raises them
        // is the frame-side repeater Q845's second part lands, and this row's
        // slice posts them from `ScriptThread::post_sensor` in the scripting
        // crate's own tests — so nothing here carries a section and both arms
        // carry no verdict. They are here for the same reason the rest are, so a
        // variant the engine grows cannot reach a trace comparison unnamed. The
        // words are the pin's own — `SupportedEventList.cs` 44 and 51 at Pin10
        // 7dbaf74dd6 spell the events `NO_SENSOR` and `SENSOR`, which is also
        // what `events.rs`'s `SensorEvent::name` and `executor.rs`'s `RanEvent`
        // `Display` carry for them, so the three vocabularies agree, as the
        // attach arm's did.
        RanEvent::Sensor => "SENSOR",
        RanEvent::NoSensor => "NO_SENSOR",
        // Q721's revocation post, which left this match non-exhaustive: the walk
        // clears a grant and posts `experience_permissions_denied` to the item's
        // script (`ExperienceModule.cs` 710–716 at Pin10
        // `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and no script of this file
        // is one the walk reaches — the grant it would clear is an Experience
        // grant, which nothing on main writes — so this arm carries no section and
        // no verdict, for the reason the two above it do. The word is the pin's
        // own — `SupportedEventList.cs` 62 at Pin10 spells the event
        // `EXPERIENCE_PERMISSIONS_DENIED`, which is also what `events.rs`'s
        // post-payload name and `executor.rs`'s `RanEvent` `Display` carry for
        // it, so the three vocabularies agree, as the attach and sensor arms' did.
        RanEvent::ExperiencePermissionsDenied => "EXPERIENCE_PERMISSIONS_DENIED",
    }
}

/// One side's trace against the recording's: the events it ran, in order, each
/// with the verdict the pin's handler answered.
fn assert_trace(what: &str, want: &[&StEvent], got: &[(RanEvent, bool)]) {
    let got_pairs: Vec<(String, bool)> = got
        .iter()
        .map(|(event, completed)| (ran_name(*event).to_owned(), *completed))
        .collect();
    let want_pairs: Vec<(String, bool)> = want
        .iter()
        .map(|event| (event.kind.clone(), event.ran))
        .collect();
    assert_eq!(
        got_pairs, want_pairs,
        "the {what} side's trace is not the recording's"
    );
}

/// The solo and link sections carry no trace lines, so the check there is the
/// one they do carry: the state entry ran, nothing was dropped, and no
/// collision ran where no door drives one.
fn assert_plain_trace(what: &str, got: &[(RanEvent, bool)]) {
    let names: Vec<&str> = got
        .iter()
        .map(|(event, completed)| {
            assert!(*completed, "the {what} side dropped {}", ran_name(*event));
            ran_name(*event)
        })
        .collect();
    assert_eq!(
        names.first(),
        Some(&"STATE_ENTRY"),
        "the {what} side's trace does not open with its state entry: {names:?}"
    );
    assert!(
        !names.contains(&"COLLISION_START"),
        "the {what} side ran a collision with no door driving one: {names:?}"
    );
}

fn st_note(note: RegionNote, what: &str, got: &mut StDrain) {
    match note {
        RegionNote::Says(says) => {
            for say in says {
                assert_eq!(
                    say.channel, 0,
                    "the {what} run said on channel {}",
                    say.channel
                );
                got.says.push(say.message);
            }
        }
        RegionNote::Ran(events) => got.ran.extend(events),
        RegionNote::Fault(text) => panic!("the {what} run faulted: {text}"),
        RegionNote::Killed { message } => panic!("the {what} run was killed: {message}"),
    }
}

/// The say lines of one recorded case that belong to one side, by the prefix
/// the side's script says (`StCollisionScript`'s `<key>-child` /
/// `<key>-root`).
fn side_says(case: &StCase, prefix: &str) -> Vec<Vec<u8>> {
    case.says
        .iter()
        .filter(|message| {
            String::from_utf8_lossy(message).starts_with(&format!("{prefix} "))
                || String::from_utf8_lossy(message) == prefix
        })
        .cloned()
        .collect()
}

// ── The section runners ──────────────────────────────────────────────────────

/// The solo sections: every part built, its script started through the
/// region-start path, and the part's five state lines, the filter section's
/// probes and its script's say lines compared.
fn run_solo_section(recording: &StatusRecording, name: &str) {
    let section = recording.section(name);
    let groups: Vec<Vec<ObjectPart>> = section
        .cases
        .iter()
        .map(|case| {
            vec![st_part(
                case.root,
                "Prim",
                STATUS_PRIM_AT,
                [0.0; 3],
                1,
                Some(st_item(case.root)),
            )]
        })
        .collect();
    let frame = st_frame(groups);
    for case in &section.cases {
        let (script_key, hash) = case
            .scripts
            .first()
            .unwrap_or_else(|| panic!("the {} case records no script", case.key));
        assert_eq!(
            script_key, &case.key,
            "the {} case's script is not its own",
            case.key
        );
        let item = st_item(case.root);
        let source = st_source(script_key);
        assert_eq!(
            status_sha256(source.as_bytes()),
            hash.as_str(),
            "the {script_key} script on disk is not the one the pin compiled"
        );
        if STATUS_ATTACHED.contains(&case.key.as_str()) {
            let local = frame
                .objects
                .local_id_of_uuid(case.root)
                .expect("the frame holds the part");
            frame.objects.set_attachment(local, 1);
        }
        let rx = start_st_script(&frame, case.root, item, &source);
        // The sink is drained before the part is read, and the sink's lines are
        // the comparison rather than the start's own answer: the drain waits
        // `STATUS_WAIT` for every line the pin recorded and then holds the
        // channel open for `STATUS_QUIET` to prove nothing further arrives, so
        // the read below is of a part whose script has settled and said exactly
        // the recording's lines. `start_st_script`'s doc names the two
        // first-drive readouts this ordering replaces.
        let notes = drain_side(&rx, case.says.len(), &format!("the {} sink", case.key));
        assert_eq!(
            notes.says, case.says,
            "the {} sink's says are not the recording's",
            case.key
        );
        let state = st_state_of(&frame, case.root);
        assert_state(case, "root", &state);
        for probe in &case.probes {
            // The pin's own `CollisionFilteredOut` answer, asked of the filter
            // the script stored: `Status.cs`'s probe lines are the predicate's
            // table, read off the part the call wrote.
            let name = String::from_utf8(probe.name.clone())
                .unwrap_or_else(|error| panic!("the probe's name is not UTF-8: {error}"));
            assert_eq!(
                collision_filter::filtered_out(
                    state.collision_filter_type,
                    &state.collision_filter_name,
                    &probe.key.to_string(),
                    &name,
                ),
                probe.out,
                "the {} part's filter answers probe {} differently than the pin",
                case.key,
                probe.index
            );
        }
        assert_plain_trace(&case.key, &notes.ran);
    }
}

/// The two linkset sections: both parts built and linked, each side's script
/// started where the recording names one, and both parts' states and the
/// driven side's says compared.
fn run_link_section(recording: &StatusRecording, name: &str) {
    let section = recording.section(name);
    let groups: Vec<Vec<ObjectPart>> = section
        .cases
        .iter()
        .map(|case| {
            let child = case
                .child
                .unwrap_or_else(|| panic!("the {} case records no child", case.key));
            let (root_item, child_item) = st_items(case, case.root, child);
            vec![
                st_part(case.root, "Prim", STATUS_PRIM_AT, [0.0; 3], 1, root_item),
                st_part(
                    child,
                    "Child",
                    STATUS_PRIM_AT,
                    STATUS_CHILD_OFFSET,
                    2,
                    child_item,
                ),
            ]
        })
        .collect();
    let frame = st_frame(groups);
    for case in &section.cases {
        let child = case.child.expect("the linkset section records a child");
        let mut started = Vec::new();
        for (script_key, hash) in &case.scripts {
            let (part, suffix) = st_link_side(script_key, &case.key, case.root, child);
            let item = st_item(part);
            let source = st_source(script_key);
            assert_eq!(
                status_sha256(source.as_bytes()),
                hash.as_str(),
                "the {script_key} script on disk is not the one the pin compiled"
            );
            let rx = start_st_script(&frame, part, item, &source);
            started.push((suffix.to_owned(), rx));
        }
        assert!(
            !started.is_empty(),
            "the {} case started no script",
            case.key
        );
        // One scripted side per case, so the case's whole say set is that one
        // side's and the drain below can wait for it. The recording holds one
        // `script` line under each `part` line of this section
        // (`Status.cs`'s `StLinkCases`, which scripts the child alone); a second
        // side would make the count below wrong rather than silent, because the
        // drain waits `STATUS_WAIT` for a line that belongs to the other side.
        assert_eq!(
            started.len(),
            1,
            "the {} case started {} scripts and the drain waits for the whole \
             case's say set on one side",
            case.key,
            started.len()
        );
        // The recording's say lines are the whole link case's, under the link's
        // own key: the side that holds the script answers them and the other
        // holds none, so nothing under this key can come from it
        // (`Status.cs`'s `WriteStSaid` comment). The side is drained before
        // either part is read, as the solo section's is, and its lines are the
        // comparison — `start_st_script`'s doc names why the start's own answer
        // is not.
        let mut got = Vec::new();
        for (suffix, rx) in &started {
            let notes = drain_side(
                rx,
                case.says.len(),
                &format!("the {} {suffix} side", case.key),
            );
            assert_plain_trace(&format!("the {} {suffix} side", case.key), &notes.ran);
            got.extend(notes.says);
        }
        assert_eq!(
            got, case.says,
            "the {} case's says are not the recording's, line for line",
            case.key
        );
        for (who, _) in &case.flags {
            let uuid = if who == "root" { case.root } else { child };
            assert_state(case, who, &st_state_of(&frame, uuid));
        }
    }
}

/// The collision section: every case's linkset built, both scripts settled on
/// their own state-entry completions, the child driven through the door over
/// the case's colliders, and the notifies, the events, the records, both parts'
/// states and the two sides' says compared.
fn run_collide_section(recording: &StatusRecording) {
    let section = recording.section("passcollide");
    let groups: Vec<Vec<ObjectPart>> = section
        .cases
        .iter()
        .map(|case| {
            let child = case
                .child
                .unwrap_or_else(|| panic!("the {} case records no child", case.key));
            let (root_item, child_item) = st_items(case, case.root, child);
            vec![
                st_part(case.root, "Prim", STATUS_PRIM_AT, [0.0; 3], 1, root_item),
                st_part(
                    child,
                    "Child",
                    STATUS_PRIM_AT,
                    STATUS_CHILD_OFFSET,
                    2,
                    child_item,
                ),
            ]
        })
        .collect();
    let frame = st_frame(groups);
    let thread = st_thread(&frame);
    thread
        .set_region_clock(Some(STATUS_BASE_MS))
        .expect("the clock froze");

    for case in &section.cases {
        let child = case.child.expect("the collide section records a child");
        let (target, root, driven) = case
            .collide
            .unwrap_or_else(|| panic!("the {} case records no collide line", case.key));
        assert_eq!(
            driven,
            case.drives.len(),
            "the {} case's drives disagree",
            case.key
        );

        // Both scripts settled before the drive, as the pin's harness requires
        // (`Status.cs`'s `SettleGroup` and its two `ScriptEvents` tests). The
        // witness is each side's own state-entry completion, and the drive below
        // is issued only once both are in hand: the calls these scripts make are
        // scene calls, a scene call is applied before it answers, and a drive
        // that outran one would consult a part whose filter is still the default
        // — type 0, which filters nothing — and so notify a prim the recording
        // posts no event to. `settle_side` names the witness and why the start's
        // two flags are not it.
        let mut items: Vec<(Uuid, Uuid)> = Vec::new();
        let mut sinks: Vec<(String, Uuid, mpsc::Receiver<RegionNote>, StDrain)> = Vec::new();
        for (script_key, hash) in &case.scripts {
            let (part, suffix) = st_link_side(script_key, &case.key, root, child);
            let item = st_item(part);
            let source = st_source(script_key);
            assert_eq!(
                status_sha256(source.as_bytes()),
                hash.as_str(),
                "the {script_key} script on disk is not the one the pin compiled"
            );
            // The two sides say nothing at the start, and that silence is proved
            // by the drain below rather than by the start's own answer: each
            // side's sink is drained to the lines the recording tags to it, and
            // `drain_side_from`'s quiet window fails the case if anything else
            // arrives. `pc-all-drop`'s two sides hold no lines at all, so their
            // drains wait out `STATUS_QUIET` on an empty channel and prove the
            // silence directly. `start_st_script`'s doc names why the start's
            // own answer is not the witness. The settle's own notes ride into
            // that drain, so the start's silence is proved once and the trace
            // comparison still sees the side's whole trace in order.
            let rx = start_st_script(&frame, part, item, &source);
            let what = format!("the {} {suffix} side", case.key);
            let notes = settle_side(&rx, &what);
            items.push((part, item));
            sinks.push((suffix.to_owned(), part, rx, notes));
        }
        assert_eq!(
            items.len(),
            2,
            "the {} case started {} scripts",
            case.key,
            items.len()
        );

        // The drive: the records the pin's physics update named, as the
        // recording's `drive` lines carry them. The link number stamped on each
        // is the DRIVEN part's, not the destination's
        // (`CreateDetObject`'s `linkNumber = LinkNum`, `SceneObjectPart.cs`
        // 2860, the instance method running on the part the update named), so
        // the door is fed records carrying none and the stamp rides the post
        // below, from the driven target's own link number.
        let records: Vec<DetectRecord> = case
            .drives
            .iter()
            .map(|drive| DetectRecord {
                key: drive.key.to_string(),
                name: String::from_utf8_lossy(&drive.name).into_owned(),
                kind: drive.kind,
                pos: drive.pos,
                grab: drive.grab,
                ..DetectRecord::default()
            })
            .collect();
        let notifies = frame
            .script_collision(target, records)
            .expect("the drive was accepted")
            .blocking_wait()
            .expect("the drive answered");

        // The recording's collision lines, in the order the pin posted them:
        // the child's event, then the root's when the child passes its
        // collisions through. The `STATE_ENTRY` lines carry no detect data and
        // no collision of their own, so the trace comparison below takes the
        // whole list and this walk takes the collisions alone.
        let collisions: Vec<&StEvent> = case
            .events
            .iter()
            .filter(|event| event.kind == "COLLISION_START")
            .collect();
        assert_eq!(
            notifies.len(),
            collisions.len(),
            "the {} door notified {} prims, the recording posts {} collisions",
            case.key,
            notifies.len(),
            collisions.len()
        );
        // `CreateDetObject` stamps a record's link number with `this.LinkNum`
        // (`SceneObjectPart.cs` 2860), and `this` is the part the physics
        // update named - the driven target, the child in every case here - and
        // not the prim the event is posted to. So the root's event carries the
        // child's link number too, which is what tells the two apart and what
        // a stamp read off the destination would get wrong.
        let driven_link = frame
            .objects
            .local_id_of_uuid(target)
            .and_then(|local| frame.objects.script_part(local))
            .map(|part| part.link_num)
            .unwrap_or_else(|| panic!("the driven target {} is not live", target));
        for (notify, event) in notifies.iter().zip(&collisions) {
            let suffix = if notify.part == child {
                "child"
            } else if notify.part == root {
                "root"
            } else {
                panic!("the {} door notified a prim that is neither side", case.key)
            };
            let tag = format!("{}-{suffix}", case.key);
            assert_eq!(
                event.tag, tag,
                "the {} door notified the {suffix} prim where the recording posts {tag}",
                case.key
            );
            assert!(event.ran, "the {tag} recording dropped the event");
            assert_eq!(
                event.count,
                Some(notify.records.len()),
                "the {tag} event's detect count is not the records the door kept"
            );
            // The posted argument is the detected count, and the side's own
            // say line reads it back out of the handler (`(string)n`), so the
            // two witnesses have to agree here as they do in the recording.
            assert_eq!(
                event.args,
                vec![notify.records.len().to_string()],
                "the {tag} event's posted argument is not the detected count"
            );
            assert_eq!(
                event.records.len(),
                notify.records.len(),
                "the {tag} recording holds {} records, the door kept {}",
                event.records.len(),
                notify.records.len()
            );
            for (index, (record, kept)) in event.records.iter().zip(&notify.records).enumerate() {
                assert_eq!(record.index, index, "the {tag} record's index differs");
                assert_eq!(
                    record.key.to_string(),
                    kept.key.as_str(),
                    "the {tag} record's key differs"
                );
                assert_eq!(
                    record.name,
                    kept.name.as_bytes(),
                    "the {tag} record's name differs"
                );
                assert_eq!(record.kind, kept.kind, "the {tag} record's type differs");
                assert_eq!(record.pos, kept.pos, "the {tag} record's position differs");
                assert_eq!(record.grab, kept.grab, "the {tag} record's grab differs");
                assert_eq!(
                    record.link, driven_link,
                    "the {tag} record's link number is not the driven target's"
                );
            }
            let item = items
                .iter()
                .find(|(part, _)| *part == notify.part)
                .map(|(_, item)| *item)
                .unwrap_or_else(|| panic!("the notified prim {} holds no script", notify.part));
            let mut stamped = notify.records.clone();
            for record in &mut stamped {
                record.link_number = driven_link;
            }
            thread
                .post_object(
                    item,
                    ObjectPost {
                        event: ObjectEvent::CollisionStart,
                        grab_update: false,
                        pos: [0.0; 3],
                        detect: DetectVars::many(stamped),
                    },
                )
                .unwrap_or_else(|error| panic!("the {tag} post was refused: {error}"));
            thread
                .set_region_clock(Some(STATUS_BASE_MS))
                .expect("the drain ran");
        }

        // The recording writes the child's lines then the root's
        // (`RequireStSaid` per side), and each side's script says its own
        // prefix, so the two are tellable apart.
        for (suffix, _, rx, carried) in sinks {
            let tag = format!("{}-{suffix}", case.key);
            let what = format!("the {} {suffix} side", case.key);
            let want = side_says(case, &tag);
            let got = drain_side_from(&rx, want.len(), &what, carried);
            assert_eq!(
                got.says, want,
                "the {} {} side's says are not the recording's",
                case.key, suffix
            );
            // The side's whole trace: its state entry, then the collisions the
            // door raised and the pin posted, each with the verdict the pin's
            // handler answered. A side the door never notified carries its
            // state entry alone, which is what `pc-all-drop`'s two sides hold.
            let events: Vec<&StEvent> = case
                .events
                .iter()
                .filter(|event| event.tag == tag)
                .collect();
            assert_trace(&what, &events, &got.ran);
        }
        for (who, _) in &case.flags {
            let uuid = if who == "root" { root } else { child };
            assert_state(case, who, &st_state_of(&frame, uuid));
        }
    }
}

// ── The tests ────────────────────────────────────────────────────────────────

/// The `status` section: `llSetStatus`'s eight independent bit tests and
/// `llGetStatus`'s exact-word switch on solo prims, each bit set and read back
/// through the part's stored flags and fields.
#[test]
fn the_status_section_matches_the_phlox_recording() {
    run_solo_section(&status_recording(), "status");
}

/// The `linkstatus` section: the same eight tests with the script in the
/// linkset's child, which is what the pin's root-addressing rules turn on -
/// the two flag bits on the whole object, the four edge, sandbox and axis
/// fields on the root, and the two grab and shadow bits on the calling part.
#[test]
fn the_linkstatus_section_matches_the_phlox_recording() {
    run_link_section(&status_recording(), "linkstatus");
}

/// The `volume` section: `llVolumeDetect` on and off, the chain of the two,
/// and the phantom bit volume detect forces and clears - on solo prims.
#[test]
fn the_volume_section_matches_the_phlox_recording() {
    run_solo_section(&status_recording(), "volume");
}

/// The `volumelink` section: the same, with the script in the child and in the
/// root, which is the root addressing a child's call.
#[test]
fn the_volumelink_section_matches_the_phlox_recording() {
    run_link_section(&status_recording(), "volumelink");
}

/// The `materials` section: `llGetPhysicsMaterial`'s four fields at the part's
/// defaults and after every mask bit of `llSetPhysicsMaterial`, the
/// out-of-range values each setter ignores, and the attachment's silent
/// refusal.
#[test]
fn the_materials_section_matches_the_phlox_recording() {
    run_solo_section(&status_recording(), "materials");
}

/// The `filter` section: `llCollisionFilter`'s packed pair over the accept
/// parity, the name, the id and the two together, the unparseable and nil ids,
/// and the pin's own `CollisionFilteredOut` answers probed against the filter
/// each call stored.
#[test]
fn the_filter_section_matches_the_phlox_recording() {
    run_solo_section(&status_recording(), "filter");
}

/// The `passcollide` section: the collision door. A collider the destination's
/// filter passes and one it drops, the root asked through its own filter when
/// the child passes collisions on and not asked when it does not, the root's
/// own filter refusing the one collider the child let through, the case where
/// nothing survives and no event is posted at all, and the case fold that
/// answers a name the pin stored in lower case.
#[test]
fn the_passcollide_section_matches_the_phlox_recording() {
    run_collide_section(&status_recording());
}

/// The two items a linkset case's parts are built holding, root and child, from
/// the recording's own `script` lines: a side with no line holds no script, and
/// a part built without a running item refuses the region start as `Stopped`
/// (`region_start.rs`'s own rule). The collision cases name both sides, so both
/// hold an item even where one makes no call; the link sections name the side
/// that has calls alone.
fn st_items(case: &StCase, root: Uuid, child: Uuid) -> (Option<Uuid>, Option<Uuid>) {
    let mut items: (Option<Uuid>, Option<Uuid>) = (None, None);
    for (script_key, _) in &case.scripts {
        let (part, suffix) = st_link_side(script_key, &case.key, root, child);
        let slot = if suffix == "root" {
            &mut items.0
        } else {
            &mut items.1
        };
        assert!(
            slot.is_none(),
            "the {} case names two {} scripts",
            case.key,
            suffix
        );
        *slot = Some(st_item(part));
    }
    items
}

/// Which side of a collision case a script key names, and its part.
fn st_link_side(script_key: &str, key: &str, root: Uuid, child: Uuid) -> (Uuid, String) {
    let (part, suffix) = if script_key == format!("{key}-root") {
        (root, "root")
    } else if script_key == format!("{key}-child") {
        (child, "child")
    } else {
        panic!("the {script_key} script belongs to no side of {key}")
    };
    (part, suffix.to_owned())
}
