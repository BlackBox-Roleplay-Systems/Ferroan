// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The hypergrid linker's tests (Q37a2a).
//!
//! # What the recording witnesses
//!
//! `fixtures/hg-baseline/baselines.json` records each grid of the pair three
//! ways, and this module reads all three.
//!
//! Its `console` steps are the `link-region` commands the harness ran on that
//! grid with the pin's own answer to each: `Failed to link region: <reason>` or
//! `Hyperlink established`. `RunLinkRegionCommand` (562–578) prints those two
//! texts from `TryCreateLink`'s `out reason`, and
//! [`HypergridLinker::link_region_coords`] is the port of
//! `TryLinkRegionToCoords` (253–274), which reaches the same
//! `TryCreateLinkImpl` tail and passes its `reason` through unchanged. A test
//! that drives it and compares the printed line against the recording is
//! therefore comparing two records of the pin, not a port against a string
//! typed here. What the two entries differ in is the *answered* name, which the
//! recording witnesses nowhere: the dump's row is stored at 412, in the
//! 289–416 body, before 269 runs.
//!
//! Those steps are replayed twice, and the two replays witness different halves.
//! [`the_recorded_console_commands_replay_through_the_console_handler`] hands
//! each command's own text to [`HypergridConsole::run`], the operator surface the
//! pin registers, and compares what came back against the recorded output;
//! [`every_recorded_console_command_answers_what_the_pin_answered`] drives the
//! same five through the linker entry above and compares the tail. The first is
//! the one TASKS.md 1130 asks for — "this part replays against that" — because
//! the second never touches the command table, the argument split or the two
//! `Output` texts at 574–577.
//!
//! Its `regions` is the `regions` table after those commands, so a grid's dump
//! holds its own region and the hyperlink row the recorded command stored. The
//! two grids mirror each other: grid a's dump carries the row grid a stored
//! when it linked to grid b.
//!
//! Its `gatekeeper` probes are the three `link_region` requests posted to that
//! grid's root and the pin's reply to each, which is what a link to that grid
//! reads. The reply grid a's linker read for its recorded command is the one
//! grid b's gatekeeper recorded for that name, and this module looks it up by
//! the name in the recorded request rather than by an index.
//!
//! Together those give the stored row cell for cell, the reason strings, and
//! the seven outs. The handle a reply carries is also `uints_to_long` of the
//! remote region's own `locX`/`locY` in the other grid's dump, so that
//! arithmetic is witnessed by two independent records and not by this module
//! alone.
//!
//! # What the recording does not witness
//!
//! The `regionMapTexture` cell. The pin's
//! `GatekeeperServiceConnector.GetMapImage` downloaded the tile and stored it
//! under `UUID.Random()`, which the dump folds to `random-uuid`; Ferroan holds
//! no asset service, so it stores the `m_HGMapImage` sentinel every time. That
//! one cell is asserted as the divergence and compared against the recording
//! nowhere.
//!
//! The coordinate the `RegionURI` form draws. `LinkRegion(UUID, RegionURI)`
//! draws `xloc` from `Random.Shared` (`HypergridLinker.cs` 159), so a link
//! through that entry has no recorded position: its row is compared against
//! the recording on every cell but `locX`, `locY` and the `regionHandle`
//! derived from them, and the handle's arithmetic is asserted on the drawn
//! values instead.
//!
//! The wall-clock band. Two of grid a's recorded commands answer
//! `Error contacting remote server`, one against a listener that never answers
//! and one against a port nothing listens on, and the recording labels the
//! first `caller-timeout` and the second `immediate`. Both reach this module as
//! the same `SendFailure::Transport`; the difference is the harness's own
//! measurement of the ten-second client, which no unit test here can make.
//!
//! The request body. The connector's own tests compare all six recorded bodies
//! against `serialize_call`; what is new here is only that the linker derives
//! the body and the URL from the recorded command, so the URL is asserted and
//! the reply is the one the partner recorded for that name.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use ferroan_config::Config;
use uuid::Uuid;

use super::super::gatekeeper_connector::{
    CONTACT_FAILED_LINK, ConnectorFuture, GatekeeperSender, SendFailure, map_image,
};
use super::HypergridLinker;
use super::{HYPERLINK_FLAGS, LinkError, SHORT_MAX_VALUE, map_xloc};
use crate::grid::wire::{region_to_world_loc, uints_to_long};
use crate::grid::{GridRegion, HG_MAP_IMAGE, HypergridCommand, HypergridConsole, RegionUri};
use crate::regions::{RegionData, RegionFlag, RegionFuture, RegionStore, like_matcher};

/// Grid a's own region, as the fixture names it.
const OWN_A: &str = "9f2c6a81-3d47-4e59-b862-1c7f0a95e2d4";
/// Grid b's own region.
const OWN_B: &str = "b7d4e2f9-5c18-4a63-9e07-2f8b1d64a3c5";
/// `Constants.RegionSize`, which is what the console command's region
/// coordinates are multiplied by (`HypergridLinker.cs` 567–568).
const REGION_SIZE: i32 = 256;
/// The cells a link writes, as the dump names them. `regionMapTexture` is not
/// among them and is asserted as the divergence on its own; `ScopeID` is a
/// column the row's own fields carry and is not a data cell.
const WRITTEN: [&str; 17] = [
    "uuid",
    "regionHandle",
    "regionName",
    "regionSecret",
    "serverIP",
    "serverPort",
    "serverURI",
    "locX",
    "locY",
    "serverHttpPort",
    "sizeX",
    "sizeY",
    "flags",
    "owner_uuid",
    "access",
    "Token",
    "parcelMapTexture",
];

// # The fixture

/// The fixture, which must name the pin this crate builds.
fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hg-baseline/baselines.json"
    );
    let value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).expect("the fixture"))
            .expect("the fixture is JSON");
    assert_eq!(
        value["pin"].as_str(),
        Some(ferroan_http::REFERENCE_TRANQUILLITY_REVISION),
        "the fixture is recorded at the pin this crate builds"
    );
    assert_eq!(value["suite"].as_str(), Some("hg-baselines"));
    value
}

/// One of the pair's two ports, by the fixture's own `a`/`b` key and field.
fn port(grid: usize, name: &str) -> u16 {
    let side = if grid == 0 { "a" } else { "b" };
    fixture()["ports"][side][name]
        .as_u64()
        .expect("a port")
        .try_into()
        .expect("a port fits")
}

/// The gatekeeper a grid's own `[Hypergrid] GatekeeperURI` names, read out of
/// the fixture's `ini` rather than out of the ports, because the URI text is
/// what `GridInfo` parses.
fn gatekeeper_uri(grid: usize) -> String {
    fixture()["grids"][grid]["ini"]
        .as_array()
        .expect("the grid's ini")
        .iter()
        .find(|entry| {
            entry[0].as_str() == Some("Hypergrid") && entry[1].as_str() == Some("GatekeeperURI")
        })
        .and_then(|entry| entry[2].as_str())
        .unwrap_or_else(|| panic!("grid {grid}'s ini names a gatekeeper"))
        .to_owned()
}

/// The fixture's lowercase hex, back to bytes.
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("a hex pair"), 16).expect("hex")
        })
        .collect()
}

/// The request body one grid's gatekeeper recorded for probe `index`.
fn recorded_body(grid: usize, index: usize) -> String {
    String::from_utf8_lossy(&unhex(
        fixture()["grids"][grid]["gatekeeper"][index]["body"]
            .as_str()
            .expect("a recorded body"),
    ))
    .into_owned()
}

/// The reply one grid's gatekeeper recorded for probe `index`.
fn recorded_reply(grid: usize, index: usize) -> Vec<u8> {
    unhex(
        fixture()["grids"][grid]["gatekeeper"][index]["reply"]
            .as_str()
            .expect("a recorded reply"),
    )
}

/// The `region_name` member one recorded request body carries.
fn body_name(grid: usize, index: usize) -> String {
    member(&recorded_body(grid, index), "region_name")
}

/// The `uuid` member one recorded reply carries, as a UUID.
fn reply_uuid(grid: usize) -> Uuid {
    Uuid::parse_str(&reply_member(grid, 0, "uuid")).expect("the fixture's uuid")
}

/// The `handle` member one recorded reply carries.
fn reply_handle(grid: usize) -> String {
    reply_member(grid, 0, "handle")
}

/// One string member of a recorded reply.
fn reply_member(grid: usize, index: usize, name: &str) -> String {
    let reply = recorded_reply(grid, index);
    let document = String::from_utf8_lossy(&reply);
    member(&document, name)
}

/// The text of one `<string>` member of an XML-RPC document.
fn member(document: &str, name: &str) -> String {
    let open = format!("<name>{name}</name><value><string>");
    document
        .split_once(&open)
        .unwrap_or_else(|| panic!("the document carries a {name} member"))
        .1
        .split_once("</string>")
        .expect("and it is closed")
        .0
        .to_owned()
}

/// The probe of `grid` whose recorded request asked for `name`. A name the grid
/// never answered is a panic rather than a silent skip.
fn probe_asking(grid: usize, name: &str) -> usize {
    (0..3)
        .find(|index| body_name(grid, *index) == name)
        .unwrap_or_else(|| panic!("grid {grid} recorded a link_region for {name:?}"))
}

// # The recorded console commands

/// One recorded console step: the command, its output and its band.
struct Step {
    command: String,
    output: String,
    band: String,
}

/// The console steps one grid's recording carries, in order.
fn steps(grid: usize) -> Vec<Step> {
    fixture()["grids"][grid]["console"]
        .as_array()
        .expect("the grid's console steps")
        .iter()
        .map(|step| Step {
            command: step["command"].as_str().expect("a command").to_owned(),
            output: step["output"].as_str().expect("an output").to_owned(),
            band: step["band"].as_str().expect("a band").to_owned(),
        })
        .collect()
}

/// A recorded `link-region` command, split the way `RunLinkRegionCommand`
/// (562–578) splits it: the two region coordinates, the address at
/// `cmdparams[2]`, and the remote name joined from the rest with the console's
/// own quotes gone.
///
/// The coordinates come back in world coordinates, which is what
/// `Util.RegionToWorldLoc` (567–568) hands `TryCreateLink` and what the dump's
/// `locX`/`locY` cells hold.
fn recorded_command(grid: usize, index: usize) -> (i32, i32, String, String) {
    let command = steps(grid)[index].command.clone();
    let tail = command
        .strip_prefix("link-region ")
        .expect("the step is a link-region command");
    let mut fields = tail.split(' ');
    let x: i32 = fields.next().expect("an x").parse().expect("a number");
    let y: i32 = fields.next().expect("a y").parse().expect("a number");
    let address = fields.next().expect("an address");
    let name: Vec<String> = fields
        .map(|field| field.trim_matches('"').to_owned())
        .filter(|field| !field.is_empty())
        .collect();
    let name = name.join(" ");
    let descriptor = if name.is_empty() {
        address.to_owned()
    } else {
        format!("{address} {name}")
    };
    (x * REGION_SIZE, y * REGION_SIZE, descriptor, name)
}

/// The index of the step whose output is the pin's success text, which is the
/// command that stored the row the dump records.
fn success_step(grid: usize) -> usize {
    steps(grid)
        .iter()
        .position(|step| step.output == "Hyperlink established")
        .unwrap_or_else(|| panic!("grid {grid} recorded a successful link"))
}

/// The words a recorded command splits into, the way `ferroan-log`'s console
/// splits what a session posts (`console.rs` 1042–1061): a double quote toggles
/// a quoted run, whitespace outside one separates, and neither the quote
/// characters nor the whitespace inside a run is kept — so `"No Such Region"`
/// is one word and not three.
///
/// The recording stores the command as the operator typed it, quotes included,
/// because that is the text the pin's console echoed; the pin's own `RunCommand`
/// (547–560) is given the array its splitter already produced.
fn console_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in command.chars() {
        if ch == '"' {
            quoted = !quoted;
        } else if ch.is_whitespace() && !quoted {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// One recorded command as the console handler is given it: the words behind the
/// head word the router dispatched on.
///
/// `ferroan-log`'s router matches a registered command on a word prefix and hands
/// the closure what is left (`console.rs` 912–917), and [`HypergridConsole::run`]
/// documents that its `args` are those words, agreeing with the pin's array past
/// the head word it strips itself. The words come back owned and the caller
/// borrows them for the `&[&str]` `run` takes, the way the pin's `host:port`
/// arm rebuilds the array at 627–629.
fn console_args(command: &str) -> Vec<String> {
    command_words(command, "link-region")
}

/// The words a recorded command splits into behind `head`, which is what
/// [`HypergridConsole::run`] is given. The two commands this module replays are
/// `link-region` and `unlink-region`, and the head word is asserted rather than
/// assumed so a command the replay does not dispatch reddens the test instead of
/// reaching the handler as its arguments.
fn command_words(command: &str, head: &str) -> Vec<String> {
    let words = console_words(command);
    assert_eq!(
        words.first().map(String::as_str),
        Some(head),
        "{command:?} names no command this replay dispatches"
    );
    words[1..].to_vec()
}

// # The recorded regions dump

/// The 38 columns of the fixture's `regions` dump, in the order
/// `xtask/src/hg_pair.rs`'s `DUMP_SQL` selects them. Restated here because the
/// test reads the recording and the xtask is a different crate; a shift would
/// read as a cell that does not match rather than as a silent pass, since every
/// assertion below names its column.
const COLUMNS: [&str; 38] = [
    "uuid",
    "regionHandle",
    "regionName",
    "regionRecvKey",
    "regionSendKey",
    "regionSecret",
    "regionDataURI",
    "serverIP",
    "serverPort",
    "serverURI",
    "locX",
    "locY",
    "locZ",
    "eastOverrideHandle",
    "westOverrideHandle",
    "southOverrideHandle",
    "northOverrideHandle",
    "regionAssetURI",
    "regionAssetRecvKey",
    "regionAssetSendKey",
    "regionUserURI",
    "regionUserRecvKey",
    "regionUserSendKey",
    "regionMapTexture",
    "serverHttpPort",
    "serverRemotingPort",
    "owner_uuid",
    "originUUID",
    "access",
    "ScopeID",
    "sizeX",
    "sizeY",
    "flags",
    "last_seen",
    "PrincipalID",
    "Token",
    "parcelMapTexture",
    "viewerLocalAddress",
];

/// One row of a grid's recorded dump, by column name.
struct DumpRow(Vec<String>);

impl DumpRow {
    fn cell(&self, name: &str) -> &str {
        let at = COLUMNS
            .iter()
            .position(|column| *column == name)
            .expect("a column this test names");
        self.0
            .get(at)
            .unwrap_or_else(|| panic!("the row is short of column {name}"))
    }

    fn uuid(&self) -> &str {
        self.cell("uuid")
    }
}

/// One grid's dump, every row of it.
fn dump(grid: usize) -> Vec<DumpRow> {
    fixture()["grids"][grid]["regions"]
        .as_str()
        .expect("the grid's regions dump")
        .lines()
        .map(|line| DumpRow(line.split('\t').map(str::to_owned).collect()))
        .collect()
}

/// The one row of `grid`'s dump that is not that grid's own region: the
/// hyperlink the recorded command stored.
fn hyperlink_row(grid: usize) -> DumpRow {
    let own = if grid == 0 { OWN_A } else { OWN_B };
    dump(grid)
        .into_iter()
        .find(|row| row.uuid() != own)
        .unwrap_or_else(|| panic!("grid {grid}'s dump holds a hyperlink row"))
}

/// The same seventeen cells as a map, from a recorded row.
fn recorded_cells(row: &DumpRow) -> BTreeMap<String, String> {
    WRITTEN
        .iter()
        .map(|name| ((*name).to_owned(), row.cell(name).to_owned()))
        .collect()
}

// # The linking section (Q906)

/// The three points the run records for the linking grid, in the order it
/// recorded them. The name is in the fixture and asserted, so a phase read by
/// index cannot be read as another.
const PHASES: [&str; 3] = ["before the link", "after the link", "after the unlink"];

/// Grid a's `hyperlink` section: the three phases of lookups and console
/// tables, the `unlink-region` step and the store dump after it. Grid b carries
/// no such key — the run unlinks on grid a alone — and the assertion below says
/// so rather than a panic on a missing field.
fn hyperlink(grid: usize) -> serde_json::Value {
    let value = fixture()["grids"][grid]["hyperlink"].clone();
    assert!(
        !value.is_null(),
        "grid {grid} recorded no linking section; the run unlinks on grid a alone"
    );
    value
}

/// One phase, by index, with its recorded name asserted.
fn phase(grid: usize, index: usize) -> serde_json::Value {
    let section = hyperlink(grid);
    let phases = section["phases"]
        .as_array()
        .unwrap_or_else(|| panic!("the linking section records phases"));
    assert_eq!(phases.len(), PHASES.len(), "the item's three phases");
    let value = phases[index].clone();
    assert_eq!(value["phase"].as_str(), Some(PHASES[index]));
    value
}

/// One phase's `show hyperlinks` lines, as the run's console log carried them.
fn show_lines(grid: usize, index: usize) -> Vec<String> {
    let value = phase(grid, index);
    value["show"]["lines"]
        .as_array()
        .unwrap_or_else(|| panic!("the phase records a console table"))
        .iter()
        .map(|line| line.as_str().expect("a line").to_owned())
        .collect()
}

/// One phase's console table in the shape the handler answers it: the three
/// header lines as they stand, and the row as the one string `HandleShow`
/// (536–541) writes in a single `Output` call — the name, a newline, the
/// location cell, a space, the UUID and the trailing newline the console's own
/// line then adds again. The recording stores the log's lines, so the row's two
/// are joined here rather than compared as they stand.
fn handler_lines(grid: usize, index: usize) -> Vec<String> {
    let lines = show_lines(grid, index);
    if lines.len() == 1 {
        // `No hyperlinks`, which the handler answers as one line too.
        return lines;
    }
    assert_eq!(lines.len(), 5, "a header of three and one row of two");
    let mut out = lines[..3].to_vec();
    out.push(format!("{}\n{}\n", lines[3], lines[4]));
    out
}

/// The recording's `unlink-region` step.
fn unlink_step(grid: usize) -> serde_json::Value {
    hyperlink(grid)["unlink"].clone()
}

/// The store dump after the unlink, every row of it.
fn dump_after_unlink(grid: usize) -> Vec<DumpRow> {
    let section = hyperlink(grid);
    section["regionsAfterUnlink"]
        .as_str()
        .expect("the dump after the unlink")
        .lines()
        .map(|line| DumpRow(line.split('\t').map(str::to_owned).collect()))
        .collect()
}

// # The doubles

/// What one programmed send answers.
enum Answer {
    /// The reply's bytes.
    Reply(Vec<u8>),
    /// A send that could not complete, which is what the pin's
    /// `XmlRpcRequest.Send` throwing into the connector's `catch` at 101–106 is.
    Fail(SendFailure),
}

/// A sender that records the URL and the body of every request and answers the
/// programmed replies in order.
struct Recording {
    answers: Mutex<VecDeque<Answer>>,
    sent: Mutex<Vec<(String, Vec<u8>)>>,
}

impl Recording {
    fn new(answers: Vec<Answer>) -> Self {
        Self {
            answers: Mutex::new(answers.into()),
            sent: Mutex::new(Vec::new()),
        }
    }

    /// The requests the call made, in order.
    fn sends(&self) -> Vec<(String, Vec<u8>)> {
        self.sent.lock().expect("the recording").clone()
    }
}

impl GatekeeperSender for Recording {
    fn send<'a>(
        &'a self,
        url: &'a str,
        body: &'a [u8],
    ) -> ConnectorFuture<'a, Result<Vec<u8>, SendFailure>> {
        Box::pin(async move {
            self.sent
                .lock()
                .expect("the recording")
                .push((url.to_owned(), body.to_vec()));
            match self
                .answers
                .lock()
                .expect("the programmed replies")
                .pop_front()
            {
                Some(Answer::Reply(bytes)) => Ok(bytes),
                Some(Answer::Fail(failure)) => Err(failure),
                None => panic!("the linker made a send no answer was programmed for"),
            }
        })
    }
}

/// A `RegionStore` double holding its rows to itself, so no test in this binary
/// races another and no test constructs the Null provider's process instance.
///
/// `get_at` answers the first row that contains the point, which is what
/// `MySQLRegionData.cs` 105–137 narrows to after its box query; the box itself
/// cannot change which row contains the point, so the double need not widen.
///
/// `get_by_name`, `delete` and `get_flagged` answer for real because the
/// recorded replays drive them — the link stores through the first and third,
/// the unlink searches by the first and removes by the second, and the console
/// table reads the third. `get_specific` and `get_range` keep the empty answers
/// they were carried with: neither the linker nor the console calls them, and a
/// double that answers a call nothing makes is a second rule to keep in step.
#[derive(Default)]
struct RowStore(Mutex<Vec<Arc<RegionData>>>);

impl RowStore {
    /// Plant a row at a position, for the occupied-coordinate refusals.
    fn plant(&self, id: Uuid, x: i32, y: i32, name: &str) {
        self.push(RegionData::new(
            id,
            Uuid::nil(),
            name.to_owned(),
            x,
            y,
            REGION_SIZE,
            REGION_SIZE,
            BTreeMap::from([("flags".to_owned(), Some("4".to_owned()))]),
        ));
    }

    fn push(&self, row: RegionData) {
        self.0.lock().expect("the rows").push(Arc::new(row));
    }

    /// Every row the store holds, in the order it was given.
    fn rows(&self) -> Vec<Arc<RegionData>> {
        self.0.lock().expect("the rows").clone()
    }
}

impl RegionStore for RowStore {
    fn store(&self, row: Arc<RegionData>) -> RegionFuture<'_, bool> {
        let mut rows = self.0.lock().expect("the rows");
        match rows
            .iter()
            .position(|held| held.region_id() == row.region_id())
        {
            Some(at) => rows[at] = row,
            None => rows.push(row),
        }
        Box::pin(async { Ok(true) })
    }

    fn get_by_id(
        &self,
        region_id: Uuid,
        _scope: Uuid,
    ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
        let found = self
            .0
            .lock()
            .expect("the rows")
            .iter()
            .find(|row| row.region_id() == region_id)
            .cloned();
        Box::pin(async move { Ok(found) })
    }

    fn get_by_name<'a>(
        &'a self,
        pattern: &'a str,
        _scope: Uuid,
    ) -> RegionFuture<'a, Option<Vec<Arc<RegionData>>>> {
        // `MySQLRegionData.Get(string regionName, UUID scopeID)` (63–82):
        // `where regionName like ?regionName escape x'5C'` ordered by
        // `regionName`, and the list is never null. `TryUnlinkRegion` (418–445)
        // is the reader, and the comment this double carried while Q37a2b's
        // replay was written — that the linker never calls it — was already
        // false of the port: a replayed unlink could neither find the row nor
        // remove it, because `delete` answered `false` beside it. The match is
        // the crate's one reading of a LIKE pattern. The statement's order is
        // not reproduced, and with the one row the recording unlinks it cannot
        // decide which row `regions[0]` names.
        let matches = like_matcher(pattern);
        let found: Vec<Arc<RegionData>> = self
            .0
            .lock()
            .expect("the rows")
            .iter()
            .filter(|row| matches(&row.region_name()))
            .cloned()
            .collect();
        Box::pin(async move { Ok(Some(found)) })
    }

    fn get_specific<'a>(
        &'a self,
        _name: &'a str,
        _scope: Uuid,
    ) -> RegionFuture<'a, Option<Arc<RegionData>>> {
        Box::pin(async { Ok(None) })
    }

    fn get_at(
        &self,
        pos_x: i32,
        pos_y: i32,
        _scope: Uuid,
    ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
        let found = self
            .0
            .lock()
            .expect("the rows")
            .iter()
            .find(|row| {
                let fields = row.fields();
                pos_x >= fields.pos_x
                    && pos_x < fields.pos_x.wrapping_add(fields.size_x)
                    && pos_y >= fields.pos_y
                    && pos_y < fields.pos_y.wrapping_add(fields.size_y)
            })
            .cloned();
        Box::pin(async move { Ok(found) })
    }

    fn get_range(
        &self,
        _start_x: i32,
        _start_y: i32,
        _end_x: i32,
        _end_y: i32,
        _scope: Uuid,
    ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn delete(&self, region_id: Uuid) -> RegionFuture<'_, bool> {
        // `MySQLRegionData.Delete(UUID)` (365–376): `delete from <realm> where
        // uuid = ?UUID`, answered with whether a row went. The double removed
        // nothing, so the store a replayed unlink left behind was the store
        // before it. `remove_hyperlink_region` ignores the answer as at the
        // pin, so what the recording witnesses is the store after the call.
        let removed = {
            let mut rows = self.0.lock().expect("the rows");
            let before = rows.len();
            rows.retain(|row| row.region_id() != region_id);
            rows.len() != before
        };
        Box::pin(async move { Ok(removed) })
    }

    fn get_flagged(
        &self,
        flag: RegionFlag,
        _scope: Uuid,
    ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
        let bit = i64::from(flag.as_bits());
        Box::pin(async move {
            Ok(self
                .0
                .lock()
                .expect("the rows")
                .iter()
                .filter(|row| {
                    row.data()
                        .get("flags")
                        .and_then(|value| value.as_deref())
                        .and_then(|value| value.parse::<i64>().ok())
                        .is_some_and(|bits| bits & bit != 0)
                })
                .cloned()
                .collect())
        })
    }
}

// # Building one

/// One grid's linker over a store and a recording sender, on the config the
/// fixture's own grid carries: the gate open and the gatekeeper URI its
/// `[Hypergrid]` section names.
fn build(
    grid: usize,
    answers: Vec<Answer>,
) -> (HypergridLinker<RowStore>, Arc<RowStore>, Arc<Recording>) {
    let config = Config::parse(&format!(
        "[GridService]\nHypergridLinker = true\n[Hypergrid]\nGatekeeperURI = {}\n",
        gatekeeper_uri(grid)
    ))
    .expect("the config parses");
    let store = Arc::new(RowStore::default());
    let recording = Arc::new(Recording::new(answers));
    let sender: Arc<dyn GatekeeperSender> = recording.clone();
    let linker = HypergridLinker::<RowStore>::open(&config, Arc::clone(&store), sender)
        .expect("the gate is open and the config names a gatekeeper")
        .expect("the linker was built");
    (linker, store, recording)
}

/// A linker over a config written here rather than read from the fixture, for
/// the tests that need a gatekeeper the recording does not name.
fn build_on(ini: &str) -> (HypergridLinker<RowStore>, Arc<RowStore>, Arc<Recording>) {
    let config = Config::parse(ini).expect("the config parses");
    let store = Arc::new(RowStore::default());
    let recording = Arc::new(Recording::new(Vec::new()));
    let sender: Arc<dyn GatekeeperSender> = recording.clone();
    let linker = HypergridLinker::<RowStore>::open(&config, Arc::clone(&store), sender)
        .expect("the gate is open and the config names a gatekeeper")
        .expect("the linker was built");
    (linker, store, recording)
}

/// The reply a link to `partner` for `name` reads, found by the name the
/// partner's gatekeeper recorded for it.
fn answer_for(partner: usize, name: &str) -> Answer {
    Answer::Reply(recorded_reply(partner, probe_asking(partner, name)))
}

/// A recorded command's link, driven through
/// [`HypergridLinker::link_region_coords`]: the scope and the owner both zero,
/// the coordinates already in world coordinates, and the descriptor the command
/// spelled.
///
/// `RunLinkRegionCommand` (562–578) hands `TryCreateLink` the address at
/// `cmdparams[2]` and the joined name from the rest as two arguments and never
/// splits a descriptor; `build_hg_region_uri` splits one back into those same
/// two for every text this recording carries, so the `reason` either entry
/// reaches the tail with is the same. The answered name is the difference: 266
/// overwrites it on this entry and not on the console's.
async fn console_link(
    linker: &HypergridLinker<RowStore>,
    descriptor: &str,
    x: i32,
    y: i32,
) -> Result<(Option<GridRegion>, String), LinkError> {
    linker
        .link_region_coords(Uuid::nil(), descriptor, x, y, Uuid::nil())
        .await
}

/// The text the pin's console printed for one result (`HypergridLinker.cs`
/// 574–577).
fn printed(linked: Option<&GridRegion>, reason: &str) -> String {
    match linked {
        Some(_) => "Hyperlink established".to_owned(),
        None => format!("Failed to link region: {reason}"),
    }
}

// # The recorded console commands

/// Every `link-region` command either grid's recording carries, driven through
/// the linker with the reply that grid's partner recorded for the name asked
/// for, against the pin's own recorded answer.
///
/// This is the console half of the item at the linker's level: the four commands
/// grid a recorded and the one grid b recorded, all answering the text the pin
/// printed. A command aimed at the partner reads the reply the partner recorded
/// for that name; the two aimed at the harness's stall and dead listeners reach
/// no gatekeeper that recorded a reply and so fail the send.
///
/// What is witnessed here is the tail both entries reach — the reason and the
/// stored row. The entry the console actually holds is
/// [`the_recorded_console_commands_replay_through_the_console_handler`], which
/// drives these same five commands through [`HypergridConsole::run`]; see also
/// [`console_link`].
#[tokio::test]
async fn every_recorded_console_command_answers_what_the_pin_answered() {
    for grid in 0..2 {
        let partner = 1 - grid;
        let partner_gatekeeper = format!("http://127.0.0.1:{}/", port(partner, "robustPublic"));
        for (index, step) in steps(grid).into_iter().enumerate() {
            let (x, y, descriptor, name) = recorded_command(grid, index);
            let answer = if descriptor.starts_with(&partner_gatekeeper) {
                answer_for(partner, &name)
            } else {
                Answer::Fail(SendFailure::Transport)
            };
            let (linker, store, recording) = build(grid, vec![answer]);
            let (linked, reason) = console_link(&linker, &descriptor, x, y)
                .await
                .expect("the double answers");
            assert_eq!(
                printed(linked.as_ref(), &reason),
                step.output,
                "grid {grid}'s recorded command {:?} (band {})",
                step.command,
                step.band
            );
            assert!(
                recording.sends().len() <= 1,
                "one command makes at most one send"
            );
            assert_eq!(
                store.rows().len(),
                usize::from(linked.is_some()),
                "grid {grid}'s command {:?} stored a row exactly when it \
                 established the hyperlink",
                step.command
            );
        }
    }
}

/// Every `link-region` command either grid's recording carries, driven through
/// the operator surface the pin registers them on — [`HypergridConsole::run`] —
/// and answered with the text the pin printed.
///
/// [`every_recorded_console_command_answers_what_the_pin_answered`] drives the
/// same five commands through [`HypergridLinker::link_region_coords`], which is
/// the pin's `TryLinkRegionToCoords` (253–274) and not the entry the console
/// holds. This one hands the console the recording's own command text, split the
/// way [`console_words`] says `ferroan-log` splits it, so what is witnessed is
/// the whole operator surface between the two: the split, the three-way arm at
/// 615–634 that sends `http…` to [`HypergridConsole::run_link_region_command`],
/// the coordinate conversion at 567–568, and the two `Output` texts at 574–577.
/// The other test reconstructs the printed line with [`printed`] and compares
/// that; this one compares what the handler returned, which is the text the
/// console numbers and serves.
///
/// The success step's request is compared as well, against the body the partner's
/// gatekeeper recorded for that name. The two entries do differ in what they hand
/// `TryCreateLink` as the remote name — 566 declares the null and 570–571
/// leaves it standing where the three-word form gives nothing, against 267's
/// descriptor name part — and the difference is on the wire and nowhere in the
/// answer, so a handler that stopped passing the name would print the same
/// five lines and post a different request. Only the two partner steps have a
/// recorded probe to compare against; the stall and dead steps reach no gatekeeper
/// that recorded one and so fail the send, as the module header says.
#[tokio::test]
async fn the_recorded_console_commands_replay_through_the_console_handler() {
    for grid in 0..2 {
        let partner = 1 - grid;
        let partner_gatekeeper = format!("http://127.0.0.1:{}/", port(partner, "robustPublic"));
        for (index, step) in steps(grid).into_iter().enumerate() {
            let (x, y, descriptor, name) = recorded_command(grid, index);
            let asked_partner = descriptor.starts_with(&partner_gatekeeper);
            let answer = if asked_partner {
                answer_for(partner, &name)
            } else {
                Answer::Fail(SendFailure::Transport)
            };
            let (linker, store, recording) = build(grid, vec![answer]);
            let console = HypergridConsole::new(Arc::new(linker), Arc::clone(&store));

            // The words the handler is given are the recorded command's own: the
            // address as one word, and the quoted remote name behind it as another,
            // which is what makes 570–571's join a no-op on this recording.
            let words = console_args(&step.command);
            let args: Vec<&str> = words.iter().map(String::as_str).collect();
            assert_eq!(
                args[2],
                descriptor.split(' ').next().expect("an address"),
                "grid {grid}'s handler is given the recorded address as its own word"
            );
            assert_eq!(
                args.len(),
                if name.is_empty() { 3 } else { 4 },
                "grid {grid}'s {:?} is the address form and nothing else",
                step.command
            );
            if !name.is_empty() {
                assert_eq!(
                    args[3], name,
                    "the quoted remote name reaches the handler as one word"
                );
            }

            let records = console.run(HypergridCommand::LinkRegion, &args).await;
            assert_eq!(
                records,
                vec![step.output.clone()],
                "grid {grid}'s recorded command {:?} (band {}) answered through \
                 the console handler with the text the pin printed",
                step.command,
                step.band
            );

            let sends = recording.sends();
            assert!(
                sends.len() <= 1,
                "grid {grid}'s command {:?} made at most one send",
                step.command
            );
            assert_eq!(
                store.rows().len(),
                usize::from(index == success_step(grid)),
                "grid {grid}'s command {:?} stored a row exactly when it \
                 established the hyperlink",
                step.command
            );

            if !asked_partner {
                continue;
            }
            assert_eq!(
                sends.len(),
                1,
                "grid {grid}'s {descriptor:?} reached its partner"
            );
            assert_eq!(
                sends[0].0, partner_gatekeeper,
                "grid {grid} posted to the gatekeeper its recorded command named"
            );
            assert_eq!(
                String::from_utf8_lossy(&sends[0].1),
                recorded_body(partner, probe_asking(partner, &name)),
                "grid {grid}'s handler wrote the request its partner recorded for \
                 {name:?}, from the recorded command's own words"
            );
            // The row the handler stored is where the pin's own dump says the
            // hyperlink went, which is the witness of 567–568: the recording typed
            // region coordinates and the dump recorded world ones, and the
            // conversion between them happens inside the handler.
            if index == success_step(grid) {
                let stored = store.rows();
                assert_eq!(stored.len(), 1, "grid {grid} stored one row");
                let fields = stored[0].fields();
                assert_eq!(
                    (fields.pos_x, fields.pos_y),
                    (x, y),
                    "grid {grid}'s handler stored the hyperlink at the world \
                     coordinates {:?}'s region coordinates convert to",
                    step.command
                );
                let recorded = hyperlink_row(grid);
                assert_eq!(
                    (fields.pos_x.to_string(), fields.pos_y.to_string()),
                    (
                        recorded.cell("locX").to_owned(),
                        recorded.cell("locY").to_owned()
                    ),
                    "and the pin's dump holds that hyperlink at those same two, so \
                     the conversion is the one the recording made and not one this \
                     test restated"
                );
            }
        }
    }
}

// # The recorded hyperlink row

/// The row each grid's recorded command stored, cell for cell against the
/// recording's own `regions` dump.
///
/// The seventeen cells are the ones a link writes; the eighteenth,
/// `regionMapTexture`, is the divergence this module names and asserts
/// separately. The seven the `RegionData` constructor takes are read off the
/// row's own fields, since the dump reads them from there and not from the data.
#[tokio::test]
async fn the_recorded_hyperlink_row_is_the_row_the_linker_stores() {
    for grid in 0..2 {
        let partner = 1 - grid;
        let (x, y, descriptor, name) = recorded_command(grid, success_step(grid));
        let (linker, store, recording) = build(grid, vec![answer_for(partner, &name)]);

        let (linked, reason) = console_link(&linker, &descriptor, x, y)
            .await
            .expect("the double answers");
        assert!(
            linked.is_some(),
            "grid {grid}'s recorded command {:?} established the hyperlink, \
             but answered {reason:?}",
            steps(grid)[success_step(grid)].command
        );
        let linked = linked.expect("asserted above");

        let sends = recording.sends();
        assert_eq!(sends.len(), 1, "grid {grid}'s link made exactly one send");
        // The address the recorded command named, which is the row's own
        // `serverURI` cell and the URL the pin posted to.
        assert_eq!(
            sends[0].0,
            format!("http://127.0.0.1:{}/", port(partner, "robustPublic")),
            "grid {grid} linked to its partner's gatekeeper"
        );
        // The request the connector wrote, byte for byte against the one the
        // partner's gatekeeper recorded for that name. The connector's own
        // tests prove the recorded bodies are `serialize_call`'s; what is new
        // here is that the linker derived this one from the recorded command.
        assert_eq!(
            String::from_utf8_lossy(&sends[0].1),
            recorded_body(partner, probe_asking(partner, &name)),
            "grid {grid}'s linker wrote the request its partner recorded for {name:?}"
        );

        let rows = store.rows();
        assert_eq!(rows.len(), 1, "grid {grid}'s link stored one row");
        let stored = rows[0].clone();
        let recorded = hyperlink_row(grid);

        // The columns the dump reads off the row rather than off its data.
        let fields = stored.fields();
        assert_eq!(
            recorded.uuid(),
            fields.region_id.to_string(),
            "grid {grid}'s row is the remote region the reply named"
        );
        assert!(fields.scope_id.is_nil(), "the console passes UUID.Zero");
        assert_eq!(
            recorded.cell("regionName"),
            fields.region_name,
            "the row's name column and its data cell agree"
        );
        assert_eq!(recorded.cell("locX"), fields.pos_x.to_string());
        assert_eq!(recorded.cell("locY"), fields.pos_y.to_string());
        assert_eq!(recorded.cell("sizeX"), fields.size_x.to_string());
        assert_eq!(recorded.cell("sizeY"), fields.size_y.to_string());
        drop(fields);

        let data = stored.data();
        assert_eq!(
            data.len(),
            WRITTEN.len() + 1,
            "the sixteen wire cells and the handle and flags the linker adds, \
             and nothing else: {:?}",
            data.keys().collect::<Vec<_>>()
        );
        let written: BTreeMap<String, String> = WRITTEN
            .iter()
            .map(|name| {
                (
                    (*name).to_owned(),
                    data.get(*name)
                        .unwrap_or_else(|| panic!("the stored row carries {name}"))
                        .clone()
                        .unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            written,
            recorded_cells(&recorded),
            "grid {grid}'s stored row against the recorded one"
        );

        // The one cell the recording cannot witness, asserted as the divergence.
        let sentinel = map_image().to_string();
        assert_eq!(
            data.get("regionMapTexture")
                .and_then(|value| value.as_deref()),
            Some(sentinel.as_str()),
            "grid {grid}: Ferroan has no asset service, so the tile is the \
             sentinel and the recording's random asset is not reproduced"
        );
        assert_eq!(recorded.cell("regionMapTexture"), "random-uuid");

        // The name the link answers is 266's concatenation, and it is not the
        // recorded cell: the row is stored at 240 before 266 runs, so the dump
        // holds the reply's `external_name`, which
        // `GatekeeperService.LinkLocalRegion` (234–240) built as the gatekeeper
        // URI with its slash plus a space plus the name. The two differ by that
        // one space, and the recording witnesses only the stored one.
        let address = format!("http://127.0.0.1:{}/", port(partner, "robustPublic"));
        assert_eq!(
            linked.region_name.as_deref(),
            Some(format!("{address}{name}").as_str()),
            "266: serverURI + regionName, with no separator"
        );
        assert_ne!(
            linked.region_name.as_deref(),
            Some(recorded.cell("regionName")),
            "the answered name is not the stored cell, which carries the space \
             the remote gatekeeper put between its URI and the name"
        );
    }
}

// # The recorded unlink (Q906)

/// The linking grid at the three points its recording names, the recorded
/// `unlink-region` and the store after it, replayed through
/// [`HypergridConsole::run`] over a store that really removes the row.
///
/// Grid a's `hyperlink` section records the grid that links before the link,
/// after it and after `unlink-region`, each with the three region lookups over
/// its private port and the `show hyperlinks` table beside them. This replays
/// the console half of all three and the unlink itself, and compares every line
/// against the recording.
///
/// The removal is the witness, and it is only a witness because the store can
/// perform one. The double behind it answered `get_by_name` with `None` and
/// `delete` with `false` while Q37a2b's replay was written, on a comment saying
/// the linker never calls the first; the port of `TryUnlinkRegion` made that
/// false, and with both answers standing a replayed unlink could neither find
/// the row nor remove it and the table would have stood unchanged. Both now
/// answer what `MySQLRegionData.cs` 63–82 and 365–376 answer.
///
/// Grid a's own region is planted beside the link, so the store holds what the
/// recording's two dumps hold — two rows before the unlink and the own region
/// alone after it — and the survivor is compared against the post-unlink dump's
/// row by UUID and not by position, the way the harness compares them.
///
/// What this does not witness is the three lookups, and the fold is the reason
/// and not the service. A `GridService` over a store double is reachable from
/// here — `GridService<D: RegionStore>` takes the `impl RegionStore` this
/// module's own row double already is, `grid/gatekeeper/tests.rs` builds one
/// over its rows, and `grid/tests.rs` drives `http::dispatch` over one built on
/// `NullRegionData` — but this recording's reply has `<regionSecret>` and
/// `<regionMapTexture>` replaced by the class of value they are before it is
/// written, that fold lives in the xtask and does not run backwards, so a
/// replay from this crate compares cells and not documents. They are recorded,
/// and replayed nowhere yet.
#[tokio::test]
async fn the_recorded_unlink_removes_the_row_the_table_shows() {
    const GRID: usize = 0;
    let partner = 1 - GRID;
    let own_id = Uuid::parse_str(OWN_A).expect("the fixture's uuid");

    let (x, y, descriptor, name) = recorded_command(GRID, success_step(GRID));
    let (linker, store, _recording) = build(GRID, vec![answer_for(partner, &name)]);
    let console = HypergridConsole::new(Arc::new(linker), Arc::clone(&store));

    // The store starts holding what the recording's first dump holds minus the
    // hyperlink: grid a's own region, at the two coordinates that dump names.
    let own = dump(GRID)
        .into_iter()
        .find(|row| row.uuid() == OWN_A)
        .expect("the pair fixture records grid a's own region");
    let pos_x: i32 = own.cell("locX").parse().expect("a position");
    let pos_y: i32 = own.cell("locY").parse().expect("a position");
    store.plant(own_id, pos_x, pos_y, own.cell("regionName"));

    // Before the link: the table is the empty one, over a store that holds the
    // planted region and no hyperlink.
    assert_eq!(
        console.run(HypergridCommand::ShowHyperlinks, &[]).await,
        handler_lines(GRID, 0),
        "before the link the console answers the empty table the run recorded"
    );
    assert_eq!(store.rows().len(), 1, "the planted region and no hyperlink");

    // The recorded successful link, through the operator surface, with the
    // coordinates the recording typed and the name it quoted.
    let success = &steps(GRID)[success_step(GRID)];
    let words = console_args(&success.command);
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    assert_eq!(
        console.run(HypergridCommand::LinkRegion, &args).await,
        vec![success.output.clone()],
        "the recorded command answers through the console handler"
    );
    assert_eq!(
        store
            .rows()
            .iter()
            .find(|row| row.region_id() != own_id)
            .map(|row| {
                let fields = row.fields();
                (fields.pos_x, fields.pos_y)
            }),
        Some((x, y)),
        "the link stored the hyperlink at the world coordinates the command's \
         region coordinates convert to"
    );

    // After the link: the table carries the row, and the store carries it too.
    assert_eq!(
        console.run(HypergridCommand::ShowHyperlinks, &[]).await,
        handler_lines(GRID, 1),
        "after the link the console answers the table the run recorded"
    );
    assert_eq!(store.rows().len(), 2, "the own region and the hyperlink");

    // The unlink, over the name the recording commands with — the URI form the
    // store holds and not the remote region's plain name, which is the one
    // `TryUnlinkRegion`'s LIKE search can match.
    let unlink = unlink_step(GRID);
    let words = command_words(
        unlink["command"].as_str().expect("the recorded command"),
        "unlink-region",
    );
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    assert_eq!(
        args.len(),
        1,
        "the recorded name reaches the handler as one word"
    );
    assert_eq!(
        args[0], descriptor,
        "and it is the address-and-name the recorded link was driven with, which \
         is the cell the store holds under and so the one the LIKE search matches"
    );
    assert_eq!(
        console.run(HypergridCommand::UnlinkRegion, &args).await,
        vec![
            unlink["output"]
                .as_str()
                .expect("the recorded output")
                .to_owned()
        ],
        "the recorded unlink answers the text the pin printed"
    );

    // The row is gone: the store holds what it held before the link, the table
    // is the empty one again, and the recording's own post-unlink dump agrees —
    // one row, and it is the region that survived.
    let rows = store.rows();
    assert_eq!(rows.len(), 1, "the unlink removed the hyperlink row");
    assert_eq!(
        rows[0].region_id(),
        own_id,
        "and left the region it planted"
    );
    assert_eq!(
        console.run(HypergridCommand::ShowHyperlinks, &[]).await,
        handler_lines(GRID, 2),
        "after the unlink the console answers the empty table the run recorded"
    );
    let after = dump_after_unlink(GRID);
    assert_eq!(
        after.len(),
        1,
        "the recording's store after the unlink holds one row"
    );
    assert_eq!(
        after[0].uuid(),
        OWN_A,
        "and it is the row that survived here"
    );
    assert_eq!(
        after[0].cell("regionName"),
        own.cell("regionName"),
        "under the name the pre-unlink dump held it under"
    );
}

/// The handle a reply carries is `uints_to_long` of the remote region's own
/// position, read from the other grid's dump — two records of the pin agreeing
/// on the arithmetic the linker stores as `regionSecret`.
#[test]
fn the_replys_handle_is_the_remote_regions_own_coordinates() {
    for grid in 0..2 {
        let partner = 1 - grid;
        let handle = reply_handle(partner);
        let id = reply_uuid(partner);
        let own = dump(partner)
            .into_iter()
            .find(|row| row.uuid() == id.to_string())
            .unwrap_or_else(|| panic!("the partner's own row is in its dump"));
        let x: i32 = own.cell("locX").parse().expect("a position");
        let y: i32 = own.cell("locY").parse().expect("a position");
        assert_eq!(
            handle,
            uints_to_long(x, y).to_string(),
            "grid {partner}'s handle is its own <{x}, {y}>"
        );
    }
}

/// The flags cell is the three bits and nothing else: 524, as the recording's
/// two hyperlink rows carry it, against a grid's own row's 4.
#[test]
fn the_flags_cell_is_the_three_bits() {
    assert_eq!(HYPERLINK_FLAGS, 524);
    for grid in 0..2 {
        let own_id = if grid == 0 { OWN_A } else { OWN_B };
        let rows = dump(grid);
        let linked = rows
            .iter()
            .find(|row| row.uuid() != own_id)
            .expect("the hyperlink row");
        assert_eq!(
            linked.cell("flags"),
            HYPERLINK_FLAGS.to_string(),
            "grid {grid}'s recorded hyperlink row"
        );
        let own = rows
            .iter()
            .find(|row| row.uuid() == own_id)
            .expect("the grid's own row");
        assert_eq!(
            own.cell("flags"),
            (RegionFlag::RegionOnline as i32).to_string(),
            "grid {grid}'s own region is online and is not a hyperlink"
        );
    }
}

// # The refusals

/// A reply that answers true and names no region is the zero-id refusal, and
/// the text is the pin's at 369 — which is what grid a's recorded "No Such
/// Region" command printed.
#[tokio::test]
async fn a_zero_id_reply_is_the_zero_id_refusal() {
    let grid = 0;
    let partner = 1 - grid;
    let name = "No Such Region";
    let index = steps(grid)
        .iter()
        .position(|step| step.command.contains(name))
        .expect("grid a recorded a command for that name");
    let (x, y, descriptor, asked) = recorded_command(grid, index);

    let (linker, store, recording) = build(grid, vec![answer_for(partner, &asked)]);
    let (linked, reason) = console_link(&linker, &descriptor, x, y)
        .await
        .expect("the double answers");
    assert!(linked.is_none(), "a zero id links nothing");
    assert_eq!(
        reason, "Remote region could not be found",
        "the text at 369"
    );
    assert_eq!(
        format!("Failed to link region: {reason}"),
        steps(grid)[index].output,
        "the recording's own text for that command"
    );
    assert_eq!(recording.sends().len(), 1);
    assert!(store.rows().is_empty(), "nothing is stored on a refusal");
}

/// The `RegionURI` form has no `out reason`, so the same zero-id reply leaves
/// nothing to read (205–209 passes `None`), where the string form's tail
/// replaces whatever the connector wrote with the text at 369.
#[tokio::test]
async fn the_region_uri_form_drops_the_reason() {
    let descriptor = "http://127.0.0.1:9013/ No Such Region";

    let (linker, store, recording) = build(0, vec![Answer::Reply(recorded_reply(1, 1))]);
    let uri = RegionUri::parse(descriptor).expect("the parse answers");
    assert!(uri.is_valid());
    assert!(
        linker
            .link_region(Uuid::nil(), &uri)
            .await
            .expect("the double answers")
            .is_none(),
        "a zero id links nothing"
    );
    assert_eq!(recording.sends().len(), 1, "the call was made");
    assert!(store.rows().is_empty());

    // The same reply through the string form, which answers the text.
    let (linker, _store, _recording) = build(0, vec![Answer::Reply(recorded_reply(1, 1))]);
    let (linked, reason) = linker
        .link_region_coords(Uuid::nil(), descriptor, 256000, 256000, Uuid::nil())
        .await
        .expect("the double answers");
    assert!(linked.is_none());
    assert_eq!(
        reason, "Remote region could not be found",
        "the text at 369, which the other form never writes"
    );
}

/// A send that could not complete answers the contact text, which is what both
/// of grid a's listener commands printed.
#[tokio::test]
async fn a_contact_failure_is_the_contact_text() {
    let index = steps(0)
        .iter()
        .position(|step| step.band == "caller-timeout")
        .expect("the recording carries a caller-timeout band");
    let (x, y, descriptor, _name) = recorded_command(0, index);

    let (linker, store, _recording) = build(0, vec![Answer::Fail(SendFailure::Transport)]);
    let (linked, reason) = console_link(&linker, &descriptor, x, y)
        .await
        .expect("the double answers");
    assert!(linked.is_none());
    assert_eq!(reason, CONTACT_FAILED_LINK);
    assert_eq!(
        printed(None, &reason),
        steps(0)[index].output,
        "the recording's own text for the command that never reached an answer"
    );
    assert!(store.rows().is_empty());
}

/// A host that is this grid's own is refused at 328–334, before the coordinate
/// is taken and before any send.
#[tokio::test]
async fn the_same_grid_is_refused_before_the_call() {
    let (linker, store, recording) = build_on(&format!(
        "[GridService]\nHypergridLinker = true\n[Hypergrid]\nGatekeeperURI = http://127.0.0.1:{}\n",
        port(0, "robustPublic")
    ));
    let (linked, reason) = console_link(
        &linker,
        &format!(
            "http://127.0.0.1:{}/ Ferroan HG Partner",
            port(0, "robustPublic")
        ),
        256000,
        256000,
    )
    .await
    .expect("the double answers");
    assert!(linked.is_none());
    assert_eq!(reason, "Cannot hyperlink to regions on the same grid");
    assert!(
        recording.sends().is_empty(),
        "the refusal is before the call"
    );
    assert!(store.rows().is_empty());
}

/// A coordinate already taken is refused at 337–347, after the row is built and
/// before the call.
#[tokio::test]
async fn the_occupied_coordinates_are_refused_before_the_call() {
    let (linker, store, recording) = build(0, vec![Answer::Reply(recorded_reply(1, 0))]);
    store.plant(reply_uuid(0), 256000, 256000, OWN_A);

    let (linked, reason) = console_link(
        &linker,
        &format!(
            "http://127.0.0.1:{}/ Ferroan HG Partner",
            port(1, "robustPublic")
        ),
        256000,
        256000,
    )
    .await
    .expect("the double answers");
    assert!(linked.is_none());
    assert_eq!(reason, "Coordinates are already in use");
    assert!(recording.sends().is_empty());
    assert_eq!(store.rows().len(), 1, "the planted row is untouched");
}

/// A row already stored under the id the reply named wins (211–219 and
/// 373–381): the row this call built is discarded and the stored one is
/// answered, and no second row is written.
#[tokio::test]
async fn a_row_already_stored_under_the_replys_id_wins() {
    let (linker, store, _recording) = build(0, vec![Answer::Reply(recorded_reply(1, 0))]);
    store.push(RegionData::new(
        reply_uuid(1),
        Uuid::nil(),
        "already here".to_owned(),
        1024,
        4352,
        REGION_SIZE,
        REGION_SIZE,
        BTreeMap::from([("flags".to_owned(), Some("4".to_owned()))]),
    ));

    let (linked, _reason) = console_link(
        &linker,
        &format!(
            "http://127.0.0.1:{}/ Ferroan HG Partner",
            port(1, "robustPublic")
        ),
        256000,
        256000,
    )
    .await
    .expect("the double answers");
    let linked = linked.expect("the stored row is the answer");
    assert_eq!(linked.region_id, reply_uuid(1), "the reply's own id");
    assert_eq!(linked.region_loc_x, 1024, "the stored row's own position");
    assert_eq!(linked.region_loc_y, 4352);
    // 269 overwrites the name even on this path, so the answer is not the name
    // the row stores; the row itself is untouched, which is what makes the pin's
    // shared `GridRegion` reference harmless where its provider hands back a
    // fresh object per read.
    assert_eq!(
        linked.region_name.as_deref(),
        Some(
            format!(
                "http://127.0.0.1:{}/Ferroan HG Partner",
                port(1, "robustPublic")
            )
            .as_str()
        ),
        "266: serverURI + regionName"
    );
    assert_eq!(
        store.rows()[0].region_name(),
        "already here",
        "the stored row keeps its own name"
    );
    assert_eq!(store.rows().len(), 1, "no second row was written");
}

// # The RegionURI form

/// The `RegionURI` form's row, against the recording on every cell but the
/// drawn coordinate and the handle derived from it.
///
/// `LinkRegion(UUID, RegionURI)` (145–161) draws `xloc`, so `locX`, `locY` and
/// `regionHandle` have no recorded value; the handle is asserted against the
/// drawn coordinates instead, which is the same arithmetic the recording
/// witnesses above.
#[tokio::test]
async fn the_region_uri_form_stores_the_same_cells() {
    for grid in 0..2 {
        let partner = 1 - grid;
        let name = fixture()["grids"][partner]["regionName"]
            .as_str()
            .expect("a region name")
            .to_owned();
        let descriptor = format!("http://127.0.0.1:{}/ {name}", port(partner, "robustPublic"));
        let (linker, store, _recording) = build(grid, vec![answer_for(partner, &name)]);
        let uri = RegionUri::parse(&descriptor).expect("the parse answers");
        assert!(uri.is_valid() && !uri.is_local_grid());

        let linked = linker
            .link_region(Uuid::nil(), &uri)
            .await
            .expect("the double answers")
            .expect("the link answered a region");

        let recorded = hyperlink_row(grid);
        let stored = store.rows()[0].clone();
        let data = stored.data();
        for column in WRITTEN {
            if matches!(column, "locX" | "locY" | "regionHandle") {
                continue;
            }
            assert_eq!(
                data.get(column).and_then(|value| value.as_deref()),
                Some(recorded.cell(column)),
                "grid {grid}'s {column} cell"
            );
        }
        let fields = stored.fields();
        assert_eq!(linked.region_loc_x, fields.pos_x);
        assert_eq!(linked.region_loc_y, fields.pos_y);
        assert!(
            fields.pos_x % REGION_SIZE == 0 && fields.pos_y % REGION_SIZE == 0,
            "the drawn coordinate is on the region grid, got <{}, {}>",
            fields.pos_x,
            fields.pos_y
        );
        let drawn = uints_to_long(fields.pos_x, fields.pos_y).to_string();
        drop(fields);
        assert_eq!(
            data.get("regionHandle").and_then(|value| value.as_deref()),
            Some(drawn.as_str()),
            "the handle is the row's own drawn coordinates"
        );
        assert_eq!(
            linked.region_name.as_deref(),
            Some(recorded.cell("regionName")),
            "grid {grid}: the reply's external name"
        );
    }
}

/// An invalid URI and a local grid both answer null at 147–154 without a send.
#[tokio::test]
async fn the_region_uri_form_refuses_before_the_call() {
    let (linker, _store, recording) = build(0, vec![Answer::Reply(recorded_reply(1, 0))]);

    let blank = RegionUri::parse("   ").expect("the parse answers");
    assert!(!blank.is_valid());
    assert!(
        linker
            .link_region(Uuid::nil(), &blank)
            .await
            .expect("the double answers")
            .is_none()
    );

    // A host this grid owns, with the flag the caller writes at `GridService.cs`
    // 546 and 645.
    let mut own = RegionUri::parse(&format!(
        "http://127.0.0.1:{}/ Ferroan HG Partner",
        port(0, "robustPublic")
    ))
    .expect("the parse answers");
    own.set_is_local_grid(true);
    assert!(
        linker
            .link_region(Uuid::nil(), &own)
            .await
            .expect("the double answers")
            .is_none()
    );

    assert!(recording.sends().is_empty(), "neither refusal calls out");
}

/// `LinkRegion(UUID, string)` (138–142) draws a coordinate and answers the
/// region, dropping the `out reason`.
#[tokio::test]
async fn the_descriptor_form_answers_the_region_and_drops_the_reason() {
    let descriptor = format!(
        "http://127.0.0.1:{}/ Ferroan HG Partner",
        port(1, "robustPublic")
    );
    let (linker, _store, _recording) = build(0, vec![Answer::Reply(recorded_reply(1, 0))]);
    assert!(
        linker
            .link_region_descriptor(Uuid::nil(), &descriptor)
            .await
            .expect("the double answers")
            .is_some()
    );

    let (linker, _store, _recording) = build(0, vec![Answer::Reply(recorded_reply(1, 1))]);
    assert!(
        linker
            .link_region_descriptor(Uuid::nil(), "http://127.0.0.1:9013/ No Such Region")
            .await
            .expect("the double answers")
            .is_none()
    );
}

// # The constructor's gate

/// The gate at 65–72 and the four keys at 78–95, read the way the constructor
/// reads them.
#[test]
fn the_gate_and_the_four_keys() {
    let closed = Config::parse("[GridService]\n").expect("parses");
    assert!(!HypergridLinker::<RowStore>::enabled(&closed).expect("a boolean"));

    for (text, expected) in [("true", true), ("True", true), ("false", false)] {
        let config =
            Config::parse(&format!("[GridService]\nHypergridLinker = {text}\n")).expect("parses");
        assert_eq!(
            HypergridLinker::<RowStore>::enabled(&config).expect("a boolean"),
            expected,
            "HypergridLinker = {text}"
        );
    }

    let garbage = Config::parse("[GridService]\nHypergridLinker = maybe\n").expect("parses");
    assert!(HypergridLinker::<RowStore>::enabled(&garbage).is_err());

    // The gate open with no hypergrid configuration is the throw at 93–95.
    let no_hg = Config::parse("[GridService]\nHypergridLinker = true\n").expect("parses");
    let refused = HypergridLinker::<RowStore>::open(
        &no_hg,
        Arc::new(RowStore::default()),
        Arc::new(Recording::new(Vec::new())),
    );
    assert_eq!(
        refused.err().as_deref(),
        Some("missing HyperGrid configuration")
    );

    // The gate closed answers None even where a hypergrid configuration is
    // present, which is the early return at 67–72.
    let off = Config::parse(&format!(
        "[GridService]\nHypergridLinker = false\n[Hypergrid]\nGatekeeperURI = {}\n",
        gatekeeper_uri(0)
    ))
    .expect("parses");
    assert!(
        HypergridLinker::<RowStore>::open(
            &off,
            Arc::new(RowStore::default()),
            Arc::new(Recording::new(Vec::new()))
        )
        .expect("the gate is closed")
        .is_none()
    );

    // The four keys, on a config that carries all of them.
    let full = Config::parse(&format!(
        "[GridService]\n\
         HypergridLinker = true\n\
         AssetService = OpenSim.Services.AssetService.dll\n\
         ScopeID = 3f2b1c40-9d5e-4a71-8c26-0b9e4d7f1a55\n\
         MapTileDirectory = tiles\n\
         [Hypergrid]\nGatekeeperURI = {}\n",
        gatekeeper_uri(0)
    ))
    .expect("parses");
    let linker = HypergridLinker::<RowStore>::open(
        &full,
        Arc::new(RowStore::default()),
        Arc::new(Recording::new(Vec::new())),
    )
    .expect("the gate is open")
    .expect("the linker was built");
    assert_eq!(
        linker.scope_id(),
        Uuid::parse_str("3f2b1c40-9d5e-4a71-8c26-0b9e4d7f1a55").expect("a uuid")
    );
    assert_eq!(linker.map_tile_directory(), "tiles");

    // 85–87: `UUID.TryParse` leaves the zero standing on a failure, and 91's
    // default is `maptiles` while an empty key stays empty.
    let defaults = Config::parse(&format!(
        "[GridService]\nHypergridLinker = true\nScopeID = not-a-uuid\n\
         MapTileDirectory = \n[Hypergrid]\nGatekeeperURI = {}\n",
        gatekeeper_uri(0)
    ))
    .expect("parses");
    let linker = HypergridLinker::<RowStore>::open(
        &defaults,
        Arc::new(RowStore::default()),
        Arc::new(Recording::new(Vec::new())),
    )
    .expect("the gate is open")
    .expect("the linker was built");
    assert!(linker.scope_id().is_nil());
    assert_eq!(linker.map_tile_directory(), "");

    // The pin's `UUID.TryParse` strips surrounding ASCII spaces, so a padded
    // value resolves where Rust's `Uuid::parse_str` refuses and the zero
    // would stand. The parser skips an unquoted value's leading spaces, so
    // the padding is set directly, the string a quoted ini value carries.
    let mut padded = Config::parse(&format!(
        "[GridService]\nHypergridLinker = true\n[Hypergrid]\nGatekeeperURI = {}\n",
        gatekeeper_uri(0)
    ))
    .expect("parses");
    padded.set(
        "GridService",
        "ScopeID",
        " 3f2b1c40-9d5e-4a71-8c26-0b9e4d7f1a55 ",
    );
    let linker = HypergridLinker::<RowStore>::open(
        &padded,
        Arc::new(RowStore::default()),
        Arc::new(Recording::new(Vec::new())),
    )
    .expect("the gate is open")
    .expect("the linker was built");
    assert_eq!(
        linker.scope_id(),
        Uuid::parse_str("3f2b1c40-9d5e-4a71-8c26-0b9e4d7f1a55").expect("a uuid")
    );

    let plain = Config::parse(&format!(
        "[GridService]\nHypergridLinker = true\n[Hypergrid]\nGatekeeperURI = {}\n",
        gatekeeper_uri(0)
    ))
    .expect("parses");
    let linker = HypergridLinker::<RowStore>::open(
        &plain,
        Arc::new(RowStore::default()),
        Arc::new(Recording::new(Vec::new())),
    )
    .expect("the gate is open")
    .expect("the linker was built");
    // 91's default is the literal and not the constant the code reads: a test
    // that compares against `DEFAULT_MAP_TILE_DIRECTORY` moves with the value
    // it is meant to pin, and the pin's own default is `"maptiles"`.
    assert_eq!(linker.map_tile_directory(), "maptiles");
}

// # The host question and the map tile

/// `IsLocalGrid(string)` (248–251) as a boolean: this grid's own gatekeeper or
/// an alias of it, and the empty string the pin's `Empty` flag counts as local;
/// another host, another port and a text the parse refuses are not.
#[tokio::test]
async fn the_host_question_answers_as_the_pins_readout() {
    let (linker, _store, _recording) = build(0, vec![]);
    let own = format!("127.0.0.1:{}", port(0, "robustPublic"));
    assert!(linker.is_local_grid(&format!("http://{own}/")));
    assert!(linker.is_local_grid(&own));
    // The scheme never enters `OSHHTPHost.Equals` (`GridInfo.cs` 338–345).
    assert!(linker.is_local_grid(&format!("https://{own}")));
    // 1: the empty argument is local through the `Empty` flag.
    assert!(linker.is_local_grid(""));
    // The partner's gatekeeper, and this host on another port.
    assert!(!linker.is_local_grid(&format!("http://127.0.0.1:{}/", port(1, "robustPublic"))));
    assert!(!linker.is_local_grid(&format!("127.0.0.1:{}", port(0, "robustPrivate"))));
    // -1 answers false too.
    assert!(!linker.is_local_grid("not a host"));

    let (alias, _store, _recording) = build_on(&format!(
        "[GridService]\nHypergridLinker = true\n\
         [Hypergrid]\nGatekeeperURI = {}\nGatekeeperURIAlias = hg.example.org:{}\n",
        gatekeeper_uri(0),
        port(0, "robustPublic")
    ));
    assert!(
        alias.is_local_grid(&format!(
            "http://hg.example.org:{}/",
            port(0, "robustPublic")
        )),
        "an alias of this grid's gatekeeper is this grid"
    );
}

/// `GetMapImage` (507–510) always takes the connector's first arm, so the tile
/// is the sentinel and the path in the log line is the directory and the id.
#[tokio::test]
async fn the_map_tile_is_the_sentinel() {
    let (linker, _store, _recording) = build(0, vec![]);
    let id = reply_uuid(0);
    assert_eq!(
        linker.get_map_image(id, "http://127.0.0.1:9015/tile.jpg"),
        map_image()
    );
    assert_eq!(map_image().to_string(), HG_MAP_IMAGE);
    assert_eq!(
        linker.map_tile_path(id),
        format!("maptiles/{id}.jpg"),
        "the default directory the pin's own ini example carries (91)"
    );

    let (tiles, _store, _recording) = build_on(&format!(
        "[GridService]\nHypergridLinker = true\nMapTileDirectory = tiles\n\
         [Hypergrid]\nGatekeeperURI = {}\n",
        gatekeeper_uri(0)
    ));
    assert_eq!(tiles.map_tile_path(id), format!("tiles/{id}.jpg"));

    let (bare, _store, _recording) = build_on(&format!(
        "[GridService]\nHypergridLinker = true\nMapTileDirectory = \n\
         [Hypergrid]\nGatekeeperURI = {}\n",
        gatekeeper_uri(0)
    ));
    assert_eq!(bare.map_tile_path(id), format!("{id}.jpg"));
}

// # The drawn coordinate

/// `Random.Shared.Next(0, short.MaxValue) << 8` (141, 156): the draw is
/// `[0, 32766]` and the shift cannot leave `i32`, so the clamp is the
/// guarantee and the two overloads' different expressions agree.
#[test]
fn the_drawn_coordinate_clamps_and_shifts() {
    // `short.MaxValue`, pinned as a literal: an expectation written in terms of
    // the constant moves with it, and then the bound the pin names is witnessed
    // by nothing.
    assert_eq!(SHORT_MAX_VALUE, 32767);
    assert_eq!(map_xloc(0), 0);
    assert_eq!(map_xloc(1), 256);
    assert_eq!(map_xloc(32766), 32766 << 8);
    // The exclusive upper bound, and a draw that cannot happen, both clamp.
    assert_eq!(map_xloc(32767), 32766 << 8);
    assert_eq!(map_xloc(i32::MAX), 32766 << 8);
    assert_eq!(map_xloc(-1), 0);
    // 140 draws `Util.RegionToWorldLoc((uint)Next(...))` and 159 draws
    // `Next(...) << 8`; both land on the same value for every draw either can
    // make, which is what lets one function serve both.
    for draw in [0, 1, 255, 256, 16383, 32766] {
        assert_eq!(region_to_world_loc(draw as u32), map_xloc(draw) as u32);
    }
}
