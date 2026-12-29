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
//! `land show` ports both its argument legs and both its report legs, complete:
//! the summary report (`AppendParcelsSummaryReport`, 2770-2804) prints a
//! `ConsoleDisplayTable` of all seven of the pin's columns — parcel name, ID,
//! area, start point, end point, owner and fake ID — and the detail report
//! (`AppendParcelReport`, 2806-2878) prints all 44 rows of a
//! `ConsoleDisplayList`: the parcel's name, local and fake ID, description,
//! snapshot ID, area, bounding box, owner, group ownership, status, flags,
//! landing type, user location, media settings, claim and sale information and
//! the eight prim rows (2842-2850).
//!
//! Both legs read one live snapshot of the region, [`read_snapshot`] through
//! [`ferroan_scene::TerrainFrame::land_snapshot`], and not
//! [`TerrainFrame::parcels`]: that handle is the load-time map, a parcel edit
//! replaces the scene's copy and leaves it alone, so a report built from it
//! answers with the parcels the region started with. The snapshot carries the map,
//! the region handle, the two capacity inputs, [`PrimCountModule`]'s per-parcel
//! counts and every parcel's bitmap-derived endpoints, and one post per report
//! answers all of it.
//!
//! The owner cell is the pin's two legs (2791-2796 and 2822-2829): a group-owned
//! parcel prints its group's record name or `Unknown Group`, every other parcel
//! prints its owner's resident name or `UnknownUMM2 <uuid>`, and an id neither
//! service holds prints `UnknownUMM2 <uuid>` on the row that first meets it and
//! `Unknown <uuid>` on every row after it, 1080 having left the record 1010-1018
//! builds in the cache with 1076's flag set for 1006 to answer 402's join over.
//! Both names arrive
//! through the [`LandConsole::owner_names`] and [`LandConsole::group_names`] seams,
//! which [`name_seams`] installs at the registration over the region's own
//! owner-identity reach — the same two services, the same four configuration
//! values and the same gates as the frame's text-box path — so a running region
//! resolves a resident and a group the grid holds a record of and answers the pin's
//! miss text for an id neither holds one of. Ferroan ports no user-management
//! module and no groups module of its own; the two seams are where the pin's
//! `m_userManager` (186) and `m_groupManager` (187) land, and `estate_console.rs`
//! records the one call it does not yet install.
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
//! The eight prim rows (2842-2850) and the two bitmap-derived columns (2778-2779)
//! are ported, and the six counts read the live tally Q656 (P5.12f) put in the
//! scene rather than a second count of their own: `Scene::prim_tally` is
//! `PrimCountModule`'s walk over the region's objects, keyed by parcel global id
//! the way `LandManagementModule.cs` 751 keys `GetPrimCounts`. The two capacities
//! are `LandObject.GetParcelMaxPrimCount` (437-459) and
//! `GetSimulatorMaxPrimCount` (463-484) over the scene's `ObjectCapacity` and
//! `ObjectBonus`, and the two bitmap columns are `LandObject.StartPoint` and
//! `EndPoint` (147-159), which `ParcelMap::parcel_endpoints` derives from the
//! map's own cells the way `UpdateGeometryValues` (1203-1331) does.
//!
//! The pin's guard at 2720 and 2739 — `ConsoleScene is null || ConsoleScene ==
//! m_scene` — has no counterpart here: `ferroan-log`'s console holds no
//! per-session scene, so every session is this region's and the guard is
//! always true. docs/found/Q703.md records it.

use std::collections::HashMap;
use std::sync::Arc;

use ferroan_log::{Answer, ConsoleHandle};
use ferroan_scene::TerrainFrame;
use ferroan_scene::land_console::{LandClearRefusal, LandCleared, LandSnapshot};
use uuid::Uuid;

use crate::owner_name_drive::OwnerNameReach;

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
    /// The pin's `m_userManager` leg (2796 and 2827), installed by [`name_seams`]
    /// where the region holds an account service and `None` where it holds neither
    /// that nor a groups connector; see the module note and
    /// [`unknown_owner_name`].
    owner_names: Option<NameLookup>,
    /// The pin's `m_groupManager` leg (2791 and 2822), installed the same way and
    /// answered by [`UNKNOWN_GROUP`] when the region holds no groups connector.
    group_names: Option<NameLookup>,
    /// The pin's `m_primCounts` leg (2845), and the one of the three no region
    /// installs: production reads the frame's live tally through
    /// [`LandSnapshot::prim_counts`], and only a console test's frame — which
    /// holds a parcel map and no objects for that tally to count — carries a
    /// stand-in. See [`Self::with_prim_counts`].
    prim_counts: Option<PrimCountsLookup>,
}

/// One name-resolution seam: the pin's synchronous lookup, as a closure over the
/// region's own services. `None` for an id the service holds no record of, which
/// is the leg the two builders answer with the pin's own miss text.
///
/// The shape `estate_console.rs` carries for the same two calls
/// (`EstateManagementModule.cs` 52 and 120), for the same reason and installed
/// empty at the same registration site.
pub type NameLookup = Arc<dyn Fn(Uuid) -> Option<String> + Send + Sync>;

/// One prim-count seam: the pin's `IPrimCounts.GetPrimCounts` keyed by the
/// parcel's global id (`LandManagementModule.cs` 751), as a closure over the
/// region's own count. [`LandConsole::with_prim_counts`] is the only door that
/// installs one and no region does, so this is exported for a test and not
/// documented as a region input.
#[doc(hidden)]
pub type PrimCountsLookup = Arc<dyn Fn(Uuid) -> ferroan_scene::parcels::PrimCounts + Send + Sync>;

impl Clone for LandConsole {
    fn clone(&self) -> Self {
        Self {
            frame: Arc::clone(&self.frame),
            region: Arc::clone(&self.region),
            owner_names: self.owner_names.clone(),
            group_names: self.group_names.clone(),
            prim_counts: self.prim_counts.clone(),
        }
    }
}

impl LandConsole {
    /// One console surface over the region's frame and name, with all three seams
    /// empty.
    ///
    /// `LandManagementModule.AddRegion` (186-188) takes the three modules the two
    /// reports read — `IUserManagement`, `IGroupsModule` and `IPrimCountModule` —
    /// from `RequestModuleInterface`, and Ferroan ports none of the three. The
    /// prim counts come off the frame's own tally instead, and the two names come
    /// off the seams below, which [`name_seams`] installs at the registration from
    /// the region's own two services. The third seam, [`Self::with_prim_counts`],
    /// no region installs at all: it is a console test's door over the tally, and
    /// [`Self::new`] leaves all three empty.
    pub fn new(frame: Arc<TerrainFrame>, region: &str) -> Self {
        Self {
            frame,
            region: Arc::from(region),
            owner_names: None,
            group_names: None,
            prim_counts: None,
        }
    }

    /// Install the pin's `m_userManager.GetUserName` leg (2796 and 2827).
    ///
    /// The closure answers the resident's name — the pin's
    /// `UserManagementModule.GetUserName` (399-404) joins `FirstName` and
    /// `LastName` with one space — or `None` for an id its user table holds no
    /// user for, which [`unknown_owner_name`] answers with the pin's own
    /// `UnknownUMM2` line.
    pub fn with_owner_names(mut self, seam: Option<NameLookup>) -> Self {
        self.owner_names = seam;
        self
    }

    /// Install the pin's `m_groupManager.GetGroupRecord` leg (2791 and 2822).
    ///
    /// The closure answers the record's `GroupName`, or `None` for an id the
    /// groups service holds no record of, which [`UNKNOWN_GROUP`] answers with the
    /// pin's own text for that leg (2792 and 2823).
    pub fn with_group_names(mut self, seam: Option<NameLookup>) -> Self {
        self.group_names = seam;
        self
    }

    /// Install the pin's `IPrimCounts.GetPrimCounts` leg (2845), keyed by the
    /// parcel's global id the way [`LandSnapshot::prim_counts`] keys the frame's
    /// live tally.
    ///
    /// A test seam and not a region input, which is why it is `#[doc(hidden)]`
    /// and not `#[cfg(test)]`: Ferroan ports no `IPrimCountModule`, so no region
    /// installs one and the six rows 2846-2850 always read the frame's tally.
    /// That tally counts objects, and a console test's frame holds a parcel map
    /// and no objects — so every one of the six answers
    /// [`ferroan_scene::parcels::PrimCounts::default`]'s zero and the six rows
    /// cannot tell six fields apart. A builder reading `counts.group` where the
    /// pin reads `counts.owner` would then serve the same zero twice and still
    /// match a report compared against zeros.
    ///
    /// `crates/ferroan-region/tests/land_console_parcels.rs` compiles this crate
    /// as a dependency, so `cfg(test)` would hide the door from it — the reason
    /// [`ferroan_scene::parcels::test_parcel_cover_with`] and
    /// [`TerrainFrame::reprioritize_settings`] are exported the same way, and the
    /// reason this is hidden from the generated API rather than documented as one
    /// of the region's inputs.
    #[doc(hidden)]
    pub fn with_prim_counts(mut self, seam: Option<PrimCountsLookup>) -> Self {
        self.prim_counts = seam;
        self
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

/// The two name seams a running region installs at the registration above (Q703),
/// over the owner-identity reach the start already builds for the frame's
/// text-box path.
///
/// [`OwnerNameReach`] is the reach `startup.rs` builds once per region for
/// `llTextBox` and installs on the frame; the two cells 2791-2796 and 2822-2829
/// read are the same two services seen from the console, so the start builds a
/// second one from the same configuration and installs what this answers beside
/// the two commands. A region with neither service installs neither seam, which
/// is the pin's null-module-and-null-service region and answers
/// [`UNKNOWN_GROUP`] and [`unknown_owner_name`] exactly as a region with no
/// modules at all did before.
///
/// # The two closures block
///
/// Both are synchronous because [`NameLookup`] is, and the pin's two calls are
/// synchronous too: 2791 and 2796 run on the console's own thread inside the lock
/// at 2783. The console dispatches a registered command on a `spawn_blocking`
/// thread (`ferroan-log`'s `console.rs` 913-928), which is not a runtime worker,
/// so each closure drives its lookup to completion on the region's runtime handle
/// — the shape [`crate::grid::LaneSimulatorGrid`] carries for the pin's
/// service-thread lookup on the lane worker, and the reason
/// [`ferroan_scene::Pending::blocking_wait`] is safe in [`read_snapshot`] and
/// [`read_cleared`].
///
/// # What one report spends
///
/// One lookup per distinct owner and group id the report meets, and a second where
/// the account answers no record: the summary walks every parcel the region holds
/// (2783) and resolves its Owner cell through [`ResolvedNames`], so a region of many
/// parcels belonging to a few owners costs the few owners and not the parcels, and
/// the detail walks one parcel and costs one. Each lookup is bounded by the account
/// and grid-user clients' own 30 s transport deadline, and the number of distinct
/// ids is the region's parcel count, which the pin walks the same way and bounds by
/// nothing either.
///
/// That is the pin's own arithmetic on both legs and not a departure from it, and
/// the two legs get it from two different places. The resident leg is
/// `m_userCacheByID`, which answers a resident the report has already resolved
/// (`UserManagementModule.cs` 1003-1007: a cached record with `HasGridUserTried`
/// set returns at 1006 without reading the account) and which holds a **miss** no
/// less than a name: 1080's `Add(uuid, userdata, 1800000)` sits after both legs and
/// outside either's `if`, so an id the account and the grid user both refuse is
/// cached with `HasGridUserTried` already true from 1076 and answers 1006 on the
/// next row, which is why [`ResolvedNames`] memoizing a miss is the pin's
/// arithmetic and not a saving on it. The entry's life is that 1800000 ms, 30
/// minutes, and the 120000 at 65 is the cache's purge cadence and not its expiry
/// (`ExpiringCacheOS.cs` 55-62, first fired at 67, `Purge` 101-144 re-arming at
/// 138 and 141 and taking an entry strictly before now at 117), so one can survive
/// up to a cadence past its own expiry; and a read does not refresh it, because
/// 1003 calls the two-argument `TryGetValue`, which touches `m_values` and leaves
/// `m_expireControl` alone (`ExpiringCacheOS.cs` 286-294, beside the
/// three-argument overload at 296-323 that does refresh). The group leg caches
/// nothing in the module, which calls `m_groupManager.GetGroupRecord` once per
/// group-owned row (2791 and 2822), but the connector behind it caches the
/// record, and the pin carries two groups stacks that both do it: XmlRpcGroups
/// for 30 s (`XmlRpcGroupsServicesConnectorModule.cs` 125-126, read at 956,
/// cleared by any other call at 939-943 and disabled by `GroupsCacheTimeout` 0
/// at 183-191), and the Addons stack for 60 s per entry
/// (`RemoteConnectorCacheWrapper.cs` 49 applied at 83, keyed at 188-192, read at
/// 200 and written at 223), forgotten at once when Robust pushes a change (131
/// and 137, wired at `GroupsServiceRemoteConnectorModule.cs` 135). So a report
/// over many parcels of a few groups spends one request per distinct group on
/// both legs. [`ResolvedNames`] spends the same one here and no more, and the
/// difference that remains is retention: the pin's resident entry outlives the
/// report and can stale for up to its 30 minutes, its group entry for up to its
/// 30 or 60 s or not at all once a change arrives, while Ferroan's die with the
/// report they served. [`OwnerNameReach`] holds the two ids
/// `UserManagementModule.Init` (1346-1347) seeds permanently, because
/// those two answer with no service behind them and never stale, and holds no
/// *expiring* cache because the path it was built for is one call per send and an
/// expiring entry would stale a name for that path on a question this one does not
/// ask. docs/found/Q703.md records the difference and its arithmetic.
pub fn name_seams(
    reach: OwnerNameReach,
    scope: Uuid,
    runtime: &tokio::runtime::Handle,
) -> (Option<NameLookup>, Option<NameLookup>) {
    if !reach.installed() {
        // Neither leg can answer, so both seams would answer `None` on every id:
        // installing them would spend the two `Option`s and nothing else, and
        // `None` is the shape the miss text already reads.
        return (None, None);
    }
    // Two handles and two reaches, because a closure takes what it captures: the
    // resident leg owns the account and grid-user pair and the group leg owns the
    // group connector, and `Handle` is a cheap `Arc` over the runtime.
    let residents_runtime = runtime.clone();
    let groups_runtime = runtime.clone();
    let residents = reach.clone();
    let groups = reach;
    let owners: NameLookup = Arc::new(move |owner: Uuid| {
        // `UserManagementModule.GetUserName` (399-404): `GetUser`'s pair joined
        // with one space, and the miss text is [`unknown_owner_name`]'s.
        let (first, last) = residents_runtime.block_on(residents.resident_name(scope, owner))?;
        Some(format!("{first} {last}"))
    });
    let group_names: NameLookup =
        Arc::new(move |group: Uuid| groups_runtime.block_on(groups.group_record_name(group)));
    (Some(owners), Some(group_names))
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
        Ok(cleared) => cleared_line_for(&cleared),
    }
}

/// The line `land clear` serves for one answer from the frame, and the event it
/// logs beside it when no reset ran.
///
/// Out of [`clear`] and not inline in it, so both refusal legs are witnessed
/// without a region. The dispatch test's phase 2 drives the no-map leg because
/// `TerrainFrame::start_without_map` is the one state that test can put a frame
/// in, and a writer at either land bound is not a state a console test can
/// reach — it needs a map, a cleared reset and a queue the writer has not
/// drained. The scene witnesses its own half where the refusal is produced
/// (`frame/tests/land_console.rs` runs a real reset behind a full queue and
/// asserts [`LandClearRefusal::WriterFull`]); what was wrong was the half
/// between the two, the answer the operator reads.
///
/// The match is on the reason and not on `!reset`, which both refusals share and
/// which is why the writer-full leg used to serve the no-parcels line: a region
/// whose map is untouched and whose writer queue is full is not a region holding
/// no parcels. The pin has neither leg — `Clear` stores and deletes
/// synchronously on its own thread (874-897) and its module always holds a land
/// list — so both are Ferroan's and each names itself.
fn cleared_line_for(cleared: &LandCleared) -> String {
    match cleared.refusal {
        // A scene holding no parcel map: the window `open_scene` has not
        // finished, or a shutdown.
        Some(LandClearRefusal::NoParcelMap) => {
            tracing::warn!(
                "ferroan-region: a land clear reached a region holding no parcels; nothing was reset"
            );
            "land console: the region holds no parcels".to_owned()
        }
        // The region's persistence queues are behind a writer that has not
        // moved, so the reset — its store or its deletions — was refused before
        // the map was published (Q703) and the parcels, both queues and the
        // viewer sends all stayed as they were.
        Some(LandClearRefusal::WriterFull) => {
            tracing::warn!(
                "ferroan-region: a land clear arrived behind pending land writes the writer has not taken; nothing was reset"
            );
            "land console: the region's land writes are full; nothing was reset".to_owned()
        }
        None => cleared_line(&cleared.region),
    }
}

/// `HandleShowCommand` (2737-2768), the two argument legs of it.
///
/// One live read per report call (Q703). The pin builds both reports inside the
/// lock at 2783 and 2755-2761, off `m_landList` — the module's own live
/// dictionary — and [`TerrainFrame::parcels`] is a read of the region as it
/// started: a parcel edit or a `land clear` replaces the scene's map and leaves
/// that handle alone. So each leg posts one [`read_snapshot`] and builds from
/// what comes back, which is also what lets the summary's endpoints, the detail's
/// two capacity rows and its six count rows be read at all (2778-2779,
/// 2842-2850): all three live on the scene and not on the load-time copy.
fn show(console: &LandConsole, args: &[&str]) -> String {
    match show_args(args) {
        ShowArgs::Summary => {
            // 2744-2746: `AppendParcelsSummaryReport` (2770-2804), the
            // `ConsoleDisplayTable` over every parcel.
            let snapshot = read_snapshot(console);
            let mut report = String::new();
            match append_parcels_summary_report(console, snapshot.as_ref(), &mut report) {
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
            // 2753-2764: look up the parcel and print its detail report. 2757's
            // `TryGetValue` and 2759's not-found line read the same live map the
            // summary walks, so one snapshot serves both legs of this arm and the
            // lookup and the report cannot disagree about which region it came
            // from. The endpoints 2778-2779 print belong to the summary leg alone;
            // `AppendParcelReport` holds no Starts or Ends row, so this arm takes
            // the parcel and drops its pair.
            let snapshot = read_snapshot(console);
            let Some(snapshot) = snapshot.as_ref() else {
                // A region the console cannot read holds no land object to find.
                return format!("No parcel found with local ID {local_id}");
            };
            let Some((parcel, _endpoints)) = snapshot.row(local_id) else {
                return format!("No parcel found with local ID {local_id}");
            };
            let mut report = String::new();
            match append_parcel_report(console, parcel, snapshot, &mut report) {
                Ok(()) => report,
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

/// `AppendParcelsSummaryReport` (2770-2804): the summary table over every parcel,
/// all seven of the columns 2775-2781 names — parcel name, ID, area, start point,
/// end point, owner and fake ID.
///
/// `snapshot` is the one live read [`show`] took. `None` is the region holding no
/// parcel map — the window `open_scene` has not finished, or a shutdown — and the
/// table then serves its header alone, which is what 2783's loop over an empty
/// `m_landList` writes. The pin's module always holds a land list, so this is
/// Ferroan's own leg and [`read_snapshot`]'s doc records it.
///
/// Starts and Ends are `lo.StartPoint` and `lo.EndPoint` (2778-2779), two
/// `OpenMetaverse.Vector2` the land object derived from its own bitmap
/// (`LandObject.cs` 1236-1239 and 1274-1275), and they print through
/// `Vector2.ToString()`'s `<x, y>` — the same general-format rule
/// [`format_vector3`] records for the three-component form, over the two
/// components. [`LandSnapshot::rows`] carries the whole region's pairs from one
/// pass over the grid, so this loop is linear in the parcels and not quadratic.
fn append_parcels_summary_report(
    console: &LandConsole,
    snapshot: Option<&LandSnapshot>,
    report: &mut String,
) -> Result<(), String> {
    use std::fmt::Write;

    // 2772: `report.AppendFormat("Land information for {0}\n", m_scene.Name)`.
    // Every newline this file writes is the pin's and not Rust's: 2772's here,
    // `GetFormatString`'s `Append('\n')` (120) for the table's header row and
    // each row, and `ConsoleDisplayList`'s (99) for the detail list's. `writeln!`
    // is how Rust writes one.
    let _ = writeln!(report, "Land information for {}", console.region);

    // 2774-2781: the `ConsoleDisplayTable`'s seven columns, in the pin's order and
    // at the pin's widths. `GetFormatString` (105-123) lays a row out as `Indent`
    // spaces and then, for every column but the first, `TableSpacing` spaces
    // before `{i,-width}`, and `AddToStringBuilder` (89-100) writes the header
    // through the same format string it writes the rows through, which is why the
    // two `writeln!` calls below carry the same field list twice and not two
    // different layouts. The two spaces between the fields are that spacing,
    // `ConsoleDisplayTable.DefaultTableSpacing` (43), which the constructor sets
    // (67) and neither report builder changes; `Indent` is 0, the property's own
    // default, which the capture records. `{i,-width}` pads and does not truncate,
    // so a parcel name past its column takes the room it needs and every column
    // after it starts later — which the capture's own row does.
    //
    // A `const &str` would hold the field list once, but `writeln!` takes a format
    // string literal and not an expression (rustc: "format argument must be a
    // string literal"), so the text is written out at both sites.
    const PARCEL_NAME_SIZE: usize = 40; // ConsoleDisplayUtil.ParcelNameSize, 39
    const ID_WIDTH: usize = 3;
    const AREA_WIDTH: usize = 6;
    const VECTOR_SIZE: usize = 15; // ConsoleDisplayUtil.VectorSize, 44
    const USER_NAME_SIZE: usize = 35; // ConsoleDisplayUtil.UserNameSize, 41
    const FAKE_ID_WIDTH: usize = 38;

    // Build the header row. 2774-2781 define the seven columns before 2783's loop
    // runs, so a region holding no land object still prints them: the pin's
    // `AddToStringBuilder` (89-100) writes the header off the column list and not
    // off the rows, and an empty `m_landList` yields a header and no data rows.
    let _ = writeln!(
        report,
        "{:<PARCEL_NAME_SIZE$}  {:<ID_WIDTH$}  {:<AREA_WIDTH$}  {:<VECTOR_SIZE$}  \
         {:<VECTOR_SIZE$}  {:<USER_NAME_SIZE$}  {:<FAKE_ID_WIDTH$}",
        "Parcel Name", "ID", "Area", "Starts", "Ends", "Owner", "fakeID"
    );

    // 2783-2803: iterate every parcel and build a row. A region holding no parcel
    // map holds no land object, so the loop has nothing to walk and the table stops
    // here — Ferroan's own leg, the pin's module always holding a land list.
    let Some(snapshot) = snapshot else {
        return Ok(());
    };
    // One pass over the grid for the whole region's endpoints
    // (`ParcelMap::parcel_endpoints`), not one per row.
    let rows: Vec<(
        &ferroan_scene::parcels::Parcel,
        ferroan_scene::land_console::ParcelEndpoints,
    )> = snapshot.rows().collect();

    // Build each data row. 2791-2796 resolves the owner beside it, once per distinct
    // id the region's parcels carry and not once per row. `resolved` is this report's
    // own and dies with the report it served, which is the difference from the pin's
    // `m_userCacheByID`: the same one lookup per owner, and no entry that outlives
    // the command to stale.
    let mut resolved = ResolvedNames::default();
    for (parcel, endpoints) in &rows {
        let owner_name = owner_name_for_parcel(console, parcel, &mut resolved);
        let fake_id = fake_id_for_parcel(snapshot, parcel);

        let _ = writeln!(
            report,
            "{:<PARCEL_NAME_SIZE$}  {:<ID_WIDTH$}  {:<AREA_WIDTH$}  {:<VECTOR_SIZE$}  \
             {:<VECTOR_SIZE$}  {:<USER_NAME_SIZE$}  {:<FAKE_ID_WIDTH$}",
            parcel.name,
            parcel.local_id,
            parcel.area,
            format_vector2(endpoints.start),
            format_vector2(endpoints.end),
            owner_name,
            fake_id
        );
    }

    Ok(())
}

/// `AppendParcelReport` (2806-2878): the detail list for one parcel, all 44 of
/// the rows the pin's `ConsoleDisplayList` holds.
///
/// `snapshot` is the one live read [`show`] took for this leg, and it carries the
/// eight rows 2842-2850 needs — the two capacities and the six prim counts, none
/// of which a [`ferroan_scene::parcels::Parcel`] row holds. [`show`] only reaches
/// here with a parcel it found in that snapshot, so there is no leg where the
/// snapshot is absent: the pin's own 2757 lookup found nothing either and answered
/// 2759's not-found line. A parcel no tally knows reads its counts at zero, which
/// is what [`LandSnapshot::prim_counts`] answers.
fn append_parcel_report(
    console: &LandConsole,
    parcel: &ferroan_scene::parcels::Parcel,
    snapshot: &LandSnapshot,
    report: &mut String,
) -> Result<(), String> {
    use std::fmt::Write;

    // One parcel, so one id, so an empty [`ResolvedNames`]: the report hands the
    // same function the same arguments the summary does and there is nothing here
    // for a second row to repeat.
    let mut resolved = ResolvedNames::default();
    let owner_name = owner_name_for_parcel(console, parcel, &mut resolved);
    let fake_id = fake_id_for_parcel(snapshot, parcel);
    // 2842-2850, in the pin's order and with the pin's spellings: the two
    // capacities first, then the six counts. `lo.PrimCounts` is
    // `PrimCountModule.GetPrimCounts` keyed by the parcel's global id
    // (`LandManagementModule.cs` 751), which Ferroan's live tally is keyed the
    // same way and [`LandSnapshot::prim_counts`] looks up. A console test's
    // frame holds no objects for that tally to count, so a test that needs the
    // six rows to tell six fields apart installs the oracle's stand-in over
    // [`LandConsole::with_prim_counts`]. Both legs answer the same key, so which
    // one ran decides the six numbers and nothing else about the report.
    let (max_prims, simwide_max_prims) = snapshot.prim_caps(parcel);
    let counts = match &console.prim_counts {
        Some(seam) => seam(parcel.id),
        None => snapshot.prim_counts(parcel),
    };

    // Build the key-value rows. `ConsoleDisplayList.GetFormatString` (86-102)
    // left-aligns every key to the longest key the list's own rows hold and
    // follows it with `DefaultKeyValueDivider` (43), `" : "`. The pin's list holds
    // all 44 rows and its longest key is `Simwide Max Prims (owner)` (2843) at 25
    // characters, which is where the capture's divider sits — the width is the
    // pin's number and not one taken from what Ferroan happens to print. The
    // tests witness it twice, by comparing the whole report with the capture's
    // text byte for byte, the capture's own padding included, and by reading the
    // width off the capture's longest key and not off 25.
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
        // 2842: `lo.GetParcelMaxPrimCount()` (`LandObject.cs` 437-459).
        ("Max Prims", max_prims.to_string()),
        // 2843: `lo.GetSimulatorMaxPrimCount()` (`LandObject.cs` 463-484), over
        // the parcel's `SimWideArea`, which the fixture's record leaves at 0.
        ("Simwide Max Prims (owner)", simwide_max_prims.to_string()),
        // 2845: `IPrimCounts pc = lo.PrimCounts`, then the six counts.
        ("Owner Prims", counts.owner.to_string()),
        ("Group Prims", counts.group.to_string()),
        ("Other Prims", counts.others.to_string()),
        ("Selected Prims", counts.selected.to_string()),
        ("Total Prims", counts.total.to_string()),
        ("SimWide Prims (owner)", counts.simulator.to_string()),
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

/// What 2791-2796 and 2822-2829 answer for a parcel whose group the grid holds no
/// record of. `LandManagementModule.cs` reads `GetGroupRecord(ld.GroupID)` and
/// prints `rec is not null ? rec.GroupName : "Unknown Group"`, so an absent
/// record is a name and not a refusal.
const UNKNOWN_GROUP: &str = "Unknown Group";

/// `UserManagementModule.GetUserName(uuid)` (`UserManagementModule.cs` 399-404):
/// the resident's first and last name, or `"UnknownUMM2 " + uuid` for an id the
/// user-management module knows nothing about. Ferroan ports no user-management
/// module, so the miss is this function's own and the same miss `estate_console`
/// answers with, which is why the text is the pin's.
///
/// This is 403's leg, and 403 answers it only when 401's `GetUser` returns false —
/// which happens once per id, on the row that first meets it. Every later row for
/// the same id is served by [`unknown_record_name`] instead, because 1080 caches
/// the miss record and 1006 then returns true.
fn unknown_owner_name(owner: Uuid) -> String {
    format!("UnknownUMM2 {owner}")
}

/// What 402 joins out of the record 1010-1018 builds for an id both services
/// refuse: `Unknown` (1013's `FirstName`) and the id itself (1014's `LastName`),
/// with the one space 402 puts between them.
///
/// The pin prints this for every row after the first. 1080's
/// `m_userCacheByID.Add(uuid, userdata, 1800000)` sits after both legs and outside
/// either's `if`, so a miss is cached with 1076's `HasGridUserTried = true` already
/// set, and the next row's 1003 finds that record and returns at 1006 **before**
/// 1024 reads the account again. 401 therefore answers true the second time and 402
/// runs instead of 403: `user.FirstName + " " + user.LastName`, which for the record
/// 1010-1018 built is `Unknown <uuid>` and not `UnknownUMM2 <uuid>`. The two
/// spellings are the pin's own and not a Ferroan invention, so
/// [`ResolvedNames`] holds the record and not one printed text — see its own note.
fn unknown_record_name(owner: Uuid) -> String {
    format!("Unknown {owner}")
}

/// One resident entry of [`ResolvedNames`], in the shape 1010-1018's record and
/// 1080's `Add` give the pin's cache: the two spellings 402 and 403 answer are
/// different strings for the same id, and which one a row is served depends on
/// whether this call is the one that met the id or a later one.
#[derive(Clone)]
enum ResidentRecord {
    /// 1024's account or 1045's grid user answered a pair, so `IsUnknownUser` is
    /// false (1030 or 1061/1069), 1081 returns true and 402 joins that pair. The
    /// served text is the pair joined and is held here, because no later row can
    /// change it and 402 would join the same two halves again.
    Named(String),
    /// Both legs answered null, so `IsUnknownUser` is still true as 1016 set it,
    /// 1081 returns false and 403 prints on **this** row — [`unknown_owner_name`] —
    /// while every later row is served 1006's true and 402's join of 1013 and 1014,
    /// [`unknown_record_name`]. Nothing else about the entry is worth holding: 1076's
    /// `HasGridUserTried` is what makes 1005 answer, and this variant *is* that the
    /// flag is set, because 1080 only runs after it.
    UnknownUser,
}

/// The Owner cell's value for every id one report has resolved.
///
/// 2783-2803 walks every parcel the region holds and resolves the Owner cell for
/// each row, and the pin answers its repeats out of `m_userCacheByID`
/// (`UserManagementModule.cs` 1003-1006: a cached record returns before 1024 reads
/// the account). Resolving per row would spend one blocking account and grid-user
/// lookup per parcel where the pin spends one per distinct owner, so this holds one
/// entry per distinct id a report has met and [`owner_name_for_parcel`] reads both
/// builders' rows through it.
///
/// Two maps and not one: a group id and an owner id are different namespaces, the
/// pin reads them through two different modules (2791-2792 and 2796), and one map
/// would answer a group-owned parcel's row with a resident's name for as long as
/// the two ids were equal.
///
/// The resident value is the pin's [`ResidentRecord`] and not the cell's printed
/// text, and the difference is two characters of the pin's output rather than a
/// detail of the representation. An id both services refuse is resolved once here
/// too — the seam is not consulted a second time for it — but the row that first
/// met it is served 403's [`unknown_owner_name`] and every row after it is served
/// 402's join of the record 1010-1018 built, [`unknown_record_name`], because 1080
/// caches that record with 1076's flag set and 1006 then answers true. A map of
/// printed texts cannot tell those two rows apart: it holds one string per id and
/// serves it twice, which is the defect [Q703](../../../docs/found/Q703.md)'s fifth
/// review round records.
///
/// # What one report retains
///
/// One entry per distinct owner and group id among the report's rows, so at most
/// `region.parcels`' 65,536 and never more than the `Vec` of rows beside it already
/// holds one per parcel: the argument `ParcelMap::parcel_endpoints` makes for the
/// endpoint pass this summary calls in the same function
/// (`crates/ferroan-scene/src/parcels.rs` 587-592), which adds no bound of its own
/// over the same two rows. Nothing carries an entry into the next command, so no
/// name stales across one and the map needs no capacity row of its own.
#[derive(Default)]
struct ResolvedNames {
    residents: HashMap<Uuid, ResidentRecord>,
    /// The group leg's value stays the printed text and not a record, because no
    /// second row is served a different string than the first: 2792 and 2823 print
    /// `Unknown Group` for a group the grid holds no record of, the pin's module
    /// caches nothing on that leg (1080 belongs to the resident module), and the two
    /// connectors behind it cache a record whose absence prints the same text.
    groups: HashMap<Uuid, String>,
}

/// Look up the owner name for a parcel, the two legs 2791-2796 and 2822-2829 hold:
/// a group-owned parcel prints its group's record name, every other parcel prints
/// its owner's resident name, and neither prints a UUID.
///
/// Both names come from [`LandConsole::owner_names`] and
/// [`LandConsole::group_names`], the two seams [`name_seams`] installs at
/// `startup.rs`'s registration and `None` on a region holding neither service.
/// `estate_console.rs` made the same call and installs no seam at all; the reason
/// it recorded holds here for a third reason the estate console does not have: the
/// pin dereferences `m_userManager` and `m_groupManager` at 2791, 2796, 2822 and
/// 2827 with no null check — unlike 750 and 2420, which do — so the pin has no
/// defined answer for a region with neither module and there is nothing to
/// reproduce. A seam answers `None` and the pin's own miss text prints.
///
/// `resolved` is the one report's [`ResolvedNames`], and it is what keeps a region
/// of many parcels belonging to a few owners from costing one lookup per parcel: the
/// pin's `m_userCacheByID` answers the repeat and so does this, entry for entry and
/// spelling for spelling. The detail report hands over an empty one, because it
/// walks one parcel and has nothing to repeat, so its Owner row is the one a report
/// always serves 403 for an id no service holds — which is also what the pin serves
/// for an id its cache holds nothing for yet.
fn owner_name_for_parcel(
    console: &LandConsole,
    parcel: &ferroan_scene::parcels::Parcel,
    resolved: &mut ResolvedNames,
) -> String {
    if parcel.group_owned {
        if let Some(name) = resolved.groups.get(&parcel.group) {
            return name.clone();
        }
        let name = console
            .group_names
            .as_ref()
            .and_then(|names| names(parcel.group))
            .unwrap_or_else(|| UNKNOWN_GROUP.to_owned());
        resolved.groups.insert(parcel.group, name.clone());
        return name;
    }
    // 1003-1006: the record this report already holds for the id answers the row,
    // and which of 402 and 403 prints depends on the record's own shape. A named one
    // is 1081's true and 402's join, held as the text it joined. An unknown one is
    // 1081's *false* — which is why the row that wrote it was served 403 — and 1006's
    // true on every row after, so 402 joins 1013's `Unknown` with 1014's id.
    if let Some(record) = resolved.residents.get(&parcel.owner) {
        return match record {
            ResidentRecord::Named(name) => name.clone(),
            ResidentRecord::UnknownUser => unknown_record_name(parcel.owner),
        };
    }
    let answer = console
        .owner_names
        .as_ref()
        .and_then(|names| names(parcel.owner));
    // 1080's `Add` runs after both legs and outside either's `if`, so the entry is
    // written for a miss no less than for a name, and 1081's `!IsUnknownUser` decides
    // this row's spelling: false is 403's line, true is the pair 402 joins.
    let (record, served) = match answer {
        Some(name) => (ResidentRecord::Named(name.clone()), name),
        None => (
            ResidentRecord::UnknownUser,
            unknown_owner_name(parcel.owner),
        ),
    };
    resolved.residents.insert(parcel.owner, record);
    served
}

/// A `[f32; 2]` as OpenMetaverse's `Vector2.ToString()` prints it: the two
/// components in angle brackets, comma and space between, each in the general
/// format [`format_vector3`]'s doc records .NET's `float.ToString()` answering.
/// 2778-2779 pass `lo.StartPoint` and `lo.EndPoint`, both `Vector2`
/// (`LandObject.cs` 147-159), and the capture's cells hold `<0, 0>` and
/// `<256, 256>`.
fn format_vector2(v: [f32; 2]) -> String {
    format!("<{}, {}>", v[0], v[1])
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
/// cannot, so this function has a failure leg the pin does not have.
///
/// That leg logs the reason and answers the nil id rather than dropping the row
/// or answering a refusal, because the pin prints a `Fake ID` row in both reports
/// and a report with a row missing reads as a different parcel's report. That is a
/// deviation and not a port, and docs/found/Q703.md records it. The refusal shape
/// `read_cleared` uses is not available here: it answers the console's one line,
/// and a report is one line carrying forty-four rows.
///
/// The leg the function used to have for the region handle is gone with
/// [`LandSnapshot::region_handle`], which rides the same post as the map, so this
/// is a pure derivation over the snapshot and posts nothing of its own — the
/// summary's loop prints one fake id per parcel and a per-row post would block on
/// the frame loop once for every parcel the region holds. The three legs the
/// function had before it — no parcel map, a refused handle read, a handle the
/// region did not answer — now belong to [`read_snapshot`], which answers `None`
/// for all of them, and the console then serves a region with no parcels.
///
/// The one leg left was reachable from a region that is running, and the summary
/// was the door. Its walk is `m_landList.Values` (2783), which holds no parcel a
/// join removed, while Ferroan's vector keeps the removed slot with its local id
/// zeroed and that id names no cell — so the slot reached this function and the
/// summary printed a row for a parcel the region no longer holds, beside a warn
/// and a nil fake id. [`LandSnapshot::rows`] filters the slot out now, so neither
/// report can hand this function a parcel the grid marks no cell for and the leg
/// is reachable only from a parcel a caller names directly, which is what
/// `a_parcel_the_grid_marks_no_cell_for_prints_the_nil_fake_id` does, with a
/// parcel whose local id the map's cells name nowhere.
fn fake_id_for_parcel(snapshot: &LandSnapshot, parcel: &ferroan_scene::parcels::Parcel) -> String {
    match snapshot
        .map
        .parcel_fake_id(snapshot.region_handle, parcel.local_id)
    {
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

/// [`LandSnapshot`] for one report, or `None` for a region the console cannot read.
///
/// One post per report call, which is what [`TerrainFrame::land_snapshot`] is for:
/// the pin's `HandleShowCommand` takes `m_landList` under its lock and builds the
/// whole report from what it holds (`LandManagementModule.cs` 2755 and 2783 at
/// Pin10), so a report assembled from two reads — or from
/// [`TerrainFrame::parcels`], the load-time map an edit never moves — answers with
/// a region that is no longer the one the console is standing in. A `land clear`
/// followed by `land show` is the case that proves it: the reset replaces the
/// scene's map and leaves the load-time handle alone, so the old read printed
/// parcel 7 and answered `No parcel found with local ID 1` for the parcel the
/// reset had just given id 1.
///
/// `None` is the region holding no parcel map — the window `open_scene` has not
/// finished, or a shutdown — and every leg that answers it is Ferroan's own, since
/// the pin's module always holds a land list. The summary serves its header alone
/// and the detail leg 2759's not-found line, which is what a region with no land
/// objects prints. The `blocking_wait` is safe here for the reason `read_cleared`'s
/// doc gives: the console dispatches a registered command on a `spawn_blocking`
/// thread (`ferroan-log`'s `console.rs` 906-928), which is not a runtime worker.
fn read_snapshot(console: &LandConsole) -> Option<LandSnapshot> {
    let pending = match console.frame.land_snapshot() {
        Ok(pending) => pending,
        Err(error) => {
            tracing::warn!("ferroan-region: the land console could not reach the frame: {error}");
            return None;
        }
    };
    match pending.blocking_wait() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the region did not answer the live parcel read: {error}"
            );
            None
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

#[cfg(test)]
mod tests {
    use super::*;
    // The pin's own `Constants.m_MrOpenSimID`, so a parcel these tests build is
    // owned by the id 1347 seeds and not by a second copy of the integer. Its
    // literals are anchored in `owner_name_drive`'s own test.
    use crate::owner_name_drive::MR_OPEN_SIM;
    use ferroan_scene::owner_names::OwnerNameFuture;
    use std::sync::atomic::{AtomicUsize, Ordering};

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

    /// Each of the three answers `land clear` can serve names its own reason, and
    /// the two refusals are not each other's. This is the half of the writer-full
    /// leg no region test reaches: the dispatch test's frame is
    /// `TerrainFrame::start_without_map`, so its phase 2 drives `NoParcelMap` and
    /// nothing else, while a writer at either land bound needs a map, a cleared
    /// reset and a queue the writer has not drained. The scene witnesses its own
    /// half where the refusal is produced — `frame/tests/land_console.rs` runs a
    /// real reset behind each of the two bounds and asserts
    /// [`LandClearRefusal::WriterFull`] with the map untouched.
    /// There is no fourth answer to witness. [`LandCleared::default`] is the
    /// empty form the refusal legs build over and not a leg the frame sends, and
    /// `refusal: None` with `reset: false` is a shape no producer emits, so
    /// nothing asserts what that shape would print: the frame's four returns set
    /// `refusal` every time (`frame/scene_land_console.rs` 119-123, 154-158,
    /// 180-184 and 202-209) and the handler reads the reason rather than the flag.
    #[test]
    fn each_refusal_answers_its_own_line_and_not_the_other() {
        assert_eq!(
            cleared_line_for(&LandCleared {
                region: REGION.to_owned(),
                refusal: Some(LandClearRefusal::NoParcelMap),
                ..LandCleared::default()
            }),
            "land console: the region holds no parcels"
        );
        let writer_full = cleared_line_for(&LandCleared {
            region: REGION.to_owned(),
            refusal: Some(LandClearRefusal::WriterFull),
            ..LandCleared::default()
        });
        assert_eq!(
            writer_full,
            "land console: the region's land writes are full; nothing was reset"
        );
        assert!(
            !writer_full.contains("no parcels"),
            "a region whose map is untouched behind a full writer queue does not \
             hold no parcels: {writer_full}"
        );
        assert_eq!(
            cleared_line_for(&LandCleared {
                region: REGION.to_owned(),
                reset: true,
                refusal: None,
                ..LandCleared::default()
            }),
            "Cleared all parcels from Ferroan Test"
        );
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

    /// The shutdown leg, which is Ferroan's own and not something a capture could
    /// settle: a frame whose worker has been stopped refuses
    /// [`TerrainFrame::land_snapshot`] with `TerrainError::Stopped`, so
    /// [`read_snapshot`] answers `None` and the console serves a region holding no
    /// parcels — the summary's header and its table header and nothing after them,
    /// and 2759's not-found line for an id. The pin's module always holds a land
    /// list, so it has no such leg.
    ///
    /// This used to be a test of `fake_id_for_parcel` answering the nil id, because
    /// the old read took the load-time map — a field read a stopped frame still
    /// answers — and only the region handle was refused. The snapshot moved the
    /// map read behind the same door as the handle, so the two legs the function
    /// used to have for them are now one leg here, and the nil-id leg it kept is
    /// driven by `a_parcel_the_grid_marks_no_cell_for_prints_the_nil_fake_id`.
    ///
    /// The stop is waited for and not raced. `stop` only sends the request; the
    /// run loop returns on it and drops the channel, and until that happens the
    /// send succeeds and the legs below are reads of a region still running. The
    /// bounded poll is that wait, and a frame that went on answering fails this
    /// test rather than letting the assertions below pass for the wrong reason.
    #[test]
    fn a_stopped_region_serves_the_header_and_refuses_the_id() {
        use ferroan_scene::parcels::test_parcel_cover;
        use std::time::Duration;

        let map = test_parcel_cover(Uuid::from_u128(7), 0);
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
        assert!(
            frame.land_snapshot().is_err(),
            "the stopped frame went on answering the live parcel read"
        );

        let console = LandConsole::new(frame, REGION);
        assert!(
            read_snapshot(&console).is_none(),
            "a region the frame has stopped answered a snapshot"
        );

        let summary = show(&console, &[]);
        let lines: Vec<&str> = summary.lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "the summary is a header and a table header: {summary}"
        );
        assert_eq!(lines[0], format!("Land information for {REGION}"));
        for column in [
            "Parcel Name",
            "ID",
            "Area",
            "Starts",
            "Ends",
            "Owner",
            "fakeID",
        ] {
            assert!(
                lines[1].contains(column),
                "{column} is 2775-2781's: {summary}"
            );
        }
        assert_eq!(
            show(&console, &["1"]),
            "No parcel found with local ID 1",
            "2759's line is the answer for a region holding no land object"
        );
    }

    /// The fake id's one remaining refusal: a parcel the live map holds but whose
    /// local id its cells name nowhere, which is what `ParcelMap::parcel_fake_id`
    /// refuses on and what
    /// `a_stopped_region_serves_the_header_and_refuses_the_id` no longer reaches.
    /// The pin has no such leg — `LandObject.UpdateGeometryValues` (1203-1331)
    /// rewrites `FakeID` from the parcel's own cells at 1292, so a land object
    /// always carries one — and the answer is the nil id logged under the reason,
    /// not a dropped row, because the pin prints a `Fake ID` row in both reports
    /// and a report with a row missing reads as a different parcel's report.
    #[test]
    fn a_parcel_the_grid_marks_no_cell_for_prints_the_nil_fake_id() {
        use ferroan_scene::parcels::test_parcel_cover;

        let map = test_parcel_cover(Uuid::from_u128(7), 0);
        let parcel = map.parcels()[0].clone();
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(map))
                .expect("a region with no heightmap still starts a frame"),
        );
        frame
            .set_region_handle(4398046513152)
            .expect("the frame admits the handle")
            .blocking_wait()
            .expect("the frame installs it");
        let snapshot = frame
            .land_snapshot()
            .expect("the frame answers the read")
            .blocking_wait()
            .expect("the region answers the read")
            .expect("the region holds a parcel map");

        let derived = fake_id_for_parcel(&snapshot, &parcel);
        assert_ne!(
            derived,
            Uuid::nil().to_string(),
            "the map's own parcel derives a fake id, so the nil below is the refusal's"
        );

        let mut orphan = parcel;
        orphan.local_id += 97;
        assert_eq!(
            fake_id_for_parcel(&snapshot, &orphan),
            Uuid::nil().to_string(),
            "a local id the grid marks no cell for answers the nil id"
        );
    }

    /// A `MakeWriter` collecting everything the subscriber formats, as `grid`'s
    /// capture does, so a warn is an observed fact and not a timing claim.
    #[derive(Clone)]
    struct CapturedLines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// `land show`'s summary over a region a join removed a parcel from (Q703).
    ///
    /// 2783 is `foreach (ILandObject lo in m_landList.Values)`, and a parcel the
    /// join removed is no longer a value in that dictionary: `removeLandObject`
    /// (916) drops its key before 917 stores the master. Ferroan's vector keeps
    /// the slot with its local id zeroed (`parcels/join.rs` 67-74 and 322-324),
    /// because compacting it would hand every later parcel a local id the pin
    /// never gave it, so [`LandSnapshot::rows`] filters the slot out and this test
    /// is the region's half of that claim. `append_parcels_summary_report` is the
    /// caller that collects `rows()` and writes one line per entry, and the line
    /// is the text an operator reads: a row for the removed parcel would carry its
    /// name, the id 0 and a fake id derived from no cell, and none of the three is
    /// anything the pin's dictionary can produce.
    ///
    /// `crates/ferroan-scene/src/frame/tests/land_console.rs`
    /// (`land_show_refuses_the_ids_a_join_never_gave_a_parcel`) witnesses the same
    /// walk from inside the scene over the same join, and the two are not one
    /// test: the scene's snapshot comes off a call into `Scene`, while this one
    /// goes through [`read_snapshot`], the frame post the handler makes and the
    /// one of the two legs that can fail. A regression in either reaches one of
    /// them and not the other.
    ///
    /// The captured run is the warn's witness, and the direct call at the foot is
    /// what keeps it from being a vacuous pass. The slot is still in the map the
    /// snapshot carries, so handing it to [`fake_id_for_parcel`] by name — which
    /// is what `a_parcel_the_grid_marks_no_cell_for_prints_the_nil_fake_id` does
    /// for a parcel no cell names — logs `no cell for local id 0` under the
    /// capture. The capture can see that warn, so its silence over the summary is
    /// a fact about the summary and not about the capture.
    #[test]
    fn the_summary_serves_one_row_for_a_region_a_join_removed_a_parcel_from() {
        use ferroan_scene::client_flags::PermissionMode;
        use ferroan_scene::parcels::ParcelBand;
        use ferroan_scene::parcels::divide::DivideContext;

        // The join the scene's helper builds, over the public API.
        // `test_parcel_bands` marks the cells and leaves `LandData.Area` at zero,
        // and Join's largest-by-area rule (1381-1382) reads that field, so each
        // band's area is set to its own cells times sixteen square metres before
        // the join or no master is chosen and `joined` answers nothing.
        let owner = Uuid::from_u128(11);
        let bands = [
            ParcelBand {
                min_x: 0,
                max_x: 128,
                owner,
                group: Uuid::nil(),
                flags: 0,
                name: "west".to_owned(),
            },
            ParcelBand {
                min_x: 128,
                max_x: 256,
                owner,
                group: Uuid::nil(),
                flags: 0,
                name: "east".to_owned(),
            },
        ];
        let mut map = ferroan_scene::parcels::test_parcel_bands(&bands);
        let (_, rows) = map.extents();
        for (index, band) in bands.iter().enumerate() {
            let mut parcel = map.parcels()[index].clone();
            let columns = (band.max_x - band.min_x) / 4;
            parcel.area = columns * rows * 16;
            map = map.replaced(parcel.local_id, parcel).expect("the band");
        }
        map.update_geometry(None);
        let memberships = |_agent: Uuid| -> Option<u64> { None };
        let join = map
            .joined(
                64,
                0,
                256,
                256,
                &DivideContext {
                    agent: owner,
                    memberships: &memberships,
                    administrator: false,
                    permissions: PermissionMode::Enforce,
                    estate_staff: false,
                    // The region's own setting on, the state every case that is
                    // not about the gate starts from.
                    allow_land_join_divide: true,
                },
            )
            .expect("the join");
        assert_eq!(join.removed.len(), 1, "the slave is the one removed");

        // Which band survived is the rule's business — a tie on area keeps the
        // earlier sample (168) — and not this test's, so both are read off the map
        // and not named here: the claim is about the one slot the join left
        // zeroed, and a rule that moved would move it with the assertions.
        let removed_name = join
            .map
            .parcels()
            .iter()
            .find(|parcel| parcel.local_id == 0)
            .map(|parcel| parcel.name.clone())
            .expect("the join zeroed a slot");
        let master = join
            .map
            .parcels()
            .iter()
            .find(|parcel| parcel.local_id >= 1)
            .expect("the join left a master");
        let master_id = master.local_id;
        let master_name = master.name.clone();
        assert_ne!(
            removed_name, master_name,
            "the two bands are named apart, so a row is attributable to one"
        );

        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(join.map))
                .expect("a region with no heightmap still starts a frame"),
        );
        frame
            .set_region_handle(4398046513152)
            .expect("the frame admits the handle")
            .blocking_wait()
            .expect("the frame installs it");
        let console = LandConsole::new(frame, REGION);

        let lines = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let snapshot = read_snapshot(&console).expect("the console's frame holds a map");
        // The slot is in the map the snapshot carries, which is what makes the
        // assertions below witnesses and not passes over a region that never held
        // the state.
        assert!(
            snapshot
                .map
                .parcels()
                .iter()
                .any(|parcel| parcel.local_id == 0),
            "the join left its zeroed slot in the vector"
        );

        let mut report = String::new();
        append_parcels_summary_report(&console, Some(&snapshot), &mut report)
            .expect("the summary builds");

        let served: Vec<&str> = report.lines().collect();
        // 2772's header, 2774-2781's table header, and the one parcel the region
        // holds. Three lines and not four is the whole of the summary's claim: the
        // pin's `AddToStringBuilder` (89-100) writes the header off the column
        // list and not off the rows, so a region holding one parcel prints one row.
        assert_eq!(
            served.len(),
            3,
            "the summary is two headers and the one parcel the region holds: {report}"
        );
        assert_eq!(served[0], format!("Land information for {REGION}"));
        assert!(
            served[1].contains("Parcel Name"),
            "2775-2781's table header: {report}"
        );
        // The row at the pin's own widths: `Indent` 0, then `{i,-40}`,
        // `TableSpacing` 2, `{i,-3}` (`GetFormatString` 105-123).
        assert!(
            served[2].starts_with(&format!("{master_name:<40}  {master_id:<3}  ")),
            "the one row is the master's: {report}"
        );
        assert!(
            !report.contains(&removed_name),
            "2783 walks the pin's dictionary, which holds no removed parcel: {report}"
        );

        let logged = String::from_utf8_lossy(&lines.lock().expect("the capture")).into_owned();
        assert!(
            !logged.contains("no cell for local id"),
            "the summary walked the zeroed slot and logged the nil fake id's warn: {logged}"
        );

        // The capture's own witness, and the reason the assertion above is not a
        // pass over a subscriber that saw nothing.
        let slot = snapshot
            .map
            .parcels()
            .iter()
            .find(|parcel| parcel.local_id == 0)
            .expect("the join zeroed a slot");
        assert_eq!(
            fake_id_for_parcel(&snapshot, slot),
            Uuid::nil().to_string(),
            "the id 0 names no cell, so a row built from the slot would have carried \
             the nil fake id"
        );
        let logged = String::from_utf8_lossy(&lines.lock().expect("the capture")).into_owned();
        assert!(
            logged.contains("no cell for local id 0"),
            "the direct call logged what the summary's walk did not reach: {logged}"
        );
    }

    /// The owner id the oracle's `IUserManagement` stand-in answers
    /// `parcelOwnerName` for: `fixtures/god-land/observations.json` 325, over the
    /// proxy `tools/god-land-oracle/Program.cs` 839-843 registers, and the same id
    /// the fixture's parcel record carries at 343. Written as the big-endian
    /// integer 325 spells, which is what `Uuid::from_u128` reads. The account leg
    /// below is seeded with the two halves of 326's name so that the cell these
    /// tests assert is the cell the pin's own console wrote and not a name
    /// assembled here.
    const RESIDENT: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_00a1);
    /// 326's `parcelOwnerName`, and what 2796 and 2827 print for 325's id once
    /// `UserManagementModule.GetUserName` (399-404) has joined the two halves with
    /// one space.
    const RESIDENT_NAME: &str = "Resident One";
    /// The account service's two halves of [`RESIDENT_NAME`]. 402 is
    /// `user.FirstName + " " + user.LastName` and nothing else, so the pair is
    /// what the service answers and the space is the pin's.
    const RESIDENT_FIRST: &str = "Resident";
    const RESIDENT_LAST: &str = "One";
    /// A group the fixture carries no record of — its parcel is individually owned
    /// (344-345) and the oracle installs no `IGroupsModule` — so the group leg's
    /// name is the pin's own line at 2792 and not a captured cell. `mod capture`
    /// records the same gap.
    const GROUP: Uuid = Uuid::from_u128(0xb2);
    const GROUP_NAME: &str = "Test Group";
    /// A resident the account service holds no record of, which the grid-user leg
    /// answers. The pair is 1057-1058's shape — a resident of this grid, whose
    /// `first` and `last` 1049 parsed out unchanged — and not 1063-1070's remote
    /// one. What this test witnesses is that the leg is read where the account
    /// answered no record and that 402 joins whatever pair comes back.
    const GRID_FIRST: &str = "Grid";
    const GRID_LAST: &str = "Visitor";
    /// `RegionConfig::scope_id`, which 1024's `GetUserAccount` reads and the group
    /// leg does not.
    const NAME_SCOPE: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0703_0001);
    /// The pin's `UUID.Zero`: 1497 reads a parcel it owns as public land, and 1346
    /// seeds it as `Unknown User`. [`MR_OPEN_SIM`] is the second id 1347 seeds.
    const ZERO: Uuid = Uuid::nil();
    /// An id none of the three legs answers: 1024's account holds no record of it,
    /// the grid-user leg holds none, 1346-1347 seed neither it nor [`MR_OPEN_SIM`],
    /// and 1497 does not read it as public land. A parcel it owns therefore prints
    /// 403's miss text, which is the second value [`ResolvedNames`] has to hold a
    /// place for: the pin's cache holds a miss no less than a name.
    const UNRESOLVED: Uuid = Uuid::from_u128(0xc3);

    /// [`OwnerNameReach`]'s three legs over one stub, seeded the way that module's
    /// own tests seed one and with the three counters that say which leg a served
    /// name came from. The traits are crate-private, so the stub lives inside the
    /// crate and [`OwnerNameReach::from_test_legs`] is the door over it.
    #[derive(Default)]
    struct NameLegs {
        group: Option<String>,
        account: Option<(String, String)>,
        grid_user: Option<(String, String)>,
        /// What the account service would answer for [`ZERO`], seeded so that the
        /// served cell is the pin's cache entry and not the service's record:
        /// `GetUser` (1003-1006) returns from `m_userCacheByID` before 1024 reads
        /// the account, so a cache hit for the zero id wins over any record the
        /// service holds for it. `None` in every other test, which is why the
        /// stub's other three legs answer exactly what they answered before.
        public_account: Option<(String, String)>,
        group_calls: AtomicUsize,
        account_calls: AtomicUsize,
        grid_user_calls: AtomicUsize,
    }

    impl NameLegs {
        fn calls(&self) -> (usize, usize, usize) {
            (
                self.group_calls.load(Ordering::SeqCst),
                self.account_calls.load(Ordering::SeqCst),
                self.grid_user_calls.load(Ordering::SeqCst),
            )
        }
    }

    impl crate::owner_name_drive::GroupRecords for NameLegs {
        fn group_name(&self, group: Uuid) -> OwnerNameFuture<'_, Option<String>> {
            self.group_calls.fetch_add(1, Ordering::SeqCst);
            let answer = if group == GROUP {
                self.group.clone()
            } else {
                None
            };
            Box::pin(std::future::ready(answer))
        }
    }

    impl crate::owner_name_drive::AccountRecords for NameLegs {
        fn account_name(
            &self,
            scope: Uuid,
            owner: Uuid,
        ) -> OwnerNameFuture<'_, Option<(String, String)>> {
            self.account_calls.fetch_add(1, Ordering::SeqCst);
            let answer = if scope == NAME_SCOPE && owner == RESIDENT {
                self.account.clone()
            } else if owner == ZERO {
                self.public_account.clone()
            } else {
                None
            };
            Box::pin(std::future::ready(answer))
        }
    }

    impl crate::owner_name_drive::GridUserRecords for NameLegs {
        fn grid_user_name(&self, owner: Uuid) -> OwnerNameFuture<'_, Option<(String, String)>> {
            self.grid_user_calls.fetch_add(1, Ordering::SeqCst);
            let answer = if owner == RESIDENT {
                self.grid_user.clone()
            } else {
                None
            };
            Box::pin(std::future::ready(answer))
        }
    }

    /// One frame holding the fixture's parcel, and the region handle 323 records.
    /// `group_owned` is the parcel's own flag and not a second test of the owner
    /// and the group: 2789 and 2820 read `ld.IsGroupOwned`, a `LandData` field,
    /// and the two legs are the pin's.
    fn named_parcel_frame(group_owned: bool) -> Arc<TerrainFrame> {
        parcel_frame(RESIDENT, GROUP, group_owned)
    }

    /// [`named_parcel_frame`] over an owner and a group the caller names, so the
    /// same frame can hold a parcel 1497 reads as public land or a group-owned one
    /// whose group is that same id. Everything else is the fixture's own, and the
    /// region handle is the one 323 records.
    fn parcel_frame(owner: Uuid, group: Uuid, group_owned: bool) -> Arc<TerrainFrame> {
        let mut parcel = ferroan_scene::parcels::test_parcel_blank();
        parcel.owner = owner;
        parcel.group = group;
        parcel.group_owned = group_owned;
        parcel.local_id = 1;
        parcel.area = 256 * 256;
        parcel.simwide_area = parcel.area;
        frame_over(ferroan_scene::parcels::test_parcel_cover_with(parcel))
    }

    /// One band of [`bands_frame`]: `[min_x, max_x)` in integer metres across every
    /// Y of the region, owned by `owner` and grouped by `group`.
    fn band(
        min_x: i32,
        max_x: i32,
        owner: Uuid,
        group: Uuid,
        name: &str,
    ) -> ferroan_scene::parcels::ParcelBand {
        ferroan_scene::parcels::ParcelBand {
            min_x,
            max_x,
            owner,
            group,
            flags: 0,
            name: name.to_owned(),
        }
    }

    /// A frame holding one parcel per band and not the fixture's one, so a report
    /// has rows to repeat across. [`ferroan_scene::parcels::test_parcel_bands`]
    /// covers `[min_x, max_x)` in integer metres across every Y of a 256 × 256 m
    /// region and hands back local ids 1..n; the region handle is the one 323
    /// records, as [`parcel_frame`] sets it.
    fn bands_frame(bands: &[ferroan_scene::parcels::ParcelBand]) -> Arc<TerrainFrame> {
        frame_over(ferroan_scene::parcels::test_parcel_bands(bands))
    }

    /// [`bands_frame`] over a map the caller has already put parcels back into,
    /// through `ferroan_scene::parcels::ParcelMap::replaced` — the door that one is
    /// for, and the only one a band-built parcel has for a field
    /// `ferroan_scene::parcels::ParcelBand` does not carry.
    fn frame_over(map: ferroan_scene::parcels::ParcelMap) -> Arc<TerrainFrame> {
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(map))
                .expect("a region with no heightmap still starts a frame"),
        );
        frame
            .set_region_handle(4398046513152)
            .expect("the frame admits the handle")
            .blocking_wait()
            .expect("the frame installs it");
        frame
    }

    /// The console the registration installs, over one seeded leg set: the reach,
    /// [`name_seams`] and the two builders `startup.rs` chains. Everything between
    /// the region's configuration and the served cell is production's here, and
    /// the only test-built part is the reach's legs.
    fn installed_console(
        frame: Arc<TerrainFrame>,
        runtime: &tokio::runtime::Handle,
        legs: Arc<NameLegs>,
        with_group: bool,
        with_account: bool,
        with_grid_user: bool,
    ) -> LandConsole {
        let reach = OwnerNameReach::from_test_legs(
            with_group.then(|| Arc::clone(&legs) as Arc<dyn crate::owner_name_drive::GroupRecords>),
            with_account
                .then(|| Arc::clone(&legs) as Arc<dyn crate::owner_name_drive::AccountRecords>),
            with_grid_user
                .then(|| Arc::clone(&legs) as Arc<dyn crate::owner_name_drive::GridUserRecords>),
        );
        let (owner_names, group_names) = name_seams(reach, NAME_SCOPE, runtime);
        LandConsole::new(frame, REGION)
            .with_owner_names(owner_names)
            .with_group_names(group_names)
    }

    /// One row's value out of the detail text `land show <id>` serves, read the
    /// way `ConsoleDisplayList.GetFormatString` (86-102) writes it: the key left
    /// aligned to the longest key the list's own rows hold and then
    /// `DefaultKeyValueDivider` (43), `" : "`. The divider's column is read off
    /// the served text as the smallest offset any row's divider sits at, the way
    /// `mod capture` reads it off the pin's, and not assumed to be 25.
    fn served_detail_value(report: &str, key: &str) -> String {
        const DIVIDER: &str = " : ";
        let at = report
            .lines()
            .filter_map(|line| line.find(DIVIDER))
            .min()
            .expect("every row carries the divider");
        for line in report.lines() {
            if line[..at].trim_end() == key {
                return line[at + DIVIDER.len()..].to_owned();
            }
        }
        panic!("the served detail has no {key:?} row: {report}");
    }

    /// 403's miss text, spelled here and not read off [`unknown_owner_name`].
    ///
    /// A test whose expectation comes from the formatter under test compares the
    /// report against itself and stays green when the prefix changes, which is
    /// the state `docs/found/Q727.md` 35 records for the estate console's own
    /// fallback, and the reason that console's test compares against a row the
    /// oracle recorded rather than against a string it formatted. The god-land
    /// fixture carries no miss byte — the oracle's scene holds no id both
    /// services refuse, and `docs/found/Q703.md` 358 says so — so the source
    /// here is the pin's line and not a capture: `UserManagementModule.cs` 403
    /// returns `"UnknownUMM2 " + uuid.ToString()`, and `Uuid`'s `Display` is the
    /// canonical dashed lower-case form `UUID.ToString()` answers.
    fn pin_miss_text(owner: Uuid) -> String {
        format!("UnknownUMM2 {owner}")
    }

    /// 402's join of the record 1010-1018 builds for an id both services refuse,
    /// spelled here and not read off [`unknown_record_name`], for the reason
    /// [`pin_miss_text`] gives. 1013 is `FirstName = "Unknown"`, 1014 is
    /// `LastName = uuid.ToString()` and 402 is `user.FirstName + " " +
    /// user.LastName`.
    ///
    /// This is the text a **cached** miss is served, and it is a different string
    /// from [`pin_miss_text`] for the same id: 1081's `!IsUnknownUser` answers false
    /// on the row that first meets the id, so that row is 403's, while 1080 has
    /// cached the record with 1076's `HasGridUserTried` already set, so every row
    /// after it is served 1006's true and 402's join. The two spellings are why
    /// [`ResolvedNames`] holds a [`ResidentRecord`] and not one printed text.
    fn pin_unknown_record_text(owner: Uuid) -> String {
        format!("Unknown {owner}")
    }

    /// A current-thread runtime, and nothing in it: the seams' lookups are the
    /// stub's own ready answers, and the handle exists because
    /// [`name_seams`]'s closures drive them to completion on the thread the
    /// console dispatch puts the handler on.
    fn test_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a test runtime")
    }

    /// [`unknown_owner_name`] answers what `UserManagementModule.GetUserName`
    /// answers for an id the module knows nothing about, and the two halves of
    /// that claim come from two different sources: 401-402's join is the hit
    /// leg's, which
    /// [`the_installed_resident_seam_answers_the_name_the_grid_holds`] measures
    /// against the fixture's recorded name, while this holds the miss leg against
    /// 403's own text, spelled out rather than formatted so that the id's shape
    /// is witnessed beside the prefix.
    ///
    /// The witness is the prefix and the dashes: `UnknownUMM3`, a dropped space
    /// at 403, or an id printed undashed reddens this and every report test that
    /// reads the miss through [`pin_miss_text`], and the two layers cover each
    /// other — a formatter that drifts alone reddens the report tests, and one
    /// that drifts with its test-side copy reddens this.
    #[test]
    fn the_miss_text_is_what_403_answers_and_not_what_this_crate_prints() {
        assert_eq!(
            unknown_owner_name(ZERO),
            "UnknownUMM2 00000000-0000-0000-0000-000000000000",
            "403 is `\"UnknownUMM2 \" + uuid.ToString()`, and this is the id the \
             review's own case printed"
        );
        assert_eq!(
            unknown_owner_name(UNRESOLVED),
            "UnknownUMM2 00000000-0000-0000-0000-0000000000c3",
            "the same answer for an id no service holds"
        );
    }

    /// The two spellings one unresolved id is served, as literals, for the reason
    /// [`the_miss_text_is_what_403_answers_and_not_what_this_crate_prints`] gives: a
    /// formatter that drifts together with its test-side copy leaves every report
    /// test green, and this is the layer that reads the strings out rather than
    /// building them.
    ///
    /// They differ in the prefix and in nothing else. 403 is
    /// `"UnknownUMM2 " + uuid.ToString()`, and it answers the row whose own `GetUser`
    /// call returned false at 1081 because `IsUnknownUser` was still true as 1016 set
    /// it. 402 is `user.FirstName + " " + user.LastName` over the record 1010-1018
    /// built — `Unknown` at 1013 and the id at 1014 — and it answers every row after,
    /// because 1080 cached that record with 1076's `HasGridUserTried` set and 1006
    /// returns true before 1024 reads the account again.
    #[test]
    fn the_two_spellings_of_an_unresolved_owner_are_the_pins_and_not_one_text() {
        assert_eq!(
            unknown_owner_name(UNRESOLVED),
            "UnknownUMM2 00000000-0000-0000-0000-0000000000c3",
            "403's leg, on the row that first met the id"
        );
        assert_eq!(
            unknown_record_name(UNRESOLVED),
            "Unknown 00000000-0000-0000-0000-0000000000c3",
            "402's join of 1013 and 1014, on the rows after it"
        );
        assert_ne!(
            unknown_owner_name(UNRESOLVED),
            unknown_record_name(UNRESOLVED),
            "the two legs are different answers for one id, which is why \
             [`ResolvedNames`] holds a record and not a printed text"
        );
    }

    /// 2796 and 2827's resident leg through the seams the registration installs:
    /// the served cell is the fixture's own recorded name, in both reports, and
    /// the account is read once per report and not once per parcel column.
    ///
    /// The expectation is `fixtures/god-land/observations.json` 326 and not a name
    /// worked out here: 325's id is the parcel this frame holds, the account leg
    /// answers the two halves of 326's text, and `UserManagementModule.GetUserName`
    /// (399-404) joins them with the one space 401 puts between them.
    #[test]
    fn the_installed_resident_seam_answers_the_name_the_grid_holds() {
        let runtime = test_runtime();
        let legs = Arc::new(NameLegs {
            account: Some((RESIDENT_FIRST.to_owned(), RESIDENT_LAST.to_owned())),
            ..NameLegs::default()
        });
        let console = installed_console(
            named_parcel_frame(false),
            runtime.handle(),
            Arc::clone(&legs),
            false,
            true,
            false,
        );

        let summary = show(&console, &[]);
        assert!(
            summary.contains(RESIDENT_NAME),
            "2798-2799's owner cell did not carry the name the grid holds: {summary}"
        );
        assert!(
            !summary.contains("UnknownUMM2"),
            "403's miss text printed beside a record the account answered: {summary}"
        );
        let detail = show(&console, &["1"]);
        assert_eq!(
            served_detail_value(&detail, "Owner"),
            RESIDENT_NAME,
            "2829's row is 402's join and not a UUID: {detail}"
        );
        assert_eq!(
            legs.calls(),
            (0, 2, 0),
            "the account is read once per report leg and the group leg is not read \
             for a parcel 2789 says is not group owned"
        );
    }

    /// The grid-user leg behind the account's miss (1040-1077), and the A/B that
    /// says the name came from it: the same parcel, the same console shape, one
    /// reach holding the leg and one not. The reach without it answers 403's miss
    /// text for the same parcel and the same console shape, so the cell asserted
    /// below is the leg's answer and not a name the report hard-coded.
    #[test]
    fn a_resident_the_account_does_not_hold_falls_through_to_the_grid_user() {
        let runtime = test_runtime();
        let legs = Arc::new(NameLegs {
            grid_user: Some((GRID_FIRST.to_owned(), GRID_LAST.to_owned())),
            ..NameLegs::default()
        });
        let frame = named_parcel_frame(false);
        let console = installed_console(
            Arc::clone(&frame),
            runtime.handle(),
            Arc::clone(&legs),
            false,
            true,
            true,
        );

        let detail = show(&console, &["1"]);
        assert_eq!(
            served_detail_value(&detail, "Owner"),
            format!("{GRID_FIRST} {GRID_LAST}"),
            "1057-1058's pair did not come through the account's miss: {detail}"
        );
        assert_eq!(
            legs.calls(),
            (0, 1, 1),
            "the account was read and then the grid user, in 1024-then-1040's order"
        );

        // The control: the same frame, the same parcel, and a reach holding no
        // grid-user leg. The account answers no record for it in both, so the only
        // difference is the leg and the served cell is the difference.
        let bare = installed_console(
            frame,
            runtime.handle(),
            Arc::new(NameLegs::default()),
            false,
            true,
            false,
        );
        assert_eq!(
            served_detail_value(&show(&bare, &["1"]), "Owner"),
            pin_miss_text(RESIDENT),
            "the miss text printed for a resident the grid-user leg had answered"
        );
    }

    /// 2791-2792 and 2822-2823's group leg: the record's name, and no account read
    /// behind it. The account is seeded and installed beside the groups leg so that
    /// a dispatch which fell through would be visible rather than merely absent,
    /// which is the counter's whole claim — 2789's `else` is the only door to
    /// 2796 and a group-owned parcel does not go through it.
    #[test]
    fn a_group_owned_parcel_answers_the_groups_leg_and_reads_no_account() {
        let runtime = test_runtime();
        let legs = Arc::new(NameLegs {
            group: Some(GROUP_NAME.to_owned()),
            account: Some((RESIDENT_FIRST.to_owned(), RESIDENT_LAST.to_owned())),
            ..NameLegs::default()
        });
        let console = installed_console(
            named_parcel_frame(true),
            runtime.handle(),
            Arc::clone(&legs),
            true,
            true,
            false,
        );

        let summary = show(&console, &[]);
        assert!(
            summary.contains(GROUP_NAME),
            "2798-2799's owner cell did not carry the record's name: {summary}"
        );
        assert_eq!(
            served_detail_value(&show(&console, &["1"]), "Owner"),
            GROUP_NAME,
            "2823's record name is 2829's row: "
        );
        let (group_calls, account_calls, grid_user_calls) = legs.calls();
        assert_eq!(
            (group_calls, account_calls, grid_user_calls),
            (2, 0, 0),
            "the groups leg was read once per report and neither user service was"
        );

        // The miss leg: a region holding no groups connector answers
        // `UNKNOWN_GROUP`, which is 2792's and 2823's own text and not a refusal.
        let bare = installed_console(
            named_parcel_frame(true),
            runtime.handle(),
            Arc::new(NameLegs::default()),
            false,
            true,
            false,
        );
        assert_eq!(
            served_detail_value(&show(&bare, &["1"]), "Owner"),
            UNKNOWN_GROUP,
            "a group the grid holds no record of is a name and not a miss line"
        );
    }

    /// The branch [`name_seams`] holds: a region with neither service installs
    /// neither seam, which is the pin's null-module-and-null-service region and
    /// the answer every report gave before the registration was connected. The
    /// reach is the one `OwnerNameReach::new` answers for a config with no
    /// `[UserAccountService] UserAccountServerURI` and no groups connector, and
    /// both cells read 403's, 2792's and 2823's miss text.
    #[test]
    fn a_region_holding_neither_service_installs_no_seam() {
        let runtime = test_runtime();
        let reach = OwnerNameReach::from_test_legs(None, None, None);
        assert!(
            !reach.installed(),
            "a reach with no leg read as installed, which would install a seam that \
             can never answer"
        );
        let (owner_names, group_names) = name_seams(reach, NAME_SCOPE, runtime.handle());
        assert!(
            owner_names.is_none() && group_names.is_none(),
            "a region holding neither service installed a seam"
        );
        let console = LandConsole::new(named_parcel_frame(false), REGION)
            .with_owner_names(owner_names)
            .with_group_names(group_names);

        assert_eq!(
            served_detail_value(&show(&console, &["1"]), "Owner"),
            pin_miss_text(RESIDENT),
            "403's miss text is the answer for a region holding no user-management \
             module"
        );
        assert!(
            show(&console, &[]).contains(&pin_miss_text(RESIDENT)),
            "2798-2799's owner cell did not carry the miss text"
        );
    }

    /// Both of the pin's permanent user-cache entries, through the served Owner row
    /// in both reports (Q703's review FIX).
    ///
    /// `UserManagementModule.Init` (1344-1347) seeds `UUID.Zero` with
    /// `AddSystemUser(UUID.Zero, "Unknown", "User")` and `Constants.m_MrOpenSimID`
    /// (`Constants.cs` 84-85) with `AddSystemUser(..., "Mr", "Opensim")`. Both go in
    /// through `AddSystemUser` (1135-1148) with `HasGridUserTried = true` (1141) and
    /// `NOEXPIRE` (47, `int.MinValue`), so both sit in `m_userCacheByID` for the
    /// process's life and `GetUser` (1003-1006) returns them before 1024 reads the
    /// account service. 402 joins a pair with one space, so the two cells are
    /// `Unknown User` and `Mr Opensim` and neither is 403's miss text.
    ///
    /// The zero id reaches this lookup because 1497 reads a parcel it owns as public
    /// land, and `CreateDefaultParcel` (312-325) gives a fresh region's one parcel
    /// `OwnerID = EstateSettings.EstateOwner`, which `EstateSettings.cs` 228 defaults
    /// to `UUID.Zero`.
    ///
    /// Every expectation is the pin's text at those lines and nothing read off a
    /// Ferroan value. The account leg is seeded to answer a *different* pair for the
    /// zero id, so the served cell is 1003-1006's answer over 1024's rather than a
    /// name either report could hard-code, and `account_calls` reading 0 for both
    /// parcels is what says the ordering and not merely the spelling.
    #[test]
    fn the_two_permanent_identities_answer_the_served_owner_row() {
        let runtime = test_runtime();

        // The review's own observation: a region holding both services, an account
        // with no record for the zero id, and the miss text served for it.
        let unseeded = Arc::new(NameLegs::default());
        let console = installed_console(
            parcel_frame(ZERO, GROUP, false),
            runtime.handle(),
            Arc::clone(&unseeded),
            false,
            true,
            true,
        );
        assert_eq!(
            served_detail_value(&show(&console, &["1"]), "Owner"),
            "Unknown User",
            "2829's row is 402's join of 1346's pair over 1003-1006, not 403's miss \
             text for an id the module seeds a user for"
        );
        assert!(
            show(&console, &[]).contains("Unknown User"),
            "2798-2799's owner cell did not carry 1346's pair"
        );

        // The ordering, with the account holding a record for the same id: the cache
        // entry wins, because 1003-1006 returns before 1024 reads.
        let seeded = Arc::new(NameLegs {
            public_account: Some(("Public".to_owned(), "Land".to_owned())),
            ..NameLegs::default()
        });
        let console = installed_console(
            parcel_frame(ZERO, GROUP, false),
            runtime.handle(),
            Arc::clone(&seeded),
            false,
            true,
            true,
        );
        let detail = show(&console, &["1"]);
        assert_eq!(
            served_detail_value(&detail, "Owner"),
            "Unknown User",
            "1003-1006 is in front of 1024, so the account's record for the zero id \
             is not what 2829 prints: {detail}"
        );
        assert!(
            !detail.contains("Public Land") && !show(&console, &[]).contains("Public Land"),
            "the account's pair printed for an id the cache answers first"
        );
        assert_eq!(
            seeded.calls(),
            (0, 0, 0),
            "neither service was read for either id, which is 1006's return"
        );

        // The library owner: 1347's pair over `Constants.m_MrOpenSimID`. Its legs
        // answer nothing, so the cell can only come from the cache.
        let library = Arc::new(NameLegs::default());
        let console = installed_console(
            parcel_frame(MR_OPEN_SIM, GROUP, false),
            runtime.handle(),
            Arc::clone(&library),
            false,
            true,
            true,
        );
        assert_eq!(
            served_detail_value(&show(&console, &["1"]), "Owner"),
            "Mr Opensim",
            "2829's row is 402's join of 1347's pair"
        );
        assert!(
            show(&console, &[]).contains("Mr Opensim"),
            "2798-2799's owner cell did not carry 1347's pair"
        );
        assert_eq!(
            library.calls(),
            (0, 0, 0),
            "1347's entry is permanent too, so no service was read for it"
        );
    }

    /// 2789's and 2820's `if (ld.IsGroupOwned)` is the only door to 2791-2792 and
    /// 2822-2823, and it is in front of the resident leg: a group-owned parcel whose
    /// group is an id the user cache holds permanently still reads the groups leg and
    /// prints 2792's text, not 1346's. The guard against putting the two identities
    /// somewhere ahead of that test.
    #[test]
    fn a_group_owned_parcel_never_reaches_the_permanent_identities() {
        let runtime = test_runtime();
        let legs = Arc::new(NameLegs {
            public_account: Some(("Public".to_owned(), "Land".to_owned())),
            ..NameLegs::default()
        });
        let console = installed_console(
            parcel_frame(ZERO, ZERO, true),
            runtime.handle(),
            Arc::clone(&legs),
            false,
            true,
            true,
        );
        assert_eq!(
            served_detail_value(&show(&console, &["1"]), "Owner"),
            UNKNOWN_GROUP,
            "2789's else is the only door to 2796, so a group-owned parcel does not \
             reach the resident leg at all"
        );
        assert_eq!(
            legs.calls(),
            (0, 0, 0),
            "neither user service was read for a group-owned parcel"
        );
    }

    /// One `land show` spends one lookup per distinct owner and not one per row,
    /// which is the pin's own arithmetic and not a saving Ferroan invented: 2783
    /// walks every parcel the region holds and resolves 2796's cell for each, and
    /// `m_userCacheByID` answers the repeat (`UserManagementModule.cs` 1003-1006: a
    /// cached record returns before 1024 reads the account). Five parcels of two
    /// owners therefore cost two reads of the account and one of the grid-user
    /// service, and the five rows still print.
    ///
    /// The expectation is a count and not a string for the resident's name, and two
    /// counts in order for [`UNRESOLVED`]'s. What the report prints is the capture's
    /// business and `mod capture` compares it against the pin's text; what this
    /// witnesses is the number of service calls that text cost, which no captured
    /// cell can carry. [`UNRESOLVED`] owns two of the five parcels, so the second
    /// value [`ResolvedNames`] holds — the miss record 1010-1018 builds, which the
    /// pin's cache holds no less than a name — is a repeat too and not a fresh lookup
    /// per row. The two rows are **not** served the same text, and that is the point
    /// of counting them separately: 1081's `!IsUnknownUser` answers false on the row
    /// whose own call built and cached the record, so 403 prints there, and 1080 has
    /// left that record in the cache with 1076's `HasGridUserTried` set, so 1006
    /// answers the next row and 402 joins 1013 and 1014.
    #[test]
    fn one_land_show_spends_one_lookup_per_distinct_owner() {
        let runtime = test_runtime();
        let legs = Arc::new(NameLegs {
            account: Some((RESIDENT_FIRST.to_owned(), RESIDENT_LAST.to_owned())),
            ..NameLegs::default()
        });
        let console = installed_console(
            bands_frame(&[
                band(0, 64, RESIDENT, GROUP, "Home"),
                band(64, 128, RESIDENT, GROUP, "Two"),
                band(128, 192, RESIDENT, GROUP, "Three"),
                band(192, 224, UNRESOLVED, GROUP, "Four"),
                band(224, 256, UNRESOLVED, GROUP, "Five"),
            ]),
            runtime.handle(),
            Arc::clone(&legs),
            false,
            true,
            true,
        );
        let report = show(&console, &[]);
        assert_eq!(
            report.matches(RESIDENT_NAME).count(),
            3,
            "2783 still walks all five parcels and prints one Owner cell per row: \
             {report}"
        );
        assert_eq!(
            report.matches(&pin_miss_text(UNRESOLVED)).count(),
            1,
            "403 answers the one row whose own 401 call returned false at 1081, and \
             that is the first of the two parcels the services hold no record of: \
             {report}"
        );
        assert_eq!(
            report.matches(&pin_unknown_record_text(UNRESOLVED)).count(),
            1,
            "1080 cached the miss record with 1076's flag set, so 1006 answers the \
             second row and 402 joins 1013's `Unknown` with 1014's id: {report}"
        );
        // The two served rows in order: 403's line on the row that first met the id
        // and 402's join on the row after it. `find` reads the first of each, and the
        // two strings cannot overlap — 403's holds `UnknownUMM2 ` and 402's
        // `Unknown ` — so each offset is its own row's.
        let miss_at = report
            .find(&pin_miss_text(UNRESOLVED))
            .expect("403's line printed once above");
        let record_at = report
            .find(&pin_unknown_record_text(UNRESOLVED))
            .expect("402's join printed once above");
        assert!(
            miss_at < record_at,
            "the unresolved rows are served in walk order, 403's first and 402's \
             after: {miss_at} against {record_at}"
        );
        assert_eq!(
            legs.calls(),
            (0, 2, 1),
            "1003-1006 answers the repeats, so 1024 is read once for \
             [`RESIDENT`] and once for [`UNRESOLVED`], and 1043-1050's grid-user leg \
             once for the id 1024 held no record of and [`RESIDENT`] never reached"
        );
    }

    /// A third row for one unresolved owner is served 402's join as well, and the
    /// seam is still consulted once for the id.
    ///
    /// [`one_land_show_spends_one_lookup_per_distinct_owner`] holds two parcels of
    /// [`UNRESOLVED`], where a count of one could still be a count of two rows served
    /// differently for another reason; this holds three, so 403 prints once and 402's
    /// join twice, in that order, over `(0, 2, 1)` service calls. 1006 answers every
    /// row after the first, and nothing in the pin re-reads the account for an id
    /// whose record is cached with 1076's flag set.
    #[test]
    fn every_row_after_the_first_for_one_unresolved_owner_is_served_402() {
        let runtime = test_runtime();
        let legs = Arc::new(NameLegs {
            account: Some((RESIDENT_FIRST.to_owned(), RESIDENT_LAST.to_owned())),
            ..NameLegs::default()
        });
        let console = installed_console(
            bands_frame(&[
                band(0, 64, RESIDENT, GROUP, "Home"),
                band(64, 128, UNRESOLVED, GROUP, "Two"),
                band(128, 192, UNRESOLVED, GROUP, "Three"),
                band(192, 256, UNRESOLVED, GROUP, "Four"),
            ]),
            runtime.handle(),
            Arc::clone(&legs),
            false,
            true,
            true,
        );
        let report = show(&console, &[]);
        assert_eq!(
            report.matches(&pin_miss_text(UNRESOLVED)).count(),
            1,
            "403 answers the row that first met the id and no other: {report}"
        );
        assert_eq!(
            report.matches(&pin_unknown_record_text(UNRESOLVED)).count(),
            2,
            "1006 answers both rows after it and 402 joins the cached record twice: \
             {report}"
        );
        let miss_at = report
            .find(&pin_miss_text(UNRESOLVED))
            .expect("403's line printed once above");
        let joined: Vec<usize> = report
            .match_indices(&pin_unknown_record_text(UNRESOLVED))
            .map(|(at, _)| at)
            .collect();
        assert_eq!(joined.len(), 2, "two rows carry 402's join: {report}");
        assert!(
            miss_at < joined[0] && joined[0] < joined[1],
            "403's row is served before both of 402's: {miss_at} against {joined:?}"
        );
        assert_eq!(
            legs.calls(),
            (0, 2, 1),
            "one read of 1024 per distinct id and one of 1043-1050 behind the account's \
             miss, however many rows share the id"
        );
    }

    /// The group leg memoizes through its own of the two maps: 2789's `IsGroupOwned`
    /// is the only door to 2791-2792, so three group-owned parcels sharing one group
    /// id read the groups service once and not three times, and the three rows still
    /// print the record's name.
    ///
    /// [`ferroan_scene::parcels::ParcelBand`] carries no `group_owned` field — the
    /// bands the reset writes are individually owned — so the map is built with
    /// bands and each parcel is then put back through
    /// `ferroan_scene::parcels::ParcelMap::replaced` with the flag set, which is the
    /// door that method's own doc names for "a field they do not hold". All three
    /// legs are installed and only the groups one is seeded, so a builder that read
    /// the resident leg for a group-owned parcel would answer 403's miss text and
    /// both counts below would move.
    #[test]
    fn one_land_show_spends_one_group_lookup_for_one_group() {
        let runtime = test_runtime();
        let legs = Arc::new(NameLegs {
            group: Some(GROUP_NAME.to_owned()),
            ..NameLegs::default()
        });
        let mut map = ferroan_scene::parcels::test_parcel_bands(&[
            band(0, 64, RESIDENT, GROUP, "Home"),
            band(64, 128, RESIDENT, GROUP, "Two"),
            band(128, 192, UNRESOLVED, GROUP, "Three"),
        ]);
        for local_id in 1..=3 {
            let mut parcel = map
                .parcels()
                .iter()
                .find(|stored| stored.local_id == local_id)
                .expect("the builder gave every band a parcel")
                .clone();
            parcel.group_owned = true;
            map = map
                .replaced(local_id, parcel)
                .expect("the map holds the local id the builder gave the band");
        }
        let console = installed_console(
            frame_over(map),
            runtime.handle(),
            Arc::clone(&legs),
            true,
            true,
            true,
        );
        let report = show(&console, &[]);
        assert_eq!(
            report.matches(GROUP_NAME).count(),
            3,
            "2791-2792 prints the record's name on every group-owned row: {report}"
        );
        assert_eq!(
            legs.calls(),
            (1, 0, 0),
            "the groups service is read once for the one group the three parcels \
             share, and neither user service is read at all because 2789's test is \
             in front of 2796"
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
/// Two of the capture's answers come from stand-ins the region a test builds does
/// not have, and [`Self::console`] reproduces both exactly so that neither is a
/// substitution in the expected text: the Owner cell, which the pin reads from
/// its `IUserManagement` stand-in (2794-2797, 2825-2828), and the six prim counts
/// 2846-2850 print, which come from an `IPrimCounts` stand-in the oracle
/// installed over a region holding prims. The second is the one a frame holding a
/// parcel map and no objects would answer at zero for all six, which is why the
/// stand-in goes in through [`LandConsole::with_prim_counts`] and not through the
/// frame: six zeros cannot tell six fields apart, so a builder reading `group`
/// where the pin reads `owner` would match a report compared against zeros.
/// The two legs no capture witnesses at all — `UnknownUMM2`, because the oracle's
/// stand-in has no miss leg, and the whole group leg, because the fixture's parcel
/// is individually owned and the oracle installs no `IGroupsModule` — are driven
/// against the pin's own lines in the two tests named for them.
#[cfg(test)]
mod capture {
    use super::*;
    use serde::Deserialize;
    use std::path::Path;

    /// `ConsoleDisplayList.DefaultKeyValueDivider` (43), which 86-102 puts between
    /// every key and its value.
    const DIVIDER: &str = " : ";

    /// 2842-2850: the eight prim rows in the pin's order, which is also the order
    /// `AppendParcelReport` writes them and the order they appear in the capture.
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

    /// The six rows 2846-2850 print off `lo.PrimCounts`. The other two — `Max Prims`
    /// (2842) and `Simwide Max Prims (owner)` (2843) — are not here: the pin
    /// computes those off the land object itself (`LandObject.cs` 437-459 and
    /// 463-484) and so does Ferroan, from the parcel's own area and the region's
    /// own capacity and bonus, and the two agree without anything standing in.
    /// [`Self::console`] installs the oracle's `IPrimCounts` stand-in over these
    /// six, so they answer the capture's own numbers and not the zeros a frame
    /// holding no objects would; `the_detail_report_matches_the_pin` pairs each
    /// with the stand-in field it must print.
    const COUNTED_ROWS: [&str; 6] = [
        "Owner Prims",
        "Group Prims",
        "Other Prims",
        "Selected Prims",
        "Total Prims",
        "SimWide Prims (owner)",
    ];

    /// The summary's sixth column, `Owner` (2780), and the one cell of the seven
    /// 2798-2799 adds that a Ferroan seam answers rather than the parcel.
    const OWNER_COLUMN: usize = 5;

    /// The fixture reader every test below goes through, and the one place the
    /// recording's own revision is checked.
    ///
    /// Every expectation these tests hold is a string the pin's console wrote, so
    /// "the recording is at the pin" has to be a fact a test checks rather than a
    /// fact a comment asserts: the file records the revision it was recorded at,
    /// and a fixture regenerated at another pin would leave every test below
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

    /// The two answers the oracle's stand-ins gave beside the text they produced,
    /// and the six prim counts its `IPrimCounts` stand-in answered (2845-2850).
    ///
    /// `absent_resident` is not a miss: the oracle installs an `IUserManagement`
    /// whose `GetUserName` answers `ParcelOwnerName` for the parcel's owner and
    /// `AbsentResident` for every other uuid, so the stand-in has no leg where a
    /// name is absent and no capture witnesses `UnknownUMM2`.
    /// [`Self::owner_stand_in`] reproduces that stand-in exactly, and
    /// `the_owner_cell_answers_the_pins_miss_text_with_no_user_management_seam`
    /// drives the miss leg against `UserManagementModule.cs` 399-404 instead.
    /// `prim_counts` goes the same way: [`Self::prim_stand_in`] reproduces the
    /// oracle's `IPrimCounts` stand-in exactly, so the six counted rows are the
    /// capture's own bytes and not the zeros a frame holding no objects answers.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct StandIns {
        parcel_owner: String,
        parcel_owner_name: String,
        absent_resident: String,
        prim_counts: CountedPrims,
    }

    /// `IPrimCounts`' six numbers, the ones 2846-2850 print.
    /// [`Self::prim_stand_in`] copies them into a
    /// [`ferroan_scene::parcels::PrimCounts`] and answers those for any parcel,
    /// which is what the oracle's stand-in does: its `IPrimCountModule` proxy
    /// answers `PrimCounts()` for every single-argument `GetPrimCounts`
    /// (`tools/god-land-oracle/Program.cs` 845-846), and that proxy reads the six
    /// constants at 1033-1038 whatever it is asked about. `Copy` is what lets the
    /// closure be an `Fn` over them rather than a clone per call.
    #[derive(Clone, Copy, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct CountedPrims {
        owner: i32,
        group: i32,
        others: i32,
        selected: i32,
        total: i32,
        simulator: i32,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ParcelCapture {
        record: Record,
        fake_id: String,
        claim_date: i32,
        /// `lo.StartPoint` and `lo.EndPoint` (`LandObject.cs` 147-159), the two
        /// cells 2778-2779 print. The oracle's parcel covers the whole region, so
        /// these are `<0, 0>` and `<256, 256>` — the pair a whole-region parcel's
        /// first cell (0, 0) and last cell (63, 63) give at `Constants.LandUnit`.
        start_point: [f32; 2],
        end_point: [f32; 2],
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

        /// A frame started over the capture's parcel and holding the capture's
        /// region handle — which is what makes 2813's fake ID the capture's and not
        /// a zero. A fresh frame per call, so a test that drives a `land clear` and
        /// a test that drives neither do not share a region.
        fn frame(&self) -> Arc<TerrainFrame> {
            self.frame_over(self.parcel())
        }

        /// [`Self::frame`] over a parcel the caller changed. Both report legs read
        /// the map's own parcels and not one handed to the builder — 2783 walks
        /// `m_landList` and 2755 looks the parcel up in it — so a test that drives a
        /// leg off a modified parcel has to put the modification in the map.
        fn frame_over(&self, parcel: ferroan_scene::parcels::Parcel) -> Arc<TerrainFrame> {
            let map = ferroan_scene::parcels::test_parcel_cover_with(parcel);
            let frame = Arc::new(
                TerrainFrame::start_region(None, Some(map))
                    .unwrap_or_else(|error| panic!("the frame starts over the parcel: {error}")),
            );
            frame
                .set_region_handle(self.region_handle)
                .expect("the frame admits the handle")
                .blocking_wait()
                .expect("the frame installs it");
            frame
        }

        /// The console the two builders read: [`Self::frame`] under the capture's
        /// region name, with both of the oracle's stand-ins installed as seams.
        ///
        /// [`Self::owner_stand_in`] and [`Self::prim_stand_in`] reproduce them
        /// exactly, and that is what lets the Owner cell and the six counted rows
        /// 2846-2850 be compared byte for byte against the capture instead of
        /// against a name or a number this file invented.
        fn console(&self) -> LandConsole {
            LandConsole::new(self.frame(), &self.region_name)
                .with_owner_names(Some(self.owner_stand_in()))
                .with_prim_counts(Some(self.prim_stand_in()))
        }

        /// The oracle's `IUserManagement` stand-in
        /// (`tools/god-land-oracle/Program.cs` 839-846): `ParcelOwnerName` for the
        /// parcel's owner and `AbsentResident` for every other uuid, so it has no
        /// leg where a name is absent and no capture witnesses `UnknownUMM2`.
        fn owner_stand_in(&self) -> NameLookup {
            let owner = uuid(&self.stand_ins.parcel_owner);
            let named = self.stand_ins.parcel_owner_name.clone();
            let unnamed = self.stand_ins.absent_resident.clone();
            Arc::new(move |id| {
                Some(if id == owner {
                    named.clone()
                } else {
                    unnamed.clone()
                })
            })
        }

        /// The oracle's `IPrimCounts` stand-in
        /// (`tools/god-land-oracle/Program.cs` 845-846 and 1107-1116): the same
        /// six numbers for any parcel, because the module proxy answers one
        /// `PrimCounts()` for every single-argument `GetPrimCounts` and that proxy
        /// reads its six constants whatever it is asked.
        /// [`LandConsole::with_prim_counts`] is the door it goes in through, and
        /// the frame's own tally — which counts objects and so answers zero for a
        /// map holding none — is what it stands in for. The six are pairwise
        /// distinct, which `the_detail_report_matches_the_pin` asserts rather than
        /// assumes: six zeros would let a builder print the same field six times
        /// and still match, and six equal stand-ins would do the same here.
        fn prim_stand_in(&self) -> PrimCountsLookup {
            let counts = self.stand_ins.prim_counts;
            Arc::new(move |_| ferroan_scene::parcels::PrimCounts {
                owner: counts.owner,
                group: counts.group,
                others: counts.others,
                selected: counts.selected,
                total: counts.total,
                simulator: counts.simulator,
            })
        }

        /// The pin's detail text as this test's region answers it: every row the
        /// pin wrote, with the Owner row replaced and no others.
        ///
        /// The Owner row takes `owner`, which is the stand-in's answer for the
        /// capture's own parcel and the pin's miss text for a region with no
        /// user-management seam installed. Every other row — the six counted rows
        /// 2846-2850 included — is the capture's own byte for byte:
        /// [`Self::console`] installs the oracle's `IPrimCounts` stand-in, so the
        /// region answers the same six numbers the pin's stand-in answered and
        /// nothing stands in for them. A console built without that seam reads the
        /// frame's tally instead and answers zeros for all six, which is why the
        /// stand-in is a fixture and not an assumption about what the region
        /// happens to count.
        ///
        /// So are the two capacity rows 2842-2843, which the region derives from
        /// its own parcel and its own `ObjectCapacity` and `ObjectBonus`, and the
        /// other 36 rows, which the parcel record carries.
        fn expected_detail(&self, owner: &str) -> String {
            let mut expected = String::new();
            for line in self.detail.text.lines() {
                let (key, value) = self.split_row(line);
                // The key exactly as the pin padded it, so the expected text
                // carries the capture's own column width and not a width this
                // file would have to invent.
                let trimmed = key.trim_end();
                expected.push_str(key);
                expected.push_str(DIVIDER);
                if trimmed == "Owner" {
                    expected.push_str(owner);
                } else {
                    expected.push_str(value);
                }
                expected.push('\n');
            }
            expected
        }

        /// The pin's summary text as this test's region answers it: the header
        /// 2772 wrote, then the table's header row and the parcel's row through
        /// all seven columns, laid out with the capture's own widths, indent and
        /// spacing and filled with the capture's own cells. `owner` replaces the
        /// sixth, which is the one cell a Ferroan seam answers; the other six —
        /// the name, the local id, the area, the two bitmap endpoints and the fake
        /// id — are the capture's and are compared as they stand.
        fn expected_summary(&self, owner: &str) -> String {
            let widths: Vec<usize> = self
                .summary
                .columns
                .iter()
                .map(|column| column.width)
                .collect();
            let header: Vec<&str> = self
                .summary
                .columns
                .iter()
                .map(|column| column.name.as_str())
                .collect();
            let mut cells: Vec<String> = self.summary.cells.clone();
            cells[OWNER_COLUMN] = owner.to_owned();
            let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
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

        // The cells are the parcel's own and the stand-in's, so the seven
        // `expected_summary` lays out are the pin's seven cells and not a
        // re-listing of them: the name, the local id, the area and the fake id off
        // the record, the two bitmap endpoints off the land object, and the owner
        // the stand-in answered.
        let record = &capture.parcel.record;
        assert_eq!(cells[0], record.name);
        assert_eq!(cells[1], record.local_id.to_string());
        assert_eq!(cells[2], record.area.to_string());
        assert_eq!(
            cells[3],
            format!(
                "<{}, {}>",
                capture.parcel.start_point[0], capture.parcel.start_point[1]
            )
        );
        assert_eq!(
            cells[4],
            format!(
                "<{}, {}>",
                capture.parcel.end_point[0], capture.parcel.end_point[1]
            )
        );
        assert_eq!(cells[5], capture.parcel.owner_name);
        assert_eq!(cells[6], capture.parcel.fake_id);
        assert_eq!(cells[5], capture.stand_ins.parcel_owner_name);
        // 2778-2779: the two columns the endpoints fill, by the pin's own names.
        assert_eq!(capture.summary.columns[3].name, "Starts");
        assert_eq!(capture.summary.columns[4].name, "Ends");
    }

    /// `AppendParcelsSummaryReport` (2770-2804), against the text the pin wrote
    /// for it: 2772's header, then the table's header row and the parcel's row
    /// through all seven columns 2775-2781 names, every cell the capture's own.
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
        let snapshot = read_snapshot(&console).expect("the console's frame holds a map");
        let mut report = String::new();
        append_parcels_summary_report(&console, Some(&snapshot), &mut report)
            .expect("the summary builds");
        assert_eq!(
            report,
            capture.expected_summary(&capture.stand_ins.parcel_owner_name)
        );
        // The rebuild above is the capture's own text, which
        // `the_capture_lays_out_as_the_pins_table_does` proves row by row; the
        // stand-in's name and the record's owner name are the same string, which
        // is what makes the two comparisons the same comparison.
        assert_eq!(
            capture.expected_summary(&capture.parcel.owner_name),
            capture.summary.text
        );

        // 2778-2779: the two bitmap columns are printed and not cut, and they are
        // the land object's own first and last cell. For a whole-region parcel the
        // endpoints and its bounding box coincide, so the scene crate's L-shaped
        // test is the one that tells the two apart.
        for cell in &capture.summary.cells[3..5] {
            assert!(
                report.contains(cell),
                "{cell} is the pin's endpoint: {report}"
            );
        }
        // 2791-2796: the owner cell is the resolved name and not an id. The pin's
        // stand-in answers a name for the parcel's owner, and so does the seam.
        assert_ne!(
            capture.parcel.owner_name, capture.stand_ins.parcel_owner,
            "the capture's owner name is its owner's id, so this proves nothing"
        );
        assert!(report.contains(&capture.parcel.owner_name), "{report}");
        assert!(
            !report.contains(&capture.stand_ins.parcel_owner),
            "{report}"
        );
        // The fake ID is the capture's, which is the region handle's witness: a
        // frame that never installed one answers a zero uuid here.
        assert!(report.contains(&capture.parcel.fake_id), "{report}");
    }

    /// `AppendParcelReport` (2806-2878), against the text the pin wrote for it:
    /// all 44 rows, every key at the capture's column, and every value the pin's
    /// own — the Owner cell from the oracle's `IUserManagement` stand-in and the
    /// six counted rows 2846-2850 from its `IPrimCounts` stand-in, both installed
    /// by [`Self::console`] and both witnessed below rather than assumed.
    #[test]
    fn the_detail_report_matches_the_pin() {
        let capture = fixture().land_console;
        let parcel = capture.parcel();
        let console = capture.console();
        let snapshot = read_snapshot(&console).expect("the console's frame holds a map");

        let mut report = String::new();
        append_parcel_report(&console, &parcel, &snapshot, &mut report).expect("the detail builds");
        assert_eq!(
            report,
            capture.expected_detail(&capture.stand_ins.parcel_owner_name)
        );

        // 44 rows in the pin's order, every key byte-equal to the capture's at the
        // capture's own width, and the divider at the capture's own column.
        let rows: Vec<&str> = capture.detail.text.lines().collect();
        assert_eq!(rows.len(), 44, "the pin's list holds 44 rows");
        assert_eq!(report.lines().count(), rows.len());
        for (served, captured) in report.lines().zip(&rows) {
            assert_eq!(
                capture.split_row(served).0,
                capture.split_row(captured).0,
                "the key column is the pin's"
            );
        }
        let longest = rows
            .iter()
            .map(|line| capture.split_row(line).0.trim_end().chars().count())
            .max()
            .expect("the detail text has rows");
        assert_eq!(longest, capture.divider_at());
        assert_eq!(longest, "Simwide Max Prims (owner)".chars().count());

        // 2842-2850: the eight rows are present and every one of them is the
        // capture's own byte — the two the region derives from its parcel and its
        // capacity, and the six the oracle's `IPrimCounts` stand-in answers.
        let served: Vec<(&str, &str)> = report
            .lines()
            .map(|line| {
                let (key, value) = capture.split_row(line);
                (key.trim_end(), value)
            })
            .collect();
        let served_value = |key: &str| {
            served.iter().find(|(row, _)| *row == key).map_or_else(
                || panic!("the served report has no {key:?} row"),
                |(_, value)| *value,
            )
        };
        assert_eq!(PRIM_ROWS.len(), 8);
        for prim in PRIM_ROWS {
            assert!(served.iter().any(|(row, _)| *row == prim), "{prim}");
            assert_eq!(
                served_value(prim),
                capture.detail_value(prim).as_str(),
                "{prim} is the pin's own cell and stands in for nothing"
            );
        }
        // The six counted rows 2846-2850 and the stand-in field each one prints, in
        // the pin's order. Each served cell is compared with the capture's and with
        // the stand-in's, so the six rows witness six fields: a builder reading one
        // where the pin reads another fails here and on the byte comparison above.
        let stand_in = &capture.stand_ins.prim_counts;
        let counted: [(&str, i32); 6] = [
            ("Owner Prims", stand_in.owner),
            ("Group Prims", stand_in.group),
            ("Other Prims", stand_in.others),
            ("Selected Prims", stand_in.selected),
            ("Total Prims", stand_in.total),
            ("SimWide Prims (owner)", stand_in.simulator),
        ];
        // The stand-in's six numbers are pairwise distinct — the property six zeros
        // did not have — and the six row names are `COUNTED_ROWS`' own, so none of
        // them is missing from the table or written twice.
        let numbers: Vec<i32> = counted.iter().map(|(_, number)| *number).collect();
        let mut distinct = numbers.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(
            distinct.len(),
            numbers.len(),
            "the stand-in's six numbers are pairwise distinct: {numbers:?}"
        );
        assert_eq!(
            counted.iter().map(|(row, _)| *row).collect::<Vec<_>>(),
            COUNTED_ROWS.to_vec(),
            "the six counted rows are the pin's, in the pin's order"
        );
        for (row, number) in counted {
            let served = number.to_string();
            assert_eq!(served_value(row), served.as_str(), "{row}");
            assert_eq!(
                capture.detail_value(row),
                served,
                "{row} is the pin's own cell and the stand-in's"
            );
        }
    }

    /// 2796 and 2827's resident leg with no seam installed, which is what every
    /// Ferroan region runs today: `UserManagementModule.GetUserName` answers
    /// `"UnknownUMM2 " + uuid` for an id its user table holds no user for
    /// (`UserManagementModule.cs` 399-404), and `estate_console.rs` answers the
    /// same text for the same reason.
    ///
    /// No capture witnesses this leg. The oracle installs an `IUserManagement`
    /// whose `GetUserName` answers a name for every uuid — `ParcelOwnerName` for
    /// the parcel's owner and `AbsentResident` for the rest — so the stand-in has
    /// no miss leg and the fixture holds no `UnknownUMM2` byte. The text is read
    /// off the pin's own line and the leg is driven through both reports.
    ///
    /// The `IPrimCounts` stand-in is installed here and the `IUserManagement` one
    /// is not. The miss leg is what this test is about, and the six counted rows
    /// 2846-2850 still have to answer the pin's own numbers for
    /// [`Self::expected_detail`] to compare all 44 rows against the capture: a
    /// console with neither seam reads the frame's tally and answers zeros, which
    /// the expected text no longer stands in for.
    #[test]
    fn the_owner_cell_answers_the_pins_miss_text_with_no_user_management_seam() {
        let capture = fixture().land_console;
        let parcel = capture.parcel();
        let console = LandConsole::new(capture.frame(), &capture.region_name)
            .with_prim_counts(Some(capture.prim_stand_in()));
        let snapshot = read_snapshot(&console).expect("the console's frame holds a map");

        let mut report = String::new();
        append_parcel_report(&console, &parcel, &snapshot, &mut report).expect("the detail builds");
        let miss = format!("UnknownUMM2 {}", capture.stand_ins.parcel_owner);
        assert_eq!(report, capture.expected_detail(&miss));
        assert!(report.contains(&miss), "{report}");
        assert!(
            !report.contains(&capture.stand_ins.parcel_owner_name),
            "a region with no user-management seam printed a resident name: {report}"
        );

        // The summary's sixth cell takes the same leg (2796).
        let mut summary = String::new();
        append_parcels_summary_report(&console, Some(&snapshot), &mut summary)
            .expect("the summary builds");
        assert_eq!(summary, capture.expected_summary(&miss));
    }

    /// 2791-2792 and 2822-2823's group leg, which the capture does not witness:
    /// the fixture's parcel is individually owned (`record.isGroupOwned` is false)
    /// and the oracle installs no `IGroupsModule`, so neither a group record's name
    /// nor `Unknown Group` appears in any byte it recorded. Both answers are read
    /// off the pin's own two lines — `rec is not null ? rec.GroupName :
    /// "Unknown Group"` — and driven through both reports, once with a seam that
    /// holds the record and once with none.
    #[test]
    fn a_group_owned_parcel_prints_its_group_name_or_the_pins_miss() {
        let capture = fixture().land_console;
        let mut parcel = capture.parcel();
        parcel.group_owned = true;
        // The record's own group id, nil in the fixture, which is a uuid the seam
        // below can be asked about like any other.
        parcel.group = uuid(&capture.parcel.record.group_id);
        // Both legs read the map's parcels, so the group ownership goes into the
        // map and not only into the parcel the detail builder is handed.
        let frame = capture.frame_over(parcel.clone());
        // The `Owner` row's value out of a served report, read at the capture's own
        // divider column so the key's padding is not part of the comparison.
        let owner_value = |report: &str| {
            report
                .lines()
                .map(|line| capture.split_row(line))
                .find(|(key, _)| key.trim_end() == "Owner")
                .map_or_else(
                    || panic!("the served report has no Owner row: {report}"),
                    |(_, value)| value.to_owned(),
                )
        };

        // The pin's own miss text, written down here and not read off
        // [`UNKNOWN_GROUP`]: an expected value taken from the constant the code
        // under test prints is a tautology, so changing that constant's text would
        // leave every assertion below green. The literal is
        // `ownerName = (rec is not null) ? rec.GroupName : "Unknown Group";`
        // (`LandManagementModule.cs` 2792, and again at 2823) at Pin10
        // `7dbaf74dd6`.
        const PIN_MISS: &str = "Unknown Group";

        // The miss leg: no groups module, so 2792's `else` answers its literal.
        let console = LandConsole::new(Arc::clone(&frame), &capture.region_name);
        let snapshot = read_snapshot(&console).expect("the console's frame holds a map");
        let mut report = String::new();
        append_parcel_report(&console, &parcel, &snapshot, &mut report).expect("the detail builds");
        assert_eq!(owner_value(&report), PIN_MISS, "2792's literal");
        assert!(
            !report.contains(&capture.stand_ins.parcel_owner_name),
            "a group-owned parcel printed its owner's resident name: {report}"
        );
        let mut summary = String::new();
        append_parcels_summary_report(&console, Some(&snapshot), &mut summary)
            .expect("the summary builds");
        assert!(summary.contains(PIN_MISS), "{summary}");

        // The record leg: the seam answers the record's `GroupName` and that name
        // is the cell, in both reports.
        let group = parcel.group;
        let names: NameLookup = Arc::new(move |id| (id == group).then(|| "The Group".to_owned()));
        let console = LandConsole::new(frame, &capture.region_name).with_group_names(Some(names));
        let snapshot = read_snapshot(&console).expect("the console's frame holds a map");
        let mut report = String::new();
        append_parcel_report(&console, &parcel, &snapshot, &mut report).expect("the detail builds");
        assert_eq!(owner_value(&report), "The Group", "2823's `rec.GroupName`");
        assert!(!report.contains(PIN_MISS), "{report}");
        let mut summary = String::new();
        append_parcels_summary_report(&console, Some(&snapshot), &mut summary)
            .expect("the summary builds");
        assert!(summary.contains("The Group"), "{summary}");
        assert!(!summary.contains(PIN_MISS), "{summary}");
    }

    /// FIX 1's case end to end: a `land clear` followed by both `land show` forms,
    /// served through the console's own two legs and not through a capability
    /// lookup. The pin's handler reads `m_landList` — the live dictionary — at 2755
    /// for the detail leg and 2783 for the summary's walk, so a report built from
    /// [`TerrainFrame::parcels`], the load-time map an edit never moves, prints the
    /// parcel the region started with and refuses the id the reset handed it. The
    /// load-time map is asserted to still hold the old parcel at the end, which is
    /// what makes the two reports above it witnesses of the snapshot and not of a
    /// map that happened to change under them.
    #[test]
    fn a_clear_is_followed_by_both_show_forms_reading_the_live_map() {
        let capture = fixture().land_console;
        let console = capture.console();
        let local_id = capture.parcel.record.local_id.to_string();

        // Before: both forms serve the capture's parcel.
        assert_eq!(
            show(&console, &[&local_id]),
            capture.expected_detail(&capture.stand_ins.parcel_owner_name),
            "the detail leg serves the capture before the reset"
        );
        let summary_before = show(&console, &[]);
        assert_eq!(summary_before, capture.summary.text);

        // The reset. `land clear`'s own question belongs to the console session and
        // `clear` asks it, so the reset is driven through the door the handler
        // reaches after a typed `y`.
        let cleared = read_cleared(&console).expect("the region answers the reset");
        assert!(cleared.reset, "the reset ran: {:?}", cleared.refusal);
        assert_eq!(cleared.parcels, 1, "the reset leaves one parcel");
        assert_eq!(cleared.removed.len(), 1, "the region held one parcel");

        // After: the summary's one row is a new parcel, and the detail leg finds
        // the id the reset handed out instead of refusing it.
        let summary_after = show(&console, &[]);
        assert_ne!(
            summary_after, summary_before,
            "the summary still serves the old parcel"
        );
        assert!(
            !summary_after.contains(&capture.parcel.record.name),
            "the summary still carries the old parcel's name: {summary_after}"
        );
        assert_eq!(summary_after.lines().count(), 3, "{summary_after}");

        let detail_after = show(&console, &[&cleared.local_id.to_string()]);
        assert!(
            !detail_after.starts_with("No parcel found"),
            "{detail_after}"
        );
        assert_eq!(detail_after.lines().count(), 44, "{detail_after}");
        assert!(
            !detail_after.contains(&capture.parcel.record.name),
            "the detail leg still serves the old parcel: {detail_after}"
        );
        // 2759's not-found line is still the answer for an id the live map holds no
        // parcel for, so the leg is a lookup and not a first row.
        assert_eq!(show(&console, &["99"]), "No parcel found with local ID 99");

        // The load-time map never moved, which is the fact that made the old read
        // wrong: it still holds the parcel the region started with.
        let stale = console
            .frame
            .parcels()
            .expect("the frame still holds the load-time map");
        assert_eq!(stale.parcels().len(), 1);
        assert_eq!(
            stale.parcels()[0].name,
            capture.parcel.record.name,
            "the load-time map is the region as it started"
        );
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
