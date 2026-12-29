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
use std::sync::{Arc, Mutex};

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
    let console = HypergridConsole::new(Arc::new(linker), Arc::clone(&store));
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
    // throws writes none.
    let mut path = std::env::temp_dir();
    path.push(format!("ferroan-q37a2b-large-{}.xml", std::process::id()));
    let body = document("<Section Name=\"S\"><Key Name=\"k\" Value=\"v\"/></Section>");
    let mut text = body.repeat(LINKFILE_BYTES / body.len() + 2);
    text.truncate(LINKFILE_BYTES + 1);
    std::fs::write(&path, text.as_bytes()).expect("the large file writes");
    let (console, _store) = rig();
    assert!(
        console
            .run(Command::LinkRegion, &[path.to_string_lossy().as_ref()])
            .await
            .is_empty()
    );
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_file_past_the_section_allowance_is_refused() {
    // `hypergrid.linkfile-entries`: the file is refused whole rather than linked
    // part-way.
    let (console, _store) = rig();
    let mut text = String::from("<Nini>");
    for index in 0..=LINKFILE_ENTRIES {
        text.push_str(&section(&format!("S{index}"), "s.example", 8002, 1, 2));
    }
    text.push_str("</Nini>");
    let path = link_file("entries", &text);
    assert!(
        console
            .run(Command::LinkRegion, &[path.as_str()])
            .await
            .is_empty()
    );
}

#[test]
fn read_bounded_refuses_a_file_past_the_allowance() {
    // The bound is on the bytes read, not on the document: a file one byte over
    // is refused and reports.
    let mut path = std::env::temp_dir();
    path.push(format!("ferroan-q37a2b-bound-{}.bin", std::process::id()));
    std::fs::write(&path, vec![b'x'; LINKFILE_BYTES + 1]).expect("the file writes");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let refused = runtime
        .block_on(read_bounded(&path))
        .expect_err("the file is past the allowance");
    assert!(matches!(refused, LinkFileError::TooLarge), "{refused:?}");
    let _ = std::fs::remove_file(&path);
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
