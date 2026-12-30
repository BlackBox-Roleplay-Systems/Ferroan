// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q922: the first hour of an ordinary resident, as one table over two servers.
//!
//! The module holds the parts of the check that do not need a region: the step
//! list, the three verdicts, the expected-gap list, the recording a run writes
//! and the table the two runs are put side by side in. [`crate::scenario::first_hour`]
//! drives the two bots and writes the recording; `xtask/src/first_hour.rs`
//! reads the two recordings, judges them against the gap list and writes the
//! table. Both read this module, so a rule is written once.
//!
//! A step says `Pass`, `Fail` or `Missing`. `Missing` is the answer to a step
//! whose door does not exist yet: the viewer's packet went out and nothing came
//! back inside [`STEP_WAIT`]. The run goes on after a failure. The list of
//! expected gaps is [`GAPS_PATH`], one line per step and the item that closes
//! it; a listed step that begins to work fails the run, so the list can only
//! shrink.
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

/// The bytes of a gaps file and of a recording, both read back from disk. Each
/// reports under its own limit id, `bot.first-hour-gaps-bytes` and
/// `bot.first-hour-record-bytes`.
///
/// These two are the only size bounds either file carries, and that is not an
/// omission. A row count bound would be dead: both parsers refuse an unknown or
/// repeated step, so a list names at most `STEPS.len()` steps and a recording
/// carries at most that many, whatever the file holds -- a test holds both
/// parsers to that number. A count bound set above it could never fire, and set
/// below it would refuse a legitimate list the day the step list grows past it.
pub const GAPS_BYTES: usize = 16 * 1024;
pub const RECORD_BYTES: usize = 64 * 1024;

/// The expected-gap list, one line per step whose door does not exist yet.
pub const GAPS_PATH: &str = "fixtures/first-hour/gaps.txt";

/// The route a gaps-file refusal reports under.
const GAPS_ROUTE: &str = "first-hour.gaps";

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
    /// The packet the viewer sends to knock on the door.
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

/// The steps this part of Q922 knocks on: the ones whose answer this crate can
/// bound from the region's own dispatch.
///
/// Every other step is named in `fixtures/first-hour/gaps.txt`, and the test at
/// the bottom of this file holds the two lists to each other in both directions.
pub const KNOCKED: &[&str] = &[
    "walk",
    "chat",
    "instant-message",
    "look-at-profile",
    "build-object",
    "link-objects",
    "copy-object",
];

/// The first hour, in the order the brief lists it. Steps 1 to 38 are the
/// brief's; step 39 is the shirt edit Q931 adds to the clothes family, and it
/// stays last so the first fifteen are the brief's first fifteen by position.
///
/// The `door` column names the packet the viewer sends. Whether a running region
/// answers it is decided by the pin's own handler dictionary,
/// `LLClientView.cs` 8487-8752 at Pin10 `7dbaf74dd6`, whose 222 entries
/// [docs/found/Q852-recv.md](../../../docs/found/Q852-recv.md) surveys.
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
        "ImprovedInstantMessage",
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
    Step::new("find-person", "find a person", "FindAgent", "udp"),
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
        "RequestMultipleObjects",
        "udp",
    ),
    Step::new("select-land", "select land", "ParcelSelectObjects", "udp"),
    Step::new(
        "upload-texture",
        "upload a texture",
        "AssetUploadRequest, RequestXfer",
        "udp",
    ),
    Step::new(
        "upload-mesh",
        "upload a mesh",
        "AssetUploadRequest, RequestXfer",
        "udp",
    ),
    Step::new("log-out-in", "log out and in again", "LogoutRequest", "udp"),
    // Q931, the clothes family's second step. Last, so positions 1 to 15 stay
    // the brief's first fifteen.
    Step::new(
        "edit-shirt-save",
        "edit a shirt and save it",
        "UpdateInventoryItem",
        "udp",
    ),
];

/// What one step said on one server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// The region answered and the answer is the one the step looks for.
    Pass,
    /// The region answered and the answer is not the one the step looks for.
    Fail,
    /// The viewer's packet went out and nothing came back inside [`STEP_WAIT`].
    Missing,
}

impl Verdict {
    /// The word the table and the recording print.
    pub const fn word(self) -> &'static str {
        match self {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::Missing => "MISSING",
        }
    }

    /// Parse a recording's verdict word. Anything else is an error: a
    /// recording this tool did not write is not a recording to judge.
    pub fn parse(word: &str) -> Result<Self, String> {
        match word {
            "PASS" => Ok(Verdict::Pass),
            "FAIL" => Ok(Verdict::Fail),
            "MISSING" => Ok(Verdict::Missing),
            other => Err(format!("unknown verdict {other}")),
        }
    }

    /// Whether the step began to work: it got an answer at all.
    pub const fn answered(self) -> bool {
        !matches!(self, Verdict::Missing)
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

/// One line of the expected-gap list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The step whose door does not exist yet.
    pub step: String,
    /// The item that closes it.
    pub closes: String,
    /// What is missing, in one line.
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
/// Four rules, and only these:
///
/// - a step that failed on either server, whatever the list says;
/// - a step the gaps list names that began to work on the Ferroan side, so the
///   list can only shrink;
/// - a step the gaps list does not name that is `Missing` on either side, so a
///   new gap cannot arrive unnoticed;
/// - a step the gaps list does not name that one recording carries and the other
///   does not, or that neither carries, so a half-recorded step cannot pass as
///   the two servers agreeing.
///
/// A gaps line naming a step that is not in `STEPS` is a failure of its own, and
/// so is a row naming one. Neither can reach here from a recording this crate
/// wrote -- both parsers refuse it first -- so the two are the backstop under
/// `judge` being public, and not the only guard.
///
/// A step the list names is `Missing` on the Ferroan side by construction, and
/// on the C# side too when the runner has no builder for its door yet. Both are
/// what the list is for. What the list cannot excuse is a Ferroan `Pass`: that
/// is the step beginning to work while the list still calls it a gap.
pub fn judge(csharp: &[Observed], ferroan: &[Observed], gaps: &[Gap]) -> Vec<String> {
    let mut failures = Vec::new();
    let listed = |id: &str| gaps.iter().any(|gap| gap.step == id);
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
                    // A wrong answer is a defect, not a gap: the list excuses a
                    // step that never answered, never one that answered wrong.
                    failures.push(format!("{side}: {} {} ({})", step.id, step.label, row.note));
                }
                Verdict::Missing => {
                    if !listed(step.id) {
                        failures.push(format!(
                            "{side}: {} {} got no answer and no gaps line names it",
                            step.id, step.label
                        ));
                    }
                }
                Verdict::Pass => {
                    if side == "ferroan" && listed(step.id) {
                        failures.push(format!(
                            "ferroan: {} {} began to work while {} still names it as a gap",
                            step.id,
                            step.label,
                            closer_of(gaps, step.id)
                        ));
                    }
                }
            }
        }
    }
    for step in STEPS {
        if listed(step.id) {
            continue;
        }
        let on_csharp = csharp.iter().any(|row| row.step == step.id);
        let on_ferroan = ferroan.iter().any(|row| row.step == step.id);
        match (on_csharp, on_ferroan) {
            (true, true) => {}
            (false, false) => failures.push(format!(
                "{} {} was recorded on neither server and no gaps line names it",
                step.id, step.label
            )),
            (true, false) | (false, true) => {
                let side = if on_csharp { "ferroan" } else { "csharp" };
                failures.push(format!(
                    "{side}: {} {} was recorded on one server only and no gaps line names it",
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
    failures
}

fn closer_of(gaps: &[Gap], id: &str) -> String {
    gaps.iter()
        .find(|gap| gap.step == id)
        .map_or_else(|| "the list".to_owned(), |gap| gap.closes.clone())
}

/// The table, both servers side by side, one row per step in [`STEPS`] order.
///
/// A step a run never recorded is `MISSING` on that side with the note `not
/// recorded`, so a run that died halfway still prints a whole table and the
/// hole is visible in it.
pub fn render_table(csharp: &[Observed], ferroan: &[Observed], gaps: &[Gap]) -> String {
    let mut text = String::from(
        "# Q922 the first hour: one row per step, the two servers side by side\n\
         # PASS the region answered and the answer is the one the step looks for\n\
         # FAIL the region answered and it is not\n\
         # MISSING the viewer's packet went out and nothing came back inside the wait\n\
         # gap: the item that closes the step, from fixtures/first-hour/gaps.txt\n\
         # step                C#      Ferroan  gap\n",
    );
    for step in STEPS {
        let closed = gaps
            .iter()
            .find(|gap| gap.step == step.id)
            .map_or("-", |gap| gap.closes.as_str());
        text.push_str(&format!(
            "{:<20}{:<8}{:<9}{}\n",
            step.id,
            word_of(csharp, step.id),
            word_of(ferroan, step.id),
            closed
        ));
    }
    text
}

fn word_of(observed: &[Observed], id: &str) -> &'static str {
    observed
        .iter()
        .find(|row| row.step == id)
        .map_or("MISSING", |row| {
            // The enum's own word, so a row that never arrived and a row that
            // arrived missing print the same word and the note column of the
            // recording tells them apart.
            row.verdict.word()
        })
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
    let bytes = read_within(
        path,
        GAPS_BYTES,
        ferroan_diag::BOT_FIRST_HOUR_GAPS_BYTES,
        GAPS_ROUTE,
    )?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| format!("{} is not UTF-8: {error}", path.display()))?;
    parse_gaps(text)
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
pub fn parse_gaps(text: &str) -> Result<Vec<Gap>, String> {
    if text.len() > GAPS_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::BOT_FIRST_HOUR_GAPS_BYTES,
            Kind::Hard,
            GAPS_BYTES as u64,
            text.len() as u64,
            GAPS_ROUTE,
        );
        return Err(format!(
            "the gaps file is {} bytes, past the {} this reads",
            text.len(),
            GAPS_BYTES
        ));
    }
    let mut gaps = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let step = fields.next().unwrap_or_default().trim();
        let closes = fields.next().unwrap_or_default().trim();
        let why = fields.next().unwrap_or_default().trim();
        if step.is_empty() || closes.is_empty() || why.is_empty() {
            return Err(format!(
                "gaps line {} needs a step, an item that closes it and a reason",
                number + 1
            ));
        }
        if Step::find(step).is_none() {
            return Err(format!(
                "gaps line {} names {step}, which is not a step of the first hour",
                number + 1
            ));
        }
        if gaps.iter().any(|gap: &Gap| gap.step == step) {
            return Err(format!("gaps line {} names {step} twice", number + 1));
        }
        gaps.push(Gap {
            step: step.to_owned(),
            closes: closes.to_owned(),
            why: why.to_owned(),
        });
    }
    Ok(gaps)
}

/// Parse one run's recording. The first non-comment line of every row is the
/// step's id and the second its verdict word; the rest of the line is the note.
///
/// Bounded by [`RECORD_BYTES`] before it is parsed, and a row whose verdict is
/// not one of the three words is an error. As with [`parse_gaps`], the rows need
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
/// boundary, so a multibyte answer cannot panic the table that prints it.
pub fn cut_note(note: &str) -> String {
    let mut end = note.len().min(NOTE_BYTES);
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
         # verdict: PASS the region answered as the step looks for, FAIL it answered otherwise, MISSING nothing came back inside the wait\n\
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

    /// A gaps list naming every step the recordings do not cover, so a test can
    /// record a step or two and leave the rest of the first hour excused.
    fn list_all_but(taken: &[&str]) -> Vec<Gap> {
        STEPS
            .iter()
            .map(|step| step.id)
            .filter(|id| !taken.contains(id))
            .map(|id| gap(id, "Q922 part 2"))
            .collect()
    }

    fn observed(pairs: &[(&str, Verdict)]) -> Vec<Observed> {
        pairs
            .iter()
            .map(|(step, verdict)| Observed {
                step: (*step).to_owned(),
                verdict: *verdict,
                note: String::new(),
            })
            .collect()
    }

    fn gap(step: &str, closes: &str) -> Gap {
        Gap {
            step: step.to_owned(),
            closes: closes.to_owned(),
            why: "the door does not exist yet".to_owned(),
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

    #[test]
    fn a_passing_run_on_both_servers_with_every_gap_listed_is_clean() {
        let gaps = list_all_but(&["walk"]);
        let csharp = observed(&[("walk", Verdict::Pass), ("create-folder", Verdict::Pass)]);
        let ferroan = observed(&[("walk", Verdict::Pass), ("create-folder", Verdict::Missing)]);
        assert!(judge(&csharp, &ferroan, &gaps).is_empty());
    }

    #[test]
    fn a_listed_step_that_began_to_work_fails_the_run() {
        let gaps = list_all_but(&[]);
        let csharp = observed(&[("create-folder", Verdict::Pass)]);
        let ferroan = observed(&[("create-folder", Verdict::Pass)]);
        let failures = judge(&csharp, &ferroan, &gaps);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("began to work"), "{}", failures[0]);
        assert!(failures[0].contains("Q922 part 2"), "{}", failures[0]);
    }

    #[test]
    fn a_listed_step_that_answers_wrong_fails_too() {
        let gaps = list_all_but(&[]);
        let csharp = observed(&[("create-folder", Verdict::Pass)]);
        let ferroan = observed(&[("create-folder", Verdict::Fail)]);
        let failures = judge(&csharp, &ferroan, &gaps);
        assert!(!failures.is_empty(), "a wrong answer is not a gap");
    }

    #[test]
    fn a_missing_step_no_line_names_fails_the_run() {
        let csharp = observed(&[("walk", Verdict::Pass)]);
        let ferroan = observed(&[("walk", Verdict::Missing)]);
        let failures = judge(&csharp, &ferroan, &list_all_but(&["walk"]));
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].contains("no gaps line names it"),
            "{}",
            failures[0]
        );
    }

    #[test]
    fn a_failure_on_the_reference_side_fails_whatever_the_list_says() {
        let gaps = list_all_but(&[]);
        let csharp = observed(&[("walk", Verdict::Fail)]);
        let ferroan = observed(&[("walk", Verdict::Missing)]);
        let failures = judge(&csharp, &ferroan, &gaps);
        assert!(
            failures.iter().any(|line| line.starts_with("csharp:")),
            "{failures:?}"
        );
    }

    #[test]
    fn a_listed_step_missing_on_both_sides_is_what_the_list_is_for() {
        let gaps = list_all_but(&[]);
        let csharp = observed(&[("create-folder", Verdict::Missing)]);
        let ferroan = observed(&[("create-folder", Verdict::Missing)]);
        assert!(judge(&csharp, &ferroan, &gaps).is_empty());
    }

    #[test]
    fn a_step_neither_run_recorded_and_no_line_names_it_fails_the_run() {
        let failures = judge(&[], &[], &[gap("create-folder", "Q911")]);
        assert!(
            failures
                .iter()
                .any(|line| line.contains("walk") && line.contains("no gaps line")),
            "{failures:?}"
        );
        assert!(
            !failures.iter().any(|line| line.contains("create-folder")),
            "the list names it: {failures:?}"
        );
    }

    #[test]
    fn a_step_name_the_gaps_file_does_not_know_is_an_error() {
        let csharp = observed(&[("walk", Verdict::Pass)]);
        let ferroan = observed(&[("walk", Verdict::Pass)]);
        let gaps = vec![gap("not-a-step", "Q911")];
        let failures = judge(&csharp, &ferroan, &gaps);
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
        let failures = judge(&[unknown], &[], &[]);
        assert!(
            failures
                .iter()
                .any(|line| line == "csharp: fly-to-the-moon is not a step of the first hour"),
            "{failures:?}"
        );
    }

    #[test]
    fn the_table_prints_both_servers_side_by_side_in_step_order() {
        let gaps = vec![gap("create-folder", "Q911")];
        let csharp = observed(&[("walk", Verdict::Pass)]);
        let ferroan = observed(&[("walk", Verdict::Pass), ("sit", Verdict::Fail)]);
        let text = render_table(&csharp, &ferroan, &gaps);
        let rows: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(rows.len(), STEPS.len(), "one row per step");
        assert!(rows[0].starts_with("walk"), "{}", rows[0]);
        assert!(rows[0].contains("PASS"), "{}", rows[0]);
        assert!(rows[2].starts_with("sit"), "{}", rows[2]);
        assert!(rows[2].contains("MISSING"), "{}", rows[2]);
        assert!(rows[2].contains("FAIL"), "{}", rows[2]);
        assert!(rows[7].contains("Q911"), "{}", rows[7]);
    }

    #[test]
    fn the_table_shows_a_step_a_run_never_recorded_as_missing() {
        let text = render_table(&[], &[], &[]);
        let rows: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(rows.len(), STEPS.len());
        assert!(rows.iter().all(|row| row.contains("MISSING")));
    }

    #[test]
    fn a_gaps_file_is_read_one_line_per_step() {
        let text = "# a comment\n\nwalk\tQ922\tthe door does not exist yet\n";
        let gaps = parse_gaps(text).expect("the file reads");
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].step, "walk");
        assert_eq!(gaps[0].closes, "Q922");
    }

    #[test]
    fn a_gaps_line_that_is_not_three_fields_is_an_error() {
        assert!(parse_gaps("walk\n").is_err());
        assert!(parse_gaps("walk\tQ922\n").is_err());
        assert!(parse_gaps("\tQ922\twhy\n").is_err());
    }

    #[test]
    fn a_gaps_line_naming_an_unknown_step_is_an_error() {
        assert!(parse_gaps("not-a-step\tQ911\twhy\n").is_err());
    }

    #[test]
    fn a_step_listed_twice_is_an_error() {
        let text = "walk\tQ922\tone\nwalk\tQ923\ttwo\n";
        assert!(parse_gaps(text).is_err());
    }

    #[test]
    fn a_gaps_file_past_its_byte_bound_is_refused() {
        let mut text = String::new();
        while text.len() <= GAPS_BYTES {
            text.push_str("# padding padding padding padding padding padding\n");
        }
        let error = parse_gaps(&text).expect_err("the file is too big");
        assert!(error.contains("past the"), "{error}");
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
        let mut rows = String::from("# side: csharp\n");
        for step in STEPS {
            gaps.push_str(&format!("{}\tQ922\tthe door does not exist yet\n", step.id));
            rows.push_str(&format!("{} PASS the region answered\n", step.id));
        }
        assert!(
            gaps.len() <= GAPS_BYTES,
            "the whole list is {} bytes, past {}",
            gaps.len(),
            GAPS_BYTES
        );
        assert_eq!(
            parse_gaps(&gaps).expect("the whole list parses").len(),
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

        // An absent file is an error and not an empty list: a run that reads no
        // gaps has every step unlisted and missing, which is not the same as a
        // run whose gaps were read.
        assert!(read_gaps_file(&dir.join("absent.txt")).is_err());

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

    #[test]
    fn the_gaps_file_names_every_step_this_part_does_not_knock() {
        let text = include_str!("../../../fixtures/first-hour/gaps.txt");
        let gaps = parse_gaps(text).expect("the shipped gaps file parses");
        let mut listed: Vec<&str> = gaps.iter().map(|gap| gap.step.as_str()).collect();
        let mut expected: Vec<&str> = STEPS
            .iter()
            .map(|step| step.id)
            .filter(|id| !KNOCKED.contains(id))
            .collect();
        listed.sort_unstable();
        expected.sort_unstable();
        assert_eq!(
            listed, expected,
            "a step is missing from the list, or the list names a step that is not a gap"
        );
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
    fn a_verdict_orders_missing_above_fail_above_pass() {
        assert!(Verdict::Missing > Verdict::Fail);
        assert!(Verdict::Fail > Verdict::Pass);
        assert_eq!(Verdict::parse("MISSING").expect("a word"), Verdict::Missing);
        assert!(Verdict::parse("missing").is_err());
        assert!(Verdict::Pass.answered());
        assert!(Verdict::Fail.answered());
        assert!(!Verdict::Missing.answered());
    }
}
