// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `sit-ranges` (Q542, P4.G21.3) read back from the pin.
//!
//! The recording is `fixtures/script-oracle/sit-ranges.txt`, written by
//! `tools/script-oracle/Sets/SitRanges.cs` at Pin10 over six sections and two
//! `.lsl` inputs. The tool's README asks of every set's replay that it read the
//! fixture and check it against the digest, and this is that replay, plus the
//! figures the two sides can each state independently.
//!
//! # What this replay is not
//!
//! It does not run the LSL. [`super::camera_getters_replay`] and
//! [`super::ossl_health_replay`] carry a script thread and a scene bridge and
//! compare every `llSay` line byte for byte. This row's fifty-four cases are one
//! generated script over the pin's exact-text prelude, and driving it through
//! Ferroan's engine would witness the engine's float rendering as much as the ten
//! handlers, so the handlers are witnessed case by case in [`super::sit_ranges`]
//! and what the recording adds is the pin's side of the same figures. This file
//! compares them where both sides state a value: the part's six facts against
//! [`crate::blank_part`]'s defaults, the seat's range, the two distances against
//! the range they straddle, the seated asymmetry, the say counts, the one line the
//! seat script says and the gate line. The fifty-four `said` lines of the four
//! main sections are bound by their count and by the hash of the source that
//! produced them, and not re-derived; [the found doc](../../../../../docs/found/Q542.md)
//! records the gap.
//!
//! # The three defaults the two sides must agree on
//!
//! Every prim section reads its part before the script touches it, so the pin's
//! figure for a part no sit-target writer reached is the field's own default, and
//! the pin's store carries the same default as a column: `sitactrange` is added by
//! the migration as `float DEFAULT '0.0'`. [`crate::blank_part`] carries it on this
//! side and [`super::sit_ranges`]'s first test asserts it through the four host
//! reads, so all three must say a nil stand offset, a nil sit-target position, the
//! identity orientation, `0f`, `clear` and the nil key.

use sha2::{Digest, Sha256};

/// The pin the recording must have been made at, `REFERENCES.md`'s Pin10.
const SR_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

const SR_FIXTURE: &[u8] = include_bytes!("../../../../../fixtures/script-oracle/sit-ranges.txt");
const SR_DIGEST: &str = include_str!("../../../../../fixtures/script-oracle/sit-ranges.sha256");

/// The two scripts the recording ran, as the set's `Inputs` name them. The
/// recording carries each one's SHA-256 and nothing else, so the hash is the only
/// binding between the fixture and the source, and a source that moved under the
/// recording fails here and not only at the next re-record.
const SR_MAIN_SOURCE: &str = include_str!("../../../../../fixtures/script-oracle/sit-ranges.lsl");
const SR_SEAT_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/sit-ranges-seat.lsl");

/// The six sections in the order the set's [`RunSitRanges`] writes them, and the
/// script each ran.
const SR_SECTIONS: [(&str, &str); 6] = [
    ("lone", "sit-ranges.lsl"),
    ("linkset-root", "sit-ranges.lsl"),
    ("linkset-child", "sit-ranges.lsl"),
    ("sit-inside", "sit-ranges-seat.lsl"),
    ("sit-outside", "sit-ranges-seat.lsl"),
    ("switch-off", "sit-ranges.lsl"),
];

/// The four sections that run the main script, which is the one the set generates
/// from its case table.
const SR_MAIN_SECTIONS: [&str; 4] = ["lone", "linkset-root", "linkset-child", "switch-off"];

/// The two sections that run the seat script.
const SR_SEAT_SECTIONS: [&str; 2] = ["sit-inside", "sit-outside"];

/// The tags [`SitRangesWriteFacts`] writes a part's facts under: `lone` for the
/// single-prim sections, `host` and `other` for the two linkset sections.
const SR_TAGS: [&str; 3] = ["lone", "host", "other"];

/// The six facts a tag carries, in the order the set writes them.
const SR_FACTS: [&str; 6] = [
    "range",
    "stand",
    "sit-pos",
    "sit-rot",
    "sit-set",
    "sit-target-avatar",
];

/// The nil key, as .NET's `UUID.Zero` prints.
const SR_NIL: &str = "00000000-0000-0000-0000-000000000000";

/// The range the seat script writes and the seat sections measure against.
const SR_RANGE: f32 = 4.0;

/// The labels the set writes and this file reads, as first words. A line whose
/// first word is not one of these fails the parse, so a fixture that grew a line
/// nobody reads fails here rather than being quietly skipped.
///
/// `range` is the seat sections' own `range after` and is beside `queue` and
/// `seated` rather than under a tag, because it is the part's field named on its
/// own and not a `<tag>-<fact>` line: the four main sections carry no such line,
/// and a tag-prefixed `range` is `lone-range` and its five mates, which the
/// `SR_TAGS` times `SR_FACTS` half below matches. The first run of this file failed
/// on exactly that omission -- eight of its nine tests panicked here on the line
/// `"range after 4"` -- which is the parse doing its job on a list that was short.
fn sr_known_first(label: &str) -> bool {
    matches!(
        label,
        "section"
            | "engine"
            | "script"
            | "prim"
            | "gate"
            | "seat"
            | "seat-part"
            | "seat-avatar"
            | "seated"
            | "stander"
            | "said"
            | "range"
            | "queue"
    ) || SR_TAGS
        .iter()
        .any(|tag| SR_FACTS.iter().any(|fact| label == format!("{tag}-{fact}")))
}

/// One recorded section: the three header lines and every line after them, in the
/// order the set wrote them.
struct SrSection {
    name: String,
    engine: String,
    script: String,
    raw: Vec<String>,
    lines: Vec<Vec<String>>,
}

impl SrSection {
    /// The lines whose first `label.split(' ').count()` words are `label`, in the
    /// order the set wrote them. A multi-word label is how this file tells
    /// `prim root` from `prim count` and `seated before` from `seated after`.
    fn all(&self, label: &str) -> Vec<&Vec<String>> {
        let want: Vec<&str> = label.split(' ').collect();
        self.lines
            .iter()
            .filter(|words| {
                words.len() >= want.len()
                    && words
                        .iter()
                        .take(want.len())
                        .map(String::as_str)
                        .eq(want.iter().copied())
            })
            .collect()
    }

    /// The one line labelled `label`.
    fn one(&self, label: &str) -> Vec<String> {
        let found = self.all(label);
        assert_eq!(
            found.len(),
            1,
            "the {} section has {} lines labelled {label:?}, not one",
            self.name,
            found.len()
        );
        found[0].clone()
    }

    /// `count` words at `from` on the one line labelled `label`, with the line's
    /// own length asserted so a truncated line fails here and not as a missing
    /// figure.
    fn at(&self, label: &str, from: usize, count: usize) -> Vec<String> {
        let words = self.one(label);
        assert!(
            words.len() >= from + count,
            "the {} section's {label:?} line is {words:?}, which has no room for {count} words at {from}",
            self.name
        );
        words[from..from + count].to_vec()
    }

    /// One word at `index` on the one line labelled `label`.
    fn word(&self, label: &str, index: usize) -> String {
        self.at(label, index, 1)
            .into_iter()
            .next()
            .expect("at() returned one word")
    }

    /// The index of a `<tag>-<fact> before … after …` line's own `after` word, so a
    /// caller reads the after half at `after_index(…) + 1` and not at an index
    /// borrowed from a neighbouring fact. The two halves' positions differ between
    /// facts because the component counts differ: `stand` and `sit-pos` carry three
    /// components and so put `after` at 5, while the orientation carries four and
    /// puts it at 6. The first run of this file took the orientation's after half
    /// from the position's index and tried to parse `after` as a component, which
    /// is the whole of what this helper exists to prevent.
    fn after_index(&self, label: &str) -> usize {
        let words = self.one(label);
        words
            .iter()
            .position(|word| word == "after")
            .unwrap_or_else(|| {
                panic!(
                    "the {} section's {label:?} line carries no after half: {words:?}",
                    self.name
                )
            })
    }

    /// A float a line spells. .NET's `"R"` writes `4`, `12.5`, `-0`, `NaN`,
    /// `Infinity` and `-Infinity`, and Rust's parser reads all six, so the
    /// comparison is of bits and not of text.
    fn number(&self, label: &str, index: usize) -> f32 {
        let text = self.word(label, index);
        text.parse().unwrap_or_else(|error| {
            panic!(
                "the {} section's {label:?} word {index} {text:?} is not a number: {error}",
                self.name
            )
        })
    }

    /// An integer a line spells.
    fn integer(&self, label: &str, index: usize) -> i64 {
        let text = self.word(label, index);
        text.parse().unwrap_or_else(|error| {
            panic!(
                "the {} section's {label:?} word {index} {text:?} is not an integer: {error}",
                self.name
            )
        })
    }

    /// A three-component vector a line spells.
    fn triple(&self, label: &str, from: usize) -> [f32; 3] {
        let words = self.at(label, from, 3);
        let mut out = [0.0_f32; 3];
        for (slot, word) in out.iter_mut().zip(&words) {
            *slot = word.parse().unwrap_or_else(|error| {
                panic!(
                    "the {} section's {label:?} component {word:?} is not a number: {error}",
                    self.name
                )
            });
        }
        out
    }

    /// A four-component rotation a line spells, in the (x, y, z, w) order both
    /// sides use.
    fn quad(&self, label: &str, from: usize) -> [f32; 4] {
        let words = self.at(label, from, 4);
        let mut out = [0.0_f32; 4];
        for (slot, word) in out.iter_mut().zip(&words) {
            *slot = word.parse().unwrap_or_else(|error| {
                panic!(
                    "the {} section's {label:?} component {word:?} is not a number: {error}",
                    self.name
                )
            });
        }
        out
    }

    /// The `before` and `after` halves of a `<tag>-range` line, by bits: the two
    /// figures the row's first writer moves and nothing else on this side reads.
    fn range_pair(&self, tag: &str) -> (f32, f32) {
        let label = format!("{tag}-range");
        let words = self.one(&label);
        assert_eq!(
            words.len(),
            5,
            "the {} section's {label:?} line is not five words: {words:?}",
            self.name
        );
        assert_eq!(
            words[1], "before",
            "the {} section's {label:?} line has no before",
            self.name
        );
        assert_eq!(
            words[3], "after",
            "the {} section's {label:?} line has no after",
            self.name
        );
        (
            words[2].parse().expect("the before range is a number"),
            words[4].parse().expect("the after range is a number"),
        )
    }
}

/// The whole recording: the pin line and the six sections.
struct SrRecording {
    pin: String,
    sections: Vec<SrSection>,
}

impl SrRecording {
    fn section(&self, name: &str) -> &SrSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording has no {name} section"))
    }

    fn all(&self) -> &[SrSection] {
        &self.sections
    }
}

fn sr_hex_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    bytes
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)
                .unwrap_or_else(|error| panic!("the recording's hex is not ASCII: {error}"));
            u8::from_str_radix(pair, 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not a byte: {error}"))
        })
        .collect()
}

fn sr_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The recording, parsed strictly: the pin on the first line, then six sections,
/// each opening with a `section` line and carrying `engine`, `script` and the
/// section's own facts. A line whose first word is none of the set's labels fails
/// here.
fn sr_recording() -> SrRecording {
    let text = std::str::from_utf8(SR_FIXTURE).expect("the recording is UTF-8");
    let mut lines = text.lines();
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("the recording is empty"));
    let pin = first
        .strip_prefix("pin ")
        .unwrap_or_else(|| panic!("the recording's first line is not the pin: {first:?}"));
    assert!(
        pin.len() == 40 && pin.chars().all(|c| c.is_ascii_hexdigit()),
        "the recording's pin is not a revision: {pin:?}"
    );
    let mut sections: Vec<SrSection> = Vec::new();
    let mut current: Option<SrSection> = None;
    for line in lines {
        let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
        let label = words.first().map(String::as_str).unwrap_or("");
        assert!(
            sr_known_first(label),
            "the recording carries a line this file does not read: {line:?}"
        );
        if label == "section" {
            if let Some(open) = current.take() {
                sections.push(open);
            }
            current = Some(SrSection {
                name: words
                    .get(1)
                    .cloned()
                    .unwrap_or_else(|| panic!("a section line with no name: {line:?}")),
                engine: String::new(),
                script: String::new(),
                raw: Vec::new(),
                lines: Vec::new(),
            });
            continue;
        }
        let section = current.as_mut().expect("a line before the first section");
        match label {
            "engine" => section.engine = words.get(1).cloned().unwrap_or_default(),
            "script" => section.script = words.get(1).cloned().unwrap_or_default(),
            _ => {}
        }
        section.raw.push(line.to_owned());
        section.lines.push(words);
    }
    if let Some(open) = current {
        sections.push(open);
    }
    assert!(
        !sections.is_empty(),
        "the recording holds no section at all"
    );
    SrRecording {
        pin: pin.to_owned(),
        sections,
    }
}

#[test]
fn the_recording_matches_its_digest() {
    assert_eq!(
        SR_DIGEST.trim(),
        sr_sha256(SR_FIXTURE),
        "sit-ranges.txt does not match sit-ranges.sha256"
    );
}

#[test]
fn the_recording_is_at_the_pin_and_holds_the_six_sections_in_order() {
    let recording = sr_recording();
    assert_eq!(recording.pin, SR_PIN, "the recording was not made at Pin10");
    let names: Vec<&str> = recording
        .all()
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    let want: Vec<&str> = SR_SECTIONS.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names, want,
        "the sections are not the set's six in its own order"
    );
    for section in recording.all() {
        assert!(
            !section.engine.is_empty(),
            "the {} section names no engine",
            section.name
        );
        assert_eq!(
            section.script.len(),
            64,
            "the {} section's script hash is not 64 hex digits: {:?}",
            section.name,
            section.script
        );
        assert!(
            section.script.chars().all(|c| c.is_ascii_hexdigit()),
            "the {} section's script hash is not hex: {:?}",
            section.name,
            section.script
        );
    }
}

#[test]
fn every_section_ran_the_source_the_repository_carries() {
    let recording = sr_recording();
    let main_hash = sr_sha256(SR_MAIN_SOURCE.as_bytes());
    let seat_hash = sr_sha256(SR_SEAT_SOURCE.as_bytes());
    assert_ne!(main_hash, seat_hash, "the set's two inputs are one script");
    for section in recording.all() {
        let file = SR_SECTIONS
            .iter()
            .find(|(name, _)| *name == section.name)
            .map(|(_, file)| *file)
            .unwrap_or_else(|| {
                panic!(
                    "{} ran an input the section table does not name",
                    section.name
                )
            });
        let want = match file {
            "sit-ranges.lsl" => &main_hash,
            "sit-ranges-seat.lsl" => &seat_hash,
            other => panic!("the section table names {other}, which is not one of the two inputs"),
        };
        assert_eq!(
            &section.script, want,
            "the {} section ran a script this repository does not carry",
            section.name
        );
    }
}

#[test]
fn the_part_before_the_run_is_the_default_on_both_sides() {
    let recording = sr_recording();
    // Every prim section reads its part before the script touches it, so the pin's
    // figure is the field's own default, which is the figure [`crate::blank_part`]
    // carries and the figure [`super::sit_ranges`]'s first test asserts through the
    // four host reads.
    let bare = crate::blank_part();
    assert!(
        !bare.sit_target_active,
        "this side's blank part already carries a sit target"
    );
    let bare_range = bare.sit_active_range.to_bits();
    for name in SR_MAIN_SECTIONS {
        let section = recording.section(name);
        let tags: &[&str] = if name == "linkset-root" || name == "linkset-child" {
            &["host", "other"]
        } else {
            &["lone"]
        };
        for tag in tags {
            let (before, _) = section.range_pair(tag);
            assert_eq!(
                before.to_bits(),
                bare_range,
                "the {name} section's {tag} range before the run is not the part's default"
            );
            assert_eq!(
                section.triple(&format!("{tag}-stand"), 2),
                bare.stand_offset,
                "the {name} section's {tag} stand offset before the run is not the part's default"
            );
            assert_eq!(
                section.triple(&format!("{tag}-sit-pos"), 2),
                bare.sit_target_position,
                "the {name} section's {tag} sit-target position before the run is not the part's default"
            );
            assert_eq!(
                section.quad(&format!("{tag}-sit-rot"), 2),
                bare.sit_target_rotation,
                "the {name} section's {tag} sit-target rotation before the run is not the part's default"
            );
            assert_eq!(
                section.word(&format!("{tag}-sit-set"), 1),
                "clear",
                "the {name} section's {tag} part carried a sit target before the run"
            );
            assert_eq!(
                section.word(&format!("{tag}-sit-target-avatar"), 2),
                SR_NIL,
                "the {name} section's {tag} part carried a sit-target avatar the ten never set"
            );
        }
    }
    // The two sit sections run the seat script, which writes one range and says it,
    // so they carry no before-run fact at all: the recording says so by having
    // none, and a section that grew one would fail the label parse above.
    for name in SR_SEAT_SECTIONS {
        let section = recording.section(name);
        for tag in SR_TAGS {
            for fact in SR_FACTS {
                assert!(
                    section.all(&format!("{tag}-{fact}")).is_empty(),
                    "the {name} section carries a {tag}-{fact} line the seat script does not write"
                );
            }
        }
    }
}

#[test]
fn the_run_left_the_three_sit_target_fields_alone() {
    let recording = sr_recording();
    // The fifty-four cases write both of this row's fields and neither of Q479's
    // three, so every prim section records the sit-target position, the
    // sit-target orientation and the sit-target bit as it found them: `clear` and
    // the nil key before, and the same three figures after. That is the recording's
    // own witness that the ten wrote what the row says they write and nothing the
    // next row owns, and it is the seam [the found doc](../../../../../docs/found/Q542.md)
    // records between this row's two reads and Q479's six writes.
    for name in SR_MAIN_SECTIONS {
        let section = recording.section(name);
        let tags: &[&str] = if name == "linkset-root" || name == "linkset-child" {
            &["host", "other"]
        } else {
            &["lone"]
        };
        for tag in tags {
            let pos_after = section.after_index(&format!("{tag}-sit-pos")) + 1;
            let rot_after = section.after_index(&format!("{tag}-sit-rot")) + 1;
            assert_eq!(
                section.triple(&format!("{tag}-sit-pos"), pos_after),
                section.triple(&format!("{tag}-sit-pos"), 2),
                "the {name} section's {tag} sit-target position moved across the run"
            );
            assert_eq!(
                section.quad(&format!("{tag}-sit-rot"), rot_after),
                section.quad(&format!("{tag}-sit-rot"), 2),
                "the {name} section's {tag} sit-target rotation moved across the run"
            );
            assert_eq!(
                section.word(&format!("{tag}-sit-set"), 1),
                "clear",
                "the {name} section's {tag} sit-target bit moved across the run"
            );
            assert_eq!(
                section.word(&format!("{tag}-sit-target-avatar"), 2),
                SR_NIL,
                "the {name} section's {tag} part carries a sit-target avatar the ten never set"
            );
        }
    }
}

#[test]
fn the_two_linkset_sections_rez_the_two_prims_the_rig_builds() {
    let recording = sr_recording();
    // The lone and switch-off sections rez one prim and the two linkset sections
    // rez two, at links 1 and 2 with the child two metres along +X from the root —
    // the geometry [`super::sit_ranges`]'s rig builds, so a read that took one part
    // for the other says a different line on both sides.
    for name in ["lone", "switch-off"] {
        let section = recording.section(name);
        assert_eq!(
            section.integer("prim count", 2),
            1,
            "the {name} section rezzed more than one prim"
        );
        assert!(
            section.all("prim root").is_empty() && section.all("prim child").is_empty(),
            "the {name} section carries a linkset line a single prim does not have"
        );
    }
    let mut roots: Vec<[f32; 3]> = Vec::new();
    let mut children: Vec<[f32; 3]> = Vec::new();
    for name in ["linkset-root", "linkset-child"] {
        let section = recording.section(name);
        assert_eq!(
            section.integer("prim count", 2),
            2,
            "the {name} section is not two prims"
        );
        for (label, want, slot) in [
            ("prim root", 1_i32, &mut roots),
            ("prim child", 2, &mut children),
        ] {
            let words = section.one(label);
            assert_eq!(
                words.len(),
                9,
                "the {} section's {label:?} line is not nine words: {words:?}",
                section.name
            );
            assert_ne!(
                words[2], SR_NIL,
                "the {} section's {label:?} is the nil key",
                section.name
            );
            assert_eq!(
                words[7], "link",
                "the {} section's {label:?} line has no link field: {words:?}",
                section.name
            );
            let link: i32 = words[8].parse().unwrap_or_else(|error| {
                panic!(
                    "the {} section's {label:?} link is not a number: {error}",
                    section.name
                )
            });
            assert_eq!(
                link, want,
                "the {} section's {label:?} is not at link {want}",
                section.name
            );
            slot.push(section.triple(label, 4));
        }
    }
    assert_eq!(
        roots.len(),
        2,
        "the two linkset sections did not each record a root"
    );
    assert_eq!(
        children.len(),
        2,
        "the two linkset sections did not each record a child"
    );
    assert_eq!(
        roots[0], roots[1],
        "the two linkset sections rezzed different roots"
    );
    assert_eq!(
        children[0], children[1],
        "the two linkset sections rezzed different children"
    );
    let root = roots[0];
    let child = children[0];
    assert_eq!(
        root,
        [12.5_f32, 40.0, 23.0],
        "the root does not stand where the set puts it"
    );
    assert_eq!(
        [child[0] - root[0], child[1] - root[1], child[2] - root[2]],
        [2.0_f32, 0.0, 0.0],
        "the child is not two metres along +X from the root"
    );
    assert_ne!(root, child, "the two prims are one part");
}

#[test]
fn the_seat_sections_record_the_attempt_the_row_names() {
    let recording = sr_recording();
    // The row's contract asks for "a sit attempt outside the range", and the two
    // sections are it: one seat, one range the seat script wrote, and a presence at
    // two distances that straddle it. The inside one seats and the outside one does
    // not, and that asymmetry is the whole of the two sections' difference.
    let mut seen: Option<(f32, f32, bool)> = None;
    for name in SR_SEAT_SECTIONS {
        let section = recording.section(name);
        let seat = section.word("seat", 1);
        assert_ne!(
            seat, SR_NIL,
            "the {} section's seat is the nil key",
            section.name
        );
        assert_eq!(
            section.number("seat", 15),
            SR_RANGE,
            "the {} section's seat does not carry the range the seat script wrote",
            section.name
        );
        assert_eq!(
            section.number("range after", 2),
            SR_RANGE,
            "the {} section's part range after the run is not the range the attempt was measured against",
            section.name
        );
        let stander = section.word("stander", 1);
        assert_ne!(
            stander, SR_NIL,
            "the {} section's stander is the nil key",
            section.name
        );
        assert_ne!(
            stander, seat,
            "the {} section aimed at its own seat",
            section.name
        );
        let squared = section.number("stander", 7);
        let inside = squared < SR_RANGE * SR_RANGE;
        match seen {
            None => {
                assert!(
                    inside,
                    "the recording's first seat section is the outside one"
                );
                seen = Some((squared, SR_RANGE, inside));
            }
            Some((first_squared, first_range, first_inside)) => {
                assert_eq!(
                    first_range, SR_RANGE,
                    "the two seat sections carry different ranges"
                );
                assert_ne!(
                    inside, first_inside,
                    "the two distances gave one answer against one range"
                );
                let _ = first_squared;
            }
        }
        assert_eq!(
            section.word("seated before", 2),
            "False",
            "the {} section's presence was seated before the attempt",
            section.name
        );
        assert_eq!(
            section.word("seated after", 2),
            if inside { "True" } else { "False" },
            "the {} section's attempt at {} metres squared against a range of {} gave the wrong answer",
            section.name,
            squared,
            SR_RANGE
        );
        assert_eq!(
            section.word("seat-part after", 2),
            if inside {
                seat.clone()
            } else {
                SR_NIL.to_owned()
            },
            "the {} section's seat part after the attempt is not the seat it aimed at",
            section.name
        );
        assert_eq!(
            section.word("seat-avatar after", 2),
            if inside {
                stander.clone()
            } else {
                SR_NIL.to_owned()
            },
            "the {} section's sit-target avatar after the attempt is not the stander",
            section.name
        );
        assert_eq!(
            section.integer("queue", 1),
            0,
            "the {} section left a packet in the script's queue",
            section.name
        );
        // One line said, on channel 0, and it is the range the seat script wrote:
        // the seat script's only `llSay` is `range ` followed by what
        // `osGetSitActiveRange` answered through the shared `F` of `ExactText`, so
        // this one figure is the pin's own answer to the read this row's seventh
        // getter is. `F` writes a float as its sign, its 24-bit significand and its
        // power of two and never as a decimal that could round, so the range of 4
        // is `+8388608p-21`: 4 = 8388608 x 2^-21, the significand 4 x 2^21 and the
        // exponent 2 - 23. A literal and not a re-derivation, which is the depth
        // this file claims and the one the fixture's own text witnesses.
        let said = section.all("said");
        assert_eq!(
            said.len(),
            1,
            "the {} section did not say its one line",
            section.name
        );
        let words = said[0];
        assert_eq!(
            words.len(),
            3,
            "a said line is not channel and hex: {words:?}"
        );
        assert_eq!(
            words[1], "0",
            "the {} section spoke on another channel",
            section.name
        );
        let message = String::from_utf8(sr_hex_decode(&words[2])).unwrap_or_else(|error| {
            panic!("the {} section said non-UTF-8 text: {error}", section.name)
        });
        assert_eq!(
            message, "range +8388608p-21",
            "the {} section's one line is not the range it wrote",
            section.name
        );
    }
}

#[test]
fn the_four_main_sections_say_every_case_their_script_carries() {
    let recording = sr_recording();
    // The four main sections run one source and so must say one number of lines, on
    // channel 0 and nowhere else: the set's own run requires the exact count and
    // refuses another channel, and the recording carries the result. A section that
    // said fewer lines is a script that stopped and one that said more ran twice.
    let mut count: Option<usize> = None;
    for name in SR_MAIN_SECTIONS {
        let section = recording.section(name);
        let said = section.all("said");
        assert!(!said.is_empty(), "the {name} section said nothing");
        match count {
            None => count = Some(said.len()),
            Some(want) => assert_eq!(
                said.len(),
                want,
                "the {name} section said {} lines and not the {want} the others said",
                said.len()
            ),
        }
        for line in &said {
            let words = *line;
            assert_eq!(
                words.len(),
                3,
                "a said line is not channel and hex: {words:?}"
            );
            assert_eq!(words[1], "0", "the {name} section spoke on another channel");
            let bytes = sr_hex_decode(&words[2]);
            assert!(
                !bytes.is_empty(),
                "the {name} section said an empty line, which the case table does not"
            );
            let message = String::from_utf8(bytes)
                .unwrap_or_else(|error| panic!("the {name} section said non-UTF-8 text: {error}"));
            assert!(
                message.chars().all(|c| c.is_ascii_graphic() || c == ' '),
                "the {name} section said text this recording cannot carry: {message:?}"
            );
            // Every case is `<name> <value>`, and the name is the case's own. The
            // names are not unique -- `link-range-0` is both a read before any
            // write and a write of 16.5 -- so a head is checked for being there and
            // not for being distinct, and the last line is the table's closing
            // `done` case, which is what tells a reader the run reached its end
            // rather than stopping mid-table.
            assert!(
                message
                    .split(' ')
                    .next()
                    .is_some_and(|head| !head.is_empty()),
                "the {name} section said a line with no case name: {message:?}"
            );
        }
        let last = *section
            .all("said")
            .last()
            .expect("the section said at least one line");
        let message = String::from_utf8(sr_hex_decode(&last[2])).expect("the last line is UTF-8");
        // The table's closing case is `("done", "\"said-everything\"")`, and the
        // script writes `llSay(0, "done " + "said-everything")`, so the line carries
        // the case name and the closing word in that order and not the word alone.
        assert_eq!(
            message, "done said-everything",
            "the {name} section's last line is not the table's closing case"
        );
    }
    // The case table carries fifty-four entries and the set's run requires all of
    // them, so a section that said fifty-three stopped one case short.
    assert_eq!(count, Some(54), "the main script did not say every case");
}

#[test]
fn the_switch_off_section_witnesses_the_gate_it_turns() {
    let recording = sr_recording();
    // The master switch off and the ten still running: the script is `Waiting` and
    // not killed, which is the measurement behind every one of the ten markers'
    // `gate=none`. None of the bodies reaches `OsslCheck()`, and this line says so
    // at the pin.
    let off = recording.section("switch-off");
    let gate = off
        .raw
        .iter()
        .find(|line| line.starts_with("gate "))
        .unwrap_or_else(|| panic!("the switch-off section carries no gate line"));
    assert!(
        gate.contains("AllowOSFunctions false"),
        "the gate line does not name the switch it turns: {gate:?}"
    );
    assert!(
        gate.ends_with(", state Waiting"),
        "the master switch off stopped a script the ten bodies do not gate: {gate:?}"
    );
    // The other five sections run with the switch on, and none of them carries a
    // gate line: a gate line outside the section that turns the switch would be a
    // claim about a switch that section did not set.
    for (name, _) in SR_SECTIONS {
        if name == "switch-off" {
            continue;
        }
        assert!(
            recording.section(name).all("gate").is_empty(),
            "the {name} section carries a gate line and did not turn the switch"
        );
    }
}
