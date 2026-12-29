// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q576: deterministic, bounded fuzz of the inventory surface — the
//! `POST /xinventory` connector (its query-string parser, the method
//! dispatch, the service and the reply builder) and the inventory stores'
//! row decoding on all three backends.
//!
//! The threat model is the two outside inputs the merged inventory rows
//! read: the HTTP body of a `POST /xinventory` request, and the cells of a
//! database file another process, a restored archive or a corrupt write may
//! have filled. AGENTS.md section 6 lists both beside packets as outside
//! input, so every body and every cell shape below must answer a structured
//! result — the pin's Failure document, a `BoolResult`, a well-formed reply,
//! or a `StoreError` — and never panic, hang, or allocate without a bound.
//!
//! The fuzz is deterministic and bounded: one fixed splitmix64 seed, fixed
//! round counts, an edge-case corpus plus seeded random values, no network
//! and no oracle. It runs inside `cargo test` in seconds. The bound probes
//! are not part of the corpus: the row, field and byte bounds are seeded
//! past in the stores' own tests (`src/inventory/tests.rs`,
//! `mysql_tests.rs`), which hold `BOUNDS_SERIAL` over the shared counters.
//!
//! - **The recorded pin reads** (`the_fuzz_harness_anchors_on_the_recorded_
//!   pin_reads`): the read-only prefix of `fixtures/inventory/service.json`
//!   — every sql seed and every recorded reply the pin's own handler answered
//!   over SQLite before the first write step — replayed byte for byte, every
//!   read but the one whose row the pin's handler refuses and this store
//!   answers, which is declared by name and judged against the recording's own
//!   row, so the harness's database, router and seed pipeline are proved against
//!   C# before any junk runs, and a broken fixture or dead pool fails the suite
//!   instead of passing silently.
//! - **The HTTP surface** (`the_xinventory_surface_answers_a_structured_
//!   document_to_every_body`): a hand-built edge corpus — every method with
//!   its required keys missing, malformed and boundary values, every
//!   `UUID.TryParse` failure spelling, `COUNT` and list pairings, the
//!   percent-encoding and surrogate escapes, BOM and invalid UTF-8, a body
//!   at and past the query cap, a shard header — plus 1024 seeded random
//!   bodies. Every reply must be one of the connector's structured documents;
//!   every one of the 21 methods must answer a non-Failure document on a
//!   clean seeded request; the clean reads' canaries must hold at the end.
//! - **The SQLite store's row decoding** (`the_inventory_store_row_decoding_
//!   answers_structured_results`): 64 rounds in clean, junk and hostile modes
//!   over both tables — the whole field-list read matrix the service makes,
//!   the case variants, a bad field name, unequal lengths — asserting `Ok`
//!   with the seeded cells rendered the way the pin's converter renders them
//!   (text as it is, a failed `UUID.TryParse` the zero UUID,
//!   `SQLiteGenericTableHandler.cs` 194-200) or a structured refusal.
//! - **The store's write cuts** (`the_inventory_store_write_cuts_hold_over_
//!   random_text`): 48 rounds of random Unicode through `store_folder` and
//!   `store_item`, read back and compared with the pin's `Substring` and
//!   `Util.TruncateUtf16` rules (`Util.cs` 2338, TB82's replacement) stated
//!   independently of the port.
//! - **The MySQL and PostgreSQL rounds**, when `FERROAN_MYSQL_URL` and
//!   `FERROAN_POSTGRES_URL` name a database carrying the store: the engines'
//!   own column types make the SQLite junk shapes unreachable, so the junk
//!   goes to the text columns within their declared widths, as the sibling
//!   store fuzz does.
//! - **The pure parser rounds** (`the_uuid_and_integer_parsers_answer_the_
//!   probed_rule_over_random_text`): 2048 seeded uuid spellings through the
//!   stores' `omv_uuid` and random integer spellings through the connector's
//!   `parse_i32`, each compared with the acceptance the pin's probes
//!   recorded, stated independently of the port.
//!
//! Expected values come from the reference, never from decoding the fuzz's
//! own input: the fixture's recorded replies, the pin's converter rules at
//! the files above, the write rules at `XInventoryService.cs` 508-753 and
//! 925-950, and the probes `docs/found/Q28a.md`, `Q28d.md` and `Q33d.md`
//! record.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, header},
};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_http::{MAX_QUERY_BYTES, parse_xml_response};
use ferroan_services::groups::omv_uuid;
use ferroan_services::inventory::{
    FAILURE_XML, Folder, InventoryHttp, InventoryService, InventoryStore, Item, SUCCESS_XML,
    StoreError,
};
use ferroan_services::parse_i32;
use tower::ServiceExt;
use uuid::Uuid;

/// The fixed fuzz seed. Every round is reproducible from this one constant;
/// the sub-seeds are offsets of it, so no two tests draw the same sequence.
const SEED: u64 = 0x0576_5EED_C0DE_2026;

/// The number of seeded random HTTP bodies.
const RANDOM_ROUNDS: usize = 1024;

/// The number of seeded SQLite store rounds.
const STORE_ROUNDS: usize = 64;

/// The number of seeded store write rounds.
const WRITE_ROUNDS: usize = 48;

/// The number of pure parser iterations.
const PURE_ROUNDS: usize = 2048;

/// The number of MySQL and PostgreSQL rounds. The engines' own types make
/// most SQLite junk shapes unreachable, so fewer rounds cover the corpus.
const ENGINE_ROUNDS: usize = 16;

/// The reply read ceiling of the fuzz runner. No fuzz reply approaches it:
/// the corpora seed no cell past a few hundred bytes.
const BODY_LIMIT: usize = 64 * 1024 * 1024;

/// The 21 methods the connector's switch lists
/// (`XInventoryInConnector.cs` 130-171): the eleven reads and the ten writes.
const METHODS: &[&str] = &[
    "CREATEUSERINVENTORY",
    "GETINVENTORYSKELETON",
    "GETROOTFOLDER",
    "GETFOLDERFORTYPE",
    "GETFOLDERCONTENT",
    "GETMULTIPLEFOLDERSCONTENT",
    "GETFOLDERITEMS",
    "ADDFOLDER",
    "UPDATEFOLDER",
    "MOVEFOLDER",
    "DELETEFOLDERS",
    "PURGEFOLDER",
    "ADDITEM",
    "UPDATEITEM",
    "MOVEITEMS",
    "DELETEITEMS",
    "GETITEM",
    "GETMULTIPLEITEMS",
    "GETFOLDER",
    "GETACTIVEGESTURES",
    "GETASSETPERMISSIONS",
];

/// The methods the service stores, moves or deletes. The fixture anchor's
/// first-write scan and the random body's identity-field rule both read this
/// one list.
const WRITE_METHODS: &[&str] = &[
    "CREATEUSERINVENTORY",
    "ADDFOLDER",
    "UPDATEFOLDER",
    "MOVEFOLDER",
    "DELETEFOLDERS",
    "PURGEFOLDER",
    "ADDITEM",
    "UPDATEITEM",
    "MOVEITEMS",
    "DELETEITEMS",
];

// --------------------------------------------------------------------- RNG

/// splitmix64: one state word, no allocation per draw, the same generator
/// shape the sibling store fuzz uses.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn pick<'a>(&mut self, slice: &'a [&'a str]) -> &'a str {
        slice[(self.next() as usize) % slice.len()]
    }

    fn uuid(&mut self) -> Uuid {
        let hi = self.next();
        let lo = self.next();
        // Version 4 and the variant bits, as `Uuid::new_v4` sets them, so a
        // seeded id is a real id the keyed reads can address.
        let mut bytes = [0u8; 16];
        bytes[0..8].copy_from_slice(&hi.to_be_bytes());
        bytes[8..16].copy_from_slice(&lo.to_be_bytes());
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Uuid::from_bytes(bytes)
    }
}

// ----------------------------------------------------------------- corpora

/// The `UUID.TryParse` acceptance's edges and every failure spelling the
/// pin's probes recorded (`SQLiteGenericTableHandler.cs` 194-200 and the
/// `docs/found/Q33a.md` run): dashed and compact hex in either case, ASCII
/// space padding on either side, and the braced, `urn:uuid:`, tab-padded,
/// misplaced-dash, bad-hex, short and junk forms that read as the zero UUID.
fn uuid_corpus() -> &'static [&'static str] {
    &[
        "00000000-0000-0000-0000-000000000000",
        "00000000000000000000000000000000",
        "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01",
        "5A7A5A7A-5A7A-4A7A-8A7A-5A7A5A7A5A01",
        "5a7a5a7a5a7a4a7a8a7a5a7a5a7a5a01",
        " 5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01",
        "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01 ",
        "  5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01  ",
        "{5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01}",
        "urn:uuid:5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01",
        "\t5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01",
        "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a0\t",
        "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a0",
        "5a7a5a7-aa7a-4a7a-8a7a-5a7a5a7a5a01",
        "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a0z",
        "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01x",
        "not-a-uuid",
        "",
        " ",
        "NULL",
        "null",
        "0",
        "-1",
    ]
}

/// The integer columns' edges: the .NET parse widths and the whitespace, NUL
/// and separator spellings the probes recorded (`docs/found/Q33d.md`), the
/// wrap and saturation renders of an `int(N)` column, and the values past
/// each width.
fn int_corpus() -> &'static [&'static str] {
    &[
        "0",
        "-1",
        "+7",
        "1",
        "6",
        "8",
        "14",
        "21",
        "42",
        "32767",
        "32768",
        "-32768",
        "-32769",
        "65535",
        "65536",
        "255",
        "256",
        "2147483647",
        "2147483648",
        "-2147483648",
        "-2147483649",
        "4294967295",
        "4294967296",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775808",
        "-9223372036854775809",
        "12abc",
        "1.5",
        "-1.5",
        "1e5",
        "0x10",
        "1,024",
        "1_000",
        "",
        " ",
        "abc",
        " 42 ",
        "\t42",
        "42\u{0}",
        "42\u{0} ",
        "\u{0}42",
        "42 ",
        "\u{a0}42",
        "١٢٣",
        "𝟜",
    ]
}

/// The `bool.Parse` edges the Q28e probe recorded: the two words in any case
/// with NUL and whitespace trimmed from both ends in any interleaving, and
/// the refusals — `1`, `0`, `yes`, the empty text and the controls outside
/// `White_Space`.
fn bool_corpus() -> &'static [&'static str] {
    &[
        "true",
        "True",
        "TRUE",
        "false",
        "False",
        "FALSE",
        "fAlSe",
        "true\u{0}",
        "\u{0}true",
        " true\t",
        "1",
        "0",
        "yes",
        "",
        " ",
        "tr\u{0}ue",
        "true ",
        "\u{1c}true",
        "true\u{200b}",
    ]
}

/// The junk text corpus: control characters, XML specials, LIKE
/// metacharacters, quote shapes, Unicode scripts, astral characters,
/// whitespace-only spellings and the pin's own literals, in the shapes a
/// corrupt or foreign write leaves in a cell.
fn text_corpus() -> &'static [&'static str] {
    &[
        "",
        " ",
        "\t",
        "  padded  ",
        "Q576 Clean Root",
        "My Inventory",
        "&",
        "&amp;",
        "<",
        ">",
        "</ServerResponse>",
        "<![CDATA[x]]>",
        "<!--comment-->",
        "]]>",
        "'",
        "\"",
        "\\",
        "%",
        "_",
        "a%b_c\\d",
        "a;b;c;d;e",
        ";;;",
        ";",
        "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a7a;http://grid.example/;Q576 Creator",
        "\u{1}",
        "\u{7}",
        "\u{7f}",
        "\u{0}",
        "line\nbreak",
        "a\rb",
        "a\r\nb",
        "café",
        "CAFÉ",
        "𝄞 clef",
        "\u{1F98A}",
        "é\u{301}",
        "中文テスト",
        "🇦🇧",
        "\u{200b}",
        "\u{feff}",
        "\u{3000}",
        "\u{00a0}",
        "   \u{3000}\t ",
        "NULL",
        "null",
        "True",
        "0001-01-01 00:00:00",
        "CURRENT_TIMESTAMP",
        "00000000-0000-0000-0000-000000000000 extra",
    ]
}

/// An invalid-UTF-8 blob for the hostile rounds: bytes SQLite stores in a
/// column without conversion and `CAST(... AS BLOB)` keeps byte for byte.
/// The round-unique tail keeps a keyed column from colliding, although the
/// hostile rounds keep blobs out of the key columns.
fn hostile_blob(rng: &mut Rng, round: usize) -> Vec<u8> {
    let mut bytes = vec![0xFFu8, 0xFE, 0x80, 0xC0];
    let len = rng.below(64);
    for _ in 0..len {
        bytes.push(rng.next() as u8);
    }
    bytes.extend_from_slice(format!("-q576-{round:04}").as_bytes());
    bytes
}

/// Seeded random valid-UTF-8 junk: a corpus entry, or random characters
/// including the control and Unicode shapes a foreign write leaves behind.
/// Never contains a NUL except where the corpus put one deliberately.
fn junk_text(rng: &mut Rng) -> String {
    match rng.below(4) {
        0..=2 => rng.pick(text_corpus()).to_string(),
        _ => {
            let mut text = String::new();
            let len = 1 + rng.below(40);
            for _ in 0..len {
                match rng.below(6) {
                    0 => text.push(rng.pick(text_corpus()).chars().next().unwrap_or('x')),
                    1 => text.push(char::from_u32((0x20 + rng.below(0x5F)) as u32).unwrap_or('x')),
                    2 => {
                        text.push(char::from_u32(0x1F300 + rng.below(0x400) as u32).unwrap_or('x'))
                    }
                    3 => text.push_str(rng.pick(&["&", "<", ">", "%", "_", "'", "\""])),
                    4 => text.push('\u{0}'),
                    _ => text.push('x'),
                }
            }
            text
        }
    }
}

/// A junk id text for the round's `Uuid`: one spelling per call, derived from
/// the id or the round so the ids stay unique. Mode 0 answers the exact
/// lowercase text the keyed reads bind; the other modes answer spellings
/// `UUID.TryParse` refuses or reads as the zero UUID, and mode 0's exactness
/// is what the clean rounds' assertions judge.
fn id_text(rng: &mut Rng, id: Uuid, mode: u64, round: usize) -> String {
    let dashed = id.to_string();
    match mode {
        0 => dashed,
        1 => dashed.to_ascii_uppercase(),
        2 => id.as_simple().to_string(),
        3 => format!(" {dashed}"),
        4 => format!("{dashed} "),
        5 => format!("  {dashed}  "),
        6 => format!("{{{dashed}}}"),
        7 => format!("urn:uuid:{dashed}"),
        8 => format!("\t{dashed}"),
        9 => {
            // A misplaced dash: still 36 characters, five dashes in it.
            format!("{}-{}", &dashed[..20], &dashed[21..])
        }
        10 => {
            // Bad hex in the tail.
            let mut chars: Vec<char> = dashed.chars().collect();
            let at = 20 + (round as u64 % (chars.len() as u64 - 20)) as usize;
            chars[at] = 'z';
            chars.into_iter().collect()
        }
        _ => format!("{}-q576-{:04}", rng.pick(uuid_corpus()), round),
    }
}

// ------------------------------------------------------- reference predicates

/// `UUID.TryParse`'s acceptance, stated independently of the port: ASCII
/// space padding at either end, then either 36 characters with hyphens at
/// indexes 8, 13, 18 and 23 and hex elsewhere, or 32 hex digits
/// (`SQLiteGenericTableHandler.cs` 194-200 seeds the zero UUID and parses
/// into it; the rule is the probed one of `UtopiaSkye.OpenMetaverse.Types`
/// 1.2.9). Anything else is the zero UUID.
fn expected_omv_uuid(text: &str) -> Uuid {
    let trimmed = text.trim_matches(' ');
    let bytes = trimmed.as_bytes();
    let dashed = bytes.len() == 36
        && bytes[8] == b'-'
        && bytes[13] == b'-'
        && bytes[18] == b'-'
        && bytes[23] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 8 | 13 | 18 | 23) || byte.is_ascii_hexdigit());
    let compact = bytes.len() == 32 && bytes.iter().all(u8::is_ascii_hexdigit);
    if dashed || compact {
        Uuid::parse_str(trimmed).unwrap_or_else(|_| Uuid::nil())
    } else {
        Uuid::nil()
    }
}

/// `Int32.TryParse`'s acceptance, stated independently of the port: the six
/// ASCII whitespaces and space skipped at the front, trailing NULs then
/// trailing whitespaces stripped, an optional sign, and ASCII digits —
/// nothing else (the round-8 probe of `docs/found/Q33d.md`;
/// `docs/found/Q28d.md` records the write handlers' reads).
fn expected_parse_i32(text: &str) -> Option<i32> {
    let ws = |c: char| matches!(c, '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ');
    let stripped = text
        .trim_start_matches(ws)
        .trim_end_matches('\0')
        .trim_end_matches(ws);
    let digits = stripped.strip_prefix(['+', '-']).unwrap_or(stripped);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    stripped.parse::<i32>().ok()
}

/// `String.Substring(0, units)` as the pin's `StoreFolder` applies it
/// (`SQLiteXInventoryData.cs` 74-75): the first `units` UTF-16 code units,
/// and a cut that lands inside a surrogate pair stores the lone high
/// surrogate as UTF-8, where it becomes U+FFFD (TB82). The standard library's
/// lossy UTF-16 conversion answers exactly that, so the expectation is the
/// rule stated once, not the port's own loop.
fn expected_substring(text: &str, units: usize) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(units).collect::<Vec<u16>>())
}

/// `Util.TruncateUtf16` (`Source/OpenSim.Framework/Util.cs` 2338): at most
/// `units` UTF-16 code units, leaving out a character that would not fit
/// whole instead of storing half of it.
fn expected_truncate(text: &str, units: usize) -> String {
    let mut out = String::new();
    let mut kept = 0usize;
    for ch in text.chars() {
        let width = ch.len_utf16();
        if kept + width > units {
            break;
        }
        kept += width;
        out.push(ch);
    }
    out
}

/// Random text for the write rounds: a mix of the scripts, controls, astral
/// pairs and separators whose UTF-16 widths the cuts must handle.
fn random_cut_text(rng: &mut Rng) -> String {
    let mut text = String::new();
    let len = rng.below(200);
    for _ in 0..len {
        match rng.below(7) {
            0 => text.push(rng.pick(text_corpus()).chars().next().unwrap_or('x')),
            1 => text.push(char::from_u32((0x20 + rng.below(0x5F)) as u32).unwrap_or('x')),
            2 => text.push(char::from_u32(0xA0 + rng.below(0x2000) as u32).unwrap_or('x')),
            3 => text.push(char::from_u32(0x1F300 + rng.below(0x400) as u32).unwrap_or('x')),
            4 => text.push_str(rng.pick(&["&", "<", ">", "'", "\"", ";", "%"])),
            5 => text.push_str(rng.pick(&["\t", "\n", "\r", "\u{1}", "\u{7}"])),
            _ => text.push('x'),
        }
    }
    text
}

// ---------------------------------------------------------- fixture helpers

/// The committed schema the oracle seeds and the replay tests read against.
fn fixture_db() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite/XInventoryStore.db")
}

/// Copy the fixture database into a fresh folder and hand back the path with
/// the guard that removes it.
fn seeded_fixture(tag: &str) -> (PathBuf, ferroan_testkit::TempDir) {
    let dir = ferroan_testkit::TempDir::new(tag);
    let path = dir.path().join("XInventoryStore.db");
    std::fs::copy(fixture_db(), &path).unwrap();
    (path, dir)
}

/// A connection string over a database file.
fn connection(path: &std::path::Path) -> String {
    format!("Data Source={};Version=3;", path.display())
}

/// The recorded pin replies, unhexed.
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("a hex pair")
        })
        .collect()
}

/// The fixture's recorded steps.
fn fixture_steps() -> serde_json::Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/inventory/service.json");
    let value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).expect("the inventory fixture")).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    value
}

/// The one read in the fixture's prefix whose recorded answer is the pin's
/// refusal of a row this store reads: the step's label, the seed step that wrote
/// the row, and the column whose text the answer must carry. That seed writes a
/// NULL `creatorID`; the pin's SQLite handler hands `SetValue` the `DBNull` with
/// no guard (`SQLiteGenericTableHandler.cs` 208), so the connector answers the
/// Failure document, while this store reads the cell as the empty string and
/// answers the item (`docs/found/Q826.md`). One step and one column, and what
/// the rule expects is read out of the recording and never written here, so the
/// expectation cannot drift with the handler.
const DECLARED_READINGS: &[(&str, &str, &str)] = &[(
    "item with a NULL creator",
    "seed the NULL creatorID item",
    "inventoryName",
)];

/// The text one recorded row carries in one column: the seed step's own table
/// snapshot, matched on the id the request names. Neither the text nor the id is
/// written here, so a declared reading is judged against the recording's row.
fn recorded_cell(fixture: &serde_json::Value, request: &str, seed: &str, column: &str) -> String {
    let id = request
        .split('&')
        .find_map(|term| term.strip_prefix("ID="))
        .unwrap_or_else(|| panic!("the request names no id: {request}"));
    let step = fixture["steps"]
        .as_array()
        .expect("the fixture's steps")
        .iter()
        .find(|step| step["label"].as_str() == Some(seed))
        .unwrap_or_else(|| panic!("the fixture has no step labelled {seed}"));
    let rows = step["table"]["items"]
        .as_array()
        .unwrap_or_else(|| panic!("the step {seed} carries no table snapshot"));
    let row = rows
        .iter()
        .find(|row| row["inventoryID"].as_str() == Some(id))
        .unwrap_or_else(|| panic!("the recording's {seed} carries no row with id {id}"));
    row[column]
        .as_str()
        .unwrap_or_else(|| panic!("the recording's row carries no {column}"))
        .to_string()
}

/// Judge one prefix step against a declared reading, and true when the step has
/// a rule and the store answered past the pin's refusal. The answer must carry
/// the text the recording's own row holds in the named column, so a rule cannot
/// be satisfied by another document. The caller asks only where the run answered
/// differently, which is what makes a rule the store never exercises a waiver the
/// firing count below refuses; a step with no rule answers false and is compared
/// byte for byte.
fn declared_reading(
    fixture: &serde_json::Value,
    step: &serde_json::Value,
    label: &str,
    body: &[u8],
) -> bool {
    let Some((_, seed, column)) = DECLARED_READINGS.iter().find(|(own, _, _)| *own == label) else {
        return false;
    };
    let carried = recorded_cell(
        fixture,
        step["body"].as_str().expect("the body"),
        seed,
        column,
    );
    let answered = String::from_utf8_lossy(body);
    assert!(
        answered.contains(&carried),
        "{label}: the answer carries no {column} {carried:?} the recording's {seed} wrote: \
         {answered}"
    );
    // The NULL cell read as the empty string, in the wire element the pin's own
    // encoder writes for the `creatorID` column.
    assert!(
        answered.contains("<CreatorId></CreatorId>"),
        "{label}: the row's NULL text cell did not read as the empty string: {answered}"
    );
    true
}

// ------------------------------------------------------------- HTTP plumbing

/// One request's reply, as the fuzz judges it.
struct Reply {
    status: u16,
    content_type: Option<String>,
    body: Vec<u8>,
}

/// Send one body through the router, shard header optional.
async fn fire(router: &Router, body: Vec<u8>, shard: bool) -> Reply {
    let mut request = Request::post("/xinventory")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if shard {
        request = request.header("X-SecondLife-Shard", "q576-fuzz");
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .expect("the router answers");
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap_or("<invalid>").to_string());
    let body = to_bytes(response.into_body(), BODY_LIMIT)
        .await
        .expect("the reply is readable");
    Reply {
        status,
        content_type,
        body: body.to_vec(),
    }
}

/// The clean rows the HTTP fuzz seeds beside the fixture's: a principal with
/// a root, a child and a trash folder, and two items — an active gesture and
/// a link — over one asset, so every read method has content to answer.
mod clean {
    use uuid::Uuid;

    pub const PRINCIPAL: &str = "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a7a";
    pub const ROOT: &str = "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a01";
    pub const CHILD: &str = "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a02";
    pub const TRASH: &str = "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a03";
    pub const ITEM_GESTURE: &str = "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a11";
    pub const ITEM_LINK: &str = "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a12";
    pub const ASSET: &str = "5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a5a5a99";
    pub const ROOT_NAME: &str = "Q576 Clean Root";
    pub const CHILD_NAME: &str = "Q576 Child";
    pub const GESTURE_NAME: &str = "Q576 Gesture";
    pub const LINK_NAME: &str = "Q576 Link";
    /// The gesture's current permissions, and the link's; the asset
    /// permissions read ORs them (`SQLiteXInventoryData.cs` 225-237).
    pub const GESTURE_PERMS: i32 = 0x1234_5678;
    pub const LINK_PERMS: i32 = 0x7abc_def0;

    /// The statement text with its binds, so the seeder never interpolates.
    pub fn statements() -> Vec<(String, Vec<String>)> {
        let folder = "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) values (?, ?, ?, ?, ?, ?)";
        let item = "insert into inventoryitems (assetID, assetType, inventoryName, inventoryDescription, inventoryNextPermissions, inventoryCurrentPermissions, invType, creatorID, inventoryBasePermissions, inventoryEveryOnePermissions, salePrice, saleType, creationDate, groupID, groupOwned, flags, inventoryID, parentFolderID, avatarID, inventoryGroupPermissions, experienceID) values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";
        let zero = Uuid::nil().to_string();
        vec![
            (
                folder.to_string(),
                vec![
                    ROOT_NAME.to_string(),
                    "8".to_string(),
                    "3".to_string(),
                    ROOT.to_string(),
                    PRINCIPAL.to_string(),
                    zero.clone(),
                ],
            ),
            (
                folder.to_string(),
                vec![
                    CHILD_NAME.to_string(),
                    "6".to_string(),
                    "1".to_string(),
                    CHILD.to_string(),
                    PRINCIPAL.to_string(),
                    ROOT.to_string(),
                ],
            ),
            (
                folder.to_string(),
                vec![
                    "Q576 Trash".to_string(),
                    "14".to_string(),
                    "1".to_string(),
                    TRASH.to_string(),
                    PRINCIPAL.to_string(),
                    ROOT.to_string(),
                ],
            ),
            (
                item.to_string(),
                vec![
                    ASSET.to_string(),
                    "21".to_string(),
                    GESTURE_NAME.to_string(),
                    "  ".to_string(),
                    "0".to_string(),
                    GESTURE_PERMS.to_string(),
                    "21".to_string(),
                    format!("{PRINCIPAL};http://grid.example/;Q576 Creator"),
                    "0".to_string(),
                    "0".to_string(),
                    "0".to_string(),
                    "0".to_string(),
                    "2000".to_string(),
                    zero.clone(),
                    "0".to_string(),
                    "1".to_string(),
                    ITEM_GESTURE.to_string(),
                    CHILD.to_string(),
                    PRINCIPAL.to_string(),
                    "0".to_string(),
                    zero.clone(),
                ],
            ),
            (
                item.to_string(),
                vec![
                    ASSET.to_string(),
                    "24".to_string(),
                    LINK_NAME.to_string(),
                    String::new(),
                    "0".to_string(),
                    LINK_PERMS.to_string(),
                    "21".to_string(),
                    zero.clone(),
                    "0".to_string(),
                    "0".to_string(),
                    "0".to_string(),
                    "0".to_string(),
                    "2000".to_string(),
                    zero.clone(),
                    "0".to_string(),
                    "0".to_string(),
                    ITEM_LINK.to_string(),
                    ROOT.to_string(),
                    PRINCIPAL.to_string(),
                    "0".to_string(),
                    zero,
                ],
            ),
        ]
    }
}

/// Seed the clean rows through a raw pool.
async fn seed_clean(pool: &Pool) {
    let sqlite = pool.sqlite().expect("a SQLite pool");
    for (sql, binds) in clean::statements() {
        let mut query = sqlx::query(&sql);
        for bind in &binds {
            query = query.bind(bind.as_str());
        }
        query.execute(sqlite).await.expect("the clean seed");
    }
}

/// Percent-encode a value for a body term: everything outside the
/// `HttpUtility.UrlEncode` safe set becomes `%HH`, as the pin's decoder
/// reads it back (`ServerUtils`' decode side, probed in Q583).
fn enc(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'!' | b'(' | b')' | b'*' | b'-' | b'.' | b'_')
        {
            out.push(byte as char);
        } else if byte == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

// ------------------------------------------------- test 1: the pin's reads

/// Replay the fixture's read-only prefix — every sql seed and every recorded
/// reply the pin's handler answered before its first write step — and compare
/// each reply byte for byte, except the one read declared in
/// [`DECLARED_READINGS`], whose row the pin's handler refuses and this store
/// answers. This is the harness's proof against C#: if the fixture, the schema
/// copy, the router or the pool are wrong, this fails and the junk phases below
/// prove nothing. The table snapshot a step carries is not re-judged here;
/// `sqlite_inventory_http_matches_the_pin` compares it.
#[tokio::test]
async fn the_fuzz_harness_anchors_on_the_recorded_pin_reads() {
    let (path, dir) = seeded_fixture("ferroan-q576-anchor");
    let conn = connection(&path);
    let mut config = Config::default();
    config.set(
        "InventoryService",
        "LocalServiceModule",
        "OpenSim.Services.InventoryService.dll:XInventoryService",
    );
    config.set(
        "InventoryService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set("InventoryService", "ConnectionString", &conn);
    let http = InventoryHttp::open(&config)
        .await
        .expect("the service opens");
    let pool = Pool::connect(Backend::Sqlite, &conn)
        .await
        .expect("the seed pool connects");
    let router = http.clone().into_router();

    let fixture = fixture_steps();
    let steps = fixture["steps"].as_array().expect("the fixture's steps");
    // The first write step: the first post whose METHOD is one the service
    // stores, moves or deletes. Everything before it is a seed or a read.
    let writes = WRITE_METHODS;
    let first_write = steps
        .iter()
        .position(|step| {
            step["kind"].as_str() == Some("post")
                && step["body"].as_str().is_some_and(|body| {
                    writes.iter().any(|write| {
                        body.split('&')
                            .any(|term| term == format!("METHOD={write}"))
                    })
                })
        })
        .expect("the fixture carries a write");
    let mut reads = 0usize;
    let mut declared: Vec<&str> = Vec::new();
    for step in &steps[..first_write] {
        let label = step["label"].as_str().unwrap_or("a step with no label");
        match step["kind"].as_str().expect("the step kind") {
            "sql" => {
                sqlx::query(step["sql"].as_str().expect("the seed"))
                    .execute(pool.sqlite().expect("a SQLite pool"))
                    .await
                    .expect("the recorded statement");
            }
            "post" => {
                let mut request = Request::post("/xinventory")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
                if step["shard"].as_bool().unwrap_or(false) {
                    request = request.header("X-SecondLife-Shard", "q576-fuzz");
                }
                let response = router
                    .clone()
                    .oneshot(
                        request
                            .body(Body::from(
                                step["body"].as_str().expect("the body").to_owned(),
                            ))
                            .unwrap(),
                    )
                    .await
                    .expect("the router answers");
                assert_eq!(
                    response.status().as_u16() as u64,
                    step["status"].as_u64().expect("the status"),
                    "{label}"
                );
                assert_eq!(
                    response.headers()[header::CONTENT_TYPE],
                    step["contentType"].as_str().expect("the content type"),
                    "{label}"
                );
                let body = to_bytes(response.into_body(), BODY_LIMIT)
                    .await
                    .expect("the reply is readable");
                let expected = unhex(step["reply"].as_str().expect("the recorded reply"));
                // Only where the run answered differently: a rule the store
                // never exercises has to reach the firing count below as a
                // waiver, and not be swallowed by a comparison it passes.
                if body != expected && declared_reading(&fixture, step, label, &body) {
                    declared.push(label);
                } else {
                    assert_eq!(body, expected, "{label}");
                }
                reads += 1;
            }
            other => panic!("{label}: unknown step kind {other}"),
        }
    }
    // The firing guard of the declared readings: a rule naming a step the prefix
    // does not carry, or one the store answers the recording's way, waives a
    // difference nothing observed, so it fails here rather than passing silently.
    for (own, _, _) in DECLARED_READINGS {
        assert!(
            declared.contains(own),
            "the step {own} was declared a reading and the prefix never answered it differently"
        );
    }
    // The non-vacuity guard of the anchor itself: a prefix that replayed
    // nothing would pass, so the read count is held to what the fixture
    // carries before its first write.
    eprintln!(
        "the recorded pin's reads: {reads} replies anchored, {} of them answered past the pin's \
         refusal",
        declared.len()
    );
    assert!(reads >= 80, "the prefix replayed only {reads} reads");
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

// ------------------------------------------- test 2: the HTTP surface fuzz

/// One edge case: the body, the shard flag, the expected status when it is
/// not 200, and the bytes a 200 reply must contain.
struct Case {
    label: &'static str,
    body: Vec<u8>,
    shard: bool,
    status: u16,
    contains: Option<Vec<u8>>,
}

fn case(label: &'static str, body: &str) -> Case {
    Case {
        label,
        body: body.as_bytes().to_vec(),
        shard: false,
        status: 200,
        contains: None,
    }
}

fn case_bytes(label: &'static str, body: Vec<u8>) -> Case {
    Case {
        label,
        body,
        shard: false,
        status: 200,
        contains: None,
    }
}

/// The hand-built edge corpus. Every entry answers one of the connector's
/// structured documents; the `contains` entries are the clean reads whose
/// shape the pin's own conversion rules fix
/// (`XInventoryService.cs` 349-506, `XInventoryInConnector.cs` 252-443).
fn edge_cases() -> Vec<Case> {
    let p = clean::PRINCIPAL;
    let mut cases: Vec<Case> = Vec::new();
    let push = |cases: &mut Vec<Case>, label: &'static str, body: &str| {
        cases.push(case(label, body));
    };

    // The fixture's own failure shapes, re-sent: empty, whitespace, no
    // METHOD, an unknown method, a method as a list, and each method with
    // none of its keys.
    push(&mut cases, "empty body", "");
    push(&mut cases, "whitespace body", "   \t\r\n ");
    push(&mut cases, "no method", &format!("PRINCIPAL={p}"));
    push(&mut cases, "empty method", "METHOD=&PRINCIPAL=x");
    push(&mut cases, "unknown method", "METHOD=NOPE");
    push(&mut cases, "lowercase method", "METHOD=getrootfolder");
    push(&mut cases, "method as a list", "METHOD%5B%5D=GETROOTFOLDER");
    push(
        &mut cases,
        "method with trailing space",
        "METHOD =GETROOTFOLDER",
    );
    for method in METHODS {
        push(
            &mut cases,
            "method with no keys",
            &format!("METHOD={method}"),
        );
    }

    // A byte order mark, which the pin's StreamReader drops, before a valid
    // read that answers the clean root.
    cases.push(Case {
        label: "bom before a valid read",
        body: format!(
            "\u{feff}METHOD=GETROOTFOLDER&PRINCIPAL={}",
            clean::PRINCIPAL
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<Name>Q576 Clean Root</Name>".to_vec()),
    });

    // Invalid UTF-8 in the body: the lossy conversion stands in for the
    // pin's reader, and the result is a structured answer either way.
    cases.push(case_bytes(
        "invalid utf-8 in the principal",
        b"METHOD=GETROOTFOLDER&PRINCIPAL=\xff\xfe\x80".to_vec(),
    ));
    cases.push(case_bytes(
        "invalid utf-8 before the method",
        b"\xc3(METHOD=GETROOTFOLDER".to_vec(),
    ));
    cases.push(case_bytes(
        "encoded surrogates in the principal",
        b"METHOD=GETROOTFOLDER&PRINCIPAL=%ED%A0%80%ED%A0%81".to_vec(),
    ));

    // Every uuid column of every read, over the failure spellings: the
    // TryParse reads answer the zero UUID's document and the constructor
    // reads answer Failure, as the fixture's bad-principal steps record.
    for spelling in uuid_corpus() {
        push(
            &mut cases,
            "root with a spelled principal",
            &format!("METHOD=GETROOTFOLDER&PRINCIPAL={}", enc(spelling)),
        );
        push(
            &mut cases,
            "skeleton with a spelled principal",
            &format!("METHOD=GETINVENTORYSKELETON&PRINCIPAL={}", enc(spelling)),
        );
        push(
            &mut cases,
            "create with a spelled principal",
            &format!("METHOD=CREATEUSERINVENTORY&PRINCIPAL={}", enc(spelling)),
        );
    }

    // The folder-type casts: the wrap values the fixture records
    // (`XInventoryInConnector.cs` 302-303 over an `sbyte` enum).
    for type_text in [
        "8", "264", "-248", "255", "-1", "0", "6", "14", "abc", "", " 8 ", "8\u{0}",
    ] {
        push(
            &mut cases,
            "folder for a type spelling",
            &format!(
                "METHOD=GETFOLDERFORTYPE&PRINCIPAL={p}&TYPE={}",
                enc(type_text)
            ),
        );
    }

    // The multi-id reads' COUNT edges: negative, zero, past the bound, past
    // the i32 width, non-numeric, missing, and a list.
    for count in [
        "-1",
        "0",
        "1",
        "2",
        "4096",
        "4097",
        "2147483647",
        "2147483648",
        "abc",
        "",
    ] {
        push(
            &mut cases,
            "multiple content with a count spelling",
            &format!(
                "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&COUNT={}&FOLDERS={}",
                count,
                enc(&format!("{},{}", clean::ROOT, clean::CHILD))
            ),
        );
    }
    push(
        &mut cases,
        "multiple content with no count",
        &format!("METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&FOLDERS=x"),
    );
    push(
        &mut cases,
        "multiple content with a list count",
        &format!("METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&COUNT%5B%5D=2&FOLDERS=x"),
    );
    // The id list against the count: more parseable ids than the count is
    // the pin's IndexOutOfRangeException, fewer leave zero tails, a repeated
    // key overwrites.
    push(
        &mut cases,
        "multiple content, ids past the count",
        &format!(
            "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&COUNT=1&FOLDERS={}%2C{}",
            clean::ROOT,
            clean::CHILD
        ),
    );
    push(
        &mut cases,
        "multiple content, ids under the count",
        &format!(
            "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&COUNT=4&FOLDERS={}",
            clean::ROOT
        ),
    );
    push(
        &mut cases,
        "multiple content, a junk id between two real ones",
        &format!(
            "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&COUNT=3&FOLDERS={}%2Cjunk%2C{}",
            clean::ROOT,
            clean::CHILD
        ),
    );
    push(
        &mut cases,
        "multiple content, folders as a list",
        &format!(
            "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&COUNT=2&FOLDERS%5B%5D={}&FOLDERS%5B%5D={}",
            clean::ROOT,
            clean::CHILD
        ),
    );
    push(
        &mut cases,
        "multiple content, the folders key as a plain key over a junk list",
        &format!(
            "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&COUNT=1&FOLDERS%5B%5D=junk&FOLDERS={}",
            clean::ROOT
        ),
    );

    // GETMULTIPLEITEMS: the empty list, a missing key, junk parts, a past-
    // the-bound list, and the missing and bad principals.
    push(
        &mut cases,
        "multiple items, empty",
        &format!("METHOD=GETMULTIPLEITEMS&PRINCIPAL={p}&ITEMS="),
    );
    push(
        &mut cases,
        "multiple items, no items key",
        &format!("METHOD=GETMULTIPLEITEMS&PRINCIPAL={p}"),
    );
    push(
        &mut cases,
        "multiple items, junk parts",
        &format!(
            "METHOD=GETMULTIPLEITEMS&PRINCIPAL={p}&ITEMS=junk,,{},not-a-uuid",
            clean::ITEM_GESTURE
        ),
    );
    push(
        &mut cases,
        "multiple items, past the bound",
        &format!(
            "METHOD=GETMULTIPLEITEMS&PRINCIPAL={p}&ITEMS={}",
            "a,".repeat(5000)
        ),
    );
    push(
        &mut cases,
        "multiple items, a bad principal",
        "METHOD=GETMULTIPLEITEMS&PRINCIPAL=not-a-uuid&ITEMS=x",
    );
    push(
        &mut cases,
        "multiple items, no principal",
        &format!("METHOD=GETMULTIPLEITEMS&ITEMS={}", clean::ITEM_GESTURE),
    );

    // The list-cast writes: a plain key is the InvalidCastException the
    // pin's catch answers Failure for, and the pairings of MOVEITEMS.
    push(
        &mut cases,
        "delete folders, folders as a plain key",
        &format!("METHOD=DELETEFOLDERS&PRINCIPAL={p}&FOLDERS=junk"),
    );
    push(
        &mut cases,
        "delete folders, a junk entry",
        &format!(
            "METHOD=DELETEFOLDERS&PRINCIPAL={p}&FOLDERS%5B%5D=junk&FOLDERS%5B%5D={}",
            clean::ROOT
        ),
    );
    push(
        &mut cases,
        "delete items, items as a plain key",
        &format!("METHOD=DELETEITEMS&PRINCIPAL={p}&ITEMS=junk"),
    );
    push(
        &mut cases,
        "move items, no lists",
        &format!("METHOD=MOVEITEMS&PRINCIPAL={p}&IDLIST=x&DESTLIST=y"),
    );
    push(
        &mut cases,
        "move items, a short destination list",
        &format!(
            "METHOD=MOVEITEMS&PRINCIPAL={p}&IDLIST%5B%5D={}&IDLIST%5B%5D={}&DESTLIST%5B%5D={}",
            clean::ITEM_GESTURE,
            clean::ITEM_LINK,
            clean::CHILD
        ),
    );
    push(
        &mut cases,
        "move items, a junk id between two real ones",
        &format!(
            "METHOD=MOVEITEMS&PRINCIPAL={p}&IDLIST%5B%5D={}&IDLIST%5B%5D=junk&IDLIST%5B%5D={}&DESTLIST%5B%5D={}&DESTLIST%5B%5D={}",
            clean::ITEM_GESTURE,
            clean::ITEM_LINK,
            clean::CHILD,
            clean::ROOT
        ),
    );

    // The percent-encoding battery: the %u form, a surrogate pair, a lone
    // low surrogate, the separators encoded, a double encoding, and a lone
    // percent.
    push(
        &mut cases,
        "a type in the %u form",
        &format!("METHOD=GETFOLDERFORTYPE&PRINCIPAL={p}&TYPE=%u0038"),
    );
    push(
        &mut cases,
        "a surrogate pair in the name",
        &format!(
            "METHOD=GETFOLDERCONTENT&PRINCIPAL={p}&FOLDER={}&X=%uD83D%uDE00",
            clean::ROOT
        ),
    );
    push(
        &mut cases,
        "a lone low surrogate",
        &format!(
            "METHOD=GETFOLDERCONTENT&PRINCIPAL={p}&FOLDER={}&X=%udf00",
            clean::ROOT
        ),
    );
    push(
        &mut cases,
        "encoded separators",
        &format!("METHOD=GETROOTFOLDER&PRINCIPAL%3D{p}%26X=1"),
    );
    push(
        &mut cases,
        "a double encoding",
        "METHOD=GETROOTFOLDER&PRINCIPAL=%2535a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a7a",
    );
    push(
        &mut cases,
        "a lone percent",
        "METHOD=GETROOTFOLDER&PRINCIPAL=%",
    );
    push(
        &mut cases,
        "a bad %u escape",
        "METHOD=GETROOTFOLDER&PRINCIPAL=%uZZZZ",
    );
    push(
        &mut cases,
        "a plus as a space",
        &format!("METHOD=GETROOTFOLDER&PRINCIPAL={}+junk", clean::PRINCIPAL),
    );

    // The field-count bound: 5000 distinct keys refuse at `http.fields`
    // before the method is read, and the document is the Failure's.
    push(
        &mut cases,
        "past the field count",
        &format!(
            "METHOD=GETROOTFOLDER&PRINCIPAL={p}&{}",
            (0..5000)
                .map(|index| format!("K{index}=v"))
                .collect::<Vec<_>>()
                .join("&")
        ),
    );

    // The body caps: one byte past `http.query-bytes` is 413, and a body at
    // the cap is parsed and answered 200.
    cases.push(Case {
        label: "a body past the query cap",
        body: format!(
            "METHOD=GETROOTFOLDER&PRINCIPAL={}",
            "x".repeat(MAX_QUERY_BYTES)
        )
        .into_bytes(),
        shard: false,
        status: 413,
        contains: None,
    });
    cases.push(Case {
        label: "a body at the query cap",
        body: format!(
            "METHOD=GETROOTFOLDER&PRINCIPAL={}{}",
            p,
            "x".repeat(MAX_QUERY_BYTES - 31 - p.len())
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: None,
    });

    // The shard header: 403 text/plain with an empty body, unless the
    // section allows script requests (`ServiceAuth.Create`'s rule, as for
    // POST /assets).
    cases.push(Case {
        label: "the shard header",
        body: format!("METHOD=GETROOTFOLDER&PRINCIPAL={p}").into_bytes(),
        shard: true,
        status: 403,
        contains: None,
    });

    // The clean reads: the shapes the pin's conversion rules fix.
    cases.push(Case {
        label: "the clean root",
        body: format!("METHOD=GETROOTFOLDER&PRINCIPAL={p}").into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<Name>Q576 Clean Root</Name>".to_vec()),
    });
    cases.push(Case {
        label: "the clean skeleton",
        body: format!("METHOD=GETINVENTORYSKELETON&PRINCIPAL={p}").into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"folder_0".to_vec()),
    });
    cases.push(Case {
        label: "the clean folder content",
        body: format!(
            "METHOD=GETFOLDERCONTENT&PRINCIPAL={p}&FOLDER={}",
            clean::ROOT
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<Name>Q576 Child</Name>".to_vec()),
    });
    cases.push(Case {
        label: "the clean folder items",
        body: format!(
            "METHOD=GETFOLDERITEMS&PRINCIPAL={p}&FOLDER={}",
            clean::CHILD
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<Name>Q576 Gesture</Name>".to_vec()),
    });
    cases.push(Case {
        label: "the clean item, whose creator cell splits",
        body: format!("METHOD=GETITEM&ID={}", clean::ITEM_GESTURE).into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<CreatorId>5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a7a</CreatorId>".to_vec()),
    });
    cases.push(Case {
        label: "the clean multiple items",
        body: format!(
            "METHOD=GETMULTIPLEITEMS&PRINCIPAL={p}&ITEMS={}%2C{}",
            clean::ITEM_GESTURE,
            clean::ITEM_LINK
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<Name>Q576 Link</Name>".to_vec()),
    });
    cases.push(Case {
        label: "the clean multiple folders content",
        body: format!(
            "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={p}&COUNT=2&FOLDERS={}%2C{}",
            clean::ROOT,
            clean::CHILD
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<FID>".to_vec()),
    });
    cases.push(Case {
        label: "the clean folder",
        body: format!("METHOD=GETFOLDER&ID={}", clean::CHILD).into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<Name>Q576 Child</Name>".to_vec()),
    });
    cases.push(Case {
        label: "the clean folder for the root type",
        body: format!("METHOD=GETFOLDERFORTYPE&PRINCIPAL={p}&TYPE=8").into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<Name>Q576 Clean Root</Name>".to_vec()),
    });
    cases.push(Case {
        label: "the clean active gestures",
        body: format!("METHOD=GETACTIVEGESTURES&PRINCIPAL={p}").into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<Name>Q576 Gesture</Name>".to_vec()),
    });
    cases.push(Case {
        label: "the clean asset permissions",
        body: format!(
            "METHOD=GETASSETPERMISSIONS&PRINCIPAL={p}&ASSET={}",
            clean::ASSET
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(
            format!(
                "<RESULT>{}</RESULT>",
                clean::GESTURE_PERMS | clean::LINK_PERMS
            )
            .into_bytes(),
        ),
    });

    // The clean writes: each answers its BoolResult or its compact document,
    // and the ones the pin's write rules fix are judged by what they leave.
    let added_folder = Uuid::new_v4().to_string();
    cases.push(Case {
        label: "add a folder of the plain type",
        body: format!(
            "METHOD=ADDFOLDER&ParentID={}&Type=-1&Version=3&Name={}&Owner={}&ID={}",
            clean::ROOT,
            enc("Q576 Added"),
            clean::PRINCIPAL,
            added_folder
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    cases.push(Case {
        label: "update the trash folder at its stored version",
        body: format!(
            "METHOD=UPDATEFOLDER&ParentID={}&Type=14&Version=1&Name={}&Owner={}&ID={}",
            clean::ROOT,
            enc("Q576 Trash"),
            clean::PRINCIPAL,
            clean::TRASH
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    cases.push(Case {
        label: "update the trash folder below its stored version",
        body: format!(
            "METHOD=UPDATEFOLDER&ParentID={}&Type=14&Version=0&Name={}&Owner={}&ID={}",
            clean::ROOT,
            enc("Q576 Trash"),
            clean::PRINCIPAL,
            clean::TRASH
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(FAILURE_XML.to_vec()),
    });
    cases.push(Case {
        label: "move the child under the root it is already under",
        body: format!(
            "METHOD=MOVEFOLDER&ParentID={}&ID={}&PRINCIPAL={}",
            clean::ROOT,
            clean::CHILD,
            clean::PRINCIPAL
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    cases.push(Case {
        label: "purge the trash folder",
        body: format!("METHOD=PURGEFOLDER&ID={}", clean::TRASH).into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    let fresh = Uuid::new_v4();
    cases.push(Case {
        label: "create a fresh inventory",
        body: format!("METHOD=CREATEUSERINVENTORY&PRINCIPAL={fresh}").into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    cases.push(Case {
        label: "create the same inventory again",
        body: format!("METHOD=CREATEUSERINVENTORY&PRINCIPAL={fresh}").into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>False</RESULT>".to_vec()),
    });
    let added_item = Uuid::new_v4().to_string();
    cases.push(Case {
        label: "add an item over every field",
        body: format!(
            "METHOD=ADDITEM&AssetID={}&AssetType=21&Name={}&Owner={}&ID={}&InvType=21&Folder={}&CreatorId={}&CreatorData={}&Description={}&NextPermissions=42&CurrentPermissions=42&BasePermissions=42&EveryOnePermissions=42&GroupPermissions=42&GroupID={}&GroupOwned=true&SalePrice=0&SaleType=1&Flags=1&CreationDate=2000&ExperienceID={}",
            clean::ASSET,
            enc("Q576 Added Item"),
            clean::PRINCIPAL,
            added_item,
            clean::CHILD,
            enc("q576-creator"),
            enc(""),
            enc("a description"),
            Uuid::nil(),
            Uuid::nil(),
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    cases.push(Case {
        label: "update an item whose inv type differs, the repair writes the stored one back",
        body: format!(
            "METHOD=UPDATEITEM&AssetID={}&AssetType=21&Name={}&Owner={}&ID={}&InvType=99&Folder={}&CreatorId={}&CreatorData={}&Description={}&NextPermissions=42&CurrentPermissions=42&BasePermissions=42&EveryOnePermissions=42&GroupPermissions=42&GroupID={}&GroupOwned=true&SalePrice=0&SaleType=1&Flags=1&CreationDate=2000",
            clean::ASSET,
            enc(clean::GESTURE_NAME),
            clean::PRINCIPAL,
            clean::ITEM_GESTURE,
            clean::CHILD,
            enc("q576-creator"),
            enc(""),
            enc("a description"),
            Uuid::nil(),
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    cases.push(Case {
        label: "the repaired item still carries the stored inv type",
        body: format!("METHOD=GETITEM&ID={}", clean::ITEM_GESTURE).into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<InvType>21</InvType>".to_vec()),
    });
    cases.push(Case {
        label: "move the link item to the child folder",
        body: format!(
            "METHOD=MOVEITEMS&PRINCIPAL={p}&IDLIST%5B%5D={}&DESTLIST%5B%5D={}",
            clean::ITEM_LINK,
            clean::CHILD
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    cases.push(Case {
        label: "delete the link item alone",
        body: format!(
            "METHOD=DELETEITEMS&PRINCIPAL={p}&ITEMS%5B%5D={}",
            clean::ITEM_LINK
        )
        .into_bytes(),
        shard: false,
        status: 200,
        contains: Some(b"<RESULT>True</RESULT>".to_vec()),
    });
    // The ONLYIFTRASH readings: absent is true, "0" and a case-insensitive
    // "false" are false, and every other value — the empty one included —
    // is true. Every variant of this loop purges and deletes the Trash
    // folder the walk admits, so it runs after the writes above that judge
    // a folder still standing.
    for only in [
        "0", "false", "FALSE", "False", "", "1", "true", "True", "yes", " junk ",
    ] {
        push(
            &mut cases,
            "delete folders with an only-if-trash spelling",
            &format!(
                "METHOD=DELETEFOLDERS&PRINCIPAL={p}&FOLDERS%5B%5D={}&ONLYIFTRASH={}",
                clean::TRASH,
                enc(only)
            ),
        );
    }

    // Every write field read through a throwing parse answers Failure when
    // it is malformed, and the folder write's fields are the pin's read
    // order over (`XInventoryInConnector.cs` 772-816).
    for (key, bad) in [
        ("ParentID", "not-a-uuid"),
        ("Type", "32768"),
        ("Version", "65536"),
        ("Name", ""),
        ("Owner", "{5a7a5a7a-5a7a-4a7a-8a7a-5a7a5a7a5a7a}"),
        ("ID", "short"),
    ] {
        let mut body = format!(
            "METHOD=ADDFOLDER&ParentID={}&Type=6&Version=1&Name={}&Owner={}&ID={}",
            clean::ROOT,
            enc("Q576 Bad"),
            clean::PRINCIPAL,
            Uuid::new_v4()
        );
        // Replace the one field with the bad spelling; an empty `Name`
        // removes the key, which is the absent-key Failure.
        if bad.is_empty() && key == "Name" {
            body = body.replace("&Name=", "&NameRemoved=");
        } else {
            body = body.replace(&format!("&{key}="), &format!("&{key}={bad}&X="));
        }
        push(&mut cases, "an add folder with one bad field", &body);
    }
    for (key, bad) in [
        ("AssetID", "not-a-uuid"),
        ("AssetType", "1.5"),
        ("Name", ""),
        ("Owner", "not-a-uuid"),
        ("ID", "not-a-uuid"),
        ("InvType", "abc"),
        ("Folder", "not-a-uuid"),
        ("CreatorId", ""),
        ("CreatorData", ""),
        ("Description", ""),
        ("NextPermissions", "4294967296"),
        ("CurrentPermissions", "-1"),
        ("BasePermissions", "1,024"),
        ("EveryOnePermissions", "1_0"),
        ("GroupPermissions", "0x10"),
        ("GroupID", "not-a-uuid"),
        ("GroupOwned", "yes"),
        ("SalePrice", "2147483648"),
        ("SaleType", "256"),
        ("Flags", "-1"),
        ("CreationDate", ""),
    ] {
        let mut body = format!(
            "METHOD=ADDITEM&AssetID={}&AssetType=21&Name={}&Owner={}&ID={}&InvType=21&Folder={}&CreatorId={}&CreatorData={}&Description={}&NextPermissions=42&CurrentPermissions=42&BasePermissions=42&EveryOnePermissions=42&GroupPermissions=42&GroupID={}&GroupOwned=true&SalePrice=0&SaleType=1&Flags=1&CreationDate=2000",
            clean::ASSET,
            enc("Q576 Bad Item"),
            clean::PRINCIPAL,
            Uuid::new_v4(),
            clean::CHILD,
            enc("q576-creator"),
            enc(""),
            enc("a description"),
            Uuid::nil(),
        );
        if bad.is_empty() {
            // The empty spelling: drop the key entirely, the absent-key
            // Failure of the pin's required reads.
            body = body.replace(&format!("&{key}="), "&Removed=");
        } else {
            body = body.replace(&format!("&{key}="), &format!("&{key}={bad}&X="));
        }
        push(&mut cases, "an add item with one bad field", &body);
    }

    cases
}

/// The seeded random body and what the fuzz knows about it.
struct Meta {
    method: Option<String>,
}

/// The plausible-read values: the clean ids and the fixture's, which the
/// random phase may read freely but must never delete, move or update.
fn seeded_read_values() -> Vec<String> {
    vec![
        clean::PRINCIPAL.to_string(),
        clean::ROOT.to_string(),
        clean::CHILD.to_string(),
        clean::TRASH.to_string(),
        clean::ITEM_GESTURE.to_string(),
        clean::ITEM_LINK.to_string(),
        clean::ASSET.to_string(),
        "11111111-1111-4111-8111-111111111111".to_string(),
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb".to_string(),
        Uuid::nil().to_string(),
    ]
}

/// One seeded random body: 80% the plausible shape over a known method, 20%
/// junk over a known or unknown method. A body over a write method draws its
/// identity fields — the principal, every id key and the id lists — from the
/// generator alone, or from junk text that cannot parse to a uuid at all:
/// never from the seeded read values, and never from the uuid corpus, whose
/// spellings resolve to the clean root. No random body can therefore name a
/// row the canaries judge, whatever the seed draws. The canaries at the end
/// of the test are the witness that the rule holds.
fn random_body(rng: &mut Rng) -> (Vec<u8>, Meta) {
    let plausible = rng.below(5) != 0;
    let method = if plausible || rng.below(10) != 0 {
        Some(rng.pick(METHODS).to_string())
    } else {
        None
    };
    // The identity rule below hangs on whether the drawn method writes.
    let is_write = method
        .as_deref()
        .is_some_and(|method| WRITE_METHODS.contains(&method));
    let mut terms: Vec<String> = Vec::new();
    if let Some(method) = &method {
        terms.push(format!("METHOD={method}"));
    }
    let seeded = seeded_read_values();
    let value = |rng: &mut Rng| -> String {
        if is_write {
            // A write method's identity fields never name a seeded row: the
            // plausible draw is a fresh uuid, and the junk draw's texts
            // cannot parse to one.
            if plausible {
                rng.uuid().to_string()
            } else {
                match rng.below(3) {
                    0 => junk_text(rng),
                    _ => rng.uuid().to_string(),
                }
            }
        } else if plausible {
            match rng.below(3) {
                0 => rng.pick(uuid_corpus()).to_string(),
                1 => seeded[(rng.next() as usize) % seeded.len()].clone(),
                _ => rng.uuid().to_string(),
            }
        } else {
            match rng.below(3) {
                0 => rng.pick(uuid_corpus()).to_string(),
                1 => junk_text(rng),
                _ => rng.uuid().to_string(),
            }
        }
    };
    let int_value = |rng: &mut Rng| -> String {
        if plausible && rng.below(2) == 0 {
            rng.pick(&[
                "0",
                "1",
                "2",
                "6",
                "8",
                "14",
                "21",
                "42",
                "2000",
                "305419896",
            ])
            .to_string()
        } else {
            rng.pick(int_corpus()).to_string()
        }
    };
    let field_count = if plausible {
        1 + rng.below(6)
    } else {
        rng.below(9)
    };
    for _ in 0..field_count {
        let key = match rng.below(4) {
            0 => rng
                .pick(&[
                    "PRINCIPAL",
                    "FOLDER",
                    "ID",
                    "ITEMS",
                    "FOLDERS",
                    "COUNT",
                    "TYPE",
                    "ASSET",
                ])
                .to_string(),
            1 => rng
                .pick(&[
                    "ParentID",
                    "Owner",
                    "Name",
                    "AssetID",
                    "AssetType",
                    "InvType",
                    "CreatorId",
                    "CreatorData",
                    "Description",
                ])
                .to_string(),
            2 => rng
                .pick(&[
                    "Version",
                    "NextPermissions",
                    "CurrentPermissions",
                    "BasePermissions",
                    "EveryOnePermissions",
                    "GroupPermissions",
                    "GroupID",
                    "GroupOwned",
                    "SalePrice",
                    "SaleType",
                    "Flags",
                    "CreationDate",
                    "ExperienceID",
                    "ONLYIFTRASH",
                ])
                .to_string(),
            _ => format!("K{}", rng.below(100)),
        };
        // The list form, which the `(List<string>)` casts and the
        // `METHOD`/key reads answer differently.
        let list = !plausible && rng.below(4) == 0;
        let raw = match key.as_str() {
            "PRINCIPAL" | "FOLDER" | "ID" | "ASSET" | "Owner" | "ParentID" | "AssetID"
            | "GroupID" | "ExperienceID" | "Folder" => value(rng),
            "COUNT"
            | "Type"
            | "AssetType"
            | "InvType"
            | "Version"
            | "NextPermissions"
            | "CurrentPermissions"
            | "BasePermissions"
            | "EveryOnePermissions"
            | "GroupPermissions"
            | "SalePrice"
            | "SaleType"
            | "Flags"
            | "CreationDate" => int_value(rng),
            "GroupOwned" => rng.pick(bool_corpus()).to_string(),
            "ONLYIFTRASH" => rng.pick(&["0", "1", "false", "true", ""]).to_string(),
            "Name" | "CreatorId" | "CreatorData" | "Description" => {
                if plausible {
                    rng.pick(&["Q576 Random", "My Inventory", "x"]).to_string()
                } else {
                    junk_text(rng)
                }
            }
            "ITEMS" | "FOLDERS" | "IDLIST" | "DESTLIST" => {
                let parts = 1 + rng.below(4) as usize;
                (0..parts)
                    .map(|_| {
                        if is_write {
                            if plausible {
                                rng.uuid().to_string()
                            } else {
                                value(rng)
                            }
                        } else if plausible && rng.below(2) == 0 {
                            seeded[(rng.next() as usize) % seeded.len()].clone()
                        } else if plausible {
                            rng.uuid().to_string()
                        } else {
                            value(rng)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            }
            _ => value(rng),
        };
        if list {
            for part in raw.split(',') {
                terms.push(format!("{}%5B%5D={}", key, enc(part)));
            }
        } else if plausible && rng.below(8) == 0 {
            // A term whose value is percent-encoded whole.
            terms.push(format!("{}={}", key, enc(&raw)));
        } else if !plausible && rng.below(10) == 0 {
            // A term with no `=` at all, and one with a raw separator
            // inside the value.
            if rng.below(2) == 0 {
                terms.push(key.clone());
            } else {
                terms.push(format!("{key}={raw}&injected=1"));
            }
        } else {
            terms.push(format!("{key}={raw}"));
        }
    }
    let body = terms.join("&").into_bytes();
    (body, Meta { method })
}

/// The HTTP surface fuzz: every body answers one of the connector's
/// structured documents, every method answers a non-Failure document on a
/// clean request, and the clean reads' canaries hold at the end.
#[tokio::test]
async fn the_xinventory_surface_answers_a_structured_document_to_every_body() {
    let (path, dir) = seeded_fixture("ferroan-q576-http");
    let conn = connection(&path);
    let mut config = Config::default();
    config.set(
        "InventoryService",
        "LocalServiceModule",
        "OpenSim.Services.InventoryService.dll:XInventoryService",
    );
    config.set(
        "InventoryService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set("InventoryService", "ConnectionString", &conn);
    let http = InventoryHttp::open(&config)
        .await
        .expect("the service opens");
    let seed_pool = Pool::connect(Backend::Sqlite, &conn)
        .await
        .expect("the seed pool connects");
    seed_clean(&seed_pool).await;
    let router = http.clone().into_router();

    // What the run must show: every method exercised, and one non-Failure
    // reply per method over the edge corpus's clean cases.
    let mut exercised: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut non_failure_by_method: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut structured = 0usize;
    let mut non_failure = 0usize;

    let judge = |label: &str,
                 reply: &Reply,
                 method: Option<&str>,
                 expected_status: u16,
                 contains: Option<&[u8]>,
                 exercised: &mut std::collections::BTreeSet<String>,
                 non_failure_by_method: &mut std::collections::BTreeMap<String, usize>,
                 structured: &mut usize,
                 non_failure: &mut usize| {
        if let Some(method) = method {
            exercised.insert(method.to_string());
        }
        assert_eq!(
            reply.status, expected_status,
            "{label}: the status was {} and not {expected_status}",
            reply.status
        );
        if expected_status != 200 {
            // The 413 carries no body and the 403 an empty text/plain one.
            assert!(reply.body.is_empty(), "{label}: a refused body was sent");
            if expected_status == 403 {
                assert_eq!(
                    reply.content_type.as_deref(),
                    Some("text/plain"),
                    "{label}: the refusal's content type"
                );
            }
            return;
        }
        assert_eq!(
            reply.content_type.as_deref(),
            Some("application/xml"),
            "{label}: the content type"
        );
        let body = &reply.body;
        assert!(
            body.starts_with(b"<?xml version=\"1.0\"?>")
                && body.windows(15).any(|w| w == b"<ServerResponse"),
            "{label}: the reply is not one of the connector's documents: {:?}",
            String::from_utf8_lossy(&body[..body.len().min(200)])
        );
        if body != FAILURE_XML {
            *non_failure += 1;
            if let Some(method) = method {
                *non_failure_by_method.entry(method.to_string()).or_default() += 1;
            }
        }
        if body != FAILURE_XML && body != SUCCESS_XML {
            let text = std::str::from_utf8(body)
                .unwrap_or_else(|error| panic!("{label}: the reply is not UTF-8: {error}"));
            assert!(
                parse_xml_response(text).is_ok(),
                "{label}: the reply does not parse as XML"
            );
        }
        if let Some(needle) = contains {
            assert!(
                body.windows(needle.len()).any(|window| window == needle),
                "{label}: the reply does not carry {needle:?}: {:?}",
                String::from_utf8_lossy(&body[..body.len().min(400)])
            );
        }
        *structured += 1;
    };

    let cases = edge_cases();
    eprintln!("the xinventory edge corpus: {} bodies", cases.len());
    for case in &cases {
        let method = case
            .body
            .split(|byte| *byte == b'&')
            .map(|term| term.to_vec())
            .find_map(|term| {
                let text = String::from_utf8_lossy(&term).into_owned();
                text.strip_prefix("METHOD=")
                    .map(|method| method.to_string())
            });
        let reply = fire(&router, case.body.clone(), case.shard).await;
        judge(
            case.label,
            &reply,
            method.as_deref(),
            case.status,
            case.contains.as_deref(),
            &mut exercised,
            &mut non_failure_by_method,
            &mut structured,
            &mut non_failure,
        );
    }

    let mut rng = Rng(SEED ^ 0x5176_0002);
    for round in 0..RANDOM_ROUNDS {
        let (body, meta) = random_body(&mut rng);
        let reply = fire(&router, body, false).await;
        judge(
            &format!("random body {round}"),
            &reply,
            meta.method.as_deref(),
            200,
            None,
            &mut exercised,
            &mut non_failure_by_method,
            &mut structured,
            &mut non_failure,
        );
    }

    // The coverage floors: every method exercised, and one non-Failure
    // reply per method — the edge corpus carries a clean case for each of
    // the 21, so a method that only ever answers Failure is red here.
    for method in METHODS {
        assert!(
            exercised.contains(*method),
            "the corpus never exercised {method}"
        );
        assert!(
            non_failure_by_method.get(*method).copied().unwrap_or(0) >= 1,
            "{method} only ever answered the Failure document"
        );
    }
    eprintln!(
        "the xinventory fuzz: {} edge bodies and {RANDOM_ROUNDS} random bodies \
         fired, {structured} answered a 200 document, {non_failure} of those \
         something other than the failure document",
        cases.len()
    );
    assert!(
        non_failure >= 100,
        "only {non_failure} of {structured} replies were non-Failure"
    );

    // The canaries: the clean reads still answer the seeded shapes after
    // every body above has run.
    for (label, body, needle) in [
        (
            "the root canary",
            format!("METHOD=GETROOTFOLDER&PRINCIPAL={}", clean::PRINCIPAL),
            b"<Name>Q576 Clean Root</Name>".as_slice(),
        ),
        (
            "the gesture canary",
            format!("METHOD=GETACTIVEGESTURES&PRINCIPAL={}", clean::PRINCIPAL),
            b"<Name>Q576 Gesture</Name>".as_slice(),
        ),
        (
            "the child canary",
            format!(
                "METHOD=GETFOLDERITEMS&PRINCIPAL={}&FOLDER={}",
                clean::PRINCIPAL,
                clean::CHILD
            ),
            b"<Name>Q576 Gesture</Name>".as_slice(),
        ),
    ] {
        let reply = fire(&router, body.into_bytes(), false).await;
        assert_eq!(reply.status, 200, "{label}: the status");
        assert!(
            reply
                .body
                .windows(needle.len())
                .any(|window| window == needle),
            "{label}: the reply does not carry {needle:?}: {:?}",
            String::from_utf8_lossy(&reply.body[..reply.body.len().min(400)])
        );
    }

    seed_pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}
// ------------------------------------------------- test 3: store row decoding

/// A round's mode: every third round of each kind, deterministic from the
/// round index so the corpus covers all three.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Clean,
    Junk,
    Hostile,
}

fn mode_of(round: usize) -> Mode {
    match round % 3 {
        0 => Mode::Clean,
        1 => Mode::Junk,
        _ => Mode::Hostile,
    }
}

/// One bound value of a seed statement: text, or bytes for the hostile
/// rounds. The key columns never take a blob, so a round's rows stay
/// addressable and its cleanup deletes by text.
#[derive(Clone)]
enum Bind {
    Text(String),
    Blob(Vec<u8>),
}

/// Run one seed statement with its binds, in order.
async fn seed_stmt(raw: &Pool, sql: &str, binds: &[Bind]) {
    let sqlite = raw.sqlite().expect("a SQLite pool");
    let mut query = sqlx::query(sql);
    for bind in binds {
        query = match bind {
            Bind::Text(text) => query.bind(text.as_str()),
            Bind::Blob(bytes) => query.bind(bytes.as_slice()),
        };
    }
    query.execute(sqlite).await.expect("seed the round");
}

/// The folder seed statement, in the table's column order.
const SEED_FOLDER: &str = "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) values (?, ?, ?, ?, ?, ?)";

/// The item seed statement, in the table's column order.
const SEED_ITEM: &str = "insert into inventoryitems (assetID, assetType, inventoryName, inventoryDescription, inventoryNextPermissions, inventoryCurrentPermissions, invType, creatorID, inventoryBasePermissions, inventoryEveryOnePermissions, salePrice, saleType, creationDate, groupID, groupOwned, flags, inventoryID, parentFolderID, avatarID, inventoryGroupPermissions, experienceID) values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// One round's seeded rows, with the exact decode a clean round's read must
/// answer. The junk and hostile rounds keep the texts they seeded for the
/// round-trip assertions, and the blobs never enter a keyed column.
struct Round {
    mode: Mode,
    principal: Uuid,
    agent: String,
    asset: Uuid,
    // Folder A, the round's keyed row.
    a_id: Uuid,
    a_id_text: String,
    a_name_text: Option<String>,
    a_kind: i32,
    a_version: i32,
    // Folder B, a child of A.
    b_id_text: String,
    // Item one, under A, with the pin's `;` creator cell and a whitespace
    // description the service's conversions answer.
    i_id: Uuid,
    i_id_text: String,
    i_name_text: Option<String>,
    i_creator_text: Option<String>,
    i_perms: i32,
    // Item two, the active gesture under B.
    g_id: Uuid,
    g_id_text: String,
}

/// A content cell of one round: clean values in the clean mode, junk text
/// otherwise, and an invalid-UTF-8 blob now and then in the hostile mode.
fn content_cell(rng: &mut Rng, round: usize, mode: Mode) -> (Bind, Option<String>) {
    match mode {
        Mode::Clean => (Bind::Text(String::new()), None),
        Mode::Junk => {
            let text = junk_text(rng);
            (Bind::Text(text.clone()), Some(text))
        }
        Mode::Hostile => {
            if rng.below(3) == 0 {
                (Bind::Blob(hostile_blob(rng, round)), None)
            } else {
                let text = junk_text(rng);
                (Bind::Text(text.clone()), Some(text))
            }
        }
    }
}

/// An integer cell: the clean value in the clean mode, a drawn spelling
/// otherwise. SQLite keeps the drawn text in an INTEGER-affinity column when
/// it is not numeric, and the read answers it or refuses the row.
fn int_cell(rng: &mut Rng, mode: Mode, clean: &str) -> String {
    if mode == Mode::Clean {
        clean.to_string()
    } else {
        rng.pick(int_corpus()).to_string()
    }
}

/// Seed one round's two folders and two items.
async fn seed_round(raw: &Pool, rng: &mut Rng, round: usize) -> Round {
    let mode = mode_of(round);
    let principal = rng.uuid();
    let id_mode = if mode == Mode::Clean {
        0
    } else {
        rng.below(12)
    };
    let a_id = rng.uuid();
    let b_id = rng.uuid();
    let i_id = rng.uuid();
    let g_id = rng.uuid();
    let asset = rng.uuid();
    let agent = id_text(rng, principal, id_mode, round);
    let a_id_text = id_text(rng, a_id, id_mode, round);
    let b_id_text = id_text(rng, b_id, id_mode, round);
    let i_id_text = id_text(rng, i_id, id_mode, round);
    let g_id_text = id_text(rng, g_id, id_mode, round);

    let clean_name = format!("q576-clean-name-{round:04}");
    let (a_name, a_name_text) = if mode == Mode::Clean {
        (Bind::Text(clean_name.clone()), Some(clean_name.clone()))
    } else {
        content_cell(rng, round, mode)
    };
    let b_name = if mode == Mode::Clean {
        Bind::Text(format!("q576-clean-child-{round:04}"))
    } else {
        content_cell(rng, round, mode).0
    };
    let (i_name, i_name_text) = if mode == Mode::Clean {
        (
            Bind::Text(format!("q576-clean-item-{round:04}")),
            Some(format!("q576-clean-item-{round:04}")),
        )
    } else {
        content_cell(rng, round, mode)
    };
    let i_desc: Bind = if mode == Mode::Clean {
        Bind::Text("  \u{3000} ".to_string())
    } else {
        content_cell(rng, round, mode).0
    };
    // The creator cell: the clean round's carries the pin's `;` form the
    // service splits (`InventoryItemBase.cs` 124-158); the others draw.
    let (i_creator, i_creator_text) = if mode == Mode::Clean {
        let cell = format!("{principal};http://grid.example/;Q576 Creator");
        (Bind::Text(cell.clone()), Some(cell))
    } else {
        content_cell(rng, round, mode)
    };
    let g_name = if mode == Mode::Clean {
        Bind::Text(format!("q576-clean-gesture-{round:04}"))
    } else {
        content_cell(rng, round, mode).0
    };

    let a_kind_cell = int_cell(rng, mode, "8");
    let a_version_cell = int_cell(rng, mode, "3");
    let i_asset_type_cell = int_cell(rng, mode, "21");
    let i_inv_type_cell = int_cell(rng, mode, "21");
    let i_perms = 0x1234_5678;
    let i_perms_cell = int_cell(rng, mode, "305419896");
    let i_flags_cell = int_cell(rng, mode, "0");
    let g_flags_cell = int_cell(rng, mode, "1");
    let zero = Uuid::nil().to_string();

    let a_kind_decoded = a_kind_cell.parse().unwrap_or(8);
    let a_version_decoded = a_version_cell.parse().unwrap_or(3);

    seed_stmt(
        raw,
        SEED_FOLDER,
        &[
            a_name.clone(),
            Bind::Text(a_kind_cell.clone()),
            Bind::Text(a_version_cell.clone()),
            Bind::Text(a_id_text.clone()),
            Bind::Text(agent.clone()),
            Bind::Text(zero.clone()),
        ],
    )
    .await;
    seed_stmt(
        raw,
        SEED_FOLDER,
        &[
            b_name.clone(),
            Bind::Text(int_cell(rng, mode, "6")),
            Bind::Text(int_cell(rng, mode, "1")),
            Bind::Text(b_id_text.clone()),
            Bind::Text(agent.clone()),
            Bind::Text(a_id_text.clone()),
        ],
    )
    .await;
    seed_stmt(
        raw,
        SEED_ITEM,
        &[
            Bind::Text(asset.to_string()),
            Bind::Text(i_asset_type_cell),
            i_name.clone(),
            i_desc.clone(),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(i_perms_cell.clone()),
            Bind::Text(i_inv_type_cell),
            i_creator.clone(),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "2000")),
            Bind::Text(zero.clone()),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(i_flags_cell),
            Bind::Text(i_id_text.clone()),
            Bind::Text(a_id_text.clone()),
            Bind::Text(agent.clone()),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(zero.clone()),
        ],
    )
    .await;
    seed_stmt(
        raw,
        SEED_ITEM,
        &[
            Bind::Text(asset.to_string()),
            Bind::Text(int_cell(rng, mode, "21")),
            g_name.clone(),
            Bind::Text(String::new()),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "21")),
            Bind::Text(zero.clone()),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(int_cell(rng, mode, "2000")),
            Bind::Text(zero.clone()),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(g_flags_cell),
            Bind::Text(g_id_text.clone()),
            Bind::Text(b_id_text.clone()),
            Bind::Text(agent.clone()),
            Bind::Text(int_cell(rng, mode, "0")),
            Bind::Text(zero),
        ],
    )
    .await;
    Round {
        mode,
        principal,
        agent,
        asset,
        a_id,
        a_id_text,
        a_name_text,
        a_kind: a_kind_decoded,
        a_version: a_version_decoded,
        b_id_text,
        i_id,
        i_id_text,
        i_name_text,
        i_creator_text,
        i_perms,
        g_id,
        g_id_text,
    }
}

/// Delete one round's rows. The keyed columns are text in every mode, so
/// the cleanup binds the exact seeded spellings.
async fn unseed_round(raw: &Pool, round: &Round) {
    for (table, column, values) in [
        (
            "inventoryfolders",
            "folderID",
            vec![round.a_id_text.clone(), round.b_id_text.clone()],
        ),
        (
            "inventoryitems",
            "inventoryID",
            vec![round.i_id_text.clone(), round.g_id_text.clone()],
        ),
    ] {
        let marks = values.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!("DELETE FROM {table} WHERE {column} IN ({marks})");
        let sqlite = raw.sqlite().expect("a SQLite pool");
        let mut query = sqlx::query(&sql);
        for value in &values {
            query = query.bind(value.as_str());
        }
        query.execute(sqlite).await.expect("unseed the round");
    }
}

/// Judge one store read: `Ok` answers its rows, and every refusal is one of
/// the store's structured variants. A panic anywhere in the decode path is
/// the failure this test exists to catch, and the test binary dying is how
/// it presents.
fn judge_read<T: Clone>(
    label: &str,
    result: &Result<Vec<T>, StoreError>,
    ok_reads: &mut usize,
    refusals: &mut usize,
) -> Vec<T> {
    match result {
        Ok(rows) => {
            *ok_reads += 1;
            rows.clone()
        }
        Err(error) => {
            *refusals += 1;
            assert!(
                matches!(
                    error,
                    StoreError::Row(_)
                        | StoreError::Db(_)
                        | StoreError::Limit
                        | StoreError::Field
                        | StoreError::NoFields
                ),
                "{label}: the refusal is not structured: {error:?}"
            );
            Vec::new()
        }
    }
}

/// Judge one scalar store read the same way.
fn judge_scalar<T>(
    label: &str,
    result: &Result<T, StoreError>,
    ok_reads: &mut usize,
    refusals: &mut usize,
) {
    match result {
        Ok(_) => *ok_reads += 1,
        Err(error) => {
            *refusals += 1;
            assert!(
                matches!(
                    error,
                    StoreError::Row(_)
                        | StoreError::Db(_)
                        | StoreError::Limit
                        | StoreError::Field
                        | StoreError::NoFields
                ),
                "{label}: the refusal is not structured: {error:?}"
            );
        }
    }
}

/// The SQLite store's row decoding over the whole read matrix the service
/// makes, in clean, junk and hostile rounds.
#[tokio::test]
async fn the_inventory_store_row_decoding_answers_structured_results() {
    let (path, dir) = seeded_fixture("ferroan-q576-store");
    let conn = connection(&path);
    let raw = Pool::connect(Backend::Sqlite, &conn)
        .await
        .expect("the seed pool connects");
    let mut rng = Rng(SEED ^ 0x570E_0003);
    let mut ok_reads = 0usize;
    let mut refusals = 0usize;
    let mut exact_clean = 0usize;
    let mut hostile_refusals = 0usize;

    for round in 0..STORE_ROUNDS {
        let seeded = seed_round(&raw, &mut rng, round).await;
        let store_pool = Pool::connect(Backend::Sqlite, &conn)
            .await
            .expect("the store pool connects");
        let store = InventoryStore::open(store_pool).expect("the store opens");
        let label = format!("round {round} ({:?})", seeded.mode);

        // The folder matrix: the keyed reads, the field reads, the case
        // variants, and the refusals the field list itself earns.
        let a_rows = judge_read(
            &format!("{label}: folders by id"),
            &store
                .get_folders(&["folderID"], &[seeded.a_id_text.as_str()])
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        if seeded.mode == Mode::Clean {
            assert_eq!(a_rows.len(), 1, "{label}: the clean folder read");
            let row = &a_rows[0];
            assert_eq!(
                row.folder_name,
                seeded.a_name_text.clone().unwrap_or_default()
            );
            assert_eq!(row.kind, seeded.a_kind);
            assert_eq!(row.version, seeded.a_version);
            assert_eq!(row.folder_id, seeded.a_id);
            assert_eq!(row.agent_id, seeded.principal);
            assert_eq!(row.parent_folder_id, Uuid::nil());
            exact_clean += 1;
        } else if let Some(row) = a_rows.first() {
            // The junk and hostile rounds: a read that answered kept the
            // text cell exactly as seeded, the pin's text rule.
            if let Some(text) = &seeded.a_name_text {
                assert_eq!(
                    &row.folder_name, text,
                    "{label}: the folder name did not round-trip"
                );
            }
            assert_eq!(row.agent_id, expected_omv_uuid(&seeded.agent));
        }
        judge_read(
            &format!("{label}: folders by the child's parent"),
            &store
                .get_folders(&["parentFolderID"], &[seeded.a_id_text.as_str()])
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        // The agent read projects every column of the table, so a hostile
        // round whose folders carry a blob in any content cell refuses here
        // with a structured error; the refusal counter is the witness.
        let refusals_before = refusals;
        judge_read(
            &format!("{label}: folders by agent"),
            &store
                .get_folders(&["agentID"], &[seeded.agent.as_str()])
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        if seeded.mode == Mode::Hostile && refusals > refusals_before {
            hostile_refusals += 1;
        }
        judge_read(
            &format!("{label}: folders with the case variant"),
            &store
                .get_folders(&["FOLDERID"], &[seeded.a_id_text.as_str()])
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        let bad_field = store
            .get_folders(&["NoSuchColumn"], &[seeded.a_id_text.as_str()])
            .await;
        assert!(
            matches!(bad_field, Err(StoreError::Field)),
            "{label}: a name that is not a column was not refused: {bad_field:?}"
        );
        refusals += 1;
        let empty_fields = store.get_folders(&[], &[]).await;
        assert!(
            matches!(empty_fields, Err(StoreError::NoFields)),
            "{label}: the empty field list was not refused: {empty_fields:?}"
        );
        refusals += 1;
        let mismatch = store
            .get_folders(
                &["folderID"],
                &[seeded.a_id_text.as_str(), seeded.b_id_text.as_str()],
            )
            .await;
        assert!(
            matches!(&mismatch, Ok(rows) if rows.is_empty()),
            "{label}: unequal lengths did not match nothing: {mismatch:?}"
        );
        ok_reads += 1;

        // The item matrix: the keyed reads, the gesture and permission
        // reads, and the same refusals.
        let i_rows = judge_read(
            &format!("{label}: items by id"),
            &store
                .get_items(&["inventoryID"], &[seeded.i_id_text.as_str()])
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        if seeded.mode == Mode::Clean {
            assert_eq!(i_rows.len(), 1, "{label}: the clean item read");
            let row = &i_rows[0];
            assert_eq!(row.inventory_name, format!("q576-clean-item-{round:04}"));
            assert_eq!(row.asset_id, seeded.asset);
            assert_eq!(row.inventory_id, seeded.i_id);
            assert_eq!(row.avatar_id, seeded.principal);
            assert_eq!(row.parent_folder_id, seeded.a_id);
            assert_eq!(row.asset_type, 21);
            assert_eq!(row.flags, 0);
            exact_clean += 1;
        } else if let Some(row) = i_rows.first() {
            if let Some(text) = &seeded.i_name_text {
                assert_eq!(
                    &row.inventory_name, text,
                    "{label}: the item name did not round-trip"
                );
            }
            if let Some(text) = &seeded.i_creator_text {
                assert_eq!(
                    &row.creator_id, text,
                    "{label}: the creator cell did not round-trip"
                );
            }
            assert_eq!(row.inventory_id, expected_omv_uuid(&seeded.i_id_text));
        }
        judge_read(
            &format!("{label}: items by avatar"),
            &store
                .get_items(&["avatarID"], &[seeded.agent.as_str()])
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        judge_read(
            &format!("{label}: items by the gesture's parent"),
            &store
                .get_items(&["parentFolderID"], &[seeded.b_id_text.as_str()])
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        judge_read(
            &format!("{label}: items by asset type"),
            &store.get_items(&["assetType"], &["21"]).await,
            &mut ok_reads,
            &mut refusals,
        );
        judge_read(
            &format!("{label}: items with the case variant"),
            &store
                .get_items(&["INVENTORYID"], &[seeded.i_id_text.as_str()])
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        let gestures = judge_read(
            &format!("{label}: active gestures"),
            &store.get_active_gestures(seeded.principal).await,
            &mut ok_reads,
            &mut refusals,
        );
        if seeded.mode == Mode::Clean {
            assert_eq!(gestures.len(), 1, "{label}: the clean gesture read");
            assert_eq!(gestures[0].inventory_id, seeded.g_id);
            exact_clean += 1;
        }
        let permissions = store
            .get_asset_permissions(seeded.principal, seeded.asset)
            .await;
        judge_scalar(
            &format!("{label}: asset permissions"),
            &permissions,
            &mut ok_reads,
            &mut refusals,
        );
        if seeded.mode == Mode::Clean {
            // The OR of the two rows the asset has: item one's permissions
            // and the gesture's zero (`SQLiteXInventoryData.cs` 225-237).
            assert_eq!(
                permissions.unwrap_or(-1),
                seeded.i_perms,
                "{label}: the clean permissions OR"
            );
        }

        // The service's conversions over the same rows: the reads that run
        // `ConvertToOpenSim`, the creator split and the description rule.
        let service_pool = Pool::connect(Backend::Sqlite, &conn)
            .await
            .expect("the service pool connects");
        let service_store = InventoryStore::open(service_pool).expect("the service store opens");
        let service = InventoryService::new(std::sync::Arc::new(service_store), true);
        let root = service.get_root_folder(seeded.principal).await;
        match (&root, seeded.mode) {
            (Ok(Some(view)), Mode::Clean) => {
                assert_eq!(view.name, seeded.a_name_text.clone().unwrap_or_default());
                exact_clean += 1;
            }
            (Ok(None), Mode::Clean) => panic!(
                "{label}: the clean root read answered none; the agent cell is {:?}",
                seeded.agent
            ),
            _ => {}
        }
        judge_read(
            &format!("{label}: the service's skeleton"),
            &service
                .get_inventory_skeleton(seeded.principal)
                .await
                .map(|folders| folders.unwrap_or_default()),
            &mut ok_reads,
            &mut refusals,
        );
        let content = service
            .get_folder_content(seeded.principal, seeded.a_id)
            .await;
        match (&content, seeded.mode) {
            (Ok(collection), Mode::Clean) => {
                assert_eq!(collection.folders.len(), 1, "{label}: the clean content");
                assert_eq!(
                    collection.items.len(),
                    1,
                    "{label}: the clean content items"
                );
                let item = &collection.items[0];
                // `InventoryItemBase.cs` 124-158: the `;` cell splits into
                // the id, the data head and the name, and the whitespace
                // description is the empty string.
                assert_eq!(
                    item.creator_id,
                    seeded.principal.to_string(),
                    "{label}: the creator cell's head"
                );
                assert_eq!(
                    item.creator_data, "http://grid.example/;Q576 Creator",
                    "{label}: the creator cell's data"
                );
                assert_eq!(
                    item.description,
                    String::new(),
                    "{label}: the whitespace description"
                );
                exact_clean += 1;
            }
            _ => {
                if content.is_err() {
                    refusals += 1;
                    assert!(
                        matches!(
                            content,
                            Err(StoreError::Row(_))
                                | Err(StoreError::Db(_))
                                | Err(StoreError::Limit)
                        ),
                        "{label}: the content refusal is not structured"
                    );
                } else {
                    ok_reads += 1;
                }
            }
        }
        judge_read(
            &format!("{label}: the service's gestures"),
            &service.get_active_gestures(seeded.principal).await,
            &mut ok_reads,
            &mut refusals,
        );

        store.close().await;
        unseed_round(&raw, &seeded).await;
    }

    // The floors: the clean rounds answer their exact values, the refusals
    // are real, and a sixth of the rounds at least saw a hostile read
    // refuse (a hostile round whose reads all answered Ok would mean the
    // blob never reached a decoder, and the round proves nothing).
    eprintln!(
        "the store rounds: {STORE_ROUNDS} rounds, {ok_reads} Ok reads, \
         {refusals} structured refusals, {exact_clean} exact clean assertions, \
         {hostile_refusals} hostile rounds refused"
    );
    assert!(
        exact_clean >= STORE_ROUNDS / 3,
        "only {exact_clean} exact clean assertions over {STORE_ROUNDS} rounds"
    );
    assert!(
        ok_reads >= STORE_ROUNDS,
        "only {ok_reads} Ok reads over {STORE_ROUNDS} rounds"
    );
    assert!(
        refusals >= STORE_ROUNDS,
        "only {refusals} structured refusals"
    );
    assert!(
        hostile_refusals >= STORE_ROUNDS / 6,
        "the hostile rounds never refused: {hostile_refusals}"
    );

    raw.close().await;
    dir.assert_removed();
}

// ------------------------------------------------ test 4: the store's cuts

/// The store's write cuts over random text: the folder name through
/// `Substring(0, 64)` with TB82's replacement, the item name and description
/// through `Util.TruncateUtf16`, the creator cell uncut, and the integer
/// and uuid columns at their extremes and round-tripping.
#[tokio::test]
async fn the_inventory_store_write_cuts_hold_over_random_text() {
    let (path, dir) = seeded_fixture("ferroan-q576-cuts");
    let conn = connection(&path);
    let raw = Pool::connect(Backend::Sqlite, &conn)
        .await
        .expect("the seed pool connects");
    let pool = Pool::connect(Backend::Sqlite, &conn)
        .await
        .expect("the store pool connects");
    let store = InventoryStore::open(pool).expect("the store opens");
    let mut rng = Rng(SEED ^ 0x4307_0005);
    let extremes = [0i32, -1, 6, 8, 14, 21, i32::MIN, i32::MAX];

    for round in 0..WRITE_ROUNDS {
        let name = random_cut_text(&mut rng);
        let id = rng.uuid();
        let agent = rng.uuid();
        let kind = extremes[(rng.next() as usize) % extremes.len()];
        let version = (rng.next() % 1000) as i32;
        store
            .store_folder(&Folder {
                folder_name: name.clone(),
                kind,
                version,
                folder_id: id,
                agent_id: agent,
                parent_folder_id: Uuid::nil(),
            })
            .await
            .expect("the folder stores");
        let folders = store
            .get_folders(&["folderID"], &[id.to_string().as_str()])
            .await;
        let folders = judge_read(
            &format!("write round {round}: the folder read back"),
            &folders,
            &mut 0usize,
            &mut 0usize,
        );
        assert_eq!(
            folders.len(),
            1,
            "write round {round}: the folder read back"
        );
        let folder = &folders[0];
        assert_eq!(
            folder.folder_name,
            expected_substring(&name, 64),
            "write round {round}: the folder name cut"
        );
        assert!(
            folder.folder_name.encode_utf16().count() <= 64,
            "write round {round}: the cut name passed 64 UTF-16 units"
        );
        assert_eq!(
            folder.kind, kind,
            "write round {round}: the kind round-trip"
        );
        assert_eq!(
            folder.version, version,
            "write round {round}: the version round-trip"
        );
        assert_eq!(
            folder.folder_id, id,
            "write round {round}: the id round-trip"
        );
        assert_eq!(
            folder.agent_id, agent,
            "write round {round}: the agent round-trip"
        );

        let item_name = random_cut_text(&mut rng);
        let description = random_cut_text(&mut rng);
        let creator = match rng.below(4) {
            0 => "a;b;c;d;e".to_string(),
            1 => ";;;".to_string(),
            2 => format!("{};http://grid.example/;Q576 Creator", rng.uuid()),
            _ => random_cut_text(&mut rng),
        };
        let item_id = rng.uuid();
        let asset = rng.uuid();
        let perms = (rng.next() as i32) | 1;
        store
            .store_item(&Item {
                asset_id: asset,
                asset_type: (rng.next() % 30) as i32,
                inventory_name: item_name.clone(),
                inventory_description: description.clone(),
                inventory_next_permissions: perms,
                inventory_current_permissions: perms,
                inv_type: (rng.next() % 30) as i32,
                creator_id: creator.clone(),
                inventory_base_permissions: perms,
                inventory_everyone_permissions: perms,
                sale_price: (rng.next() % 1000) as i32,
                sale_type: (rng.next() % 300) as i32,
                creation_date: (rng.next() % 100_000) as i32,
                group_id: rng.uuid(),
                group_owned: (rng.next() % 2) as i32,
                flags: (rng.next() % 4) as i32,
                inventory_id: item_id,
                parent_folder_id: id,
                avatar_id: agent,
                inventory_group_permissions: perms,
                experience_id: Uuid::nil(),
            })
            .await
            .expect("the item stores");
        let items = store
            .get_items(&["inventoryID"], &[item_id.to_string().as_str()])
            .await;
        let items = judge_read(
            &format!("write round {round}: the item read back"),
            &items,
            &mut 0usize,
            &mut 0usize,
        );
        assert_eq!(items.len(), 1, "write round {round}: the item read back");
        let item = &items[0];
        assert_eq!(
            item.inventory_name,
            expected_truncate(&item_name, 64),
            "write round {round}: the item name cut"
        );
        assert_eq!(
            item.inventory_description,
            expected_truncate(&description, 128),
            "write round {round}: the description cut"
        );
        assert_eq!(
            item.creator_id, creator,
            "write round {round}: the creator cell is not cut at the pin"
        );
        assert_eq!(item.asset_id, asset, "write round {round}: the asset");
        assert_eq!(
            item.inventory_id, item_id,
            "write round {round}: the item id"
        );
        assert_eq!(item.parent_folder_id, id, "write round {round}: the parent");

        // Clean up the round's rows so the database does not grow.
        sqlx::query("DELETE FROM inventoryfolders WHERE folderID = ?")
            .bind(id.to_string())
            .execute(raw.sqlite().expect("a SQLite pool"))
            .await
            .expect("the folder deletes");
        sqlx::query("DELETE FROM inventoryitems WHERE inventoryID = ?")
            .bind(item_id.to_string())
            .execute(raw.sqlite().expect("a SQLite pool"))
            .await
            .expect("the item deletes");
    }

    // One round past every width: a 1 MiB creator cell, which the pin does
    // not cut and SQLite does not bound, must store and read back whole —
    // the row bound admits it, and the read copies it once.
    let huge = "x".repeat(1024 * 1024);
    let huge_id = rng.uuid();
    store
        .store_item(&Item {
            asset_id: huge_id,
            asset_type: 21,
            inventory_name: String::new(),
            inventory_description: String::new(),
            inventory_next_permissions: 0,
            inventory_current_permissions: 0,
            inv_type: 21,
            creator_id: huge.clone(),
            inventory_base_permissions: 0,
            inventory_everyone_permissions: 0,
            sale_price: 0,
            sale_type: 0,
            creation_date: 0,
            group_id: Uuid::nil(),
            group_owned: 0,
            flags: 1,
            inventory_id: huge_id,
            parent_folder_id: Uuid::nil(),
            avatar_id: Uuid::nil(),
            inventory_group_permissions: 0,
            experience_id: Uuid::nil(),
        })
        .await
        .expect("the huge item stores");
    let read_back = store
        .get_items(&["inventoryID"], &[huge_id.to_string().as_str()])
        .await;
    let read_back = judge_read(
        "the huge cell read back",
        &read_back,
        &mut 0usize,
        &mut 0usize,
    );
    assert_eq!(read_back.len(), 1, "the huge cell read back");
    assert_eq!(
        read_back[0].creator_id.len(),
        huge.len(),
        "the huge creator cell did not round-trip whole"
    );

    store.close().await;
    raw.close().await;
    dir.assert_removed();
}

// --------------------------------------------- tests 5 and 6: the engines

/// Junk text for the engine rounds: inside the declared widths, BMP only —
/// MySQL's `utf8mb3` cannot hold an astral character — and without a NUL,
/// which PostgreSQL's text refuses.
fn engine_junk_text(rng: &mut Rng, max: usize) -> String {
    let mut text = String::new();
    let len = 1 + rng.below(max as u64);
    for _ in 0..len {
        match rng.below(4) {
            0 => text.push(rng.pick(text_corpus()).chars().next().unwrap_or('x')),
            1 => text.push(char::from_u32(0x20 + rng.below(0x2000) as u32).unwrap_or('x')),
            2 => text.push_str(rng.pick(&["&", "<", ">", "%", "_", "'", "\"", ";"])),
            _ => text.push('x'),
        }
    }
    text.chars()
        .filter(|ch| *ch != '\0' && (*ch as u32) < 0x10_000)
        .take(max)
        .collect()
}

/// A non-uuid text for an engine's `char(36)` column: at most 36 characters
/// so `STRICT_TRANS_TABLES` admits it, and round-unique so the keyed reads
/// and the cleanup address one row.
fn engine_junk_id(rng: &mut Rng, round: usize) -> String {
    match rng.below(2) {
        0 => format!("zzzzzzzz-zzzz-zzzz-zzzz-{:012x}", round),
        _ => format!("not-a-uuid-{round:04}"),
    }
}

/// The MySQL store's row decoding: the engine's own types make the SQLite
/// junk shapes unreachable — `STRICT_TRANS_TABLES` refuses junk in an
/// integer column and `utf8mb3` refuses an astral character — so the junk
/// goes to the text columns within their declared widths and to the
/// `char(36)` columns as non-uuid text, as the sibling store fuzz does. The
/// integer columns stay in range, and every read answers `Ok` with the
/// seeded text or a structured refusal.
#[tokio::test]
async fn the_mysql_inventory_row_decoding_answers_structured_results() {
    let Ok(url) = std::env::var("FERROAN_MYSQL_URL") else {
        eprintln!("FERROAN_MYSQL_URL is unset; the MySQL inventory fuzz was not run");
        return;
    };
    let raw_pool = Pool::connect_sqlx_url(&url)
        .await
        .expect("the MySQL seed pool connects");
    raw_pool
        .require_stores(&["InventoryStore"])
        .await
        .expect("the InventoryStore schema");
    let store_pool = Pool::connect_sqlx_url(&url)
        .await
        .expect("the MySQL store pool connects");
    store_pool
        .require_stores(&["InventoryStore"])
        .await
        .expect("the InventoryStore schema");
    let store = InventoryStore::open(store_pool).expect("the store opens");
    assert_eq!(store.backend(), Backend::Mysql, "the MySQL store");
    let mut rng = Rng(SEED ^ 0x05B1_0008);
    let mut ok_reads = 0usize;
    let mut refusals = 0usize;

    for round in 0..ENGINE_ROUNDS {
        let mode = if round % 2 == 0 {
            Mode::Clean
        } else {
            Mode::Junk
        };
        let folder_id = if mode == Mode::Clean {
            rng.uuid().to_string()
        } else {
            engine_junk_id(&mut rng, round)
        };
        let item_id = if mode == Mode::Clean {
            rng.uuid().to_string()
        } else {
            engine_junk_id(&mut rng, round + 1000)
        };
        let agent = rng.uuid().to_string();
        let asset = rng.uuid();
        let name = if mode == Mode::Clean {
            format!("q576-my-{round:04}")
        } else {
            engine_junk_text(&mut rng, 64)
        };
        let item_name = if mode == Mode::Clean {
            format!("q576-mi-{round:04}")
        } else {
            engine_junk_text(&mut rng, 64)
        };
        let description = if mode == Mode::Clean {
            String::new()
        } else {
            engine_junk_text(&mut rng, 128)
        };
        let creator = if mode == Mode::Clean {
            agent.clone()
        } else {
            engine_junk_text(&mut rng, 255)
        };
        let mysql = raw_pool.mysql().cloned().expect("a MySQL pool");
        sqlx::query(
            "INSERT INTO inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) \
             VALUES (?, 8, 1, ?, ?, ?)",
        )
        .bind(name.as_str())
        .bind(folder_id.as_str())
        .bind(agent.as_str())
        .bind(Uuid::nil().to_string())
        .execute(&mysql)
        .await
        .expect("the MySQL folder seeds");
        sqlx::query(
            "INSERT INTO inventoryitems (assetID, assetType, inventoryName, inventoryDescription, \
             inventoryNextPermissions, inventoryCurrentPermissions, invType, creatorID, \
             inventoryBasePermissions, inventoryEveryOnePermissions, salePrice, saleType, \
             creationDate, groupID, groupOwned, flags, inventoryID, parentFolderID, avatarID, \
             inventoryGroupPermissions, experienceID) \
             VALUES (?, 21, ?, ?, 0, 0, 21, ?, 0, 0, 0, 0, 2000, ?, 0, 1, ?, ?, ?, 0, ?)",
        )
        .bind(asset.to_string())
        .bind(item_name.as_str())
        .bind(description.as_str())
        .bind(creator.as_str())
        .bind(Uuid::nil().to_string())
        .bind(item_id.as_str())
        .bind(folder_id.as_str())
        .bind(agent.as_str())
        .bind(Uuid::nil().to_string())
        .execute(&mysql)
        .await
        .expect("the MySQL item seeds");

        let label = format!("mysql round {round} ({mode:?})");
        let folders = store
            .get_folders(&["folderID"], &[folder_id.as_str()])
            .await;
        let folders = judge_read(
            &format!("{label}: folders"),
            &folders,
            &mut ok_reads,
            &mut refusals,
        );
        if mode == Mode::Clean {
            assert_eq!(folders.len(), 1, "{label}: the clean folder read");
            assert_eq!(folders[0].folder_name, name, "{label}: the clean name");
        } else if let Some(folder) = folders.first() {
            assert_eq!(folder.folder_name, name, "{label}: the name round-trip");
        }
        let items = store.get_items(&["inventoryID"], &[item_id.as_str()]).await;
        let items = judge_read(
            &format!("{label}: items"),
            &items,
            &mut ok_reads,
            &mut refusals,
        );
        if mode == Mode::Clean {
            assert_eq!(items.len(), 1, "{label}: the clean item read");
            assert_eq!(
                items[0].inventory_name, item_name,
                "{label}: the clean item name"
            );
            assert_eq!(items[0].creator_id, creator, "{label}: the clean creator");
        } else if let Some(item) = items.first() {
            assert_eq!(
                item.inventory_name, item_name,
                "{label}: the item name round-trip"
            );
            assert_eq!(item.creator_id, creator, "{label}: the creator round-trip");
            assert_eq!(
                item.inventory_description, description,
                "{label}: the description round-trip"
            );
        }
        judge_read(
            &format!("{label}: active gestures"),
            &store
                .get_active_gestures(Uuid::parse_str(&agent).expect("the agent"))
                .await,
            &mut ok_reads,
            &mut refusals,
        );
        judge_scalar(
            &format!("{label}: asset permissions"),
            &store
                .get_asset_permissions(Uuid::parse_str(&agent).expect("the agent"), asset)
                .await,
            &mut ok_reads,
            &mut refusals,
        );

        sqlx::query("DELETE FROM inventoryfolders WHERE folderID = ?")
            .bind(folder_id.as_str())
            .execute(&mysql)
            .await
            .expect("the MySQL folder cleanup");
        sqlx::query("DELETE FROM inventoryitems WHERE inventoryID = ?")
            .bind(item_id.as_str())
            .execute(&mysql)
            .await
            .expect("the MySQL item cleanup");
    }
    assert!(ok_reads >= ENGINE_ROUNDS, "only {ok_reads} Ok reads");
    store.close().await;
    raw_pool.close().await;
}

/// The PostgreSQL store's row decoding: the `uuid` columns refuse any text
/// that is not an identifier, so the junk goes to the four text columns
/// within their declared widths and without a NUL, and every read answers
/// `Ok` with the seeded text or a structured refusal.
#[tokio::test]
async fn the_postgres_inventory_row_decoding_answers_structured_results() {
    let Ok(url) = std::env::var("FERROAN_POSTGRES_URL") else {
        eprintln!("FERROAN_POSTGRES_URL is unset; the PostgreSQL inventory fuzz was not run");
        return;
    };
    let raw_pool = Pool::connect_sqlx_url(&url)
        .await
        .expect("the PostgreSQL seed pool connects");
    raw_pool
        .require_stores(&["InventoryStore"])
        .await
        .expect("the InventoryStore version");
    let store_pool = Pool::connect_sqlx_url(&url)
        .await
        .expect("the PostgreSQL store pool connects");
    store_pool
        .require_stores(&["InventoryStore"])
        .await
        .expect("the InventoryStore version");
    let store = ferroan_services::inventory::PostgresInventoryStore::open(store_pool)
        .expect("the store opens");
    let mut rng = Rng(SEED ^ 0x0967_0009);
    let mut ok_reads = 0usize;
    let mut refusals = 0usize;

    for round in 0..ENGINE_ROUNDS {
        let mode = if round % 2 == 0 {
            Mode::Clean
        } else {
            Mode::Junk
        };
        let folder_id = rng.uuid();
        let item_id = rng.uuid();
        let agent = rng.uuid();
        let asset = rng.uuid();
        let name = if mode == Mode::Clean {
            format!("q576-pg-{round:04}")
        } else {
            engine_junk_text(&mut rng, 64)
        };
        let item_name = if mode == Mode::Clean {
            format!("q576-pi-{round:04}")
        } else {
            engine_junk_text(&mut rng, 64)
        };
        let description = if mode == Mode::Clean {
            String::new()
        } else {
            engine_junk_text(&mut rng, 128)
        };
        let creator = if mode == Mode::Clean {
            agent.to_string()
        } else {
            engine_junk_text(&mut rng, 255)
        };
        let pg = raw_pool.postgres().cloned().expect("a PostgreSQL pool");
        sqlx::query(
            "INSERT INTO inventoryfolders (\"folderName\", type, version, \"folderID\", \"agentID\", \"parentFolderID\") \
             VALUES ($1, 8, 1, $2, $3, $4)",
        )
        .bind(name.as_str())
        .bind(folder_id)
        .bind(agent)
        .bind(Uuid::nil())
        .execute(&pg)
        .await
        .expect("the PostgreSQL folder seeds");
        sqlx::query(
            "INSERT INTO inventoryitems (\"assetID\", \"assetType\", \"inventoryName\", \"inventoryDescription\", \
             \"inventoryNextPermissions\", \"inventoryCurrentPermissions\", \"invType\", \"creatorID\", \
             \"inventoryBasePermissions\", \"inventoryEveryOnePermissions\", \"salePrice\", \"saleType\", \
             \"creationDate\", \"groupID\", \"groupOwned\", flags, \"inventoryID\", \"parentFolderID\", \"avatarID\", \
             \"inventoryGroupPermissions\", \"experienceID\") \
             VALUES ($1, 21, $2, $3, 0, 0, 21, $4, 0, 0, 0, 0, 2000, $5, false, 1, $6, $7, $8, 0, $9)",
        )
        .bind(asset)
        .bind(item_name.as_str())
        .bind(description.as_str())
        .bind(creator.as_str())
        .bind(Uuid::nil())
        .bind(item_id)
        .bind(folder_id)
        .bind(agent)
        .bind(Uuid::nil())
        .execute(&pg)
        .await
        .expect("the PostgreSQL item seeds");

        let label = format!("postgres round {round} ({mode:?})");
        let folders = store
            .get_folders(&["folderID"], &[folder_id.to_string().as_str()])
            .await;
        let folders = judge_read(
            &format!("{label}: folders"),
            &folders,
            &mut ok_reads,
            &mut refusals,
        );
        if mode == Mode::Clean {
            assert_eq!(folders.len(), 1, "{label}: the clean folder read");
            assert_eq!(folders[0].folder_name, name, "{label}: the clean name");
        } else if let Some(folder) = folders.first() {
            assert_eq!(folder.folder_name, name, "{label}: the name round-trip");
        }
        let items = store
            .get_items(&["inventoryID"], &[item_id.to_string().as_str()])
            .await;
        let items = judge_read(
            &format!("{label}: items"),
            &items,
            &mut ok_reads,
            &mut refusals,
        );
        if mode == Mode::Clean {
            assert_eq!(items.len(), 1, "{label}: the clean item read");
            assert_eq!(
                items[0].inventory_name, item_name,
                "{label}: the clean item name"
            );
            assert_eq!(items[0].creator_id, creator, "{label}: the clean creator");
        } else if let Some(item) = items.first() {
            assert_eq!(
                item.inventory_name, item_name,
                "{label}: the item name round-trip"
            );
            assert_eq!(item.creator_id, creator, "{label}: the creator round-trip");
            assert_eq!(
                item.inventory_description, description,
                "{label}: the description round-trip"
            );
        }
        judge_read(
            &format!("{label}: active gestures"),
            &store.get_active_gestures(agent).await,
            &mut ok_reads,
            &mut refusals,
        );
        judge_scalar(
            &format!("{label}: asset permissions"),
            &store.get_asset_permissions(agent, asset).await,
            &mut ok_reads,
            &mut refusals,
        );

        sqlx::query("DELETE FROM inventoryfolders WHERE \"folderID\" = $1")
            .bind(folder_id)
            .execute(&pg)
            .await
            .expect("the PostgreSQL folder cleanup");
        sqlx::query("DELETE FROM inventoryitems WHERE \"inventoryID\" = $1")
            .bind(item_id)
            .execute(&pg)
            .await
            .expect("the PostgreSQL item cleanup");
    }
    assert!(ok_reads >= ENGINE_ROUNDS, "only {ok_reads} Ok reads");
    store.close().await;
    raw_pool.close().await;
}

// -------------------------------------------------- test 7: the pure parses

/// One mutated uuid spelling: a canonical form, a case or form variant, a
/// padding, a misplaced dash, a substituted character, or a length off the
/// two accepted ones.
fn mutate_uuid(rng: &mut Rng, id: Uuid, round: usize) -> String {
    let dashed = id.to_string();
    match rng.below(12) {
        0 => dashed,
        1 => dashed.to_ascii_uppercase(),
        2 => id.as_simple().to_string(),
        3 => format!(" {dashed}"),
        4 => format!("{dashed} "),
        5 => format!("  {dashed}  "),
        6 => format!("{{{dashed}}}"),
        7 => format!("urn:uuid:{dashed}"),
        8 => format!("\t{dashed}"),
        9 => format!("{}-{}", &dashed[..20], &dashed[21..]),
        10 => {
            let mut chars: Vec<char> = dashed.chars().collect();
            let at = round % 32;
            chars[at] = ['z', 'Z', '-', '+', '\0', ' '][(rng.next() as usize) % 6];
            chars.into_iter().collect()
        }
        _ => {
            // A length off the dashed form: 32 to 37 characters, the tail
            // never hex.
            let cut = (31 + round % 7).min(dashed.len());
            format!("{}q", &dashed[..cut])
        }
    }
}

/// One random integer spelling: the six whitespaces and the unicode spaces
/// and controls at either edge, NULs in the positions the probe recorded,
/// a sign, digit runs of up to twenty characters, and the separators and
/// exponents that are not a number.
fn random_int_text(rng: &mut Rng) -> String {
    let mut text = String::new();
    match rng.below(5) {
        0 => text.push_str(rng.pick(&[" ", "\t", "\n", "\r", "\u{0b}", "\u{0c}"])),
        1 => text.push_str(rng.pick(&["\u{85}", "\u{a0}", "\u{3000}", "\u{200b}", "\u{feff}"])),
        2 => text.push('\0'),
        3 => text.push_str(rng.pick(&["+", "-"])),
        _ => {}
    }
    if rng.below(3) == 0 {
        text.push_str(rng.pick(&["+", "-"]));
    }
    let digits = 1 + rng.below(20);
    for _ in 0..digits {
        text.push(char::from_digit(rng.below(10) as u32, 10).unwrap_or('0'));
    }
    match rng.below(6) {
        0 => {}
        1 => text.push(' '),
        2 => text.push('\0'),
        3 => text.push_str(" \0"),
        4 => text.push_str("\0 "),
        _ => text.push_str(rng.pick(&["\u{a0}", "x", ".", ",", "e5", "\u{85}"])),
    }
    if rng.below(6) == 0 {
        let mut chars: Vec<char> = text.chars().collect();
        if chars.len() > 2 {
            let at = 1 + (rng.next() as usize) % (chars.len() - 2);
            chars.insert(
                at,
                rng.pick(&[",", ".", " ", "x", "\0"])
                    .chars()
                    .next()
                    .unwrap_or(','),
            );
            text = chars.into_iter().collect();
        }
    }
    text
}

/// The two parsers the stores and the connector read their uuids and numbers
/// with, over seeded random spellings, each compared with the acceptance the
/// pin's probes recorded stated independently of the port.
#[test]
fn the_uuid_and_integer_parsers_answer_the_probed_rule_over_random_text() {
    let mut rng = Rng(SEED ^ 0x0B57_000A);
    let mut parsed = 0usize;
    let mut refused = 0usize;
    for round in 0..PURE_ROUNDS {
        let id = rng.uuid();
        let text = mutate_uuid(&mut rng, id, round);
        let want = expected_omv_uuid(&text);
        let got = omv_uuid(&text);
        assert_eq!(got, want, "omv_uuid of {text:?}");
        if want.is_nil() {
            refused += 1;
        } else {
            parsed += 1;
        }
    }
    // The non-vacuity guard: both branches of the acceptance must be
    // exercised, or a parser that answers nil for everything passes.
    eprintln!("the uuid spellings: {parsed} parsed, {refused} refused");
    assert!(parsed >= 100, "only {parsed} spellings parsed");
    assert!(refused >= 100, "only {refused} spellings refused");

    let mut int_parsed = 0usize;
    for _ in 0..PURE_ROUNDS {
        let text = random_int_text(&mut rng);
        let want = expected_parse_i32(&text);
        let got = parse_i32(&text);
        assert_eq!(got, want, "parse_i32 of {text:?}");
        if got.is_some() {
            int_parsed += 1;
        }
    }
    assert!(
        int_parsed >= 100,
        "only {int_parsed} integer spellings parsed"
    );
    eprintln!("the integer spellings: {int_parsed} of {PURE_ROUNDS} parsed");
}
