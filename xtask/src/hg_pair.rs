// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask live hg-pair [--write]` (Q37a1b) and `hg-cross [--write]`
//! (Q37a1c): the hypergrid baselines. Two HG grids from the one
//! [`super::grid_hg`] template — each with its own port slots, its own MySQL
//! region store, its own account row and region — come up together, are
//! probed over raw sockets, are linked both ways through the console
//! `link-region` command and the gatekeeper's `link_region`, and everything
//! the pair answers is recorded: `hg-pair` into
//! `fixtures/hg-baseline/baselines.json` from two grids built from the pin's
//! tree, `hg-cross` into `fixtures/hg-baseline/ngc12-baselines.json` from
//! grid a on the pin's and grid b on the NGC 1.2 revision's. The plain first
//! grid does not start and no existing run form starts more processes than it
//! did before; the manager's 23 December 2026 decision (option (b) of
//! [docs/found/Q37a1b.md](../../docs/found/Q37a1b.md)) gave Q37a1b the
//! pair, because the harness's first grid carries none of the hypergrid
//! config at this pin and one of the two directions was not a baseline at
//! all.
//!
//! Without `--write` the run records afresh and compares against the
//! committed fixture; `--write` rewrites it. The comparison is the gate;
//! this command is how the fixture comes to be re-recorded after an
//! intentional pin move.
//!
//! What the recording carries, per grid and in both directions:
//!
//! * `/helo` on GET, HEAD and POST — the `HeloServiceInConnector` surface
//!   (`HeloServerConnector.cs` 48-78): 200 with `X-Handlers-Provided` on
//!   GET and HEAD, 405 on POST.
//! * grid info in both forms — `/get_grid_info` (XML), `/json_grid_info`
//!   and the root XML-RPC `get_grid_info` call
//!   (`GridInfoServerInConnector.cs` 47-51).
//! * the gatekeeper's `link_region` for a known, an unknown and an empty
//!   region name (`GatekeeperServerConnector.cs` 89,
//!   `GatekeeperService.LinkLocalRegion`), plus one malformed body — the
//!   root's 404.
//! * the console `link-region` operations (`HypergridLinker.cs` 118-120,
//!   547-578): a successful link each way (the hyperlink rows each side
//!   keeps), an unknown remote name, a link to a listener that accepts and
//!   never answers (the connector's ten-second caller timeout,
//!   `GatekeeperServiceConnector.cs` 98) and a link to a port nothing
//!   listens on.
//! * each grid's `regions` table through the schema server's `mysql`
//!   client — the pin's own store, the rows the links wrote.
//!
//! The folding rules, each with its reason:
//!
//! * **Port tokens.** The eight ports the run allocates (six slots from
//!   [`super::ports::alloc_hg_pair`], the stall listener and the dead port
//!   from the dynamic tail) move with `FERROAN_LIVE_PORT_BASE`, so every
//!   maximal decimal digit run in the recorded text that equals one of them
//!   is replaced with that port's fixed token below. A run directly after a
//!   `-` is never replaced: the sentinel UUID `m_HGMapImage` carries `1111`
//!   and `9999` sections
//!   (`GatekeeperServiceConnector.cs` 49), and a base whose slot lands on
//!   either of those numbers must not corrupt them.
//! * **Member order.** The XML-RPC replies' struct members are recorded in
//!   ordinal key order, values verbatim — the rule
//!   `fixtures/grid/gridinfo.json` already carries, because the live
//!   Hashtable order changes every process (`HypergridHandlers.cs`
//!   132-139 fills a Hashtable; the serializer walks its live order).
//! * **The dump's per-process columns.** [`DUMP_SQL`] folds `last_seen`
//!   with the same `IF(last_seen = 0, 'zero', 'clock')` the
//!   `grid_compare.rs` dump carries — the two sides stamp it a moment
//!   apart — and folds the two columns the pin draws per process to the
//!   class of value they are: `regionSecret`, where a region's own secret is
//!   `UUID.Random()` per process (`RegionInfo.cs` 57) but a hyperlink row's
//!   is the remote handle as text and reproduces, and `regionMapTexture`,
//!   where both the own region's map tile (`WorldMapModule.cs` 1610) and a
//!   downloaded hypergrid tile (`GatekeeperServiceConnector.GetMapImage`)
//!   are stored under `UUID.Random()`, while the sentinel and the zero UUID
//!   are behaviours and stay named.
//! * **Headers.** `Date` and `Keep-Alive` are per-run and the `Server`
//!   header is the web server's own; the steps record the status, the
//!   content type, the `Connection`, the CORS and `X-Handlers-Provided`
//!   headers and the reply bytes, and nothing else.
//!
//! The quirk the recording carries rather than resolves:
//! `GatekeeperServiceConnector.LinkRegion` returns `true` on a false
//! `result` (`GatekeeperServiceConnector.cs` 118-158 — the responder's
//! verdict never becomes the connector's return value), so an unknown name
//! fails the caller's zero-UUID check with `Remote region could not be
//! found` (`HypergridLinker.cs` 366-371) and the responder's own reason
//! never crosses the wire (`HypergridHandlers.cs` 132-139 drops it). The
//! fixture records both failure texts; Q37a2 judges them.
//!
//! What is recorded and replayed: the gatekeeper probes, by Q37a2a, from the
//! services crate's own gatekeeper tests and from `ferroan-robust`'s
//! registration test; and the console `link-region` outputs and the two
//! `regions` dumps, by the same item from
//! `crates/ferroan-services/src/grid/hypergrid_linker/tests.rs`, which drives
//! every recorded command through the linker and compares the printed line and
//! the stored row against the recording. What stays unplayed is the command's
//! own entry — the usage text and the XML link file, Q37a2b's — and, inside the
//! replay, the `regionMapTexture` cell, which this build does not fetch and
//! asserts as a divergence, the coordinate the `RegionURI` form draws from
//! `Random.Shared`, and the harness's wall-clock band. The replay that runs
//! today is
//! `crates/ferroan-robust/tests/hg_baseline.rs`: `/helo` and grid info —
//! the surfaces P0.12 and Q29e put in Ferroan — against the mount
//! `ferroan-robust` serves, `mount_root_and_status`: the merged root
//! dispatch beside `status_router`, since `/` has one owner and
//! `status_router` mounts no route for it, from each grid's `ini`
//! projection.
//!
//! Every read is bounded before it allocates: one probe reply stops at
//! `live.hg-reply-bytes`, one `regions` dump at `live.hg-dump-bytes`, the
//! console log reads at the `live.hg-log-bytes` cap the second grid's
//! witnesses already use, and the committed fixture at 1 MiB the way
//! `grid_capture.rs` reads fixtures, whose overrun names the path and no id.
//! The three bounds with a registered id refuse through `ferroan_diag`.

#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

// Both of these carry the gate of their definition, the way
// `profiles_compare.rs` carries `clip`'s: `clip` exists on Linux and in every
// test build, and this run's two callers of it — `first_difference` and
// through it `compare_fixture` — carry the same gate so the comparison and
// its tests compile on every host. `Engine` names a MySQL store and is the
// Linux harness's alone.
#[cfg(target_os = "linux")]
use crate::form_compare::Engine;
#[cfg(any(target_os = "linux", test))]
use crate::form_compare::clip;
use crate::live;

/// The pin the baselines are recorded at: the read-only reference checkout
/// `cargo xtask live build` publishes from.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
/// The fixture's suite name, the way `fixtures/grid/gridinfo.json` carries
/// its own.
const SUITE: &str = "hg-baselines";
/// The committed fixture, under the repository root.
const FIXTURE_DIR: &str = "fixtures/hg-baseline";
const FIXTURE_FILE: &str = "baselines.json";
/// The cross leg's committed fixture (Q37a1c), recorded beside the
/// Pin10-to-Pin10 baseline in the same folder: `hg-pair` writes
/// [`FIXTURE_FILE`] and `hg-cross` writes this one.
const FIXTURE_FILE_NGC12: &str = "ngc12-baselines.json";
/// The committed fixture's read bound: the same 1 MiB `grid_capture.rs`
/// puts on the fixtures it compares.
const FIXTURE_BYTES: u64 = 1024 * 1024;

/// One probe reply's read bound, the `live.hg-reply-bytes` limit
/// (`docs/limits/live.hg-reply-bytes.md`). The largest reply the recording
/// carries is the known-name `link_region` struct at 807 bytes at Pin10,
/// measured from `fixtures/hg-baseline/baselines.json`, which is the figure
/// that entry file carries: 799 for the first grid's own reply, 700 for an
/// unknown name and 685 for an empty one. The bound leaves three orders of
/// magnitude over the largest.
const REPLY_BYTES: u64 = 1024 * 1024;
/// One `regions` dump's read bound, the `live.hg-dump-bytes` limit
/// (`docs/limits/live.hg-dump-bytes.md`). The pair's grids hold one region
/// row and one hyperlink row each.
const DUMP_BYTES: u64 = 4 * 1024 * 1024;

// The port tokens. Fixed values outside every run's allocated block and
// outside the ephemeral range, so the recorded text names the role of a
// port and not the base the run happened to take.
const TOKEN_A_PUBLIC: u16 = 9010;
const TOKEN_A_PRIVATE: u16 = 9011;
const TOKEN_A_REGION: u16 = 9012;
const TOKEN_B_PUBLIC: u16 = 9013;
const TOKEN_B_PRIVATE: u16 = 9014;
const TOKEN_B_REGION: u16 = 9015;
const TOKEN_STALL: u16 = 9016;
const TOKEN_DEAD: u16 = 9017;

/// The partner grid's identity (Q37a1b): the second HG grid of the pair,
/// rendered from the same [`super::grid_hg::HgGrid`] template as the
/// harness's `--hg` second grid. Its own name, nick, region, UUID, estate
/// owner and location; the account names are the region ini's shared
/// `[Estates]` literals (`super::grid_hg::HG_ACCOUNT_FIRST` and friends) —
/// the account row itself is this grid's own, in its own store, under this
/// estate owner UUID.
const PARTNER_GRID_NAME: &str = "Ferroan HG Partner Grid";
const PARTNER_GRID_NICK: &str = "ferroan-hg-partner";
const PARTNER_REGION_NAME: &str = "Ferroan HG Partner";
/// A valid v4, distinct from the first grid's regions and from the
/// harness second grid's.
const PARTNER_REGION_UUID: &str = "b7d4e2f9-5c18-4a63-9e07-2f8b1d64a3c5";
const PARTNER_ESTATE_OWNER: &str = "5f3a9c21-8d74-4b0e-a6c8-1e97b4d2f830";
/// Two tiles east of the harness second grid's location, 1004 against 1002:
/// the two pair grids keep the template's coordinates clear of each other, as
/// [`super::grid_hg`] keeps the second grid's clear of the first's neighbour.
const PARTNER_X: u32 = 1004;
const PARTNER_Y: u32 = 1000;

/// The console outputs the link operations answer with, as the pin writes
/// them: `HypergridLinker.cs` 575 and 577 carry the two `MainConsole.Output`
/// texts, and the two reasons are the connector's own
/// (`GatekeeperServiceConnector.cs` 101-106) and the zero-UUID check
/// (`HypergridLinker.cs` 366-371).
const OUTPUT_LINKED: &str = "Hyperlink established";
const OUTPUT_REMOTE_NOT_FOUND: &str = "Failed to link region: Remote region could not be found";
const OUTPUT_ERROR_CONTACTING: &str = "Failed to link region: Error contacting remote server";

/// The console link coordinates, region coordinates. None collides with
/// either grid's own region (grid a at 1002,1000; grid b at 1004,1000), and
/// no failed operation writes a row, so each stays free for the run.
const LINK_SUCCESS_X: u32 = 1000;
const LINK_SUCCESS_Y: u32 = 1000;
const LINK_UNKNOWN_X: u32 = 1001;
const LINK_UNKNOWN_Y: u32 = 1001;
const LINK_STALL_X: u32 = 1002;
const LINK_STALL_Y: u32 = 1002;
const LINK_DEAD_X: u32 = 1002;
const LINK_DEAD_Y: u32 = 1003;
/// The unknown remote name the failing console links ask for. No grid at
/// this pin carries a region by this name.
const LINK_UNKNOWN_NAME: &str = "No Such Region";

/// A body that is not XML-RPC: the root answers 404 with an empty body, the
/// shape `fixtures/grid/gridinfo.json` already records.
const MALFORMED_BODY: &str = "<not-a-methodCall>";

/// The `regions` table dump's statement: the column list the
/// `grid_compare.rs` dump carries, the same `last_seen` fold, the pin's
/// default realm (`GridServiceBase.cs` 43, 65) and the same `ORDER BY
/// uuid`.
///
/// Two columns carry values the pin draws per process, and the dump folds
/// each to the class of value it is rather than recording a value that
/// cannot reproduce:
///
/// * `regionSecret` — a region's own secret is `UUID.Random()` per process
///   (`RegionInfo.cs` 57), while a hyperlink row's secret is the remote
///   region's handle as text (`HypergridLinker.cs` 234, 410), which
///   reproduces. A decimal run stays as written; a UUID shape folds to
///   `random-uuid`; the zero UUID to `zero`.
/// * `regionMapTexture` — the own region's texture is the map tile asset
///   `WorldMapModule.GenerateMaptile` stores under `UUID.Random()`
///   (`WorldMapModule.cs` 1557, 1610), and a hyperlink's is the asset
///   `GatekeeperServiceConnector.GetMapImage` stores under `UUID.Random()`
///   after the download succeeds, or the `m_HGMapImage` sentinel
///   (`GatekeeperServiceConnector.cs` 49) when it fails. The sentinel and
///   the zero UUID are behaviors and stay named; any other UUID folds to
///   `random-uuid`.
const DUMP_SQL: &str = "SELECT uuid, regionHandle, regionName, regionRecvKey, regionSendKey, \
 CASE WHEN regionSecret = '00000000-0000-0000-0000-000000000000' THEN 'zero' \
 WHEN regionSecret REGEXP '^[0-9]+$' THEN regionSecret \
 WHEN regionSecret REGEXP '^[0-9a-f]{8}-[0-9a-f]{4}-' THEN 'random-uuid' \
 ELSE regionSecret END AS regionSecret, \
 regionDataURI, serverIP, serverPort, serverURI, locX, locY, \
 locZ, eastOverrideHandle, westOverrideHandle, southOverrideHandle, \
 northOverrideHandle, regionAssetURI, regionAssetRecvKey, regionAssetSendKey, \
 regionUserURI, regionUserRecvKey, regionUserSendKey, \
 CASE WHEN regionMapTexture = '00000000-0000-1111-9999-000000000013' THEN 'sentinel' \
 WHEN regionMapTexture = '00000000-0000-0000-0000-000000000000' THEN 'zero' \
 WHEN regionMapTexture REGEXP '^[0-9a-f]{8}-[0-9a-f]{4}-' THEN 'random-uuid' \
 ELSE regionMapTexture END AS regionMapTexture, \
 serverHttpPort, serverRemotingPort, owner_uuid, originUUID, access, ScopeID, \
 sizeX, sizeY, flags, IF(last_seen = 0, 'zero', 'clock'), PrincipalID, Token, \
 parcelMapTexture, viewerLocalAddress FROM `regions` ORDER BY uuid;";

/// One grid's answer band for a console operation. `Immediate` is what a
/// loopback gatekeeper answers inside; `CallerTimeout` is the connector's
/// ten-second `HttpClient` (`GatekeeperServiceConnector.cs` 98) against a
/// listener that never answers. The run asserts the band: an operation
/// outside it means the thing it was meant to measure did not happen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Band {
    Immediate,
    CallerTimeout,
}

impl Band {
    fn word(self) -> &'static str {
        match self {
            Band::Immediate => "immediate",
            Band::CallerTimeout => "caller-timeout",
        }
    }
}

/// The run's eight ports: the pair's two grids from the slot allocator and
/// the stall listener and dead port from the dynamic tail.
struct Ports {
    a_public: u16,
    a_private: u16,
    a_region: u16,
    b_public: u16,
    b_private: u16,
    b_region: u16,
    stall: u16,
    dead: u16,
}

impl Ports {
    /// The (actual, token) pairs in fixture order.
    fn all(&self) -> [(u16, u16); 8] {
        [
            (self.a_public, TOKEN_A_PUBLIC),
            (self.a_private, TOKEN_A_PRIVATE),
            (self.a_region, TOKEN_A_REGION),
            (self.b_public, TOKEN_B_PUBLIC),
            (self.b_private, TOKEN_B_PRIVATE),
            (self.b_region, TOKEN_B_REGION),
            (self.stall, TOKEN_STALL),
            (self.dead, TOKEN_DEAD),
        ]
    }

    /// Recorded text: every maximal decimal digit run equal to one of the
    /// run's ports becomes that port's token. A run directly after `-`
    /// survives untouched, so the sentinel UUID's dash-separated sections
    /// (`0000-1111-9999-...`) are never corrupted by a base whose slot
    /// lands on one of those numbers.
    fn tokenize(&self, text: &str) -> String {
        let map: Vec<(String, String)> = self
            .all()
            .into_iter()
            .map(|(actual, token)| (actual.to_string(), token.to_string()))
            .collect();
        replace_digit_runs(text, &map)
    }
}

/// The two trees a run draws its grids from (Q37a1c).
///
/// `hg-pair` gives both grids the pin's tree and records [`FIXTURE_FILE`].
/// `hg-cross` gives grid a the pin's tree and grid b the NGC 1.2 revision's,
/// and records [`FIXTURE_FILE_NGC12`] beside it. Grid b's identity constants
/// are [`partner_grid`] in both runs, so the tree grid b came from is the
/// only variable between the two fixtures — which is what makes the cross
/// run's expected result no difference at all, and any difference a finding.
///
/// Gated with the comparison it feeds, for the reason `compare_fixture`'s
/// own comment gives, so its two methods have a test off Linux too.
#[cfg(any(target_os = "linux", test))]
struct Legs {
    /// The command form this run is. It names the report line and the command
    /// a reader is told to run to re-record.
    form: &'static str,
    /// The fixture file this run writes; both forms compare [`FIXTURE_FILE`].
    file: &'static str,
    /// Grid b's tree: its source root and its RegionServer publish directory.
    b_source: PathBuf,
    b_publish: PathBuf,
    /// Grid b's revision, recorded in the fixture's `trees` so a reader knows
    /// which tree produced which grid.
    b_revision: String,
}

#[cfg(any(target_os = "linux", test))]
impl Legs {
    /// Whether grid b came from the cross revision rather than the pin.
    fn is_cross(&self) -> bool {
        self.file == FIXTURE_FILE_NGC12
    }

    /// The two revisions the grids ran from, for the fixture's `trees` field.
    /// The pair returns `None`: both of its grids are the pin, and its
    /// committed fixture carries no such field, which this change does not
    /// rewrite.
    fn trees(&self) -> Option<[&str; 2]> {
        self.is_cross().then_some([PIN, self.b_revision.as_str()])
    }
}

/// The pair's tree for both grids: the pin's, the one `cargo xtask live build`
/// publishes.
#[cfg(target_os = "linux")]
fn pin_legs() -> Result<Legs, String> {
    let revision = crate::oracle_reference::read_pins()?.tranquillity;
    Ok(Legs {
        form: "hg-pair",
        file: FIXTURE_FILE,
        b_source: live::source_dir(),
        b_publish: live::publish_dir(),
        b_revision: revision,
    })
}

/// The cross leg's tree for grid b (Q37a1c): built on demand, because the
/// reference checkout is read and the cross tree carries the one-file `sdk`
/// override [D-Q37a1c](../../docs/decisions/D-Q37a1c-ngc12-sdk-override.md)
/// records. Grid a stays on the pin's tree.
#[cfg(target_os = "linux")]
fn cross_legs() -> Result<Legs, String> {
    let source = live::ensure_ngc12_built()?;
    let revision = crate::oracle_reference::read_pins()?.tranquillity_ngc12;
    Ok(Legs {
        form: "hg-cross",
        file: FIXTURE_FILE_NGC12,
        b_source: source.clone(),
        b_publish: live::tree_region_publish(&source),
        b_revision: revision,
    })
}

/// The partner grid's descriptor (Q37a1b).
fn partner_grid() -> super::grid_hg::HgGrid {
    super::grid_hg::HgGrid {
        label: "pair grid b",
        subdirectory: "hg-b",
        grid_name: PARTNER_GRID_NAME,
        grid_nick: PARTNER_GRID_NICK,
        region_name: PARTNER_REGION_NAME,
        region_uuid: PARTNER_REGION_UUID,
        estate_owner: PARTNER_ESTATE_OWNER,
        account_first: super::grid_hg::HG_ACCOUNT_FIRST,
        account_last: super::grid_hg::HG_ACCOUNT_LAST,
        account_email: super::grid_hg::HG_ACCOUNT_EMAIL,
        x: PARTNER_X,
        y: PARTNER_Y,
    }
}

/// Replace every maximal decimal digit run in `text` that equals a `map`
/// key with its value. Byte-scanned: multi-byte UTF-8 never contains an
/// ASCII digit byte, so runs end at character boundaries and the copied
/// text between runs is always a valid slice.
fn replace_digit_runs(text: &str, map: &[(String, String)]) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut copy_from = 0;
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        // A run right after a `-` is a UUID section, not a port.
        if start > 0 && bytes[start - 1] == b'-' {
            continue;
        }
        let run = &text[start..index];
        if let Some((_, replacement)) = map.iter().find(|(from, _)| from == run) {
            out.push_str(&text[copy_from..start]);
            out.push_str(replacement);
            copy_from = index;
        }
    }
    out.push_str(&text[copy_from..]);
    out
}

/// The XML-RPC `get_grid_info` call, the shape `fixtures/grid/gridinfo.json`
/// records.
fn grid_info_call() -> String {
    "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall><methodName>get_grid_info</methodName><params /></methodCall>".to_string()
}

/// The XML-RPC `link_region` call with one `region_name` member — the shape
/// the pin's own connector sends (`GatekeeperServiceConnector.cs` 84-95:
/// one Hashtable with `region_name`, one param, method `link_region`).
///
/// An empty name is spelled the way the pin's request writer spells one: the
/// sixteen captured `region_name` members in `fixtures/grid/linker.json` that
/// carry no name write `<value><string /></value>`, the writer self-closing the
/// empty string the way its response writer does. `<string></string>` and
/// `<string />` are one element to any XML reader, so the pin's deserializer
/// boxes both as `null` — Q36a recorded that rule from
/// `fixtures/login/request-types.json`'s `empty` case — and the reply this
/// probe records does not move with the spelling. What moves is the request,
/// which now matches what `ferroan_services::gatekeeper_connector` posts for
/// the same name rather than a form the pin's serializer never writes.
fn link_region_call(region_name: &str) -> String {
    let member = if region_name.is_empty() {
        "<value><string /></value>".to_string()
    } else {
        format!("<value><string>{region_name}</string></value>")
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall><methodName>link_region</methodName>\
         <params><param><value><struct><member><name>region_name</name>{member}</member></struct></value></param></params></methodCall>"
    )
}

/// A reply's struct members in ordinal key order, values verbatim — the
/// canonicalization `tools/grid-oracle/ServiceMode.cs` 1262-1285 carries
/// through its `OrderedTable`, done here by reordering the `<member>`
/// blocks the pin's serializer wrote instead of re-serializing, so every
/// byte outside the member order is the pin's own. That holds only while the
/// blocks tile the struct's content, which the check below measures rather
/// than assumes. Names are ASCII at this pin, where Rust's byte-wise `Ord`
/// and .NET's `StringComparer.Ordinal` agree.
fn sort_struct_members(body: &str) -> Result<String, String> {
    let bytes = body.as_bytes();
    let open =
        find_tag(bytes, b"<struct>").ok_or_else(|| "the reply carries no <struct>".to_string())?;
    let content_start = open + "<struct>".len();
    // The matching close, over nested structs.
    let mut depth = 1usize;
    let mut index = content_start;
    let mut content_end = None;
    while index < bytes.len() {
        if starts_at(bytes, index, b"<struct>") {
            depth += 1;
            index += "<struct>".len();
        } else if starts_at(bytes, index, b"</struct>") {
            depth -= 1;
            if depth == 0 {
                content_end = Some(index);
                break;
            }
            index += "</struct>".len();
        } else {
            index += 1;
        }
    }
    let content_end =
        content_end.ok_or_else(|| "the reply's <struct> is not closed".to_string())?;
    let content = &body[content_start..content_end];
    let content_bytes = content.as_bytes();
    // The top-level <member> blocks, in the order they were written.
    let mut blocks: Vec<&str> = Vec::new();
    let mut index = 0;
    while index < content_bytes.len() {
        if starts_at(content_bytes, index, b"<member>") {
            let start = index;
            index += "<member>".len();
            let mut member_depth = 1;
            while index < content_bytes.len() {
                if starts_at(content_bytes, index, b"<member>") {
                    member_depth += 1;
                    index += "<member>".len();
                } else if starts_at(content_bytes, index, b"</member>") {
                    member_depth -= 1;
                    index += "</member>".len();
                    if member_depth == 0 {
                        break;
                    }
                } else {
                    index += 1;
                }
            }
            if member_depth != 0 {
                return Err("a <member> block is not closed".to_string());
            }
            blocks.push(&content[start..index]);
        } else if starts_at(content_bytes, index, b"</member>") {
            return Err("a </member> appears outside a <member> block".to_string());
        } else {
            index += 1;
        }
    }
    if blocks.is_empty() {
        return Err("the struct carries no members".to_string());
    }
    // The blocks must tile the struct's content. The rebuild writes the
    // envelope, the member blocks in ordinal order and the rest of the body,
    // so a byte inside `<struct>…</struct>` belonging to no member block —
    // whitespace between two of them, a comment, anything a serializer adds —
    // would be dropped without a word, and the recording would then carry a
    // struct the pin never sent while the comparison stayed green on both
    // sides. Whether the pin's serializer tiles its output is a property of
    // an external program this row does not control, so it is measured on
    // every recording rather than assumed.
    let mut tiled = String::with_capacity(content.len());
    for block in &blocks {
        tiled.push_str(block);
    }
    if tiled != content {
        return Err(format!(
            "the struct's member blocks cover {} of its {} content bytes",
            tiled.len(),
            content.len()
        ));
    }
    let mut named: Vec<(&str, &str)> = Vec::with_capacity(blocks.len());
    let mut seen: Vec<&str> = Vec::with_capacity(blocks.len());
    for block in &blocks {
        let name = member_name(block)?;
        if seen.contains(&name) {
            return Err(format!("the struct carries the member {name:?} twice"));
        }
        seen.push(name);
        named.push((name, block));
    }
    named.sort_unstable_by(|left, right| left.0.cmp(right.0));
    let mut out = String::with_capacity(body.len());
    out.push_str(&body[..content_start]);
    for (_, block) in &named {
        out.push_str(block);
    }
    out.push_str(&body[content_end..]);
    Ok(out)
}

/// The first `<member>`'s `<name>` text.
fn member_name(block: &str) -> Result<&str, String> {
    let rest = block
        .strip_prefix("<member>")
        .ok_or_else(|| "a member block lost its opening".to_string())?;
    let offset = find_tag(rest.as_bytes(), b"<name>")
        .ok_or_else(|| "a member carries no <name>".to_string())?;
    let start = offset + "<name>".len();
    let close = find_tag_at(rest.as_bytes(), start, b"</name>")
        .ok_or_else(|| "a member's <name> is not closed".to_string())?;
    Ok(&rest[start..close])
}

/// The position of `tag` at or after `from`, or `None`.
fn find_tag_at(bytes: &[u8], from: usize, tag: &[u8]) -> Option<usize> {
    (from..bytes.len()).find(|&index| bytes[index..].starts_with(tag))
}

/// Whether `tag` starts exactly at `index`.
fn starts_at(bytes: &[u8], index: usize, tag: &[u8]) -> bool {
    bytes[index..].starts_with(tag)
}

/// The position of the first `tag`.
fn find_tag(bytes: &[u8], tag: &[u8]) -> Option<usize> {
    find_tag_at(bytes, 0, tag)
}

/// Lowercase hex, the fixture's reply encoding.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// One ordered JSON object, the fixture's step shape.
fn obj(pairs: Vec<(&str, Value)>) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in pairs {
        map.insert(key.to_owned(), value);
    }
    Value::Object(map)
}

/// The first difference between two recorded values, as a message naming
/// the path and the label. Objects compare key by key in any order; arrays
/// compare entry by entry, each keyed by its `label` when it carries one.
///
/// Gated with the `clip` import it reads: Linux and every test build, which
/// is where the comparison runs and where its tests are.
#[cfg(any(target_os = "linux", test))]
fn first_difference(path: &str, want: &Value, got: &Value) -> Option<String> {
    match (want, got) {
        (Value::Object(wanted), Value::Object(found)) => {
            for (key, wanted_value) in wanted {
                match found.get(key) {
                    None => {
                        return Some(format!(
                            "{path}.{key}: the fixture carries it, the fresh recording does not"
                        ));
                    }
                    Some(found_value) => {
                        if let Some(diff) =
                            first_difference(&format!("{path}.{key}"), wanted_value, found_value)
                        {
                            return Some(diff);
                        }
                    }
                }
            }
            for key in found.keys() {
                if !wanted.contains_key(key) {
                    return Some(format!(
                        "{path}.{key}: the fresh recording carries it, the fixture does not"
                    ));
                }
            }
            None
        }
        (Value::Array(wanted), Value::Array(found)) => {
            if wanted.len() != found.len() {
                return Some(format!(
                    "{path}: the fixture carries {} entries, the fresh recording {}",
                    wanted.len(),
                    found.len()
                ));
            }
            for (index, (wanted_value, found_value)) in wanted.iter().zip(found).enumerate() {
                let label = wanted_value
                    .get("label")
                    .and_then(Value::as_str)
                    .map_or_else(|| format!("#{index}"), str::to_owned);
                if let Some(diff) =
                    first_difference(&format!("{path}[{label}]"), wanted_value, found_value)
                {
                    return Some(diff);
                }
            }
            None
        }
        _ if want == got => None,
        _ => Some(format!(
            "{path}: the fixture says {}, the fresh recording says {}",
            clip(&want.to_string()),
            clip(&got.to_string())
        )),
    }
}

/// One HTTP probe's recorded fields.
struct ProbeReply {
    status: u16,
    content_type: String,
    connection: String,
    x_handlers: Option<String>,
    cors: Option<String>,
    body: Vec<u8>,
}

/// One probe over a raw socket: a fresh connection, `Connection: close`,
/// the reply read to `live.hg-reply-bytes` and refused past it. The method,
/// path and content type are checked before the request is written, the way
/// [`crate::form_compare::post_body`] checks them, so a label can never put
/// control characters into the request line.
fn probe(
    port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
    content_type: Option<&str>,
) -> Result<ProbeReply, String> {
    if method.is_empty() || !method.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return Err(format!("refusing method {method:?}"));
    }
    if !path.starts_with('/')
        || path
            .bytes()
            .any(|byte| byte.is_ascii_control() || byte == b' ')
    {
        return Err(format!("refusing path {path:?}"));
    }
    if let Some(content_type) = content_type
        && content_type.bytes().any(|byte| byte.is_ascii_control())
    {
        return Err(format!("refusing content type {content_type:?}"));
    }
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    if let Some(content_type) = content_type {
        request.push_str(&format!("Content-Type: {content_type}\r\n"));
    }
    if let Some(body) = body {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("Connection: close\r\n\r\n");
    if let Some(body) = body {
        request.push_str(body);
    }
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))
        .map_err(|error| format!("could not connect to 127.0.0.1:{port}: {error}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .map_err(|error| format!("could not set the read timeout: {error}"))?;
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("could not write the request: {error}"))?;
    let raw = read_capped(
        &mut stream,
        REPLY_BYTES,
        ferroan_diag::LIVE_HG_REPLY_BYTES,
        "hypergrid pair probe reply",
    )?;
    parse_probe(&raw, port)
}

/// A read that stops at `cap` plus one byte and refuses past the bound
/// under its own limit id — the shape `form_compare.rs`'s capped command
/// read carries, generalized to any reader.
fn read_capped<R: Read>(
    mut reader: R,
    cap: u64,
    id: &'static str,
    route: &str,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader
            .read(&mut chunk)
            .map_err(|error| format!("could not read the {route}: {error}"))?;
        if read == 0 {
            break;
        }
        let observed = out.len() as u64 + read as u64;
        if observed > cap {
            ferroan_diag::refuse(id, ferroan_diag::Kind::Hard, cap, observed, route);
            return Err(format!("the {route} exceeds {id} ({cap} bytes)"));
        }
        out.extend_from_slice(&chunk[..read]);
    }
    Ok(out)
}

/// The probe's reply fields: the status line, the four headers the steps
/// record and the body bytes.
fn parse_probe(raw: &[u8], port: u16) -> Result<ProbeReply, String> {
    let text = std::str::from_utf8(raw)
        .map_err(|_| format!("the reply from 127.0.0.1:{port} is not utf-8"))?;
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| format!("the reply from 127.0.0.1:{port} has no header end"))?;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let mut parts = status_line.split_whitespace();
    let version = parts.next().unwrap_or("");
    if version != "HTTP/1.0" && version != "HTTP/1.1" {
        return Err(format!(
            "the reply from 127.0.0.1:{port} is not HTTP/1: {status_line}"
        ));
    }
    let status: u16 = parts
        .next()
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| format!("the reply from 127.0.0.1:{port} has no status code"))?;
    let mut reply = ProbeReply {
        status,
        content_type: String::new(),
        connection: String::new(),
        x_handlers: None,
        cors: None,
        body: body.as_bytes().to_vec(),
    };
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "content-type" => reply.content_type = value.trim().to_owned(),
            "connection" => reply.connection = value.trim().to_owned(),
            "x-handlers-provided" => reply.x_handlers = Some(value.trim().to_owned()),
            "access-control-allow-origin" => reply.cors = Some(value.trim().to_owned()),
            _ => {}
        }
    }
    Ok(reply)
}

/// A probe whose status is not a server failure: a 5xx from a grid the run
/// just witnessed up is a run failure, not a baseline to record.
fn probe_checked(
    port: u16,
    what: &str,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<ProbeReply, String> {
    // A request with a body carries the XML content type; a bare GET, HEAD
    // or bodyless POST carries none.
    let content_type = body.is_some().then_some("text/xml");
    let reply = probe(port, method, path, body, content_type)?;
    if reply.status >= 500 {
        return Err(format!(
            "127.0.0.1:{port} answered {} to {what} — a server failure is not a baseline",
            reply.status
        ));
    }
    Ok(reply)
}

/// One HTTP step, recorded: the tokenized reply body as lowercase hex.
fn http_step(
    label: &str,
    method: &str,
    path: &str,
    reply: &ProbeReply,
    ports: &Ports,
) -> Result<Value, String> {
    let body = String::from_utf8(reply.body.clone())
        .map_err(|_| format!("the {label} reply is not utf-8"))?;
    let mut pairs = vec![
        ("kind", json!("http")),
        ("label", json!(label)),
        ("method", json!(method)),
        ("path", json!(path)),
        ("status", json!(reply.status)),
        ("contentType", json!(reply.content_type.as_str())),
        ("connection", json!(reply.connection.as_str())),
    ];
    if let Some(x_handlers) = &reply.x_handlers {
        pairs.push(("xHandlersProvided", json!(x_handlers.as_str())));
    }
    if let Some(cors) = &reply.cors {
        pairs.push(("cors", json!(cors.as_str())));
    }
    pairs.push(("reply", json!(hex(ports.tokenize(&body).as_bytes()))));
    Ok(obj(pairs))
}

/// One XML-RPC step, recorded: the request body and the reply, the reply's
/// struct members in ordinal order and both tokenized. `normalized` false
/// records the raw reply — the 404s carry no struct to sort.
fn xmlrpc_step(
    label: &str,
    request_body: &str,
    reply: &ProbeReply,
    ports: &Ports,
    normalized: bool,
) -> Result<Value, String> {
    let body = String::from_utf8(reply.body.clone())
        .map_err(|_| format!("the {label} reply is not utf-8"))?;
    let tokenized = ports.tokenize(&body);
    let recorded = if normalized {
        sort_struct_members(&tokenized)?
    } else {
        tokenized
    };
    let mut pairs = vec![
        ("kind", json!("xmlrpc")),
        ("label", json!(label)),
        ("path", json!("/")),
        ("body", json!(hex(request_body.as_bytes()))),
        ("requestContentType", json!("text/xml")),
        ("gzip", json!(false)),
        ("status", json!(reply.status)),
        ("contentType", json!(reply.content_type.as_str())),
        ("connection", json!(reply.connection.as_str())),
        ("normalized", json!(normalized)),
    ];
    if let Some(cors) = &reply.cors {
        pairs.push(("cors", json!(cors.as_str())));
    }
    pairs.push(("reply", json!(hex(recorded.as_bytes()))));
    Ok(obj(pairs))
}

/// One console operation step, recorded: the tokenized command and the
/// output the run waited for.
fn console_step(label: &str, command: &str, output: &str, band: Band, ports: &Ports) -> Value {
    obj(vec![
        ("label", json!(label)),
        ("command", json!(ports.tokenize(command.trim_end()))),
        ("output", json!(output)),
        ("band", json!(band.word())),
    ])
}

/// The gatekeeper probe and the malformed body, per grid: the seven
/// replayable steps and the three `link_region` baselines Q37a2a replays.
fn record_http_surface(
    region_name: &str,
    public: u16,
    ports: &Ports,
) -> Result<(Vec<Value>, Vec<Value>), String> {
    let mut steps = Vec::new();
    let mut gatekeeper = Vec::new();
    let helo_get = probe_checked(public, "GET /helo", "GET", "/helo", None)?;
    steps.push(http_step("helo get", "GET", "/helo", &helo_get, ports)?);
    let helo_head = probe_checked(public, "HEAD /helo", "HEAD", "/helo", None)?;
    steps.push(http_step("helo head", "HEAD", "/helo", &helo_head, ports)?);
    let helo_post = probe_checked(public, "POST /helo", "POST", "/helo", None)?;
    steps.push(http_step("helo post", "POST", "/helo", &helo_post, ports)?);
    let xml = probe_checked(public, "GET /get_grid_info", "GET", "/get_grid_info", None)?;
    if xml.status != 200 {
        return Err(format!(
            "GET /get_grid_info answered {} on 127.0.0.1:{public}: the grid info connector did not serve",
            xml.status
        ));
    }
    steps.push(http_step(
        "grid info xml",
        "GET",
        "/get_grid_info",
        &xml,
        ports,
    )?);
    let json_reply = probe_checked(
        public,
        "GET /json_grid_info",
        "GET",
        "/json_grid_info",
        None,
    )?;
    steps.push(http_step(
        "grid info json",
        "GET",
        "/json_grid_info",
        &json_reply,
        ports,
    )?);
    let call = probe_checked(
        public,
        "the grid info call",
        "POST",
        "/",
        Some(&grid_info_call()),
    )?;
    steps.push(xmlrpc_step(
        "the grid info call",
        &grid_info_call(),
        &call,
        ports,
        true,
    )?);
    let malformed = probe_checked(
        public,
        "the malformed body",
        "POST",
        "/",
        Some(MALFORMED_BODY),
    )?;
    steps.push(xmlrpc_step(
        "a body that is not xml rpc",
        MALFORMED_BODY,
        &malformed,
        ports,
        false,
    )?);
    let known = probe_checked(
        public,
        "link_region known name",
        "POST",
        "/",
        Some(&link_region_call(region_name)),
    )?;
    gatekeeper.push(xmlrpc_step(
        "link_region known name",
        &link_region_call(region_name),
        &known,
        ports,
        true,
    )?);
    let unknown = probe_checked(
        public,
        "link_region unknown name",
        "POST",
        "/",
        Some(&link_region_call(LINK_UNKNOWN_NAME)),
    )?;
    gatekeeper.push(xmlrpc_step(
        "link_region unknown name",
        &link_region_call(LINK_UNKNOWN_NAME),
        &unknown,
        ports,
        true,
    )?);
    let empty = probe_checked(
        public,
        "link_region empty name",
        "POST",
        "/",
        Some(&link_region_call("")),
    )?;
    gatekeeper.push(xmlrpc_step(
        "link_region empty name",
        &link_region_call(""),
        &empty,
        ports,
        true,
    )?);
    Ok((steps, gatekeeper))
}

/// One console operation: the command on the grid's Robust console, and the
/// wait for its output in the log bytes the command wrote. The elapsed time
/// is asserted against the operation's band — a caller-timeout operation
/// that answers fast did not hit the timeout, and an immediate one that
/// takes seconds hit something it should not have.
#[cfg(target_os = "linux")]
fn console_op(
    robust: &mut super::Proc,
    command: &str,
    expect: &str,
    band: Band,
    passwords: &[String],
) -> Result<(), String> {
    let stdin = robust
        .stdin
        .as_mut()
        .ok_or("a pair grid's Robust was started without a console")?;
    let line = format!("{command}\n");
    let offset = std::fs::metadata(&robust.log)
        .map(|meta| meta.len())
        .unwrap_or(0);
    stdin
        .write_all(line.as_bytes())
        .and_then(|()| stdin.flush())
        .map_err(|error| format!("could not write the console command: {error}"))?;
    let cap = super::grid_hg::HG_LOG_BYTES;
    let started = Instant::now();
    loop {
        if robust
            .child
            .try_wait()
            .map_err(|error| format!("could not wait for the process: {error}"))?
            .is_some()
        {
            return Err(format!(
                "the Robust exited while waiting for {expect:?}\n{}",
                super::tail(&robust.log, passwords)
            ));
        }
        let fresh = log_since(&robust.log, offset, cap)?;
        if fresh.contains(expect) {
            let elapsed = started.elapsed();
            let secs = elapsed.as_secs_f64();
            match band {
                Band::Immediate if elapsed >= Duration::from_secs(5) => {
                    return Err(format!(
                        "the console answered {expect:?} after {secs:.1}s — outside the immediate band (under 5 s)\n{}",
                        super::tail(&robust.log, passwords)
                    ));
                }
                Band::CallerTimeout if elapsed < Duration::from_secs(9) => {
                    return Err(format!(
                        "the console answered {expect:?} after {secs:.1}s — the connector's ten-second caller timeout did not elapse\n{}",
                        super::tail(&robust.log, passwords)
                    ));
                }
                _ => return Ok(()),
            }
        }
        if started.elapsed() >= Duration::from_secs(60) {
            return Err(format!(
                "timed out after 60 s waiting for {expect:?}\n{}",
                super::tail(&robust.log, passwords)
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The log bytes written since `offset`, bounded before the read
/// allocates: the file's length is checked against the cap first, so the
/// read is exact and bounded, the way `form_compare.rs`'s
/// `read_log_since` bounds it. The cap is the caller's
/// `grid_hg::HG_LOG_BYTES`, the `live.hg-log-bytes` bound Q37a1a
/// gave the second grid's own log reads: this run reuses that id rather than
/// taking one of its own, and a refusal here names it. A log shorter than
/// the offset reads as nothing (the run appends; this arm is defensive).
fn log_since(path: &Path, offset: u64, cap: u64) -> Result<String, String> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    let len = file
        .metadata()
        .map_err(|error| format!("could not read {}: {error}", path.display()))?
        .len();
    if len > cap {
        ferroan_diag::refuse(
            ferroan_diag::LIVE_HG_LOG_BYTES,
            ferroan_diag::Kind::Hard,
            cap,
            len,
            "hypergrid pair console log read",
        );
        return Err(format!(
            "{} exceeds {} ({cap} bytes)",
            path.display(),
            ferroan_diag::LIVE_HG_LOG_BYTES
        ));
    }
    if len < offset {
        return Ok(String::new());
    }
    use std::io::Seek;
    file.seek(std::io::SeekFrom::Start(offset))
        .map_err(|error| format!("could not seek {}: {error}", path.display()))?;
    let fresh = (len - offset) as usize;
    let mut bytes = vec![0u8; fresh];
    file.read_exact(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The listener that never answers: it accepts and holds the connection
/// open without writing a byte, so the caller's side is the connector's
/// ten-second `HttpClient` timeout. Bounded: at most four held connections,
/// a past-fourth one refused by closing it so the run fails loudly instead
/// of piling up threads. A holder carries no deadline of its own — it lives
/// exactly as long as the listener does, and [`StallListener::drop`] sets
/// the stop flag the acceptor sees within 50 ms and the holders within
/// 100 ms, so the port is released on every path. What bounds the wait for a
/// held connection is the run's own 60-second console budget, not a life the
/// thread ends by itself.
struct StallListener {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    acceptor: Option<std::thread::JoinHandle<()>>,
}

impl StallListener {
    fn start(port: u16) -> Result<Self, String> {
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|error| {
            format!("could not bind the stall listener on 127.0.0.1:{port}: {error}")
        })?;
        listener.set_nonblocking(true).map_err(|error| {
            format!("could not put the stall listener in non-blocking mode: {error}")
        })?;
        let stop = Arc::new(AtomicBool::new(false));
        let accept_stop = Arc::clone(&stop);
        let holder_stop = Arc::clone(&stop);
        let acceptor = std::thread::spawn(move || {
            let mut holders: Vec<std::thread::JoinHandle<()>> = Vec::new();
            while !accept_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _addr)) => {
                        if holders.len() >= 4 {
                            // Past the bound: refuse by closing, so the run
                            // fails loudly instead of piling up threads.
                            drop(stream);
                            continue;
                        }
                        let holder_stop = Arc::clone(&holder_stop);
                        holders.push(std::thread::spawn(move || {
                            // Hold the connection open without answering it,
                            // until the run stops us.
                            let _held = stream;
                            while !holder_stop.load(Ordering::Relaxed) {
                                std::thread::sleep(Duration::from_millis(100));
                            }
                        }));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => break,
                }
            }
            for holder in holders {
                let _ = holder.join();
            }
        });
        Ok(Self {
            stop,
            acceptor: Some(acceptor),
        })
    }
}

impl Drop for StallListener {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;
        self.stop.store(true, Ordering::Relaxed);
        if let Some(acceptor) = self.acceptor.take() {
            let _ = acceptor.join();
        }
    }
}

/// Drain one pipe to EOF while keeping at most `keep` bytes of it. A
/// truncating read leaves the rest in the pipe, and a child blocked writing
/// into a pipe nobody reads never exits, so the reader has to reach EOF even
/// once its bound is full; what it keeps is bounded and what it reads is not.
fn drain_capped<R: Read>(mut reader: R, keep: usize) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                let room = keep.saturating_sub(kept.len());
                if room > 0 {
                    kept.extend_from_slice(&chunk[..read.min(room)]);
                }
            }
            Err(_) => break,
        }
    }
    kept
}

/// The dump's reap half, and the reason it is its own function: a bound
/// refusal leaves the child's stdout unread, and `mysql --batch` writing a
/// dump larger than the pipe buffer then blocks into a pipe no reader will
/// drain, so a plain `wait` hangs with the dump process alive — the exact
/// case the bound exists for. The child is therefore stopped before it is
/// waited on, and the refusal is reported ahead of the exit status so a bound
/// hit names its limit id rather than a killed child's signal.
fn reap_dump(
    mut child: std::process::Child,
    out: Result<Vec<u8>, String>,
    stderr: std::thread::JoinHandle<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    if out.is_err() {
        let _ = child.kill();
    }
    let status = child
        .wait()
        .map_err(|error| format!("could not wait for the dump: {error}"))?;
    let kept = stderr
        .join()
        .map_err(|_| "the dump's stderr reader stopped".to_string())?;
    let bytes = out?;
    if !status.success() {
        return Err(format!(
            "the regions dump failed: {}",
            String::from_utf8_lossy(&kept)
                .chars()
                .take(500)
                .collect::<String>()
        ));
    }
    Ok(bytes)
}

/// One `regions` dump through the schema server's `mysql` client, capped at
/// `live.hg-dump-bytes` before the read allocates: the dump is outside
/// input like any query's, and a store full of rows is refused under its
/// own id instead of read whole.
fn dump_regions(database: &str) -> Result<String, String> {
    use std::process::{Command, Stdio};
    let mut command = Command::new("docker");
    command
        .arg("exec")
        .arg("-e")
        .arg("MYSQL_PWD=ferroan")
        .arg("ferroan-q20-mysql")
        .arg("mysql")
        .arg("-uroot")
        .arg("--batch")
        .arg("--skip-column-names")
        .arg(database)
        .arg("-e")
        .arg(DUMP_SQL);
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not run the dump: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "the dump command has no stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "the dump command has no stderr".to_string())?;
    let err_thread = std::thread::spawn(move || drain_capped(stderr, 64 * 1024));
    let out = read_capped(
        stdout,
        DUMP_BYTES,
        ferroan_diag::LIVE_HG_DUMP_BYTES,
        "hypergrid pair regions dump",
    );
    let bytes = reap_dump(child, out, err_thread)?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_string())
}

/// The four processes' resident memory, sampled with every grid up: what
/// the pair costs, for the run's report and the dispatch answer. The read
/// goes through [`crate::memory::sample`], the harness's reader for
/// `/proc/<pid>/status`, so this path carries the same bound as every other
/// read of that file: `live.memory-status-bytes`, 16 KiB, hard, refused
/// through `ferroan_diag` and named in the refusal. No second reader of the
/// file exists in this module, and none is added here.
fn sample_rss(samples: &[(&str, u32)]) -> Result<(u64, Vec<(String, u64)>), String> {
    let mut rows = Vec::with_capacity(samples.len());
    let mut total = 0u64;
    for (label, pid) in samples {
        let kib = crate::memory::sample(*pid)?.rss_kib;
        total += kib;
        rows.push(((*label).to_owned(), kib));
    }
    Ok((total / 1024, rows))
}

/// The grid's `ini` projection for the replay: the keys
/// `crates/ferroan-robust/src/status.rs` reads to serve the recorded
/// surfaces — `status_router` for `/helo` and the grid info's simple-stream
/// forms, `grid_info_root_table` for the root XML-RPC method, the two grid
/// info readers both behind `grid_info_enabled` — with the token ports the
/// recorded replies carry. The C# side's switches are the `[ServiceList]`
/// entries and the `[GatekeeperService]`/`[Hypergrid]` sections the run's
/// Robust ini carries; Ferroan's `/helo` switch is the `[HeloService]`
/// section, read by `helo_enabled` and mounted by `status_router`, and the
/// fixture's README carries the mapping.
fn grid_ini(grid_name: &str, grid_nick: &str, public_token: u16) -> Value {
    let slash = format!("http://127.0.0.1:{public_token}/");
    let bare = format!("http://127.0.0.1:{public_token}");
    Value::Array(vec![
        Value::Array(vec![
            json!("HeloService"),
            json!("Handlers"),
            json!("opensim-robust"),
        ]),
        Value::Array(vec![json!("GridInfoService"), json!("login"), json!(slash)]),
        Value::Array(vec![
            json!("GridInfoService"),
            json!("gridname"),
            json!(grid_name),
        ]),
        Value::Array(vec![
            json!("GridInfoService"),
            json!("gridnick"),
            json!(grid_nick),
        ]),
        Value::Array(vec![json!("Hypergrid"), json!("HomeURI"), json!(bare)]),
        Value::Array(vec![
            json!("Hypergrid"),
            json!("GatekeeperURI"),
            json!(bare),
        ]),
    ])
}

/// The fixture's port table: the eight tokens, by role.
fn ports_value() -> Value {
    obj(vec![
        (
            "a",
            obj(vec![
                ("robustPublic", json!(TOKEN_A_PUBLIC)),
                ("robustPrivate", json!(TOKEN_A_PRIVATE)),
                ("region", json!(TOKEN_A_REGION)),
            ]),
        ),
        (
            "b",
            obj(vec![
                ("robustPublic", json!(TOKEN_B_PUBLIC)),
                ("robustPrivate", json!(TOKEN_B_PRIVATE)),
                ("region", json!(TOKEN_B_REGION)),
            ]),
        ),
        ("stall", json!(TOKEN_STALL)),
        ("dead", json!(TOKEN_DEAD)),
    ])
}

/// One grid's fixture entry.
fn grid_entry(
    side: &str,
    grid: &super::grid_hg::HgGrid,
    public_token: u16,
    steps: Vec<Value>,
    gatekeeper: Vec<Value>,
    console: Vec<Value>,
    regions: String,
) -> Value {
    obj(vec![
        ("side", json!(side)),
        ("label", json!(grid.label)),
        ("gridName", json!(grid.grid_name)),
        ("gridNick", json!(grid.grid_nick)),
        ("regionName", json!(grid.region_name)),
        ("regionUuid", json!(grid.region_uuid)),
        (
            "ini",
            grid_ini(grid.grid_name, grid.grid_nick, public_token),
        ),
        ("steps", Value::Array(steps)),
        ("gatekeeper", Value::Array(gatekeeper)),
        ("console", Value::Array(console)),
        ("regions", json!(regions)),
    ])
}

/// The whole fixture value. The port table is the fixed token table, not
/// the run's ports: the tokens are what the recorded text names.
///
/// `trees` carries the two revisions the grids ran from (Q37a1c). `None` is
/// the pair run, whose both grids are the pin and whose committed fixture
/// therefore carries no `trees` field: this change does not rewrite another
/// item's fixture. The cross run passes both, so its own file says which tree
/// produced which grid.
#[allow(clippy::too_many_arguments)]
fn fixture_value(
    grid_a: &super::grid_hg::HgGrid,
    steps_a: Vec<Value>,
    gatekeeper_a: Vec<Value>,
    console_a: Vec<Value>,
    regions_a: String,
    grid_b: &super::grid_hg::HgGrid,
    steps_b: Vec<Value>,
    gatekeeper_b: Vec<Value>,
    console_b: Vec<Value>,
    regions_b: String,
    trees: Option<[&str; 2]>,
) -> Value {
    let grids = Value::Array(vec![
        grid_entry(
            "a",
            grid_a,
            TOKEN_A_PUBLIC,
            steps_a,
            gatekeeper_a,
            console_a,
            regions_a,
        ),
        grid_entry(
            "b",
            grid_b,
            TOKEN_B_PUBLIC,
            steps_b,
            gatekeeper_b,
            console_b,
            regions_b,
        ),
    ]);
    let trees = trees.map(|[a, b]| vec![("trees", Value::Array(vec![json!(a), json!(b)]))]);
    obj(vec![("pin", json!(PIN)), ("suite", json!(SUITE))]
        .into_iter()
        .chain(trees.into_iter().flatten())
        .chain([("ports", ports_value()), ("grids", grids)])
        .collect())
}

/// The committed fixture, read under the 1 MiB bound. `file` is the run's own
/// fixture and `form` the command that writes it, so the guidance names the
/// form a reader can run.
fn read_fixture(file: &str, form: &str) -> Result<Value, String> {
    let path = crate::repo_root().join(FIXTURE_DIR).join(file);
    let bytes = super::login_capture::bounded(&path, FIXTURE_BYTES)
        .map_err(|error| format!("{error}; record it with cargo xtask live {form} --write"))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("{file}: {error}"))
}

/// The fixture written, pretty-printed with its trailing newline.
fn write_fixture(file: &str, value: &Value) -> Result<(), String> {
    let dir = crate::repo_root().join(FIXTURE_DIR);
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(value).map_err(|error| format!("fixture json: {error}"))?
    );
    let path = dir.join(file);
    std::fs::write(&path, text)
        .map_err(|error| format!("could not write {}: {error}", path.display()))
}

/// The fixture's pin, with the regeneration guidance naming `form`.
#[cfg(any(target_os = "linux", test))]
fn require_pin(value: &Value, what: &str, form: &str) -> Result<(), String> {
    if value.get("pin").and_then(Value::as_str) != Some(PIN) {
        return Err(format!(
            "{what} was recorded at {:?}; this run records pin {PIN}; regenerate it with cargo xtask live {form} --write",
            value.get("pin")
        ));
    }
    Ok(())
}

/// The fixture's suite name.
#[cfg(any(target_os = "linux", test))]
fn require_suite(value: &Value) -> Result<(), String> {
    if value.get("suite").and_then(Value::as_str) != Some(SUITE) {
        return Err(format!(
            "the fixture's suite is {:?}, expected {SUITE:?}",
            value.get("suite")
        ));
    }
    Ok(())
}

/// The pair comparison: the pin first, with the regeneration guidance, then
/// every field through [`first_difference`]. Gated with it, for the reason
/// its own comment gives: this is the comparison's only caller outside the
/// tests, and it lives in the Linux run.
#[cfg(any(target_os = "linux", test))]
fn compare_fixture(committed: &Value, fresh: &Value) -> Result<(), String> {
    require_pin(committed, "the fixture", "hg-pair")?;
    require_suite(committed)?;
    first_difference("", committed, fresh).map_or(Ok(()), Err)
}

/// The cross comparison (Q37a1c).
///
/// Grid b, built from the NGC 1.2 revision's tree, must answer exactly what
/// the Pin10-to-Pin10 baseline recorded for grid b. The two runs differ in
/// nothing but the tree grid b came from: the identity constants are
/// [`partner_grid`] in both, and the port tokens, the member-order sort, the
/// per-process column folds and the two region dumps are the same code path.
/// So the expected result is **no difference**, and any difference is a
/// finding, reported through [`first_difference`], which names the field.
///
/// `trees` is the one field that does differ, and it is checked in the
/// direction the run needs rather than compared: grid a is the pin in both
/// fixtures and grid b is `ngc12` here. The baseline carries no `trees`
/// field at all, and this change leaves it alone.
#[cfg(any(target_os = "linux", test))]
fn compare_cross(baseline: &Value, fresh: &Value, ngc12: &str) -> Result<(), String> {
    require_pin(baseline, "the committed baseline", "hg-pair")?;
    require_suite(baseline)?;
    require_pin(fresh, "the cross recording", "hg-cross")?;
    require_suite(fresh)?;
    let trees = fresh
        .get("trees")
        .and_then(Value::as_array)
        .ok_or("the cross recording has no trees field")?;
    if trees.len() != 2 {
        return Err(format!(
            "the cross recording's trees holds {} entries, expected 2",
            trees.len()
        ));
    }
    let wanted = [PIN, ngc12];
    for (index, want) in wanted.into_iter().enumerate() {
        let got = trees[index]
            .as_str()
            .ok_or_else(|| format!("the cross recording's trees[{index}] is not a revision"))?;
        if got != want {
            return Err(format!(
                "the cross recording ran grid {} at {got}, expected {want}",
                if index == 0 { 'a' } else { 'b' }
            ));
        }
    }
    first_difference("", &without_trees(baseline)?, &without_trees(fresh)?).map_or(Ok(()), Err)
}

/// The fixture with its `trees` field removed, so the cross comparison sees
/// everything else. The baseline has no such field, and removing what is not
/// there leaves the same object.
#[cfg(any(target_os = "linux", test))]
fn without_trees(value: &Value) -> Result<Value, String> {
    let mut object = value
        .as_object()
        .ok_or("the fixture is not a JSON object")?
        .clone();
    object.remove("trees");
    Ok(Value::Object(object))
}

/// One pair grid's two processes, stopped region-first on every path —
/// including an error on the way through the recording, where the plain
/// field order of [`super::grid_hg::HgGridProcs`] would stop the Robust
/// while its region still ran.
#[cfg(target_os = "linux")]
struct GridGuard {
    region: Option<super::Proc>,
    robust: Option<super::Proc>,
}

#[cfg(target_os = "linux")]
impl Drop for GridGuard {
    fn drop(&mut self) {
        drop(self.region.take());
        drop(self.robust.take());
    }
}

/// The two region stores the run creates, dropped on every exit path — a `?`
/// return, an error out of `record` and a panic alike. The schema server
/// outlives the run and the run does not own it, so the drop sits behind a
/// guard: `grid_compare.rs` carries the same cleanup as a plain loop after
/// its outcome closure, which every returning path reaches and a panic does
/// not. The names carry the process id, so a store this run left behind
/// cannot collide with the next one.
#[cfg(target_os = "linux")]
struct Databases {
    names: Vec<String>,
}

#[cfg(target_os = "linux")]
impl Drop for Databases {
    fn drop(&mut self) {
        for name in &self.names {
            if let Err(error) = crate::form_compare::drop_database(Engine::Mysql, name) {
                eprintln!("live: hg-pair cleanup {name}: {error}");
            }
        }
    }
}

/// The run form's body: both grids up, the recording, the comparison or
/// the write, and the report. The databases are dropped by the caller on
/// every path; the processes stop here, region before Robust per grid, as
/// the `--hg` run's stop order carries.
///
/// Every recorded field here is the same for both forms. What `legs` changes
/// is which tree grid b runs from and which file the result lands in (Q37a1c).
#[cfg(target_os = "linux")]
fn record(
    legs: &Legs,
    write: bool,
    ports: &Ports,
    db_a: &str,
    db_b: &str,
) -> Result<String, String> {
    let root = super::grid_root();
    if root.exists() {
        std::fs::remove_dir_all(&root)
            .map_err(|error| format!("could not clear {}: {error}", root.display()))?;
    }
    std::fs::create_dir_all(&root)
        .map_err(|error| format!("could not create {}: {error}", root.display()))?;
    // Grid a runs the pin's tree in both forms; grid b runs `legs`'s.
    let publish_a = live::publish_dir();
    let source_a = live::source_dir();
    let estate_a = live::generate_password()?;
    let estate_b = live::generate_password()?;
    let passwords = vec![estate_a.clone(), estate_b.clone()];
    let mut grid_a = super::grid_hg::second_grid();
    grid_a.label = "pair grid a";
    grid_a.subdirectory = "hg-a";
    let grid_b = partner_grid();
    let store_a = super::grid_hg::HgRegionStore::Mysql {
        database: db_a.to_owned(),
        connection: crate::form_compare::csharp_connection(Engine::Mysql, db_a),
    };
    let store_b = super::grid_hg::HgRegionStore::Mysql {
        database: db_b.to_owned(),
        connection: crate::form_compare::csharp_connection(Engine::Mysql, db_b),
    };

    // The grids come up in dependency order: the connectors load and the
    // regions register before any probe fires (the timing artifact
    // docs/found/Q37a1b.md records), which `start_hg_grid`'s witnesses
    // already guarantee — the connector log lines, the account row, the
    // registration UUID and the region's MySQL row each gate the next.
    // Each grid's processes are destructured as soon as they are up, so a
    // failure on the way stops the region before its Robust on every path:
    // the last declared local drops first, and each pair declares its
    // Robust before its region.
    let started = Instant::now();
    let procs_a = super::grid_hg::start_hg_grid(
        &root,
        &publish_a,
        &source_a,
        &[ports.a_public, ports.a_private, ports.a_region],
        &estate_a,
        &passwords,
        &grid_a,
        &store_a,
    )?;
    let up_a = started.elapsed();
    println!("live: pair grid a up in {:.1}s", up_a.as_secs_f64());
    let super::grid_hg::HgGridProcs {
        robust: robust_a,
        region: region_a,
        witness: witness_a,
    } = procs_a;
    let mut guard_a = GridGuard {
        region: Some(region_a),
        robust: Some(robust_a),
    };
    let started = Instant::now();
    let procs_b = super::grid_hg::start_hg_grid(
        &root,
        &legs.b_publish,
        &legs.b_source,
        &[ports.b_public, ports.b_private, ports.b_region],
        &estate_b,
        &passwords,
        &grid_b,
        &store_b,
    )?;
    let up_b = started.elapsed();
    println!("live: pair grid b up in {:.1}s", up_b.as_secs_f64());
    let super::grid_hg::HgGridProcs {
        robust: robust_b,
        region: region_b,
        witness: witness_b,
    } = procs_b;
    let mut guard_b = GridGuard {
        region: Some(region_b),
        robust: Some(robust_b),
    };
    println!("live: {witness_a}");
    println!("live: {witness_b}");

    let stall_listener = StallListener::start(ports.stall)?;
    let (steps_a, gatekeeper_a) = record_http_surface(grid_a.region_name, ports.a_public, ports)?;
    let (steps_b, gatekeeper_b) = record_http_surface(grid_b.region_name, ports.b_public, ports)?;

    // The console operations on grid a: the failures first, so the success
    // link's row is the last thing grid a's store gains.
    let mut console_a = Vec::new();
    let unknown_command = format!(
        "link-region {LINK_UNKNOWN_X} {LINK_UNKNOWN_Y} http://127.0.0.1:{}/ {LINK_UNKNOWN_NAME:?}",
        ports.b_public
    );
    console_op(
        guard_a
            .robust
            .as_mut()
            .ok_or("pair grid a's Robust is gone")?,
        &unknown_command,
        OUTPUT_REMOTE_NOT_FOUND,
        Band::Immediate,
        &passwords,
    )?;
    console_a.push(console_step(
        "link to the partner by an unknown name",
        &unknown_command,
        OUTPUT_REMOTE_NOT_FOUND,
        Band::Immediate,
        ports,
    ));
    let stall_command = format!(
        "link-region {LINK_STALL_X} {LINK_STALL_Y} http://127.0.0.1:{}/",
        ports.stall
    );
    console_op(
        guard_a
            .robust
            .as_mut()
            .ok_or("pair grid a's Robust is gone")?,
        &stall_command,
        OUTPUT_ERROR_CONTACTING,
        Band::CallerTimeout,
        &passwords,
    )?;
    console_a.push(console_step(
        "link to a listener that never answers",
        &stall_command,
        OUTPUT_ERROR_CONTACTING,
        Band::CallerTimeout,
        ports,
    ));
    let dead_command = format!(
        "link-region {LINK_DEAD_X} {LINK_DEAD_Y} http://127.0.0.1:{}/",
        ports.dead
    );
    console_op(
        guard_a
            .robust
            .as_mut()
            .ok_or("pair grid a's Robust is gone")?,
        &dead_command,
        OUTPUT_ERROR_CONTACTING,
        Band::Immediate,
        &passwords,
    )?;
    console_a.push(console_step(
        "link to a port nothing listens on",
        &dead_command,
        OUTPUT_ERROR_CONTACTING,
        Band::Immediate,
        ports,
    ));
    // The remote name is one quoted parameter, the way the console parser
    // keeps it (`CommandConsole.cs` 662-718).
    let remote_b = format!("{:?}", grid_b.region_name);
    let linked_a = format!(
        "link-region {LINK_SUCCESS_X} {LINK_SUCCESS_Y} http://127.0.0.1:{}/ {remote_b}",
        ports.b_public
    );
    console_op(
        guard_a
            .robust
            .as_mut()
            .ok_or("pair grid a's Robust is gone")?,
        &linked_a,
        OUTPUT_LINKED,
        Band::Immediate,
        &passwords,
    )?;
    console_a.push(console_step(
        "link to the partner's region",
        &linked_a,
        OUTPUT_LINKED,
        Band::Immediate,
        ports,
    ));

    let remote_a = format!("{:?}", grid_a.region_name);
    let linked_b = format!(
        "link-region {LINK_SUCCESS_X} {LINK_SUCCESS_Y} http://127.0.0.1:{}/ {remote_a}",
        ports.a_public
    );
    let mut console_b = Vec::new();
    console_op(
        guard_b
            .robust
            .as_mut()
            .ok_or("pair grid b's Robust is gone")?,
        &linked_b,
        OUTPUT_LINKED,
        Band::Immediate,
        &passwords,
    )?;
    console_b.push(console_step(
        "link to the partner's region",
        &linked_b,
        OUTPUT_LINKED,
        Band::Immediate,
        ports,
    ));

    drop(stall_listener);

    // The dumps: each grid's store now holds its own region and the row
    // its successful link wrote — two rows, no more. A failed link writes
    // nothing, so a third row means one of them wrote after all.
    let dump_a = ports.tokenize(&dump_regions(db_a)?);
    let dump_b = ports.tokenize(&dump_regions(db_b)?);
    for (label, dump) in [("pair grid a", &dump_a), ("pair grid b", &dump_b)] {
        let rows = dump.lines().count();
        if rows != 2 {
            return Err(format!(
                "the {label} region store holds {rows} rows, expected 2 (its own region and the row its successful link wrote)\n{dump}"
            ));
        }
    }

    let (rss_mib, rss_rows) = sample_rss(&[
        (
            "a robust",
            guard_a
                .robust
                .as_ref()
                .ok_or("pair grid a's Robust is gone")?
                .child
                .id(),
        ),
        (
            "a region",
            guard_a
                .region
                .as_ref()
                .ok_or("pair grid a's region is gone")?
                .child
                .id(),
        ),
        (
            "b robust",
            guard_b
                .robust
                .as_ref()
                .ok_or("pair grid b's Robust is gone")?
                .child
                .id(),
        ),
        (
            "b region",
            guard_b
                .region
                .as_ref()
                .ok_or("pair grid b's region is gone")?
                .child
                .id(),
        ),
    ])?;
    let rss_text = rss_rows
        .iter()
        .map(|(label, kib)| format!("{label} {} MiB", kib / 1024))
        .collect::<Vec<_>>()
        .join(", ");

    let step_count = steps_a.len() + gatekeeper_a.len() + steps_b.len() + gatekeeper_b.len();
    let console_count = console_a.len() + console_b.len();
    let form = legs.form;
    let file = legs.file;
    let revision = legs.b_revision.clone();
    let value = fixture_value(
        &grid_a,
        steps_a,
        gatekeeper_a,
        console_a,
        dump_a,
        &grid_b,
        steps_b,
        gatekeeper_b,
        console_b,
        dump_b,
        legs.trees(),
    );
    if write {
        write_fixture(file, &value)?;
        let at = match legs.trees() {
            Some([a, b]) => format!("; grid a at {a}, grid b at {b}"),
            None => format!(" at {PIN}"),
        };
        Ok(format!(
            "{form}: wrote {FIXTURE_DIR}/{file} ({step_count} recorded steps, {console_count} console operations and 2 region dumps{at})\n\
             {witness_a}\n{witness_b}\n\
             start: pair grid a {:.1}s, pair grid b {:.1}s; pair RSS {rss_mib} MiB ({rss_text})",
            up_a.as_secs_f64(),
            up_b.as_secs_f64(),
        ))
    } else {
        // Both forms compare against the committed pair fixture: the pair
        // against itself, and the cross against it as the baseline.
        let committed = read_fixture(FIXTURE_FILE, "hg-pair")?;
        if legs.is_cross() {
            compare_cross(&committed, &value, &revision)?;
        } else {
            compare_fixture(&committed, &value)?;
        }
        let matched = if legs.is_cross() {
            format!(
                "no difference between grid b built from the NGC 1.2 tree {revision} and the Pin10-to-Pin10 baseline's grid b ({step_count} recorded steps, {console_count} console operations and 2 region dumps)"
            )
        } else {
            format!(
                "match ({step_count} recorded steps, {console_count} console operations and 2 region dumps against the committed fixture at {PIN})"
            )
        };
        Ok(format!(
            "{form}: {matched}\n\
             {witness_a}\n{witness_b}\n\
             start: pair grid a {:.1}s, pair grid b {:.1}s; pair RSS {rss_mib} MiB ({rss_text})",
            up_a.as_secs_f64(),
            up_b.as_secs_f64(),
        ))
    }
}

/// `cargo xtask live hg-pair [--write]` (Q37a1b), and the same run with grid
/// b built from the NGC 1.2 revision for `cargo xtask live hg-cross [--write]`
/// (Q37a1c). The run form owns the two hypergrid grids and nothing else: it
/// claims the grid state, builds the two MySQL region stores on the schema
/// server, allocates the pair's six slots plus the stall and dead ports,
/// records, and drops the two stores on every path — a `?` return, an error
/// and a panic alike, through the `Databases` guard where `grid_compare.rs`
/// carries a plain loop.
///
/// `cross` is the only difference between the two forms. It comes after every
/// cheap guard, because the cross tree's build is the long part of the run and
/// a run that cannot start its grids should not have spent it.
#[cfg(target_os = "linux")]
pub(crate) fn run(write: bool, cross: bool) -> Result<String, String> {
    if let Some(pid) = live::standalone_is_up()? {
        return Err(format!(
            "the harness is already up (pid {pid}); cargo xtask live down stops an interrupted run"
        ));
    }
    let _state = crate::grid_state::claim()?;
    live::ensure_region_built()?;
    if !live::grid_server_binary().is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    let db_a = format!("q37a1b_a_{}", std::process::id());
    let db_b = format!("q37a1b_b_{}", std::process::id());
    for database in [&db_a, &db_b] {
        if !crate::form_compare::valid_db_name(database) {
            return Err(format!("refusing database name {database}"));
        }
    }
    // The first statement tells a stopped container from a failed run; it
    // comes before the create, which would fail on the same container with
    // a bare docker error.
    crate::form_compare::docker_mysql("SELECT 1;").map_err(|error| {
        format!("{error}\nstart the schema server first (cargo xtask schema servers)")
    })?;
    // Grid b's tree, and for the cross form the build that produces it. This
    // is the last guard before the run spends its long part, so a run that
    // cannot start says so before it builds.
    let legs = if cross { cross_legs()? } else { pin_legs()? };
    // The six slots the pair owns, then the stall listener's and the dead
    // port's from the dynamic tail the pair's slots pushed past.
    let Ok([a_public, a_private, a_region, b_public, b_private, b_region]) =
        <Vec<u16> as TryInto<[u16; 6]>>::try_into(crate::ports::alloc_hg_pair()?)
    else {
        return Err("the pair allocator returned the wrong port count".to_string());
    };
    let ports = Ports {
        a_public,
        a_private,
        a_region,
        b_public,
        b_private,
        b_region,
        stall: live::allocate_port()?,
        dead: live::allocate_port()?,
    };
    crate::form_compare::create_database(Engine::Mysql, &db_a)?;
    // From the moment the first database exists, every path below must
    // reach the drops. A `?` return and an error out of `record` reach them
    // by returning through the closure; a panic reaches them through the
    // guard, which is why the cleanup is not the plain loop `grid_compare.rs`
    // carries.
    let databases = Databases {
        names: vec![db_a.clone(), db_b.clone()],
    };
    let outcome = (|| {
        crate::form_compare::create_database(Engine::Mysql, &db_b)?;
        record(&legs, write, &ports, &db_a, &db_b)
    })();
    drop(databases);
    outcome
}

/// The non-Linux arm: the run form exists on the host the live harness
/// runs on, and says so everywhere else.
#[cfg(not(target_os = "linux"))]
pub(crate) fn run(_write: bool, _cross: bool) -> Result<String, String> {
    Err("cargo xtask live runs on Linux".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid v4 the fixture and the store rows name: 8-4-4-4-12 hex,
    /// version nibble 4, variant nibble 8 through b.
    fn is_v4(text: &str) -> bool {
        let parts: Vec<&str> = text.split('-').collect();
        parts.len() == 5
            && parts[0].len() == 8
            && parts[1].len() == 4
            && parts[2].len() == 4
            && parts[3].len() == 4
            && parts[4].len() == 12
            && parts
                .iter()
                .all(|part| part.chars().all(|c| c.is_ascii_hexdigit()))
            && parts[2].starts_with('4')
            && matches!(parts[3].chars().next(), Some('8' | '9' | 'a' | 'b'))
    }

    #[test]
    fn the_partner_grid_is_its_own_identity() {
        let grid = partner_grid();
        assert_eq!(grid.label, "pair grid b");
        assert_eq!(grid.subdirectory, "hg-b");
        assert_eq!(grid.grid_name, PARTNER_GRID_NAME);
        assert_eq!(grid.grid_nick, PARTNER_GRID_NICK);
        assert_eq!(grid.region_name, PARTNER_REGION_NAME);
        assert_eq!(grid.region_uuid, PARTNER_REGION_UUID);
        assert_eq!(grid.estate_owner, PARTNER_ESTATE_OWNER);
        // The account names are the region ini's shared [Estates] literals;
        // the account row itself is this grid's own (own store, own estate
        // owner UUID).
        assert_eq!(grid.account_first, super::super::grid_hg::HG_ACCOUNT_FIRST);
        assert_eq!(grid.account_email, "test@example.invalid");
        assert_eq!((grid.x, grid.y), (1004, 1000));
        let second = super::super::grid_hg::second_grid();
        assert_ne!(grid.region_uuid, second.region_uuid);
        assert_ne!(grid.estate_owner, second.estate_owner);
        assert_ne!(grid.x, second.x);
    }

    #[test]
    fn the_partner_uuids_are_valid_v4s() {
        assert!(is_v4(PARTNER_REGION_UUID), "{PARTNER_REGION_UUID}");
        assert!(is_v4(PARTNER_ESTATE_OWNER), "{PARTNER_ESTATE_OWNER}");
    }

    #[test]
    fn tokenizing_replaces_whole_runs_and_spares_uuid_sections() {
        let ports = Ports {
            a_public: 26130,
            a_private: 26131,
            a_region: 26132,
            b_public: 26133,
            b_private: 26134,
            b_region: 26135,
            stall: 26136,
            dead: 26137,
        };
        // A URI port and a bare dump column, both replaced.
        assert_eq!(
            ports.tokenize("http://127.0.0.1:26133/ Ferroan HG Partner\t26133"),
            "http://127.0.0.1:9013/ Ferroan HG Partner\t9013"
        );
        // A longer run that merely contains a port, and a shorter one,
        // both survive.
        assert_eq!(
            ports.tokenize("handle 261331234567890"),
            "handle 261331234567890"
        );
        assert_eq!(ports.tokenize("size 2613"), "size 2613");
        // The sentinel UUID's sections survive even when a run's slot
        // lands on one of their numbers: the dash guard spares every
        // section, and the leading sections are too long to be ports.
        let sentinel = "00000000-0000-1111-9999-000000000013";
        assert_eq!(ports.tokenize(sentinel), sentinel);
        let unlucky = Ports {
            a_public: 1111,
            a_private: 26131,
            a_region: 26132,
            b_public: 26133,
            b_private: 26134,
            b_region: 9999,
            stall: 26136,
            dead: 26137,
        };
        assert_eq!(unlucky.tokenize(sentinel), sentinel);
        // The zero UUID's runs too.
        let zero = "00000000-0000-0000-0000-000000000000";
        assert_eq!(ports.tokenize(zero), zero);
        assert_eq!(unlucky.tokenize(zero), zero);
    }

    #[test]
    fn members_sort_into_ordinal_order_with_values_verbatim() {
        let body = "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param><value><struct>\
            <member><name>region_image</name><value><string /></value></member>\
            <member><name>size_y</name><value><string>256</string></value></member>\
            <member><name>uuid</name><value><string>00000000-0000-0000-0000-000000000000</string></value></member>\
            <member><name>result</name><value><string>False</string></value></member>\
            <member><name>size_x</name><value><string>256</string></value></member>\
            <member><name>external_name</name><value><string>http://127.0.0.1:9013/ Ferroan HG Partner</string></value></member>\
            <member><name>handle</name><value><string>0</string></value></member>\
            </struct></value></param></params></methodResponse>";
        let sorted = sort_struct_members(body).unwrap();
        let names: Vec<&str> = body
            .split("<member><name>")
            .skip(1)
            .map(|rest| rest.split('<').next().unwrap())
            .collect();
        let mut ordinal = names.clone();
        ordinal.sort_unstable();
        let mut sorted_names: Vec<&str> = Vec::new();
        let mut rest = sorted.as_str();
        while let Some(position) = rest.find("<member><name>") {
            rest = &rest[position + "<member><name>".len()..];
            sorted_names.push(rest.split('<').next().unwrap());
        }
        assert_eq!(sorted_names, ordinal);
        // Values verbatim, including the self-closing empty string, and the
        // envelope untouched.
        assert!(
            sorted.contains("<member><name>region_image</name><value><string /></value></member>"),
            "{sorted}"
        );
        assert!(sorted.contains("<member><name>external_name</name><value><string>http://127.0.0.1:9013/ Ferroan HG Partner</string></value></member>"), "{sorted}");
        assert!(sorted.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param><value><struct>"));
        assert!(sorted.ends_with("</struct></value></param></params></methodResponse>"));
        // Idempotent: the sorted form sorts to itself.
        assert_eq!(sort_struct_members(&sorted).unwrap(), sorted);
    }

    #[test]
    fn the_sorter_refuses_a_body_that_is_not_a_struct_reply() {
        assert!(sort_struct_members("not xml").is_err());
        assert!(sort_struct_members("<struct>unclosed").is_err());
        assert!(
            sort_struct_members("<struct><member><value><i4>1</i4></value></member></struct>")
                .is_err()
        );
        assert!(sort_struct_members("<struct></struct>").is_err());
        assert!(
            sort_struct_members(
                "<struct><member><name>a</name></member><member><name>a</name></member></struct>"
            )
            .is_err()
        );
        assert!(sort_struct_members("<struct><member><name>a</name></member>").is_err());
        // A byte between two member blocks belongs to no block, so the rebuild
        // would drop it: refused, and refused for the gap alone, since the same
        // two members with nothing between them tile, sort and record.
        let spaced =
            "<struct><member><name>b</name></member> <member><name>a</name></member></struct>";
        assert!(sort_struct_members(spaced).is_err());
        assert!(sort_struct_members(spaced.replace(' ', "\n").as_str()).is_err());
        let compact =
            "<struct><member><name>b</name></member><member><name>a</name></member></struct>";
        assert_eq!(
            sort_struct_members(compact).unwrap(),
            "<struct><member><name>a</name></member><member><name>b</name></member></struct>"
        );
    }

    /// The refusal half of a `Result<ProbeReply, String>`, because
    /// `ProbeReply` carries no `Debug` derive and this module is not the place
    /// to add one for a test's sake.
    fn the_refusal(result: Result<ProbeReply, String>) -> String {
        match result {
            Ok(_) => panic!("the reply parsed, expected a refusal"),
            Err(error) => error,
        }
    }

    /// The recording path's one helper without a test of its own is also the
    /// one that reads outside input: `parse_probe` turns the pin's raw reply
    /// into the status, the four recorded headers and the body bytes that go
    /// into the committed fixture, and a mis-parse lands in that fixture on
    /// the recording side and on the verify side alike, so the comparison
    /// stays green and only the two replayed surfaces in
    /// `crates/ferroan-robust/tests/hg_baseline.rs` would ever see it. The two
    /// inputs below are the verbatim replies `docs/found/Q37a1b.md` carries
    /// from the pin's own gatekeeper at Pin10, and each body is asserted
    /// against the `Content-Length` the same capture printed above it — 697
    /// and 300 — so a mistranscribed literal reddens the test instead of
    /// passing quietly.
    #[test]
    fn the_probe_parser_reads_the_pins_captured_reply() {
        // The known-name `link_region` answer: CORS present, no
        // `X-Handlers-Provided`, and three headers the recording does not keep.
        let captured = concat!(
            "HTTP/1.1 200 OK\r\n",
            "Date: Tue, 22 Dec 2026 23:22:23 GMT\r\n",
            "Content-Length: 697\r\n",
            "Content-Type: text/xml\r\n",
            "Connection: close\r\n",
            "Access-Control-Allow-Origin: *\r\n",
            "Server: OSWebServer\r\n",
            "\r\n",
            r#"<?xml version="1.0" encoding="utf-8"?><methodResponse><params><param><value><struct><member><name>result</name><value><string>False</string></value></member><member><name>uuid</name><value><string>00000000-0000-0000-0000-000000000000</string></value></member><member><name>handle</name><value><string>0</string></value></member><member><name>size_y</name><value><string>256</string></value></member><member><name>size_x</name><value><string>256</string></value></member><member><name>external_name</name><value><string>http://127.0.0.1:26130/ Ferroan HG</string></value></member><member><name>region_image</name><value><string /></value></member></struct></value></param></params></methodResponse>"#
        );
        let reply = parse_probe(captured.as_bytes(), 26130).expect("the capture parses");
        assert_eq!(reply.status, 200);
        assert_eq!(reply.content_type, "text/xml");
        assert_eq!(reply.connection, "close");
        assert_eq!(reply.cors.as_deref(), Some("*"));
        assert!(
            reply.x_handlers.is_none(),
            "this reply carries no handler header: {:?}",
            reply.x_handlers
        );
        assert_eq!(
            reply.body.len(),
            697,
            "the body is the capture's own length"
        );
        assert!(
            reply
                .body
                .starts_with(b"<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params>")
        );
        assert!(
            reply
                .body
                .ends_with(b"</struct></value></param></params></methodResponse>")
        );

        // The fault answer: neither optional header present, so the two `None`
        // arms are read off a second capture and not off the first one's shape.
        let fault = concat!(
            "HTTP/1.1 200 OK\r\n",
            "Date: Tue, 22 Dec 2026 23:28:57 GMT\r\n",
            "Content-Length: 300\r\n",
            "Content-Type: text/xml\r\n",
            "Connection: close\r\n",
            "Server: OSWebServer\r\n",
            "\r\n",
            r#"<?xml version="1.0" encoding="utf-8"?><methodResponse><fault><value><struct><member><name>faultString</name><value><string>Requested method [link_region] not found</string></value></member><member><name>faultCode</name><value><i4>-32601</i4></value></member></struct></value></fault></methodResponse>"#
        );
        let reply = parse_probe(fault.as_bytes(), 26112).expect("the fault parses");
        assert_eq!(reply.status, 200);
        assert_eq!(reply.content_type, "text/xml");
        assert!(reply.cors.is_none(), "the fault carries no CORS header");
        assert!(reply.x_handlers.is_none());
        assert_eq!(
            reply.body.len(),
            300,
            "the body is the capture's own length"
        );
        assert!(
            reply
                .body
                .ends_with(b"</struct></value></fault></methodResponse>")
        );

        // The header rules neither capture exercises: a name matched
        // case-insensitively, a value trimmed, the handler header the `/helo`
        // replies carry, and a header line without a colon skipped rather than
        // refused.
        let shaped = concat!(
            "HTTP/1.1 200 OK\r\nCONTENT-TYPE:   text/html \r\n",
            "X-Handlers-Provided: opensim-robust\r\nGarbage line\r\n",
            "Connection: keep-alive\r\n\r\nbody"
        );
        let reply = parse_probe(shaped.as_bytes(), 26112).expect("the shaped reply parses");
        assert_eq!(
            reply.content_type, "text/html",
            "the name folds and the value trims"
        );
        assert_eq!(reply.x_handlers.as_deref(), Some("opensim-robust"));
        assert_eq!(reply.connection, "keep-alive");
        assert!(reply.cors.is_none());
        assert_eq!(reply.body, b"body".to_vec());

        // The version arm's other accepted value.
        let old = parse_probe(b"HTTP/1.0 404 NotFound\r\n\r\n", 26112).expect("1.0 parses");
        assert_eq!(old.status, 404);

        // Every refusal arm, each naming what it refused and the port.
        let not_utf8 = the_refusal(parse_probe(b"HTTP/1.1 200 OK\r\n\r\n\xff\xfe", 26112));
        assert!(not_utf8.contains("is not utf-8"), "{not_utf8}");
        assert!(
            not_utf8.contains("26112"),
            "the refusal names the port: {not_utf8}"
        );
        let no_end = the_refusal(parse_probe(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\n",
            26112,
        ));
        assert!(no_end.contains("has no header end"), "{no_end}");
        let not_http = the_refusal(parse_probe(b"HTTP/2 200 OK\r\n\r\n", 26112));
        assert!(not_http.contains("is not HTTP/1"), "{not_http}");
        let no_code = the_refusal(parse_probe(b"HTTP/1.1 \r\n\r\n", 26112));
        assert!(no_code.contains("has no status code"), "{no_code}");
        let bad_code = the_refusal(parse_probe(b"HTTP/1.1 OK\r\n\r\n", 26112));
        assert!(bad_code.contains("has no status code"), "{bad_code}");
    }

    /// The three refusals `probe` makes before it writes a byte, so a label can
    /// never put a control character into the request line. They sit ahead of
    /// the connect, which is what lets them be witnessed here at all: every
    /// call below refuses, so no test opens a socket and none races another
    /// lane for a port.
    #[test]
    fn the_probe_refuses_a_request_before_it_connects() {
        for method in ["get", "GeT", "", "GET "] {
            let error = the_refusal(probe(1, method, "/get_grid_info", None, None));
            assert!(error.starts_with("refusing method"), "{error}");
        }
        for path in ["get_grid_info", "/a b", "/a\nb", "/a\rb", ""] {
            let error = the_refusal(probe(1, "GET", path, None, None));
            assert!(error.starts_with("refusing path"), "{error}");
        }
        let error = the_refusal(probe(1, "GET", "/get_grid_info", None, Some("text/xml\n")));
        assert!(error.starts_with("refusing content type"), "{error}");
    }

    #[test]
    fn the_request_bodies_are_the_pins_shapes() {
        assert_eq!(
            grid_info_call(),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall><methodName>get_grid_info</methodName><params /></methodCall>"
        );
        assert_eq!(
            link_region_call("Ferroan HG"),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall><methodName>link_region</methodName><params><param><value><struct><member><name>region_name</name><value><string>Ferroan HG</string></value></member></struct></value></param></params></methodCall>"
        );
        // The empty name's member is the one the pin's request writer
        // self-closes, counted at sixteen in `fixtures/grid/linker.json`.
        assert_eq!(
            link_region_call(""),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall><methodName>link_region</methodName><params><param><value><struct><member><name>region_name</name><value><string /></value></member></struct></value></param></params></methodCall>"
        );
    }

    /// The six gatekeeper probes the committed recording carries are the bytes
    /// [`link_region_call`] builds for the six names, so the record and the
    /// harness cannot drift apart without this reddening. The recording's own
    /// `body` field is the harness's request echoed at record time
    /// ([`xmlrpc_step`]'s `("body", json!(hex(request_body.as_bytes())))`), not
    /// a capture of the pin's serializer, which is why the empty name's spelling
    /// here is the harness's and why [`the_request_bodies_are_the_pins_shapes`]
    /// is the test that says what that spelling is.
    #[test]
    fn the_recorded_gatekeeper_bodies_are_what_the_harness_builds() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/hg-baseline/baselines.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
        let value: Value = serde_json::from_str(&text).expect("the recording is json");
        let grids = value["grids"].as_array().expect("two grids");
        assert_eq!(grids.len(), 2, "the recording carries two grids");
        let mut checked = 0;
        for grid in grids {
            let probes = grid["gatekeeper"].as_array().expect("six probes");
            assert_eq!(probes.len(), 3, "each grid carries three probes");
            for (index, name) in [
                grid["regionName"].as_str().expect("a region name"),
                "No Such Region",
                "",
            ]
            .into_iter()
            .enumerate()
            {
                let step = &probes[index];
                assert_eq!(
                    step["label"].as_str().expect("a label"),
                    [
                        "link_region known name",
                        "link_region unknown name",
                        "link_region empty name"
                    ][index],
                    "probe {index}'s label"
                );
                let recorded = step["body"].as_str().expect("a recorded body");
                let built = hex(link_region_call(name).as_bytes());
                assert_eq!(
                    recorded,
                    built,
                    "grid {}'s probe {index}",
                    grid["side"].as_str().expect("a side")
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 6, "six probes across two grids");
    }

    #[test]
    fn the_dump_sql_carries_the_fold_and_the_order() {
        for needle in [
            "FROM `regions` ORDER BY uuid;",
            "IF(last_seen = 0, 'zero', 'clock')",
            "SELECT uuid, regionHandle, regionName,",
            "parcelMapTexture, viewerLocalAddress",
        ] {
            assert!(DUMP_SQL.contains(needle), "missing {needle:?}");
        }
    }

    #[test]
    fn the_dump_sql_folds_the_per_process_columns() {
        // The fold's *spellings*, which is all a `contains` can witness. These
        // needles survive the text being moved around them, so measured:
        // exchanging the two `CASE` blocks, and reordering two arms inside one
        // of them, each left every needle present and this test green. What an
        // arm then does to a row is witnessed by the live verify run, which
        // runs the statement against the pair's real MySQL stores at the pin
        // and compares both dumps to the committed fixture byte for byte; the
        // shape the spellings must keep is witnessed by
        // `the_dump_sql_folds_bind_each_case_to_its_own_column` below.
        //
        // `regionSecret`: a hyperlink row's decimal handle stays, the
        // region's own random UUID folds, and the zero UUID names itself.
        for needle in [
            "CASE WHEN regionSecret = '00000000-0000-0000-0000-000000000000' THEN 'zero'",
            "WHEN regionSecret REGEXP '^[0-9]+$' THEN regionSecret",
            "WHEN regionSecret REGEXP '^[0-9a-f]{8}-[0-9a-f]{4}-' THEN 'random-uuid'",
            "ELSE regionSecret END AS regionSecret",
        ] {
            assert!(DUMP_SQL.contains(needle), "missing {needle:?}");
        }
        // `regionMapTexture`: the sentinel and the zero UUID name
        // themselves, a downloaded tile's random asset UUID folds.
        for needle in [
            "CASE WHEN regionMapTexture = '00000000-0000-1111-9999-000000000013' THEN 'sentinel'",
            "WHEN regionMapTexture = '00000000-0000-0000-0000-000000000000' THEN 'zero'",
            "WHEN regionMapTexture REGEXP '^[0-9a-f]{8}-[0-9a-f]{4}-' THEN 'random-uuid'",
            "ELSE regionMapTexture END AS regionMapTexture",
        ] {
            assert!(DUMP_SQL.contains(needle), "missing {needle:?}");
        }
        // The statement stays one statement: no stray semicolon inside a
        // fold could split it.
        assert_eq!(
            DUMP_SQL.matches(';').count(),
            1,
            "the dump statement carries one semicolon"
        );
    }

    /// The fold's shape, which the spellings above cannot see. Each `CASE`
    /// binds only its own column — no arm of one reaches into the other — and
    /// the two blocks do not interleave, so each closes before the other
    /// opens. Those two assertions are what turn the exchange red, and the
    /// cross-binding one is what turns a map-texture arm copied into the
    /// `regionSecret` fold red. The arm order *inside* one block is not
    /// asserted: each block's conditions are mutually exclusive for the values
    /// this dump carries — a zero UUID, an all-digit hyperlink handle and a
    /// random UUID match exactly one arm each — so a reorder there changes no
    /// row and there is no behaviour to witness.
    #[test]
    fn the_dump_sql_folds_bind_each_case_to_its_own_column() {
        const FOLDED: [&str; 2] = ["regionSecret", "regionMapTexture"];
        for column in FOLDED {
            let open = format!("CASE WHEN {column} =");
            let start = DUMP_SQL
                .find(&open)
                .unwrap_or_else(|| panic!("{column} carries no fold: {open:?}"));
            let close = format!("END AS {column}");
            let end = DUMP_SQL
                .find(&close)
                .unwrap_or_else(|| panic!("{column}'s fold never closes: {close:?}"));
            assert!(end > start, "{column}'s fold does not close after it opens");
            let block = &DUMP_SQL[start..end];
            for other in FOLDED {
                if other != column {
                    assert!(
                        !block.contains(other),
                        "{column}'s fold reaches into {other}: {block}"
                    );
                }
            }
        }
        let secret_close = DUMP_SQL
            .find("END AS regionSecret")
            .expect("the regionSecret fold closes");
        let map_open = DUMP_SQL
            .find("CASE WHEN regionMapTexture =")
            .expect("the regionMapTexture fold opens");
        assert!(
            secret_close < map_open,
            "the two folds interleave: exchanging them puts `END AS regionMapTexture` \
             ahead of `CASE WHEN regionMapTexture`"
        );
    }

    #[test]
    fn the_first_difference_names_the_field() {
        let want = obj(vec![
            ("pin", json!(PIN)),
            ("n", json!(2)),
            (
                "steps",
                Value::Array(vec![obj(vec![
                    ("label", json!("helo get")),
                    ("status", json!(200)),
                ])]),
            ),
        ]);
        assert!(first_difference("", &want, &want).is_none());
        // Objects compare in any order.
        let reordered = obj(vec![
            (
                "steps",
                Value::Array(vec![obj(vec![
                    ("label", json!("helo get")),
                    ("status", json!(200)),
                ])]),
            ),
            ("n", json!(2)),
            ("pin", json!(PIN)),
        ]);
        assert!(first_difference("", &want, &reordered).is_none());
        // A changed value names the path.
        let changed = obj(vec![
            ("pin", json!(PIN)),
            ("n", json!(3)),
            (
                "steps",
                Value::Array(vec![obj(vec![
                    ("label", json!("helo get")),
                    ("status", json!(200)),
                ])]),
            ),
        ]);
        let diff = first_difference("", &want, &changed).unwrap();
        assert!(diff.contains(".n:"), "{diff}");
        // An array entry names its label.
        let step_changed = obj(vec![
            ("pin", json!(PIN)),
            ("n", json!(2)),
            (
                "steps",
                Value::Array(vec![obj(vec![
                    ("label", json!("helo get")),
                    ("status", json!(404)),
                ])]),
            ),
        ]);
        let diff = first_difference("", &want, &step_changed).unwrap();
        assert!(diff.contains("[helo get].status"), "{diff}");
        // A missing key names itself on both sides.
        let missing = obj(vec![("pin", json!(PIN))]);
        let diff = first_difference("", &want, &missing).unwrap();
        assert!(diff.contains(".n:"), "{diff}");
        let extra = obj(vec![
            ("pin", json!(PIN)),
            ("n", json!(2)),
            ("extra", json!(1)),
            (
                "steps",
                Value::Array(vec![obj(vec![
                    ("label", json!("helo get")),
                    ("status", json!(200)),
                ])]),
            ),
        ]);
        let diff = first_difference("", &want, &extra).unwrap();
        assert!(diff.contains(".extra"), "{diff}");
    }

    #[test]
    fn the_bands_spell_into_fixture_words() {
        assert_eq!(Band::Immediate.word(), "immediate");
        assert_eq!(Band::CallerTimeout.word(), "caller-timeout");
    }

    #[test]
    fn the_capped_read_refuses_past_its_bound() {
        let exact = read_capped(
            std::io::Cursor::new(vec![0u8; 16]),
            16,
            ferroan_diag::LIVE_HG_REPLY_BYTES,
            "test route",
        )
        .unwrap();
        assert_eq!(exact.len(), 16);
        let over = read_capped(
            std::io::Cursor::new(vec![0u8; 17]),
            16,
            ferroan_diag::LIVE_HG_REPLY_BYTES,
            "test route",
        )
        .unwrap_err();
        assert!(over.contains(ferroan_diag::LIVE_HG_REPLY_BYTES), "{over}");
        assert!(over.contains("16 bytes"), "{over}");
    }

    /// The console-log fixture, removed when dropped. A test's last line is
    /// not a teardown every path reaches: five assertions sit between the
    /// write and the removal, and a bound regression that fails one of them
    /// would leave the file in the temporary directory for the rest of the
    /// run. `GridGuard` and `StallListener` above are the same shape in this
    /// file's production code, and `limit_ids.rs`'s `Fixture` is it in this
    /// crate's tests.
    struct LogFixture(std::path::PathBuf);

    impl LogFixture {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("ferroan-hg-log-since-{}.log", std::process::id()));
            let _ = std::fs::remove_file(&path);
            std::fs::write(&path, vec![b'x'; 64]).expect("write the fixture log");
            LogFixture(path)
        }
    }

    impl Drop for LogFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// The pair's console-log read enforces the `live.hg-log-bytes` bound it
    /// reuses from the second grid, and the refusal names that id: the file's
    /// length is checked against the cap before the read allocates. Every arm
    /// of it, since none of them had a test: a log at its bound reads, one
    /// byte past it refuses, a log shorter than the offset reads as nothing,
    /// and a read from an offset carries only the fresh bytes the console
    /// wait compares.
    #[test]
    fn the_console_log_read_refuses_past_its_bound() {
        let fixture = LogFixture::new();
        let path = &fixture.0;

        let exact = log_since(path, 0, 64).expect("a log at its bound reads");
        assert_eq!(exact.len(), 64);

        let over = log_since(path, 0, 63).unwrap_err();
        assert!(over.contains(ferroan_diag::LIVE_HG_LOG_BYTES), "{over}");
        assert!(over.contains("63 bytes"), "{over}");

        let short = log_since(path, 128, 64).expect("a short log reads as empty");
        assert!(short.is_empty(), "{short:?}");

        let fresh = log_since(path, 48, 64).expect("the fresh tail reads");
        assert_eq!(fresh.len(), 16);
    }

    /// Run one piece of work in a thread and answer inside `budget`, so a
    /// test of a shape that can hang fails red on its own instead of taking
    /// the suite with it. The two tests below are exactly that shape: both
    /// fail by a child blocking into a pipe nobody reads, and a test that
    /// hangs cannot report the hang.
    ///
    /// The worker is deliberately not joined, and joining it after the
    /// budget would be worse than not joining it: it blocks this thread for
    /// the worker's whole remaining life, which in the test below is its
    /// child's and in any other hang is unbounded. So what bounds an
    /// abandoned worker is the life given to the child it owns, not a join —
    /// see the figure and its reason in the first test below.
    fn within<T: Send + 'static>(budget: Duration, work: impl FnOnce() -> T + Send + 'static) -> T {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(work());
        });
        receiver
            .recv_timeout(budget)
            .expect("the work finished inside its budget instead of hanging")
    }

    /// The dump's bound refusal has to stop the child it refuses, not wait
    /// on it: `mysql --batch` writing past the pipe buffer blocks into a pipe
    /// `read_capped` has abandoned, and a `wait` behind that never returns.
    /// The child here is dump-shaped — 200 KiB of stdout past a 1 KiB bound,
    /// then a sleep only a kill ends — and the refusal has to name its id.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_bound_refusal_stops_the_child_instead_of_hanging() {
        let outcome = within(Duration::from_secs(30), || {
            let mut child = std::process::Command::new("/bin/sh")
                .arg("-c")
                // The sleep is four times the budget below, which is the
                // whole reason for the figure. A life shorter than the
                // budget would let the mutation through — the worker would
                // finish, answer and the refusal would still be an error, so
                // the test would go green with the kill removed — and a life
                // of ten minutes leaves an abandoned witness's process on a
                // shared host long after the red. Four times the budget
                // keeps the margin on a loaded host and bounds the orphan.
                .arg("dd if=/dev/zero bs=1024 count=200 status=none 2>/dev/null; exec sleep 120")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("the dump-shaped child");
            let stdout = child.stdout.take().expect("stdout");
            let stderr = child.stderr.take().expect("stderr");
            let drain = std::thread::spawn(move || drain_capped(stderr, 1024));
            let out = read_capped(
                stdout,
                1024,
                ferroan_diag::LIVE_HG_DUMP_BYTES,
                "the test dump",
            );
            reap_dump(child, out, drain)
        });
        let error = outcome.expect_err("200 KiB of stdout past a 1 KiB bound is refused");
        assert!(
            error.contains(ferroan_diag::LIVE_HG_DUMP_BYTES),
            "the refusal names its limit id: {error}"
        );
    }

    /// The other half of the same hang: stdout inside the bound and stderr
    /// larger than the pipe holds. A drain that stopped at its bound would
    /// leave the writer blocked, so `wait` behind it never returns; the
    /// drain has to reach EOF while keeping no more than its bound.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_large_stderr_never_blocks_a_child_under_its_bound() {
        let (kept, answered) = within(Duration::from_secs(30), || {
            let mut child = std::process::Command::new("/bin/sh")
                .arg("-c")
                // 60000 lines of `seq -w 1 60000` is about 350 KiB, past
                // the 64 KiB a Linux pipe holds.
                .arg("echo stdout-ok; seq -w 1 60000 >&2")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("the stderr-shaped child");
            let stdout = child.stdout.take().expect("stdout");
            let stderr = child.stderr.take().expect("stderr");
            let kept = drain_capped(stderr, 1024);
            let out = read_capped(
                stdout,
                1024,
                ferroan_diag::LIVE_HG_DUMP_BYTES,
                "the test dump",
            );
            let waited = child.wait().map(|status| status.success());
            (kept.len(), out.is_ok() && waited.unwrap_or(false))
        });
        assert_eq!(
            kept, 1024,
            "the drain keeps its bound and reads to EOF past it"
        );
        assert!(answered, "the child exited and both pipes drained");
    }

    #[test]
    fn the_grid_ini_projection_carries_the_switches_ferroan_reads() {
        let ini = grid_ini(PARTNER_GRID_NAME, PARTNER_GRID_NICK, TOKEN_B_PUBLIC);
        let entries = ini.as_array().unwrap();
        assert_eq!(entries.len(), 6);
        let flat: Vec<String> = entries
            .iter()
            .map(|entry| {
                let fields: Vec<&str> = entry
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|field| field.as_str().unwrap())
                    .collect();
                format!("{} {} {}", fields[0], fields[1], fields[2])
            })
            .collect();
        assert!(
            flat.contains(&"HeloService Handlers opensim-robust".to_string()),
            "{flat:?}"
        );
        assert!(
            flat.contains(&"GridInfoService login http://127.0.0.1:9013/".to_string()),
            "{flat:?}"
        );
        assert!(
            flat.contains(&format!("GridInfoService gridname {PARTNER_GRID_NAME}")),
            "{flat:?}"
        );
        assert!(
            flat.contains(&"Hypergrid HomeURI http://127.0.0.1:9013".to_string()),
            "{flat:?}"
        );
        assert!(
            flat.contains(&"Hypergrid GatekeeperURI http://127.0.0.1:9013".to_string()),
            "{flat:?}"
        );
    }

    #[test]
    fn the_token_table_is_eight_distinct_ports() {
        let tokens = [
            TOKEN_A_PUBLIC,
            TOKEN_A_PRIVATE,
            TOKEN_A_REGION,
            TOKEN_B_PUBLIC,
            TOKEN_B_PRIVATE,
            TOKEN_B_REGION,
            TOKEN_STALL,
            TOKEN_DEAD,
        ];
        let mut sorted = tokens.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 8);
        for token in tokens {
            assert!((1024..=65535).contains(&token), "{token}");
        }
    }

    #[test]
    fn the_fixture_value_round_trips() {
        let value = fixture_value(
            &super::super::grid_hg::second_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            &partner_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            None,
        );
        let text = serde_json::to_string_pretty(&value).unwrap();
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert!(first_difference("", &value, &parsed).is_none());
        assert_eq!(parsed["pin"].as_str(), Some(PIN));
        assert_eq!(parsed["suite"].as_str(), Some(SUITE));
        // The pair form carries no `trees` field: its committed fixture is
        // another item's, and this change does not rewrite it.
        assert!(parsed.get("trees").is_none());
        assert_eq!(
            parsed["ports"]["stall"].as_u64(),
            Some(u64::from(TOKEN_STALL))
        );
        let grids = parsed["grids"].as_array().unwrap();
        assert_eq!(grids.len(), 2);
        assert_eq!(grids[0]["side"].as_str(), Some("a"));
        assert_eq!(grids[0]["label"].as_str(), Some("second grid"));
        assert_eq!(grids[1]["side"].as_str(), Some("b"));
        assert_eq!(grids[1]["label"].as_str(), Some("pair grid b"));
    }

    /// The cross leg's revision, read from the document that pins it rather
    /// than typed a second time here: a pin move that moves the row moves
    /// what these tests compare against.
    fn ngc12_revision() -> String {
        crate::oracle_reference::pins_from(include_str!("../../docs/REFERENCES.md"))
            .unwrap()
            .tranquillity_ngc12
    }

    /// The pair's fixture value is exactly the cross's without its `trees`
    /// field, and the pair's legs carry none: the two forms differ in the
    /// one field the cross run checks and nothing else.
    #[test]
    fn the_pair_and_cross_values_differ_only_in_trees() {
        let ngc12 = ngc12_revision();
        let pair = fixture_value(
            &super::super::grid_hg::second_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            &partner_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            None,
        );
        let cross = fixture_value(
            &super::super::grid_hg::second_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            &partner_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            Some([PIN, ngc12.as_str()]),
        );
        assert_eq!(without_trees(&cross).unwrap(), pair);
        assert_eq!(
            cross["trees"],
            json!([PIN, ngc12.as_str()]),
            "the cross fixture names both trees, the pin first"
        );
        // `trees` sits before `ports`, so the two forms share their key order
        // everywhere else and a reader sees the same document twice.
        let keys: Vec<&str> = cross
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["pin", "suite", "trees", "ports", "grids"]);
    }

    /// The two committed fixtures are one document and one field apart, and
    /// this is the only thing that witnesses it.
    ///
    /// `hg-cross` compares its fresh recording against `baselines.json` and
    /// never reads `ngc12-baselines.json` back, so that file is a record rather
    /// than a gate and nothing in a run would notice it going stale: a pin move
    /// re-records the pair fixture through `hg-pair --write` and leaves this one
    /// behind, and the two would then disagree about a pin while still naming
    /// the same suite. So the pair fixture is re-derived here from the cross
    /// one — the same document without `trees`, `trees[0]` the pin and
    /// `trees[1]` the revision [REFERENCES.md](../../docs/REFERENCES.md)
    /// carries for the cross leg. The test above witnesses the shape from
    /// values this file builds; this one witnesses the bytes that are committed,
    /// which is the half a run cannot. Red means the cross fixture owes a
    /// re-record with `cargo xtask live hg-cross --write`.
    #[test]
    fn the_committed_cross_fixture_is_the_committed_pair_fixture_plus_trees() {
        let baseline = read_fixture(FIXTURE_FILE, "hg-pair").expect("the pair fixture reads");
        let cross = read_fixture(FIXTURE_FILE_NGC12, "hg-cross").expect("the cross fixture reads");
        assert_eq!(
            without_trees(&cross).unwrap(),
            baseline,
            "the cross fixture owes a re-record: cargo xtask live hg-cross --write"
        );
        assert!(
            baseline.get("trees").is_none(),
            "the pair fixture carries no trees field, so the two documents differ in it alone"
        );
        assert_eq!(
            cross["trees"],
            json!([PIN, ngc12_revision().as_str()]),
            "the cross fixture names the tree each grid ran from, the pin first"
        );
    }

    /// The cross comparison's expected result is no difference, so the test
    /// that proves it is a recording that differs in nothing.
    #[test]
    fn the_cross_comparison_accepts_the_recording_it_should_accept() {
        let ngc12 = ngc12_revision();
        let value = fixture_value(
            &super::super::grid_hg::second_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            &partner_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            Some([PIN, ngc12.as_str()]),
        );
        let baseline = without_trees(&value).unwrap();
        compare_cross(&baseline, &value, &ngc12).unwrap();

        // A difference anywhere the two runs share is a finding, and the
        // message names the field the way `first_difference` does: by the
        // grid's label, not its index.
        let mut changed = value.clone();
        changed["grids"][1]["regionName"] = json!("Other Region");
        let error = compare_cross(&baseline, &changed, &ngc12)
            .expect_err("a changed field is a difference");
        assert!(error.contains("pair grid b].regionName"), "{error}");

        // The trees field is checked in the direction the run needs, so a
        // recording whose grid b is not the cross revision fails even though
        // everything else matches, and the message names the side.
        let mut wrong_b = value.clone();
        wrong_b["trees"][1] = json!("0123456789abcdef0123456789abcdef01234567");
        let error = compare_cross(&baseline, &wrong_b, &ngc12)
            .expect_err("a grid b at another revision is not the run's");
        assert!(error.contains("grid b"), "{error}");

        // And a recording that swapped the two is refused on grid a, the
        // first side the run checks.
        let swapped = fixture_value(
            &super::super::grid_hg::second_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            &partner_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            Some([ngc12.as_str(), PIN]),
        );
        let error = compare_cross(&baseline, &swapped, &ngc12)
            .expect_err("swapped trees are not the run's");
        assert!(error.contains("grid a"), "{error}");

        // A baseline at another pin is refused before anything else, and the
        // guidance names the command that re-records it.
        let mut moved = baseline.clone();
        moved["pin"] = json!("0123456789abcdef0123456789abcdef01234567");
        let error =
            compare_cross(&moved, &value, &ngc12).expect_err("a fixture at another pin is refused");
        assert!(error.contains("hg-pair --write"), "{error}");
    }

    /// The two forms' legs differ in the file and the tree, and only the cross
    /// carries a `trees` field.
    #[test]
    fn the_legs_carry_the_form_and_the_trees_it_records() {
        let ngc12 = ngc12_revision();
        let pair = Legs {
            form: "hg-pair",
            file: FIXTURE_FILE,
            b_source: PathBuf::from("/tmp/a"),
            b_publish: PathBuf::from("/tmp/a"),
            b_revision: PIN.to_owned(),
        };
        assert!(!pair.is_cross());
        assert_eq!(pair.trees(), None);

        let cross = Legs {
            form: "hg-cross",
            file: FIXTURE_FILE_NGC12,
            b_source: PathBuf::from("/tmp/b"),
            b_publish: PathBuf::from("/tmp/b"),
            b_revision: ngc12.clone(),
        };
        assert!(cross.is_cross());
        assert_eq!(cross.trees(), Some([PIN, ngc12.as_str()]));
    }

    #[test]
    fn the_console_commands_quote_the_remote_name() {
        // The command shape the run builds, checked against the pin's
        // parsing: three positional parameters and the remote name as the
        // quoted remainder (`HypergridLinker.cs` 562-578). The coordinates
        // and the loopback address survive tokenizing: no maximal digit
        // run in them equals one of the run's ports.
        let ports = Ports {
            a_public: 26130,
            a_private: 26131,
            a_region: 26132,
            b_public: 26133,
            b_private: 26134,
            b_region: 26135,
            stall: 26136,
            dead: 26137,
        };
        let remote = format!("{:?}", PARTNER_REGION_NAME);
        let command = format!(
            "link-region {LINK_SUCCESS_X} {LINK_SUCCESS_Y} http://127.0.0.1:{}/ {remote}",
            ports.b_public
        );
        assert_eq!(
            command,
            "link-region 1000 1000 http://127.0.0.1:26133/ \"Ferroan HG Partner\""
        );
        assert_eq!(
            ports.tokenize(&command),
            "link-region 1000 1000 http://127.0.0.1:9013/ \"Ferroan HG Partner\""
        );
    }
}
