// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q521's parcel media, music and SIP recording against the pin:
//! `fixtures/script-oracle/parcel-media-sip.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame.
//!
//! The three bindings are `osSetParcelMusicURL`, `osSetParcelMediaURL` and
//! `osSetParcelSIPAddress` (ids 52100 to 52102), and the reference is
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13727-13754 at Pin10, with
//! `LandObject.SetMediaUrl`/`SetMusicUrl` and
//! `LandObject.SendLandUpdateToAvatarsOverMe` beside them, and `OsslGate.cs` for
//! the two gate sections. Phlox, not YEngine (D124): the recording's own `engine`
//! line says so and the set refuses YEngine on its head.
//!
//! ## The four sections
//!
//! - `owner`: nine cases on a part the land's own owner rezzed, standing in the
//!   band it owns. It carries both setters' three arms — accepted, refused by the
//!   absolute-`Uri` constructor, blank — over both fields, the upper-case text the
//!   pin stores verbatim, the 262-byte url the pin stores and sends whole, and the
//!   SIP case's `No voice module` shout.
//! - `other-owner`: the same three cases with the part rezzed on **another
//!   owner's** band. Both setters write that band anyway, which is the recording's
//!   witness that neither carries an owner test, and the SIP case refuses with the
//!   pin's own `Sorry, you need to own the land` text.
//! - `gate-master-off` and `gate-function-off`: one `[OSSL]` key each and the kill
//!   the pin's gate throws. A kill shout names the rezzed asset, so both sections
//!   pin the asset and the item under it and record both, which is what makes the
//!   shout reproducible at all.
//!
//! ## Two drives, and why
//!
//! All four sections replay on the frame's own request channel and three of them —
//! `owner` and both gate sections — replay again through the production door, because
//! either drive alone leaves a gap.
//! The first drive posts each case's calls on that request channel —
//! `Request::ScriptScene`, the request the bridge's shim posts and the frame
//! answers (D39) — one case at a time, and compares both bands after every case
//! against the recording's `after` lines, the sends the walk made, the answers' own
//! shouts and the nine stored fields of both bands at the end. That reaches the
//! per-case state and nothing else: it bypasses the generated binding arm, the shim
//! and the engine. The second drive rezzes the section's whole script through
//! [`TerrainFrame::start_rez_script`], the door the agent-inventory rez runs
//! (`InventoryAccessModule.cs` 1114), and compares every say the engine handed over
//! in order — which is how the shout's place between two labels is witnessed, and a
//! frame answer cannot show it — together with the kill, the run state, the stored
//! fields and the sends. Between them the two reach the whole path.
//!
//! `other-owner` is the one section the second drive does not run. What it witnesses
//! is the owner refusal and the band the part does not stand in staying where that
//! band's own `parcel` line put it, and both are frame answers; the says it would add
//! are three `llSay` labels of the shape `owner` already witnesses through the door.
//! Its kill-side twin, by contrast, is why the second drive runs both gate sections
//! and not one: the two stop texts differ, and a port that wrapped either in the
//! other's words would pass a single section.
//!
//! ## What the recording carries that Ferroan has no door for
//!
//! The `update <localID>` lines are the pin's `UpdateLandObject` event
//! (`LandObject.cs`), and Ferroan has no land channel to raise it on: the stored
//! map *is* that state and the setter has already replaced it. The replay therefore
//! compares their **count** against the sends Ferroan made and not their ids,
//! because the pin's local ids run from zero and `test_parcel_media_bands`
//! assigns Ferroan's from one. The `said 0 <name>` lines are the script's own
//! `llSay` labels: the frame-channel drive produces no say of its own, because all
//! three bodies are `void` and the label is the statement after the call, and the
//! rez-door drive compares every one.
//!
//! ## The one divergence
//!
//! `owner-media-long` is the case the pin and Ferroan disagree on, and the
//! disagreement is the bound. The pin bounds no length on this path — its
//! absolute-`Uri` check bounds the form of the text alone — so it stores and sends
//! all 262 bytes; Ferroan refuses past the `parcel.script-url-bytes` bound of 255
//! (docs/limits/parcel.script-url-bytes.md, docs/found/Q521.md). The replay asserts
//! both halves: the recording's own `after`, `sent` and `stored` lines carry the
//! whole url, and Ferroan's band holds what the case before it left while its walk
//! sends nothing.
//!
//! `parcel-media-sip-owner.lsl`, `parcel-media-sip-other.lsl`,
//! `parcel-media-sip-gate-master.lsl` and `parcel-media-sip-gate-function.lsl`,
//! each with its `-cases.txt`, are the four scripts the recording is of. The
//! recording's `script` and `case` lines tie every section to one of them by hash,
//! and `parcel-media-sip.sha256` covers the recording.

use super::*;
use ferroan_scripting::{HostSay, RegionNote, SceneArgs, SessionId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const SIP_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for one frame answer or for one rez door's notes
/// to stop arriving.
const SIP_WAIT: Duration = Duration::from_secs(60);

/// The replay's part, and the item and asset a section that records none rezzes
/// under. A gate section carries the recording's own three instead, because its
/// kill shout names them.
const SIP_PART: u128 = 0x5210_0001;
const SIP_ITEM: u128 = 0x5210_0011;
const SIP_ASSET: u128 = 0x5210_0021;

/// The DEBUG_CHANNEL the pin's `ShoutError` speaks on (`0x7FFFFFFF`), the channel
/// the recording's shout lines carry and [`ferroan_scripting`]'s `kill_shout`
/// raises.
const SIP_DEBUG_CHANNEL: i32 = 0x7FFFFFFF;

/// The nine stored fields, in the order the recording writes them.
const SIP_STORED_FIELDS: [&str; 9] = [
    "music-url",
    "media-url",
    "media-id",
    "media-auto-scale",
    "media-type",
    "media-desc",
    "media-width",
    "media-height",
    "media-loop",
];

/// The seven stored fields the two setters never write, and so the ones a band
/// holds the same across every group of a section. The recording's `parcel` line
/// carries only the two urls beside the land's own fields, so these come from the
/// section's `stored` groups — which for a section that wrote none of them is their
/// start value as well as its end value.
const SIP_STORED_REST: [&str; 7] = [
    "media-id",
    "media-auto-scale",
    "media-type",
    "media-desc",
    "media-width",
    "media-height",
    "media-loop",
];

/// The position the `owner` section's part stands at, which the rig installs for
/// the two gate sections too: they record no part, because the pin rezzes into the
/// harness prim there and the gate refuses before the position is read. The rig
/// seats one anyway, on the first band under the first band's own owner, and that
/// is what makes a gate checked *after* a write fail this replay — the band would
/// move and the section's stored comparison would read wrong — instead of passing
/// it.
const SIP_PART_AT_A: [f32; 3] = [12.5, 12.5, 23.0];

/// The `parcel.script-url-bytes` bound (docs/limits/parcel.script-url-bytes.md),
/// restated here so the boundary test names the number the recording's own
/// 262-byte case sits past.
const SIP_URL_BYTES: usize = 255;

/// The url prefix the recording's bound case is built on, which the boundary test
/// measures into and past.
const SIP_URL_PREFIX: &str = "http://oracle.invalid/";

/// The four scripts the recording is of, each with the case list the set wrote
/// beside it. [`SipSection::source`] picks one by the section's own `script` hash.
const SIP_SOURCES: [(&str, &str, &str); 4] = [
    (
        include_str!("../../../../../fixtures/script-oracle/parcel-media-sip-owner.lsl"),
        include_str!("../../../../../fixtures/script-oracle/parcel-media-sip-owner-cases.txt"),
        "parcel-media-sip-owner.lsl",
    ),
    (
        include_str!("../../../../../fixtures/script-oracle/parcel-media-sip-other.lsl"),
        include_str!("../../../../../fixtures/script-oracle/parcel-media-sip-other-cases.txt"),
        "parcel-media-sip-other.lsl",
    ),
    (
        include_str!("../../../../../fixtures/script-oracle/parcel-media-sip-gate-master.lsl"),
        include_str!(
            "../../../../../fixtures/script-oracle/parcel-media-sip-gate-master-cases.txt"
        ),
        "parcel-media-sip-gate-master.lsl",
    ),
    (
        include_str!("../../../../../fixtures/script-oracle/parcel-media-sip-gate-function.lsl"),
        include_str!(
            "../../../../../fixtures/script-oracle/parcel-media-sip-gate-function-cases.txt"
        ),
        "parcel-media-sip-gate-function.lsl",
    ),
];

/// The parcel sink the walk's sends land on: every element the frame emits, in the
/// order it emitted it, behind a lock because the frame thread emits and the test
/// reads. Named because three helpers take or return it and its shape alone is not
/// a readable signature.
type SipSink = Arc<Mutex<Vec<(Uuid, Vec<u8>)>>>;

// ── The recording ────────────────────────────────────────────────────────────

/// One `call` line: the function the script called and its argument's bytes.
#[derive(Debug)]
struct SipCall {
    func: String,
    arg: Vec<u8>,
}

/// One recorded case: its name, the hash of the statements the set ran for it, and
/// the calls the recording carries under it.
#[derive(Debug)]
struct SipCase {
    name: String,
    hash: String,
    calls: Vec<SipCall>,
}

/// One `parcel` line: a band of integer metres, the land's own fields and the two
/// urls the row writes.
#[derive(Debug, Clone)]
struct SipBand {
    min_x: i32,
    max_x: i32,
    id: Uuid,
    owner: Uuid,
    group: Uuid,
    group_owned: bool,
    flags: u32,
    music_url: Vec<u8>,
    media_url: Vec<u8>,
}

/// One recorded line, from either side: the agent the walk reached, the sequence it
/// ran at, the parcel's global id and the two urls it carried.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SipSent {
    agent: Uuid,
    seq: String,
    parcel: Uuid,
    music: Vec<u8>,
    media: Vec<u8>,
}

impl SipSent {
    fn matches(&self, other: Option<&SipSent>) -> bool {
        other.is_some_and(|want| want == self)
    }
}

/// One `after` line: one band's two urls after one case.
#[derive(Debug)]
struct SipAfter {
    case: String,
    min_x: i32,
    max_x: i32,
    music: Vec<u8>,
    media: Vec<u8>,
}

/// One recorded section: its head, its cases, its says and shouts in order, its
/// updates, its sends, the two bands after every case, the nine stored fields of
/// every band and the state the engine left the script in.
#[derive(Debug)]
struct SipSection {
    name: String,
    engine: String,
    ossl: Vec<(String, String)>,
    script: String,
    cases: Vec<SipCase>,
    bands: Vec<SipBand>,
    part_owner: Option<Uuid>,
    part_position: Option<[f32; 3]>,
    asset: Option<Uuid>,
    item: Option<Uuid>,
    agents: Vec<(Uuid, [f32; 3])>,
    says: Vec<HostSay>,
    updates: Vec<i32>,
    sent: Vec<SipSent>,
    after: Vec<SipAfter>,
    stored: Vec<Vec<(String, String)>>,
    state: String,
    run_state: String,
    enabled: String,
    general_enable: String,
    local_disable: String,
    queued: String,
    terminated: String,
    on_run_queue: bool,
    queue: usize,
}

impl SipSection {
    /// An empty section, filled line by line as the recording reads it.
    fn new(name: String) -> Self {
        Self {
            name,
            engine: String::new(),
            ossl: Vec::new(),
            script: String::new(),
            cases: Vec::new(),
            bands: Vec::new(),
            part_owner: None,
            part_position: None,
            asset: None,
            item: None,
            agents: Vec::new(),
            says: Vec::new(),
            updates: Vec::new(),
            sent: Vec::new(),
            after: Vec::new(),
            stored: Vec::new(),
            state: String::new(),
            run_state: String::new(),
            enabled: String::new(),
            general_enable: String::new(),
            local_disable: String::new(),
            queued: String::new(),
            terminated: String::new(),
            on_run_queue: false,
            queue: 0,
        }
    }

    /// Whether the section rezzes a part of its own (a recording section) or a
    /// harness prim under pinned ids (a gate section), the split
    /// `ParcelMediaSip.cs` makes on `Asset.IsZero()`.
    fn is_gate(&self) -> bool {
        self.asset.is_some()
    }

    /// The position the part stands at: the recorded one, or the first band's for a
    /// gate section, which records none.
    fn part_position(&self) -> [f32; 3] {
        self.part_position.unwrap_or(SIP_PART_AT_A)
    }

    /// The band the part stands in, which is the band the two setters write and the
    /// one the walk reaches.
    fn part_band(&self) -> &SipBand {
        sip_band_at(self, self.part_position())
    }

    /// The part's owner: the recorded one, or the first band's own owner for a gate
    /// section, whose part the pin rezzes into the harness prim.
    fn part_owner(&self) -> Uuid {
        self.part_owner.unwrap_or_else(|| self.bands[0].owner)
    }

    /// The asset and the item the section's script rezzes under.
    fn asset(&self) -> Uuid {
        self.asset.unwrap_or(Uuid::from_u128(SIP_ASSET))
    }

    fn item(&self) -> Uuid {
        self.item.unwrap_or(Uuid::from_u128(SIP_ITEM))
    }

    /// The agent standing over a band, which is the one the walk reaches and the one
    /// a read of that band asks through.
    fn reader(&self, band: &SipBand) -> Uuid {
        self.agents
            .iter()
            .find(|(_, position)| sip_in_band(position[0], band))
            .map(|(agent, _)| *agent)
            .unwrap_or_else(|| {
                panic!(
                    "the {} section seats no agent over the band {}",
                    self.name, band.id
                )
            })
    }

    /// The agent the walk reaches: the one over the band the part stands in.
    fn walker(&self) -> Uuid {
        let band = self.part_band();
        self.reader(band)
    }

    /// The section's shouts, in order: the says the pin's `ShoutError` raised on the
    /// DEBUG_CHANNEL.
    fn shouts(&self) -> Vec<&HostSay> {
        self.says
            .iter()
            .filter(|say| say.channel == SIP_DEBUG_CHANNEL)
            .collect()
    }

    /// The section's channel-0 says, in order: the script's own labels.
    fn labels(&self) -> Vec<&HostSay> {
        self.says.iter().filter(|say| say.channel == 0).collect()
    }

    /// The source, the case list and the file name the section's own `script` hash
    /// names.
    fn source(&self) -> (&'static str, &'static str, &'static str) {
        SIP_SOURCES
            .iter()
            .find(|(source, _, _)| sip_sha256(source.as_bytes()) == self.script)
            .copied()
            .unwrap_or_else(|| {
                panic!(
                    "the {} section ran a script the recording does not hold",
                    self.name
                )
            })
    }

    /// The case names the section's own case list holds, in order.
    fn case_names(&self) -> Vec<String> {
        sip_case_names(self.source().1)
    }

    /// The statements the section's script splits into for its cases.
    fn statements(&self) -> Vec<String> {
        sip_case_statements(self.source().0, &self.case_names())
    }

    /// One stored group's field by name.
    fn stored_value(&self, band: usize, field: &str) -> String {
        sip_field_value(&self.stored[band], field)
    }
}

/// The whole recording: its sections in the order the set ran them.
struct SipRecording {
    sections: Vec<SipSection>,
}

impl SipRecording {
    fn section(&self, name: &str) -> &SipSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

// ── The recording's own helpers ──────────────────────────────────────────────

/// A recorded uuid, or a panic naming the malformed one.
fn parse_uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("a recording uuid is malformed: {error}"))
}

fn sip_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The lowercase hex the recording carries for every text field.
fn sip_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A recorded hex field's bytes, asserted to hold only hex digits so a stray
/// separator in the recording fails here rather than as a wrong compare. An empty
/// field is the empty text and not a malformed one.
fn sip_hex_field(text: &str, what: &str) -> Vec<u8> {
    assert!(
        text.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "a {what} field is not hex: {text:?}"
    );
    assert!(
        text.len().is_multiple_of(2),
        "the hex in a {what} field has a half byte"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[2 * index..2 * index + 2], 16)
                .unwrap_or_else(|error| panic!("a {what} field is malformed: {error}"))
        })
        .collect()
}

/// The section a line belongs to: every line but `pin` belongs to the section above
/// it, and a line before any section fails the test.
fn sip_current(sections: &mut [SipSection]) -> &mut SipSection {
    sections
        .last_mut()
        .expect("a parcel-media-sip.txt line before any section")
}

/// Split a recording line's words, the first of which is the line's name.
fn sip_words<'a>(line: &'a str) -> (String, std::str::Split<'a, char>) {
    let mut words = line.split(' ');
    let name = words.next().unwrap_or_default().to_owned();
    (name, words)
}

/// The remaining words as a vector, asserting there are exactly `count` of them and
/// naming the line when there are not. An empty field counts as a word, so a `call`
/// line whose argument is the empty text holds two fields and not one, and an
/// `after` line whose music url is the empty text holds its two spaces.
fn sip_fields<'a>(mut words: std::str::Split<'a, char>, count: usize, line: &str) -> Vec<&'a str> {
    let fields: Vec<&str> = words.by_ref().collect();
    assert_eq!(
        fields.len(),
        count,
        "a {line} carries {} fields, not {count}",
        fields.len()
    );
    assert!(words.next().is_none(), "a {line} has extra words");
    fields
}

/// One field of a line, or a panic naming the line.
fn sip_field<'a>(words: &mut std::str::Split<'a, char>, what: &str) -> &'a str {
    words
        .next()
        .unwrap_or_else(|| panic!("a {what} field is missing"))
}

fn sip_bool(text: &str, what: &str) -> bool {
    match text {
        "true" => true,
        "false" => false,
        other => panic!("a {what} field holds {other:?}"),
    }
}

fn sip_number<T: std::str::FromStr>(text: &str, what: &str) -> T
where
    T::Err: std::fmt::Debug,
{
    text.parse()
        .unwrap_or_else(|error| panic!("a {what} field is not a number: {error:?}"))
}

/// One `key=value` field of a `status` line, its value joined back over the words it
/// was split on.
///
/// `terminated` carries the gate's whole sentence, spaces and all, and it is the
/// line's last field, so its value runs to the end. Every other field is one word and
/// the next field's own `=` is where it stops — joining to the end for those would
/// hand `Enabled` the rest of the line, and `GeneralEnable` does not start with
/// `Enabled=` for the position search to have missed.
fn sip_status_field(rest: &[&str], key: &str) -> String {
    let prefix = format!("{key}=");
    let index = rest
        .iter()
        .position(|field| field.starts_with(prefix.as_str()))
        .unwrap_or_else(|| panic!("a status line holds no {key}"));
    let value = rest[index]
        .strip_prefix(prefix.as_str())
        .expect("the field starts with its own key");
    let tail: Vec<&str> = rest[index + 1..]
        .iter()
        .take_while(|field| !field.contains('='))
        .copied()
        .collect();
    if tail.is_empty() {
        return value.to_owned();
    }
    format!("{value} {}", tail.join(" "))
}

/// The case names one `-cases.txt` holds, in order.
fn sip_case_names(cases: &str) -> Vec<String> {
    cases
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.split_once('\t')
                .unwrap_or_else(|| panic!("a case line holds no tab: {line:?}"))
                .0
                .to_owned()
        })
        .collect()
}

/// One script's statements split back into its cases, in the order the script runs
/// them. `CaseScript` writes the shell around the cases' own statements and nothing
/// between them, and each of the four writes its call and its label on one line, so
/// a case ends at the `llSay` that names it.
fn sip_case_statements(source: &str, names: &[String]) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    assert!(
        lines.len() >= 6,
        "a recording script is shorter than its shell"
    );
    assert_eq!(lines[0], "default", "the script does not open a state");
    assert_eq!(lines[1], "{");
    assert_eq!(lines[2], "    state_entry()");
    assert_eq!(lines[3], "    {");
    assert_eq!(lines[lines.len() - 2], "    }");
    assert_eq!(lines[lines.len() - 1], "}");
    let mut groups: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in &lines[4..lines.len() - 2] {
        current.push(line);
        if groups.len() == names.len() {
            continue;
        }
        let marker = format!("llSay(0, \"{}\")", names[groups.len()]);
        if line.contains(&marker) {
            groups.push(current.join("\n"));
            current.clear();
        }
    }
    assert!(
        current.is_empty(),
        "the script's last case carries no say line naming it"
    );
    assert_eq!(
        groups.len(),
        names.len(),
        "the script holds {} cases, its case list names {}",
        groups.len(),
        names.len()
    );
    groups
}

/// The recording, its digest, its four scripts and its four case lists, every tie
/// checked: the digest over the recording, the pin, the engine, the shape of every
/// line, the script hash per section against the four sources, every case hash
/// against the statements its source splits into, every `call` line against the
/// statement it sits in, and the facts the row names.
fn sip_recording() -> SipRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/parcel-media-sip.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/parcel-media-sip.sha256");
    assert_eq!(
        sip_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<SipSection> = Vec::new();
    let mut cases: Vec<SipCase> = Vec::new();
    let mut stored: Vec<(String, String)> = Vec::new();
    let mut seen_pin = false;
    for line in text.lines() {
        let (name, mut words) = sip_words(line);
        match name.as_str() {
            "pin" => {
                assert!(sections.is_empty(), "a pin line follows a section");
                let field = sip_field(&mut words, "pin");
                assert_eq!(field, SIP_PIN, "the recording is of another pin");
                assert!(words.next().is_none(), "a pin line has extra words");
                seen_pin = true;
            }
            "section" => {
                // The cases and the stored fields collected above belong to the
                // section above this line.
                if let Some(previous) = sections.last_mut() {
                    previous.cases = std::mem::take(&mut cases);
                }
                assert!(
                    stored.is_empty(),
                    "a section ends mid-band, so the stored groups are not cut"
                );
                sections.push(SipSection::new(sip_field(&mut words, "section").to_owned()));
                assert!(words.next().is_none(), "a section line has extra words");
            }
            "engine" => {
                let field = sip_field(&mut words, "engine");
                assert_eq!(
                    field, "InWorldz.Phlox",
                    "the section ran another engine than the pin's"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
                sip_current(&mut sections).engine = field.to_owned();
            }
            "ossl" => {
                // `ossl (no keys)` is the gate's own default stance, which is what
                // a config with no `[OSSL]` key reads (`OsslGate.cs` 88 reads
                // `[InWorldz.Phlox]` in its place and finds no key); anything else
                // states the one key the section sets.
                let rest: Vec<&str> = words.by_ref().collect();
                assert!(words.next().is_none(), "an ossl line has extra words");
                if rest == ["(no", "keys)"] {
                    assert!(
                        sip_current(&mut sections).ossl.is_empty(),
                        "a section states two stances"
                    );
                } else {
                    assert_eq!(rest.len(), 3, "an ossl line is not a key and a value");
                    assert_eq!(rest[1], "=", "an ossl line has no equals");
                    sip_current(&mut sections).ossl =
                        vec![(rest[0].to_owned(), rest[2].to_owned())];
                }
            }
            "script" => {
                let field = sip_field(&mut words, "script");
                assert!(words.next().is_none(), "a script line has extra words");
                sip_current(&mut sections).script = field.to_owned();
            }
            "case" => {
                let case_name = sip_field(&mut words, "case").to_owned();
                let hash = sip_field(&mut words, "case hash").to_owned();
                assert!(words.next().is_none(), "a case line has extra words");
                cases.push(SipCase {
                    name: case_name,
                    hash,
                    calls: Vec::new(),
                });
            }
            "call" => {
                let func = sip_field(&mut words, "call").to_owned();
                let arg = sip_hex_field(sip_field(&mut words, "call argument"), "a call");
                assert!(words.next().is_none(), "a call line has extra words");
                cases
                    .last_mut()
                    .expect("a call line before any case")
                    .calls
                    .push(SipCall { func, arg });
            }
            "parcel" => {
                let fields = sip_fields(words, 9, "a parcel");
                let number = |text: &str, what: &str| -> i64 {
                    sip_number(text, &format!("a parcel {what}"))
                };
                let min_x = number(fields[0], "lower bound");
                let max_x = number(fields[1], "upper bound");
                assert!(
                    min_x >= 0 && max_x > min_x && max_x <= 256,
                    "a parcel band [{min_x}, {max_x}) is outside the region"
                );
                sip_current(&mut sections).bands.push(SipBand {
                    min_x: i32::try_from(min_x).expect("the band bound is inside the region"),
                    max_x: i32::try_from(max_x).expect("the band bound is inside the region"),
                    id: parse_uuid(fields[2]),
                    owner: parse_uuid(fields[3]),
                    group: parse_uuid(fields[4]),
                    group_owned: sip_bool(fields[5], "a group-owned"),
                    flags: u32::try_from(number(fields[6], "flags"))
                        .expect("the flags are not negative"),
                    music_url: sip_hex_field(fields[7], "a parcel music url"),
                    media_url: sip_hex_field(fields[8], "a parcel media url"),
                });
            }
            "part-owner" => {
                let field = sip_field(&mut words, "part-owner");
                assert!(words.next().is_none(), "a part-owner line has extra words");
                sip_current(&mut sections).part_owner = Some(parse_uuid(field));
            }
            "part-position" => {
                let fields = sip_fields(words, 3, "a part-position");
                let float = |text: &str, what: &str| -> f32 {
                    sip_number(text, &format!("a part-position {what}"))
                };
                sip_current(&mut sections).part_position = Some([
                    float(fields[0], "X"),
                    float(fields[1], "Y"),
                    float(fields[2], "Z"),
                ]);
            }
            "asset" | "asset-item" => {
                let field = sip_field(&mut words, "asset");
                assert!(words.next().is_none(), "an asset line has extra words");
                let slot = sip_current(&mut sections);
                if name == "asset" {
                    slot.asset = Some(parse_uuid(field));
                } else {
                    slot.item = Some(parse_uuid(field));
                }
            }
            "agent" => {
                let fields = sip_fields(words, 4, "an agent");
                let float = |text: &str, what: &str| -> f32 {
                    sip_number(text, &format!("an agent {what}"))
                };
                sip_current(&mut sections).agents.push((
                    parse_uuid(fields[0]),
                    [
                        float(fields[1], "X"),
                        float(fields[2], "Y"),
                        float(fields[3], "Z"),
                    ],
                ));
            }
            "said" => {
                let channel = sip_number(sip_field(&mut words, "a said channel"), "a say channel");
                let bytes = sip_hex_field(sip_field(&mut words, "a said message"), "a say");
                assert!(words.next().is_none(), "a said line has extra words");
                assert!(
                    channel == 0 || channel == SIP_DEBUG_CHANNEL,
                    "the recording holds a say on channel {channel}"
                );
                sip_current(&mut sections).says.push(HostSay {
                    channel,
                    message: bytes,
                });
            }
            "after" => {
                let fields = sip_fields(words, 5, "an after");
                sip_current(&mut sections).after.push(SipAfter {
                    case: fields[0].to_owned(),
                    min_x: sip_number(fields[1], "an after lower bound"),
                    max_x: sip_number(fields[2], "an after upper bound"),
                    music: sip_hex_field(fields[3], "an after music url"),
                    media: sip_hex_field(fields[4], "an after media url"),
                });
            }
            "update" => {
                let field = sip_field(&mut words, "update");
                assert!(words.next().is_none(), "an update line has extra words");
                sip_current(&mut sections)
                    .updates
                    .push(sip_number(field, "an update local id"));
            }
            "sent" => {
                assert_eq!(
                    sip_field(&mut words, "sent"),
                    "properties",
                    "the recording carries another kind of sent line"
                );
                let fields = sip_fields(words, 5, "a sent properties");
                sip_current(&mut sections).sent.push(SipSent {
                    agent: parse_uuid(fields[0]),
                    seq: fields[1].to_owned(),
                    parcel: parse_uuid(fields[2]),
                    music: sip_hex_field(fields[3], "a sent music url"),
                    media: sip_hex_field(fields[4], "a sent media url"),
                });
            }
            "stored" => {
                let field = sip_field(&mut words, "stored").to_owned();
                let value = sip_field(&mut words, "stored value").to_owned();
                assert!(words.next().is_none(), "a stored line has extra words");
                stored.push((field, value));
                // The nine stored fields of one band end where the next band's
                // begin, so the recording's per-band groups are cut here rather
                // than trusted to arrive in one run.
                if stored.len() == SIP_STORED_FIELDS.len()
                    && stored
                        .iter()
                        .enumerate()
                        .all(|(index, (field, _))| *field == SIP_STORED_FIELDS[index])
                {
                    sip_current(&mut sections)
                        .stored
                        .push(std::mem::take(&mut stored));
                }
            }
            "state" => {
                let field = sip_field(&mut words, "state");
                assert!(words.next().is_none(), "a state line has extra words");
                sip_current(&mut sections).state = field.to_owned();
            }
            "status" => {
                let rest: Vec<&str> = words.by_ref().collect();
                assert!(words.next().is_none(), "a status line has extra words");
                let slot = sip_current(&mut sections);
                slot.run_state = sip_status_field(&rest, "RunState");
                slot.enabled = sip_status_field(&rest, "Enabled");
                slot.general_enable = sip_status_field(&rest, "GeneralEnable");
                slot.local_disable = sip_status_field(&rest, "LocalDisable");
                slot.queued = sip_status_field(&rest, "queued");
                slot.terminated = sip_status_field(&rest, "terminated");
            }
            "on-run-queue" => {
                let field = sip_field(&mut words, "on-run-queue");
                assert!(
                    words.next().is_none(),
                    "an on-run-queue line has extra words"
                );
                sip_current(&mut sections).on_run_queue = sip_bool(field, "an on-run-queue");
            }
            "queue" => {
                let field = sip_field(&mut words, "queue");
                assert!(words.next().is_none(), "a queue line has extra words");
                sip_current(&mut sections).queue = sip_number(field, "a queue");
            }
            other => panic!("parcel-media-sip.txt holds an unknown line: {other:?}"),
        }
    }
    assert!(seen_pin, "the recording holds no pin line");
    assert!(stored.is_empty(), "the recording ends mid-band");
    if let Some(last) = sections.last_mut() {
        last.cases = std::mem::take(&mut cases);
    }

    // The section names, in the order the set runs them: `RecordingSet` runs its
    // sets in the ordinal order of `Name` and a set runs its sections in the order
    // it declares them, so the names are the set's own and not a sort.
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "owner",
            "other-owner",
            "gate-master-off",
            "gate-function-off"
        ],
        "the recording is not the shape the oracle runs"
    );

    for section in &sections {
        assert_eq!(section.engine, "InWorldz.Phlox", "{}", section.name);
        assert!(
            section.ossl.len() <= 1,
            "the {} section states more than one [OSSL] key",
            section.name
        );
        assert_eq!(
            section.bands.len(),
            2,
            "the {} section holds {} bands, not two",
            section.name,
            section.bands.len()
        );
        assert_eq!(
            section.stored.len(),
            section.bands.len(),
            "the {} section stores {} groups of nine, not one per band",
            section.name,
            section.stored.len()
        );
        assert_eq!(
            section.agents.len(),
            2,
            "the {} section seats {} agents, not two",
            section.name,
            section.agents.len()
        );
        assert!(!section.cases.is_empty(), "{}", section.name);
        assert_eq!(
            section.case_names(),
            section
                .cases
                .iter()
                .map(|case| case.name.clone())
                .collect::<Vec<_>>(),
            "the {} section's cases are not its case list's",
            section.name
        );

        // The case hashes tie the recording to the script's own statements, and the
        // `call` lines tie it to the calls inside them: a case whose statements or
        // whose calls moved, were reordered or were edited without the recording
        // being regenerated fails here by name.
        let statements = section.statements();
        for (case, statement) in section.cases.iter().zip(&statements) {
            assert_eq!(
                sip_sha256(statement.as_bytes()),
                case.hash,
                "the {} section's {} case does not match its statements in the script",
                section.name,
                case.name
            );
            assert!(
                !case.calls.is_empty(),
                "the {} section's {} case calls nothing",
                section.name,
                case.name
            );
            for call in &case.calls {
                assert!(
                    matches!(
                        call.func.as_str(),
                        "osSetParcelMusicURL" | "osSetParcelMediaURL" | "osSetParcelSIPAddress"
                    ),
                    "a call line of the {} section names {}",
                    section.name,
                    call.func
                );
                let rendered = String::from_utf8_lossy(&call.arg);
                assert!(
                    statement.contains(&format!("{}(\"{rendered}\");", call.func)),
                    "the {} section's {} case calls {} with an argument the statement does not hold",
                    section.name,
                    case.name,
                    call.func
                );
            }
        }

        // The `after` lines cover every case over every band, in case order and then
        // band order, and each names the band it reads. A gate section reached no
        // write, so it carries none.
        assert_eq!(
            section.after.len(),
            if section.is_gate() {
                0
            } else {
                section.cases.len() * section.bands.len()
            },
            "the {} section's after lines do not cover its cases over its bands",
            section.name
        );
        for (index, after) in section.after.iter().enumerate() {
            assert_eq!(
                after.case,
                section.cases[index / section.bands.len()].name,
                "the {} section's after lines are not in case order",
                section.name
            );
            let band = index % section.bands.len();
            assert_eq!(
                (after.min_x, after.max_x),
                (section.bands[band].min_x, section.bands[band].max_x),
                "the {} section's after lines are not in band order",
                section.name
            );
        }

        // Every stored group holds the nine names in the order the set writes them,
        // and the seven the two setters never write hold the same value in every
        // group of the section — which is what lets the rig seed them from the
        // recording's own `stored` lines.
        for group in &section.stored {
            let fields: Vec<&str> = group.iter().map(|(field, _)| field.as_str()).collect();
            assert_eq!(fields, SIP_STORED_FIELDS, "a stored group is not the nine");
        }
        for field in SIP_STORED_REST {
            let value = section.stored_value(0, field);
            for group in section.stored.iter().skip(1) {
                assert_eq!(
                    sip_field_value(group, field),
                    value,
                    "the {} section's {} differs between its stored groups, so the row wrote it",
                    section.name,
                    field
                );
            }
        }

        // The state lines and the queue: the two recording sections run to their end
        // and the two gate sections are stopped by the gate. `Enabled` and
        // `GeneralEnable` are the pin's script words and Ferroan's `SessionState`
        // carries no equivalent — a kill retires the session — so they are facts of
        // the recording that tie each stance to its outcome and not of a compare.
        let want = if section.is_gate() {
            "Killed"
        } else {
            "Waiting"
        };
        assert_eq!(section.state, want, "the {} section's state", section.name);
        assert_eq!(
            section.run_state, want,
            "the {} section's run state",
            section.name
        );
        let enabled = if section.is_gate() { "False" } else { "True" };
        assert_eq!(section.enabled, enabled, "{}", section.name);
        assert_eq!(section.general_enable, enabled, "{}", section.name);
        assert_eq!(section.local_disable, "None", "{}", section.name);
        assert_eq!(section.queued, "0", "{}", section.name);
        assert!(
            !section.on_run_queue,
            "the {} section's script is queued",
            section.name
        );
        assert_eq!(
            section.queue, 0,
            "the {} section's script is queued",
            section.name
        );
        if section.is_gate() {
            assert_ne!(
                section.terminated, "-",
                "a stopped section's status carries no termination"
            );
        } else {
            assert_eq!(
                section.terminated, "-",
                "a running section's status carries a termination"
            );
        }

        // The two shapes' own lines: a recording section records the part it rezzed
        // into and no asset, a gate section the reverse.
        if section.is_gate() {
            assert!(
                section.part_owner.is_none() && section.part_position.is_none(),
                "a gate section records a part"
            );
            assert!(section.item.is_some(), "a gate section records no item");
            assert!(
                section.after.is_empty() && section.updates.is_empty() && section.sent.is_empty(),
                "a gate section reached a write, a walk or an update"
            );
            assert!(
                section.labels().is_empty(),
                "a gate section's script said a label, so the gate did not stop it"
            );
            assert_eq!(
                section.shouts().len(),
                1,
                "a gate section shouted {} times, not once",
                section.shouts().len()
            );
            let prefix = format!(
                "Script error: Script {} encountered a problem and was stopped: ",
                section.asset()
            );
            let shout = String::from_utf8_lossy(&section.shouts()[0].message).into_owned();
            assert!(
                shout.starts_with(&prefix),
                "the {} section's shout does not name the asset it rezzed under: {shout}",
                section.name
            );
            assert_eq!(
                &shout[prefix.len()..],
                section.terminated,
                "the {} section's shout and its status disagree",
                section.name
            );
            // Both bands hold exactly what their `parcel` line installed, which is
            // what makes the gate's refusal visible in the stored fields and not
            // only in the shout.
            for (band, group) in section.bands.iter().zip(&section.stored) {
                assert_eq!(
                    sip_field_value(group, "music-url"),
                    sip_hex(&band.music_url),
                    "the {} section's gate let a music url through to band {}",
                    section.name,
                    band.id
                );
                assert_eq!(
                    sip_field_value(group, "media-url"),
                    sip_hex(&band.media_url),
                    "the {} section's gate let a media url through to band {}",
                    section.name,
                    band.id
                );
            }
        } else {
            assert!(
                section.asset.is_none() && section.item.is_none(),
                "a recording section records an asset"
            );
            assert!(
                section.part_owner.is_some() && section.part_position.is_some(),
                "a recording section records no part"
            );
            assert_eq!(
                section.labels().len(),
                section.cases.len(),
                "the {} section's labels do not cover its cases",
                section.name
            );
            for (label, case) in section.labels().iter().zip(&section.cases) {
                assert_eq!(
                    label.message,
                    case.name.as_bytes(),
                    "the {} section's labels are not its case names",
                    section.name
                );
            }
            assert_eq!(
                section.shouts().len(),
                1,
                "the {} section shouted {} times, not once",
                section.name,
                section.shouts().len()
            );
            assert_eq!(
                section.updates.len(),
                section.sent.len(),
                "the {} section raised {} updates and made {} sends",
                section.name,
                section.updates.len(),
                section.sent.len()
            );
            // Every send belongs to the walk, which reaches only the agent over the
            // band the part stands in, at sequence 0, of that band's parcel.
            let walker = section.walker();
            for sent in &section.sent {
                assert_eq!(
                    sent.agent, walker,
                    "the {} section sent to an agent the walk does not reach",
                    section.name
                );
                assert_eq!(
                    sent.seq, "0",
                    "the {} section's walk ran at another sequence",
                    section.name
                );
                assert_eq!(
                    sent.parcel,
                    section.part_band().id,
                    "the {} section sent a parcel the walk does not own",
                    section.name
                );
            }
            // The shout sits between two labels: the pin speaks it from inside the
            // case that raised it, and its place in the order is the fact.
            let index = section
                .says
                .iter()
                .position(|say| say.channel == SIP_DEBUG_CHANNEL)
                .expect("a section with a shout has one");
            assert!(
                index > 0 && index + 1 < section.says.len(),
                "the {} section's shout is not between two labels",
                section.name
            );
        }
    }

    // The four ids the two gate sections pin, which their kill shouts name.
    let master = sections[2].asset.expect("the master gate records no asset");
    let master_item = sections[2].item.expect("the master gate records no item");
    let function = sections[3]
        .asset
        .expect("the function gate records no asset");
    let function_item = sections[3].item.expect("the function gate records no item");
    assert_eq!(master.to_string(), "00000000-0000-0000-0000-000000005218");
    assert_eq!(
        master_item.to_string(),
        "00000000-0000-0000-0000-000000005219"
    );
    assert_eq!(function.to_string(), "00000000-0000-0000-0000-000000005220");
    assert_eq!(
        function_item.to_string(),
        "00000000-0000-0000-0000-000000005221"
    );

    // Every one of the four scripts ran in exactly one section, so a script the
    // recording never ran cannot be mistaken for one it did.
    for (source, _, name) in SIP_SOURCES {
        assert_eq!(
            sections
                .iter()
                .filter(|section| sip_sha256(source.as_bytes()) == section.script)
                .count(),
            1,
            "{name} ran in another number of sections than one"
        );
    }

    SipRecording { sections }
}

// ── The element reader ───────────────────────────────────────────────────────

/// One element's raw body: the text between its tags, or `None` for the empty form
/// `parcels/properties.rs`'s writer gives a zero, a nil or an empty text
/// (`<string />`, `<integer />`, `<uuid />`).
fn sip_xml_body(text: &str, name: &str) -> Option<String> {
    let open = format!("<key>{name}</key><");
    let start = text
        .find(&open)
        .unwrap_or_else(|| panic!("the parcel element holds no {name}"));
    let rest = &text[start + open.len()..];
    let tag: String = rest
        .chars()
        .take_while(|c| *c != '>' && *c != ' ' && *c != '/')
        .collect();
    assert!(!tag.is_empty(), "the parcel element's {name} holds no tag");
    // `Xml::string` (1281-1290) writes `<tag />` for the empty text and `<tag>` for
    // the rest, and `rest` is already past the opening `<`, so the two are told apart
    // here rather than by a prefix that could never match.
    let after_tag = &rest[tag.len()..];
    if after_tag.starts_with(" />") {
        return None;
    }
    let body = after_tag
        .strip_prefix('>')
        .unwrap_or_else(|| panic!("the parcel element's {name} is not a {tag} element"));
    let end = body
        .find('<')
        .unwrap_or_else(|| panic!("the parcel element's {name} does not close"));
    Some(sip_xml_unescape(&body[..end]))
}

/// The five entities `ferroan_llsd::xml::escape` writes — `OSDParser.EscapeToXML`
/// (`XmlLLSD.cs` 309-337) — back to their text.
fn sip_xml_unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let entities = ["&lt;", "&gt;", "&quot;", "&apos;", "&amp;"];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        let entity = entities
            .iter()
            .find(|entity| tail.starts_with(**entity))
            .unwrap_or_else(|| panic!("the parcel element holds an unknown entity: {tail:?}"));
        out.push_str(match *entity {
            "&lt;" => "<",
            "&gt;" => ">",
            "&quot;" => "\"",
            "&apos;" => "'",
            // `&amp;` last of the five, so the four above cannot take it.
            _ => "&",
        });
        rest = &tail[entity.len()..];
    }
    out.push_str(rest);
    out
}

/// One `<string>` element, unescaped, and the empty text for `<string />`.
fn sip_xml_string(text: &str, name: &str) -> String {
    sip_xml_body(text, name).unwrap_or_default()
}

/// One `<integer>` element as the decimal the recording carries, `0` for
/// `<integer />`.
fn sip_xml_number(text: &str, name: &str) -> String {
    sip_xml_body(text, name).unwrap_or_else(|| "0".to_owned())
}

/// One `<uuid>` element as the dashed text the recording carries, and the nil uuid
/// for `<uuid />`.
fn sip_xml_uuid(text: &str, name: &str) -> String {
    match sip_xml_body(text, name) {
        Some(body) => parse_uuid(&body).to_string(),
        None => Uuid::nil().to_string(),
    }
}

/// One `<boolean>` element, which the writer gives as a digit.
fn sip_xml_boolean(text: &str, name: &str) -> bool {
    match sip_xml_body(text, name).as_deref() {
        Some("1") => true,
        Some("0") => false,
        Some(other) => panic!("the parcel element's {name} is {other}, not a boolean"),
        None => panic!("the parcel element's {name} holds the empty form"),
    }
}

/// The nine stored fields of one parcel element, in the encodings the recording
/// carries them in: the four text fields as hex, the uuid and the two sizes as their
/// own text, and the auto-scale as the digit the pin's byte renders and the loop as
/// a word.
fn sip_stored(text: &str) -> Vec<(String, String)> {
    vec![
        (
            "music-url".to_owned(),
            sip_hex(sip_xml_string(text, "MusicURL").as_bytes()),
        ),
        (
            "media-url".to_owned(),
            sip_hex(sip_xml_string(text, "MediaURL").as_bytes()),
        ),
        ("media-id".to_owned(), sip_xml_uuid(text, "MediaID")),
        (
            "media-auto-scale".to_owned(),
            if sip_xml_boolean(text, "MediaAutoScale") {
                "1".to_owned()
            } else {
                "0".to_owned()
            },
        ),
        (
            "media-type".to_owned(),
            sip_hex(sip_xml_string(text, "MediaType").as_bytes()),
        ),
        (
            "media-desc".to_owned(),
            sip_hex(sip_xml_string(text, "MediaDesc").as_bytes()),
        ),
        ("media-width".to_owned(), sip_xml_number(text, "MediaWidth")),
        (
            "media-height".to_owned(),
            sip_xml_number(text, "MediaHeight"),
        ),
        (
            "media-loop".to_owned(),
            if sip_xml_boolean(text, "MediaLoop") {
                "true".to_owned()
            } else {
                "false".to_owned()
            },
        ),
    ]
}

/// One field of a stored group by name.
fn sip_field_value(fields: &[(String, String)], name: &str) -> String {
    fields
        .iter()
        .find(|(field, _)| field == name)
        .unwrap_or_else(|| panic!("a stored group holds no {name}"))
        .1
        .clone()
}

/// One stored group's field by name, rewritten in place.
fn sip_set_field(group: &mut [(String, String)], name: &str, value: &str) {
    group
        .iter_mut()
        .find(|(field, _)| field == name)
        .unwrap_or_else(|| panic!("a stored group holds no {name}"))
        .1 = value.to_owned();
}

/// The recording's stored group for one band, with the bound band's media url set to
/// the value Ferroan's bound leaves it there: the case before the bound one's.
///
/// This is the one place the divergence is stated for the stored fields, and the
/// recording's own line is kept as the counter-witness rather than dropped: the group
/// is first asserted to end on a url past the bound, which is the pin storing a
/// script's whole argument, and only then is that one field replaced. A band that is
/// not the bound's, and a section with no bound case, come back untouched.
fn sip_expected_stored(section: &SipSection, band_index: usize) -> Vec<(String, String)> {
    let mut group = section.stored[band_index].clone();
    if band_index != 0 {
        return group;
    }
    let Some(previous) = sip_bound_previous(section) else {
        return group;
    };
    let recorded = sip_field_value(&group, "media-url");
    let bytes = sip_hex_field(&recorded, "a stored field").len();
    assert!(
        bytes > SIP_URL_BYTES,
        "the {} section's band {} ends on {} stored bytes, which is not past the {}-byte bound",
        section.name,
        section.bands[0].id,
        bytes,
        SIP_URL_BYTES
    );
    sip_set_field(&mut group, "media-url", &sip_hex(&previous.media));
    group
}

/// One group's nine fields compared against the recording's, field by field.
///
/// `media-auto-scale` is the one whose encoding could differ: the pin's `LandData`
/// field is a byte and its `ToString()` renders the byte, while
/// `parcels/properties.rs` 992 carries `media_auto_scale != 0` as a boolean. The two
/// agree on every digit below two, and a band carrying two or more is refused here
/// rather than compared wrong.
fn sip_stored_matches(what: &str, recorded: &[(String, String)], got: &[(String, String)]) {
    assert_eq!(
        got.len(),
        SIP_STORED_FIELDS.len(),
        "{what} answered {} fields, not nine",
        got.len()
    );
    for (index, (field, value)) in recorded.iter().enumerate() {
        assert_eq!(
            got[index].0, *field,
            "{what} answered the fields in another order"
        );
        if field == "media-auto-scale" {
            assert!(
                value == "0" || value == "1",
                "{what} stores a media-auto-scale of {value}, which the element's boolean cannot carry"
            );
        }
        assert_eq!(
            got[index].1, *value,
            "{what} stored {field} {}, the pin recorded {value}",
            got[index].1
        );
    }
}

// ── The rig ──────────────────────────────────────────────────────────────────

/// Whether a position's x falls inside a band, the integer-metre box the band
/// covers: `test_parcel_media_bands` fills every row of the band's own columns, so
/// the x bound alone is what selects it.
fn sip_in_band(x: f32, band: &SipBand) -> bool {
    x >= band.min_x as f32 && x < band.max_x as f32
}

/// The band a position stands in.
fn sip_band_at(section: &SipSection, position: [f32; 3]) -> &SipBand {
    section
        .bands
        .iter()
        .find(|band| sip_in_band(position[0], band))
        .unwrap_or_else(|| {
            panic!(
                "the {} section's {} stands in no recorded band",
                section.name, position[0]
            )
        })
}

/// A position inside a band, for a two-metre read box: the band's own x centre and a
/// y every one of its rows covers.
fn sip_band_position(band: &SipBand) -> [f32; 3] {
    [
        (f64::from(band.min_x) + f64::from(band.max_x)) as f32 / 2.0,
        128.0,
        23.0,
    ]
}

/// The region ini one section's `ossl` line builds, so the gate Ferroan runs is the
/// gate the pin ran and the two cannot drift. No key is the shipped stance, which is
/// what a config with no `[OSSL]` key reads (`OsslGate.cs` 88 reads
/// `[InWorldz.Phlox]` in its place and finds no key, and 33-34 default
/// `AllowOSFunctions` to true).
fn sip_ini(section: &SipSection) -> ferroan_config::Config {
    let mut text = String::from("[Startup]\nphysics = Jolt\n");
    if !section.ossl.is_empty() {
        text.push_str("[OSSL]\n");
        for (key, value) in &section.ossl {
            text.push_str(key);
            text.push_str(" = ");
            text.push_str(value);
            text.push('\n');
        }
    }
    ferroan_config::Config::parse(&text).unwrap_or_else(|error| {
        panic!("the {} section's ini does not parse: {error}", section.name)
    })
}

/// The section's bands as the frame's own parcel bands, with the seven fields the
/// two setters never write seeded from the recording's `stored` groups — which for a
/// section that wrote none of them is their start value as well as its end value,
/// and the recording's `parcel` line carries only the two urls.
fn sip_parcels(section: &SipSection) -> crate::parcels::ParcelMap {
    let start = &section.stored[0];
    let bands: Vec<crate::parcels::ParcelMediaBand> = section
        .bands
        .iter()
        .map(|band| crate::parcels::ParcelMediaBand {
            min_x: band.min_x,
            max_x: band.max_x,
            id: band.id,
            owner: band.owner,
            group: band.group,
            group_owned: band.group_owned,
            flags: band.flags,
            media_url: String::from_utf8_lossy(&band.media_url).into_owned(),
            media_id: parse_uuid(&sip_field_value(start, "media-id")),
            media_auto_scale: sip_number(
                &sip_field_value(start, "media-auto-scale"),
                "an auto-scale",
            ),
            media_type: String::from_utf8_lossy(&sip_hex_field(
                &sip_field_value(start, "media-type"),
                "a stored field",
            ))
            .into_owned(),
            media_description: String::from_utf8_lossy(&sip_hex_field(
                &sip_field_value(start, "media-desc"),
                "a stored field",
            ))
            .into_owned(),
            media_width: sip_number(&sip_field_value(start, "media-width"), "a width"),
            media_height: sip_number(&sip_field_value(start, "media-height"), "a height"),
            media_loop: sip_bool(&sip_field_value(start, "media-loop"), "a loop"),
            music_url: String::from_utf8_lossy(&band.music_url).into_owned(),
        })
        .collect();
    crate::parcels::test_parcel_media_bands(&bands)
}

/// A frame holding exactly the state one recorded section names and no viewer at
/// all: the two bands and the stored part the calls are made for, installed the way
/// the production region start installs it. [`sip_frame`] builds on this and seats
/// the section's agents; the land store's own test takes the bare frame, because the
/// store does not depend on the walk and a port that queued only where a viewer
/// stood would pass every send comparison and still lose the row on restart.
fn sip_bare_frame(section: &SipSection) -> TerrainFrame {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SIP_PART);
    part.owner_id = section.part_owner();
    part.group_position = section.part_position();
    let mut row = crate::xml::blank_item(1);
    row.item_id = section.item();
    row.asset_id = section.asset();
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);

    TerrainFrame::with_object_settings(
        None,
        Some(sip_parcels(section)),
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
        sip_ini(section),
    )
    .unwrap_or_else(|error| {
        panic!(
            "the {} section's frame does not build: {error}",
            section.name
        )
    })
}

/// A frame holding exactly the state one recorded section names, installed the way
/// the production region start installs it: the two bands, the stored part the calls
/// are made for, one attached and logged-in viewer per recorded agent standing where
/// the recording seats it, and the parcel sink the walk's sends land on.
///
/// The sink is installed before the logins and then cleared, so what it holds
/// afterwards is this section's own. The viewers' positions are the recorded ones and
/// not the band centres, because the walk's position guard reads the avatar's own
/// pose and the two agents standing one over each band is what makes its scope a
/// fact rather than a formality.
fn sip_frame(section: &SipSection) -> (TerrainFrame, SipSink) {
    let frame = sip_bare_frame(section);

    let sink = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&sink);
    frame
        .set_parcel_sender(Arc::new(move |agent, bytes| {
            record
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push((agent, bytes.to_vec()));
        }))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame stopped before installing the parcel sink");

    for (agent, position) in &section.agents {
        let feed = frame.new_feed();
        let seeds = Arc::new(AtomicBool::new(false));
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::clone(&seeds),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look_of(&agent.as_u128().to_string()),
            teleport_flags: 1 << 7,
            rights: DeleteRights::default(),
            viewer_god: false,
        };
        frame
            .attach(*agent, link)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the attach answered");
        seeds.store(true, Ordering::Release);
        frame
            .handshake_reply(*agent, 0x7)
            .expect("the handshake answered");
        login(&frame, *agent, pose_at(*position));
        reuse(&frame, *agent);
        wait_frames(&frame, 2);
        // The arrival's own stamp is not readable from here — a `Presence` carries
        // the pose and not the parcel — so the compare proves it: a frame whose
        // arrival did not stamp the presence onto the band the agent stands in would
        // send every send to nobody, and the recording's `sent properties` lines
        // would not match.
    }
    // The logins' own parcel answers are the frame's and not this section's.
    sink.lock().expect("the sink is not poisoned").clear();
    (frame, sink)
}

/// The elements the sink holds past `mark`, taken out of it, so the sink only ever
/// holds elements nobody has read.
fn sip_drain(sink: &SipSink, mark: usize) -> Vec<(Uuid, Vec<u8>)> {
    let mut guard = sink.lock().expect("the sink is not poisoned");
    assert!(
        mark <= guard.len(),
        "the sink holds {} elements and a mark past them was taken",
        guard.len()
    );
    guard.drain(mark..).collect()
}

/// One band's nine stored fields, read off the live map through
/// `Request::ParcelProperties` — the one frame-thread read that answers the map a
/// write replaces. [`TerrainFrame::parcels`] answers the load-time copy and cannot,
/// and the box is two metres on the band's own centre so the single-parcel path
/// answers and no reply cap stands between the request and the one element.
fn sip_read_band(
    frame: &TerrainFrame,
    sink: &SipSink,
    section: &SipSection,
    band: &SipBand,
) -> Vec<(String, String)> {
    let agent = section.reader(band);
    let position = sip_band_position(band);
    let mark = sink.lock().expect("the sink is not poisoned").len();
    frame
        .parcel_request(
            agent,
            crate::parcels::PropertiesRequest {
                west: position[0] - 1.0,
                south: position[1] - 1.0,
                east: position[0] + 1.0,
                north: position[1] + 1.0,
                sequence_id: 0,
                snap_selection: false,
            },
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame stopped before the parcel answer");
    let elements = sip_drain(sink, mark);
    assert_eq!(
        elements.len(),
        1,
        "the parcel request answered {} elements, not one",
        elements.len()
    );
    assert_eq!(
        elements[0].0, agent,
        "the parcel answer went to another agent than the one asked"
    );
    sip_stored(&String::from_utf8_lossy(&elements[0].1))
}

/// One of Ferroan's own sends rendered into the recording's line: the agent the sink
/// was handed, the element's sequence, the parcel's global id resolved through the
/// frame's own map from the element's local id, and the two urls.
///
/// The resolution is the frame's and not the fixture's: the pin's local ids run from
/// zero and `test_parcel_media_bands` assigns Ferroan's from one, so a reader that
/// counted bands by the local id would compare ids the two never share. The map's ids
/// and local ids are the load-time ones, which is all this needs — a write replaces
/// the band's fields and not its identity.
fn sip_render_sent(frame: &TerrainFrame, agent: Uuid, bytes: &[u8]) -> SipSent {
    let text = String::from_utf8_lossy(bytes).into_owned();
    let local = sip_xml_number(&text, "LocalID");
    let local_id = sip_number(&local, "a parcel element's local id");
    let parcel = frame
        .parcels()
        .and_then(|map| map.by_local_id(local_id))
        .unwrap_or_else(|| {
            panic!("the walk sent a parcel the frame's map does not hold (local id {local_id})")
        });
    SipSent {
        agent,
        seq: sip_xml_number(&text, "SequenceID"),
        parcel: parcel.id,
        music: sip_xml_string(&text, "MusicURL").into_bytes(),
        media: sip_xml_string(&text, "MediaURL").into_bytes(),
    }
}

// ── The calls ────────────────────────────────────────────────────────────────

/// The `SceneCall` the bridge's shim posts for one recorded call: the frame's own
/// part as the owner and the section's own item as the session.
fn sip_call(section: &SipSection, call: &SipCall) -> SceneCall {
    sip_build_call(section, &call.func, &call.arg)
}

/// One call's `SceneCall`, for the boundary test that builds its own argument.
fn sip_build_call(section: &SipSection, func: &str, arg: &[u8]) -> SceneCall {
    let id = match func {
        "osSetParcelMusicURL" => SCENE_OS_SET_PARCEL_MUSIC_URL,
        "osSetParcelMediaURL" => SCENE_OS_SET_PARCEL_MEDIA_URL,
        "osSetParcelSIPAddress" => SCENE_OS_SET_PARCEL_SIP_ADDRESS,
        other => panic!("a call line names {other}, which this row does not bind"),
    };
    SceneCall {
        func: id,
        owner: SceneOwner::Part(Uuid::from_u128(SIP_PART)),
        session: SessionId::Item(section.item()),
        item: Some(section.item()),
        args: SceneArgs {
            texts: vec![arg.to_vec()],
            ..SceneArgs::default()
        },
    }
}

/// One call answered on the frame's request channel: the request the shim posts and
/// the frame thread answers (D39).
fn sip_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(SIP_WAIT).expect("the frame did not answer")
}

/// The gate's kill shout, which is the only form a gate refusal takes on the pin:
/// the script thread wraps the thrown message in the script's own asset's name and
/// speaks it on the DEBUG_CHANNEL, exactly as `kill_shout` does.
fn sip_gate_shout(asset: Uuid, message: &str) -> String {
    format!("Script error: Script {asset} encountered a problem and was stopped: {message}")
}

// ── The bound case ───────────────────────────────────────────────────────────

/// The index of the first case whose band-A media url is past Ferroan's bound, which
/// is the one the pin stored and walked and Ferroan refused, or `None` for a section
/// carrying no url that long.
///
/// The url stays stored once written, so every case after it reads the same 262 bytes
/// and not only the one that wrote it: the first is the divergence and the rest carry
/// it on. That is what makes the index the right key — keying on the bytes alone would
/// name two cases and the section's own `after` lines would then have no first.
fn sip_bound_case(section: &SipSection) -> Option<usize> {
    let band = &section.bands[0];
    let hits: Vec<usize> = section
        .after
        .iter()
        .enumerate()
        .filter(|(_, after)| after.min_x == band.min_x && after.media.len() > SIP_URL_BYTES)
        .map(|(index, _)| index / section.bands.len())
        .collect();
    let first = *hits.first()?;
    let bytes = &section.after[first * section.bands.len()].media;
    for index in hits {
        assert_eq!(
            section.after[index * section.bands.len()].media,
            *bytes,
            "the {} section's recording holds two different urls past the {}-byte bound, and one divergence is the whole of it",
            section.name,
            SIP_URL_BYTES
        );
    }
    Some(first)
}

/// The case before the bound one, whose `after` line is what Ferroan's band holds from
/// the bound case on: the pin stored the whole url there and Ferroan's bound refused
/// it, so the two agree on every case up to it and on nothing after.
fn sip_bound_previous(section: &SipSection) -> Option<&SipAfter> {
    let bound = sip_bound_case(section)?;
    assert!(
        bound > 0,
        "the {} section's bound case is its first, so it has no case before it to compare against",
        section.name
    );
    Some(&section.after[(bound - 1) * section.bands.len()])
}

/// The recorded send the bound case accounts for: the pin's own line for the url past
/// Ferroan's bound, which Ferroan refuses and therefore never sends. Exactly one, and
/// its media url is the bound case's own `after` line's, which ties the two
/// identifications together.
fn sip_bound_witness(section: &SipSection) -> Option<SipSent> {
    let bound = sip_bound_case(section)?;
    let line = &section.after[bound * section.bands.len()];
    let past: Vec<&SipSent> = section
        .sent
        .iter()
        .filter(|sent| sent.media.len() > SIP_URL_BYTES)
        .collect();
    assert!(
        past.len() == 1,
        "the {} section's bound case made {} sends past the bound, not one",
        section.name,
        past.len()
    );
    assert_eq!(
        past[0].media, line.media,
        "the {} section's bound send and its bound case disagree",
        section.name
    );
    Some((*past[0]).clone())
}

// ── The frame-channel drive ──────────────────────────────────────────────────

/// What one section's frame-channel drive produced.
struct SipDriven {
    /// Ferroan's sends, in the order the cases made them.
    sent: Vec<SipSent>,
    /// The nine stored fields of every band after the last case.
    stored: Vec<Vec<(String, String)>>,
    /// The answers' shouts, in order.
    shouts: Vec<HostSay>,
}

/// Drive one section on the frame's request channel, one case at a time, and compare
/// everything a frame answer can reach: the two bands after every case against the
/// recording's `after` lines, the walk's sends, the answers' shouts and the nine
/// stored fields of every band at the end.
fn sip_drive(section: &SipSection) -> SipDriven {
    let (frame, sink) = sip_frame(section);
    let bound = sip_bound_case(section);
    let previous = sip_bound_previous(section);
    let mut sent: Vec<SipSent> = Vec::new();
    let mut shouts: Vec<HostSay> = Vec::new();

    for (index, case) in section.cases.iter().enumerate() {
        let mark = sink.lock().expect("the sink is not poisoned").len();
        for call in &case.calls {
            let answer = sip_answer(&frame, sip_call(section, call));
            match &answer {
                SceneAnswer::Value(SceneValue::Void) => {}
                SceneAnswer::ValueDelayed {
                    value: SceneValue::Void,
                    sleep_ms,
                    shout,
                } => {
                    // All three bodies are `void` and run no `ScriptSleep`
                    // (13727-13754), so a pause here would be another body's and not
                    // this row's.
                    assert_eq!(
                        *sleep_ms, 0,
                        "case {} of {} left a pause, which no body here runs",
                        case.name, section.name
                    );
                    if let Some(text) = shout {
                        shouts.push(HostSay {
                            channel: SIP_DEBUG_CHANNEL,
                            message: text.clone().into_bytes(),
                        });
                    }
                }
                SceneAnswer::Failed(text) => {
                    // Only a gate section refuses, and only by the gate's own thrown
                    // message. This drive posts the call on the frame's channel, so
                    // there is no session for the engine to kill and no shout wrapping
                    // the message in the rezzed asset's name; the message itself is the
                    // pin's stop text exactly, and the rez door's kill shout is where
                    // the wrapping is witnessed.
                    assert!(
                        section.is_gate(),
                        "case {} of {} refused with {text}, and a recording section's calls all reach their body",
                        case.name,
                        section.name
                    );
                    let refused: &str = text;
                    assert_eq!(
                        refused,
                        section.terminated.as_str(),
                        "the {} section's refusal is not the pin's stop text",
                        section.name
                    );
                }
                other => panic!(
                    "case {} of {} answered {other:?}, which no body here answers",
                    case.name, section.name
                ),
            }
        }
        for (agent, bytes) in sip_drain(&sink, mark) {
            sent.push(sip_render_sent(&frame, agent, &bytes));
        }

        if section.is_gate() {
            // The gate refused before any write, so neither band moved and both hold
            // what their `parcel` line installed.
            for each in &section.bands {
                let got = sip_read_band(&frame, &sink, section, each);
                assert_eq!(
                    sip_field_value(&got, "music-url"),
                    sip_hex(&each.music_url),
                    "the {} section's gate let a music url through to band {}",
                    section.name,
                    each.id
                );
                assert_eq!(
                    sip_field_value(&got, "media-url"),
                    sip_hex(&each.media_url),
                    "the {} section's gate let a media url through to band {}",
                    section.name,
                    each.id
                );
            }
            continue;
        }

        // The two bands after the case, against the recording's `after` lines.
        for (band_index, each) in section.bands.iter().enumerate() {
            let got = sip_read_band(&frame, &sink, section, each);
            let recorded = &section.after[index * section.bands.len() + band_index];
            assert_eq!(recorded.case, case.name);
            assert_eq!(recorded.min_x, each.min_x);
            assert_eq!(recorded.max_x, each.max_x);
            if band_index == 0 && bound.is_some_and(|first| index >= first) {
                // The divergence, and both halves of it. The pin stored and walked the
                // whole url and every case after it reads that url back; Ferroan's
                // bound refused it, so Ferroan's band holds what the case before the
                // bound one left, and the recording's own line is the counter-witness
                // that the pin has no bound here.
                let previous = previous.expect("a bound case has a case before it");
                assert_eq!(
                    sip_field_value(&got, "music-url"),
                    sip_hex(&previous.music),
                    "the bound case moved the music url, which it does not write"
                );
                assert_eq!(
                    sip_field_value(&got, "media-url"),
                    sip_hex(&previous.media),
                    "the bound case wrote a media url past the {}-byte bound",
                    SIP_URL_BYTES
                );
                assert!(
                    recorded.media.len() > SIP_URL_BYTES,
                    "the {} section's recording carries {} bytes for case {}, which is not past the {}-byte bound",
                    section.name,
                    recorded.media.len(),
                    recorded.case,
                    SIP_URL_BYTES
                );
            } else {
                assert_eq!(
                    sip_field_value(&got, "music-url"),
                    sip_hex(&recorded.music),
                    "the {} section's band {} holds a different music url after case {}",
                    section.name,
                    each.id,
                    case.name
                );
                assert_eq!(
                    sip_field_value(&got, "media-url"),
                    sip_hex(&recorded.media),
                    "the {} section's band {} holds a different media url after case {}",
                    section.name,
                    each.id,
                    case.name
                );
            }
        }
    }

    // The nine stored fields of every band, after the last case.
    let mut stored: Vec<Vec<(String, String)>> = Vec::new();
    for (band_index, each) in section.bands.iter().enumerate() {
        let got = sip_read_band(&frame, &sink, section, each);
        sip_stored_matches(
            &format!(
                "the {} section's band {} after the drive",
                section.name, each.id
            ),
            &sip_expected_stored(section, band_index),
            &got,
        );
        stored.push(got);
    }

    SipDriven {
        sent,
        stored,
        shouts,
    }
}

/// Ferroan's sends compared against the recording's in order, the bound case's line
/// set aside, and the pin's `UpdateLandObject` count against the two counts Ferroan's
/// bound makes of them.
fn sip_compare_sent(what: &str, section: &SipSection, driven: &SipDriven) {
    let witness = sip_bound_witness(section);
    let recorded: Vec<&SipSent> = section
        .sent
        .iter()
        .filter(|sent| !sent.matches(witness.as_ref()))
        .collect();
    assert_eq!(
        driven.sent.len(),
        recorded.len(),
        "{what}: Ferroan made {} sends and the recording holds {} beside its bound case's",
        driven.sent.len(),
        recorded.len()
    );
    for (index, want) in recorded.iter().enumerate() {
        assert_eq!(
            driven.sent[index], **want,
            "{what}: send {index} is not the pin's, whose own line is {want:?}"
        );
    }
    // The divergence, stated positively in both directions: the pin made the bound
    // case's send and walked its 262 bytes, and Ferroan's bound refused it, so Ferroan
    // sent nothing past the bound and the recording holds exactly the one line the pin
    // made.
    for line in &driven.sent {
        assert!(
            line.media.len() <= SIP_URL_BYTES,
            "{what}: Ferroan sent {} bytes past the {}-byte bound, which the pin's own line is not the witness of",
            line.media.len(),
            SIP_URL_BYTES
        );
    }
    if let Some(witness) = &witness {
        assert!(
            witness.media.len() > SIP_URL_BYTES,
            "{what}: the recording's bound send carries {} bytes, which is not past the bound",
            witness.media.len()
        );
    }
    // The pin raised one update per send and Ferroan's walk ran on every write the
    // pin's did but the bound one, so its count is the pin's minus that line.
    assert_eq!(
        section.updates.len(),
        recorded.len() + usize::from(witness.is_some()),
        "{what}: the pin raised {} updates and made {} sends, one of them the bound case's; Ferroan made {}",
        section.updates.len(),
        section.sent.len(),
        driven.sent.len()
    );
}

// ── The rez door ─────────────────────────────────────────────────────────────

/// What one section's rez door produced.
struct SipRezzed {
    /// Every say the engine handed over, in order.
    says: Vec<HostSay>,
    /// The kill's message, when the gate stopped the script.
    killed: Option<String>,
    /// The start's refusal, which is what a gate stop answers as.
    refused: Option<String>,
    finished: bool,
    says_truncated: bool,
    /// The run state the thread holds for the session, `None` when the kill retired
    /// it — which is the pin's `Killed` and not a state of it.
    run_state: Option<String>,
    sent: Vec<SipSent>,
    stored: Vec<Vec<(String, String)>>,
}

/// Drive one section through [`TerrainFrame::start_rez_script`], the door the
/// agent-inventory rez runs (`InventoryAccessModule.cs` 1114): the generated binding
/// arm, the shim, the bridge, the frame, the dispatch arm, the body, the stored
/// parcel and the walk — the whole path a rezzed script's call takes, and the one the
/// frame-channel drive does not reach.
///
/// The start parameter is 0, which is what that door passes, and `parcel_allows` is
/// read off the band the part stands in rather than typed: the pin's
/// `PhloxEngine.ParcelAllowsScripts` answers from the parcel's own flags, and every
/// band of this recording carries `AllowOtherScripts` (0x2), so a band that did not
/// would pause the script here instead of running it.
fn sip_rez(section: &SipSection) -> SipRezzed {
    let (frame, sink) = sip_frame(section);
    let (source, _, label) = section.source();
    assert_eq!(
        sip_sha256(source.as_bytes()),
        section.script,
        "the {} section is not the recording of {label}",
        section.name
    );
    let item = RegionScriptItem {
        item_id: section.item(),
        part_id: Uuid::from_u128(SIP_PART),
        asset_id: section.asset(),
    };
    let allows = section.part_band().flags & crate::parcels::edit::flags::ALLOW_OTHER_SCRIPTS != 0;
    let (tx, rx) = mpsc::channel();
    let notes: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_rez_script(item, source.as_bytes(), allows, notes, shipped_layout(), 0)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the start answered");
    let (finished, says_truncated, refused, started_says) = match &outcome {
        RegionScriptOutcome::Started {
            finished,
            says_truncated,
            says,
            ..
        } => (*finished, *says_truncated, None, Some(says.clone())),
        // A gate section's start: the refusal is the pin's stop text, and the engine's
        // kill — its shout and the kill itself — reaches the sink and carries no says
        // of its own, so there is nothing for the cross-check below to compare.
        RegionScriptOutcome::Refused(text) => (false, false, Some(text.clone()), None),
        other => panic!("the {} section did not start: {other:?}", section.name),
    };

    // The sink's notes, drained until they stop: the kill's shout and the kill itself
    // are pushed to the sink before the start answers, and a start the work bound
    // leaves unfinished is driven on by the scheduler's own loop, so the window is
    // short after the first note and the total is bounded. The wait ends whether or
    // not the script does.
    let mut says: Vec<HostSay> = Vec::new();
    let mut killed: Option<String> = None;
    let mut wait = SIP_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        wait = Duration::from_millis(250);
        match note {
            RegionNote::Says(batch) => says.extend(batch),
            RegionNote::Killed { message } => killed = Some(message),
            RegionNote::Fault(text) => {
                panic!("the {} section's start faulted: {text}", section.name)
            }
            RegionNote::Ran(_) => {}
        }
    }
    if let Some(started) = &started_says {
        assert_eq!(
            says, *started,
            "the {} section's sink and its start disagree on the says",
            section.name
        );
    }

    // The walk's sends, taken before the band reads so the reads' own elements cannot
    // mix into them. `sip_frame` cleared the sink after the logins, so what it holds
    // here is this run's alone.
    let mut sent: Vec<SipSent> = Vec::new();
    for (agent, bytes) in sip_drain(&sink, 0) {
        sent.push(sip_render_sent(&frame, agent, &bytes));
    }

    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the frame's worker started no script thread");
    let run_state = thread
        .session_state(section.item())
        .expect("the session reads")
        .map(|state| state.runstate.name().to_owned());

    let mut stored: Vec<Vec<(String, String)>> = Vec::new();
    for each in &section.bands {
        stored.push(sip_read_band(&frame, &sink, section, each));
    }

    SipRezzed {
        says,
        killed,
        refused,
        finished,
        says_truncated,
        run_state,
        sent,
        stored,
    }
}

// ── The tests ────────────────────────────────────────────────────────────────

/// The recording is the pin's, its ties hold and it tells the row's behaviours apart:
/// the two setters' three arms over both fields, the upper-case text the pin stores
/// verbatim, the 262-byte url the pin stores and sends whole, the SIP case's two
/// refusals, the two gate stances, the walk's scope and the absence of an owner test
/// on either setter.
#[test]
fn the_recording_is_the_pins_and_its_ties_hold() {
    let recording = sip_recording();

    let owner = recording.section("owner");
    assert!(owner.ossl.is_empty(), "the owner section states a gate key");
    assert_eq!(owner.cases.len(), 9, "the owner section holds nine cases");
    assert_eq!(
        owner.updates.len(),
        6,
        "the owner section raised six updates"
    );
    assert_eq!(owner.sent.len(), 6, "the owner section made six sends");
    // The three refusals and the SIP case send nothing, so the six sends are the six
    // cases that reached the store.
    assert_eq!(
        String::from_utf8_lossy(&owner.shouts()[0].message),
        "Script error: osSetParcelSIPAddress: No voice module enabled for this land",
        "the owner section's SIP case is not the voice-module refusal"
    );
    // The three arms of the two setters, over both fields: the accepted text, the
    // text the absolute-`Uri` constructor refuses, and the blank the blank test
    // clears. A refused case leaves the value the case before it stored, which is
    // what tells "the constructor threw and returned before the assignment" apart
    // from "the field was cleared" — and the upper-case case is the pin storing the
    // text verbatim, which is what a lowering port would not do.
    let arms = [
        ("owner-music-accepted", "http://oracle.invalid/q521-music"),
        ("owner-music-refused", "http://oracle.invalid/q521-music"),
        ("owner-music-upper", "HTTP://ORACLE.INVALID/UPPER"),
        ("owner-music-blank", ""),
        (
            "owner-media-accepted",
            "https://oracle.invalid:8443/stream?a=1#b",
        ),
        (
            "owner-media-refused",
            "https://oracle.invalid:8443/stream?a=1#b",
        ),
        ("owner-media-blank", ""),
    ];
    for (name, want) in arms {
        let line = owner
            .after
            .iter()
            .find(|after| after.case == name && after.min_x == owner.bands[0].min_x)
            .unwrap_or_else(|| panic!("the owner section holds no after line for {name}"));
        let stored = String::from_utf8_lossy(if name.starts_with("owner-music") {
            &line.music
        } else {
            &line.media
        })
        .into_owned();
        assert_eq!(stored, want, "the {} case is not the arm it names", name);
    }

    // A case moves only the field it writes: the other one holds exactly what the case
    // before it left. That is what makes the two setters' fields tellable apart inside
    // one section and not only at its foot, and it is the property a port that
    // crossed the two fields, or that cleared the band rather than the field, would
    // break.
    for (index, case) in owner.cases.iter().enumerate() {
        if index == 0 {
            continue;
        }
        let here = &owner.after[index * owner.bands.len()];
        let before = &owner.after[(index - 1) * owner.bands.len()];
        let writes_music = case
            .calls
            .iter()
            .any(|call| call.func == "osSetParcelMusicURL");
        let writes_media = case
            .calls
            .iter()
            .any(|call| call.func == "osSetParcelMediaURL");
        if writes_music {
            assert_eq!(
                here.media, before.media,
                "the {} case moved the media url, which it does not write",
                case.name
            );
        }
        if writes_media {
            assert_eq!(
                here.music, before.music,
                "the {} case moved the music url, which it does not write",
                case.name
            );
        }
        if !writes_music && !writes_media {
            assert_eq!(
                (here.music.clone(), here.media.clone()),
                (before.music.clone(), before.media.clone()),
                "the {} case moved a url neither of its calls writes",
                case.name
            );
        }
    }
    // The bound case's url is the one past Ferroan's bound, and the pin stored and
    // sent it whole.
    let bound = owner
        .after
        .iter()
        .find(|after| after.case == "owner-media-long" && after.min_x == owner.bands[0].min_x)
        .expect("the owner section holds no bound case");
    assert_eq!(
        bound.media.len(),
        262,
        "the bound case carries {} bytes, not the pin's 262",
        bound.media.len()
    );
    assert!(
        bound.media.len() > SIP_URL_BYTES,
        "the bound case is not past the {}-byte bound",
        SIP_URL_BYTES
    );
    assert_eq!(
        owner.stored_value(0, "media-url"),
        sip_hex(&bound.media),
        "the owner section's first band does not end holding the bound url the pin stored"
    );

    let other = recording.section("other-owner");
    assert_eq!(
        other.cases.len(),
        3,
        "the other-owner section holds three cases"
    );
    assert_eq!(
        other.sent.len(),
        2,
        "the other-owner section made two sends"
    );
    assert_eq!(
        other.updates.len(),
        2,
        "the other-owner section raised two updates"
    );
    assert_eq!(
        String::from_utf8_lossy(&other.shouts()[0].message),
        "Script error: osSetParcelSIPAddress: Sorry, you need to own the land to use this function",
        "the other-owner section's SIP case is not the owner refusal"
    );
    // The part stands on the band it does not own, and both setters write that band
    // anyway: the two sends carry that band's global id and the part's owner is the
    // first band's. That is the recording's witness that neither setter carries an
    // owner test, and the walk's scope is the second agent's absence.
    assert_ne!(
        other.part_owner(),
        other.part_band().owner,
        "the other-owner section's part owns the band it stands in, so its witness is not there"
    );
    for sent in &other.sent {
        assert_eq!(sent.parcel, other.part_band().id);
        assert_eq!(sent.agent, other.walker());
    }
    assert_ne!(
        other.walker(),
        other.agents[0].0,
        "the other-owner section's walk reaches the first agent, so its scope is not witnessed"
    );

    for name in ["gate-master-off", "gate-function-off"] {
        let section = recording.section(name);
        assert!(section.is_gate(), "{name} is not a gate section");
        assert_eq!(section.cases.len(), 1, "{name} holds more than one case");
        assert_eq!(section.state, "Killed", "{name} is not stopped");
    }
    assert_eq!(
        recording.section("gate-master-off").ossl[0],
        ("AllowOSFunctions".to_owned(), "false".to_owned())
    );
    assert_eq!(
        recording.section("gate-function-off").ossl[0],
        ("Allow_osSetParcelSIPAddress".to_owned(), "false".to_owned())
    );
    assert_eq!(
        recording.section("gate-master-off").terminated,
        "OSSL Permission Error: All unsafe OSSL funtions disabled",
        "the master switch's text is not the pin's, typo and all"
    );
    assert_eq!(
        recording.section("gate-function-off").terminated,
        "OSSL Permission Error: osSetParcelSIPAddress disabled in region configuration",
        "the per-function text is not the pin's"
    );
}

/// The `owner` section on the frame's request channel: the two bands after every one
/// of its nine cases, the walk's sends, its one shout and the nine stored fields of
/// both bands at the end — and the bound case's divergence on both sides.
#[test]
fn the_owner_section_replays_on_the_frame_channel() {
    // This section drives the recording's own 262-byte refusal and so moves
    // `parcel.script-url-bytes`'s counter, which the bound test reads across the
    // crate's lock; without it here the two could run together and that test read
    // this section's report as its own.
    let _limits = crate::parcels::limits_lock();
    let recording = sip_recording();
    let section = recording.section("owner");
    let driven = sip_drive(section);
    sip_compare_sent("the owner section", section, &driven);
    assert_eq!(
        driven.shouts,
        section
            .says
            .iter()
            .filter(|say| say.channel == SIP_DEBUG_CHANNEL)
            .cloned()
            .collect::<Vec<_>>(),
        "the owner section's shouts are not the pin's"
    );
    // The bound case's own send, which Ferroan refused: the recording holds it, and
    // Ferroan's list does not, which is the whole of the divergence and the reason
    // `sip_compare_sent` sets that one line aside rather than comparing it.
    let witness = sip_bound_witness(section).expect("the owner section carries a bound case");
    assert_eq!(
        witness.media.len(),
        262,
        "the pin's bound send carries {} bytes, not the 262 the script wrote",
        witness.media.len()
    );
    assert!(
        !driven.sent.contains(&witness),
        "Ferroan made the bound case's send, so its bound refused nothing"
    );
    // Band A ends on the two fields the row writes with the two empties the cases left
    // it: the blank music case emptied the music url and no later case refilled it, and
    // the bound case wrote nothing to the media url. The pin's band ends on the 262
    // bytes instead, which is the divergence and not a difference in the replay.
    assert!(
        sip_field_value(&driven.stored[0], "music-url").is_empty(),
        "the owner section's band A ends holding a music url no case emptied"
    );
    assert!(
        sip_field_value(&driven.stored[0], "media-url").is_empty(),
        "the owner section's band A ends holding a media url the bound case wrote past the bound"
    );
    assert_ne!(
        sip_field_value(&driven.stored[0], "media-url"),
        section.stored_value(0, "media-url"),
        "the owner section's band A ends where the pin's does, so the bound is not witnessed"
    );
}

/// The `other-owner` section: a part on land it does not own writes that land anyway,
/// which is the recording's witness that neither setter carries an owner test, and
/// the SIP case refuses with the pin's own text and the walk reaches only the agent
/// over the band the part stands in.
#[test]
fn the_other_owner_section_replays_on_the_frame_channel() {
    let recording = sip_recording();
    let section = recording.section("other-owner");
    let driven = sip_drive(section);
    sip_compare_sent("the other-owner section", section, &driven);
    assert_eq!(
        driven.shouts.len(),
        1,
        "the other-owner section shouted {} times, not once",
        driven.shouts.len()
    );
    assert_eq!(
        String::from_utf8_lossy(&driven.shouts[0].message),
        String::from_utf8_lossy(&section.shouts()[0].message),
        "the other-owner section's refusal is not the pin's"
    );
    for sent in &driven.sent {
        assert_eq!(sent.agent, section.walker());
        assert_eq!(sent.parcel, section.part_band().id);
    }
    // The band the part does not own holds exactly what it started with, which is the
    // other half of the scope witness: a walk that sent to every presence would have
    // moved it too.
    assert_eq!(
        sip_field_value(&driven.stored[0], "music-url"),
        sip_hex(&section.bands[0].music_url),
        "the other-owner section moved a band its part does not stand in"
    );
}

/// The two gate sections on the frame's request channel: the gate refuses before any
/// write, the refusal carries the message the pin's kill shout wraps, and neither
/// band moves.
#[test]
fn the_gate_sections_replay_on_the_frame_channel() {
    let recording = sip_recording();
    for name in ["gate-master-off", "gate-function-off"] {
        let section = recording.section(name);
        let driven = sip_drive(section);
        sip_compare_sent(&format!("the {name} section"), section, &driven);
        // No shout on this drive, and the absence is the fact: the frame answers the
        // gate's thrown message and there is no session for an engine to kill, so the
        // recording's one shout — the engine's wrapping — is the rez door's to compare
        // and not this one's.
        assert!(
            driven.shouts.is_empty(),
            "{name} shouted {} times on a channel with no session to kill",
            driven.shouts.len()
        );
        for (band_index, each) in section.bands.iter().enumerate() {
            assert_eq!(
                sip_field_value(&driven.stored[band_index], "music-url"),
                sip_hex(&each.music_url),
                "{name} let a music url through to band {}",
                each.id
            );
            assert_eq!(
                sip_field_value(&driven.stored[band_index], "media-url"),
                sip_hex(&each.media_url),
                "{name} let a media url through to band {}",
                each.id
            );
        }
    }
}

/// The `owner` section through the rez door: every say the engine handed over in
/// order — the nine labels and the shout's place between the eighth and the ninth,
/// which is the shim speaking the shout and then pushing the value — the run state the
/// recording's `status` line reads, the stored fields and the sends the frame-channel
/// drive compared.
#[test]
fn the_owner_section_runs_through_the_rez_door() {
    // The same counter and the same reason as the frame-channel drive above: the
    // rezzed owner script runs the recording's 262-byte case and refuses it.
    let _limits = crate::parcels::limits_lock();
    let recording = sip_recording();
    let section = recording.section("owner");
    let rezzed = sip_rez(section);
    assert!(
        rezzed.refused.is_none(),
        "the owner section's start was refused: {:?}",
        rezzed.refused
    );
    assert_eq!(
        rezzed.says,
        section.says,
        "the owner section's says are not the pin's, which they should be in full: the door ran {} of {}",
        rezzed.says.len(),
        section.says.len()
    );
    assert!(
        rezzed.killed.is_none(),
        "the owner section's script was killed: {:?}",
        rezzed.killed
    );
    assert!(
        rezzed.finished,
        "the rez door's start did not run to its end, so the says above are a prefix"
    );
    assert!(
        !rezzed.says_truncated,
        "the rez door's says were truncated, so the compare above is not the whole"
    );
    assert_eq!(
        rezzed.run_state.as_deref(),
        Some("Waiting"),
        "the owner section's script did not end where the pin's did"
    );
    for (band_index, each) in section.bands.iter().enumerate() {
        sip_stored_matches(
            &format!("the owner section's band {} after the rez door", each.id),
            &sip_expected_stored(section, band_index),
            &rezzed.stored[band_index],
        );
    }
    let witness = sip_bound_witness(section);
    let recorded: Vec<&SipSent> = section
        .sent
        .iter()
        .filter(|sent| !sent.matches(witness.as_ref()))
        .collect();
    assert_eq!(
        rezzed.sent.len(),
        recorded.len(),
        "the rez door made {} sends and the recording holds {} beside the bound case's",
        rezzed.sent.len(),
        recorded.len()
    );
    for (index, want) in recorded.iter().enumerate() {
        assert_eq!(
            rezzed.sent[index], **want,
            "the rez door's send {index} is not the pin's"
        );
    }
}

/// Both gate sections through the rez door: the kill shout names the asset that
/// section pinned and wraps the stop text that section's own status carries, the start
/// answers that text as its refusal, the session is gone — which is the pin's `Killed`
/// — and no write, walk or send followed.
///
/// Two sections and not one, because the two stances carry two different stop texts
/// and a port that wrapped either in the other's words would pass a single section:
/// the master switch's is the pin's misspelled "funtions" line and the
/// per-function's names the function. The frame-channel gate test compares the
/// messages the frame answers with and asserts the absence of a shout, which is the
/// other half of the same fact.
#[test]
fn the_two_gate_sections_are_killed_through_the_rez_door() {
    let recording = sip_recording();
    for name in ["gate-master-off", "gate-function-off"] {
        let section = recording.section(name);
        let rezzed = sip_rez(section);
        // The kill shout recomposed from the two recorded lines it is built from: the
        // asset this section pinned and the stop text its own status carries. The
        // recording test ties each half to its line; this ties the two halves back
        // together, which is the engine's wrapping and not the gate's own words.
        assert_eq!(
            rezzed.says,
            vec![HostSay {
                channel: SIP_DEBUG_CHANNEL,
                message: sip_gate_shout(section.asset(), &section.terminated).into_bytes(),
            }],
            "the {name} gate's kill shout is not the pin's"
        );
        assert_eq!(
            rezzed.says, section.says,
            "the {name} gate's shout is not the recording's"
        );
        assert_eq!(
            rezzed.killed.as_deref(),
            Some(section.terminated.as_str()),
            "the {name} gate's kill and the pin's status disagree"
        );
        assert_eq!(
            rezzed.refused.as_deref(),
            Some(section.terminated.as_str()),
            "the {name} gate's refusal is not the pin's stop"
        );
        assert_eq!(
            rezzed.run_state, None,
            "a killed script keeps its session, which the pin's kill does not"
        );
        assert!(
            rezzed.sent.is_empty(),
            "the {name} gate let {} sends through",
            rezzed.sent.len()
        );
        for (band_index, each) in section.bands.iter().enumerate() {
            assert_eq!(
                sip_field_value(&rezzed.stored[band_index], "music-url"),
                sip_hex(&each.music_url),
                "the {name} gate moved a music url on band {}",
                each.id
            );
            assert_eq!(
                sip_field_value(&rezzed.stored[band_index], "media-url"),
                sip_hex(&each.media_url),
                "the {name} gate moved a media url on band {}",
                each.id
            );
        }
    }
}

/// The `parcel.script-url-bytes` bound at its own edge, which the recording's one
/// 262-byte case cannot give: 255 bytes are stored and walked, 256 are refused with no
/// write and no walk, and the pin's counter-witness is the recording's own line, which
/// stores and sends all 262, and the readout each end leaves in `ferroan-diag` is
/// read back across the crate's lock.
#[test]
fn the_script_url_bound_refuses_at_256_bytes() {
    let recording = sip_recording();
    let section = recording.section("owner");
    let counter_witness =
        sip_bound_witness(section).expect("the recording carries no url past the bound");
    assert_eq!(
        counter_witness.media.len(),
        262,
        "the pin's url is not the 262 bytes the recording carries"
    );

    // The bound's readout is part of the bound. `docs/limits/` promises a limit hit
    // always leaves one, and a report no test reads is a report a port can drop
    // without anything moving, so the counter is read across the crate's lock and
    // compared at both ends of the loop: inside the bound nothing reports, and past
    // it the refusal reports the id exactly once.
    let _limits = crate::parcels::limits_lock();
    let hits = || crate::parcels::limit_hits(ferroan_diag::PARCEL_SCRIPT_URL_BYTES, "refuse");
    let before = hits();

    for (length, stored) in [(SIP_URL_BYTES, true), (SIP_URL_BYTES + 1, false)] {
        let (frame, sink) = sip_frame(section);
        let band = section.part_band();
        let mut tail = String::new();
        while tail.len() + SIP_URL_PREFIX.len() < length {
            tail.push('a');
        }
        let url = format!("{SIP_URL_PREFIX}{tail}");
        assert_eq!(
            url.len(),
            length,
            "the probe url is {} bytes, not {length}",
            url.len()
        );
        let mark = sink.lock().expect("the sink is not poisoned").len();
        let answer = sip_answer(
            &frame,
            sip_build_call(section, "osSetParcelMediaURL", url.as_bytes()),
        );
        assert!(
            matches!(answer, SceneAnswer::Value(SceneValue::Void)),
            "a {length}-byte url answered {answer:?}"
        );
        let sends = sip_drain(&sink, mark);
        let got = sip_read_band(&frame, &sink, section, band);
        if stored {
            assert_eq!(
                sip_field_value(&got, "media-url"),
                sip_hex(url.as_bytes()),
                "a {length}-byte url, which is inside the bound, was not stored"
            );
            assert_eq!(
                sends.len(),
                1,
                "a {length}-byte url made {} sends, and the walk runs on a stored write",
                sends.len()
            );
            assert_eq!(
                hits(),
                before,
                "a {length}-byte url is inside the bound and must not report"
            );
        } else {
            assert_eq!(
                sip_field_value(&got, "media-url"),
                sip_hex(&band.media_url),
                "a {length}-byte url, which is past the bound, was stored"
            );
            assert!(
                sends.is_empty(),
                "a {}-byte url made {} sends, and the bound's refusal walks nobody",
                length,
                sends.len()
            );
            assert_eq!(
                hits() - before,
                1,
                "a {length}-byte url is past the bound and the refusal reports the id once"
            );
        }
    }
}

// ── The bound's place in the order ───────────────────────────────────────────

/// The bound runs **before** the absolute-`Uri` constructor and not after it,
/// which the recording cannot witness: its one over-bound case is a valid
/// absolute URI, so both orders refuse it at the store and neither logs. This is
/// the text the two orders disagree on — past the bound *and* not an absolute
/// URI — and what they disagree about is the report.
///
/// On the pin the text is nothing special. `new Uri(text, UriKind.Absolute)`
/// (2030 / 2055) throws `UriFormatException` on a text with no scheme, the
/// `catch` logs and returns at 2033-2036 / 2058-2061, and no length is measured
/// because the pin measures none. `parcel.script-url-bytes` is Ferroan's
/// addition, and where it sits decides what an over-bound text costs. Measured
/// first, the refusal is the first work the text gets: nothing copies it and no
/// log line formats it. Measured after the constructor,
/// `ferroan_llsd::absolute_uri_accepts` has already made a UTF-16 copy of the
/// whole text and walked all of it before the bound refuses the length, and the
/// `log::warn!` on the constructor's refusal has formatted every byte of it into
/// one line — the bound would guard the store and no work at all, which is not
/// what a bound on a text with no length of its own is for.
///
/// The counter is the one thing the two orders do differently that a test can
/// read, so it is what this reads: the refusal reports the id once, and the
/// log-only order reports nothing. A text of nothing but `a` is the cheapest
/// text past the bound that is also not an absolute URI, and that premise is
/// asserted rather than assumed, so a constructor which started accepting it
/// would fail here instead of quietly witnessing the order the recording
/// already witnesses.
#[test]
fn the_bound_refuses_before_the_uri_constructor_sees_the_text() {
    let recording = sip_recording();
    let section = recording.section("owner");
    let band = section.part_band();

    let url = "a".repeat(SIP_URL_BYTES + 1);
    assert_eq!(
        url.len(),
        SIP_URL_BYTES + 1,
        "the probe text is not past the bound"
    );
    assert!(
        !ferroan_llsd::absolute_uri_accepts(&url),
        "the probe text is an absolute URI, so this test would witness the order the recording already witnesses"
    );

    let _limits = crate::parcels::limits_lock();
    let hits = || crate::parcels::limit_hits(ferroan_diag::PARCEL_SCRIPT_URL_BYTES, "refuse");
    let before = hits();

    let (frame, sink) = sip_frame(section);
    let mark = sink.lock().expect("the sink is not poisoned").len();
    let answer = sip_answer(
        &frame,
        sip_build_call(section, "osSetParcelMediaURL", url.as_bytes()),
    );
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "a past-the-bound text with no scheme answered {answer:?}"
    );
    let sends = sip_drain(&sink, mark);
    let got = sip_read_band(&frame, &sink, section, band);
    assert_eq!(
        sip_field_value(&got, "media-url"),
        sip_hex(&band.media_url),
        "a past-the-bound text with no scheme was stored"
    );
    assert!(
        sends.is_empty(),
        "a past-the-bound text with no scheme made {} sends, and a refusal walks nobody",
        sends.len()
    );
    assert_eq!(
        hits() - before,
        1,
        "a past-the-bound text with no scheme reported {} times. The bound runs \
         before the constructor and reports the id once; an order that runs the \
         constructor first reaches the log-only arm and reports nothing, which is \
         the whole of the difference between them.",
        hits() - before
    );
}

// ── The blank arm's own table ────────────────────────────────────────────────

/// The blank arm on the three inputs the recording does not carry, which is the
/// only place the measured `Char.IsWhiteSpace` table changes what the frame does.
///
/// The recording's two blank cases are `osSetParcelMusicURL("   ")` and
/// `osSetParcelMediaURL("")` (cases lines 4 and 7), so the music arm is witnessed
/// on a text of nothing but spaces and the media arm on the empty text — where
/// `LandData.MediaURL = String.Empty` (2025) and `= url` (2031) are the same
/// value, and a port that stored the argument without ever testing it would record
/// the same line. The first case here drives the media arm on `"   "`, which is the
/// input that tells the two arms apart.
///
/// The second is U+0085, the only control character in the measured table past the
/// ASCII five, which .NET answers whitespace for and Rust's `char::is_whitespace`
/// agrees with. The runtime is 10.0.15, what the pin's `net10.0` target resolves to
/// here; this host holds 10.0.14 beside it and a probe run against each prints the
/// same twenty-five code units. U+0085 is blank, so it empties the field and still
/// walks.
///
/// The third is the measurement made behavioural, and it is the one that would
/// catch a table that counted U+001C to U+001F, the four control characters a
/// reader may expect to be whitespace and which neither runtime this host holds
/// counts: on the pin a text of U+001C is therefore **not** blank, it reaches
/// `new Uri(url, UriKind.Absolute)` (2030 / 2055), the constructor throws
/// `UriFormatException` on a text with no scheme — measured, not assumed, on the
/// same runtime — and the `catch` at 2033 returns before the write at 2039 and the
/// walk at 2040. A port that substituted a twenty-nine-code-unit table would empty
/// the field here and send.
#[test]
fn the_blank_arm_turns_on_the_measured_table_and_not_on_the_argument() {
    let recording = sip_recording();
    let section = recording.section("owner");
    let band = section.part_band();
    assert!(
        !band.music_url.is_empty() && !band.media_url.is_empty(),
        "the owner section's band starts holding an empty url, so a refusal would read as a blank"
    );

    // The function, the stored field it writes, the text, the bytes the field holds
    // before the case, and whether the pin's blank arm runs on that text.
    let cases: [(&str, &str, &str, &[u8], bool); 3] = [
        (
            "osSetParcelMediaURL",
            "media-url",
            "   ",
            &band.media_url,
            true,
        ),
        (
            "osSetParcelMusicURL",
            "music-url",
            "\u{85}",
            &band.music_url,
            true,
        ),
        (
            "osSetParcelMediaURL",
            "media-url",
            "\u{1c}",
            &band.media_url,
            false,
        ),
    ];
    for (function, field, text, before, blank) in cases {
        let (frame, sink) = sip_frame(section);
        let mark = sink.lock().expect("the sink is not poisoned").len();
        let answer = sip_answer(&frame, sip_build_call(section, function, text.as_bytes()));
        assert!(
            matches!(answer, SceneAnswer::Value(SceneValue::Void)),
            "{function}({text:?}) answered {answer:?}, and no arm of it shouts or throws"
        );
        let sends = sip_drain(&sink, mark);
        let got = sip_read_band(&frame, &sink, section, band);
        if blank {
            assert_eq!(
                sip_field_value(&got, field),
                String::new(),
                "{function}({text:?}) is blank on the pin and left the {field} holding text"
            );
            assert_eq!(
                sends.len(),
                1,
                "{function}({text:?}) made {} sends, and the blank arm empties the field and still walks",
                sends.len()
            );
        } else {
            assert_eq!(
                sip_field_value(&got, field),
                sip_hex(before),
                "{function}({text:?}) is not blank on the pin and its Uri threw, so the {field} was left alone"
            );
            assert!(
                sends.is_empty(),
                "{} made {} sends, and the pin's catch returns before the walk",
                function,
                sends.len()
            );
        }
    }
}

// ── The land store the two setters queue ─────────────────────────────────────

/// The pin's `UpdateLandObject` (2039 / 2064) raises the store through the event
/// chain — `TriggerLandObjectUpdated` (`LandManagementModule.cs` 274) into
/// `TriggerLandObjectAdded` (`EventManager.cs` 2059) into
/// `simDataService.StoreLandObject` (`Scene.cs` 953) — so an accepted URL is on
/// the land row and not only in the map, and the next region start reads it
/// back. This drives both arms that store on a frame with **no viewer at all**:
/// the walk sends nothing and no send is read, and the witnesses are the queued
/// job's own parcel id and its two urls, taken off the frame's backup inbox —
/// the channel the region task takes — one job per write and nothing else on it.
///
/// The two refusal arms queue nothing, and that is witnessed beside this rather
/// than in it: a refusal returns before [`Scene::land_set_parcel_url`]'s store,
/// so no job reaches the channel — the bound test reads the counter that
/// refusal leaves, and the drive's own count below reads the channel it would
/// have filled.
#[test]
fn the_setters_queue_the_land_store_with_no_viewer_present() {
    let recording = sip_recording();
    let section = recording.section("owner");
    let band = section.part_band();
    let frame = sip_bare_frame(section);
    let mut backup = frame
        .take_backup_inbox()
        .expect("the backup inbox is the region task's to take once");

    // A successful set: the media url written, and the music url left where the
    // band started — the pin's `UpdateLandObject` carries the whole land object
    // beside the field the setter wrote.
    let url = "http://oracle.invalid/q521-store";
    let answer = sip_answer(
        &frame,
        sip_build_call(section, "osSetParcelMediaURL", url.as_bytes()),
    );
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "the set answered {answer:?}"
    );
    let job = backup
        .try_recv()
        .expect("the set queued no land store on the backup channel");
    let land = job.land.expect("the queued job carries no land store");
    assert!(
        job.removals.is_empty() && !job.finish,
        "the set's job carries removals or a finish flag, and a setter stores one parcel"
    );
    assert_eq!(
        land.parcel.id, band.id,
        "the queued row is another parcel's, so the setter queued a band the part does not stand in"
    );
    assert_eq!(
        land.parcel.media_url, url,
        "the queued row does not carry the url the set wrote, which is the row the review asked for"
    );
    assert_eq!(
        land.parcel.music_url.as_ref(),
        std::str::from_utf8(&band.music_url).expect("the band's music url is not text"),
        "the queued row moved the music url, which the media set does not write"
    );

    // A blank clear: the music field empties, the row still queues, and the
    // media url the set above left is still on it — the pin's blank arm stores
    // the whole land object too (2050 then 2039).
    let answer = sip_answer(&frame, sip_build_call(section, "osSetParcelMusicURL", b"   "));
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "the clear answered {answer:?}"
    );
    let job = backup
        .try_recv()
        .expect("the clear queued no land store on the backup channel");
    let land = job.land.expect("the queued job carries no land store");
    assert_eq!(
        land.parcel.id, band.id,
        "the clear's queued row is another parcel's"
    );
    assert_eq!(
        land.parcel.music_url.as_ref(),
        "",
        "the clear did not empty the queued row's music url, so a restart reads the old one back"
    );
    assert_eq!(
        land.parcel.media_url, url,
        "the clear moved the media url the set above left"
    );

    // One job per write and nothing else on the channel: the viewer-less build
    // queues no store and the walk that reached nobody queues none.
    assert!(
        backup.try_recv().is_err(),
        "the drive queued more than its two writes"
    );
}
