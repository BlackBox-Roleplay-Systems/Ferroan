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
//   Source/OpenSim.Region.Framework/Scenes/SimStatsReporter.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's stats reporter.
//!
//! `SimStatsReporter` keeps the frame sums under `m_statsFrameLock` and
//! closes an interval on its own `System.Timers.Timer` every three seconds
//! (`SimStatsReporter.cs` 185–193), not on a frame. [`StatsShared`] is that
//! lock. The frame adds one frame to it per tick (`AddFrameStats`) and
//! refreshes the scene part: the root and child agent counts, the part
//! count, the physical part count, the region words and the root viewers.
//! Each avatar update send adds its recipients (`AddAgentUpdates`), and the
//! report scales that interval count by `updateTimeFactor` and resets it
//! (`SimStatsReporter.cs` 371, 448). [`Reporter`] is the timer.
//! It runs on its own thread, so a stalled frame still gets its report,
//! with no frames and FPS zero, as Pin9's does (`SimStatsReporter.cs`
//! 307–325). Frame time and report time are kept apart: `invFrameElapsed`
//! is the span between the last frames of two reports, and
//! `updateTimeFactor` is the span between two reports (274–279).
//!
//! The report reads the scene part the last frame left. Pin9 reads the
//! scene graph's counters at report time, and those also change only when
//! the scene changes them.
//!
//! The reporter alone sets the FPS `llGetRegionFPS` reads (`lastReportedSimFPS`,
//! `SimStatsReporter.cs` 340–341). The frame hands the script thread only
//! its dilation, so a frame that ran before a report cannot restore an
//! older FPS after it.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ferroan_physics::{StatsInputs, StatsReport, accumulate_frame, report_stats};
use ferroan_scripting::{
    RegionInputs, RegionReport, ScriptThread, ScriptWire, VIEWER_STAT_IDS, reported_viewer_stats,
    sim_stats_message,
};

use crate::avatars::AvatarPacket;
use crate::terse::ViewerFeed;

/// `StatsIndex.ArraySize` (`SimStats.cs` 160 at Pin10 `7dbaf74dd6`): the
/// length of the array a beat on an active scene republishes and
/// `osGetRegionStats` copies whole (`LSLSystemAPI.cs` 11796-11803, Q545).
/// The untouched field is the shorter `ViewerArraySize` (41) zero array
/// (`SimStatsReporter.cs` 123), which is what [`StatsShared::last_reported`]
/// holds `None` for.
pub(crate) const SIM_STATS_ARRAY_LEN: usize = 48;

/// `StatsIndex.FrameDilation2` (`SimStats.cs` 153): internal slot 42, the
/// interval dilation rounded to 1 decimal place and 0.1 for NaN
/// (`SimStatsReporter.cs` 396), which the beat writes and Ferroan fills from
/// [`StatsReport::frame_dilation_2`].
pub(crate) const INTERNAL_SLOT_FRAME_DILATION_2: usize = 42;

/// `StatsIndex.NPCs` (`SimStats.cs` 158, `STATS_SCRIPT_NPCS` at
/// `LSL_Constants.cs` 900): internal slot 47, `SceneGraph.GetRootNPCCount`
/// (`SimStatsReporter.cs` 401), which the beat writes and Ferroan fills from
/// [`LiveScene::npcs`]. A script indexing `STATS_SCRIPT_NPCS` reads past a
/// 41-element list, which is why the beat's array is `SIM_STATS_ARRAY_LEN`
/// long (Q545).
pub(crate) const INTERNAL_SLOT_NPCS: usize = 47;

/// `SimStatsReporter`'s default `m_statsUpdatesEveryMS` (`SimStatsReporter.cs`
/// 96 at Pin10 `7dbaf74dd6`, as the test beside it cites). The pin has no
/// caller of `SetUpdateMS`, so the interval stays three seconds.
pub(crate) const STATS_INTERVAL: Duration = Duration::from_secs(3);

/// The region words and counts one report reads, as the last frame left them.
#[derive(Clone, Default)]
pub(crate) struct LiveScene {
    /// `RegionInfo.RegionLocX`, in region units.
    pub region_x: u32,
    /// `RegionInfo.RegionLocY`, in region units.
    pub region_y: u32,
    /// `IEstateModule.GetRegionFlags`.
    pub region_flags: u32,
    /// `RegionInfo.ObjectCapacity`.
    pub object_capacity: u32,
    /// `GetRootAgentCount`.
    pub root_agents: i32,
    /// `GetChildAgentCount`.
    pub child_agents: i32,
    /// `SceneGraph.GetRootNPCCount`: the NPCs the scene holds. The pin's
    /// managed `NPCs` stat reads this (`MonitorModule.cs` 408 at Pin10
    /// `7dbaf74dd6`), which counts the root presences flagged as NPCs
    /// (`SceneGraph.cs` 845–853). The NPC cap does not read it: that compares
    /// `Scene.GetRootNPCCount`, which at this pin returns the root-agent count
    /// (`Scene.cs` 5708–5711, [TB308](../../../docs/TRANQUILLITY_BUGS.md)),
    /// and Ferroan's cap takes the caller's count as `npc::NpcModule::cap_allows`
    /// documents (Q628).
    pub npcs: i32,
    /// `GetTotalObjectsCount`: every part in the scene.
    pub total_prims: i32,
    /// `GetActiveObjectsCount`: the parts with a physical actor.
    pub active_prims: i32,
    /// `ForEachRootClient` in `Scene.SendSimStatsPackets`: the open root
    /// viewers' feeds.
    pub feeds: Vec<Arc<ViewerFeed>>,
}

/// The figures the region's monitor page, its managed stats and
/// `monitor report` publish (P5.79, Q700).
///
/// Two sources, as the pin has them. `viewer_stats` is
/// `Scene.StatsReporter.LastReportedSimStats`, the array the reporter replaces
/// every three seconds (`SimStatsReporter.cs` 96, 123, 258 and 403 at Pin10
/// `7dbaf74dd6`), the script fields written into it before the packet goes
/// out; it is the same array `SendSimStats` reads, so a monitor and the
/// viewer stat beside it cannot drift. The counts are the scene graph's, read
/// as the last frame left them: `GetRootAgentCount`, `GetChildAgentCount`,
/// `GetRootNPCCount`, `GetTotalObjectsCount` and `GetActiveObjectsCount`.
///
/// Before the first report every slot is 0, which is what the pin's initial
/// array holds (`SimStatsReporter.cs` 123) and what a monitor published
/// before the first heartbeat published.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatsSnapshot {
    /// The reporter's 41 viewer slots, the script fields included.
    pub viewer_stats: [f32; VIEWER_STAT_IDS.len()],
    /// `SceneGraph.GetRootAgentCount`.
    pub root_agents: i32,
    /// `SceneGraph.GetChildAgentCount`.
    pub child_agents: i32,
    /// `SceneGraph.GetRootNPCCount`.
    pub npcs: i32,
    /// `SceneGraph.GetTotalObjectsCount`.
    pub total_prims: i32,
    /// `SceneGraph.GetActiveObjectsCount`.
    pub active_prims: i32,
}

impl Default for StatsSnapshot {
    /// What a region with no scene publishes: the pin's initial zero array and
    /// an empty scene graph.
    fn default() -> Self {
        Self {
            viewer_stats: [0.0; VIEWER_STAT_IDS.len()],
            root_agents: 0,
            child_agents: 0,
            npcs: 0,
            total_prims: 0,
            active_prims: 0,
        }
    }
}

impl StatsSnapshot {
    /// One viewer slot by its `StatsIndex` position (`SimStats.cs` 104–161 at
    /// Pin10 `7dbaf74dd6`).
    ///
    /// Every slot the monitors and the managed stats read is below
    /// `StatsIndex.ViewerArraySize` (41), the array's length here, so the
    /// index is in range for every name the region publishes. A slot past the
    /// end reads 0 rather than panicking, so a name whose slot is missing
    /// keeps the constant the page already emitted instead of stopping it.
    pub fn stat(&self, slot: usize) -> f32 {
        self.viewer_stats.get(slot).copied().unwrap_or(0.0)
    }
}

/// One closed interval, ready for the script thread.
pub(crate) struct StatsInterval {
    pub report: StatsReport,
    /// `perframefactor`: one over the frames scaled by the FPS factor.
    pub per_frame_factor: f32,
    /// `updateTimeFactor`: one over the seconds since the previous report.
    pub update_time_factor: f32,
    /// `m_agentUpdates`: avatar update recipients since the previous report.
    pub agent_updates: i32,
    pub live: LiveScene,
}

impl StatsInterval {
    /// The reporter's array before the script fields.
    pub fn region(&self) -> RegionReport {
        RegionReport::from_inputs(&RegionInputs {
            region_x: self.live.region_x,
            region_y: self.live.region_y,
            region_flags: self.live.region_flags,
            object_capacity: self.live.object_capacity,
            time_dilation: self.report.time_dilation,
            sim_fps: self.report.sim_fps,
            physics_fps: self.report.physics_fps,
            physics_step_ms: self.report.physics_step_ms,
            agent_updates: self.agent_updates,
            update_time_factor: self.update_time_factor,
            root_agents: self.live.root_agents,
            child_agents: self.live.child_agents,
            total_prims: self.live.total_prims,
            active_prims: self.live.active_prims,
        })
    }
}

/// `m_statsFrameLock`'s fields, the report clock, and the scene part.
pub(crate) struct StatsShared {
    /// `m_statisticsFPSfactor`.
    factor: f32,
    /// `m_fps`: frames since the last report.
    frames: u32,
    /// `m_timeDilation`.
    dilation_sum: f32,
    /// `m_pfps`.
    physics_sum: f32,
    /// `m_FrameStatsTS`: when the last frame was added.
    frame_stamp: Instant,
    /// `m_prevFrameStatsTS`: `m_FrameStatsTS` at the previous report.
    prev_frame_stamp: Instant,
    /// `m_lastUpdateTS`: the previous report.
    last_update: Instant,
    /// `m_agentUpdates`.
    agent_updates: i32,
    live: LiveScene,
    /// `lastReportedSimStats` — the array the last published beat left, at
    /// the length the pin's field holds: the beat's own
    /// [`SIM_STATS_ARRAY_LEN`] entries, the forty-one viewer stats in
    /// [`StatsIndex`] order with the script account's three slots filled and
    /// the seven internal slots after them (`SimStatsReporter.cs` 258, 403 at
    /// Pin10 `7dbaf74dd6`), or — for the scene-call replay test — exactly the
    /// elements the recording installed by reflection over the pin's field.
    /// `None` before the first beat, which is the all-zero `ViewerArraySize`
    /// (41) entries the pin's field starts at, and what `llGetSimStats`
    /// answers zeros from (`LSLSystemAPI.cs` 16966). The publish closure
    /// writes it on the script thread, as the reporter's timer writes the
    /// pin's. `osGetRegionStats` returns the whole of it, whatever its length
    /// (`LSLSystemAPI.cs` 11796-11803, Q545).
    last_reported: Option<Vec<f32>>,
}

impl StatsShared {
    /// The constructor: every stamp is now, and nothing is counted.
    pub fn new(factor: f32, now: Instant) -> Self {
        Self {
            factor,
            frames: 0,
            dilation_sum: 0.0,
            physics_sum: 0.0,
            frame_stamp: now,
            prev_frame_stamp: now,
            last_update: now,
            agent_updates: 0,
            live: LiveScene::default(),
            last_reported: None,
        }
    }

    /// The array the last published beat left, for `llGetSimStats` (Q459) and
    /// `osGetRegionStats` (Q545). `None` before the first beat, which answers
    /// the zeros the pin's untouched `lastReportedSimStats` answers.
    pub fn last_reported(&self) -> Option<&[f32]> {
        self.last_reported.as_deref()
    }

    /// Installs the published array, for the scene-call replay test (Q459):
    /// the frame's test-only `ReportedStats` request writes it the way the
    /// publish closure writes the real one, so a replay can answer the codes
    /// from an array the recording installed instead of waiting three seconds
    /// for a beat the harness's inactive scene never publishes. The length is
    /// the recording's own: the fixture installs forty-one elements, and a
    /// replay may install the beat's [`SIM_STATS_ARRAY_LEN`] (Q545).
    #[cfg(test)]
    pub fn set_last_reported(&mut self, values: Option<Vec<f32>>) {
        self.last_reported = values;
    }

    /// `AddFrameStats` for one frame at `now`. The physics contribution is
    /// the frame's, 1.
    pub fn add_frame(&mut self, now: Instant, dilation: f32) {
        accumulate_frame(
            &mut self.frames,
            &mut self.dilation_sum,
            &mut self.physics_sum,
            dilation,
            1.0,
        );
        self.frame_stamp = now;
    }

    /// The scene part the next report reads.
    pub fn set_live(&mut self, live: LiveScene) {
        self.live = live;
    }

    /// `AddAgentUpdates`: an `int +=`, which wraps.
    pub fn add_agent_updates(&mut self, count: i32) {
        self.agent_updates = self.agent_updates.wrapping_add(count);
    }

    /// What the monitor page, the managed stats and `monitor report` read:
    /// the last published array beside the scene counts the last frame left.
    /// Every name the monitors read is below `ViewerArraySize` (41), so the
    /// snapshot takes the array's first forty-one entries — the beat's array
    /// is [`SIM_STATS_ARRAY_LEN`] long and its seven internal slots belong to
    /// the scripts, not the page — and a shorter array's missing slots read
    /// 0, as [`StatsSnapshot::stat`] documents.
    pub fn snapshot(&self) -> StatsSnapshot {
        let mut viewer_stats = [0.0; VIEWER_STAT_IDS.len()];
        if let Some(array) = self.last_reported.as_deref() {
            for (slot, value) in viewer_stats.iter_mut().zip(array) {
                *slot = *value;
            }
        }
        StatsSnapshot {
            viewer_stats,
            root_agents: self.live.root_agents,
            child_agents: self.live.child_agents,
            npcs: self.live.npcs,
            total_prims: self.live.total_prims,
            active_prims: self.live.active_prims,
        }
    }

    /// `statsHeartBeat` at `now`: take and reset the frame sums
    /// (`ResetFrameStats`), then the FPS transform. The agent update count
    /// is read and reset too (`ResetValues`).
    pub fn close(&mut self, now: Instant) -> StatsInterval {
        // `(float)((m_lastUpdateTS - timeTmp) / 1000.0)` and
        // `(float)((m_FrameStatsTS - m_prevFrameStatsTS) / 1000.0)`.
        let update_elapsed = now
            .saturating_duration_since(self.last_update)
            .as_secs_f64() as f32;
        self.last_update = now;
        let frame_elapsed = self
            .frame_stamp
            .saturating_duration_since(self.prev_frame_stamp)
            .as_secs_f64() as f32;
        let frames = self.frames;
        let report = report_stats(StatsInputs {
            frames,
            dilation_sum: self.dilation_sum,
            physics_sum: self.physics_sum,
            frame_elapsed_seconds: frame_elapsed,
            update_elapsed_seconds: update_elapsed,
            factor: self.factor,
        });
        self.frames = 0;
        self.dilation_sum = 0.0;
        self.physics_sum = 0.0;
        self.prev_frame_stamp = self.frame_stamp;
        // `SimStatsReporter.cs` 319–333: no frames leave the factor at 1.
        let scaled = frames as f32 * self.factor;
        let per_frame_factor = if scaled > 0.0 { 1.0 / scaled } else { 1.0 };
        StatsInterval {
            report,
            per_frame_factor,
            update_time_factor: 1.0 / update_elapsed,
            agent_updates: std::mem::take(&mut self.agent_updates),
            live: self.live.clone(),
        }
    }
}

/// Lock the shared sums. A poisoned lock still holds plain numbers.
pub(crate) fn lock(shared: &Mutex<StatsShared>) -> std::sync::MutexGuard<'_, StatsShared> {
    shared.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The array one published beat leaves, at the length the pin's beat
/// publishes: the forty-one viewer slots [`reported_viewer_stats`] fills,
/// then the seven internal slots the pin writes after them
/// (`SimStatsReporter.cs` 394-401 at Pin10 `7dbaf74dd6`), so the whole is
/// [`SIM_STATS_ARRAY_LEN`] (`StatsIndex.ArraySize`, `SimStats.cs` 160) long
/// and `osGetRegionStats` answers all of it (`LSLSystemAPI.cs` 11796-11803,
/// Q545). The untouched field stays the shorter 41-entry zero array
/// (`SimStatsReporter.cs` 123), which [`StatsShared::last_reported`] holds
/// `None` for.
///
/// Slot 41 (`internalLSLScriptLinesPerSecond`) is never written by the pin —
/// the beat's `newvalues` zero-initializes it and no line assigns it — so
/// Ferroan's 0.0 is the pin's own value. Slot 42 (`FrameDilation2`) is the
/// interval's dilation rounded to 1 decimal place and 0.1 for NaN
/// (`SimStatsReporter.cs` 396), which [`StatsReport::frame_dilation_2`]
/// computes from the same raw dilation the viewer slot's rounding does.
/// Slot 47 (`NPCs`) is `SceneGraph.GetRootNPCCount` (`SimStatsReporter.cs`
/// 401), the count [`LiveScene::npcs`] already carries. Slots 43 to 46
/// (`UsersLoggingIn`, `TotalGeoPrim`, `TotalMesh`, `ScriptEngineThreadCount`)
/// are counters Ferroan does not track — the pin reads a login-in-flight
/// count (`SimStatsReporter.cs` 556-572), the scene graph's sculpt and
/// non-sculpt part tallies (`SceneGraph.cs` 511-513, 881-890) and the
/// engine's in-use thread count (`SimStatsReporter.cs` 574-579) — so they
/// stay 0.0; `docs/found/Q545.md` records the gap.
pub(crate) fn beat_array(
    region: &RegionReport,
    wire: &ScriptWire,
    frame_dilation_2: f32,
    npcs: i32,
) -> Vec<f32> {
    let mut values: Vec<f32> = reported_viewer_stats(region, wire).to_vec();
    values.resize(SIM_STATS_ARRAY_LEN, 0.0);
    debug_assert_eq!(values.len(), SIM_STATS_ARRAY_LEN);
    values[INTERNAL_SLOT_FRAME_DILATION_2] = frame_dilation_2;
    values[INTERNAL_SLOT_NPCS] = npcs as f32;
    values
}

/// Close one interval and hand it to the script thread, which writes the
/// three script fields and sends the packet to each root viewer. The script
/// time and events reset even with no viewer, as the reporter's do.
///
/// The thread also records the array it sent (`StatsShared::last_reported`)
/// before the feeds take their packet, so the monitor page, the managed stats
/// and `monitor report` read the floats the viewers were just given (Q700),
/// and `osGetRegionStats` answers the beat's whole [`SIM_STATS_ARRAY_LEN`]-long
/// array (Q545).
pub(crate) fn publish(shared: &Arc<Mutex<StatsShared>>, thread: &ScriptThread, now: Instant) {
    let interval = lock(shared).close(now);
    let region = interval.region();
    let feeds = interval.live.feeds;
    let frame_dilation_2 = interval.report.frame_dilation_2;
    let npcs = interval.live.npcs;
    let published = {
        let stats = Arc::clone(shared);
        thread.report_interval(
            interval.per_frame_factor,
            interval.update_time_factor,
            interval.report.last_reported_sim_fps,
            move |wire| {
                // `lastReportedSimStats = newvalues`
                // (`SimStatsReporter.cs` 403 at Pin10 `7dbaf74dd6`): the
                // array `llGetSimStats` indexes on the next call
                // (`LSLSystemAPI.cs` 16966), `osGetRegionStats` copies whole
                // (11796-11803), and the array the packet below is built from,
                // so one write serves all three. The pin publishes the array
                // and then raises `OnSendStatsResult`; this runs on the script
                // thread, the reporter's timer standing in for it.
                lock(&stats).last_reported =
                    Some(beat_array(&region, &wire, frame_dilation_2, npcs));
                let message = sim_stats_message(&region, &wire);
                for feed in feeds {
                    feed.send_avatar_packet(AvatarPacket::SimStats(Box::new(message.clone())));
                }
            },
        )
    };
    if let Err(error) = published {
        log::error!("ferroan-scene: sim stats: {error}");
    }
}

/// The reporter's timer thread. Dropping it stops and joins the thread.
pub(crate) struct Reporter {
    stop: Option<Sender<()>>,
    handle: Option<JoinHandle<()>>,
}

impl Reporter {
    /// Fire every `interval` from now, as an auto-reset timer does, until
    /// dropped. A frame that stalls does not hold a report back.
    pub fn start(
        shared: Arc<Mutex<StatsShared>>,
        thread: Arc<ScriptThread>,
        interval: Duration,
    ) -> std::io::Result<Self> {
        let (stop, stopped) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("ferroan-sim-stats".to_owned())
            .spawn(move || run(&stopped, &shared, &thread, interval))?;
        Ok(Self {
            stop: Some(stop),
            handle: Some(handle),
        })
    }
}

impl Drop for Reporter {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run(
    stopped: &Receiver<()>,
    shared: &Arc<Mutex<StatsShared>>,
    thread: &ScriptThread,
    interval: Duration,
) {
    let mut due = Instant::now() + interval;
    loop {
        let wait = due.saturating_duration_since(Instant::now());
        match stopped.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
        let now = Instant::now();
        publish(shared, thread, now);
        due += interval;
        if due <= now {
            due = now + interval;
        }
    }
}

/// The pin's own record of the beat's array shape, for tests to read their
/// expected length and slot positions from instead of from the constants
/// they check (Q545's first-pass review: a constant and the tests built
/// from it agree with themselves and prove nothing about the pin).
///
/// Two fixture sources, each recording one part. The length is
/// `fixtures/jolt-file/stats/transform.txt`'s `array_length`, the length
/// `tools/jolt-config-oracle`'s `FileOracle.cs` 561 recorded from the real
/// array the pin's reporter republished on an active scene (Pin9
/// `41f18f983b`, the jolt oracles' pin; `SimStatsReporter.cs` and
/// `SimStats.cs` are byte-identical at Pin10, so the fixture carries the
/// row's citations). The three internal slot positions are
/// `fixtures/monitor-stats/figures.json`'s `stats_index` entries
/// `FrameDilation2`, `NPCs` and `internalLSLScriptLinesPerSecond` — the
/// pin's compiled `StatsIndex` reflected by `tools/monitor-stats-oracle`
/// at Pin10 `7dbaf74dd6` (`SimStats.cs` 152, 153 and 158), the same
/// recording `the_slot_constants_are_the_pins_own_stats_index` in
/// ferroan-region anchors the twenty-four viewer slot constants with.
#[cfg(test)]
pub(crate) struct PinStatsShape {
    /// The fixture's `array_length`, the same in all nine recorded cases.
    pub array_length: usize,
    /// `stats_index["FrameDilation2"]` (`SimStats.cs` 153 at Pin10).
    pub frame_dilation_2_slot: usize,
    /// `stats_index["NPCs"]` (`SimStats.cs` 158 at Pin10).
    pub npcs_slot: usize,
    /// `stats_index["internalLSLScriptLinesPerSecond"]` (`SimStats.cs` 152
    /// at Pin10) — slot 41, the one internal slot the pin's beat never
    /// writes (`SimStatsReporter.cs` 394-401), so the handler's answer
    /// there is the array's own element, not a value the beat supplies.
    pub internal_lines_per_second_slot: usize,
}

/// Read [`PinStatsShape`]. Test builds only — the panics are fixture
/// breakage, and no production path calls this.
#[cfg(test)]
pub(crate) fn pin_stats_shape() -> PinStatsShape {
    let transform = include_str!("../../../fixtures/jolt-file/stats/transform.txt");
    let lengths: Vec<usize> = transform
        .lines()
        .filter_map(|line| line.strip_prefix("array_length "))
        .map(|value| value.parse().expect("the fixture's array_length"))
        .collect();
    assert!(!lengths.is_empty(), "the stats fixture holds no case");
    assert!(
        lengths.windows(2).all(|pair| pair[0] == pair[1]),
        "the stats fixture's cases disagree about the published length"
    );
    let recorded: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/monitor-stats/figures.json"))
            .expect("the monitor-stats fixture");
    let stats_index = recorded
        .get("stats_index")
        .and_then(serde_json::Value::as_object)
        .expect("the recording's stats_index");
    let slot = |name: &str| {
        stats_index
            .get(name)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or_else(|| panic!("{name} is not in the recording's stats_index"))
    };
    PinStatsShape {
        array_length: lengths[0],
        frame_dilation_2_slot: slot("FrameDilation2") as usize,
        npcs_slot: slot("NPCs") as usize,
        internal_lines_per_second_slot: slot("internalLSLScriptLinesPerSecond") as usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `m_statsUpdatesEveryMS` (`SimStatsReporter.cs` 96 at Pin10
    /// `7dbaf74dd6`), the cadence P5.78's row names. The pin has no caller of
    /// `SetUpdateMS`, so three seconds is the interval a viewer sees, and the
    /// live region test waits eight seconds for the first report because of it.
    #[test]
    fn the_report_interval_is_the_pinned_three_seconds() {
        assert_eq!(STATS_INTERVAL, Duration::from_millis(3000));
    }

    /// The FPS kept between reports is the last interval's unrounded value.
    /// The frame window runs between the last frames of two reports, apart
    /// from the report window. Pin9's per-frame and update factors follow.
    #[test]
    fn a_report_keeps_frame_and_report_time_apart() {
        let start = Instant::now();
        let mut shared = StatsShared::new(1.0, start);
        for i in 1..=4 {
            shared.add_frame(start + Duration::from_millis(700 * i), 0.75);
        }
        let first = shared.close(start + Duration::from_millis(3_000));
        // Frames span 2.8 s of the 3 s report, at least 0.8 of it, so the
        // frame window inverts: 4 / 2.8.
        assert_eq!(
            first.report.last_reported_sim_fps,
            4.0_f32 * (1.0 / 2.8_f32)
        );
        assert_eq!(first.per_frame_factor, 0.25);
        assert_eq!(first.update_time_factor, 1.0 / 3.0_f32);
        assert_eq!(first.report.time_dilation, 0.75);

        // The next frame window is 1.8 s of a 3 s report, under 0.8, so the
        // report window is used instead (`SimStatsReporter.cs` 312–317).
        shared.add_frame(start + Duration::from_millis(4_100), 1.0);
        shared.add_frame(start + Duration::from_millis(4_600), 1.0);
        let second = shared.close(start + Duration::from_millis(6_000));
        assert_eq!(
            second.report.last_reported_sim_fps,
            2.0_f32 * (1.0 / 3.0_f32)
        );
    }

    /// A stalled frame adds nothing, and the report still closes: FPS,
    /// physics FPS and dilation are 0, and the per-frame factor stays 1.
    #[test]
    fn a_stalled_interval_reports_zero_frames() {
        let start = Instant::now();
        let mut shared = StatsShared::new(1.0, start);
        shared.add_frame(start + Duration::from_millis(100), 1.0);
        let _ = shared.close(start + Duration::from_millis(3_000));
        let stalled = shared.close(start + Duration::from_millis(6_000));
        assert_eq!(stalled.report.last_reported_sim_fps, 0.0);
        assert_eq!(stalled.report.sim_fps, 0.0);
        assert_eq!(stalled.report.physics_fps, 0.0);
        assert_eq!(stalled.report.time_dilation, 0.0);
        assert_eq!(stalled.per_frame_factor, 1.0);
    }

    /// The timer publishes with no frame at all: a viewer's feed receives a
    /// `SimStats` whose region words and counts come from the scene part,
    /// and `llGetRegionFPS` follows the report.
    #[test]
    fn the_timer_reports_without_a_frame() {
        let script = Arc::new(ScriptThread::start().unwrap());
        let feed = Arc::new(ViewerFeed::new(crate::terse::AvatarBoard::default()));
        let shared = Arc::new(Mutex::new(StatsShared::new(1.0, Instant::now())));
        lock(&shared).set_live(LiveScene {
            region_x: 1000,
            region_y: 1001,
            region_flags: 4,
            object_capacity: 22,
            root_agents: 1,
            child_agents: 2,
            npcs: 0,
            total_prims: 3,
            active_prims: 2,
            feeds: vec![Arc::clone(&feed)],
        });
        lock(&shared).add_agent_updates(5);
        let reporter = Reporter::start(
            Arc::clone(&shared),
            Arc::clone(&script),
            Duration::from_millis(50),
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let message = loop {
            let packets = feed.take_avatar_packets(8);
            if let Some(AvatarPacket::SimStats(message)) = packets.into_iter().next() {
                break message;
            }
            assert!(Instant::now() < deadline, "no report");
            std::thread::sleep(Duration::from_millis(10));
        };
        drop(reporter);
        assert_eq!(message.region.region_x, 1000);
        assert_eq!(message.region.region_y, 1001);
        assert_eq!(message.region.region_flags, 4);
        assert_eq!(message.region.object_capacity, 22);
        let stat = |id: u32| {
            message
                .stat
                .iter()
                .find(|stat| stat.stat_id == id)
                .unwrap()
                .stat_value
        };
        assert_eq!(stat(13), 1.0, "root agents");
        assert_eq!(stat(14), 2.0, "child agents");
        assert_eq!(stat(11), 3.0, "total prims");
        assert_eq!(stat(12), 2.0, "active prims");
        // Five updates over the first interval, scaled by its own length.
        assert!(stat(3) > 0.0, "agent updates {}", stat(3));
        assert_eq!(stat(1), 0.0, "sim fps");
        assert_eq!(script.region_fps().unwrap(), 0.0);
    }

    /// The beat's three constants against the pin's own records — the
    /// sibling of ferroan-region's `the_slot_constants_are_the_pins_own_stats_index`,
    /// which anchors the twenty-four viewer slot constants the same way
    /// (Q545's first-pass review check 4).
    ///
    /// The FIX this item carries was that `osGetRegionStats` answered the
    /// wrong array length, and without this test nothing in the tree ties
    /// Ferroan's new shape to the pin: `beat_array` resizes and indexes with
    /// `SIM_STATS_ARRAY_LEN`, `INTERNAL_SLOT_FRAME_DILATION_2` and
    /// `INTERNAL_SLOT_NPCS`, the beat test asserted its expected length and
    /// slot positions against those same three constants, and the handler
    /// test built and checked its installed array against the length
    /// constant alone, so a constant at 49 would publish forty-nine floats
    /// where the pin's beat publishes the fixture's forty-eight and every
    /// test stayed green. The expected values are the
    /// pin's own records — the jolt-file fixture's `array_length`, written
    /// from the array the pin's real reporter published, and the
    /// monitor-stats recording's reflected `StatsIndex` — not Ferroan's
    /// transcription of them.
    #[test]
    fn the_beat_constants_are_the_pins_own_stats_index() {
        let shape = pin_stats_shape();
        assert_eq!(
            SIM_STATS_ARRAY_LEN, shape.array_length,
            "SIM_STATS_ARRAY_LEN is not the length the pin's beat published"
        );
        assert_eq!(
            INTERNAL_SLOT_FRAME_DILATION_2, shape.frame_dilation_2_slot,
            "INTERNAL_SLOT_FRAME_DILATION_2 is not the pin's own FrameDilation2"
        );
        assert_eq!(
            INTERNAL_SLOT_NPCS, shape.npcs_slot,
            "INTERNAL_SLOT_NPCS is not the pin's own NPCs"
        );
    }

    /// The beat leaves the array `llGetSimStats` indexes, and it is the array
    /// the packet went out with — `lastReportedSimStats = newvalues`
    /// (`SimStatsReporter.cs` 403 at Pin10 `7dbaf74dd6`) is one write serving
    /// both. This drives the real `publish` the reporter's timer calls, so
    /// dropping the closure's write of `last_reported`, or building the packet
    /// from somewhere other than the array, leaves a live region answering 0
    /// for every code forever while every other test stays green.
    ///
    /// The array is the one the pin's beat republishes: `StatsIndex.ArraySize`
    /// (48) entries with the seven internal slots the beat writes after the
    /// viewer ones (`SimStatsReporter.cs` 258, 394-403), so `osGetRegionStats`
    /// answers the length a script indexing `STATS_SCRIPT_NPCS` (47) needs
    /// (Q545). The jolt-file stats fixture records the same array from the
    /// pin's own reporter; this test witnesses Ferroan's half — the length,
    /// the dilation slot and the NPC count — reading the expected length and
    /// the two slot positions from that fixture and the recording's reflected
    /// `StatsIndex` ([`pin_stats_shape`]), not from the constants
    /// `beat_array` writes with, so a wrong constant cannot agree with its
    /// own test.
    ///
    /// `publish` is called directly rather than through `Reporter::start`: the
    /// timer fires on its own cadence, so a test reading the array after a
    /// captured packet could be reading a later beat's, and the region's own
    /// counts move between beats.
    #[test]
    fn the_beat_leaves_the_array_ll_get_sim_stats_indexes() {
        let script = ScriptThread::start().unwrap();
        let feed = Arc::new(ViewerFeed::new(crate::terse::AvatarBoard::default()));
        // A closed interval of some length, as a timer's is: `publish` at the
        // stamp the region started at gives a zero-length interval, which the
        // script thread refuses and reports only through the log.
        let start = Instant::now();
        let shared = Arc::new(Mutex::new(StatsShared::new(1.0, start)));
        assert!(
            lock(&shared).last_reported().is_none(),
            "a region that has published nothing holds an array already"
        );
        lock(&shared).set_live(LiveScene {
            region_x: 1000,
            region_y: 1001,
            region_flags: 4,
            object_capacity: 22,
            root_agents: 1,
            child_agents: 2,
            npcs: 2,
            total_prims: 3,
            active_prims: 2,
            feeds: vec![Arc::clone(&feed)],
        });
        lock(&shared).add_agent_updates(5);
        // Four frames at dilation 0.74: the interval's dilation is 0.74, so
        // viewer slot 0 reads the 3-decimal 0.74 (`SimStatsReporter.cs` 368)
        // and internal slot 42 reads the 1-decimal 0.7 (396) — a beat that
        // dropped either rounding, or the internal write entirely, reads
        // something else.
        for i in 1..=4_u32 {
            lock(&shared).add_frame(start + Duration::from_millis(10 * u64::from(i)), 0.74);
        }

        publish(&shared, &script, start + Duration::from_millis(100));

        // The beat is queued to the script thread and runs there, as the
        // reporter's timer's does, so the report is waited for. The closure
        // writes the array before it sends the packet, so once the packet
        // arrives the array is there to read off the same mutex.
        let deadline = Instant::now() + Duration::from_secs(10);
        let message = loop {
            let mut sent = feed
                .take_avatar_packets(8)
                .into_iter()
                .map(|packet| match packet {
                    AvatarPacket::SimStats(message) => *message,
                    other => panic!("the beat sent {other:?}"),
                });
            if let Some(message) = sent.next() {
                assert!(sent.next().is_none(), "the beat sent two reports");
                break message;
            }
            assert!(Instant::now() < deadline, "the beat sent no report");
            std::thread::sleep(Duration::from_millis(10));
        };
        let stats = lock(&shared);
        let values = stats
            .last_reported()
            .expect("the beat published no array for llGetSimStats to index");

        // Every slot the packet carried is the slot the array holds, in the
        // reporter's viewer order and the packet's stat ids.
        assert_eq!(message.stat.len(), ferroan_scripting::VIEWER_STAT_IDS.len());
        for (slot, &stat_id) in ferroan_scripting::VIEWER_STAT_IDS.iter().enumerate() {
            assert_eq!(message.stat[slot].stat_id, stat_id, "slot {slot}");
            let expected = if slot == ferroan_scripting::VIEWER_SLOT_UNACKED_BYTES {
                // `LLClientView.cs` 6144–6152 sends this one stat in kilobytes
                // while the array keeps bytes. Nothing measures it yet, so both
                // sides are 0.0; the factor is written out rather than exported
                // for one slot of one test.
                message.stat[slot].stat_value * 1024.0
            } else {
                message.stat[slot].stat_value
            };
            assert_eq!(
                values[slot].to_bits(),
                expected.to_bits(),
                "slot {slot} (stat id {stat_id}): the array holds {}, the packet held {}, \
                 so llGetSimStats would answer a different number than the viewer was sent",
                values[slot],
                message.stat[slot].stat_value
            );
        }
        // The region's own counts are in the array, not zeros a dropped
        // `reported_viewer_stats` call would leave.
        for (name, value) in [
            ("root agents", values[ferroan_scripting::VIEWER_SLOT_AGENTS]),
            (
                "child agents",
                values[ferroan_scripting::VIEWER_SLOT_CHILD_AGENTS],
            ),
            (
                "total prims",
                values[ferroan_scripting::VIEWER_SLOT_TOTAL_PRIM],
            ),
            (
                "active prims",
                values[ferroan_scripting::VIEWER_SLOT_ACTIVE_PRIM],
            ),
        ] {
            assert!(
                value > 0.0,
                "{name} reads {value}, so the array is not the report"
            );
        }
        assert!(
            values[ferroan_scripting::VIEWER_SLOT_AGENT_UPDATES] > 0.0,
            "the agent updates read 0, so the array is not the closed interval's"
        );
        // The script account's three slots are zero here because no script ran
        // and the report leaves them zero; the fill itself is covered with a
        // wire that is not zero by
        // `the_reported_array_fills_the_script_slots_and_the_packet_reads_it`
        // in `ferroan-scripting`'s `stats`.
        for (name, index) in [
            (
                "active scripts",
                ferroan_scripting::VIEWER_SLOT_ACTIVE_SCRIPTS,
            ),
            ("script eps", ferroan_scripting::VIEWER_SLOT_SCRIPT_EPS),
            ("script ms", ferroan_scripting::VIEWER_SLOT_SCRIPT_MS),
        ] {
            assert_eq!(
                values[index].to_bits(),
                0.0_f32.to_bits(),
                "{name} reads {}, so the beat wrote the script account's slot from \
                 somewhere other than the wire",
                values[index]
            );
        }
        // The array is the length the pin's beat republishes, so
        // `osGetRegionStats` answers `StatsIndex.ArraySize` floats and a
        // script indexing `STATS_SCRIPT_NPCS` (47, `LSL_Constants.cs` 900)
        // reads a slot instead of past the list (Q545). The expected length
        // and the two internal slot positions are the pin's own records —
        // the jolt-file fixture's `array_length` and the reflected
        // `StatsIndex` ([`pin_stats_shape`]) — not the constants
        // `beat_array` wrote with.
        let shape = pin_stats_shape();
        assert_eq!(
            values.len(),
            shape.array_length,
            "the beat published {} entries, not the pin's ArraySize ({})",
            values.len(),
            shape.array_length
        );
        // Slot 41 is never written by the pin — `newvalues` is zeroed at
        // allocation and no line assigns it (`SimStatsReporter.cs` 258,
        // 394-401) — so Ferroan's zero is the pin's own value.
        assert_eq!(
            values[41].to_bits(),
            0.0_f32.to_bits(),
            "internal slot 41 reads {}, not the zero the pin's beat never writes",
            values[41]
        );
        // Slot 42 is the interval's dilation rounded to 1 decimal place
        // (`SimStatsReporter.cs` 396), at the pin's own `FrameDilation2`
        // position: four frames at 0.74 read 0.7 here, where viewer slot 0
        // reads the 3-decimal 0.74 — the two roundings are the pin's own,
        // and a dropped internal write reads 0.0.
        assert_eq!(
            values[shape.frame_dilation_2_slot].to_bits(),
            0.7_f32.to_bits(),
            "FrameDilation2 reads {}, not the interval dilation rounded to 1 decimal",
            values[shape.frame_dilation_2_slot]
        );
        // Slots 43 to 46 are the counters Ferroan does not track
        // (`docs/found/Q545.md` records the gap); the bare beat leaves them
        // at zero, as the pin's bare-scene beat does — the jolt-file stats
        // fixture records the pin's own zeros there.
        for (offset, value) in values[43..=46].iter().enumerate() {
            assert_eq!(
                value.to_bits(),
                0.0_f32.to_bits(),
                "internal slot {} reads {}, not zero",
                43 + offset,
                value
            );
        }
        // Slot 47 is `SceneGraph.GetRootNPCCount` (`SimStatsReporter.cs`
        // 401), at the pin's own `NPCs` position: the scene's own count,
        // not the zero a dropped internal write would leave.
        assert_eq!(
            values[shape.npcs_slot].to_bits(),
            2.0_f32.to_bits(),
            "NPCs reads {}, not the scene's root NPC count",
            values[shape.npcs_slot]
        );
    }

    /// The array the region's status layer reads is the array `SendSimStats`
    /// sends (Q700): the same floats in every slot, except the unacked-byte
    /// slot, which the array keeps in bytes and the sender divides.
    #[test]
    fn the_published_array_is_the_packet_the_viewer_receives() {
        use ferroan_scripting::{VIEWER_SLOT_UNACKED_BYTES, VIEWER_STAT_IDS};
        let script = Arc::new(ScriptThread::start().unwrap());
        let feed = Arc::new(ViewerFeed::new(crate::terse::AvatarBoard::default()));
        let shared = Arc::new(Mutex::new(StatsShared::new(1.0, Instant::now())));
        lock(&shared).set_live(LiveScene {
            region_x: 0,
            region_y: 0,
            region_flags: 0,
            object_capacity: 0,
            root_agents: 2,
            child_agents: 3,
            npcs: 4,
            total_prims: 5,
            active_prims: 6,
            feeds: vec![Arc::clone(&feed)],
        });
        lock(&shared).add_agent_updates(5);
        // Before the first report the published array is the pin's initial
        // zeros (`SimStatsReporter.cs` 123). The counts are not: `set_live`
        // above already wrote them, and a frame that has not run yet leaves
        // them where the last one put them.
        let before = lock(&shared).snapshot();
        assert!(
            before.viewer_stats.iter().all(|slot| *slot == 0.0),
            "{:?}",
            before.viewer_stats
        );
        assert_eq!(before.root_agents, 2);
        assert_eq!(before.npcs, 4);
        publish(&shared, &script, Instant::now());
        // The report runs on the script thread (D6), and the closure records the
        // array before it sends, so the snapshot is read after the viewer has
        // its packet: that is the order the status layer sees it in too.
        let deadline = Instant::now() + Duration::from_secs(5);
        let message = loop {
            let packets = feed.take_avatar_packets(8);
            if let Some(AvatarPacket::SimStats(message)) = packets.into_iter().next() {
                break message;
            }
            assert!(Instant::now() < deadline, "no report");
            std::thread::sleep(Duration::from_millis(10));
        };
        let snapshot = lock(&shared).snapshot();
        assert_eq!(snapshot.root_agents, 2);
        assert_eq!(snapshot.child_agents, 3);
        assert_eq!(snapshot.npcs, 4);
        assert_eq!(snapshot.total_prims, 5);
        assert_eq!(snapshot.active_prims, 6);
        // The script account has written slots 19, 28 and 37 by the time the
        // array is recorded, and the loop below compares those three against
        // the packet like every other slot.
        let stat = |id: u32| {
            message
                .stat
                .iter()
                .find(|stat| stat.stat_id == id)
                .map(|stat| stat.stat_value)
                .unwrap_or(f32::NAN)
        };
        for (slot, id) in VIEWER_STAT_IDS.iter().enumerate() {
            if slot == VIEWER_SLOT_UNACKED_BYTES {
                continue;
            }
            assert_eq!(
                snapshot.viewer_stats[slot],
                stat(*id),
                "slot {slot} (stat id {id})"
            );
        }
        // Slot 15 is the one the sender rescales: the array keeps the byte
        // count and the packet carries kilobytes. Nothing measures a total
        // here, so both are 0.
        assert_eq!(
            stat(24),
            snapshot.viewer_stats[VIEWER_SLOT_UNACKED_BYTES] / 1024.0
        );
    }
}
