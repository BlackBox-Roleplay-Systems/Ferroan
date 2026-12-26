// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Q734 remote-admin recording, replayed case by case, and the pin's own
//! bodies reading the files Ferroan wrote.
//!
//! `fixtures/remote-admin/xml-heightmap.json` records the pin at
//! `7dbaf74dd6` answering forty-eight `admin_load_heightmap`,
//! `admin_save_heightmap`, `admin_load_xml` and `admin_save_xml` requests
//! against its own hosts. [`the_q734_recording_replays_case_by_case`] sends
//! every recorded request to Ferroan's dispatch — one region per case, a
//! seeded scene for the kitted hosts, a frame-less region for the bare ones,
//! and one loopback HTTP server standing in for the pin's mock — and compares
//! the reply, the channel, the groups and the written files against the
//! recording. The comparisons carry the normalization the recording's own
//! writer applied:
//!
//! - the case directory becomes `<case>`, the server's port becomes `<port>`
//!   and the test's region id becomes `<scene-id>`, in the request and in the
//!   reply alike;
//! - a saved document's `<LocalId>` and `<ParentID>` values are masked on both
//!   sides — the pin's seeded ids are the two-digit tails of its seed uuids
//!   while Ferroan's allocator starts at a wall-clock nanosecond modulo
//!   `u32::MAX / 4`, so the widths never agree; what must agree is the shape
//!   around them, which [`id_structure`] asserts per group: two parts, the
//!   root's parent zero, the child's parent the root's local id, and two
//!   distinct non-zero local ids;
//! - an `.xml` file's recorded byte count and sha are skipped for that width
//!   reason; a binary file's are compared exactly, which is what makes
//!   case 16's `out.r32` a byte-level witness of Ferroan's RAW32 writer.
//!
//! Ten cases diverge from the recording, each with its expectation pinned by
//! label in [`divergence`] and each documented in `docs/found/Q734.md`: the
//! pin's RAW32-over-URL `NotSupportedException` (cases 4 and 8 — Ferroan's url
//! path loads the stream and answers the size gate instead), the frame-less
//! bare region answering not-found where the pin's module-less scene answered
//! a no-op success (cases 9, 19, 41 and 42), and the two parse faults whose
//! message texts are the pin's `.NET` strings rather than Ferroan's parser's
//! own (cases 37 through 40). The other thirty-eight cases compare byte for
//! byte after the normalization above.
//!
//! The other direction — the pin loading what Ferroan wrote — is the gated
//! tests at the bottom of this file. They run the built oracle's own
//! `load-heightmap` and `load-xml` readings against the documents this crate's
//! handlers wrote, and one more runs its `load-heightmap` reading over a
//! sparse RAW32 file to compare the 16 m patches the load taints against
//! Ferroan's decode of the same bytes. Each skips with a note when
//! `FERROAN_REMOTE_ADMIN_ORACLE` does not name the built oracle's artifacts
//! directory; `cargo xtask remote-admin verify` sets it.
//!
//! Every case runs under one [`ferroan_testkit::TempDir`] with a
//! `{index:02}` subfolder, collected into one `problems` list so a first run
//! reports every divergence at once, and finished through
//! [`ferroan_testkit::caught`] so the folder is removed on the failing path
//! too.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::Mutex;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use axum::response::IntoResponse;
use ferroan_region::config::RemoteAdminSettings;
use ferroan_region::remote_admin::{AdminRegion, RemoteAdmin, Reply, StopSlot};
use ferroan_scene::{Heightmap, HeightmapInstall, InitialTerrain, SceneXmlFormat, TerrainFrame};

/// The recording, next to the other remote-admin fixtures.
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/remote-admin/xml-heightmap.json"
);

/// The password every recorded request carries.
const PASSWORD: &str = "s3cret-pass";

/// The kitted region the pin's hosts registered.
const KITTED_REGION: &str = "Q734 Terrain";

/// The bare region — a scene without a terrain or serialiser module.
const BARE_REGION: &str = "Q734 Bare";

/// This test's own region ids. The fixture's requests name the pin's ids only
/// through the `<scene-id>` token and through literals that miss on purpose
/// (`00000691-0000-4000-8000-0000000000ee`, `not-a-uuid`), so neither of
/// these collides with anything the recording compares.
const KITTED_ID: &str = "ffffffee-dddd-4ccc-8bbb-aaaaaaaaaaaa";
const BARE_ID: &str = "99998888-7777-4666-8555-444433332222";

/// The case whose recorded v2 save is every kitted host's seed: the only
/// case whose document the replay loads before the request runs.
const SEED_LABEL: &str = "version two writes the full document with its groups run together";

/// The case whose channel the replay prefills before the request runs.
const PREFILL_LABEL: &str = "a prefilled channel saves as raw32";

/// The case whose recorded request loads a heightmap file from disk. The
/// direction-A taint reading drives it over a file of its own, so the replay's
/// own `pattern.r32` — whose every patch is tainted — stays out of the way.
const FILE_LOAD_LABEL: &str = "a matching file replaces the channel";

/// The probe cells the recording's channel nodes carry, in the pin's order.
const PROBES: [(i32, i32); 12] = [
    (0, 0),
    (255, 0),
    (0, 255),
    (255, 255),
    (128, 64),
    (1, 1),
    (64, 128),
    (127, 127),
    (200, 55),
    (55, 200),
    (3, 250),
    (250, 3),
];

/// One region-handle unit: the pin's handle is `x << 40` plus a fixed tail.
const HANDLE_UNIT: u64 = 1_099_511_627_776;

/// The tail every recorded handle carries under the case's `x`.
const HANDLE_TAIL: u64 = 256_000;

// ---------------------------------------------------------------------------
// The fixture
// ---------------------------------------------------------------------------

/// The recording, parsed.
fn fixture() -> Value {
    let text = std::fs::read_to_string(FIXTURE).expect("the fixture reads");
    serde_json::from_str(&text).expect("the fixture parses")
}

/// The case carrying `label`, by the fixture's own labels rather than
/// indices, so a regenerated recording keeps working.
fn case_by_label<'a>(fixture: &'a Value, label: &str) -> &'a Value {
    fixture["cases"]
        .as_array()
        .expect("the cases array")
        .iter()
        .find(|case| case["label"].as_str() == Some(label))
        .unwrap_or_else(|| panic!("the fixture has no case labelled {label:?}"))
}

/// The inputs every case folder is seeded with. The binary inputs are not
/// carried as bytes — the recording holds their length and sha, and the rule
/// that regenerates them is the pin's pattern body: the cell at file order
/// `i` of an `n`-wide body is `i / 65536`, exact in binary. The xml inputs
/// are carried as text. Each materialized body asserts its recorded length
/// and sha here, once, before any case runs.
fn input_bodies(fixture: &Value) -> Vec<(String, Vec<u8>)> {
    let inputs = fixture["inputs"].as_object().expect("the inputs object");
    let mut out = vec![];
    for (name, node) in inputs {
        let body = match name.as_str() {
            "pattern.r32" | "pattern.xyz" => pattern_body(256),
            "big.r32" => pattern_body(512),
            _ => node["text"]
                .as_str()
                .unwrap_or_else(|| panic!("the input {name} carries its text"))
                .as_bytes()
                .to_vec(),
        };
        assert_eq!(
            body.len(),
            node["bytes"].as_u64().expect("the input byte count") as usize,
            "the input {name} is the wrong length"
        );
        assert_eq!(
            sha256_hex(&body),
            node["sha256"].as_str().expect("the input sha"),
            "the input {name} does not regenerate to its recorded sha"
        );
        out.push((name.clone(), body));
    }
    out
}

/// The pin's pattern body: `size * size` little-endian `f32` cells, the cell
/// at order `i` holding `i / 65536`.
fn pattern_cells(size: usize) -> Vec<f32> {
    (0..size * size)
        .map(|index| index as f32 / 65_536.0)
        .collect()
}

/// [`pattern_cells`] as the RAW32 file body.
fn pattern_body(size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size * size * 4);
    for cell in pattern_cells(size) {
        out.extend_from_slice(&cell.to_le_bytes());
    }
    out
}

/// The five samples [`sparse_body`] writes, at (x, y).
const SPARSE_SAMPLES: [(usize, usize); 5] = [(0, 0), (255, 0), (16, 32), (0, 255), (255, 255)];

/// The patches those samples land in, `x / 16 + (y / 16) * 16` over the 16 by
/// 16 grid a 256 by 256 square folds to — the pin's own fold, at
/// `TerrainData.cs` 108-109.
const SPARSE_PATCHES: [u64; 5] = [0, 15, 33, 240, 255];

/// A RAW32 body with one non-zero sample in each of [`SPARSE_SAMPLES`] and
/// nothing else.
///
/// The fixture's own `pattern.r32` cannot carry a taint reading: its cell zero
/// is the only zero in it, so all 256 patches are tainted and a fold that
/// taints everything answers the same number. An all-zero body answers none.
/// [`SPARSE_PATCHES`] is the list a correct fold gives, and the list rather
/// than the count is what separates it from a fold with its axes the wrong way
/// round: that one taints five patches too, and not these five.
fn sparse_body() -> Vec<u8> {
    let mut cells = vec![0.0f32; 256 * 256];
    for (x, y) in SPARSE_SAMPLES {
        cells[y * 256 + x] = 12.5;
    }
    let mut body = Vec::with_capacity(cells.len() * 4);
    for cell in &cells {
        body.extend_from_slice(&cell.to_le_bytes());
    }
    body
}

/// The seed document: case 22's recorded `out-v2.xml`, guarded by its own
/// recorded length and sha. Every kitted host loads it before its request
/// runs, so each host holds the pin's two seeded groups exactly as the
/// recording's hosts did.
fn seed_document(fixture: &Value) -> Vec<u8> {
    let node = &case_by_label(fixture, SEED_LABEL)["files"][0];
    assert_eq!(
        node["name"].as_str(),
        Some("out-v2.xml"),
        "the seed case saves one v2 document"
    );
    let text = node["text"].as_str().expect("the seed carries its text");
    let bytes = text.as_bytes().to_vec();
    assert_eq!(
        bytes.len(),
        node["bytes"].as_u64().expect("the seed byte count") as usize,
        "the seed document is the wrong length"
    );
    assert_eq!(
        sha256_hex(&bytes),
        node["sha256"].as_str().expect("the seed sha"),
        "the seed document does not match its recorded sha"
    );
    bytes
}

/// The roots the recording treats as seeded: every exact root any recorded
/// groups node carries — `010`, `020` and `030` for this fixture. A derived
/// group whose root is in this set compares exactly; a regenerated one masks
/// to `<uuid>` with its version nibble, the rule the recording's own writer
/// applied (`GroupNodes` in the oracle).
fn seeded_roots(fixture: &Value) -> HashSet<String> {
    let mut out = HashSet::new();
    for case in fixture["cases"].as_array().expect("the cases array") {
        if let Some(groups) = case.get("groups").and_then(Value::as_array) {
            for group in groups {
                let root = group["root"].as_str().expect("the group roots");
                if root != "<uuid>" {
                    out.insert(root.to_owned());
                }
            }
        }
    }
    assert!(
        out.len() >= 3,
        "the recording's seeded roots came out as {out:?}"
    );
    out
}

/// The settings every case's dispatch runs under: the recorded password, an
/// empty allow-list (any caller), every method enabled.
fn settings() -> RemoteAdminSettings {
    RemoteAdminSettings {
        enabled: true,
        port: 0,
        bind_ip_address: String::new(),
        access_password: PASSWORD.to_owned(),
        access_ip_addresses: Vec::new(),
        enabled_methods: "all".to_owned(),
        region_limit: None,
        create_region_enable_voice: None,
        create_region_public: None,
        region_file_template: None,
    }
}

/// Case `index`'s region handle: the pin's served host took `x = 1000` and
/// each case host took the next, so the case's handle is
/// `(1001 + index) << 40` plus the fixed tail. Cases 21 and 22's recorded
/// documents pin the formula against their own indices.
fn handle_for(index: usize) -> u64 {
    (1001 + index as u64) * HANDLE_UNIT + HANDLE_TAIL
}

// ---------------------------------------------------------------------------
// Byte and text helpers
// ---------------------------------------------------------------------------

/// Lowercase hex.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The sha256 of a body, hex-encoded.
fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The text between the first `open` and the first `close` after it.
fn between<'a>(text: &'a str, open: &str, close: &str) -> &'a str {
    let start = text
        .find(open)
        .unwrap_or_else(|| panic!("the text holds no {open}"))
        + open.len();
    let end = text[start..]
        .find(close)
        .unwrap_or_else(|| panic!("the text holds no {close} after its {open}"))
        + start;
    &text[start..end]
}

/// A part's own uuid: the document's nested `<UUID><UUID>` form, the first
/// one in a group block being the root's.
fn nested_uuid(text: &str) -> String {
    between(text, "<UUID><UUID>", "</UUID></UUID>").to_owned()
}

/// Every value a tag holds, in order. `open` is `<Tag>`; the close is derived
/// from it.
fn tag_values(text: &str, open: &str) -> Vec<String> {
    let close = format!("</{}", &open[1..]);
    let mut out = vec![];
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        let after = &rest[start + open.len()..];
        match after.find(&close) {
            Some(end) => {
                out.push(after[..end].to_owned());
                rest = &after[end + close.len()..];
            }
            None => break,
        }
    }
    out
}

/// One tag's values masked to `#`, keeping the tag and everything around it.
fn mask_tag(text: &str, open: &str, close: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        out.push_str(open);
        rest = &rest[start + open.len()..];
        match rest.find(close) {
            Some(end) => {
                out.push('#');
                out.push_str(close);
                rest = &rest[end + close.len()..];
            }
            None => {
                out.push_str(rest);
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A saved document with its `<LocalId>` and `<ParentID>` values masked: the
/// comparison the id widths force, with the shape the ids must have asserted
/// separately by [`id_structure`].
fn mask_ids(text: &str) -> String {
    mask_tag(text, "<LocalId>", "</LocalId>")
}

/// The id shape every group chunk of a saved document must hold: two parts,
/// the root's parent zero, the child's parent the root's local id, and two
/// distinct non-zero local ids — the allocator never hands out zero and never
/// repeats within one group.
fn id_structure(document: &str, context: &str, problems: &mut Vec<String>) {
    for block in document.split("<SceneObjectGroup>").skip(1) {
        if !block.contains("<SceneObjectPart") {
            continue;
        }
        let locals = tag_values(block, "<LocalId>");
        let parents = tag_values(block, "<ParentID>");
        if locals.len() != 2 || parents.len() != 2 {
            problems.push(format!(
                "{context}: a group holds {} LocalId and {} ParentID, not two of each",
                locals.len(),
                parents.len()
            ));
            continue;
        }
        if parents[0] != "0" {
            problems.push(format!(
                "{context}: the group root's ParentID is {}, not 0",
                parents[0]
            ));
        }
        if parents[1] != locals[0] {
            problems.push(format!(
                "{context}: the group child's ParentID is {}, not the root's LocalId {}",
                parents[1], locals[0]
            ));
        }
        if locals[0] == locals[1] {
            problems.push(format!(
                "{context}: the group's two LocalIds are both {}",
                locals[0]
            ));
        }
        for local in &locals {
            if local.is_empty() || local == "0" {
                problems.push(format!(
                    "{context}: a group LocalId is {local:?}; the allocator never hands out zero"
                ));
            }
        }
    }
}

/// The first fragment where two texts differ, split on `><` so a difference
/// reads as the element or member it lives in.
fn diff_fragments(expected: &str, actual: &str) -> String {
    let left: Vec<&str> = expected.split("><").collect();
    let right: Vec<&str> = actual.split("><").collect();
    for (index, (a, b)) in left.iter().zip(right.iter()).enumerate() {
        if a != b {
            return format!(
                "the first difference is at fragment {index}:\nrecorded: {}\nactual:   {}",
                clip(a),
                clip(b)
            );
        }
    }
    format!(
        "every paired fragment matches; the counts differ: recorded {}, actual {}",
        left.len(),
        right.len()
    )
}

/// A fragment clipped for the problem list.
fn clip(text: &str) -> String {
    let head: String = text.chars().take(240).collect();
    if head.len() < text.len() {
        format!("{head}…")
    } else {
        head
    }
}

/// The reply document's members as `(name, type tag, value)` triples, in
/// document order — Ferroan serializes them alphabetically, as the recording
/// does.
fn extract_members(text: &str) -> Vec<(String, String, String)> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(start) = rest.find("<member>") {
        rest = &rest[start + "<member>".len()..];
        let end = match rest.find("</member>") {
            Some(end) => end,
            None => break,
        };
        let block = &rest[..end];
        rest = &rest[end + "</member>".len()..];
        let name = between(block, "<name>", "</name>").to_owned();
        let after = match block.find("<value>") {
            Some(index) => &block[index + "<value>".len()..],
            None => continue,
        };
        let tag_end = match after.find('>') {
            Some(index) => index,
            None => continue,
        };
        let tag = &after[1..tag_end];
        let close = format!("</{tag}>");
        let value = match after[tag_end + 1..].find(&close) {
            Some(index) => after[tag_end + 1..tag_end + 1 + index].to_owned(),
            None => String::new(),
        };
        out.push((name, tag.to_owned(), value));
    }
    out
}

// ---------------------------------------------------------------------------
// The witnesses
// ---------------------------------------------------------------------------

/// The channel node a snapshot must take: the pin's shape — dimensions, the
/// sha256 of every cell as little-endian `f32`, and the twelve probe cells.
fn channel_json(map: &Heightmap) -> Value {
    let mut digest = Sha256::new();
    for cell in map.cells() {
        digest.update(cell.to_le_bytes());
    }
    let width = map.width() as usize;
    let cells: Vec<Value> = PROBES
        .iter()
        .map(|(x, y)| {
            json!({
                "x": x,
                "y": y,
                "bits": map.cells()[*y as usize * width + *x as usize].to_bits(),
            })
        })
        .collect();
    json!({
        "width": map.width(),
        "height": map.height(),
        "digest": hex(&digest.finalize()),
        "cells": cells,
    })
}

/// The channel node the URL RAW32 merge leaves over the prefill's 256×256
/// island: the reader's square guess decodes the body at `body_edge` on a
/// side and the frame's merge assigns the incoming cells to the channel's
/// in-bounds ones, so cell (x, y) holds the body's own (x, y) cell — the
/// body's index `y * body_edge + x` over 65536, the same formula
/// [`pattern_cells`] writes.
fn clipped_channel(body_edge: usize) -> Value {
    let body = pattern_cells(body_edge);
    let cells: Vec<f32> = (0..256 * 256)
        .map(|index| body[(index / 256) * body_edge + index % 256])
        .collect();
    channel_json(&Heightmap::from_cells(256, 256, cells))
}

/// The groups node a post-case v2 save derives: one entry per group chunk,
/// sorted by `(name, root)` ordinal like the recording's `SortedGroups`, with
/// seeded roots exact and regenerated ones masked to `<uuid>` plus the
/// version nibble at position 14.
fn derive_groups(document: &str, seeded: &HashSet<String>) -> Vec<Value> {
    let mut found: Vec<(String, String, usize)> = vec![];
    for block in document.split("<SceneObjectGroup>").skip(1) {
        if !block.contains("<SceneObjectPart") {
            continue;
        }
        found.push((
            between(block, "<Name>", "</Name>").to_owned(),
            nested_uuid(block),
            block.matches("<SceneObjectPart").count(),
        ));
    }
    found.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    found
        .into_iter()
        .map(|(name, root, parts)| {
            if seeded.contains(&root) {
                json!({"name": name, "parts": parts, "root": root})
            } else {
                json!({
                    "name": name,
                    "parts": parts,
                    "root": "<uuid>",
                    "version": root.chars().nth(14).map_or_else(|| "?".to_owned(), |c| c.to_string()),
                })
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Normalization
// ---------------------------------------------------------------------------

/// This replay's reply text, normalized the way the recording's writer
/// normalized the pin's: the case folder becomes `<case>`, a loopback port
/// becomes `<port>`, and the region id becomes `<scene-id>`.
fn normalize_reply(text: &str, case_dir: &Path, port: u16) -> String {
    let mut out = text.replace(
        case_dir.to_str().expect("the case directory is UTF-8"),
        "<case>",
    );
    out = swap_ports(&out, port);
    out.replace(KITTED_ID, "<scene-id>")
}

/// Every `127.0.0.1:<digits>` becomes `127.0.0.1:<port>`, the recording's own
/// substitution.
fn swap_ports(text: &str, port: u16) -> String {
    const NEEDLE: &str = "127.0.0.1:";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(NEEDLE) {
        out.push_str(&rest[..start + NEEDLE.len()]);
        rest = &rest[start + NEEDLE.len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            continue;
        }
        out.push_str("<port>");
        rest = &rest[digits.len()..];
    }
    out.push_str(rest);
    let _ = port;
    out
}

// ---------------------------------------------------------------------------
// The mock HTTP server
// ---------------------------------------------------------------------------

/// One loopback server standing in for the pin's mock: it records every
/// request's path and query in arrival order, answers the routes the
/// recording served, and 404s everything else with an empty body.
async fn spawn_server(
    inputs: &[(String, Vec<u8>)],
) -> (u16, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
    let find = |name: &str| {
        inputs
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, body)| body.clone())
    };
    let routes = Arc::new(vec![
        (
            "/body.r32".to_owned(),
            find("pattern.r32").expect("the pattern body"),
        ),
        ("/empty.r32".to_owned(), Vec::new()),
        (
            "/big.r32".to_owned(),
            find("big.r32").expect("the big body"),
        ),
        (
            "/scene-v1.xml".to_owned(),
            find("scene-v1.xml").expect("the v1 document"),
        ),
        (
            "/scene-v2.xml".to_owned(),
            find("scene-v2.xml").expect("the v2 document"),
        ),
    ]);
    let targets = Arc::new(Mutex::new(Vec::new()));
    let router = {
        let routes = Arc::clone(&routes);
        let targets = Arc::clone(&targets);
        axum::Router::new().fallback(move |request: axum::extract::Request| {
            let routes = Arc::clone(&routes);
            let targets = Arc::clone(&targets);
            async move {
                let uri = request.uri().clone();
                let raw = uri
                    .path_and_query()
                    .map_or_else(|| uri.path().to_owned(), |query| query.as_str().to_owned());
                if let Ok(mut recorded) = targets.lock() {
                    recorded.push(raw);
                }
                let path = uri.path().to_owned();
                if let Some((_, body)) = routes.iter().find(|(route, _)| *route == path) {
                    let content_type = if path.ends_with(".xml") {
                        "text/xml"
                    } else {
                        "application/octet-stream"
                    };
                    (
                        [(axum::http::header::CONTENT_TYPE, content_type)],
                        body.clone(),
                    )
                        .into_response()
                } else {
                    axum::http::StatusCode::NOT_FOUND.into_response()
                }
            }
        })
    };
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the mock server binds");
    let port = socket.local_addr().expect("the mock address").port();
    let server = tokio::spawn(async move {
        axum::serve(socket, router)
            .await
            .expect("the mock server serves");
    });
    (port, targets, server)
}

// ---------------------------------------------------------------------------
// The divergences
// ---------------------------------------------------------------------------

/// What a diverging case expects instead of its recorded reply.
enum Divergence {
    /// The reply equals another recorded case's reply. The pin's RAW32-over-URL
    /// refusal carries no case-specific text, so the file-load success case
    /// stands in for it; `channel` says where the case's channel expectation
    /// comes from — the witness case's recorded node, or the clip merge's own.
    Copy {
        reply_label: &'static str,
        channel: ChannelExpectation,
    },
    /// The reply's members, compared as extracted triples.
    Members(Vec<(String, String, String)>),
}

/// The channel a diverging case expects.
enum ChannelExpectation {
    /// The witness case's own recorded channel node: the file-load case's
    /// replace answer leaves the same 256×256 pattern the pin's scene held,
    /// so the URL case's merge of a 256-wide body reproduces it.
    FromSource,
    /// The clip merge's own: the RAW32 reader's square guess decodes the body
    /// at `body_edge` on a side and the frame's merge assigns the incoming
    /// cells to the channel's in-bounds ones, so a 512-wide body leaves the
    /// top-left 256×256 crop of itself — cell (x, y) holds the body's own
    /// (x, y) cell, (y * body_edge + x) / 65536.
    Clipped { body_edge: usize },
}

/// The ten cases whose recorded behaviour Ferroan does not reproduce, each
/// with the expectation pinned here by label. Every one is documented in
/// `docs/found/Q734.md`; the texts the parse cases expect are Ferroan's own
/// parser's, where the pin's are `.NET` strings.
fn divergence(label: &str, cases: &[Value]) -> Option<Divergence> {
    match label {
        // The pin's RAW32-over-URL fault stands in for the fetch, decode and
        // merge Ferroan runs instead: the reply is the file-load success's,
        // and the channel is the merge's own — the 256-wide body's crop
        // equals the recorded pattern, the 512-wide body's does not.
        "a url raw32 load answers the stream's own fault" => Some(Divergence::Copy {
            reply_label: "a matching file replaces the channel",
            channel: ChannelExpectation::FromSource,
        }),
        "a url bigger than the region answers the same fault" => Some(Divergence::Copy {
            reply_label: "a matching file replaces the channel",
            channel: ChannelExpectation::Clipped { body_edge: 512 },
        }),
        // The bare host: the pin's scene exists and misses only its module —
        // the heightmap methods answer the module's own fault and the XML
        // methods answer true over nothing — while Ferroan's frame-less region
        // answers the region-miss shape of each method family, two members
        // for the heightmap pair and four for the XML pair.
        "a scene without a terrain module refuses the load"
        | "a scene without a terrain module refuses the save" => Some(Divergence::Members(vec![
            (
                "error".to_owned(),
                "string".to_owned(),
                format!("Region {BARE_REGION} not found"),
            ),
            ("success".to_owned(), "boolean".to_owned(), "0".to_owned()),
        ])),
        "a scene without a serialiser loads nothing and answers true" => {
            Some(Divergence::Members(vec![
                (
                    "error".to_owned(),
                    "string".to_owned(),
                    format!("Region {BARE_REGION} not found"),
                ),
                ("loaded".to_owned(), "boolean".to_owned(), "0".to_owned()),
                ("success".to_owned(), "boolean".to_owned(), "0".to_owned()),
                ("switched".to_owned(), "boolean".to_owned(), "0".to_owned()),
            ]))
        }
        "a scene without a serialiser saves nothing and answers true" => {
            Some(Divergence::Members(vec![
                (
                    "error".to_owned(),
                    "string".to_owned(),
                    format!("Region {BARE_REGION} not found"),
                ),
                ("saved".to_owned(), "boolean".to_owned(), "0".to_owned()),
                ("success".to_owned(), "boolean".to_owned(), "0".to_owned()),
                ("switched".to_owned(), "boolean".to_owned(), "0".to_owned()),
            ]))
        }
        "a malformed document is refused for version one"
        | "a malformed document is refused for version two" => Some(Divergence::Members(vec![
            (
                "error".to_owned(),
                "string".to_owned(),
                "unclosed element at byte 27".to_owned(),
            ),
            ("loaded".to_owned(), "boolean".to_owned(), "0".to_owned()),
            ("success".to_owned(), "boolean".to_owned(), "0".to_owned()),
            ("switched".to_owned(), "boolean".to_owned(), "0".to_owned()),
        ])),
        "a zero-byte document is refused for version one"
        | "a zero-byte document is refused for version two" => Some(Divergence::Members(vec![
            (
                "error".to_owned(),
                "string".to_owned(),
                "no root element at byte 0".to_owned(),
            ),
            ("loaded".to_owned(), "boolean".to_owned(), "0".to_owned()),
            ("success".to_owned(), "boolean".to_owned(), "0".to_owned()),
            ("switched".to_owned(), "boolean".to_owned(), "0".to_owned()),
        ])),
        _ => {
            let _ = cases;
            None
        }
    }
}

// ---------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------

/// Every recorded case, sent to Ferroan's dispatch and compared against the
/// recording: the reply, the channel, the groups and the written files.
#[tokio::test]
async fn the_q734_recording_replays_case_by_case() {
    let fixture = fixture();
    let inputs = input_bodies(&fixture);
    let seed = seed_document(&fixture);
    let seeded = seeded_roots(&fixture);
    let dir = ferroan_testkit::TempDir::new("q734-xml-heightmap");
    let base = dir.path().to_path_buf();
    let (port, targets, server) = spawn_server(&inputs).await;
    let outcome = ferroan_testkit::caught(async move {
        let mut problems: Vec<String> = vec![];
        let cases = fixture["cases"].as_array().expect("the cases array");
        for (index, case) in cases.iter().enumerate() {
            run_case(
                index,
                case,
                cases,
                &base,
                &inputs,
                &seed,
                &seeded,
                port,
                &mut problems,
            )
            .await;
        }
        let seen: Vec<String> = targets.lock().expect("the recorder").clone();
        let recorded: Vec<String> = fixture["http_targets"]
            .as_array()
            .expect("the http targets")
            .iter()
            .map(|target| target.as_str().expect("a target").to_owned())
            .collect();
        if seen != recorded {
            problems.push(format!(
                "http targets:\nrecorded {recorded:?}\nseen     {seen:?}"
            ));
        }
        assert!(
            problems.is_empty(),
            "{} case problems:\n\n{}",
            problems.len(),
            problems.join("\n\n")
        );
    })
    .await;
    server.abort();
    dir.finish(outcome);
}

/// One recorded case: seed its folder and host, run the pre-steps the
/// recording ran, send the request, and compare every witness. Failures are
/// collected, not raised, so one run reports every case that diverges.
#[allow(clippy::too_many_arguments)]
async fn run_case(
    index: usize,
    case: &Value,
    cases: &[Value],
    base: &Path,
    inputs: &[(String, Vec<u8>)],
    seed: &[u8],
    seeded: &HashSet<String>,
    port: u16,
    problems: &mut Vec<String>,
) {
    let label = case["label"].as_str().expect("the case labels");
    let host = case["host"].as_str().expect("the case hosts");
    let bare = host == "bare";
    let case_dir = base.join(format!("{index:02}"));
    std::fs::create_dir_all(&case_dir).expect("the case folder");
    for (name, body) in inputs {
        std::fs::write(case_dir.join(name), body).expect("the input writes");
    }
    let input_names: Vec<&str> = inputs.iter().map(|(name, _)| name.as_str()).collect();

    // The host: a kitted case gets the island frame with the case's own
    // region handle and the seed document loaded; a bare case gets the
    // frame-less region the pin's module-less scene stands in for.
    let frame = if bare {
        None
    } else {
        let map = InitialTerrain::PinheadIsland
            .generate(256, 256)
            .expect("the island generates");
        let frame = TerrainFrame::start(map).expect("the frame starts");
        frame
            .set_region_handle(handle_for(index))
            .expect("the handle answers")
            .wait()
            .await
            .expect("the handle settles");
        frame
            .admin_load_xml(seed.to_vec(), SceneXmlFormat::Xml2)
            .expect("the seed answers")
            .wait()
            .await
            .expect("the seed settles")
            .expect("the seed document loads");
        Some(Arc::new(frame))
    };
    let region = AdminRegion {
        id: Uuid::parse_str(if bare { BARE_ID } else { KITTED_ID }).expect("the region id"),
        name: (if bare { BARE_REGION } else { KITTED_REGION }).to_owned(),
        frame: frame.clone(),
        stop: Arc::new(StopSlot::new()),
    };
    let admin = RemoteAdmin::new(&settings())
        .expect("the admin builds")
        .with_region(region);

    // The prefill: case 16's channel is replaced before the request runs.
    if label == PREFILL_LABEL {
        let map = Heightmap::from_cells(256, 256, pattern_cells(256));
        frame
            .as_ref()
            .expect("the prefill case carries a frame")
            .admin_install_heightmap(HeightmapInstall::Replace(map))
            .expect("the install answers")
            .wait()
            .await
            .expect("the install settles")
            .expect("the prefill installs");
    }

    // The pre-step: cases 27 and 28 save the seeded host first and load what
    // they saved, and the recording compares that save as `pre_saved`.
    let mut pre_saved_name: Option<String> = None;
    if let Some(pre) = case.get("pre_saved") {
        let name = pre["name"].as_str().expect("the pre_saved name").to_owned();
        let document = frame
            .as_ref()
            .expect("the preStep case carries a frame")
            .admin_save_xml(if name.ends_with("v1.xml") {
                SceneXmlFormat::Original
            } else {
                SceneXmlFormat::Xml2
            })
            .expect("the preStep save answers")
            .wait()
            .await
            .expect("the preStep save settles");
        std::fs::write(case_dir.join(&name), document.as_bytes()).expect("the preStep writes");
        let context = format!("case {index} ({label}) pre_saved {name}");
        id_structure(&document, &context, problems);
        let recorded_text = pre["text"].as_str().expect("the pre_saved text");
        if mask_ids(recorded_text) != mask_ids(&document) {
            problems.push(format!(
                "{context} differs (ids masked):\n{}",
                diff_fragments(&mask_ids(recorded_text), &mask_ids(&document))
            ));
        }
        pre_saved_name = Some(name);
    }

    // The request and the reply.
    let request = case["request"]
        .as_str()
        .expect("the case requests")
        .replace(
            "<case>",
            case_dir.to_str().expect("the case directory is UTF-8"),
        )
        .replace("<port>", &port.to_string())
        .replace("<scene-id>", KITTED_ID);
    let caller: IpAddr = "127.0.0.1".parse().expect("the caller");
    let reply = admin.handle(request.as_bytes(), caller, false).await;
    let body = match reply {
        Reply::Xml { body, .. } => body,
        _ => {
            problems.push(format!(
                "case {index} ({label}): the reply was not the Xml variant"
            ));
            return;
        }
    };
    let text = String::from_utf8(body).expect("the reply is UTF-8");
    let normalized = normalize_reply(&text, &case_dir, port);

    // The reply against the recording, or against the pinned divergence.
    let mut expected_channel: Option<Value> = None;
    match divergence(label, cases) {
        None => {
            let recorded = case["reply"].as_str().expect("the case replies");
            if normalized != recorded {
                problems.push(format!(
                    "case {index} ({label}) reply differs:\n{}",
                    diff_fragments(recorded, &normalized)
                ));
            }
        }
        Some(Divergence::Copy {
            reply_label,
            channel,
        }) => {
            let source = cases
                .iter()
                .find(|other| other["label"].as_str() == Some(reply_label))
                .unwrap_or_else(|| panic!("the fixture has no case labelled {reply_label:?}"));
            let recorded = source["reply"].as_str().expect("the witness reply");
            if normalized != recorded {
                problems.push(format!(
                    "case {index} ({label}) reply differs from {reply_label:?}:\n{}",
                    diff_fragments(recorded, &normalized)
                ));
            }
            expected_channel = Some(match channel {
                ChannelExpectation::FromSource => source["channel"].clone(),
                ChannelExpectation::Clipped { body_edge } => clipped_channel(body_edge),
            });
        }
        Some(Divergence::Members(expected)) => {
            let actual = extract_members(&normalized);
            if actual != expected {
                problems.push(format!(
                    "case {index} ({label}) divergent members:\nexpected {expected:#?}\nactual   {actual:#?}\nreply: {normalized}"
                ));
            }
        }
    }

    // The channel witness.
    if case.get("channel").is_some()
        && let Some(frame) = &frame
    {
        let snapshot = frame
            .admin_heightmap_snapshot()
            .expect("the snapshot answers")
            .wait()
            .await
            .expect("the snapshot settles");
        let map = snapshot.expect("the kitted frame holds a channel");
        let actual = channel_json(&map);
        let expected = expected_channel.unwrap_or_else(|| case["channel"].clone());
        if actual != expected {
            problems.push(format!(
                "case {index} ({label}) channel:\nrecorded {expected:#?}\nactual   {actual:#?}"
            ));
        }
        // The bare host recorded the island channel of a scene without a
        // terrain module; Ferroan's frame-less region answers not-found and
        // holds no channel to read.
    }

    // The groups witness.
    if case.get("groups").is_some()
        && let Some(frame) = &frame
    {
        let document = frame
            .admin_save_xml(SceneXmlFormat::Xml2)
            .expect("the group save answers")
            .wait()
            .await
            .expect("the group save settles");
        let actual = derive_groups(&document, seeded);
        let recorded = case["groups"].as_array().expect("the recorded groups");
        if actual != *recorded {
            problems.push(format!(
                "case {index} ({label}) groups:\nrecorded {recorded:#?}\nactual   {actual:#?}"
            ));
        }
        // The bare host's scene kept the seeded groups for the pin;
        // Ferroan's frame-less region has none to derive.
    }

    // The files witness: every file the folder holds that the inputs and the
    // pre-step's document do not explain.
    if let Some(recorded_files) = case.get("files").and_then(Value::as_array) {
        let mut names: Vec<String> = std::fs::read_dir(&case_dir)
            .expect("the case folder reads")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| {
                !input_names.contains(&name.as_str())
                    && pre_saved_name.as_deref() != Some(name.as_str())
            })
            .collect();
        names.sort();
        let recorded_names: Vec<String> = recorded_files
            .iter()
            .map(|node| {
                node["name"]
                    .as_str()
                    .expect("the recorded names")
                    .to_owned()
            })
            .collect();
        if names != recorded_names {
            problems.push(format!(
                "case {index} ({label}) files:\nrecorded {recorded_names:?}\nactual   {names:?}"
            ));
        } else {
            for (node, name) in recorded_files.iter().zip(&names) {
                let bytes = std::fs::read(case_dir.join(name)).expect("the written file reads");
                if node["exists"].as_bool() != Some(true) {
                    problems.push(format!(
                        "case {index}: {name} was written but recorded as not existing"
                    ));
                }
                if name.ends_with(".xml") {
                    // The recorded byte count and sha are skipped for an xml
                    // file: the id widths differ, as `mask_ids` explains.
                    let document = String::from_utf8(bytes).expect("the written document");
                    let context = format!("case {index} ({label}) file {name}");
                    id_structure(&document, &context, problems);
                    let recorded_text = node["text"].as_str().expect("the recorded text");
                    if mask_ids(recorded_text) != mask_ids(&document) {
                        problems.push(format!(
                            "{context} differs (ids masked):\n{}",
                            diff_fragments(&mask_ids(recorded_text), &mask_ids(&document))
                        ));
                    }
                } else {
                    if bytes.len() != node["bytes"].as_u64().expect("the recorded count") as usize {
                        problems.push(format!(
                            "case {index}: {name} is {} bytes, recorded {}",
                            bytes.len(),
                            node["bytes"]
                        ));
                    }
                    let recorded_sha = node["sha256"].as_str().expect("the recorded sha");
                    if sha256_hex(&bytes) != recorded_sha {
                        problems.push(format!(
                            "case {index}: {name} sha differs: {} recorded, {} written",
                            recorded_sha,
                            sha256_hex(&bytes)
                        ));
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Direction A: the pin reads what Ferroan wrote
// ---------------------------------------------------------------------------

/// The built oracle's artifacts directory, when the environment names it.
fn oracle_artifacts() -> Option<PathBuf> {
    std::env::var_os("FERROAN_REMOTE_ADMIN_ORACLE").map(PathBuf::from)
}

/// The oracle's apphost: the sibling of the built assembly, preferring the
/// `bin` output over any copy under `obj`.
fn oracle_apphost(artifacts: &Path) -> PathBuf {
    let mut best: Option<PathBuf> = None;
    let mut stack = vec![artifacts.to_path_buf()];
    while let Some(directory) = stack.pop() {
        let entries = std::fs::read_dir(&directory).unwrap_or_else(|error| {
            panic!(
                "the artifacts folder {} reads: {error}",
                directory.display()
            )
        });
        for entry in entries {
            let path = entry.expect("an artifacts entry").path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path
                .file_name()
                .is_some_and(|name| name == "RemoteAdminOracle.dll")
            {
                let in_bin = path.to_string_lossy().contains("/bin/");
                let better = match &best {
                    Some(previous) => in_bin && !previous.to_string_lossy().contains("/bin/"),
                    None => true,
                };
                if better {
                    best = Some(path);
                }
            }
        }
    }
    let dll = best.expect(
        "no RemoteAdminOracle.dll under the artifacts directory — build it with cargo xtask remote-admin generate",
    );
    let apphost = dll.with_file_name("RemoteAdminOracle");
    assert!(
        apphost.exists(),
        "the oracle apphost {} is missing beside its assembly",
        apphost.display()
    );
    apphost
}

/// One oracle reading: the apphost with its arguments, its single stdout JSON
/// object parsed.
fn run_oracle(artifacts: &Path, arguments: &[&str]) -> Value {
    let apphost = oracle_apphost(artifacts);
    let output = Command::new(apphost)
        .args(arguments)
        .output()
        .expect("the oracle runs");
    assert!(
        output.status.success(),
        "the oracle exited with {}:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("the oracle's stdout is one JSON object")
}

/// One member of a reading's `reply_members`, by name.
fn reading_member(reading: &Value, name: &str) -> Value {
    reading["reply_members"]
        .as_array()
        .expect("the reading carries its members")
        .iter()
        .find(|entry| entry["name"].as_str() == Some(name))
        .map(|entry| entry["value"].clone())
        .unwrap_or(Value::Null)
}

/// The three documents this crate's handlers write for the direction-A
/// readings: the prefilled channel saved as RAW32, the seeded scene saved as
/// a version-one document, and the same scene saved as a version-two
/// document. Each save runs through the recorded request, so the pin's own
/// bodies meet the file the dispatch produced.
async fn ferroan_saved_documents(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let fixture = fixture();
    let seed = seed_document(&fixture);
    let map = InitialTerrain::PinheadIsland
        .generate(256, 256)
        .expect("the island generates");
    let frame = Arc::new(TerrainFrame::start(map).expect("the frame starts"));
    frame
        .admin_load_xml(seed, SceneXmlFormat::Xml2)
        .expect("the seed answers")
        .wait()
        .await
        .expect("the seed settles")
        .expect("the seed document loads");
    let pattern = Heightmap::from_cells(256, 256, pattern_cells(256));
    frame
        .admin_install_heightmap(HeightmapInstall::Replace(pattern))
        .expect("the install answers")
        .wait()
        .await
        .expect("the install settles")
        .expect("the prefill installs");
    let region = AdminRegion {
        id: Uuid::parse_str(KITTED_ID).expect("the region id"),
        name: KITTED_REGION.to_owned(),
        frame: Some(Arc::clone(&frame)),
        stop: Arc::new(StopSlot::new()),
    };
    let admin = RemoteAdmin::new(&settings())
        .expect("the admin builds")
        .with_region(region);
    let caller: IpAddr = "127.0.0.1".parse().expect("the caller");
    let saves = [
        ("a prefilled channel saves as raw32", "out.r32"),
        (
            "version one is the default and writes the full document",
            "out-v1.xml",
        ),
        (
            "version two writes the full document with its groups run together",
            "out-v2.xml",
        ),
    ];
    let mut paths = Vec::with_capacity(saves.len());
    for (label, name) in saves {
        let request = case_by_label(&fixture, label)["request"]
            .as_str()
            .expect("the recorded save requests")
            .replace("<case>", dir.to_str().expect("the directory is UTF-8"));
        match admin.handle(request.as_bytes(), caller, false).await {
            Reply::Xml { .. } => {}
            _ => panic!("the {name} save did not answer XML"),
        }
        let path = dir.join(name);
        assert!(path.exists(), "the {name} save wrote nothing");
        paths.push(path);
    }
    let mut paths = paths.into_iter();
    (
        paths.next().expect("the r32"),
        paths.next().expect("the v1"),
        paths.next().expect("the v2"),
    )
}

/// The pin's `load-heightmap` reading of the RAW32 file Ferroan's dispatch
/// wrote: the load is accepted and the channel it lands on is the pattern,
/// byte for byte the file the replay compared against the recording.
#[tokio::test]
async fn the_pin_loads_the_heightmap_ferroan_wrote() {
    let Some(artifacts) = oracle_artifacts() else {
        eprintln!(
            "skipping the direction-A heightmap reading: set FERROAN_REMOTE_ADMIN_ORACLE to the built oracle's artifacts directory (cargo xtask remote-admin verify)"
        );
        return;
    };
    let dir = ferroan_testkit::TempDir::new("q734-direction-a-heightmap");
    let base = dir.path().to_path_buf();
    let outcome = ferroan_testkit::caught(async move {
        let fixture = fixture();
        let revision = fixture["revision"]
            .as_str()
            .expect("the recorded revision")
            .to_owned();
        let (saved, _, _) = ferroan_saved_documents(&base).await;
        let saved = saved.to_str().expect("the saved path is UTF-8").to_owned();
        let reading = run_oracle(
            &artifacts,
            &["load-heightmap", &saved, "--revision", &revision],
        );
        assert_eq!(
            reading_member(&reading, "accepted"),
            json!(1),
            "the pin accepted the heightmap load"
        );
        assert_eq!(
            reading_member(&reading, "success"),
            json!(1),
            "the pin loaded the heightmap Ferroan wrote"
        );
        let pattern_sha = case_by_label(&fixture, PREFILL_LABEL)["files"][0]["sha256"]
            .as_str()
            .expect("the recorded pattern sha");
        assert_eq!(
            reading["channel"]["digest"].as_str(),
            Some(pattern_sha),
            "the channel the pin read is not the pattern Ferroan saved"
        );
        assert_eq!(reading["channel"]["width"].as_u64(), Some(256));
        assert_eq!(reading["channel"]["height"].as_u64(), Some(256));
    })
    .await;
    dir.finish(outcome);
}

/// The pin's `load-heightmap` reading of a sparse RAW32 file against
/// Ferroan's own decode of the same bytes: which 16 m patches a heightmap file
/// load taints. The pin reads them off the channel the load installed, the
/// moment the call returns; Ferroan's side is [`ferroan_scene::load_raw32`],
/// the call the region's file-load path makes before it hands the decoded
/// channel to the frame for the install.
///
/// The recorded request runs too, so the file is loaded by the region's own
/// dispatch and the map it installed is read back — its cells, not its taints.
/// The frame's terrain check runs every fourth frame and spends the taints into
/// the patches it sends, so a taint count read off the live map is a race, and
/// that is also why the recording's `channel` node does not carry one. The
/// install, the check, the tick and the terrain row the tick hands the store
/// are required always-on in
/// `crates/ferroan-scene/src/frame/tests/scene_admin.rs`.
#[tokio::test]
async fn the_pin_taints_the_patches_the_sparse_file_touches() {
    let Some(artifacts) = oracle_artifacts() else {
        eprintln!(
            "skipping the direction-A taint reading: set FERROAN_REMOTE_ADMIN_ORACLE to the built oracle's artifacts directory (cargo xtask remote-admin verify)"
        );
        return;
    };
    let dir = ferroan_testkit::TempDir::new("q734-direction-a-taints");
    let base = dir.path().to_path_buf();
    let outcome = ferroan_testkit::caught(async move {
        let fixture = fixture();
        let revision = fixture["revision"]
            .as_str()
            .expect("the recorded revision")
            .to_owned();
        let body = sparse_body();
        let path = base.join("sparse.r32");
        std::fs::write(&path, &body).expect("the sparse file writes");
        let text = path.to_str().expect("the path is UTF-8").to_owned();

        // The recorded file-load request, over this file rather than the
        // fixture's own pattern.
        let request = case_by_label(&fixture, FILE_LOAD_LABEL)["request"]
            .as_str()
            .expect("the recorded file-load request")
            .replace("<case>", base.to_str().expect("the directory is UTF-8"))
            .replace("/pattern.r32", "/sparse.r32");
        assert!(
            request.contains("/sparse.r32"),
            "the recorded request no longer names the pattern file the rewrite starts from"
        );

        let island = InitialTerrain::PinheadIsland
            .generate(256, 256)
            .expect("the island generates");
        let frame = Arc::new(TerrainFrame::start(island).expect("the frame starts"));
        let region = AdminRegion {
            id: Uuid::parse_str(KITTED_ID).expect("the region id"),
            name: KITTED_REGION.to_owned(),
            frame: Some(Arc::clone(&frame)),
            stop: Arc::new(StopSlot::new()),
        };
        let admin = RemoteAdmin::new(&settings())
            .expect("the admin builds")
            .with_region(region);
        let caller: IpAddr = "127.0.0.1".parse().expect("the caller");
        match admin.handle(request.as_bytes(), caller, false).await {
            Reply::Xml { .. } => {}
            _ => panic!("the file load did not answer XML"),
        }
        let installed = frame
            .admin_heightmap_snapshot()
            .expect("the snapshot answers")
            .wait()
            .await
            .expect("the snapshot settles")
            .expect("the load installed a map");
        assert_eq!(installed.width(), 256, "the file's own dimensions");
        let installed_cells = installed.cells();
        for (x, y) in SPARSE_SAMPLES {
            assert_eq!(
                installed_cells[y * 256 + x],
                12.5,
                "the sample at ({x}, {y}) landed, so the dispatch read this file and not the island"
            );
        }
        assert_eq!(
            installed_cells[1], 0.0,
            "a cell that is not a sample stayed flat"
        );

        let reading = run_oracle(
            &artifacts,
            &["load-heightmap", &text, "--revision", &revision],
        );
        assert_eq!(
            reading_member(&reading, "accepted"),
            json!(1),
            "the pin accepted the heightmap load"
        );
        assert_eq!(
            reading_member(&reading, "success"),
            json!(1),
            "the pin loaded the sparse file"
        );
        let taints = reading["tainted_patches"]
            .as_object()
            .unwrap_or_else(|| panic!("the reading carries its taints: {reading}"));
        assert_eq!(taints["length"].as_u64(), Some(256), "16 by 16 patches");
        let patches: Vec<u64> = taints["patches"]
            .as_array()
            .expect("the patch list")
            .iter()
            .map(|patch| patch.as_u64().expect("a patch index"))
            .collect();
        assert_eq!(
            patches,
            SPARSE_PATCHES.to_vec(),
            "the pin's patches are not the five the samples touched"
        );
        assert_eq!(
            taints["count"].as_u64(),
            Some(patches.len() as u64),
            "the pin's count and its own patch list disagree"
        );

        let mut decoded = ferroan_scene::load_raw32(&body).expect("the body decodes");
        assert_eq!(
            decoded.tainted_patches(),
            SPARSE_PATCHES.len(),
            "Ferroan's decoder taints as many patches as the pin read"
        );
        assert_eq!(
            decoded.check_terrain_updates(),
            SPARSE_PATCHES
                .iter()
                .map(|patch| *patch as i32)
                .collect::<Vec<i32>>(),
            "Ferroan's check answers the same five patches, ascending"
        );
    })
    .await;
    dir.finish(outcome);
}

/// The pin's `load-xml` version-two reading of the document Ferroan's dispatch
/// wrote: both seeded groups placed with the document's own ids, exact.
#[tokio::test]
async fn the_pin_loads_the_v2_document_ferroan_wrote() {
    let Some(artifacts) = oracle_artifacts() else {
        eprintln!(
            "skipping the direction-A v2 reading: set FERROAN_REMOTE_ADMIN_ORACLE to the built oracle's artifacts directory (cargo xtask remote-admin verify)"
        );
        return;
    };
    let dir = ferroan_testkit::TempDir::new("q734-direction-a-v2");
    let base = dir.path().to_path_buf();
    let outcome = ferroan_testkit::caught(async move {
        let fixture = fixture();
        let revision = fixture["revision"]
            .as_str()
            .expect("the recorded revision")
            .to_owned();
        let (_, _, saved) = ferroan_saved_documents(&base).await;
        let saved = saved.to_str().expect("the saved path is UTF-8").to_owned();
        let reading = run_oracle(&artifacts, &["load-xml", &saved, "2", "--revision", &revision]);
        assert_eq!(
            reading_member(&reading, "loaded"),
            json!(1),
            "the pin loaded the v2 document Ferroan wrote"
        );
        assert_eq!(reading_member(&reading, "switched"), json!(1));
        assert_eq!(
            reading["groups"].as_array(),
            Some(&vec![
                json!({"name": "Q734APart1", "parts": 2, "root": "00000000-0000-0000-0000-000000000010"}),
                json!({"name": "Q734BPart1", "parts": 2, "root": "00000000-0000-0000-0000-000000000020"}),
            ]),
            "the groups the pin derived are not the seeded two: {}",
            reading["groups"]
        );
    })
    .await;
    dir.finish(outcome);
}

/// The pin's `load-xml` version-one reading of the document Ferroan's
/// dispatch wrote: the version-one walk regenerates every root, so both
/// groups arrive under fresh version-4 uuids with the pin's own names and
/// part counts.
#[tokio::test]
async fn the_pin_regenerates_ids_loading_the_v1_document_ferroan_wrote() {
    let Some(artifacts) = oracle_artifacts() else {
        eprintln!(
            "skipping the direction-A v1 reading: set FERROAN_REMOTE_ADMIN_ORACLE to the built oracle's artifacts directory (cargo xtask remote-admin verify)"
        );
        return;
    };
    let dir = ferroan_testkit::TempDir::new("q734-direction-a-v1");
    let base = dir.path().to_path_buf();
    let outcome = ferroan_testkit::caught(async move {
        let fixture = fixture();
        let revision = fixture["revision"]
            .as_str()
            .expect("the recorded revision")
            .to_owned();
        let (_, saved, _) = ferroan_saved_documents(&base).await;
        let saved = saved.to_str().expect("the saved path is UTF-8").to_owned();
        let reading = run_oracle(
            &artifacts,
            &["load-xml", &saved, "1", "--revision", &revision],
        );
        assert_eq!(
            reading_member(&reading, "loaded"),
            json!(1),
            "the pin loaded the v1 document Ferroan wrote"
        );
        assert_eq!(reading_member(&reading, "switched"), json!(1));
        let groups = reading["groups"].as_array().expect("the reading's groups");
        assert_eq!(groups.len(), 2, "the pin placed both groups: {groups:#?}");
        let mut names: Vec<&str> = vec![];
        for group in groups {
            names.push(group["name"].as_str().expect("the group names"));
            assert_eq!(
                group["parts"].as_u64(),
                Some(2),
                "the group {} lost a part",
                group["name"]
            );
            let root = group["root"].as_str().expect("the exact roots");
            assert!(
                root != "00000000-0000-0000-0000-000000000010"
                    && root != "00000000-0000-0000-0000-000000000020",
                "the pin kept the document's root {root} instead of regenerating it"
            );
            assert_eq!(
                root.chars().nth(14),
                Some('4'),
                "the regenerated root {root} is not a version-4 uuid"
            );
            assert!(
                matches!(
                    root.chars().nth(19),
                    Some('8') | Some('9') | Some('a') | Some('b')
                ),
                "the variant nibble of {root} is not the uuid shape both stacks produce"
            );
        }
        names.sort();
        assert_eq!(
            names,
            ["Q734APart1", "Q734BPart1"],
            "the pin placed the document's two groups"
        );
    })
    .await;
    dir.finish(outcome);
}
