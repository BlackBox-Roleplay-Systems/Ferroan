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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleLandStatRequest 1927-2092: the four replies at 1936, 1946, 1983
//     and 2091, the engine merge 1950-1977, the filter reformat 1990-2008, the
//     ordered walk with its two skips and the parcel flag 2011-2042, the three
//     filter branches 2048-2065, the row build 2067-2082 and the 100-row cap
//     2084-2088) at OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendLandStatReply 3611-3688, the key order of the element) at
//     OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   Source/OpenSim.Framework/LandStatReportItem.cs (the row's thirteen fields
//     35-47) at OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//     (GetUserName 399-404 and its miss text 403) at
//     OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The land-stat report's script section (Q742, P5.21): the report the pin's
//! `EstateManagementModule.HandleLandStatRequest` builds for `reportType` 0, the
//! element it enqueues, and the deferral its `OwnerName` column needs.
//!
//! The pin's handler is
//! `Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs`
//! 1927-2092 at Pin10 `7dbaf74dd6`, its reply is
//! `LLClientView.SendLandStatReply`
//! (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 3611-3688),
//! and its two inbound arms are `LLClientView.cs` 11000-11004 (the
//! `LandStatRequest` packet) and 11229-11234 (the `scripts` and `colliders`
//! `EstateOwnerMessage` cases). `reportType` 1 — the top-colliders report — is
//! Q742a's and is not here; [`land_stat_plan`] answers nothing for it.
//!
//! # The two named rules
//!
//! [`SCORE_UNIT_RULE`] is the report's `Score` against the object-detail codes'
//! script time. The report's `Score` is the engine's own figure in
//! **milliseconds**, written undivided: `HandleLandStatRequest` passes
//! `entry.time` straight to `LandStatReportItem.Score` (2072), and the figure
//! the engine answers is already milliseconds — `PhloxEngine.GetTopObjectStats`
//! casts `st.ExecMs` (`Source/Phlox.ScriptEngine/PhloxEngine.cs` 2304) and
//! `XMREngine.GetTopObjectStats` casts `instance.m_CPUTime`, whose own doc calls
//! it "a representative execution time in milliseconds of all scripts in the
//! link set" (`Source/OpenSim.Region.ScriptEngine.YEngine/XMREngine.cs` 2076,
//! 2102-2107). The object-detail codes read the *same* held session in
//! **seconds**, because `LSLSystemAPI`'s `ScriptTotal` divides the group's sum by
//! 1000.0f (`LSLSystemAPI.cs` 11402). [`ferroan_scripting::ObjectScriptStats`]
//! carries the first and [`ferroan_scripting::ScriptTotals`] the second, so a
//! comparison between two servers' `Score` columns is one quantity in two units
//! and no arithmetic on either side makes them equal.
//!
//! [`ROW_ORDER_RULE`] is the order the rows are written in: descending `Score`,
//! stable. `OrderByDescending(e => e.time)` at 2011 is LINQ-to-Objects, which
//! sorts stably, so two roots carrying an equal figure keep the order the
//! engine's dictionary enumerated them in — and that order is the engine's own
//! and not the region's, which is why two servers can report the same figures in
//! a different order.
//!
//! # The admission filter is per script
//!
//! The report's two bounds — `0.001f` and `1024`, passed at 1956 — are applied
//! by the engine **per script** and not per root (`PhloxEngine.cs` 2309 sits
//! inside the per-instance loop and outside the merge at 2311-2325), so a script
//! that fails both is in neither figure and a root whose scripts all fail it
//! produces no entry at all.
//! [`ferroan_scripting::SharedRuntime::object_script_stats`] carries that, and
//! the row-level skip at 2034 and 2037 — `entry.time < 0.001 && entry.memory <
//! 1024`, with the url count as a third conjunct — is therefore unreachable on a
//! region with one engine: an entry exists only if some script passed
//! `time > 0.001 || memory > 1024`, and the sum keeps whichever half passed. It
//! is ported anyway, because the pin's code has it and a second engine would
//! change what the merge can produce.
//!
//! # The three empty replies, and which type each carries
//!
//! The handler sends up to two replies, and the `reportType` it writes is not
//! the same in all three places:
//!
//! - 1935-1936, an unknown report type: an empty reply carrying **that type**,
//!   and then the handler **goes on** — there is no `return` — so the script
//!   report follows it. This is the outcome TB236 records and the double send
//!   the TASKS.md row names.
//! - 1944-1948, no script module answers: an empty reply carrying the request's
//!   own type, and a `return`.
//! - 1981-1986, the merged figures are empty: an empty reply carrying the
//!   **literal 0**, and a `return`.
//!
//! The last two are not the same constant, so a report type of 2 over a region
//! whose engine holds nothing answers `2` and then `0`. [`LandStatPlan`] carries
//! the sends in the order the pin makes them, so the difference is in the data
//! and not in a branch the caller has to know.
//!
//! # The walk runs in two halves, and the name is why
//!
//! `UserManager.GetUserName(so.OwnerID)` (2044) is synchronous on the pin and
//! backed by `m_userCacheByID` with an account-service and a grid-user leg behind
//! it (`Source/OpenSim.Region.CoreModules/Framework/UserManagement/
//! UserManagementModule.cs` 399-404, 990-1077). Neither leg may run on
//! Ferroan's frame thread (D39), and the pin reads it **inside** the walk at
//! 2040 — after the two row skips and the parcel flag at 2018-2042 and before
//! the three filter branches and the 100-row cap at 2048-2088. So the walk
//! splits at that point: [`land_stat_plan`] runs the ordered figures, the merge,
//! the part test, the skips and the parcel flag, and [`finish_send`] runs the
//! filters, the cap and the rows once the region's answer has landed.
//!
//! The split resolves a name for a root the pin would not have resolved — the
//! pin stops looking at 100 reported rows and Ferroan asks for every surviving
//! root's owner — and that is unobservable: a name lookup spends a request and
//! moves no byte of the reply. What the split does **not** move is the cap,
//! because the filters run before it on both sides.
//!
//! The names arrive as a [`LandStatNames`] map and this module does not say where
//! they come from, because the pin's `UserManager` is not a frame input either:
//! the reach is the region's, and a reply carrying rows has to leave the frame
//! for it on a queue of its own — the reason
//! `docs/limits/region.owner-name-jobs.md` gives for Q368's queue is that a
//! second producer on a shared queue stales that row's recorded arithmetic.
//! [docs/found/Q742.md](../../../docs/found/Q742.md) records what is wired and
//! what is not. A send with no rows needs no name, and
//! [`LandStatPlan::needs_names`] is the rule that says so: the pin's three empty
//! replies carry `new LandStatReportItem[0]` and never reach 2044.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use ferroan_llsd::Llsd;
use ferroan_scripting::ObjectScriptStats;
use uuid::Uuid;

/// The report's execution-time floor, `0.001f` at
/// `EstateManagementModule.cs` 1956: a millisecond figure against a
/// millisecond reading, so one microsecond and not one millisecond.
pub const REPORT_TIME_FLOOR_MS: f32 = 0.001;

/// The report's memory floor, `1024` at `EstateManagementModule.cs` 1956, in
/// bytes.
pub const REPORT_MEMORY_FLOOR_BYTES: i32 = 1024;

/// The report's row cap: `if (items >= 100) break` at 2087, tested after the
/// add, so a report holds at most 100 rows however many roots the engine answers
/// for.
pub const REPORT_ROWS: usize = 100;

/// [`ROW_ORDER_RULE`], named so a comparison between two servers' reports
/// carries it and so the rule is one string and not two docs that can drift.
pub const ROW_ORDER_RULE: &str = "descending Score, stable";

/// [`SCORE_UNIT_RULE`], named for the same reason.
pub const SCORE_UNIT_RULE: &str = "Score is milliseconds; ScriptTotal is seconds";

/// The report's request, as the two inbound arms carry it: `parcelID`,
/// `reportType`, `requestFlags` and `filter`
/// (`LLClientView.cs` 11000-11004 and 11229-11234).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandStatRequest {
    /// `RequestData.ParcelLocalID`, which the parcel flag at 2037 tests against.
    /// Both `EstateOwnerMessage` cases pass `0`.
    pub parcel_id: i32,
    /// `RequestData.ReportType`: 0 is the script report, 1 the colliders report
    /// (Q742a's) and anything else the empty reply at 1935.
    pub report_type: u32,
    /// `RequestData.RequestFlags`, the bit field 1991-2065 reads.
    pub request_flags: u32,
    /// `RequestData.Filter`, the text the three filter branches match against.
    pub filter: String,
}

/// One root the report can name, as the pin reads it off `SceneObjectPart` and
/// `SceneObjectGroup` inside the walk at 2015-2089.
///
/// Everything the row needs except [`LandStatRow::owner_name`], which the
/// region's answer supplies, and except the two engine figures, which
/// [`LandStatCandidate`] carries under this root's local id.
#[derive(Clone, Debug, PartialEq)]
pub struct LandStatRoot {
    /// The group's root local id, `so.LocalId` (2074) and the key the engine's
    /// figures are merged under.
    pub local_id: u32,
    /// `so.UUID`, the row's `TaskID`.
    pub task_id: Uuid,
    /// `so.Name`, the row's `TaskName` and the task-filter's text.
    pub task_name: String,
    /// `so.OwnerID`, the name lookup's key and the row's `OwnerID`.
    pub owner_id: Uuid,
    /// `so.AbsolutePosition`, the row's three location fields and the parcel
    /// lookup's key.
    pub position: [f32; 3],
    /// `Utils.DateTimeToUnixTime(sop.Rezzed)` (2080), the row's `TimeStamp`.
    pub rezzed_unix: u32,
    /// `land.LandData.LocalID`, which the parcel flag at 2041 tests. The pin
    /// reads it off `Scene.LandChannel.GetLandObject(so.AbsolutePosition)`
    /// (2040) and dereferences it at 2041 **before** the null test at 2046, so a
    /// null land faults the request; Ferroan answers the parcel flag's skip and
    /// [`LandStatRow::parcel_name`]'s `"unknown"` for a position the parcel map
    /// holds no land for, and the divergence is recorded in
    /// [docs/found/Q742.md](../../../docs/found/Q742.md).
    pub parcel_id: i32,
    /// `land.LandData.Name`, the row's `ParcelName` and the parcel-filter's
    /// text, or `"unknown"` at 2046.
    pub parcel_name: String,
    /// `urlModule.GetUrlCount(sop.UUID)` (2029), the row's `PublicURLs`. Zero
    /// where the region holds no url module, which is the pin's null branch at
    /// 2027 and 2037.
    pub urls: i32,
}

/// One root that survived the walk's skips and carries its engine figures: the
/// pin's `entry` beside the `so` it resolved, at the point 2044 reads the name.
#[derive(Clone, Debug, PartialEq)]
pub struct LandStatCandidate {
    /// The root the figures are about.
    pub root: LandStatRoot,
    /// `entry.time`, in milliseconds, under [`SCORE_UNIT_RULE`].
    pub score: f32,
    /// `entry.memory`, in bytes.
    pub bytes: i32,
}

/// One `SendLandStatReply` the pin's handler makes, in the order it makes them,
/// with its rows built.
///
/// `rows` is empty for the three empty replies at 1936, 1946 and 1983, and
/// `report_type` is the request's own type for the first two and the literal 0
/// for the third and for the report itself at 2091.
#[derive(Clone, Debug, PartialEq)]
pub struct LandStatSend {
    /// The `reportType` argument, which the element writes as `ReportType`.
    pub report_type: u32,
    /// The `requestFlags` argument, echoed unchanged.
    pub request_flags: u32,
    /// The rows, which the element writes as `ReportData` and `DataExtended` and
    /// counts into `TotalObjectCount`.
    pub rows: Vec<LandStatRow>,
}

/// One planned send: the same three fields with the rows still to be built.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedSend {
    /// The `reportType` argument.
    pub report_type: u32,
    /// The `requestFlags` argument.
    pub request_flags: u32,
    /// The roots that survived 2018-2042, in the order the walk reached them,
    /// each with its figures. Empty for the three empty replies, which carry no
    /// rows and need no name.
    pub candidates: Vec<LandStatCandidate>,
}

impl PlannedSend {
    /// Whether this send carries candidates, and so whether it needs an owner
    /// name and leaves the frame.
    pub fn needs_names(&self) -> bool {
        !self.candidates.is_empty()
    }
}

/// One row of the report, as `LandStatReportItem`
/// (`Source/OpenSim.Framework/LandStatReportItem.cs`) carries it.
#[derive(Clone, Debug, PartialEq)]
pub struct LandStatRow {
    /// `LocationX`, `LocationY` and `LocationZ` — `so.AbsolutePosition`.
    pub location: [f32; 3],
    /// `OwnerName` — `UserManager.GetUserName(so.OwnerID)`'s text, which
    /// [`finish_send`] fills from the region's answer.
    pub owner_name: String,
    /// `Score` — `entry.time`, in milliseconds, under [`SCORE_UNIT_RULE`].
    pub score: f32,
    /// `TaskID` — `so.UUID`.
    pub task_id: Uuid,
    /// `TaskLocalID` — `so.LocalId`.
    pub task_local_id: u32,
    /// `TaskName` — `so.Name`.
    pub task_name: String,
    /// `OwnerID` — `so.OwnerID`.
    pub owner_id: Uuid,
    /// `ParcelName` — `land.LandData.Name` or `"unknown"`.
    pub parcel_name: String,
    /// `Urls` — the url count.
    pub urls: i32,
    /// `Bytes` — `entry.memory`, in bytes.
    pub bytes: i32,
    /// `Time` — `Utils.DateTimeToUnixTime(sop.Rezzed)`.
    pub time: u32,
}

/// The names the region answered, keyed by owner id, and the miss text for an
/// owner whose `GetUser` answered false.
pub type LandStatNames = HashMap<Uuid, Option<(String, String)>>;

/// The plan for one request: the sends the pin's handler makes, in order, with
/// the rows still to be built.
#[derive(Clone, Debug, PartialEq)]
pub struct LandStatPlan {
    /// The sends, in the order the handler makes them.
    pub sends: Vec<PlannedSend>,
    /// The distinct owner ids the sends' candidates carry, which is every
    /// lookup the region has to run. Sorted, so the worker's answer order does
    /// not depend on a hash iteration and the frame's fill is the only order.
    pub owners: Vec<Uuid>,
}

impl LandStatPlan {
    /// Whether any send in the plan carries a candidate, and so whether the plan
    /// leaves the frame for the region's answer at all.
    pub fn needs_names(&self) -> bool {
        self.sends.iter().any(PlannedSend::needs_names)
    }
}

/// The pin's handler, 1927-2042: the report type's three branches, the merge
/// over the engine's figures, the ordered walk's part test, the two row skips
/// and the parcel flag.
///
/// `script_engine` is the pin's `scriptModules == null || Length == 0` at 1944 —
/// Ferroan's one engine is the region's script runtime, and a region started
/// without one has no engine to ask. `roots` is every root the frame holds a
/// live record for; a figure whose root is not among them is the pin's
/// `sop == null` at 2019.
pub fn land_stat_plan(
    request: &LandStatRequest,
    roots: &[LandStatRoot],
    stats: &[ObjectScriptStats],
    script_engine: bool,
) -> LandStatPlan {
    // 1929-1933: the colliders report is another row's, and the pin's handler
    // returns here. Ferroan sends nothing for it until Q742a lands, which is a
    // divergence recorded rather than a silent zero.
    if request.report_type == 1 {
        return LandStatPlan {
            sends: Vec::new(),
            owners: Vec::new(),
        };
    }

    let mut sends = Vec::new();
    // 1935-1936: an unknown type answers an empty reply carrying **its own**
    // type, and the handler goes on — there is no `return` — so whatever the
    // script section produces follows it.
    if request.report_type != 0 {
        sends.push(PlannedSend {
            report_type: request.report_type,
            request_flags: request.request_flags,
            candidates: Vec::new(),
        });
    }

    // 1944-1948: with no script module answering, an empty reply carrying the
    // request's own type and a return.
    if !script_engine {
        sends.push(PlannedSend {
            report_type: request.report_type,
            request_flags: request.request_flags,
            candidates: Vec::new(),
        });
        return LandStatPlan {
            sends,
            owners: Vec::new(),
        };
    }

    // 1950-1977: the merge over every registered engine. Ferroan runs one, so
    // the accumulation never runs twice on one root; the loop is kept because
    // the TASKS.md row reads "merged across engines" as this row's code taking
    // the pin's loop over one module's stats.
    let merged = merge_engine_stats(stats);
    if merged.is_empty() {
        // 1981-1986: an empty merged figure answers an empty reply carrying the
        // literal 0 — not the request's type, which is the difference from 1946.
        sends.push(PlannedSend {
            report_type: 0,
            request_flags: request.request_flags,
            candidates: Vec::new(),
        });
        return LandStatPlan {
            sends,
            owners: Vec::new(),
        };
    }

    sends.push(PlannedSend {
        report_type: 0,
        request_flags: request.request_flags,
        candidates: walk(request, roots, &merged),
    });

    let mut owners: Vec<Uuid> = sends
        .iter()
        .flat_map(|send| {
            send.candidates
                .iter()
                .map(|candidate| candidate.root.owner_id)
        })
        .collect();
    owners.sort();
    owners.dedup();
    LandStatPlan { sends, owners }
}

/// The pin's merge loop (1950-1977) over the one engine's figures.
///
/// The dictionary is keyed by the root local id and the accumulation is
/// `acc.time += d.time` and `acc.memory += d.memory` (1964-1965), so two entries
/// under one key add and one entry is copied. [`ObjectScriptStats`] already
/// answers one entry per root, so the accumulation never runs twice on a Ferroan
/// region; it is kept because a second engine is what the loop exists for.
///
/// The answer keeps the order its `stats` arrived in and not a hash order.
/// The pin's `mergedData.Values` enumerates a `Dictionary<uint, _>` whose order
/// .NET does not promise but which, built by successive inserts with no removal,
/// runs in insertion order — and [`ROW_ORDER_RULE`] sorts stably, so that order
/// is what breaks a tie between two roots carrying an equal figure. A hash order
/// here would make the tie-break arbitrary and the report's rows unordered
/// between two runs of one region. A vector of the merged figures and a map from
/// a root to its place in that vector carry the order by construction, so no
/// second lookup and no side vector can disagree with it.
///
/// **Where Ferroan's order differs from the pin's.** The pin's dictionary is
/// filled from `SnapshotScriptStats` (`PhloxExecutionScheduler.cs` 992-1010),
/// which enumerates `m_AllScripts.Values` under `m_AllScriptsLock` — a
/// `Dictionary<UUID, Interpreter>` in the order the scripts were first admitted —
/// so the pin breaks a tie by the engine's admission order. This crate's
/// [`ObjectScriptStats`] comes from `object_script_stats`, which answers in the
/// order of the caller's `roots`, so Ferroan breaks the same tie by whatever
/// order the region handed the roots in. Two roots carrying an equal figure can
/// therefore come out in a different order on the two sides, and past the 100-row
/// cap at 2084-2088 a different set can be cut. Choosing the order belongs to the
/// wiring part, which no row holds yet; what this carries is the divergence said
/// out loud rather than an agreement the two sides do not have.
fn merge_engine_stats(stats: &[ObjectScriptStats]) -> Vec<(u32, f32, i32)> {
    let mut merged: Vec<(u32, f32, i32)> = Vec::new();
    let mut placed: HashMap<u32, usize> = HashMap::new();
    for stat in stats {
        match placed.entry(stat.local_id) {
            // 1962-1966: an entry the dictionary already holds is added to.
            Entry::Occupied(found) => {
                let cell = &mut merged[*found.get()];
                cell.1 += stat.time_ms;
                // The pin's `acc.memory += d.memory` is an unchecked C# `int`
                // accumulation, so it wraps past `i32::MAX` instead of trapping.
                cell.2 = cell.2.wrapping_add(stat.memory);
            }
            // 1967-1975: a first entry is **copied**, not added to a zero, which
            // is where a negative zero or a NaN figure would tell the two apart.
            Entry::Vacant(slot) => {
                slot.insert(merged.len());
                merged.push((stat.local_id, stat.time_ms, stat.memory));
            }
        }
    }
    merged
}

/// The ordered walk's first half, 2011-2042: the figures in descending time, the
/// part test, the two row skips and the parcel flag.
fn walk(
    request: &LandStatRequest,
    roots: &[LandStatRoot],
    merged: &[(u32, f32, i32)],
) -> Vec<LandStatCandidate> {
    // A lookup, so a figure whose root the scene no longer holds is skipped at
    // 2019 without walking the roots per figure. Duplicate local ids cannot
    // occur: the stored scene keys parts by local id.
    let by_id: HashMap<u32, &LandStatRoot> =
        roots.iter().map(|root| (root.local_id, root)).collect();

    // 2011, under [`ROW_ORDER_RULE`].
    let mut ordered = merged.to_vec();
    ordered.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut candidates = Vec::new();
    for (local_id, time, memory) in ordered {
        // 2017-2020: the object may have been deleted since the data was read.
        let Some(root) = by_id.get(&local_id).copied() else {
            continue;
        };
        // 2023: `so == null || so.IsDeleted || so.inTransit` has no Ferroan
        // counterpart — the stored scene holds no deleted group and the frame
        // offers no root it does not hold a live record for — so the walk
        // reaches here with a live root or not at all.
        let urls = root.urls;
        // 2027-2038: the row-level skip. Unreachable on one engine for the
        // reason this module's doc gives, and ported because the pin's code has
        // it and the url count is a third conjunct a second engine could turn.
        if time < REPORT_TIME_FLOOR_MS && memory < REPORT_MEMORY_FLOOR_BYTES && urls == 0 {
            continue;
        }
        // 2040-2042: the parcel flag.
        if (request.request_flags & 1) != 0 && root.parcel_id != request.parcel_id {
            continue;
        }
        candidates.push(LandStatCandidate {
            root: root.clone(),
            score: time,
            bytes: memory,
        });
    }
    candidates
}

/// The walk's second half, 2044-2089: the three filter branches, the 100-row cap
/// and the rows, with [`LandStatRow::owner_name`] filled from `names`.
///
/// `names` is the region's answer for [`LandStatPlan::owners`]; an owner it does
/// not name reads as the pin's miss text, which is what `GetUserName` answers
/// when `GetUser` does (403).
pub fn finish_send(
    request: &LandStatRequest,
    planned: &PlannedSend,
    names: &LandStatNames,
) -> LandStatSend {
    let filter = reformatted_filter(request);
    let mut rows = Vec::new();
    for candidate in &planned.candidates {
        let root = &candidate.root;
        // 2044: the name, which the region answered.
        let owner_name = joined_owner_name(
            names.get(&root.owner_id).and_then(|pair| pair.as_ref()),
            root.owner_id,
        );
        // 2045-2046: the task and parcel names are the root's own.
        let task_name = root.task_name.clone();
        let parcel_name = root.parcel_name.clone();
        // 2048-2065: the three filter branches, in the pin's order — owner,
        // then task, then parcel — and none of them when the word carries no
        // filter bit, which `request_flags & 0x0e` at 1991 allows.
        if let Some(filter) = filter.as_ref() {
            let matched = if (request.request_flags & 0x0000_0002) != 0 {
                owner_name.to_lowercase().contains(filter)
            } else if (request.request_flags & 0x0000_0004) != 0 {
                task_name.to_lowercase().contains(filter)
            } else if (request.request_flags & 0x0000_0008) != 0 {
                parcel_name.to_lowercase().contains(filter)
            } else {
                true
            };
            if !matched {
                continue;
            }
        }
        rows.push(LandStatRow {
            location: root.position,
            owner_name,
            score: candidate.score,
            task_id: root.task_id,
            task_local_id: root.local_id,
            task_name,
            owner_id: root.owner_id,
            parcel_name,
            urls: root.urls,
            bytes: candidate.bytes,
            time: root.rezzed_unix,
        });
        // 2084-2088: the cap, tested after the add.
        if rows.len() >= REPORT_ROWS {
            break;
        }
    }
    LandStatSend {
        report_type: planned.report_type,
        request_flags: planned.request_flags,
        rows,
    }
}

/// The pin's filter reformat (1989-2009), or `None` where `hasfilter` stays
/// false.
///
/// Two of the pin's own behaviours are carried rather than corrected. `filter`'s
/// `Trim()` at 2006 discards its result — `string` is immutable in .NET and the
/// line assigns nothing — so a leading or trailing space survives into the
/// lowercased text the three branches match against; and `ToLower()` at 2007 runs
/// under the server's current culture, which on a shipped region is invariant.
/// The `0x02` branch's `firstname.lastname` rejoin (1995-2003) cuts at the
/// **first** `.` whenever its index is greater than zero, and appends the rest
/// after a space only when a character follows it: a filter whose dot is the
/// last character loses the dot and keeps what precedes it, and a filter whose
/// dot is first is left alone entirely by 1996's guard.
fn reformatted_filter(request: &LandStatRequest) -> Option<String> {
    // 1991: `(requestFlags & 0x0e) != 0 && !string.IsNullOrWhiteSpace(filter)`.
    // Rust's `trim` is Unicode whitespace where .NET's is `Char.IsWhiteSpace`,
    // and the two agree on every text a viewer's filter field carries.
    if (request.request_flags & 0x0e) == 0 || request.filter.trim().is_empty() {
        return None;
    }
    let mut filter = request.filter.clone();
    if (request.request_flags & 0x0000_0002) != 0 {
        // 1995-2003: the cut at the first `.` is unconditional once 1996's index
        // is greater than zero, and the space and the text after it are appended
        // only when a character follows the dot — so a dot that is the last
        // character is dropped and what precedes it is kept, which is what 2002's
        // `filter = tmp` does outside the guard at 1999.
        //
        // 1999's `indx < filter.Length - 1` asks whether any character follows
        // the dot, and .NET counts `char`s on both sides of it: `IndexOf`
        // answers a `char` index and `Length` a `char` count. A byte index read
        // against a char count answers differently once a multi-byte character
        // sits before the dot — `"aé.b"` has its dot at byte 3 of 4 characters,
        // so `3 < 3` is false and the rejoin the pin makes at 2001 would be
        // skipped — so the test is the emptiness of what follows the dot rather
        // than an index comparison, and `dot > 0` stands for 1996's `indx > 0`
        // because a byte index and a `char` index are both zero exactly when
        // the dot is first.
        if let Some(dot) = filter.find('.').filter(|&dot| dot > 0) {
            let mut rejoined = filter[..dot].to_owned();
            if !filter[dot + 1..].is_empty() {
                rejoined.push(' ');
                rejoined.push_str(&filter[dot + 1..]);
            }
            filter = rejoined;
        }
    }
    // 2006's `filter.Trim()` is discarded by the pin and is not here.
    let lowered = filter.to_lowercase();
    // 2008: `hasfilter = filter.Length > 0`.
    if lowered.is_empty() {
        None
    } else {
        Some(lowered)
    }
}

/// The owner name a resolved pair reads as: the pin's `GetUserName(uuid)` join,
/// `user.FirstName + " " + user.LastName`
/// (`UserManagementModule.cs` 399-404), and its miss text
/// `"UnknownUMM2 " + uuid.ToString()` (403) when `GetUser` answers false.
pub fn joined_owner_name(pair: Option<&(String, String)>, owner: Uuid) -> String {
    match pair {
        Some((first, last)) => format!("{first} {last}"),
        None => format!("UnknownUMM2 {owner}"),
    }
}

/// The `LandStatReply` element the pin enqueues
/// (`LLClientView.SendLandStatReply` 3639-3687 at Pin10).
///
/// `StartEvent("LandStatReply")` writes the `message` map with its `body` map
/// (`EventQueueGetHandlers.cs` 48-56), `AddArrayAndMap("RequestData", …)` writes
/// the three-word header inside an array of one map, and the two row arrays
/// follow only when `lsrpia.Length > 0` (3649). Every key keeps the order the
/// pin writes it in, which is the order [`ferroan_llsd`] preserves.
///
/// The five figures the pin types `uint` — `ReportType`, `RequestFlags`,
/// `TotalObjectCount`, `TaskLocalID` and `TimeStamp` — leave as `<binary>` over
/// four big-endian bytes, which is [`Llsd::uint`]: `SendLandStatReply`'s own
/// parameter types (3611) and `LandStatReportItem`'s `TaskLocalID` and `Time`,
/// over `AddElem(string, uint)` (`LLSDxmlEncode.cs` 535-538 and `uintToByteArray`
/// 961-969). `PublicURLs` is the one figure typed `int` (3677) and stays an
/// integer, `<integer />` at zero. A word above `i32::MAX` leaves unchanged and
/// not saturated, because that is what the pin does with the viewer's own
/// `RequestFlags`.
///
/// The element carries the rows' names, so it is built **after** the region's
/// answer lands.
///
/// # The form it has to leave in
///
/// The element reaches the viewer's queue through [`ferroan_llsd::to_xml_builder`]
/// and has to: the builder family is the one whose empty rules the pin's encoder
/// writes, so the zero `Urls` is `<integer />`, a nil task id is `<uuid />` and an
/// empty owner name is `<string />`. The other serializers write the paired open
/// element for each of the three, which is a byte difference a viewer reads, and
/// `fixtures/land-stat/events.txt` records the builder side.
///
/// The bytes are recorded and not argued for. That file holds what the encoder
/// behind `SendLandStatReply` writes for six row shapes — an empty reply, a
/// fractional position and score, a row of zeros and nils and empty names, a word
/// above `i32::MAX`, a byte count past 2^24 with `Urls` at `int.MaxValue`, and
/// the two figures Q754 measured against the pin's tie rule — and
/// `the_event_is_the_bytes_the_pin_enqueued` requires this element to be them.
/// Five of the six carry report type 0 or 2 and are answers
/// `HandleLandStatRequest` makes for the script report; the sixth carries type 1,
/// which 1929-1933 delegates to `LandCollidersStatRequest` and which this module
/// does not port, and it stands for the builder family's four empty rules.
/// `tools/land-stat-oracle` records them from the assembly the pin's
/// `Directory.Build.props` 32 binds, so the comparison is against the encoder's own
/// code and not against a Ferroan round trip. The walk is not in the recording and
/// is not claimed to be: the order rule, the cap, the two skips, the parcel flag
/// and the three filter branches are proved against 1927-2092.
pub fn land_stat_event(send: &LandStatSend) -> Llsd {
    let mut body = Llsd::new_map();
    // 3643-3647: `AddArrayAndMap("RequestData", sb)`, three `AddElem`s, then
    // `AddEndMapAndArray`. The two calls are one array and one map: the first
    // opens both (`LLSDxmlEncode.cs` 440-445) and the second closes both
    // (113-116), so the header leaves as an array holding one map and a viewer
    // reads it as `RequestData[0]`, the shape the pin sends.
    // `TotalObjectCount` is `(uint)lsrpia.Length` (3646), the row count and not
    // the `resultCount` parameter (3611).
    let mut request_data = Llsd::new_map();
    request_data.insert("ReportType", Llsd::uint(send.report_type));
    request_data.insert("RequestFlags", Llsd::uint(send.request_flags));
    request_data.insert("TotalObjectCount", Llsd::uint(send.rows.len() as u32));
    body.insert("RequestData", Llsd::Array(vec![request_data]));

    // 3649-3684: both arrays, and only when there is at least one row.
    if !send.rows.is_empty() {
        let mut report_data = Vec::with_capacity(send.rows.len());
        let mut data_extended = Vec::with_capacity(send.rows.len());
        for row in &send.rows {
            // 3656-3664: `LocationX`, `LocationY`, `LocationZ`, `OwnerName`,
            // `Score`, `TaskID`, `TaskLocalID`, `TaskName`, in that order.
            let mut item = Llsd::new_map();
            item.insert("LocationX", single(row.location[0]));
            item.insert("LocationY", single(row.location[1]));
            item.insert("LocationZ", single(row.location[2]));
            item.insert("OwnerName", Llsd::String(row.owner_name.clone()));
            item.insert("Score", single(row.score));
            item.insert("TaskID", Llsd::Uuid(row.task_id));
            item.insert("TaskLocalID", Llsd::uint(row.task_local_id));
            item.insert("TaskName", Llsd::String(row.task_name.clone()));
            report_data.push(item);

            // 3669-3680: `MonoScore`, `OwnerID`, `ParcelName`, `PublicURLs`,
            // `Size`, `TimeStamp`. `MonoScore` is the literal `0.0f` (3674) —
            // Ferroan runs no Mono engine — and `Size` is `(float)item.Bytes`
            // (3678), a byte count read as a float, so the cast's own rounding is
            // part of the element and `16777217` leaves as `16777216`.
            let mut extended = Llsd::new_map();
            extended.insert("MonoScore", single(0.0));
            extended.insert("OwnerID", Llsd::Uuid(row.owner_id));
            extended.insert("ParcelName", Llsd::String(row.parcel_name.clone()));
            extended.insert("PublicURLs", Llsd::Integer(row.urls));
            extended.insert("Size", single(row.bytes as f32));
            extended.insert("TimeStamp", Llsd::uint(row.time));
            data_extended.push(extended);
        }
        body.insert("ReportData", Llsd::Array(report_data));
        body.insert("DataExtended", Llsd::Array(data_extended));
    }

    // 3641 and 3686: `StartEvent`'s two maps and `EndEventToBytes`'s two closes,
    // which the `Llsd` tree already carries as `message` beside `body`.
    let mut event = Llsd::new_map();
    event.insert("message", "LandStatReply");
    event.insert("body", body);
    event
}

/// One row's `float` as the `Llsd` real the pin's `AddElem(string, float)`
/// writes.
///
/// The overload writes `Single.ToString(CultureInfo.InvariantCulture)`
/// (`LLSDxmlEncode.cs` 545-559), which is the single's own digits: `0.1f` is
/// `<real>0.1</real>` and not the `0.10000000149011612` a widened `f64` prints,
/// and `128.3f` is `<real>128.3</real>` and not `<real>128.3000030517578</real>`.
/// [`Llsd::Real`] holds an `f64` and `ferroan_llsd`'s writer prints that double's
/// digits, so the single's text has to come back through the double nearest it —
/// the round trip Q754 took for the group invitation's position,
/// `crates/ferroan-region/src/group_chat.rs`'s `position_component` — and the
/// spelling is the one the parcel writer already carries,
/// `crate::parcels::format_single`.
///
/// The overload's own zero branch is applied first and catches `-0f`, whose text
/// keeps the sign while its bytes do not: `<real>0</real>`.
///
/// Every float the element carries goes through here, the literal `0.0f` of
/// `MonoScore` included, so one path moves all six if the writer's rules change.
///
/// The round trip is digit-exact for every finite value whose exponent the single
/// keeps in fixed notation, because the spelling never carries more than nine
/// significant digits and a double's rounding interval at one magnitude is
/// narrower than the gap between two decimals of nine digits or fewer. Three
/// shapes it does not carry, each measured at Q754 and none of them a digit loss:
/// a value at or above 1e9 keeps the pin's digits and loses its scientific
/// notation, a value the pin writes in scientific loses the case of its `E`
/// marker, and a non-finite value writes `ferroan_llsd`'s infinity byte 0x1E
/// where the pin writes the ASCII word. The first two are reachable here from
/// `Score` at 1e9 milliseconds and from `Size` at 1e9 bytes, and the third from a
/// position the object's own transform carries, so this element stands on the
/// same deferral as the invitation: `docs/decisions/
/// D-Q754-the-queued-real-infinity-diverges.md` records what the pin answers and
/// what closing it would move, and the byte rule is `ferroan-llsd`'s.
fn single(value: f32) -> Llsd {
    if value == 0.0 {
        return Llsd::Real(0.0);
    }
    // Every text `format_single` writes — a decimal, a scientific form, `NaN`,
    // `Infinity` or `-Infinity` — `f64::from_str` reads, so the fallback is
    // unreachable; that was checked against the toolchain at Q754 rather than
    // assumed. It stays a fallback and not an `unwrap` because the value came off
    // the wire, and what it falls back to is the widening this element used
    // before the round trip.
    let text = crate::parcels::format_single(value);
    Llsd::Real(text.parse::<f64>().unwrap_or(f64::from(value)))
}

#[cfg(test)]
mod tests;
