// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework.Console/ConsoleDisplayTable.cs (GetFormatString
//     105-123 and DefaultTableSpacing 43), the one C# method this file follows,
//     which `table_row` reproduces so that a comparison against the capture reads
//     the pin's own table geometry and not this file's idea of it. The rest of the
//     file is Ferroan test code and nothing in production reads `table_row`: it
//     stays a test helper and not a port of the module, which is
//     `crates/ferroan-region/src/land_console.rs`.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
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
//! and that the text which arrives is the text the pin wrote, in full: the
//! seven-column summary and all 44 detail rows, with no substitution anywhere in
//! them. The two answers the pin reads off stand-ins it installed rather than off
//! a region — the owner's resident name through `IUserManagement`
//! (2794-2797, 2825-2828) and the six prim counts 2846-2850 print through
//! `IPrimCounts` — are both reproduced exactly by [`Capture::console`], so both
//! are compared byte for byte against the capture. The second is the one a frame
//! started over a parcel map would otherwise answer at zero for all six, because
//! that tally counts objects and a console test's frame holds none; six zeros
//! cannot tell six fields apart, so phase 2 pairs each served row with the
//! stand-in field it must print and asserts the six numbers are distinct.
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

use ferroan_region::land_console::{
    LandConsole, NameLookup, PrimCountsLookup, register_land_commands,
};
use ferroan_scene::TerrainFrame;
use serde::Deserialize;
use uuid::Uuid;

const USER: &str = "land-console-parcel-test-user";
const PASS: &str = "land-console-parcel-test-pass";
/// `ConsoleDisplayList.DefaultKeyValueDivider` (43), which `GetFormatString`
/// (86-102) puts between every key and its value.
const DIVIDER: &str = " : ";
/// 2842-2850: the eight prim rows in the pin's order, which is also the order
/// `AppendParcelReport` writes them and the order they appear in the capture.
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
/// The six rows 2846-2850 print off `lo.PrimCounts`. The other two — `Max Prims`
/// (2842) and `Simwide Max Prims (owner)` (2843) — are not here: the pin computes
/// those off the land object itself (`LandObject.cs` 437-459 and 463-484) and so
/// does Ferroan, from the parcel's own area and the region's own capacity and
/// bonus, and the two agree without anything standing in.
/// [`Capture::console`] installs the oracle's `IPrimCounts` stand-in over these
/// six, so they answer the capture's own numbers and not the zeros a frame holding
/// no objects would; phase 2 pairs each with the stand-in field it must print.
const COUNTED_ROWS: [&str; 6] = [
    "Owner Prims",
    "Group Prims",
    "Other Prims",
    "Selected Prims",
    "Total Prims",
    "SimWide Prims (owner)",
];
/// The summary's sixth column, `Owner` (2780), and the one cell of the seven
/// 2798-2799 adds that a Ferroan seam answers rather than the parcel.
const OWNER_COLUMN: usize = 5;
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

        // ---- phase 1: the summary leg serves the pin's whole seven-column table
        // over the parcel the frame holds ----
        let served = say_and_read(&client, &base, &id, "land%20show").await;
        assert_eq!(served.matches("<Line ").count(), 1, "{served}");
        let text = served_text(&served);
        assert_eq!(text, capture.summary.text, "the served summary");
        assert_eq!(
            text,
            capture.expected_summary(&capture.parcel.owner_name),
            "the served summary rebuilt from the capture's own columns and cells"
        );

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

        // 2775-2781: all seven columns are served, by the pin's own names, and the
        // served header row is that list laid out with the capture's own widths.
        assert_eq!(
            header,
            [
                "Parcel Name",
                "ID",
                "Area",
                "Starts",
                "Ends",
                "Owner",
                "fakeID"
            ],
            "the capture's columns are not the seven 2775-2781 names"
        );
        // The seven cells are the parcel's own and the stand-in's, so the row the
        // port has to serve is the pin's seven cells and not a re-listing of some of
        // them: the name, the local id and the area off the record, the two bitmap
        // endpoints off the land object, the owner the stand-in answered, and the
        // fake id.
        let record = &capture.parcel.record;
        assert_eq!(cells[0], record.name);
        assert_eq!(cells[1], record.local_id.to_string());
        assert_eq!(cells[2], record.area.to_string());
        assert_eq!(
            cells[3],
            format!(
                "<{}, {}>",
                capture.parcel.start_point[0], capture.parcel.start_point[1]
            )
        );
        assert_eq!(
            cells[4],
            format!(
                "<{}, {}>",
                capture.parcel.end_point[0], capture.parcel.end_point[1]
            )
        );
        assert_eq!(cells[5], capture.parcel.owner_name);
        assert_eq!(cells[6], capture.parcel.fake_id);
        assert_eq!(cells[5], capture.stand_ins.parcel_owner_name);

        // The fake ID is the capture's, which is the installed region handle's
        // witness through the dispatch: a frame that never took one answers a zero
        // uuid here and the comparison above would have failed on this row alone.
        assert!(text.contains(&capture.parcel.fake_id), "{text}");
        // 2794-2797: the owner cell is the resolved name and not an id. The pin's
        // stand-in answers a name for the parcel's owner and so does the seam
        // `Capture::console` installs, which is what makes the comparison above one
        // against the pin's bytes and not against a name this file invented.
        assert_ne!(
            capture.parcel.owner_name, capture.stand_ins.parcel_owner,
            "the capture's owner name is its owner's id, so this proves nothing"
        );
        assert!(text.contains(&capture.parcel.owner_name), "{text}");
        assert!(!text.contains(&capture.stand_ins.parcel_owner), "{text}");

        // ---- phase 2: the detail leg over the id the region does hold ----
        let served = say_and_read(&client, &base, &id, &format!("land%20show%20{local_id}")).await;
        assert_eq!(served.matches("<Line ").count(), 1, "{served}");
        let text = served_text(&served);
        assert_eq!(
            text,
            capture.expected_detail(&capture.parcel.owner_name),
            "the served detail"
        );

        // All 44 rows in the pin's order, every key byte-equal to the capture's at
        // the capture's own width and the divider at the capture's own column, so
        // neither the row count nor the column width is a number this file chose.
        let rows: Vec<&str> = capture.detail.text.lines().collect();
        assert_eq!(rows.len(), 44, "the pin's list holds 44 rows");
        assert_eq!(text.lines().count(), rows.len());
        for (served_row, captured) in text.lines().zip(&rows) {
            assert_eq!(
                capture.split_row(served_row).0,
                capture.split_row(captured).0,
                "the key column is the pin's"
            );
        }
        let longest = rows
            .iter()
            .map(|line| capture.split_row(line).0.trim_end().chars().count())
            .max()
            .expect("the detail text has rows");
        assert_eq!(longest, capture.divider_at());
        assert_eq!(longest, "Simwide Max Prims (owner)".chars().count());

        // 2842-2850: the eight prim rows are served and every one of them is the
        // capture's own byte — the two the region derives from its own parcel and
        // its own capacity and bonus, and the six the oracle's `IPrimCounts`
        // stand-in answers through the seam `Capture::console` installs.
        for prim in PRIM_ROWS {
            assert!(
                text.lines()
                    .any(|line| capture.split_row(line).0.trim_end() == prim),
                "{prim} is 2842-2850's and the port did not serve it"
            );
            assert_eq!(
                served_value(&capture, &text, prim),
                capture.detail_value(prim),
                "{prim} is the pin's own cell and stands in for nothing"
            );
        }
        // The six counted rows 2846-2850 and the stand-in field each one prints, in
        // the pin's order. The served cell has travelled the whole path this file is
        // about — the frame's answer, the handler, the console's scrollback and the
        // HTTP body — so a builder reading one count where the pin reads another
        // fails here and on the byte comparison above.
        let stand_in = &capture.stand_ins.prim_counts;
        let counted: [(&str, i32); 6] = [
            ("Owner Prims", stand_in.owner),
            ("Group Prims", stand_in.group),
            ("Other Prims", stand_in.others),
            ("Selected Prims", stand_in.selected),
            ("Total Prims", stand_in.total),
            ("SimWide Prims (owner)", stand_in.simulator),
        ];
        // The stand-in's six numbers are pairwise distinct — the property six zeros
        // did not have — and the six row names are `COUNTED_ROWS`' own, so none of
        // them is missing from the table or written twice.
        let numbers: Vec<i32> = counted.iter().map(|(_, number)| *number).collect();
        let mut distinct = numbers.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(
            distinct.len(),
            numbers.len(),
            "the stand-in's six numbers are pairwise distinct: {numbers:?}"
        );
        assert_eq!(
            counted.iter().map(|(row, _)| *row).collect::<Vec<_>>(),
            COUNTED_ROWS.to_vec(),
            "the six counted rows are the pin's, in the pin's order"
        );
        for (row, number) in counted {
            let served = number.to_string();
            assert_eq!(served_value(&capture, &text, row), served, "{row}");
            assert_eq!(
                capture.detail_value(row),
                served,
                "{row} is the pin's own cell and the stand-in's"
            );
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
        // The Owner row 2825-2828 reads from the pin's user stand-in, which the seam
        // `Capture::console` installs reproduces exactly, so the cell is the pin's
        // and the owner's raw id appears nowhere in the report.
        assert_eq!(
            served_value(&capture, &text, "Owner"),
            capture.parcel.owner_name
        );
        assert!(!text.contains(&capture.stand_ins.parcel_owner), "{text}");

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
            capture.expected_detail(&capture.parcel.owner_name),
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
    /// 2794-2797 and 2825-2828 read the owner's name through this.
    parcel_owner: String,
    /// The name the oracle's `IUserManagement` answers for `parcel_owner`, and what
    /// the Owner cell of both reports carries.
    parcel_owner_name: String,
    /// What that same stand-in answers for every other uuid. It is not a miss: the
    /// oracle's stand-in has no leg where a name is absent, so no capture witnesses
    /// `UnknownUMM2` and `crates/ferroan-region/src/land_console.rs`'s
    /// `the_owner_cell_answers_the_pins_miss_text_with_no_user_management_seam`
    /// drives that leg against the pin's own line instead.
    absent_resident: String,
    /// The six numbers 2846-2850 print, from the oracle's `IPrimCounts` stand-in.
    /// [`Capture::prim_stand_in`] answers them for any parcel and
    /// [`LandConsole::with_prim_counts`] installs them, so the six served rows are
    /// the capture's own bytes and not the zeros a frame holding no objects would
    /// answer; phase 2 pairs each with the field below it must print.
    prim_counts: CountedPrims,
}

/// `IPrimCounts`' six numbers, the ones 2846-2850 print. The oracle's stand-in
/// answers the same six for every parcel — its `IPrimCountModule` proxy returns one
/// `PrimCounts()` for any single-argument `GetPrimCounts`
/// (`tools/god-land-oracle/Program.cs` 845-846, 1107-1116) — and phase 2 asserts
/// the six are pairwise distinct, which is what makes the six rows six fields.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CountedPrims {
    owner: i32,
    group: i32,
    others: i32,
    selected: i32,
    total: i32,
    simulator: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ParcelCapture {
    record: Record,
    fake_id: String,
    claim_date: i32,
    /// `lo.StartPoint` and `lo.EndPoint` (`LandObject.cs` 147-159), the two cells
    /// 2778-2779 print. The oracle's parcel covers the whole region, so these are
    /// `<0, 0>` and `<256, 256>` — the pair a whole-region parcel's first cell
    /// (0, 0) and last cell (63, 63) give at `Constants.LandUnit`.
    start_point: [f32; 2],
    end_point: [f32; 2],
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
    /// capture's region name, so 2772's header is the capture's too, and both of the
    /// oracle's stand-ins installed as seams.
    ///
    /// [`Self::owner_stand_in`] and [`Self::prim_stand_in`] reproduce them exactly,
    /// and that is what lets the Owner cell and the six counted rows 2846-2850 be
    /// compared byte for byte against the capture instead of against a name or a
    /// number this file invented.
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
            .with_owner_names(Some(self.owner_stand_in()))
            .with_prim_counts(Some(self.prim_stand_in()))
    }

    /// The oracle's `IUserManagement` stand-in
    /// (`tools/god-land-oracle/Program.cs` 839-846): `ParcelOwnerName` for the
    /// parcel's owner and `AbsentResident` for every other uuid, so it has no leg
    /// where a name is absent and no capture witnesses `UnknownUMM2`.
    fn owner_stand_in(&self) -> NameLookup {
        let owner = uuid(&self.stand_ins.parcel_owner);
        let named = self.stand_ins.parcel_owner_name.clone();
        let unnamed = self.stand_ins.absent_resident.clone();
        Arc::new(move |id| {
            Some(if id == owner {
                named.clone()
            } else {
                unnamed.clone()
            })
        })
    }

    /// The oracle's `IPrimCounts` stand-in
    /// (`tools/god-land-oracle/Program.cs` 845-846 and 1107-1116): the same six
    /// numbers for any parcel, because its module proxy answers one `PrimCounts()`
    /// for every single-argument `GetPrimCounts` and that proxy reads its six
    /// constants whatever it is asked. [`LandConsole::with_prim_counts`] is the door
    /// it goes in through, and the frame's own tally — which counts objects and so
    /// answers zero for a map holding none — is what it stands in for.
    fn prim_stand_in(&self) -> PrimCountsLookup {
        let counts = self.stand_ins.prim_counts;
        Arc::new(move |_| ferroan_scene::parcels::PrimCounts {
            owner: counts.owner,
            group: counts.group,
            others: counts.others,
            selected: counts.selected,
            total: counts.total,
            simulator: counts.simulator,
        })
    }

    /// The pin's detail text as this file's region answers it: every one of its 44
    /// rows, with the Owner row replaced and no others.
    ///
    /// The Owner row takes `owner`, which is the stand-in's answer for the capture's
    /// own parcel. Every other row — the six counted rows 2846-2850 included — is the
    /// capture's own byte for byte: [`Self::console`] installs the oracle's
    /// `IPrimCounts` stand-in, so the region answers the same six numbers the pin's
    /// stand-in answered and nothing stands in for them. A console built without that
    /// seam reads the frame's tally and answers zeros for all six, which is why the
    /// stand-in is a fixture and not an assumption about what the region happens to
    /// count.
    ///
    /// So are the two capacity rows 2842-2843, which the region derives from its own
    /// parcel and its own `ObjectCapacity` and `ObjectBonus`, and the other 36 rows,
    /// which the parcel record carries.
    fn expected_detail(&self, owner: &str) -> String {
        let mut expected = String::new();
        for line in self.detail.text.lines() {
            let (key, value) = self.split_row(line);
            // The key exactly as the pin padded it, so the expected text carries the
            // capture's own column width and not a width this file would have to
            // invent.
            let trimmed = key.trim_end();
            expected.push_str(key);
            expected.push_str(DIVIDER);
            if trimmed == "Owner" {
                expected.push_str(owner);
            } else {
                expected.push_str(value);
            }
            expected.push('\n');
        }
        expected
    }

    /// The pin's summary text as this file's region answers it: the header 2772
    /// wrote, then the table's header row and the parcel's row through all seven
    /// columns, laid out with the capture's own widths, indent and spacing and
    /// filled with the capture's own cells. `owner` replaces the sixth, which is the
    /// one cell a Ferroan seam answers; the other six — the name, the local id, the
    /// area, the two bitmap endpoints and the fake id — are the capture's and are
    /// compared as they stand.
    fn expected_summary(&self, owner: &str) -> String {
        let widths: Vec<usize> = self
            .summary
            .columns
            .iter()
            .map(|column| column.width)
            .collect();
        let header: Vec<&str> = self
            .summary
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect();
        let mut cells: Vec<String> = self.summary.cells.clone();
        cells[OWNER_COLUMN] = owner.to_owned();
        let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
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
/// it stays a test helper and not a port: nothing in production reads it. This
/// file's header names the source and the revision, and
/// [notice/q703-land-console.md](../../../notice/q703-land-console.md) records the
/// reproduction beside them.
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
