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
//! # The four fields
//!
//! Per leg: the position before, the position after, whether a local-teleport
//! packet was sent, and the script's answer. The first two are the region's own
//! statement and the viewer's arrival respectively; the third is
//! `TeleportLocal`'s presence or absence inside the leg's bound; the fourth is
//! the line the object said after `osLocalTeleportAgent` returned, which
//! witnesses that the call ran and is not a report of its outcome, because
//! `ScenePresence.LocalTeleport` discards the reason `TestLandRestrictions`
//! hands it (`ScenePresence.cs` 1940 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, `out string _`).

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
/// file. The cap is 16 KiB and the file it holds is about 700 bytes: four header
/// lines, one position line and two leg rows whose longest field is the 45-byte
/// answer. The headroom is for a note a future field carries and not for a row
/// count.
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

/// One leg of one server's recording: one ask, one answer, and the two positions
/// and the packet the region made of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    /// [`LEGS`][0] or [`LEGS`][1].
    pub name: &'static str,
    /// Where the avatar stood when the ask went out.
    pub before: [f32; 3],
    /// Where the region put it, from the leg's own `TeleportLocal`, or `None`
    /// when no packet came.
    pub after: Option<[f32; 3]>,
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
    /// # columns: case side region object leg before_x before_y before_z after_x after_y after_z packet answer
    /// ```
    ///
    /// The answer is the last field because it is the only one that carries
    /// spaces, and a reader splits the row on whitespace and takes the rest of
    /// the line. A figure the run does not have is `-`, and `-` is not a number
    /// [`parse`] accepts in a position field: it is the row's own statement that
    /// the region sent nothing, and a leg whose `packet` says `sent` with a `-`
    /// after it, or one whose `packet` says `none` with figures after it, is
    /// refused rather than read.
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
        text.push_str("# teleport. Written by `cargo xtask live run <case> grid`, read by\n");
        text.push_str("# `cargo xtask live compare <case>`, whose verdict is a function of the\n");
        text.push_str("# two sides and not of the order they are given in.\n");
        text.push_str("# columns: case side region object leg before_x before_y before_z after_x after_y after_z packet answer\n");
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
    /// Nine arguments and thirteen whitespace-delimited fields: the four header
    /// figures, the leg's name, then each position as one argument that renders
    /// three figures, then the packet word and the answer. The two positions are
    /// the reason the count differs, and [`RECORD_BYTES`]'s own note about the
    /// row's shape is the reason the answer is last.
    pub fn row(&self, leg: &Leg) -> String {
        format!(
            "{} {} {} {} {} {} {} {} {}",
            self.case,
            self.side,
            self.region,
            self.object,
            leg.name,
            point(leg.before),
            leg.after.map_or_else(|| "- - -".to_string(), point),
            if leg.packet { "sent" } else { "none" },
            leg.answer.clone().unwrap_or_else(|| "-".to_string()),
        )
    }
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
/// A row holds thirteen fields and the answer is the thirteenth and the rest of
/// the line, because the answer is the only field that carries spaces. The four
/// leading fields must repeat the header's own `case`, `side`, `region` and
/// `object`; the fifth must be a name of [`LEGS`] and the two names must arrive
/// in that order, once each; the sixth to eighth are the three before, the ninth
/// to eleventh the three after, the twelfth the packet word and the thirteenth
/// the answer.
///
/// `-` stands for a figure the region did not send, and the packet word has to
/// agree with it: `sent` with `- - -` after it and `none` with three figures
/// after it are both refused, because they are two statements about one leg that
/// cannot both be true and a recording that holds them is not a measurement.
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
        let after = if after_fields.iter().all(|figure| *figure == "-") {
            None
        } else if after_fields.contains(&"-") {
            return Err(format!(
                "recording line {} holds some but not all of the leg's position after",
                number + 1
            ));
        } else {
            Some(point_of(&after_fields, number + 1, "after")?)
        };
        // The row's own text for the position after, so the refusal below quotes
        // what the line says and not a second reading of it.
        let after_text = after.map_or_else(|| "- - -".to_string(), point);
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

/// Three figures into a position. `line` is the 1-based line number the caller
/// has already computed and `what` names the field in the refusal, so a message
/// says which of a leg's two positions was not a number. `-` is refused here and
/// not accepted: the triple of `- - -` is the whole of a leg's absence and it is
/// handled by the caller, which knows whether the packet column agrees with it.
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
    /// Which of the four fields it is.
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
    /// Both sides recorded the same four things for both legs.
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
/// that parts in each of them.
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
                first: one.after.map_or_else(|| "- - -".to_string(), point),
                second_side: second.side.clone(),
                second: two.after.map_or_else(|| "- - -".to_string(), point),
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

    fn leg(name: &'static str, after: Option<[f32; 3]>, answer: Option<&str>) -> Leg {
        Leg {
            name,
            before: [128.0, 128.0, 30.0],
            after,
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
        assert!(text.contains("warm 128 128 30 - - - none "), "{text}");
        let back = parse(text.as_bytes()).expect("a refusal parses");
        assert_eq!(back, refused);
        assert_eq!(back.legs[0].after, None);
        assert_eq!(back.legs[1].after, None);
        assert!(!back.legs[0].packet);
        assert!(!back.legs[1].packet);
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
    /// difference the verdict does not turn on, in either order, and its other
    /// three fields and the next leg's `before` are each still judged. The
    /// measured pair this was written for differs in exactly that field, and it is
    /// the login arrival and not the door: row P3.15k owns it.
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
        for (name, moved) in [
            (
                "after",
                Leg {
                    after: None,
                    packet: false,
                    ..arrived_leg.clone()
                },
            ),
            (
                "packet",
                Leg {
                    packet: false,
                    ..arrived_leg.clone()
                },
            ),
            (
                "answer",
                Leg {
                    answer: None,
                    ..arrived_leg.clone()
                },
            ),
        ] {
            let mut record = base("ferroan");
            record.legs[ARRIVAL_LEG] = moved;
            let verdict = compare(&base("csharp"), &record);
            assert_eq!(
                kind(&verdict),
                "differ",
                "the {} of the arrival leg is judged: {verdict}",
                name
            );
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
        let refused = |side: &str| Recording {
            case: "script-teleport-refuse".to_string(),
            legs: vec![
                leg("warm", None, Some(ANSWER_WARM)),
                leg("test", None, Some(ANSWER_TEST)),
            ],
            ..recording(side, "script-teleport-refuse")
        };
        let csharp = refused("csharp");
        assert_eq!(
            kind(&compare(&refused("ferroan"), &csharp)),
            "agree",
            "two refusals of the same door agree"
        );
        assert_eq!(kind(&compare(&csharp, &refused("ferroan"))), "agree");

        // The measured P3.15k difference between the two regions' spawn points,
        // carried on both of the legs that were asked from it: left out, in either
        // order, and the door's own fields still judged.
        let mut spawned = refused("ferroan");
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
        let mut moved = refused("ferroan");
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
    /// contradicts the position after it, a header repeated, a header that is not
    /// one of the five, a position that is not three figures, and a file past the
    /// bound.
    #[test]
    fn a_recording_that_is_not_this_row_is_refused() {
        let good = recording("ferroan", "script-teleport-narrow").render();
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
                good.replace("150 128 30 sent", "- - - sent"),
            ),
            (
                "a position after that is partly absent",
                good.replace("150 128 30 sent", "150 - 30 sent"),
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
    #[test]
    fn a_recording_past_the_bound_is_refused_and_reported() {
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
    }

    /// The bound runs *inside* the read, which is the claim `docs/limits` makes
    /// and the one a test has to witness: an oversized file costs the comparator
    /// one byte over the bound and a refusal, and not an allocation of the whole
    /// file. The figure the refusal names is the count of what was read, so it is
    /// `RECORD_BYTES + 1` and not the file's own length.
    #[test]
    fn an_oversized_file_costs_one_byte_over_the_bound() {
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
