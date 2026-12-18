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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementCommands.cs
//     (Initialise 51-84, consoleSetTerrainTexture 89-127,
//      consoleSetTerrainPBR 128-165, consoleSetWaterHeight 166-188,
//      consoleSetTerrainHeights 189-243, ShowEstatesCommand 245-263)
//   Source/OpenSim.Framework.Console/CommandConsole.cs
//     (AddCommand 290-330, ResolveCommand 422-463, ProcessTreeLevel 545-589,
//      Parser.Parse 663-717)
//   Source/OpenSim.Framework/RegionSettings.cs (the properties the four setters
//     assign, 225-347)
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/
//     UserManagementModule.cs (GetUserName 399-404)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The argument grammar and the owner name's unknown-id text are measured, not
// read: the `console` group of fixtures/region-write carries the pin's own
// answers for the five commands' argument parses and for `estate show`'s report,
// generated at that pin through tools/region-write-oracle. The help tree is read
// and not measured — the group carries no help row and no oracle runs the pin's
// `AddCommand` and `ProcessTreeLevel` — so `ESTATE_CONSOLE_HELP` cites
// `EstateManagementCommands.cs` 51-84 and `CommandConsole.cs` 545-589 as its
// source, and the dispatch test counts what the served payload carries.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's estate console commands (Q727).
//!
//! `EstateManagementCommands.Initialise` (`EstateManagementCommands.cs` 51-84)
//! registers five commands on the region's console: `set terrain texture`,
//! `set terrain pbr`, `set terrain heights`, `set water height` and
//! `estate show`. This module is that registration and the argument side of
//! the five handlers; [`ferroan_scene::estate_console`] is the assignment they
//! make, and the region's write worker
//! ([`crate::region_info_write::write_console_job`]) runs their tail.
//!
//! # What the pin does that Ferroan cannot
//!
//! Every handler reads `args[3]` and further arguments **before** it looks at
//! `args.Length` (91-94, 130-133, 168-171, 191-195), so a short command throws
//! `IndexOutOfRangeException`, and `int.Parse`, `float.Parse` and `double.Parse`
//! on a bad argument throw too. That throw is TB219 and it is the observed
//! outcome; a Rust console has no `IndexOutOfRangeException` to show, so
//! [question 19 of the plan](../../../docs/plans/PHASE5-LAND-ESTATES-GROUPS.md)
//! decided what Ferroan prints instead: **the command's usage line, and the
//! console keeps running.** The usage line is the pin's own `shorthelp`
//! argument for that command (56, 63, 70, 77, 83), which is the string
//! `CommandConsole` serves as `HelpText` and the string an operator who typed
//! `help` would have read.
//!
//! Two consequences of the pin's read order are kept, because they decide which
//! arguments a mismatched coordinate excuses:
//!
//! - the two region coordinates are parsed at 93-94, 132-133, 170-171 and
//!   194-195, **before** the filter at 96-99 and friends, so a bad `<x>` throws
//!   even when `<y>` would have matched and even when the region is not the one
//!   being addressed;
//! - the corner, the texture id and the two heights are parsed at 100-101,
//!   139-140, 177 and 201-203, **after** it, so a command whose coordinates do
//!   not name this region never parses them and a bad corner or height is not
//!   an error there.
//!
//! `set terrain heights` is the one that shows both: `<min>` and `<max>` are
//! read as strings at 192-193 and parsed at 202-203, inside the filter, so `abc`
//! is a usage line on this region and nothing at all on another. The pair of rows
//! is `console heights bad_min -> EX:FormatException … tail=` and
//! `console heights bad_min_off_region -> ok … tail=`, the same `0|abc|10` at x
//! 1000 and at x 1001.
//!
//! # What the four setters print
//!
//! Nothing. The handlers assign, save, fire the trigger and resend the
//! handshake, and none of them calls `MainConsole.Instance.Output` (89-243);
//! the only console text in the file is `ShowEstatesCommand`'s report (247-262).
//! A handler therefore answers the empty string and
//! [`ferroan_log`'s console](../../../crates/ferroan-log/src/console.rs) pushes
//! no line for it, which is the pin's silence and not a Ferroan blank row.
//!
//! # The owner name
//!
//! `estate show` prints `m_module.UserManager.GetUserName(es.EstateOwner)`
//! (260), and `UserManager` is the scene's `IUserManagement`
//! (`EstateManagementModule.cs` 52, 120). Ferroan ports no
//! user-management module, so [`EstateConsole::owner_names`] is the seam and a
//! region that installs none gets the answer
//! `UserManagementModule.GetUserName` gives for an id it holds no user for:
//! `UnknownUMM2 <uuid>` (403). The pin's own text for both branches is in the
//! `console` fixture group, so the format is measured even where the source of
//! the name is not ported. [docs/found/Q727.md](../../../docs/found/Q727.md)
//! records that as the row's open question.
//!
//! # Bounds
//!
//! There is no new bound and no limit id goes with one, for the reason
//! [`crate::teleport_console`] gives for its handle: an argument here is an
//! identifier or a number, not a size, and every parse bounds the value it
//! answers. The text itself is bounded before it reaches this module by the
//! console's own HTTP body, and the commands are behind `[Network]
//! ConsoleUser`. The one size this row does queue is a job, and
//! [`WRITE_QUEUE`](crate::region_info_write::WRITE_QUEUE)'s `region.info-writes`
//! readout already bounds it.

use std::sync::Arc;

use tokio::sync::mpsc;
use uuid::Uuid;

use ferroan_scene::{ConsoleRegion, ConsoleWrite, TerrainFrame};

use crate::region_info_write::{RegionWriteJob, WRITE_QUEUE, dotnet_trim, parse_double_en_us};
use crate::xmlrpc::parse_uuid_head;

/// The five help fragments the console serves with the session, one per
/// registration and in the order `Initialise` (51-84) registers them.
///
/// One fragment each and not this module's whole tree five times over, because
/// `ferroan-log`'s `command_help` concatenates every registration's fragment
/// onto the console's built-in tree (`crates/ferroan-log/src/console.rs`
/// 169-180) and the grid's six commands already follow that shape
/// (`crates/ferroan-services/src/grid/console.rs` 111-136). The pin registers
/// five commands and `ProcessTreeLevel` (545-589) writes one node under their
/// words, so an operator's `help` carries each of the five once; the dispatch
/// test counts the occurrences rather than asking whether the tree is in there,
/// which one copy and five copies both answer.
///
/// The shape is `CommandConsole.ProcessTreeLevel`'s (545-589): one command under
/// its words, `Module` the registration's category (55-83 pass `"Regions"` and
/// `"Estates"` as the `category` argument, which `SceneBase.AddCommand` hands to
/// `Commands.AddCommand` as the module name, `SceneBase.cs` 583-593), `Shared`
/// false (`EstateManagementModule` is an `INonSharedRegionModule`, 46), and the
/// pin's own `shorthelp` and `longhelp` text as `HelpText` and `LongHelp`. The
/// angle brackets are the pin's: `CreateTextNode` escapes them, so an operator's
/// `help` reads `<number>` and not a tag.
const TEXTURE_HELP: &str = r#"<Level Name="set"><Level Name="terrain"><Level Name="texture"><Command><Module>Regions</Module><Shared>False</Shared><HelpText>set terrain texture</HelpText><LongHelp>Sets the terrain &lt;number&gt; to &lt;uuid&gt;, if &lt;x&gt; or &lt;y&gt; are specified, it will only set it on regions with a matching coordinate. Specify -1 in &lt;x&gt; or &lt;y&gt; to wildcard that coordinate.</LongHelp><Description></Description></Command></Level></Level></Level>"#;
const PBR_HELP: &str = r#"<Level Name="set"><Level Name="terrain"><Level Name="pbr"><Command><Module>Regions</Module><Shared>False</Shared><HelpText>set terrain pbr</HelpText><LongHelp>Sets the pbr &lt;number&gt; to &lt;uuid&gt;, if &lt;x&gt; or &lt;y&gt; are specified, it will only set it on regions with a matching coordinate. Specify -1 in &lt;x&gt; or &lt;y&gt; to wildcard that coordinate.</LongHelp><Description></Description></Command></Level></Level></Level>"#;
const HEIGHTS_HELP: &str = r#"<Level Name="set"><Level Name="terrain"><Level Name="heights"><Command><Module>Regions</Module><Shared>False</Shared><HelpText>set terrain heights</HelpText><LongHelp>Sets the terrain texture heights on corner #&lt;corner&gt; to &lt;min&gt;/&lt;max&gt;, if &lt;x&gt; or &lt;y&gt; are specified, it will only set it on regions with a matching coordinate. Specify -1 in &lt;x&gt; or &lt;y&gt; to wildcard that coordinate. Corner # SW = 0, NW = 1, SE = 2, NE = 3, all corners = -1.</LongHelp><Description></Description></Command></Level></Level></Level>"#;
const WATER_HELP: &str = r#"<Level Name="set"><Level Name="water"><Level Name="height"><Command><Module>Regions</Module><Shared>False</Shared><HelpText>set water height</HelpText><LongHelp>Sets the water height in meters.  If &lt;x&gt; and &lt;y&gt; are specified, it will only set it on regions with a matching coordinate. Specify -1 in &lt;x&gt; or &lt;y&gt; to wildcard that coordinate.</LongHelp><Description></Description></Command></Level></Level></Level>"#;
const SHOW_HELP: &str = r#"<Level Name="estate"><Level Name="show"><Command><Module>Estates</Module><Shared>False</Shared><HelpText>estate show</HelpText><LongHelp>Shows all estates on the simulator.</LongHelp><Description></Description></Command></Level></Level>"#;

pub const ESTATE_CONSOLE_HELP: [&str; 5] =
    [TEXTURE_HELP, PBR_HELP, HEIGHTS_HELP, WATER_HELP, SHOW_HELP];

/// The usage line each command answers with, and the only text a setter ever
/// prints. These are the pin's own `shorthelp` arguments (56, 63, 70, 77, 83),
/// which is what [question 19](../../../docs/plans/PHASE5-LAND-ESTATES-GROUPS.md)
/// means by "the command's usage line".
pub const TEXTURE_USAGE: &str = "set terrain texture <number> <uuid> [<x>] [<y>]";
/// `set terrain pbr <number> <uuid> [<x>] [<y>]` (63).
pub const PBR_USAGE: &str = "set terrain pbr <number> <uuid> [<x>] [<y>]";
/// `set terrain heights <corner> <min> <max> [<x>] [<y>]` (70).
pub const HEIGHTS_USAGE: &str = "set terrain heights <corner> <min> <max> [<x>] [<y>]";
/// `set water height <height> [<x>] [<y>]` (77).
pub const WATER_USAGE: &str = "set water height <height> [<x>] [<y>]";
/// `estate show` (83). It takes no argument, so there is no form to get wrong
/// and the command never answers this.
pub const SHOW_USAGE: &str = "estate show";

/// The words each command is registered under. `ferroan-log`'s console matches
/// a command by prefix and hands the handler the words after them
/// (`console.rs` 463-482), so these are the pin's command strings with the
/// split `Parser.Parse` would have made of them (663-717).
const TEXTURE_WORDS: &[&str] = &["set", "terrain", "texture"];
/// 62-67.
const PBR_WORDS: &[&str] = &["set", "terrain", "pbr"];
/// 69-74.
const HEIGHTS_WORDS: &[&str] = &["set", "terrain", "heights"];
/// 76-80.
const WATER_WORDS: &[&str] = &["set", "water", "height"];
/// 82-83, the one command registered under two words.
const SHOW_WORDS: &[&str] = &["estate", "show"];

/// What a console call reads: the region's own state and the queue its writes
/// join.
///
/// [`Self::owner_names`] is `None` when the region ports no user-management
/// module, which is every region today; see the module note.
pub struct EstateConsole {
    jobs: mpsc::Sender<RegionWriteJob>,
    frame: Arc<TerrainFrame>,
    owner_names: Option<Arc<dyn Fn(Uuid) -> Option<String> + Send + Sync>>,
}

impl Clone for EstateConsole {
    fn clone(&self) -> Self {
        Self {
            jobs: self.jobs.clone(),
            frame: Arc::clone(&self.frame),
            owner_names: self.owner_names.clone(),
        }
    }
}

impl EstateConsole {
    /// One console surface over the region's write queue, the frame and the
    /// owner-name seam.
    pub fn new(
        jobs: mpsc::Sender<RegionWriteJob>,
        frame: Arc<TerrainFrame>,
        owner_names: Option<Arc<dyn Fn(Uuid) -> Option<String> + Send + Sync>>,
    ) -> Self {
        Self {
            jobs,
            frame,
            owner_names,
        }
    }
}

/// Registers the five commands on the remote console, the way `main.rs`
/// registers `monitor report` and `teleport`: unconditionally, because
/// `SceneBase.AddCommand` (583-593) registers them whenever a console exists
/// and the pin's own guard is `MainConsole.Instance is null`, which is Ferroan's
/// `[Network] ConsoleUser` being unset.
pub fn register_estate_console_commands(log_guard: &ferroan_log::Guard, console: EstateConsole) {
    let texture = console.clone();
    log_guard.register_console_command(TEXTURE_WORDS, TEXTURE_HELP, move |args| {
        set_terrain(&texture, args, false)
    });
    let pbr = console.clone();
    log_guard.register_console_command(PBR_WORDS, PBR_HELP, move |args| {
        set_terrain(&pbr, args, true)
    });
    let heights = console.clone();
    log_guard.register_console_command(HEIGHTS_WORDS, HEIGHTS_HELP, move |args| {
        set_heights(&heights, args)
    });
    let water = console.clone();
    log_guard
        .register_console_command(WATER_WORDS, WATER_HELP, move |args| set_water(&water, args));
    let show = console.clone();
    log_guard
        .register_console_command(SHOW_WORDS, SHOW_HELP, move |args| show_estates(&show, args));
}

/// What a command's arguments and the region's coordinates decide: the pin's
/// three outcomes and nothing else.
///
/// This is the shape the `console` fixture group replays, because the pin's
/// handlers run under a reflection call and answer only with "it returned", "it
/// threw" or "it never got that far". A [`Decision::Usage`] is TB219's throw
/// answered the way question 19 decided; a [`Decision::Skipped`] is the pin's
/// silent no-match at 96-99 and its friends — the handler runs on to nothing and
/// prints nothing, so the row's save, trigger and handshake counts are all zero;
/// a [`Decision::Write`] is the assignment whose tail runs to the end.
#[derive(Clone, Debug, PartialEq)]
enum Decision {
    /// The command's usage line: a short argument, a coordinate that will not
    /// parse, or a corner, id or height that will not parse.
    Usage(&'static str),
    /// The coordinates name another region (96-99).
    Skipped,
    /// Queue this assignment, then save and resend the handshake.
    Write(ConsoleWrite),
}

/// Answers a decision: a usage line as the handler's own text, a skip as the
/// pin's silence, a write as the queue's answer.
fn run(console: &EstateConsole, decision: Decision) -> String {
    match decision {
        Decision::Usage(text) => text.to_owned(),
        Decision::Skipped => String::new(),
        Decision::Write(write) => queue(console, write),
    }
}

/// `consoleSetTerrainTexture` (89-127) and `consoleSetTerrainPBR` (128-165),
/// the two handlers that differ only in the property they assign.
///
/// `args` are the words after the registered three, so `args[0]` is the pin's
/// `args[3]`: the `<number>`, the `<uuid>` and at most one `<x>` and `<y>`.
///
/// The region is read **before** the arguments are decided, which is the one
/// place this module cannot follow the pin's order: 91-94 parse first and 96
/// reads the region after, so on the pin a short command throws whatever the
/// scene says. Ferroan's scene can be gone and this read is where that shows;
/// the divergence is the error path only, and [docs/found/Q727.md] records it.
fn set_terrain(console: &EstateConsole, args: &[&str], pbr: bool) -> String {
    let region = match read_region(console) {
        Ok(region) => region,
        Err(text) => return text,
    };
    run(console, terrain_decision(args, pbr, region.location))
}

/// `consoleSetTerrainHeights` (189-243). See [`set_terrain`] on the read order.
fn set_heights(console: &EstateConsole, args: &[&str]) -> String {
    let region = match read_region(console) {
        Ok(region) => region,
        Err(text) => return text,
    };
    run(console, heights_decision(args, region.location))
}

/// `consoleSetWaterHeight` (166-188). See [`set_terrain`] on the read order.
fn set_water(console: &EstateConsole, args: &[&str]) -> String {
    let region = match read_region(console) {
        Ok(region) => region,
        Err(text) => return text,
    };
    run(console, water_decision(args, region.location))
}

/// The decision for the two texture commands.
///
/// 91-92 read `args[3]` and `args[4]` before anything looks at the length, so a
/// command with fewer than both throws; 93-94 parse the two coordinates *before*
/// the filter at 96-99, so a bad one throws whatever the other says and whatever
/// region the command names; 96-99 then filter, `-1` wildcarding a coordinate and
/// otherwise the command naming this region only when both match — `RegionLocX`
/// and `RegionLocY` are `uint` (`RegionInfo.cs` 397-412) and a parsed coordinate
/// is an `int`, so the comparison is the `long` one C#'s numeric promotion makes
/// of them. Only inside the filter do 100-101 and 139-140 parse the corner and
/// the id, so a command aimed at another region never parses them.
fn terrain_decision(args: &[&str], pbr: bool, location: [u32; 2]) -> Decision {
    // The two commands answer with their own shorthelp (56, 63), so the choice
    // is made once here rather than at every return.
    let usage = if pbr { PBR_USAGE } else { TEXTURE_USAGE };
    let (Some(number), Some(texture)) = (args.first(), args.get(1)) else {
        return Decision::Usage(usage);
    };
    let (Some(x), Some(y)) = (optional_int(args.get(2)), optional_int(args.get(3))) else {
        return Decision::Usage(usage);
    };
    if !addresses(location, x, y) {
        return Decision::Skipped;
    }
    let Some(corner) = parse_int(number) else {
        return Decision::Usage(usage);
    };
    let Some(id) = parse_uuid_head(texture) else {
        return Decision::Usage(usage);
    };
    Decision::Write(ConsoleWrite::Texture {
        corner,
        texture: id,
        pbr,
    })
}

/// The decision for `set terrain heights`.
///
/// 191-193 read the corner and the two heights before the length is looked at,
/// 194-195 parse the coordinates before the filter, and 201-203 parse the corner
/// and the heights after it — so `<min>` and `<max>` are strings at 192-193 and a
/// bad height is not an error on a region these coordinates do not name.
fn heights_decision(args: &[&str], location: [u32; 2]) -> Decision {
    let (Some(corner), Some(min), Some(max)) = (args.first(), args.get(1), args.get(2)) else {
        return Decision::Usage(HEIGHTS_USAGE);
    };
    let (Some(x), Some(y)) = (optional_int(args.get(3)), optional_int(args.get(4))) else {
        return Decision::Usage(HEIGHTS_USAGE);
    };
    if !addresses(location, x, y) {
        return Decision::Skipped;
    }
    // 201-203: the corner under `int.Parse`, then the two heights under
    // `float.Parse(text, Culture.NumberFormatInfo)` — the group separator the
    // corner refuses, which [`parse_single`] records.
    let Some(corner) = parse_int(corner) else {
        return Decision::Usage(HEIGHTS_USAGE);
    };
    let (Some(low), Some(high)) = (parse_single(min), parse_single(max)) else {
        return Decision::Usage(HEIGHTS_USAGE);
    };
    Decision::Write(ConsoleWrite::Heights { corner, low, high })
}

/// The decision for `set water height`.
///
/// 168 reads `args[3]` before the length is looked at, 170-171 parse the two
/// coordinates before the filter, and 177 parses the height after it. 177 is
/// `double.Parse`, which answers the same grammar the two heights' `float.Parse`
/// does ([`parse_single`]) and a different type. The command clamps nothing
/// itself and calls no `SetWaterLevel`; 181 assigns and 183-185 run the tail,
/// handshake included. What the assignment does bound is the property's own
/// setter, and the `console` group measures it: 250 and 7999 pass the panel's
/// 100 m and are stored, -5 and 9000 land on the property's 0 and 8000, and
/// `NaN` and `1e400` — an infinity after the parse — land on 8000 because
/// `Utils.Clamp` ranks NaN and an infinity above the maximum.
fn water_decision(args: &[&str], location: [u32; 2]) -> Decision {
    let Some(height) = args.first() else {
        return Decision::Usage(WATER_USAGE);
    };
    let (Some(x), Some(y)) = (optional_int(args.get(1)), optional_int(args.get(2))) else {
        return Decision::Usage(WATER_USAGE);
    };
    if !addresses(location, x, y) {
        return Decision::Skipped;
    }
    let Some(height) = parse_double(height) else {
        return Decision::Usage(WATER_USAGE);
    };
    Decision::Write(ConsoleWrite::Water { height })
}

/// `ShowEstatesCommand` (245-263). The one handler that prints, and the only
/// one with no argument and no coordinate filter.
fn show_estates(console: &EstateConsole, _args: &[&str]) -> String {
    let region = match read_region(console) {
        Ok(region) => region,
        Err(text) => return text,
    };
    // 260: `m_module.UserManager.GetUserName(es.EstateOwner)`. With no
    // user-management module installed the answer is the pin's own for an id it
    // holds no user for (`UserManagementModule.cs` 403).
    let owner = console
        .owner_names
        .as_ref()
        .and_then(|names| names(region.estate.owner))
        .unwrap_or_else(|| unknown_owner_name(region.estate.owner));
    estate_report(&region, &owner)
}

/// 260's `GetUserName` on the miss leg: what the pin's `UserManagementModule`
/// answers for an id its user table holds no user for (`UserManagementModule.cs`
/// 399-404, the `UnknownUMM2` row at 403).
///
/// A function of its own so that the fallback text has one source. A test that
/// spelled `UnknownUMM2 {owner}` beside it would still match the `console`
/// group's recorded report if this line changed, because the group records what
/// the C# answered and not what this port answers; the two tests that read this
/// text call it.
fn unknown_owner_name(owner: Uuid) -> String {
    format!("UnknownUMM2 {owner}")
}

/// The three lines `ShowEstatesCommand`'s `StringBuilder` holds (251-260), with
/// the trailing newline the pin's `Output` receives.
///
/// `RemoteConsole.Output` stores the text it was given in the scrollback entry
/// and trims only the copy it fires and prints (`RemoteConsole.cs` 222-252), so
/// the entry the console client reads keeps the newline after the last row and
/// the padding the two `{0,-20}` fields leave on the middle one.
fn estate_report(region: &ConsoleRegion, owner: &str) -> String {
    let mut report = String::new();
    report.push_str(&format!(
        "Estate information for region {}\n",
        region.sim_name
    ));
    report.push_str(&aligned("Estate Name", 20));
    report.push(' ');
    report.push_str(&aligned("ID", 7));
    report.push(' ');
    report.push_str(&aligned("Owner", 20));
    report.push('\n');
    report.push_str(&aligned(&region.estate.estate_name, 20));
    report.push(' ');
    report.push_str(&aligned(&region.estate.estate_id.to_string(), 7));
    report.push(' ');
    report.push_str(&aligned(owner, 20));
    report.push('\n');
    report
}

/// C#'s `{0,-20}` and `{1,-7}`: left-justified in a field of `width`, padded
/// with spaces, and **not** cut when the text is longer (251-260).
///
/// The width is .NET's `String.Length`, which counts UTF-16 code units, so an
/// estate name outside the BMP takes two and a name of combining marks takes
/// one each; counting bytes would cut neither the same way and counting
/// `char`s would over-pad the first.
fn aligned(text: &str, width: usize) -> String {
    let mut out = String::with_capacity(text.len() + width);
    out.push_str(text);
    let used = out.encode_utf16().count();
    for _ in used..width {
        out.push(' ');
    }
    out
}

/// The region's own state: the live `Scene.RegionInfo` the pin reads at 96,
/// 135, 173, 197 and 248-249.
///
/// The pin has no leg where this read fails — its scene is beside the module —
/// so the `Err` is Ferroan's own and answers the way `teleport_console` answers
/// a region with no scene: one line naming the refusal, and no write. It is not
/// a usage line, because the operator's arguments were not the problem.
fn read_region(console: &EstateConsole) -> Result<ConsoleRegion, String> {
    let pending = match console.frame.estate_console() {
        Ok(pending) => pending,
        Err(error) => {
            tracing::warn!("ferroan-region: the estate console could not reach the frame: {error}");
            return Err("estate console: the region has no scene".to_owned());
        }
    };
    match pending.blocking_wait() {
        Ok(region) => Ok(region),
        Err(error) => {
            tracing::warn!("ferroan-region: the estate console could not read the region: {error}");
            Err("estate console: the region could not be read".to_owned())
        }
    }
}

/// 96-99, 135-138, 173-176 and 197-200: `-1` wildcards either coordinate, and
/// otherwise the command addresses this region only when both match.
///
/// `Scene.RegionInfo.RegionLocX` and `RegionLocY` are `uint` (`RegionInfo.cs`
/// 397-412) and an `int.Parse` coordinate is an `int`, so the comparison is the
/// `long` one C#'s numeric promotion makes of the two: a region at `u32::MAX` is
/// addressed by `-1` or by `4294967295`, never by a negative coordinate.
fn addresses(location: [u32; 2], x: i32, y: i32) -> bool {
    let located = |value: u32, asked: i32| i64::from(value) == i64::from(asked);
    (x == -1 || located(location[0], x)) && (y == -1 || located(location[1], y))
}

/// One setter's assignment onto the region's write queue, which is the queue the
/// four packet paths already use so that no two of them interleave a
/// read-modify-write of the one `RegionSettings` object. This is the fifth
/// caller and the first that is not a packet.
///
/// A full queue reports through the same `region.info-writes` readout as those
/// four and prints nothing, because the pin's handler prints nothing either; a
/// closed one logs, as shutdown does for the other four.
fn queue(console: &EstateConsole, write: ConsoleWrite) -> String {
    match console.jobs.try_send(RegionWriteJob::Console(write)) {
        Ok(()) => String::new(),
        Err(mpsc::error::TrySendError::Full(_)) => {
            ferroan_diag::refuse(
                ferroan_diag::REGION_INFO_WRITES,
                ferroan_diag::Kind::Hard,
                WRITE_QUEUE as u64,
                WRITE_QUEUE as u64 + 1,
                "console",
            );
            String::new()
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            tracing::warn!(
                "ferroan-region: the region write worker is gone; an estate console write was dropped"
            );
            String::new()
        }
    }
}

/// `int.Parse(args[5])` and `int.Parse(args[6])` (93-94, 132-133, 170-171,
/// 194-195): the optional `<x>` and `<y>`, whose absence is `-1`, the wildcard
/// both `if`s test.
fn optional_int(word: Option<&&str>) -> Option<i32> {
    match word {
        None => Some(-1),
        Some(text) => parse_int(text),
    }
}

/// `int.Parse(text)` (100, 139, 194-195, 201): `NumberStyles.Integer` under the
/// current culture, which Ferroan reads as en-US as it reads every other number
/// here ([docs/found/Q616.md](../../../docs/found/Q616.md)). The grammar is the
/// one `region_info_write`'s measured `int16` conversion carries, at `i32`:
/// the .NET parser's own white set and nothing else, one optional leading sign,
/// ASCII digits to the end, and no decimal point, no exponent and no group
/// comma — `NumberStyles.Integer` carries neither `AllowDecimalPoint` nor
/// `AllowExponent` nor `AllowThousands`. A run past `i32` is the pin's
/// `OverflowException`, which question 19 answers with the usage line.
fn parse_int(text: &str) -> Option<i32> {
    let trimmed = dotnet_trim(text);
    let (negative, digits) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut magnitude: i64 = 0;
    for byte in digits.bytes() {
        magnitude = magnitude
            .checked_mul(10)
            .and_then(|accumulated| accumulated.checked_add(i64::from(byte - b'0')))?;
    }
    let value = if negative { -magnitude } else { magnitude };
    i32::try_from(value).ok()
}

/// `float.Parse(text, Culture.NumberFormatInfo)` (202-203), the two heights.
///
/// The grammar is [`parse_double_en_us`]'s, and the only difference from the
/// water command's `double.Parse` (177) is the type the answer comes in: both
/// take the group separator, both saturate an overflowing mantissa to an
/// infinity, and both answer the culture's infinity and NaN words. An earlier
/// draft of this file read `Single.Parse` with a provider as taking
/// `NumberStyles.Float` alone and refused a comma here; the `console` group
/// refutes that. `console parse single [1,000] -> 1000` and
/// `console parse double [1,000] -> 1000` are the same answer, while
/// `console parse int [1,000] -> EX:FormatException` is the one command that
/// refuses it — `int.Parse` (100, 139, 194-195, 201) takes
/// `NumberStyles.Integer`, which carries no group separator. The culture's
/// symbol words are the other half of the same measurement: `[∞] -> Infinity`
/// on both float parses and on the double, and `[inf] -> EX:FormatException` on
/// all three, because en-US spells the infinity `Infinity` and not `inf`.
///
/// The parse answers a `float`, and the elevation property's clamp then bounds
/// it, which [`ferroan_scene::estate_console`] measures.
fn parse_single(text: &str) -> Option<f32> {
    parse_double(text).map(|value| value as f32)
}

/// `double.Parse(text)` (177): `NumberStyles.Float | NumberStyles.AllowThousands`
/// under the current culture, which is exactly
/// [`parse_double_en_us`]'s measured grammar.
fn parse_double(text: &str) -> Option<f64> {
    parse_double_en_us(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region_info_write::INFO_WRITES_SERIAL;
    use ferroan_scene::{RegionInfoSettings, TerrainSettings};

    fn region(x: u32, y: u32) -> ConsoleRegion {
        ConsoleRegion {
            sim_name: "WriteFixture".to_owned(),
            location: [x, y],
            estate: Default::default(),
        }
    }

    /// 96-99: `-1` wildcards, a matching pair addresses the region, and a
    /// single mismatch does not.
    #[test]
    fn the_coordinate_filter_wildcards_only_on_minus_one() {
        let here = region(1000, 1000);
        assert!(addresses(here.location, -1, -1));
        assert!(addresses(here.location, 1000, 1000));
        assert!(addresses(here.location, -1, 1000));
        assert!(addresses(here.location, 1000, -1));
        assert!(!addresses(here.location, 1001, 1000));
        assert!(!addresses(here.location, 1000, 999));
        // `RegionLocX` is a `uint` and the coordinate an `int`, so the pin
        // compares them as `long`s: a negative coordinate never matches, and a
        // coordinate past `u32` cannot be parsed as an `int` at all.
        assert!(!addresses(here.location, -2, -1));
        // A location past `i32::MAX` can never be matched: `int.Parse` cannot
        // answer it, so the pin's `long` comparison never sees it either, and
        // only the wildcard does.
        assert!(!addresses(region(u32::MAX, 0).location, i32::MAX, -1));
        assert!(addresses(region(u32::MAX, 0).location, -1, -1));
    }

    /// 93-94 parse before the filter, so a missing `<x>` is the wildcard and a
    /// present one that does not parse is the usage line whatever `<y>` says.
    #[test]
    fn an_absent_coordinate_is_the_wildcard_and_a_bad_one_is_not() {
        assert_eq!(optional_int(None), Some(-1));
        assert_eq!(optional_int(Some(&"1000")), Some(1000));
        assert_eq!(optional_int(Some(&"-1")), Some(-1));
        assert_eq!(optional_int(Some(&"abc")), None);
        assert_eq!(optional_int(Some(&"")), None);
    }

    /// `int.Parse`: `NumberStyles.Integer`, so a decimal point, an exponent and
    /// a group comma all throw, a leading and trailing space do not, and a run
    /// past `i32` throws as the pin's `OverflowException` does.
    #[test]
    fn int_parse_takes_the_integer_styles_and_nothing_else() {
        assert_eq!(parse_int("0"), Some(0));
        assert_eq!(parse_int("-1"), Some(-1));
        assert_eq!(parse_int("+7"), Some(7));
        assert_eq!(parse_int(" 42 "), Some(42));
        assert_eq!(parse_int("007"), Some(7));
        assert_eq!(parse_int("2147483647"), Some(i32::MAX));
        assert_eq!(parse_int("-2147483648"), Some(i32::MIN));
        assert_eq!(parse_int("2147483648"), None, "past i32");
        assert_eq!(parse_int("-2147483649"), None);
        assert_eq!(parse_int("1.0"), None, "no AllowDecimalPoint");
        assert_eq!(parse_int("1e3"), None, "no AllowExponent");
        assert_eq!(parse_int("1,000"), None, "no AllowThousands");
        assert_eq!(parse_int(""), None);
        assert_eq!(parse_int("abc"), None);
        assert_eq!(parse_int("5-"), None, "no AllowTrailingSign");
        assert_eq!(parse_int("--1"), None);
        // The .NET parser's white set, not `str::trim`'s: U+00A0 is not white
        // to the parser, which is what `region_info_write`'s `unicode` rows
        // measure for the same conversion.
        assert_eq!(parse_int("\u{a0}5"), None);
        assert_eq!(parse_int("\u{3000}5"), None);
        assert_eq!(parse_int("\u{b}5"), Some(5));
        // A long run of zeros is still a run of digits, and the pin's parser
        // takes it where a length gate would not.
        assert_eq!(parse_int(&"0".repeat(40)), Some(0));
    }

    /// 177 against 202-203 and 100: all three take or refuse the group separator
    /// together, and the one command that refuses it is the corner's `int.Parse`.
    /// An earlier draft of this file had the two heights refusing a comma where
    /// the water height took it; the `console` group's `console parse single
    /// [1,000] -> 1000`, `console parse double [1,000] -> 1000` and
    /// `console parse int [1,000] -> EX:FormatException` are the three answers,
    /// and `the_console_parse_rows_replay` reads them off the fixture.
    #[test]
    fn the_group_comma_is_the_corner_s_alone_and_not_the_heights() {
        assert_eq!(parse_double("1,000"), Some(1000.0));
        assert_eq!(parse_double("1,00"), Some(100.0));
        assert_eq!(parse_double("1000"), Some(1000.0));
        // The group separator is only a group inside the integer part and only
        // after a digit, which is the measured grammar
        // `region_info_write::parse_double_en_us` carries.
        assert_eq!(parse_double(",100"), None);
        assert_eq!(parse_double("1.000,5"), None);
        assert_eq!(parse_double("1,000.5,"), None);
        assert_eq!(parse_single("1,000"), Some(1000.0));
        assert_eq!(parse_single("1,00"), Some(100.0));
        assert_eq!(parse_single(",100"), None);
        assert_eq!(parse_single("1000"), Some(1000.0));
        assert_eq!(parse_single("1.5"), Some(1.5));
        assert_eq!(parse_single("1e400"), Some(f32::INFINITY));
        assert_eq!(parse_single("-0"), Some(-0.0));
        assert!(parse_single("-0.0").is_some_and(|value| value.is_sign_negative()));
        // The corner's parse is the one that refuses it.
        assert_eq!(parse_int("1,000"), None);
    }

    /// 251-260: the header row and the estate row, each `{0,-20} {1,-7}
    /// {2,-20}` with a literal space between, and the trailing newline the
    /// pin's `Output` receives.
    #[test]
    fn the_report_is_three_lines_with_the_pins_padding() {
        let mut region = region(1000, 1000);
        region.estate.estate_name = "My Estate".to_owned();
        region.estate.estate_id = 120;
        region.estate.owner = Uuid::from_u128(0x2a);
        let report = estate_report(&region, "Resident One");
        assert_eq!(
            report,
            "Estate information for region WriteFixture\n\
             Estate Name          ID      Owner               \n\
             My Estate            120     Resident One        \n"
        );
    }

    /// A name longer than its field is not cut, which is what `{0,-20}` does and
    /// what a width-limited formatter would do instead.
    #[test]
    fn a_long_name_is_not_cut_and_a_wide_one_is_counted_in_utf16_units() {
        let long = "E".repeat(30);
        assert_eq!(aligned(&long, 20), long);
        assert_eq!(aligned("", 3).len(), 3);
        assert_eq!(aligned("ab", 3), "ab ");
        // U+1F98A is one `char` and two UTF-16 code units, which is what
        // .NET's `String.Length` counts.
        assert_eq!(aligned("🦊", 4).encode_utf16().count(), 4);
        assert_eq!(aligned("é", 3).encode_utf16().count(), 3);
    }

    /// 260's unknown leg: the text `UserManagementModule.GetUserName` answers
    /// for an id it holds no user for (`UserManagementModule.cs` 403), which is
    /// what a region with no user-management module prints.
    ///
    /// The fallback is compared with the pin's own answer and not with a second
    /// copy of itself: the group's `console show unknown_owner` row is the text
    /// the C# printed, so a change to [`unknown_owner_name`] reddens here as well
    /// as in the replay, which is what a test building its own literal cannot do.
    #[test]
    fn the_owner_name_falls_back_to_the_pins_unknown_text() {
        let group = console_group();
        let owner_line = group
            .iter()
            .find(|line| line.starts_with("console show owner -> "))
            .unwrap_or_else(|| panic!("the fixture carries no `console show owner` line"))
            .clone();
        let owner = Uuid::parse_str(&field(&owner_line, "console show owner -> ", " name="))
            .unwrap_or_else(|error| panic!("the fixture's owner uuid: {error}"));
        let mut region = region(1000, 1000);
        region.estate.owner = owner;
        let unknown = unknown_owner_name(owner);
        let row = group
            .iter()
            .find(|line| line.starts_with("console show unknown_owner -> "))
            .unwrap_or_else(|| panic!("the fixture carries no `console show unknown_owner` line"))
            .clone();
        let recorded = unescape(&field(&row, " -> ", " calls="));
        assert!(
            recorded.contains(&unknown),
            "the pin answered {recorded:?} and the fallback is {unknown:?}"
        );
        let report = estate_report(&region, &unknown);
        assert!(report.contains(&unknown), "{report}");
        // A seam that answers a name is used as it stands.
        let report = estate_report(&region, "First Last");
        assert!(report.contains("First Last"), "{report}");
    }

    /// The usage lines are the pin's own `shorthelp` arguments, verbatim,
    /// including the two spaces after "meters." at 78.
    #[test]
    fn the_usage_lines_are_the_pins_own_shorthelp() {
        assert_eq!(
            TEXTURE_USAGE,
            "set terrain texture <number> <uuid> [<x>] [<y>]"
        );
        assert_eq!(PBR_USAGE, "set terrain pbr <number> <uuid> [<x>] [<y>]");
        assert_eq!(
            HEIGHTS_USAGE,
            "set terrain heights <corner> <min> <max> [<x>] [<y>]"
        );
        assert_eq!(WATER_USAGE, "set water height <height> [<x>] [<y>]");
        assert_eq!(SHOW_USAGE, "estate show");
        // 78's two spaces after "meters." are the pin's own and are in the
        // long help, which is what `ProcessTreeLevel` serves as `LongHelp`
        // (545-589); the usage line is the `shorthelp` and carries no prose.
        assert!(
            ESTATE_CONSOLE_HELP
                .iter()
                .any(|help| help.contains("Sets the water height in meters.  If ")),
            "{ESTATE_CONSOLE_HELP:?}"
        );
        for (module, text) in [
            ("Regions", "set terrain texture"),
            ("Regions", "set terrain pbr"),
            ("Regions", "set terrain heights"),
            ("Regions", "set water height"),
            ("Estates", "estate show"),
        ] {
            assert!(
                ESTATE_CONSOLE_HELP
                    .iter()
                    .any(|help| help.contains(&format!(
                        "<Module>{module}</Module><Shared>False</Shared><HelpText>{text}</HelpText>"
                    ))),
                "{text} is not registered as the pin registers it"
            );
        }
        assert!(
            ESTATE_CONSOLE_HELP
                .iter()
                .any(|help| help.contains("&lt;number&gt;"))
        );
        for help in ESTATE_CONSOLE_HELP {
            assert!(!help.contains("<number>"), "{help}");
            assert!(!help.contains("<uuid>"), "{help}");
            // One node per fragment: the console concatenates the five onto its
            // built-in tree, so a fragment carrying two commands would serve two
            // and a module serving its whole tree five times would serve ten.
            assert_eq!(help.matches("<Command>").count(), 1, "{help}");
            assert_eq!(help.matches("<HelpText>").count(), 1, "{help}");
        }
    }

    /// `UUID.Parse` (101, 140) reads the head and ignores the tail, which is
    /// the grammar `xmlrpc::parse_uuid_head` carries and the
    /// `terrain260 uuid` rows measure.
    #[test]
    fn the_uuid_argument_reads_its_head_and_ignores_its_tail() {
        let head = "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef";
        assert_eq!(
            parse_uuid_head(head),
            Some(Uuid::parse_str(head).expect("uuid"))
        );
        assert!(parse_uuid_head(&format!("{head}tail")).is_some());
        assert!(parse_uuid_head("3C59F7FE9DC847F98AAFA9DD1FBC3BEF").is_some());
        assert!(parse_uuid_head(&format!("   {head}")).is_some());
        assert_eq!(parse_uuid_head("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be"), None);
        assert_eq!(parse_uuid_head(""), None);
        assert_eq!(
            parse_uuid_head("{3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef}"),
            None
        );
    }

    // ---- the `console` fixture group, read at test time ----
    //
    // `fixtures/region-write/cases/console.txt` is generated at Pin10 by
    // `tools/region-write-oracle`, digest-pinned by
    // `fixtures/region-write/digests/console.txt` and re-run by
    // `cargo xtask region-write verify`, so what the three compares below carry
    // is the pin's own recorded answer and not a transcription of it. That is
    // the arrangement `region_info_write.rs`'s `flags_row` uses for the `flags`
    // group, and it is why this file reads the fixture instead of holding a
    // table of the arguments: a table would only prove the decision agrees with
    // itself, and the row's close — "the four setters that run to the end:
    // save, region-info change, handshake" — is measured on the pin's own
    // handlers, through reflection, on a scene with a client in it.

    /// Every `console ` line of the group, in the oracle's emission order.
    fn console_group() -> Vec<String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/region-write/cases/console.txt");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("the fixture: {error}"));
        text.lines()
            .filter(|line| line.starts_with("console "))
            .map(str::to_owned)
            .collect()
    }

    /// The text between two markers of one row. A marker this parse does not
    /// find is a panic and not an empty answer: the row's shape moved, and a
    /// field read as empty in silence would compare against nothing and pass. An
    /// empty `to` reads to the end of the row.
    fn field(line: &str, from: &str, to: &str) -> String {
        let start = line
            .find(from)
            .unwrap_or_else(|| panic!("the row carries no `{from}`: {line}"))
            + from.len();
        let rest = &line[start..];
        if to.is_empty() {
            return rest.to_owned();
        }
        let end = rest
            .find(to)
            .unwrap_or_else(|| panic!("the row carries no `{to}` after `{from}`: {line}"));
        rest[..end].to_owned()
    }

    /// The oracle's `Escape` read back: `\n`, `\r`, `\t`, `\"`, `\\` and
    /// `\uXXXX`, and nothing else. An escape this does not know is a panic,
    /// because dropping it would compare a shorter text against the pin's and
    /// could still pass.
    fn unescape(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(ch) = chars.next() {
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('u') => {
                    let digits: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&digits, 16)
                        .unwrap_or_else(|_| panic!("the row carries a bad `\\u` escape: {text}"));
                    out.push(
                        char::from_u32(code)
                            .unwrap_or_else(|| panic!("the row carries `\\u{digits}`, not a char")),
                    );
                }
                other => panic!("the row carries an unknown escape `\\{other:?}`: {text}"),
            }
        }
        out
    }

    /// One recorded number. .NET's `"R"` over the invariant culture spells the
    /// two infinities and NaN with words Rust's own parser does not all take, so
    /// the three are named here and anything else is parsed — and a text that is
    /// neither is a panic rather than a zero.
    fn recorded_number(text: &str) -> f64 {
        match text {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => text
                .parse()
                .unwrap_or_else(|error| panic!("the row records {text:?} as a number: {error}")),
        }
    }

    /// One recorded `console parse single` answer, read as a `float` and not as
    /// the `double` [`recorded_number`] reads.
    ///
    /// .NET's `"R"` over a `float` answers the shortest text that round-trips to
    /// that `float`, which is not the `float`'s exact value: the pin held
    /// 2147483648 for `float.Parse("2147483647")` and recorded it
    /// `2.1474836E+09`, a text whose `double` reading is 2147483600 and whose
    /// `float` reading is the 2147483648 the pin held. Reading the row as a
    /// `double` would therefore measure the rounding of the recording and not
    /// the parse.
    fn recorded_single(text: &str) -> f32 {
        match text {
            "NaN" => f32::NAN,
            "Infinity" => f32::INFINITY,
            "-Infinity" => f32::NEG_INFINITY,
            _ => text
                .parse()
                .unwrap_or_else(|error| panic!("the row records {text:?} as a float: {error}")),
        }
    }

    /// Two numbers agree: bit for bit, with NaN agreeing with NaN. Bits rather
    /// than `==` because `-0.0` and `0.0` compare equal and the pin keeps the
    /// two apart, which the `water260` group's three signed zeros record.
    fn same_number(asked: f64, recorded: f64, what: &str) {
        if asked.is_nan() && recorded.is_nan() {
            return;
        }
        assert!(
            asked.to_bits() == recorded.to_bits(),
            "{what}: the pin recorded {recorded:?} and Ferroan answered {asked:?}"
        );
    }

    /// The `args=` field read back: `|` between the words the handler was given,
    /// with a literal `|` and a literal backslash escaped by the oracle's `Arg`.
    /// A scanner rather than two replaces, because a word ending in an escaped
    /// backslash would survive `\\` → `\` and then be split on a `|` that was
    /// never a separator.
    fn split_args(text: &str) -> Vec<String> {
        if text.is_empty() {
            return Vec::new();
        }
        let mut args = Vec::new();
        let mut word = String::new();
        let mut chars = text.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => match chars.next() {
                    Some('|') => word.push('|'),
                    Some('\\') => word.push('\\'),
                    other => {
                        panic!("the args field carries an unknown escape `\\{other:?}`: {text}")
                    }
                },
                '|' => args.push(std::mem::take(&mut word)),
                other => word.push(other),
            }
        }
        args.push(word);
        args
    }

    /// One `console <group> <name> -> …` write row, parsed into the fields the
    /// compare reads.
    struct WriteRow {
        group: String,
        name: String,
        /// `ok`, or `EX:<Type>` for the throw the pin's handler made.
        outcome: String,
        texture: [Uuid; 4],
        pbr: [Uuid; 4],
        start_heights: [f64; 4],
        height_ranges: [f64; 4],
        water: f64,
        saves: u32,
        changes: u32,
        handshakes: u32,
        /// The three tail steps in the order the pin ran them, empty for a row
        /// whose handler threw or whose command named another region.
        tail: Vec<String>,
        args: Vec<String>,
    }

    /// The row's `tail=` field. The three words are the oracle's own names for
    /// the three events it subscribes to, and an unknown word is a panic rather
    /// than a mismatch, because a rename there would leave the order compare
    /// reading two equal empty lists.
    fn split_tail(text: &str) -> Vec<String> {
        if text.is_empty() {
            return Vec::new();
        }
        text.split(',')
            .map(|step| {
                assert!(
                    matches!(step, "save" | "trigger" | "handshake"),
                    "the row's tail carries an unknown step {step:?} in {text:?}"
                );
                step.to_owned()
            })
            .collect()
    }

    fn write_row(line: &str) -> WriteRow {
        let head = field(line, "console ", " -> ");
        let mut words = head.split(' ');
        let group = words
            .next()
            .unwrap_or_else(|| panic!("the row carries no group: {line}"))
            .to_owned();
        let name = words
            .next()
            .unwrap_or_else(|| panic!("the row carries no name: {line}"))
            .to_owned();
        assert!(words.next().is_none(), "the row carries {head:?}: {line}");
        let ids = |from: &str| {
            let listed = field(line, from, "]");
            let mut ids = listed.split(' ').map(|text| {
                Uuid::parse_str(text)
                    .unwrap_or_else(|error| panic!("{text} in {line} is not a uuid: {error}"))
            });
            [
                ids.next().expect("four ids"),
                ids.next().expect("four ids"),
                ids.next().expect("four ids"),
                ids.next().expect("four ids"),
            ]
        };
        let heights = |from: &str| {
            let listed = field(line, from, "]");
            let mut heights = listed.split(' ').map(recorded_number);
            [
                heights.next().expect("four heights"),
                heights.next().expect("four heights"),
                heights.next().expect("four heights"),
                heights.next().expect("four heights"),
            ]
        };
        let count = |from: &str, to: &str| {
            field(line, from, to)
                .parse::<u32>()
                .unwrap_or_else(|error| panic!("the row's {from} is not a count: {error}"))
        };
        WriteRow {
            outcome: field(line, " -> ", " texture=["),
            texture: ids("texture=["),
            pbr: ids("pbr=["),
            start_heights: heights("elev1=["),
            height_ranges: heights("elev2=["),
            water: recorded_number(&field(line, " water=", " saves=")),
            saves: count(" saves=", " changes="),
            changes: count(" changes=", " handshakes="),
            handshakes: count(" handshakes=", " tail="),
            tail: split_tail(&field(line, " tail=", " args=")),
            args: split_args(&field(line, " args=", "")),
            group,
            name,
        }
    }

    /// The settings object every write row starts from: the oracle's
    /// `TerrainSeed`, plus the `WaterHeight = 33` its `Run` sets, so a row that
    /// assigned nothing is tellable from one that wrote the seed back. The
    /// water height is the only field of the water model the row records.
    fn seeded_terrain() -> TerrainSettings {
        TerrainSettings {
            textures: [
                Uuid::parse_str("00000000-0000-0000-0000-0000000000b1").expect("uuid"),
                Uuid::parse_str("00000000-0000-0000-0000-0000000000b2").expect("uuid"),
                Uuid::parse_str("00000000-0000-0000-0000-0000000000b3").expect("uuid"),
                Uuid::parse_str("00000000-0000-0000-0000-0000000000b4").expect("uuid"),
            ],
            pbr: [
                Uuid::parse_str("00000000-0000-0000-0000-0000000000c1").expect("uuid"),
                Uuid::parse_str("00000000-0000-0000-0000-0000000000c2").expect("uuid"),
                Uuid::parse_str("00000000-0000-0000-0000-0000000000c3").expect("uuid"),
                Uuid::parse_str("00000000-0000-0000-0000-0000000000c4").expect("uuid"),
            ],
            start_heights: [11.0, 12.0, 13.0, 14.0],
            height_ranges: [21.0, 22.0, 23.0, 24.0],
        }
    }

    /// The oracle's `settings.WaterHeight = 33` (its `Run`), away from the
    /// property's own 20 so a row that assigned nothing is tellable.
    const SEEDED_WATER: f64 = 33.0;

    /// Every write row of the group, replayed: the decision Ferroan's handlers
    /// make from the arguments the pin's handlers were given, against the
    /// outcome the pin recorded, and — for the rows that wrote — every field of
    /// the settings object the pin left against what [`ConsoleWrite::apply`]
    /// leaves.
    ///
    /// The three outcomes are told apart by what the row records, because the
    /// pin's handler answers only with "it returned" or with an exception. A
    /// throw is `EX:` and the tail never ran, so all three counts are zero and
    /// the row's `tail` is empty; a coordinate miss is `ok` with the same three
    /// zeros, the same empty tail and the same untouched snapshot; and a write is
    /// `ok` with all three counts at least one **and** the tail reading
    /// `save,trigger,handshake` in that order, because the console switches carry
    /// no `default: return;` and so a corner they have no case for still saves,
    /// still fires the trigger and still resends the handshake (122-124).
    #[test]
    fn the_console_setters_replay() {
        let group = console_group();
        let location = console_location(&group);
        let mut seen = [0_usize; 4];
        let mut writes = 0;
        let mut skipped = 0;
        let mut threw = 0;
        // The tail the pin's four handlers run, in the order they run it: the
        // save, the region-info trigger and the handshake (122-124, 160-162,
        // 183-185, 238-240).
        let ran = ["save", "trigger", "handshake"].map(String::from);
        for line in &group {
            // The group's four kinds of row: the scene's coordinates, the five
            // handlers' runs, `estate show`'s report and the four conversions.
            // Only the middle kind is a write row, and the other three are
            // replayed by their own test.
            if line.starts_with("console location")
                || line.starts_with("console show")
                || line.starts_with("console parse")
            {
                continue;
            }
            let row = write_row(line);
            let slot = match row.group.as_str() {
                "texture" => 0,
                "pbr" => 1,
                "heights" => 2,
                "water" => 3,
                other => panic!("the console group carries a `{other}` write row"),
            };
            seen[slot] += 1;
            let args: Vec<&str> = row.args.iter().map(String::as_str).collect();
            let decision = match row.group.as_str() {
                "texture" => terrain_decision(&args, false, location),
                "pbr" => terrain_decision(&args, true, location),
                "heights" => heights_decision(&args, location),
                _ => water_decision(&args, location),
            };
            let what = format!("console {} {}", row.group, row.name);
            let counts = (row.saves, row.changes, row.handshakes);
            match (&decision, row.outcome.as_str()) {
                (Decision::Usage(_), outcome) => {
                    assert!(
                        outcome.starts_with("EX:"),
                        "{what}: Ferroan answers a usage line where the pin threw nothing ({outcome})"
                    );
                    assert_eq!(counts, (0, 0, 0), "{what}: the throw ran the tail");
                    assert!(
                        row.tail.is_empty(),
                        "{what}: the throw ran {:?} of the tail",
                        row.tail
                    );
                    threw += 1;
                }
                (Decision::Skipped, "ok") => {
                    assert_eq!(counts, (0, 0, 0), "{what}: the miss ran the tail");
                    assert!(
                        row.tail.is_empty(),
                        "{what}: the miss ran {:?} of the tail",
                        row.tail
                    );
                    skipped += 1;
                }
                (Decision::Write(_), "ok") => {
                    assert!(
                        counts.0 >= 1 && counts.1 >= 1 && counts.2 >= 1,
                        "{what}: the write did not run to the end ({counts:?})"
                    );
                    // The order and not only the three counts, and the order is
                    // what the region's write worker follows for the two steps it
                    // runs: the save at 122 and the fan-out at 124,
                    // against the (260) water path's packet at 753 and its save
                    // at 754. The `trigger` between them is
                    // `TriggerRegionInfoChange`, whose only subscriber is
                    // covenant-only, and the worker omits it for the reason Q616
                    // records — so this compare is the recording's order and not
                    // a claim that the worker runs all three.
                    assert_eq!(
                        row.tail, ran,
                        "{what}: the pin ran the tail out of order ({:?})",
                        row.tail
                    );
                    writes += 1;
                }
                (Decision::Skipped, outcome) => {
                    panic!("{what}: Ferroan skipped where the pin answered {outcome}")
                }
                (Decision::Write(_), outcome) => {
                    panic!("{what}: Ferroan queued a write where the pin threw {outcome}")
                }
            }
            // The snapshot, whichever way the decision went.
            let mut terrain = seeded_terrain();
            let mut settings = RegionInfoSettings {
                water_height: SEEDED_WATER,
                ..Default::default()
            };
            match decision {
                Decision::Write(write) => {
                    let moved = write.apply(&mut terrain, &mut settings);
                    assert_eq!(
                        moved.terrain.textures, row.texture,
                        "{what}: the classic set"
                    );
                    assert_eq!(moved.terrain.pbr, row.pbr, "{what}: the PBR set");
                    for index in 0..4 {
                        same_number(
                            moved.terrain.start_heights[index],
                            row.start_heights[index],
                            &format!("{what}: Elevation1 slot {index}"),
                        );
                        same_number(
                            moved.terrain.height_ranges[index],
                            row.height_ranges[index],
                            &format!("{what}: Elevation2 slot {index}"),
                        );
                    }
                    let water = moved
                        .water
                        .as_ref()
                        .map(|moved| moved.water_height)
                        .unwrap_or(SEEDED_WATER);
                    same_number(water, row.water, &format!("{what}: the water height"));
                }
                _ => {
                    // The pin's recorded snapshot for a row that wrote nothing,
                    // and not `assert_eq!(terrain, seeded_terrain())`: the model
                    // above *is* the seed at that point and nothing between the
                    // two can move it, so the self-comparison could not fail and
                    // proved nothing about the three outcomes. These are the
                    // same seventeen fields the write rows carry, read off the
                    // pin's own row instead.
                    assert_eq!(terrain.textures, row.texture, "{what}: the classic set");
                    assert_eq!(terrain.pbr, row.pbr, "{what}: the PBR set");
                    for index in 0..4 {
                        same_number(
                            terrain.start_heights[index],
                            row.start_heights[index],
                            &format!("{what}: Elevation1 slot {index}"),
                        );
                        same_number(
                            terrain.height_ranges[index],
                            row.height_ranges[index],
                            &format!("{what}: Elevation2 slot {index}"),
                        );
                    }
                    same_number(
                        SEEDED_WATER,
                        row.water,
                        &format!("{what}: the water height"),
                    );
                }
            }
        }
        // Every group carried rows, or a rename in the oracle would leave this
        // test reading nothing and passing.
        for (slot, name) in seen.iter().enumerate() {
            assert!(
                *name > 0,
                "the console group carries no `{}` row",
                ["texture", "pbr", "heights", "water"][slot]
            );
        }
        assert!(
            writes > 0 && skipped > 0 && threw > 0,
            "the group carried {writes} writes, {skipped} misses and {threw} throws"
        );
    }

    /// The group's `console location -> x=… y=…` row: the scene's own
    /// coordinates, recorded rather than assumed, because the filter at 96-99
    /// compares them and a row that guessed them would be green on a scene that
    /// moved.
    fn console_location(group: &[String]) -> [u32; 2] {
        let line = group
            .iter()
            .find(|line| line.starts_with("console location -> "))
            .unwrap_or_else(|| panic!("the fixture carries no `console location` line"));
        let x = field(line, "x=", " ");
        let y = field(line, "y=", "");
        [
            x.parse().unwrap_or_else(|error| panic!("{x}: {error}")),
            y.parse().unwrap_or_else(|error| panic!("{y}: {error}")),
        ]
    }

    /// `estate show`'s two rows, replayed against the region the fixture
    /// recorded: the report [`estate_report`] builds from the same estate, the
    /// same region name and the owner name the pin's own `GetUserName` answered
    /// on each of its two legs.
    ///
    /// The miss leg is the one Ferroan answers itself — no user-management module
    /// is ported, so [`EstateConsole::owner_names`] is `None` and the report
    /// carries the text `UserManagementModule.GetUserName` gives for an id it
    /// holds no user for (403). The hit leg is what that seam would be handed,
    /// recorded here so the seam's contract is the pin's and not a guess.
    #[test]
    fn the_estate_show_rows_replay() {
        let group = console_group();
        let estate = group
            .iter()
            .find(|line| line.starts_with("console show estate -> "))
            .unwrap_or_else(|| panic!("the fixture carries no `console show estate` line"))
            .clone();
        let owner_line = group
            .iter()
            .find(|line| line.starts_with("console show owner -> "))
            .unwrap_or_else(|| panic!("the fixture carries no `console show owner` line"))
            .clone();
        let owner = field(&owner_line, "console show owner -> ", " name=");
        let known = field(&owner_line, " name=", "");

        let location = field(&estate, "location=", "");
        let (x, y) = location
            .split_once(',')
            .unwrap_or_else(|| panic!("the estate row carries no location: {estate}"));
        let mut region = ConsoleRegion {
            sim_name: unescape(&field(&estate, "region=", " id=")),
            location: [
                x.parse().unwrap_or_else(|error| panic!("{x}: {error}")),
                y.parse().unwrap_or_else(|error| panic!("{y}: {error}")),
            ],
            estate: Default::default(),
        };
        region.estate.estate_id = field(&estate, " id=", " name=")
            .parse()
            .unwrap_or_else(|error| panic!("the estate id: {error}"));
        region.estate.estate_name = unescape(&field(&estate, " name=", " location="));
        region.estate.owner =
            Uuid::parse_str(&owner).unwrap_or_else(|error| panic!("{owner}: {error}"));

        // The two legs are different texts, or the two rows would say the same
        // thing and prove one of them only. The miss leg's name comes from
        // production's own fallback and not from a second copy of its literal, so
        // a change to that line reddens the comparison against the pin's recorded
        // report below.
        assert!(!known.contains("UnknownUMM2"), "the hit leg is {known:?}");
        for (label, name) in [
            ("unknown_owner", unknown_owner_name(region.estate.owner)),
            ("known_owner", known.clone()),
        ] {
            let line = group
                .iter()
                .find(|line| line.starts_with(&format!("console show {label} -> ")))
                .unwrap_or_else(|| panic!("the fixture carries no `console show {label}` line"))
                .clone();
            let recorded = unescape(&field(&line, " -> ", " calls="));
            let calls = field(&line, " calls=", "");
            assert_eq!(
                calls.parse::<u32>().expect("the call count"),
                1,
                "{label}: the pin's `Output` ran {calls} times, so the recorded text is not the \
                 one call 262 makes"
            );
            assert_eq!(estate_report(&region, &name), recorded, "{label}");
        }
    }

    /// The four conversions the handlers run, replayed on the pin's own answers.
    ///
    /// What is compared is the boundary and the value, not the exception's type:
    /// Ferroan's four parses answer an `Option` and carry no type, so a row that
    /// records `EX:OverflowException` and one that records `EX:FormatException`
    /// both say "no answer" here. The type is in the row for a reader, and the
    /// two sides of the integer range are told apart by
    /// `int_parse_takes_the_integer_styles_and_nothing_else`.
    #[test]
    fn the_console_parse_rows_replay() {
        let group = console_group();
        let mut counted = [0_usize; 4];
        for line in group
            .iter()
            .filter(|line| line.starts_with("console parse "))
        {
            let kind = field(line, "console parse ", " [");
            let slot = match kind.as_str() {
                "int" => 0,
                "single" => 1,
                "double" => 2,
                "uuid" => 3,
                other => panic!("the console group carries a `{other}` parse row"),
            };
            counted[slot] += 1;
            let text = unescape(&field(line, " [", "] -> "));
            let answer = field(line, "] -> ", "");
            let what = format!("console parse {kind} {text:?}");
            let threw = answer.starts_with("EX:");
            match slot {
                0 => {
                    let asked = parse_int(&text);
                    if threw {
                        assert!(
                            asked.is_none(),
                            "{what}: the pin threw and Ferroan answered {asked:?}"
                        );
                    } else {
                        let recorded: i32 = answer
                            .parse()
                            .unwrap_or_else(|error| panic!("{what}: {error}"));
                        assert_eq!(asked, Some(recorded), "{what}");
                    }
                }
                1 => {
                    let asked = parse_single(&text);
                    if threw {
                        assert!(
                            asked.is_none(),
                            "{what}: the pin threw and Ferroan answered {asked:?}"
                        );
                    } else {
                        let recorded = recorded_single(&answer);
                        match asked {
                            Some(value) => {
                                same_number(f64::from(value), f64::from(recorded), &what)
                            }
                            None => panic!(
                                "{what}: the pin answered {answer:?} and Ferroan answered nothing"
                            ),
                        }
                    }
                }
                2 => {
                    let asked = parse_double(&text);
                    if threw {
                        assert!(
                            asked.is_none(),
                            "{what}: the pin threw and Ferroan answered {asked:?}"
                        );
                    } else {
                        let recorded = recorded_number(&answer);
                        match asked {
                            Some(value) => same_number(value, recorded, &what),
                            None => panic!(
                                "{what}: the pin answered {answer:?} and Ferroan answered nothing"
                            ),
                        }
                    }
                }
                _ => {
                    let asked = parse_uuid_head(&text);
                    if threw {
                        assert!(
                            asked.is_none(),
                            "{what}: the pin threw and Ferroan answered {asked:?}"
                        );
                    } else {
                        let recorded = Uuid::parse_str(&answer)
                            .unwrap_or_else(|error| panic!("{what}: {error}"));
                        assert_eq!(asked, Some(recorded), "{what}");
                    }
                }
            }
        }
        // Every conversion carried rows, or a rename in the oracle would leave
        // this test reading nothing and passing.
        for (slot, kind) in counted.iter().enumerate() {
            assert!(
                *kind > 0,
                "the console group carries no `console parse {}` row",
                ["int", "single", "double", "uuid"][slot]
            );
        }
    }

    /// The number of `region.info-writes` refusals the process has reported,
    /// read off the counter `ferroan-diag`'s `metrics()` renders.
    ///
    /// The counter is keyed by limit and action alone, so the route label this
    /// module reports under — `console`, against the cap path's `region-info` —
    /// is in the log line and not here, and a test cannot read it back. The
    /// caller holds `INFO_WRITES_SERIAL` for its whole body, which makes the cap
    /// path's own full-queue test the only other mover of this counter and keeps
    /// it out of this one's window, so the delta the caller reads is this
    /// refusal's alone and not "whichever test reported last".
    fn info_write_refusals() -> u64 {
        ferroan_diag::metrics()
            .lines()
            .filter(|line| {
                line.starts_with("ferroan_limit_hits_total{limit=\"region.info-writes\"")
            })
            .filter_map(|line| line.rsplit(' ').next()?.parse::<u64>().ok())
            .sum()
    }

    /// A full queue is refused with the `region.info-writes` readout and prints
    /// nothing, which is the pin's silence: the handler answers the empty string
    /// whether the job queued or not, so the operator sees the same nothing and
    /// the readout is the only place the refusal is recorded. The cap path's own
    /// refusal is `a_full_queue_is_refused_with_the_readout` in
    /// `region_info_write`; this is the fifth caller's, and the first that is not
    /// a packet.
    ///
    /// The counter is keyed by limit and action alone, so this test holds
    /// `INFO_WRITES_SERIAL` for its whole body — the same guard the cap path's
    /// full-queue test holds — which makes the `before + 1` delta below a claim
    /// about this refusal and not about whichever test reported last. The
    /// witness is the `refuse` call in `queue`: removing it leaves the counter at
    /// `before` and reddens here, and answering a line reddens the empty answer.
    #[test]
    fn a_full_queue_is_refused_and_the_console_prints_nothing() {
        let _serial = INFO_WRITES_SERIAL.blocking_lock();
        let frame = Arc::new(TerrainFrame::start_without_map().expect("the frame"));
        let (sender, mut inbox) = mpsc::channel(WRITE_QUEUE);
        for _ in 0..WRITE_QUEUE {
            sender
                .try_send(RegionWriteJob::Console(ConsoleWrite::Water { height: 1.0 }))
                .expect("the queue took the job that fills it");
        }
        let before = info_write_refusals();
        let console = EstateConsole::new(sender, frame, None);
        let answer = queue(&console, ConsoleWrite::Water { height: 25.0 });
        assert_eq!(
            answer, "",
            "the refusal printed a line the pin does not print"
        );
        // Exactly one more, and the guard is what makes that exact: the counter
        // is process-global and the cap path's full-queue test moves it too, but
        // neither runs in the other's window, so this is this refusal's alone.
        // Removing the `refuse` call in `queue` leaves it at `before`.
        assert_eq!(
            info_write_refusals(),
            before + 1,
            "the console refusal did not reach the readout exactly once"
        );
        // The sixteen jobs are still there: the refusal dropped the new one and
        // took nothing off the queue.
        match inbox.try_recv() {
            Ok(RegionWriteJob::Console(ConsoleWrite::Water { height })) => {
                assert_eq!(height, 1.0, "the queue's own job was not the first one");
            }
            Ok(_) => panic!("the queue's first job is not the one that filled it"),
            Err(error) => panic!("the queue no longer holds its jobs: {error:?}"),
        }
        drop(inbox);
    }
}
