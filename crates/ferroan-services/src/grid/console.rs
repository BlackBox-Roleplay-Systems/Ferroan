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
//   Source/OpenSim.Services.GridService/GridService.cs (the command handlers
//     902–1148: HandleDeregisterRegion 902, HandleShowRegions 941,
//     HandleShowGridSize 954, HandleShowRegion 976, HandleShowRegionAt 996,
//     OutputRegionToConsole 1029, OutputRegionsToConsole 1045,
//     OutputRegionsToConsoleSummary 1051, ParseFlags 1074 — already ported in
//     `wire.rs` — and HandleSetFlags 1114)
//   Source/OpenSim.Framework.Console/ConsoleDisplayList.cs (ToString,
//     AddToStringBuilder, GetFormatString, AddRow)
//   Source/OpenSim.Framework.Console/ConsoleDisplayTable.cs (ToString,
//     AddToStringBuilder, GetFormatString, AddColumn, AddRow)
//   Source/OpenSim.Framework.Console/ConsoleDisplayUtil.cs (CoordTupleSize
//     11, RegionNameSize 20, UuidSize 36)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The grid service's console commands (`GridService.cs` 902–1148).
//!
//! The pin registers six commands on `MainConsole` from the `GridService`
//! constructor (92–135), when `SuppressConsoleCommands` is off and a console
//! exists. Ferroan's console is the remote console `ferroan-log` serves, and
//! `ferroan-robust` registers these commands on it; this module holds the
//! handlers and the two display formats they write through.
//!
//! Each handler answers one string per `MainConsole.Instance.Output` call, in
//! the call's order — the recording (`fixtures/grid/service.json`'s `console`
//! steps, taken through the pin's own handlers on a capturing console) carries
//! the same list, and the remote console shows the joined text as one entry.
//!
//! The pin's handlers read the store directly and let a failing read throw out
//! of the command (a missing or unconvertible `flags` cell, a row without a
//! `serverURI` or `owner_uuid` cell); the exception then escapes the console
//! dispatcher (`CommandConsole.cs` 490 calls the handler without a catch, and
//! `RemoteConsole.cs` 317 does not catch either). A console closure cannot
//! throw, so a failed read here logs the error through `tracing` and returns
//! the output written so far — the rows a throwing handler wrote before the
//! throw are the same rows this answers, and the throw itself is the log line.
//! `docs/found/Q29e.md` records the divergence.

use std::fmt;
use std::sync::Arc;

use uuid::Uuid;

use crate::agentprefs::model::parse_uuid;
use crate::dotnet::parse_u32;
use crate::regions::{RegionData, RegionFlag, RegionStore};

use super::service::{GridService, SystemClock};
use super::wire::{escape_for_like, parse_flags, region_flags_to_string, region_to_world_loc};

/// One command the grid service registers (`GridService.cs` 92–135).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// `deregister region id <region-id>+` (902–939).
    DeregisterRegion,
    /// `show regions` (941–952).
    ShowRegions,
    /// `show grid size` (954–974).
    ShowGridSize,
    /// `show region name <Region name>` (976–994).
    ShowRegionName,
    /// `show region at <x-coord> <y-coord>` (996–1027).
    ShowRegionAt,
    /// `set region flags <Region name> <flags>` (1114–1139).
    SetRegionFlags,
}

/// One registration: the command words as the console splits them, and the
/// help fragment `ferroan-log` renders under `show help`, in the shape
/// `CommandConsole.GetXml` writes (`Module`, `Shared`, `HelpText`, `LongHelp`,
/// `Description` — the 6-argument `AddCommand` overload delegates to the 7th
/// with an empty description, `CommandConsole.cs` 275–279).
#[derive(Clone, Copy)]
pub struct ConsoleCommand {
    pub command: Command,
    pub words: &'static [&'static str],
    pub help_xml: &'static str,
}

/// The six registrations, in the pin's order (92–135).
pub const COMMANDS: &[ConsoleCommand] = &[
    ConsoleCommand {
        command: Command::DeregisterRegion,
        words: &["deregister", "region", "id"],
        help_xml: r#"<Level Name="deregister"><Level Name="region"><Level Name="id"><Command><Module>Regions</Module><Shared>True</Shared><HelpText>deregister region id &lt;region-id&gt;+</HelpText><LongHelp>Deregister a region manually.</LongHelp><Description></Description></Command></Level></Level></Level>"#,
    },
    ConsoleCommand {
        command: Command::ShowRegions,
        words: &["show", "regions"],
        help_xml: r#"<Level Name="show"><Level Name="regions"><Command><Module>Regions</Module><Shared>True</Shared><HelpText>show regions</HelpText><LongHelp>Show details on all regions</LongHelp><Description></Description></Command></Level></Level>"#,
    },
    ConsoleCommand {
        command: Command::ShowRegionName,
        words: &["show", "region", "name"],
        help_xml: r#"<Level Name="show"><Level Name="region"><Level Name="name"><Command><Module>Regions</Module><Shared>True</Shared><HelpText>show region name &lt;Region name&gt;</HelpText><LongHelp>Show details on a region</LongHelp><Description></Description></Command></Level></Level></Level>"#,
    },
    ConsoleCommand {
        command: Command::ShowRegionAt,
        words: &["show", "region", "at"],
        help_xml: r#"<Level Name="show"><Level Name="region"><Level Name="at"><Command><Module>Regions</Module><Shared>True</Shared><HelpText>show region at &lt;x-coord&gt; &lt;y-coord&gt;</HelpText><LongHelp>Show details on a region at the given co-ordinate.</LongHelp><Description>For example, show region at 1000 1000</Description></Command></Level></Level></Level>"#,
    },
    ConsoleCommand {
        command: Command::ShowGridSize,
        words: &["show", "grid", "size"],
        help_xml: r#"<Level Name="show"><Level Name="grid"><Level Name="size"><Command><Module>General</Module><Shared>True</Shared><HelpText>show grid size</HelpText><LongHelp>Show the current grid size (excluding hyperlink references)</LongHelp><Description></Description></Command></Level></Level></Level>"#,
    },
    ConsoleCommand {
        command: Command::SetRegionFlags,
        words: &["set", "region", "flags"],
        help_xml: r#"<Level Name="set"><Level Name="region"><Level Name="flags"><Command><Module>Regions</Module><Shared>True</Shared><HelpText>set region flags &lt;Region name&gt; &lt;flags&gt;</HelpText><LongHelp>Set database flags for region</LongHelp><Description></Description></Command></Level></Level></Level>"#,
    },
];

/// Run one command and answer one string per `MainConsole.Instance.Output`
/// call, in the call's order. `args` are the words after the registered ones,
/// as `ferroan-log` hands them to the closure.
pub async fn run(
    command: Command,
    service: &GridService<dyn RegionStore, SystemClock>,
    args: &[&str],
) -> Vec<String> {
    match command {
        Command::DeregisterRegion => deregister_region(service, args).await,
        Command::ShowRegions => show_regions(service, args).await,
        Command::ShowGridSize => show_grid_size(service).await,
        Command::ShowRegionName => show_region_name(service, args).await,
        Command::ShowRegionAt => show_region_at(service, args).await,
        Command::SetRegionFlags => set_region_flags(service, args).await,
    }
}

/// `HandleDeregisterRegion` (`GridService.cs` 902–939). The usage line keeps
/// the pin's `degregister` typo (906) verbatim: it is the string the pin
/// writes, and the recording carries it.
async fn deregister_region(
    service: &GridService<dyn RegionStore, SystemClock>,
    args: &[&str],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if args.is_empty() {
        out.push("Usage: degregister region id <region-id>+".to_owned());
        return out;
    }
    for raw in args {
        // `UUID.TryParse` (915); a refusal ends the loop with the raw text.
        let Some(region_id) = parse_uuid(raw) else {
            out.push(format!("{raw} is not a valid region uuid"));
            return out;
        };
        // `GetRegionByUUID(UUID.Zero, regionUuid)` (921): the console reads
        // under the zero scope, where a MySQL store drops no scope clause.
        let region = match service.get_region_by_uuid(Uuid::nil(), region_id).await {
            Ok(Some(region)) => region,
            Ok(None) => {
                out.push(format!("No region with UUID {region_id}"));
                return out;
            }
            Err(error) => {
                tracing::warn!("grid console: the region read failed: {error}");
                return out;
            }
        };
        let name = region.region_name.as_deref().unwrap_or_default();
        // `DeregisterRegion(regionUuid)` (929); a false answer is the pin's
        // "I don't think this can ever occur" branch (934–937).
        match service.deregister_region(region_id).await {
            Ok(true) => out.push(format!("Deregistered {name} {region_id}")),
            Ok(false) => out.push(format!("Error deregistering {name} {region_id}")),
            Err(error) => {
                tracing::warn!("grid console: the deregistration failed: {error}");
                return out;
            }
        }
    }
    out
}

/// The five columns of `OutputRegionsToConsoleSummary` (1054–1058): the pin's
/// names and widths — `ConsoleDisplayUtil.RegionNameSize` 20, `UuidSize` 36
/// and `CoordTupleSize` 11 (`ConsoleDisplayUtil.cs` 35–43), then the literals
/// 11 and 60 — in the pin's order. `show_regions` and its test build the table
/// through this one function, so the widths are asserted on the production
/// path: the test's literal padding arithmetic fails against a width edited
/// here, which a test re-declaring the columns could not catch.
fn add_summary_columns(table: &mut DisplayTable) {
    table.add_column("Name", 20);
    table.add_column("ID", 36);
    table.add_column("Position", 11);
    table.add_column("Size", 11);
    table.add_column("Flags", 60);
}

/// `HandleShowRegions` (941–952) over `OutputRegionsToConsoleSummary`
/// (1051–1072): every row the whole-table read answers, as one table.
async fn show_regions(
    service: &GridService<dyn RegionStore, SystemClock>,
    args: &[&str],
) -> Vec<String> {
    // `cmd.Length != 2` (943): words behind the command reach the handler —
    // `ResolveCommand` resolves the prefix and passes the whole array — and the
    // syntax line is the pin's answer for them.
    if !args.is_empty() {
        return vec!["Syntax: show regions".to_owned()];
    }
    let Some(rows) = whole_table(service).await else {
        return Vec::new();
    };
    let mut table = DisplayTable::new();
    add_summary_columns(&mut table);
    // The table is built whole and written once (1063–1071), so a row the
    // pin's `Convert.ToInt32` refuses stops the command before any output.
    let mut built = Vec::with_capacity(rows.len());
    for row in &rows {
        match summary_row(row) {
            Ok(cells) => built.push(cells),
            Err(error) => {
                tracing::warn!("grid console: the region row is not readable: {error}");
                return Vec::new();
            }
        }
    }
    for cells in built {
        table.add_row(cells);
    }
    vec![table.to_string()]
}

/// `HandleShowGridSize` (954–974): the four standing lines and the size.
///
/// The pin accumulates into a `double` (958) and multiplies each row's sizes
/// as an unchecked `int` (965), so a row's product wraps and the sum does not;
/// the port carries both. The quotient's format is .NET's `double.ToString()`
/// — see [`grid_size_km`].
async fn show_grid_size(service: &GridService<dyn RegionStore, SystemClock>) -> Vec<String> {
    let Some(rows) = whole_table(service).await else {
        return Vec::new();
    };
    let mut size: f64 = 0.0;
    for row in &rows {
        let Ok(flags) = row_flags(row) else {
            tracing::warn!("grid console: the region row is not readable");
            return Vec::new();
        };
        if flags & RegionFlag::Hyperlink.as_bits() == 0 {
            let product = row.size_x().wrapping_mul(row.size_y());
            size += f64::from(product);
        }
    }
    vec![
        "This is a very rough approximation.".to_owned(),
        "Although it will not count regions that are actually links to others over the Hypergrid, "
            .to_owned(),
        "it will count regions that are inactive but were not deregistered from the grid service"
            .to_owned(),
        "(e.g. simulator crashed rather than shutting down cleanly).\n".to_owned(),
        format!("Grid size: {} km squared.", grid_size_km(size)),
    ]
}

/// `HandleShowRegion` (976–994): the name search, one display list per row.
async fn show_region_name(
    service: &GridService<dyn RegionStore, SystemClock>,
    args: &[&str],
) -> Vec<String> {
    // `cmd.Length != 4` (978): the command words plus exactly one name. The
    // console splits on spaces, so a name with a space is two words and the
    // syntax line is the pin's answer.
    let [name] = args else {
        return vec!["Syntax: show region name <region name>".to_owned()];
    };
    let rows = match name_rows(service, name).await {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!("grid console: the region search failed: {error}");
            return Vec::new();
        }
    };
    // `regions == null || regions.Count < 1` (987): Null answers null where
    // nothing matched and MySQL an empty list; both are this line. The text
    // carries the name as typed, not the escaped pattern.
    if rows.is_empty() {
        return vec![format!("No region with name {name} found")];
    }
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        // `OutputRegionsToConsole` (1045–1049) writes one list per row, so the
        // rows before a throwing one are already out.
        match detail_row(row) {
            Ok(text) => out.push(text),
            Err(error) => {
                tracing::warn!("grid console: the region row is not readable: {error}");
                return out;
            }
        }
    }
    out
}

/// `HandleShowRegionAt` (996–1027): the position read, as one display list.
async fn show_region_at(
    service: &GridService<dyn RegionStore, SystemClock>,
    args: &[&str],
) -> Vec<String> {
    // `cmd.Length != 5` (998).
    let [x_text, y_text] = args else {
        return vec!["Syntax: show region at <x-coord> <y-coord>".to_owned()];
    };
    // `uint.TryParse` (1005, 1011), each on its own line.
    let Some(x) = parse_u32(x_text) else {
        return vec!["x-coord must be an integer".to_owned()];
    };
    let Some(y) = parse_u32(y_text) else {
        return vec!["y-coord must be an integer".to_owned()];
    };
    // `(int)Util.RegionToWorldLoc(x)` (1018): the `uint` multiply wraps and
    // the `int` cast wraps, as [`region_to_world_loc`] and `as` carry them.
    let pos_x = region_to_world_loc(x) as i32;
    let pos_y = region_to_world_loc(y) as i32;
    let row = match service.store().get_at(pos_x, pos_y, Uuid::nil()).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return vec![format!("No region found at {x},{y}")];
        }
        Err(error) => {
            tracing::warn!("grid console: the position read failed: {error}");
            return Vec::new();
        }
    };
    match detail_row(&row) {
        Ok(text) => vec![text],
        Err(error) => {
            tracing::warn!("grid console: the region row is not readable: {error}");
            Vec::new()
        }
    }
}

/// `HandleSetFlags` (1114–1139): parse the spec over each match's flags,
/// write the cell back, store the row, and say so.
async fn set_region_flags(
    service: &GridService<dyn RegionStore, SystemClock>,
    args: &[&str],
) -> Vec<String> {
    // `cmd.Length < 5` (1116): the name and the spec, and any words behind
    // them the pin never reads (it indexes `cmd[3]` and `cmd[4]` only).
    let [name, spec, ..] = args else {
        // The pin's syntax line (1118) spells `<region name>` in lower case,
        // unlike the help text's `<Region name>` (130).
        return vec!["Syntax: set region flags <region name> <flags>".to_owned()];
    };
    let rows = match name_rows(service, name).await {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!("grid console: the region search failed: {error}");
            return Vec::new();
        }
    };
    if rows.is_empty() {
        return vec!["Region not found".to_owned()];
    }
    let mut out = Vec::new();
    for row in rows {
        let previous = match row_flags(&row) {
            Ok(flags) => flags,
            Err(error) => {
                tracing::warn!("grid console: the region row is not readable: {error}");
                return out;
            }
        };
        // `ParseFlags` (1074–1112) writes a refusal per bad part as it parses,
        // ahead of the row's own line (1136).
        let mut parts: Vec<String> = Vec::new();
        let flags = parse_flags(previous, spec, &mut |part| {
            parts.push(format!("Error in flag specification: {part}"));
        });
        out.extend(parts);
        // `r.Data["flags"] = flags.ToString()` (1133) and the line at 1136,
        // which writes the enum's `ToString()` over the new value.
        row.fields()
            .data
            .insert("flags".to_owned(), Some(flags.to_string()));
        out.push(format!(
            "Set region {} to {}",
            row.region_name(),
            region_flags_to_string(flags)
        ));
        // `m_Database.Store(r)` (1137): the pin reads no answer, and a store
        // that refuses is its `false` or its exception — the exception stops
        // the loop here, the `false` does not.
        if let Err(error) = service.store().store(row).await {
            tracing::warn!("grid console: the row store failed: {error}");
            return out;
        }
    }
    out
}

/// The whole-table read `HandleShowRegions` and `HandleShowGridSize` make:
/// `m_Database.Get(0, 0, int.MaxValue, int.MaxValue, UUID.Zero)` (949, 956).
/// `None` is a failed read, which the pin lets throw.
async fn whole_table(
    service: &GridService<dyn RegionStore, SystemClock>,
) -> Option<Vec<Arc<RegionData>>> {
    match service
        .store()
        .get_range(0, 0, i32::MAX, i32::MAX, Uuid::nil())
        .await
    {
        Ok(rows) => Some(rows),
        Err(error) => {
            tracing::warn!("grid console: the whole-table read failed: {error}");
            None
        }
    }
}

/// The name search the two name commands make:
/// `m_Database.Get(Util.EscapeForLike(name), UUID.Zero)` (986, 1122). The
/// escaped pattern carries no wildcard, so this is an equality read with the
/// `LIKE` escaping applied.
async fn name_rows(
    service: &GridService<dyn RegionStore, SystemClock>,
    name: &str,
) -> Result<Vec<Arc<RegionData>>, crate::regions::RegionStoreError> {
    let pattern = escape_for_like(name);
    match service.store().get_by_name(&pattern, Uuid::nil()).await? {
        // Null answers null where nothing matched (987 tests both).
        Some(rows) => Ok(rows),
        None => Ok(Vec::new()),
    }
}

/// One summary-table row (1060–1069): name, id, position, size, flags.
fn summary_row(row: &RegionData) -> Result<Vec<String>, super::service::GridServiceError> {
    Ok(vec![
        row.region_name(),
        row.region_id().to_string(),
        format!("{},{}", row.coord_x(), row.coord_y()),
        format!("{}x{}", row.size_x(), row.size_y()),
        region_flags_to_string(row_flags(row)?),
    ])
}

/// One display-list row (1029–1043), the form `OutputRegionToConsole` writes.
/// The pin converts the `flags` cell first (1031), then reads `serverURI` and
/// `owner_uuid` through `AddRow` (1038–1039); a row that fails any of the
/// three is its exception, and the order the reads run in is the order the
/// port reads them in.
fn detail_row(row: &RegionData) -> Result<String, super::service::GridServiceError> {
    let flags = region_flags_to_string(row_flags(row)?);
    let fields = row.data();
    let mut list = DisplayList::new();
    list.add_row("Region Name", row.region_name());
    list.add_row("Region ID", row.region_id().to_string());
    list.add_row("Location", format!("{},{}", row.coord_x(), row.coord_y()));
    list.add_row("Size", format!("{}x{}", row.size_x(), row.size_y()));
    list.add_row("URI", cell(&fields, "serverURI")?);
    list.add_row("Owner ID", cell(&fields, "owner_uuid")?);
    list.add_row("Flags", flags);
    Ok(list.to_string())
}

/// `r.Data[key]` (1038–1039): a missing key is the pin's
/// `KeyNotFoundException` and a null cell its `NullReferenceException` in
/// `AddRow`'s `value.ToString()`; both stop the command.
fn cell(
    fields: &std::collections::BTreeMap<String, Option<String>>,
    key: &'static str,
) -> Result<String, super::service::GridServiceError> {
    match fields.get(key) {
        Some(Some(text)) => Ok(text.clone()),
        _ => Err(super::service::GridServiceError::UnreadableCell { key }),
    }
}

/// `Convert.ToInt32(r.Data["flags"])` (1031, 962, 1131), as
/// `service.rs`'s `row_flags` reads it.
fn row_flags(row: &RegionData) -> Result<i32, super::service::GridServiceError> {
    super::service::row_flags(row, "flags")
}

/// The `Grid size: {0} km squared.` quotient (973): `size / 1000000` as a
/// `double`, written the way .NET's `double.ToString()` writes it.
///
/// The quotient of an integer `size` by a million is a finite decimal of at
/// most eight digits, and .NET writes the shortest round-tripping form: fixed
/// notation while the decimal exponent stands at -3 or above, exponential
/// below it (`0.0001` fixed, `0.00001` as `1E-05`). Rust's `Display` answers
/// the fixed side with the same digits; the exponential side is written here
/// from the integer's own digits, which is exact because `size` is an integer
/// and a short decimal round-trips through `f64` unchanged.
fn grid_size_km(size: f64) -> String {
    // The accumulation is a sum of integer products, so the value is whole.
    let whole = size as i64;
    if size != whole as f64 {
        // Unreachable from the accumulation above; the fixed form answers it.
        return format!("{}", size / 1_000_000.0);
    }
    if whole == 0 {
        return "0".to_owned();
    }
    let negative = whole < 0;
    let digits = whole.unsigned_abs().to_string();
    // The quotient's decimal exponent: `N × 10^-6` with `N` holding `n` digits
    // is `0.N × 10^(n-6)`, trailing zeros of `N` included in the count.
    let stripped = digits.trim_end_matches('0');
    let exponent = i32::try_from(digits.len()).unwrap_or(i32::MAX) - 6;
    if exponent >= -3 {
        // Fixed notation. The quotient never reaches .NET's exponential
        // threshold from above: the whole-table read is capped at
        // `regions.results` rows of at most an `i32` wrapping product each,
        // so the sum stands below 2^45 and the quotient below 10^8, and the
        // integer it came from fits an `i64`. Rust's `Display` and .NET's
        // agree on the shortest round-tripping fixed form of that finite
        // decimal.
        return format!("{}", size / 1_000_000.0);
    }
    // Exponential: `d1[.d2..dn]E<sign><at least two digits>`.
    let mantissa = if stripped.len() == 1 {
        stripped[0..1].to_owned()
    } else {
        format!("{}.{}", &stripped[0..1], &stripped[1..])
    };
    let power = exponent - 1;
    let sign = if power >= 0 { '+' } else { '-' };
    let magnitude = power.unsigned_abs();
    format!(
        "{sign_string}{mantissa}E{sign}{magnitude:02}",
        sign_string = if negative { "-" } else { "" }
    )
}

/// `ConsoleDisplayList` (`ConsoleDisplayList.cs`): the rows as
/// `"{0,-<longest key>}{divider}{1}\n"` lines, the indent spaces ahead of each
/// line's format (the pin's `GetFormatString` prefixes the format string once
/// and `AppendFormat` runs it per row). The keys here are the fixed ASCII
/// labels of `OutputRegionToConsole`, so the UTF-16 length the pin counts and
/// the byte length agree.
struct DisplayList {
    rows: Vec<(String, String)>,
    indent: usize,
}

/// `ConsoleDisplayList.DefaultKeyValueDivider` (43).
const KEY_VALUE_DIVIDER: &str = " : ";

impl DisplayList {
    fn new() -> Self {
        Self {
            rows: Vec::new(),
            indent: 0,
        }
    }

    fn add_row(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.rows.push((key.into(), value.into()));
    }
}

/// `ConsoleDisplayList.ToString`: the indent, the longest key padded to it,
/// the divider and the value, one line per row — so the callers reach it
/// through `to_string` as they reach the pin's through `ToString()`.
impl fmt::Display for DisplayList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        let longest = self
            .rows
            .iter()
            .map(|(key, _)| key.len())
            .max()
            .unwrap_or(0);
        for (key, value) in &self.rows {
            for _ in 0..self.indent {
                out.push(' ');
            }
            out.push_str(&format!(
                "{key:<longest$}{divider}{value}\n",
                divider = KEY_VALUE_DIVIDER
            ));
        }
        f.write_str(&out)
    }
}

/// `ConsoleDisplayTable` (`ConsoleDisplayTable.cs`): the column headers and
/// the rows, each as `"{0,-<width>}"` cells separated by
/// [`DEFAULT_TABLE_SPACING`] spaces, the indent ahead of each line. A cell
/// longer than its column overflows it, as .NET's left format does.
struct DisplayTable {
    columns: Vec<(String, usize)>,
    rows: Vec<Vec<String>>,
    indent: usize,
}

/// `ConsoleDisplayTable.DefaultTableSpacing` (34).
const DEFAULT_TABLE_SPACING: usize = 2;

impl DisplayTable {
    fn new() -> Self {
        Self {
            columns: Vec::new(),
            rows: Vec::new(),
            indent: 0,
        }
    }

    fn add_column(&mut self, name: impl Into<String>, width: usize) {
        self.columns.push((name.into(), width));
    }

    fn add_row(&mut self, cells: Vec<String>) {
        self.rows.push(cells);
    }
}

/// `ConsoleDisplayTable.ToString`: the header line and every row, each
/// through [`format_line`].
impl fmt::Display for DisplayTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<String> = self.columns.iter().map(|(name, _)| name.clone()).collect();
        let mut out = String::new();
        out.push_str(&format_line(&headers, &self.columns, self.indent));
        for row in &self.rows {
            out.push_str(&format_line(row, &self.columns, self.indent));
        }
        f.write_str(&out)
    }
}

/// One formatted line: the indent, then each cell left-justified in its
/// column's width, the spacing between columns. The justification counts UTF-16
/// code units, the way the pin's `"{0,-<width>}"` does — `ConsoleDisplayTable`
/// formats every cell through `String.Format` with that template
/// (`ConsoleDisplayTable.cs` 117), and .NET aligns by `String.Length`, which
/// counts UTF-16 units. Rust's `{:<width}` pads by `chars().count()`, and the
/// two differ for a cell carrying an astral character — one Rust char, two
/// units — which a region name can hold. A cell at or past its width gets no
/// padding, as .NET's alignment does not truncate.
fn format_line(cells: &[String], columns: &[(String, usize)], indent: usize) -> String {
    let mut line = String::new();
    for _ in 0..indent {
        line.push(' ');
    }
    for (index, (cell, (_, width))) in cells.iter().zip(columns).enumerate() {
        if index != 0 {
            for _ in 0..DEFAULT_TABLE_SPACING {
                line.push(' ');
            }
        }
        line.push_str(cell);
        for _ in 0..width.saturating_sub(cell.encode_utf16().count()) {
            line.push(' ');
        }
    }
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::GridSettings;
    use crate::regions::NullRegionData;

    /// The display list pads to the longest key and joins with the divider,
    /// one line per row (`ConsoleDisplayList.GetFormatString`).
    #[test]
    fn the_display_list_pads_to_the_longest_key() {
        let mut list = DisplayList::new();
        list.add_row("Region Name", "Ferroan");
        list.add_row("Size", "256x256");
        assert_eq!(
            list.to_string(),
            "Region Name : Ferroan\n\
             Size        : 256x256\n",
            "the eleven-character key pads the four-character one"
        );
    }

    /// The summary table's columns are the pin's five widths with two spaces
    /// between them (`OutputRegionsToConsoleSummary` 1054–1058), and a cell
    /// past its column overflows it, as .NET's left format does. The recording
    /// in `fixtures/grid/service-mysql.json` carries the exact bytes of the
    /// real table and of the size lines; the Null run's `show regions` and
    /// `show grid size` steps throw before writing anything (D242), so its
    /// replay exercises neither, and this checks the widths on the production
    /// path: the table is built through [`add_summary_columns`], the same
    /// function [`show_regions`] calls, and the literal padding arithmetic
    /// below is the pin's own widths, so a width edited there turns this red.
    #[test]
    fn the_summary_table_carries_the_pins_columns() {
        let mut table = DisplayTable::new();
        add_summary_columns(&mut table);
        table.add_row(vec![
            "Ferroan".to_owned(),
            "dddddddd-dddd-4000-8000-000000000001".to_owned(),
            "32,32".to_owned(),
            "256x256".to_owned(),
            "DefaultRegion, RegionOnline".to_owned(),
        ]);
        let text = table.to_string();
        let lines: Vec<&str> = text.split('\n').collect();
        // The header line: every column padded to its width, the spacing
        // between, and nothing after the last column's padding.
        let header = lines[0];
        assert!(header.starts_with("Name"), "{header:?}");
        assert_eq!(
            header.len(),
            20 + 2 + 36 + 2 + 11 + 2 + 11 + 2 + 60,
            "{header:?}"
        );
        // The row line: the same shape, the values left-justified.
        let row = lines[1];
        assert!(row.starts_with("Ferroan               "), "{row:?}");
        assert!(
            row.contains("  32,32        256x256      DefaultRegion, RegionOnline"),
            "{row:?}"
        );
        assert_eq!(lines[2], "", "the table ends with a newline");

        let mut wide = DisplayTable::new();
        wide.add_column("Name", 4);
        wide.add_row(vec!["Ferroan East".to_owned()]);
        assert_eq!(wide.to_string(), "Name\nFerroan East\n");
    }

    /// A row the summary table reads whole: the five cells
    /// [`summary_row`] converts, the `flags` cell the pin's
    /// `Convert.ToInt32` parses (1060–1069). The size is square, as the
    /// seeded replay rows are.
    fn summary_store_row(id: u8, x: i32, y: i32, size: i32, flags: &str) -> RegionData {
        let mut data = std::collections::BTreeMap::new();
        data.insert("flags".to_owned(), Some(flags.to_owned()));
        RegionData::new(
            Uuid::from_u128(u128::from(id)),
            Uuid::nil(),
            format!("Region {id}"),
            x,
            y,
            size,
            size,
            data,
        )
    }

    /// `show_regions` over the Null provider's own store, whose rows all read:
    /// the whole production path — the whole-table read, the shared columns,
    /// the row formatting and the single write — with the answered bytes built
    /// independently of [`DisplayTable`], from the pin's widths and the pin's
    /// cell order. A width edited in [`add_summary_columns`], a column dropped
    /// from it, the call removed from [`show_regions`], or a cell read in
    /// another order all turn this red, where the arithmetic test above sees
    /// only the first two.
    #[tokio::test]
    async fn show_regions_writes_the_pins_table_over_the_null_store() {
        let service: GridService<dyn RegionStore, SystemClock> = GridService::new(
            Arc::new(NullRegionData::local()),
            Arc::new(SystemClock),
            GridSettings::default(),
            Vec::new(),
        );
        // The pin's `coordX` is the position in 256 m cells (8192 reads 32),
        // the way the seeded replay rows sit at their positions.
        service
            .store()
            .store(Arc::new(summary_store_row(1, 8192, 8192, 256, "5")))
            .await
            .unwrap();
        let out = show_regions(&service, &[]).await;
        assert_eq!(out.len(), 1, "the table is written once");
        assert_eq!(
            out[0],
            format!(
                "{:<20}  {:<36}  {:<11}  {:<11}  {:<60}\n\
                 {:<20}  {:<36}  {:<11}  {:<11}  {:<60}\n",
                "Name",
                "ID",
                "Position",
                "Size",
                "Flags",
                "Region 1",
                "00000000-0000-0000-0000-000000000001",
                "32,32",
                "256x256",
                "DefaultRegion, RegionOnline",
            ),
            "the pin's five columns over the row's five cells"
        );
    }

    /// The name column pads by UTF-16 code units, the way the pin's
    /// `"{0,-20}"` does (`ConsoleDisplayTable.cs` 117 formats every cell
    /// through `String.Format`, and .NET aligns by `String.Length`):
    /// `"Ferro\u{1F600}an"` is 8 chars and 9 units — the emoji is one char
    /// and two — so its cell carries 11 spaces to the 20-unit column, where
    /// a char-count pad carries 12. The expectation is the hand-counted
    /// space run beside the name, not a second formatter. No recorded row
    /// covers the case — every seeded and captured name is ASCII, where the
    /// two counts agree.
    #[tokio::test]
    async fn the_name_column_pads_by_utf16_units_over_a_non_bmp_name() {
        let service: GridService<dyn RegionStore, SystemClock> = GridService::new(
            Arc::new(NullRegionData::local()),
            Arc::new(SystemClock),
            GridSettings::default(),
            Vec::new(),
        );
        let mut data = std::collections::BTreeMap::new();
        data.insert("flags".to_owned(), Some("5".to_owned()));
        service
            .store()
            .store(Arc::new(RegionData::new(
                Uuid::from_u128(2),
                Uuid::nil(),
                "Ferro\u{1F600}an".to_owned(),
                8192,
                8192,
                256,
                256,
                data,
            )))
            .await
            .unwrap();
        let out = show_regions(&service, &[]).await;
        assert_eq!(out.len(), 1, "the table is written once");
        let mut want = format!(
            "{:<20}  {:<36}  {:<11}  {:<11}  {:<60}\n",
            "Name", "ID", "Position", "Size", "Flags"
        );
        // 9 units of name, 11 spaces of padding, the two-space column
        // spacing, then the four ASCII cells at their widths.
        want.push_str("Ferro\u{1F600}an");
        want.push_str(&" ".repeat(11));
        want.push_str("  ");
        want.push_str(&format!(
            "{:<36}  {:<11}  {:<11}  {:<60}\n",
            "00000000-0000-0000-0000-000000000002",
            "32,32",
            "256x256",
            "DefaultRegion, RegionOnline",
        ));
        assert_eq!(
            out[0], want,
            "the astral name's cell carries the pin's unit count of spaces"
        );
    }

    /// `show_grid_size` over the Null provider's own store: the four standing
    /// lines and the size [`show_grid_size`] writes, the lines the pin's
    /// `HandleShowGridSize` (968–973) outputs and the recording in
    /// `fixtures/grid/service-mysql.json` carries the exact bytes of — the
    /// Null run's step throws before writing (D242), so this is the
    /// always-run witness. The hyperlink row is kept out of the sum (its
    /// 512 × 512 would move the quotient to 0.32768), and the third row's
    /// 65536 × 65536 product wraps to zero in the pin's unchecked `int`
    /// (965) and in the port's `wrapping_mul` — a saturating or wider
    /// product moves the quotient and turns the last line red.
    #[tokio::test]
    async fn show_grid_size_counts_the_ordinary_rows_over_the_null_store() {
        let service: GridService<dyn RegionStore, SystemClock> = GridService::new(
            Arc::new(NullRegionData::local()),
            Arc::new(SystemClock),
            GridSettings::default(),
            Vec::new(),
        );
        // The ordinary row: 256 × 256, no flags.
        service
            .store()
            .store(Arc::new(summary_store_row(1, 8192, 8192, 256, "0")))
            .await
            .unwrap();
        // The hyperlink row: kept out of the sum.
        service
            .store()
            .store(Arc::new(summary_store_row(2, 16384, 8192, 512, "512")))
            .await
            .unwrap();
        // The wrapping row: the product leaves `i32` and wraps to zero.
        service
            .store()
            .store(Arc::new(summary_store_row(3, 0, 0, 65536, "0")))
            .await
            .unwrap();
        let out = show_grid_size(&service).await;
        assert_eq!(
            out,
            vec![
                "This is a very rough approximation.".to_owned(),
                "Although it will not count regions that are actually links to others over the Hypergrid, "
                    .to_owned(),
                "it will count regions that are inactive but were not deregistered from the grid service"
                    .to_owned(),
                "(e.g. simulator crashed rather than shutting down cleanly).\n".to_owned(),
                "Grid size: 0.065536 km squared.".to_owned(),
            ],
            "the pin's four standing lines over the one counted row's quotient"
        );
    }

    /// The grid-size quotient in .NET's two notations: fixed from `0.0001` up,
    /// exponential below it, and the exponential's digits come from the
    /// integer's own (`GridService.cs` 973 over a `double` size).
    #[test]
    fn the_grid_size_quotient_carries_the_pins_two_notations() {
        assert_eq!(grid_size_km(0.0), "0");
        assert_eq!(grid_size_km(67_108_864.0), "67.108864");
        assert_eq!(grid_size_km(1_000_000.0), "1");
        assert_eq!(grid_size_km(0.5 * 1_000_000.0), "0.5");
        assert_eq!(grid_size_km(100.0), "0.0001");
        assert_eq!(grid_size_km(81.0), "8.1E-05");
        assert_eq!(grid_size_km(80.0), "8E-05");
        assert_eq!(grid_size_km(1.0), "1E-06");
        assert_eq!(grid_size_km(-81.0), "-8.1E-05");
        assert_eq!(grid_size_km(99.0), "9.9E-05");
        assert_eq!(grid_size_km(10.0), "1E-05");
    }

    /// The flags text is the enum's `ToString()`: the set bits' names in
    /// declaration order when every bit is defined, the whole number with
    /// no names when any bit is undefined, and `0` alone (`region_flags_to_string`
    /// in `wire.rs`). The recording's set-flags cases measure the named-bits
    /// arm only — every recorded render is fully named — and the
    /// undefined-bit arm is carried by the console steps that set a bare
    /// number with an undefined bit (the pin's `HandleSetFlags` writes those
    /// lines into `fixtures/grid/service.json`), beside the assertions below,
    /// which are the pin's own enum compiled unmodified and run on .NET 10 —
    /// the probe `docs/found/Q29e.md` records.
    #[test]
    fn the_flags_text_is_the_enums_to_string() {
        assert_eq!(region_flags_to_string(0), "0");
        assert_eq!(region_flags_to_string(1), "DefaultRegion");
        assert_eq!(region_flags_to_string(5), "DefaultRegion, RegionOnline");
        assert_eq!(
            region_flags_to_string(1 | 2 | 4),
            "DefaultRegion, FallbackRegion, RegionOnline"
        );
        // The declaration's own spelling, `RegionFlags.cs` 50: capital `HG`.
        // The recording's `ListHgDefault` row measures it, because a table
        // typed from the value rather than the declaration passes every case
        // above.
        assert_eq!(region_flags_to_string(1024), "DefaultHGRegion");
        assert_eq!(
            region_flags_to_string(1028),
            "RegionOnline, DefaultHGRegion"
        );
        // The undefined-bit arm drops every name: the whole number, and the
        // first-pass review's FIX corrected the port's "names, then the
        // leftover number" spelling here (2048 was always right; 2049 was
        // not).
        assert_eq!(region_flags_to_string(2048), "2048");
        assert_eq!(region_flags_to_string(2049), "2049");
        assert_eq!(region_flags_to_string(66560), "66560");
        assert_eq!(region_flags_to_string(1073741827), "1073741827");
    }
}
