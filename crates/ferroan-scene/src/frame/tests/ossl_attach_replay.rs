// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q512's replay of `fixtures/script-oracle/ossl-attach.txt` against Ferroan.
//!
//! The recording is what the pin's gate and its `AttachmentsModule` did to the
//! seven `os*` attachment calls this row binds, and this file drives the same
//! twenty-six sections through Ferroan's own doors and compares what each run
//! left behind.
//!
//! The rig is a raw [`Scene`] rather than a [`TerrainFrame`] for one reason: the
//! recording's `worn` line is the wearer's attachment count, [`Scene::attachments_count`]
//! is the only reader of it, and a frame thread's scene is not reachable from
//! outside the thread. Everything else the rig needs — the gate one section's
//! own `[OSSL]` keys build, a viewer seat per agent, the attachments module —
//! is installed the way `ossl_health_replay`'s and Q571d's rigs install it.
//!
//! The script runs on a real [`ScriptThread`] under a bridge that answers its
//! scene calls from this thread, because the two lines that tell a threat-gate
//! refusal apart from a run that reached its end are the script's own: the kill
//! shout on `DEBUG_CHANNEL` and the run state it stopped on. A call driven
//! straight through `Request::ScriptScene` produces neither, and sixteen of the
//! twenty-six sections are nothing but a refusal.
//!
//! The recording's asset key is not read out of it. The set pins each section's
//! script item and asset ids from the section's own position (`OsslAttach.cs`'s
//! `OsslId`), so this file computes the same two from the index and compares the
//! whole kill shout — the one place the asset key is visible, and the reason the
//! ids are pinned at all.
//!
//! One of the twenty-six is not driven, and [`OA_UNDRIVEN`] names it with its
//! reason.
//!
//! `allow-detach-present` is not driven for a divergence in the
//! scripts' fate rather than any gap. The section ends with the pin's module
//! taking the group out of the scene inside the call (`group gone`, `script
//! gone`): the temp branch at `AttachmentsModule.cs` 932 deletes the object
//! (945), unloads its scripts (946-947) and saves nothing, and Ferroan's
//! inventory door mirrors that half — the drive at the foot of this file asserts
//! the group is out of the scene and nothing was posted. But the pin's script
//! dies saying only `after 1`, where Ferroan's detach stops no script
//! (`scene_detach.rs`'s own note on the pin's 900 `ResumeScripts`), so this side
//! reaches its last say and settles a run the section carries no `state` or
//! `status` line for, and the two runs' says cannot be compared. That drive runs
//! the section's own wear and grant over a script this file writes, and checks
//! the removal both sides share.
//!
//! The four count sections are driven, and they drove red at first for a defect
//! in this row's own binding and not in the recording or the rig.
//! `osGetNumberOfAttachments` filled its list argument at list slot one, so the
//! block it handed the engine declared two lists where the binding's own
//! `args=kl` marker declares one, and the generated arm refused that block on
//! its count check before any bridge was consulted: the region start answered an
//! engine error, no `llSay` landed and the script never ran. The slot is zero,
//! as both siblings that read a key and a list — `GetObjectDetails` and
//! `GetVisualParams` — fill it, and the pin's answer for all four is recorded in
//! full: a strided pair per entry, the point named twice answered twice, and a
//! float or an unparseable text each carrying its own pair.
//!
//! The group's own inventory item is half a fix and half a divergence.
//! `osForceAttachToAvatar` and the plain drop wear with `addToInventory: true`
//! and a nil from-item, which reaches the pin's `CopyToInventory(TakeCopy, …)`
//! and leaves `FromItemID` and `LastAttachPoint` set to values the copy path
//! invents. Ferroan names the id its copy worker carries and writes it into the
//! group at 1205 as the pin does, so `fromitem` is compared as a role and the
//! two drop sections are driven; `LastAttachPoint` is still not written, because
//! that write belongs to the copy's own `CopyBundleToInventory` leg and Q571c
//! owns it. The recording keeps `last` because it is what the pin did, and this
//! replay does not compare it.

use super::*;
use ferroan_scripting::{RegionNote, SceneBridge, StartRouting};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The revision the recording was taken at.
const OA_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// How long one section's drive waits for its script to settle or die.
const OA_WAIT: Duration = Duration::from_secs(20);

/// The region clock the drive starts at, in milliseconds.
const OA_BASE_MS: u64 = 5_000;

/// The slack a recorded position may differ by. The pin writes its positions as
/// decimal text, and a drop's landing is a computed value rather than a literal,
/// so an exact `f32` equality would be comparing the text's own rounding.
const OA_POS_TOL: f32 = 1.0e-3;

/// The slack a recorded rotation may differ by. Every rotation the set writes is
/// a binary fraction, so this is far tighter than any real disagreement.
const OA_ROT_TOL: f32 = 1.0e-6;

/// The twenty-six sections, in the order `OsslAttach.cs` yields them.
const OA_SECTIONS: [&str; 26] = [
    "shipped-force-attach-absent",
    "shipped-force-attach-worn",
    "shipped-force-detach-absent",
    "shipped-force-detach-worn",
    "shipped-force-drop-absent",
    "shipped-force-drop-worn",
    "shipped-force-drop-at-absent",
    "shipped-force-drop-at-worn",
    "shipped-drop-absent",
    "shipped-drop-worn",
    "shipped-drop-at-absent",
    "shipped-drop-at-worn",
    "shipped-count-absent",
    "shipped-count-worn",
    "stance-estate-token",
    "stance-disabled",
    "allow-attach",
    "allow-drop-ground",
    "allow-drop-at",
    "allow-drop-noperm",
    "allow-drop-temp",
    "allow-drop-absent",
    "allow-detach-absent",
    "allow-detach-present",
    "allow-count",
    "allow-count-worn",
];

/// How many of those the set yields before the first allowed section: the
/// fourteen shipped-stance refusals and the two other stances the shipped ini
/// produces. The two batteries split on it, so a section the set reorders lands
/// on the side its own stance puts it.
const OA_GATE_SECTIONS: usize = 16;

/// The recording's keys, the ones this replay compares against what Ferroan's
/// own run left behind.
const OA_COMPARED: [&str; 24] = [
    "pin",
    "point",
    "drop-at",
    "atype",
    "itype",
    "perm",
    "wearer",
    "other",
    "missing",
    "section",
    "engine",
    "ossl",
    "script",
    "part",
    "grant",
    "pre-wear",
    "said",
    "worn",
    "group att",
    "group avatar",
    "group pos",
    "group rot",
    "group fromitem",
    "state",
];

/// The recording's keys this replay does not compare, each with its reason.
const OA_SKIPPED: [(&str, &str); 6] = [
    (
        "group last",
        "the pin's copy path invents `LastAttachPoint` on an `addToInventory` wear with a nil from-item; Ferroan does not write it and Q571c owns that gap",
    ),
    (
        "group gone",
        "only the one section the pin's module emptied the scene of inside the call, undriven for the scripts'-fate divergence — see the header",
    ),
    (
        "script gone",
        "the same section: the pin unloads the script with the group at 946, where Ferroan's detach stops none, so the two runs' fates diverge",
    ),
    (
        "status",
        "the pin's run status carries `Found`, `Enabled`, `GeneralEnable`, `LocalDisable` and `queued`, none of which Ferroan's scheduler keeps; its one shared field, the `terminated=` reason, is compared inside the `said` kill shout",
    ),
    (
        "on-run-queue",
        "Ferroan's scheduler holds no run queue for the session to be on or off",
    ),
    (
        "queue",
        "the pin's harness tap counts a queue Ferroan does not hold",
    ),
];

/// The sections this replay does not drive, each with its reason. The header
/// carries the long form; this is the list the two drive tests read, so a
/// section cannot quietly stop being driven.
const OA_UNDRIVEN: [(&str, &str); 1] = [(
    "allow-detach-present",
    "the pin's script dies with the group saying only `after 1`, where Ferroan's detach stops none, so the two runs cannot be compared — see the header",
)];

/// Why one section is not driven, or `None` where this replay drives it.
fn oa_undriven(name: &str) -> Option<&'static str> {
    OA_UNDRIVEN
        .iter()
        .find(|(undriven, _)| *undriven == name)
        .map(|(_, reason)| *reason)
}

// ── The recording ────────────────────────────────────────────────────────────

/// The group's own facts, as the pin's `SceneObjectGroup` answered them. The one
/// key this replay does not compare is checked where the line is read and not
/// stored, so a skip here is a decision and not an unread field.
#[derive(Default, Clone)]
struct OaGroup {
    att: i32,
    avatar: Uuid,
    pos: [f32; 3],
    rot: [f32; 4],
    /// The pin's `FromItemID` role: `false` for its `zero` and `true` for its
    /// `set`. The recording carries the role and not the id, because the id the
    /// copy invents is the pin's own random one; the role is what the two
    /// ground-drop doors read at `AttachmentsModule.cs` 844-846, and comparing
    /// it is what witnesses a wear that named its item.
    fromitem: bool,
}

/// One recorded section. `Clone` is the local drives below', which build one
/// from a recorded section's geometry and change its grant, its wear and its
/// mask.
#[derive(Default, Clone)]
struct OaSection {
    name: String,
    engine: String,
    /// The section's `[OSSL]` keys as `Name Value`, in the order the rig set
    /// them. A section the rig left with no keys records `ossl (shipped)` and
    /// parses to an empty list; no section does now, because the fourteen
    /// `shipped-*` ones carry the shipped file's own stance.
    ossl: Vec<String>,
    script: String,
    part: Uuid,
    owner: Uuid,
    part_at: [f32; 3],
    prim_name: String,
    granter: Uuid,
    mask: i32,
    pre_wear: String,
    says: Vec<(i32, Vec<u8>)>,
    worn: usize,
    group: Option<OaGroup>,
    state: Option<String>,
}

/// The parsed recording: the head's fixed facts and the sections in `Record`'s
/// order.
#[derive(Default)]
struct OaRecording {
    pin: String,
    chest: i32,
    lhand: i32,
    last_valid: i32,
    bad: i32,
    drop_at: String,
    drop_rot: String,
    atype: i32,
    itype: i32,
    perm_attach: i32,
    wearer: Uuid,
    wearer_at: [f32; 3],
    other: Uuid,
    other_at: [f32; 3],
    missing: Uuid,
    sections: Vec<OaSection>,
}

impl OaRecording {
    /// One section by name.
    fn section(&self, name: &str) -> &OaSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("ossl-attach.txt holds no {name} section"))
    }
}

/// Record a key once, so the coverage assertion can ask whether this replay saw
/// every key the recording carries.
fn oa_note(seen: &mut Vec<&'static str>, key: &'static str) {
    if !seen.contains(&key) {
        seen.push(key);
    }
}

fn oa_parse_uuid(text: &str, what: &str) -> Uuid {
    try_parse_uuid(text)
        .unwrap_or_else(|| panic!("the recording's {what} key {text:?} does not parse"))
}

fn oa_parse_float(text: &str, what: &str) -> f32 {
    text.parse()
        .unwrap_or_else(|error| panic!("the recording's {what} {text:?} is not a float: {error}"))
}

fn oa_parse_int(text: &str, what: &str) -> i32 {
    let value = text.parse::<i64>().unwrap_or_else(|error| {
        panic!("the recording's {what} {text:?} is not an integer: {error}")
    });
    i32::try_from(value).unwrap_or_else(|error| {
        panic!("the recording's {what} {value} does not fit an integer: {error}")
    })
}

fn oa_parse_count(text: &str, what: &str) -> usize {
    usize::try_from(oa_parse_int(text, what))
        .unwrap_or_else(|error| panic!("the recording's {what} is negative: {error}"))
}

fn oa_parse_word(text: &str, what: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap_or_else(|error| {
        panic!("the recording's {what} word {text:?} is not a float: {error}")
    })
}

fn oa_hex_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the recording carries a hex field with a half byte in it"
    );
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks(2) {
        let pair = std::str::from_utf8(pair)
            .unwrap_or_else(|error| panic!("the recording's hex is not ASCII: {error}"));
        out.push(
            u8::from_str_radix(pair, 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not a byte: {error}")),
        );
    }
    out
}

fn oa_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Read the recording whole, tie its digest and its head, and return the parsed
/// sections together with every key it carries.
fn oa_recording() -> (OaRecording, Vec<&'static str>) {
    let text = include_str!("../../../../../fixtures/script-oracle/ossl-attach.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/ossl-attach.sha256");
    assert_eq!(
        oa_sha256(text.as_bytes()),
        digest.trim(),
        "ossl-attach.txt does not match the digest beside it"
    );

    let mut recording = OaRecording::default();
    let mut seen = Vec::new();
    let mut current: Option<OaSection> = None;

    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        let fields: Vec<&str> = rest.split(' ').filter(|field| !field.is_empty()).collect();

        // A new section closes the one before it, so the recording's own order
        // is the order this replay drives them in.
        if kind == "section" {
            // The head's fixed facts come before the first section name, so the
            // section they landed in is empty and is dropped rather than pushed.
            if let Some(done) = current.take()
                && !done.name.is_empty()
            {
                recording.sections.push(done);
            }
            current = Some(OaSection {
                name: rest.to_owned(),
                ..OaSection::default()
            });
            oa_note(&mut seen, "section");
            continue;
        }

        let section = current.get_or_insert_with(OaSection::default);
        match kind {
            "pin" => {
                recording.pin = rest.to_owned();
                oa_note(&mut seen, "pin");
            }
            "point" => {
                let (name, value) = match fields.split_first() {
                    Some((name, rest)) => (*name, rest.first().copied().unwrap_or("")),
                    None => panic!("the recording's point line {line:?} names no point"),
                };
                let value = oa_parse_int(value, "point");
                match name {
                    "chest" => recording.chest = value,
                    "lhand" => recording.lhand = value,
                    "last-valid" => recording.last_valid = value,
                    "bad" => recording.bad = value,
                    other => panic!("the recording's head carries an unknown point {other:?}"),
                }
                oa_note(&mut seen, "point");
            }
            "drop-at" => {
                let (pos, rot) = rest.split_once("> <").unwrap_or_else(|| {
                    panic!("the recording's drop-at line {line:?} is not two bracketed vectors")
                });
                recording.drop_at = format!("{pos}>");
                recording.drop_rot = format!("<{rot}");
                oa_note(&mut seen, "drop-at");
            }
            "atype" => {
                recording.atype = oa_parse_int(fields.last().copied().unwrap_or(""), "atype");
                oa_note(&mut seen, "atype");
            }
            "itype" => {
                recording.itype = oa_parse_int(fields.last().copied().unwrap_or(""), "itype");
                oa_note(&mut seen, "itype");
            }
            "perm" => {
                recording.perm_attach = oa_parse_int(fields.last().copied().unwrap_or(""), "perm");
                oa_note(&mut seen, "perm");
            }
            "wearer" => {
                recording.wearer = oa_parse_uuid(fields[0], "wearer");
                recording.wearer_at = [
                    oa_parse_float(fields[2], "wearer x"),
                    oa_parse_float(fields[3], "wearer y"),
                    oa_parse_float(fields[4], "wearer z"),
                ];
                oa_note(&mut seen, "wearer");
            }
            "other" => {
                recording.other = oa_parse_uuid(fields[0], "other");
                recording.other_at = [
                    oa_parse_float(fields[2], "other x"),
                    oa_parse_float(fields[3], "other y"),
                    oa_parse_float(fields[4], "other z"),
                ];
                oa_note(&mut seen, "other");
            }
            "missing" => {
                recording.missing = oa_parse_uuid(fields[0], "missing");
                oa_note(&mut seen, "missing");
            }
            "engine" => {
                section.engine = rest.to_owned();
                oa_note(&mut seen, "engine");
            }
            "ossl" => {
                if rest != "(shipped)" {
                    section.ossl.push(rest.to_owned());
                }
                oa_note(&mut seen, "ossl");
            }
            "script" => {
                // `script gone` is the section the module emptied the scene of,
                // not a hash, and it is one of the two keys this replay does not
                // compare.
                if rest == "gone" {
                    oa_note(&mut seen, "script gone");
                } else {
                    section.script = rest.to_owned();
                    oa_note(&mut seen, "script");
                }
            }
            "part" => {
                section.part = oa_parse_uuid(fields[0], "part");
                section.owner = oa_parse_uuid(fields[2], "part owner");
                section.part_at = [
                    oa_parse_float(fields[4], "part x"),
                    oa_parse_float(fields[5], "part y"),
                    oa_parse_float(fields[6], "part z"),
                ];
                section.prim_name = fields[8].to_owned();
                oa_note(&mut seen, "part");
            }
            "grant" => {
                section.granter = oa_parse_uuid(fields[0], "grant");
                section.mask = oa_parse_int(fields[1], "grant mask");
                oa_note(&mut seen, "grant");
            }
            "pre-wear" => {
                section.pre_wear = rest.to_owned();
                oa_note(&mut seen, "pre-wear");
            }
            "said" => {
                section.says.push((
                    oa_parse_int(fields[0], "said channel"),
                    oa_hex_decode(fields[1]),
                ));
                oa_note(&mut seen, "said");
            }
            "worn" => {
                section.worn = oa_parse_count(rest, "worn");
                oa_note(&mut seen, "worn");
            }
            "group" => {
                if rest == "gone" {
                    oa_note(&mut seen, "group gone");
                } else {
                    section.group = Some(OaGroup {
                        att: oa_parse_int(fields[1], "group att"),
                        avatar: oa_parse_uuid(fields[3], "group avatar"),
                        pos: [
                            oa_parse_float(fields[5], "group pos x"),
                            oa_parse_float(fields[6], "group pos y"),
                            oa_parse_float(fields[7], "group pos z"),
                        ],
                        rot: [
                            f32::from_bits(oa_parse_word(fields[9], "group rot x")),
                            f32::from_bits(oa_parse_word(fields[10], "group rot y")),
                            f32::from_bits(oa_parse_word(fields[11], "group rot z")),
                            f32::from_bits(oa_parse_word(fields[12], "group rot w")),
                        ],
                        fromitem: fields[16] == "set",
                    });
                    // `last` is read here and not stored: the pin's copy path
                    // invents `LastAttachPoint` on an `addToInventory` wear with
                    // a nil from-item, Ferroan writes no counterpart, and Q571c
                    // owns that gap. `fromitem` is stored and compared, because
                    // its role is what the ground doors read. The role vocabulary
                    // is checked so a recording that grew a third role reddens
                    // rather than being quietly skipped.
                    assert!(
                        matches!(fields[16], "zero" | "set"),
                        "the recording's fromitem role {:?} is neither zero nor set",
                        fields[16]
                    );
                    let last = oa_parse_int(fields[14], "group last");
                    assert!(
                        (0..=recording.bad).contains(&last),
                        "the recording's group last point {last} is outside its own range"
                    );
                    oa_note(&mut seen, "group att");
                    oa_note(&mut seen, "group avatar");
                    oa_note(&mut seen, "group pos");
                    oa_note(&mut seen, "group rot");
                    oa_note(&mut seen, "group last");
                    oa_note(&mut seen, "group fromitem");
                }
            }
            "state" => {
                section.state = Some(rest.to_owned());
                oa_note(&mut seen, "state");
            }
            "status" => {
                // Read and not stored: Ferroan's scheduler keeps none of the five
                // fields the pin's status carries, and the one it shares — the
                // `terminated=` reason — is compared inside the `said` shout.
                assert!(
                    rest.contains("RunState=") && rest.contains("queued="),
                    "the recording's status line {line:?} is malformed"
                );
                oa_note(&mut seen, "status");
            }
            "on-run-queue" => {
                assert!(
                    rest == "true" || rest == "false",
                    "the recording's on-run-queue line {line:?} is neither true nor false"
                );
                oa_note(&mut seen, "on-run-queue");
            }
            "queue" => {
                assert!(
                    oa_parse_int(rest, "queue") >= 0,
                    "the recording's queue length is negative"
                );
                oa_note(&mut seen, "queue");
            }
            other => panic!("the recording carries an unknown line {other:?}"),
        }
    }
    if let Some(done) = current
        && !done.name.is_empty()
    {
        recording.sections.push(done);
    }

    (recording, seen)
}

/// The LSL source one section runs. The `.lsl` files are the set's own inputs,
/// so the source is an input here and the recording's `script` line is the tie
/// between the two — never a value this file feeds back to Ferroan.
fn oa_lsl(name: &str) -> &'static str {
    match name {
        "shipped-force-attach-absent" | "shipped-force-attach-worn" | "stance-estate-token" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-force-attach.lsl")
        }
        "shipped-force-detach-absent" | "shipped-force-detach-worn" | "stance-disabled" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-force-detach.lsl")
        }
        "shipped-force-drop-absent" | "shipped-force-drop-worn" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-force-drop.lsl")
        }
        "shipped-force-drop-at-absent" | "shipped-force-drop-at-worn" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-force-drop-at.lsl")
        }
        "shipped-drop-absent" | "shipped-drop-worn" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-drop.lsl")
        }
        "shipped-drop-at-absent" | "shipped-drop-at-worn" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-drop-at.lsl")
        }
        "shipped-count-absent" | "shipped-count-worn" | "allow-count" | "allow-count-worn" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-count.lsl")
        }
        "allow-attach" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-allow.lsl")
        }
        "allow-drop-ground" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-drop-ground.lsl")
        }
        "allow-drop-at" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-drop-at-allowed.lsl")
        }
        "allow-drop-noperm" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-drop-noperm.lsl")
        }
        "allow-drop-temp" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-drop-temp.lsl")
        }
        "allow-drop-absent" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-drop-absent.lsl")
        }
        "allow-detach-absent" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-detach-absent.lsl")
        }
        "allow-detach-present" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-attach-detach-present.lsl")
        }
        other => panic!("this replay does not know the source of the {other} section"),
    }
}

/// The script item one section's script was rezzed under, as the set pins it.
fn oa_script_item(index: usize) -> u128 {
    assert!(index < 64, "the set's id block holds sixty-four sections");
    0x5120_0100 + index as u128
}

/// The script's asset key, which is the only value the recording hides and the
/// only one the kill shout spells.
fn oa_script_asset(index: usize) -> u128 {
    assert!(index < 64, "the set's id block holds sixty-four sections");
    0x5120_0200 + index as u128
}

// ── The rig ──────────────────────────────────────────────────────────────────

/// The scene bridge a raw scene's script thread runs under. A frame installs
/// `FrameBridge`, which routes every call to the frame thread; a raw scene has
/// no frame and the seven handlers are `Scene` methods, so this hands the call
/// to the thread that owns the scene and waits for the answer.
struct OaBridge {
    calls: mpsc::Sender<(SceneCall, mpsc::Sender<SceneAnswer>)>,
}

impl SceneBridge for OaBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let (reply, answered) = mpsc::channel();
        self.calls
            .send((call, reply))
            .unwrap_or_else(|error| panic!("the replay's scene side is gone: {error}"));
        answered
            .recv()
            .unwrap_or_else(|error| panic!("the replay's scene side dropped the call: {error}"))
    }
}

/// The says one drive handed over, shared between the drive and the comparing
/// thread as the sibling replays' sink logs are.
type OaSays = Arc<Mutex<Vec<(i32, Vec<u8>)>>>;

/// The kill a drive ended on, if it ended on one.
type OaKilled = Arc<Mutex<Option<String>>>;

/// The region ini one section's `ossl` lines build, so the gate Ferroan runs is
/// the gate the pin ran and the two cannot drift. An empty list writes no
/// `[OSSL]` section at all, which is what a config with no `[OSSL]` key reads:
/// the gate's own defaults. The shipped sections do not run those — they carry
/// the ten lines `osslDefaultEnable.ini` gives, so both sides read the shipped
/// file's stance and not the gate's fallback for it.
fn oa_ini(ossl: &[String]) -> String {
    let mut out =
        String::from("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n");
    if ossl.is_empty() {
        return out;
    }
    out.push_str("[OSSL]\n");
    for line in ossl {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// One open-circuit viewer on the section's scene, through the frame's own
/// `Request::Attach`. The seat is what makes a scene send reach a feed instead
/// of dropping the packet, and the wear's appearance write needs the same door.
fn oa_seat_viewer(scene: &mut Scene, agent: Uuid) {
    let feed = Arc::new(ViewerFeed::new(AvatarBoard::default()));
    let link = ViewerLink {
        feed,
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of("Attach"),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    let (tx, rx) = oneshot::channel();
    assert!(
        answer(
            Request::Attach {
                agent,
                link,
                reply: tx
            },
            scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the section's scene stopped on the viewer attach"
    );
    rx.blocking_recv()
        .expect("the viewer attach did not answer");
}

/// The attachments module on, installed through the frame's own door.
fn oa_install_module(scene: &mut Scene) {
    let (reply, done) = pending();
    assert!(
        answer(
            Request::AttachmentsConfig {
                config: crate::attachments::AttachmentsModuleConfig {
                    enabled: true,
                    wear_replaces_all: true,
                },
                inventory_access: true,
                reply,
            },
            scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the section's scene stopped on the attachments install"
    );
    assert!(
        done.blocking_wait().unwrap(),
        "the attachments module did not install"
    );
}

/// The scene one section runs on: the pin's part with its script aboard, the
/// gate the section's own `[OSSL]` keys build, both seated agents and the
/// attachments module.
///
/// `from_item` is the item id in the group's row. The local drives below pass
/// the item the rig's wear seated, so the ground door runs its landing on a row
/// that already carries one; every recorded section passes the nil, which is
/// what the pin's row holds at the moment its script runs, because the pin's
/// 1205 write is the attach's own inventory copy and not something the wear
/// brought. On Ferroan that copy's write lands as the `from_item_named` overlay
/// (`StoredScene::set_from_item`) rather than in the row, the admitted row being
/// immutable, so what the two ground doors read at 844-846 on a recorded section
/// is the id the copy minted and not the nil the row arrived with.
fn oa_scene(
    recording: &OaRecording,
    section: &OaSection,
    item: Uuid,
    asset: Uuid,
    from_item: Uuid,
) -> Scene {
    let mut part = crate::xml::blank_part();
    part.uuid = section.part;
    part.owner_id = section.owner;
    // The owner masks the take tests give their own box
    // (`attach.rs`'s `copyable_group`, 920–940; `frame.rs`'s `part` helper): a
    // `blank_part` carries none, and 725–726's copy leg runs through
    // `derez_objects`' `can_take`, whose `CanTakeCopyObject` arm needs `PERM_COPY`
    // in the effective owner mask. Without them the copy is refused, and since
    // Q512's first fix a refused copy publishes no item id, so every section
    // would leave the group at the zero the pin recorded as `fromitem set`.
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.base_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.next_owner_mask = ferroan_types::PERM_MOVE | ferroan_types::PERM_TRANSFER;
    part.name = section.prim_name.clone();
    part.group_position = section.part_at;
    part.shape.scale = [1.0, 1.0, 1.0];
    let mut row = crate::xml::blank_item(1);
    row.item_id = item;
    row.asset_id = asset;
    row.inv_type = recording.itype;
    row.asset_type = recording.atype;
    row.running = true;
    row.perms_granter = section.granter;
    row.perms_mask = section.mask;
    part.items.push(row);
    let group = ObjectGroup {
        from_item_id: from_item,
        rez_parameter: None,
        parts: vec![part],
    };

    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(true, true, 5000.0, 32.0),
    );
    let config = Config::parse(&oa_ini(&section.ossl)).unwrap_or_else(|error| {
        panic!(
            "the {} section's config does not parse: {error}",
            section.name
        )
    });
    scene.ossl = Arc::new(OsslGate::new(&config).unwrap_or_else(|error| {
        panic!("the {} section's gate does not read: {error}", section.name)
    }));
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(
        recording.wearer,
        0,
    )));

    let (save_tx, _save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    let (delete_tx, _delete_rx) = item_delete_channel();
    scene.delete_tx = Some(delete_tx);

    for (agent, at) in [
        (recording.wearer, recording.wearer_at),
        (recording.other, recording.other_at),
    ] {
        scene
            .presences
            .insert(agent, Avatar::new(agent, pose_at(at), false, serials()));
        oa_seat_viewer(&mut scene, agent);
    }
    oa_install_module(&mut scene);
    scene
}

/// Wear the section's object the way the rig wears it: through the pin's own
/// door, `AttachmentsModule.AttachObject` (594-601), silently, at Chest, with
/// `append` false and `addToInventory` on an inventory wear and off on a temp
/// one (`OsslAttach.cs` 699-706). The wear rides the door the viewer's packet
/// and the script's call ride, so an inventory wear runs 725-726's copy here as
/// it runs there and the group carries the item the pin's rig carried, which is
/// the `fromitem set` the one inventory section records.
///
/// The appearance row a **temp** wear leaves is written by hand below. The pin
/// writes none for one — 725-726 is the only writer and a temp wear skips it —
/// and the recording carries no appearance field, so this is the seat's half of
/// Ferroan's `detach_attachment` having something to lift and not a comparison;
/// its two ids are the rig's own and stand in for the copy path's.
fn oa_wear(
    scene: &mut Scene,
    recording: &OaRecording,
    section: &OaSection,
    root: u32,
    index: usize,
) {
    let point = u8::try_from(recording.chest)
        .unwrap_or_else(|error| panic!("the recording's Chest point is out of range: {error}"));
    let add_to_inventory = section.pre_wear == "inventory";
    assert!(
        scene.attach_object(recording.wearer, root, point, true, add_to_inventory, false),
        "the {} section's pre-wear did not seat",
        section.name
    );
    if add_to_inventory {
        // 725-726's copy ran and 755's appearance write went with it, so the row
        // is the module's and not the rig's.
        return;
    }
    let avatar = scene
        .presences
        .get_mut(&recording.wearer)
        .expect("the wearer's presence");
    assert!(
        avatar.appearance_attachments.set_attachment(
            point as i32,
            Uuid::from_u128(0x5120_0300 + index as u128),
            Uuid::from_u128(0x5120_0400 + index as u128),
        ),
        "the {} section's pre-wear wrote no appearance attachment",
        section.name
    );
}

/// What one section's drive handed over.
struct OaRun {
    says: Vec<(i32, Vec<u8>)>,
    kill: Option<String>,
    /// Whether the region start answered `Ok`. A refusal answers `Err`, which is
    /// the pin's `state Killed` read from the other side.
    started: bool,
    queued_state_entry: bool,
    /// Whether the session reads `Waiting` at the end of the drive. A stopped
    /// script's session is closed out before the kill is handed over, so this is
    /// false for a refusal and true for a run that reached its end.
    settled: bool,
}

/// The run one section's script makes.
///
/// The script runs on the thread's own region start while a driver pump stands
/// in for the pin's harness pump and this thread answers the scene calls the
/// script makes. That is the pin's shape and the sibling replay's: pump until
/// the session reads `Waiting` or the script is killed, then hold a fixed
/// window.
///
/// The start is **submitted**, not waited on. `ScriptThread::region_start` ends
/// in a `recv` that cannot fire while the script is inside the bridge above,
/// because the bridge blocks on a reply from this very thread; every section
/// whose script reaches the scene would hang with all three threads asleep. The
/// answer is read at the end of the run instead.
#[allow(clippy::too_many_arguments)]
fn oa_run(
    scene: &mut Scene,
    thread: &Arc<ScriptThread>,
    source: &str,
    item: Uuid,
    asset: Uuid,
    part: Uuid,
    what: &str,
    says: &OaSays,
    killed: &OaKilled,
) -> OaRun {
    let (tx, calls) = mpsc::channel();
    thread
        .set_scene_bridge(Arc::new(OaBridge { calls: tx }) as Arc<dyn SceneBridge>)
        .expect("the scene bridge installed");
    // The gate goes on the thread as well as on the scene and before the first
    // start, because that is where production puts it: the scene's copy answers
    // the handler's per-function level and the thread's copy is what the
    // generated gate arm reads, so without it the two halves of the check would
    // not be one gate.
    thread
        .set_ossl_gate(Arc::clone(&scene.ossl))
        .expect("the section's gate went on the thread");
    scene.script_clock.thread = Some(Arc::clone(thread));

    let log = Arc::clone(says);
    let kill = Arc::clone(killed);
    let sink: RegionSink = Box::new(move |note: RegionNote| match note {
        RegionNote::Says(says) => {
            let mut log = log.lock().unwrap_or_else(|error| error.into_inner());
            for say in says {
                log.push((say.channel, say.message));
            }
        }
        RegionNote::Ran(_) => {}
        RegionNote::Fault(text) => {
            let mut kill = kill.lock().unwrap_or_else(|error| error.into_inner());
            *kill = Some(format!("fault: {text}"));
        }
        RegionNote::Killed { message } => {
            let mut kill = kill.lock().unwrap_or_else(|error| error.into_inner());
            *kill = Some(message);
        }
    });

    let routing = StartRouting {
        object: part,
        flags: 0,
        layout: shipped_layout(),
    };
    let (start_tx, start_rx) = mpsc::channel();
    let answered = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&answered);
    thread
        .region_start_async(
            item,
            asset,
            source.as_bytes(),
            REGION_START_ARRIVAL.change,
            // The four the synchronous form passes for them: a region start posts
            // no `on_rez` and carries no start parameter.
            false,
            0,
            true,
            false,
            sink,
            routing,
            None,
            None,
            None,
            Box::new(move |result| {
                flag.store(true, Ordering::Release);
                let _ = start_tx.send(result);
            }),
        )
        .expect("the section's start was submitted");

    let stop = Arc::new(AtomicBool::new(false));
    let clock = Arc::new(AtomicU64::new(OA_BASE_MS));
    let driver = {
        let thread = Arc::clone(thread);
        let stop = Arc::clone(&stop);
        let clock = Arc::clone(&clock);
        std::thread::spawn(move || {
            let deadline = Instant::now() + OA_WAIT;
            while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
                let now = clock.fetch_add(25, Ordering::Relaxed);
                let _ = thread.set_region_clock(Some(now));
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };

    let deadline = Instant::now() + OA_WAIT;
    loop {
        match calls.recv_timeout(Duration::from_millis(5)) {
            Ok((call, reply)) => {
                let answer = scene.scene_call(&call, None, None);
                let _ = reply.send(answer);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // A session can read `Waiting` before the script has been driven
                // once, and with the start submitted rather than waited on that is
                // a state this loop can reach; the pin's pump cannot, because its
                // pump is already running when it first reads the state. Trusting
                // an unstarted session would end the drive before the script's
                // first call and hand the section an empty log.
                let quiet = answered.load(Ordering::Acquire) && oa_settled(thread, item);
                if quiet || killed.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                    match calls.recv_timeout(Duration::from_millis(250)) {
                        Ok((call, reply)) => {
                            let answer = scene.scene_call(&call, None, None);
                            let _ = reply.send(answer);
                        }
                        Err(_) => break,
                    }
                } else if Instant::now() >= deadline {
                    // The start's own answer is in the message because it is the
                    // fact that tells a section whose script never ran apart from
                    // one whose script ran and did not settle, and the two want
                    // different readings.
                    let answer = match start_rx.try_recv() {
                        Ok(Ok(_)) => "ok".to_owned(),
                        Ok(Err(error)) => format!("{error:?}"),
                        Err(_) => "not answered".to_owned(),
                    };
                    panic!(
                        "the {what} script never settled: run state {:?}, no kill, the start answered {answer}",
                        oa_runstate(thread, item)
                    );
                }
            }
        }
    }

    stop.store(true, Ordering::Release);
    let _ = driver.join();
    let now = clock.fetch_add(25, Ordering::Relaxed) + 1_000;
    let report = thread
        .set_region_clock(Some(now))
        .expect("the settling drive ran");
    assert!(
        !report.capped,
        "the {what} drive hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );

    let start = start_rx
        .recv_timeout(OA_WAIT)
        .unwrap_or_else(|error| panic!("the {what} start never answered: {error}"));
    let (started, queued_state_entry) = match start {
        Ok(start) => (true, start.queued_state_entry),
        Err(_) => (false, false),
    };
    OaRun {
        says: oa_says(says),
        kill: oa_kill(killed),
        started,
        queued_state_entry,
        settled: oa_settled(thread, item),
    }
}

/// The run state the section's session reads, as the pin spells it, or `None`
/// where the thread holds no session.
fn oa_runstate(thread: &ScriptThread, item: Uuid) -> Option<String> {
    thread
        .session_state(item)
        .unwrap_or_else(|error| panic!("the section's session could not be read: {error}"))
        .map(|state| state.runstate.name().to_owned())
}

/// Whether the session has reached the state the pin's settle waits for. A
/// refusal is not a state: the pin closes a stopped session out of the thread's
/// map before it hands the kill over, so a stopped script reads `None` here and
/// the caller's own kill cell is what says it stopped.
fn oa_settled(thread: &ScriptThread, item: Uuid) -> bool {
    matches!(oa_runstate(thread, item).as_deref(), Some("Waiting"))
}

fn oa_says(log: &OaSays) -> Vec<(i32, Vec<u8>)> {
    log.lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

fn oa_kill(killed: &OaKilled) -> Option<String> {
    killed
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

// ── The comparison ───────────────────────────────────────────────────────────

/// Compare two recorded positions, within the text's own rounding.
fn oa_compare_pos(what: &str, section: &str, got: [f32; 3], want: [f32; 3]) {
    for (axis, (got, want)) in got.iter().zip(want).enumerate() {
        assert!(
            (got - want).abs() <= OA_POS_TOL,
            "the {section} section's {what} axis {axis} is {got} and the pin recorded {want}"
        );
    }
}

/// How far one point is from another: the one fact about a landing a door
/// computes that the fixture is able to witness.
fn oa_reach(from: [f32; 3], to: [f32; 3]) -> f32 {
    let offset = [from[0] - to[0], from[1] - to[1], from[2] - to[2]];
    offset.iter().map(|axis| axis * axis).sum::<f32>().sqrt()
}

/// Whether the section's landing is the one a door computes rather than the one
/// a script names: `allow-drop-ground` runs `osForceDropAttachment`
/// (`LSLSystemAPI.cs` 13027-13034), which takes no position and hands the no-position ground door
/// `AttachmentsModule.cs` 818-824's `(2.5, 0, 0)` by the wearer's rotation plus
/// the wearer's absolute position.
///
/// The recording carries the wearer's position and **not** the wearer's
/// rotation, and the two sides do not agree on the second. Every worn section in
/// the file records `pos 12.5 46 23`, which is `OsslWearerAt` exactly, so the
/// pin's presence had not moved by the time its group was read; the landing's
/// own 2.43 degrees off +X is therefore the rotation the presence carried into
/// the pump, and nothing in the recording names it. Ferroan's replay seats its
/// wearer at identity, as this row's landing tests have always done, so the
/// direction is not reproducible from the fixture and the reach is what it
/// witnesses. `allow-drop-at` names its landing in the script and is compared
/// axis by axis, where it matches exactly.
fn oa_landing_computed(name: &str) -> bool {
    name == "allow-drop-ground"
}

/// Compare two recorded rotations, within a slack far tighter than any real
/// disagreement and loose enough to survive a last-bit difference.
fn oa_compare_rot(what: &str, section: &str, got: [f32; 4], want: [f32; 4]) {
    for (component, (got, want)) in got.iter().zip(want).enumerate() {
        assert!(
            (got - want).abs() <= OA_ROT_TOL,
            "the {section} section's {what} component {component} is {got} and the pin recorded {want}"
        );
    }
}

/// Compare one section's run against what the pin recorded of it.
fn oa_compare(recording: &OaRecording, section: &OaSection, scene: &Scene, root: u32, run: &OaRun) {
    let name = &section.name;

    // The says, in emission order, channel and message byte for byte. This is
    // the whole of what tells the sixteen gate refusals apart from one another
    // and from a run that reached its end: the shout names the call, the threat
    // level and the reason, so an implementation that refused a different call,
    // refused silently, or refused one level late would not match.
    assert_eq!(
        run.says.len(),
        section.says.len(),
        "the {name} section said {} and the pin recorded {}",
        run.says.len(),
        section.says.len()
    );
    for (index, (got, want)) in run.says.iter().zip(&section.says).enumerate() {
        assert_eq!(
            got.0, want.0,
            "the {name} section's say {index} went to channel {} and the pin recorded {}",
            want.0, got.0
        );
        assert_eq!(
            got.1.len(),
            want.1.len(),
            "the {name} section's say {index} is a different length from the pin's"
        );
        assert!(
            got.1 == want.1,
            "the {name} section's say {index} reads {:?} and the pin recorded {:?}",
            String::from_utf8_lossy(&got.1),
            String::from_utf8_lossy(&want.1)
        );
    }

    // The wearer's attachment count, the one line that witnesses the object
    // leaving or staying on.
    let worn = scene.attachments_count(recording.wearer);
    assert_eq!(
        worn, section.worn,
        "the {name} section left {worn} worn and the pin recorded {}",
        section.worn
    );

    // The group's own facts. A section the pin emptied the scene of is not
    // driven, so a group here is always a group there.
    let want = section
        .group
        .as_ref()
        .unwrap_or_else(|| panic!("the {name} section records no group and this replay drove it"));
    let view = scene.objects.view(root).unwrap_or_else(|| {
        panic!("the {name} section's group is gone from Ferroan's scene and the pin kept it")
    });
    let att = scene.objects.attachment_point(root);
    assert_eq!(
        att as i32, want.att,
        "the {name} section left the group attached at point {att} and the pin recorded {}",
        want.att
    );
    if want.att == 0 {
        assert!(
            want.avatar.is_nil(),
            "the {} section's group is unattached and the pin recorded it on {} ",
            name,
            want.avatar
        );
        assert_eq!(
            scene.wearer_of(root),
            None,
            "the {name} section left the group on a wearer and the pin recorded nobody"
        );
        if oa_landing_computed(name) {
            // The reach from the wearer and not the axes: `oa_landing_computed`
            // names why the direction is not in the fixture.
            let want_reach = oa_reach(want.pos, recording.wearer_at);
            let got_reach = oa_reach(view.part.group_position, recording.wearer_at);
            assert!(
                (got_reach - want_reach).abs() <= OA_POS_TOL,
                "the {name} section landed {got_reach} from its wearer and the pin recorded {want_reach}"
            );
        } else {
            oa_compare_pos("group pos", name, view.part.group_position, want.pos);
        }
        oa_compare_rot("group rot", name, view.part.rotation, want.rot);
    } else {
        assert_eq!(
            want.avatar, recording.wearer,
            "the {} section's worn group is recorded on an agent other than the wearer",
            name
        );
        assert_eq!(
            scene.wearer_of(root),
            Some(recording.wearer),
            "the {name} section's group is worn by someone else and the pin recorded the wearer"
        );
        // A worn group's absolute position is the wearer's, which the pin's own
        // getter answers and a Ferroan part does not carry, so `group pos` and
        // `group rot` are compared only where the group ended on the ground.
        // Q571c owns the inventory side of the same wear.
    }

    // The pin's `FromItemID` role, in either state. The id itself is the copy's
    // own random one and the recording keeps the role, which is what the two
    // ground-drop doors read at `AttachmentsModule.cs` 844-846: a wear that
    // named its item can be dropped and one that named none cannot. Ferroan's
    // wear names the id it hands the copy worker
    // (`crate::take::TakeJob::named_item`) and writes it into the group at 1205,
    // so the role agrees on both sides and a wear that stopped naming one
    // reddens here rather than only in a unit test of its own.
    let from_item = scene.objects.group_meta(root).0;
    assert_eq!(
        !from_item.is_nil(),
        want.fromitem,
        "the {name} section left the group's from-item {from_item} and the pin recorded it {}",
        if want.fromitem { "set" } else { "zero" }
    );

    // The run state: `Killed` is the gate's refusal and `Waiting` is the script
    // reaching its last say and holding.
    match section.state.as_deref() {
        Some("Killed") => {
            assert!(
                !run.started,
                "the {name} section's run started and the pin killed it"
            );
            assert!(
                run.kill.is_some(),
                "the {name} section was killed by the pin and Ferroan's run carried no kill"
            );
            assert!(
                !run.settled,
                "the {name} section's session survived its kill"
            );
        }
        Some("Waiting") => {
            assert!(
                run.started,
                "the {name} section's run was refused and the pin ran it"
            );
            assert!(
                run.queued_state_entry,
                "the {name} section's run queued no state_entry"
            );
            assert!(
                run.kill.is_none(),
                "the {name} section ran to its end and Ferroan killed it: {:?}",
                run.kill
            );
            assert!(
                run.settled,
                "the {name} section's session does not read Waiting at the end of the drive"
            );
        }
        other => {
            panic!("the {name} section's recorded state {other:?} is neither Killed nor Waiting")
        }
    }
}

/// Drive one section end to end and compare it.
fn oa_run_section(recording: &OaRecording, section: &OaSection, index: usize) {
    let source = oa_lsl(&section.name);
    assert_eq!(
        oa_sha256(source.as_bytes()),
        section.script,
        "the {} section's recorded script is not the fixture's",
        section.name
    );

    let item = Uuid::from_u128(oa_script_item(index));
    let asset = Uuid::from_u128(oa_script_asset(index));
    let mut scene = oa_scene(recording, section, item, asset, Uuid::nil());
    let root = scene
        .objects
        .root_of_uuid(section.part)
        .unwrap_or_else(|| panic!("the {} section's part is not in the scene", section.name));
    if section.pre_wear != "none" {
        oa_wear(&mut scene, recording, section, root, index);
    }

    let says: OaSays = Arc::new(Mutex::new(Vec::new()));
    let killed: OaKilled = Arc::new(Mutex::new(None));
    let thread = Arc::new(ScriptThread::start().expect("the script thread started"));
    let run = oa_run(
        &mut scene,
        &thread,
        source,
        item,
        asset,
        section.part,
        &section.name,
        &says,
        &killed,
    );
    oa_compare(recording, section, &scene, root, &run);
}

// ── The tests ────────────────────────────────────────────────────────────────

/// The recording's own structure: the digest, the pin, the four points, the two
/// type ids, the drop-at literals against the sources that say them, every
/// section's script against its `.lsl`, the section order and the two-way
/// coverage of the compared and skipped keys. This test runs no script, so it
/// reddens on a set that moved without one that takes minutes to reach.
#[test]
fn ossl_attach_recording_ties_to_the_pin() {
    let (recording, seen) = oa_recording();
    assert_eq!(
        recording.pin, OA_PIN,
        "the recording was not taken at the pin"
    );

    assert_eq!(recording.chest, 1, "the recording's Chest is not point one");
    assert_eq!(
        u8::try_from(recording.lhand).expect("the recording's LeftHand fits a point"),
        crate::attachments::LEFT_HAND_POINT,
        "the recording's LeftHand disagrees with Ferroan's"
    );
    assert_eq!(
        u8::try_from(recording.last_valid).expect("the recording's LastValid fits a point"),
        crate::attachments::LAST_VALID_POINT,
        "the recording's LastValid disagrees with Ferroan's"
    );
    assert_eq!(
        recording.bad,
        recording.last_valid + 1,
        "the recording's bad point is not one past LastValid"
    );
    assert_eq!(
        recording.atype,
        crate::notecard::ASSET_TYPE_LSL_TEXT,
        "the recording's script asset type disagrees with Ferroan's"
    );
    assert_eq!(
        recording.itype,
        crate::region_start::INV_TYPE_LSL,
        "the recording's script inventory type disagrees with Ferroan's"
    );
    assert_eq!(
        recording.perm_attach,
        super::scene_permissions::PERM_ATTACH,
        "the recording's attach permission disagrees with Ferroan's"
    );
    assert_ne!(
        recording.missing, recording.wearer,
        "the count's not-here key is the wearer"
    );
    assert_ne!(
        recording.missing, recording.other,
        "the count's not-here key is the second agent"
    );

    assert_eq!(
        recording.sections.len(),
        OA_SECTIONS.len(),
        "the recording holds a different number of sections from the set"
    );
    for (index, name) in OA_SECTIONS.iter().enumerate() {
        let section = &recording.sections[index];
        assert_eq!(
            &section.name, name,
            "the recording's section {index} is out of order"
        );
        assert!(
            !section.engine.is_empty(),
            "the {name} section names no engine"
        );
        assert!(
            !section.script.is_empty(),
            "the {name} section names no script"
        );
        assert!(
            matches!(section.pre_wear.as_str(), "none" | "temp" | "inventory"),
            "the {name} section's pre-wear {:?} is not a role this replay knows",
            section.pre_wear
        );
        assert!(
            section.granter.is_nil() || section.granter == recording.wearer,
            "the {name} section grants to an agent the rig never seated"
        );

        // Every script names the three agents the head declares and the set's
        // own sources carry them, so the head and the sources cannot drift
        // apart without this reddening.
        let source = oa_lsl(name);
        assert_eq!(
            oa_sha256(source.as_bytes()),
            section.script,
            "the {name} section's recorded script is not the fixture's"
        );
        for agent in [recording.wearer, recording.other, recording.missing] {
            assert!(
                source.contains(&agent.to_string()),
                "the {name} section's script does not name the agent the head declares"
            );
        }
        // The drop-at literals are the script's own, so the head's line and the
        // sources it came from are the same text. The sources that carry them are
        // the ones whose call takes a position, and only those: the plain drop
        // scripts name no position, and a section named for a drop that is absent
        // still wears the plain source.
        if source.contains("AttachmentAt(") {
            assert!(
                source.contains(&recording.drop_at) && source.contains(&recording.drop_rot),
                "the {name} section's source does not say the drop-at the head records"
            );
        }
    }

    // The head records a drop-at only because some source asks for one; if no
    // source did, the head's line would be a fact nothing reads.
    assert!(
        recording
            .sections
            .iter()
            .any(|section| oa_lsl(&section.name).contains("AttachmentAt(")),
        "the head records a drop-at no section's source asks for"
    );

    // The two-way coverage the sibling replays use: a key the recording carries
    // and this replay neither compares nor skips reddens, and a key it lists and
    // the recording no longer carries reddens too.
    for key in &seen {
        assert!(
            OA_COMPARED.contains(key) || OA_SKIPPED.iter().any(|(skipped, _)| skipped == key),
            "the recording carries {key:?} and this replay neither compares nor skips it"
        );
    }
    for key in OA_COMPARED {
        assert!(
            seen.contains(&key),
            "this replay compares {key:?} and the recording no longer carries it"
        );
    }
    for (key, _) in &OA_SKIPPED {
        assert!(
            seen.contains(key),
            "this replay skips {key:?} and the recording no longer carries it"
        );
    }
    for (name, _) in &OA_UNDRIVEN {
        assert!(
            OA_SECTIONS.contains(name),
            "this replay does not drive {name:?} and the set no longer yields it"
        );
    }
    assert_eq!(
        OA_SECTIONS.len() - OA_UNDRIVEN.len(),
        25,
        "this replay drives twenty-five sections and the set now yields a different number"
    );
}

/// The text a panicked section left, so the reader of a red battery sees every
/// section's verdict and not only the first one's.
fn oa_panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "the section failed with no message".to_owned()
    }
}

/// Drive one section and keep its failure instead of raising it.
///
/// A battery over twenty-six sections owes the reader a verdict per section. The
/// first panic would owe one and hide the other twenty-five, and a section that
/// is red for a reason this row owns would look like twenty-five that are red
/// for reasons it does not.
fn oa_drive(recording: &OaRecording, section: &OaSection, index: usize, failed: &mut Vec<String>) {
    let driven = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        oa_run_section(recording, section, index);
    }));
    if let Err(payload) = driven {
        failed.push(format!("{}: {}", section.name, oa_panic_text(&*payload)));
    }
}

/// The sixteen sections that run the shipped stance and the two other stances
/// the shipped ini produces on one key each. Every one of them is a gate
/// refusal: the script stops at its first `os*` call, the shout names the call
/// and the reason, and the object is left exactly as the rig wore it.
///
/// The fourteen shipped sections run the shipped file's stance and not the
/// gate's defaults, and the two are a different configuration that answers a
/// different text. `osslDefaultEnable.ini` gives `osForceDetachFromAvatar` a
/// `false` at 210, which the gate answers with "disabled in region
/// configuration", and gives the other six the estate form, which the gate
/// answers on the tokens and never on the threat level; a section with no
/// `[OSSL]` key reaches the threat-level branch instead, which is a region no
/// shipped server runs. This replay feeds Ferroan the same ten lines, so both
/// sides refuse on the tokens and the stance cannot drift between them.
#[test]
fn ossl_attach_shipped_stance_refuses_every_call() {
    let (recording, _seen) = oa_recording();
    let mut failed = Vec::new();
    for (index, entry) in OA_SECTIONS.iter().enumerate().take(OA_GATE_SECTIONS) {
        let name = *entry;
        let section = recording.section(name);
        if name.starts_with("stance-") {
            assert_eq!(
                section.ossl.len(),
                1,
                "the {name} section carries {} `[OSSL]` lines, and one key each is what ties it to the one text it records",
                section.ossl.len()
            );
        } else {
            // The two lines that tell the shipped file apart from the gate's
            // defaults: the `false` at 210 and the estate form at 156. Without
            // both this battery is the old one, refusing on the threat level a
            // region with no `[OSSL]` section reads.
            assert!(
                section
                    .ossl
                    .iter()
                    .any(|line| line == "Allow_osForceDetachFromAvatar = false")
                    && section.ossl.iter().any(|line| {
                        line == "Allow_osForceAttachToAvatar = ESTATE_MANAGER,ESTATE_OWNER"
                    }),
                "the {name} section carries {} `[OSSL]` line(s) and neither of the two that make the shipped file's stance",
                section.ossl.len()
            );
        }
        assert!(
            oa_undriven(name).is_none(),
            "the {name} section is a gate refusal and this replay does not drive it: {}",
            oa_undriven(name).unwrap_or("")
        );
        oa_drive(&recording, section, index, &mut failed);
    }
    assert!(
        failed.is_empty(),
        "{} of the shipped-stance sections did not match the pin:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// The ten allowed sections: the ones that tell the seven calls apart from one
/// another and from a refusal. `allow-detach-present` is not driven and the
/// header names why.
#[test]
fn ossl_attach_allowed_sections_run() {
    let (recording, _seen) = oa_recording();
    let mut failed = Vec::new();
    for (index, entry) in OA_SECTIONS.iter().enumerate().skip(OA_GATE_SECTIONS) {
        let name = *entry;
        if oa_undriven(name).is_some() {
            continue;
        }
        oa_drive(&recording, recording.section(name), index, &mut failed);
    }
    assert!(
        failed.is_empty(),
        "{} of the allowed sections did not match the pin:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

// ── The landings and the inventory door ──────────────────────────────────────
//
// The twenty-five driven sections above reach the ground door twice, and only
// twice: `allow-drop-ground` and `allow-drop-at` each drop the object their own
// script wore, so each ends on the ground and each compares a landing — the
// plain drop's 2.5 m along the wearer's +X and the positioned drop's two
// literals. What no recorded section reaches is a grant of its own.
// `allow-detach-present`, the one undriven section, stops at the scripts'
// divergent fate the header names, and no section at all grants
// `osForceDropAttachmentAt`, so its two shipped sections reach that handler only
// as far as its gate. A swapped position and rotation, a wrong argument slot, or
// a door handed the wrong subject would therefore still have matched every grant
// the recording carries.
//
// These five drives close that. Each wears the group through the rig with the
// from-item the ground door accepts — the item the rig's own wear seats, which
// is the state the pin's inventory wear writes at 725-726 and 1205 — and runs a
// script written here rather than read from a fixture, so the grant is one no
// recorded section carries and the call is reached through the same LSL, binding
// and scene dispatch the recorded sections reach it through.
//
// Two more drives sit under this heading and close a gap of the count's own,
// neither a landing: the parse refusal at 14013, which both count sections miss
// because their one fixture's three keys are all UUIDs, and the bound above the
// byte the wearer's list stores, which no section reaches because its largest
// point is the text "42". Both wear at Chest and ask over a grant no recorded
// section carries, and neither compares a landing.
//
// The expected values are the pin's. The two positioned drops land where the
// recording's `allow-drop-at` section lands, at the same two literals its head
// carries, and the force detach ends `group gone` where that section ends it.
// The plain ground drop's expectation is the pin's own 818-824 arithmetic on the
// rig's wearer, whom `pose_at` seats at identity rotation, so the offset is the
// wearer's +X unrotated; the test below reads the recording's own landing to
// prove that offset is the 2.5 m the pin's arithmetic carries.

/// The id this file's local drives take, past the twenty-six recorded sections
/// and inside the uuid family the set pins for this row.
const OA_LOCAL_INDEX: usize = 30;

/// The from-item one local wear seats: the same id [`oa_wear`] writes into the
/// appearance attachment, so the door's 858 detach finds the entry it lifts.
fn oa_local_from_item(index: usize) -> Uuid {
    Uuid::from_u128(0x5120_0300 + index as u128)
}

/// The `[OSSL]` key that lets one call through the gate, in the shape the
/// recording's own `allow-*` sections carry (`OsslAttach.cs` 206, `OsslAllow`).
fn oa_allow(function: &str) -> String {
    format!("Allow_{function} = true")
}

/// One of the head's `drop-at` literals, parsed into its components. The
/// recording stores them as the LSL vector text itself, so a local script asks
/// for the same numbers and the assertion expects the landing the pin recorded
/// for them.
fn oa_drop_words(text: &str, length: usize) -> Vec<f32> {
    let words: Vec<f32> = text
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .split(',')
        .map(|word| {
            word.trim().parse().unwrap_or_else(|error| {
                panic!("the recording's drop-at literal {text:?} does not parse: {error}")
            })
        })
        .collect();
    assert_eq!(
        words.len(),
        length,
        "the recording's drop-at literal {text:?} is not a vector of {length}"
    );
    words
}

fn oa_drop_pos(text: &str) -> [f32; 3] {
    let words = oa_drop_words(text, 3);
    [words[0], words[1], words[2]]
}

fn oa_drop_rot(text: &str) -> [f32; 4] {
    let words = oa_drop_words(text, 4);
    [words[0], words[1], words[2], words[3]]
}

/// One local script: a comment naming it as not a fixture's, then `body`.
fn oa_local_script(comment: &str, body: &str) -> String {
    format!(
        "// Q512 (P4.G14.2): a local drive beside the recording, not a fixture — \
         {comment}\ndefault\n{{\n    state_entry()\n    {{\n{body}\n    }}\n}}\n"
    )
}

/// What one local drive handed over.
struct OaLocal {
    scene: Scene,
    root: u32,
    run: OaRun,
    /// The inventory-save jobs the drive posted, read by the one case that asks
    /// whether a wear wrote nothing to the wearer's inventory. The channel is
    /// wired where the region installs it and no test here runs a worker, so a
    /// job that arrives is a job the door posted and nothing else.
    saves: tokio::sync::mpsc::Receiver<crate::attachment_save::AttachmentSave>,
}

/// One local drive: a section built from the recording's own geometry with a
/// grant, a permission mask and a wear of the caller's, a from-item the ground
/// door accepts, and a script the caller writes.
#[allow(clippy::too_many_arguments)]
fn oa_local_drive(
    recording: &OaRecording,
    name: &str,
    index: usize,
    grant: &str,
    mask: i32,
    from_item: Uuid,
    source: &str,
) -> OaLocal {
    let mut section = recording.section("allow-drop-at").clone();
    section.name = name.to_string();
    section.ossl = vec![oa_allow(grant)];
    section.mask = mask;
    // The wear kind follows the item the drive hands the row, which is the
    // pin's own distinction at 844-846: a nil from-item is the temp wear, which
    // 725-726 skips and which `osForceDetachFromAvatar` takes out of the scene
    // at 930-932, and an item is the inventory wear, whose copy runs and whose
    // landing the ground door will carry. `oa_wear` reads this to decide whether
    // the module or the rig writes the appearance row.
    section.pre_wear = if from_item.is_nil() {
        "temp"
    } else {
        "inventory"
    }
    .to_string();
    let item = Uuid::from_u128(oa_script_item(index));
    let asset = Uuid::from_u128(oa_script_asset(index));
    let mut scene = oa_scene(recording, &section, item, asset, from_item);
    let (save_tx, saves) = attachment_save_channel();
    scene.attachment_save_tx = Some(save_tx);
    let root = scene
        .objects
        .root_of_uuid(section.part)
        .unwrap_or_else(|| panic!("the {name} drive's part is not in the scene"));
    oa_wear(&mut scene, recording, &section, root, index);

    let says: OaSays = Arc::new(Mutex::new(Vec::new()));
    let killed: OaKilled = Arc::new(Mutex::new(None));
    let thread = Arc::new(ScriptThread::start().expect("the script thread started"));
    let run = oa_run(
        &mut scene,
        &thread,
        source,
        item,
        asset,
        section.part,
        name,
        &says,
        &killed,
    );
    OaLocal {
        scene,
        root,
        run,
        saves,
    }
}

/// The drive ran, its grant held and the script reached its last say, which is
/// what tells a call that ran apart from a gate refusal and from a handler that
/// killed the script.
fn oa_local_said(local: &OaLocal, name: &str) {
    assert!(
        local.run.started,
        "the {name} drive's run was refused and its grant did not hold"
    );
    assert!(
        local.run.kill.is_none(),
        "the {name} drive was killed and its grant did not hold: {:?}",
        local.run.kill
    );
    assert_eq!(
        local.run.says.len(),
        1,
        "the {name} drive said {} times and its script says once",
        local.run.says.len()
    );
    assert_eq!(
        local.run.says[0].0, 0,
        "the {name} drive said on channel {} and not on the public one",
        local.run.says[0].0
    );
    assert_eq!(
        local.run.says[0].1,
        b"done".to_vec(),
        "the {name} drive said {:?}",
        String::from_utf8_lossy(&local.run.says[0].1)
    );
}

/// The landed group: off the wearer, unattached, on nobody, at the place and
/// orientation the script asked for, and with its inventory item cleared, which
/// is the pin's 866.
fn oa_local_landed(
    recording: &OaRecording,
    local: &OaLocal,
    name: &str,
    pos: [f32; 3],
    rot: [f32; 4],
) {
    oa_local_said(local, name);
    assert_eq!(
        local.scene.attachments_count(recording.wearer),
        0,
        "the {name} drive left the object worn and the pin's door lands it"
    );
    assert_eq!(
        local.scene.objects.attachment_point(local.root) as i32,
        0,
        "the {name} drive left the group attached and the pin's door lifts the mark"
    );
    assert_eq!(
        local.scene.wearer_of(local.root),
        None,
        "the {name} drive left the group on a wearer and the pin lifted it"
    );
    let view = local
        .scene
        .objects
        .view(local.root)
        .unwrap_or_else(|| panic!("the {name} drive's group is gone and the pin landed it"));
    oa_compare_pos("group pos", name, view.part.group_position, pos);
    oa_compare_rot("group rot", name, view.part.rotation, rot);
    assert!(
        local.scene.objects.group_meta(local.root).0.is_nil(),
        "the {name} drive left the group's inventory item set and the pin zeroes it at 866"
    );
}

/// `osForceDropAttachmentAt` (13037-13044) over a wear whose from-item the
/// ground door accepts. No recorded section grants this call — the shipped ini
/// refuses it and no `allow-*` section names it — so this is the only drive of
/// its argument read, vector slot 0 and rotation slot 0, and of its door. It
/// lands where the recording's `allow-drop-at` lands at the same two literals,
/// and the mask is zero, which is the whole difference from `osDropAttachmentAt`
/// and the reason the object lands without a permission.
#[test]
fn ossl_attach_force_drop_at_lands_at_the_recording_s_place() {
    let (recording, _seen) = oa_recording();
    let pos = oa_drop_pos(&recording.drop_at);
    let rot = oa_drop_rot(&recording.drop_rot);
    let body = format!(
        "        osForceDropAttachmentAt({}, {});\n        llSay(0, \"done\");",
        recording.drop_at, recording.drop_rot
    );
    let local = oa_local_drive(
        &recording,
        "force-drop-at",
        OA_LOCAL_INDEX,
        "osForceDropAttachmentAt",
        0,
        oa_local_from_item(OA_LOCAL_INDEX),
        &oa_local_script("osForceDropAttachmentAt", &body),
    );
    oa_local_landed(&recording, &local, "force-drop-at", pos, rot);
}

/// `osDropAttachmentAt` (13380-13388) at the recording's own two literals under
/// the grant `allow-drop-at` carries and the permission that section's row holds,
/// which is the same drive the recording's section makes and the one this replay
/// lists as undriven: the landing below is the recording's, read out of the
/// section it belongs to rather than written here.
#[test]
fn ossl_attach_drop_at_lands_where_the_recording_landed() {
    let (recording, _seen) = oa_recording();
    let pos = oa_drop_pos(&recording.drop_at);
    let rot = oa_drop_rot(&recording.drop_rot);
    let want = recording
        .section("allow-drop-at")
        .group
        .as_ref()
        .unwrap_or_else(|| panic!("allow-drop-at records no group"));
    let body = format!(
        "        osDropAttachmentAt({}, {});\n        llSay(0, \"done\");",
        recording.drop_at, recording.drop_rot
    );
    let local = oa_local_drive(
        &recording,
        "drop-at",
        OA_LOCAL_INDEX + 1,
        "osDropAttachmentAt",
        recording.perm_attach,
        oa_local_from_item(OA_LOCAL_INDEX + 1),
        &oa_local_script("osDropAttachmentAt", &body),
    );
    oa_local_landed(&recording, &local, "drop-at", pos, rot);
    // The landing this drive makes is the one the pin recorded of the section it
    // stands in for, so the two cannot drift apart unnoticed.
    oa_compare_pos("group pos", "drop-at", want.pos, pos);
    oa_compare_rot("group rot", "drop-at", want.rot, rot);
}

/// The rotation half of the positioned door, asked at a second orientation. The
/// literal above is `<1, 0, 0, 0>`, which in the (x, y, z, w) order both sides
/// read an LSL rotation vector in is 180 degrees about +X and not the identity:
/// the pin's 875 test reads it as not the identity, and the section's own
/// `group rot` carries `3f800000 00000000 00000000 00000000`. Its one non-zero
/// word sits in the first slot, so what that drive cannot see is a swap among
/// the three zeros; this one asks a quarter turn about +Z, its two non-zero
/// words in the last two slots, and expects the group to carry them.
///
/// The turn's words live once, as the text a script writes, and the expectation
/// parses them back with [`oa_drop_rot`] rather than restating them as a Rust
/// float: the two spellings of 1/√2 are the same number to a script and two
/// literals to the compiler, and only one of them is the pin's. The pin stores
/// the rotation it is asked for as it is asked, 877 handing it to
/// `UpdateGroupRotationR`, which assigns the part's `RotationOffset` outright
/// (`SceneObjectGroup.cs` 5973-5975 and `SceneObjectPart.cs` 5188-5198), so the
/// text a script writes is the whole of what either side can be right about and
/// no recorded rotation of the same ask could say more.
const OA_QUARTER_TURN: &str = "0.0, 0.0, 0.7071068, 0.7071068";

#[test]
fn ossl_attach_drop_at_writes_a_rotation_that_is_not_identity() {
    let (recording, _seen) = oa_recording();
    let pos = oa_drop_pos(&recording.drop_at);
    let rot = oa_drop_rot(OA_QUARTER_TURN);
    let body = format!(
        "        osDropAttachmentAt({}, <{OA_QUARTER_TURN}>);\n        llSay(0, \"done\");",
        recording.drop_at
    );
    let local = oa_local_drive(
        &recording,
        "drop-at-turn",
        OA_LOCAL_INDEX + 2,
        "osDropAttachmentAt",
        recording.perm_attach,
        oa_local_from_item(OA_LOCAL_INDEX + 2),
        &oa_local_script("osDropAttachmentAt over a quarter turn", &body),
    );
    oa_local_landed(&recording, &local, "drop-at-turn", pos, rot);
}

/// `osForceDropAttachment` (13027-13034), the no-position ground door, which
/// computes the wearer-relative offset itself from the pin's 2.5 m along the
/// wearer's +X (818-824). The rig's wearer is seated at identity rotation, so
/// the offset is the wearer's +X and the landing is exact; the assertion below
/// reads the recording's own landing first, to prove that offset is the 2.5 m
/// the pin's arithmetic carries and not a number this side chose.
#[test]
fn ossl_attach_force_drop_lands_the_pin_s_two_and_a_half_metres_out() {
    let (recording, _seen) = oa_recording();
    let recorded = recording
        .section("allow-drop-ground")
        .group
        .as_ref()
        .unwrap_or_else(|| panic!("allow-drop-ground records no group"));
    let mut offset = [0.0_f32; 3];
    for axis in 0..3 {
        offset[axis] = recorded.pos[axis] - recording.wearer_at[axis];
    }
    let magnitude: f32 = offset.iter().map(|axis| axis * axis).sum::<f32>().sqrt();
    assert!(
        (magnitude - 2.5).abs() <= 1.0e-3,
        "the recording's allow-drop-ground lands {} from its wearer and the pin's 818-824 offset is 2.5",
        magnitude
    );
    let want = [
        recording.wearer_at[0] + 2.5,
        recording.wearer_at[1],
        recording.wearer_at[2],
    ];
    let local = oa_local_drive(
        &recording,
        "force-drop-ground",
        OA_LOCAL_INDEX + 3,
        "osForceDropAttachment",
        0,
        oa_local_from_item(OA_LOCAL_INDEX + 3),
        &oa_local_script(
            "osForceDropAttachment",
            "        osForceDropAttachment();\n        llSay(0, \"done\");",
        ),
    );
    // The orientation is the recording's own, because neither side writes one:
    // the 818 form hands the door `Quaternion.Identity` and the door runs
    // 875's `UpdateGroupRotationR` only when the rotation is not identity, so
    // both leave the group carrying the rig's. The recording's four words are
    // `00000000 00000000 00000000 3f800000`, which is (0, 0, 0, 1) in the
    // (x, y, z, w) order both sides read an LSL rotation vector in.
    oa_local_landed(&recording, &local, "force-drop-ground", want, recorded.rot);
}

/// `osForceDetachFromAvatar` (13016-13025) over a wear with no from-item, which
/// is the state the pin's temp wear leaves and the one `allow-detach-present`
/// records. The inventory door's 930-932 branch takes the group out of the scene
/// synchronously and writes nothing to the wearer's inventory, which is the leg
/// no driven section reaches: the recorded section is undriven for the
/// scripts'-fate divergence, and the grant this drive carries is the one that
/// section's rig set.
///
/// The run is not compared. The pin's script dies with the group and says only
/// `after 1`, where Ferroan's detach stops no script (`scene_detach.rs`'s own
/// note on the pin's 900 `ResumeScripts`), so this side reaches its last say.
#[test]
fn ossl_attach_force_detach_takes_a_wear_with_no_item_out_of_the_scene() {
    let (recording, _seen) = oa_recording();
    let mut local = oa_local_drive(
        &recording,
        "detach-present",
        OA_LOCAL_INDEX + 4,
        "osForceDetachFromAvatar",
        0,
        Uuid::nil(),
        &oa_local_script(
            "osForceDetachFromAvatar",
            "        osForceDetachFromAvatar();\n        llSay(0, \"done\");",
        ),
    );
    assert!(
        local.run.started,
        "the detach-present drive's run was refused and its grant did not hold"
    );
    assert_eq!(
        local.scene.attachments_count(recording.wearer),
        0,
        "the detach-present drive left the object worn and the pin's inventory door takes it out"
    );
    assert!(
        local.scene.objects.view(local.root).is_none(),
        "the detach-present drive left the group in the scene and allow-detach-present records `group gone`"
    );
    // 930-931's observable half: a wear with no inventory item writes no job to
    // the wearer's inventory, which is what separates this leg from the save
    // branch Q478's `attach_gates.rs` drives over a wear that has one. It does
    // not separate the door's two branches from each other and cannot: the
    // snapshot gate in `update_detached_object` takes nothing for a nil from-item,
    // so both branches lift the wearer, kill the group and remove it and post
    // nothing. A mutation that never takes the 930-932 branch is therefore an
    // equivalent and not an unwitnessed one, and measured green; the mutation
    // that reddens this test hands the wearer to the ground door instead, whose
    // 845 refusal leaves such a wear on.
    assert!(
        local.saves.try_recv().is_err(),
        "the detach-present drive posted an inventory save and the pin's 930-932 temp branch writes none"
    );
}

/// `osGetNumberOfAttachments` over an avatar whose text is not a UUID: the
/// handler's parse refusal, 14013's second test. No recorded section reaches it
/// — both count sections run one fixture whose three keys are all UUIDs — so
/// this is the only drive of that refusal, and the pin's body is the witness on
/// its own side: `!UUID.TryParse(avatar, out UUID id)` returns the empty list
/// (`LSLSystemAPI.cs` 14012-14013), which is the answer below.
///
/// The refusal is not the rig's: the same run asks the wearer's own count over
/// the chest wear this drive seats, and expects the pin's pair, so a handler
/// that answered the empty list for every avatar reddens here and one that
/// answered pairs for every avatar reddens on the first say. A malformed avatar
/// and one the region does not hold answer alike and cannot be told apart on
/// either side, which is why the recording carries neither as a separate fact.
#[test]
fn ossl_attach_count_refuses_an_avatar_that_is_not_a_uuid() {
    let (recording, _seen) = oa_recording();
    let chest = recording.chest;
    let body = format!(
        "        list bad = osGetNumberOfAttachments(\"nope\", [{chest}]);\n        \
         list worn = osGetNumberOfAttachments(\"{wearer}\", [{chest}]);\n        \
         llSay(0, \"bad n \" + (string)llGetListLength(bad));\n        \
         llSay(0, \"worn n \" + (string)llGetListLength(worn));\n        \
         llSay(0, \"worn p \" + (string)llList2Integer(worn, 0) + \" c \" \
               + (string)llList2Integer(worn, 1));\n        \
         llSay(0, \"done\");",
        wearer = recording.wearer,
    );
    let local = oa_local_drive(
        &recording,
        "count-bad-avatar",
        OA_LOCAL_INDEX + 5,
        "osGetNumberOfAttachments",
        0,
        Uuid::nil(),
        &oa_local_script("osGetNumberOfAttachments over a malformed avatar", &body),
    );
    assert!(
        local.run.started,
        "the count-bad-avatar drive's run was refused and its grant did not hold"
    );
    assert!(
        local.run.kill.is_none(),
        "the count-bad-avatar drive was killed and the pin's body answers the empty list: {:?}",
        local.run.kill
    );
    let said: Vec<String> = local
        .run
        .says
        .iter()
        .map(|(channel, text)| {
            assert_eq!(
                *channel, 0,
                "the count-bad-avatar drive said on channel {channel} and not on the public one"
            );
            String::from_utf8_lossy(text).into_owned()
        })
        .collect();
    assert_eq!(
        said,
        vec![
            "bad n 0".to_owned(),
            "worn n 2".to_owned(),
            format!("worn p {chest} c 1"),
            "done".to_owned(),
        ],
        "the count-bad-avatar drive said {said:?} and the pin answers the empty list for a \
         key it cannot parse and the pair for one it can"
    );
}

/// `osGetNumberOfAttachments` over a point above the byte the wearer's list
/// stores. The pin appends the point it was asked for and then
/// `target.GetAttachments((uint)point).Count` (14019-14020), and that comparison
/// is a `uint` against `SceneObjectGroup.AttachmentPoint`, whose setter stores a
/// byte (`SceneObjectGroup.cs` 445-458 over `ScenePresence.cs` 5893-5910): a
/// point above 255 can never equal one, so it answers 0 however much is worn,
/// and the handler's bound is that fact and not a narrowing cast. 257 is the
/// number below because 256 + Chest is the first point whose narrow form lands
/// on a worn point: a handler that wrote `point as u8` would wrap 257 onto Chest
/// and answer this drive's own wear, where the pin answers 0.
///
/// No recorded section asks one. The two count sections run a single fixture,
/// whose largest point is the text `"42"` and whose `BAD` is declared at its
/// head and never asked, so this is the only drive of the bound.
///
/// No point in `LastValid + 1..=255` is asked beside it, and not for want of
/// one. Such a point with nothing worn at it answers 0 under the byte bound and
/// under any tighter bound alike, so the say could not redden a mutation; a
/// point above `LastValid` can be worn, 12962 casting a script's point with no
/// bound of its own, but seating one is the attach path's question and not this
/// handler's, and the Chest say below already witnesses that the lookup runs for
/// a point the handler did not bound away.
#[test]
fn ossl_attach_count_answers_zero_above_the_byte_the_list_stores() {
    let (recording, _seen) = oa_recording();
    let chest = recording.chest;
    let body = format!(
        "        list asked = osGetNumberOfAttachments(\"{wearer}\", [{chest}, 257]);\n        \
         llSay(0, \"n \" + (string)llGetListLength(asked));\n        \
         llSay(0, \"chest \" + (string)llList2Integer(asked, 0) + \" \" \
               + (string)llList2Integer(asked, 1));\n        \
         llSay(0, \"above \" + (string)llList2Integer(asked, 2) + \" \" \
               + (string)llList2Integer(asked, 3));\n        \
         llSay(0, \"done\");",
        wearer = recording.wearer,
        chest = chest,
    );
    let local = oa_local_drive(
        &recording,
        "count-above-the-byte",
        OA_LOCAL_INDEX + 6,
        "osGetNumberOfAttachments",
        0,
        Uuid::nil(),
        &oa_local_script(
            "osGetNumberOfAttachments over a point above the byte",
            &body,
        ),
    );
    assert!(
        local.run.started,
        "the count-above-the-byte drive's run was refused and its grant did not hold"
    );
    assert!(
        local.run.kill.is_none(),
        "the count-above-the-byte drive was killed and the pin's body answers a pair: {:?}",
        local.run.kill
    );
    let said: Vec<String> = local
        .run
        .says
        .iter()
        .map(|(channel, text)| {
            assert_eq!(
                *channel, 0,
                "the count-above-the-byte drive said on channel {channel} and not on the public one"
            );
            String::from_utf8_lossy(text).into_owned()
        })
        .collect();
    assert_eq!(
        said,
        vec![
            "n 4".to_owned(),
            format!("chest {chest} 1"),
            "above 257 0".to_owned(),
            "done".to_owned(),
        ],
        "the count-above-the-byte drive said {said:?} and the pin answers the wearer's own count \
         for Chest, which this drive seats, and 0 for 257, a point above the byte the presence \
         list stores; 257 narrowing onto Chest and answering 1 is the truncation the bound \
         refuses"
    );
}
