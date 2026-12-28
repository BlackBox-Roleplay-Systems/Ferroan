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
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (AddRegion 181, RegisterCommands 2698-2716, HandleClearCommand
//      2718-2735, HandleShowCommand 2737-2768, AppendParcelsSummaryReport
//      2770-2804 and AppendParcelReport 2806-2878)
//   Source/OpenSim.Framework/LandData.cs (Category 290, Flags 410, LandingType
//     426 and Status 456, the four fields the two report builders print through
//     an enum and not an int)
//   Source/OpenSim.Framework.Console/ConsoleBase.cs (Prompt 142-151, Output
//     82-84, the one call 2767 makes of the whole report)
//   Source/OpenSim.Framework.Console/ConsoleUtil.cs (TryParseConsoleInt
//     182-193)
//   Source/OpenSim.Framework.Console/RemoteConsole.cs (ReadLine 260-334)
//   Source/OpenSim.Framework.Console/CommandConsole.cs (AddCommand 290-292 and
//     its CommandInfo fill 325-333, ProcessTreeLevel 545-589)
//   Source/OpenSim.Framework.Console/ConsoleDisplayTable.cs (AddColumn 79-82,
//     AddRow 84-87, AddToStringBuilder 89-100, GetFormatString 105-123,
//     DefaultTableSpacing 43)
//   Source/OpenSim.Framework.Console/ConsoleDisplayList.cs (AddRow 104-107,
//     AddToStringBuilder 73-81, GetFormatString 86-102, DefaultKeyValueDivider
//     43)
//   Source/OpenSim.Framework.Console/ConsoleDisplayUtil.cs (ParcelNameSize 39 and
//     UserNameSize 41, the summary's first and sixth column widths, and
//     VectorSize 44, its fourth and fifth. The ID, Area and fakeID widths — 3, 6
//     and 38 — are the pin's own literals at 2776, 2777 and 2781 and not
//     constants of this file.)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The help trees are read and not measured. `tools/god-land-oracle` does run the
// pin's real `CommandConsole`, so `AddCommand` and `ProcessTreeLevel` run for
// `land clear` and `land show` beside it, but it records neither the tree nor the
// help text either one builds, which is the reason `estate_console.rs` gives for
// the same two of its own.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's land console commands (Q703): `land clear` and `land show`,
//! registered beside `monitor report`, `teleport` and the estate commands.
//!
//! The pin's registration is `LandManagementModule.RegisterCommands`
//! (`Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs`
//! 2698-2716) and its two handlers `HandleClearCommand` (2718-2735) and
//! `HandleShowCommand` (2737-2768), at Tranquillity
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. The reset `land clear` runs is
//! [`ferroan_scene::parcels::clear`] behind
//! [`ferroan_scene::TerrainFrame::land_clear`], and the two queues it leaves
//! are the region's land store and land removals, which is what makes the reset
//! survive a restart: the load reads every `land` row for the region, so one
//! parcel after a restart is one row after a clear.
//!
//! `land show` ports both its argument legs and both its report legs. The
//! summary report (`AppendParcelsSummaryReport`, 2770-2804) prints a
//! `ConsoleDisplayTable` of seven columns — parcel name, ID, area, start point,
//! end point, owner and fake ID. The detail report (`AppendParcelReport`,
//! 2806-2878) prints a `ConsoleDisplayList` of the parcel's name, local and fake
//! ID, description, snapshot ID, area, bounding box, owner, group ownership,
//! status, flags, landing type, user location, media settings, claim and sale
//! information and eight prim-count rows.
//!
//! The four OpenMetaverse enum spellings the two print — `ParcelFlags` (2834),
//! `LandingType` (2836), `ParcelStatus` (2833) and `ParcelCategory` (2866) — are
//! name tables measured off the assembly the pin binds by
//! `tools/god-land-oracle`, and so is the layout both types print: the
//! `landConsole` group of `fixtures/god-land/observations.json` carries what the
//! pin's own console wrote for all four legs of `land show`, together with the
//! table's columns, widths, indent and spacing read back off a
//! `ConsoleDisplayTable` whose text the oracle checks against the capture, and
//! the tests at the foot of this file compare the two reports against it.
//!
//! The eight prim-count rows (2842-2850) and the two bitmap-derived columns
//! (2778-2779) are left to Q656 (P5.12f), which owns the prim rows; the summary
//! table omits Starts and Ends and the detail report omits the prim rows until
//! that row lands.
//!
//! The pin's guard at 2720 and 2739 — `ConsoleScene is null || ConsoleScene ==
//! m_scene` — has no counterpart here: `ferroan-log`'s console holds no
//! per-session scene, so every session is this region's and the guard is
//! always true. docs/found/Q703.md records it.

use std::sync::Arc;

use ferroan_log::{Answer, ConsoleHandle};
use ferroan_scene::TerrainFrame;
use ferroan_scene::land_console::LandCleared;
use uuid::Uuid;

/// `land clear`'s help tree (2702-2707), the shape
/// `CommandConsole.ProcessTreeLevel` (545-589) writes: `Module` the
/// registration's category, `Shared` false, `HelpText` the `help` argument,
/// `LongHelp` the `longhelp` argument and `Description` the `descriptivehelp`
/// one (290-292, 325-333). The angle brackets are the pin's: `CreateTextNode` escapes
/// them, so an operator's `help` reads `<local-land-id>` and not a tag.
const CLEAR_HELP: &str = r#"<Level Name="land"><Level Name="clear"><Command><Module>Land</Module><Shared>False</Shared><HelpText>land clear</HelpText><LongHelp>Clear all the parcels from the region.</LongHelp><Description>Command will ask for confirmation before proceeding.</Description></Command></Level></Level>"#;
/// `land show`'s help tree (2709-2715), with the pin's own newline inside the
/// `descriptivehelp` text (2713-2714), which `CreateTextNode` carries into the
/// text node as it stands.
const SHOW_HELP: &str = "<Level Name=\"land\"><Level Name=\"show\"><Command><Module>Land</Module><Shared>False</Shared><HelpText>land show [&lt;local-land-id&gt;]</HelpText><LongHelp>Show information about the parcels on the region.</LongHelp><Description>If no local land ID is given, then summary information about all the parcels is shown.\nIf a local land ID is given then full information about that parcel is shown.</Description></Command></Level></Level>";

/// The words each command is registered under. `ferroan-log`'s console matches
/// a command by prefix and hands the handler the words after them (the
/// registered-command arm of its dispatch, `console.rs` 906-928), so these are
/// the pin's command strings already split the way the pin's console splits a
/// line, and `args[0]` here is the pin's `args[2]` there.
const CLEAR_WORDS: &[&str] = &["land", "clear"];
/// 2710.
const SHOW_WORDS: &[&str] = &["land", "show"];

/// `ConsoleBase.cs` 142-151's default, which 2724 passes and 147-148 answers an
/// empty line with.
const CLEAR_DEFAULT: &str = "n";

/// What a console call reads: the region's frame and the name its two messages
/// carry.
///
/// `region` is `m_scene.Name` (2723, 2729, 2733), captured at registration from
/// the region's own config name — the string `settings::region_info_model_for`
/// hands `RegionInfoModel::new` as the sim name, so it is the same text the
/// frame's answer carries and the two are equal on every region.
pub struct LandConsole {
    frame: Arc<TerrainFrame>,
    region: Arc<str>,
}

impl Clone for LandConsole {
    fn clone(&self) -> Self {
        Self {
            frame: Arc::clone(&self.frame),
            region: Arc::clone(&self.region),
        }
    }
}

impl LandConsole {
    /// One console surface over the region's frame and name.
    pub fn new(frame: Arc<TerrainFrame>, region: &str) -> Self {
        Self {
            frame,
            region: Arc::from(region),
        }
    }
}

/// Registers the two commands on the remote console, the way
/// `register_estate_console_commands` registers the five: unconditionally,
/// because `RegisterCommands` (2698-2716) runs whenever a console exists and
/// the pin's own guard is `MainConsole.Instance is null`, which is Ferroan's
/// `[Network] ConsoleUser` being unset.
///
/// `land clear` is registered through the asking form, because it is the pin's
/// `MainConsole.Instance.Prompt` (2723-2724) and not a plain answer: the
/// handler runs on the console's blocking thread and `ConsoleHandle::ask`
/// blocks there, which is the shape `RemoteConsole.cs` 263-265 requires of
/// `ReadLine` and the reason `Guard::register_console_prompt_command` exists.
pub fn register_land_commands(log_guard: &ferroan_log::Guard, console: LandConsole) {
    let clearing = console.clone();
    log_guard.register_console_prompt_command(CLEAR_WORDS, CLEAR_HELP, move |_args, handle| {
        clear(&clearing, handle)
    });
    let showing = console.clone();
    log_guard.register_console_command(SHOW_WORDS, SHOW_HELP, move |args| show(&showing, args));
}

/// `HandleClearCommand` (2718-2735).
///
/// The question goes to the session that asked, and the answer decides. Every
/// answer but a typed `y` takes the pin's `else` leg, because the pin's `Prompt`
/// answers with its default whenever it cannot read a line — `CanPrompt` false
/// (`ConsoleBase.cs` 144-145), or an empty line (147-148) — and Ferroan's other
/// four answers are all a line that never arrived.
fn clear(console: &LandConsole, handle: &ConsoleHandle) -> String {
    let answer = handle.ask(&clear_question(&console.region), CLEAR_DEFAULT);
    if !confirmed(&answer) {
        return aborted_line(&console.region);
    }
    match read_cleared(console) {
        Err(refusal) => refusal,
        // A scene holding no parcel map: the pin's module always holds a land
        // list, so this leg is Ferroan's own and answers with one line naming
        // the refusal rather than with a line claiming a clear that ran.
        Ok(cleared) if !cleared.reset => {
            tracing::warn!(
                "ferroan-region: a land clear reached a region holding no parcels; nothing was reset"
            );
            "land console: the region holds no parcels".to_owned()
        }
        Ok(cleared) => cleared_line(&cleared.region),
    }
}

/// `HandleShowCommand` (2737-2768), the two argument legs of it.
fn show(console: &LandConsole, args: &[&str]) -> String {
    match show_args(args) {
        ShowArgs::Summary => {
            // 2744-2746: `AppendParcelsSummaryReport` (2770-2804), the
            // `ConsoleDisplayTable` over every parcel.
            let mut report = String::new();
            match append_parcels_summary_report(console, &mut report) {
                Ok(()) => report,
                Err(err) => err,
            }
        }
        ShowArgs::BadInteger(text) => {
            // 2750-2751, through `ConsoleUtil.TryParseConsoleInt`
            // (`ConsoleUtil.cs` 182-193): the complaint carries the raw text,
            // not the trimmed one, and the handler returns without reading the
            // region.
            format!("ERROR: {text} is not a valid integer")
        }
        ShowArgs::Id(local_id) => {
            // 2753-2764: look up the parcel and print its detail report.
            match read_parcel_by_id(console, local_id) {
                Ok(Some(parcel)) => {
                    let mut report = String::new();
                    match append_parcel_report(console, &parcel, &mut report) {
                        Ok(()) => report,
                        Err(err) => err,
                    }
                }
                Ok(None) => format!("No parcel found with local ID {local_id}"),
                Err(err) => err,
            }
        }
    }
}

/// What `HandleShowCommand` decides from its arguments before it reads the
/// region.
#[derive(Debug)]
enum ShowArgs {
    /// `args.Length <= 2` (2744): no local id was given.
    Summary,
    /// `int.TryParse` refused (2750): the raw text the complaint carries.
    BadInteger(String),
    /// A local id was given and it parsed.
    Id(i32),
}

/// 2744-2750: the pin's `args` are the whole command line and `args[2]` is the
/// local id, so this reads the first word after the registered two. Extra words
/// are ignored, as `args[2]` is the only one the handler reads.
fn show_args(args: &[&str]) -> ShowArgs {
    let Some(word) = args.first() else {
        return ShowArgs::Summary;
    };
    match crate::create_region::parse_int32_text(word) {
        Ok(local_id) => ShowArgs::Id(local_id),
        // `TryParseConsoleInt` never throws and carries the text it was given.
        Err(_) => ShowArgs::BadInteger((*word).to_owned()),
    }
}

/// 2723: the question `MainConsole.Instance.Prompt` puts to the session, over
/// `ConsoleBase.Prompt` (142-151) and `RemoteConsole.ReadLine` (260-334).
fn clear_question(region: &str) -> String {
    format!("Are you sure that you want to clear all land parcels from {region} (y or n)")
}

/// 2726: `response.Equals("y", StringComparison.InvariantCultureIgnoreCase)`.
/// The comparison folds ASCII case and nothing else, which for `y` and `Y` is
/// the invariant culture's answer; a line with white around it is not `y`, and
/// `ConsoleBase.Prompt` trims nothing (147-148 replaces an empty line only).
fn confirmed(answer: &Answer) -> bool {
    matches!(answer, Answer::Text(text) if text.eq_ignore_ascii_case("y"))
}

/// 2729: `Output("Cleared all parcels from {0}", m_scene.Name)`.
fn cleared_line(region: &str) -> String {
    format!("Cleared all parcels from {region}")
}

/// 2733: `Output("Aborting clear of all parcels from {0}", m_scene.Name)`.
fn aborted_line(region: &str) -> String {
    format!("Aborting clear of all parcels from {region}")
}

/// OpenMetaverse `ParcelFlags`'s own member names, every one of them read off the
/// assembly the pin binds by `tools/god-land-oracle` and recorded in
/// `fixtures/god-land/observations.json`'s `landConsole.enums.parcelFlags`, so
/// the spellings are the package's and not a reading of a declaration order.
///
/// The flags are a bit field, and 2834 hands `ld.Flags` to
/// `ConsoleDisplayList.AddRow`, which reaches the enum's `ToString()`. That
/// answers the names of the set bits in increasing bit order joined by `", "` —
/// but only while every set bit is one the assembly names. A value carrying a
/// bit it does not name answers its whole number instead, the names beside it
/// and all, which is not what a reading of the member list suggests and is why
/// `landConsole.unnamed` measures it: `parcelFlagsNone` is 0's own name,
/// `parcelFlagsUnnamedBit` is `AllowFly`'s bit beside bit 24,
/// `parcelFlagsUnnamedBitAlone` is bit 24 on its own — the gap between 8388608
/// and 33554432 in the member list — `parcelFlagsUnnamedBetween` puts bit 24
/// between two named ones, and `parcelFlagsAllNamed` is the fixture parcel's own
/// flags, the value the detail text's Flags row carries.
///
/// The walk below is that algorithm and not the 31 branches an earlier draft
/// spelled out: a branch per bit cannot answer with the whole value's number.
fn parcel_flags_name(flags: u32) -> String {
    use ferroan_scene::parcels::edit::flags;

    /// The assembly's named bits, each beside the number `landConsole.enums`
    /// records for it. The order here is the declaration's and not the walk's:
    /// the walk below reads bits low to high whatever order this is in.
    const NAMED: &[(u32, &str)] = &[
        (flags::ALLOW_FLY, "AllowFly"),
        (flags::ALLOW_OTHER_SCRIPTS, "AllowOtherScripts"),
        (flags::FOR_SALE, "ForSale"),
        (flags::ALLOW_LANDMARK, "AllowLandmark"),
        (flags::ALLOW_TERRAFORM, "AllowTerraform"),
        (flags::ALLOW_DAMAGE, "AllowDamage"),
        (flags::CREATE_OBJECTS, "CreateObjects"),
        (flags::FOR_SALE_OBJECTS, "ForSaleObjects"),
        (flags::USE_ACCESS_GROUP, "UseAccessGroup"),
        (flags::USE_ACCESS_LIST, "UseAccessList"),
        (flags::USE_BAN_LIST, "UseBanList"),
        (flags::USE_PASS_LIST, "UsePassList"),
        (flags::SHOW_DIRECTORY, "ShowDirectory"),
        (flags::ALLOW_DEED_TO_GROUP, "AllowDeedToGroup"),
        (flags::CONTRIBUTE_WITH_DEED, "ContributeWithDeed"),
        (flags::SOUND_LOCAL, "SoundLocal"),
        (flags::SELL_PARCEL_OBJECTS, "SellParcelObjects"),
        (flags::ALLOW_PUBLISH, "AllowPublish"),
        (flags::MATURE_PUBLISH, "MaturePublish"),
        (flags::URL_WEB_PAGE, "UrlWebPage"),
        (flags::URL_RAW_HTML, "UrlRawHtml"),
        (flags::RESTRICT_PUSH_OBJECT, "RestrictPushObject"),
        (flags::DENY_ANONYMOUS, "DenyAnonymous"),
        (flags::LINDEN_HOME, "LindenHome"),
        (flags::ALLOW_GROUP_SCRIPTS, "AllowGroupScripts"),
        (flags::CREATE_GROUP_OBJECTS, "CreateGroupObjects"),
        (flags::ALLOW_A_PRIMITIVE_ENTRY, "AllowAPrimitiveEntry"),
        (flags::ALLOW_GROUP_OBJECT_ENTRY, "AllowGroupObjectEntry"),
        (flags::ALLOW_VOICE_CHAT, "AllowVoiceChat"),
        (flags::USE_ESTATE_VOICE_CHAN, "UseEstateVoiceChan"),
        (flags::DENY_AGE_UNVERIFIED, "DenyAgeUnverified"),
    ];

    let mut parts: Vec<&str> = Vec::new();
    let mut rest = flags;
    // INFALLIBLE: `isolate_lowest_one` answers a nonzero `u32`'s lowest set bit
    // and zero for zero, so `rest ^= bit` loses one bit every pass and the walk
    // ends. No bound comes from outside: `flags` is a `u32` and `u32::MAX` takes
    // the 32 passes, which is the most there are.
    while rest != 0 {
        let bit = rest.isolate_lowest_one();
        rest ^= bit;
        match NAMED.iter().find(|(named, _)| *named == bit) {
            Some(&(.., name)) => parts.push(name),
            // A bit the assembly does not name is not a name to print beside the
            // others: `landConsole.unnamed.parcelFlagsUnnamedBit` answers the whole
            // value's number, so the walk stops here and the names it has gathered
            // go with it.
            None => return flags.to_string(),
        }
    }

    // No set bit at all is the assembly's `None` (0), a named member, which
    // `landConsole.unnamed.parcelFlagsNone` records.
    if parts.is_empty() {
        "None".to_owned()
    } else {
        parts.join(", ")
    }
}

/// OpenMetaverse `LandingType`'s member names, read off the assembly the pin
/// binds by `tools/god-land-oracle` and recorded under
/// `landConsole.enums.landingType`. A value the assembly does not name prints as
/// its number, which is what .NET's `Enum.ToString()` answers, what 2836's cast
/// reaches and what `landConsole.unnamed.landingType` records off the assembly.
fn landing_type_name(landing_type: u8) -> String {
    use ferroan_scene::parcels::divide::landing;

    match landing_type {
        landing::NONE => "None".to_owned(),
        landing::LANDING_POINT => "LandingPoint".to_owned(),
        landing::DIRECT => "Direct".to_owned(),
        value => value.to_string(),
    }
}

/// OpenMetaverse `ParcelStatus`'s member names, read off the same assembly and
/// recorded under `landConsole.enums.parcelStatus`: Leased 0, LeasePending 1,
/// Abandoned 2 and None -1. The table is measured off the assembly and not read
/// off the source's own comment, because `LandData.cs` 454 gives nothing to read:
/// it says `Status of Parcel, Leased, Abandoned, For Sale`, which carries no
/// number at all, omits `LeasePending` and `None`, and names `ForSale`, a member
/// the assembly does not have. A value outside the four prints as its number, as
/// `landConsole.unnamed.parcelStatus` records.
fn parcel_status_name(status: i32) -> String {
    match status {
        -1 => "None".to_owned(),
        0 => "Leased".to_owned(),
        1 => "LeasePending".to_owned(),
        2 => "Abandoned".to_owned(),
        value => value.to_string(),
    }
}

/// OpenMetaverse `ParcelCategory`'s member names, read off the same assembly and
/// recorded under `landConsole.enums.parcelCategory`. 2866 passes `ld.Category`,
/// which is this enum and not an int, so the pin prints the member's name and an
/// unnamed value prints as its number, as `landConsole.unnamed.parcelCategory`
/// records.
fn parcel_category_name(category: i32) -> String {
    match category {
        -1 => "Any".to_owned(),
        0 => "None".to_owned(),
        1 => "Linden".to_owned(),
        2 => "Adult".to_owned(),
        3 => "Arts".to_owned(),
        4 => "Business".to_owned(),
        5 => "Educational".to_owned(),
        6 => "Gaming".to_owned(),
        7 => "Hangout".to_owned(),
        8 => "Newcomer".to_owned(),
        9 => "Park".to_owned(),
        10 => "Residential".to_owned(),
        11 => "Shopping".to_owned(),
        12 => "Stage".to_owned(),
        13 => "Other".to_owned(),
        value => value.to_string(),
    }
}

/// .NET's `bool.ToString()`, which `ConsoleDisplayList.AddRow` (104-107) reaches
/// for every value it is handed and which prints the two words with a capital and
/// the rest lower case. 2830, 2853, 2856, 2862 and 2864 pass one — 2856 through
/// `Convert.ToBoolean(ld.MediaAutoScale)` — so all five of the detail report's
/// boolean rows print these two words.
fn dotnet_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// `AppendParcelsSummaryReport` (2770-2804): the summary table over every parcel.
/// The C# prints a `ConsoleDisplayTable` with columns for parcel name, ID, area,
/// start point, end point, owner and fake ID. Ferroan's `Parcel` does not carry
/// start and end points (those are bitmap-derived and belong to Q656), so this
/// omits the Starts and Ends columns and prints the remaining five.
fn append_parcels_summary_report(console: &LandConsole, report: &mut String) -> Result<(), String> {
    use std::fmt::Write;

    // 2772: `report.AppendFormat("Land information for {0}\n", m_scene.Name)`.
    // Every newline this file writes is the pin's and not Rust's: 2772's here,
    // `GetFormatString`'s `Append('\n')` (120) for the table's header row and
    // each row, and `ConsoleDisplayList`'s (99) for the detail list's. `writeln!`
    // is how Rust writes one.
    let _ = writeln!(report, "Land information for {}", console.region);

    // 2774-2781: the `ConsoleDisplayTable`'s seven columns. Ferroan omits Starts
    // and Ends (2778-2779) because they are bitmap-derived and Q656 owns them.
    // `GetFormatString` (105-123) lays a row out as `Indent` spaces and then, for
    // every column but the first, `TableSpacing` spaces before `{i,-width}`, and
    // `AddToStringBuilder` (89-100) writes the header through the same format
    // string it writes the rows through. The two spaces below are that spacing,
    // `ConsoleDisplayTable.DefaultTableSpacing` (43), which the constructor sets
    // (67) and neither report builder changes; `Indent` is 0, the property's own
    // default, which the capture records.
    const PARCEL_NAME_SIZE: usize = 40; // ConsoleDisplayUtil.ParcelNameSize, 39
    const ID_WIDTH: usize = 3;
    const AREA_WIDTH: usize = 6;
    const USER_NAME_SIZE: usize = 35; // ConsoleDisplayUtil.UserNameSize, 41
    const FAKE_ID_WIDTH: usize = 38;

    // 2783-2803: iterate every parcel and build a row.
    let parcels = read_parcels(console);

    // Build the header row.
    let _ = writeln!(
        report,
        "{:<PARCEL_NAME_SIZE$}  {:<ID_WIDTH$}  {:<AREA_WIDTH$}  {:<USER_NAME_SIZE$}  \
         {:<FAKE_ID_WIDTH$}",
        "Parcel Name", "ID", "Area", "Owner", "fakeID"
    );

    // Build each data row.
    for parcel in &parcels {
        let owner_name = owner_name_for_parcel(console, parcel);
        let fake_id = fake_id_for_parcel(console, parcel);

        let _ = writeln!(
            report,
            "{:<PARCEL_NAME_SIZE$}  {:<ID_WIDTH$}  {:<AREA_WIDTH$}  {:<USER_NAME_SIZE$}  \
             {:<FAKE_ID_WIDTH$}",
            parcel.name, parcel.local_id, parcel.area, owner_name, fake_id
        );
    }

    Ok(())
}

/// `AppendParcelReport` (2806-2878): the detail list for one parcel. The C#
/// prints a `ConsoleDisplayList` with key-value pairs. Ferroan omits the eight
/// prim-count rows (2842-2850) because Q656 owns them.
fn append_parcel_report(
    console: &LandConsole,
    parcel: &ferroan_scene::parcels::Parcel,
    report: &mut String,
) -> Result<(), String> {
    use std::fmt::Write;

    let owner_name = owner_name_for_parcel(console, parcel);
    let fake_id = fake_id_for_parcel(console, parcel);

    // Build the key-value rows. `ConsoleDisplayList.GetFormatString` (86-102)
    // left-aligns every key to the longest key the list's own rows hold and
    // follows it with `DefaultKeyValueDivider` (43), `" : "`. The pin's list holds
    // all 44 rows, so its width is `Simwide Max Prims (owner)` (2843) at 25
    // characters and the capture's divider sits at 25. Ferroan's 36 are shorter —
    // `Authorized Buyer ID` at 19 is its longest — so 25 is the pin's number and
    // not one taken from what Ferroan happens to print, and it stays the number
    // when Q656 lands the eight: `GetFormatString` would still find the same
    // longest key. The tests witness it twice, by comparing the whole report with
    // the capture's text byte for byte — the capture's own padding included — and
    // by reading the width off the capture's longest key and not off 25.
    const KEY_WIDTH: usize = 25;

    let rows: Vec<(&str, String)> = vec![
        ("Parcel name", parcel.name.clone()),
        ("Local ID", parcel.local_id.to_string()),
        ("Fake ID", fake_id),
        ("Description", parcel.description.clone()),
        ("Snapshot ID", parcel.snapshot.to_string()),
        ("Area", parcel.area.to_string()),
        ("AABB Min", format_vector3(parcel.aabb_min)),
        ("AABB Max", format_vector3(parcel.aabb_max)),
        ("Owner", owner_name),
        (
            "Is group owned?",
            dotnet_bool(parcel.group_owned).to_owned(),
        ),
        ("GroupID", parcel.group.to_string()),
        ("Status", parcel_status_name(parcel.status)),
        ("Flags", parcel_flags_name(parcel.flags)),
        ("Landing Type", landing_type_name(parcel.landing_type)),
        ("User Location", format_vector3(parcel.location)),
        ("User look at", format_vector3(parcel.look_at)),
        ("Other clean time", parcel.other_clean_time.to_string()),
        // 2842-2850: the eight prim-count rows are omitted (Q656 owns them).
        ("Music URL", parcel.music_url.to_string()),
        (
            "Obscure Music",
            dotnet_bool(parcel.obscure_music).to_owned(),
        ),
        ("Media ID", parcel.media_id.to_string()),
        (
            "Media Autoscale",
            dotnet_bool(parcel.media_auto_scale != 0).to_owned(),
        ),
        ("Media URL", parcel.media_url.clone()),
        ("Media Type", parcel.media_type.clone()),
        ("Media Description", parcel.media_description.clone()),
        ("Media Width", parcel.media_size[0].to_string()),
        ("Media Height", parcel.media_size[1].to_string()),
        ("Media Loop", dotnet_bool(parcel.media_loop).to_owned()),
        ("Obscure MOAP", dotnet_bool(parcel.obscure_media).to_owned()),
        ("Parcel Category", parcel_category_name(parcel.category)),
        ("Claim Date", parcel.claim_date.to_string()),
        ("Claim Price", parcel.claim_price.to_string()),
        // 2870: a `float` (`LandData.cs` 589), so it prints by the rule
        // `format_vector3`'s doc records and not by an integer's.
        ("Pass Hours", parcel.pass_hours.to_string()),
        ("Pass Price", parcel.pass_price.to_string()),
        ("Auction ID", parcel.auction.to_string()),
        ("Authorized Buyer ID", parcel.auth_buyer.to_string()),
        ("Sale Price", parcel.sale_price.to_string()),
    ];

    for (key, value) in rows {
        let _ = writeln!(report, "{:<KEY_WIDTH$} : {}", key, value);
    }

    Ok(())
}

/// One `[f32; 3]` as OpenMetaverse's `Vector3.ToString()` prints it: the three
/// components in angle brackets, comma and space between, each in the general
/// format .NET's `float.ToString()` answers. 2817-2818 pass the two AABB corners,
/// 2837-2838 the user's location and look-at, and `Pass Hours` (2870) is
/// `LandData.PassHours`, a `float` at `LandData.cs` 589, reaching the same rule
/// through `to_string()`.
///
/// That rule is .NET Core 3.0+'s, and the basis for it is the pin's own build
/// configuration and not a reading of the rule: the reference tree's
/// `Directory.Build.props` sets `<TargetFramework>net10.0</TargetFramework>` for
/// every project under it, its `global.json` pins SDK 10.0.113 with
/// `rollForward: latestMajor`, and `tools/god-land-oracle`'s csproj targets
/// `net10.0` against the 10.0.114 SDK installed here — so the server that would
/// print these rows and the oracle that recorded them both run on a runtime where
/// `float.ToString()` answers the shortest text that reads back as the same value,
/// which is what Rust's `{}` answers for `f32`. OpenMetaverse is a compiled package
/// and not a source the pin carries, so the recording is the witness for the
/// brackets and the separators: `landConsole.detail.text` holds `<0, 0, 0>`,
/// `<256, 256, 0>`, `<128.5, 64, 22>` and `<130, 66.25, 22>`, and an earlier draft
/// of this file printed parentheses instead of the angle brackets and had the same
/// function twice under two names.
///
/// What the recording cannot witness is named rather than left to be inferred.
/// Every component it holds — 0, 22, 64, 66.25, 128.5, 130, 256 and Pass Hours'
/// 12.5 — is exact in a few digits, so the recording cannot tell the shortest rule
/// apart from one that rounds to fewer, and none of its components comes near a
/// magnitude where .NET's general format switches to scientific notation, which
/// Rust's `Display` never does. The two agree across the magnitudes a region's
/// parcels, avatar positions and pass hours hold. Rendering .NET's general format
/// exactly would be new code the closing evidence could not witness for the
/// magnitudes where it differs, so the claim is bounded here instead.
fn format_vector3(v: [f32; 3]) -> String {
    format!("<{}, {}, {}>", v[0], v[1], v[2])
}

/// Look up the owner name for a parcel. The C# reads the group name if the parcel
/// is group-owned, otherwise the user name. Ferroan has no user-management module
/// yet, so this falls back to the UUID.
fn owner_name_for_parcel(
    _console: &LandConsole,
    parcel: &ferroan_scene::parcels::Parcel,
) -> String {
    // The C# reads m_groupManager.GetGroupRecord or m_userManager.GetUserName.
    // Ferroan has neither, so the owner is the UUID.
    if parcel.group_owned {
        format!("Group {}", parcel.group)
    } else {
        parcel.owner.to_string()
    }
}

/// The parcel's fake ID: the detail report's `Fake ID` row (2813) and the
/// summary's last column, whose width 2781 passes as the literal 38.
///
/// The pin reads `lo.FakeID` off the land object and has no leg where that read
/// fails. `LandData`'s constructor assigns the field `UUID.Random()`
/// (`LandData.cs` 748) and `LandObject.UpdateGeometryValues` (1203-1331),
/// whose fake-ID assignment is at 1292, rewrites it from the parcel's own
/// cells, so by the time 2813 prints it the number is simply there. Ferroan derives the same number from the region's
/// parcel map — `ParcelMap::parcel_fake_id`, which walks the map's cells the way
/// the pin's own walk does — and a derivation can be refused where a field read
/// cannot, so this function has four failure legs the pin does not have.
///
/// Every one of them logs the reason and answers the nil id rather than dropping
/// the row or answering a refusal, because the pin prints a `Fake ID` row in
/// both reports and a report with a row missing reads as a different parcel's
/// report. That is a deviation and not a port, and docs/found/Q703.md records
/// it. The refusal shape `read_cleared` uses is not available here: it answers
/// the console's one line, and a report is one line carrying forty-four rows.
///
/// The `blocking_wait` is safe here for the reason `read_cleared`'s doc gives:
/// the console dispatches a registered command on a `spawn_blocking` thread
/// (`ferroan-log`'s `console.rs` 906-928), which is not a runtime worker.
///
/// None of the four legs is reachable from a region that is running. A
/// lookup-reached parcel always has a cell, which is what `parcel_fake_id`
/// refuses on; the region handle is a plain read of the scene's `RegionInfo`;
/// and the two legs that remain — a region holding no parcel map, and a frame
/// whose worker has been stopped — leave the console with no parcel to report at
/// all, or with one only inside a shutdown. The test
/// `a_stopped_region_still_prints_the_nil_fake_id` drives the second of them.
fn fake_id_for_parcel(console: &LandConsole, parcel: &ferroan_scene::parcels::Parcel) -> String {
    let map = match console.frame.parcels() {
        Some(map) => map,
        None => {
            tracing::warn!(
                "ferroan-region: the land console has no parcel map to derive a fake id from"
            );
            return Uuid::nil().to_string();
        }
    };
    let pending = match console.frame.region_handle() {
        Ok(pending) => pending,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the land console could not read the region handle: {error}"
            );
            return Uuid::nil().to_string();
        }
    };
    let region_handle = match pending.blocking_wait() {
        Ok(region_handle) => region_handle,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the region did not answer the handle the fake id needs: {error}"
            );
            return Uuid::nil().to_string();
        }
    };
    match map.parcel_fake_id(region_handle, parcel.local_id) {
        Some(id) => id.to_string(),
        None => {
            tracing::warn!(
                "ferroan-region: the parcel map holds no cell for local id {}",
                parcel.local_id
            );
            Uuid::nil().to_string()
        }
    }
}

/// Read all parcels from the frame. Returns an empty vector if there are no parcels.
fn read_parcels(console: &LandConsole) -> Vec<ferroan_scene::parcels::Parcel> {
    match console.frame.parcels() {
        Some(map) => map.parcels().to_vec(),
        None => {
            tracing::debug!("ferroan-region: the land console has no parcel map");
            Vec::new()
        }
    }
}

/// `Clear(true)` through the frame, waited for the way `teleport_console` waits
/// for a server-initiated teleport: the console dispatches a registered command
/// on a `spawn_blocking` thread, which is not a runtime worker, so
/// [`ferroan_scene::Pending::blocking_wait`] is safe here and is what keeps the
/// handler's line honest about a reset that has run.
///
/// The pin has no leg where this fails — its scene is beside the module — so
/// the refusal is Ferroan's own and answers the way `estate console` answers a
/// read that cannot reach the scene.
fn read_cleared(console: &LandConsole) -> Result<LandCleared, String> {
    let pending = match console.frame.land_clear() {
        Ok(pending) => pending,
        Err(error) => {
            tracing::warn!("ferroan-region: the land console could not reach the frame: {error}");
            return Err("land console: the region has no scene".to_owned());
        }
    };
    match pending.blocking_wait() {
        Ok(cleared) => Ok(cleared),
        Err(error) => {
            tracing::warn!("ferroan-region: the land console could not read the region: {error}");
            Err("land console: the region could not be read".to_owned())
        }
    }
}

/// Read a parcel by its local ID. Returns `Ok(Some(parcel))` if found,
/// `Ok(None)` if not found or if there is no parcel map.
fn read_parcel_by_id(
    console: &LandConsole,
    local_id: i32,
) -> Result<Option<ferroan_scene::parcels::Parcel>, String> {
    match console.frame.parcels() {
        Some(map) => Ok(map.by_local_id(local_id).cloned()),
        None => {
            tracing::debug!("ferroan-region: the land console has no parcel map");
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGION: &str = "Ferroan Test";

    /// 2723-2724's interpolated question, byte for byte.
    #[test]
    fn the_question_is_the_pins_own() {
        assert_eq!(
            clear_question(REGION),
            "Are you sure that you want to clear all land parcels from Ferroan Test (y or n)"
        );
    }

    /// 2729 and 2733's two format strings, and the default 2724 passes.
    #[test]
    fn the_two_output_lines_and_the_default_are_the_pins_own() {
        assert_eq!(
            cleared_line(REGION),
            "Cleared all parcels from Ferroan Test"
        );
        assert_eq!(
            aborted_line(REGION),
            "Aborting clear of all parcels from Ferroan Test"
        );
        assert_eq!(CLEAR_DEFAULT, "n");
    }

    /// 2726 takes `y` and nothing else, case-insensitive. Every other answer is
    /// the pin's `else` leg, including the four Ferroan ones, because each is a
    /// line that never arrived and `ConsoleBase.Prompt` answers those with its
    /// default (144-145, 147-148).
    #[test]
    fn only_a_typed_y_confirms() {
        for text in ["y", "Y"] {
            assert!(confirmed(&Answer::Text(text.to_owned())), "{text} confirms");
        }
        for text in [
            "n", "N", "", "yes", "y ", " y", "y\n", "yy", "yeah", "1", "true",
        ] {
            assert!(
                !confirmed(&Answer::Text(text.to_owned())),
                "{text:?} does not confirm"
            );
        }
        assert!(!confirmed(&Answer::SessionGone));
        assert!(!confirmed(&Answer::TimedOut));
        assert!(!confirmed(&Answer::Stopped));
        assert!(!confirmed(&Answer::AlreadyOpen));
    }

    /// 2744: `args.Length <= 2` is no local id.
    #[test]
    fn no_word_is_the_summary_leg() {
        assert!(matches!(show_args(&[]), ShowArgs::Summary));
    }

    /// 2750-2751: the complaint carries the raw text, and the grammar is
    /// `int.TryParse`'s — `NumberStyles.Integer` under en-US, which is what
    /// `create_region::parse_int32_text` reads and what the `console` fixture
    /// group measures at the pin (`console parse int [1,000] ->
    /// EX:FormatException`).
    #[test]
    fn a_word_that_is_not_an_integer_is_the_complaint_leg() {
        for word in [
            "abc",
            "",
            " ",
            "1.0",
            "1,000",
            "1e3",
            "0x10",
            "-",
            "+",
            "99999999999999",
            "7x",
        ] {
            match show_args(&[word]) {
                ShowArgs::BadInteger(text) => assert_eq!(text, word, "{word:?} is carried raw"),
                other => panic!("{word:?} answered {other:?}"),
            }
        }
    }

    /// 2750's `args[2]`, and the white and the sign `NumberStyles.Integer`
    /// carries. A run past `i32` is the pin's `OverflowException`, which
    /// `TryParse` answers with false and not with a throw, so it is the
    /// complaint leg and not the id leg.
    #[test]
    fn a_word_that_is_an_integer_is_the_id_leg() {
        for (word, expected) in [
            ("1", 1),
            ("7", 7),
            (" 7 ", 7),
            ("+7", 7),
            ("-1", -1),
            ("0", 0),
            ("2147483647", i32::MAX),
            ("-2147483648", i32::MIN),
        ] {
            match show_args(&[word]) {
                ShowArgs::Id(local_id) => assert_eq!(local_id, expected, "{word:?}"),
                other => panic!("{word:?} answered {other:?}"),
            }
        }
    }

    /// 2750 reads `args[2]` and nothing after it, so a fourth word is ignored.
    #[test]
    fn words_after_the_local_id_are_ignored() {
        assert!(matches!(show_args(&["7", "extra"]), ShowArgs::Id(7)));
        assert!(matches!(
            show_args(&["abc", "extra"]),
            ShowArgs::BadInteger(_)
        ));
    }

    /// The two help trees carry the pin's own four strings, with the angle
    /// brackets of 2710's `help` argument escaped as `CreateTextNode` escapes
    /// them and 2713-2714's newline standing.
    #[test]
    fn the_help_trees_carry_the_pins_own_text() {
        for (help, text, long, description) in [
            (
                CLEAR_HELP,
                "land clear",
                "Clear all the parcels from the region.",
                "Command will ask for confirmation before proceeding.",
            ),
            (
                SHOW_HELP,
                "land show [&lt;local-land-id&gt;]",
                "Show information about the parcels on the region.",
                "If no local land ID is given, then summary information about all the parcels is shown.\nIf a local land ID is given then full information about that parcel is shown.",
            ),
        ] {
            assert!(help.contains("<Module>Land</Module>"), "{text}");
            assert!(help.contains("<Shared>False</Shared>"), "{text}");
            assert!(help.contains(&format!("<HelpText>{text}</HelpText>")));
            assert!(help.contains(&format!("<LongHelp>{long}</LongHelp>")));
            assert!(help.contains(&format!("<Description>{description}</Description>")));
        }
    }

    /// The fake id's one reachable refusal. A frame whose worker has been
    /// stopped still holds its parcel map — `TerrainFrame::parcels` is a field
    /// read and no door — and refuses the region handle with
    /// `TerrainError::Stopped`, which is the leg `land show` meets inside a
    /// shutdown. The pin has no such leg, so what this witnesses is Ferroan's
    /// own answer and not something a capture could settle: the nil id, logged
    /// under the reason, and the report still served with its row intact.
    ///
    /// The stop is waited for and not raced. `stop` only sends the request; the
    /// run loop returns on it and drops the channel, and until that happens the
    /// send succeeds and the leg below is the handle read's, not the refusal's.
    /// The bounded poll is that wait, and a frame that went on answering fails
    /// this test rather than letting the assertion below pass for the wrong
    /// reason.
    #[test]
    fn a_stopped_region_still_prints_the_nil_fake_id() {
        use ferroan_scene::parcels::test_parcel_cover;
        use std::time::Duration;

        let map = test_parcel_cover(Uuid::from_u128(7), 0);
        let parcel = map.parcels()[0].clone();
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(map))
                .expect("a region with no heightmap still starts a frame"),
        );
        assert!(frame.parcels().is_some(), "the frame holds the parcel map");

        frame.stop();
        let mut refused = false;
        for _ in 0..500 {
            if frame.region_handle().is_err() {
                refused = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        assert!(
            refused,
            "the stopped frame went on answering the region handle"
        );

        let console = LandConsole::new(frame, REGION);
        assert_eq!(
            fake_id_for_parcel(&console, &parcel),
            Uuid::nil().to_string(),
            "a region the frame has stopped prints the nil fake id and not a row the pin cannot print"
        );
    }
}

/// The replay of the `landConsole` group of
/// [fixtures/god-land](../../../fixtures/god-land/README.md), recorded by
/// `tools/god-land-oracle` from the pin's own `CommandConsole` at the revision
/// the file names: a real `LandManagementModule` over a real scene, `land show`
/// typed into it, and the text the module's two report builders wrote captured
/// beside the parcel record, the four enum tables, the region handle and the
/// region name that produced it.
///
/// Every expectation below is a string in that file. Nothing here works out what
/// the pin would have printed by reading a Ferroan value, and no case compares
/// one Ferroan function with another: the frame is started over the capture's own
/// parcel record and the console is handed the capture's own region name and
/// region handle, so what is compared is the port's output against the pin's.
///
/// Three cells are not the pin's and each is asserted rather than skipped: the
/// summary's Starts and Ends columns (2778-2779), which are bitmap-derived and
/// which Q656 (P5.12f) owns; the detail report's eight prim-count rows
/// (2842-2850), which Q656 owns with them; and the Owner cell, which the pin
/// reads from its user stand-in (2794-2797, 2825-2828) and Ferroan answers with
/// the owner's id because the console has no user-management reach
/// (docs/found/Q703.md).
#[cfg(test)]
mod capture {
    use super::*;
    use serde::Deserialize;
    use std::path::Path;

    /// `ConsoleDisplayList.DefaultKeyValueDivider` (43), which 86-102 puts between
    /// every key and its value.
    const DIVIDER: &str = " : ";

    /// 2778-2779: the two columns `AppendParcelsSummaryReport` adds and Ferroan
    /// does not, because they are cut from the parcel's bitmap and Q656 (P5.12f)
    /// owns the bitmap's reads.
    const Q656_COLUMNS: [&str; 2] = ["Starts", "Ends"];

    /// 2842-2850: the eight rows `AppendParcelReport` adds beside them, every one
    /// a count off the region's prim tracker, which Q656 (P5.12f) owns.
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

    /// The fixture reader every test below goes through, and the one place the
    /// recording's own revision is checked.
    ///
    /// Every expectation these tests hold is a string the pin's console wrote, so
    /// "the recording is at the pin" has to be a fact a test checks rather than a
    /// fact a comment asserts: the file records the revision it was recorded at,
    /// and a fixture regenerated at another pin would leave all nine tests
    /// comparing against a different console's output while still passing. The
    /// reset's fixture is checked the same way, in
    /// `crates/ferroan-scene/src/frame/tests/land_console.rs`'s `pin_reset`.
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

    /// One group of the fixture: the two report texts, the parcel and enums that
    /// produced them, and the region the console was named over. The file carries
    /// more than this reads — the package, the god-land cases and the stand-ins'
    /// other answers — and serde passes the rest by.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Capture {
        enums: Enums,
        unnamed: Unnamed,
        region_name: String,
        region_handle: u64,
        stand_ins: StandIns,
        parcel: ParcelCapture,
        summary: Summary,
        detail: Detail,
    }

    /// The four enums the report builders print, every member named and numbered
    /// off the assembly the pin binds.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Enums {
        parcel_flags: Vec<Member>,
        landing_type: Vec<Member>,
        parcel_status: Vec<Member>,
        parcel_category: Vec<Member>,
    }

    #[derive(Deserialize)]
    struct Member {
        name: String,
        value: i64,
    }

    /// What each enum's `ToString()` answers for a value the assembly does not
    /// name. The bit field's four are the leg a reading of the member list gets
    /// wrong: a value carrying an unnamed bit answers its whole number and not the
    /// names of the bits beside it.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Unnamed {
        parcel_status: String,
        landing_type: String,
        parcel_category: String,
        parcel_flags_none: String,
        parcel_flags_unnamed_bit: String,
        parcel_flags_unnamed_bit_alone: String,
        parcel_flags_unnamed_between: String,
        parcel_flags_all_named: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct StandIns {
        parcel_owner: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ParcelCapture {
        record: Record,
        fake_id: String,
        claim_date: i32,
        aabb_min: [f32; 3],
        aabb_max: [f32; 3],
        owner_name: String,
    }

    /// The `LandData` fields the two builders read, as the oracle read them off
    /// the parcel it built.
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

    /// `AppendParcelsSummaryReport`'s table: the seven columns 2775-2781 names,
    /// the indent and spacing 105-123 lays them out with, the seven cells
    /// 2798-2799 put in the row and the text the pin wrote.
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

    /// `AppendParcelReport`'s list, as the text the pin wrote.
    #[derive(Deserialize)]
    struct Detail {
        text: String,
    }

    impl Capture {
        /// The parcel the pin handed the two builders, field by field out of
        /// `parcel.record`, with the two AABB corners and the claim date the
        /// oracle recorded beside it.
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

        /// The console the two builders read: a frame started over the capture's
        /// parcel, holding the capture's region handle — which is what makes
        /// 2813's fake ID the capture's and not a zero — under the capture's
        /// region name.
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
        }

        /// The pin's detail text with the two legs Ferroan does not carry cut out,
        /// every other byte the pin's: the eight prim-count rows 2842-2850, which
        /// Q656 (P5.12f) owns, and the Owner cell, which the pin reads from its
        /// user stand-in and Ferroan answers with the owner's id.
        fn expected_detail(&self) -> String {
            let mut expected = String::new();
            for line in self.detail.text.lines() {
                let (key, value) = self.split_row(line);
                if PRIM_ROWS.contains(&key.trim_end()) {
                    continue;
                }
                expected.push_str(key);
                expected.push_str(DIVIDER);
                if key.trim_end() == "Owner" {
                    expected.push_str(&self.stand_ins.parcel_owner);
                } else {
                    expected.push_str(value);
                }
                expected.push('\n');
            }
            expected
        }

        /// The pin's summary text with the two columns Q656 owns cut out: the
        /// header 2772 wrote, then the table's header row and the parcel's row
        /// through the five columns Ferroan prints, laid out with the capture's own
        /// widths and spacing.
        fn expected_summary(&self) -> String {
            let columns: Vec<&Column> = self
                .summary
                .columns
                .iter()
                .filter(|column| !Q656_COLUMNS.contains(&column.name.as_str()))
                .collect();
            let widths: Vec<usize> = columns.iter().map(|column| column.width).collect();
            let header: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
            let record = &self.parcel.record;
            let local_id = record.local_id.to_string();
            let area = record.area.to_string();
            let cells: Vec<&str> = vec![
                &record.name,
                &local_id,
                &area,
                // The pin prints the stand-in's answer for the owner
                // (2794-2797); Ferroan prints the owner's id, its fallback.
                &self.stand_ins.parcel_owner,
                &self.parcel.fake_id,
            ];
            let mut expected = format!("{}\n", self.summary.header);
            expected += &table_row(&widths, &header, self.summary.indent, self.summary.spacing);
            expected += &table_row(&widths, &cells, self.summary.indent, self.summary.spacing);
            expected
        }

        /// The column `ConsoleDisplayList.GetFormatString` (86-102) puts every row's
        /// divider at: the longest key its rows hold, left-aligned, then
        /// `DefaultKeyValueDivider` (43). The width is therefore the capture's own
        /// and not a number this file invents.
        fn divider_at(&self) -> usize {
            self.detail
                .text
                .lines()
                .map(|line| line.find(DIVIDER).expect("every row carries the divider"))
                .min()
                .expect("the detail text has rows")
        }

        /// One row of the detail text as the key exactly as the pin padded it, and
        /// the value after the divider.
        fn split_row<'a>(&self, line: &'a str) -> (&'a str, &'a str) {
            let at = self.divider_at();
            (&line[..at], &line[at + DIVIDER.len()..])
        }

        /// One row's value out of the pin's detail text, by the key 2806-2878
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

    /// `ConsoleDisplayTable.GetFormatString` (105-123) as the capture's own widths
    /// and cells lay a row out: `Indent` spaces, then for every column but the
    /// first `TableSpacing` spaces before the cell left-aligned to its width.
    /// `{i,-width}` does not truncate, so a cell longer than its column takes the
    /// room it needs and every column after it starts later.
    ///
    /// `the_capture_lays_out_as_the_pins_table_does` rebuilds the captured text
    /// with this on every run, so the offsets the comparisons read are the pin's
    /// and not this function's idea of them.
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

    /// What licenses every comparison below to read the fixture at an offset: the
    /// captured text, rebuilt from the captured columns and cells, is the captured
    /// text. If this function and the pin's table disagreed, the assertion fails
    /// here and not silently in a report comparison.
    #[test]
    fn the_capture_lays_out_as_the_pins_table_does() {
        let capture = fixture().land_console;
        let lines: Vec<&str> = capture.summary.text.split('\n').collect();
        // `RunCommand` captured the text with the newline the pin's `Output`
        // wrote, so the last element is empty.
        assert_eq!(lines.last(), Some(&""));
        assert_eq!(lines.len(), 4, "{}", capture.summary.text);
        assert_eq!(lines[0], capture.summary.header);

        let widths: Vec<usize> = capture
            .summary
            .columns
            .iter()
            .map(|column| column.width)
            .collect();
        let cells: Vec<&str> = capture.summary.cells.iter().map(String::as_str).collect();
        assert_eq!(cells.len(), widths.len());

        let header: Vec<&str> = capture
            .summary
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect();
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
        // The pin's name cell runs past its column and the row is longer than the
        // header's, which is what `{i,-width}` does and what `table_row` above
        // reproduces.
        assert!(lines[2].chars().count() > lines[1].chars().count());

        // The cells are the record's own, so the five `expected_summary` lays out
        // are the pin's five cells and not a re-listing of them: the two the pin
        // prints for the bitmap-derived columns are the ones Ferroan cuts.
        let record = &capture.parcel.record;
        assert_eq!(cells[0], record.name);
        assert_eq!(cells[1], record.local_id.to_string());
        assert_eq!(cells[2], record.area.to_string());
        assert_eq!(cells[5], capture.parcel.owner_name);
        assert_eq!(cells[6], capture.parcel.fake_id);
        for index in [3, 4] {
            assert!(Q656_COLUMNS.contains(&capture.summary.columns[index].name.as_str()));
        }
    }

    /// `AppendParcelsSummaryReport` (2770-2804), against the text the pin wrote
    /// for it: 2772's header, then the table's header row and the parcel's row
    /// through the five columns Ferroan prints. The two Q656 owns are cut by name
    /// out of the capture's own column list, and the Owner cell is the pin's
    /// stand-in's id and not its name.
    #[test]
    fn the_summary_report_matches_the_pin() {
        let capture = fixture().land_console;
        let names: Vec<&str> = capture
            .summary
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect();
        assert_eq!(
            names,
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

        let console = capture.console();
        let mut report = String::new();
        append_parcels_summary_report(&console, &mut report).expect("the summary builds");
        assert_eq!(report, capture.expected_summary());

        // The two columns Q656 owns are cut and not mangled: neither the column
        // names nor the pin's own cells for them appear anywhere in the report.
        for line in report.lines() {
            for column in Q656_COLUMNS {
                assert!(!line.contains(column), "{column} is Q656's: {line}");
            }
            for cell in &capture.summary.cells[3..5] {
                assert!(!line.contains(cell), "{cell} is Q656's: {line}");
            }
        }
        // The fake ID is the capture's, which is the region handle's witness: a
        // frame that never installed one answers a zero uuid here.
        assert!(report.contains(&capture.parcel.fake_id), "{report}");
        // The owner cell is Ferroan's fallback and not the pin's stand-in's name.
        assert_ne!(capture.parcel.owner_name, capture.stand_ins.parcel_owner);
        assert!(report.contains(&capture.stand_ins.parcel_owner), "{report}");
        assert!(!report.contains(&capture.parcel.owner_name), "{report}");
    }

    /// `AppendParcelReport` (2806-2878), against the text the pin wrote for it:
    /// every row byte for byte, with the eight prim-count rows 2842-2850 cut by
    /// name and the Owner cell answered by Ferroan's fallback.
    #[test]
    fn the_detail_report_matches_the_pin() {
        let capture = fixture().land_console;
        let parcel = capture.parcel();
        let console = capture.console();

        let mut report = String::new();
        append_parcel_report(&console, &parcel, &mut report).expect("the detail builds");
        assert_eq!(report, capture.expected_detail());

        // The cut rows are cut by name, and the count and the key width are the
        // capture's own, so neither is a number this file chose.
        let rows: Vec<&str> = capture.detail.text.lines().collect();
        assert!(rows.len() > PRIM_ROWS.len());
        assert_eq!(report.lines().count(), rows.len() - PRIM_ROWS.len());
        let longest = rows
            .iter()
            .map(|line| capture.split_row(line).0.trim_end().chars().count())
            .max()
            .expect("the detail text has rows");
        assert_eq!(longest, capture.divider_at());
        assert_eq!(longest, "Simwide Max Prims (owner)".chars().count());
        for line in report.lines() {
            for prim in PRIM_ROWS {
                assert!(
                    !line.starts_with(prim),
                    "{prim} is Q656's and the port printed it: {line}"
                );
            }
        }
    }

    /// Every member of `ParcelFlags` the assembly names, spelled as the assembly
    /// spells it — 32 of them, 0 among them — and the two `Url` spellings an
    /// earlier draft read as `URLWebPage` and `URLRawHTML` off a declaration
    /// order.
    #[test]
    fn every_parcels_flag_member_is_the_pins_spelling() {
        let capture = fixture().land_console;
        assert_eq!(capture.enums.parcel_flags.len(), 32);
        for member in &capture.enums.parcel_flags {
            let value = u32::try_from(member.value).expect("the assembly names a bit");
            assert_eq!(
                parcel_flags_name(value),
                member.name,
                "{} is the assembly's spelling",
                member.name
            );
        }
    }

    /// `LandingType`'s three members, and the number a fourth value answers.
    #[test]
    fn every_landing_type_member_is_the_pins_spelling() {
        let capture = fixture().land_console;
        let names: Vec<&str> = capture
            .enums
            .landing_type
            .iter()
            .map(|member| member.name.as_str())
            .collect();
        assert_eq!(names, ["None", "LandingPoint", "Direct"]);
        for member in &capture.enums.landing_type {
            let value = u8::try_from(member.value).expect("the assembly names a member");
            assert_eq!(landing_type_name(value), member.name, "{}", member.name);
        }
        assert_eq!(landing_type_name(99), capture.unnamed.landing_type);
    }

    /// `ParcelStatus`'s four members and nothing a comment invented. `LandData.cs`
    /// 454's comment reads `Status of Parcel, Leased, Abandoned, For Sale`: it
    /// carries no number, omits `LeasePending` and `None` and names a `ForSale` the
    /// assembly does not have, which is why an earlier draft's table printed one for
    /// 2 and `Abandoned` for 1.
    #[test]
    fn every_parcel_status_member_is_the_pins_spelling() {
        let capture = fixture().land_console;
        let names: Vec<&str> = capture
            .enums
            .parcel_status
            .iter()
            .map(|member| member.name.as_str())
            .collect();
        assert_eq!(names, ["Leased", "LeasePending", "Abandoned", "None"]);
        for member in &capture.enums.parcel_status {
            let value = i32::try_from(member.value).expect("the assembly names a member");
            assert_eq!(parcel_status_name(value), member.name, "{}", member.name);
        }
        assert_eq!(parcel_status_name(99), capture.unnamed.parcel_status);
    }

    /// `ParcelCategory`'s 15 members. 2866 passes `ld.Category`, which is this
    /// enum and not an int, so an earlier draft printed the fixture parcel's
    /// number where the pin printed `Business`.
    #[test]
    fn every_parcel_category_member_is_the_pins_spelling() {
        let capture = fixture().land_console;
        assert_eq!(capture.enums.parcel_category.len(), 15);
        for member in &capture.enums.parcel_category {
            let value = i32::try_from(member.value).expect("the assembly names a member");
            assert_eq!(parcel_category_name(value), member.name, "{}", member.name);
        }
        assert_eq!(parcel_category_name(99), capture.unnamed.parcel_category);
    }

    /// The bit field's unnamed-bit leg, which a reading of the member list gets
    /// wrong: a value carrying a bit the assembly does not name answers its whole
    /// number and not the names of the bits beside it. `parcelFlagsAllNamed` is
    /// the fixture parcel's own flags, cast the way 2834 casts them, and it is the
    /// value the detail text's Flags row carries.
    #[test]
    fn an_unnamed_flag_bit_answers_the_pins_number() {
        let capture = fixture().land_console;
        let unnamed = &capture.unnamed;
        assert_eq!(parcel_flags_name(0), unnamed.parcel_flags_none);
        assert_eq!(
            parcel_flags_name(1 | (1 << 24)),
            unnamed.parcel_flags_unnamed_bit
        );
        assert_eq!(
            parcel_flags_name(1 << 24),
            unnamed.parcel_flags_unnamed_bit_alone
        );
        assert_eq!(
            parcel_flags_name((1 << 24) | (1 << 25) | 1),
            unnamed.parcel_flags_unnamed_between
        );
        assert_eq!(
            parcel_flags_name(capture.parcel.record.flags),
            unnamed.parcel_flags_all_named
        );
        assert_eq!(
            capture.detail_value("Flags"),
            unnamed.parcel_flags_all_named
        );
    }

    /// The five boolean rows 2830, 2853, 2856, 2862 and 2864 print through
    /// `ConsoleDisplayList.AddRow` (104-107), which reaches .NET's
    /// `bool.ToString()`: the two words with a capital and the rest lower case.
    /// An earlier draft's `to_string()` answered Rust's `true` and `false`, and
    /// its own fourth row was the one place it spelled them right.
    #[test]
    fn the_five_boolean_rows_answer_the_pins_two_words() {
        let capture = fixture().land_console;
        let record = &capture.parcel.record;
        assert_eq!(dotnet_bool(true), "True");
        assert_eq!(dotnet_bool(false), "False");
        for (row, value) in [
            ("Is group owned?", record.is_group_owned),
            ("Obscure Music", record.obscure_music),
            ("Media Autoscale", record.media_auto_scale != 0),
            ("Media Loop", record.media_loop),
            ("Obscure MOAP", record.obscure_media),
        ] {
            assert_eq!(capture.detail_value(row), dotnet_bool(value), "{row}");
        }
    }
}
