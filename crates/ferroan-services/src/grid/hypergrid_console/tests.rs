// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The hypergrid linker's console commands' tests (Q37a2b).
//!
//! # What these witness and what they do not
//!
//! The store-driven tests below drive [`HypergridConsole`] over a `RegionStore`
//! double and assert the lines each handler writes. They are **not** the
//! comparison against the C# console: that is `fixtures/grid/linker.json`, which
//! the pin's own handlers write through a capturing console, and
//! `tests/grid_linker_console.rs` replays it. What these carry is the behaviour
//! no recording can reach — the refusals a live grid's gatekeeper never answers,
//! the two links of one name, the first-row-only unlink, the link file's
//! structure and its bounds — and the shape of the `show hyperlinks` rows, which
//! the fixture records once.
//!
//! The sender answers nothing. Every test here that reaches a `link_region` call
//! does so to watch the *failure* line, and the failure is the transport one the
//! pin's own connector answers for a grid that does not answer; a successful
//! link needs a recorded reply and belongs to the replay, not to this module.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ferroan_config::Config;
use uuid::Uuid;

use super::super::gatekeeper_connector::{ConnectorFuture, GatekeeperSender, SendFailure};
use super::super::hypergrid_linker::HypergridLinker;
use super::*;
use crate::grid::HYPERLINK_FLAGS;
use crate::regions::{RegionData, RegionFlag, RegionFuture, RegionStore};

/// `Constants.RegionSize`, the size a planted row carries.
const REGION_SIZE: i32 = 256;

/// A `RegionStore` double holding its rows to itself.
///
/// `get_by_name` matches the whole escaped pattern case-insensitively, which is
/// what `TryUnlinkRegion`'s search is: `Util.EscapeForLike` with no wildcard
/// around it (423), so MySQL's `like` narrows to one name and the pin reads only
/// `regions[0]`. Rows stay in the order they were planted, which is what the
/// first-row test needs; the pin's order is the provider's — MySQL's
/// `order by regionName`, the Null provider's dictionary order — and no double
/// here can be that order for every name.
#[derive(Default)]
struct ConsoleStore(Mutex<Vec<Arc<RegionData>>>);

impl ConsoleStore {
    /// Plant a row carrying `flags`, for the hyperlink and non-hyperlink cases.
    fn plant(&self, id: Uuid, x: i32, y: i32, name: &str, flags: i32) {
        self.push(RegionData::new(
            id,
            Uuid::nil(),
            name.to_owned(),
            x,
            y,
            REGION_SIZE,
            REGION_SIZE,
            BTreeMap::from([("flags".to_owned(), Some(flags.to_string()))]),
        ));
    }

    fn push(&self, row: RegionData) {
        self.0.lock().expect("the rows").push(Arc::new(row));
    }

    fn rows(&self) -> Vec<Arc<RegionData>> {
        self.0.lock().expect("the rows").clone()
    }
}

impl RegionStore for ConsoleStore {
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
        let found: Vec<Arc<RegionData>> = self
            .0
            .lock()
            .expect("the rows")
            .iter()
            .filter(|row| row.region_name().eq_ignore_ascii_case(pattern))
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
        _pos_x: i32,
        _pos_y: i32,
        _scope: Uuid,
    ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
        Box::pin(async { Ok(None) })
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
        let mut rows = self.0.lock().expect("the rows");
        if let Some(at) = rows.iter().position(|held| held.region_id() == region_id) {
            rows.remove(at);
        }
        Box::pin(async { Ok(true) })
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

/// A sender that answers nothing, for the commands that never post.
struct Silent;

impl GatekeeperSender for Silent {
    fn send<'a>(
        &'a self,
        _url: &'a str,
        _body: &'a [u8],
    ) -> ConnectorFuture<'a, Result<Vec<u8>, SendFailure>> {
        Box::pin(async { Err(SendFailure::Transport) })
    }
}

/// One console over an empty store, and the store itself so a test can plant
/// rows and read what a command left.
fn rig() -> (HypergridConsole<ConsoleStore>, Arc<ConsoleStore>) {
    rig_with(&[])
}

/// One console over a store planted with `(name, flags)` rows.
fn rig_with(rows: &[(&str, i32)]) -> (HypergridConsole<ConsoleStore>, Arc<ConsoleStore>) {
    rig_at(rows, Duration::from_secs(LINKFILE_SECONDS))
}

/// `rig_with` over a link file deadline of the caller's own.
///
/// The production allowance is [`LINKFILE_SECONDS`], and every test but the one
/// that expires the deadline uses it. That one drives a real connection to a real
/// server that never answers, and a second of it is a wait this suite can afford
/// where ten would not be; the bound, its id and its readout are the same at any
/// figure.
fn rig_at(
    rows: &[(&str, i32)],
    deadline: Duration,
) -> (HypergridConsole<ConsoleStore>, Arc<ConsoleStore>) {
    let config = Config::parse(
        "[GridService]\nHypergridLinker = true\n\
         [Hypergrid]\nGatekeeperURI = http://127.0.0.1:9/\n",
    )
    .expect("the config parses");
    let store = Arc::new(ConsoleStore::default());
    for (index, (name, flags)) in rows.iter().enumerate() {
        store.plant(
            Uuid::from_u128(u128::from(index as u32) + 1),
            0,
            0,
            name,
            *flags,
        );
    }
    let sender: Arc<dyn GatekeeperSender> = Arc::new(Silent);
    let linker = HypergridLinker::<ConsoleStore>::open(&config, Arc::clone(&store), sender)
        .expect("the gate is open and the config names a gatekeeper")
        .expect("the linker was built");
    let console = HypergridConsole::with_deadline(Arc::new(linker), Arc::clone(&store), deadline);
    (console, store)
}

/// Write one link file into a directory of this test's own and answer its path.
///
/// A unique name per call, because `cargo test` runs the tests of one binary in
/// threads and two of them writing the same path would race.
fn link_file(name: &str, body: &str) -> String {
    let mut path = std::env::temp_dir();
    path.push(format!("ferroan-q37a2b-{}-{name}.xml", std::process::id()));
    std::fs::write(&path, body.as_bytes()).expect("the link file writes");
    path.to_string_lossy().into_owned()
}

/// One `<Section>` of a link file, as the pin's seven keys spell it.
fn section(name: &str, host: &str, port: u32, xloc: i64, yloc: i64) -> String {
    format!(
        "<Section Name=\"{name}\"><Key Name=\"xloc\" Value=\"{xloc}\"/>\
         <Key Name=\"yloc\" Value=\"{yloc}\"/>\
         <Key Name=\"externalPort\" Value=\"{port}\"/>\
         <Key Name=\"externalHostName\" Value=\"{host}\"/></Section>"
    )
}

fn document(sections: &str) -> String {
    format!("<Nini>{sections}</Nini>")
}

// # The four usage and refusal lines

#[test]
fn link_region_without_a_word_answers_the_pins_four_usage_lines() {
    // 600–611: `cmdparams.Length < 3` and neither one nor two, so a bare
    // `link-region` reaches `LinkRegionCmdUsage` (779–785). The four lines are
    // the pin's own text and not a Ferroan summary of it.
    assert_eq!(
        link_region_usage(),
        vec![
            "Usage: link-region <Xloc> <Yloc> <ServerURI> [<RemoteRegionName>]",
            "Usage (deprecated): link-region <Xloc> <Yloc> <HostName>:<HttpPort>[:<RemoteRegionName>]",
            "Usage (deprecated): link-region <Xloc> <Yloc> <HostName> <HttpPort> [<LocalName>]",
            "Usage: link-region <URI_of_xml> [<exclude>]",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<String>>()
    );
}

#[tokio::test]
async fn a_bare_link_region_answers_the_usage_lines() {
    let (console, _store) = rig();
    assert_eq!(
        console.run(Command::LinkRegion, &[]).await,
        link_region_usage()
    );
}

#[tokio::test]
async fn unlink_region_without_a_name_answers_the_usage_line() {
    // 680–683: `UnlinkRegionCmdUsage` (787–790), one line.
    let (console, _store) = rig();
    assert_eq!(
        console.run(Command::UnlinkRegion, &[]).await,
        vec!["Usage: unlink-region <LocalName>".to_owned()]
    );
}

// # show hyperlinks

#[tokio::test]
async fn show_hyperlinks_answers_no_hyperlinks_over_an_empty_store() {
    // 524–527: `GetHyperlinks` answers null or an empty list and the handler
    // writes one line.
    let (console, _store) = rig();
    assert_eq!(
        console.run(Command::ShowHyperlinks, &[]).await,
        vec!["No hyperlinks".to_owned()]
    );
}

#[tokio::test]
async fn show_hyperlinks_writes_the_header_and_one_line_per_row() {
    // 530–543: three header lines and then one `Output` per row, each
    // `"{name}\n{location:<32} {id}\n"` with the location `posX,posY
    // (cellX,cellY)`. The trailing newline is the pin's own and the console adds
    // another, so the recorded line carries both.
    let (console, _store) = rig_with(&[("LinkedOne", HYPERLINK_FLAGS)]);
    let out = console.run(Command::ShowHyperlinks, &[]).await;
    assert_eq!(out.len(), 4, "{out:?}");
    assert_eq!(out[0], "Region Name");
    assert_eq!(
        out[1], "Location                         Region UUID",
        "the header's two columns are 32 and 36 apart"
    );
    assert_eq!(out[2], "-".repeat(72));
    // `pos_x` and `pos_y` are 0, so the cells are `0 >> 8` of them.
    assert!(out[3].starts_with("LinkedOne\n0,0 (0,0)"), "{:?}", out[3]);
    assert!(out[3].ends_with('\n'), "{:?}", out[3]);
}

#[tokio::test]
async fn show_hyperlinks_pads_the_location_to_thirty_two() {
    // `{2,-32}` pads on the right, so a short location leaves the UUID column
    // at the same offset for every row.
    let (console, store) = rig();
    store.plant(Uuid::from_u128(7), 512, 768, "Padded", HYPERLINK_FLAGS);
    let out = console.run(Command::ShowHyperlinks, &[]).await;
    let row = out.last().expect("a row");
    let (name, rest) = row.split_once('\n').expect("the name line");
    assert_eq!(name, "Padded");
    // `{2,-32}` pads on the right, then one space, then the id, then the pin's
    // own trailing newline. The location carries a space of its own, so the
    // columns are cut at 32 and not split on whitespace.
    assert_eq!(&rest[..32], &format!("{:<32}", "512,768 (2,3)"));
    assert_eq!(&rest[32..33], " ");
    assert_eq!(&rest[33..], "00000000-0000-0000-0000-000000000007\n");
}

// # unlink-region

#[tokio::test]
async fn unlink_region_removes_the_row_and_answers() {
    // 685–688: `TryUnlinkRegion` answers true and the console writes
    // `"Successfully unlinked " + region`; 502–505 is the `Delete`.
    let (console, store) = rig_with(&[("LinkedOne", HYPERLINK_FLAGS)]);
    let id = store.rows()[0].region_id();
    assert_eq!(
        console.run(Command::UnlinkRegion, &["LinkedOne"]).await,
        vec!["Successfully unlinked LinkedOne".to_owned()]
    );
    assert!(store.rows().is_empty(), "the row went");
    let _ = id;
}

#[tokio::test]
async fn unlink_region_joins_the_words_it_was_given() {
    // 684: `string.Join(" ", cmdparams)`, so a name the console split on
    // whitespace comes back as one string with single spaces.
    let (console, store) = rig_with(&[("Two Words", HYPERLINK_FLAGS)]);
    assert_eq!(
        console.run(Command::UnlinkRegion, &["Two", "Words"]).await,
        vec!["Successfully unlinked Two Words".to_owned()]
    );
    assert!(store.rows().is_empty());
}

#[tokio::test]
async fn unlink_region_reads_only_the_first_row() {
    // TB466, and the one the brief names: `TryUnlinkRegion` (418–445) reads
    // `regions[0]` and nothing else, so a row that matches the name and is not a
    // hyperlink answers "region not found" even where a hyperlink of that name
    // stands further down the list. The pin's bug is reproduced, not fixed.
    let (console, _store) = rig_with(&[
        ("TwinName", RegionFlag::DefaultRegion.as_bits()),
        ("TwinName", HYPERLINK_FLAGS),
    ]);
    assert_eq!(
        console.run(Command::UnlinkRegion, &["TwinName"]).await,
        vec!["Unable to unlink TwinName, region not found.".to_owned()]
    );
}

#[tokio::test]
async fn unlink_region_answers_not_found_for_a_name_no_row_carries() {
    // 438–443: the log line is the pin's and the console's own text is the
    // caller's.
    let (console, _store) = rig_with(&[("LinkedOne", HYPERLINK_FLAGS)]);
    assert_eq!(
        console.run(Command::UnlinkRegion, &["Absent"]).await,
        vec!["Unable to unlink Absent, region not found.".to_owned()]
    );
}

#[tokio::test]
async fn unlink_region_answers_nothing_when_the_flags_cell_is_not_a_number() {
    // 426: `Convert.ToInt32(regions[0].Data["flags"])` throws out of the method,
    // the dispatcher has no catch, and nothing has been written when it does.
    let (console, store) = rig();
    store.push(RegionData::new(
        Uuid::from_u128(11),
        Uuid::nil(),
        "BadFlags".to_owned(),
        0,
        0,
        REGION_SIZE,
        REGION_SIZE,
        BTreeMap::from([("flags".to_owned(), Some("not-a-number".to_owned()))]),
    ));
    assert_eq!(
        console.run(Command::UnlinkRegion, &["BadFlags"]).await,
        Vec::<String>::new(),
        "the throw leaves the handler with nothing written"
    );
    assert_eq!(store.rows().len(), 1, "the row is left where it stood");
}

#[tokio::test]
async fn unlink_region_treats_a_null_flags_cell_as_not_a_hyperlink() {
    // A cell that is null is not the cell above: `Convert.ToInt32((string)null)`
    // answers 0 rather than throwing, so the row is read, carries no hyperlink
    // bit, and the console writes the not-found line.
    let (console, store) = rig();
    store.push(RegionData::new(
        Uuid::from_u128(12),
        Uuid::nil(),
        "NoFlags".to_owned(),
        0,
        0,
        REGION_SIZE,
        REGION_SIZE,
        BTreeMap::from([("flags".to_owned(), None)]),
    ));
    assert_eq!(
        console.run(Command::UnlinkRegion, &["NoFlags"]).await,
        vec!["Unable to unlink NoFlags, region not found.".to_owned()]
    );
}

// # link-mapping

#[tokio::test]
async fn link_mapping_answers_no_line_for_any_word_count() {
    // 582–599: neither arm of the `try` writes to the console, and a count other
    // than two leaves the three statics as they were.
    let (console, _store) = rig();
    for args in [&[][..], &["300"][..], &["300", "400", "500"][..]] {
        assert!(
            console.run(Command::LinkMapping, args).await.is_empty(),
            "{args:?} wrote a line"
        );
    }
}

#[tokio::test]
async fn link_mapping_moves_the_coordinate_a_later_link_file_uses() {
    // 755–759: a section's cell coordinate becomes `cell % 100 + mapping`, so
    // with the mapping at (300, 400) a section at cell (5, 6) links at (305,
    // 406) and its `real-xloc`/`real-yloc` of (0, 0) takes the first arm of the
    // rule at 761 and links at all.
    let (console, _store) = rig();
    assert!(
        console
            .run(Command::LinkMapping, &["300", "400"])
            .await
            .is_empty()
    );
    let path = link_file(
        "mapping",
        &document(&section("Mapped", "mapped.example", 8002, 5, 6)),
    );
    let out = console.run(Command::LinkRegion, &[path.as_str()]).await;
    // The sender answers nothing, so the connector writes its contact failure in
    // and 773 writes the one line the file's path writes. The text is the pin's
    // own, carried by `CONTACT_FAILED_LINK`.
    assert_eq!(
        out,
        vec!["Unable to link mapped.example: Error contacting remote server".to_owned()]
    );
}

#[tokio::test]
async fn a_pair_that_refuses_resets_the_mapping_and_disables_it() {
    // 592–597: the `catch` sets both statics to 0 and `m_enableAutoMapping` to
    // false, so a later file's sections link at their own cell coordinates.
    let (console, _store) = rig();
    console.run(Command::LinkMapping, &["300", "400"]).await;
    console.run(Command::LinkMapping, &["nope", "400"]).await;
    let path = link_file(
        "reset",
        &document(&section("Reset", "reset.example", 8002, 5, 6)),
    );
    let out = console.run(Command::LinkRegion, &[path.as_str()]).await;
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(
        out[0].starts_with("Unable to link reset.example:"),
        "{out:?}"
    );
}

// # The link file's structure

#[test]
fn a_good_document_reads_its_sections_in_order() {
    let text = document(&format!(
        "{}{}",
        section("First", "first.example", 8002, 1, 2),
        section("Second", "second.example", 8003, 3, 4)
    ));
    let sections = parse_link_file(text.as_bytes()).expect("the document reads");
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].name, "First");
    assert_eq!(sections[0].keys.get("xloc").map(String::as_str), Some("1"));
    assert_eq!(sections[1].name, "Second");
    assert_eq!(
        sections[1].keys.get("externalHostName").map(String::as_str),
        Some("second.example")
    );
}

#[test]
fn a_document_type_declaration_is_refused() {
    // 697: `XmlReader.Create`'s default `DtdProcessing.Prohibit`. The library
    // reader's own documents carry one and load, because the library service
    // hands `XmlConfigSource` a path; the two readers differ on exactly this.
    let refused = parse_link_file(
        b"<?xml version=\"1.0\"?><!DOCTYPE Nini><Nini><Section Name=\"S\"/></Nini>",
    )
    .expect_err("the declaration is prohibited");
    assert!(
        matches!(refused, LinkFileError::DocumentType),
        "{refused:?}"
    );
}

#[test]
fn a_declaration_inside_a_comment_is_not_a_declaration() {
    // `has_document_type` skips a comment, so a document that mentions the
    // keyword inside one still reads.
    let text = b"<!-- <!DOCTYPE Nini> --><Nini><Section Name=\"S\"><Key Name=\"k\" Value=\"v\"/></Section></Nini>";
    let sections = parse_link_file(text).expect("the comment is not a declaration");
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].keys.get("k").map(String::as_str), Some("v"));
}

#[test]
fn a_declaration_written_straight_after_a_comment_is_refused() {
    // The scan resumes past the terminator it matched. Resuming past the
    // *opening* tag's length instead lands on the declaration's own `<` plus
    // one, so a `<!DOCTYPE` written straight after a comment is never seen and
    // a document the pin refuses at 697 reads.
    let text = b"<!-- c --><!DOCTYPE Nini><Nini><Section Name=\"S\"/></Nini>";
    let refused = parse_link_file(text).expect_err("the declaration is prohibited");
    assert!(
        matches!(refused, LinkFileError::DocumentType),
        "{refused:?}"
    );
}

#[test]
fn a_declaration_written_straight_after_a_cdata_section_is_refused() {
    // The same overshoot is six bytes here, `<![CDATA[` against `]]>`, and it
    // swallows the whole declaration.
    let text = b"<![CDATA[x]]><!DOCTYPE Nini><Nini><Section Name=\"S\"/></Nini>";
    let refused = parse_link_file(text).expect_err("the declaration is prohibited");
    assert!(
        matches!(refused, LinkFileError::DocumentType),
        "{refused:?}"
    );
}

#[test]
fn a_multibyte_character_after_a_comment_does_not_break_the_scan() {
    // One byte past a comment's end is the second byte of `ü`, and the
    // `text[index..]` the scan makes on the way round panics on a link file the
    // operator typed, which is outside input. The scan is what this witnesses;
    // `parse_link_file` reaches it before it reaches the reader.
    let text = "<!-- c -->ü<Nini><Section Name=\"S\"/></Nini>";
    assert!(!has_document_type(text), "the comment holds no declaration");
    // A CDATA section's resume point lands six bytes past its own end, inside
    // whatever follows, and the same character after it is the same panic.
    let cdata = "<![CDATA[x]]>ü<Nini><Section Name=\"S\"/></Nini>";
    assert!(
        !has_document_type(cdata),
        "the section holds no declaration"
    );
}

#[test]
fn a_foreign_root_is_refused() {
    // `foreign-root` in `fixtures/nini/round.txt`: "Did not find Nini XML root
    // node".
    assert!(matches!(
        parse_link_file(b"<Configuration><Section Name=\"S\"/></Configuration>")
            .expect_err("the root is not Nini"),
        LinkFileError::Malformed
    ));
}

#[test]
fn a_section_without_a_name_is_refused() {
    // `section-no-name` answers the pin's `NullReferenceException` past the
    // catch, which the shared reader refuses the whole document for.
    assert!(matches!(
        parse_link_file(b"<Nini><Section><Key Name=\"k\" Value=\"v\"/></Section></Nini>")
            .expect_err("the section carries no name"),
        LinkFileError::Malformed
    ));
}

#[test]
fn a_repeated_key_stops_the_file() {
    // Nini's dictionary `Add` on a key it already holds
    // (`duplicate-keys`: "Item has already been added"), which
    // `LoadXmlLinkFile`'s single `catch` logs and the file stops.
    let text = b"<Nini><Section Name=\"S\"><Key Name=\"xloc\" Value=\"1\"/><Key Name=\"xloc\" Value=\"2\"/></Section></Nini>";
    assert!(matches!(
        parse_link_file(text).expect_err("the key repeats"),
        LinkFileError::Malformed
    ));
}

#[test]
fn a_missing_value_is_refused() {
    // `key-no-value` answers the pin's `NullReferenceException`.
    assert!(matches!(
        parse_link_file(b"<Nini><Section Name=\"S\"><Key Name=\"xloc\"/></Section></Nini>")
            .expect_err("the key carries no value"),
        LinkFileError::Malformed
    ));
}

#[test]
fn a_nested_section_is_ignored_and_its_keys_do_not_reach_the_outer_one() {
    // `nested-sections` reads `[Outer] (no keys)` and `key-after-nested` reads
    // `[O] b = 2`: the walker validates the nested element and reads nothing
    // from it.
    let text = b"<Nini><Section Name=\"O\"><Section Name=\"X\"><Key Name=\"b\" Value=\"2\"/></Section><Key Name=\"b\" Value=\"3\"/></Section></Nini>";
    let sections = parse_link_file(text).expect("the document reads");
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].name, "O");
    assert_eq!(sections[0].keys.get("b").map(String::as_str), Some("3"));
}

#[test]
fn a_self_closing_section_contributes_an_empty_one() {
    // `self-closing` reads `[T] (no keys)`.
    let text = b"<Nini><Section Name=\"S\"><Key Name=\"xloc\" Value=\"1\"/></Section><Section Name=\"T\"/></Nini>";
    let sections = parse_link_file(text).expect("the document reads");
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[1].name, "T");
    assert!(sections[1].keys.is_empty());
}

#[test]
fn a_repeated_section_name_keeps_the_first() {
    // Nini adds a config before it reads its keys, so a repeat merges into the
    // first object and the later section's keys land on the discarded one
    // (`fix3-dup-section`).
    let text = b"<Nini><Section Name=\"S\"><Key Name=\"xloc\" Value=\"1\"/></Section><Section Name=\"S\"><Key Name=\"xloc\" Value=\"2\"/></Section></Nini>";
    let sections = parse_link_file(text).expect("the document reads");
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].keys.get("xloc").map(String::as_str), Some("1"));
}

#[test]
fn the_five_predefined_references_resolve_in_a_key_value() {
    // `predef-in-attr` in `fixtures/nini/round.txt` reads `<>&'"`. With the
    // declaration prohibited those five are the only references that resolve, so
    // a link file can carry a host name with an ampersand and nothing else.
    let text = b"<Nini><Section Name=\"S\"><Key Name=\"externalHostName\" Value=\"a&amp;b&lt;c&gt;d&quot;e&apos;f\"/></Section></Nini>";
    let sections = parse_link_file(text).expect("the document reads");
    assert_eq!(
        sections[0].keys.get("externalHostName").map(String::as_str),
        Some("a&b<c>d\"e'f")
    );
}

#[test]
fn an_undeclared_entity_stops_the_file() {
    // `undefined-entity-attr`: "Reference to undeclared entity 'foo'". With the
    // declaration prohibited there is no way to declare one.
    assert!(matches!(
        parse_link_file(
            b"<Nini><Section Name=\"S\"><Key Name=\"k\" Value=\"&foo;\"/></Section></Nini>"
        )
        .expect_err("the entity is undeclared"),
        LinkFileError::Malformed
    ));
}

#[test]
fn a_numeric_reference_resolves() {
    // `numref-attr` reads `2A` from `&#x32;&#x41;`.
    let text = b"<Nini><Section Name=\"S\"><Key Name=\"externalHostName\" Value=\"&#x32;&#x41;\"/></Section></Nini>";
    let sections = parse_link_file(text).expect("the document reads");
    assert_eq!(
        sections[0].keys.get("externalHostName").map(String::as_str),
        Some("2A")
    );
}

#[test]
fn a_lone_surrogate_reference_contributes_replacement_character() {
    // `numref-surrogate` loads at the pin and carries the code unit itself into
    // the host name; a Rust `String` cannot, so the shared walker contributes
    // U+FFFD instead. The file still loads and still links, which is the one
    // place a link file's text can differ from the pin's — docs/found/Q400.md
    // records the divergence and this records that a link file inherits it.
    let text = b"<Nini><Section Name=\"S\"><Key Name=\"externalHostName\" Value=\"a&#xD800;b\"/></Section></Nini>";
    let sections = parse_link_file(text).expect("the document reads");
    assert_eq!(
        sections[0].keys.get("externalHostName").map(String::as_str),
        Some("a\u{FFFD}b")
    );
}

#[test]
fn a_high_low_pair_becomes_two_replacement_characters() {
    // The open half of the same divergence: `numref-huge` carries U+DC00 U+DC00
    // and an adjacent high/low pair is one scalar outside the BMP at the pin and
    // two U+FFFD here.
    let text =
        b"<Nini><Section Name=\"S\"><Key Name=\"k\" Value=\"&#xD800;&#xDC00;\"/></Section></Nini>";
    let sections = parse_link_file(text).expect("the document reads");
    assert_eq!(
        sections[0].keys.get("k").map(String::as_str),
        Some("\u{FFFD}\u{FFFD}")
    );
}

#[test]
fn a_utf16_document_with_a_byte_order_mark_reads() {
    // `utf16le-no-bom-nodecl` and its BOM-bearing neighbours load at the pin;
    // the encoding registry the shared decoder carries is what decides it.
    let mut bytes = vec![0xff, 0xfe];
    for unit in "<Nini><Section Name=\"S\"/></Nini>".encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let sections = parse_link_file(&bytes).expect("the document reads");
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].name, "S");
}

#[test]
fn an_unsupported_declared_encoding_is_refused() {
    // `decl-cp1252-ascii`: "System does not support 'windows-1252' encoding".
    let text =
        b"<?xml version=\"1.0\" encoding=\"windows-1252\"?><Nini><Section Name=\"S\"/></Nini>";
    assert!(matches!(
        parse_link_file(text).expect_err("the registry does not carry it"),
        LinkFileError::Malformed
    ));
}

// # The exclude list

#[test]
fn an_excludelist_is_lower_cased_stripped_and_split_on_semicolons() {
    // 701–711: `ToLower()`, `Remove(0, 12)`, `Split(';')`.
    assert_eq!(
        exclude_sections("excludelist:Alpha;BETA"),
        Some(vec!["alpha".to_owned(), "beta".to_owned()])
    );
    assert_eq!(
        exclude_sections("EXCLUDELIST:alpha"),
        Some(vec!["alpha".to_owned()])
    );
    assert_eq!(exclude_sections("excludelist:"), Some(vec![String::new()]));
    assert_eq!(exclude_sections("other"), None);
    assert_eq!(exclude_sections(""), None);
}

#[tokio::test]
async fn an_excluded_section_is_skipped_and_the_file_goes_on() {
    // 716–730: the skip continues the loop, so the section after an excluded one
    // still links.
    let (console, _store) = rig();
    let text = document(&format!(
        "{}{}",
        section("Skipped", "skipped.example", 8002, 1, 2),
        section("Kept", "kept.example", 8003, 3, 4)
    ));
    let path = link_file("exclude", &text);
    let out = console
        .run(Command::LinkRegion, &[path.as_str(), "excludelist:skipped"])
        .await;
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(
        out[0].starts_with("Unable to link kept.example:"),
        "{out:?}"
    );
}

// # The real-xloc rule

#[tokio::test]
async fn a_section_far_from_the_mapping_is_not_linked() {
    // 761–763: with both `real-*` at zero the first arm holds and the section
    // links; move `real-xloc` past the 3896 distance and neither arm holds, so
    // the section is skipped and nothing is written.
    let (console, _store) = rig();
    let text = format!(
        "<Nini>{}{}</Nini>",
        section("Near", "near.example", 8002, 1, 2),
        "<Section Name=\"Far\"><Key Name=\"xloc\" Value=\"10000\"/>\
         <Key Name=\"yloc\" Value=\"2\"/>\
         <Key Name=\"externalPort\" Value=\"8002\"/>\
         <Key Name=\"externalHostName\" Value=\"far.example\"/>\
         <Key Name=\"real-xloc\" Value=\"20000\"/>\
         <Key Name=\"real-yloc\" Value=\"20000\"/></Section>"
    );
    let path = link_file("real-loc", &text);
    let out = console.run(Command::LinkRegion, &[path.as_str()]).await;
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(
        out[0].starts_with("Unable to link near.example:"),
        "{out:?}"
    );
}

#[tokio::test]
async fn a_section_with_a_bad_cell_stops_the_rest_of_the_file() {
    // 733: the `for` loop carries no `try` of its own, so the throw at 748–753
    // leaves it and the sections behind it are never read. This is the answer to
    // the row's "an error for one entry that does not stop the others, if C# does
    // it so": C# does not, and neither does this.
    let (console, _store) = rig();
    let text = format!(
        "<Nini>{}{}{}</Nini>",
        "<Section Name=\"Bad\"><Key Name=\"xloc\" Value=\"nope\"/></Section>",
        section("After", "after.example", 8003, 3, 4),
        section("AfterToo", "aftertoo.example", 8004, 5, 6)
    );
    let path = link_file("stops", &text);
    let out = console.run(Command::LinkRegion, &[path.as_str()]).await;
    assert!(out.is_empty(), "the file stopped before any link: {out:?}");
}

#[tokio::test]
async fn a_file_the_reader_refuses_writes_no_line() {
    // 733–736: the `catch` logs and writes nothing, so a document the reader
    // cannot read answers no line — the same as a refusal of this module's own.
    let (console, _store) = rig();
    let path = link_file(
        "broken",
        "<Nini><Section Name=\"S\"><Key Name=\"xloc\"/></Section></Nini>",
    );
    assert!(
        console
            .run(Command::LinkRegion, &[path.as_str()])
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn a_missing_file_writes_no_line() {
    let (console, _store) = rig();
    let path = std::env::temp_dir()
        .join(format!("ferroan-q37a2b-absent-{}.xml", std::process::id()))
        .to_string_lossy()
        .into_owned();
    assert!(
        console
            .run(Command::LinkRegion, &[path.as_str()])
            .await
            .is_empty()
    );
}

// # The bounds

#[tokio::test]
async fn a_file_past_the_byte_allowance_is_refused_and_reports() {
    // `hypergrid.linkfile-bytes`. The refusal writes no line, as a reader that
    // throws writes none, and it reports: the counter below is the readout's whole
    // reason for existing, and a bound that fires without it leaves an operator
    // with a file that was not read and no line anywhere that says so.
    let mut path = std::env::temp_dir();
    path.push(format!("ferroan-q37a2b-large-{}.xml", std::process::id()));
    let body = document("<Section Name=\"S\"><Key Name=\"k\" Value=\"v\"/></Section>");
    let mut text = body.repeat(LINKFILE_BYTES / body.len() + 2);
    text.truncate(LINKFILE_BYTES + 1);
    std::fs::write(&path, text.as_bytes()).expect("the large file writes");
    let (console, _store) = rig();
    let _diag = diag().await;
    let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    let out = console
        .run(Command::LinkRegion, &[path.to_string_lossy().as_ref()])
        .await;
    let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    assert!(out.is_empty(), "a refusal writes no line: {out:?}");
    assert_eq!(
        after.saturating_sub(before),
        1,
        "one refusal under `hypergrid.linkfile-bytes` for the path arm"
    );
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_file_past_the_section_allowance_is_refused() {
    // `hypergrid.linkfile-entries`: the file is refused whole rather than linked
    // part-way, and the refusal reports under its own id.
    let (console, _store) = rig();
    let mut text = String::from("<Nini>");
    for index in 0..=LINKFILE_ENTRIES {
        text.push_str(&section(&format!("S{index}"), "s.example", 8002, 1, 2));
    }
    text.push_str("</Nini>");
    let path = link_file("entries", &text);
    let _diag = diag().await;
    let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_ENTRIES);
    let out = console.run(Command::LinkRegion, &[path.as_str()]).await;
    let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_ENTRIES);
    assert!(out.is_empty(), "a refusal writes no line: {out:?}");
    assert_eq!(
        after.saturating_sub(before),
        1,
        "one refusal under `hypergrid.linkfile-entries`"
    );
}

#[tokio::test]
async fn the_bounded_read_refuses_a_file_past_the_allowance() {
    // The bound is on the bytes read, not on the document: a file one byte over
    // is refused and reports. The read goes through a slot of its own rather than
    // a console's, because the bound and its id are what this witnesses and the
    // worker is the same code either way.
    let mut path = std::env::temp_dir();
    path.push(format!("ferroan-q37a2b-bound-{}.bin", std::process::id()));
    std::fs::write(&path, vec![b'x'; LINKFILE_BYTES + 1]).expect("the file writes");
    let _diag = diag().await;
    let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    let refused = ReadSlot::new()
        .read(&path)
        .await
        .expect_err("the file is past the allowance");
    let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    assert!(matches!(refused, LinkFileError::TooLarge), "{refused:?}");
    assert_eq!(
        after.saturating_sub(before),
        1,
        "one refusal under `hypergrid.linkfile-bytes`"
    );
    let _ = std::fs::remove_file(&path);
}

// # The link file's HTTP arm

/// The refusals the process has recorded under one limit id.
///
/// The counter is the process's and not a test's, so a test that counts one reads
/// it before and after and takes the difference; [`diag`] is what keeps two of
/// them from overlapping on the same id.
fn refuse_count(snapshot: &str, limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    snapshot
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// Hold the limit counters for one test.
///
/// `hypergrid.linkfile-bytes` is reported by the path arm and by both arms of the
/// fetch, and `hypergrid.linkfile-seconds` by the deadline. A delta taken while
/// another test of this binary reports the same id is that test's refusal as much
/// as this one's, and the exact counts below would be flaky without this.
static DIAG: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn diag() -> tokio::sync::MutexGuard<'static, ()> {
    DIAG.lock().await
}

/// What a loopback server does with the request it is handed.
enum Answer {
    /// Write these bytes, then keep the connection open until the client has
    /// closed its end, within [`HELD`].
    Bytes(Vec<u8>),
    /// Write a head and a document, then the bytes behind them, and keep the
    /// connection open until the client has closed its end, within [`HELD`].
    ///
    /// The bytes behind the declaration are written straight after the head,
    /// with no pause between. That is the arrangement the witness depends on:
    /// the rest goes out while the client is still connected and its receive
    /// queue can still take it, so the write the kernel accepts is a rest that
    /// was sent and left unread. A pause here is what gave the client time to
    /// read the document and close, and a write to a connection the client has
    /// left fails — the rest is never sent, and the record the test reads comes
    /// back a zero for a write that should have gone out.
    BytesThenRest(Vec<u8>, Vec<u8>),
    /// Write these bytes, then hold the connection open and write nothing more.
    BytesThenHold(Vec<u8>),
    /// Accept, read the request head, and write nothing at all.
    Stall,
}

/// How long one connection is held after its answer is written, waiting for the
/// client's end.
///
/// A bound and not a schedule: the client closes as soon as it has the body its
/// declaration named, which on loopback is well under a millisecond, and two
/// seconds is thousands of them. What it buys is that a client which never
/// closes cannot hold the server's thread, and [`Loopback::drop`] joins that
/// thread.
///
/// One answer does have a client that never closes: a chunked body the console
/// refuses part-way leaves the connection pooled and silent, so that test pays
/// the bound and nothing more. It is the reason this is a bound and not a wait
/// for the close.
const HELD: Duration = Duration::from_secs(2);

/// A loopback HTTP/1.1 server for one test.
///
/// `link-region http://…` is the one form of the command whose document does not
/// come from a path, and the arm that reads it is `reqwest`'s, so the server here
/// is a real socket and not a double: a double would witness only the code around
/// the fetch. One thread answers, the listener is bound on port 0, and the thread
/// ends when the guard is dropped, so no test leaves a listener, a thread or a
/// connection behind.
///
/// # The accepted stream goes blocking, and a refusal is a failure
///
/// The listener polls for a connection so the guard's shutdown can reach this
/// thread, and it is set non-blocking for that. An accepted stream takes that mode
/// over from its listener on Windows and does not on Linux, and a non-blocking
/// stream answers `WouldBlock` at once and gives `set_read_timeout` and
/// `set_write_timeout` nothing to bind. So on Windows every read below was inert:
/// [`drain_request_head`] left before the request was there, [`await_client_end`]
/// took its own `WouldBlock` for the bound's timeout and said no end, and the
/// server closed on a request nobody had read. Both link-file tests read
/// `record.ends` as 0 where 1 was asserted on `checks (windows-latest)` for PR
/// #1201, and the same trap cost
/// `crates/ferroan-region/tests/script_outbound_door.rs` that host for PR #1150.
///
/// The stream is therefore set blocking straight after `accept` and before either
/// bound, which is the mode Linux already handed it, so the two hosts agree. A
/// stream that refuses the switch is a bug in this helper and not a test result:
/// the thread stops on it, and [`Loopback::drop`] turns that into the failure of
/// the test owning the server rather than leaving a zero record to read as a
/// verdict.
///
/// # Why the server drains the head, and waits for the client's end
///
/// An answer that writes bytes behind its own declaration leaves them for nobody:
/// HTTP/1.1's decoder ends the body at the length it was given, so the client
/// takes the document and stops, and the rest sits unread in its receive queue. A
/// close is answered with a reset rather than a finish when the closing side still
/// holds unread bytes of its own, and a reset throws the peer's queue away — the
/// declared document among them, if the client's own read had not reached it yet,
/// and the fetch then fails with nothing to parse. Q926 is that fetch failing: five
/// runs of the sibling test on `windows-latest` came back with `out` empty, never
/// on Linux or macOS.
///
/// Which half of the helper keeps the document is a measurement and not an
/// argument, and on Linux it is the drain. With the blocking repair in place and
/// the wait lifted so the server closes at once, twenty runs of this module lose
/// nothing: 61 tests green but the two end figures, and no fetch failure. With the
/// request head left unread instead, three runs in twenty come back with `out`
/// empty and one reports a refusal the decoder should not have seen. The drain is
/// what protects the document on this host.
///
/// That measurement is of Linux and does not reach the host Q926 first failed on.
/// The `checks (windows-latest)` log Q926 started from ran on the tip of the
/// branch this one was cut from, and has the fetch answering on Windows with the
/// wait in place and only the end figure wrong, so nothing here clears the wait on
/// that host and it stays: the server writes the answer, waits for the client's
/// end within [`HELD`], and only then lets go, so its close follows an end it
/// has seen rather than preceding one it has not.
/// [`Loopback::into_record`] counts those connections and the writes the kernel
/// accepted, and the end figure is the only one in that record which tells a
/// server which waits from one which closes at once — so it is what the two tests
/// below read, and lifting the wait reddens them instead of passing every other
/// assertion in the module.
///
/// The write is recorded and not assumed. A write to a connection the client has
/// already left fails, and a test that only asks whether the document arrived
/// cannot tell the two apart: the bytes behind the declaration were left unread
/// in one case and never sent in the other, and only the first is the witness the
/// test is for.
struct Loopback {
    url: String,
    served: Arc<AtomicUsize>,
    client_ends: Arc<AtomicUsize>,
    rest_written: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<Vec<u8>>>>,
    shutdown: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

/// What one server's connections recorded, read after its thread has been joined.
///
/// Both figures are final at that point and not before, for the reason
/// [`Loopback::into_record`] gives.
struct LoopRecord {
    /// Connections that ended on the client's close or on a reset under the
    /// server, and not on the bound's own timeout.
    ends: usize,
    /// Writes of the bytes behind a declaration that the kernel accepted, so
    /// bytes that went out and were left unread rather than bytes never sent.
    rest: usize,
}

impl Loopback {
    fn start(answer: Answer) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("the loopback binds");
        let port = listener
            .local_addr()
            .expect("the loopback has an address")
            .port();
        listener
            .set_nonblocking(true)
            .expect("the listener goes nonblocking");
        let shutdown = Arc::new(AtomicBool::new(false));
        let served = Arc::new(AtomicUsize::new(0));
        let client_ends = Arc::new(AtomicUsize::new(0));
        let rest_written = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let flag = Arc::clone(&shutdown);
        let counted = Arc::clone(&served);
        let ended = Arc::clone(&client_ends);
        let written = Arc::clone(&rest_written);
        let heads = Arc::clone(&requests);
        let thread = thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                let mut stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    // Nothing to answer yet. Polling rather than blocking is what
                    // lets the guard's shutdown reach this thread.
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(_) => break,
                };
                // **The accepted stream goes back to blocking before either
                // timeout is set.** An accepted stream takes its listener's
                // non-blocking mode on Windows and does not on Linux, and
                // `set_read_timeout` and `set_write_timeout` have no effect on a
                // non-blocking stream. On Windows both bounds below were therefore
                // inert and every read on `stream` answered `WouldBlock` at once:
                // `drain_request_head` left before the request was there,
                // `await_client_end` took that `WouldBlock` for its own bound and
                // said the connection had not ended, and the server closed on a
                // request nobody had read, which a stack answers with a reset.
                // That is the two link-file tests' failure on
                // `checks (windows-latest)` for PR #1201 — `record.ends` reading 0
                // where 1 was asserted — and the same trap
                // `crates/ferroan-region/tests/script_outbound_door.rs` lost on
                // that host for PR #1150. Blocking is what Linux already handed
                // this stream, so the two hosts agree and the bounds bind.
                //
                // A refusal is a bug in this helper and not a test result, so it
                // is not ignored: the thread stops on it, and [`Loopback::drop`]
                // turns that into the failure of the test owning the server.
                stream
                    .set_nonblocking(false)
                    .expect("an accepted stream goes blocking");
                counted.fetch_add(1, Ordering::SeqCst);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
                let head = drain_request_head(&mut stream);
                heads.lock().expect("the heads").push(head);
                let holds = match &answer {
                    Answer::Bytes(bytes) => {
                        let _ = stream.write_all(bytes);
                        let _ = stream.flush();
                        if await_client_end(&mut stream, HELD) {
                            ended.fetch_add(1, Ordering::SeqCst);
                        }
                        false
                    }
                    Answer::BytesThenRest(head, behind) => {
                        let _ = stream.write_all(head);
                        let _ = stream.flush();
                        // The rest is written straight after the head, with no
                        // pause, so it goes out while the client is still
                        // connected and can still receive it. Whether the kernel
                        // took these bytes is the difference between a document
                        // whose rest was left unread and a document with no rest
                        // at all, and only the write can tell the two. A pause
                        // here would give the client time to close, and a write
                        // to a connection it has left fails: the rest is never
                        // sent and this records a zero. A failure is recorded as
                        // a zero and the test below goes red on it.
                        if stream.write_all(behind).is_ok() {
                            written.fetch_add(1, Ordering::SeqCst);
                        }
                        let _ = stream.flush();
                        if await_client_end(&mut stream, HELD) {
                            ended.fetch_add(1, Ordering::SeqCst);
                        }
                        false
                    }
                    Answer::BytesThenHold(bytes) => {
                        let _ = stream.write_all(bytes);
                        let _ = stream.flush();
                        true
                    }
                    // A connection that is accepted and then answered with nothing:
                    // what a server that never answers looks like to the console's
                    // worker, and the only shape that expires the deadline.
                    Answer::Stall => true,
                };
                while holds && !flag.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(5));
                }
                let _ = stream.shutdown(Shutdown::Both);
            }
        });
        Self {
            url: format!("http://127.0.0.1:{port}/link.xml"),
            served,
            client_ends,
            rest_written,
            requests,
            shutdown,
            thread: Some(thread),
        }
    }

    /// The URI a command is given.
    fn url(&self) -> &str {
        &self.url
    }

    /// How many connections the server has accepted.
    fn served(&self) -> usize {
        self.served.load(Ordering::SeqCst)
    }

    /// Stop the server and report what its connections recorded.
    ///
    /// Both counts are taken after the guard's join and not before. The server
    /// records an end when its wait returns and a write when the kernel accepts
    /// it, both of which can happen after the command that read the answer has
    /// returned, so a count read while the thread is still serving costs a race
    /// and reports zero for something that did happen.
    fn into_record(self) -> LoopRecord {
        let ends = Arc::clone(&self.client_ends);
        let rest = Arc::clone(&self.rest_written);
        drop(self);
        LoopRecord {
            ends: ends.load(Ordering::SeqCst),
            rest: rest.load(Ordering::SeqCst),
        }
    }

    /// The request heads the server has read, in order.
    fn requests(&self) -> Vec<Vec<u8>> {
        self.requests.lock().expect("the heads").clone()
    }
}

/// Stop the server and join its thread.
///
/// The flag ends the accept loop and any held connection at once. A connection
/// already inside its wait for the client's end is not cut short — see
/// [`await_client_end`] — so the join can run out that wait, and the bound that
/// ends it is [`HELD`] and not the connection's own ten seconds.
///
/// A thread that stopped on an error is a failure of the test owning this
/// server, and the join is the only place that reaches the test: the accept loop
/// refuses to serve a stream that will not go blocking instead of answering it
/// with `WouldBlock` reads and a zero record. The `panicking` guard keeps a test
/// that is already failing failing, because a second panic during an unwind
/// aborts the binary and takes the rest of its tests with it; the server's own
/// reason has been written by the panic hook by then either way.
impl Drop for Loopback {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let failed = thread.join().is_err();
            if failed && !std::thread::panicking() {
                panic!("the loopback server thread stopped on an error");
            }
        }
    }
}

/// Wait for the client's end of one connection, bounded, and say whether the
/// connection ended rather than the bound.
///
/// `true` is an end: the client closed, or the connection was reset under the
/// server. Either way the client is no longer reading, so the server may let go
/// of its own side without racing a read. `false` is the bound's own timeout:
/// the client is silent, the wait is over without having ended, and the server
/// closes on a connection the client may still be reading.
///
/// A reset counts as an end and not as a failure to see one. A client that has
/// its answer closes while bytes behind the declaration are still unread in its
/// receive queue, and a stack answers a close carrying unread received data with
/// a reset rather than a finish; that reset is what this wait reads, and the end
/// it reports is the client's, and it came first.
///
/// The guard's shutdown flag is **not** consulted here, though the accept loop
/// and the held connections both consult it. An in-flight wait is part of serving
/// the connection it started, and cutting it short is what would make
/// [`Loopback::into_record`] report a connection that did end as one that did not:
/// the command that reads the answer returns long before the server has seen the
/// client's end, so the guard is dropped, the flag is set, and a wait that
/// watched it would leave at once and record nothing. Running to the bound keeps
/// the guard's join a point after which the record is final, and the bound is
/// what keeps that finite.
///
/// The read timeout is set to the bound so a client that says nothing costs the
/// bound and not the connection's own ten seconds. A read timeout binds a blocking
/// stream and has no effect on a non-blocking one, which is why [`Loopback::start`]
/// puts the accepted stream back into blocking before it gets here: on a stream
/// that never went blocking the first read answered `WouldBlock` at once and this
/// returned `false` for a silence it had never waited through, so the Windows
/// failure read as a zero end and not as an error.
fn await_client_end(stream: &mut TcpStream, bound: Duration) -> bool {
    let _ = stream.set_read_timeout(Some(bound));
    let deadline = Instant::now() + bound;
    let mut byte = [0u8; 1];
    while Instant::now() < deadline {
        match stream.read(&mut byte) {
            // The client closed its end.
            Ok(0) => return true,
            // The client sent more than a head. It is drained, and the bound is
            // what ends this if it never stops.
            Ok(_) => {}
            // The bound's own timeout: the client is silent, and this is over
            // without having ended.
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return false;
            }
            // A reset: the connection ended under the server.
            Err(_) => return true,
        }
    }
    false
}

/// Read the request head so the client's write is drained, bounded so a test
/// cannot hang on a client that never finishes it.
///
/// This is the drain the document survives by, and not the wait for the client's
/// end: a server that closes with the head still unread in its own receive queue
/// is answered with a reset rather than a finish, and that reset throws away the
/// answer's bytes the client had not read yet. [`Loopback`] carries the measurement
/// that separates the two.
fn drain_request_head(stream: &mut TcpStream) -> Vec<u8> {
    let mut held = Vec::new();
    let mut byte = [0u8; 1];
    while held.len() < 16 * 1024 {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                held.push(byte[0]);
                if held.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    held
}

/// A `200 OK` head declaring `declared` bytes of body, and no body.
fn ok_declaring(declared: u64) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: \
         {declared}\r\nConnection: close\r\n\r\n"
    )
    .into_bytes()
}

/// A `200 OK` carrying `body` at its own declared length.
fn ok_with_length(body: &[u8]) -> Vec<u8> {
    let mut out = ok_declaring(body.len() as u64);
    out.extend_from_slice(body);
    out
}

/// A `200 OK` whose body carries no declared length, chunked: the shape a server
/// that streams a document it has not finished building sends, and the only one in
/// which `fetch`'s per-chunk cap can fire.
fn ok_chunked(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::from(
        "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nTransfer-Encoding: \
         chunked\r\nConnection: close\r\n\r\n"
            .as_bytes(),
    );
    for chunk in chunks {
        out.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"0\r\n\r\n");
    out
}

/// A `404 Not Found` head carrying `body` at its own declared length: what a
/// server with no such path answers, and the shape the pin's reader throws on
/// rather than parses.
fn not_found_with_length(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::from(
        "HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\nContent-Length: ".as_bytes(),
    );
    out.extend_from_slice(body.len().to_string().as_bytes());
    out.extend_from_slice(b"\r\nConnection: close\r\n\r\n");
    out.extend_from_slice(body);
    out
}

/// The document the loopback server answers with: one section whose host name no
/// word of the command carries, so the console line naming it can only have come
/// off the socket.
///
/// That line is a refusal and not a link: `Unable to link served.example: …`, the
/// link the rig's silent gatekeeper sender refuses. What it witnesses is that the
/// fetched bytes were parsed into a section and the link was attempted from them —
/// a section a document that never arrived cannot name. What it cannot be is a
/// fetch failure: `LinkFileError::Fetch` writes no line at all, as the pin's
/// `catch` does, so an empty `out` is the document's absence and this line is its
/// arrival.
fn served_document() -> Vec<u8> {
    document(&section("Served", "served.example", 8002, 1, 2)).into_bytes()
}

/// One console carrying no HTTP client, the shape `HypergridConsole::new` leaves
/// when `connector_http()` failed at startup.
fn rig_without_http_client() -> (HypergridConsole<ConsoleStore>, Arc<ConsoleStore>) {
    let (console, store) = rig();
    let without = HypergridConsole {
        linker: console.linker.clone(),
        store: Arc::clone(&store),
        auto: tokio::sync::Mutex::new(AutoMapping::default()),
        http: None,
        linkfile_deadline: console.linkfile_deadline,
        reads: Arc::clone(&console.reads),
    };
    (without, store)
}

#[tokio::test]
async fn a_link_file_served_over_http_links_its_section() {
    // `read_source`'s URI arm and the `fetch` behind it. The pin hands
    // `cmdparams[0]` to `XmlReader.Create` (697), which takes a path or a URI, so
    // a document fetched off the wire is walked by the same code as one read from
    // a path — and the line below is the one a path cannot produce, because its
    // host is named by the document and by nothing the command was given.
    let server = Loopback::start(Answer::Bytes(ok_with_length(&served_document())));
    let (console, _store) = rig();
    let out = console.run(Command::LinkRegion, &[server.url()]).await;
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(
        out[0].starts_with("Unable to link served.example:"),
        "the section the fetched document named was not the one linked: {out:?}"
    );
    // The request the fetch sent. A fetch that kept the host and dropped the path
    // would ask for `/` and still be answered with this document, so the request
    // line is what tells the two apart.
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    let head = String::from_utf8_lossy(&requests[0]).into_owned();
    assert!(
        head.starts_with("GET /link.xml HTTP/1.1"),
        "the fetch did not ask for the path the operator typed: {head:?}"
    );
    assert!(
        head.to_ascii_lowercase().contains("host: 127.0.0.1:"),
        "the fetch did not name the host it dialled: {head:?}"
    );
}

#[tokio::test]
async fn a_document_served_with_an_error_status_runs_no_section() {
    // The status check, and the case that showed it was missing: the same valid
    // document the test above links served once as `200` and once as `404`. At
    // the pin 697 hands the URI to `XmlReader.Create`, which throws on the error
    // status before it reads a byte of the body, so the throw lands in the `catch`
    // at 733–736 and nothing is written and nothing is linked. Without the check
    // the section below ran: the console line named `served.example`, a host the
    // command never carried, and a successful gatekeeper reply would have stored a
    // hyperlink for a document the server had refused.
    //
    // The body is a well-formed document of the shape the `200` case serves, so
    // what decides the answer is the status and not the bytes. The byte refusal
    // is asserted unmoved as well: the check is before the read, and an
    // implementation that parsed first would spend the deadline on the error page
    // and report `hypergrid.linkfile-seconds` instead.
    let server = Loopback::start(Answer::Bytes(not_found_with_length(&served_document())));
    let (console, store) = rig();
    let _diag = diag().await;
    let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    let out = console.run(Command::LinkRegion, &[server.url()]).await;
    let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    assert!(
        out.is_empty(),
        "the error status takes the place of the exception at 697 and lands in the \
         same catch at 733-736, which logs and writes nothing: {out:?}"
    );
    assert!(
        store.rows().is_empty(),
        "no section of a refused document may link: {:?}",
        store.rows()
    );
    assert_eq!(
        server.served(),
        1,
        "the request was made and its status read"
    );
    assert_eq!(
        after.saturating_sub(before),
        0,
        "the status was checked before the body, so the byte bound never saw it"
    );
}

#[tokio::test]
async fn a_server_that_accepts_and_never_answers_expires_the_deadline() {
    // `hypergrid.linkfile-seconds`, and the only test that drives it: the pin gives
    // its reader no deadline at all, so this is the departure
    // `docs/limits/hypergrid.linkfile-seconds.md` records. A connection that is
    // accepted and then answered with nothing holds the console's worker, and the
    // load's own bound is what lets it go.
    //
    // The deadline is a constructor figure of one second and not the allowance's
    // ten, and the clock is the real one. Paused time was tried first and is wrong
    // here: the allowance expired before the connection was made at all, so what
    // it witnessed was a deadline that fires early and nothing about a server that
    // stalled. A second on loopback is a wait this suite can afford where ten
    // would not be, and the socket is a real one because the arm under test is
    // `reqwest`'s and a double would witness only the code around it.
    let server = Loopback::start(Answer::Stall);
    let (console, _store) = rig_at(&[], Duration::from_secs(1));
    let _diag = diag().await;
    let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_SECONDS);
    let out = console.run(Command::LinkRegion, &[server.url()]).await;
    let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_SECONDS);
    assert!(
        out.is_empty(),
        "the expiry takes the place of the exception at 697 and lands in the same \
         catch at 733-736, which logs and writes nothing: {out:?}"
    );
    assert_eq!(
        after.saturating_sub(before),
        1,
        "one refusal per expiry, not none and not two"
    );
    assert_eq!(
        server.served(),
        1,
        "the deadline expired on a connection the console made"
    );
}

/// A stalled local open releases the caller at the deadline and leaves the
/// runtime nothing to wait for.
///
/// `hypergrid.linkfile-io` beside `hypergrid.linkfile-seconds`, and the half of
/// Q37a2b's review finding 5 the deadline cannot reach: the bound ends the *wait*,
/// and what the expired read leaves behind has to be somewhere the runtime is not
/// waiting. A named pipe with no writer is the stall a local path can produce —
/// `open` on it blocks until a writer arrives — and through `tokio::fs` that
/// open runs on the runtime's blocking pool, whose `Drop` joins every worker
/// (`tokio-1.54.1/src/runtime/blocking/pool.rs`, `BlockingPool::shutdown`). The
/// runtime could not be dropped at all and server shutdown would not complete.
///
/// The runtime is therefore this test's own and not `#[tokio::test]`'s, and it is
/// dropped on another thread behind a bounded wait: the failure this witnesses is
/// a drop that never returns, and a test that hangs is not a test that fails. The
/// writer arrives after both witnesses are taken, so the worker is still inside
/// the open at each of them and is released afterwards rather than left holding
/// its slot for the rest of the suite's run.
#[cfg(unix)]
#[test]
fn a_stalled_path_read_releases_the_caller_and_leaves_the_runtime_free() {
    let mut path = std::env::temp_dir();
    path.push(format!("ferroan-q37a2b-{}-stall.fifo", std::process::id()));
    let _ = std::fs::remove_file(&path);
    match std::process::Command::new("mkfifo").arg(&path).status() {
        Ok(status) if status.success() => {}
        _ => {
            eprintln!("mkfifo is not available; the stalled-path case was not run");
            return;
        }
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("the runtime builds");
    // Half a second: the allowance the expiry witnesses is a constructor figure
    // here and not the production ten, for the reason `rig_at` records, and the
    // wait below is one this suite can afford where ten would not be.
    let (console, _store) = rig_at(&[], Duration::from_millis(500));

    let source = path.to_string_lossy().into_owned();
    // Both ids are read and both are guarded. The expiry this test drives reports
    // `hypergrid.linkfile-seconds` from `load_link_document`'s own `timeout`, and
    // the read it leaves behind holds the `hypergrid.linkfile-io` slot, so one
    // stalled open writes two counters. They are process-global and every test of
    // this binary shares them, which is what `diag()` is for: taken before the
    // first read and dropped before the shutdown wait below, it keeps this test's
    // expiry out of the next test's window. Without it the seconds refusal landed
    // inside `a_server_that_accepts_and_never_answers_expires_the_deadline`'s
    // delta and reddened it — two refusals where it asserts one — and the two
    // tests pass alone and fail together, which is the shape a guard buys.
    let (out, waited, second, io_delta, seconds_delta) = {
        let _diag = runtime.block_on(diag());
        let io_before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_IO);
        let seconds_before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_SECONDS);
        let started = std::time::Instant::now();
        let out = runtime.block_on(console.run(Command::LinkRegion, &[source.as_str()]));
        let waited = started.elapsed();

        // The slot is still held. The expiry released the caller and not the worker,
        // and a second read is refused rather than queued behind the first.
        let second = runtime.block_on(console.reads.read(&path));
        let io_after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_IO);
        let seconds_after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_SECONDS);
        (
            out,
            waited,
            second,
            io_after.saturating_sub(io_before),
            seconds_after.saturating_sub(seconds_before),
        )
    };

    let (done_tx, done_rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        drop(runtime);
        let _ = done_tx.send(());
    });
    if done_rx.recv_timeout(Duration::from_secs(10)).is_err() {
        panic!(
            "the runtime did not shut down within ten seconds of the deadline \
             expiring: a link-file read is still on the runtime's blocking pool, \
             which its Drop joins"
        );
    }

    // Released now, after both witnesses: the writer's arrival ends the worker's
    // open, the read reaches its end and the slot goes back.
    let releaser = path.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&releaser) {
            drop(file);
        }
        let _ = std::fs::remove_file(&releaser);
    });

    assert!(
        out.is_empty(),
        "the expiry takes the place of the exception at 697 and lands in the same \
         catch at 733-736, which logs and writes nothing: {out:?}"
    );
    assert!(
        waited >= Duration::from_millis(500),
        "the deadline expired rather than the open returning: {waited:?}"
    );
    assert!(
        matches!(second, Err(LinkFileError::Busy)),
        "the slot is held by the read that is still outstanding: {second:?}"
    );
    assert_eq!(
        io_delta, 1,
        "one refusal under `hypergrid.linkfile-io`, for the second read and not \
         for the first"
    );
    assert_eq!(
        seconds_delta, 1,
        "one refusal under `hypergrid.linkfile-seconds`: the path arm reaches the \
         allowance through `load_link_document`, so a stalled open is a deadline \
         expiry and not only a held slot"
    );
}

#[tokio::test]
async fn a_declared_length_past_the_allowance_is_refused_before_the_body() {
    // The server declares one byte past the allowance and then holds the
    // connection without sending any of the body. The declared check is the first
    // thing `fetch` does with the response, so the refusal is immediate and names
    // `hypergrid.linkfile-bytes`; an implementation that read the body first would
    // spend the deadline instead and report `hypergrid.linkfile-seconds`, which
    // this test also asserts did not happen.
    let server = Loopback::start(Answer::BytesThenHold(ok_declaring(
        (LINKFILE_BYTES as u64) + 1,
    )));
    let (console, _store) = rig();
    let _diag = diag().await;
    let bytes_before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    let seconds_before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_SECONDS);
    let out = console.run(Command::LinkRegion, &[server.url()]).await;
    let bytes_after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    let seconds_after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_SECONDS);
    assert!(
        out.is_empty(),
        "a refusal writes no line, as a reader that throws writes none: {out:?}"
    );
    assert_eq!(
        bytes_after.saturating_sub(bytes_before),
        1,
        "one refusal under `hypergrid.linkfile-bytes`"
    );
    assert_eq!(
        seconds_after.saturating_sub(seconds_before),
        0,
        "the declared length was checked before the body was read, so the deadline \
         was never spent"
    );
}

#[tokio::test]
async fn a_chunked_body_past_the_allowance_is_refused_as_it_streams() {
    // The streaming arm, and the only arm that can fire for a body with no
    // declared length: `Transfer-Encoding: chunked` carries no `Content-Length`,
    // so the declared check passes by being absent and the cap has to catch the
    // bytes as they arrive. Five chunks of 16 KiB carry 80 KiB between them.
    let chunks: Vec<Vec<u8>> = (0..5).map(|_| vec![b'x'; 16 * 1024]).collect();
    let server = Loopback::start(Answer::Bytes(ok_chunked(&chunks)));
    let (console, _store) = rig();
    let _diag = diag().await;
    let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    let out = console.run(Command::LinkRegion, &[server.url()]).await;
    let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    assert!(
        out.is_empty(),
        "a refusal writes no line, as a reader that throws writes none: {out:?}"
    );
    assert_eq!(
        after.saturating_sub(before),
        1,
        "one refusal under `hypergrid.linkfile-bytes` for a body that streamed past \
         it with no declared length"
    );
}

#[tokio::test]
async fn a_small_declaration_hides_the_bytes_behind_it_from_the_streaming_cap() {
    // What the two arms of the byte bound cover, witnessed rather than reasoned.
    // HTTP/1.1's decoder ends a body at the `Content-Length` it was given, so the
    // 200 KiB this server writes behind a declaration of one document are never
    // read: the streaming cap has nothing to catch and no refusal is reported, and
    // the console line is the document's own — its refusal of the link, naming a
    // host no word of the command carries — the witness that the bytes behind the
    // declaration were left unread. It is not a witness that the section linked:
    // the rig's gatekeeper sender answers nothing, so every section this document
    // can produce is refused. A declaration past the allowance is what the first
    // arm is for and the chunked body above is what the second is for.
    let body = served_document();
    let mut response = ok_declaring(body.len() as u64);
    response.extend_from_slice(&body);
    response.extend_from_slice(&vec![b'x'; 200 * 1024]);
    let server = Loopback::start(Answer::Bytes(response));
    let (console, _store) = rig();
    let _diag = diag().await;
    let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    let out = console.run(Command::LinkRegion, &[server.url()]).await;
    let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(
        out[0].starts_with("Unable to link served.example:"),
        "the declared document was not the one linked: {out:?}"
    );
    assert_eq!(
        after.saturating_sub(before),
        0,
        "the decoder stopped at the declared length, so the cap saw no byte over \
         the allowance"
    );
    // The client's end is observed on this plain answer path and not only on the
    // rest-written test below. The figure is the only one in the record that tells
    // a server which waits for the client's end from one which closes at once, so
    // a record that only the other path reads would let that wait be lifted here
    // without a single test going red — the original close behaviour walking back
    // into the path this test witnesses. What the wait is *not*: the reason the
    // document survives. That is the request head drained before the answer, and
    // [`Loopback`]'s note carries the measurement that tells the two apart.
    let record = server.into_record();
    assert_eq!(
        record.ends, 1,
        "the server saw the client's end on the plain answer path, so the wait that \
         keeps a close from racing the client's read is the one this path runs"
    );
}

#[tokio::test]
async fn a_rest_written_behind_the_declaration_goes_out_and_is_left_unread() {
    // The same witness as the test above, with the rest given a write of its own
    // so the helper can record it: the server writes the head and the document,
    // then the 16 KiB behind the declaration, then waits for the client's end.
    // The console line is the document's own refusal of the link — not a witness
    // that the section linked, which the rig's silent gatekeeper sender refuses
    // every section this document can name — the cap saw no byte over the
    // allowance, and the 16 KiB behind the declaration went out on the wire and
    // were left unread.
    //
    // The rest is written straight after the head, with no pause, and that is the
    // arrangement this witness depends on. A pause gave the client time to read
    // the document and close, and a write to a connection the client has left
    // fails: the console line is still the document's own and the cap still
    // sees nothing over that failure, so every assertion but the record passes
    // over a rest that was never
    // sent — which is how a server that writes and closes at once came to fail
    // about every second run on one host, a reset throwing away the bytes the
    // client had not read yet. Writing the rest while the client is still
    // connected is what lets its receive queue take it, and recording what the
    // kernel took is what tells a rest that went out and was left unread from one
    // that never went out at all.
    //
    // The rest is 16 KiB and not the sibling test's 200 KiB, and the size is part
    // of the witness. The bytes have to fit the accepted socket's send buffer
    // while the client is still connected, and Linux doubles a requested
    // `SO_SNDBUF`: 16 KiB asks for 32 KiB, where a default socket carries
    // `wmem_default`'s 208 KiB. 200 KiB fits the default and not the small one,
    // so on a small buffer the write blocks, loses the race against the client's
    // close and records a zero — the failure the review reproduced, over a
    // document, a refusal count and an end that were all still green. 16 KiB goes
    // out at both. What it gives up is this test's own cap assertion, which can
    // only catch a decoder reading past the declaration when the body and the
    // rest together pass the 64 KiB allowance: the sibling test's 200 KiB keeps
    // that witness, and a decoder that read to the end reddens this one at
    // `out.len()`, on the console's silence over a document it could not parse.
    //
    // Both figures are read after the guard's join and so are final: a server that
    // closes at once records no end, and a rest that never went out records no
    // write, and both go red on that helper and not on this one.
    let body = served_document();
    let mut declared = ok_declaring(body.len() as u64);
    declared.extend_from_slice(&body);
    let behind = vec![b'x'; 16 * 1024];
    let server = Loopback::start(Answer::BytesThenRest(declared, behind));
    let (console, _store) = rig();
    let _diag = diag().await;
    let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    let out = console.run(Command::LinkRegion, &[server.url()]).await;
    let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_LINKFILE_BYTES);
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(
        out[0].starts_with("Unable to link served.example:"),
        "the declared document was not the one linked: {out:?}"
    );
    assert_eq!(
        after.saturating_sub(before),
        0,
        "the decoder stopped at the declared length, so the cap saw no byte over \
         the allowance"
    );
    let record = server.into_record();
    assert_eq!(
        record.ends, 1,
        "the server saw the client's end before it let go of its own, so no close \
         raced the client's read"
    );
    assert_eq!(
        record.rest, 1,
        "the kernel took the 16 KiB behind the declaration, so they went out and \
         were left unread rather than never sent at all"
    );
}

#[tokio::test]
async fn a_console_with_no_http_client_refuses_the_fetch_before_it_dials() {
    // The `Option<reqwest::Client>` arm. `HypergridConsole::new` builds the client
    // once and carries `None` when that build failed; the pin builds one per call
    // (98, 240) and a throw there lands in the `catch` at 733-736, which logs and
    // writes nothing, so the refusal answers the same as any other fetch failure.
    // It is not a bound and reports no limit id: nothing crossed a configured
    // allowance. The server is never dialled, which is the witness that the refusal
    // is the client's and not the socket's.
    let server = Loopback::start(Answer::Bytes(ok_with_length(&served_document())));
    let (console, _store) = rig_without_http_client();
    let out = console.run(Command::LinkRegion, &[server.url()]).await;
    assert!(out.is_empty(), "{out:?}");
    assert_eq!(
        server.served(),
        0,
        "the refusal happened before the socket was dialled"
    );
}

// # The deprecated form's message

#[test]
fn a_three_word_deprecated_form_answers_the_array_bound_and_the_usage() {
    // 646: `cmdparams[3]` on a three-element array, reached because 644 and 645
    // both convert. The third word carries no colon and does not start with
    // `http`, so 616 and 620 both pass it by and the deprecated branch at 635
    // is the one that runs; `host:80` would have taken the new-format branch at
    // 620 instead and never reached this function. The `catch` at 651 writes
    // .NET's message and then `LinkRegionCmdUsage`. Step 25 of
    // `fixtures/grid/linker.json` records the pin answering it with five lines.
    let message = deprecated_format_message(&["1", "2", "host"]);
    assert_eq!(message, "Index was outside the bounds of the array.");
}

#[test]
fn a_three_word_deprecated_form_with_a_bad_coordinate_answers_the_format_not_the_bound() {
    // 644 runs before 646, so the conversion throws first and the bound is never
    // reached: `link-region abc 2 host` answers the format sentence, and
    // `link-region 1 abc host` answers it one line later at 645. Settling the
    // length before the conversions answers both with the bound instead, which
    // is not what the pin writes. No step of `fixtures/grid/linker.json` covers
    // this shape — its three-word step carries good coordinates and its bad
    // coordinate steps all carry four words — so the order is read off 644–647
    // at the pin rather than off a capture, and `LinkerMode.cs` 891–897 states
    // the same order in its own comment on the two negative steps.
    assert_eq!(
        deprecated_format_message(&["abc", "2", "host"]),
        "The input string 'abc' was not in a correct format."
    );
    assert_eq!(
        deprecated_format_message(&["1", "abc", "host"]),
        "The input string 'abc' was not in a correct format."
    );
    // Both conversions bad: 644 is the first to throw, so it is the word it
    // quotes that reaches the console line.
    assert_eq!(
        deprecated_format_message(&["abc", "def", "host"]),
        "The input string 'abc' was not in a correct format."
    );
    // The overflow shape competes with the bound the same way.
    assert_eq!(
        deprecated_format_message(&["99999999999", "2", "host"]),
        "Value was either too large or too small for a UInt32."
    );
}

#[test]
fn a_coordinate_that_is_not_a_number_answers_the_format_text() {
    // `Convert.ToUInt32`'s `FormatException`, quoting the string it was given.
    assert_eq!(
        deprecated_format_message(&["nope", "2", "host", "80"]),
        "The input string 'nope' was not in a correct format."
    );
}

#[test]
fn a_coordinate_past_the_range_answers_the_overflow_text() {
    assert_eq!(
        deprecated_format_message(&["4294967296", "2", "host", "80"]),
        "Value was either too large or too small for a UInt32."
    );
}

#[test]
fn a_negative_coordinate_or_port_answers_the_overflow_text() {
    // Steps 28 and 29 of `fixtures/grid/linker.json`: `link-region -1 2048
    // 127.0.0.1 8002`, and the same command with the `-1` in the port's place.
    // The pin answers both with the `UInt32` overflow sentence and not with the
    // format one, so a minus on a non-zero magnitude is an overflow here too —
    // which is the one shape `Convert.ToUInt32` and `UInt32.TryParse` disagree
    // about, and the reason the console line is witnessed rather than reasoned.
    assert_eq!(
        deprecated_format_message(&["-1", "2048", "127.0.0.1", "8002"]),
        "Value was either too large or too small for a UInt32."
    );
    assert_eq!(
        deprecated_format_message(&["7936", "7936", "127.0.0.1", "-1"]),
        "Value was either too large or too small for a UInt32."
    );
}

#[tokio::test]
async fn a_three_word_deprecated_form_writes_the_message_and_the_four_usage_lines() {
    let (console, _store) = rig();
    let out = console
        .run(Command::LinkRegion, &["1", "2", "host.example"])
        .await;
    // `host.example` carries no colon and does not start with `http`, so the
    // deprecated arm at 636 takes it.
    assert_eq!(out.len(), 5, "{out:?}");
    assert_eq!(
        out[0],
        "[HGrid] Wrong format for link-region command: Index was outside the bounds of the array."
    );
    assert_eq!(&out[1..], &link_region_usage()[..]);
}

// # The table the console shows

#[test]
fn the_table_carries_the_four_commands_in_the_constructors_order() {
    // 118–130 registers five and `CommandConsole.AddCommand` (316–323) keeps
    // one `CommandInfo` per name, so the table carries four and the first
    // `link-region` registration's help text stands.
    let words: Vec<&[&str]> = COMMANDS.iter().map(|entry| entry.words).collect();
    assert_eq!(
        words,
        vec![
            &["link-region"][..],
            &["unlink-region"][..],
            &["link-mapping"][..],
            &["show", "hyperlinks"][..],
        ]
    );
    assert!(COMMANDS[0].help_xml.contains("link-region &lt;Xloc&gt;"));
    assert!(
        COMMANDS[0]
            .help_xml
            .contains("Link a HyperGrid Region. Examples for")
    );
    assert!(
        !COMMANDS[0]
            .help_xml
            .contains("Link a hypergrid region (deprecated)")
    );
}

#[test]
fn every_help_fragment_carries_the_three_fields_with_no_raw_bracket_in_its_text() {
    // `ferroan-log` concatenates each `help_xml` and hands the result to a viewer
    // that parses it, so a raw `<` inside a text field would end that field
    // early. The pin's first two help texts carry angle brackets around their
    // placeholders, and those are escaped here and nowhere else.
    for entry in COMMANDS {
        for field in ["<Module>Hypergrid</Module>", "<Shared>False</Shared>"] {
            assert!(
                entry.help_xml.contains(field),
                "{} carries no {field}",
                entry.words[0]
            );
        }
        for field in ["HelpText", "LongHelp", "Description"] {
            let after = entry
                .help_xml
                .split_once(&format!("<{field}>"))
                .unwrap_or_else(|| panic!("{} carries no {field}", entry.words[0]))
                .1;
            let text = after
                .split_once(&format!("</{field}>"))
                .unwrap_or_else(|| panic!("{} closes no {field}", entry.words[0]))
                .0;
            assert!(
                !text.contains('<') && !text.contains('>'),
                "{}: {field:?} carries a raw bracket: {text:?}",
                entry.words[0]
            );
        }
    }
}
