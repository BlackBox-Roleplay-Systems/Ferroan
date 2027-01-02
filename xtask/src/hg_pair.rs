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
/// The unlink's own line's prefix, `HypergridLinker.cs` 686: `"Successfully
/// unlinked "` followed by the region the command was given. The command's
/// not-found line (688) is not recorded — this run unlinks a row it has just
/// witnessed being found.
const OUTPUT_UNLINKED: &str = "Successfully unlinked ";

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

/// The linked region's cell in world coordinates, and the range box that
/// covers exactly it. `Util.RegionToWorldLoc` multiplies a region coordinate
/// by `Constants.RegionSize`, so the console link asked for at
/// [`LINK_SUCCESS_X`],[`LINK_SUCCESS_Y`] stores a row at 256000,256000 and
/// fills `[256000, 256256)`.
///
/// The box stops at the cell's last byte, which [`GRID_POST_PATH`]'s range
/// handler snaps back to 256000 by integer division
/// (`GridService.cs` 726-733), and the store's own filter
/// (`MySQLRegionData.cs` 208-213: `posX + sizeX > startX && posX <= endX`)
/// keeps the hyperlink row and drops grid a's own region at 256512,256000.
/// A box wide enough to hold both would answer two regions in the pin's
/// database order, and `MySQLRegionData.Get`'s statement carries no
/// `ORDER BY`, so the second run would not reproduce the first.
const REGION_SIZE: u32 = 256;
const LINK_WORLD_X: u32 = LINK_SUCCESS_X * REGION_SIZE;
const LINK_WORLD_Y: u32 = LINK_SUCCESS_Y * REGION_SIZE;
const LINK_CELL_X_MAX: u32 = LINK_WORLD_X + REGION_SIZE - 1;
const LINK_CELL_Y_MAX: u32 = LINK_WORLD_Y + REGION_SIZE - 1;

/// The grid service's own surface: one `POST /grid` on the private port, the
/// query-string body `ServerUtils.ParseQueryString` reads and the
/// `<ServerResponse>` document `ServerUtils.BuildXmlResponse` writes
/// (`GridServerPostHandler.cs` 52 and 61-73, `GridServerConnector.cs` 60).
/// The content type is the one `tools/grid-oracle/ServiceMode.cs` 280 sends;
/// the handler reads the body as a query string and never looks at it. The
/// three lookups are the ones a viewer's map and a teleport ask:
/// `get_region_by_name` (323-345), `get_region_by_position` (290-321) and
/// `get_region_range` (414-450).
const GRID_POST_PATH: &str = "/grid";
const GRID_POST_CONTENT_TYPE: &str = "application/x-www-form-urlencoded";
/// The zero UUID, as the scope every lookup asks in and as the two UUID
/// values `DUMP_SQL` names. `MySQLRegionData` drops its `ScopeID` predicate
/// when the scope is zero (108-110), so the answer does not depend on which
/// scope a caller sends; asking in the zero UUID keeps the three bodies
/// spellable without a session.
const UUID_ZERO: &str = "00000000-0000-0000-0000-000000000000";
/// The map-image sentinel `GatekeeperServiceConnector.cs` 49 carries when a
/// linked region's map image fails to download.
const UUID_MAP_SENTINEL: &str = "00000000-0000-1111-9999-000000000013";
/// The pin's miss: a lookup that finds no row answers `<result>null</result>`
/// inside the one document `ServerUtils.BuildXmlResponse` builds (417). The
/// phase check below measures every reply against what its phase owes, so a
/// reply that is neither this nor a found region fails the run.
const REPLY_NULL_MARK: &str = "<result>null</result>";

/// The console table `show hyperlinks` prints, spelled by `HandleShow`
/// (`HypergridLinker.cs` 516-545) and already captured byte for byte by
/// `fixtures/grid/linker.json`'s "show hyperlinks over the seeded rows": the
/// region's name over its location, left-aligned in 32 columns, one space and
/// its UUID, behind three header lines in the pin's own order — the name
/// header (`HypergridLinker.cs` 530), the location header (531) and the rule
/// (532) — and one row per hyperlink. With no row at all the command prints
/// the single line below instead.
///
/// The order is part of the table and not a detail of it: the two headers
/// name two different columns, and a table that prints them the other way
/// round labels every location as a name. [`require_table_lines`] is what
/// keeps the two apart, because the wait that decides when the command has
/// answered cannot: it asks whether each line's text occurs in the bytes the
/// command wrote, and a swapped pair of lines satisfies that while printing
/// something else.
const SHOW_NO_HYPERLINKS: &str = "No hyperlinks";
const SHOW_LINE_NAME: &str = "Region Name";
const SHOW_LINE_LOCATION: &str = "Location                         Region UUID";
/// `new string('-', 72)` (`HypergridLinker.cs` 532).
const SHOW_RULE_DASHES: usize = 72;
/// The location cell's field width, `{2,-32}` at `HypergridLinker.cs` 536.
const SHOW_LOCATION_WIDTH: usize = 32;

/// The console's prompt, as `CommandConsole.Prompt` writes it: the GridServer's
/// own prompt (`Program.cs` 155, `"GridServer> "`) and `# `
/// (`CommandConsole.cs` 763), written with `Console.Write` and left open, so
/// the command's first output line continues it. Normalized away from a
/// captured line, because it is the console's and not the command's answer.
const CONSOLE_PROMPT: &str = "GridServer> # ";

/// The six level labels the console logger writes, each padded to five columns
/// by `OpenSimConsoleLoggerProvider.cs` 197-198
/// (`$"{DateTime.Now:yyyy-MM-dd HH:mm:ss,fff} {LevelLabel(logLevel),-5}
/// {message}"`, over the labels at 228-233). A line carrying one is the grid's
/// logging and not the command's answer, and the two interleave: the logger
/// writes to the same console the command's output goes to, and the prompt is
/// open when it does — the run's own log carries
/// `GridServer> # 2026-12-29 …,494 INFO  [HYPERGRID LINKER]: Link to …`.
const LOG_LEVELS: [&str; 6] = ["TRACE", "DEBUG", "INFO ", "WARN ", "ERROR", "FATAL"];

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
fn link_region_call(region_name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall><methodName>link_region</methodName>\
         <params><param><value><struct><member><name>region_name</name><value><string>{region_name}</string></value></member></struct></value></param></params></methodCall>"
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
/// read carries, generalized to any reader. `grid.rs` reads its provisioning
/// replies and the pin's `newshirt.dat` through the same function (Q937),
/// which is why it is `pub(crate)` and why a new caller has to name the bound
/// it charges against and the route the refusal names.
pub(crate) fn read_capped<R: Read>(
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
/// output the run waited for. The output is tokenized too — the committed
/// link outputs carry no digits, so tokenizing them moves no byte of the
/// committed fixture, and the `unlink-region` output carries the remote
/// region's URL and must be folded like the command beside it.
fn console_step(label: &str, command: &str, output: &str, band: Band, ports: &Ports) -> Value {
    obj(vec![
        ("label", json!(label)),
        ("command", json!(ports.tokenize(command.trim_end()))),
        ("output", json!(ports.tokenize(output))),
        ("band", json!(band.word())),
    ])
}

/// The `get_region_by_name` body: one `NAME`, the scope every lookup asks in.
///
/// The name goes in raw. `ServerUtils.ParseQueryString` (`ServerUtils.cs`
/// 293-320) splits the body on `&`, then each piece on `=`, and URL-decodes
/// both halves, so a name carrying an `&` or an `=` would be cut and a name
/// carrying a `%` would be decoded into something else; the guard below
/// refuses both rather than sending a second spelling of the same question.
/// `HttpUtility.UrlDecode` leaves a space, a `:` and a `/` as written, so the
/// stored name's own characters need no encoding.
fn region_by_name_call(name: &str) -> Result<String, String> {
    if name.is_empty()
        || name.bytes().any(|byte| {
            byte.is_ascii_control() || byte == b'&' || byte == b'=' || byte == b'%' || byte == b'+'
        })
    {
        return Err(format!(
            "refusing the region name {name:?} in a grid query string"
        ));
    }
    Ok(format!(
        "METHOD=get_region_by_name&SCOPEID={UUID_ZERO}&NAME={name}"
    ))
}

/// The `get_region_by_position` body. The handler parses `X` and `Y` with
/// `Int32.TryParse` and answers null on a failure (298-306), so the run sends
/// the linked region's own base coordinates — the pin's own comment at
/// `GridService.cs` 500-503 says the coordinate must be the base coordinate
/// and not a point inside the region.
fn region_by_position_call(x: u32, y: u32) -> String {
    format!("METHOD=get_region_by_position&SCOPEID={UUID_ZERO}&X={x}&Y={y}")
}

/// The `get_region_range` body, over [`LINK_CELL_X_MAX`] and friends: the
/// box that covers the linked region's cell and nothing else.
fn region_range_call(xmin: u32, xmax: u32, ymin: u32, ymax: u32) -> String {
    format!(
        "METHOD=get_region_range&SCOPEID={UUID_ZERO}&XMIN={xmin}&XMAX={xmax}&YMIN={ymin}&YMAX={ymax}"
    )
}

/// One `POST /grid` step, recorded: the tokenized request body and the
/// tokenized, value-folded reply, both as hex the way [`xmlrpc_step`] carries
/// them.
///
/// The kind is `grid` and not `http` because a replay needs the body. An
/// [`http_step`] records the reply alone, which is enough for the surfaces
/// whose request is a fixed literal; here the question is part of the answer,
/// and the three phases differ only in what the store holds behind the same
/// three questions.
fn grid_step(label: &str, body: &str, reply: &ProbeReply, ports: &Ports) -> Result<Value, String> {
    let text = String::from_utf8(reply.body.clone())
        .map_err(|_| format!("the {label} reply is not utf-8"))?;
    let recorded = ports.tokenize(&fold_reply_values(&text));
    let mut pairs = vec![
        ("kind", json!("grid")),
        ("label", json!(label)),
        ("method", json!("POST")),
        ("path", json!(GRID_POST_PATH)),
        ("body", json!(hex(ports.tokenize(body).as_bytes()))),
        ("requestContentType", json!(GRID_POST_CONTENT_TYPE)),
        ("status", json!(reply.status)),
        ("contentType", json!(reply.content_type.as_str())),
        ("connection", json!(reply.connection.as_str())),
    ];
    if let Some(cors) = &reply.cors {
        pairs.push(("cors", json!(cors.as_str())));
    }
    pairs.push(("reply", json!(hex(recorded.as_bytes()))));
    Ok(obj(pairs))
}

/// A `POST /grid` probe whose status is 200. The pin answers 200 for every
/// method it serves and for a miss alike (`GridServerPostHandler.cs` 61-136,
/// `ServerUtils.BuildXmlResponse` 417), so anything else is a run failure and
/// not a baseline: a 404 would mean the connector did not load, and a 5xx a
/// grid that died under the probe.
fn probe_grid(port: u16, what: &str, body: &str) -> Result<ProbeReply, String> {
    let reply = probe(
        port,
        "POST",
        GRID_POST_PATH,
        Some(body),
        Some(GRID_POST_CONTENT_TYPE),
    )?;
    if reply.status != 200 {
        return Err(format!(
            "127.0.0.1:{port} answered {} to {what} — the grid service answers 200 for every method",
            reply.status
        ));
    }
    Ok(reply)
}

/// What one lookup owes at one phase, measured against the reply before the
/// reply is recorded. Without this the run records whatever the grid service
/// says and stays green: a body the pin stops parsing, a range box that
/// matches nothing, or a store that never took the link all answer
/// [`REPLY_NULL_MARK`] to all three lookups at all three phases, and `--write`
/// would bake that into the committed fixture as though it were the row's
/// witness — the found-and-gone pair would read as a miss three times over.
///
/// The by-name lookup owes a miss at every phase and is the one the flag does
/// not move: `GetRegionByURI` returns null at 566 while
/// `AllowHypergridMapSearch` is off, and with the switch on a miss falls
/// through to `HypergridLinker.LinkRegion`, which writes the row a before-link
/// probe exists to find missing (`docs/found/Q906.md`). The two that read the
/// store owe the linked region's own name at the after-link phase and a miss
/// at the other two.
fn check_lookup_reply(label: &str, reply: &[u8], name: &str, found: bool) -> Result<(), String> {
    let text = std::str::from_utf8(reply).map_err(|_| format!("the {label} reply is not utf-8"))?;
    if found {
        let wanted = format!("<regionName>{name}</regionName>");
        if text.contains(&wanted) && !text.contains(REPLY_NULL_MARK) {
            return Ok(());
        }
        return Err(format!(
            "the {label} reply does not name the linked region: \
             expected {wanted:?} and no {REPLY_NULL_MARK:?} in {text:?}"
        ));
    }
    if text.contains(REPLY_NULL_MARK) {
        return Ok(());
    }
    Err(format!(
        "the {label} reply is not the miss: expected {REPLY_NULL_MARK:?} in {text:?}"
    ))
}

/// `^[0-9a-f]{8}-[0-9a-f]{4}-`, the shape `DUMP_SQL`'s two `REGEXP` clauses
/// carry and the one that tells a UUID apart from a handle.
fn uuid_shape(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 14
        && bytes[..8].iter().all(|byte| byte.is_ascii_hexdigit())
        && bytes[8] == b'-'
        && bytes[9..13].iter().all(|byte| byte.is_ascii_hexdigit())
        && bytes[13] == b'-'
}

/// `regionMapTexture`'s class, as `DUMP_SQL`'s `CASE` spells it: the sentinel
/// and the zero UUID are behaviors and stay named, every other UUID folds to
/// `random-uuid`, and anything else stays as written.
fn map_texture_class(value: &str) -> &'static str {
    if value == UUID_MAP_SENTINEL {
        "sentinel"
    } else if value == UUID_ZERO {
        "zero"
    } else if uuid_shape(value) {
        "random-uuid"
    } else {
        ""
    }
}

/// `regionSecret`'s class, as `DUMP_SQL`'s `CASE` spells it: the zero UUID to
/// `zero`, a decimal run stays as written — a hyperlink row's secret is the
/// remote region's handle as text (`HypergridLinker.cs` 234, 410) and
/// reproduces — and a UUID shape folds to `random-uuid`.
fn secret_class(value: &str) -> &'static str {
    if value == UUID_ZERO {
        "zero"
    } else if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
        ""
    } else if uuid_shape(value) {
        "random-uuid"
    } else {
        ""
    }
}

/// Replace one element's content with its value's class, where the class is
/// non-empty. The two cells `DUMP_SQL` folds in SQL, folded here in the reply
/// document instead, so a reply and a dump of the same row carry the same
/// folded value and the recording's two halves can be read against each
/// other. Every other byte of the pin's document is left as `ServerUtils`
/// wrote it: no re-serialization, the rule [`sort_struct_members`] carries.
fn fold_reply_values(text: &str) -> String {
    let mut out = text.to_owned();
    for (tag, class) in [
        (
            "regionMapTexture",
            map_texture_class as fn(&str) -> &'static str,
        ),
        ("regionSecret", secret_class),
    ] {
        fold_element(&mut out, tag, class);
    }
    out
}

/// Rewrite the content of every `<tag>…</tag>` in `text`, in place, with
/// `class(value)` where that is non-empty. The scan resumes past each element
/// it *examines* — past the rewritten content when a class replaced it, and
/// past the element as it stands when none did — so a value that folds to
/// itself cannot loop, and the next slice never starts inside an element's own
/// content, where a value wider than the tag would put it on a continuation
/// byte and [`str`] indexing would panic on the reply's external bytes.
fn fold_element(text: &mut String, tag: &str, class: fn(&str) -> &'static str) {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut from = 0;
    while let Some(relative) = text[from..].find(&open) {
        let start = from + relative;
        let inner = start + open.len();
        let Some(offset) = text[inner..].find(&close) else {
            break;
        };
        let end = inner + offset;
        let folded = class(&text[inner..end]);
        if folded.is_empty() {
            // Nothing was replaced, so the element still stands as the pin
            // wrote it and the resume point is past the `close` tag just
            // examined. `inner + close.len()` is not that point: for a content
            // wider than the tag it lands inside the content, at a byte offset
            // taken from the tag's own length and not from the value's.
            from = end + close.len();
        } else {
            text.replace_range(inner..end, folded);
            from = inner + folded.len() + close.len();
        }
    }
}

/// The lines `show hyperlinks` prints over `rows`, as `HandleShow` spells
/// them. Each row is `(name, posX, posY, regionUuid)` with the coordinates
/// the store holds in world metres and the UUID the link wrote; the location
/// cell is `"{posX},{posY} ({regionX},{regionY})"` left-aligned in
/// [`SHOW_LOCATION_WIDTH`] columns, with the region coordinates
/// `Util.WorldToRegionLoc` divides out.
fn show_hyperlinks_lines(rows: &[(String, u32, u32, String)]) -> Vec<String> {
    if rows.is_empty() {
        return vec![SHOW_NO_HYPERLINKS.to_owned()];
    }
    let mut lines = vec![
        SHOW_LINE_NAME.to_owned(),
        SHOW_LINE_LOCATION.to_owned(),
        "-".repeat(SHOW_RULE_DASHES),
    ];
    for (name, x, y, uuid) in rows {
        // `"{0},{1} ({2},{3})"` at 538: no separator inside the parentheses,
        // which is the one byte of this line `the_show_table_is_the_table_the_oracle_captured`
        // catches and a live run cannot tell you.
        let location = format!("{x},{y} ({},{})", x / REGION_SIZE, y / REGION_SIZE);
        let width = SHOW_LOCATION_WIDTH;
        lines.push(name.clone());
        lines.push(format!("{location:<width$} {uuid}"));
    }
    lines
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

/// One console operation whose fixture field is a single expected output
/// line: the command on the grid's Robust console and the wait for its output,
/// with the lines the command printed dropped.
///
/// A one-line answer has no order to witness, so nothing is lost by dropping
/// them here; [`console_command`] is the form that carries them, and
/// `show hyperlinks` — the run's one table — is the only operation that
/// records what the command printed rather than what the run asked for.
#[cfg(target_os = "linux")]
fn console_op(
    robust: &mut super::Proc,
    command: &str,
    expects: &[&str],
    band: Band,
    passwords: &[String],
) -> Result<(), String> {
    console_command(robust, command, expects, band, passwords).map(|_| ())
}

/// One console operation: the command on the grid's Robust console, and the
/// wait for its output in the log bytes the command wrote, answered with the
/// lines the command printed.
///
/// This is the shell around [`console_operation`], which is the operation
/// itself and where the write, the wait, the band assertions and the capture
/// live. The split exists so that a test can drive the production operation
/// over a console of its own: everything this takes from `robust` is a field
/// read, and the log path is copied out so the child can be borrowed beside it.
#[cfg(target_os = "linux")]
fn console_command(
    robust: &mut super::Proc,
    command: &str,
    expects: &[&str],
    band: Band,
    passwords: &[String],
) -> Result<Vec<String>, String> {
    let stdin = robust
        .stdin
        .as_mut()
        .ok_or("a pair grid's Robust was started without a console")?;
    let log = robust.log.clone();
    let child = &mut robust.child;
    console_operation(
        stdin,
        &log,
        command,
        expects,
        band,
        passwords,
        &mut || match child.try_wait() {
            Ok(None) => Ok(true),
            Ok(Some(_)) => Ok(false),
            Err(error) => Err(format!("could not wait for the process: {error}")),
        },
    )
}

/// How long one console operation waits for its whole answer: every expected
/// string arrived *and* the console came back for the next command.
///
/// The existing 60 s deadline, now named. It covers both conditions rather than
/// one, because a grid that answers and then hangs before re-prompting is a
/// grid whose answer cannot be trusted either, and the wait has to end the same
/// way whether the console never heard the command or heard it and stopped.
#[cfg(target_os = "linux")]
const CONSOLE_ANSWER_DEADLINE: Duration = Duration::from_secs(60);

/// The log's current length, `0` where it cannot be read: a figure the
/// refusals quote beside the offset they started from, and a refusal is worth
/// more than the length it cannot give.
#[cfg(target_os = "linux")]
fn log_len(log: &Path) -> u64 {
    std::fs::metadata(log).map(|meta| meta.len()).unwrap_or(0)
}

/// The byte offset just past the last of the strings the operation waits for,
/// or `None` while any of them is still missing from `fresh`.
///
/// Each string is sought from the end, so an expected line the console wrote
/// twice anchors the boundary past both and not past the first: the prompt the
/// console writes before it reads is itself part of a line carrying the first
/// output, and a boundary taken past that first occurrence would put the
/// console's *next* prompt before the boundary and read the opening one as the
/// closing one. The result is the answer's own end as far as the wait can see
/// it, and [`answer_complete`] looks for the prompt after it.
#[cfg(target_os = "linux")]
fn answer_end(fresh: &str, expects: &[&str]) -> Option<usize> {
    let mut end = None;
    for expect in expects {
        let start = fresh.rfind(expect)?;
        let candidate = start + expect.len();
        end = Some(match end {
            Some(best) if best > candidate => best,
            _ => candidate,
        });
    }
    end
}

/// Whether the console has come back for the next command: [`CONSOLE_PROMPT`]
/// written at or after `from`, the offset [`answer_end`] put the answer's last
/// expected string past.
///
/// The prompt is the pin's own completion signal and not a guess at
/// quiescence. Its runner loop calls `Prompt()` (`GridConsoleRunnerService.cs`
/// 100-105 at Pin10 `7dbaf74dd6`), `Prompt()` writes the prompt and blocks on
/// `ReadLine` (`CommandConsole.cs` 761-767), and `ReadLine` writes it with
/// `Console.Write` before `Console.ReadLine` and runs the command inside
/// `Commands.Resolve`, which invokes each handler (775-797, 476-496). So the
/// prompt is written once before the command runs and once after its last byte,
/// and the second means the handler returned. A wait on silence instead would
/// need a figure of its own, bounded and reported, to decide how long quiet
/// lasts before an answer counts as finished.
#[cfg(target_os = "linux")]
fn answer_complete(fresh: &str, from: usize) -> bool {
    fresh
        .get(from..)
        .is_some_and(|rest| rest.contains(CONSOLE_PROMPT))
}

/// The operation itself: the command written to the console, the wait for its
/// whole answer, and the answer's lines.
///
/// Two conditions decide when the command has finished, and both must hold.
///
/// * Every string in `expects` appears in the log bytes the command wrote — a
///   link answers one line, while `show hyperlinks` answers a table and the run
///   records each of its lines, so each is waited for and each is witnessed.
/// * The console wrote its prompt again after the last of them.
///
/// The first is what the command said and the second is that it is finished
/// saying it, and the pin's console makes the second observable — see
/// [`answer_complete`] for the three call sites that say why the prompt is a
/// completion boundary and not a coincidence.
///
/// Without the second condition the wait decides only when the command has
/// *answered*, and an answer is not the end of an output. A console that printed
/// one further row after the line being waited for would satisfy the first
/// condition, the read would return at that instant, and the row would be in
/// the completed log and not in the capture: the false pass
/// [Q906](../../docs/found/Q906.md)'s review drove, where the recorded table
/// held `No hyperlinks` alone and the ordered comparison accepted it. The rows
/// are not hypothetical. `HandleShow` prints its table across separate `Output`
/// calls, the two headers at `HypergridLinker.cs` 530-531 and each row inside
/// the loop at 536, and the console logger writes to the same console, so a line
/// can land after the last one the run asked for at any point before the prompt.
/// `a_delayed_extra_row_fails_the_recorded_table` drives that shape and
/// `a_complete_table_records_line_for_line` drives the table a correct grid
/// writes.
///
/// The band is measured on the pass where the first condition holds and not on
/// the boundary: a caller-timeout operation that answers fast did not hit the
/// timeout even if its console is slow to re-prompt, and an immediate one that
/// takes seconds hit something it should have regardless of what followed.
///
/// The first condition is a test that every expected string occurs *somewhere*
/// in the bytes. It cannot see the order the lines came in, so the answer to a
/// table is the lines themselves in the order the console wrote them, normalized
/// by [`console_output_lines`] and left to the caller to compare against what it
/// asked for. A grid that printed the table's two headers the other way round
/// satisfies both conditions and answers a different question.
///
/// `alive` is the caller's own question about the process it owns, asked on
/// every pass so a grid that dies mid-answer refuses instead of waiting out the
/// deadline; `Ok(false)` is "it has exited". A refusal names that process as
/// the pair grid's Robust, which is true of both callers and is not a general
/// claim about the argument.
#[cfg(target_os = "linux")]
fn console_operation(
    stdin: &mut dyn std::io::Write,
    log: &Path,
    command: &str,
    expects: &[&str],
    band: Band,
    passwords: &[String],
    alive: &mut dyn FnMut() -> Result<bool, String>,
) -> Result<Vec<String>, String> {
    let Some(&first) = expects.first() else {
        return Err(format!(
            "the console operation {command:?} waits for no output"
        ));
    };
    let line = format!("{command}\n");
    // The offset is taken before the command is written and is where the
    // answer starts: a log read after the write would carry the console's own
    // bytes as if the command had printed them.
    let offset = log_len(log);
    stdin
        .write_all(line.as_bytes())
        .and_then(|()| stdin.flush())
        .map_err(|error| format!("could not write the console command: {error}"))?;
    let cap = super::grid_hg::HG_LOG_BYTES;
    let started = Instant::now();
    // The pass on which every expected string arrived, the byte offset just
    // past the last of them, and the boundary's own wait. The offset is the
    // answer's end as far as the wait can see it and the boundary is looked for
    // after it: a prompt written before it is the console opening its `ReadLine`
    // for this very command and not coming back for the next.
    let mut answered: Option<(Duration, usize)> = None;
    loop {
        if !alive()? {
            let length = log_len(log);
            return Err(match answered {
                // Answered and then gone: the answer is in the log and the
                // capture would be whatever the read happened to see, so the
                // refusal says which of the two it is reporting on.
                Some((elapsed, _)) => format!(
                    "the console exited after answering {first:?} in {:.1}s and before writing the \
                     next prompt, so its answer may not be complete — the log holds {length} bytes\n{}",
                    elapsed.as_secs_f64(),
                    super::tail(log, passwords)
                ),
                None => format!(
                    "the Robust exited while waiting for {first:?}\n{}",
                    super::tail(log, passwords)
                ),
            });
        }
        let fresh = log_since(log, offset, cap)?;
        if answered.is_none()
            && let Some(end) = answer_end(&fresh, expects)
        {
            let elapsed = started.elapsed();
            let secs = elapsed.as_secs_f64();
            match band {
                Band::Immediate if elapsed >= Duration::from_secs(5) => {
                    return Err(format!(
                        "the console answered {first:?} after {secs:.1}s — outside the immediate band (under 5 s)\n{}",
                        super::tail(log, passwords)
                    ));
                }
                Band::CallerTimeout if elapsed < Duration::from_secs(9) => {
                    return Err(format!(
                        "the console answered {first:?} after {secs:.1}s — the connector's ten-second caller timeout did not elapse\n{}",
                        super::tail(log, passwords)
                    ));
                }
                _ => answered = Some((elapsed, end)),
            }
        }
        if let Some((_, end)) = answered {
            // The bytes are the command's answer in the order it gave them, and
            // they are read here rather than after the boundary so that the
            // capture and the wait see one read of one set of bytes.
            if answer_complete(&fresh, end) {
                return Ok(console_output_lines(&fresh));
            }
        }
        if started.elapsed() >= CONSOLE_ANSWER_DEADLINE {
            // Which line never arrived, and where the read started. A wait
            // that names only its first string sends the reader to the wrong
            // half of a table, and an offset past the output reads as a
            // command the console never answered.
            let missing: Vec<&str> = expects
                .iter()
                .copied()
                .filter(|expect| !fresh.contains(expect))
                .collect();
            let length = log_len(log);
            let waited = CONSOLE_ANSWER_DEADLINE.as_secs();
            return Err(match (answered, missing.is_empty()) {
                // Answered and still no prompt: the deadline is the boundary's
                // and not the answer's, and saying so is the whole difference
                // between this and a grid that never heard the command.
                (Some((elapsed, _)), true) => format!(
                    "timed out after {waited} s: the console answered {first:?} after \
                     {:.1}s and has not written the next prompt, so its answer may not be \
                     complete — the log went from {offset} to {length} bytes\n{}",
                    elapsed.as_secs_f64(),
                    super::tail(log, passwords)
                ),
                _ => format!(
                    "timed out after {waited} s waiting for {first:?}: the log went from {offset} \
                     to {length} bytes and {} of the {} lines are still missing — {missing:?}\n{}",
                    missing.len(),
                    expects.len(),
                    super::tail(log, passwords)
                ),
            });
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The lines one console command wrote, in the order the console wrote them:
/// the fresh log bytes the wait read, normalized three ways and nothing else.
///
/// * The console's prompt is stripped, however many times it repeats at the
///   front of a line. [`CONSOLE_PROMPT`] is written open and the command's
///   first output continues it, and a logger record written in between leaves
///   the prompt and the record on one line, so one line can carry two prompts
///   — `GridServer> # GridServer> # …`, which the run's own log carries.
/// * A logger record is dropped, because it is the grid's logging and not the
///   command's answer, and it can land between two of the command's own lines
///   for the same reason: the prompt is open when the logger writes.
/// * Empty lines at the end are dropped, because `HandleShow`'s row format
///   ends with a newline (`HypergridLinker.cs` 536) and `Output`'s own
///   line break then leaves one empty line after the last row, which is not a
///   row of the table. The replay reads a header of three and one row of two,
///   so a sixth empty line is not a table it can read either. It used to be
///   dropped for a second reason as well: that it was the one part of the
///   answer still in flight when the wait returned on the last row's text
///   alone, so keeping it would make the capture depend on which side of those
///   microseconds the read landed. The wait now returns at the console's next
///   prompt ([`console_operation`]), which is past that line break, and the
///   reason that remains is the one that holds.
///
/// Every other byte of a line stays as the console wrote it, spaces included:
/// the location cell's padding to [`SHOW_LOCATION_WIDTH`] columns is part of
/// the table, and the comparison is on the whole line. Nothing else is
/// guessed at — a logger record carrying an exception writes its stack trace
/// on lines of its own after the record, and those would land in the capture
/// and fail the comparison rather than be dropped in silence.
#[cfg(any(target_os = "linux", test))]
fn console_output_lines(fresh: &str) -> Vec<String> {
    let mut lines: Vec<String> = fresh
        .split('\n')
        .map(strip_console_prompt)
        .filter(|line| !is_log_record(line))
        .map(|line| (*line).to_owned())
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// [`CONSOLE_PROMPT`] removed from the front of `line`, as many times as it
/// repeats there. A prefix strip, so a line that does not start with the
/// prompt comes back whole.
#[cfg(any(target_os = "linux", test))]
fn strip_console_prompt(line: &str) -> &str {
    let mut rest = line;
    while let Some(stripped) = rest.strip_prefix(CONSOLE_PROMPT) {
        rest = stripped;
    }
    rest
}

/// Whether `line` is a record the console logger wrote rather than a line the
/// command printed: the pin's own shape, `yyyy-MM-dd HH:mm:ss,fff`, a space,
/// one of the six [`LOG_LEVELS`] in its five columns and the space the format
/// writes after them (`OpenSimConsoleLoggerProvider.cs` 197-198).
///
/// The space at byte 29 is the format's own separator between the level field
/// and the message, and requiring it keeps a line whose level field runs into
/// its message from being read as a record. Thirty bytes at least, because the
/// stamp, the space after it, the five level columns and that separator are
/// exactly that long.
///
/// Read as bytes and never as a `str` slice: the five level columns are the
/// one part of the shape not yet checked as ASCII when they are taken, and a
/// multi-byte character inside them would panic a slice.
#[cfg(any(target_os = "linux", test))]
fn is_log_record(line: &str) -> bool {
    /// The stamp's seventeen digits and its six fixed separators, as offsets
    /// into `yyyy-MM-dd HH:mm:ss,fff`.
    const DIGITS: [usize; 17] = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22];
    const SEPARATORS: [(usize, u8); 6] = [
        (4, b'-'),
        (7, b'-'),
        (10, b' '),
        (13, b':'),
        (16, b':'),
        (19, b','),
    ];
    let bytes = line.as_bytes();
    if bytes.len() < 30 {
        return false;
    }
    if !DIGITS.iter().all(|&index| bytes[index].is_ascii_digit()) {
        return false;
    }
    if !SEPARATORS
        .iter()
        .all(|(index, byte)| bytes[*index] == *byte)
    {
        return false;
    }
    if bytes[23] != b' ' || bytes[29] != b' ' {
        return false;
    }
    let level = &bytes[24..29];
    LOG_LEVELS.iter().any(|label| label.as_bytes() == level)
}

/// The captured table against the table the run asked for, line for line and
/// in order.
///
/// This is the comparison the wait cannot be. `console_command`'s wait asks
/// whether every asked-for string occurs *somewhere* in the bytes the command
/// wrote, and a table whose two headers came out the other way round answers
/// yes while printing `HandleShow`'s lines in an order the pin never prints —
/// the location header labelled over the names, the names over the locations.
/// Waiting for the console's next prompt does not make this redundant either:
/// that boundary decides when the output ended and not what order it came in,
/// so a table printed backwards is complete by the time the capture is taken
/// and wrong in every line of it.
///
/// Nothing about the two sides' lengths is assumed, so a swap, a dropped line,
/// a repeated one and a changed cell all refuse here, and the refusal names the
/// first line that differs and shows both tables. Its first clause says which
/// of the two failures it is: the swap a live run produced read
/// "printed 5 line(s) and not the 5 the run asked for", which a reader takes for
/// a count difference and is not one, so equal counts now say the counts agree
/// and the lines do not. A row the grid wrote after the last line the run asked
/// for refuses on the count and is carried in the numbered lines, which is the
/// difference between the table and the first lines of one.
#[cfg(any(target_os = "linux", test))]
fn require_table_lines(phase: &str, want: &[String], got: &[String]) -> Result<(), String> {
    if want == got {
        return Ok(());
    }
    let first = want
        .iter()
        .zip(got.iter())
        .position(|(want, got)| want != got)
        .unwrap_or_else(|| want.len().min(got.len()));
    let shown = |lines: &[String], index: usize| match lines.get(index) {
        Some(line) => format!("{line:?}"),
        None => "<no line at all>".to_owned(),
    };
    let counts = if got.len() == want.len() {
        format!(
            "the same {} line(s) as the run asked for, and not those lines",
            got.len()
        )
    } else {
        format!(
            "{} line(s) and not the {} the run asked for",
            got.len(),
            want.len()
        )
    };
    Err(format!(
        "the linking grid's `show hyperlinks` {phase} printed {counts}; the first difference is \
         line {}: printed {}, asked for {}\n\
         the table the command printed:\n{}\n\
         the table the run asked for:\n{}\n\
         the wait cannot see this: it asks whether each asked-for line occurs somewhere in the \
         bytes the command wrote, and two lines the other way round satisfy it",
        first + 1,
        shown(got, first),
        shown(want, first),
        numbered_lines(got),
        numbered_lines(want),
    ))
}

/// The lines as `  1: "…"` rows, so a refusal carries the whole table and not
/// only the place its first difference starts.
#[cfg(any(target_os = "linux", test))]
fn numbered_lines(lines: &[String]) -> String {
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| format!("  {}: {line:?}", index + 1))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One phase of the linking grid's story (Q906): the three region lookups
/// over the grid's private port and the console table beside them, recorded
/// together because the row's proof is that they move together — a link the
/// lookups cannot find is not a link, and a table that still shows it after
/// `unlink-region` is not a removal.
///
/// `show` is the table the run expects and waits for, line by line: each line
/// is a single line of the log, so the wait is a substring test on the bytes
/// the command wrote and never a test on a line the run cannot see the whole
/// of.
///
/// What is recorded is not `show` but what the command printed, and the wait
/// now refuses to return before the console writes its next prompt
/// ([`console_operation`]), so what is printed is the command's whole output
/// and not a prefix of it: a row the grid wrote after the last expected line is
/// in the capture and the comparison refuses it.
///
/// The wait says only that each expected line arrived somewhere in the bytes
/// the command wrote, so it passes on a table whose lines came out in an order
/// the pin never prints — the two headers the other way round label every
/// location a name and answer the substring test. [`require_table_lines`] compares the
/// captured lines against `show` in order and refuses on any difference, and
/// only the captured lines, tokenized for the assigned port, are stored: the
/// replay at `crates/ferroan-services/src/grid/hypergrid_linker/tests.rs`
/// compares against what the grid actually wrote.
///
/// `found` is what the phase owes the two lookups that read the store: true at
/// the after-link phase and false at the other two. Every reply is measured
/// against it by [`check_lookup_reply`] before it is recorded, so a run whose
/// grid stopped answering the three questions fails instead of writing a
/// fixture of nulls.
#[allow(clippy::too_many_arguments)]
#[cfg(target_os = "linux")]
fn record_hyperlink_phase(
    robust: &mut super::Proc,
    phase: &str,
    found: bool,
    private: u16,
    name: &str,
    show: &[String],
    ports: &Ports,
    passwords: &[String],
) -> Result<Value, String> {
    let bodies = [
        (
            "the linked region by name",
            region_by_name_call(name)?,
            false,
        ),
        (
            "the linked region by position",
            region_by_position_call(LINK_WORLD_X, LINK_WORLD_Y),
            found,
        ),
        (
            "the linked region by range",
            region_range_call(LINK_WORLD_X, LINK_CELL_X_MAX, LINK_WORLD_Y, LINK_CELL_Y_MAX),
            found,
        ),
    ];
    let mut lookups = Vec::with_capacity(bodies.len());
    for (label, body, owes) in &bodies {
        let reply = probe_grid(private, label, body)?;
        check_lookup_reply(label, &reply.body, name, *owes)?;
        lookups.push(grid_step(label, body, &reply, ports)?);
    }
    println!("live: {phase}: the three region lookups answered on 127.0.0.1:{private}");
    let expects: Vec<&str> = show.iter().map(String::as_str).collect();
    let captured = console_command(
        robust,
        "show hyperlinks",
        &expects,
        Band::Immediate,
        passwords,
    )?;
    // Ordered, line for line, against what the run asked for: the wait above
    // only says every expected line arrived somewhere in the bytes the command
    // wrote.
    require_table_lines(phase, show, &captured)?;
    println!("live: {phase}: the console table read");
    Ok(obj(vec![
        ("phase", json!(phase)),
        ("lookups", Value::Array(lookups)),
        (
            "show",
            obj(vec![
                ("command", json!(ports.tokenize("show hyperlinks"))),
                ("band", json!(Band::Immediate.word())),
                (
                    "lines",
                    Value::Array(
                        captured
                            .iter()
                            .map(|line| json!(ports.tokenize(line)))
                            .collect(),
                    ),
                ),
            ]),
        ),
    ]))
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
///
/// `hyperlink` is the linking grid's own section (Q906): the three phases of
/// lookups and console tables, the `unlink-region` step and the store dump
/// after it. A grid that does not unlink carries `None` and the field is
/// absent rather than null, so grid b's entry keeps the eleven keys it has
/// had since Q37a1b and the cross comparison's "no difference" claim about
/// grid b stays a claim about grid b.
#[allow(clippy::too_many_arguments)]
fn grid_entry(
    side: &str,
    grid: &super::grid_hg::HgGrid,
    public_token: u16,
    steps: Vec<Value>,
    gatekeeper: Vec<Value>,
    console: Vec<Value>,
    regions: String,
    hyperlink: Option<Value>,
) -> Value {
    let mut pairs = vec![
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
    ];
    if let Some(hyperlink) = hyperlink {
        pairs.push(("hyperlink", hyperlink));
    }
    obj(pairs)
}

/// The whole fixture value. The port table is the fixed token table, not
/// the run's ports: the tokens are what the recorded text names.
///
/// `trees` carries the two revisions the grids ran from (Q37a1c). `None` is
/// the pair run, whose both grids are the pin and whose committed fixture
/// therefore carries no `trees` field: this change does not rewrite another
/// item's fixture. The cross run passes both, so its own file says which tree
/// produced which grid.
///
/// `hyperlink_a` is grid a's Q906 section, and it rides in both forms: the
/// cross run's grid a is the pin's tree, so its section must answer what the
/// pair run recorded for the same grid, and [`compare_cross`] compares the
/// whole fixture rather than grid b alone.
#[allow(clippy::too_many_arguments)]
fn fixture_value(
    grid_a: &super::grid_hg::HgGrid,
    steps_a: Vec<Value>,
    gatekeeper_a: Vec<Value>,
    console_a: Vec<Value>,
    regions_a: String,
    hyperlink_a: Option<Value>,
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
            hyperlink_a,
        ),
        grid_entry(
            "b",
            grid_b,
            TOKEN_B_PUBLIC,
            steps_b,
            gatekeeper_b,
            console_b,
            regions_b,
            None,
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

    // The linking grid's story in three phases (Q906): the three region
    // lookups a viewer's map and a teleport ask, and the console table beside
    // them, before the link, after it and after `unlink-region`. Grid a is
    // the grid that links and the grid that unlinks; grid b's store is dumped
    // beside grid a's and carries no phase of its own.
    //
    // The first phase runs ahead of the three console failures below, which
    // write no row, so it reads the one-row store: grid a's own region and no
    // hyperlink. The `regions` dump further down is taken after the successful
    // link and holds that row plus the row the link wrote, so the two
    // witnesses are of two different stores and the fixture carries both.
    //
    // The phases ride in their own fixture field and not in `steps`, so the
    // ten route steps and four XML-RPC calls
    // `crates/ferroan-robust/tests/hg_baseline.rs` replays keep their count
    // and their bytes, and `console` keeps the five link operations alone so
    // the readers that index it keep their rows.
    //
    // The name asked for is the URI form the store will hold — the remote
    // region's public address and its name, the shape `HypergridLinker.cs`
    // 397-401 writes and the dump's `regionName` cell carries — because that
    // is what a map of the linked region hands back. The plain name would
    // ask a different question: `GetRegionByName` parses it into a
    // host-less URI, takes the local branch and `GetSpecific`es the plain
    // name against a row stored under the URI form (`GridService.cs`
    // 527-563), which misses for a reason the URI form does not have.
    let stored_link_name = format!(
        "http://127.0.0.1:{}/ {}",
        ports.b_public, grid_b.region_name
    );
    let no_link = show_hyperlinks_lines(&[]);
    let phase_before = record_hyperlink_phase(
        guard_a
            .robust
            .as_mut()
            .ok_or("pair grid a's Robust is gone")?,
        "before the link",
        // No row exists yet, so both store readers owe a miss.
        false,
        ports.a_private,
        &stored_link_name,
        &no_link,
        ports,
        &passwords,
    )?;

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
        &[OUTPUT_REMOTE_NOT_FOUND],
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
        &[OUTPUT_ERROR_CONTACTING],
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
        &[OUTPUT_ERROR_CONTACTING],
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
        &[OUTPUT_LINKED],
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

    // The table after the link. The row it must print is spelled from the
    // constants the link was asked with and the partner's own UUID, so a link
    // that stored another region, another coordinate or no row at all fails
    // the wait instead of recording a table nobody asked for.
    let linked = show_hyperlinks_lines(&[(
        stored_link_name.clone(),
        LINK_WORLD_X,
        LINK_WORLD_Y,
        PARTNER_REGION_UUID.to_owned(),
    )]);
    let phase_linked = record_hyperlink_phase(
        guard_a
            .robust
            .as_mut()
            .ok_or("pair grid a's Robust is gone")?,
        "after the link",
        // The row the success link wrote: both store readers owe its name.
        true,
        ports.a_private,
        &stored_link_name,
        &linked,
        ports,
        &passwords,
    )?;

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
        &[OUTPUT_LINKED],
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

    // The unlink and the store after it (Q906). Both dumps above are taken
    // before it, so `regions` keeps the two rows the readers committed with
    // Q37a1b and Q37a2b expect, and the dump below is the same store after
    // `unlink-region` has run.
    //
    // The name unlinked is the URI form the store holds and not the remote
    // region's plain name: `TryUnlinkRegion` LIKE-searches `regionName` with
    // no wildcards (`HypergridLinker.cs` 418-445 over `MySQLRegionData.cs`
    // 63-82), so a plain name matches nothing and the command answers its
    // not-found line instead. The pin's arm joins the command's parameters
    // with single spaces (677-689), so the quotes are for the reader and not
    // for the parser.
    let unlink_command = format!("unlink-region {stored_link_name:?}");
    let unlink_output = format!("{OUTPUT_UNLINKED}{stored_link_name}");
    console_op(
        guard_a
            .robust
            .as_mut()
            .ok_or("pair grid a's Robust is gone")?,
        &unlink_command,
        &[&unlink_output],
        Band::Immediate,
        &passwords,
    )?;
    let phase_unlinked = record_hyperlink_phase(
        guard_a
            .robust
            .as_mut()
            .ok_or("pair grid a's Robust is gone")?,
        "after the unlink",
        // The row is gone: both store readers owe a miss again, and this is
        // the phase that tells a removal from a link that never landed.
        false,
        ports.a_private,
        &stored_link_name,
        &no_link,
        ports,
        &passwords,
    )?;
    let dump_a_after = ports.tokenize(&dump_regions(db_a)?);
    // What the store must be left holding: the row it held before the link,
    // found by its own UUID rather than by its position, so the check reads
    // as "the hyperlink row is gone and nothing else moved" whichever order
    // the dump's `ORDER BY uuid` puts the two in.
    let kept = dump_a
        .lines()
        .find(|line| line.starts_with(grid_a.region_uuid))
        .ok_or_else(|| {
            format!(
                "the pair grid a region store holds no row for its own region {}\n{dump_a}",
                grid_a.region_uuid
            )
        })?;
    if dump_a_after != kept {
        return Err(format!(
            "the pair grid a region store after the unlink holds\n{dump_a_after}\nand not the row it held before the link\n{kept}"
        ));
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
    let lookup_count = 3 * 3;
    let hyperlink_a = obj(vec![
        (
            "phases",
            Value::Array(vec![phase_before, phase_linked, phase_unlinked]),
        ),
        (
            "unlink",
            console_step(
                "unlink the partner's region",
                &unlink_command,
                &unlink_output,
                Band::Immediate,
                ports,
            ),
        ),
        ("regionsAfterUnlink", json!(dump_a_after)),
    ]);
    let form = legs.form;
    let file = legs.file;
    let revision = legs.b_revision.clone();
    let value = fixture_value(
        &grid_a,
        steps_a,
        gatekeeper_a,
        console_a,
        dump_a,
        Some(hyperlink_a),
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
            "{form}: wrote {FIXTURE_DIR}/{file} ({step_count} recorded steps, {console_count} console operations, {lookup_count} region lookups over 3 phases and 3 region dumps{at})\n\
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
                "no difference between grid b built from the NGC 1.2 tree {revision} and the Pin10-to-Pin10 baseline ({step_count} recorded steps, {console_count} console operations, {lookup_count} region lookups over 3 phases and 3 region dumps)"
            )
        } else {
            format!(
                "match ({step_count} recorded steps, {console_count} console operations, {lookup_count} region lookups over 3 phases and 3 region dumps against the committed fixture at {PIN})"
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
            None,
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
            None,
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
            None,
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
            None,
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
            None,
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

    /// The phase check, both directions and both ways round. A recording that
    /// wrote a miss where the link must show would stay green and bake the
    /// miss into the fixture as the row's witness, so the check is pinned here
    /// rather than left to a live grid to disagree with.
    #[test]
    fn the_phase_check_refuses_a_miss_where_the_link_must_show() {
        let name = "http://127.0.0.1:9013/ Ferroan HG Partner";
        let miss =
            format!("<?xml version=\"1.0\"?><ServerResponse>{REPLY_NULL_MARK}</ServerResponse>");
        let found = format!(
            "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\">\
             <uuid>b7d4e2f9-5c18-4a63-9e07-2f8b1d64a3c5</uuid>\
             <regionName>{name}</regionName></result></ServerResponse>"
        );
        // Where a row is owed, the miss is a refusal, and so is a row that
        // names some other region: the check asks for this link's name.
        assert!(check_lookup_reply("by position", miss.as_bytes(), name, true).is_err());
        assert!(check_lookup_reply("by position", found.as_bytes(), name, true).is_ok());
        let other = found.replace(name, "http://127.0.0.1:9014/ Somebody Else");
        assert!(check_lookup_reply("by range", other.as_bytes(), name, true).is_err());
        // Where a miss is owed, the miss is the answer and a found row is not.
        assert!(check_lookup_reply("by name", miss.as_bytes(), name, false).is_ok());
        assert!(check_lookup_reply("by name", found.as_bytes(), name, false).is_err());
        // A reply that is not utf-8 is refused rather than compared as bytes.
        assert!(check_lookup_reply("by position", &[0xff, 0xfe], name, false).is_err());
    }

    /// The three lookup bodies, the shape `GridServerPostHandler` parses: one
    /// `METHOD`, the zero scope and the method's own fields
    /// (`GridServerPostHandler.cs` 290-345, 414-450).
    #[test]
    fn the_three_lookup_bodies_are_the_pins_shapes() {
        let name = "http://127.0.0.1:9013/ Ferroan HG Partner";
        assert_eq!(
            region_by_name_call(name).expect("a name this recorder sends"),
            "METHOD=get_region_by_name&SCOPEID=00000000-0000-0000-0000-000000000000\
             &NAME=http://127.0.0.1:9013/ Ferroan HG Partner"
        );
        assert_eq!(
            region_by_position_call(LINK_WORLD_X, LINK_WORLD_Y),
            "METHOD=get_region_by_position&SCOPEID=00000000-0000-0000-0000-000000000000\
             &X=256000&Y=256000"
        );
        assert_eq!(
            region_range_call(LINK_WORLD_X, LINK_CELL_X_MAX, LINK_WORLD_Y, LINK_CELL_Y_MAX),
            "METHOD=get_region_range&SCOPEID=00000000-0000-0000-0000-000000000000\
             &XMIN=256000&XMAX=256255&YMIN=256000&YMAX=256255"
        );
    }

    /// The range box covers the linked region's cell and no other region, so
    /// the answer holds one region at most and the pin's database order —
    /// `MySQLRegionData.Get`'s statement carries no `ORDER BY` — never decides
    /// which row the recording names first.
    #[test]
    fn the_range_box_covers_the_linked_cell_and_no_other_region() {
        // The link the console command asks for at region coordinates lands on
        // world coordinates, which is what the dump's `locX`/`locY` hold.
        assert_eq!((LINK_WORLD_X, LINK_WORLD_Y), (256000, 256000));
        // `GetRegionRange` snaps each edge by integer division (`GridService.cs`
        // 729-732), so all four edges become the cell's own base coordinate and
        // the box the store widens is `[255744, 256000]` on both axes.
        for edge in [LINK_WORLD_X, LINK_CELL_X_MAX] {
            assert_eq!(edge / REGION_SIZE * REGION_SIZE, LINK_WORLD_X);
        }
        for edge in [LINK_WORLD_Y, LINK_CELL_Y_MAX] {
            assert_eq!(edge / REGION_SIZE * REGION_SIZE, LINK_WORLD_Y);
        }
        // The store's filter (`MySQLRegionData.cs` 208-213) keeps a row when
        // `posX + sizeX > startX && posX <= endX` on both axes, and the edges it
        // compares against are the snapped ones above: `GetRegionRange` hands
        // `Get` `xmaxSnap`/`ymaxSnap` (`GridService.cs` 733), so `endX` and
        // `endY` are the cell's own base and not the last byte the wire carried.
        let keeps = |x: u32, y: u32| {
            x + REGION_SIZE > LINK_WORLD_X
                && x <= LINK_WORLD_X
                && y + REGION_SIZE > LINK_WORLD_Y
                && y <= LINK_WORLD_Y
        };
        assert!(
            keeps(LINK_WORLD_X, LINK_WORLD_Y),
            "the hyperlink row is kept"
        );
        // Grid a's own region sits at 1002,1000 and grid b's at 1004,1000, and
        // the box drops both on their X: both sit at the link's own Y, which
        // the Y axis keeps, so neither is dropped there.
        assert!(
            !keeps(1002 * 256, 1000 * 256),
            "grid a's own region is dropped"
        );
        assert!(
            !keeps(1004 * 256, 1000 * 256),
            "grid b's own region is dropped"
        );
        // The cell's base is the last coordinate kept and the next one refused,
        // on each axis. No region row sits at a coordinate the region grid does
        // not hold, so these two bind the model to the edge the store is given
        // and not to an answer the pin's database gives: a model written on the
        // raw edges would keep both and pass the three rows above unchanged.
        assert!(
            !keeps(LINK_WORLD_X + 1, LINK_WORLD_Y),
            "the snapped X edge, not the last byte the wire carried"
        );
        assert!(
            !keeps(LINK_WORLD_X, LINK_WORLD_Y + 1),
            "the snapped Y edge, not the last byte the wire carried"
        );
    }

    /// The name guard. `ParseQueryString` splits on `&` and then on `=` and
    /// URL-decodes both halves (`ServerUtils.cs` 293-320), so a name carrying
    /// any of the four is refused rather than sent as a second, different
    /// question; a name carrying none of them goes in raw, because
    /// `UrlDecode` leaves a space, a `:` and a `/` as written.
    #[test]
    fn the_name_guard_refuses_what_would_cut_a_query_string() {
        for refused in ["", "a&b", "a=b", "a%20b", "a+b", "a\nb", "a b\tc"] {
            assert!(
                region_by_name_call(refused).is_err(),
                "{refused:?} is refused"
            );
        }
        assert!(region_by_name_call("Ferroan HG Partner").is_ok());
        assert!(region_by_name_call("http://127.0.0.1:9013/ Ferroan HG Partner").is_ok());
    }

    /// The reply fold: the two cells `DUMP_SQL` folds, folded in the document
    /// instead, and the cells it must leave alone.
    #[test]
    fn the_reply_fold_folds_the_two_cells_the_dump_folds() {
        let reply = "<ServerResponse><result type=\"List\">\
            <uuid>dddddddd-dddd-4000-8000-000000000011</uuid>\
            <regionSecret>1103909674543104</regionSecret>\
            <regionMapTexture>00000000-0000-1111-9999-000000000013</regionMapTexture>\
            <parcelMapTexture>00000000-0000-0000-0000-000000000000</parcelMapTexture>\
            <serverHTTPPort>9013</serverHTTPPort>\
            </result></ServerResponse>";
        let folded = fold_reply_values(reply);
        // A hyperlink row's secret is the remote region's handle as text
        // (`HypergridLinker.cs` 234, 410) and reproduces, so it stays.
        assert!(folded.contains("<regionSecret>1103909674543104</regionSecret>"));
        // The sentinel names itself, as `DUMP_SQL`'s `CASE` does.
        assert!(folded.contains("<regionMapTexture>sentinel</regionMapTexture>"));
        // The zero UUID and the columns the fold does not name are untouched.
        assert!(
            folded.contains(
                "<parcelMapTexture>00000000-0000-0000-0000-000000000000</parcelMapTexture>"
            )
        );
        assert!(folded.contains("<serverHTTPPort>9013</serverHTTPPort>"));
        assert!(folded.contains("<uuid>dddddddd-dddd-4000-8000-000000000011</uuid>"));

        // A region's own random secret and a downloaded tile fold to the class.
        let own = reply
            .replace("1103909674543104", "2a8e5c93-6b14-4f7d-9c05-8e3b62a1f947")
            .replace(
                "00000000-0000-1111-9999-000000000013",
                "9f2c6a81-3d47-4e59-b862-1c7f0a95e2d4",
            );
        let folded = fold_reply_values(&own);
        assert!(folded.contains("<regionSecret>random-uuid</regionSecret>"));
        assert!(folded.contains("<regionMapTexture>random-uuid</regionMapTexture>"));

        // A body with neither element comes back as written, and a value in
        // neither class is left alone rather than folded to an empty cell.
        for plain in [
            "<ServerResponse><result>null</result></ServerResponse>",
            "<regionSecret>register-secret</regionSecret>",
            "<regionMapTexture>abc</regionMapTexture>",
            "<regionSecret></regionSecret>",
        ] {
            assert_eq!(fold_reply_values(plain), plain, "{plain:?} is left alone");
        }
    }

    /// The fold's resume point, on a value wider than the tag it closes.
    ///
    /// `fold_element` used to resume at `inner + close.len()` once a value no
    /// class had replaced, and for a content wider than the tag that offset is
    /// inside the content rather than past the element: on a multi-byte value
    /// it lands on a continuation byte, and the next `text[from..]` slice
    /// panicked on the reply's own bytes. The reply is external input —
    /// [`super::grid_step`] folds whatever the grid answered — so the scan has
    /// to survive a value it leaves alone. No committed fixture trips it,
    /// because the pin's own documents carry a decimal handle and a UUID in
    /// these two cells; the test is about the resume point and not about a
    /// captured case, and it covers both halves of the contract: the wide
    /// value stands as written, and the element after it is still examined.
    #[test]
    fn the_fold_resumes_past_the_element_it_leaves_alone() {
        // `</regionSecret>` is 15 bytes and `</regionMapTexture>` 19, so a
        // content of two-byte characters wider than the tag puts the old
        // resume point on the second byte of its last character. The widths
        // are asserted because they are what makes the case bite.
        let wide_secret = "é".repeat(8);
        let wide_texture = "é".repeat(10);
        assert_eq!(wide_secret.len(), 16);
        assert_eq!(wide_texture.len(), 20);

        for (tag, wide, folded_value) in [
            (
                "regionSecret",
                wide_secret.as_str(),
                "2a8e5c93-6b14-4f7d-9c05-8e3b62a1f947",
            ),
            (
                "regionMapTexture",
                wide_texture.as_str(),
                "9f2c6a81-3d47-4e59-b862-1c7f0a95e2d4",
            ),
        ] {
            let left_alone = format!("<{tag}>{wide}</{tag}>");
            let reply = format!(
                "<ServerResponse><result type=\"List\">{left_alone}\
                 <{tag}>{folded_value}</{tag}></result></ServerResponse>"
            );
            let folded = fold_reply_values(&reply);
            assert!(
                folded.contains(&left_alone),
                "{tag}: the wide value is in no class and stands as written, got {folded:?}"
            );
            assert!(
                folded.contains(&format!("<{tag}>random-uuid</{tag}>")),
                "{tag}: the element after it is still folded, got {folded:?}"
            );
        }
    }

    /// The same resume point on the shape a real recording carries: a
    /// hyperlink row's secret is the remote region's handle as text
    /// (`HypergridLinker.cs` 234, 410), a decimal run wider than the tag it
    /// closes, and the cell the fold leaves alone. Every byte of it is ASCII,
    /// so the old resume point did not panic here — it only re-entered the
    /// content — and this is the case that keeps the fix from changing what a
    /// committed fixture records.
    #[test]
    fn the_fold_leaves_a_wide_decimal_handle_alone() {
        let handle = "1".repeat(20);
        let reply = format!(
            "<ServerResponse><result type=\"List\">\
             <regionSecret>{handle}</regionSecret>\
             <regionSecret>2a8e5c93-6b14-4f7d-9c05-8e3b62a1f947</regionSecret>\
             </result></ServerResponse>"
        );
        let folded = fold_reply_values(&reply);
        assert!(folded.contains(&format!("<regionSecret>{handle}</regionSecret>")));
        assert!(folded.contains("<regionSecret>random-uuid</regionSecret>"));
        // Nothing else moved: the fold rewrites no byte outside the two cells.
        assert_eq!(
            folded.len(),
            reply.len() + "random-uuid".len() - "2a8e5c93-6b14-4f7d-9c05-8e3b62a1f947".len()
        );
    }

    /// The table's format, against the pin's own capture rather than against
    /// this module's reading of `HandleShow`: the three header lines and the
    /// three rows `fixtures/grid/linker.json`'s "show hyperlinks over the
    /// seeded rows" step recorded. The rows are read back out of the capture's
    /// own text, so a change in the capture reddens this test instead of being
    /// absorbed by a second copy of the numbers.
    #[test]
    fn the_show_table_is_the_table_the_oracle_captured() {
        let path = crate::repo_root().join("fixtures/grid/linker.json");
        let value: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("the linker fixture reads"))
                .expect("the linker fixture is JSON");
        let step = value["steps"]
            .as_array()
            .expect("the steps")
            .iter()
            .find(|step| step["label"].as_str() == Some("show hyperlinks over the seeded rows"))
            .expect("the recording carries a populated table");
        let outputs = step["outputs"].as_array().expect("the outputs");
        assert_eq!(outputs.len(), 6, "a header of three and three rows");

        let mut rows = Vec::new();
        let mut expected = Vec::new();
        for output in &outputs[..3] {
            expected.push(output.as_str().expect("a header line").to_owned());
        }
        for output in &outputs[3..] {
            let text = output.as_str().expect("a row");
            let mut lines = text.split('\n');
            let name = lines.next().expect("a name");
            let location = lines.next().expect("a location line");
            // `"{2,-32} {1}"`: the location cell, one space, the UUID.
            let (location, uuid) = location
                .rsplit_once(' ')
                .expect("a UUID behind the location cell");
            assert_eq!(
                location.chars().count(),
                SHOW_LOCATION_WIDTH,
                "the capture's location cell is the width `HandleShow` pads to"
            );
            // `"{0},{1} ({2},{3})"`: the world coordinates and the region ones.
            let (head, tail) = location
                .split_once(" (")
                .expect("a region cell behind the world coordinates");
            let (x, y) = head.split_once(',').expect("an x and a y");
            let (x, y): (u32, u32) = (x.parse().expect("a number"), y.parse().expect("a number"));
            let (region, after) = tail.split_once(')').expect("a closing paren");
            assert!(
                after.trim().is_empty(),
                "nothing follows the region cell but the padding"
            );
            let (rx, ry) = region.split_once(',').expect("a region x and y");
            assert_eq!(
                (
                    rx.parse::<u32>().expect("a number"),
                    ry.parse::<u32>().expect("a number")
                ),
                (x / REGION_SIZE, y / REGION_SIZE),
                "the capture's region coordinates are the world ones divided by the region size"
            );
            rows.push((name.to_owned(), x, y, uuid.to_owned()));
            expected.push(name.to_owned());
            let width = SHOW_LOCATION_WIDTH;
            expected.push(format!("{location:<width$} {uuid}"));
        }
        assert_eq!(show_hyperlinks_lines(&rows), expected);

        // With no row at all the command prints one line and nothing else.
        assert_eq!(
            show_hyperlinks_lines(&[]),
            vec![SHOW_NO_HYPERLINKS.to_owned()]
        );
        assert_eq!(SHOW_NO_HYPERLINKS, "No hyperlinks");
        assert_eq!(SHOW_LINE_NAME, "Region Name");
        assert_eq!(
            SHOW_LINE_LOCATION,
            "Location                         Region UUID"
        );
        assert_eq!(SHOW_RULE_DASHES, 72);
    }

    /// The ports of a run whose assigned numbers are all far from the tokens,
    /// the shape the recorder's own tests use.
    fn recording_ports() -> Ports {
        Ports {
            a_public: 26130,
            a_private: 26131,
            a_region: 26132,
            b_public: 26133,
            b_private: 26134,
            b_region: 26135,
            stall: 26136,
            dead: 26137,
        }
    }

    /// A line the console logger wrote, in the pin's own shape: the stamp, the
    /// level in its five columns, a space and the message
    /// (`OpenSimConsoleLoggerProvider.cs` 197-198).
    fn log_record(level: &str, message: &str) -> String {
        format!("2026-12-29 12:25:05,709 {level:<5} {message}")
    }

    /// The review's probe, offline: the two headers the other way round.
    ///
    /// The review swapped the two `Output` calls at `HypergridLinker.cs` 530
    /// and 531 in a private copy of the built server and repeated the live
    /// comparison, and the comparison passed. The wait inside `console_command`
    /// asks whether every asked-for string occurs *somewhere* in the bytes the
    /// command wrote, and a swap answers yes — asserted below, so this test
    /// carries the vacuity it guards against and not only the repair for it.
    /// What must fail is the ordered comparison, and it does:
    /// [`require_table_lines`] refuses the table below, and refuses it on the
    /// swap alone, every other byte of it as `HandleShow` spells it.
    #[test]
    fn the_swapped_headers_fail_the_ordered_comparison() {
        let ports = recording_ports();
        let asked = show_hyperlinks_lines(&[(
            format!(
                "http://127.0.0.1:{}/ {}",
                ports.b_public, PARTNER_REGION_NAME
            ),
            LINK_WORLD_X,
            LINK_WORLD_Y,
            PARTNER_REGION_UUID.to_owned(),
        )]);
        assert_eq!(asked.len(), 5, "a header of three and one row of two");

        let mut swapped = asked.clone();
        swapped.swap(0, 1);

        // The bytes a swapped server writes, as the log carries them: the
        // location header on the first line and the name header on the second,
        // behind the open prompt and with the blank line after the row.
        let mut bytes = String::from(CONSOLE_PROMPT);
        for line in &swapped {
            bytes.push_str(line);
            bytes.push('\n');
        }
        bytes.push('\n');
        assert!(
            asked.iter().all(|line| bytes.contains(line)),
            "the swapped table still carries every asked-for line, which is why the wait \
             passes on it and why the wait cannot be the comparison"
        );
        // The normalization keeps the order it was handed and drops only the
        // console's own bytes, so the capture is the swapped table and not the
        // asked-for one.
        assert_eq!(console_output_lines(&bytes), swapped);

        let refusal = require_table_lines("after the link", &asked, &swapped)
            .expect_err("a swapped pair of headers labels every location a name");
        assert!(
            refusal.contains("line 1"),
            "the refusal names the first differing line: {refusal}"
        );
        // The two sides carry the same count here, and the refusal says so
        // rather than reporting two numbers that happen to be equal: the
        // wording this comparison first carried read "printed 5 line(s) and not
        // the 5 the run asked for" on the live swapped-header run, and a reader
        // takes that for a count difference when the difference is an order.
        assert!(
            refusal.contains("the same 5 line(s) as the run asked for, and not those lines"),
            "the refusal separates an order from a count: {refusal}"
        );
        // Both tables travel with it, so a reader sees what came out and what
        // was asked for without a second live run.
        assert!(refusal.contains(SHOW_LINE_NAME), "{refusal}");
        assert!(refusal.contains(SHOW_LINE_LOCATION), "{refusal}");

        // The other half of the FIX: the assigned port is normalized and
        // nothing else is, so the recorded row still says what the grid was
        // given, in the fixture's token.
        let row = &swapped[3];
        assert!(
            row.contains(&format!("http://127.0.0.1:{}/", ports.b_public)),
            "the captured row carries the port the grid was actually assigned: {row}"
        );
        let tokenized = ports.tokenize(row);
        assert!(
            tokenized.contains(&format!("http://127.0.0.1:{TOKEN_B_PUBLIC}/")),
            "and the recorded row carries the token instead: {tokenized}"
        );
        assert_eq!(
            tokenized,
            format!("http://127.0.0.1:{TOKEN_B_PUBLIC}/ {PARTNER_REGION_NAME}")
        );
    }

    /// A console driven by a script: a `/bin/sh` whose stdout is the run's log
    /// file, which writes the pin's opening prompt, reads the command the
    /// operation sends to its stdin, prints the `table` this fixture wrote, and
    /// then writes the prompt again.
    ///
    /// The prompt before the read and the read before the answer are the pin's
    /// own order and not decoration. `Prompt()` writes `DefaultPrompt + "# "`
    /// and `ReadLine` writes the prompt with `Console.Write` before it blocks on
    /// `Console.ReadLine`, and the command runs inside that one call over
    /// `Commands.Resolve`, which invokes each handler (`CommandConsole.cs`
    /// 761-767, 775-797 and 476-496 at Pin10 `7dbaf74dd6`). A script that
    /// printed its answer before reading would answer a command the operation
    /// had not sent yet and would prove nothing about the offset the wait reads
    /// the answer from — and the offset is what a partial capture turns on.
    ///
    /// `Drop` closes the console's stdin, which ends the `read` every script
    /// below finishes with, kills the child, waits for it and removes the log.
    /// That kill is why no script here carries a `sleep` to bound an orphan the
    /// way `a_bound_refusal_stops_the_child_instead_of_hanging`'s child does:
    /// the child's life ends with the fixture, on the passing and the failing
    /// path alike.
    ///
    /// The gate stands here and on the two impl blocks and the two tests below
    /// rather than on the tests alone. The fixture names `console_operation`,
    /// which exists on Linux alone, and spawns a `/bin/sh`, so on every other
    /// target the type, its impls and its two users are all dead; an ungated
    /// impl naming a gated type does not compile for the target that has no
    /// such type, which is the `E0425` on `x86_64-pc-windows-msvc` this answers
    /// -- `cargo xtask check` ends with that target's `--all-targets` clippy,
    /// and `--all-targets` compiles `cfg(test)` code.
    #[cfg(target_os = "linux")]
    struct ScriptedConsole {
        child: std::process::Child,
        stdin: Option<std::process::ChildStdin>,
        log: PathBuf,
        dir: PathBuf,
    }

    #[cfg(target_os = "linux")]
    impl ScriptedConsole {
        fn start(tag: &str, script: &str, table: &str) -> ScriptedConsole {
            let dir = std::env::temp_dir()
                .join(format!("ferroan-hg-console-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("the console fixture's directory");
            std::fs::write(dir.join("table"), table).expect("the console fixture's table");
            let log = dir.join("robust.log");
            let stdout = std::fs::File::create(&log).expect("the console's log file");
            let mut child = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(script)
                .arg("console")
                .current_dir(&dir)
                .stdin(std::process::Stdio::piped())
                .stdout(stdout)
                // A shell complaint would land in the log the wait compares, and
                // a refusal that quoted one would read as a grid that said it.
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("the console-shaped child");
            ScriptedConsole {
                stdin: Some(child.stdin.take().expect("the console's stdin")),
                child,
                log,
                dir,
            }
        }

        /// The production operation over this console, with the liveness
        /// question the production wrapper asks: `try_wait` on the child, and
        /// `Ok(false)` once it has exited. No password is in scope here, so the
        /// tail a refusal quotes is this fixture's own log.
        fn operate(
            &mut self,
            command: &str,
            expects: &[&str],
            band: Band,
        ) -> Result<Vec<String>, String> {
            // Three disjoint fields of one fixture, and the closure borrows the
            // third while the first two are in use: the operation writes one,
            // reads the second and asks the closure about the child.
            let stdin = self
                .stdin
                .as_mut()
                .expect("the console's stdin, which `start` took from the child");
            console_operation(
                stdin,
                &self.log,
                command,
                expects,
                band,
                &[],
                &mut || match self.child.try_wait() {
                    Ok(None) => Ok(true),
                    Ok(Some(_)) => Ok(false),
                    Err(error) => Err(format!("could not wait for the process: {error}")),
                },
            )
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for ScriptedConsole {
        fn drop(&mut self) {
            // Closing the console's stdin ends a script blocked in its `read`
            // the way a Robust whose console closed ends one; the kill is the
            // backstop for a script that is not blocked there. Both run before
            // the wait and the wait before the directory goes, so the log is
            // not removed under a live writer.
            drop(self.stdin.take());
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// The review's false pass, reproduced through the production operation: a
    /// console answering the post-unlink command with `No hyperlinks` and
    /// printing one further row after a gap, then the next prompt.
    ///
    /// The review drove this shape and watched the comparison accept the
    /// one-line table. The wait succeeded the moment `No hyperlinks` arrived and
    /// the read returned at that instant, so the row was in the completed log
    /// and not in the capture — the review's own console held both lines before
    /// the prompt. `HandleShow`'s no-row arm answers and returns
    /// (`HypergridLinker.cs` 526), and a line after the last expected one is a
    /// line the pin's console can write at any point before it comes back for
    /// the next command: the table itself is printed across separate `Output`
    /// calls, the two headers at 530-531 and each row inside the loop at 536,
    /// and the console logger writes to the same console.
    ///
    /// What must happen is that the capture carries both lines and the ordered
    /// comparison refuses the table. The wait alone cannot do it — it asks
    /// whether each asked-for string occurs *somewhere* in the bytes, and one
    /// line carrying `No hyperlinks` answers yes however many lines follow.
    ///
    /// The gap is two seconds and not the review's 550 ms, for one reason: the
    /// wait polls every 200 ms, and on a loaded host a poll can land late enough
    /// that a 550 ms gap closes inside a single one, which would make this test
    /// pass on the unfixed wait and witness nothing. Two seconds is ten polls.
    ///
    /// Gated as the fixture above is: the console is a `/bin/sh` and the
    /// operation it drives exists on Linux alone.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_delayed_extra_row_fails_the_recorded_table() {
        let mut console = ScriptedConsole::start(
            "delayed-row",
            "printf 'GridServer> # '; IFS= read -r line; printf 'No hyperlinks\\n'; \
             sleep 2; printf 'unexpected row\\n'; printf 'GridServer> # '; IFS= read -r next",
            "",
        );
        let captured = console
            .operate("show hyperlinks", &[SHOW_NO_HYPERLINKS], Band::Immediate)
            .expect("the console answered and came back for the next command");
        assert_eq!(
            captured,
            vec![SHOW_NO_HYPERLINKS.to_owned(), "unexpected row".to_owned()],
            "the capture is the whole of what the console wrote and the row after the \
             expected one is in it: the wait returns at the completion boundary and not \
             at the answer"
        );

        let asked = vec![SHOW_NO_HYPERLINKS.to_owned()];
        let refusal = require_table_lines("after the unlink", &asked, &captured).expect_err(
            "a row the console printed after the expected one is not the table \
                           the run asked for",
        );
        assert!(
            refusal.contains("2 line(s) and not the 1 the run asked for"),
            "the refusal says the counts differ and not only that the lines differ: {refusal}"
        );
        assert!(
            refusal.contains("unexpected row"),
            "the refusal carries the row it refused: {refusal}"
        );
    }

    /// The same operation over the shape the live run records: `HandleShow`'s
    /// five-line table — a header of three and one row of two — behind the open
    /// prompt, with the blank line the row format's trailing newline leaves, and
    /// the next prompt after it.
    ///
    /// This case is green on the unfixed wait too, and that is the point of it:
    /// it is not the witness for the boundary but the guard against a boundary
    /// that never comes. The completion prompt is the pin's `Prompt()` re-entered
    /// by the console loop (`GridConsoleRunnerService.cs` 100-105), so a grid
    /// that wrote no second prompt would have the operation wait out its
    /// deadline on every phase and the live run fail rather than record — the
    /// honest outcome, but the case that says the boundary is satisfied by the
    /// bytes a correct grid writes and not only by a deliberately late one.
    ///
    /// Gated as the fixture above is: it drives the same `/bin/sh` console
    /// through the same Linux-only operation, the `asked` table being only the
    /// bytes it is fed.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_complete_table_records_line_for_line() {
        let ports = recording_ports();
        let asked = show_hyperlinks_lines(&[(
            format!(
                "http://127.0.0.1:{}/ {}",
                ports.b_public, PARTNER_REGION_NAME
            ),
            LINK_WORLD_X,
            LINK_WORLD_Y,
            PARTNER_REGION_UUID.to_owned(),
        )]);
        assert_eq!(asked.len(), 5, "a header of three and one row of two");
        // The bytes a correct grid writes: every `Output` ends with a break and
        // the row format carries a newline of its own, so the last row leaves
        // the blank line `console_output_lines` drops.
        let mut table = String::new();
        for line in &asked {
            table.push_str(line);
            table.push('\n');
        }
        table.push('\n');

        let mut console = ScriptedConsole::start(
            "complete-table",
            "printf 'GridServer> # '; IFS= read -r line; cat table; \
             printf 'GridServer> # '; IFS= read -r next",
            &table,
        );
        let expects: Vec<&str> = asked.iter().map(String::as_str).collect();
        let captured = console
            .operate("show hyperlinks", &expects, Band::Immediate)
            .expect("the console printed the whole table and came back for the next command");
        assert_eq!(
            captured, asked,
            "the capture is the table in the order the console wrote it"
        );
        require_table_lines("after the link", &asked, &captured).expect(
            "the table a correct grid prints compares clean against what the run asked for",
        );
    }

    /// What the run's own log carries, normalized into the lines the fixture
    /// stores: the open prompt, a logger record written into it, a repeated
    /// prompt where the previous command wrote nothing, the table's five lines
    /// in the pin's order and the blank line after the last row.
    ///
    /// The fragment is the shape of a pair run's log at the after-link phase,
    /// with the port the grid was actually assigned rather than the fixture's
    /// token, so the recorded lines below are compared against the committed
    /// fixture and not against a second copy of it. The two normalization
    /// cases are the two the log carries: `GridServer> # 2026-… WARN  [BASE
    /// HTTP SERVER]: …` — a record written while the prompt was open, so the
    /// prompt and the record share a line — and `GridServer> # GridServer> # …`
    /// — the prompt repeated because nothing was written between them.
    #[test]
    fn the_console_lines_come_from_the_bytes_the_command_wrote() {
        let ports = recording_ports();
        // The port the linking grid was actually assigned, which is the number
        // the row carries and the token the fixture stores.
        let assigned = ports.b_public;
        let cell = format!(
            "{LINK_WORLD_X},{LINK_WORLD_Y} ({},{})",
            LINK_WORLD_X / REGION_SIZE,
            LINK_WORLD_Y / REGION_SIZE
        );
        let dashes = "-".repeat(SHOW_RULE_DASHES);
        let record = log_record("WARN ", "[BASE HTTP SERVER]: Fail to decode XMLRPC request");
        let width = SHOW_LOCATION_WIDTH;
        let bytes = format!(
            "{CONSOLE_PROMPT}{CONSOLE_PROMPT}{record}\n\
             {CONSOLE_PROMPT}{SHOW_LINE_NAME}\n\
             {SHOW_LINE_LOCATION}\n\
             {dashes}\n\
             http://127.0.0.1:{assigned}/ {PARTNER_REGION_NAME}\n\
             {cell:<width$} {PARTNER_REGION_UUID}\n\
             \n"
        );

        let lines = console_output_lines(&bytes);
        assert_eq!(
            lines,
            show_hyperlinks_lines(&[(
                format!("http://127.0.0.1:{assigned}/ {}", PARTNER_REGION_NAME),
                LINK_WORLD_X,
                LINK_WORLD_Y,
                PARTNER_REGION_UUID.to_owned(),
            )]),
            "the normalization leaves the command's own lines and drops only the console's"
        );
        // The console writes its next prompt as soon as the command has
        // answered, and a read can end inside it. The prompt strips to
        // nothing, so the capture is the same five lines whether the read
        // stopped at the row's blank line or at the prompt after it.
        assert_eq!(
            console_output_lines(&format!("{bytes}{CONSOLE_PROMPT}")),
            lines
        );

        // The recorded lines are these lines tokenized, and the committed
        // fixture carries exactly them: the capture and the fixture are one
        // document, not two that happen to agree today.
        let recorded: Vec<Value> = lines
            .iter()
            .map(|line| json!(ports.tokenize(line)))
            .collect();
        let baseline = read_fixture(FIXTURE_FILE, "hg-pair").expect("the pair fixture reads");
        let phases = baseline["grids"][0]["hyperlink"]["phases"]
            .as_array()
            .expect("the phases");
        let linked = phases
            .iter()
            .find(|phase| phase["phase"] == json!("after the link"))
            .expect("the after-link phase");
        assert_eq!(linked["show"]["lines"], Value::Array(recorded));

        // The port is the one normalization the recorded row carries: the
        // capture holds the number the grid was given and the fixture holds
        // the token for it, and nothing else in the row moves.
        assert!(
            lines[3].contains(&format!("http://127.0.0.1:{assigned}/")),
            "the captured row carries the port the grid was actually assigned: {}",
            lines[3]
        );
        assert_eq!(
            ports.tokenize(&lines[3]),
            format!("http://127.0.0.1:{TOKEN_B_PUBLIC}/ {PARTNER_REGION_NAME}"),
            "and the recorded one carries the fixture's token for it"
        );
    }

    /// The prompt, stripped as often as it repeats and left alone when it does
    /// not: `CONSOLE_PROMPT` is written with `Console.Write` and left open, so
    /// the command's first output continues it and a logger record written in
    /// between leaves the prompt and the record on one line.
    #[test]
    fn the_prompt_is_stripped_as_often_as_it_repeats() {
        assert_eq!(
            strip_console_prompt(&format!("{CONSOLE_PROMPT}Region Name")),
            "Region Name"
        );
        assert_eq!(
            strip_console_prompt(&format!(
                "{CONSOLE_PROMPT}{CONSOLE_PROMPT}2026-12-29 12:25:05,709 WARN  x"
            )),
            "2026-12-29 12:25:05,709 WARN  x"
        );
        // A line the command wrote with no prompt in front of it comes back
        // whole, and a line that only starts like the prompt is not a prompt.
        assert_eq!(strip_console_prompt("Location    x"), "Location    x");
        assert_eq!(
            strip_console_prompt("GridServer> # Region Name"),
            "Region Name",
            "the prompt is a prefix and nothing more"
        );
        // The prompt the console writes is the whole string, its trailing
        // space included, so a prompt left open at the end of a read strips to
        // nothing. A partial prompt is not one and stays where it is: a line
        // the capture cannot explain makes the comparison refuse rather than
        // pass.
        assert_eq!(strip_console_prompt(CONSOLE_PROMPT), "");
        assert_eq!(strip_console_prompt("GridServer> #"), "GridServer> #");
        // The prompt is the GridServer's own, `Program.cs` 155 and
        // `CommandConsole.cs` 763, and it is spelled here once.
        assert_eq!(CONSOLE_PROMPT, "GridServer> # ");
    }

    /// A logger record is told from a line the command printed, on the pin's
    /// own shape and nothing looser: the stamp's seventeen digits and six
    /// separators, a space, and one of the six level labels in its five
    /// columns.
    #[test]
    fn a_logger_record_is_told_from_a_command_line() {
        for level in LOG_LEVELS {
            assert!(
                is_log_record(&log_record(level, "[BASE HTTP SERVER]: Fail to decode")),
                "{level:?} is a record"
            );
            // The record is recognized whatever follows its level, and with a
            // message long enough to run past the level field.
            assert!(
                is_log_record(&log_record(level, "")),
                "{level:?} and nothing else"
            );
        }
        // Every label the pin's `LevelLabel` returns, in the five columns the
        // format pads it to (`OpenSimConsoleLoggerProvider.cs` 228-233).
        assert_eq!(
            LOG_LEVELS,
            ["TRACE", "DEBUG", "INFO ", "WARN ", "ERROR", "FATAL"]
        );

        // The table's own lines are not records, however they start.
        let dashes = "-".repeat(SHOW_RULE_DASHES);
        let row = format!("http://127.0.0.1:{TOKEN_B_PUBLIC}/ {PARTNER_REGION_NAME}");
        for line in [
            SHOW_LINE_NAME,
            SHOW_LINE_LOCATION,
            dashes.as_str(),
            row.as_str(),
            SHOW_NO_HYPERLINKS,
            "",
            "2026-12-29",
        ] {
            assert!(!is_log_record(line), "{line:?} is a command's line");
        }
        // The shape, taken apart: a wrong separator in the stamp, a digit run
        // that is not digits, no space between the stamp and the level, a
        // level that is not one of the six, and a line too short to carry the
        // stamp and the level field at all.
        assert!(!is_log_record("2026/12/29 12:25:05,709 WARN  x"));
        assert!(!is_log_record("2026-12-2x 12:25:05,709 WARN  x"));
        assert!(!is_log_record("2026-12-29 12:25:05,709WARN  x"));
        assert!(!is_log_record("2026-12-29 12:25:05,709 JNFO  x"));
        assert!(!is_log_record("2026-12-29 12:25:05,709"));
        // The space the format writes between the level field and the message
        // is part of the shape, so a line whose level field runs into its
        // message without it is not one the pin's logger wrote.
        assert!(!is_log_record("2026-12-29 12:25:05,709 INFO \tx"));
        // The level field is read as bytes, so a line carrying a multi-byte
        // character where the label goes is not a record and does not panic a
        // slice.
        assert!(!is_log_record("2026-12-29 12:25:05,709 WARNÉ x"));
        assert!(!is_log_record("2026-12-29 12:25:05,709 世界世界 x"));
        // A record whose stamp is right and whose level is a table's word is
        // still a record, and a table's word in the stamp's place is not.
        assert!(is_log_record(&log_record("INFO ", SHOW_LINE_NAME)));
        assert!(!is_log_record(&format!(
            "{SHOW_LINE_NAME} 12:25:05,709 WARN  x"
        )));
    }

    /// The ordered comparison, every way it can refuse and the way it accepts.
    #[test]
    fn the_ordered_comparison_refuses_a_changed_cell_and_a_changed_length() {
        // The table the run asks for at the after-link phase, spelled the way
        // `HandleShow` spells it and read from the same constants, so the
        // padding below is the width the pin pads to and not a number typed
        // here.
        let location = format!(
            "{LINK_WORLD_X},{LINK_WORLD_Y} ({},{})",
            LINK_WORLD_X / REGION_SIZE,
            LINK_WORLD_Y / REGION_SIZE
        );
        let width = SHOW_LOCATION_WIDTH;
        let asked = vec![
            SHOW_LINE_NAME.to_owned(),
            SHOW_LINE_LOCATION.to_owned(),
            "-".repeat(SHOW_RULE_DASHES),
            format!("http://127.0.0.1:{TOKEN_B_PUBLIC}/ {PARTNER_REGION_NAME}"),
            format!("{location:<width$} {PARTNER_REGION_UUID}"),
        ];
        assert_eq!(
            require_table_lines("after the link", &asked, &asked),
            Ok(()),
            "the table the run asked for is the table it accepts"
        );

        // A changed cell: one digit of the UUID.
        let mut changed = asked.clone();
        changed[4] = changed[4].replace("a3c5", "a3c6");
        // One space less of the location cell's padding. The cell is part of
        // the table, and a comparison that trimmed each line would not see a
        // table printed at another width.
        let mut narrow = asked.clone();
        narrow[4] = narrow[4].replacen("        ", "       ", 1);
        for (label, got) in [("a changed cell", changed), ("a narrower cell", narrow)] {
            let refusal = require_table_lines("after the link", &asked, &got).expect_err(label);
            assert!(
                refusal.contains("line 5"),
                "{label}: the refusal names the line it differs on: {refusal}"
            );
        }

        // A row that never arrived, and a line the run did not ask for: the
        // row's trailing blank, which the capture drops and the comparison
        // would otherwise carry into the fixture as a sixth line.
        let refusal = require_table_lines("after the link", &asked, &asked[..4])
            .expect_err("a table of four is not a table of five");
        assert!(refusal.contains("printed 4 line(s)"), "{refusal}");
        assert!(
            refusal.contains("<no line at all>"),
            "the refusal says which side ran out: {refusal}"
        );
        let mut extra = asked.clone();
        extra.push(String::new());
        let refusal = require_table_lines("after the link", &asked, &extra)
            .expect_err("a trailing blank is not part of the table");
        assert!(refusal.contains("printed 6 line(s)"), "{refusal}");
        assert!(refusal.contains("line 6"), "{refusal}");

        // The two empty-table phases: one line each, and nothing else.
        let none = vec![SHOW_NO_HYPERLINKS.to_owned()];
        assert_eq!(require_table_lines("before the link", &none, &none), Ok(()));
        assert!(
            require_table_lines("before the link", &none, &asked).is_err(),
            "a table where the run asked for one line is a difference"
        );
    }

    /// The linking section rides on the linking grid alone, and it is the
    /// entry's last key: grid b's entry keeps the eleven keys it has had since
    /// Q37a1b, so the cross comparison's claim about grid b stays a claim
    /// about grid b and the readers that index a grid's keys keep their
    /// positions.
    #[test]
    fn the_linking_section_rides_on_the_linking_grid_alone() {
        let grid = super::super::grid_hg::second_grid();
        let plain = grid_entry(
            "a",
            &grid,
            TOKEN_A_PUBLIC,
            vec![],
            vec![],
            vec![],
            String::new(),
            None,
        );
        assert!(plain.get("hyperlink").is_none(), "no section, no key");
        assert_eq!(plain.as_object().expect("an object").len(), 11);

        let section = json!({"phases": [], "unlink": {}, "regionsAfterUnlink": ""});
        let with = grid_entry(
            "a",
            &grid,
            TOKEN_A_PUBLIC,
            vec![],
            vec![],
            vec![],
            String::new(),
            Some(section.clone()),
        );
        assert_eq!(with["hyperlink"], section);
        let keys = with.as_object().expect("an object");
        assert_eq!(keys.len(), 12);
        assert_eq!(
            keys.keys().next_back().map(String::as_str),
            Some("hyperlink")
        );

        // The whole fixture carries it on grid a and nowhere else.
        let value = fixture_value(
            &grid,
            vec![],
            vec![],
            vec![],
            String::new(),
            Some(section),
            &partner_grid(),
            vec![],
            vec![],
            vec![],
            String::new(),
            None,
        );
        assert!(value["grids"][0]["hyperlink"].is_object());
        assert!(value["grids"][1].get("hyperlink").is_none());
    }
}
