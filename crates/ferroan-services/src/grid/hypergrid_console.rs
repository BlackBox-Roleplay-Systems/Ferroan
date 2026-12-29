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
//   Source/OpenSim.Services.GridService/HypergridLinker.cs (50-52, 116-131,
//     418-445, 493-505, 516-545, 547-560, 562-578, 580-690, 692-737,
//     740-776, 779-785, 787-790)
//   Source/OpenSim.Framework.Console/CommandConsole.cs (275-323, 422-496;
//     read, not copied)
//   Source/OpenSim.Framework/Util.cs (443-453; read, not copied)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The hypergrid linker's operator surface (Q37a2b): the four console commands
//! the linker's constructor registers (116–131), the unlink they reach
//! ([`super::hypergrid_linker::HypergridLinker::try_unlink_region`], 418–445,
//! `RemoveHyperlinkRegion` 502–505) and the XML link file (`LoadXmlLinkFile`
//! 692–737, `ReadLinkFromConfig` 740–776). The link half and the unlink itself
//! live in [`super::hypergrid_linker`], because `TryUnlinkRegion` sits on the
//! public `IHypergridLinker`; this module is what an operator types.
//!
//! Each handler answers one string per `MainConsole.Instance.Output` call, in
//! the call's order, and the recording (`fixtures/grid/linker.json`'s console
//! steps, taken through the pin's own handlers on a capturing console) carries
//! the same list. Where the pin's handler throws — `Convert.ToInt32` over a
//! coordinate the console was given, `cmdparams[3]` on a three-word deprecated
//! link, a `flags` cell that is not a number — the exception escapes the
//! dispatcher (`CommandConsole.cs` 490 calls the handler with no catch, and the
//! remote console has none either), so the port logs the error and answers the
//! lines written before it, which is nothing for every one of these four.
//!
//! The link file is this module's outside input and carries three bounds the pin
//! has none of: [`LINKFILE_BYTES`], [`LINKFILE_SECONDS`] and
//! [`LINKFILE_ENTRIES`], each reporting through `ferroan-diag` under its own id.
//! A refusal answers what the pin answers when its own reader throws: the
//! exception at 697 lands in the `catch` at 733, which logs `e.ToString()` and
//! writes nothing, so the console sees no line either way.
//!
//! The document itself is read by the reader [`crate::library`] already holds for
//! `LibraryService.cs` 250's `new XmlConfigSource(path)` —
//! [`library::parse_nini_named`]'s walk over [`library::decode_library_text`]'s
//! decoding — because the grammar, the .NET encoding registry and Nini's
//! dictionary rules are that reader's, and `fixtures/nini/round.txt` witnesses
//! them probe by probe. The two reads differ in one policy and in the bounds
//! they report:
//!
//! - the linker hands its reader an `XmlReader` built by `XmlReader.Create`,
//!   whose default `DtdProcessing.Prohibit` refuses a document type
//!   declaration, while the library service hands `XmlConfigSource` a path and
//!   its reader resolves the declaration's internal entities. [`has_document_type`]
//!   refuses a declaration the way the pin's reader does, and a refusal of a
//!   document the reader cannot read is not a bound, so it carries no limit id.
//! - the walker's own depth, attribute and entity-expansion caps report under the
//!   `library.*` ids, because one walker serves both readers and the pin's one
//!   reader has one set of limits. What the link file adds on top is the three
//!   ids above, which bound what the pin does not bound at all: the bytes read,
//!   the seconds the load takes and the sections it names.
//!
//! One section whose `xloc` is not a number stops the rest of the file, as at the
//! pin: `LoadXmlLinkFile`'s `for` loop at 713–731 carries no `try` of its own, so
//! the `Convert.ToUInt32` at 748–753 throws into the single `catch` at 733. The
//! row's conditional "an error for one entry that does not stop the others, if C#
//! does it so" is answered by the recording: C# does not, and this does not
//! either.

use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::Mutex;
use uuid::Uuid;

use crate::dotnet::{ConvertError, convert_i32, convert_u32, parse_u32};
use crate::grid::hypergrid_linker::HypergridLinker;
use crate::grid::wire::{region_to_world_loc, world_to_region_loc};
use crate::library::{self, Config, LibraryError};
use crate::regions::RegionStore;

use ferroan_diag::{
    self, HYPERGRID_LINKFILE_BYTES, HYPERGRID_LINKFILE_ENTRIES, HYPERGRID_LINKFILE_IO,
    HYPERGRID_LINKFILE_SECONDS, Kind,
};

/// Bytes one link file may hold, read or fetched (`LoadXmlLinkFile` 697).
///
/// The pin hands the argument to `XmlReader.Create` with no bound at all, so a
/// document of any size is parsed and every section of it is linked. Ferroan
/// stops the read here and reports the refusal under [`HYPERGRID_LINKFILE_BYTES`].
pub const LINKFILE_BYTES: usize = 64 * 1024;

/// Sections one link file may name (`LoadXmlLinkFile` 713).
///
/// The pin links every section it reads. Ferroan refuses the file whole rather
/// than linking a prefix of it, because a half-applied link file leaves the grid
/// linked to some of an operator's regions with no line on the console to say
/// which, and the pin's own answer for a file it cannot read is nothing linked.
/// [`HYPERGRID_LINKFILE_ENTRIES`] reports the refusal.
pub const LINKFILE_ENTRIES: usize = 64;

/// Seconds one link file load may take, fetch and parse together.
///
/// The pin's reader has no deadline and its HTTP fetch is `XmlReader.Create`'s
/// own, so a server that accepts and never answers holds the console's worker for
/// as long as the operating system's socket takes. Ferroan bounds the whole load
/// and reports under [`HYPERGRID_LINKFILE_SECONDS`]; ten seconds is the figure
/// the gatekeeper call is bounded at (`gatekeeper_connector`'s
/// `HYPERGRID_CALL_TIMEOUT`), so a hung link file cannot outlast the links it
/// would go on to start.
pub const LINKFILE_SECONDS: u64 = 10;

/// The `real-xloc`/`real-yloc` rule's distance (761–763).
const REAL_LOC_LIMIT: u32 = 3896;

/// The `excludelist:` prefix the pin strips (703–707): `ToLower()` then
/// `Remove(0, 12)`, and the split character is `;`.
const EXCLUDE_PREFIX: &str = "excludelist:";

/// One command the linker's constructor registers (118–130).
///
/// Aliased on re-export as [`super::HypergridCommand`], because the grid
/// service's own six already carry `Command` and `ConsoleCommand` in this
/// module's namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// `link-region`, registered twice (118–123) and kept once.
    LinkRegion,
    /// `unlink-region <local name>` (124–126).
    UnlinkRegion,
    /// `link-mapping [<x> <y>]` (127–128).
    LinkMapping,
    /// `show hyperlinks` (129–130).
    ShowHyperlinks,
}

/// One registration the console shows: the command words as `ferroan-log` splits
/// them, and the help fragment `ferroan-log` renders under `show help` in the
/// shape `CommandConsole.GetXml` writes.
#[derive(Clone, Copy)]
pub struct ConsoleCommand {
    pub command: Command,
    pub words: &'static [&'static str],
    pub help_xml: &'static str,
}

/// The four commands the console shows, in the constructor's order (118–130).
///
/// `link-region` is registered twice (118–120 and 121–123) and
/// `CommandConsole.AddCommand` (316–323) keeps one `CommandInfo` per command
/// name: the second registration walks the tree to the same place, finds the
/// `CommandInfo` already standing under the empty key, adds its delegate only
/// when the list does not already hold it — the same method group, so it does
/// not — and returns without touching `help_text` or `long_help`. The console
/// therefore shows the **first** registration's help text and one delegate, and
/// [`COMMANDS`] carries those four. The recording keeps all five registrations
/// as the constructor writes them, and the replay collapses them by that rule
/// before it compares.
pub const COMMANDS: &[ConsoleCommand] = &[
    ConsoleCommand {
        command: Command::LinkRegion,
        words: &["link-region"],
        help_xml: r#"<Level Name="link-region"><Command><Module>Hypergrid</Module><Shared>False</Shared><HelpText>link-region &lt;Xloc&gt; &lt;Yloc&gt; &lt;ServerURI&gt; [&lt;RemoteRegionName&gt;]</HelpText><LongHelp>Link a HyperGrid Region. Examples for &lt;ServerURI&gt;: http://grid.net:8002/ or http://example.org/path/foo.php</LongHelp><Description></Description></Command></Level>"#,
    },
    ConsoleCommand {
        command: Command::UnlinkRegion,
        words: &["unlink-region"],
        help_xml: r#"<Level Name="unlink-region"><Command><Module>Hypergrid</Module><Shared>False</Shared><HelpText>unlink-region &lt;local name&gt;</HelpText><LongHelp>Unlink a hypergrid region</LongHelp><Description></Description></Command></Level>"#,
    },
    ConsoleCommand {
        command: Command::LinkMapping,
        words: &["link-mapping"],
        help_xml: r#"<Level Name="link-mapping"><Command><Module>Hypergrid</Module><Shared>False</Shared><HelpText>link-mapping [&lt;x&gt; &lt;y&gt;]</HelpText><LongHelp>Set local coordinate to map HG regions to</LongHelp><Description></Description></Command></Level>"#,
    },
    ConsoleCommand {
        command: Command::ShowHyperlinks,
        words: &["show", "hyperlinks"],
        help_xml: r#"<Level Name="show"><Level Name="hyperlinks"><Command><Module>Hypergrid</Module><Shared>False</Shared><HelpText>show hyperlinks</HelpText><LongHelp>List the HG regions</LongHelp><Description></Description></Command></Level></Level>"#,
    },
];

/// `m_autoMappingX`, `m_autoMappingY` and `m_enableAutoMapping` (50–52).
///
/// The pin's three are `static`, so every `HypergridLinker` in a process reads
/// the one set by `link-mapping` and the one a link file's sections then use
/// (755–759). One Ferroan process holds one grid service and one linker, so one
/// of these serves the one console; a test builds its own.
#[derive(Debug, Default)]
struct AutoMapping {
    x: u32,
    y: u32,
    enabled: bool,
}

/// The four commands over one linker and the store it reads.
pub struct HypergridConsole<D: RegionStore + ?Sized> {
    linker: Arc<HypergridLinker<D>>,
    /// `m_Database` (57), held beside the linker's own reference because
    /// `HandleShow` (523) reads the store directly rather than through the
    /// linker, and [`RegionStore::get_hyperlinks`] is not on
    /// `IHypergridLinker`.
    store: Arc<D>,
    auto: Mutex<AutoMapping>,
    /// The client the link file's HTTP fetch goes through, built once with the
    /// same redirect policy as the gatekeeper call: an operator's URI meets the
    /// policy the rest of the hypergrid path already has.
    ///
    /// `None` when that builder failed, which only the TLS backend's own
    /// initialisation can do. The pin builds a client per call inside the
    /// command (98, 240) and a throw there is the command's, landing in
    /// `LoadXmlLinkFile`'s `catch` at 733–736, so this refuses the fetch where
    /// the pin would throw rather than panicking in the startup that merely
    /// registered the command.
    http: Option<reqwest::Client>,
    /// How long one link file load may take, [`LINKFILE_SECONDS`] in production.
    ///
    /// A field rather than the constant because the test that expires the
    /// deadline drives a real connection to a real server that never answers, and
    /// paying ten seconds of it in a suite would be a wait for a bound whose
    /// behaviour the figure does not change: the allowance, the id and the readout
    /// are the same at any figure, and only the moment the expiry lands differs.
    linkfile_deadline: Duration,
    /// This console's one link-file read slot and the worker that performs it,
    /// so a stalled open or read is outside the runtime and cannot hold server
    /// shutdown open past [`LINKFILE_SECONDS`]. See [`ReadSlot`].
    reads: Arc<ReadSlot>,
}

impl<D: RegionStore + ?Sized> HypergridConsole<D> {
    /// The console over the linker `GridService` attached and the store it reads.
    pub fn new(linker: Arc<HypergridLinker<D>>, store: Arc<D>) -> Self {
        Self::with_deadline(linker, store, Duration::from_secs(LINKFILE_SECONDS))
    }

    /// `new` over one allowance of the caller's own.
    ///
    /// Production passes [`LINKFILE_SECONDS`] and no caller passes anything else;
    /// the test that expires the deadline passes a shorter one so the expiry is not
    /// a ten-second wait. The bound, its id and its readout do not depend on the
    /// figure, and `docs/limits/hypergrid.linkfile-seconds.md` names the
    /// production one.
    fn with_deadline(
        linker: Arc<HypergridLinker<D>>,
        store: Arc<D>,
        linkfile_deadline: Duration,
    ) -> Self {
        Self {
            linker,
            store,
            auto: Mutex::new(AutoMapping::default()),
            http: match crate::grid::gatekeeper_connector::connector_http() {
                Ok(client) => Some(client),
                Err(error) => {
                    // The builder that failed is the one `reqwest::Client::new()`
                    // runs, so a second attempt cannot succeed and the console
                    // carries no client. `grid/open.rs` 180 propagates this
                    // error from the service's own construction; the console
                    // cannot, because the pin's client is per call and its
                    // failure belongs to the command that fetches, not to the
                    // server that started.
                    tracing::warn!(
                        "[HGRID]: the link file's HTTP client could not be built: {error}"
                    );
                    None
                }
            },
            linkfile_deadline,
            reads: Arc::new(ReadSlot::new()),
        }
    }

    /// Run one command. `args` are the words after the registered ones, as
    /// `ferroan-log` hands them to the closure. The pin's handlers are given the
    /// whole array and `RunCommand` (547–560) strips the first word itself before
    /// it dispatches on it, so the two agree on what `args` is.
    pub async fn run(&self, command: Command, args: &[&str]) -> Vec<String> {
        match command {
            Command::LinkRegion => self.link_region(args).await,
            Command::UnlinkRegion => self.unlink_region(args).await,
            Command::LinkMapping => self.link_mapping(args).await,
            Command::ShowHyperlinks => self.handle_show(args).await,
        }
    }

    /// `HandleShow(string module, string[] cmd)` (516–545).
    ///
    /// `cmd.Length != 2` (518) is the two command words and nothing else, so any
    /// word behind them answers the syntax line; [`Command::ShowHyperlinks`] is
    /// registered with both words, so the words `ferroan-log` leaves behind are
    /// exactly what the pin's array holds past the second. The hyperlink read is
    /// the **zero** scope (523), not `m_ScopeID`: `HandleShow` asks `m_Database`
    /// directly and `GetHyperlinks(UUID.Zero)` is what the pin passes.
    async fn handle_show(&self, args: &[&str]) -> Vec<String> {
        if !args.is_empty() {
            // 518–522: `cmd.Length != 2` answers the syntax line and nothing
            // else, and the fixture records it — `show hyperlinks extra` answers
            // this line and reads no row. The pin's array is the two command
            // words and whatever follows them; `ferroan-log`'s router dispatches
            // on a word prefix (`console.rs` 912–917) and hands the closure the
            // words behind the registered ones, so a word here is a third
            // element there and the two agree on the length that matters.
            return vec!["Syntax: show hyperlinks".to_owned()];
        }
        let rows = match self.store.get_hyperlinks(Uuid::nil()).await {
            Ok(rows) => rows,
            Err(error) => {
                // A store failure, and not a malformed `flags` cell: the scan at
                // `NullRegionData.cs` 297 throws for one there and Ferroan's
                // reads it as the column default under D161 (TB268), so a row
                // with a missing or unparseable cell is simply not a hyperlink
                // here. `fixtures/grid/linker.json` step 92 records the pin
                // throwing over exactly such a row and answering nothing, which
                // is the one console step the port does not reproduce. Nothing
                // has been written yet, so the rows written before a failure are
                // none.
                tracing::warn!("hypergrid console: the hyperlink read failed: {error}");
                return Vec::new();
            }
        };
        if rows.is_empty() {
            return vec!["No hyperlinks".to_owned()];
        }
        let mut out = vec![
            "Region Name".to_owned(),
            "Location                         Region UUID".to_owned(),
            "-".repeat(72),
        ];
        for row in &rows {
            // 536–541: `String.Format("{0}\n{2,-32} {1}\n", RegionName,
            // RegionID, "posX,posY (cellX,cellY)")` — one `Output` call per row,
            // the location padded to 32 on the right, and the trailing newline
            // the console's own line then adds again.
            let name = row.region_name();
            let pos_x = row.pos_x();
            let pos_y = row.pos_y();
            let region_id = row.region_id();
            let location = format!(
                "{pos_x},{pos_y} ({},{})",
                world_to_region_loc(pos_x),
                world_to_region_loc(pos_y)
            );
            out.push(format!("{name}\n{location:<32} {region_id}\n"));
        }
        out
    }

    /// The `unlink-region` branch of `RunHGCommand` (677–689).
    async fn unlink_region(&self, args: &[&str]) -> Vec<String> {
        if args.is_empty() {
            // 680–683: `UnlinkRegionCmdUsage` (787–790).
            return vec!["Usage: unlink-region <LocalName>".to_owned()];
        }
        // 684: `string.Join(" ", cmdparams)`, so a name the console split on
        // whitespace goes back as one string with single spaces.
        let region = args.join(" ");
        match self.linker.try_unlink_region(&region).await {
            Ok(true) => vec![format!("Successfully unlinked {region}")],
            Ok(false) => vec![format!("Unable to unlink {region}, region not found.")],
            Err(error) => {
                // 426's `Convert.ToInt32` over a `flags` cell that is missing or
                // not a number leaves the method, and the dispatcher has no
                // catch, so nothing has been written when it does.
                tracing::warn!("hypergrid console: the unlink failed: {error}");
                Vec::new()
            }
        }
    }

    /// The `link-mapping` branch of `RunHGCommand` (582–599).
    ///
    /// Two words and no others act; any other count leaves the three statics as
    /// they were. Neither path writes a line, which is why the recording's
    /// outputs for every `link-mapping` step are empty.
    async fn link_mapping(&self, args: &[&str]) -> Vec<String> {
        if args.len() != 2 {
            return Vec::new();
        }
        let mut auto = self.auto.lock().await;
        // `Convert.ToUInt32` on both, inside the `try` at 586: a pair that
        // refuses, or one that overflows `UInt32`, resets the statics and
        // disables the mapping (592–597).
        match (parse_u32(args[0]), parse_u32(args[1])) {
            (Some(x), Some(y)) => {
                auto.x = x;
                auto.y = y;
                auto.enabled = true;
            }
            _ => {
                auto.x = 0;
                auto.y = 0;
                auto.enabled = false;
            }
        }
        Vec::new()
    }

    /// The `link-region` branch of `RunHGCommand` (600–676): the XML file for one
    /// or two words, the URL and `host:port[:name]` forms for three or more, and
    /// the deprecated four-word form behind them.
    async fn link_region(&self, args: &[&str]) -> Vec<String> {
        if args.len() < 3 {
            if args.len() == 1 || args.len() == 2 {
                return self.load_link_file(args).await;
            }
            // 610: `LinkRegionCmdUsage`, which a zero-word `link-region` also
            // reaches — `cmdparams.Length < 3` and neither one nor two.
            return link_region_usage();
        }
        if args[2].starts_with("http") {
            // 615–619: the preferred form.
            return self.run_link_region_command(args).await;
        }
        if args[2].contains(':') {
            // 620–634: split the third word on the colon, splice a third part in
            // behind the address as the remote name, and rebuild the address as
            // a URL. `Split(':')` on `host:port:` yields an empty last part,
            // which `parts.Length > 2` then inserts as an empty remote name.
            let parts: Vec<&str> = args[2].split(':').collect();
            let mut words: Vec<String> = args.iter().map(|word| (*word).to_owned()).collect();
            if parts.len() > 2 {
                words.insert(3, parts[2].to_owned());
            }
            words[2] = format!("http://{}:{}", parts[0], parts[1]);
            let borrowed: Vec<&str> = words.iter().map(String::as_str).collect();
            return self.run_link_region_command(&borrowed).await;
        }
        self.link_region_deprecated(args).await
    }

    /// `RunLinkRegionCommand(string[] cmdparams)` (562–578): the URL form, and the
    /// `host:port[:name]` form once its address has been rebuilt.
    async fn run_link_region_command(&self, args: &[&str]) -> Vec<String> {
        // 567–568: `Convert.ToInt32` then the `uint` cast then `<< 8`, so a
        // negative coordinate wraps and a coordinate past `Int32` refuses. The
        // refusal has no catch of its own here and reaches the dispatcher, with
        // nothing written.
        let coordinate = |word: &str| -> Result<i32, ()> {
            let value = convert_i32(word).map_err(|_| ())?;
            Ok(region_to_world_loc(value as u32) as i32)
        };
        let (xloc, yloc) = match (coordinate(args[0]), coordinate(args[1])) {
            (Ok(xloc), Ok(yloc)) => (xloc, yloc),
            _ => {
                tracing::warn!(
                    "hypergrid console: link-region coordinates are not Int32; the command threw \
                     out of RunLinkRegionCommand (567-568)"
                );
                return Vec::new();
            }
        };
        // 569: the address is the third word, taken as written.
        let server_uri = args[2];
        // 570–571: the words behind the address joined with one space, and `null`
        // when there are none. The null stays a null all the way to the wire:
        // `TryCreateLinkImpl` 319 tests `remoteRegionName != string.Empty`, which
        // a null passes and sets `RegionName` to null, and 84 of the connector
        // assigns that null into the request, where the writer spells it
        // `<value />`. `fixtures/grid/linker.json` steps 13 and 19 record exactly
        // that body for this form, against the sixteen `<string />` bodies the
        // deprecated form and the link-file sections produce (Q37a2b's finding
        // 4); carrying the empty string across for the null made all eighteen
        // differ in that one member.
        let remote_name = (args.len() > 3).then(|| args[3..].join(" "));
        let mut reason = String::new();
        match self
            .linker
            .try_create_link(
                Uuid::nil(),
                xloc,
                yloc,
                remote_name.as_deref(),
                0,
                None,
                Some(server_uri),
                Uuid::nil(),
                &mut reason,
            )
            .await
        {
            Ok(Some(_)) => vec!["Hyperlink established".to_owned()],
            // 574–577: both arms write a line, and the reason is the connector's
            // own `out`, which every refusal path in `finish_link` fills.
            Ok(None) => vec![format!("Failed to link region: {reason}")],
            Err(error) => {
                // The gatekeeper call's socket failures the connector catches and
                // answers false, so this arm is a store failure the pin would
                // throw out of the handler; the lines written before it are none.
                tracing::warn!("hypergrid console: the link failed: {error}");
                Vec::new()
            }
        }
    }

    /// The deprecated `<Xloc> <Yloc> <HostName> <HttpPort> [<LocalName>]` form
    /// (635–674).
    ///
    /// Reached only from [`HypergridConsole::link_region`] at the `else` of
    /// 616–634, which every path into it has passed through the `cmdparams.Length
    /// < 3` guard at 602 — so `args` holds at least three words here and the two
    /// conversions below index it without a bound. The pin's own guard sends a
    /// shorter command to `LoadXmlLinkFile` or to the usage lines, never here.
    ///
    /// `cmdparams[3]` is read inside the `try` at 642, so a three-word command
    /// lands in the `catch` at 651 as .NET's `IndexOutOfRangeException` and its
    /// message is written; so does a coordinate `Convert.ToUInt32` refuses. On
    /// success this branch writes **nothing** — the only thing the `if` at 662
    /// holds is a comment (665–672), the pin's own "What is this?" about the
    /// local name it discards — and neither does a failed link: the `if` has no
    /// `else`.
    async fn link_region_deprecated(&self, args: &[&str]) -> Vec<String> {
        let parsed = (|| {
            let xloc = parse_u32(args[0])?;
            let yloc = parse_u32(args[1])?;
            // 646: `cmdparams[3]`, read before the host name at 647, so a
            // three-word command throws here and not on the host.
            let port = args.get(3).and_then(|word| parse_u32(word))?;
            Some((xloc, yloc, port))
        })();
        let Some((xloc, yloc, port)) = parsed else {
            let message = deprecated_format_message(args);
            let mut out = vec![format!(
                "[HGrid] Wrong format for link-region command: {message}"
            )];
            out.extend(link_region_usage());
            return out;
        };
        // 659–660: the cell coordinates become metres. `RegionToWorldLoc` is a
        // `uint` shift and the cast to `int` at 662 wraps a coordinate whose
        // shift left `i32`.
        let xloc = region_to_world_loc(xloc) as i32;
        let yloc = region_to_world_loc(yloc) as i32;
        let mut reason = String::new();
        match self
            .linker
            .try_create_link(
                Uuid::nil(),
                xloc,
                yloc,
                // 663: `string.Empty`, not null, and no address: the host name
                // and the port go as the two they are, through the
                // eight-argument overload at 276–279, whose null `serverURI` at
                // 278 is this `None`. The empty string is not the null the
                // preferred form's omission leaves, and the two spell differently
                // on the wire — `<string />` here, `<value />` there.
                Some(""),
                port,
                Some(args[2]),
                None,
                Uuid::nil(),
                &mut reason,
            )
            .await
        {
            Ok(_) => {
                tracing::debug!(
                    "hypergrid console: the deprecated link-region form answered without a line, \
                     as at 664-673 (reason: {reason})"
                );
                Vec::new()
            }
            Err(error) => {
                tracing::warn!("hypergrid console: the deprecated link failed: {error}");
                Vec::new()
            }
        }
    }

    /// `LoadXmlLinkFile(string[] cmdparams)` (692–737).
    async fn load_link_file(&self, args: &[&str]) -> Vec<String> {
        let sections = match self.load_link_document(args[0]).await {
            Ok(sections) => sections,
            Err(error) => {
                // 733–736: the `catch` logs `e.ToString()` and writes nothing.
                tracing::error!("hypergrid console: the link file could not be read: {error}");
                return Vec::new();
            }
        };
        let exclude = args.get(1).and_then(|word| exclude_sections(word));
        let mut out = Vec::new();
        for section in &sections {
            if let Some(exclude) = &exclude
                && exclude
                    .iter()
                    .any(|name| name == &section.name.to_lowercase())
            {
                // 716–730: the section is skipped and the file goes on.
                continue;
            }
            match self.read_link_from_config(section, &mut out).await {
                Ok(()) => {}
                Err(error) => {
                    // 733: one section's bad cell stops the rest of the file, as
                    // at the pin, where the throw leaves the `for` loop. The
                    // lines already written stay written.
                    tracing::error!(
                        "hypergrid console: section {} stopped the link file: {error}",
                        section.name
                    );
                    return out;
                }
            }
        }
        out
    }

    /// `ReadLinkFromConfig(IConfig config)` (740–776) over one section.
    async fn read_link_from_config(
        &self,
        section: &Config,
        out: &mut Vec<String>,
    ) -> Result<(), LinkFileError> {
        // 748–753: the six reads, in the pin's order, each a
        // `config.GetString(key, default)` whose default is what the pin passes.
        // A section that carries no `xloc` reads "0" and links at the origin's
        // cell. The seventh key, `localName` and its `""`, is read at 771 and
        // dropped with the variable it is assigned to.
        let read = |key: &str, default: &str| {
            section
                .keys
                .get(key)
                .map(String::as_str)
                .unwrap_or(default)
                .to_owned()
        };
        let (xloc, yloc, external_port, external_host, real_x, real_y) = (
            read("xloc", "0"),
            read("yloc", "0"),
            read("externalPort", "0"),
            read("externalHostName", ""),
            read("real-xloc", "0"),
            read("real-yloc", "0"),
        );
        // The five conversions, each of which throws into the `catch` at 733 and
        // stops the file; the pin reads them in this order, so the key named in
        // the log line is the one that threw first.
        let xloc = parse_u32(&xloc).ok_or(LinkFileError::Convert("xloc"))?;
        let yloc = parse_u32(&yloc).ok_or(LinkFileError::Convert("yloc"))?;
        let external_port =
            parse_u32(&external_port).ok_or(LinkFileError::Convert("externalPort"))?;
        let real_x = parse_u32(&real_x).ok_or(LinkFileError::Convert("real-xloc"))?;
        let real_y = parse_u32(&real_y).ok_or(LinkFileError::Convert("real-yloc"))?;

        let (xloc, yloc) = {
            let auto = self.auto.lock().await;
            if auto.enabled {
                // 755–759: the cell coordinate modulo 100, offset by the mapping's
                // own. Both are `uint` and the addition can wrap.
                (
                    xloc.wrapping_rem(100).wrapping_add(auto.x),
                    yloc.wrapping_rem(100).wrapping_add(auto.y),
                )
            } else {
                (xloc, yloc)
            }
        };

        // 761–763. The subtractions are `uint`, so a difference that goes below
        // zero wraps to a number near 2^32 and fails the test; the rule is not a
        // distance, it is two comparisons that each pass when the difference is
        // small **or** when it went negative and wrapped. Reproduced with
        // `wrapping_sub` rather than reasoned about as a distance.
        let near = (real_x.wrapping_sub(xloc) < REAL_LOC_LIMIT
            || xloc.wrapping_sub(real_x) < REAL_LOC_LIMIT)
            && (real_y.wrapping_sub(yloc) < REAL_LOC_LIMIT
                || yloc.wrapping_sub(real_y) < REAL_LOC_LIMIT);
        if !((real_x == 0 && real_y == 0) || near) {
            // The section is too far from the mapping's coordinate to link, and
            // the pin answers nothing for it.
            return Ok(());
        }
        let xloc = region_to_world_loc(xloc) as i32;
        let yloc = region_to_world_loc(yloc) as i32;
        let mut reason = String::new();
        match self
            .linker
            .try_create_link(
                Uuid::nil(),
                xloc,
                yloc,
                // 769: `string.Empty`, as the deprecated form's, and so the
                // `<string />` spelling and not the preferred form's null.
                Some(""),
                external_port,
                Some(&external_host),
                None,
                Uuid::nil(),
                &mut reason,
            )
            .await
        {
            // 768–771: `TryCreateLink` answered true. The section's `localName` is
            // written into the answered region — `regInfo.RegionName =
            // config.GetString("localName", "")` — and the next statement drops
            // `regInfo`, so the read has no observable effect and the stored row
            // keeps the gatekeeper's own name. The pin's comment at 665–666 asks
            // "What is this?" about the same discard in the deprecated form.
            // Nothing is written to the console.
            Ok(Some(_)) => Ok(()),
            // 773–774: `TryCreateLink` answered false, and `finish_link` has
            // already filled `reason` from the connector's own `out` — the
            // contact failure, a fault's text, or the zero id's. The loop goes on
            // to the next section, as at the pin.
            Ok(None) => {
                out.push(format!("Unable to link {external_host}: {reason}"));
                Ok(())
            }
            // A throw out of `TryCreateLink` leaves the `for` loop at 713–731 and
            // lands in the `catch` at 733, so the lines already written stay
            // written and the rest of the file is not read.
            Err(error) => Err(LinkFileError::Store(error.to_string())),
        }
    }

    /// Read, decode and walk the document `cmdparams[0]` names (697), under
    /// [`LINKFILE_SECONDS`], the figure [`HypergridConsole::linkfile_deadline`]
    /// carries.
    ///
    /// The deadline covers the read and the parse and not the links: a section
    /// whose `link_region` call is slow is bounded by the connector's own
    /// `HYPERGRID_CALL_TIMEOUT`, which is the same ten seconds, and a file of
    /// [`LINKFILE_ENTRIES`] sections would otherwise be refused for the sum of
    /// bounds it was never given. The pin's unbounded work is the reader's, and
    /// that is what this bounds.
    async fn load_link_document(&self, source: &str) -> Result<Vec<Config>, LinkFileError> {
        let load = tokio::time::timeout(self.linkfile_deadline, async {
            let bytes = self.read_source(source).await?;
            parse_link_file(&bytes)
        });
        let sections = match load.await {
            Ok(result) => result?,
            Err(_) => {
                // The readout names the allowance in force, which is
                // [`LINKFILE_SECONDS`] for every console the server builds; the
                // figure a test gives the constructor changes when the expiry
                // lands and not what the bound is.
                ferroan_diag::refuse(
                    HYPERGRID_LINKFILE_SECONDS,
                    Kind::Hard,
                    self.linkfile_deadline.as_secs(),
                    self.linkfile_deadline.as_secs(),
                    "hypergrid",
                );
                return Err(LinkFileError::Timeout);
            }
        };
        if sections.len() > LINKFILE_ENTRIES {
            ferroan_diag::refuse(
                HYPERGRID_LINKFILE_ENTRIES,
                Kind::Hard,
                LINKFILE_ENTRIES as u64,
                sections.len() as u64,
                "hypergrid",
            );
            return Err(LinkFileError::Entries(sections.len()));
        }
        Ok(sections)
    }

    /// The document behind one argument (697): an `http` or `https` URI is
    /// fetched, a `file` URI or anything else is a path.
    ///
    /// `XmlReader.Create(string)` takes a path or a URI, and .NET's `Uri` accepts
    /// a scheme list of its own; the test here is the scheme this reader can act
    /// on, and everything else falls to the path arm, whose open then fails and
    /// lands in the `catch` at 733 — what .NET answers for a scheme it cannot
    /// open.
    async fn read_source(&self, source: &str) -> Result<Vec<u8>, LinkFileError> {
        match url::Url::parse(source) {
            Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => self.fetch(&parsed).await,
            Ok(parsed) if parsed.scheme() == "file" => {
                let path = parsed
                    .to_file_path()
                    .map_err(|_| LinkFileError::Unreadable(source.to_owned()))?;
                self.reads.read(&path).await
            }
            // A relative path, a Windows path and a text `new Uri` refuses all
            // land here, and so does a scheme this reader has no arm for.
            _ => self.reads.read(std::path::Path::new(source)).await,
        }
    }

    /// Fetch one URI, bounded while it streams.
    async fn fetch(&self, url: &url::Url) -> Result<Vec<u8>, LinkFileError> {
        let Some(http) = self.http.as_ref() else {
            // No client was built at startup, so the request cannot be sent.
            // The pin's per-call build throws here and its `catch` at
            // 733–736 logs the text and writes nothing to the console, which
            // is the same answer as any other fetch failure.
            return Err(LinkFileError::Fetch(
                "no HTTP client could be built".to_owned(),
            ));
        };
        let mut response = http
            .get(url.clone())
            .send()
            .await
            .map_err(|error| LinkFileError::Fetch(error.to_string()))?;
        // The status is read before the body, which is the pin's own order: 697
        // hands the URI to `XmlReader.Create`, and a server answering 404 throws
        // there rather than at the parse, so no section of a document the server
        // refused runs. The body of an error response is the server's error page
        // and not the operator's file, and reading it would spend the deadline on
        // bytes the pin never parses. Measured at the pin over loopback with one
        // valid document served twice, once as 200 and once as 404: the 200 read
        // its section and the 404 threw before any of it ran.
        if !response.status().is_success() {
            return Err(LinkFileError::Status(response.status().as_u16()));
        }
        // The declared length is checked before a byte is read, and that is the
        // arm which catches a server declaring a body past the allowance: the
        // refusal names the declared figure and none of the body is read.
        //
        // It is not the arm which catches a server lying about a *small* one.
        // HTTP/1.1's decoder ends a body at the length it was given, so the bytes
        // written behind a small declaration are never read and the cap below has
        // nothing to catch — `a_small_declaration_hides_the_bytes_behind_it_from_the_streaming_cap`
        // witnesses that. What the cap below bounds is the bodies that carry no
        // declared length at all: a chunked one, or one read to the end of the
        // connection.
        if let Some(declared) = response.content_length()
            && declared > LINKFILE_BYTES as u64
        {
            refuse_bytes(declared);
            return Err(LinkFileError::TooLarge);
        }
        let mut held = Vec::new();
        loop {
            let Some(chunk) = response
                .chunk()
                .await
                .map_err(|error| LinkFileError::Fetch(error.to_string()))?
            else {
                break;
            };
            if held.len() + chunk.len() > LINKFILE_BYTES {
                refuse_bytes((held.len() + chunk.len()) as u64);
                return Err(LinkFileError::TooLarge);
            }
            held.extend_from_slice(&chunk);
        }
        Ok(held)
    }
}

/// Why a link file could not be read, parsed, or applied.
#[derive(Debug, thiserror::Error)]
pub enum LinkFileError {
    #[error("the link file could not be read: {0}")]
    Unreadable(String),
    #[error("the link file could not be fetched: {0}")]
    Fetch(String),
    #[error("the server answered the link file with {0}")]
    Status(u16),
    #[error("the link file is larger than the {LINKFILE_BYTES}-byte allowance")]
    TooLarge,
    #[error("the link file took longer than the {LINKFILE_SECONDS}-second allowance")]
    Timeout,
    /// A read is already outstanding on the one worker, or the worker cannot be
    /// handed one. Ferroan's own refusal and not the pin's: the pin's console is
    /// one thread and has no such slot. It lands in the same `catch` at
    /// 733–736 as every other read failure, which logs and writes nothing.
    #[error("another link file read is still outstanding")]
    Busy,
    #[error("the link file names {0} sections, more than the {LINKFILE_ENTRIES} allowed")]
    Entries(usize),
    #[error("the document is not the Nini XML this reader reads")]
    Malformed,
    #[error("the document carries a document type declaration")]
    DocumentType,
    #[error("the document broke one of the shared reader's bounds")]
    Limited,
    #[error("the section's {0} key is not a number")]
    Convert(&'static str),
    #[error("the section could not be linked: {0}")]
    Store(String),
}

/// The `excludelist:` argument (701–711): lower-cased, the twelve-character
/// prefix removed and split on `;`. Any other second word leaves
/// `excludeSections` null and the file is read with no exclusions, and an
/// `excludelist:` with nothing behind it splits to one empty string, which
/// matches no section name but the empty one.
fn exclude_sections(word: &str) -> Option<Vec<String>> {
    let lowered = word.to_lowercase();
    if !lowered.starts_with(EXCLUDE_PREFIX) {
        return None;
    }
    Some(
        lowered[EXCLUDE_PREFIX.len()..]
            .split(';')
            .map(str::to_owned)
            .collect(),
    )
}

/// The four usage lines `LinkRegionCmdUsage` (779–785) writes.
fn link_region_usage() -> Vec<String> {
    vec![
        "Usage: link-region <Xloc> <Yloc> <ServerURI> [<RemoteRegionName>]".to_owned(),
        "Usage (deprecated): link-region <Xloc> <Yloc> <HostName>:<HttpPort>[:<RemoteRegionName>]"
            .to_owned(),
        "Usage (deprecated): link-region <Xloc> <Yloc> <HostName> <HttpPort> [<LocalName>]"
            .to_owned(),
        "Usage: link-region <URI_of_xml> [<exclude>]".to_owned(),
    ]
}

/// The message the deprecated form's `catch` writes (651–656):
/// `"[HGrid] Wrong format for link-region command: " + e.Message`, where `e` is
/// the first exception the `try` at 642–650 threw. The three it can throw are
/// .NET's own and `fixtures/grid/linker.json` carries each one's text: the array
/// bound for a three-word command, and the two [`convert_u32`] shapes for a
/// coordinate that is not a number or is outside `UInt32`.
fn deprecated_format_message(args: &[&str]) -> String {
    // 644–647 evaluate `cmdparams[0]`, `[1]`, `[3]` and then `[2]`, in that
    // order, and an index past the end and a word that is not a number throw
    // from the same line. So the two compete per index rather than the length
    // being settled first: `link-region abc 2 host` reports a format, because
    // 644 runs and throws before 646 ever indexes `[3]`, while
    // `link-region 2 3 host` reports the bound, because all three conversions
    // pass and 646 is the first line to reach past the end. `[2]` at 647 is a
    // plain string assignment and throws nothing, and it is reached only once
    // `[3]` has, so it needs no arm here.
    for index in [0usize, 1, 3] {
        let Some(word) = args.get(index) else {
            return "Index was outside the bounds of the array.".to_owned();
        };
        if parse_u32(word).is_none() {
            return convert_to_uint32_message(word);
        }
    }
    String::new()
}

/// `Convert.ToUInt32(string)`'s exception message for one word, in the text
/// .NET 10 writes. A word that parses answers an empty string here and never
/// reaches a console line.
fn convert_to_uint32_message(word: &str) -> String {
    match convert_u32(word) {
        Ok(_) => String::new(),
        Err(ConvertError::Format) => {
            format!("The input string '{word}' was not in a correct format.")
        }
        Err(ConvertError::Overflow) => {
            "Value was either too large or too small for a UInt32.".to_owned()
        }
    }
}

/// Report one byte allowance against its bound.
fn refuse_bytes(observed: u64) {
    ferroan_diag::refuse(
        HYPERGRID_LINKFILE_BYTES,
        Kind::Hard,
        LINKFILE_BYTES as u64,
        observed,
        "hypergrid",
    );
}

/// Link-file reads one console may have outstanding at once,
/// [`HYPERGRID_LINKFILE_IO`].
const LINKFILE_IO_SLOTS: u64 = 1;

/// One console's slot for its link-file read, and the worker that performs it.
///
/// Per console and not per process. The server builds one console
/// (`crates/ferroan-robust/src/console_wiring.rs` 97), so in production this is
/// one thread either way; per console, a read stalled in one console cannot
/// refuse the reads of another, which is what makes the stall below testable in a
/// suite whose other cases read link files from paths.
///
/// Dropping the console drops the worker's end of the channel, the loop ends and
/// the thread exits. A read the worker is inside when that happens finishes,
/// releases its slot and sends its answer to a receiver that is gone.
struct ReadSlot {
    /// Held from the moment a read is handed to the worker until that read
    /// returns.
    ///
    /// Not until the caller gives up: an expired [`LINKFILE_SECONDS`] deadline
    /// releases the caller and leaves the worker where it is, and the slot is
    /// what keeps a stalled path from being retried into a read per attempt.
    held: Arc<AtomicBool>,
    /// The worker's end of the channel, started on the first read.
    worker: OnceLock<std::sync::mpsc::Sender<ReadJob>>,
}

impl ReadSlot {
    fn new() -> Self {
        Self {
            held: Arc::new(AtomicBool::new(false)),
            worker: OnceLock::new(),
        }
    }

    /// Read at most [`LINKFILE_BYTES`] through this console's worker, reporting
    /// the refusal at the byte that crossed it rather than after the whole file.
    ///
    /// The caller's deadline is [`HypergridConsole::load_link_document`]'s, and it
    /// bounds this wait: when it expires the caller returns and the worker carries
    /// on holding the slot, which is the isolation the worker exists for.
    async fn read(&self, path: &std::path::Path) -> Result<Vec<u8>, LinkFileError> {
        let Some(guard) = self.try_hold() else {
            refuse_read_slot();
            return Err(LinkFileError::Busy);
        };
        let (reply, answer) = tokio::sync::oneshot::channel();
        let job = (path.to_path_buf(), guard, reply);
        let handed = match self.worker_tx() {
            Ok(tx) => tx.send(job).is_ok(),
            // The thread could not be started. `job` is dropped here, which
            // releases the slot it holds.
            Err(_) => false,
        };
        if !handed {
            refuse_read_slot();
            return Err(LinkFileError::Busy);
        }
        match answer.await {
            Ok(result) => result,
            // The worker ended between the hand-off and the answer.
            Err(_) => {
                refuse_read_slot();
                Err(LinkFileError::Busy)
            }
        }
    }

    fn try_hold(&self) -> Option<ReadGuard> {
        if self
            .held
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            Some(ReadGuard {
                held: Arc::clone(&self.held),
            })
        } else {
            None
        }
    }

    /// This console's one worker thread, started on the first read.
    ///
    /// It sits outside the runtime on purpose. A read through `tokio::fs` runs on
    /// the runtime's blocking pool, and the pool's `Drop` joins every worker
    /// (`tokio-1.54.1/src/runtime/blocking/pool.rs`, `BlockingPool::shutdown`), so
    /// one operator's path on a stalled mount would hold server shutdown open past
    /// [`LINKFILE_SECONDS`] — the bound whose whole job is to end the wait. On its
    /// own thread the operating system's open and read are the runtime's business
    /// no longer, and shutdown completes with the read still outstanding.
    ///
    /// What that costs is named rather than hidden: a read that never returns keeps
    /// this one thread until the console is dropped, because bounding a blocking
    /// call with no way to cancel it is not possible from safe code. The thread is
    /// one per console, the slot refuses every read behind it under
    /// [`HYPERGRID_LINKFILE_IO`], and the process reclaims the descriptor and the
    /// memory when it exits.
    fn worker_tx(&self) -> Result<&std::sync::mpsc::Sender<ReadJob>, LinkFileError> {
        if let Some(tx) = self.worker.get() {
            return Ok(tx);
        }
        let (tx, rx) = std::sync::mpsc::channel::<ReadJob>();
        std::thread::Builder::new()
            .name("ferroan-hg-linkfile".to_owned())
            .spawn(move || {
                while let Ok((path, guard, reply)) = rx.recv() {
                    let result = read_bounded_sync(&path);
                    // Released before the answer is attempted, so a caller whose
                    // deadline already expired does not hold the slot either.
                    drop(guard);
                    // A caller that gave up has dropped its end; the read still
                    // happened and the slot is already released.
                    let _ = reply.send(result);
                }
            })
            .map_err(|_| LinkFileError::Busy)?;
        // A racing starter keeps the stored sender; dropping this one ends the
        // spare thread, which then sees a closed channel and returns.
        if let Err(spare) = self.worker.set(tx) {
            drop(spare);
        }
        self.worker.get().ok_or(LinkFileError::Busy)
    }
}

/// Holds one console's read slot until the read it stands for ends, however the
/// read ended.
struct ReadGuard {
    held: Arc<AtomicBool>,
}

impl Drop for ReadGuard {
    fn drop(&mut self) {
        self.held.store(false, Ordering::Release);
    }
}

/// Report the slot refusal, which is also the answer for a read the worker
/// cannot be handed at all.
fn refuse_read_slot() {
    ferroan_diag::refuse(
        HYPERGRID_LINKFILE_IO,
        Kind::Hard,
        LINKFILE_IO_SLOTS,
        LINKFILE_IO_SLOTS.saturating_add(1),
        "hypergrid",
    );
}

/// One read: the path, the slot it holds, and where the answer goes.
type ReadJob = (
    std::path::PathBuf,
    ReadGuard,
    tokio::sync::oneshot::Sender<Result<Vec<u8>, LinkFileError>>,
);

/// The bounded read itself, on the worker's own thread and with the standard
/// library's blocking calls: nothing here is the runtime's to wait for.
fn read_bounded_sync(path: &std::path::Path) -> Result<Vec<u8>, LinkFileError> {
    use std::io::Read;
    let mut file =
        std::fs::File::open(path).map_err(|error| LinkFileError::Unreadable(error.to_string()))?;
    let mut held = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = file
            .read(&mut chunk)
            .map_err(|error| LinkFileError::Unreadable(error.to_string()))?;
        if read == 0 {
            break;
        }
        if held.len() + read > LINKFILE_BYTES {
            refuse_bytes((held.len() + read) as u64);
            return Err(LinkFileError::TooLarge);
        }
        held.extend_from_slice(&chunk[..read]);
    }
    Ok(held)
}

/// Decode a link file's bytes and walk them the way the pin's reader walks a
/// library file, then refuse the document type declaration this reader
/// prohibits.
fn parse_link_file(bytes: &[u8]) -> Result<Vec<Config>, LinkFileError> {
    let text = library::decode_library_text(bytes).map_err(map_library_error)?;
    if has_document_type(&text) {
        // 697: `XmlReader.Create`'s default `DtdProcessing.Prohibit` throws here,
        // into the `catch` at 733. A library document's declaration is allowed
        // because the library service hands `XmlConfigSource` a path; a link
        // file's is not, and the two differ on exactly this point.
        return Err(LinkFileError::DocumentType);
    }
    library::parse_nini_named(&text).map_err(map_library_error)
}

/// A shared-reader refusal carries no id of its own: the bound that fired
/// already reported under its `library.*` id at the point it was seen.
fn map_library_error(error: LibraryError) -> LinkFileError {
    match error {
        LibraryError::TooLarge => LinkFileError::Limited,
        LibraryError::Malformed | LibraryError::Missing | LibraryError::Io => {
            LinkFileError::Malformed
        }
    }
}

/// Whether a document carries a `<!DOCTYPE` declaration outside a comment or a
/// CDATA section.
///
/// The literal cannot appear inside an attribute value the reader would accept —
/// a `<` there is the invalid attribute character the probe `cdata` records — so
/// the only place a `<!DOCTYPE` in the text is not a declaration is a comment or
/// a CDATA section, and this skips both. XML is case-sensitive about the keyword,
/// and the pin's reader says so when it is not one (`entity-outside-doctype` in
/// `fixtures/nini/round.txt`: "The expected token is 'DOCTYPE'"), so the match is
/// exact.
fn has_document_type(text: &str) -> bool {
    const DOCTYPE: &str = "<!DOCTYPE";
    let mut index = 0usize;
    while index < text.len() {
        // Step to the next `<`. Every byte of a tag that is none of the three
        // below is then examined in turn, so the scan cannot stand still on a
        // `<` it has already looked at.
        let Some(step) = text[index..].find('<') else {
            return false;
        };
        index += step;
        let rest = &text[index..];
        // The resume point is past the terminator actually matched, not past the
        // opening tag: `close` is already an offset into `rest`, so adding the
        // opening's length here lands one byte past a comment's `-->` and six
        // past a CDATA section's `]]>`. That byte is either the first of a
        // multi-byte character, which puts `index` on a continuation byte and
        // `text[index..]` panics on outside input, or the `<` of a declaration
        // written straight after the terminator, which the scan then never sees
        // and the declaration goes unread — the one thing this function is for.
        if let Some(close) = rest.strip_prefix("<!--").and_then(|_| rest.find("-->")) {
            index += close + "-->".len();
            continue;
        }
        if let Some(close) = rest
            .strip_prefix("<![CDATA[")
            .and_then(|_| rest.find("]]>"))
        {
            index += close + "]]>".len();
            continue;
        }
        if rest.starts_with(DOCTYPE) {
            return true;
        }
        index += 1;
    }
    false
}

#[cfg(test)]
mod tests;
