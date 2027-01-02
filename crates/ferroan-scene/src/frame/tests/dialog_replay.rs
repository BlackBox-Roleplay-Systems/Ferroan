// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q367's (P4.F3.4) dialog-family recording against the pin:
//! `fixtures/script-oracle/dialog.txt`, written by `tools/script-oracle` from
//! a real Phlox engine on the Tranquillity pin with a recording dialog module
//! on the scene and a capturing client seated as the dialog's target, replayed
//! here on the Ferroan frame through the region-start path — the entry the
//! production region start runs and the entry the bridge's part owner serves
//! (D39: the frame owns the scene state, and the send the call makes runs
//! there, in frame order).
//!
//! The recording holds seventeen sections in three families. The eight dialog
//! sections carry every field of the `SendDialog` the pin's body builds
//! (`LSLSystemAPI.cs` 1724-1776 at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a)
//! — the part's name and id, its owner and the owner presence's name split, the
//! message, the zero texture, the channel and the rendered labels — so a
//! handler that read the item instead of the part, the target instead of the
//! owner, a constant instead of the scene's values, or rendered a label at a
//! different bound reads a different value on the record. The four refusals
//! carry their exact `Script error: LSL Runtime Error: ...` shouts and their
//! zero sleeps, and the absent avatar carries neither: the presence gate
//! (1746-1747) returns without a shout, which is what tells the pin's own
//! null-presence answer from a refusal. The six text-box sections carry the
//! module gate's place ahead of the key parse — the bad-key script re-run on a
//! moduleless scene shouts nothing — the zero key's 1000 ms without a send,
//! and the 1024/1025 cut pair whose sent message the recording carries as a
//! byte count and a SHA-256 above its 64-byte literal limit: a handler that
//! cut at 1023, or replaced a split character, hashes differently. Their send
//! no longer runs on the call's frame: Q368 moves the owner-name lookup the pin
//! makes at 1786 off the frame thread (D39), so the call posts a job carrying
//! the deferred send, **parks** — its reply leaves the `ScriptScene` arm and
//! waits with the target's session — and is answered with the pin's 1 s once the
//! region answers, which is what puts 1787's sleep after the send and not after
//! the queueing (`LSLSystemAPI.cs` 1786-1787, `DialogModule.cs` 169-175). The
//! recording's `tbox` lines carry no owner name pair, so the pair these tests
//! answer with is the one `dialog-present` recorded for the same owner key. The
//! three URL sections
//! carry the 100 ms on every path, including the missing module and the bad key,
//! and the send's `groupOwned false`.
//!
//! The scene's own values are read from each run and recorded beside it on a
//! `scene` line, so the replay installs exactly what the pin's run had: the
//! prim, its owner, the prim's name and its position. The seated avatars the
//! pin's rigs seat are derived from the record too, in the dialog family only:
//! the dialog's target is the key its own script names — the first quoted string
//! the section's hash ties to its file — and the owner is seated with the name
//! split the send sections' `dlg owner-first`/`dlg owner-last` lines carry,
//! empty for the deferred `dialog-empty-list` section, whose branch this replay
//! answers inline. `llDialog` reads the owner's name off the presence itself
//! (1749-1762) and only then falls back to the account service on the script
//! thread, so the seat stands in for that fallback. The text-box family seats its
//! target too, and for a different reason: the pin reads the target's presence
//! before the lookup (`DialogModule.cs` 169-170), so Q368's gate turns a call to
//! an unseated avatar away without queueing anything, and the seat's feed travels
//! to the answer as the session the box is written to (docs/found/Q367.md, F1).
//! The pin's `SendDialog` capture carries no avatar id — the recipient is the
//! client the body reaches (1764-1773), not a field of the call — so the send
//! sections also assert the request's avatar is that key: the one field the
//! recording cannot pin, pinned from the script's own first argument.
//!
//! The rules the recording cannot carry are tested beside the replay, on the
//! frame's own request channel: the calls without their arguments, the gone
//! part's null-host answers, the child avatar the presence gate turns away,
//! doors whose bound refusal stops the script, and Q368's own eight — the job's
//! two keys and the deferred send's six fields, a child prim's keys coming from
//! its root and not from itself, a lookup answered with no pair, a second call
//! while one lookup is parked, the bound refusal that now drops the box and
//! still owes the script its second, a call to a viewer with no seat, the script
//! resuming after the lookup and not after the queue, and a box issued before a
//! viewer arrived never reaching them. The pin's module bounds nothing and its
//! lookup never fails for want of a bound, so the bound refusal is Ferroan's own
//! bound and not the pin's; the other seven are the pin's own ordering, which a
//! recording cannot carry because a recording is a list of frames and not a
//! timeline.
//!
//! `dialog-*.lsl`, `textbox-*.lsl` and `loadurl-*.lsl` are the fifteen scripts
//! the recording is of — `textbox-no-module` re-runs `textbox-bad-key` and
//! `loadurl-no-module` re-runs `loadurl-send`, as the tool's inputs do — each
//! section's `script` line ties it to its file by hash, and
//! `dialog.sha256` covers the recording.

use super::*;
use crate::dialog::{
    DialogDoor, DialogRequest, DoorError as DialogDoorError, TextBoxRequest, UrlRequest,
};
use ferroan_scripting::{ListValue, RegionNote, SceneArgs, SessionId};
use std::sync::mpsc;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const DLG_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and the sink's last
/// note. The start answer itself is the region start's own wait; the notes ride
/// the same channel.
const DLG_WAIT: Duration = Duration::from_secs(30);
const DLG_SETTLE: Duration = Duration::from_millis(500);
/// How often a thread waiting on the owner-name queue looks at it. The wait is
/// the region worker's own polling shape (`owner_name_drive.rs`), not a walk's.
const DLG_TICK: Duration = Duration::from_millis(5);

/// The avatar the recording's text-box sections name, and the key a witness
/// seats: `dlg_text_box_call`'s first argument and the fixture's `tbox avatar`
/// are the same key, and since FIX 2's presence gate at `DialogModule.cs` 169
/// the call answers the pin's null-presence branch for a target this region
/// holds no viewer for, so every text-box witness seats it.
const DLG_TARGET: &str = "00000000-0000-0000-0000-000036700001";

/// The item the recording's scripts run as, and the part id the gone-part rule
/// names, distinct from every other test's.
const DLG_ITEM: u128 = 0x367_0010;
const DLG_GONE_PART: u128 = 0x367_0099;
/// The review round's linkset: a group-owned root, the child prim beside it and
/// the one owner key both carry (`a_child_prims_lookup_keys_come_from_its_root`).
const DLG_LINK_ROOT: u128 = 0x367_0101;
const DLG_LINK_CHILD: u128 = 0x367_0102;
const DLG_LINK_OWNER: u128 = 0x367_0103;

/// The ini every section runs on: the shipped stance, as the other scene
/// replays use it. No section of this row reads a configuration line.
const DLG_INI: &str = "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The recording's sections, in the order the oracle runs them.
const DLG_SECTIONS: [&str; 17] = [
    "dialog-bad-key",
    "dialog-13-buttons",
    "dialog-blank-label",
    "dialog-25-label",
    "dialog-absent-avatar",
    "dialog-present",
    "dialog-bound",
    "dialog-empty-list",
    "textbox-send",
    "textbox-bad-key",
    "textbox-null-key",
    "textbox-1024",
    "textbox-1025",
    "loadurl-send",
    "loadurl-bad-key",
    "textbox-no-module",
    "loadurl-no-module",
];

/// One recorded section: the scene it ran against, what it sent and what it
/// left the script with.
struct DlgSection {
    name: String,
    prim: Uuid,
    owner: Uuid,
    prim_name: Vec<u8>,
    position: [f32; 3],
    module: bool,
    target: bool,
    script: String,
    sends: usize,
    dialog: Option<DlgSend>,
    tbox: Option<TboxSend>,
    url: Option<UrlSend>,
    says: Vec<(i32, Vec<u8>)>,
    wake: String,
    run_state: String,
    queue: usize,
}

impl DlgSection {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            prim: Uuid::nil(),
            owner: Uuid::nil(),
            prim_name: Vec::new(),
            position: [0.0; 3],
            module: false,
            target: false,
            script: String::new(),
            sends: 0,
            dialog: None,
            tbox: None,
            url: None,
            says: Vec::new(),
            wake: String::new(),
            run_state: String::new(),
            queue: 0,
        }
    }

    /// The script's source, by the section's own name. The two re-runs —
    /// `textbox-no-module` and `loadurl-no-module` — name the same files their
    /// module-carrying siblings run, as the tool's inputs do.
    fn source(&self) -> &'static str {
        match self.name.as_str() {
            "dialog-bad-key" => {
                include_str!("../../../../../fixtures/script-oracle/dialog-bad-key.lsl")
            }
            "dialog-13-buttons" => {
                include_str!("../../../../../fixtures/script-oracle/dialog-13.lsl")
            }
            "dialog-blank-label" => {
                include_str!("../../../../../fixtures/script-oracle/dialog-blank.lsl")
            }
            "dialog-25-label" => {
                include_str!("../../../../../fixtures/script-oracle/dialog-25.lsl")
            }
            "dialog-absent-avatar" => {
                include_str!("../../../../../fixtures/script-oracle/dialog-absent.lsl")
            }
            "dialog-present" => {
                include_str!("../../../../../fixtures/script-oracle/dialog-present.lsl")
            }
            "dialog-bound" => {
                include_str!("../../../../../fixtures/script-oracle/dialog-bound.lsl")
            }
            "dialog-empty-list" => {
                include_str!("../../../../../fixtures/script-oracle/dialog-empty.lsl")
            }
            "textbox-send" => {
                include_str!("../../../../../fixtures/script-oracle/textbox-send.lsl")
            }
            "textbox-bad-key" | "textbox-no-module" => {
                include_str!("../../../../../fixtures/script-oracle/textbox-bad-key.lsl")
            }
            "textbox-null-key" => {
                include_str!("../../../../../fixtures/script-oracle/textbox-null-key.lsl")
            }
            "textbox-1024" => {
                include_str!("../../../../../fixtures/script-oracle/textbox-1024.lsl")
            }
            "textbox-1025" => {
                include_str!("../../../../../fixtures/script-oracle/textbox-1025.lsl")
            }
            "loadurl-send" | "loadurl-no-module" => {
                include_str!("../../../../../fixtures/script-oracle/loadurl-send.lsl")
            }
            "loadurl-bad-key" => {
                include_str!("../../../../../fixtures/script-oracle/loadurl-bad-key.lsl")
            }
            other => panic!("the recording holds no script for {other}"),
        }
    }
}

/// One sent dialog, as the recording carries it: the nine `SendDialog` fields
/// (`IClientAPI.cs` 1259-1260 at Pin10), the message in the recording's two
/// forms.
struct DlgSend {
    object_name: Vec<u8>,
    object_id: Uuid,
    owner_id: Uuid,
    owner_first: Vec<u8>,
    owner_last: Vec<u8>,
    message: DlgText,
    texture: Uuid,
    channel: i32,
    buttons: usize,
    labels: Vec<Vec<u8>>,
}

/// One sent text box, as the recording carries it: the six-argument
/// `SendTextBoxToUser`'s fields (`IDialogModule.cs` 201-202 at Pin10).
struct TboxSend {
    avatar: Uuid,
    message: DlgText,
    channel: i32,
    name: Vec<u8>,
    object_id: Uuid,
    owner_id: Uuid,
}

/// One sent URL, as the recording carries it: `SendUrlToUser`'s fields
/// (`IDialogModule.cs` 165-166 at Pin10).
struct UrlSend {
    avatar: Uuid,
    object_name: Vec<u8>,
    object_id: Uuid,
    owner_id: Uuid,
    group_owned: bool,
    message: DlgText,
    url: Vec<u8>,
}

/// One recorded text: whole in hex under the recording's 64-byte limit, and
/// as a byte count and a SHA-256 above it or empty, as the instant-message
/// recording's own form is.
struct DlgText {
    bytes: Option<Vec<u8>>,
    length: Option<usize>,
    sha: Option<String>,
}

impl DlgText {
    fn matches(&self, got: &[u8], name: &str) {
        match (self.bytes.as_deref(), self.length) {
            (Some(bytes), None) => assert_eq!(got, bytes, "{name}: the text is not the pin's"),
            (None, Some(length)) => {
                assert_eq!(
                    got.len(),
                    length,
                    "{name}: the text length is not the pin's"
                );
                assert_eq!(
                    dlg_sha256(got).as_str(),
                    self.sha
                        .as_deref()
                        .expect("{name}: the long form carries no digest"),
                    "{name}: the text is not the pin's"
                );
            }
            (bytes, length) => panic!(
                "{name}: the recording carries neither a text nor a length: {bytes:?}, {length:?}"
            ),
        }
    }
}

/// The recording and every tie it holds: the digest over it, the pin, the
/// section order, and each section's script hash against the file it names.
fn dlg_recording() -> Vec<DlgSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/dialog.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/dialog.sha256");
    assert_eq!(
        dlg_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut sections: Vec<DlgSection> = Vec::new();
    let mut current: Option<DlgSection> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(DLG_PIN),
                    "dialog.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words.next().expect("a section line names its section");
                assert!(
                    DLG_SECTIONS.contains(&name),
                    "the recording holds an unexpected section {name}"
                );
                assert!(words.next().is_none(), "a section line has extra words");
                if let Some(done) = current.take() {
                    sections.push(done);
                }
                current = Some(DlgSection::new(name));
            }
            Some("scene") => dlg_scene(
                current.as_mut().expect("a scene line follows a section"),
                words,
                line,
            ),
            Some("module") => dlg_flag(
                current.as_mut().expect("a section line comes first"),
                words,
                line,
                |section, value| section.module = value,
            ),
            Some("target") => dlg_flag(
                current.as_mut().expect("a section line comes first"),
                words,
                line,
                |section, value| section.target = value,
            ),
            Some("script") => {
                let hash = words.next().expect("a script line carries a hash");
                assert!(words.next().is_none(), "a script line has extra words");
                let section = current.as_mut().expect("a section line comes first");
                section.script = hash.to_owned();
            }
            Some("sends") => {
                let count = words.next().expect("a sends line carries a count");
                assert!(words.next().is_none(), "a sends line has extra words");
                current.as_mut().expect("a section line comes first").sends =
                    count.parse().expect("a sends count is a number");
            }
            Some("dlg") => dlg_send_field(
                current.as_mut().expect("a section line comes first"),
                words,
                line,
            ),
            Some("tbox") => tbox_field(
                current.as_mut().expect("a section line comes first"),
                words,
                line,
            ),
            Some("url") => url_field(
                current.as_mut().expect("a section line comes first"),
                words,
                line,
            ),
            Some("said") => {
                let channel = words
                    .next()
                    .expect("a said line names its channel")
                    .parse()
                    .expect("a said channel is a number");
                let message = dlg_unhex(words.next(), line);
                assert!(words.next().is_none(), "a said line has extra words");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .says
                    .push((channel, message));
            }
            Some("wake") => {
                let value = words.next().expect("a wake line carries a number");
                assert!(words.next().is_none(), "a wake line has extra words");
                current.as_mut().expect("a section line comes first").wake = value.to_owned();
            }
            Some("run-state") => {
                let value = words.next().expect("a run-state line names a state");
                assert!(words.next().is_none(), "a run-state line has extra words");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .run_state = value.to_owned();
            }
            Some("queue") => {
                let value = words.next().expect("a queue line carries a count");
                assert!(words.next().is_none(), "a queue line has extra words");
                current.as_mut().expect("a section line comes first").queue =
                    value.parse().expect("a queue count is a number");
            }
            other => panic!("the recording holds a line this replay does not read: {other:?}"),
        }
    }
    if let Some(done) = current.take() {
        sections.push(done);
    }
    assert_eq!(
        sections.len(),
        DLG_SECTIONS.len(),
        "the recording holds {} sections, not {}",
        sections.len(),
        DLG_SECTIONS.len()
    );
    for (section, name) in sections.iter().zip(DLG_SECTIONS.iter()) {
        assert_eq!(
            section.name, *name,
            "the sections are not in the oracle's order"
        );
        assert!(
            !section.script.is_empty(),
            "the {} section records no script hash",
            section.name
        );
        assert!(
            !section.prim.is_nil(),
            "the {} section records no prim",
            section.name
        );
        assert_ne!(
            section.prim,
            Uuid::from_u128(DLG_GONE_PART),
            "the recording's prim is the gone part's id"
        );
        assert_eq!(
            dlg_sha256(section.source().as_bytes()),
            section.script,
            "the {} section's script is not the file it names",
            section.name
        );
        assert_eq!(
            section.queue, 0,
            "the {} section left {} events queued",
            section.name, section.queue
        );
        // The wake and the run state are one fact in two spellings: the
        // sleeping sections carry the millisecond count and `Sleeping`, and
        // the ones that leave nothing on the clock carry `none` and `Waiting`.
        match (section.wake.as_str(), section.run_state.as_str()) {
            ("none", "Waiting") => {}
            (wake, "Sleeping") => {
                assert!(
                    wake.parse::<f32>().is_ok(),
                    "the {} section's wake is not a number: {wake}",
                    section.name
                );
            }
            (wake, state) => panic!(
                "the {} section records wake {wake} with run-state {state}, a pair no run leaves",
                section.name
            ),
        }
        // The one send each family can make: a section that sends carries
        // exactly its family's record, and one that sends nothing carries none.
        let records = usize::from(section.dialog.is_some())
            + usize::from(section.tbox.is_some())
            + usize::from(section.url.is_some());
        assert_eq!(
            records,
            usize::from(section.sends == 1),
            "the {} section records {} sends and {records} send records",
            section.name,
            section.sends
        );
        // The button count and the button rows are one fact: a sending section
        // records one row per label, up to the count it names.
        if let Some(send) = section.dialog.as_ref() {
            assert_eq!(
                send.labels.len(),
                send.buttons,
                "the {} section records {} button rows for {} buttons",
                section.name,
                send.labels.len(),
                send.buttons
            );
        }
    }
    sections
}

/// One `scene` line into the section it follows: the prim, its owner, the
/// prim's name and its position, the four the send fields copy.
fn dlg_scene(section: &mut DlgSection, mut words: std::str::Split<'_, char>, line: &str) {
    while let Some(word) = words.next() {
        match word {
            "prim" => section.prim = dlg_uuid(words.next(), line),
            "owner" => section.owner = dlg_uuid(words.next(), line),
            "name" => section.prim_name = dlg_unhex(words.next(), line),
            "at" => section.position = dlg_position(&mut words, line),
            other => panic!("the scene line holds a field this replay does not read: {other}"),
        }
    }
}

/// One `module`/`target` line: the yes-or-no the section's rig carried.
fn dlg_flag(
    section: &mut DlgSection,
    mut words: std::str::Split<'_, char>,
    line: &str,
    set: fn(&mut DlgSection, bool),
) {
    let value = words
        .next()
        .unwrap_or_else(|| panic!("a bare flag on {line:?}"));
    assert!(words.next().is_none(), "the line {line:?} has extra words");
    set(
        section,
        match value {
            "yes" => true,
            "no" => false,
            other => panic!("{line:?} is not a flag: {other}"),
        },
    );
}

/// One `dlg` line's field, into the section's dialog record.
fn dlg_send_field(section: &mut DlgSection, mut words: std::str::Split<'_, char>, line: &str) {
    let send = section.dialog.get_or_insert_with(|| DlgSend {
        object_name: Vec::new(),
        object_id: Uuid::nil(),
        owner_id: Uuid::nil(),
        owner_first: Vec::new(),
        owner_last: Vec::new(),
        message: DlgText {
            bytes: None,
            length: None,
            sha: None,
        },
        texture: Uuid::nil(),
        channel: 0,
        buttons: 0,
        labels: Vec::new(),
    });
    let field = words.next().expect("a dlg line names its field");
    match field {
        "object-name" => send.object_name = dlg_unhex(words.next(), line),
        "object-id" => send.object_id = dlg_uuid(words.next(), line),
        "owner-id" => send.owner_id = dlg_uuid(words.next(), line),
        "owner-first" => send.owner_first = dlg_unhex(words.next(), line),
        "owner-last" => send.owner_last = dlg_unhex(words.next(), line),
        "message" => send.message.bytes = Some(dlg_unhex(words.next(), line)),
        "message-bytes" => {
            send.message.length = Some(dlg_count(words.next(), line));
        }
        "message-sha" => {
            send.message.sha = Some(
                words
                    .next()
                    .expect("a bare digest on a digest line")
                    .to_owned(),
            );
        }
        "texture" => send.texture = dlg_uuid(words.next(), line),
        "channel" => send.channel = dlg_number(words.next(), line),
        "buttons" => send.buttons = dlg_count(words.next(), line),
        "button" => {
            let index = dlg_count(words.next(), line);
            assert!(
                index < send.buttons,
                "{line:?} numbers a button past the count"
            );
            while send.labels.len() <= index {
                send.labels.push(Vec::new());
            }
            send.labels[index] = dlg_unhex(words.next(), line);
        }
        other => panic!("the dlg line holds a field this replay does not read: {other}"),
    }
    assert!(words.next().is_none(), "the line {line:?} has extra words");
}

/// One `tbox` line's field, into the section's text-box record.
fn tbox_field(section: &mut DlgSection, mut words: std::str::Split<'_, char>, line: &str) {
    let box_ = section.tbox.get_or_insert_with(|| TboxSend {
        avatar: Uuid::nil(),
        message: DlgText {
            bytes: None,
            length: None,
            sha: None,
        },
        channel: 0,
        name: Vec::new(),
        object_id: Uuid::nil(),
        owner_id: Uuid::nil(),
    });
    let field = words.next().expect("a tbox line names its field");
    match field {
        "avatar" => box_.avatar = dlg_uuid(words.next(), line),
        "message" => box_.message.bytes = Some(dlg_unhex(words.next(), line)),
        "message-bytes" => {
            box_.message.length = Some(dlg_count(words.next(), line));
        }
        "message-sha" => {
            box_.message.sha = Some(
                words
                    .next()
                    .expect("a bare digest on a digest line")
                    .to_owned(),
            );
        }
        "channel" => box_.channel = dlg_number(words.next(), line),
        "name" => box_.name = dlg_unhex(words.next(), line),
        "object-id" => box_.object_id = dlg_uuid(words.next(), line),
        "owner-id" => box_.owner_id = dlg_uuid(words.next(), line),
        other => panic!("the tbox line holds a field this replay does not read: {other}"),
    }
    assert!(words.next().is_none(), "the line {line:?} has extra words");
}

/// One `url` line's field, into the section's URL record.
fn url_field(section: &mut DlgSection, mut words: std::str::Split<'_, char>, line: &str) {
    let url = section.url.get_or_insert_with(|| UrlSend {
        avatar: Uuid::nil(),
        object_name: Vec::new(),
        object_id: Uuid::nil(),
        owner_id: Uuid::nil(),
        group_owned: false,
        message: DlgText {
            bytes: None,
            length: None,
            sha: None,
        },
        url: Vec::new(),
    });
    let field = words.next().expect("a url line names its field");
    match field {
        "avatar" => url.avatar = dlg_uuid(words.next(), line),
        "object-name" => url.object_name = dlg_unhex(words.next(), line),
        "object-id" => url.object_id = dlg_uuid(words.next(), line),
        "owner-id" => url.owner_id = dlg_uuid(words.next(), line),
        "group-owned" => {
            url.group_owned = match words.next().expect("a bare flag on the line") {
                "true" => true,
                "false" => false,
                other => panic!("{line:?} is not a flag: {other}"),
            };
        }
        "message" => url.message.bytes = Some(dlg_unhex(words.next(), line)),
        "message-bytes" => {
            url.message.length = Some(dlg_count(words.next(), line));
        }
        "message-sha" => {
            url.message.sha = Some(
                words
                    .next()
                    .expect("a bare digest on a digest line")
                    .to_owned(),
            );
        }
        "url" => url.url = dlg_unhex(words.next(), line),
        other => panic!("the url line holds a field this replay does not read: {other}"),
    }
    assert!(words.next().is_none(), "the line {line:?} has extra words");
}

fn dlg_uuid(value: Option<&str>, line: &str) -> Uuid {
    Uuid::parse_str(value.unwrap_or_else(|| panic!("a bare uuid on {line:?}")))
        .unwrap_or_else(|error| panic!("{line:?} is not a uuid: {error}"))
}

fn dlg_number(value: Option<&str>, line: &str) -> i32 {
    value
        .unwrap_or_else(|| panic!("a bare number on {line:?}"))
        .parse()
        .unwrap_or_else(|error| panic!("{line:?} is not a number: {error}"))
}

fn dlg_count(value: Option<&str>, line: &str) -> usize {
    value
        .unwrap_or_else(|| panic!("a bare count on {line:?}"))
        .parse()
        .unwrap_or_else(|error| panic!("{line:?} is not a count: {error}"))
}

fn dlg_unhex(value: Option<&str>, line: &str) -> Vec<u8> {
    let text = value.unwrap_or_else(|| panic!("a bare hex field on {line:?}"));
    assert!(text.len().is_multiple_of(2), "{line:?} carries a half byte");
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("{line:?} is not hex: {error}"))
        })
        .collect()
}

fn dlg_position(words: &mut std::str::Split<'_, char>, line: &str) -> [f32; 3] {
    fn axis(words: &mut std::str::Split<'_, char>, line: &str) -> f32 {
        words
            .next()
            .unwrap_or_else(|| panic!("a bare position on {line:?}"))
            .parse::<f32>()
            .unwrap_or_else(|error| panic!("{line:?} is not a position: {error}"))
    }
    [axis(words, line), axis(words, line), axis(words, line)]
}

fn dlg_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The key the section's script names: the first quoted string its call
/// carries, the argument every section of this family leads with.
fn dlg_script_key(source: &str) -> String {
    let mut parts = source.split('"');
    parts.next();
    parts
        .next()
        .expect("a section script names its key in quotes")
        .to_owned()
}

/// The spy door: every send of the family the handler makes, in order, and
/// nothing else. The teleport member is the map family's and this family's
/// bodies never reach it — a bound here fails the run where it happened.
#[derive(Default)]
struct SpyDoor {
    dialogs: Mutex<Vec<DialogRequest>>,
    boxes: Mutex<Vec<TextBoxRequest>>,
    urls: Mutex<Vec<UrlRequest>>,
}

impl SpyDoor {
    fn taken_dialogs(&self) -> Vec<DialogRequest> {
        self.dialogs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
    fn taken_boxes(&self) -> Vec<TextBoxRequest> {
        self.boxes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
    fn taken_urls(&self) -> Vec<UrlRequest> {
        self.urls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl DialogDoor for SpyDoor {
    fn send_dialog(&self, request: &DialogRequest) -> Result<(), DialogDoorError> {
        self.dialogs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        Ok(())
    }
    fn send_text_box_request(
        &self,
        request: &TextBoxRequest,
        _session: &Arc<crate::terse::ViewerFeed>,
    ) -> Result<(), DialogDoorError> {
        self.boxes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        Ok(())
    }
    fn send_url_to_user(&self, request: &UrlRequest) -> Result<(), DialogDoorError> {
        self.urls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        Ok(())
    }
    fn send_script_teleport_request(
        &self,
        _request: &crate::dialog::TeleportRequest,
    ) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
}

/// A door that refuses on a bound. Nothing the bodies build reaches one — the
/// text box's message is cut before the door runs and the other fields are
/// bounded by the scene call's own ids — so this is the shape of a Ferroan
/// bound and not of the pin's, whose module bounds nothing.
struct BoundDoor;

impl DialogDoor for BoundDoor {
    fn send_dialog(&self, _request: &DialogRequest) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_text_box_request(
        &self,
        _request: &TextBoxRequest,
        _session: &Arc<crate::terse::ViewerFeed>,
    ) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_url_to_user(&self, _request: &UrlRequest) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
    fn send_script_teleport_request(
        &self,
        _request: &crate::dialog::TeleportRequest,
    ) -> Result<(), DialogDoorError> {
        Err(DialogDoorError::Bound)
    }
}

/// A frame holding the section's prim on the shipped layout and the scene the
/// section's own `scene` line records installed, with **no** door installed over
/// it: the production door Q368 opens every scene with, and so what a shipped
/// region runs. [`dlg_frame`] puts a door on one of these.
///
/// Held in an `Arc` because the text box's call parks and a parked call needs a
/// responder thread to answer the job that unblocks it, which is the region's
/// owner-name worker's own shape (`owner_name_drive.rs`'s `run` takes the same
/// `Arc`).
fn dlg_bare_frame(section: &DlgSection) -> Arc<TerrainFrame> {
    let mut part = crate::xml::blank_part();
    part.uuid = section.prim;
    part.owner_id = section.owner;
    part.name = String::from_utf8(section.prim_name.clone())
        .unwrap_or_else(|error| panic!("the scene line's prim name is not text: {error}"));
    part.group_position = section.position;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(DLG_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);

    Arc::new(
        TerrainFrame::with_object_settings(
            None,
            None,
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
            ferroan_config::Config::parse(DLG_INI).unwrap(),
        )
        .unwrap(),
    )
}

/// A frame holding the section's prim on the shipped layout, with the scene the
/// section's own `scene` line records installed and the door the section ran
/// behind — `None` for the moduleless sections, which Q368's production door
/// would otherwise answer for.
fn dlg_frame(section: &DlgSection, door: Option<Arc<dyn DialogDoor>>) -> Arc<TerrainFrame> {
    let frame = dlg_bare_frame(section);
    // Q368 installs the production door at scene open, so `None` here is the
    // test asking for the pin's moduleless stance and has to say so: the setter
    // runs unconditionally, on every section.
    frame
        .set_dialog_door(door)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
}

/// [`dlg_frame`] over a linkset of two admitted prims rather than the
/// recording's single one: a group-owned root and a child carrying the same
/// owner and no group of its own, with the door the caller names. Admission
/// gives a group's first part the root's local id and every other part
/// `parent_id` pointing at it (`stored_scene.rs` 2704-2712), so the child
/// resolves to the root through [`StoredScene::root_local`]'s admitted branch
/// without a link ever being run.
fn dlg_linked_frame(door: Option<Arc<dyn DialogDoor>>) -> Arc<TerrainFrame> {
    let owner = Uuid::from_u128(DLG_LINK_OWNER);
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(DLG_LINK_ROOT);
    root.name = "root prim".to_owned();
    root.owner_id = owner;
    // Group-owned, which is the pin's own test at `SceneObjectGroup.cs` 6976:
    // `RootPart.OwnerID.Equals(RootPart.GroupID)`.
    root.group_id = owner;
    root.group_position = [12.5, 40.0, 23.0];
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(DLG_LINK_CHILD);
    child.name = "child prim".to_owned();
    child.owner_id = owner;
    child.group_id = Uuid::nil();
    child.group_position = [13.5, 40.0, 23.0];
    let frame = Arc::new(
        TerrainFrame::with_object_settings(
            None,
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            ferroan_config::Config::parse(DLG_INI).unwrap(),
        )
        .unwrap(),
    );
    frame
        .set_dialog_door(door)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
}

/// One `llTextBox` call naming `prim` as the part its script runs on: the key,
/// a message and a channel, in the shape the collision-guard witness builds.
fn dlg_text_box_call(prim: Uuid) -> SceneCall {
    SceneCall {
        func: SCENE_TEXT_BOX,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(prim),
        item: None,
        args: SceneArgs {
            texts: vec![DLG_TARGET.as_bytes().to_vec(), b"the message".to_vec()],
            ints: vec![5],
            ..SceneArgs::default()
        },
    }
}

/// Seat one agent on the frame: the viewer link carrying the look, the login
/// that puts the presence on the scene, and the arrival that makes it root —
/// the pin's `CompleteMovement` stage, as `save_appearance_replay.rs`'s seat
/// runs it for the same reason. The dialog's presence gate (1746-1747) turns
/// a child agent away with no shout and no sleep, and a login alone leaves
/// the seat a child until the arrival.
fn dlg_seat(frame: &TerrainFrame, agent: Uuid, first: &str, last: &str) {
    let _ = dlg_seat_with_feed(frame, agent, first, last);
}

/// [`dlg_seat`], and the feed the link carries: the one the frame's seat for
/// that agent holds, and the one a dialog send then lands on.
fn dlg_seat_with_feed(
    frame: &TerrainFrame,
    agent: Uuid,
    first: &str,
    last: &str,
) -> Arc<crate::terse::ViewerFeed> {
    let feed = frame.new_feed();
    frame
        .attach(agent, dlg_link(Arc::clone(&feed), first, last))
        .unwrap()
        .blocking_wait()
        .unwrap();
    login(frame, agent, pose_at([12.5, 40.0, 23.0]));
    frame
        .arrive(agent, pose_at([12.5, 40.0, 23.0]), [1.0, 0.0, 0.0])
        .unwrap()
        .blocking_wait()
        .unwrap();
    feed
}

/// The viewer link one attached agent holds: the feed the seat carries, the
/// look the presence's name reads, and the flags a root arrival carries.
fn dlg_link(feed: Arc<crate::terse::ViewerFeed>, first: &str, last: &str) -> ViewerLink {
    ViewerLink {
        feed,
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: first.to_owned(),
            last_name: last.to_owned(),
            title: String::new(),
            visual_params: (0..40).map(|_| 0).collect(),
            texture: Vec::new(),
            height: 2.0,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    }
}

/// One section's run through the region-start path, as the production start
/// runs it: the outcome and the sink's notes.
///
/// The lock is the instant-message replay's, for its reason: the text box's
/// cut charges `script.text-box-chars`, that counter is process-global for the
/// whole test binary, and `crate::dialog`'s tests read exact deltas on it
/// across the same lock. The charge lands while the frame processes the call
/// and not when the start answers, so the lock is held across the run and the
/// note drain.
fn dlg_start(frame: &TerrainFrame, section: &DlgSection) -> (RegionScriptOutcome, Vec<RegionNote>) {
    let _limits = crate::parcels::limits_lock();
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(DLG_ITEM),
                part_id: section.prim,
                asset_id: Uuid::nil(),
            },
            section.source().as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let mut notes = Vec::new();
    let mut wait = DLG_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = DLG_SETTLE;
    }
    (outcome, notes)
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn dlg_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(DLG_WAIT).expect("the frame did not answer")
}

/// The call posted on the frame's request channel and the receiver its answer
/// lands on, without waiting for the answer — the shape a **parked** call needs,
/// because the answer is owed by the lookup and not by the call.
fn dlg_post_scene_call(frame: &TerrainFrame, call: SceneCall) -> mpsc::Receiver<SceneAnswer> {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx
}

/// The job the queue holds by the deadline. A parked call posts its job and
/// answers nothing, so a test that reads the queue straight away races the
/// frame's loop for it; the wait is the region worker's own polling shape.
fn dlg_job(inbox: &mut OwnerNameInbox, name: &str) -> OwnerNameJob {
    let deadline = Instant::now() + DLG_WAIT;
    loop {
        match inbox.try_recv() {
            Ok(job) => return job,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                assert!(
                    Instant::now() < deadline,
                    "{name}: the call posted no owner-name job for the region to answer"
                );
                std::thread::sleep(DLG_TICK);
            }
            Err(other) => panic!("{name}: the owner-name queue {other:?}"),
        }
    }
}

/// One parked text-box call end to end, in the order the pin runs it: the call
/// posts its lookup and answers nothing, the region's worker takes the job and
/// posts the answer back, and only then does the parked call get `LSLSystemAPI.cs`
/// 1787's second — whatever the lookup gave and whatever the send did.
///
/// The receiver is read **after** the answer, which is what FIX 4 witnesses: a
/// script that resumed at the queueing would be running its own next statement
/// before the viewer saw the prompt, and this function cannot express that
/// ordering because the answer it returns is the one the frame sent last. The
/// ordering itself is [`the_script_resumes_after_the_lookup_and_not_after_the_queue`]'s.
fn dlg_parked_text_box_call(
    frame: &TerrainFrame,
    call: SceneCall,
    inbox: &mut OwnerNameInbox,
    answer: Option<(String, String)>,
    name: &str,
) -> SceneAnswer {
    let rx = dlg_post_scene_call(frame, call);
    let job = dlg_job(inbox, name);
    frame
        .owner_name_resolved(job, answer)
        .expect("the frame is running");
    rx.recv_timeout(DLG_WAIT)
        .unwrap_or_else(|error| panic!("{name}: the parked call was not answered: {error}"))
}

/// What a run with the owner-name worker's thread beside it gives back.
struct DlgRun {
    outcome: RegionScriptOutcome,
    notes: Vec<RegionNote>,
    /// The queue, back for the caller to drain: the responder thread took it for
    /// the run's length and hands it back whole.
    inbox: OwnerNameInbox,
    /// Every job the run posted, forwarded before the thread answered it, so a
    /// test can read a job's fields without racing the thread for them.
    jobs: Vec<OwnerNameJob>,
}

/// [`dlg_start`], with the region's owner-name worker's own shape running beside
/// it: a thread that takes each job the queue holds and posts the answer back on
/// the frame, which is what sends the deferred box and releases the parked call.
///
/// [`dlg_start`] alone **deadlocks** on every text-box section now that the call
/// parks (FIX 4): the start's hold lands when the first drive completes, and a
/// drive that blocks completes only after whatever unblocks it — the deadlock
/// `docs/found/Q376.md` records, which is why the notecard replay answers its
/// own synchronous reads from a thread too (`notecard_sync_replay.rs`
/// 1092-1130). The thread is the frame's `Arc`, for the same reason the builders
/// hand back an `Arc<TerrainFrame>`: the worker holds one (`owner_name_drive.rs`'s
/// `run` takes the same `Arc`).
fn dlg_start_answering(
    frame: &Arc<TerrainFrame>,
    section: &DlgSection,
    inbox: OwnerNameInbox,
    answer: Option<(String, String)>,
    name: &str,
) -> DlgRun {
    let _limits = crate::parcels::limits_lock();
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let (job_tx, job_rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let name = name.to_owned();
    let responder = {
        let frame = Arc::clone(frame);
        let stop = Arc::clone(&stop);
        let answer = answer.clone();
        let name = name.clone();
        std::thread::spawn(move || {
            let deadline = Instant::now() + DLG_WAIT;
            let mut inbox = inbox;
            loop {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                match inbox.try_recv() {
                    Ok(job) => {
                        let _ = job_tx.send(job.clone());
                        frame
                            .owner_name_resolved(job, answer.clone())
                            .expect("the frame is running");
                    }
                    Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                        assert!(
                            Instant::now() < deadline,
                            "{name}: the run posted no owner-name job for the region to answer"
                        );
                        std::thread::sleep(DLG_TICK);
                    }
                    Err(other) => panic!("{name}: the owner-name queue {other:?}"),
                }
            }
            inbox
        })
    };
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(DLG_ITEM),
                part_id: section.prim,
                asset_id: Uuid::nil(),
            },
            section.source().as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    stop.store(true, Ordering::Release);
    let inbox = responder.join().expect("the responder ran");
    let mut jobs = Vec::new();
    while let Ok(job) = job_rx.try_recv() {
        jobs.push(job);
    }
    // The send runs on the frame's loop when the answer lands, and the parked
    // call's reply is what releases the script; both are behind the drive that
    // the start's hold waited for, but the frame's own frames are what put the
    // packet on the door, and a test reading the door next has to see it there.
    wait_frames(frame, 3);
    let mut notes = Vec::new();
    let mut wait = DLG_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = DLG_SETTLE;
    }
    DlgRun {
        outcome,
        notes,
        inbox,
        jobs,
    }
}

/// The owner's name the recording carries, as the pair the region's owner-name
/// worker would have resolved for the recording's one root.
///
/// The text-box sections carry no pair of their own: `SendTextBoxRequest`'s two
/// name fields are not part of the six-argument `SendTextBoxToUser` the tool
/// records (`IDialogModule.cs` 201-202 at Pin10), and the fixture does not
/// witness the lookup at all — it witnesses the encoding once names are
/// supplied, which is what the review's round recorded. `dialog-present` does
/// carry the owner's pair, on its `dlg owner-first` and `dlg owner-last` lines,
/// for the one `scene` line's owner — the key every section in the recording
/// seats — so the pair comes off the record and not off this file.
fn dlg_owner_pair(recording: &[DlgSection]) -> (String, String) {
    let section = dlg_section(recording, "dialog-present");
    let send = section
        .dialog
        .as_ref()
        .expect("dialog-present: the section records no send");
    let name = |bytes: Vec<u8>| {
        String::from_utf8(bytes)
            .unwrap_or_else(|error| panic!("dialog-present: the owner's name is not text: {error}"))
    };
    (
        name(send.owner_first.clone()),
        name(send.owner_last.clone()),
    )
}

/// A reach the frame holds and nothing calls. These witnesses answer the jobs
/// themselves out of the inbox, so what a reach answers is not their subject;
/// the reach is the precondition for a job being posted at all. The region with
/// no reach is `a_region_with_no_owner_reach_sends_no_box_and_still_sleeps`'s,
/// and that one installs nothing.
struct DlgUnconsultedOwners;

impl OwnerNames for DlgUnconsultedOwners {
    fn owner_name(
        &self,
        _scope: Uuid,
        _owner: Uuid,
        _group: Uuid,
    ) -> crate::owner_names::OwnerNameFuture<'_, Option<(String, String)>> {
        Box::pin(async { None })
    }
}

/// The frame's owner-name queue, taken once. Every replay that reads a text box
/// off the door takes it here, because the send no longer runs on the call's
/// frame and the queue is the only place a job can wait. The reach goes in with
/// it, before the scripts start: the frame posts no job for a region that
/// installed none, so a witness that installed nothing would read an empty queue
/// and pass for a lookup miss rather than for the stance it meant to test.
fn dlg_owner_inbox(frame: &TerrainFrame) -> OwnerNameInbox {
    frame
        .set_owner_names(Some(Arc::new(DlgUnconsultedOwners) as Arc<dyn OwnerNames>))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame installs the reach");
    frame
        .owner_name_inbox()
        .expect("the frame's owner-name queue is handed out once")
}

/// How many times this process has refused the owner-name queue, read off
/// `ferroan-diag`'s counter. The counter is process-global and another test in
/// this binary can fire the same bound, so a caller compares a delta and not a
/// value — the shape `attachment_save.rs`'s drop counter takes.
fn dlg_owner_name_refusals() -> u64 {
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| {
            line.strip_prefix(
                "ferroan_limit_hits_total{limit=\"region.owner-name-jobs\",action=\"refuse\"} ",
            )
            .and_then(|count| count.trim().parse().ok())
        })
        .unwrap_or(0)
}

/// The start's answer against the recording's `wake` and `run-state`: the
/// sleep the recording's wake reads, the state its run state names, the says
/// its `said` lines carry, and nothing else — the handler's sends are the
/// door's to compare.
fn dlg_assert(name: &str, outcome: &RegionScriptOutcome, section: &DlgSection) {
    let wake: f32 = if section.wake == "none" {
        0.0
    } else {
        section.wake.parse::<f32>().unwrap_or_else(|error| {
            panic!(
                "the {} section's wake is not a number: {error}",
                section.name
            )
        }) / 1000.0
    };
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            ran_changed,
            says,
            sleep,
            finished,
            ..
        } => {
            assert_eq!(
                *sleep, wake,
                "{name}: the park is not the wake the recording carries"
            );
            if section.run_state == "Sleeping" {
                // The script is parked inside the sleep its own call left, so
                // the start sequence did not run to its end and `state_entry`
                // did not run to completion — the instant-message recording's
                // own read of these three.
                assert!(
                    !finished,
                    "{name}: the start ran to its end, and the recording leaves the script Sleeping: {outcome:?}"
                );
                assert!(
                    !ran_state_entry,
                    "{name}: state_entry ran to completion, and the recording leaves the script Sleeping: {outcome:?}"
                );
            } else {
                assert_eq!(
                    section.run_state, "Waiting",
                    "{name}: the recording's run state is neither Sleeping nor Waiting"
                );
                assert!(
                    *finished,
                    "{name}: the start did not run to its end, and the recording leaves the script Waiting: {outcome:?}"
                );
                assert!(
                    *ran_state_entry,
                    "{name}: state_entry did not run to completion, and the recording leaves the script Waiting: {outcome:?}"
                );
            }
            assert!(
                !ran_changed,
                "{name}: a changed() ran, and the sections' scripts have none: {outcome:?}"
            );
            assert_eq!(
                says.len(),
                section.says.len(),
                "{name}: the start said {} lines, and the recording carries {}",
                says.len(),
                section.says.len()
            );
            for (got, want) in says.iter().zip(section.says.iter()) {
                assert_eq!(
                    got.channel, want.0,
                    "{name}: a shout went on channel {}, not the recording's",
                    got.channel
                );
                assert_eq!(
                    got.message, want.1,
                    "{name}: a shout's text is not the recording's"
                );
            }
        }
        other => panic!("{name}: the section did not start: {other:?}"),
    }
}

/// No fault and no kill on the run: every section of this family answers its
/// calls, and only a bound refusal stops the script.
fn dlg_assert_alive(name: &str, notes: &[RegionNote]) {
    assert!(
        !notes
            .iter()
            .any(|note| matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "{name}: the script stopped: {notes:?}"
    );
}

/// One dialog send against the recording's, each one a value the recording
/// read from its own run and none of them a constant the two sides could agree
/// on by accident.
fn dlg_compare_send(name: &str, got: &DialogRequest, want: &DlgSend) {
    assert_eq!(
        got.object_name.as_bytes(),
        want.object_name.as_slice(),
        "{name}: the object-name is not the prim's"
    );
    assert_eq!(
        got.object_id, want.object_id,
        "{name}: the object-id is not the part's"
    );
    assert_eq!(
        got.owner_id, want.owner_id,
        "{name}: the owner-id is not the part's owner"
    );
    assert_eq!(
        got.owner_first.as_bytes(),
        want.owner_first.as_slice(),
        "{name}: the owner-first is not the seated owner's"
    );
    assert_eq!(
        got.owner_last.as_bytes(),
        want.owner_last.as_slice(),
        "{name}: the owner-last is not the seated owner's"
    );
    want.message.matches(got.message.as_bytes(), name);
    assert_eq!(
        got.texture, want.texture,
        "{name}: the texture is not the body's UUID.Zero"
    );
    assert_eq!(
        got.channel, want.channel,
        "{name}: the channel is not the call's own"
    );
    assert_eq!(
        got.buttons.len(),
        want.buttons,
        "{name}: the button count is not the pin's"
    );
    for (index, (got_label, want_label)) in got.buttons.iter().zip(want.labels.iter()).enumerate() {
        assert_eq!(
            got_label.as_bytes(),
            want_label.as_slice(),
            "{name}: button {index} is not the pin's rendering"
        );
    }
}

/// One text-box send against the recording's.
fn dlg_compare_box(name: &str, got: &TextBoxRequest, want: &TboxSend) {
    assert_eq!(
        got.avatar, want.avatar,
        "{name}: the avatar is not the key the call named"
    );
    want.message.matches(got.message.as_bytes(), name);
    assert_eq!(
        got.channel, want.channel,
        "{name}: the channel is not the call's own"
    );
    assert_eq!(
        got.object_name.as_bytes(),
        want.name.as_slice(),
        "{name}: the name is not the prim's"
    );
    assert_eq!(
        got.object_id, want.object_id,
        "{name}: the object-id is not the part's"
    );
    assert_eq!(
        got.owner_id, want.owner_id,
        "{name}: the owner-id is not the part's owner"
    );
}

/// One URL send against the recording's.
fn dlg_compare_url(name: &str, got: &UrlRequest, want: &UrlSend) {
    assert_eq!(
        got.avatar, want.avatar,
        "{name}: the avatar is not the key the call named"
    );
    assert_eq!(
        got.object_name.as_bytes(),
        want.object_name.as_slice(),
        "{name}: the object-name is not the prim's"
    );
    assert_eq!(
        got.object_id, want.object_id,
        "{name}: the object-id is not the part's"
    );
    assert_eq!(
        got.owner_id, want.owner_id,
        "{name}: the owner-id is not the part's owner"
    );
    assert_eq!(
        got.group_owned, want.group_owned,
        "{name}: the group-owned flag is not the body's false"
    );
    want.message.matches(got.message.as_bytes(), name);
    assert_eq!(
        got.url.as_bytes(),
        want.url.as_slice(),
        "{name}: the url is not the call's own"
    );
}

fn dlg_section<'a>(recording: &'a [DlgSection], name: &str) -> &'a DlgSection {
    recording
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

/// The two inline sends: the target and the owner seated as the pin's rigs
/// seat them, every field of the one dialog compared, the send addressed to
/// the key the section's own script names — the recording's `SendDialog`
/// capture carries no avatar id, so the recipient is the one field no
/// comparison of the record can pin — the 1 s parked, and the bound
/// section's twelve labels of twenty-four units whole on the record: the case
/// that tells a bound read at eleven or twenty-three from this one.
#[test]
fn the_dialog_send_sections_match_the_phlox_recording() {
    let recording = dlg_recording();
    for name in ["dialog-present", "dialog-bound"] {
        let section = dlg_section(&recording, name);
        assert!(
            section.module && section.target,
            "{name}: the pin ran without a module or a target"
        );
        let key = dlg_script_key(section.source());
        let target = Uuid::parse_str(&key)
            .unwrap_or_else(|error| panic!("{name}: the script's key is not a uuid: {error}"));
        let door = Arc::new(SpyDoor::default());
        let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
        dlg_seat(&frame, target, "testfirstname", "testlastname");
        let want = section
            .dialog
            .as_ref()
            .expect("{name}: the recording carries no dialog");
        let owner_first = String::from_utf8(want.owner_first.clone()).unwrap();
        let owner_last = String::from_utf8(want.owner_last.clone()).unwrap();
        assert!(
            !owner_first.is_empty() && !owner_last.is_empty(),
            "{name}: the send sections seat the owner, and the record's name split is empty"
        );
        dlg_seat(&frame, section.owner, &owner_first, &owner_last);
        let (outcome, notes) = dlg_start(&frame, section);
        dlg_assert(name, &outcome, section);
        dlg_assert_alive(name, &notes);
        let sent = door.taken_dialogs();
        assert_eq!(
            sent.len(),
            section.sends,
            "{name}: the handler sent a different count of dialogs"
        );
        let send = sent.first().expect("{name}: nothing was sent");
        assert_eq!(
            send.avatar, target,
            "{name}: the dialog is not addressed to the key the section's script names"
        );
        dlg_compare_send(name, send, want);
    }
}

/// The `ScriptDialog` packets one feed holds, in the order they were sent, and
/// nothing else the feed carries: a viewer's feed also holds the packets an
/// arrival writes, and the claim here is about the family's own sends.
fn dlg_dialogs_on(feed: &crate::terse::ViewerFeed) -> Vec<ferroan_protocol::msgs::ScriptDialog> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            crate::AvatarPacket::ScriptDialog(dialog) => Some(*dialog),
            _ => None,
        })
        .collect()
}

/// The production door's way to one viewer: the family's sends leave the frame
/// on the seated viewer's own feed and nowhere else. The section runs on a frame
/// with **no** test door over it — the door `scene_open` opens every scene with,
/// and the one a shipped region runs — so the packet is read off the feed a real
/// viewer holds rather than off a spy, and every field the recording carries is
/// read off the packet that viewer would have been sent. The owner is seated
/// beside the target and takes no send: the handler names the target, and the
/// pin's `ControllingClient` is the target's client (1764-1773).
#[test]
fn the_production_door_sends_to_the_seated_viewer_s_feed() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "dialog-present");
    let key = dlg_script_key(section.source());
    let target = Uuid::parse_str(&key).unwrap_or_else(|error| {
        panic!("{}: the script's key is not a uuid: {error}", section.name)
    });
    let frame = dlg_bare_frame(section);
    let target_feed = dlg_seat_with_feed(&frame, target, "testfirstname", "testlastname");
    let want = section
        .dialog
        .as_ref()
        .expect("the recording carries no dialog");
    let owner_first = String::from_utf8(want.owner_first.clone()).unwrap();
    let owner_last = String::from_utf8(want.owner_last.clone()).unwrap();
    let owner_feed = dlg_seat_with_feed(&frame, section.owner, &owner_first, &owner_last);

    let (outcome, notes) = dlg_start(&frame, section);
    dlg_assert(&section.name, &outcome, section);
    dlg_assert_alive(&section.name, &notes);

    let dialogs = dlg_dialogs_on(&target_feed);
    assert_eq!(
        dialogs.len(),
        section.sends,
        "{}: the named viewer's feed took a different count of dialogs than the recording sent",
        section.name
    );
    assert!(
        dlg_dialogs_on(&owner_feed).is_empty(),
        "{}: the send reached the owner's feed as well as the target's",
        section.name
    );
    for dialog in &dialogs {
        assert_eq!(
            dialog.data.object_id, want.object_id,
            "the packet names a different object than the recording sent"
        );
        assert_eq!(
            ferroan_protocol::field_str(&dialog.data.object_name).as_bytes(),
            want.object_name.as_slice(),
            "the packet carries a different object name"
        );
        assert_eq!(
            ferroan_protocol::field_str(&dialog.data.first_name),
            owner_first,
            "the packet carries the owner's first name from somewhere but the record"
        );
        assert_eq!(
            ferroan_protocol::field_str(&dialog.data.last_name),
            owner_last,
            "the packet carries the owner's last name from somewhere but the record"
        );
        assert_eq!(
            dialog.data.chat_channel, want.channel,
            "the packet carries a different channel"
        );
        assert_eq!(
            dialog.data.image_id, want.texture,
            "the packet carries a different texture"
        );
        want.message.matches(
            ferroan_protocol::field_str(&dialog.data.message).as_bytes(),
            &section.name,
        );
        assert_eq!(
            dialog.buttons.len(),
            want.buttons,
            "the packet carries a different count of buttons"
        );
        for (index, (button, label)) in dialog.buttons.iter().zip(want.labels.iter()).enumerate() {
            assert_eq!(
                ferroan_protocol::field_str(&button.button_label).as_bytes(),
                label.as_slice(),
                "{}: button {index} carries a different label",
                section.name
            );
        }
        assert_eq!(
            dialog.owner_data.len(),
            1,
            "3282-3286: exactly one owner block"
        );
        assert_eq!(
            dialog.owner_data[0].owner_id, want.owner_id,
            "the packet names a different owner"
        );
    }
}

/// The dialog request one send takes, with the fields [`crate::dialog_seats`]'s
/// own tests use, so the packet read off the feed below is the packet the
/// production door builds from a handler's request.
fn dlg_send_request(avatar: Uuid) -> DialogRequest {
    DialogRequest {
        avatar,
        object_name: "Dialog Object".to_owned(),
        object_id: Uuid::from_u128(11),
        owner_id: Uuid::from_u128(12),
        owner_first: "Test".to_owned(),
        owner_last: "Avatar".to_owned(),
        message: "Choose a button".to_owned(),
        texture: Uuid::from_u128(13),
        channel: 7,
        buttons: vec!["One".to_owned(), "Two".to_owned()],
    }
}

/// The frame's two ends of the seat: `Request::Attach` puts the viewer's feed
/// under the avatar the handlers name, and `Request::Remove` takes it back out,
/// so a send that arrives after a departure reaches nobody rather than a
/// departed circuit. Both run the frame's own request path over the production
/// pair [`crate::dialog_seats::production`] builds — the pair `scene_open` opens
/// every scene with — because no production path leaves a seat behind to
/// observe: after `Remove` the presence is gone too, and the family's handlers
/// turn an absent avatar away at their presence gate (1746-1747) without a send
/// to watch for.
#[test]
fn the_frame_seats_a_viewer_and_takes_the_seat_on_departure() {
    let mut scene = object_scene(vec![], crate::culling::settings(false, false, 5000.0, 32.0));
    let (seats, door) = crate::dialog_seats::production();
    scene.dialog_seats = Arc::clone(&seats);
    let agent = Uuid::from_u128(0x368_0001);
    let feed = Arc::new(crate::terse::ViewerFeed::new(
        crate::terse::AvatarBoard::default(),
    ));

    let (reply, attached) = pending();
    assert!(
        answer(
            Request::Attach {
                agent,
                link: dlg_link(Arc::clone(&feed), "Test", "Avatar"),
                reply,
            },
            &mut scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the frame stopped on the attach"
    );
    let _ = attached.blocking_wait().unwrap();
    assert!(
        dlg_dialogs_on(&feed).is_empty(),
        "the attach itself wrote a dialog-family packet"
    );

    let request = dlg_send_request(agent);
    assert!(
        door.send_dialog(&request).is_ok(),
        "the door refused an avatar the frame had just seated"
    );
    let sent = dlg_dialogs_on(&feed);
    assert_eq!(
        sent.len(),
        1,
        "the seated viewer's feed did not take the send"
    );
    assert_eq!(
        sent[0].data.object_id,
        Uuid::from_u128(11),
        "the packet is not this request's"
    );
    assert_eq!(
        sent[0].data.chat_channel, 7,
        "the packet carries another channel"
    );
    assert_eq!(
        sent[0].buttons.len(),
        2,
        "the packet carries another button count"
    );

    let (leave, left) = pending();
    assert!(
        answer(
            Request::Remove {
                agent,
                owner: None,
                reply: leave,
            },
            &mut scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the frame stopped on the remove"
    );
    let _ = left.blocking_wait().unwrap();
    assert!(
        door.send_dialog(&request).is_ok(),
        "an avatar the region holds no viewer for is the pin's null client, not a refusal"
    );
    assert!(
        dlg_dialogs_on(&feed).is_empty(),
        "a send after the departure reached a viewer that had left"
    );
}

/// The deferred send: the pin's `NeedsService` defers this one and its null
/// account answers the empty owner names, while Ferroan — which holds no
/// account service and no cache — runs the body inline and reads the same
/// empties off the absent presence (docs/found/Q367.md, F1). The target is
/// seated and the owner is not, the fields compared, the send addressed to
/// the seated target's key, the empty list's button the pin's uppercase `OK`.
#[test]
fn the_deferred_empty_list_section_answers_inline() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "dialog-empty-list");
    assert!(
        section.module && section.target,
        "dialog-empty-list: the pin ran without a module or a target"
    );
    let key = dlg_script_key(section.source());
    let target = Uuid::parse_str(&key).unwrap_or_else(|error| {
        panic!("dialog-empty-list: the script's key is not a uuid: {error}")
    });
    let want = section
        .dialog
        .as_ref()
        .expect("dialog-empty-list: the recording carries no dialog");
    assert!(
        want.owner_first.is_empty() && want.owner_last.is_empty(),
        "dialog-empty-list: the owner is not seated, and the record carries a name"
    );
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    dlg_seat(&frame, target, "testfirstname", "testlastname");
    let (outcome, notes) = dlg_start(&frame, section);
    dlg_assert("dialog-empty-list", &outcome, section);
    dlg_assert_alive("dialog-empty-list", &notes);
    let sent = door.taken_dialogs();
    assert_eq!(sent.len(), 1, "dialog-empty-list: the handler did not send");
    assert_eq!(
        sent[0].avatar, target,
        "dialog-empty-list: the dialog is not addressed to the key the section's script names"
    );
    dlg_compare_send("dialog-empty-list", &sent[0], want);
    assert_eq!(
        want.labels.len(),
        1,
        "dialog-empty-list: the empty list is not the pin's one button"
    );
    assert_eq!(
        want.labels[0],
        b"OK".to_vec(),
        "dialog-empty-list: the empty list's button is not the pin's uppercase OK"
    );
}

/// The four refusals: a key the pin's `UUID.TryParse` refuses, thirteen
/// buttons, a blank label and a twenty-five-unit label. Each shouts its exact
/// text on DEBUG_CHANNEL and leaves the script Waiting with nothing on the
/// clock — the chat throttle having been off for the run, the `ChatSleep`
/// 15 ms behind every shout does not appear (docs/found/Q367.md, F3).
#[test]
fn the_dialog_refusals_shout_their_exact_text() {
    let recording = dlg_recording();
    for name in [
        "dialog-bad-key",
        "dialog-13-buttons",
        "dialog-blank-label",
        "dialog-25-label",
    ] {
        let section = dlg_section(&recording, name);
        assert!(
            !section.module && !section.target,
            "{name}: the pin ran with a module or a target"
        );
        // No door installed, the recording's own moduleless stance: the
        // handler's refusals answer before its door read anyway, and the
        // send is the door's to carry — there is none to carry it here.
        let frame = dlg_frame(section, None);
        let (outcome, notes) = dlg_start(&frame, section);
        dlg_assert(name, &outcome, section);
        dlg_assert_alive(name, &notes);
        assert_eq!(
            section.says.len(),
            1,
            "{name}: the refusal carries no shout"
        );
        assert!(
            String::from_utf8_lossy(&section.says[0].1).contains("LSL Runtime Error:"),
            "{name}: the shout is not the pin's LSLError composition"
        );
    }
}

/// The absent avatar: the presence gate (1746-1747) returns with neither
/// shout nor sleep — the one refusal of the family that is silent, and what
/// tells the pin's null-presence answer from its `TryParse` refusals.
#[test]
fn the_absent_avatar_is_neither_sent_nor_shouted() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "dialog-absent-avatar");
    // The recording's moduleless, presenceless stance; the child test beside
    // these is the one that installs a door and proves the gate turns the
    // avatar away before the door read.
    let frame = dlg_frame(section, None);
    let (outcome, notes) = dlg_start(&frame, section);
    dlg_assert("dialog-absent-avatar", &outcome, section);
    dlg_assert_alive("dialog-absent-avatar", &notes);
    assert!(
        section.says.is_empty(),
        "dialog-absent-avatar: the gate shouted, and the pin's returns silently"
    );
}

/// The text box's send: the module's capture compared field for field — the
/// avatar, the message, the channel, the prim's name and id and the part's
/// owner — with the recording's target seated. The capture records those six
/// fields of what the module handed `LLClientView.SendTextBoxRequest` and no
/// owner name pair (`tools/script-oracle/Sets/Dialog.cs` 217, 707-713), so the
/// pair this test answers with is the one `dialog-present` recorded for the same
/// owner key — the only place in the recording a resolved pair appears — and the
/// bytes it encodes to are witnessed by `fixtures/dialog-bytes/dialog-bytes.txt`'s
/// `ll-textbox-basic`.
///
/// The seat is the **target's** and not the owner's, and the two are different
/// questions. The target is seated because `DialogModule.SendTextBoxToUser`
/// (166-178 at Pin10) reads `GetScenePresence(avatarid)` at 169 and returns on a
/// null before the lookup at 172, so a call naming a viewer this region holds no
/// presence for sends nothing and still takes 1787's second — FIX 2's gate, and
/// the probe the review ran measured it. The owner is deliberately **not**
/// seated: the pin's `GetOwnerName` (`SceneObjectGroup.cs` 6973-6998) reads the
/// group record for a group-owned root and the account service otherwise and
/// never the presence, so an owner this region holds no viewer for still gets
/// its box; the gate the frame used to run read that presence and dropped it,
/// which is the divergence Q368's first round fixed.
#[test]
fn the_text_box_send_section_matches_the_phlox_recording() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    assert!(section.module, "textbox-send: the pin ran without a module");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let pair = dlg_owner_pair(&recording);
    // The seat's look is not read on this path — `llTextBox` takes the owner's
    // pair from the lookup and not from the presence — so the family's usual
    // test pair stands in for the recording's owner.
    dlg_seat(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    let run = dlg_start_answering(
        &frame,
        section,
        dlg_owner_inbox(&frame),
        Some(pair.clone()),
        "textbox-send",
    );
    dlg_assert("textbox-send", &run.outcome, section);
    dlg_assert_alive("textbox-send", &run.notes);
    assert_eq!(
        run.jobs.len(),
        1,
        "textbox-send: one call posted {} owner-name jobs, and the script calls once",
        run.jobs.len()
    );
    let sent = door.taken_boxes();
    assert_eq!(
        sent.len(),
        section.sends,
        "textbox-send: the handler sent a different count of text boxes"
    );
    let send = sent.first().expect("textbox-send: nothing was sent");
    dlg_compare_box(
        "textbox-send",
        send,
        section.tbox.as_ref().expect("textbox-send: no record"),
    );
    assert_eq!(
        (send.owner_first.as_str(), send.owner_last.as_str()),
        (pair.0.as_str(), pair.1.as_str()),
        "textbox-send: the send does not carry the pair the lookup resolved"
    );
}

/// The gate's false branch (1786 → `DialogModule.SendTextBoxToUser` 166-178,
/// over `SceneObjectGroup.GetOwnerName` 6973-6998 at Pin10): the pin sends
/// nothing when the owner's name does not resolve, and the 1 s at 1787 is still
/// due. Ferroan's miss is the region answering the job with `None` — an account
/// the user service does not hold, which is what `UserManagementModule.cs`
/// 1024-1037 records — and the same branch is the one it takes: no send, no
/// shout, and the script parks exactly as long. What the branch is no longer
/// decided by is the owner's presence.
///
/// The **target** is seated, as the send section's is: the miss is 172's and not
/// 169's, and a call the presence gate turned away would take the same silent
/// branch for a different reason and pass without witnessing it.
#[test]
fn a_lookup_miss_sends_no_text_box_and_still_sleeps() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    // The seat's look is not read on this path — `llTextBox` takes the owner's
    // pair from the lookup and not from the presence — so the family's usual
    // test pair stands in for the recording's owner.
    dlg_seat(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    let run = dlg_start_answering(
        &frame,
        section,
        dlg_owner_inbox(&frame),
        None,
        "textbox-send",
    );
    dlg_assert("textbox-send", &run.outcome, section);
    dlg_assert_alive("textbox-send", &run.notes);
    assert_eq!(
        section.wake, "1000",
        "textbox-send: the recording does not carry the send's sleep"
    );
    assert_eq!(
        run.jobs.len(),
        1,
        "textbox-send: the miss was not a lookup at all ({} jobs)",
        run.jobs.len()
    );
    assert!(
        door.taken_boxes().is_empty(),
        "a lookup the region answered with no pair was sent a text box"
    );
    assert!(
        section.says.is_empty(),
        "textbox-send: the false branch shouted, and the pin's sends nothing silently"
    );
}

/// A region that ports neither owner-identity service, so the start installed no
/// reach: the groups connector answered no setup gate and there is no
/// `[UserAccountService] UserAccountServerURI`. The pin answers the same stance
/// false — `SceneObjectGroup.GetOwnerName` (`SceneObjectGroup.cs` 6973-6998 at
/// Pin10) takes 6980's `groups is not null` and, past it, 6992's unguarded
/// `m_scene.UserManagementModule`, the null this row records at
/// `docs/tranquillity-bugs/tb454-getownername-dereferences-a-null-usermanagementmodule.md` —
/// and `DialogModule.SendTextBoxToUser` (166-178) sends only on true, so the
/// branch is no send while `LSLSystemAPI.cs` 1787's second is still due. The
/// frame answers it here and queues nothing: no worker drains a queue this
/// region never opened, so a job would sit in it, and a queue that fills reports
/// `region.owner-name-jobs` about a region that installed nothing — a bound read
/// as a fault rather than as a stance.
///
/// The target is seated, and the call still parks on nothing: the reach gate
/// stands **after** FIX 2's presence gate at `DialogModule.cs` 169, so a call
/// this region holds no viewer for answers there and this test would pass without
/// ever reaching the stance it names.
#[test]
fn a_region_with_no_owner_reach_sends_no_box_and_still_sleeps() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    // The seat's look is not read on this path — `llTextBox` takes the owner's
    // pair from the lookup and not from the presence — so the family's usual
    // test pair stands in for the recording's owner.
    dlg_seat(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    // No `set_owner_names` and no `dlg_owner_inbox`: the frame's reach stays
    // `None`, which is the stance a start with neither service installs. The
    // call answers with 1787's second and queues nothing, so no responder thread
    // is needed and `dlg_start` does not deadlock.
    let (outcome, notes) = dlg_start(&frame, section);
    dlg_assert("textbox-send", &outcome, section);
    dlg_assert_alive("textbox-send", &notes);
    assert_eq!(
        section.wake, "1000",
        "textbox-send: the recording does not carry the send's sleep"
    );
    assert!(
        door.taken_boxes().is_empty(),
        "a region with no owner-identity reach was sent a text box"
    );
    assert!(
        section.says.is_empty(),
        "textbox-send: the false branch shouted, and the pin's sends nothing silently"
    );
    let mut inbox = frame
        .owner_name_inbox()
        .expect("the frame's owner-name queue is handed out once");
    assert!(
        matches!(
            inbox.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "a region that installed no owner-identity reach still queued a job nobody drains"
    );
}

/// What leaves the frame on a text box: the job's two keys and the deferred
/// send's six fields. The region reads the keys off the job — `SceneObjectGroup.GetOwnerName`
/// (6973-6998 at Pin10) takes the **root**'s `OwnerID` and `GroupID` and runs the
/// group record for a group-owned root, the recording's one prim being its own
/// root, so its pair is the pair a child's root would supply
/// (`a_child_prims_lookup_keys_come_from_its_root`) — and the send carries the
/// host's fields the part gave at 1786, so a part deleted or renamed while the
/// lookup runs still sends what the recording says was sent, as the pin's
/// already-queued packet does. The job is read off the run's own record of what
/// it posted, forwarded before the responder answered it; the run answers with no
/// pair, so the door has seen nothing and the send is witnessed as the answer's
/// and not the call's.
#[test]
fn the_owner_name_job_carries_the_part_s_keys_and_the_deferred_send() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    // The seat's look is not read on this path — `llTextBox` takes the owner's
    // pair from the lookup and not from the presence — so the family's usual
    // test pair stands in for the recording's owner.
    dlg_seat(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    let run = dlg_start_answering(
        &frame,
        section,
        dlg_owner_inbox(&frame),
        None,
        "textbox-send",
    );
    dlg_assert("textbox-send", &run.outcome, section);
    dlg_assert_alive("textbox-send", &run.notes);
    let [job] = run.jobs.as_slice() else {
        panic!(
            "textbox-send: one call posted {} owner-name jobs",
            run.jobs.len()
        );
    };
    assert!(
        door.taken_boxes().is_empty(),
        "a lookup the region answered with no pair was sent a text box"
    );
    let want = section.tbox.as_ref().expect("textbox-send: no record");
    assert_eq!(
        job.owner, section.owner,
        "the job does not carry the part's owner key"
    );
    assert_eq!(
        job.group,
        Uuid::nil(),
        "the job carries a group key for a root the recording holds no group for"
    );
    assert_eq!(
        job.send.avatar, want.avatar,
        "the deferred send's avatar is not the key the call named"
    );
    assert_eq!(
        job.send.channel, want.channel,
        "the deferred send's channel is not the call's own"
    );
    assert_eq!(
        job.send.object_id, want.object_id,
        "the deferred send's object-id is not the part's"
    );
    assert_eq!(
        job.send.owner_id, want.owner_id,
        "the deferred send's owner-id is not the part's owner"
    );
    assert_eq!(
        job.send.object_name.as_bytes(),
        want.name.as_slice(),
        "the deferred send's name is not the prim's"
    );
    want.message
        .matches(job.send.message.as_bytes(), "textbox-send");
}

/// The lookup keys are the root's and the packet's fields are the calling
/// part's (Q368's review round, FIX 1). `SceneObjectPart.GetOwnerName`
/// (`SceneObjectPart.cs` 6217-6225 at Pin10 `7dbaf74dd6`) hands the call to
/// `ParentGroup`, and `SceneObjectGroup.GetOwnerName` (6973-6998) compares
/// `RootPart.OwnerID` with `RootPart.GroupID` and reads the pair off the root,
/// so a child prim in a group-owned link looks its owner up under the group's
/// key whatever the child itself carries. A job carrying the child's zero group
/// instead fails the group test and asks the account service for a resident
/// under the group UUID, which misses and drops the box — the probe the review
/// ran. The packet's three fields stay the calling part's, because 1786 passes
/// `m_host`'s name, UUID and owner: the child names itself and the root
/// supplies the identity.
///
/// The call is posted and not waited on, because it **parks** (FIX 4) and the
/// job it posted is what this test reads: the answer comes last, after the job,
/// which is the order the pin runs in. The target is seated for FIX 2's gate,
/// which stands before the lookup and would post no job at all for a viewer this
/// frame holds no seat for.
#[test]
fn a_child_prims_lookup_keys_come_from_its_root() {
    let owner = Uuid::from_u128(DLG_LINK_OWNER);
    let child = Uuid::from_u128(DLG_LINK_CHILD);
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_linked_frame(Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let mut inbox = dlg_owner_inbox(&frame);
    dlg_seat(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    let rx = dlg_post_scene_call(&frame, dlg_text_box_call(child));
    let job = dlg_job(&mut inbox, "the child's call");
    assert_eq!(
        job.owner, owner,
        "the job's owner key is not the calling part's owner"
    );
    assert_eq!(
        job.group, owner,
        "the job carries the child's own group key and not its root's: a group-owned \
         root whose child carries no group is looked up as a resident account under \
         the group UUID, which misses and drops the box"
    );
    assert_eq!(
        job.send.object_id, child,
        "the packet does not name the calling part"
    );
    assert_eq!(
        job.send.object_name.as_bytes(),
        b"child prim",
        "the packet does not carry the calling part's name"
    );
    assert_eq!(
        job.send.owner_id, owner,
        "the packet's owner is not the calling part's own owner"
    );
    assert!(
        door.taken_boxes().is_empty(),
        "the box went before the region answered the lookup"
    );
    frame
        .owner_name_resolved(job, None)
        .expect("the frame is running");
    assert_eq!(
        rx.recv_timeout(DLG_WAIT)
            .expect("the parked call was not answered"),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        },
        "the child's call was not answered with the pin's 1 s"
    );
}

/// One deferral at a time — which is also why the queue's depth is no longer
/// reachable through `llTextBox`. FIX 4 parks the call, the region runs one
/// script thread (D6) and the bridge refuses a second concurrent caller
/// (`ferroan_scripting::scene::FrameBridge::in_flight`), so a frame holds at most
/// one parked text box and the queue at most one job: `OWNER_NAME_JOBS` is now
/// defence in depth and not a bound a script can reach, and
/// `docs/limits/region.owner-name-jobs.md` records that. The `Full` arm's
/// readout stays in the frame beside the `Closed` arm's — no worker holds the
/// queue, which a region shutdown can reach — because `try_send` has to be
/// answered either way and a bound that reports nothing is a bound nobody can
/// see hit.
///
/// What the guard answers is the pin's own false branch: a second `llTextBox`
/// arriving while the first one's lookup is parked gets no send and no queueing
/// behind it, and 1787's second — the pin's own second call would find the module
/// busy and not queue behind the first.
#[test]
fn a_second_text_box_while_one_lookup_is_parked_queues_nothing() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let mut inbox = dlg_owner_inbox(&frame);
    dlg_seat(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    let before = dlg_owner_name_refusals();
    let parked = dlg_post_scene_call(&frame, dlg_text_box_call(section.prim));
    let job = dlg_job(&mut inbox, "the parked call");
    assert_eq!(
        dlg_scene_call(&frame, dlg_text_box_call(section.prim)),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        },
        "the call behind a parked one was not answered with the pin's 1 s"
    );
    assert_eq!(
        dlg_owner_name_refusals(),
        before,
        "the collision reported the queue's depth, which it did not reach"
    );
    assert!(
        matches!(
            inbox.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "a second job queued behind a parked call, and the landing answer would \
         reply to the wrong script"
    );
    assert!(
        door.taken_boxes().is_empty(),
        "the collision sent a text box with nobody to answer it"
    );
    frame
        .owner_name_resolved(job, Some(dlg_owner_pair(&recording)))
        .expect("the frame is running");
    assert_eq!(
        parked
            .recv_timeout(DLG_WAIT)
            .expect("the parked call was not answered"),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        },
        "the parked call was not answered with the pin's 1 s"
    );
    assert_eq!(
        door.taken_boxes().len(),
        1,
        "the parked call's own box did not go when its lookup was answered"
    );
}

/// The bound's new place. The text box's door refusal used to stop the script,
/// because the send ran inside the call. The send is now the **answer's** (FIX
/// 4), so a refusal on it can only drop the box: the parked call is owed
/// `LSLSystemAPI.cs` 1787's second whatever the send did, which is the pin's own
/// null-client case at `DialogModule.cs` 174-175 — the module writes through a
/// `ControllingClient` it holds no bound on, and the script goes on. `Bound` is
/// Ferroan's own bound and not the pin's: the production door answers `Ok(())`
/// on every path, its `deliver_to` writing to the session it is handed and
/// reporting no error — so what this witnesses is the frame surviving the
/// refusal and the next call still being answered and parked.
#[test]
fn a_bound_refusal_after_the_lookup_leaves_the_frame_running() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    let frame = dlg_frame(section, Some(Arc::new(BoundDoor) as Arc<dyn DialogDoor>));
    let pair = dlg_owner_pair(&recording);
    dlg_seat(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    let run = dlg_start_answering(
        &frame,
        section,
        dlg_owner_inbox(&frame),
        Some(pair.clone()),
        "textbox-send",
    );
    dlg_assert("textbox-send", &run.outcome, section);
    dlg_assert_alive("textbox-send", &run.notes);
    let [job] = run.jobs.as_slice() else {
        panic!(
            "textbox-send: one call posted {} owner-name jobs",
            run.jobs.len()
        );
    };
    assert_eq!(
        job.send.avatar,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "the refused send does not name the seated target"
    );
    let mut inbox = run.inbox;
    assert_eq!(
        dlg_parked_text_box_call(
            &frame,
            dlg_text_box_call(section.prim),
            &mut inbox,
            Some(pair),
            "the refused send",
        ),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        },
        "the bound refusal on the answer took the frame's loop down"
    );
}

/// The review's probe, from the frame's end (FIX 2). It issued the call with its
/// target absent, seated the target, completed the lookup, and measured a viewer
/// receiving one dialog where Pin10 sends zero: `DialogModule.SendTextBoxToUser`
/// reads `GetScenePresence(avatarid)` at 169 and returns on a null **before**
/// the owner-name lookup at 172, so a call naming a viewer this region holds no
/// presence for never reaches the module's body, queues no lookup, and owes only
/// `LSLSystemAPI.cs` 1787's second.
///
/// The owner is seated beside the absent target on purpose. Seating the owner is
/// what Q368's first round fixed — the pin's `GetOwnerName` never reads the
/// presence, so an owner with no viewer still gets its box — and leaving the
/// target out is what this test measures: the two presences are different
/// questions and the frame used to read the wrong one. Seating the target *after*
/// the call changes nothing, because the pin's `sp` was null at 169 and its body
/// returned.
#[test]
fn a_text_box_to_a_viewer_with_no_seat_is_neither_sent_nor_queued() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    dlg_seat(&frame, section.owner, "testfirstname", "testlastname");
    let mut inbox = dlg_owner_inbox(&frame);
    let before = dlg_owner_name_refusals();
    assert_eq!(
        dlg_scene_call(&frame, dlg_text_box_call(section.prim)),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        },
        "the absent target's call was not answered with the pin's 1 s"
    );
    assert!(
        matches!(
            inbox.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "a call the presence gate turned away still queued an owner-name lookup"
    );
    assert_eq!(
        dlg_owner_name_refusals(),
        before,
        "the presence gate reported the queue's bound"
    );
    let late = dlg_seat_with_feed(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    wait_frames(&frame, 3);
    assert!(
        dlg_dialogs_on(&late).is_empty(),
        "a viewer seated after the call took the box the pin sends to no one"
    );
    assert!(
        door.taken_boxes().is_empty(),
        "a viewer seated after the call took the box the pin sends to no one"
    );
}

/// FIX 4's ordering on a parked call: the script resumes after the send or the
/// lookup miss and not after the queueing.
///
/// `LSLSystemAPI.cs` 1786-1787 at Pin10 `7dbaf74dd6` calls the module and only
/// then sleeps, and the module's own send is the lookup's answer
/// (`DialogModule.cs` 172-175), so a frame that answered the call when it took
/// the job let the script run its next statement — and, on a lookup slower than a
/// second, remove its reply listener — before the viewer saw the prompt. The
/// frame now parks the call and the answer is owed when the worker's reply lands,
/// which is the shape Q376's synchronous notecard read takes and the one
/// `SyscallShim.cs` 1145-1150 at Pin10 parks a script with for a synchronous read.
///
/// The witness needs no timing: the job landing in the queue proves the frame
/// took the call, and the receiver proving empty at that instant proves the call
/// was not answered while the lookup was still outstanding.
#[test]
fn the_script_resumes_after_the_lookup_and_not_after_the_queue() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let mut inbox = dlg_owner_inbox(&frame);
    dlg_seat(
        &frame,
        Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
        "testfirstname",
        "testlastname",
    );
    let rx = dlg_post_scene_call(&frame, dlg_text_box_call(section.prim));
    let job = dlg_job(&mut inbox, "the parked call");
    assert!(
        matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
        "the call was answered while its lookup was still in the queue, so the \
         script resumed before the viewer saw the prompt"
    );
    assert!(
        door.taken_boxes().is_empty(),
        "the box went before the region answered the lookup"
    );
    frame
        .owner_name_resolved(job, Some(dlg_owner_pair(&recording)))
        .expect("the frame is running");
    assert_eq!(
        rx.recv_timeout(DLG_WAIT)
            .expect("the parked call was not answered"),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        },
        "the parked call did not take the pin's 1 s once the lookup answered"
    );
    wait_frames(&frame, 3);
    assert_eq!(
        door.taken_boxes().len(),
        1,
        "the send the parked call was answered for never reached the door"
    );
}

/// FIX 2's binding on a parked call, on the production door and the review's own
/// probe: the target leaves while the lookup runs and a different viewer takes
/// its key — a re-attach — and the box goes to the feed the seat held at the
/// call and not to the one that holds the key on the answer.
///
/// The pin never reaches the second viewer. `sp` was the departing presence at
/// `DialogModule.cs` 169 and 174-175 write through `sp.ControllingClient`, the
/// client the module captured when it settled the viewer, so a viewer who arrives
/// during the lookup is a viewer the pin sends nothing to. Reading the registry
/// again on the answer — which is what the frame used to do — names whichever
/// viewer holds the key then, and that is the box the review measured.
#[test]
fn a_box_issued_before_a_viewer_arrived_never_reaches_them() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-send");
    // The production door, the one `scene_open` opens every scene with: the
    // subject here is which feed a send lands on, and a spy door has no feeds.
    let frame = dlg_bare_frame(section);
    let target = Uuid::parse_str(DLG_TARGET).expect("the recording's target key");
    let first = dlg_seat_with_feed(&frame, target, "testfirstname", "testlastname");
    let mut inbox = dlg_owner_inbox(&frame);
    let rx = dlg_post_scene_call(&frame, dlg_text_box_call(section.prim));
    let job = dlg_job(&mut inbox, "the parked call");
    // The target leaves and a different viewer takes its key, both while the
    // lookup is still outstanding.
    frame
        .remove(target)
        .unwrap()
        .blocking_wait()
        .expect("the frame is running");
    let late = dlg_seat_with_feed(&frame, target, "testfirstname", "testlastname");
    assert!(
        !Arc::ptr_eq(&first, &late),
        "the re-attached viewer holds the feed the call resolved, and the test \
         would witness nothing"
    );
    frame
        .owner_name_resolved(job, Some(dlg_owner_pair(&recording)))
        .expect("the frame is running");
    assert_eq!(
        rx.recv_timeout(DLG_WAIT)
            .expect("the parked call was not answered"),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        },
        "the parked call did not take the pin's 1 s once the lookup answered"
    );
    wait_frames(&frame, 3);
    assert_eq!(
        dlg_dialogs_on(&first).len(),
        1,
        "the feed the seat held at the call took no box"
    );
    assert!(
        dlg_dialogs_on(&late).is_empty(),
        "a viewer seated after the call took the box the pin sends to no one"
    );
}

/// The zero key: nothing sent and the 1 s still taken (1784) — the sleep's
/// place apart from the send's, which the recording's `wake` line and the
/// start's answer carry together.
#[test]
fn the_zero_key_sleeps_without_sending() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-null-key");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let (outcome, notes) = dlg_start(&frame, section);
    dlg_assert("textbox-null-key", &outcome, section);
    dlg_assert_alive("textbox-null-key", &notes);
    assert_eq!(
        section.wake, "1000",
        "textbox-null-key: the zero key left no sleep"
    );
    assert_eq!(
        section.sends, 0,
        "textbox-null-key: the recording expects no send"
    );
    assert!(
        door.taken_boxes().is_empty(),
        "textbox-null-key: the zero key sent a text box"
    );
    assert!(
        section.says.is_empty(),
        "textbox-null-key: the zero key shouted, and the pin's sleep silently"
    );
}

/// The two cuts: a message at the cap and one unit over it. The recording
/// carries the byte count and the digest of what was sent, so a handler that
/// cut at 1023, at 1025, or that replaced a split character hashes differently.
/// The cut is 1785's and runs before the job leaves, so the digest is of the
/// message the deferred send carries and not of what the call passed.
#[test]
fn the_cut_sections_hash_their_message() {
    let recording = dlg_recording();
    let pair = dlg_owner_pair(&recording);
    for name in ["textbox-1024", "textbox-1025"] {
        let section = dlg_section(&recording, name);
        let door = Arc::new(SpyDoor::default());
        let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
        dlg_seat(
            &frame,
            Uuid::parse_str(DLG_TARGET).expect("the recording's target key"),
            "testfirstname",
            "testlastname",
        );
        let run = dlg_start_answering(
            &frame,
            section,
            dlg_owner_inbox(&frame),
            Some(pair.clone()),
            name,
        );
        dlg_assert(name, &run.outcome, section);
        dlg_assert_alive(name, &run.notes);
        let sent = door.taken_boxes();
        assert_eq!(sent.len(), 1, "{name}: the handler did not send");
        let want = section.tbox.as_ref().expect("{name}: no record");
        assert_eq!(
            want.message.length,
            Some(1024),
            "{name}: the cut is not to the pin's 1024 units"
        );
        dlg_compare_box(name, &sent[0], want);
    }
}

/// The bad-key text box: the parse refusal (1782) whose shout names llDialog —
/// Halcyon's wording, kept (1781's comment) — and the zero sleep.
#[test]
fn the_bad_key_text_box_shout_names_ll_dialog() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "textbox-bad-key");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let (outcome, notes) = dlg_start(&frame, section);
    dlg_assert("textbox-bad-key", &outcome, section);
    dlg_assert_alive("textbox-bad-key", &notes);
    assert!(
        door.taken_boxes().is_empty(),
        "textbox-bad-key: a refusal sent"
    );
    assert_eq!(
        section.says.len(),
        1,
        "textbox-bad-key: the refusal carries no shout"
    );
    let shout = String::from_utf8(section.says[0].1.clone()).unwrap();
    assert!(
        shout.contains("First parameter to llDialog needs to be a key"),
        "textbox-bad-key: the shout is not llDialog's own text: {shout}"
    );
}

/// The URL's send and its bad key: the 100 ms on every path (17547), the
/// send's fields compared, and the bad key's skipped send with the sleep
/// still due.
#[test]
fn the_url_sections_carry_their_hundred_ms() {
    let recording = dlg_recording();
    let send = dlg_section(&recording, "loadurl-send");
    assert!(send.module, "loadurl-send: the pin ran without a module");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(send, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let (outcome, notes) = dlg_start(&frame, send);
    dlg_assert("loadurl-send", &outcome, send);
    dlg_assert_alive("loadurl-send", &notes);
    let sent = door.taken_urls();
    assert_eq!(sent.len(), 1, "loadurl-send: the handler did not send");
    dlg_compare_url(
        "loadurl-send",
        &sent[0],
        send.url.as_ref().expect("loadurl-send: no record"),
    );

    let bad = dlg_section(&recording, "loadurl-bad-key");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(bad, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    let (outcome, notes) = dlg_start(&frame, bad);
    dlg_assert("loadurl-bad-key", &outcome, bad);
    dlg_assert_alive("loadurl-bad-key", &notes);
    assert_eq!(
        bad.wake, "100",
        "loadurl-bad-key: the bad key left no sleep"
    );
    assert!(
        door.taken_urls().is_empty(),
        "loadurl-bad-key: the gate let a bad key send"
    );
    assert!(
        bad.says.is_empty(),
        "loadurl-bad-key: the URL body shouts on none"
    );
}

/// The two moduleless sections, each keeping the stance its body's gates
/// leave: the text box's module gate stands ahead of the key parse (1779-1780),
/// so a bad key on a moduleless scene shouts nothing, and the URL's 100 ms
/// runs on every path including the missing module.
#[test]
fn the_moduleless_sections_keep_their_stances() {
    let recording = dlg_recording();
    let tbox = dlg_section(&recording, "textbox-no-module");
    assert!(!tbox.module, "textbox-no-module: the pin ran with a module");
    let frame = dlg_frame(tbox, None);
    let (outcome, notes) = dlg_start(&frame, tbox);
    dlg_assert("textbox-no-module", &outcome, tbox);
    dlg_assert_alive("textbox-no-module", &notes);
    assert!(
        tbox.says.is_empty(),
        "textbox-no-module: the gate after the parse would have shouted"
    );
    assert_eq!(
        tbox.wake, "none",
        "textbox-no-module: the gate left a sleep"
    );

    let url = dlg_section(&recording, "loadurl-no-module");
    assert!(!url.module, "loadurl-no-module: the pin ran with a module");
    let frame = dlg_frame(url, None);
    let (outcome, notes) = dlg_start(&frame, url);
    dlg_assert("loadurl-no-module", &outcome, url);
    dlg_assert_alive("loadurl-no-module", &notes);
    assert_eq!(
        url.wake, "100",
        "loadurl-no-module: the trampoline's 100 ms runs on every path"
    );
}

/// The calls without their arguments: the shape the generated arm's counts
/// check cannot produce (each marker's `args=` rides every call), refused on
/// the frame's own request channel rather than read as empty texts — which the
/// pin would answer with a send to nobody.
#[test]
fn a_call_without_its_arguments_is_refused() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "dialog-present");
    // The builder is a fn pointer, spelled through an alias: the tuple's
    // inline type is past clippy's complexity bound.
    type Case = (&'static str, fn(Uuid) -> SceneCall, &'static str);
    let cases: [Case; 3] = [
        (
            "llDialog",
            |part| SceneCall {
                func: SCENE_DIALOG,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(part),
                item: None,
                args: SceneArgs::default(),
            },
            "llDialog arrived without its key, text, buttons and channel",
        ),
        (
            "llTextBox",
            |part| SceneCall {
                func: SCENE_TEXT_BOX,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(part),
                item: None,
                args: SceneArgs::default(),
            },
            "llTextBox arrived without its key, message and channel",
        ),
        (
            "llLoadURL",
            |part| SceneCall {
                func: SCENE_LOAD_URL,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(part),
                item: None,
                args: SceneArgs::default(),
            },
            "llLoadURL arrived without its key, message and url",
        ),
    ];
    for (name, call, refused) in cases {
        let door = Arc::new(SpyDoor::default());
        let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
        let answer = dlg_scene_call(&frame, call(section.prim));
        assert_eq!(
            answer,
            SceneAnswer::Failed(refused.to_owned().into()),
            "the {name} call without its arguments was not refused"
        );
    }
}

/// The pin's null-host rule (D181) on this family: a scene call whose part is
/// gone — the owner names no live part, in either owner shape — answers the
/// value with nothing sent. `llDialog` returns on a null host before every
/// check (1726); the text box and the URL have no such check and would throw
/// on `m_host` mid-call (docs/found/Q367.md, F5), which the frame's skip
/// stands in for, their sleeps riding the answers and the trampoline they do
/// on every path.
#[test]
fn a_gone_part_answers_the_null_host() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "dialog-present");
    for owner in [
        SceneOwner::Part(Uuid::from_u128(DLG_GONE_PART)),
        SceneOwner::Local(4242),
    ] {
        let door = Arc::new(SpyDoor::default());
        let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
        for func in [SCENE_DIALOG, SCENE_TEXT_BOX, SCENE_LOAD_URL] {
            let answer = dlg_scene_call(
                &frame,
                SceneCall {
                    func,
                    session: SessionId::Item(Uuid::nil()),
                    owner,
                    item: None,
                    args: SceneArgs {
                        texts: vec![
                            b"00000000-0000-0000-0000-000000000001".to_vec(),
                            b"the message".to_vec(),
                            b"https://example.invalid".to_vec(),
                        ],
                        lists: vec![vec![ListValue::Text(b"One".to_vec())]],
                        ints: vec![5],
                        ..SceneArgs::default()
                    },
                },
            );
            assert_eq!(
                answer,
                SceneAnswer::Value(SceneValue::Void),
                "the gone part's {func} call is not the pin's null host"
            );
        }
        assert!(
            door.taken_dialogs().is_empty()
                && door.taken_boxes().is_empty()
                && door.taken_urls().is_empty(),
            "the gone part's calls sent something"
        );
    }
}

/// A child avatar the dialog's presence gate turns away (1746-1747): the
/// recording's rigs seat roots only, so this is the shape the pin's own scene
/// reaches and the replay's spy door proves the gate holds.
#[test]
fn a_child_avatar_is_not_sent_a_dialog() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "dialog-present");
    let key = dlg_script_key(section.source());
    let target = Uuid::parse_str(&key).expect("the script's key is a uuid");
    let door = Arc::new(SpyDoor::default());
    let frame = dlg_frame(section, Some(Arc::clone(&door) as Arc<dyn DialogDoor>));
    dlg_seat(&frame, target, "testfirstname", "testlastname");
    frame.set_child(target, true).unwrap();
    wait_frames(&frame, 2);
    let answer = dlg_scene_call(
        &frame,
        SceneCall {
            func: SCENE_DIALOG,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(section.prim),
            item: None,
            args: SceneArgs {
                texts: vec![key.as_bytes().to_vec(), b"child test".to_vec()],
                lists: vec![vec![ListValue::Text(b"One".to_vec())]],
                ints: vec![5],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the child avatar's dialog was not turned away"
    );
    assert!(
        door.taken_dialogs().is_empty(),
        "the child avatar was sent a dialog"
    );
}

/// A module bound's refusal: the pin's module bounds nothing, so this is
/// Ferroan's own bound reporting through the frame's established shape — the
/// script stops with the refusal — and not a behaviour the recording carries.
/// Each family's own send reaches its own handler's bound.
///
/// The text box is not one of the three any more. Q368 moves its send off the
/// call and onto the answer, and the call now **parks** across the lookup, so by
/// the time a bound can refuse it the script is parked on the reply and the
/// refusal drops the box and still owes the script its 1 s: that refusal is
/// [`a_bound_refusal_after_the_lookup_leaves_the_frame_running`].
#[test]
fn a_bound_refusal_stops_the_script() {
    let recording = dlg_recording();
    let cases: [(&str, &str); 2] = [
        ("dialog-present", "llDialog was refused by a module bound"),
        ("loadurl-send", "llLoadURL was refused by a module bound"),
    ];
    for (name, stop) in cases {
        let section = dlg_section(&recording, name);
        let frame = dlg_frame(section, Some(Arc::new(BoundDoor) as Arc<dyn DialogDoor>));
        if name == "dialog-present" {
            let key = dlg_script_key(section.source());
            let target = Uuid::parse_str(&key).expect("the script's key is a uuid");
            let want = section.dialog.as_ref().expect("the section records a send");
            dlg_seat(&frame, target, "testfirstname", "testlastname");
            dlg_seat(
                &frame,
                section.owner,
                &String::from_utf8(want.owner_first.clone()).unwrap(),
                &String::from_utf8(want.owner_last.clone()).unwrap(),
            );
        }
        let (outcome, notes) = dlg_start(&frame, section);
        // The shim's `FERROAN_SCENE_THROW` raises the answer's own text and
        // records it as the thread's kill, so the start answers that text and
        // not the engine's generic runtime error, as the gate denials' shape
        // is.
        assert_eq!(
            outcome,
            RegionScriptOutcome::Refused(stop.to_owned()),
            "{name}: the bound refusal did not stop the script with its own text"
        );
        assert!(
            matches!(notes.last(), Some(RegionNote::Killed { message }) if message == stop),
            "{name}: the bound refusal left no kill note carrying its text: {notes:?}"
        );
    }
}

// ── The reply the viewer sends back ──────────────────────────────────────────

/// The agent the reply is posted for, the channel the reply carries, and the
/// channel the run arms and stays silent on. All three are this test's own —
/// the recording carries no listen and no reply, because the pin's dialog
/// capture records what the module sends the viewer and nothing of what comes
/// back.
const REPLY_AGENT: u128 = 0x367_0021;
const REPLY_CHANNEL: i32 = 71;
const REPLY_OTHER: i32 = 72;

/// The frozen clock the run starts at and is pumped at. The script sleeps
/// nothing, so the reading only has to be the one the post runs at.
const REPLY_T0: u64 = 5_000;

/// A script that arms three registrations and says what it heard, spelling out
/// all four of the event's arguments. The four are the four the delivery has to
/// carry and none of them can be read back off the frame: the pin raises the
/// trigger from `ChatModule.OnChatFromClient` (`ChatModule.cs` 160-187 at
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) with
/// `PhloxEngine.DeliverSceneChat` (1057-1072) filling a zero `SenderUUID` from
/// the sender and an empty `From` from the sender's name, and the viewer's
/// `ScriptDialogReply` body carries neither.
///
/// `{agent}` is the seated agent's key, substituted by the run, and it is the
/// second registration's filter, on the channel the reply carries:
/// `PhloxListenManager.DeliverChat` (567-568) matches a non-zero `FilterKey`
/// against the speaker key, so a delivery that carried the nil key the
/// test-only request posts misses this one and the run says one line, not two.
/// The two registrations answer with the same four arguments and so with the
/// same line, which is what makes the count the witness and not the text.
const REPLY_LSL: &str = r#"
default {
    state_entry() {
        llListen(71, "", NULL_KEY, "");
        llListen(71, "", "{agent}", "");
        llListen(72, "", NULL_KEY, "");
        llSay(0, "armed");
    }
    listen(integer channel, string name, key id, string message) {
        llSay(0, "heard:" + (string)channel + ":" + name + ":" + (string)id + ":" + message);
    }
}
"#;

/// [`REPLY_LSL`] with the seated agent's key in the second registration's
/// filter slot, as `listens.lsl`'s key-filtered case spells one.
fn reply_lsl(agent: Uuid) -> String {
    REPLY_LSL.replace("{agent}", &agent.to_string())
}

/// The reply a viewer sends after pressing a dialog button reaches a script's
/// own `listen` handler (Q368's review FIX). The run is the whole path and has
/// no seam in it: the frame's viewer-chat call, the frame thread's drain, the
/// region's listen manager, the script thread's posted queue and the engine's
/// own handler. The review's finding was that the row's tests prove a viewer
/// chat line and a pose query and none delivers the reply to a listen, and this
/// is the run that does.
///
/// Three registrations and one reply on one channel, which is what kills the
/// wrong implementations at once: a delivery that reached no manager says
/// nothing, one that answered every armed registration says three, one that
/// carried the wrong channel says the wrong number, and one that carried the
/// nil speaker key misses the key-filtered registration and says one. The line
/// itself then carries the three arguments the pin's delivery fills in and the
/// viewer's body does not — the label, the speaker's name off the seated
/// presence, and the speaker's key as the circuit agent.
#[test]
fn a_dialog_reply_reaches_a_scripts_listen_handler() {
    let recording = dlg_recording();
    let section = dlg_section(&recording, "dialog-present");
    let frame = dlg_bare_frame(section);
    let agent = Uuid::from_u128(REPLY_AGENT);
    dlg_seat(&frame, agent, "Test", "Avatar");
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answers")
        .expect("the frame started a script thread");
    let item = Uuid::from_u128(DLG_ITEM);
    // The freeze comes first, as the script-time replay's does: the thread's
    // loop runs due work before it takes the next command, so a post made at a
    // clock the thread has not been handed runs at the reading the cell still
    // holds and the pump that follows finds nothing left to run.
    thread
        .set_region_clock(Some(REPLY_T0))
        .expect("the clock freezes");
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: item,
                part_id: section.prim,
                asset_id: Uuid::nil(),
            },
            reply_lsl(agent).as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the start opens")
        .blocking_wait()
        .expect("the start answers");
    let RegionScriptOutcome::Started { says, .. } = &outcome else {
        panic!("the reply script did not start: {outcome:?}");
    };
    assert!(
        says.iter()
            .any(|say| say.channel == 0 && String::from_utf8_lossy(&say.message) == "armed"),
        "the script never armed its three listens: {says:?}"
    );

    // The reply, posted the way the circuit's reply arm posts it: Q836's one
    // viewer-chat call, which runs the region's registrations over the line
    // before it answers with the poses. No seat is asked for here, so the
    // answer is empty and the listen half is all this run witnesses. The name
    // is the seat's, as the circuit reads it, and not the presence's: the pin
    // fills an empty `From` from `chat.Sender.Name` (`PhloxEngine.cs`
    // 1067-1069 at Pin10) and the handler leaves it empty.
    frame
        .viewer_chat(
            crate::chat::ViewerChat {
                speaker: agent,
                name: "Test Avatar".to_owned(),
                kind: ferroan_scripting::CHAT_REGION,
                channel: REPLY_CHANNEL,
                message: "Yes".to_owned(),
            },
            &[],
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answers");
    wait_frames(&frame, 1);
    let report = thread
        .set_region_clock(Some(REPLY_T0))
        .expect("the pump runs");
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread
            .session_state(item)
            .expect("the state reads")
            .is_some(),
        "the session is not held at {REPLY_T0}"
    );

    let mut said: Vec<String> = Vec::new();
    let mut wait = DLG_WAIT;
    loop {
        match rx.recv_timeout(wait) {
            Ok(RegionNote::Says(lines)) => {
                for line in lines {
                    assert_eq!(line.channel, 0, "the reply run shouted off channel 0");
                    said.push(String::from_utf8_lossy(&line.message).into_owned());
                }
            }
            Ok(RegionNote::Ran(_)) => {}
            Ok(RegionNote::Fault(text) | RegionNote::Killed { message: text }) => {
                panic!("the reply run stopped: {text}")
            }
            Err(_) => break,
        }
        wait = DLG_SETTLE;
    }
    for text in &said {
        assert!(
            text == "armed" || text.starts_with("heard:"),
            "the reply run said something else: {text:?}"
        );
    }
    let mut heard: Vec<String> = said
        .iter()
        .filter(|text| text.starts_with("heard:"))
        .cloned()
        .collect();
    // One drive says both registrations' lines, and the order the manager
    // answers them in is not a fact the pin records, so the compare is between
    // the two sets and not their order. The two lines are the same text: the
    // count is what witnesses the key-filtered registration.
    heard.sort();
    let want = vec![
        format!("heard:{REPLY_CHANNEL}:Test Avatar:{agent}:Yes"),
        format!("heard:{REPLY_CHANNEL}:Test Avatar:{agent}:Yes"),
    ];
    assert_eq!(
        heard, want,
        "the reply did not reach both the open and the key-filtered registration, and \
         channel {REPLY_OTHER} is armed and has to stay silent: {said:?}"
    );
}
