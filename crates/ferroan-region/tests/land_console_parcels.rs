// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `land show`'s two report legs through the real console dispatch, over a frame
//! that holds the parcel `tools/god-land-oracle` captured (Q703).
//!
//! `crates/ferroan-region/tests/land_console_dispatch.rs` is the same wiring over
//! a frame that holds no parcel map, and between the two every leg of
//! `HandleShowCommand` (2737-2768) is served at least once: the summary's table
//! with a parcel under its header here and its header alone there; the detail
//! report here, where the id leg resolves; 2757-2760's not-found there, because a
//! region holding no map holds no id; 2750's ignored extra words after a
//! missing id there and after one the region does hold here; and 2750-2751's
//! complaint in both.
//!
//! What this file witnesses that the unit tests at the foot of
//! `crates/ferroan-region/src/land_console.rs` cannot: that both reports reach an
//! operator's session through production's dispatch — the registration
//! `startup.rs` performs, the word-prefix match `CommandConsole.ResolveCommand`
//! makes, the `spawn_blocking` thread the handler runs on, the frame's parcel map
//! and the region handle installed on it, from which 2813's fake ID is built —
//! and that the text which arrives is the text the pin wrote, with the two legs
//! Q656 (P5.12f) owns cut out by name.
//!
//! The fixture reader below is a second copy of the one in that file's
//! `#[cfg(test)] mod capture`, and the two cannot share one: an integration test
//! compiles `ferroan-region` as a dependency and so cannot reach a `cfg(test)`
//! module, and the reader deserialises through `serde`, which is a dev-dependency
//! of this crate and not one it ships with. Exporting the reader as
//! `#[doc(hidden)] pub` would put a fixture parser in the library binary and add
//! `serde` as a plain dependency, so the copy stays here and every expectation in
//! it still comes from the `landConsole` group of
//! `fixtures/god-land/observations.json`.
//!
//! The phases run in order and each one drains what the last left, because
//! `/ReadResponses` drains a per-session scrollback with a per-session cursor: an
//! empty read is the proof that a command served no line, and two tests in one
//! binary would read each other's. `ferroan_log::install` initialises the
//! process-wide subscriber once, which is the other reason this is its own
//! binary.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ferroan_region::land_console::{LandConsole, register_land_commands};
use ferroan_scene::TerrainFrame;
use serde::Deserialize;
use uuid::Uuid;

const USER: &str = "land-console-parcel-test-user";
const PASS: &str = "land-console-parcel-test-pass";
/// `ConsoleDisplayList.DefaultKeyValueDivider` (43), which `GetFormatString`
/// (86-102) puts between every key and its value.
const DIVIDER: &str = " : ";
/// 2778-2779: the two columns `AppendParcelsSummaryReport` adds and Ferroan does
/// not, because they are cut from the parcel's bitmap and Q656 (P5.12f) owns the
/// bitmap's reads.
const Q656_COLUMNS: [&str; 2] = ["Starts", "Ends"];
/// 2842-2850: the eight rows `AppendParcelReport` adds beside them, every one a
/// count off the region's prim tracker, which Q656 (P5.12f) owns.
const PRIM_ROWS: [&str; 8] = [
    "Max Prims",
    "Simwide Max Prims (owner)",
    "Owner Prims",
    "Group Prims",
    "Other Prims",
    "Selected Prims",
    "Total Prims",
    "SimWide Prims (owner)",
];
/// How long a wait for a served line runs before the phase fails. The wait is on
/// the scrollback and never on a duration that changes what is compared.
const SERVED_BUDGET: Duration = Duration::from_secs(30);

#[test]
fn the_two_land_show_reports_are_served_as_the_pin_wrote_them() {
    let capture = fixture().land_console;
    let local_id = capture.detail.local_id;
    // The frame is built before the runtime exists and not inside it:
    // `Pending::blocking_wait` refuses a thread that is driving asynchronous
    // tasks, and a `#[tokio::test]` body is one. Production's handler builds no
    // frame — it reads a map the region started on its own thread — and the
    // console dispatch puts the handler on a `spawn_blocking` thread, which is the
    // door `fake_id_for_parcel` and `read_cleared` wait through below.
    let console = capture.console();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the test runtime");
    runtime.block_on(async {
        let settings = ferroan_log::Settings::remote_console("ferroan-region", USER, PASS);
        let guard = ferroan_log::install(&settings).expect("the console log guard");
        register_land_commands(&guard, console);

        let router = guard.console_router().expect("the console router");
        let listen = ferroan_log::listen(router)
            .await
            .expect("the console listener");
        let client = reqwest::Client::new();
        let base = format!("http://{}", listen.addr);

        // ---- the session, and the opening prompt line drained out of the way ----
        let start = client
            .post(format!("{base}/StartSession/"))
            .body(format!("USER={USER}&PASS={PASS}"))
            .send()
            .await
            .unwrap();
        assert_eq!(start.status(), reqwest::StatusCode::OK);
        let start = start.text().await.unwrap();
        let id = start
            .split("<SessionID>")
            .nth(1)
            .and_then(|rest| rest.split("</SessionID>").next())
            .expect("the session id")
            .to_owned();
        let opening = drain(&client, &base, &id).await;
        assert_eq!(opening.matches("<Line ").count(), 1, "{opening}");

        // ---- phase 1: the summary leg serves the pin's table over the parcel the
        // frame holds, through the five columns Ferroan prints ----
        let served = say_and_read(&client, &base, &id, "land%20show").await;
        assert_eq!(served.matches("<Line ").count(), 1, "{served}");
        let text = served_text(&served);
        assert_eq!(text, capture.expected_summary());

        // What licenses the comparison to read the capture's own widths and spacing:
        // the captured text, rebuilt from the captured columns and cells by
        // `table_row`, is the captured text. `table_row` below is the twin of the one
        // `crates/ferroan-region/src/land_console.rs`'s capture module rebuilds the
        // same text with, and this is where a drift between the two copies shows.
        let lines: Vec<&str> = capture.summary.text.split('\n').collect();
        // `RunCommand` captured the text with the newline the pin's `Output` wrote,
        // so the last element is empty.
        assert_eq!(lines.last(), Some(&""));
        assert_eq!(lines.len(), 4, "{}", capture.summary.text);
        assert_eq!(lines[0], capture.summary.header);
        let widths: Vec<usize> = capture
            .summary
            .columns
            .iter()
            .map(|column| column.width)
            .collect();
        let header: Vec<&str> = capture
            .summary
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect();
        let cells: Vec<&str> = capture.summary.cells.iter().map(String::as_str).collect();
        assert_eq!(cells.len(), widths.len());
        assert_eq!(
            table_row(
                &widths,
                &header,
                capture.summary.indent,
                capture.summary.spacing
            )
            .strip_suffix('\n'),
            Some(lines[1]),
            "the header row"
        );
        assert_eq!(
            table_row(
                &widths,
                &cells,
                capture.summary.indent,
                capture.summary.spacing
            )
            .strip_suffix('\n'),
            Some(lines[2]),
            "the parcel row"
        );
        // `{i,-width}` does not truncate: the pin's name cell runs past its column
        // and the row is longer than the header's, which is what `table_row`
        // reproduces and what the served row has to do too.
        assert!(lines[2].chars().count() > lines[1].chars().count());

        // The two columns Q656 owns are cut and not mangled: neither the column names
        // nor the pin's own cells for them appear anywhere in the served text.
        for line in text.lines() {
            for column in Q656_COLUMNS {
                assert!(!line.contains(column), "{column} is Q656's: {line}");
            }
            for cell in &capture.summary.cells[3..5] {
                assert!(!line.contains(cell), "{cell} is Q656's: {line}");
            }
        }
        // The fake ID is the capture's, which is the installed region handle's
        // witness through the dispatch: a frame that never took one answers a zero
        // uuid here and the comparison above would have failed on this row alone.
        assert!(text.contains(&capture.parcel.fake_id), "{text}");
        // The owner cell is Ferroan's fallback and not the pin's stand-in's name.
        assert_ne!(capture.parcel.owner_name, capture.stand_ins.parcel_owner);
        assert!(text.contains(&capture.stand_ins.parcel_owner), "{text}");
        assert!(!text.contains(&capture.parcel.owner_name), "{text}");

        // ---- phase 2: the detail leg over the id the region does hold ----
        let served = say_and_read(&client, &base, &id, &format!("land%20show%20{local_id}")).await;
        assert_eq!(served.matches("<Line ").count(), 1, "{served}");
        let text = served_text(&served);
        assert_eq!(text, capture.expected_detail());

        // The cut rows are cut by name, and the count is the capture's own, so
        // neither is a number this file chose.
        let rows: Vec<&str> = capture.detail.text.lines().collect();
        assert!(rows.len() > PRIM_ROWS.len());
        assert_eq!(text.lines().count(), rows.len() - PRIM_ROWS.len());
        for line in text.lines() {
            for prim in PRIM_ROWS {
                assert!(
                    !line.starts_with(prim),
                    "{prim} is Q656's and the port printed it: {line}"
                );
            }
        }
        // The four rows 2833, 2834, 2836 and 2866 print through an enum's
        // `ToString()`, each against the row the pin wrote for it: the four name
        // tables are the assembly's spellings and not a reading of a declaration
        // order, which is what `landConsole.unnamed` measures beside them.
        for key in ["Status", "Flags", "Landing Type", "Parcel Category"] {
            assert_eq!(
                served_value(&capture, &text, key),
                capture.detail_value(key),
                "{key}"
            );
        }
        // The five boolean rows 2830, 2853, 2856, 2862 and 2864 print through
        // `ConsoleDisplayList.AddRow` (104-107) and .NET's `bool.ToString()`: the two
        // words with a capital, and not Rust's `true` and `false`.
        for key in [
            "Is group owned?",
            "Obscure Music",
            "Media Autoscale",
            "Media Loop",
            "Obscure MOAP",
        ] {
            let value = served_value(&capture, &text, key);
            assert!(
                value == "True" || value == "False",
                "{key} answered {value:?} and not the pin's two words"
            );
            assert_eq!(value, capture.detail_value(key), "{key}");
        }
        // 2813's fake ID, built here from the handle the frame holds and the parcel's
        // own last cell.
        assert_eq!(
            served_value(&capture, &text, "Fake ID"),
            capture.parcel.fake_id
        );
        // The Owner row 2825-2828 reads from the pin's user stand-in. Ferroan has no
        // user-management reach, so it answers the owner's id: docs/found/Q703.md
        // records the divergence and the wiring that would close it.
        assert_eq!(
            served_value(&capture, &text, "Owner"),
            capture.stand_ins.parcel_owner
        );
        assert!(!text.contains(&capture.parcel.owner_name), "{text}");

        // ---- phase 3: an id the region does not hold answers 2755-2761 --
        let served = say_and_read(&client, &base, &id, "land%20show%2099").await;
        assert_eq!(served_text(&served), capture.missing);

        // ---- phase 4: the words after the id are ignored, as `args[2]` is the only
        // one 2750 reads ----
        let served = say_and_read(
            &client,
            &base,
            &id,
            &format!("land%20show%20{local_id}%20more%20words"),
        )
        .await;
        assert_eq!(
            served_text(&served),
            capture.expected_detail(),
            "the extra words reached the id"
        );
    });
}

/// Type one command on the open session and read the line it served.
async fn say_and_read(client: &reqwest::Client, base: &str, id: &str, command: &str) -> String {
    let run = client
        .post(format!("{base}/SessionCommand/"))
        .body(format!("ID={id}&COMMAND={command}"))
        .send()
        .await
        .unwrap();
    assert_eq!(run.status(), reqwest::StatusCode::OK);
    let reply = run.text().await.unwrap();
    assert!(reply.contains("<Result>OK</Result>"), "{reply}");

    let deadline = tokio::time::Instant::now() + SERVED_BUDGET;
    loop {
        let served = drain(client, base, id).await;
        if served.contains("<Line ") {
            return served;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{command} served no line: {served}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Drain the session's scrollback. The cursor is the session's, so a command that
/// served no line leaves the next read empty.
async fn drain(client: &reqwest::Client, base: &str, id: &str) -> String {
    let read = client
        .post(format!("{base}/ReadResponses/{id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(read.status(), reqwest::StatusCode::OK);
    read.text().await.unwrap()
}

/// The one line a `land show` served, unescaped, as the handler returned it.
///
/// 2767 is one `MainConsole.Instance.Output(report.ToString())` of the whole
/// report and not one call per row, so the report arrives as one `<Line>` and the
/// newlines inside it are the report's own. The text is xml-escaped on the way out
/// (`crates/ferroan-log/src/console.rs` 452), and the report's AABB rows carry
/// angle brackets, so the comparison above reads the escape back off rather than
/// comparing against an escaped copy of the capture.
fn served_text(body: &str) -> String {
    assert_eq!(body.matches("<Line ").count(), 1, "{body}");
    let open = body.find("<Line ").expect("the served line");
    let start = open + body[open..].find('>').expect("the line's tag") + 1;
    let end = body.rfind("</Line>").expect("the line's close");
    assert!(start < end, "{body}");
    xml_unescape(&body[start..end])
}

/// `xml_escape` (`crates/ferroan-log/src/console.rs` 1024-1035) inverted: it
/// writes four entities and no others, so one pass over the `&` characters is the
/// whole inverse. A chain of four `replace` calls is an inverse only in one of the
/// two orders that matter, and the wrong one is silent — unescaping `&amp;` before
/// `&lt;` turns the text `xml_escape` wrote for a literal `&lt;` into `<` and not
/// into `&lt;`, and a report carrying an entity of its own would then hide it.
/// One pass cannot get that wrong, because each `&` is resolved once and the walk
/// never looks back at what it resolved.
fn xml_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = ["&lt;", "&gt;", "&quot;", "&amp;"]
            .iter()
            .copied()
            .find(|entity| rest.starts_with(entity))
            .unwrap_or_else(|| panic!("{rest:?} carries an entity xml_escape does not write"));
        out.push_str(match entity {
            "&lt;" => "<",
            "&gt;" => ">",
            "&quot;" => "\"",
            _ => "&",
        });
        rest = &rest[entity.len()..];
    }
    out.push_str(rest);
    out
}

/// One row's value out of a served report, by the key 2806-2878 spells, at the
/// column `ConsoleDisplayList.GetFormatString` (86-102) puts the divider.
fn served_value(capture: &Capture, text: &str, key: &str) -> String {
    for line in text.lines() {
        let (row, value) = capture.split_row(line);
        if row.trim_end() == key {
            return value.to_owned();
        }
    }
    panic!("the served report has no {key:?} row: {text}");
}

/// The fixture reader, and the one place this file checks the recording's own
/// revision — the same check the copy in `src/land_console.rs`'s `mod capture`
/// makes, for the same reason: every expectation below is a string the pin's
/// console wrote, so a fixture regenerated at another pin would leave the
/// comparisons against a different console's output while still passing.
fn fixture() -> Fixture {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/god-land/observations.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} reads: {error}", path.display()));
    let fixture: Fixture = serde_json::from_str(&text).expect("the fixture parses");
    assert_eq!(
        fixture.revision,
        ferroan_diag::TRANQUILLITY_PIN,
        "the recording is of another revision than the pin this crate ports against"
    );
    fixture
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{text} is a uuid: {error}"))
}

#[derive(Deserialize)]
struct Fixture {
    /// The revision `tools/god-land-oracle` recorded at, asserted above.
    revision: String,
    #[serde(rename = "landConsole")]
    land_console: Capture,
}

/// The `landConsole` group of the fixture: the two report texts, the parcel and
/// the region they were written over. The file carries more than this reads — the
/// package, the four name tables, the god-land cases and the stand-ins' other
/// answers — and serde passes the rest by.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Capture {
    region_name: String,
    region_handle: u64,
    stand_ins: StandIns,
    parcel: ParcelCapture,
    summary: Summary,
    detail: Detail,
    missing: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StandIns {
    /// 2794-2797 and 2825-2828 read the owner's name through this, and 2825's own
    /// id is what Ferroan answers instead.
    parcel_owner: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ParcelCapture {
    record: Record,
    fake_id: String,
    claim_date: i32,
    aabb_min: [f32; 3],
    aabb_max: [f32; 3],
    owner_name: String,
}

/// The `LandData` fields the two builders read, as the oracle read them off the
/// parcel it built.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    local_id: i32,
    name: String,
    description: String,
    owner_id: String,
    group_id: String,
    is_group_owned: bool,
    flags: u32,
    category: i32,
    status: i32,
    sale_price: i32,
    claim_price: i32,
    auth_buyer_id: String,
    landing_type: u8,
    user_location: [f32; 3],
    user_look_at: [f32; 3],
    music_url: String,
    media_url: String,
    media_id: String,
    media_type: String,
    media_description: String,
    media_auto_scale: u8,
    media_width: i32,
    media_height: i32,
    media_loop: bool,
    obscure_media: bool,
    obscure_music: bool,
    pass_price: i32,
    pass_hours: f32,
    snapshot_id: String,
    auction_id: u32,
    other_clean_time: i32,
    see_avs: bool,
    any_av_sounds: bool,
    group_av_sounds: bool,
    area: i32,
    simwide_area: i32,
}

/// `AppendParcelsSummaryReport`'s table: the seven columns 2775-2781 names, the
/// indent and spacing 105-123 lays them out with, the seven cells 2798-2799 put
/// in the row and the text the pin wrote.
#[derive(Deserialize)]
struct Summary {
    header: String,
    columns: Vec<Column>,
    indent: usize,
    spacing: usize,
    cells: Vec<String>,
    text: String,
}

#[derive(Deserialize)]
struct Column {
    name: String,
    width: usize,
}

/// `AppendParcelReport`'s list, as the text the pin wrote, and the local id the
/// oracle typed to get it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Detail {
    local_id: i32,
    text: String,
}

impl Capture {
    /// The parcel the pin handed the two builders, field by field out of
    /// `parcel.record`, with the two AABB corners and the claim date the oracle
    /// recorded beside it.
    fn parcel(&self) -> ferroan_scene::parcels::Parcel {
        let record = &self.parcel.record;
        let mut parcel = ferroan_scene::parcels::test_parcel_blank();
        parcel.local_id = record.local_id;
        parcel.name = record.name.clone();
        parcel.description = record.description.clone();
        parcel.owner = uuid(&record.owner_id);
        parcel.group = uuid(&record.group_id);
        parcel.group_owned = record.is_group_owned;
        parcel.flags = record.flags;
        parcel.category = record.category;
        parcel.status = record.status;
        parcel.sale_price = record.sale_price;
        parcel.claim_price = record.claim_price;
        parcel.auth_buyer = uuid(&record.auth_buyer_id);
        parcel.landing_type = record.landing_type;
        parcel.location = record.user_location;
        parcel.look_at = record.user_look_at;
        parcel.music_url = Arc::from(record.music_url.as_str());
        parcel.media_url = record.media_url.clone();
        parcel.media_id = uuid(&record.media_id);
        parcel.media_type = record.media_type.clone();
        parcel.media_description = record.media_description.clone();
        parcel.media_auto_scale = record.media_auto_scale;
        parcel.media_size = [record.media_width, record.media_height];
        parcel.media_loop = record.media_loop;
        parcel.obscure_media = record.obscure_media;
        parcel.obscure_music = record.obscure_music;
        parcel.pass_price = record.pass_price;
        parcel.pass_hours = record.pass_hours;
        parcel.snapshot = uuid(&record.snapshot_id);
        parcel.auction = record.auction_id;
        parcel.other_clean_time = record.other_clean_time;
        parcel.see_avs = record.see_avs;
        parcel.any_av_sounds = record.any_av_sounds;
        parcel.group_av_sounds = record.group_av_sounds;
        parcel.area = record.area;
        parcel.simwide_area = record.simwide_area;
        parcel.aabb_min = self.parcel.aabb_min;
        parcel.aabb_max = self.parcel.aabb_max;
        parcel.claim_date = self.parcel.claim_date;
        parcel
    }

    /// The console the two report legs read: a frame started over the capture's
    /// parcel and holding its map, the capture's region handle installed on it —
    /// which is what makes 2813's fake ID the capture's and not a zero — under the
    /// capture's region name, so 2772's header is the capture's too.
    fn console(&self) -> LandConsole {
        let map = ferroan_scene::parcels::test_parcel_cover_with(self.parcel());
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(map))
                .unwrap_or_else(|error| panic!("the frame starts over the parcel: {error}")),
        );
        frame
            .set_region_handle(self.region_handle)
            .expect("the frame admits the handle")
            .blocking_wait()
            .expect("the frame installs it");
        LandConsole::new(frame, &self.region_name)
    }

    /// The pin's detail text with the two legs Ferroan does not carry cut out,
    /// every other byte the pin's: the eight prim-count rows 2842-2850, which
    /// Q656 (P5.12f) owns, and the Owner cell, which the pin reads from its user
    /// stand-in and Ferroan answers with the owner's id.
    fn expected_detail(&self) -> String {
        let mut expected = String::new();
        for line in self.detail.text.lines() {
            let (key, value) = self.split_row(line);
            if PRIM_ROWS.contains(&key.trim_end()) {
                continue;
            }
            expected.push_str(key);
            expected.push_str(DIVIDER);
            if key.trim_end() == "Owner" {
                expected.push_str(&self.stand_ins.parcel_owner);
            } else {
                expected.push_str(value);
            }
            expected.push('\n');
        }
        expected
    }

    /// The pin's summary text with the two columns Q656 owns cut out: the header
    /// 2772 wrote, then the table's header row and the parcel's row through the
    /// five columns Ferroan prints, laid out with the capture's own widths and
    /// spacing.
    fn expected_summary(&self) -> String {
        let columns: Vec<&Column> = self
            .summary
            .columns
            .iter()
            .filter(|column| !Q656_COLUMNS.contains(&column.name.as_str()))
            .collect();
        let widths: Vec<usize> = columns.iter().map(|column| column.width).collect();
        let header: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        let record = &self.parcel.record;
        let local_id = record.local_id.to_string();
        let area = record.area.to_string();
        let cells: Vec<&str> = vec![
            &record.name,
            &local_id,
            &area,
            // The pin prints the stand-in's answer for the owner (2794-2797);
            // Ferroan prints the owner's id, its fallback.
            &self.stand_ins.parcel_owner,
            &self.parcel.fake_id,
        ];
        let mut expected = format!("{}\n", self.summary.header);
        expected += &table_row(&widths, &header, self.summary.indent, self.summary.spacing);
        expected += &table_row(&widths, &cells, self.summary.indent, self.summary.spacing);
        expected
    }

    /// The column `ConsoleDisplayList.GetFormatString` (86-102) puts every row's
    /// divider at: the longest key its rows hold, left-aligned, then
    /// `DefaultKeyValueDivider` (43). The width is therefore the capture's own and
    /// not a number this file invents.
    fn divider_at(&self) -> usize {
        self.detail
            .text
            .lines()
            .map(|line| line.find(DIVIDER).expect("every row carries the divider"))
            .min()
            .expect("the detail text has rows")
    }

    /// One row of the detail text as the key exactly as the pin padded it, and the
    /// value after the divider.
    fn split_row<'a>(&self, line: &'a str) -> (&'a str, &'a str) {
        let at = self.divider_at();
        (&line[..at], &line[at + DIVIDER.len()..])
    }

    /// One row's value out of the pin's own detail text, by the key 2806-2878
    /// spells.
    fn detail_value(&self, key: &str) -> String {
        for line in self.detail.text.lines() {
            let (row, value) = self.split_row(line);
            if row.trim_end() == key {
                return value.to_owned();
            }
        }
        panic!("the pin's detail text has no {key:?} row");
    }
}

/// `ConsoleDisplayTable.GetFormatString` (105-123) as the capture's own widths and
/// cells lay a row out: `Indent` spaces, then for every column but the first
/// `TableSpacing` spaces before the cell left-aligned to its width. `{i,-width}`
/// does not truncate, so a cell longer than its column takes the room it needs and
/// every column after it starts later.
///
/// The captured text is rebuilt with this on every run of phase 1, so the offsets
/// `expected_summary` reads are the pin's and not this function's idea of them.
///
/// Source/OpenSim.Framework.Console/ConsoleDisplayTable.cs
/// OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
///
/// This is the one function in the file that follows a C# method step by step, and
/// it stays a test helper and not a port: nothing in production reads it, and
/// [notice/q703-land-console.md](../../../notice/q703-land-console.md) records the
/// reproduction beside the revision.
fn table_row(widths: &[usize], cells: &[&str], indent: usize, spacing: usize) -> String {
    let mut row = String::new();
    for _ in 0..indent {
        row.push(' ');
    }
    for (index, (width, cell)) in widths.iter().zip(cells).enumerate() {
        if index > 0 {
            for _ in 0..spacing {
                row.push(' ');
            }
        }
        row.push_str(cell);
        let taken = cell.chars().count().max(*width);
        for _ in cell.chars().count()..taken {
            row.push(' ');
        }
    }
    row.push('\n');
    row
}
