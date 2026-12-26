// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q478's attach replay (P4.G9.4: scripts attach and detach) — the recording's
//! six sections run against the Ferroan frame, and the rules no recording can
//! carry beside them.
//!
//! `fixtures/script-oracle/attach.txt` is the pin's run of three batteries — the
//! plain form, the private point and the temp form — over six states of one rezzed
//! prim owned by the wearer it attaches to: fresh, granted, other-granter,
//! worn-hud, temp-fresh and temp-granted. Both channels' lines are recorded in
//! emission order and hex for hex, so a refusal is compared as text and not
//! counted: the two permission gates' shouts (`LSLSystemAPI.cs` 3917-3921 and
//! 3950-3954 at Pin10, the `PermsMask & PERMISSION_ATTACH` test) arrive as
//! DEBUG_CHANNEL says carrying `"Script error: "` + the body (658-663), which is
//! the shape Ferroan's `ValueDelayed` shout takes — five in all, three in `fresh`
//! and two in `temp-fresh`, and no other section shouts at all. Beside them the
//! pin's three silent gates — the granter that
//! is not the owner (3923), the group already worn (3925 and 3956) and the detach
//! that finds nothing worn (4015) — answer nothing, so their silence is the
//! evidence. The list reads' null-presence gate is witnessed by the three reads of
//! a key no agent holds (5095, 5113 and 10346); the attach path's own refusal
//! (3928-3929) is evaluated in the three sections whose attach runs and never
//! refuses there, both agents being root agents, and the two `UUID.Zero` granter
//! sections stop at the permission gate before it.
//!
//! The recording's own order is what the plain form's middle pins: the detach
//! runs while nothing is worn in every section, so 4015's `IsAttachment` gate
//! answers it before 4018's permission gate can, and `fresh` is the only witness
//! of the order — the one section whose detach runs without PERMISSION_ATTACH,
//! where a port that swapped the two would shout a fourth time and the pin says
//! nothing. The
//! `worn-hud` section exists for the pin's three list reads disagreeing about
//! private points: the plain list leaves the HUD out (5102), the int form tests
//! no private point at all so point 0 returns it and so does its own point
//! (5120), and the options form tests the private point *before* the point set,
//! so naming the HUD drops it exactly where the plain read drops it (10359). The
//! pin's comment at 5110 — "0 returns all (same as llGetAttachedList)" — is
//! wrong about its own code, and the recording is the witness of the difference:
//! one worn HUD, four list reads, two answers.
//!
//! What no recording can carry, and where it lives instead:
//!
//! - The granted `llDetachFromAvatar`. Its tail is `DetachSingleAttachmentToInv`
//!   (4029), Q571h's inventory form — landed in `scene_attachment_save.rs`,
//!   brought in by this row's merge of origin/main and called by the handler
//!   with the wearer and the group's root. The recording holds the not-worn
//!   detach only, because its one `llDetachFromAvatar()` runs before the first
//!   attach, and a granted detach leaves the inventory save the region's worker
//!   takes beside it. The granted form is held by `attach_gates.rs` in this
//!   folder instead, which wears a group through the packet door, calls the
//!   handler directly and reads the four later gates beside the tail.
//! - The options form's positive result. No section makes the list form return an
//!   entry: `lfo` and `lf3` name points nobody is worn at, `nf2` names a presence
//!   the rig has none of, and `h4` names the worn HUD's own point, which 10359
//!   drops before the set is consulted. So replacing 10359's second clause with
//!   `false` passes every section. `attach_gates.rs` wears two groups at Chest and
//!   takes the entries and the order from 10356-10360's walk.
//! - The temp form's non-owner leg. `GiveToTempWearer` (3977-4010) transfers the
//!   group's owner when the wearer is not it; Ferroan carries the transfer as
//!   `give_to_temp_wearer` (`stored_scene.rs`) behind the pin's transfer gate
//!   (3979), and a wearer without the right hears the pin's
//!   `"llAttachToAvatarTemp: No permission to transfer"`. No section here runs
//!   the leg: the wearer is the part's owner in every section, which is the
//!   state the plain form's 3923 gate requires anyway. `attach_gates.rs` holds
//!   both of its branches, seating that second agent and asserting the shout
//!   with the group still unworn, and the transfer with the owner moved, the
//!   grants zeroed and the group worn at the point.
//! - The child-agent branches (3929, 5095 and 10347). This rig has no child
//!   agent, so the pin never takes them; `frame/tests/attach.rs` holds the
//!   wearer-side rules they belong to.
//! - The module's own gates behind the call site — the seat's re-test, the
//!   duplicate and the wear-replace, and `MaxAgentAttachments` (619-626,
//!   681-691, 692-700 and 703-707). Those are Q571c's, held by
//!   `frame/tests/attach.rs`; this row's brief forbids a second way to attach.
//!
//! This file is the replay; the rules the three batteries leave to it are the
//! point constants the tie test reads off the recording, and the run's drain,
//! which waits for the `attach` event's own completion rather than for the start
//! alone.

use super::attach::bound_guard;
use super::*;
use ferroan_scripting::{RanEvent, RegionNote};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const ATTACH_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's notes. It bounds the whole
/// drain, because a slow host splits one start over several drives
/// (`script.region-start-slices`) and the `attach` event's drive follows the
/// start's.
const ATTACH_WAIT: Duration = Duration::from_secs(30);

/// How long the replay waits after the run it expected has arrived, to catch a
/// line the recording does not hold. Every drive hands its says before its ran
/// list, so once the last expected completion is in, anything further is a line
/// the pin never made.
const ATTACH_QUIET: Duration = Duration::from_millis(500);

/// The script item's id in the replay's stored part. The recording carries
/// none: the pin's rez posts a random item id (the tool's `RezScriptInto`,
/// `SchedulerHarness.cs` 311-319 at Pin10), and nothing in the answers depends
/// on it — the grant hangs off it, and the replay writes the section's recorded
/// grant onto the row under this id, so the compare runs under the state the pin
/// ran. Each section rezzes in its own harness, so no two sections share a
/// bytecode cache key under one random id.
const ATTACH_SCRIPT_ITEM: u128 = 0x478_0011;

/// The section names, in recording order.
const ATTACH_SECTIONS: [&str; 6] = [
    "fresh",
    "granted",
    "other-granter",
    "worn-hud",
    "temp-fresh",
    "temp-granted",
];

/// One recorded section: the state it ran under, what the run said on both
/// channels, and the queue the run left.
struct AttachSection {
    name: String,
    engine: String,
    script: String,
    part: Uuid,
    owner: Uuid,
    part_at: [f32; 3],
    wearer: Uuid,
    wearer_at: [f32; 3],
    other: Uuid,
    other_at: [f32; 3],
    granter: Uuid,
    mask: i32,
    said: Vec<(i32, Vec<u8>)>,
    queue: Option<usize>,
    /// The `ev ` lines, which is how many `attach` events the run delivered: the
    /// drain's second condition, and the text of each is compared below.
    events: usize,
}

impl AttachSection {
    /// The script's source, by the section's own name. The three plain-form
    /// sections run one script, as the tool's inputs name one file for them; the
    /// private-point and temp batteries are theirs alone, because one group can
    /// be worn once (3925 and 3956 refuse a second attach while the first holds)
    /// and the private point needs the grant the plain form's refusals deny.
    fn source(&self) -> &'static str {
        match self.name.as_str() {
            "fresh" | "granted" | "other-granter" => {
                include_str!("../../../../../fixtures/script-oracle/attach.lsl")
            }
            "worn-hud" => include_str!("../../../../../fixtures/script-oracle/attach-hud.lsl"),
            "temp-fresh" | "temp-granted" => {
                include_str!("../../../../../fixtures/script-oracle/attach-temp.lsl")
            }
            other => panic!(
                "the recording holds no script for {other} (the tool's inputs name attach.lsl, \
                 attach-hud.lsl and attach-temp.lsl)"
            ),
        }
    }
}

/// The recording: the five point values and the two inventory-type columns the
/// head carries, then the sections.
struct AttachRecording {
    points: Vec<(&'static str, i32)>,
    atype_lsl_text: i32,
    itype_lsl: i32,
    sections: Vec<AttachSection>,
}

impl AttachRecording {
    fn section(&self, name: &str) -> &AttachSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }

    /// One head value by name, so a point the recording does not carry fails
    /// here rather than answering zero at the tie test below.
    fn point(&self, name: &str) -> i32 {
        self.points
            .iter()
            .find(|(point, _)| *point == name)
            .map(|(_, value)| *value)
            .unwrap_or_else(|| panic!("the recording's head carries no {name} point"))
    }
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text)
        .unwrap_or_else(|error| panic!("the recording's id is not a uuid: {error}"))
}

/// The recording and every tie it holds: the digest over it, the pin, the
/// section order and each section's script hash against the file it names.
fn attach_recording() -> AttachRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/attach.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/attach.sha256");
    assert_eq!(
        attach_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut recording = AttachRecording {
        points: Vec::new(),
        atype_lsl_text: -1,
        itype_lsl: -1,
        sections: Vec::new(),
    };
    let mut current: Option<AttachSection> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        let head = words
            .next()
            .unwrap_or_else(|| panic!("a blank line in attach.txt"))
            .to_owned();
        match head.as_str() {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(ATTACH_PIN),
                    "attach.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "point" => {
                let name = words.next().expect("a point line names its point");
                let value = words
                    .next()
                    .unwrap_or_else(|| panic!("the {name} point line carries no value"))
                    .parse()
                    .unwrap_or_else(|error| panic!("the {name} point is not a number: {error}"));
                assert!(words.next().is_none(), "a point line has extra words");
                let name: &'static str = match name {
                    "chest" => "chest",
                    "lhand" => "lhand",
                    "hud" => "hud",
                    "last-valid" => "last-valid",
                    "bad" => "bad",
                    other => {
                        panic!("the recording names a point this replay does not know: {other}")
                    }
                };
                recording.points.push((name, value));
            }
            "atype" => {
                let name = words.next().expect("an atype line names its column");
                let value = attach_number(&mut words, "an atype line");
                assert_eq!(name, "lsltext", "the recording names another asset type");
                recording.atype_lsl_text = value;
            }
            "itype" => {
                let name = words.next().expect("an itype line names its column");
                let value = attach_number(&mut words, "an itype line");
                assert_eq!(name, "lsl", "the recording names another inventory type");
                recording.itype_lsl = value;
            }
            "section" => {
                let name = words.next().expect("a section line names its section");
                assert!(
                    ATTACH_SECTIONS.contains(&name),
                    "the recording holds an unexpected section {name}"
                );
                assert!(words.next().is_none(), "a section line has extra words");
                if let Some(done) = current.take() {
                    recording.sections.push(done);
                }
                current = Some(AttachSection {
                    name: name.to_owned(),
                    engine: String::new(),
                    script: String::new(),
                    part: Uuid::nil(),
                    owner: Uuid::nil(),
                    part_at: [0.0; 3],
                    wearer: Uuid::nil(),
                    wearer_at: [0.0; 3],
                    other: Uuid::nil(),
                    other_at: [0.0; 3],
                    granter: Uuid::nil(),
                    mask: 0,
                    said: Vec::new(),
                    queue: None,
                    events: 0,
                });
            }
            "engine" => {
                let value = words.next().expect("an engine line carries a name");
                assert!(words.next().is_none(), "an engine line has extra words");
                assert_eq!(
                    value, "InWorldz.Phlox",
                    "the recording ran on {value}, and these markers bind the Phlox engine"
                );
                attach_current(&mut current).engine = value.to_owned();
            }
            "script" => {
                let hash = words.next().expect("a script line carries a hash");
                assert!(words.next().is_none(), "a script line has extra words");
                attach_current(&mut current).script = hash.to_owned();
            }
            "part" => {
                let part = uuid(words.next().expect("a part line carries the part's uuid"));
                assert_eq!(
                    words.next(),
                    Some("owner"),
                    "a part line has no owner after its uuid"
                );
                let owner = uuid(words.next().expect("a part line carries its owner"));
                assert_eq!(words.next(), Some("at"), "a part line has no position");
                let at = attach_triple(&mut words, "a part line");
                let section = attach_current(&mut current);
                section.part = part;
                section.owner = owner;
                section.part_at = at;
            }
            "wearer" => {
                let wearer = uuid(
                    words
                        .next()
                        .expect("a wearer line carries the wearer's uuid"),
                );
                assert_eq!(
                    words.next(),
                    Some("at"),
                    "a wearer line has no position after its uuid"
                );
                let at = attach_triple(&mut words, "a wearer line");
                let section = attach_current(&mut current);
                section.wearer = wearer;
                section.wearer_at = at;
            }
            "other" => {
                let other = uuid(
                    words
                        .next()
                        .expect("an other line carries the second agent's uuid"),
                );
                assert_eq!(
                    words.next(),
                    Some("at"),
                    "an other line has no position after its uuid"
                );
                let at = attach_triple(&mut words, "an other line");
                let section = attach_current(&mut current);
                section.other = other;
                section.other_at = at;
            }
            "grant" => {
                let granter = uuid(
                    words
                        .next()
                        .expect("a grant line carries the granter's uuid"),
                );
                let mask = attach_number(&mut words, "a grant line");
                let section = attach_current(&mut current);
                section.granter = granter;
                section.mask = mask;
            }
            "said" => {
                let channel = attach_number(&mut words, "a said line");
                let hex = words.next().expect("a said line carries its text in hex");
                assert!(words.next().is_none(), "a said line has extra words");
                let section = attach_current(&mut current);
                assert!(
                    channel == 0 || channel == ATTACH_DEBUG_CHANNEL,
                    "the recording holds a say on channel {channel}, which is neither the \
                     script's chat nor the debug channel the pin's ShoutError speaks on"
                );
                let message = attach_hex_decode(hex);
                if message.starts_with(b"ev ") {
                    section.events += 1;
                }
                section.said.push((channel, message));
            }
            "queue" => {
                let count = words
                    .next()
                    .expect("a queue line carries its count")
                    .parse()
                    .unwrap_or_else(|error| panic!("the queue count is not a number: {error}"));
                assert!(words.next().is_none(), "a queue line has extra words");
                let section = attach_current(&mut current);
                // The recording's own settle: a section that left events in the
                // queue had not finished when the tool read it, and its lines are
                // then a prefix of the run rather than the run.
                assert_eq!(
                    count, 0,
                    "the {} section left events in the queue",
                    section.name
                );
                section.queue = Some(count);
            }
            other => panic!("an attach.txt line this replay does not know: {other}"),
        }
    }
    if let Some(done) = current.take() {
        recording.sections.push(done);
    }
    assert_eq!(
        recording
            .sections
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        ATTACH_SECTIONS,
        "the recording's sections are not the six in order"
    );
    for section in &recording.sections {
        assert!(
            !section.engine.is_empty() && !section.script.is_empty(),
            "the {} section carries no engine or script line",
            section.name
        );
        assert!(
            section.queue.is_some(),
            "the {} section carries no queue line",
            section.name
        );
        assert_ne!(
            section.part,
            Uuid::nil(),
            "the {} section's part is the nil uuid",
            section.name
        );
        assert_ne!(
            section.owner,
            Uuid::nil(),
            "the {} section's part has no owner, which 3923 compares the granter to",
            section.name
        );
        assert_eq!(
            section.wearer, section.owner,
            "the {} section logs the wearer in under an id the part is not owned by",
            section.name
        );
        assert_eq!(
            section.events,
            section
                .said
                .iter()
                .filter(|(_, message)| message.starts_with(b"ev "))
                .count(),
            "the {} section's event count is not its `ev ` lines",
            section.name
        );
    }
    recording
}

/// The channel the pin's `ShoutError` speaks on (`DEBUG_CHANNEL`, the tool's own
/// constant) — the channel Ferroan's shim gives the shout a `ValueDelayed`
/// carries.
const ATTACH_DEBUG_CHANNEL: i32 = 2147483647;

fn attach_current(current: &mut Option<AttachSection>) -> &mut AttachSection {
    current
        .as_mut()
        .expect("an attach.txt line before any section")
}

fn attach_number<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> i32 {
    let value = words
        .next()
        .unwrap_or_else(|| panic!("{what} carries no value"));
    value
        .parse()
        .unwrap_or_else(|error| panic!("{what} value is not a number: {value}: {error}"))
}

fn attach_triple<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 3] {
    let mut value = [0f32; 3];
    for (index, slot) in value.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("{what} has no value {index}"));
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("{what} value is not a number: {word}: {error}"));
    }
    assert!(words.next().is_none(), "{what} has extra words");
    value
}

/// One stored part for the replay: the recorded part under the recorded uuid and
/// owner, at the recorded position, holding the script item under the replay's
/// own id with the section's recorded grant and the recording's two type columns.
/// The grant and the asset type are what the two readers filter on —
/// `script_item_grant` (`stored_scene.rs` 170-175) for the call's own row and
/// `offer_attach` (`scene_script_attach.rs` 118-122) for the event's walk — so a
/// row written without them answers every section as a null item.
fn attach_part(section: &AttachSection, recording: &AttachRecording) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = section.part;
    part.owner_id = section.owner;
    part.group_position = section.part_at;
    let mut script = crate::xml::blank_item(1);
    script.item_id = Uuid::from_u128(ATTACH_SCRIPT_ITEM);
    script.inv_type = recording.itype_lsl;
    script.asset_type = recording.atype_lsl_text;
    script.running = true;
    script.perms_granter = section.granter;
    script.perms_mask = section.mask;
    part.items.push(script);
    part
}

/// A frame holding one group with the given parts and the region's attachments
/// module installed, as the animation replay's plus the module the pin's run had.
///
/// The install is not decoration: `AttachmentsModule::default` is the region
/// with no module at all — `Enabled` false before `Initialise` runs
/// (`attachments.rs` 231-243) — and `AttachObject`'s gate (594-601) answers
/// false on that flag before any of the pin's 619-745 is read. A frame without
/// the install therefore refuses every attach of every section and the three
/// that attach would witness a region that cannot attach, answering `0` where
/// the pin answers `1` and posting no `attach` event at all. Q571b's install
/// door is the region's own startup call, made here before the logins as
/// `Initialise` runs before the first client.
fn attach_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
    )
    .unwrap();
    assert!(
        frame
            .set_attachments_config(
                crate::attachments::AttachmentsModuleConfig {
                    enabled: true,
                    // The field's own initial (54), which the recording's
                    // single attachment never reaches the wear-replace loop.
                    wear_replaces_all: true,
                },
                true,
            )
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the attachments module did not install"
    );
    frame
}

/// The region start of the section's script through the frame, and the whole run
/// the sink carried.
///
/// The start's own answer is the first drive's says. The run does not end with
/// it: an attach the call site lands posts the `attach` event behind the seat
/// (`PhloxEngine.OnAttach`, `PhloxEngine.cs` 1315-1323 at Pin10), the post is
/// delivered on a later drive, and the script's `ev ` line rides that drive — so
/// the drain waits for the start's completion *and* for one ran entry per `ev`
/// line the recording holds, which is the count the pin's own run made. A
/// section whose attach never lands — the permission gate's in `fresh` and
/// `temp-fresh`, 3923's in `other-granter` — expects none and ends with the
/// start. The bound is [`ATTACH_WAIT`], and a run that ends short of the
/// recording's events names the count it reached rather than hanging.
fn start_attach_script(
    frame: &TerrainFrame,
    section: &AttachSection,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(ATTACH_SCRIPT_ITEM),
        part_id: section.part,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            item,
            section.source().as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let answer = match outcome {
        RegionScriptOutcome::Started { says, .. } => says,
        other => panic!("the {} section did not start: {other:?}", section.name),
    };
    let mut run: Vec<HostSay> = Vec::new();
    let mut started = false;
    let mut events = 0;
    let deadline = Instant::now() + ATTACH_WAIT;
    while !started || events < section.events {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(RegionNote::Says(says)) => run.extend(says),
            Ok(RegionNote::Ran(ran)) => {
                for &(event, ran_ok) in &ran {
                    // Q245's flag: a dropped completion is not a handler that
                    // ran, so it counts here for nothing either.
                    if !ran_ok {
                        continue;
                    }
                    match event {
                        RanEvent::StateEntry => started = true,
                        RanEvent::Attach => events += 1,
                        other => panic!(
                            "the {} section ran an event this script has no handler for: {other:?}",
                            section.name
                        ),
                    }
                }
            }
            Ok(RegionNote::Fault(text)) => panic!("the {} section faulted: {text}", section.name),
            Ok(RegionNote::Killed { message }) => {
                panic!("the {} section was killed: {message}", section.name)
            }
            // No wildcard over `Ok`: the four arms above are all of
            // `RegionNote`, so a variant the sink grows fails this match at the
            // build rather than reaching a catch-all nobody reads.
            Err(error) => panic!(
                "the {} section's run did not finish within {ATTACH_WAIT:?}: {error}, after {} \
                 said lines, {started} state_entry completion and {events} of its {} attach \
                 events",
                section.name,
                run.len(),
                section.events
            ),
        }
    }
    // Nothing further may arrive: every drive hands its says before its ran list,
    // so a line after the last expected completion is one the pin never made.
    match rx.recv_timeout(ATTACH_QUIET) {
        Ok(RegionNote::Says(says)) => panic!(
            "the {} section said {} lines after the run it expected: {:?}",
            section.name,
            run.len() + says.len(),
            says
        ),
        Ok(other) => panic!(
            "the {} section's sink got {other:?} after the run",
            section.name
        ),
        Err(_) => {}
    }
    (answer, run)
}

/// Every said line against the recording, byte for byte, by position, on both
/// channels: the channel, the text and the order are all the pin's. The
/// recording's lines are self-describing (the script's own tags), so the index
/// names a failure well enough to read.
fn assert_attach_says(what: &str, got: &[HostSay], recorded: &[(i32, Vec<u8>)]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, (channel, want))) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, *channel,
            "line {index} of the {what} section: Ferroan said on channel {}, the pin recorded {}",
            say.channel, channel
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

/// One section's whole replay: the part under the recorded grant and owner, the
/// wearer and the second agent logged in and at rest, the script run through the
/// region-start path, and every line both channels carry against the recording.
fn run_attach_section(recording: &AttachRecording, name: &str) {
    let section = recording.section(name);
    let frame = attach_frame(vec![attach_part(section, recording)]);
    login(&frame, section.wearer, pose_at(section.wearer_at));
    reuse(&frame, section.wearer);
    // The second agent the rig logs in is what `llGetAttachedList(OTHER)` reads:
    // a real presence with nothing worn, which answers the empty list and not the
    // `NOT FOUND` row. The `MISSING` id the script reads is the one nobody logs
    // in, and that is the row the pin's 5095 gate answers.
    login(&frame, section.other, pose_at(section.other_at));
    reuse(&frame, section.other);
    let (answer, run) = start_attach_script(&frame, section);
    // The answer is the run's head: the first drive's says, in order.
    assert!(
        run.starts_with(&answer),
        "the {name} section's answer is not the head of its run: the answer holds {} lines, \
         the run {}",
        answer.len(),
        run.len()
    );
    assert_attach_says(name, &run, &section.said);
}

fn attach_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[2 * index..2 * index + 2], 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not hex: {error}"))
        })
        .collect()
}

fn attach_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The tests ────────────────────────────────────────────────────────────────

/// Every tie the recording holds to its own files and to the pin: the digest,
/// the section order, and each section's script hash against the file it names.
#[test]
fn the_recording_ties_to_its_files_and_to_the_pin() {
    let recording = attach_recording();
    for section in &recording.sections {
        let source = section.source();
        assert_eq!(
            attach_sha256(source.as_bytes()),
            section.script,
            "the {} section's script line does not cover its file",
            section.name
        );
    }
    // The three batteries are the tool's three inputs, and the two columns the
    // head carries are tied to the two constants Ferroan's own readers compare
    // them with: `script_item_grant` and `offer_attach` filter the asset type,
    // and the region start offers a row by the inventory type. The pin's type
    // table pairs the two columns at one row (`SLUtil.cs` 123 at Pin10) and both
    // spell 10, which is why one constant on the far side of a mistranscription
    // finds no row at all.
    assert_eq!(recording.points.len(), 5, "the head lost a point line");
    assert_eq!(
        recording.atype_lsl_text,
        crate::notecard::ASSET_TYPE_LSL_TEXT,
        "the recording's asset type is not the column Ferroan's grant read filters on"
    );
    assert_eq!(
        recording.itype_lsl,
        crate::region_start::INV_TYPE_LSL,
        "the recording's inventory type is not the column the region start offers a row by"
    );
}

/// The five point values the recording read off the pin's `AttachmentPoint` enum,
/// against the constants Ferroan's own attach path carries. The recording is the
/// witness for the pin's numbers — `LastValid` at 55 and the HUD range are read
/// off the linked OpenMetaverse assembly, because the enum's source is not in the
/// pin's tree — and this ties them to the side that attaches.
#[test]
fn the_recording_s_points_are_the_points_ferroan_attaches_at() {
    let recording = attach_recording();
    let last_valid = recording.point("last-valid");
    assert_eq!(
        last_valid as u8,
        crate::attachments::LAST_VALID_POINT,
        "the pin's AttachmentPoint.LastValid is not the bound Ferroan's door refuses above"
    );
    assert_eq!(
        recording.point("lhand") as u8,
        crate::attachments::LEFT_HAND_POINT,
        "the pin's AttachmentPoint.LeftHand is not the point Ferroan's door holds"
    );
    assert_eq!(
        recording.point("bad"),
        last_valid + 1,
        "the recording's bad point is not one past LastValid"
    );
    assert!(
        !crate::attachments::is_private_attachment_point(recording.point("chest") as u8),
        "the pin's AttachmentPoint.Chest is a private point, so the plain form's attach \
         would leave the wearer's plain list empty"
    );
    assert!(
        crate::attachments::is_private_attachment_point(recording.point("hud") as u8),
        "the pin's AttachmentPoint.HUDCenter2 is not in the inclusive 31-38 range \
         HasPrivateAttachmentPoint tests, so the worn-hud section records no divergence"
    );
    assert_ne!(
        recording.point("hud"),
        recording.point("chest"),
        "the two points the batteries attach at are the same point"
    );
    assert_ne!(
        recording.point("lhand"),
        recording.point("chest"),
        "the options form's two points are one point"
    );
}

/// The fresh section: a new prim, the zero granter and the empty mask, so the
/// permission gate refuses all three of its attaches — the bad point, the chest and
/// the chest again — and the reads answer from a wearer with nothing on. Its
/// three shouts are those refusals and nothing else.
#[test]
fn the_fresh_section_matches_the_phlox_recording() {
    let recording = attach_recording();
    run_attach_section(&recording, "fresh");
}

/// The granted section: the wearer is the part's owner and holds
/// `PERMISSION_ATTACH`, so the chest attach lands, the `attach` event carries
/// the wearer's key, and the second attach meets 3925's already-worn gate. The
/// detach in the middle runs while nothing is worn, so 4015 answers it here as
/// everywhere; `fresh` is the section that pins the order, its own detach running
/// without the permission 4018 would have to shout over.
///
/// This is also the only section of the six that drives `region.attachment-point`.
/// `fresh` stops at the permission gate and `other-granter` at 3923's owner leg,
/// both before the door, and the HUD and temp batteries attach at 31 and 1. This
/// section's own `llAttachToAvatar(BAD)` is one past `LastValid`, which the tie
/// test asserts against the recording, so 671–675 refuses it silently — the
/// recording answers `a1 0` with no shout beside it, where `fresh`'s same call
/// shouts the missing permission — and that refusal reports through the same
/// process-wide counter `attach.rs` measures as a delta. The guard is what keeps
/// the two from interleaving; `attach.rs` documents the guard and names this
/// section beside `attach_gates`'.
#[test]
fn the_granted_section_matches_the_phlox_recording() {
    let _guard = bound_guard();
    let recording = attach_recording();
    run_attach_section(&recording, "granted");
}

/// The other-granter section: the grant is the second agent's, who is logged in
/// and not the part's owner, so 3923 refuses before the permission gate's shout and
/// before the presence read at 3928. A port that read the presence first, or
/// that let a non-owner granter through, says a line the pin does not make.
#[test]
fn the_other_granter_section_matches_the_phlox_recording() {
    let recording = attach_recording();
    run_attach_section(&recording, "other-granter");
}

/// The worn-hud section: the grant the plain form's refusals deny, at
/// `HUDCenter2`. The plain list leaves the worn group out (5102), the int
/// filter keeps it at both its point 0 and its own point (5120, which tests no
/// private point — the pin's own comment at 5110 says point 0 returns
/// everything, and the code disagrees with it), and the options form drops it
/// as well, because 10359 tests the private point before the point set. That
/// is the one place the three reads disagree, and this section is the witness.
#[test]
fn the_worn_hud_section_matches_the_phlox_recording() {
    let recording = attach_recording();
    run_attach_section(&recording, "worn-hud");
}

/// The temp-fresh section: the temp form under the zero granter, so 3950-3954
/// refuses it with the temp form's own shout text and the run holds no attach
/// event and no second call's gate.
#[test]
fn the_temp_fresh_section_matches_the_phlox_recording() {
    let recording = attach_recording();
    run_attach_section(&recording, "temp-fresh");
}

/// The temp-granted section: the temp form under the wearer's grant. The wearer
/// is the part's owner, so 3962's non-owner leg — `GiveToTempWearer`, whose
/// store half Ferroan now carries — is not reached, and 3968 passes
/// `addToInventory` false, so the only state the attach leaves is the worn group
/// and the second call meets 3956's gate.
#[test]
fn the_temp_granted_section_matches_the_phlox_recording() {
    let recording = attach_recording();
    run_attach_section(&recording, "temp-granted");
}
