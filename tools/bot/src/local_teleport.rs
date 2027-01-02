// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q893, row P4.G14.1c1: the two servers' recordings of the scripted local
//! teleport, and the function that puts them side by side.
//!
//! This module holds the parts of the check that do not need a region: the
//! recording a run writes, the bounded reader that takes one back, and
//! [`compare`], the verdict on a pair of them. [`crate::scenario::script_local_teleport`]
//! drives the two bots and writes the recording; `xtask/src/local_teleport.rs`
//! finds the two files, reads them through here and prints the verdict. Both
//! sides read this module, so the rule is written once.
//!
//! # The verdict does not depend on the order of its arguments
//!
//! [`compare`] takes the two recordings and nothing else: no side name, no
//! "first", no flag that says which one is the port. Swapping its two arguments
//! swaps every figure in its output and changes nothing about its verdict, and
//! the test at the foot of this file says so by calling it both ways over a pair
//! that differs and a pair that agrees. That is the property the item asked for
//! and the reason it is a function and not two: a comparison with a preferred
//! side reports the preferred side's figures as the ones being measured against,
//! and a reader who ran the C# side first would read a different sentence.
//!
//! # Agreement is not correctness
//!
//! [`compare`] answers one question: did the two servers do the same thing to
//! the same avatar under the same land rule. It does not answer whether that
//! thing is right, and it cannot, because a recording carries no expectation.
//! The land rule itself is judged on the scene side by
//! `cargo xtask land-restriction verify` over
//! `fixtures/land-restriction/land-restriction.txt`, whose rows 68-70 carry the
//! narrowing and the refusal this row reproduces on a live region and whose rows
//! 80-81 carry the door's own two answers. Two servers that agree on a wrong
//! answer agree, and this module says so rather than hiding it.
//!
//! # The seven fields
//!
//! Per leg, in the order [`Recording::row`] writes them: the position before, the
//! position after, the position the region's own avatar blocks observed, the
//! position the same blocks observed at or after the script's answer line, the
//! farthest of **every** block the region read inside the bound, whether a
//! local-teleport packet was sent, and the script's answer. The first is the
//! region's own statement and the viewer's arrival respectively; the second is
//! `TeleportLocal`'s own `info.position`; the third is where the region's next
//! avatar block for the agent put it, read out of `ObjectUpdate` and
//! `ImprovedTerseObjectUpdate` alike and **whether or not any packet arrived**;
//! the fourth is that same reading taken at the answer line instead of at the
//! ask, and it is the one of the two that cannot predate the call; the fifth is
//! the greatest distance from the first any block in the bound reached, kept as
//! the position that reached it and not as a distance, so a reader of the file
//! sees the block and not only a figure derived from it; the sixth is
//! `TeleportLocal`'s presence or absence inside the leg's bound; and the seventh
//! is the line the object said after `osLocalTeleportAgent` returned, which
//! witnesses that the call ran and is not a report of its outcome, because
//! `ScenePresence.LocalTeleport` discards the reason `TestLandRestrictions`
//! hands it (`ScenePresence.cs` 1940 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, `out string _`).
//!
//! The list is in the row's order and the two documents that number the fields by
//! the order they were added -- `tools/bot/README.md` and
//! [the live-harness entry for the door](../../../docs/testing/entries/live-harness/030-the-second-case-of-the-script-door-cannot-be-recorded-on-the-pinned-region.md)
//! -- number them by that instead, where the observed position is the fifth and
//! the block read at the answer line the sixth and this one the seventh.
//!
//! # Why the observed position is a field of its own
//!
//! Because the other four cannot tell a refusal that moved the avatar from one
//! that did not. `ScenePresence.cs` 1940 returns before writing the pose and
//! before the send gate at 1955, so a leg the door refused records no packet and
//! `-` for the position after, and a leg whose region refused it *and* moved the
//! avatar anyway records exactly the same row. The review's first finding made
//! that concrete: a private build moved the refused test leg a metre east without
//! sending a packet, the region recorded X changing from `128.00021` to
//! `129.00021`, and the live scenario still passed with both script replies, zero
//! packets and an absent position after each call. The avatar's own block is the
//! one witness that does not come from the packet under test, so it is read
//! independently of it.
//!
//! [`compare`] turns on that field only where neither side's leg sent a packet.
//! Where the door did move the avatar the two figures measure different things --
//! `after` is the position the door wrote and `observed` is where the region's
//! next block found the avatar, which for a leg it had just teleported is a few
//! decimetres below it because the avatar is in flight: measured on the narrowing,
//! the door's figure is `150 128 30` and the region's first block for the avatar
//! reads `150 128 29.455175`. Comparing those would compare two servers' fall
//! rates at an arbitrary instant rather than their land rules. [`compare`] turns
//! the second observed position on under that one condition too, for the reason
//! its own field gives.
//!
//! # Why a second observed position is a field of its own
//!
//! Because the first one can predate the call. [`Leg::observed`] is the first
//! block inside the leg's bound, and the bound opens when the ask goes out, while
//! the door is called by the object that hears the ask and answered by that
//! script some milliseconds later. A block in between is a statement about where
//! the avatar stood *before* `LocalTeleport` ran, and it is the common case rather
//! than a rare one wherever the region's next block comes sooner than the script's
//! turn -- measured on a refused warm leg, a block 324 ms after the ask against an
//! answer 1 ms after it. On a refusal that matters to the field and not only to
//! its timing, because the pin returns at `ScenePresence.cs` 1940 before writing
//! the pose, so a block from before that return cannot establish what the return
//! did.
//!
//! The review measured the sequence on a live refused warm leg given 750 ms
//! between the ask and the door: X `128.00021` at 342 ms, the answer at 751 ms,
//! X `129.00021` at 797 ms. A recorder that keeps the first block of the window
//! keeps the first figure, discards the second and every block after it, and
//! writes a row the control writes to the byte.
//!
//! [`Leg::observed_after_answer`] is the same rule read at the answer line, and
//! the answer line is the witness that the call ran: the script says it *after*
//! `osLocalTeleportAgent` returns, so a block at or after it cannot predate the
//! call. The two figures together cover an update on each side of the call, which
//! is what tells a refusal that moved the avatar from one that did not; either
//! figure alone can be the pre-call one. A leg whose object said nothing has no
//! witness and carries `- - -` here whatever the region sent, which is the same
//! absence [`Leg::answer`] already reports and not a new one.
//!
//! # Why the farthest block is a field of its own
//!
//! Because a settling update arriving just after the answer hides the move the
//! next one reports. Both fields above are the **first** block of the window they
//! read, and the window stays open for a second and a half after the answer --
//! `SETTLE_AFTER_ANSWER` in the driver, clamped by `LEG_BUDGET` -- so a region
//! that reports the avatar twice inside it fills [`Leg::observed_after_answer`]
//! with the first of the two and discards the second. The review measured that on
//! the live refused leg: an encoded answer followed by two avatar updates for the
//! same local id, X `128.00021` 17 ms after it and X `129.00021` 108 ms after it,
//! Y and Z unchanged on both, no local teleport packet at all. Eleven millimetres
//! of settling and then a metre of travel, and the row the recorder wrote carried
//! X `128.00021` twice and the guard read a refusal that moved nothing.
//!
//! [`Leg::observed_furthest`] is the answer to that: the farthest any block the
//! region read inside the leg's bound put the avatar from [`Leg::before`], kept
//! as the position that reached it rather than as a distance, so the file holds a
//! block the region sent and not only a figure derived from blocks. It is not a
//! third sample of the same thing but a maximum over every sample, which is why
//! it is the one the guard reads and not one of the two it used to read: the
//! maximum over a set is never below either of the two firsts taken from it, so a
//! leg the two-field reading let through cannot be a leg this one lets through.
//! It is bounded the same way as everything else in a leg -- one position, kept
//! while a strictly farther block replaces it, no collection, and the leg's own
//! bound is what stops the loop -- and a leg with no attributable block carries
//! `- - -` here exactly as it carries it for the two fields above.

use std::io::Read;
use std::path::Path;

use ferroan_diag::{self, Kind};

/// The recording's extension, beside the region's own log. One name for the file
/// the run writes and the comparator reads: the driver derives the path with
/// [`recording_path`] and this module's reader is handed the same path.
pub const RECORD_NAME: &str = "local-teleport";

/// The bytes one recording may hold, all of it read back from disk.
///
/// A recording is outside input to the process that judges it -- the bot writes
/// it on one leg of the live harness and the comparator reads it on the other --
/// so its size is bounded before a line of it is parsed, and the bound runs
/// inside the read rather than after it, so a file past the bound costs the
/// comparator one byte over and a refusal rather than an allocation of the whole
/// file. The cap is 16 KiB and the file it holds is about a kilobyte: six comment
/// lines, four `key=value` headers, one position line and two leg rows of
/// twenty-two fields, whose longest is the 46-byte warm answer. The headroom is
/// for a note a future field carries and not for a row count, which [`LEGS`]
/// fixes at two, and it is what lets a position be added -- as the observed
/// position was, the one read at the answer line after it, and the farthest of
/// every block after those -- without moving this cap or the limit file beside
/// it.
///
/// There is no row id beside this one, and the absence is deliberate: a
/// recording holds exactly [`LEGS`] rows, one per leg, in the order the legs were
/// asked, and an unknown, repeated or reordered leg is refused by [`parse`]. The
/// leg list is the row bound, so a row count above it could never be reached.
pub const RECORD_BYTES: usize = 16 * 1024;

/// The readout route a refusal of [`RECORD_BYTES`] leaves.
const RECORD_ROUTE: &str = "local-teleport.recording";

/// The legs one run asks, in the order it asks them. The warm leg stands inside
/// the parcel that refuses nobody and is the control that says the door moves an
/// avatar at all; the test leg stands deep inside the one that refuses, and under
/// `ban-all.sql` inside the only parcel in the region.
pub const LEGS: [&str; 2] = ["warm", "test"];

/// The leg whose `before` is the login arrival and not a figure the door produced.
///
/// [`LEGS`][0] is the ask the avatar gets as soon as it has arrived, and its
/// `before` is read off the arrival report the region sent rather than off
/// anything the script door did. The two regions settle a freshly arrived avatar
/// at the same spawn point differently, and that difference is row P3.15k, which
/// is open, so [`compare`] leaves this field out of its verdict instead of
/// reporting a finding this row does not own and staying red until that row lands.
/// Nothing is hidden by it: `live compare` prints both sides' every leg, arrival
/// leg included.
///
/// The exclusion is not keyed on this index alone, and the index is not the rule.
/// A later leg's `before` is the previous leg's own `after` **only when that leg
/// sent a packet**; when it sent none the later leg was asked from wherever the
/// avatar already stood, which is the arrival again, and [`compare`] leaves that
/// figure out for the same reason and on the same authority. `from_arrival` is
/// the test, and `script-teleport-refuse` -- where neither leg gets a packet --
/// plus a `script-teleport-narrow` run whose warm leg is refused too both reach
/// it.
pub const ARRIVAL_LEG: usize = 0;

/// Whether the leg at `index` was asked from the login arrival rather than from a
/// figure the door produced: every leg before it sent no packet, so nothing moved
/// the avatar between the arrival report and this ask.
///
/// [`ARRIVAL_LEG`] is always true, there being no leg before it. So is every leg
/// after a leg that sent nothing, which is the shape a refusal records on both
/// sides and the shape a narrowing records whenever its warm leg is refused too.
/// Judging such a figure would report row P3.15k's spawn difference as a finding
/// of this row.
fn from_arrival(legs: &[Leg], index: usize) -> bool {
    legs.iter().take(index).all(|leg| leg.after.is_none())
}

/// One leg of one server's recording: one ask, one answer, and the positions and
/// the packet the region made of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    /// [`LEGS`][0] or [`LEGS`][1].
    pub name: &'static str,
    /// Where the avatar stood when the ask went out.
    pub before: [f32; 3],
    /// Where the region put it, from the leg's own `TeleportLocal`, or `None`
    /// when no packet came.
    pub after: Option<[f32; 3]>,
    /// Where the region's own avatar blocks put it inside the leg's bound, or
    /// `None` when the region broadcast nothing for the agent while the leg ran.
    ///
    /// Read independently of [`Leg::packet`], and that independence is the whole
    /// reason the field exists: a refusal records no packet and no `after`
    /// whether the avatar stood still or the region moved it anyway, because
    /// `ScenePresence.LocalTeleport` returns at `ScenePresence.cs` 1940 before
    /// writing the pose and before the send gate at 1955. The avatar's own block
    /// is the one witness that does not come from the packet under test.
    ///
    /// A leg whose region sent nothing for the agent -- an avatar that had settled
    /// before the ask went out, which is what the refused test leg of
    /// `script-teleport-refuse` records -- carries `None` here too, and the two
    /// absences are different statements: no packet says the door sent nothing,
    /// and no block says the region had nothing to say about the avatar.
    pub observed: Option<[f32; 3]>,
    /// The same reading taken at the answer line, and the one of the two that
    /// cannot predate the call.
    ///
    /// [`Leg::observed`] is the first block inside the leg's bound, and the bound
    /// opens when the ask goes out while the door is called some milliseconds
    /// later by the object that heard it, so that block can be a statement about
    /// where the avatar stood *before* `LocalTeleport` ran. This one is the first
    /// block at or after the script's answer line, and the script says that line
    /// *after* `osLocalTeleportAgent` returns, so no block arriving at or after it
    /// can predate the call. The pair is the fact and not either figure: the pin
    /// returns at `ScenePresence.cs` 1940 before writing the pose, so a refusal
    /// that moved the avatar anyway is told from one that did not only by a block
    /// that arrived after the return and a block that arrived before it.
    ///
    /// Two absences land here and they are different statements. `None` with an
    /// `answer` of `None` is a leg whose object said nothing, and then there is no
    /// witness to read the window from and the region's blocks carry no way of
    /// telling which side of the call they fall on. `None` with an answer is a leg
    /// whose region broadcast nothing for the agent after the answer, which is the
    /// absence [`Leg::observed`] states the same way about the whole window.
    pub observed_after_answer: Option<[f32; 3]>,
    /// The farthest the region's own avatar blocks put the avatar from
    /// [`Leg::before`] anywhere inside the leg's bound, or `None` when the region
    /// broadcast nothing attributable for the agent while the leg ran.
    ///
    /// The two fields above are each the **first** block of the window they read,
    /// and the post-answer window stays open for a second and a half after the
    /// answer, so a region that reports the avatar twice inside it fills
    /// [`Leg::observed_after_answer`] with the settling report and discards the
    /// moved one. This is the maximum over every block instead of a first, kept
    /// as the position that reached it and not as the distance, so the file holds
    /// a block the region sent. A tie keeps the first block of the two, which makes
    /// the figure a function of the wire and not of the order two equal-distance
    /// blocks happened to be read in.
    ///
    /// It is the field the move refusal reads, and it is strictly stronger than
    /// the pair: the maximum over a set is never below either of the two firsts
    /// taken from it, so a packetless leg whose move the pair could not see is one
    /// this sees. `None` is the same absence [`Leg::observed`] states -- nothing
    /// attributable arrived -- and is not a statement about distance.
    pub observed_furthest: Option<[f32; 3]>,
    /// Whether a `TeleportLocal` arrived inside the leg's bound.
    pub packet: bool,
    /// The answer line heard, or `None` when the object said nothing.
    pub answer: Option<String>,
}

/// One server's recording of one run.
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    /// The scenario name, which is also the seed's name:
    /// `script-teleport-narrow` or `script-teleport-refuse`.
    pub case: String,
    /// `ferroan` or `csharp`.
    pub side: String,
    /// The home region's uuid, so a recording copied between runs is visible as
    /// one rather than read as two sides of one region.
    pub region: String,
    /// The object that owes the answer lines.
    pub object: String,
    /// Where the set stands that object, in metres.
    pub position: [f32; 3],
    /// The legs, in the order they were asked.
    pub legs: Vec<Leg>,
}

impl Recording {
    /// The recording's text, in the shape [`parse`] reads back: comment lines,
    /// one `key=value` line per header figure, and then one row per leg.
    ///
    /// ```text
    /// # columns: case side region object leg before_x before_y before_z after_x after_y after_z observed_x observed_y observed_z observed_after_answer_x observed_after_answer_y observed_after_answer_z observed_furthest_x observed_furthest_y observed_furthest_z packet answer
    /// ```
    ///
    /// The answer is the last field because it is the only one that carries
    /// spaces, and a reader splits the row on whitespace and takes the rest of
    /// the line. A figure the run does not have is `-`, and `-` is not a number
    /// [`parse`] accepts in a position field: it is the row's own statement that
    /// the region sent nothing, and a leg whose `packet` says `sent` with a `-`
    /// after it, or one whose `packet` says `none` with figures after it, is
    /// refused rather than read. None of the three observed positions has such an
    /// agreement to keep with the packet column, because they and the packet are
    /// independent facts: a leg can carry a packet and no block, a block and no
    /// packet, both, or neither.
    ///
    /// Figures are rendered the way Rust renders an `f32`, the shortest string
    /// that reads back as the same value, so `128.5` stays `128.5` and a
    /// difference of one part in a thousand survives the round trip. That exactness
    /// is what lets [`compare`] test a position with `==` and not with a
    /// tolerance: both sides render from an `f32` that came off the wire as an
    /// `f32`, so a difference that survives is a difference the servers made.
    pub fn render(&self) -> String {
        let mut text = String::new();
        text.push_str("# Q893, row P4.G14.1c1: one server's recording of the scripted local\n");
        text.push_str("# teleport. Written by `cargo xtask live run <case> grid --scripted\n");
        text.push_str("# local-teleport`, read by `cargo xtask live compare <case>`, whose\n");
        text.push_str("# verdict is a function of the two sides and not of the order they are\n");
        text.push_str("# given in.\n");
        text.push_str("# columns: case side region object leg before_x before_y before_z after_x after_y after_z observed_x observed_y observed_z observed_after_answer_x observed_after_answer_y observed_after_answer_z observed_furthest_x observed_furthest_y observed_furthest_z packet answer\n");
        for (key, value) in [
            ("case", self.case.as_str()),
            ("side", self.side.as_str()),
            ("region", self.region.as_str()),
            ("object", self.object.as_str()),
        ] {
            text.push_str(&format!("{key}={value}\n"));
        }
        text.push_str(&format!(
            "position={},{},{}\n",
            self.position[0], self.position[1], self.position[2]
        ));
        for leg in &self.legs {
            text.push_str(&self.row(leg));
            text.push('\n');
        }
        text
    }

    /// One leg's row as [`Recording::render`] writes it and [`parse`] reads it,
    /// with the four header figures repeated. A row that does not repeat them is
    /// a row from a different recording, which is the one corruption a two-file
    /// comparison cannot see for itself.
    ///
    /// Twelve arguments and twenty-two whitespace-delimited fields: the four
    /// header figures, the leg's name, then each of the five positions as one
    /// argument that renders three figures -- the `before` always, and the four
    /// after it only where the run has one -- then the packet word and the answer.
    /// The fifteen position figures are the reason the count differs from the
    /// argument count, and [`RECORD_BYTES`]'s own note about the row's shape is the
    /// reason the answer is last.
    pub fn row(&self, leg: &Leg) -> String {
        format!(
            "{} {} {} {} {} {} {} {} {} {} {} {}",
            self.case,
            self.side,
            self.region,
            self.object,
            leg.name,
            point(leg.before),
            point_or_dash(leg.after),
            point_or_dash(leg.observed),
            point_or_dash(leg.observed_after_answer),
            point_or_dash(leg.observed_furthest),
            if leg.packet { "sent" } else { "none" },
            leg.answer.clone().unwrap_or_else(|| "-".to_string()),
        )
    }
}

/// One optional position as a recording carries it: the three figures, or three
/// dashes when the run has no position for it. One function for the four fields
/// that are optional, so a row cannot carry `- -` or `-- -` for one of them, and
/// [`point_of`] is the reader that takes the three dashes back as `None`.
///
/// Public because the same four fields have a second reader outside this crate:
/// `xtask/src/local_teleport.rs`'s `line` prints one leg for the live harness's
/// report, and a row and a report line that spelled the same absence two ways would
/// be two rules.
pub fn point_or_dash(value: Option<[f32; 3]>) -> String {
    value.map_or_else(|| "- - -".to_string(), point)
}

/// One position as a recording carries it: `x y z`, three figures and no
/// brackets. The shape `fixtures/land-restriction/land-restriction.txt`'s rows
/// use, and the shape [`parse`] splits on.
pub fn point(value: [f32; 3]) -> String {
    format!("{} {} {}", value[0], value[1], value[2])
}

/// The recording beside a region log: the log's own path with the extension
/// replaced. One derivation, used by the driver to write and by the harness arm
/// to keep, so the two cannot drift.
pub fn recording_path(region_log: &Path) -> std::path::PathBuf {
    region_log.with_extension(RECORD_NAME)
}

/// Read one server's recording through [`RECORD_BYTES`] and [`parse`] it after.
/// The two are one step so a caller cannot read the file uncapped and parse it
/// by accident.
pub fn read_recording(path: &Path) -> Result<Recording, String> {
    let bytes = read_within(
        path,
        RECORD_BYTES,
        ferroan_diag::BOT_LOCAL_TELEPORT_RECORD_BYTES,
        RECORD_ROUTE,
    )?;
    parse(&bytes)
}

/// The bytes of one recording, read through [`RECORD_BYTES`] without being
/// parsed. A caller that needs the file's own text reads it this way once and
/// parses the same bytes, so the file is opened once and bounded once.
pub fn read_recording_bytes(path: &Path) -> Result<Vec<u8>, String> {
    read_within(
        path,
        RECORD_BYTES,
        ferroan_diag::BOT_LOCAL_TELEPORT_RECORD_BYTES,
        RECORD_ROUTE,
    )
}

/// The bytes a read may take before it refuses. One byte past the bound, so a
/// file exactly at the bound reads and a file one byte over is refused, and the
/// refusal's own figure is the count of what was read and not of what the file
/// holds.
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

/// Parse one server's recording.
///
/// A line whose first whitespace-delimited token holds an `=` and no space is a
/// header, a line starting with `#` is a comment and a blank line is skipped;
/// every other line is a leg row. The split is on that token and not on the line,
/// because a header's value carries commas and a row's carries spaces, and the
/// one thing neither does is hold a space before its `=`.
///
/// A row holds twenty-two fields and the answer is the twenty-second and the rest
/// of the line, because the answer is the only field that carries spaces. The four
/// leading fields must repeat the header's own `case`, `side`, `region` and
/// `object`; the fifth must be a name of [`LEGS`] and the two names must arrive
/// in that order, once each; the sixth to eighth are the three before, the ninth
/// to eleventh the three after, the twelfth to fourteenth the three observed, the
/// fifteenth to seventeenth the three observed at or after the answer, the
/// eighteenth to twentieth the three furthest, the twenty-first the packet word
/// and the twenty-second the answer.
///
/// `-` stands for a figure the region did not send, and of the five position
/// triples one has an agreement to keep and four do not. The packet word has to
/// agree with the position after: `sent` with `- - -` after it and `none` with
/// three figures after it are both refused, because they are two statements about
/// one leg that cannot both be true and a recording that holds them is not a
/// measurement. None of the three observed positions agrees with anything, because
/// the region's avatar block and the door's packet are independent facts and a leg
/// can hold a packet and no block, a block and no packet, both, or neither. Each
/// triple is still all `-` or all figures, and a triple that is partly `-` is
/// refused: a position has three figures or it is absent, and half of one is not a
/// figure.
pub fn parse(bytes: &[u8]) -> Result<Recording, String> {
    if bytes.len() > RECORD_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::BOT_LOCAL_TELEPORT_RECORD_BYTES,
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
    let mut case = None;
    let mut side = None;
    let mut region = None;
    let mut object = None;
    let mut position = None;
    let mut legs = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split(' ');
        let first = fields.next().unwrap_or_default();
        if let Some((key, value)) = first.split_once('=') {
            if value.is_empty() || fields.next().is_some() {
                return Err(format!("recording line {} is not a header", number + 1));
            }
            let slot = match key {
                "case" => &mut case,
                "side" => &mut side,
                "region" => &mut region,
                "object" => &mut object,
                "position" => &mut position,
                other => {
                    return Err(format!(
                        "recording line {} names {other}, which is not a field of a recording",
                        number + 1
                    ));
                }
            };
            if slot.is_some() {
                return Err(format!("recording line {} repeats {key}", number + 1));
            }
            *slot = Some(value.to_owned());
            continue;
        }
        let case = case.clone().ok_or_else(|| {
            format!(
                "recording line {} is a leg row and the recording has no case header",
                number + 1
            )
        })?;
        let side = side.clone().ok_or_else(|| {
            format!(
                "recording line {} is a leg row and the recording has no side header",
                number + 1
            )
        })?;
        let region = region.clone().ok_or_else(|| {
            format!(
                "recording line {} is a leg row and the recording has no region header",
                number + 1
            )
        })?;
        let object = object.clone().ok_or_else(|| {
            format!(
                "recording line {} is a leg row and the recording has no object header",
                number + 1
            )
        })?;
        // `first` is the row's own case field: the header test above already took
        // it off the iterator, so re-reading here would shift every later field by
        // one and read the side as the case.
        let row_case = first;
        let row_side = fields.next().unwrap_or_default();
        let row_region = fields.next().unwrap_or_default();
        let row_object = fields.next().unwrap_or_default();
        if row_case != case || row_side != side || row_region != region || row_object != object {
            return Err(format!(
                "recording line {} repeats different header figures than the recording's own: \
                 {row_case} {row_side} {row_region} {row_object}",
                number + 1
            ));
        }
        let name = fields.next().unwrap_or_default();
        let before_fields: Vec<&str> = fields.by_ref().take(3).collect();
        let before = point_of(&before_fields, number + 1, "before")?;
        let after_fields: Vec<&str> = fields.by_ref().take(3).collect();
        let after = point_or_none(&after_fields, number + 1, "after")?;
        let observed_fields: Vec<&str> = fields.by_ref().take(3).collect();
        let observed = point_or_none(&observed_fields, number + 1, "observed")?;
        let answered_fields: Vec<&str> = fields.by_ref().take(3).collect();
        let observed_after_answer =
            point_or_none(&answered_fields, number + 1, "observed_after_answer")?;
        let furthest_fields: Vec<&str> = fields.by_ref().take(3).collect();
        let observed_furthest = point_or_none(&furthest_fields, number + 1, "observed_furthest")?;
        // The row's own text for the position after, so the refusal below quotes
        // what the line says and not a second reading of it.
        let after_text = point_or_dash(after);
        let packet = fields.next().unwrap_or_default();
        match packet {
            "sent" if after.is_some() => {}
            "none" if after.is_none() => {}
            "sent" | "none" => {
                return Err(format!(
                    "recording line {} says the {name} leg's packet column is {packet} and its \
                     position after is {after_text}, which cannot both be true",
                    number + 1
                ));
            }
            other => {
                return Err(format!(
                    "recording line {} says the {name} leg's packet column is {other}, which is \
                     neither `sent` nor `none`",
                    number + 1
                ));
            }
        }
        let answer = fields.next();
        let answer = match answer {
            None => None,
            Some("") => None,
            Some("-") => None,
            Some(rest) => {
                let tail: String = fields.collect::<Vec<&str>>().join(" ");
                Some(if tail.is_empty() {
                    rest.to_owned()
                } else {
                    format!("{rest} {tail}")
                })
            }
        };
        // The leg's name has to be one of `LEGS` and it has to be the next one:
        // an unknown name, a repeated one and the two the wrong way round are
        // all the same fact -- this row does not arrive in the order it was asked
        // -- and one test covers all three.
        let order = LEGS.iter().position(|leg| *leg == name).ok_or_else(|| {
            format!(
                "recording line {} names {name}, which is not a leg of this row; the two are \
                     {LEGS:?}",
                number + 1
            )
        })?;
        if order != legs.len() {
            return Err(format!(
                "recording line {} names {name}, and the legs arrive in the order {LEGS:?}",
                number + 1
            ));
        }
        legs.push(Leg {
            name: LEGS[order],
            before,
            after,
            observed,
            observed_after_answer,
            observed_furthest,
            packet: packet == "sent",
            answer,
        });
    }
    let (Some(case), Some(side), Some(region), Some(object), Some(position)) =
        (case, side, region, object, position)
    else {
        return Err(
            "the recording has no case, side, region, object and position headers".to_string(),
        );
    };
    let position = position
        .split(',')
        .map(|figure| {
            figure
                .parse::<f32>()
                .map_err(|error| format!("the recording's position is not three figures: {error}"))
        })
        .collect::<Result<Vec<f32>, String>>()?;
    if position.len() != 3 {
        return Err(format!(
            "the recording's position holds {} figures, not three",
            position.len()
        ));
    }
    if legs.len() != LEGS.len() {
        return Err(format!(
            "the recording holds {} legs, and a run asks {LEGS:?}",
            legs.len()
        ));
    }
    Ok(Recording {
        case,
        side,
        region,
        object,
        position: [position[0], position[1], position[2]],
        legs,
    })
}

/// One position triple of a recording: `- - -` is the whole of an absence and
/// three figures are the whole of a position.
///
/// The length is tested first and not left to [`point_of`], because a row that
/// ends early would otherwise read its one or two dashes as a complete absence
/// and carry on to the packet column, where the refusal would name the wrong
/// field. A triple that is partly `-` is refused here as well: it names one
/// position and not another, and half a position is not a figure.
fn point_or_none(
    fields: &[&str],
    line: usize,
    what: &'static str,
) -> Result<Option<[f32; 3]>, String> {
    if fields.len() != 3 {
        return Err(format!(
            "recording line {line} holds {} figures where the leg's {what} needs three",
            fields.len()
        ));
    }
    if fields.iter().all(|figure| *figure == "-") {
        return Ok(None);
    }
    if fields.contains(&"-") {
        return Err(format!(
            "recording line {line} holds some but not all of the leg's {what}"
        ));
    }
    Ok(Some(point_of(fields, line, what)?))
}

/// Three figures into a position. `line` is the 1-based line number the caller
/// has already computed and `what` names the field in the refusal, so a message
/// says which of a leg's positions was not a number. `-` is refused here and not
/// accepted: the triple of `- - -` is the whole of a leg's absence and it is
/// handled by [`point_or_none`], which knows whether the packet column agrees
/// with the triple it came back from.
fn point_of(fields: &[&str], line: usize, what: &'static str) -> Result<[f32; 3], String> {
    if fields.len() != 3 {
        return Err(format!(
            "recording line {line} holds {} figures where the leg's {what} needs three",
            fields.len()
        ));
    }
    let mut parsed = [0.0_f32; 3];
    for (index, figure) in fields.iter().enumerate() {
        parsed[index] = figure.parse().map_err(|error| {
            format!("recording line {line}'s {what} figure {figure} is not a number: {error}")
        })?;
    }
    Ok(parsed)
}

/// One field where the two sides disagree.
///
/// The two sides are named on the entry and not carried by the caller, because
/// [`compare`] takes a pair of recordings and nothing else: the names come off
/// the recordings themselves, so a reader sees which side said which figure and
/// the comparator's signature stays a pair.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    /// The leg the field belongs to.
    pub leg: &'static str,
    /// Which of the seven fields it is, named as [`Recording::row`] writes it:
    /// `before`, `after`, `observed`, `observed_after_answer`, `observed_furthest`,
    /// `packet` or `answer`.
    pub field: &'static str,
    /// The side the first argument claimed.
    pub first_side: String,
    /// What that side recorded.
    pub first: String,
    /// The side the second argument claimed.
    pub second_side: String,
    /// What that side recorded.
    pub second: String,
}

/// The verdict on a pair of recordings.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// Both sides recorded the same seven things for both legs, save the figures
    /// the comparison leaves out and names: a `before` that is the login arrival,
    /// and any observed position on a leg either side's door moved.
    Agree,
    /// The two recordings are not of the same thing, so there is nothing to
    /// compare: a different case, a different object, or a set standing somewhere
    /// else. Carries the reason.
    Uncomparable(String),
    /// The two servers did different things, and each entry is one field of one
    /// leg where they parted.
    Differ(Vec<Difference>),
}

impl std::fmt::Display for Verdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Agree => write!(f, "the two servers agree"),
            Self::Uncomparable(reason) => {
                write!(f, "the two recordings are not comparable: {reason}")
            }
            Self::Differ(differences) => {
                writeln!(
                    f,
                    "the two servers differ in {} field(s)",
                    differences.len()
                )?;
                for difference in differences {
                    writeln!(
                        f,
                        "  {} {}: {} recorded {}, {} recorded {}",
                        difference.leg,
                        difference.field,
                        difference.first_side,
                        difference.first,
                        difference.second_side,
                        difference.second
                    )?;
                }
                write!(
                    f,
                    "  agreement is not correctness: the land rule itself is judged by `cargo xtask land-restriction verify`"
                )
            }
        }
    }
}

/// Put two servers' recordings of one case side by side.
///
/// The two arguments are the pair and nothing else: no side name and no flag
/// saying which is which, so the verdict is a function of the pair and not of the
/// order it is given in. Swapping them swaps every figure a [`Verdict::Differ`]
/// carries and the two side names each entry reports, and leaves the verdict's
/// variant alone -- `Agree` for a pair that agrees in either order, `Differ` for a
/// pair that parts in either order. The figures do depend on the order and have
/// to: a sentence that named neither side's number would be a comparison nobody
/// could act on. What must not depend on the order is the conclusion, and
/// `the_verdict_is_a_function_of_the_pair_and_not_of_its_order` says so over a
/// pair that agrees and a pair that parts.
///
/// The comparison is exact. Both sides render an `f32` that came off the wire as
/// an `f32` with the same shortest-round-trip formatting, so a figure that differs
/// differs by as much as the servers made it differ by and not by as much as a
/// tolerance allowed. A difference in `z` is a real finding and is reported as
/// one: `ScenePresence.LocalTeleport` only ever raises `newpos.Z` to
/// `posZLimit` (`ScenePresence.cs` 1977-1980 at Pin10), so a region that lowers
/// it has not ported that line, and a tolerance would have swallowed exactly the
/// divergence this row exists to see.
///
/// One kind of figure is left out of that exactness, and it is named: any leg's
/// `before` that is the login arrival rather than anything the door did, which
/// belongs to row P3.15k. That is [`ARRIVAL_LEG`]'s always, and a later leg's
/// whenever every leg before it sent no packet (`from_arrival`), the shape a
/// refusal records. Every other field of every leg is compared, in both orders,
/// and `the_arrival_is_left_out_and_everything_else_is_not` says so over a pair
/// that parts in each of them -- in the exact fields each of the six parts in and
/// no others, which is the only way to tell a field that was judged from one that
/// was excluded and reported a difference beside it.
///
/// The second left out is the three observed positions, and they are left out
/// together on the legs that moved rather than on the ones that did not -- the
/// reverse of the arrival, and for the same kind of reason. Where either side's
/// door sent a `TeleportLocal` the avatar is in flight and the region's next block
/// for it reads a few decimetres below the figure the door wrote, so the fields
/// measure different things and comparing them would compare two servers' fall
/// rates at an arbitrary instant; the block read at the answer line is the same
/// reading of the same flight and the farthest block is the farthest reading of
/// the same flight, and both are left out under the same condition. Where neither
/// door sent one the avatar is still, `after` is `- - -` on both sides and turns on
/// nothing, and the observed positions are then the only thing left that can tell a
/// refusal which moved the avatar from one that did not -- the finding these fields
/// were added for. `observed` can be the figure from before the call,
/// `observed_after_answer` cannot, and `observed_furthest` is the maximum over
/// every block either of them reads first, so it is the one of the three that a
/// settling report cannot hide behind.
/// `the_observed_position_is_judged_where_no_leg_moved` says so over both halves.
pub fn compare(first: &Recording, second: &Recording) -> Verdict {
    if first.case != second.case {
        return Verdict::Uncomparable(format!(
            "one recording is of {} and the other of {}",
            first.case, second.case
        ));
    }
    if first.object != second.object {
        return Verdict::Uncomparable(format!(
            "one recording is of object {} and the other of {}",
            first.object, second.object
        ));
    }
    if first.position != second.position {
        return Verdict::Uncomparable(format!(
            "the set stands at {} in one recording and at {} in the other",
            point(first.position),
            point(second.position)
        ));
    }
    if first.side == second.side {
        return Verdict::Uncomparable(format!(
            "both recordings claim the side {}; a comparison needs one of each",
            first.side
        ));
    }
    let mut differences = Vec::new();
    for (index, name) in LEGS.iter().enumerate() {
        let Some(one) = first.legs.get(index) else {
            continue;
        };
        let Some(two) = second.legs.get(index) else {
            continue;
        };
        // A leg's `before` is judged only when neither side's figure came off the
        // door. When either side's is the arrival -- [`ARRIVAL_LEG`]'s always, and
        // any later leg's whose predecessors all sent no packet -- the figure is
        // row P3.15k's and not this row's, and the divergence that put the two
        // origins apart is already reported in that leg's `packet` and `after`.
        let arrival_figured = from_arrival(&first.legs, index) || from_arrival(&second.legs, index);
        if !arrival_figured && one.before != two.before {
            differences.push(Difference {
                leg: name,
                field: "before",
                first_side: first.side.clone(),
                first: point(one.before),
                second_side: second.side.clone(),
                second: point(two.before),
            });
        }
        if one.after != two.after {
            differences.push(Difference {
                leg: name,
                field: "after",
                first_side: first.side.clone(),
                first: point_or_dash(one.after),
                second_side: second.side.clone(),
                second: point_or_dash(two.after),
            });
        }
        // The avatar's own block is judged only where neither side's door moved
        // it. Where either did, `after` is the position the door wrote and
        // `observed` is where the region's next block found the avatar, which for
        // a leg it had just teleported is a few decimetres below it because the
        // avatar is in flight; the two fields measure different things and a
        // comparison of them is a comparison of two servers' fall rates. Where
        // neither did the avatar is still, `after` is `- - -` on both sides and
        // turns on nothing, and this is the only field left that can tell a
        // refusal which moved the avatar from one that did not.
        if !one.packet && !two.packet && one.observed != two.observed {
            differences.push(Difference {
                leg: name,
                field: "observed",
                first_side: first.side.clone(),
                first: point_or_dash(one.observed),
                second_side: second.side.clone(),
                second: point_or_dash(two.observed),
            });
        }
        // The block read at the answer line is judged under the same condition and
        // for the same reason: it is the region's own measure of the avatar as
        // well, and on a leg the door moved it reads the flight and not a landing.
        // Where neither door moved the avatar it is the figure that cannot predate
        // the call, and so the one of the pair that tells a refusal which moved the
        // avatar from one that did not.
        if !one.packet && !two.packet && one.observed_after_answer != two.observed_after_answer {
            differences.push(Difference {
                leg: name,
                field: "observed_after_answer",
                first_side: first.side.clone(),
                first: point_or_dash(one.observed_after_answer),
                second_side: second.side.clone(),
                second: point_or_dash(two.observed_after_answer),
            });
        }
        // The farthest block is judged under the same condition and for the same
        // reason as the two above it: it is the region's own measure of the avatar
        // too, taken over every block of the bound instead of the first of them,
        // and on a leg the door moved it reads the flight and not a landing. It is
        // the strongest of the three and the one a settling report cannot hide
        // behind, so a leg that parts here parts on a move one of the two firsts
        // did not show.
        if !one.packet && !two.packet && one.observed_furthest != two.observed_furthest {
            differences.push(Difference {
                leg: name,
                field: "observed_furthest",
                first_side: first.side.clone(),
                first: point_or_dash(one.observed_furthest),
                second_side: second.side.clone(),
                second: point_or_dash(two.observed_furthest),
            });
        }
        if one.packet != two.packet {
            differences.push(Difference {
                leg: name,
                field: "packet",
                first_side: first.side.clone(),
                first: if one.packet { "sent" } else { "none" }.to_string(),
                second_side: second.side.clone(),
                second: if two.packet { "sent" } else { "none" }.to_string(),
            });
        }
        if one.answer != two.answer {
            differences.push(Difference {
                leg: name,
                field: "answer",
                first_side: first.side.clone(),
                first: one.answer.clone().unwrap_or_else(|| "-".to_string()),
                second_side: second.side.clone(),
                second: two.answer.clone().unwrap_or_else(|| "-".to_string()),
            });
        }
    }
    if differences.is_empty() {
        Verdict::Agree
    } else {
        Verdict::Differ(differences)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGION: &str = "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01";
    const OBJECT: &str = "89300001-0000-4000-8000-000000000001";
    const ANSWER_WARM: &str = "ferroan local-teleport asked warm 150 128 30 2";
    const ANSWER_TEST: &str = "ferroan local-teleport asked test 40 128 30 2";

    /// Where the region's own avatar block put it inside the refused warm leg's
    /// bound, measured off a live `script-teleport-refuse` run: X having drifted
    /// from the arrival figure while the avatar settled. The block is the first of
    /// the leg's window and it arrives **314 ms after the ask**, which is before
    /// the script calls the door, and that is the fact the sixth field exists for.
    const WARM_OBSERVED: [f32; 3] = [128.00021, 128.00021, 26.049849];

    /// The same avatar one metre further east on the refused test leg, moved
    /// without any packet saying so -- the review's private build, whose region
    /// recorded X changing from `128.00021` to `129.00021` while the recording it
    /// wrote was indistinguishable from one that moved nothing.
    const MOVED_OBSERVED: [f32; 3] = [129.00021, 128.0001, 26.049849];

    /// Where that same run's block put the avatar **17 ms after the object's answer
    /// line**, the answer itself 752 ms after the ask and so the 750 ms the fixture
    /// gives it plus the script's own latency. The refusal wrote the pose a metre
    /// east and sent nothing, which put the avatar on banned land; under
    /// `ban-all.sql` no parcel admits it, so the region's own enforcement fell
    /// through to `Scene.GetNearestRegionEdgePosition` (`Scene.cs` 6259-6287) and
    /// put it on the nearer edge at 0.5 m inside, `size_x - 0.5` being 255.5 for a
    /// 256 m region with the avatar's own Y kept. The blocks every 91 ms after this
    /// one carry it down to the floor at X and Y unchanged, and the recorder that
    /// kept only the first block of the window discarded all of them.
    const AFTER_ANSWER_OBSERVED: [f32; 3] = [255.5, 128.00021, 26.040142];

    /// The deepest fall figure the four kept recordings of 1 January 2027 hold, and
    /// the shape of the figure [`Leg::observed_furthest`] exists to carry. A
    /// recording holds the first block of a window and the first at or after the
    /// answer, and the region broadcast a block every 91 ms after each of them
    /// carrying the avatar further down at X and Y unchanged: 128.2 m from the leg's
    /// start here, against 128.0 m for the other fall figure and 127.5 m for the
    /// block read at the answer. Every one of those three is a **first**, and the
    /// farthest block of the window that holds one is at least as deep as each of
    /// them by an amount no kept file states, because a recording holds firsts and
    /// not the maximum.
    const FARTHEST_OBSERVED: [f32; 3] = [255.5, 128.00021, 13.1364975];

    /// One leg of a fixture recording, with all three observed positions left empty.
    ///
    /// The helper is a shape and not a measurement, and the empty observed is part
    /// of the shape: every recording it builds has a leg the door moved or no leg
    /// at all, and `compare` turns the three on only where no leg moved, so a
    /// fixture that filled them in would have to fill them in with a fall rate and
    /// two sides that agreed about one. The measured figures are in
    /// `the_observed_position_is_judged_where_no_leg_moved` and
    /// `the_second_observed_position_is_judged_where_no_leg_moved`, which build
    /// their own legs, and in `the_arrival_is_left_out_and_everything_else_is_not`,
    /// which puts one on a leg that sent nothing.
    fn leg(name: &'static str, after: Option<[f32; 3]>, answer: Option<&str>) -> Leg {
        Leg {
            name,
            before: [128.0, 128.0, 30.0],
            after,
            observed: None,
            observed_after_answer: None,
            observed_furthest: None,
            packet: after.is_some(),
            answer: answer.map(str::to_owned),
        }
    }

    fn recording(side: &str, case: &str) -> Recording {
        Recording {
            case: case.to_string(),
            side: side.to_string(),
            region: REGION.to_string(),
            object: OBJECT.to_string(),
            position: [140.0, 128.0, 26.5],
            legs: vec![
                leg("warm", Some([150.0, 128.0, 30.0]), Some(ANSWER_WARM)),
                leg("test", Some([128.5, 128.5, 30.0]), Some(ANSWER_TEST)),
            ],
        }
    }

    /// The refused shape of [`recording`]: both legs silent, both answered, and the
    /// case named for the side that recorded it.
    ///
    /// A leg whose door sent a packet is judged on `after` and `packet`; a leg whose
    /// door sent none is judged on the three observed fields as well, and this is
    /// the only shape [`compare`] turns them on for. Three tests want it -- one for
    /// the pair a refusal records, one for the arrival leg's six judged fields and
    /// one for the test leg's `before` -- so it is a helper and not a closure inside
    /// any of them.
    fn refusal(side: &str) -> Recording {
        Recording {
            case: "script-teleport-refuse".to_string(),
            legs: vec![
                leg("warm", None, Some(ANSWER_WARM)),
                leg("test", None, Some(ANSWER_TEST)),
            ],
            ..recording(side, "script-teleport-refuse")
        }
    }

    /// The verdict of a pair that must part, and the exact fields it parts in.
    ///
    /// "Is a difference" is what the entries of
    /// `the_arrival_is_left_out_and_everything_else_is_not` used to ask, and it is
    /// what a wrong exclusion also answers: an entry whose own field was never
    /// judged still reports a difference when any other field of the same leg is
    /// incoherent, which is what the `after` entry is. The field list is the claim
    /// that the field the entry is named for is the field that was read.
    fn assert_judged(verdict: &Verdict, name: &str, judged: &[(&str, &str)]) {
        let Verdict::Differ(differences) = verdict else {
            panic!("the {name} of the arrival leg is judged: {verdict:?}");
        };
        let fields: Vec<_> = differences.iter().map(|one| (one.leg, one.field)).collect();
        assert_eq!(
            fields.as_slice(),
            judged,
            "the {} of the arrival leg is judged, in these fields and no others: \
             {differences:?}",
            name
        );
    }

    /// One of the two bound tests at a time.
    ///
    /// Both read a process-wide counter, so without this the two interleave and each
    /// delta is a race rather than a measure. `scenario.rs` holds the same guard for
    /// the same reason over its own window tests, and its doc records that a narrow
    /// window did open under release timing.
    fn bound_guard() -> std::sync::MutexGuard<'static, ()> {
        static BOUND: std::sync::Mutex<()> = std::sync::Mutex::new(());
        BOUND
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// How many times one bound has refused, counted out of the readout's own
    /// `metrics`. Same shape as `ferroan-region`'s `give_drive.rs`, which reads its
    /// own bound's refusals out of the same line.
    ///
    /// The id is passed as a literal and not out of the catalog, because the catalog
    /// constant is one of the two things the mutation this witnesses replaces: a
    /// constant swapped for a made-up string leaves the `Err` text -- which names the
    /// bound and not the id -- green, and only a lookup written out in full reddens.
    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The readout's own line for one bound, or a panic holding the whole readout.
    ///
    /// The line is the one `ferroan_diag` pushes for a key the first time it is hit
    /// inside a minute and rate-limits after that, so exactly one line survives per
    /// bound however many refusals the tests below push, and the figures that differ
    /// between them -- the length each input held -- are deliberately not asserted.
    fn bound_refusal_readout(limit: &str) -> String {
        let readout = ferroan_diag::render();
        let prefix = format!("limit {limit} ");
        readout
            .lines()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("the readout holds no line for {limit}:\n{readout}"))
            .to_owned()
    }

    /// The pair travels: render, read, and the recording that comes back is the
    /// one that went in. Every field, both branches of `-`, and the two answers
    /// with their spaces.
    #[test]
    fn a_recording_survives_the_round_trip() {
        let sent = recording("ferroan", "script-teleport-narrow");
        let back = parse(sent.render().as_bytes()).expect("the rendered recording parses");
        assert_eq!(back, sent);
        // A refusal on both legs: no packet, no position after, and the answer
        // still heard, because the script says its line either way.
        let refused = Recording {
            case: "script-teleport-refuse".to_string(),
            side: "csharp".to_string(),
            legs: vec![
                leg("warm", None, Some(ANSWER_WARM)),
                leg("test", None, Some(ANSWER_TEST)),
            ],
            ..recording("csharp", "script-teleport-refuse")
        };
        let text = refused.render();
        // The warm row with every position after `before` absent: the after, the
        //   observed, the second observed and the furthest, three figures of `-`
        //   each, and then the packet word and the answer.
        assert!(
            text.contains("warm 128 128 30 - - - - - - - - - - - - none "),
            "{text}"
        );
        let back = parse(text.as_bytes()).expect("a refusal parses");
        assert_eq!(back, refused);
        assert_eq!(back.legs[0].after, None);
        assert_eq!(back.legs[1].after, None);
        assert_eq!(back.legs[0].observed, None);
        assert!(!back.legs[0].packet);
        assert!(!back.legs[1].packet);
        // An absence in one position field is not an absence in the other three.
        // The review's first finding is a leg with no packet, no position after
        // and a position the region's own blocks observed, its second is the same
        // leg read at the answer, and its fourth is the same leg's window taken
        // whole: a block the region reported after the first at or after the answer
        // and the two firsts cannot carry. All four statements are filled here with
        // three different measured figures and read back three different figures,
        // because one figure written into two columns round trips and parses and is
        // caught only by comparing the three.
        let mut observed = refused.clone();
        observed.legs[0].observed = Some(WARM_OBSERVED);
        observed.legs[0].observed_after_answer = Some(AFTER_ANSWER_OBSERVED);
        observed.legs[0].observed_furthest = Some(FARTHEST_OBSERVED);
        let back = parse(observed.render().as_bytes()).expect("an observed refusal parses");
        assert_eq!(back, observed);
        assert_eq!(back.legs[0].after, None);
        assert_eq!(back.legs[0].observed, Some(WARM_OBSERVED));
        assert_eq!(
            back.legs[0].observed_after_answer,
            Some(AFTER_ANSWER_OBSERVED)
        );
        assert_eq!(back.legs[0].observed_furthest, Some(FARTHEST_OBSERVED));
        assert_ne!(
            back.legs[0].observed, back.legs[0].observed_after_answer,
            "the first and the second observed columns hold one figure"
        );
        assert_ne!(
            back.legs[0].observed_after_answer, back.legs[0].observed_furthest,
            "the second and the furthest observed columns hold one figure"
        );
        assert_ne!(
            back.legs[0].observed, back.legs[0].observed_furthest,
            "the first and the furthest observed columns hold one figure"
        );
        assert!(
            !back.legs[0].packet,
            "an avatar block is not a teleport packet, and the two fields stay apart"
        );
    }

    /// **The two observed positions travel apart**, which is the property the
    /// second one was added for and the one a row that reads the same column twice
    /// gets wrong without failing any other test here.
    ///
    /// The two figures are the pair one live `script-teleport-refuse` run measured
    /// off its own UDP capture, with 750 ms given between the ask and the door and
    /// a region whose refusal moved the avatar a metre east without sending a
    /// packet: the block 314 ms after the ask put the avatar at `128.00021
    /// 128.00021 26.049849`, and the block 17 ms after the script's answer line --
    /// which came 752 ms after the ask -- put it at `255.5 128.00021 26.040142`.
    /// They are read off the capture beside the recording and not decoded from the
    /// recording under test, which is the only way a pair like this can be a
    /// measurement.
    ///
    /// The third observed field rides along in this row as `- - -`, which is the
    /// shape [`leg`] gives and not a measurement of that leg's window: the window
    /// held the fall blocks the region broadcast every 91 ms after
    /// [`AFTER_ANSWER_OBSERVED`], and a recording of that run holds firsts. All
    /// three filled with three different figures at once is
    /// `a_recording_survives_the_round_trip`'s second half.
    #[test]
    fn the_two_observed_positions_travel_apart() {
        let record = Recording {
            case: "script-teleport-refuse".to_string(),
            side: "ferroan".to_string(),
            legs: vec![
                Leg {
                    observed: Some(WARM_OBSERVED),
                    observed_after_answer: Some(AFTER_ANSWER_OBSERVED),
                    ..leg("warm", None, Some(ANSWER_WARM))
                },
                leg("test", None, Some(ANSWER_TEST)),
            ],
            ..recording("ferroan", "script-teleport-refuse")
        };
        let text = record.render();
        let row = text
            .lines()
            .find(|line| line.starts_with("script-teleport-refuse "))
            .expect("the recording holds a row of its own case");
        // Twenty-two columns, and the last of them is the answer's line of eight words
        //   rather than one field, so the row is twenty-nine whitespace fields.
        assert_eq!(
            row.split(' ').count(),
            21 + ANSWER_WARM.split(' ').count(),
            "twenty-two columns with the answer's own words: {row}"
        );
        // The three furthest columns are where the row puts them, between the second
        //   observed triple and the packet word, and the answer is still last.
        assert!(
            text.contains(
                " observed_after_answer_z observed_furthest_x observed_furthest_y observed_furthest_z packet answer\n"
            ),
            "{}",
            text.lines()
                .find(|line| line.starts_with("# columns:"))
                .expect("the recording names its columns")
        );
        let back = parse(text.as_bytes()).expect("a recording of both figures parses");
        assert_eq!(back, record);
        assert_eq!(back.legs[0].observed, Some(WARM_OBSERVED));
        assert_eq!(
            back.legs[0].observed_after_answer,
            Some(AFTER_ANSWER_OBSERVED)
        );
        // One figure in both columns would still round trip, and would still parse
        // to the same twenty-two fields, so the two are compared against each other
        // and not only against what was written.
        assert_ne!(
            back.legs[0].observed, back.legs[0].observed_after_answer,
            "the two observed columns hold one figure, so a row cannot tell the \
             block from before the call from the one after it"
        );
    }

    /// **The verdict does not depend on the order of its arguments**, which is the
    /// property the item asked for and the one a comparison with a preferred side
    /// gets wrong. Called both ways over a pair that agrees and a pair that
    /// differs, and the verdicts are equal and the figures are the ones each
    /// argument's own side recorded.
    #[test]
    fn the_verdict_is_a_function_of_the_pair_and_not_of_its_order() {
        let ferroan = recording("ferroan", "script-teleport-narrow");
        let csharp = recording("csharp", "script-teleport-narrow");
        let forward = compare(&ferroan, &csharp);
        let backward = compare(&csharp, &ferroan);
        assert_eq!(forward, Verdict::Agree);
        assert_eq!(backward, forward, "an agreeing pair depends on its order");

        let parting = Recording {
            legs: vec![
                leg("warm", Some([150.0, 128.0, 30.0]), Some(ANSWER_WARM)),
                leg("test", Some([100.5, 128.5, 30.0]), Some(ANSWER_TEST)),
            ],
            ..recording("csharp", "script-teleport-narrow")
        };
        let forward = compare(&ferroan, &parting);
        let backward = compare(&parting, &ferroan);
        // The verdict's kind is what does not depend on the order, and it is what
        // the item asked of the function. Its figures do depend on it, and they
        // have to: a sentence that named neither side's number would be a
        // comparison nobody could act on.
        assert_eq!(kind(&forward), kind(&backward));
        assert_eq!(kind(&forward), "differ");
        let (Verdict::Differ(one), Verdict::Differ(two)) = (&forward, &backward) else {
            panic!("a parting pair must differ in both orders: {forward:?} {backward:?}");
        };
        assert_eq!(one.len(), 1, "{one:?}");
        assert_eq!(two.len(), one.len());
        for (forwarded, reversed) in one.iter().zip(two) {
            assert_eq!(forwarded.leg, reversed.leg);
            assert_eq!(forwarded.field, reversed.field);
            assert_eq!(forwarded.first_side, reversed.second_side);
            assert_eq!(forwarded.second_side, reversed.first_side);
            assert_eq!(forwarded.first, reversed.second);
            assert_eq!(forwarded.second, reversed.first);
        }
        // One field, the test leg's position after: 128.5 from a region that
        // narrowed into the free parcel and 100.5 from one that did not.
        assert_eq!(one[0].leg, "test");
        assert_eq!(one[0].field, "after");
        assert_eq!(one[0].first, "128.5 128.5 30");
        assert_eq!(one[0].second, "100.5 128.5 30");
        assert_eq!(one[0].first_side, "ferroan");
        assert_eq!(one[0].second_side, "csharp");
    }

    /// Two recordings whose legs both heard no answer agree, and that agreement
    /// is the reason `run` in `scenario::script_local_teleport` turns a silent
    /// leg into an error rather than a note appended to a pass. A region that
    /// never ran the object's script and a region that ran it and refused it
    /// both record no position after and no answer, and the verdict is a function
    /// of the pair, so it would report `Agree` about two objects that never
    /// spoke. The verdict cannot tell those two apart and is not asked to; the
    /// driver is where the silence is refused, and this test says why.
    #[test]
    fn a_pair_of_silent_recordings_agrees_which_is_why_silence_is_refused_upstream() {
        let silent = |side: &str| Recording {
            legs: vec![leg("warm", None, None), leg("test", None, None)],
            ..recording(side, "script-teleport-narrow")
        };
        let forward = compare(&silent("ferroan"), &silent("csharp"));
        let backward = compare(&silent("csharp"), &silent("ferroan"));
        assert_eq!(kind(&forward), "agree");
        assert_eq!(kind(&backward), "agree");
    }

    /// The arrival leg loses one field and not the leg: its `before` is the only
    /// difference the verdict does not turn on, in either order, and its other six
    /// fields and the next leg's `before` are each still judged. The measured pair
    /// this was written for differs in exactly that field, and it is the login
    /// arrival and not the door: row P3.15k owns it.
    ///
    /// The six are judged over two bases and not one, and the split is the reason
    /// the comparator excludes the observed positions. A leg whose door sent a
    /// packet is judged on `after` and `packet`, and the first three entries part on
    /// the narrowing's own shape; the three observed fields are turned on only where
    /// neither side's door sent one, so they part on the refused shape and name one
    /// field each. Judging all six on the narrowing left the observed entries
    /// reporting the same two fields as the `after` entry -- `after` and `packet`,
    /// with the observed figure never read -- and a loop that asked only whether the
    /// verdict was a difference could not tell the two apart, which is what this
    /// entry's own comment used to claim it could. Each entry now asserts the exact
    /// fields it parts in, and the three observed entries assert that they part in
    /// one.
    #[test]
    fn the_arrival_is_left_out_and_everything_else_is_not() {
        let base = |side: &str| recording(side, "script-teleport-narrow");
        assert_eq!(kind(&compare(&base("ferroan"), &base("csharp"))), "agree");

        let arrived = |side: &str| {
            let mut record = base(side);
            record.legs[ARRIVAL_LEG].before = [128.0001, 128.0001, 26.059996];
            record
        };
        let forward = compare(&arrived("ferroan"), &base("csharp"));
        let backward = compare(&base("csharp"), &arrived("ferroan"));
        assert_eq!(kind(&forward), "agree");
        assert_eq!(kind(&backward), "agree");

        // The next leg's `before` is the previous leg's own `after`, which the door
        // produced, and it is judged like every other figure.
        let mut moved = base("ferroan");
        moved.legs[1].before = [1.0, 2.0, 3.0];
        assert_eq!(kind(&compare(&base("csharp"), &moved)), "differ");

        let arrived_leg = base("ferroan").legs[ARRIVAL_LEG].clone();
        // The `packet` variant is a pair `parse` would refuse, and that is not what
        // is under test: `compare` reads the fields it is given and does not
        // re-read them, so the incoherence buys a difference in one field alone.
        for (name, moved, judged) in [
            (
                "after",
                Leg {
                    after: None,
                    packet: false,
                    ..arrived_leg.clone()
                },
                vec![("warm", "after"), ("warm", "packet")],
            ),
            (
                "packet",
                Leg {
                    packet: false,
                    ..arrived_leg.clone()
                },
                vec![("warm", "packet")],
            ),
            (
                "answer",
                Leg {
                    answer: None,
                    ..arrived_leg.clone()
                },
                vec![("warm", "answer")],
            ),
        ] {
            let mut record = base("ferroan");
            record.legs[ARRIVAL_LEG] = moved;
            assert_judged(&compare(&base("csharp"), &record), name, &judged);
        }

        // The three observed fields are turned on where neither side's door sent a
        // packet, which is the refused shape and not the narrowing's, so the three
        // entries below are judged on a pair the narrowing cannot produce. The
        // second is judged under the same condition and is no more the arrival than
        // the first is: the leg answered and moved nothing, so the block at or after
        // the answer is the only statement left about what the refusal did to the
        // avatar. The third is judged where neither of the other two was, which is
        // why it is a field of its own and not a figure read off them: the farthest
        // block of the window can be the only one that moved, the two firsts
        // standing still over the settling report that hides it.
        let refused_leg = refusal("ferroan").legs[ARRIVAL_LEG].clone();
        for (name, moved, judged) in [
            (
                "observed",
                Leg {
                    observed: Some(WARM_OBSERVED),
                    ..refused_leg.clone()
                },
                vec![("warm", "observed")],
            ),
            (
                "observed_after_answer",
                Leg {
                    observed_after_answer: Some(AFTER_ANSWER_OBSERVED),
                    ..refused_leg.clone()
                },
                vec![("warm", "observed_after_answer")],
            ),
            (
                "observed_furthest",
                Leg {
                    observed_furthest: Some(FARTHEST_OBSERVED),
                    ..refused_leg.clone()
                },
                vec![("warm", "observed_furthest")],
            ),
        ] {
            let mut record = refusal("ferroan");
            record.legs[ARRIVAL_LEG] = moved;
            assert_judged(&compare(&refusal("csharp"), &record), name, &judged);
        }
    }

    /// A pair in which neither leg sent a packet -- the shape `script-teleport-refuse`
    /// records, and the shape a narrowing records whenever its warm leg is refused
    /// too -- leaves the test leg's `before` out as well, because it is the arrival
    /// and not a figure the door produced. Keying the exclusion on the leg index
    /// instead judged that figure and reported row P3.15k's spawn difference as a
    /// finding of this row, on a pair whose two halves agree about the door.
    #[test]
    fn a_refusal_on_both_legs_leaves_the_test_legs_before_out_too() {
        let csharp = refusal("csharp");
        assert_eq!(
            kind(&compare(&refusal("ferroan"), &csharp)),
            "agree",
            "two refusals of the same door agree"
        );
        assert_eq!(kind(&compare(&csharp, &refusal("ferroan"))), "agree");

        // The measured P3.15k difference between the two regions' spawn points,
        // carried on both of the legs that were asked from it: left out, in either
        // order, and the door's own fields still judged.
        let mut spawned = refusal("ferroan");
        for index in 0..spawned.legs.len() {
            spawned.legs[index].before = [128.0001, 128.0001, 26.059996];
        }
        let verdict = compare(&spawned, &csharp);
        assert_eq!(
            kind(&verdict),
            "agree",
            "the spawn figure is not this row's finding: {verdict:?}"
        );

        // The exclusion is not a waiver. One side's door moved the avatar on the
        // warm leg and the other's did not: the two legs' `before` are then of
        // different origins, the divergence is reported, and it is reported in
        // `packet` and `after` -- the two fields that carry it -- and not as a
        // spawn figure.
        let mut moved = refusal("ferroan");
        moved.legs[0].after = Some([150.0, 128.0, 30.0]);
        moved.legs[0].packet = true;
        let Verdict::Differ(differences) = compare(&moved, &csharp) else {
            panic!("a door that moved on one side and not the other must part");
        };
        assert_eq!(
            differences
                .iter()
                .map(|one| (one.leg, one.field))
                .collect::<Vec<_>>(),
            vec![("warm", "after"), ("warm", "packet")],
            "{differences:?}"
        );
    }

    /// **The observed position is the refusal made visible**, and it is judged
    /// only where neither side's door moved the avatar.
    ///
    /// Both halves are measured. The refusal is `script-teleport-refuse` on the
    /// Ferroan region, whose warm leg's window holds the region's own terse block
    /// for the avatar at [`WARM_OBSERVED`] and whose test leg's window holds no
    /// block at all, the avatar having settled before the ask went out. Neither
    /// leg sent a packet, which is the door's refusal, and every other field of
    /// the pair is the same on both sides by construction: `after` is `- - -`
    /// twice and `packet` is `none` twice, so [`WARM_OBSERVED`] against nothing
    /// is the only statement a refused pair has left to make about the avatar.
    ///
    /// The in-flight half is the measured narrowing, where both doors sent on
    /// both legs: the warm leg's `after` is `150 128 30` and the region's first
    /// block for the avatar reads `150 128 29.455175`, half a metre below it,
    /// because the avatar is falling. Judging that figure would compare two
    /// servers' fall rates at an arbitrary instant rather than their land rules.
    #[test]
    fn the_observed_position_is_judged_where_no_leg_moved() {
        let refused = |side: &str, observed: Option<[f32; 3]>| Recording {
            case: "script-teleport-refuse".to_string(),
            legs: vec![
                Leg {
                    observed: Some(WARM_OBSERVED),
                    ..leg("warm", None, Some(ANSWER_WARM))
                },
                Leg {
                    observed,
                    ..leg("test", None, Some(ANSWER_TEST))
                },
            ],
            ..recording(side, "script-teleport-refuse")
        };
        let still = refused("ferroan", None);
        let moved = refused("ferroan", Some(MOVED_OBSERVED));
        let other_still = refused("csharp", None);
        let other_moved = refused("csharp", Some(MOVED_OBSERVED));

        // The recording carries the difference, which is the whole of the finding
        // and not only the verdict: the two files are of one side, one case, one
        // object and one set, and the single thing between them is the test leg's
        // observed position. No leg here has a block at or after its answer, so the
        // block read at the answer line and the farthest block are the absence
        // `- - -` in all four rows and turn on nothing; the fixture is the first
        // field's and not the other two's.
        let (quiet, loud) = (still.render(), moved.render());
        assert!(
            quiet.contains(&format!(
                " warm 128 128 30 - - - {} - - - - - - none ",
                point(WARM_OBSERVED)
            )),
            "{quiet}"
        );
        assert!(
            quiet.contains(" test 128 128 30 - - - - - - - - - - - - none "),
            "{quiet}"
        );
        assert!(
            loud.contains(&format!(
                " test 128 128 30 - - - {} - - - - - - none ",
                point(MOVED_OBSERVED)
            )),
            "{loud}"
        );
        assert_ne!(quiet, loud, "the two recordings read the same");

        // Two recordings of the same refusal agree, in either order.
        assert_eq!(kind(&compare(&still, &other_still)), "agree");
        assert_eq!(kind(&compare(&other_still, &still)), "agree");

        // A refusal that moved the avatar parts from one that did not, in that
        // field and that field alone, and in either order. Whichever side is given
        // first carries the figure and the other carries the absence.
        let moved_figure = point(MOVED_OBSERVED);
        for (one, two, first_side, second_side, first, second) in [
            (
                &still,
                &other_moved,
                "ferroan",
                "csharp",
                "- - -",
                moved_figure.as_str(),
            ),
            (
                &other_moved,
                &still,
                "csharp",
                "ferroan",
                moved_figure.as_str(),
                "- - -",
            ),
        ] {
            let Verdict::Differ(differences) = compare(one, two) else {
                panic!("a refusal that moved the avatar must part: {one:?} vs {two:?}");
            };
            assert_eq!(
                differences
                    .iter()
                    .map(|difference| (difference.leg, difference.field))
                    .collect::<Vec<_>>(),
                vec![("test", "observed")],
                "{differences:?}"
            );
            assert_eq!(differences[0].first_side, first_side);
            assert_eq!(differences[0].second_side, second_side);
            assert_eq!(differences[0].first, first);
            assert_eq!(differences[0].second, second);
        }

        // And the field is left out where a door moved the avatar, so two servers
        // whose regions caught the falling avatar at different instants still
        // agree about the land rule.
        let in_flight = |side: &str, fall: f32| Recording {
            legs: vec![
                Leg {
                    observed: Some([150.0, 128.0, 30.0 - fall]),
                    ..leg("warm", Some([150.0, 128.0, 30.0]), Some(ANSWER_WARM))
                },
                Leg {
                    observed: Some([128.5, 128.5, 30.0 - fall]),
                    ..leg("test", Some([128.5, 128.5, 30.0]), Some(ANSWER_TEST))
                },
            ],
            ..recording(side, "script-teleport-narrow")
        };
        let verdict = compare(
            &in_flight("ferroan", 0.544825),
            &in_flight("csharp", 0.021795),
        );
        assert_eq!(
            kind(&verdict),
            "agree",
            "two servers' fall rates are not their land rules: {verdict:?}"
        );
    }

    /// **The second observed position is judged under the same condition as the
    /// first**, and it is the field the fix turned on: a refused leg's block from
    /// before the answer cannot say what the door did, because
    /// `ScenePresence.LocalTeleport` writes the pose and returns at 1940 before the
    /// send gate at 1955, and its block from after the answer can. The pair has to
    /// agree about both, and a recorder that kept only the first of them wrote one
    /// row for a refusal that moved the avatar and one for a refusal that moved
    /// nothing.
    ///
    /// Both halves are the measured pair: [`WARM_OBSERVED`] is the block 314 ms
    /// after the ask and [`AFTER_ANSWER_OBSERVED`] the block 17 ms after the
    /// object's answer, 752 ms after the ask, of one live `script-teleport-refuse`
    /// run whose refusal moved the avatar. The other side's refusal moved nothing
    /// and its object answered with no block after it, so its second figure is the
    /// absence -- which is what the control run of the same day recorded, its warm
    /// leg holding one block, 279 ms after the ask and before the call, and none
    /// after it.
    #[test]
    fn the_second_observed_position_is_judged_where_no_leg_moved() {
        let refused = |side: &str, after_answer: Option<[f32; 3]>| Recording {
            case: "script-teleport-refuse".to_string(),
            legs: vec![
                Leg {
                    observed: Some(WARM_OBSERVED),
                    observed_after_answer: after_answer,
                    ..leg("warm", None, Some(ANSWER_WARM))
                },
                Leg {
                    observed: Some(WARM_OBSERVED),
                    ..leg("test", None, Some(ANSWER_TEST))
                },
            ],
            ..recording(side, "script-teleport-refuse")
        };
        let moved = refused("ferroan", Some(AFTER_ANSWER_OBSERVED));
        let still = refused("csharp", None);

        // The recording carries the difference and not only the verdict, and the
        // two rows are the same row with three more figures in the middle: the new
        // columns sit between the observed triple and the packet word.
        let (quiet, loud) = (still.render(), moved.render());
        assert!(
            quiet.contains(&format!(
                " warm 128 128 30 - - - {} - - - - - - none ",
                point(WARM_OBSERVED)
            )),
            "{quiet}"
        );
        assert!(
            loud.contains(&format!(
                " warm 128 128 30 - - - {} {} - - - none ",
                point(WARM_OBSERVED),
                point(AFTER_ANSWER_OBSERVED)
            )),
            "{loud}"
        );
        assert_ne!(quiet, loud, "the two recordings read the same");

        // Two recordings of the same refusal agree, and the second one is relabelled
        //   rather than rebuilt because `compare` refuses a pair whose two sides are
        //   the same name: it needs one of each before it will judge a field.
        assert_eq!(kind(&compare(&still, &refused("ferroan", None))), "agree");
        assert_eq!(kind(&compare(&refused("ferroan", None), &still)), "agree");

        // A refusal with a block after the answer parts from one without it, in
        // that field and that field alone, and in either order. Whichever side is
        // given first carries the figure and the other carries the absence.
        let moved_figure = point(AFTER_ANSWER_OBSERVED);
        for (one, two, first_side, second_side, first, second) in [
            (
                &moved,
                &still,
                "ferroan",
                "csharp",
                moved_figure.as_str(),
                "- - -",
            ),
            (
                &still,
                &moved,
                "csharp",
                "ferroan",
                "- - -",
                moved_figure.as_str(),
            ),
        ] {
            let Verdict::Differ(differences) = compare(one, two) else {
                panic!("a refusal with a block after the answer must part: {one:?} vs {two:?}");
            };
            assert_eq!(
                differences
                    .iter()
                    .map(|difference| (difference.leg, difference.field))
                    .collect::<Vec<_>>(),
                vec![("warm", "observed_after_answer")],
                "{differences:?}"
            );
            assert_eq!(differences[0].first_side, first_side);
            assert_eq!(differences[0].second_side, second_side);
            assert_eq!(differences[0].first, first);
            assert_eq!(differences[0].second, second);
        }

        // And the fields are left out where a door moved the avatar, all three of
        // them and not the two above, so two servers whose regions caught the
        // falling avatar at different instants after the answer still agree about
        // the land rule. The third is here because it is the one the driver's guard
        // reads, and because a fall is the shape that gives it a figure of its own:
        // the deepest block of the window is below both firsts, so each leg's
        // farthest is farther from its own `before` than either of them, and the
        // two sides' farthest differ from each other by the same fall the two above
        // differ by. Without the exclusion this pair parts in three fields per leg
        // and reads as a divergence in the land rule.
        let in_flight = |side: &str, fall: f32| Recording {
            legs: vec![
                Leg {
                    observed: Some([150.0, 128.0, 30.0 - fall]),
                    observed_after_answer: Some([150.0, 128.0, 29.0 - fall]),
                    observed_furthest: Some([150.0, 128.0, 28.0 - fall]),
                    ..leg("warm", Some([150.0, 128.0, 30.0]), Some(ANSWER_WARM))
                },
                Leg {
                    observed: Some([128.5, 128.5, 30.0 - fall]),
                    observed_after_answer: Some([128.5, 128.5, 29.0 - fall]),
                    observed_furthest: Some([128.5, 128.5, 28.0 - fall]),
                    ..leg("test", Some([128.5, 128.5, 30.0]), Some(ANSWER_TEST))
                },
            ],
            ..recording(side, "script-teleport-narrow")
        };
        let verdict = compare(
            &in_flight("ferroan", 0.544825),
            &in_flight("csharp", 0.021795),
        );
        assert_eq!(
            kind(&verdict),
            "agree",
            "two servers' fall rates are not their land rules: {verdict:?}"
        );
    }

    /// The variant a verdict is, for a comparison whose value carries figures.
    /// `Agree` carries nothing and so compares equal in either order; `Differ`
    /// and `Uncomparable` carry text that names the arguments, and the property
    /// this row rests on is about the variant and not about the text.
    fn kind(verdict: &Verdict) -> &'static str {
        match verdict {
            Verdict::Agree => "agree",
            Verdict::Uncomparable(_) => "uncomparable",
            Verdict::Differ(_) => "differ",
        }
    }

    /// Two recordings of two different land rules are not a comparison, and the
    /// refusal says which two. A compare that quietly judged `narrow` against
    /// `refuse` would report a difference every time and call it a finding.
    #[test]
    fn two_cases_are_not_comparable() {
        let narrow = recording("ferroan", "script-teleport-narrow");
        let refuse = recording("csharp", "script-teleport-refuse");
        match compare(&narrow, &refuse) {
            Verdict::Uncomparable(reason) => {
                assert!(reason.contains("script-teleport-narrow"), "{reason}");
                assert!(reason.contains("script-teleport-refuse"), "{reason}");
            }
            other => panic!("two cases must be refused, got {other:?}"),
        }
    }

    /// A recording that is not this row's is refused rather than read: an unknown
    /// leg, a repeated leg, the legs the wrong way round, a packet column that
    /// contradicts the position after it, four position fields that are partly
    /// absent and four that are not numbers, a header repeated, a header that is
    /// not one of the five, a position that is not three figures, and a file past
    /// the bound.
    #[test]
    fn a_recording_that_is_not_this_row_is_refused() {
        let good = recording("ferroan", "script-teleport-narrow").render();
        // The warm row's own text from the position after through the packet word,
        //   and one mutation per position field of that row: the after triple, the
        //   observed triple, the second observed triple and the furthest triple,
        //   each partly absent and each holding a word that is not a number. The
        //   anchor is asserted to be in the row once before any of them is applied,
        //   because a `replace` whose pattern matches nothing returns the row it was
        //   given, that row parses, and the assertion below then reads a mutation
        //   that never fired as one that did.
        let sent_row = ["150 128 30", "- - -", "- - -", "- - -", "sent"].join(" ");
        assert_eq!(
            good.matches(&sent_row).count(),
            1,
            "the anchor is the warm row's own text: {good}"
        );
        let cut = |after: &str, observed: &str, answered: &str, furthest: &str| {
            good.replace(
                &sent_row,
                &format!("{after} {observed} {answered} {furthest} sent"),
            )
        };
        for (name, text) in [
            ("an unknown leg", good.replace("warm ", "cold ")),
            ("the legs the wrong way round", {
                let mut lines: Vec<String> = good.lines().map(str::to_owned).collect();
                let first = lines
                    .iter()
                    .position(|line| line.starts_with("script-teleport-narrow "))
                    .expect("the warm row");
                lines.swap(first, first + 1);
                lines.join("\n")
            }),
            ("a repeated header", format!("{good}\nside=ferroan\n")),
            ("an unknown header", format!("{good}\nagent=none\n")),
            ("a missing header", good.replace("side=ferroan\n", "")),
            (
                "a packet column that contradicts the position",
                cut("- - -", "- - -", "- - -", "- - -"),
            ),
            (
                "a position after that is partly absent",
                cut("150 - 30", "- - -", "- - -", "- - -"),
            ),
            (
                "a position after that is not a number",
                cut("150 here 30", "- - -", "- - -", "- - -"),
            ),
            (
                "an observed position that is partly absent",
                cut("150 128 30", "128 - -", "- - -", "- - -"),
            ),
            (
                "an observed position that is not a number",
                cut("150 128 30", "here - -", "- - -", "- - -"),
            ),
            (
                "a second observed position that is partly absent",
                cut("150 128 30", "- - -", "128 - -", "- - -"),
            ),
            (
                "a second observed position that is not a number",
                cut("150 128 30", "- - -", "here - -", "- - -"),
            ),
            (
                "the furthest observed position that is partly absent",
                cut("150 128 30", "- - -", "- - -", "128 - -"),
            ),
            (
                "the furthest observed position that is not a number",
                cut("150 128 30", "- - -", "- - -", "here - -"),
            ),
            (
                "a packet column that is not a word",
                good.replace(" sent ", " maybe "),
            ),
            (
                "a position that is not three figures",
                good.replace("position=140,128,26.5", "position=140,128"),
            ),
            (
                "no legs",
                good.lines()
                    .filter(|line| line.starts_with('#') || line.contains('='))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
        ] {
            assert!(
                parse(text.as_bytes()).is_err(),
                "{name} must be refused, and it parsed"
            );
        }
        // A leg with no answer at all still parses: `-` is a figure the run does
        // not have and the comparator reads it as one.
        let silent = good.replace(ANSWER_WARM, "-");
        let parsed = parse(silent.as_bytes()).expect("a silent leg parses");
        assert_eq!(parsed.legs[0].answer, None);
    }

    /// The byte bound fires before a line is parsed, and the refusal reports under
    /// the catalog id and not under a name of its own.
    ///
    /// The second half is a readout and not an `Err` text, and it is the half that
    /// witnesses anything: the text names the bound and the length and leaves the id,
    /// the route and the kind to be whatever the call site passes, so deleting the
    /// `refuse` call in [`parse`] or swapping [`RECORD_BYTES`]'s catalog id or
    /// [`RECORD_ROUTE`] for a made-up string left both the test and the crate green.
    /// The counter is the first of the two witnesses -- it moves twice, once per
    /// refusal below -- and the line is the second, naming the id and the route out
    /// of the readout a run leaves.
    #[test]
    fn a_recording_past_the_bound_is_refused_and_reported() {
        let _serial = bound_guard();
        let limit = "bot.local-teleport-record-bytes";
        let before = refuse_count(&ferroan_diag::metrics(), limit);
        let long = format!(
            "{}{}",
            recording("ferroan", "script-teleport-narrow").render(),
            "x".repeat(RECORD_BYTES + 1)
        );
        assert!(long.len() > RECORD_BYTES);
        let error = parse(long.as_bytes()).expect_err("a recording past the bound is refused");
        // The refusal names the bound and the file's own length, and not a figure
        // one past the bound: the read reports what it read.
        assert!(
            error.contains(&format!("past the {RECORD_BYTES}")),
            "{error}"
        );
        assert!(error.contains(&format!("{} bytes", long.len())), "{error}");
        // Comments do not buy room: the bound is on the bytes and not on the rows
        // that survive the comment filter.
        let comments = vec![b'#'; RECORD_BYTES + 1];
        let error = parse(&comments).expect_err("comments do not buy room");
        assert!(
            error.contains(&format!("past the {RECORD_BYTES}")),
            "{error}"
        );

        // Both refusals above reported, and the delta is two and not one, which is what
        // a deleted call costs. What holds it is [`bound_guard`] above and not another
        // reporter: `an_oversized_file_costs_one_byte_over_the_bound` 33 lines below
        // reports this same id through `read_within` and asserts a delta of one on this
        // counter, and the two tests are kept out of each other's window by that guard:
        // without it the other's report could land here and make the delta three, which
        // would read as a deleted call and not as a race. `parse` and `read_within`
        // are this crate's only two reporters of the id.
        let after = refuse_count(&ferroan_diag::metrics(), limit);
        assert_eq!(after, before + 2, "both refusals above reported");
        let line = bound_refusal_readout(limit);
        assert!(
            line.contains(&format!("hard refuse configured={RECORD_BYTES} observed=")),
            "{line}"
        );
        assert!(
            line.contains(" route=local-teleport.recording server="),
            "{line}"
        );
    }

    /// The bound runs *inside* the read, which is the claim `docs/limits` makes
    /// and the one a test has to witness: an oversized file costs the comparator
    /// one byte over the bound and a refusal, and not an allocation of the whole
    /// file. The figure the refusal names is the count of what was read, so it is
    /// `RECORD_BYTES + 1` and not the file's own length.
    ///
    /// The readout below witnesses the other half of what the first bound test
    /// witnesses, and the two together are what pin the call site: this one refuses
    /// inside [`read_within`] and that one inside [`parse`], and a deletion of either
    /// call leaves one test's delta at its before and the other's readout line
    /// missing.
    #[test]
    fn an_oversized_file_costs_one_byte_over_the_bound() {
        let _serial = bound_guard();
        let limit = "bot.local-teleport-record-bytes";
        let before = refuse_count(&ferroan_diag::metrics(), limit);
        let dir =
            std::env::temp_dir().join(format!("ferroan-local-teleport-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the test directory");
        let path = dir.join(format!("region.{RECORD_NAME}"));
        let size = RECORD_BYTES + 4096;
        std::fs::write(&path, vec![b'#'; size]).expect("the oversized file");
        let error = read_recording(&path).expect_err("a file past the bound is refused");
        assert!(
            error.contains(&format!("{} bytes", RECORD_BYTES + 1)),
            "{error}"
        );
        assert!(!error.contains(&format!("{size} bytes")), "{error}");
        std::fs::remove_file(&path).expect("the test file");
        std::fs::remove_dir(&dir).expect("the test directory");

        let after = refuse_count(&ferroan_diag::metrics(), limit);
        assert_eq!(after, before + 1, "the refusal above reported");
        let line = bound_refusal_readout(limit);
        assert!(
            line.contains(&format!("hard refuse configured={RECORD_BYTES} observed=")),
            "{line}"
        );
        assert!(
            line.contains(" route=local-teleport.recording server="),
            "{line}"
        );
    }

    /// A figure renders the way Rust renders an `f32`, so the round trip through
    /// [`parse`] is exact and not approximate. `128.5` is the narrowing
    /// `ban-neighbour.sql`'s first held cell produces:
    /// `LandObject.ConvertBytesToLandBitmap` (`LandObject.cs` 1651-1710) puts a
    /// cell centre at `x * 4 + 2` metres and the parcel edge at `x * 4`, and
    /// `fixtures/land-restriction/land-restriction.txt` row 68 lands on
    /// `100.5 128.5` from a `50 128` start, which is the same half-metre off a
    /// band edge this row's narrowing produces off the x = 128 m boundary.
    #[test]
    fn a_position_round_trips_exactly() {
        let rendered = point([128.5, 128.5, 30.0]);
        assert_eq!(rendered, "128.5 128.5 30");
        let back = point_of(&rendered.split(' ').collect::<Vec<_>>(), 1, "before").unwrap();
        assert_eq!(back, [128.5, 128.5, 30.0]);
        // A figure that is not exact in binary: the shortest string that reads
        // back as the same `f32`, and it reads back as the same `f32`.
        let sum = 0.1_f32 + 0.2_f32;
        let text = point([sum, 0.0, 0.0]);
        let back = point_of(&text.split(' ').collect::<Vec<_>>(), 1, "before").unwrap();
        assert_eq!(back[0], sum);
        assert_eq!(back[0] as f64, 0.30000001192092896);
    }

    /// [`compare`] refuses a pair that is not one of each side, because two
    /// recordings both claiming `ferroan` are one run read twice and their
    /// agreement says nothing about the C# server.
    #[test]
    fn two_recordings_of_one_side_are_not_a_comparison() {
        let one = recording("ferroan", "script-teleport-narrow");
        let two = recording("ferroan", "script-teleport-narrow");
        match compare(&one, &two) {
            Verdict::Uncomparable(reason) => assert!(reason.contains("ferroan"), "{reason}"),
            other => panic!("one side twice must be refused, got {other:?}"),
        }
    }

    /// The recording's path is the region log's own path with the extension
    /// replaced, so the driver's write and the harness arm's read cannot disagree.
    #[test]
    fn the_recording_path_is_the_region_logs_own_name_with_the_extension() {
        assert_eq!(
            recording_path(Path::new("/tmp/q893/region.log")),
            std::path::PathBuf::from("/tmp/q893/region.local-teleport")
        );
        assert_eq!(
            recording_path(Path::new("region")),
            std::path::PathBuf::from("region.local-teleport")
        );
    }
}
