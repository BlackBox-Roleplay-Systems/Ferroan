// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q922: the first hour of an ordinary resident, as one table over two servers.
//!
//! The module holds the parts of the check that do not need a region: the step
//! list, the four verdicts, the expected-gap and untried lists, the recording a
//! run writes and the table the two runs are put side by side in.
//! [`crate::scenario::first_hour`] drives the two bots and writes the recording;
//! `xtask/src/first_hour.rs` reads the two recordings, judges them against the
//! two lists and writes the table. Both read this module, so a rule is written
//! once.
//!
//! A step says `Pass`, `Fail`, `Missing` or `Untried`, and the last two are not
//! the same thing. `Missing` means the walk did the step and the server did not
//! answer: the viewer's packet went out and nothing came back inside
//! [`STEP_WAIT`]. `Untried` means the walk does not do the step yet, on both
//! servers alike, so there is no answer to be had. The run goes on after a
//! failure.
//!
//! Two lists, then, and each names one of those two verdicts. [`GAPS_PATH`] holds
//! `Missing` steps only, one line per step and the item that closes the server's
//! door. [`UNTRIED_PATH`] holds the `Untried` steps, one line per step and the
//! item that teaches it to the walk. A step named in both is a contradiction, and
//! [`judge`] refuses it. Both lists can only shrink: a listed step that begins to
//! work fails the run.
//!
//! Every string a step names comes from the viewer's own packet, and every
//! count the table prints is a count the run measured. Nothing here hard-codes
//! a number a viewer could change.

use std::fmt;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use ferroan_diag::{self, Kind};

/// How long one step waits for its answer before it says `Missing`.
///
/// The bound is on the wait, not on a size, so it is a plain constant and not a
/// limit id: no outside buffer is charged for it and nothing is refused by it.
/// Fifteen seconds is the longest a viewer's own retry leaves a step open in
/// this harness (`crate::scenario::temp_objects` waits 15 s for a properties
/// reply and 86 s for a temporary-object sweep, and a sweep is not a step).
pub const STEP_WAIT: Duration = Duration::from_secs(15);

/// The bytes of one recording line's note. A note names what the region
/// answered, never a session id, an address or a capability, and it is cut on a
/// character boundary so a multibyte answer cannot panic the table.
pub const NOTE_BYTES: usize = 240;

/// The bytes of a list file and of a recording, all read back from disk. Each
/// reports under its own limit id, `bot.first-hour-gaps-bytes`,
/// `bot.first-hour-untried-bytes` and `bot.first-hour-record-bytes`.
///
/// These are the only size bounds the three files carry, and that is not an
/// omission. A row count bound would be dead: all three parsers refuse an unknown
/// or repeated step, so a list names at most `STEPS.len()` steps and a recording
/// carries at most that many, whatever the file holds -- a test holds all three
/// to that number. A count bound set above it could never fire, and set below it
/// would refuse a legitimate list the day the step list grows past it.
pub const GAPS_BYTES: usize = 16 * 1024;
pub const UNTRIED_BYTES: usize = 16 * 1024;
pub const RECORD_BYTES: usize = 64 * 1024;

/// The expected-gap list, one line per step the walk did and the server did not
/// answer, and the item that closes the server's door.
pub const GAPS_PATH: &str = "fixtures/first-hour/gaps.txt";

/// The untried list, one line per step the walk does not do yet, and the item
/// that teaches it to the walk.
pub const UNTRIED_PATH: &str = "fixtures/first-hour/untried.txt";

/// The route a gaps-file refusal reports under.
const GAPS_ROUTE: &str = "first-hour.gaps";

/// The route an untried-file refusal reports under.
const UNTRIED_ROUTE: &str = "first-hour.untried";

/// The route a recording refusal reports under.
const RECORD_ROUTE: &str = "first-hour.recording";

/// Where a run's recording is written, beside the region's own log.
pub const RECORD_NAME: &str = "first-hour.txt";

/// One step of the first hour, in the order a resident does them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// The kebab-case name the recording, the table and the gaps file use.
    pub id: &'static str,
    /// What the resident does, in the brief's words.
    pub label: &'static str,
    /// What the viewer knocks with: the packet, or for a step whose door is a
    /// capability rather than a packet the capability's name.
    pub door: &'static str,
    /// The transport the door is on: `udp` for the region's circuit, `http`
    /// for a capability, `service` for a grid-side call the viewer makes
    /// through Robust.
    pub transport: &'static str,
}

impl Step {
    const fn new(
        id: &'static str,
        label: &'static str,
        door: &'static str,
        transport: &'static str,
    ) -> Self {
        Self {
            id,
            label,
            door,
            transport,
        }
    }

    /// The step with this name, or `None`.
    pub fn find(id: &str) -> Option<&'static Step> {
        STEPS.iter().find(|step| step.id == id)
    }
}

/// The steps this walk knocks on: the ones whose answer this crate can bound from
/// the region's own dispatch, or whose witness is an inventory fetch the pin sends
/// nothing on the circuit for, plus Q937's four, which it bounds from a fixture and
/// from a CAPS exchange instead and which `scenario::first_hour::q937` knocks on
/// before this crate's answer table is consulted.
///
/// Q922 opened it with nine, Q935 added `take-object` and `rez-object` to those
/// nine's seven, Q967 added the nine of the inventory family and the two doors
/// that read a prim: the seven inventory writes, `open-object-contents` and
/// `select-land`. Q970 added the five of Q936's eight that need no group:
/// `teleport-landmark`, `teleport-home`, `teleport-offer`, `find-person` and
/// `log-out-in`. Every other step the walk does not do yet, and so says `Untried`
/// on both servers, is named in `fixtures/first-hour/untried.txt`. The test at the
/// bottom of this file holds the two lists to each other in both directions: a
/// knocked step in the untried list and an unknocked one out of it are both errors.
///
/// In [`STEPS`] order, which is the order the recording carries, the order a
/// reader of the table expects to find them and the order the walk's own test
/// compares against: `teleport-map`, `make-friendship` and `end-friendship` are
/// Q936's, and their answers are bounded by
/// `tools/bot/src/scenario/first_hour_people_travel.rs`; the other five are Q970's
/// and are bounded by `tools/bot/src/scenario/first_hour_teleports.rs`. Neither
/// bound is here, and `answers` in the scenario file cannot say either of them,
/// because it lists message numbers and cannot say which of them answers on which
/// circuit. A step listed out of order reads as a step the walk does not do.
///
/// `log-out-in` is **last** of the thirty, at 39, and Q937's `edit-shirt-save`
/// moved in front of it at 38 to put it there. The brief's rule is that the relogin
/// ends the session the other four doors run on, so what was changed before it has
/// to be there after it -- and the shirt edit was the one step behind it that broke
/// that rule rather than preserved it, because it posts to the capability the
/// **first** login cached: the relogin registers a fresh path at `BunchOfCaps.cs`
/// 246 and removes the old POST handler at `CapsHandlers.cs` 139, so an edit run
/// after it gets an HTTP 404 and edits nothing, which both saved recordings of
/// 1 January 2027 show. The two at the end trade places and neither is inside the
/// brief's first fifteen, so those are still the brief's first fifteen by position.
pub const KNOCKED: &[&str] = &[
    "walk",
    "chat",
    "change-clothes",
    "create-folder",
    "create-notecard",
    "create-script",
    "rename-item",
    "copy-item",
    "move-item",
    "delete-item",
    "teleport-map",
    "teleport-landmark",
    "teleport-home",
    "teleport-offer",
    "make-friendship",
    "end-friendship",
    "instant-message",
    "look-at-profile",
    "find-person",
    "build-object",
    "link-objects",
    "copy-object",
    "take-object",
    "rez-object",
    "open-object-contents",
    "select-land",
    "upload-texture",
    "upload-mesh",
    "edit-shirt-save",
    "log-out-in",
];

/// The first hour, in the order the brief lists it. Steps 1 to 37 and 39 are the
/// brief's, `log-out-in` among them, and step 38 is the one it does not carry: the
/// shirt edit Q931 adds to the clothes family, moved in front of the brief's last
/// step so that the relogin ends the session the shirt edit posts to. The two at the
/// end trade places and neither is inside the brief's first fifteen, which stay the
/// brief's first fifteen by position.
///
/// The `door` column names what the viewer knocks with, a packet for every step
/// but the two uploads, whose door is a capability and whose transport is
/// therefore `http`. Whether a running region answers a packet is decided by the
/// pin's own handler dictionary, `LLClientView.cs` 8487-8752 at Pin10
/// `7dbaf74dd6`, whose 222 entries
/// [docs/found/Q852-recv.md](../../../docs/found/Q852-recv.md) surveys; a
/// capability is outside that dictionary, which is why the uploads' door names
/// `NewFileAgentInventory` and not an upload packet.
///
/// The shirt step is the other way round and its door column is right: the pin
/// answers `UpdateInventoryItem` at 8603 and `AssetUploadRequest` at 8589, and the
/// survey's line 104 records the second as **Ferroan**'s dropped packet -- its
/// `circuit.rs` column is a dash and its C# column is the handler, which exists.
/// What that row does not say, and this step now needs saying, is that a viewer
/// saves an edited wearable by knocking on both: the asset first and the save
/// second. The column names the save, because the save is the step's subject and
/// the asset is what makes the row MISSING on a server with no arm for it.
///
/// **Two entries were stale and Q970 corrected both**, each one naming the packet a
/// reader of the step's name would expect rather than the one a viewer sends:
/// `teleport-offer` said `ImprovedInstantMessage`, which is how the offer had been
/// described all the way down into the walk's own untried reason, and `find-person`
/// said `FindAgent`, which tracks a friend on the map and is not the people search.
/// `HandleStartLure` (12264 at Pin10) answers a (70) and `HandleAvatarPickerRequest`
/// (9527) a (26), and the two are in neither row. No test pinned either string:
/// `every_step_has_a_unique_id_and_a_door` below holds the column non-empty and
/// nothing else, which is how a stale door sits here for a whole item.
pub const STEPS: &[Step] = &[
    Step::new("walk", "walk", "AgentUpdate, CompleteAgentMovement", "udp"),
    Step::new("fly", "fly", "AgentUpdate", "udp"),
    Step::new("sit", "sit", "AgentRequestSit, AgentSit", "udp"),
    Step::new("chat", "chat", "ChatFromViewer", "udp"),
    Step::new(
        "change-clothes",
        "change clothes",
        "AgentSetAppearance",
        "udp",
    ),
    Step::new(
        "wear-attachment",
        "wear an attachment",
        "ObjectAttach, RezSingleAttachmentFromInv",
        "udp",
    ),
    Step::new(
        "take-off-attachment",
        "take off an attachment",
        "ObjectDetach, DetachAttachmentIntoInv",
        "udp",
    ),
    Step::new(
        "create-folder",
        "create a folder",
        "CreateInventoryFolder",
        "udp",
    ),
    Step::new(
        "create-notecard",
        "create a notecard",
        "CreateInventoryItem",
        "udp",
    ),
    Step::new(
        "create-script",
        "create a script",
        "CreateInventoryItem",
        "udp",
    ),
    Step::new(
        "rename-item",
        "rename an item",
        "UpdateInventoryItem",
        "udp",
    ),
    Step::new("copy-item", "copy an item", "CopyInventoryItem", "udp"),
    Step::new("move-item", "move an item", "MoveInventoryItem", "udp"),
    Step::new(
        "delete-item",
        "delete an item",
        "RemoveInventoryItem",
        "udp",
    ),
    Step::new(
        "teleport-map",
        "teleport on the map",
        "TeleportLocationRequest",
        "udp",
    ),
    Step::new(
        "teleport-landmark",
        "teleport by landmark",
        "TeleportLandmarkRequest",
        "udp",
    ),
    Step::new(
        "teleport-home",
        "teleport home",
        "SetStartLocationRequest, TeleportLandmarkRequest",
        "udp",
    ),
    Step::new(
        "teleport-offer",
        "teleport by offer",
        "StartLure, TeleportLureRequest",
        "udp",
    ),
    Step::new(
        "make-friendship",
        "make a friendship",
        "OfferCallingCard, AcceptFriendship",
        "udp",
    ),
    Step::new(
        "end-friendship",
        "end a friendship",
        "TerminateFriendship",
        "udp",
    ),
    Step::new(
        "instant-message",
        "send an instant message",
        "ImprovedInstantMessage",
        "udp",
    ),
    Step::new(
        "look-at-profile",
        "look at a profile",
        "AvatarPropertiesRequest",
        "udp",
    ),
    Step::new("find-person", "find a person", "AvatarPickerRequest", "udp"),
    Step::new(
        "create-group",
        "create a group",
        "CreateGroupRequest",
        "udp",
    ),
    Step::new("join-group", "join a group", "JoinGroupRequest", "udp"),
    Step::new("leave-group", "leave a group", "LeaveGroupRequest", "udp"),
    Step::new(
        "build-object",
        "build an object",
        "ObjectAdd, ObjectShape",
        "udp",
    ),
    Step::new("link-objects", "link two objects", "ObjectLink", "udp"),
    Step::new("copy-object", "copy an object", "ObjectDuplicate", "udp"),
    Step::new("take-object", "take an object", "DeRezObject", "udp"),
    Step::new("rez-object", "rez an object", "RezObject", "udp"),
    Step::new(
        "script-into-object",
        "put a script into an object",
        "RezScript",
        "udp",
    ),
    Step::new(
        "script-out-of-object",
        "take a script out of an object",
        "RequestMultipleObjects",
        "udp",
    ),
    Step::new(
        "open-object-contents",
        "open an object's contents",
        "RequestTaskInventory",
        "udp",
    ),
    Step::new("select-land", "select land", "ParcelSelectObjects", "udp"),
    // The two uploads name the capability and not a packet, because an upload is
    // not one: Q937 walks them through `NewFileAgentInventory`, an offer POST
    // answering an `uploader` URL and then a raw-bytes POST to it, so the
    // transport is `http` -- the value this column already allows for a
    // capability. They used to name `AssetUploadRequest, RequestXfer` on `udp`,
    // and the reason given for that was wrong.
    // [docs/found/Q852-recv.md](../../../docs/found/Q852-recv.md) line 104 does
    // not say the reference drops `AssetUploadRequest`: its C# column cites the
    // handler, `LLClientView.cs` 10334, which exists and is wired at 8589, and its
    // dash is in **Ferroan**'s column. What is true, and what made the old door
    // wrong, is that these two uploads do not go through that packet at all -- the
    // pin serves them from the capability's own uploader
    // (`BunchOfCaps.cs` 641-655) -- while `edit-shirt-save` below does go through
    // it, and is MISSING on a server with no arm for it.
    Step::new(
        "upload-texture",
        "upload a texture",
        "NewFileAgentInventory",
        "http",
    ),
    Step::new(
        "upload-mesh",
        "upload a mesh",
        "NewFileAgentInventory",
        "http",
    ),
    // Q931, the clothes family's second step. In front of the relogin and not behind
    // it, for the reason the relogin's own comment below gives: this step posts to a
    // capability the login cached, and the relogin replaces it.
    //
    // The step knocks on two packets and the column names the second, because the
    // second is its subject. A viewer saves an edited wearable by uploading the
    // clothing asset with `AssetUploadRequest` (`LLClientView.cs` 8589, handler
    // 10334-10346, which combines the packet's transaction id with the session's
    // secure half before it invokes), waiting for the `AssetUploadComplete` that
    // comes back carrying the derived asset id, and then naming the transaction in
    // `UpdateInventoryItem` (8603, handler 10479-10509). The region stores the
    // asset, points the item at it and answers with a 267 under the transaction it
    // was given (`AssetXferUploader.cs` 417-444). A zero transaction id takes the
    // other arm -- `Scene.Inventory.cs` 1148-1157 hands it to
    // `SendBulkUpdateInventory`, which goes to `IEventQueue` and no viewer ever
    // dequeues it -- so the step cannot use it, and the old form of this row
    // waited on a reply neither server writes.
    //
    // On Ferroan the row is MISSING at the **first** of the two packets, because
    // `crates/ferroan-client/src/circuit.rs` has no arm for `AssetUploadRequest`
    // ([docs/found/Q852-recv.md](../../../docs/found/Q852-recv.md) line 104), and
    // `fixtures/first-hour/gaps.txt` names Q931 for it.
    Step::new(
        "edit-shirt-save",
        "edit a shirt and save it",
        "UpdateInventoryItem",
        "udp",
    ),
    // Q970, and last of the list. The relogin replaces the owner session, so nothing
    // may be walked behind it: `edit-shirt-save` used to be, and it posts to the
    // capability the **first** login cached, which the relogin replaces --
    // `BunchOfCaps.cs` 246 registers a fresh path and `CapsHandlers.cs` 139 removes
    // the old POST handler -- so an edit run after it gets an HTTP 404 before it can
    // edit anything. Both saved recordings of 1 January 2027 show that 404.
    Step::new("log-out-in", "log out and in again", "LogoutRequest", "udp"),
];

/// What one step said on one server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// The region answered and the answer is the one the step looks for.
    Pass,
    /// The region answered and the answer is not the one the step looks for, or
    /// there was no answer to judge at all: the walk never sent the step, either
    /// because an earlier one left it no local id to link, copy or take, because
    /// the circuit refused to send it, or because the step's own setup left it
    /// nothing to send -- no free place to draw, a copy already in the root the
    /// move's witness would read, a standing box the region never reported. Either
    /// way the fault is this bot's and not a door the server failed to open, so a
    /// `Fail` row is named in no expected-gap list and carries its own note
    /// instead.
    Fail,
    /// The viewer's packet went out and nothing came back inside [`STEP_WAIT`].
    /// The walk did the step; the server did not answer it.
    Missing,
    /// The walk does not do the step yet, so there is no answer on either server
    /// to be had. Its line in [`UNTRIED_PATH`] names the item that teaches it to
    /// the walk.
    Untried,
}

impl Verdict {
    /// The word the table and the recording print.
    pub const fn word(self) -> &'static str {
        match self {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::Missing => "MISSING",
            Verdict::Untried => "UNTRIED",
        }
    }

    /// Parse a recording's verdict word. Anything else is an error: a
    /// recording this tool did not write is not a recording to judge.
    pub fn parse(word: &str) -> Result<Self, String> {
        match word {
            "PASS" => Ok(Verdict::Pass),
            "FAIL" => Ok(Verdict::Fail),
            "MISSING" => Ok(Verdict::Missing),
            "UNTRIED" => Ok(Verdict::Untried),
            other => Err(format!("unknown verdict {other}")),
        }
    }

    /// Whether the step began to work: it got an answer at all. A step the walk
    /// does not do yet got no answer, so `Untried` is not an answer.
    pub const fn answered(self) -> bool {
        matches!(self, Verdict::Pass | Verdict::Fail)
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.word())
    }
}

/// One step's row on one server, as the run recorded it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observed {
    /// The step's id. Every id in [`STEPS`] appears exactly once per run.
    pub step: String,
    /// What the step said.
    pub verdict: Verdict,
    /// What the region answered, bounded by [`NOTE_BYTES`] and redacted.
    pub note: String,
}

/// One line of the expected-gap list: a step the walk did and the server did not
/// answer.
///
/// A step the walk does not do yet is not a gap and does not belong here; it is a
/// line of [`Untried`]. The two are separate types so a caller cannot hand one
/// list where the other is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The step whose door did not answer.
    pub step: String,
    /// The item that closes the server's door.
    pub closes: String,
    /// What is missing, in one line.
    pub why: String,
}

/// One line of the untried list: a step the walk does not do yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Untried {
    /// The step the walk does not do.
    pub step: String,
    /// The item that teaches the step to the walk.
    pub teaches: String,
    /// Why the walk does not do it yet, in one line.
    pub why: String,
}

/// One row of the published table: a step and the two servers' verdicts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The step.
    pub step: &'static Step,
    /// The pinned C# region's verdict.
    pub csharp: Verdict,
    /// The Ferroan region's verdict.
    pub ferroan: Verdict,
}

/// The failures a run leaves. Empty means the run passed.
///
/// Seven rules, and only these:
///
/// - a step that answered wrong on either server, whatever either list says;
/// - a step `Missing` on the C# side. The pinned region is the reference, so
///   this is the one verdict no list can excuse: nothing came back where the
///   reference answers, which makes the step at fault and not the server, and
///   repairing it is the only way out;
/// - a step `Missing` on the Ferroan side that no gaps line names, so a new
///   Ferroan gap cannot arrive unnoticed;
/// - a step the gaps list names that is not `Missing` on the Ferroan side, so
///   that list can only shrink;
/// - a step `Untried` that no untried line names, or that one side says `Untried`
///   and the other does not, the walk being the same walk on both;
/// - a step the untried list names that the walk does do, so that list shrinks
///   too; and a step both lists name, which is a contradiction;
/// - a step with no row on one side or on neither, **whether it is listed or
///   not**. The walk writes a row for every step of the first hour, `Untried`
///   included, so a step out of a recording is a hole in one of the two halves of
///   the table and not a step the lists may excuse.
///
/// A line of either list naming a step that is not in `STEPS` is a failure of its
/// own, and so is a row naming one. Neither can reach here from a recording this
/// crate wrote -- both parsers refuse it first -- so the two are the backstop
/// under `judge` being public, and not the only guard.
pub fn judge(
    csharp: &[Observed],
    ferroan: &[Observed],
    gaps: &[Gap],
    untried: &[Untried],
) -> Vec<String> {
    let mut failures = Vec::new();
    for (side, observed) in [("csharp", csharp), ("ferroan", ferroan)] {
        for row in observed {
            let Some(step) = Step::find(&row.step) else {
                failures.push(format!(
                    "{side}: {} is not a step of the first hour",
                    row.step
                ));
                continue;
            };
            match row.verdict {
                Verdict::Fail => {
                    // A wrong answer is a defect, not a gap: no list excuses a
                    // step that answered, however it answered.
                    failures.push(format!("{side}: {} {} ({})", step.id, step.label, row.note));
                }
                Verdict::Missing => {
                    if side == "csharp" {
                        failures.push(format!(
                            "csharp: {} {} got no answer from the reference region, which no \
                             gaps line excuses: the step is at fault",
                            step.id, step.label
                        ));
                    } else if gaps.iter().all(|gap| gap.step != step.id) {
                        failures.push(format!(
                            "ferroan: {} {} got no answer and no gaps line names it",
                            step.id, step.label
                        ));
                    }
                }
                Verdict::Untried => {
                    if untried.iter().all(|line| line.step != step.id) {
                        failures.push(format!(
                            "{side}: {} {} was recorded untried and no untried line names it",
                            step.id, step.label
                        ));
                    }
                }
                Verdict::Pass => {
                    // A `Fail` already answered wrong and is caught above, so the
                    // two staleness rules only need the verdict that says the step
                    // began to work.
                    if side == "ferroan" {
                        if let Some(gap) = gaps.iter().find(|gap| gap.step == step.id) {
                            failures.push(format!(
                                "ferroan: {} {} began to work while {} still names it as a gap",
                                step.id, step.label, gap.closes
                            ));
                        }
                        if let Some(line) = untried.iter().find(|line| line.step == step.id) {
                            failures.push(format!(
                                "ferroan: {} {} began to work while {} still teaches it",
                                step.id, step.label, line.teaches
                            ));
                        }
                    }
                }
            }
        }
    }
    for step in STEPS {
        let gap = gaps.iter().find(|gap| gap.step == step.id);
        let taught = untried.iter().find(|line| line.step == step.id);
        if let (Some(gap), Some(taught)) = (gap, taught) {
            failures.push(format!(
                "{} {} is named as a gap closed by {} and as untried taught by {}, which cannot \
                 both be true",
                step.id, step.label, gap.closes, taught.teaches
            ));
        }
        if let Some(taught) = taught {
            for (side, verdict) in [
                ("csharp", verdict_of(csharp, step.id)),
                ("ferroan", verdict_of(ferroan, step.id)),
            ] {
                if verdict != Some(Verdict::Untried) {
                    failures.push(format!(
                        "{side}: {} {} is untried in the list while the walk does it, so {} \
                         still teaches it",
                        step.id, step.label, taught.teaches
                    ));
                }
            }
        }
        let on_csharp = verdict_of(csharp, step.id).is_some();
        let on_ferroan = verdict_of(ferroan, step.id).is_some();
        match (on_csharp, on_ferroan) {
            (true, true) => {}
            (false, false) => failures.push(format!(
                "{} {} was recorded on neither server",
                step.id, step.label
            )),
            (true, false) | (false, true) => {
                let side = if on_csharp { "ferroan" } else { "csharp" };
                failures.push(format!(
                    "{side}: {} {} was recorded on one server only",
                    step.id, step.label
                ));
            }
        }
    }
    for gap in gaps {
        if Step::find(&gap.step).is_none() {
            failures.push(format!(
                "the gaps file names {} which is not a step of the first hour",
                gap.step
            ));
        }
    }
    for line in untried {
        if Step::find(&line.step).is_none() {
            failures.push(format!(
                "the untried file names {} which is not a step of the first hour",
                line.step
            ));
        }
    }
    failures
}

/// What one recording said about one step, or `None` when it said nothing: a
/// step out of a recording is a different fact from a step recorded `Missing`.
fn verdict_of(observed: &[Observed], id: &str) -> Option<Verdict> {
    observed
        .iter()
        .find(|row| row.step == id)
        .map(|row| row.verdict)
}

/// The table, both servers side by side, one row per step in [`STEPS`] order.
///
/// A step a run never recorded is `MISSING` on that side, so a run that died
/// halfway still prints a whole table and the hole is visible in it. The last
/// column names the item that closes the step, taken from the gaps list when the
/// step is a `Missing` one and from the untried list when it is `Untried`, and
/// `-` when neither list names it.
pub fn render_table(
    csharp: &[Observed],
    ferroan: &[Observed],
    gaps: &[Gap],
    untried: &[Untried],
) -> String {
    let mut text = String::from(
        "# Q922 the first hour: one row per step, the two servers side by side\n\
         # PASS the region answered and the answer is the one the step looks for\n\
         # FAIL the region answered and it is not, or the walk never sent it\n\
         # MISSING the walk did the step and nothing came back inside the wait\n\
         # UNTRIED the walk does not do the step yet, on both servers alike\n\
         # closes: the item that closes a MISSING step (fixtures/first-hour/gaps.txt)\n\
         #         or teaches an UNTRIED one (fixtures/first-hour/untried.txt)\n\
         # step                 C#    Ferroan  closes\n",
    );
    for step in STEPS {
        let closed = gaps.iter().find(|gap| gap.step == step.id).map_or_else(
            || {
                untried
                    .iter()
                    .find(|line| line.step == step.id)
                    .map_or("-", |line| line.teaches.as_str())
            },
            |gap| gap.closes.as_str(),
        );
        // Twenty-one and not twenty for the step column: two of the thirty-nine
        // ids are twenty characters long -- `script-out-of-object` and
        // `open-object-contents` -- so a twenty-wide column lets the id and the
        // verdict run together into one token, `script-out-of-objectUNTRIED`, in
        // the two rows a reader is least likely to guess the shape of. The header
        // line above carries the same one extra space.
        text.push_str(&format!(
            "{:<21}{:<8}{:<9}{}\n",
            step.id,
            word_of(csharp, step.id),
            word_of(ferroan, step.id),
            closed
        ));
    }
    text
}

fn word_of(observed: &[Observed], id: &str) -> &'static str {
    // The enum's own word, so a row that never arrived and a row that arrived
    // missing print the same word and the note column of the recording tells
    // them apart.
    verdict_of(observed, id).map_or("MISSING", Verdict::word)
}

/// Read a file through a byte cap, the cap running inside the read and not
/// after it.
///
/// A file read whole and then measured has already cost the memory the bound
/// exists to refuse, so the cap is handed to `Read::take` and one byte past it
/// is all the file can put into memory. The parsers below hold the same bound
/// again for a caller that hands them bytes from somewhere else; this is the
/// bound at the boundary where the bytes come from a file.
fn read_within(
    path: &Path,
    limit: usize,
    id: &'static str,
    route: &'static str,
) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() > limit {
        ferroan_diag::refuse(id, Kind::Hard, limit as u64, bytes.len() as u64, route);
        return Err(format!(
            "{} is {} bytes, past the {} this reads",
            path.display(),
            bytes.len(),
            limit
        ));
    }
    Ok(bytes)
}

/// Read the expected-gap list through [`GAPS_BYTES`], and [`parse_gaps`] after
/// it. The two are one step so a caller cannot read the file uncapped and parse
/// it by accident.
pub fn read_gaps_file(path: &Path) -> Result<Vec<Gap>, String> {
    read_list(
        path,
        GAPS_BYTES,
        ferroan_diag::BOT_FIRST_HOUR_GAPS_BYTES,
        GAPS_ROUTE,
        parse_gaps,
    )
}

/// Read the untried list through [`UNTRIED_BYTES`], and [`parse_untried`] after
/// it, for the reason [`read_gaps_file`] gives.
pub fn read_untried_file(path: &Path) -> Result<Vec<Untried>, String> {
    read_list(
        path,
        UNTRIED_BYTES,
        ferroan_diag::BOT_FIRST_HOUR_UNTRIED_BYTES,
        UNTRIED_ROUTE,
        parse_untried,
    )
}

/// Read one list file through its cap and hand the bytes to its parser. The cap
/// travels with the limit id and the route it reports under, so the two lists
/// cannot be read under each other's.
fn read_list<T>(
    path: &Path,
    limit: usize,
    id: &'static str,
    route: &'static str,
    parse: fn(&str) -> Result<Vec<T>, String>,
) -> Result<Vec<T>, String> {
    let bytes = read_within(path, limit, id, route)?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| format!("{} is not UTF-8: {error}", path.display()))?;
    parse(text)
}

/// Read one run's recording through [`RECORD_BYTES`], and [`parse_recording`]
/// after it, for the reason [`read_gaps_file`] gives.
pub fn read_recording_file(path: &Path) -> Result<Vec<Observed>, String> {
    parse_recording(&read_within(
        path,
        RECORD_BYTES,
        ferroan_diag::BOT_FIRST_HOUR_RECORD_BYTES,
        RECORD_ROUTE,
    )?)
}

/// The bytes of one run's recording, read through [`RECORD_BYTES`] without
/// being parsed. A caller that needs the file's own text -- the side its header
/// claims -- reads it this way once and parses the same bytes for its rows, so
/// the file is opened once and bounded once.
pub fn read_recording_bytes(path: &Path) -> Result<Vec<u8>, String> {
    read_within(
        path,
        RECORD_BYTES,
        ferroan_diag::BOT_FIRST_HOUR_RECORD_BYTES,
        RECORD_ROUTE,
    )
}

/// Parse a gaps file. One line per step: `step<TAB>closes<TAB>why`. A line
/// whose first field is `#` is a comment and a blank line is skipped.
///
/// The file is bounded before it is parsed: [`GAPS_BYTES`] bytes, reported
/// through `ferroan_diag` under its own id. The rows need no bound of their own
/// -- an unknown or repeated step is an error, so the list cannot hold more than
/// `STEPS.len()` of them however long the file is. A duplicate step, an unknown
/// step and a line that does not hold three fields are errors, because a gaps
/// file that cannot be read is not a gap.
///
/// The list holds `Missing` steps only. A step the walk does not do yet is a line
/// of [`parse_untried`], and a step named in both lists is a contradiction
/// [`judge`] refuses.
pub fn parse_gaps(text: &str) -> Result<Vec<Gap>, String> {
    let rows = list_rows(
        text,
        GAPS_BYTES,
        ferroan_diag::BOT_FIRST_HOUR_GAPS_BYTES,
        GAPS_ROUTE,
        "gaps",
        "closes it",
    )?;
    Ok(rows
        .into_iter()
        .map(|(step, closes, why)| Gap { step, closes, why })
        .collect())
}

/// Parse an untried file, in the same shape as [`parse_gaps`] and under the same
/// bound, [`UNTRIED_BYTES`] reported through its own id: one line per step the
/// walk does not do yet, `step<TAB>teaches<TAB>why`.
pub fn parse_untried(text: &str) -> Result<Vec<Untried>, String> {
    let rows = list_rows(
        text,
        UNTRIED_BYTES,
        ferroan_diag::BOT_FIRST_HOUR_UNTRIED_BYTES,
        UNTRIED_ROUTE,
        "untried",
        "teaches it",
    )?;
    Ok(rows
        .into_iter()
        .map(|(step, teaches, why)| Untried { step, teaches, why })
        .collect())
}

/// The body both list parsers share: the byte bound, then one line at a time,
/// each holding a step, the item named for it and the reason. `what` names the
/// file in an error and `action` is what the list does to the step -- a gaps line
/// `closes it` and an untried one `teaches it` -- so a refusal reads as the list
/// that produced it. The whole phrase is passed and not a bare verb, because the
/// two verbs do not share an ending: `close` pluralises to `closes` and `teach`
/// would pluralise to `teachs`.
fn list_rows(
    text: &str,
    limit: usize,
    id: &'static str,
    route: &'static str,
    what: &'static str,
    action: &'static str,
) -> Result<Vec<(String, String, String)>, String> {
    if text.len() > limit {
        ferroan_diag::refuse(id, Kind::Hard, limit as u64, text.len() as u64, route);
        return Err(format!(
            "the {what} file is {} bytes, past the {limit} this reads",
            text.len()
        ));
    }
    let mut rows = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let step = fields.next().unwrap_or_default().trim();
        let named = fields.next().unwrap_or_default().trim();
        let why = fields.next().unwrap_or_default().trim();
        if step.is_empty() || named.is_empty() || why.is_empty() {
            return Err(format!(
                "{what} line {} needs a step, an item that {action} and a reason",
                number + 1
            ));
        }
        if Step::find(step).is_none() {
            return Err(format!(
                "{what} line {} names {step}, which is not a step of the first hour",
                number + 1
            ));
        }
        if rows
            .iter()
            .any(|(seen, _, _): &(String, String, String)| seen == step)
        {
            return Err(format!("{what} line {} names {step} twice", number + 1));
        }
        rows.push((step.to_owned(), named.to_owned(), why.to_owned()));
    }
    Ok(rows)
}

/// Parse one run's recording. The first non-comment line of every row is the
/// step's id and the second its verdict word; the rest of the line is the note.
///
/// Bounded by [`RECORD_BYTES`] before it is parsed, and a row whose verdict is
/// not one of the four words is an error. As with [`parse_gaps`], the rows need
/// no bound of their own: a repeated step is an error, so a recording carries at
/// most `STEPS.len()` of them. A caller that reads the file from disk has to
/// apply the byte bound *while* reading, or the whole file is in memory before
/// this function ever sees a byte of it.
pub fn parse_recording(bytes: &[u8]) -> Result<Vec<Observed>, String> {
    if bytes.len() > RECORD_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::BOT_FIRST_HOUR_RECORD_BYTES,
            Kind::Hard,
            RECORD_BYTES as u64,
            bytes.len() as u64,
            RECORD_ROUTE,
        );
        return Err(format!(
            "the recording is {} bytes, past the {} this reads",
            bytes.len(),
            RECORD_BYTES
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|error| format!("the recording is not UTF-8: {error}"))?;
    let mut observed = Vec::new();
    for (number, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.splitn(3, ' ');
        let step = fields.next().unwrap_or_default();
        let word = fields.next().unwrap_or_default();
        let note = fields.next().unwrap_or_default();
        if step.is_empty() || word.is_empty() {
            return Err(format!("recording line {} is not a step row", number + 1));
        }
        if Step::find(step).is_none() {
            return Err(format!(
                "recording line {} names {step}, which is not a step of the first hour",
                number + 1
            ));
        }
        if observed.iter().any(|row: &Observed| row.step == step) {
            return Err(format!("recording line {} repeats {step}", number + 1));
        }
        observed.push(Observed {
            step: step.to_owned(),
            verdict: Verdict::parse(word)?,
            note: cut_note(note),
        });
    }
    Ok(observed)
}

/// A note a recording may carry: bounded by bytes and cut on a character
/// boundary, so a multibyte answer cannot panic the table that prints it. The
/// walk back to a boundary is what does that -- `NOTE_BYTES` need not land on one,
/// and the third field of a recording line is whatever bytes the file holds --
/// and `a_note_whose_bound_lands_inside_a_character_is_cut_back_to_the_one_before`
/// puts the bound inside a character to hold it.
pub fn cut_note(note: &str) -> String {
    cut_to(note, NOTE_BYTES)
}

/// [`cut_note`] at a bound of the caller's own, for a note composed of two facts
/// that each have to keep room. A result is at most `bytes` *plus* the ellipsis,
/// so a caller composing two of them reserves an ellipsis for each.
pub fn cut_to(note: &str, bytes: usize) -> String {
    let mut end = note.len().min(bytes);
    while end > 0 && !note.is_char_boundary(end) {
        end -= 1;
    }
    let mut cut = note[..end].trim().to_owned();
    if note.len() > end {
        cut.push('…');
    }
    cut
}

/// Write the recording text for one side. The header names the side and the
/// columns; every row is `step VERDICT note`.
pub fn recording_text(side: &str, observed: &[Observed]) -> String {
    let mut text = format!(
        "# Q922 the first hour\n\
         # side: {side}\n\
         # columns: step verdict note\n\
         # verdict: PASS the region answered as the step looks for, FAIL it answered otherwise or the walk never sent it, MISSING the walk did the step and nothing came back inside the wait, UNTRIED the walk does not do the step yet\n\
         # note: what the region answered, bounded and redacted; never a session id, an address or a capability\n",
    );
    for row in observed {
        text.push_str(&format!("{} {} {}\n", row.step, row.verdict, row.note));
    }
    text
}

/// The side a recording belongs to, read from its header. `ferroan` or
/// `csharp`; anything else is an error, so a recording copied from the wrong
/// leg cannot be judged as the other.
pub fn side_of(recording: &str) -> Result<&'static str, String> {
    for line in recording.lines() {
        let Some(rest) = line.strip_prefix("# side: ") else {
            continue;
        };
        return match rest.trim() {
            "ferroan" => Ok("ferroan"),
            "csharp" => Ok("csharp"),
            other => Err(format!("the recording names the side {other}")),
        };
    }
    Err("the recording carries no side".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The item a generated gaps line names, so a failure message can be read for
    /// the closer it carries.
    const CLOSES: &str = "Q922 part 2";

    /// The item a generated untried line names.
    const TEACHES: &str = "Q967";

    /// One complete comparison: the two recordings, and the two lists that go
    /// with them.
    struct Run {
        csharp: Vec<Observed>,
        ferroan: Vec<Observed>,
        gaps: Vec<Gap>,
        untried: Vec<Untried>,
    }

    impl Run {
        fn judge(&self) -> Vec<String> {
            judge(&self.csharp, &self.ferroan, &self.gaps, &self.untried)
        }

        fn table(&self) -> String {
            render_table(&self.csharp, &self.ferroan, &self.gaps, &self.untried)
        }
    }

    /// A whole first hour walked on both servers, with the lists it needs.
    ///
    /// `taken` names the steps this test cares about, each with the verdict the
    /// C# side and the Ferroan side gave. Every other step is `Untried` on both
    /// sides and named in the untried list, because the judge asks for a row for
    /// every step on both sides and asks an untried row for a line: a test that
    /// recorded one step and left the other thirty-eight out would be reading
    /// thirty-eight coverage failures beside the one it meant to make. `gaps`
    /// names the steps that also get a gaps line, which is what excuses a
    /// Ferroan `Missing` and nothing else.
    fn walk(taken: &[(&str, Verdict, Verdict)], gaps: &[(&str, &str)]) -> Run {
        let mut csharp = Vec::with_capacity(STEPS.len());
        let mut ferroan = Vec::with_capacity(STEPS.len());
        let mut untried = Vec::new();
        for step in STEPS {
            match taken.iter().find(|(id, _, _)| *id == step.id) {
                Some((_, left, right)) => {
                    csharp.push(row(step.id, *left));
                    ferroan.push(row(step.id, *right));
                }
                None => {
                    csharp.push(row(step.id, Verdict::Untried));
                    ferroan.push(row(step.id, Verdict::Untried));
                    untried.push(untried_line(step.id, TEACHES));
                }
            }
        }
        Run {
            csharp,
            ferroan,
            gaps: gaps
                .iter()
                .map(|(step, closes)| gap(step, closes))
                .collect(),
            untried,
        }
    }

    fn row(step: &str, verdict: Verdict) -> Observed {
        Observed {
            step: step.to_owned(),
            verdict,
            note: String::new(),
        }
    }

    fn gap(step: &str, closes: &str) -> Gap {
        Gap {
            step: step.to_owned(),
            closes: closes.to_owned(),
            why: "the door did not answer".to_owned(),
        }
    }

    fn untried_line(step: &str, teaches: &str) -> Untried {
        Untried {
            step: step.to_owned(),
            teaches: teaches.to_owned(),
            why: "the walk does not do this step yet".to_owned(),
        }
    }

    #[test]
    fn every_step_has_a_unique_id_and_a_door() {
        let mut seen: Vec<&str> = Vec::new();
        for step in STEPS {
            assert!(!step.id.is_empty(), "{}", step.label);
            assert!(!step.door.is_empty(), "{}", step.id);
            assert!(
                step.transport == "udp" || step.transport == "http" || step.transport == "service",
                "{}",
                step.id
            );
            assert!(!seen.contains(&step.id), "{}", step.id);
            seen.push(step.id);
        }
        assert_eq!(seen.len(), STEPS.len());
    }

    #[test]
    fn the_first_fifteen_are_the_briefs_first_fifteen_in_order() {
        let ids: Vec<&str> = STEPS.iter().take(15).map(|step| step.id).collect();
        assert_eq!(
            ids,
            &[
                "walk",
                "fly",
                "sit",
                "chat",
                "change-clothes",
                "wear-attachment",
                "take-off-attachment",
                "create-folder",
                "create-notecard",
                "create-script",
                "rename-item",
                "copy-item",
                "move-item",
                "delete-item",
                "teleport-map",
            ]
        );
    }

    /// A Ferroan `Missing` the gaps list names is what the list is for, and the
    /// run is clean: the reference answered the step and Ferroan did not, which
    /// is the one difference the table exists to record.
    #[test]
    fn a_listed_ferroan_missing_is_what_the_gaps_list_is_for() {
        let run = walk(
            &[("create-folder", Verdict::Pass, Verdict::Missing)],
            &[("create-folder", CLOSES)],
        );
        assert!(run.judge().is_empty(), "{:?}", run.judge());
    }

    /// The same step answering on Ferroan while the list still calls it a gap:
    /// the list can only shrink, and this is the test that says how.
    #[test]
    fn a_listed_step_that_began_to_work_fails_the_run() {
        let run = walk(
            &[("create-folder", Verdict::Pass, Verdict::Pass)],
            &[("create-folder", CLOSES)],
        );
        let failures = run.judge();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("began to work"), "{}", failures[0]);
        assert!(failures[0].contains(CLOSES), "{}", failures[0]);
    }

    /// A wrong answer is a defect and not a gap, so the list does not excuse it:
    /// the step answered, and answered otherwise.
    #[test]
    fn a_listed_step_that_answers_wrong_fails_too() {
        let run = walk(
            &[("create-folder", Verdict::Pass, Verdict::Fail)],
            &[("create-folder", CLOSES)],
        );
        let failures = run.judge();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].starts_with("ferroan:"), "{}", failures[0]);
    }

    #[test]
    fn a_missing_step_no_line_names_fails_the_run() {
        let run = walk(&[("walk", Verdict::Pass, Verdict::Missing)], &[]);
        let failures = run.judge();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].contains("no gaps line names it"),
            "{}",
            failures[0]
        );
    }

    /// The reference region is the pin, so a step it did not answer is the step
    /// at fault and not a gap: no line of either list excuses it. This is the
    /// rule that makes `look-at-profile` a result rather than a shrug.
    #[test]
    fn a_missing_step_on_the_reference_side_is_never_excused() {
        let run = walk(
            &[("look-at-profile", Verdict::Missing, Verdict::Missing)],
            &[("look-at-profile", CLOSES)],
        );
        let failures = run.judge();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].starts_with("csharp:"), "{}", failures[0]);
        assert!(
            failures[0].contains("no gaps line excuses"),
            "{}",
            failures[0]
        );
    }

    #[test]
    fn a_failure_on_the_reference_side_fails_whatever_the_list_says() {
        let run = walk(
            &[("walk", Verdict::Fail, Verdict::Missing)],
            &[("walk", CLOSES)],
        );
        let failures = run.judge();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].starts_with("csharp:"), "{}", failures[0]);
    }

    /// A step the untried list names that the walk does do: that list shrinks
    /// too, and a line left behind says the walk still cannot do a step it now
    /// records a verdict for.
    #[test]
    fn an_untried_step_the_walk_now_does_fails_the_run() {
        let mut run = walk(&[("fly", Verdict::Pass, Verdict::Pass)], &[]);
        // `walk` leaves the untried list to the steps it did not take, so the line
        // this test is about is the one a list left behind would carry.
        run.untried.push(untried_line("fly", TEACHES));
        let failures = run.judge();
        assert!(
            failures
                .iter()
                .any(|line| line.contains("is untried in the list while the walk does it")),
            "{failures:?}"
        );
        assert!(
            failures
                .iter()
                .any(|line| line.contains("began to work") && line.contains(TEACHES)),
            "{failures:?}"
        );
        run.untried.retain(|line| line.step != "fly");
        assert!(run.judge().is_empty(), "{:?}", run.judge());
    }

    /// A step recorded `Untried` with no line naming it, on either side.
    #[test]
    fn an_untried_step_no_line_names_fails_the_run() {
        let mut run = walk(&[("fly", Verdict::Untried, Verdict::Untried)], &[]);
        run.untried.retain(|line| line.step != "fly");
        let failures = run.judge();
        assert_eq!(failures.len(), 2, "{failures:?}");
        assert!(
            failures
                .iter()
                .all(|line| line.contains("no untried line names it")),
            "{failures:?}"
        );
    }

    /// One side saying `Untried` and the other not: the walk is the same walk on
    /// both servers, so the two recordings cannot disagree about what it does.
    #[test]
    fn a_step_one_side_records_untried_and_the_other_does_not_fails() {
        let mut run = walk(&[("fly", Verdict::Untried, Verdict::Pass)], &[]);
        run.untried.push(untried_line("fly", TEACHES));
        let failures = run.judge();
        assert!(
            failures.iter().any(|line| line.starts_with("ferroan:")
                && line.contains("is untried in the list while the walk does it")),
            "{failures:?}"
        );
        // The C# side recorded the same untried verdict the list names, so it is
        // the Ferroan side alone that the line is about.
        assert!(
            !failures
                .iter()
                .any(|line| line.starts_with("csharp:") && line.contains("while the walk does it")),
            "{failures:?}"
        );
    }

    /// A step in both lists is a contradiction: it cannot be a step the server
    /// did not answer and a step the walk never did.
    #[test]
    fn a_step_named_in_both_lists_fails_the_run() {
        let mut run = walk(&[("fly", Verdict::Untried, Verdict::Untried)], &[]);
        run.untried.push(untried_line("fly", TEACHES));
        run.gaps.push(gap("fly", CLOSES));
        let failures = run.judge();
        // The contradiction is the only failure: both sides recorded the verdict
        // the untried line names, so nothing else is left to say about the step.
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].contains("cannot both be true"),
            "{}",
            failures[0]
        );
        assert!(failures[0].contains(CLOSES) && failures[0].contains(TEACHES));
    }

    /// Every step of the first hour needs a row on both sides, listed or not. An
    /// empty comparison is therefore thirty-nine failures and not one.
    #[test]
    fn an_empty_comparison_fails_on_every_step() {
        let failures = judge(&[], &[], &[], &[]);
        assert_eq!(failures.len(), STEPS.len(), "{failures:?}");
        assert!(
            failures
                .iter()
                .all(|line| line.contains("recorded on neither server")),
            "{failures:?}"
        );
    }

    /// A step one recording carries and the other does not, and listed besides:
    /// the manager's ruling is that a step without a row on one side is a failure
    /// whether it is listed or not, so the old escape hatch -- a listed step the
    /// coverage loop skipped -- is gone and this is the test that says so.
    #[test]
    fn a_step_recorded_on_one_server_only_fails_even_when_listed() {
        let mut run = walk(&[("walk", Verdict::Pass, Verdict::Pass)], &[]);
        run.gaps.push(gap("walk", CLOSES));
        run.ferroan.retain(|row| row.step != "walk");
        let failures = run.judge();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].contains("recorded on one server only"),
            "{}",
            failures[0]
        );
    }

    #[test]
    fn a_step_name_the_gaps_file_does_not_know_is_an_error() {
        let run = walk(&[("walk", Verdict::Pass, Verdict::Pass)], &[]);
        let failures = judge(
            &run.csharp,
            &run.ferroan,
            &[gap("not-a-step", "Q911")],
            &run.untried,
        );
        assert!(
            failures
                .iter()
                .any(|line| line.contains("not a step of the first hour")),
            "{failures:?}"
        );
    }

    #[test]
    fn a_step_name_the_untried_file_does_not_know_is_an_error() {
        let run = walk(&[("walk", Verdict::Pass, Verdict::Pass)], &[]);
        let failures = judge(
            &run.csharp,
            &run.ferroan,
            &[],
            &[untried_line("not-a-step", "Q911")],
        );
        assert!(
            failures
                .iter()
                .any(|line| line.contains("not a step of the first hour")),
            "{failures:?}"
        );
    }

    /// A row naming a step that is not in the list is refused by the judge and
    /// not only by the parser that feeds it: `judge` is public, so a caller
    /// outside this crate can hand it rows nothing parsed.
    #[test]
    fn a_row_naming_a_step_the_list_does_not_know_fails_the_run() {
        let unknown = Observed {
            step: "fly-to-the-moon".to_owned(),
            verdict: Verdict::Pass,
            note: "a note".to_owned(),
        };
        let failures = judge(&[unknown], &[], &[], &[]);
        assert!(
            failures
                .iter()
                .any(|line| line == "csharp: fly-to-the-moon is not a step of the first hour"),
            "{failures:?}"
        );
    }

    #[test]
    fn the_table_prints_both_servers_side_by_side_in_step_order() {
        let run = walk(
            &[
                ("walk", Verdict::Pass, Verdict::Pass),
                ("sit", Verdict::Pass, Verdict::Fail),
            ],
            &[("create-folder", "Q911")],
        );
        let text = run.table();
        let rows: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(rows.len(), STEPS.len(), "one row per step");
        assert!(rows[0].starts_with("walk"), "{}", rows[0]);
        assert!(rows[0].contains("PASS"), "{}", rows[0]);
        assert!(rows[2].starts_with("sit"), "{}", rows[2]);
        assert!(rows[2].contains("PASS"), "{}", rows[2]);
        assert!(rows[2].contains("FAIL"), "{}", rows[2]);
        assert!(rows[7].contains("Q911"), "{}", rows[7]);
        // A step neither list names carries a dash and not a blank, so the column
        // is never the only thing telling two rows apart.
        assert!(rows[0].ends_with('-'), "{}", rows[0]);
    }

    /// The untried column is the second list's own item, so a reader of the
    /// table can see which of the two a step belongs to without opening either.
    #[test]
    fn the_table_names_the_item_that_teaches_an_untried_step() {
        let run = walk(&[("walk", Verdict::Pass, Verdict::Pass)], &[]);
        let text = run.table();
        let rows: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        let fly = rows
            .iter()
            .find(|row| row.starts_with("fly "))
            .expect("the fly row");
        assert!(fly.contains("UNTRIED"), "{fly}");
        assert!(fly.contains(TEACHES), "{fly}");
    }

    #[test]
    fn the_table_shows_a_step_a_run_never_recorded_as_missing() {
        let text = render_table(&[], &[], &[], &[]);
        let rows: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(rows.len(), STEPS.len());
        assert!(rows.iter().all(|row| row.contains("MISSING")));
    }

    /// No row lets its step id run into its verdict, and the check is on every row
    /// and not on the two that printed that way. A twenty-wide step column took
    /// `script-out-of-object` and `open-object-contents` to the brim and gave
    /// `script-out-of-objectUNTRIED` in two rows a reader is least likely to guess
    /// the shape of; the width is a constant, and the next id the walk grows is
    /// longer than either, so pinning the two would only pin today's names.
    #[test]
    fn no_table_row_runs_the_step_id_into_its_verdict() {
        let run = walk(&[("walk", Verdict::Pass, Verdict::Pass)], &[]);
        let text = run.table();
        let rows: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(rows.len(), STEPS.len());
        for row in &rows {
            let id = STEPS
                .iter()
                .map(|step| step.id)
                .find(|id| row.starts_with(*id))
                .unwrap_or_else(|| panic!("no known step id begins the row: {row}"));
            let after = row
                .chars()
                .nth(id.chars().count())
                .unwrap_or_else(|| panic!("the row ends at its step id: {row}"));
            assert!(
                after == ' ',
                "{id} runs into {after} with no column between them: {row}"
            );
        }
    }

    /// Both lists read one line per step, and each names the item for its own
    /// half of the split: a gaps line closes a step, an untried line teaches one.
    #[test]
    fn a_list_file_is_read_one_line_per_step() {
        let gaps = parse_gaps("# a comment\n\nwalk\tQ922\tthe door does not exist yet\n")
            .expect("the gaps file reads");
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].step, "walk");
        assert_eq!(gaps[0].closes, "Q922");
        assert_eq!(gaps[0].why, "the door does not exist yet");

        let untried = parse_untried("# a comment\n\nfly\tQ967\tthe walk has no fly step\n")
            .expect("the untried file reads");
        assert_eq!(untried.len(), 1);
        assert_eq!(untried[0].step, "fly");
        assert_eq!(untried[0].teaches, "Q967");
        assert_eq!(untried[0].why, "the walk has no fly step");
    }

    /// A line that is not three fields is an error in both lists, and the refusal
    /// names the list it came from and the verb that list uses, so a reader knows
    /// which of the two files to open.
    #[test]
    fn a_line_that_is_not_three_fields_is_an_error() {
        assert!(parse_gaps("walk\n").is_err());
        assert!(parse_gaps("walk\tQ922\n").is_err());
        assert!(parse_gaps("\tQ922\twhy\n").is_err());
        assert!(parse_untried("fly\n").is_err());
        assert!(parse_untried("fly\tQ967\n").is_err());
        assert!(parse_untried("\tQ967\twhy\n").is_err());

        let error = parse_gaps("walk\n").expect_err("a short line is refused");
        assert!(error.contains("an item that closes it"), "{error}");
        let error = parse_untried("fly\n").expect_err("a short line is refused");
        assert!(error.contains("an item that teaches it"), "{error}");
    }

    #[test]
    fn a_line_naming_an_unknown_step_is_an_error() {
        assert!(parse_gaps("not-a-step\tQ911\twhy\n").is_err());
        assert!(parse_untried("not-a-step\tQ911\twhy\n").is_err());
    }

    #[test]
    fn a_step_listed_twice_is_an_error() {
        assert!(parse_gaps("walk\tQ922\tone\nwalk\tQ923\ttwo\n").is_err());
        assert!(parse_untried("fly\tQ967\tone\nfly\tQ936\ttwo\n").is_err());
    }

    /// Each list has its own byte bound and its own id, and the refusal names the
    /// bound of the list that was read.
    #[test]
    fn a_list_file_past_its_byte_bound_is_refused() {
        let mut text = String::new();
        while text.len() <= GAPS_BYTES {
            text.push_str("# padding padding padding padding padding padding\n");
        }
        assert!(text.len() > GAPS_BYTES && text.len() > UNTRIED_BYTES);
        let error = parse_gaps(&text).expect_err("the gaps file is too big");
        assert!(error.contains("past the"), "{error}");
        assert!(error.contains("the gaps file"), "{error}");
        assert!(
            error.contains(&GAPS_BYTES.to_string()),
            "the refusal names the bound it hit: {error}"
        );
        let error = parse_untried(&text).expect_err("the untried file is too big");
        assert!(error.contains("past the"), "{error}");
        assert!(error.contains("the untried file"), "{error}");
        assert!(
            error.contains(&UNTRIED_BYTES.to_string()),
            "the refusal names the bound it hit: {error}"
        );
    }

    #[test]
    fn a_recording_is_read_back_with_its_verdicts_and_notes() {
        let text = recording_text(
            "ferroan",
            &[Observed {
                step: "chat".to_owned(),
                verdict: Verdict::Pass,
                note: "heard on channel 0".to_owned(),
            }],
        );
        assert_eq!(side_of(&text).expect("the side reads"), "ferroan");
        let rows = parse_recording(text.as_bytes()).expect("the recording reads");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].step, "chat");
        assert_eq!(rows[0].verdict, Verdict::Pass);
        assert_eq!(rows[0].note, "heard on channel 0");
    }

    #[test]
    fn a_recording_with_an_unknown_word_is_an_error() {
        let text = "# side: csharp\nwalk MAYBE\n";
        assert!(parse_recording(text.as_bytes()).is_err());
    }

    #[test]
    fn a_recording_that_repeats_a_step_is_an_error() {
        let text = "# side: csharp\nwalk PASS a\nwalk FAIL b\n";
        assert!(parse_recording(text.as_bytes()).is_err());
    }

    #[test]
    fn a_recording_past_its_byte_bound_is_refused() {
        let mut text = String::new();
        while text.len() <= RECORD_BYTES {
            text.push_str("walk PASS padding padding padding padding padding\n");
        }
        let error = parse_recording(text.as_bytes()).expect_err("it is too big");
        assert!(error.contains("past the"), "{error}");
    }

    /// Neither parser carries a row limit, because a row limit could not fire:
    /// an unknown or repeated step is an error, so the step list is the row
    /// bound. This is the test that says so -- a file naming every step parses
    /// to exactly `STEPS.len()` rows well inside its byte bound, and naming one
    /// of them twice is the only way past it. A count bound of 128 or 256 would
    /// have sat above that number unreachable and below it a tripwire for the
    /// day the step list grew.
    #[test]
    fn a_file_naming_every_step_parses_inside_its_byte_bound() {
        let mut gaps = String::from("# every step of the first hour\n");
        let mut untried = String::from("# every step of the first hour\n");
        let mut rows = String::from("# side: csharp\n");
        for step in STEPS {
            gaps.push_str(&format!("{}\tQ922\tthe door does not exist yet\n", step.id));
            untried.push_str(&format!("{}\tQ967\tthe walk does not do it yet\n", step.id));
            rows.push_str(&format!("{} PASS the region answered\n", step.id));
        }
        assert!(
            gaps.len() <= GAPS_BYTES,
            "the whole gaps list is {} bytes, past {}",
            gaps.len(),
            GAPS_BYTES
        );
        assert_eq!(
            parse_gaps(&gaps).expect("the whole list parses").len(),
            STEPS.len()
        );
        assert!(
            untried.len() <= UNTRIED_BYTES,
            "the whole untried list is {} bytes, past {}",
            untried.len(),
            UNTRIED_BYTES
        );
        assert_eq!(
            parse_untried(&untried)
                .expect("the whole list parses")
                .len(),
            STEPS.len()
        );
        assert!(
            rows.len() <= RECORD_BYTES,
            "the whole recording is {} bytes, past {}",
            rows.len(),
            RECORD_BYTES
        );
        assert_eq!(
            parse_recording(rows.as_bytes())
                .expect("the whole recording parses")
                .len(),
            STEPS.len()
        );

        gaps.push_str(&format!("{}\tQ923\ta second time\n", STEPS[0].id));
        assert!(
            parse_gaps(&gaps).is_err(),
            "a step named twice is the only way past the step list"
        );
        untried.push_str(&format!("{}\tQ936\ta second time\n", STEPS[0].id));
        assert!(
            parse_untried(&untried).is_err(),
            "a step named twice is the only way past the step list here either"
        );
        rows.push_str(&format!("{} PASS again\n", STEPS[0].id));
        assert!(parse_recording(rows.as_bytes()).is_err());
    }

    /// A scratch directory this test owns and removes, named for the test so two
    /// of them cannot land on one another in a parallel run.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("q922-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        dir
    }

    /// The cap runs inside the read and not after it, and the refusal says so:
    /// the file is four times the bound and the bytes it names are the bound plus
    /// one, which is all `Read::take` kept. A reader that measured the file after
    /// reading it whole would name the file's own length here, so this is the
    /// assertion that tells the two apart -- the parsers would refuse the file
    /// either way and prove nothing about where the bound runs.
    #[test]
    fn a_file_past_its_cap_is_refused_while_it_is_read() {
        let dir = scratch("cap-over");
        let record = dir.join("region.first-hour.txt");
        let mut text = String::from("# side: ferroan\n");
        while text.len() <= RECORD_BYTES * 4 {
            text.push_str("walk PASS padding padding padding padding padding\n");
        }
        std::fs::write(&record, &text).expect("the recording");
        assert!(text.len() > RECORD_BYTES);

        let error = read_recording_bytes(&record).expect_err("it is past the cap");
        assert!(error.contains("past the"), "{error}");
        assert!(
            error.contains(&format!("{} bytes", RECORD_BYTES + 1)),
            "the read kept one byte past the bound and not the file: {error}"
        );

        let gaps = dir.join("gaps.txt");
        let mut list = String::from("# a list past its own cap\n");
        while list.len() <= GAPS_BYTES * 4 {
            list.push_str("walk\tQ922\tthe door does not exist yet\n");
        }
        std::fs::write(&gaps, &list).expect("the list");
        let error = read_gaps_file(&gaps).expect_err("it is past the cap");
        assert!(error.contains("past the"), "{error}");
        assert!(
            error.contains(&format!("{} bytes", GAPS_BYTES + 1)),
            "the read kept one byte past the bound and not the file: {error}"
        );

        let untried = dir.join("untried.txt");
        let mut list = String::from("# a list past its own cap\n");
        while list.len() <= UNTRIED_BYTES * 4 {
            list.push_str("fly\tQ967\tthe walk does not do it yet\n");
        }
        std::fs::write(&untried, &list).expect("the list");
        let error = read_untried_file(&untried).expect_err("it is past the cap");
        assert!(error.contains("past the"), "{error}");
        assert!(
            error.contains(&format!("{} bytes", UNTRIED_BYTES + 1)),
            "the untried read kept one byte past its own bound and not the file: {error}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_inside_its_cap_reads_whole_and_parses() {
        let dir = scratch("cap-under");
        let record = dir.join("region.first-hour.txt");
        std::fs::write(
            &record,
            recording_text(
                "ferroan",
                &[Observed {
                    step: "walk".to_owned(),
                    verdict: Verdict::Pass,
                    note: "an avatar update".to_owned(),
                }],
            ),
        )
        .expect("the recording");
        let rows = read_recording_file(&record).expect("it reads");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].step, "walk");

        let gaps = dir.join("gaps.txt");
        std::fs::write(&gaps, "walk\tQ922\tthe door does not exist yet\n").expect("the list");
        let list = read_gaps_file(&gaps).expect("it reads");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].closes, "Q922");

        let untried = dir.join("untried.txt");
        std::fs::write(&untried, "fly\tQ967\tthe walk does not do it yet\n").expect("the list");
        let list = read_untried_file(&untried).expect("it reads");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].teaches, "Q967");

        // An absent file is an error and not an empty list: a run that reads no
        // gaps has every step unlisted and missing, which is not the same as a
        // run whose gaps were read, and a run that reads no untried list has
        // every untried step unexcused.
        assert!(read_gaps_file(&dir.join("absent.txt")).is_err());
        assert!(read_untried_file(&dir.join("absent.txt")).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_side_that_is_not_one_of_the_two_is_an_error() {
        assert!(side_of("# side: rust\n").is_err());
        assert!(side_of("# nothing here\n").is_err());
    }

    #[test]
    fn a_note_is_cut_on_a_character_boundary() {
        let mut note = String::new();
        for _ in 0..200 {
            note.push('é');
        }
        let cut = cut_note(&note);
        assert!(cut.chars().count() <= NOTE_BYTES / 2 + 1, "{cut}");
        assert!(cut.ends_with('…'), "{cut}");
        // A short note keeps its whole text and gains no ellipsis.
        assert_eq!(cut_note("plain"), "plain");
    }

    /// The bound does not always land on a character boundary, and the cut has to
    /// walk back to the one before it rather than slice through the middle of a
    /// character. The note above cannot show that: 200 two-byte characters put
    /// every even offset -- 240 included -- on a boundary, so the walk back is
    /// never entered and deleting it keeps the suite green. This one puts the
    /// bound inside a two-byte character on purpose, which is the shape a
    /// recording's third field can carry, since the field is whatever bytes the
    /// file holds up to the line end.
    #[test]
    fn a_note_whose_bound_lands_inside_a_character_is_cut_back_to_the_one_before() {
        let mut note = "a".repeat(NOTE_BYTES - 1);
        note.push('é');
        assert_eq!(note.len(), NOTE_BYTES + 1, "the note straddles the bound");
        assert!(
            !note.is_char_boundary(NOTE_BYTES),
            "the bound is inside the character, which is the point"
        );

        let cut = cut_note(&note);
        // The cut keeps the bytes before the bound and gains the ellipsis, so no
        // part of the split character reaches the table.
        assert_eq!(cut, format!("{}…", "a".repeat(NOTE_BYTES - 1)));
        assert_eq!(cut.len(), NOTE_BYTES - 1 + '…'.len_utf8());

        // The same note one byte shorter straddles nothing, and the same note one
        // byte longer still cuts at the same boundary: the walk back lands on the
        // character before the bound whichever side of it the file ends on.
        let shorter = note[..NOTE_BYTES - 1].to_owned();
        assert_eq!(cut_note(&shorter), shorter);
        let mut longer = note.clone();
        longer.push('x');
        assert_eq!(cut_note(&longer), cut);
    }

    /// The untried list is the other half of the split the manager ruled on, and
    /// it names exactly the steps this walk does not knock: one line per step, no
    /// more and no fewer, each with the item that teaches it.
    #[test]
    fn the_shipped_untried_file_names_every_step_this_walk_does_not_knock() {
        let text = include_str!("../../../fixtures/first-hour/untried.txt");
        let untried = parse_untried(text).expect("the shipped untried file parses");
        let mut listed: Vec<&str> = untried.iter().map(|line| line.step.as_str()).collect();
        let mut expected: Vec<&str> = STEPS
            .iter()
            .map(|step| step.id)
            .filter(|id| !KNOCKED.contains(id))
            .collect();
        listed.sort_unstable();
        expected.sort_unstable();
        assert_eq!(
            listed, expected,
            "a step is walked nowhere and named in no list, or the list names a step the walk does"
        );
        for line in &untried {
            assert!(
                !line.teaches.is_empty(),
                "{} names nothing that teaches it",
                line.step
            );
            assert!(
                !line.why.is_empty(),
                "{} says nothing about why the walk does not do it",
                line.step
            );
        }
    }

    /// The gaps list is the other half, and it holds `Missing` steps only: every
    /// step it names is one the walk knocks on, and no step is named in both.
    #[test]
    fn the_shipped_gaps_file_names_only_steps_the_walk_knocks() {
        let gaps = parse_gaps(include_str!("../../../fixtures/first-hour/gaps.txt"))
            .expect("the shipped gaps file parses");
        let untried = parse_untried(include_str!("../../../fixtures/first-hour/untried.txt"))
            .expect("the shipped untried file parses");
        for gap in &gaps {
            assert!(
                KNOCKED.contains(&gap.step.as_str()),
                "{} is a step the walk does not do, so it is untried and not a gap",
                gap.step
            );
            assert!(
                !gap.closes.is_empty(),
                "{} names nothing that closes it",
                gap.step
            );
            assert!(
                untried.iter().all(|line| line.step != gap.step),
                "{} is named as both a gap and an untried step",
                gap.step
            );
        }
    }

    #[test]
    fn every_knocked_step_is_a_step_of_the_first_hour() {
        for id in KNOCKED {
            assert!(
                Step::find(id).is_some(),
                "{id} is knocked on but is not a step"
            );
        }
    }

    #[test]
    fn a_verdict_orders_untried_above_missing_above_fail_above_pass() {
        assert!(Verdict::Untried > Verdict::Missing);
        assert!(Verdict::Missing > Verdict::Fail);
        assert!(Verdict::Fail > Verdict::Pass);
        assert_eq!(Verdict::parse("MISSING").expect("a word"), Verdict::Missing);
        assert_eq!(Verdict::parse("UNTRIED").expect("a word"), Verdict::Untried);
        assert!(Verdict::parse("missing").is_err());
        assert!(Verdict::Pass.answered());
        assert!(Verdict::Fail.answered());
        assert!(!Verdict::Missing.answered());
        assert!(
            !Verdict::Untried.answered(),
            "a step the walk does not do got no answer"
        );
    }
}
