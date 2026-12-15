/*
 * Copyright (c) Contributors, http://opensimulator.org/
 * See CONTRIBUTORS.TXT for a full list of copyright holders.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *     * Redistributions of source code must retain the above copyright
 *       notice, this list of conditions and the following disclaimer.
 *     * Redistributions in binary form must reproduce the above copyright
 *       notice, this list of conditions and the following disclaimer in
 *       the documentation and/or other materials provided with the
 *       distribution.
 *     * Neither the name of the OpenSimulator Project nor the
 *       names of its contributors may be used to endorse or promote products
 *       derived from this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
 * EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
 * DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (the `m_lastMapRegenTime` static at 11015 and the
//      `refreshmapvisibility` case of `HandleEstateOwnerMessage` at
//      11290-11317)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (`RegenerateMaptile` 6427-6431 and
//      `RegenerateMaptileAndReregister` 6481-6499)
//   Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs
//     (`Initialise` 138-153 and `AddRegion` 156-181, the registration the
//      case's `RequestModuleInterface<IWorldMapModule>()` finds)
//   Source/OpenSim.Framework/Util.cs (`GetTimeStamp` 3678-3682)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The four alert texts are the pin's literals, misspelling included
// (11296, 11301, 11308, 11314), and `fixtures/map-refresh/cases.txt`
// records them off the wire the pin's own `SendAlertMessage` writes.
// The tile bytes the regeneration draws are part 2, P5.58 (Q674); the
// seam this module leaves is `Scene::regenerate_maptile`, which that row
// fills.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The estate `refreshmapvisibility` command (P5.18f, Q740): the shared
//! two-minute cooldown, the world-map module gate and the regeneration
//! seam behind it.
//!
//! The pin runs the case on the client's packet job queue
//! (`HandleEstateOwnerMessage`, LLClientView.cs 11290-11317): the estate
//! gate first, then `RequestModuleInterface<IWorldMapModule>()`, then the
//! `m_lastMapRegenTime` static at 11015 — a `static double` every client
//! and every region in the process shares, holding `Double.MinValue`
//! before the first command, `Double.MaxValue` while a regeneration runs
//! and the successful command's `Util.GetTimeStamp()` (monotonic seconds,
//! Util.cs 3678-3682) after it. Ferroan's region is one process with one
//! frame, so the frame's copy of the static is that shared instance:
//! every circuit's command reaches it in turn on the frame thread.
//!
//! The success path sets the sentinel, runs the regeneration, alerts
//! `Terrain map generated` and stores the command's own `now` (11312-11315).
//! A regeneration that throws leaves the sentinel up, so every later
//! command answers `Terrain map generation still in progress` until the
//! process restarts — the pin's `RegenerateMaptileAndReregister` throws on
//! a failed `GridService.RegisterRegion` (Scene.cs 6493-6495) and the
//! packet job queue logs it and continues (JobEngine.cs 246-250).

/// The alert for a region whose world map module did not register
/// (LLClientView.cs 11296). The misspelling is the pin's text.
pub const NOT_AVAILABLE: &str = "Terrain map generator not avaiable";
/// The alert for a regeneration already in progress (LLClientView.cs
/// 11301): the sentinel `m_lastMapRegenTime == Double.MaxValue` holds
/// from the moment a command sets it (11312) until the regeneration
/// returns (11315), or forever once it threw.
pub const IN_PROGRESS: &str = "Terrain map generation still in progress";
/// The alert for a command inside the two-minute cooldown (LLClientView.cs
/// 11308).
pub const COOLDOWN: &str = "Please wait at least 2 minutes between map generation commands";
/// The alert a completed regeneration earns (LLClientView.cs 11314).
pub const GENERATED: &str = "Terrain map generated";

/// The cooldown the pin compares against: `now - m_lastMapRegenTime < 120`
/// (LLClientView.cs 11306), in the monotonic seconds `Util.GetTimeStamp`
/// counts. Two minutes, global.
pub const COOLDOWN_SECONDS: f64 = 120.0;

/// The world map module's registration on the scene, which the command's
/// first check reads (`RequestModuleInterface<IWorldMapModule>()`,
/// LLClientView.cs 11293).
///
/// The pin registers `IWorldMapModule` in `WorldMapModule.AddRegion`
/// (WorldMapModule.cs 156-181) only while the module enabled, and the
/// module enables when the resolved `[Map]`/`[Startup]` `WorldMapModule`
/// key is `"WorldMap"` (142-144, the key defaulting to `"WorldMap"`);
/// `HGWorldMapModule` subclasses it, enables on `"HGWorldMap"`
/// (HGWorldMapModule.cs 55-64) and registers the same interface through
/// the inherited `AddRegion` (83-88). Either value therefore registers
/// the interface the command looks for, and the region's copy of that
/// answer is this flag. Ferroan has no tile generator until P5.58 (Q674),
/// so the flag says the module the command gates on is registered, not
/// that a tile can be drawn: the regeneration this module's verdicts
/// trigger is the seam Q674 fills.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMapModule {
    enabled: bool,
}

impl WorldMapModule {
    /// The shipped region: `RegionServerDefaults.ini` 503 carries the key
    /// commented out, the reader resolves its `"WorldMap"` default and the
    /// module registers.
    pub fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    /// Whether `RequestModuleInterface<IWorldMapModule>()` finds the module.
    pub fn enabled(&self) -> bool {
        self.enabled
    }
}

impl Default for WorldMapModule {
    fn default() -> Self {
        Self::new(true)
    }
}

/// The pin's `m_lastMapRegenTime` static (LLClientView.cs 11015): the
/// shared two-minute cooldown and the in-progress sentinel.
///
/// The stored value follows the pin's `double` exactly — `f64::MIN` where
/// the pin starts at `Double.MinValue`, `f64::MAX` where it sets
/// `Double.MaxValue` while a regeneration runs, and a finite monotonic
/// second after each success. `now - f64::MIN` saturates the way
/// `now - Double.MinValue` does, so the first command of a process passes
/// the cooldown check on both sides.
pub struct MapRegenCooldown {
    last: f64,
    clock: Box<dyn Fn() -> f64 + Send + Sync>,
}

impl std::fmt::Debug for MapRegenCooldown {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The clock is a behaviour, not a value; the stored timestamp is
        // the state the tests and the verdicts read.
        formatter
            .debug_struct("MapRegenCooldown")
            .field("last", &self.last)
            .finish_non_exhaustive()
    }
}

impl MapRegenCooldown {
    /// The production cooldown: the monotonic-seconds clock
    /// [`monotonic_seconds`], starting at the pin's `Double.MinValue`.
    pub fn new() -> Self {
        Self::with_clock(Box::new(monotonic_seconds))
    }

    /// The cooldown over a supplied clock. The tests step one; the region
    /// installs none and the frame keeps this one.
    pub fn with_clock(clock: Box<dyn Fn() -> f64 + Send + Sync>) -> Self {
        Self {
            last: f64::MIN,
            clock,
        }
    }

    /// The case's checks in the pin's order (LLClientView.cs 11293-11312):
    /// the module, the sentinel, then the cooldown against a `now` read
    /// after both. A [`RefreshVerdict::Regenerate`] has already set the
    /// sentinel (11312); the caller runs the regeneration, alerts and
    /// closes with [`Self::complete`].
    pub fn begin(&mut self, module_registered: bool) -> RefreshVerdict {
        if !module_registered {
            return RefreshVerdict::NotAvailable;
        }
        if self.last == f64::MAX {
            return RefreshVerdict::InProgress;
        }
        let now = (self.clock)();
        if now - self.last < COOLDOWN_SECONDS {
            return RefreshVerdict::Cooldown;
        }
        self.last = f64::MAX;
        RefreshVerdict::Regenerate { now }
    }

    /// 11315: the regeneration returned, and the command's own `now` —
    /// the one [`RefreshVerdict::Regenerate`] carries, read before the
    /// regeneration ran — becomes the cooldown's reference. A regeneration
    /// that threw never calls this, and the sentinel keeps every later
    /// command at [`RefreshVerdict::InProgress`].
    pub fn complete(&mut self, now: f64) {
        self.last = now;
    }

    /// The lever the oracle pulls on the pin's static (LLClientView.cs
    /// 11015): the fixture sets `m_lastMapRegenTime` through reflection to
    /// drive the sentinel and the cooldown's age, and this is the test
    /// that cannot wait two minutes or fail a regeneration. Not for
    /// shipping.
    #[cfg(test)]
    pub fn set_last_for_test(&mut self, last: f64) {
        self.last = last;
    }
}

impl Default for MapRegenCooldown {
    fn default() -> Self {
        Self::new()
    }
}

/// What the shared cooldown answers a `refreshmapvisibility` command, in
/// the pin's order. The first three variants are the three refusal alerts;
/// the frame sends each one's text and does nothing else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RefreshVerdict {
    /// The world map module did not register (LLClientView.cs 11293-11298):
    /// [`NOT_AVAILABLE`].
    NotAvailable,
    /// A regeneration is in progress, or an earlier one threw and left the
    /// sentinel up (11299-11303): [`IN_PROGRESS`].
    InProgress,
    /// The wait has not passed (11305-11310): [`COOLDOWN`].
    Cooldown,
    /// The wait has passed: the sentinel is up (11312), the caller runs
    /// the regeneration (11313), alerts [`GENERATED`] (11314) and closes
    /// with [`MapRegenCooldown::complete`] (11315). `now` is the timestamp
    /// 11315 stores — read at 11305, before the regeneration ran. The
    /// pin's single-local shape is source-exact, but the fixture records
    /// the static only as a class, so no row measures the anchor against
    /// a fresh post-regeneration read; docs/found/Q740.md records that
    /// status and when P5.58 makes it observable.
    Regenerate { now: f64 },
}

/// Monotonic seconds since the process's first read, the shape
/// `Util.GetTimeStamp` answers (`Stopwatch.GetTimestamp() *
/// TimeStampClockPeriod`, Util.cs 3678-3682 with the period at 154). The
/// cooldown only ever compares two readings' difference, so the epoch is
/// this process's.
fn monotonic_seconds() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let epoch = EPOCH.get_or_init(Instant::now);
    epoch.elapsed().as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::{
        COOLDOWN, COOLDOWN_SECONDS, GENERATED, IN_PROGRESS, MapRegenCooldown, NOT_AVAILABLE,
        RefreshVerdict, WorldMapModule, monotonic_seconds,
    };
    use std::sync::{Arc, Mutex};

    /// A clock the test steps: `set` places the reading the next `begin`
    /// takes, and every reading advances by `STEP` like a real clock would
    /// between two commands.
    struct Stepped {
        now: f64,
        step: f64,
    }

    impl Stepped {
        fn new(now: f64) -> Arc<Mutex<Stepped>> {
            Arc::new(Mutex::new(Stepped { now, step: 0.5 }))
        }

        fn clock(handle: &Arc<Mutex<Stepped>>) -> Box<dyn Fn() -> f64 + Send + Sync> {
            let handle = Arc::clone(handle);
            Box::new(move || {
                let mut stepped = handle.lock().unwrap_or_else(|poison| poison.into_inner());
                let now = stepped.now;
                stepped.now += stepped.step;
                now
            })
        }
    }

    /// The fixture's `module absent` row (LLClientView.cs 11293-11298):
    /// the interface lookup finds no module, whatever the cooldown holds.
    #[test]
    fn the_module_gate_comes_first() {
        let clock = Stepped::new(10_000.0);
        let mut cooldown = MapRegenCooldown::with_clock(Stepped::clock(&clock));
        // The sentinel up and the wait long passed both still answer the
        // missing module: 11293 runs before 11299.
        cooldown.last = f64::MAX;
        assert_eq!(cooldown.begin(false), RefreshVerdict::NotAvailable);
        assert_eq!(cooldown.last, f64::MAX, "the refusal changes no state");
        // A fresh cooldown with the sentinel down answers the missing
        // module too, and its state is untouched.
        let mut fresh = MapRegenCooldown::with_clock(Stepped::clock(&clock));
        assert_eq!(fresh.begin(false), RefreshVerdict::NotAvailable);
        assert_eq!(fresh.last, f64::MIN);
        // The registered module moves on to the cooldown's own checks,
        // and this is the clock's first reading: neither refusal above
        // read it (11293 returns before 11305).
        assert_eq!(
            fresh.begin(true),
            RefreshVerdict::Regenerate { now: 10_000.0 }
        );
    }

    /// The fixture's `in progress` row (11299-11303): the sentinel answers
    /// the alert and changes nothing, and a completed regeneration clears
    /// it (11315) while a regeneration that threw leaves it up.
    #[test]
    fn the_sentinel_holds_until_the_regeneration_closes() {
        let clock = Stepped::new(500.0);
        let mut cooldown = MapRegenCooldown::with_clock(Stepped::clock(&clock));
        assert_eq!(
            cooldown.begin(true),
            RefreshVerdict::Regenerate { now: 500.0 }
        );
        // 11312 ran: the sentinel is up, so the next command — a second
        // client's, inside the regeneration — answers in progress.
        assert_eq!(cooldown.begin(true), RefreshVerdict::InProgress);
        assert_eq!(cooldown.last, f64::MAX);
        // The pin's success path closes with the command's own `now`
        // (11315), the reading taken before the regeneration ran.
        cooldown.complete(500.0);
        assert_eq!(cooldown.last, 500.0);
        // A regeneration that threw never closes: the fixture's
        // `regen throws` row leaves the sentinel for every later command.
        let mut thrown = MapRegenCooldown::with_clock(Stepped::clock(&clock));
        assert!(matches!(
            thrown.begin(true),
            RefreshVerdict::Regenerate { .. }
        ));
        assert_eq!(thrown.begin(true), RefreshVerdict::InProgress);
    }

    /// The fixture's `cooldown` rows (11305-11310): `now - last < 120`
    /// refuses, at 0, 59.5 and 119.5 seconds after the last success, and
    /// the wait passing at 120 and 120.5 regenerates. The comparison is
    /// the pin's strict `<` against `120`, so a command at exactly the
    /// boundary regenerates and a hair under it refuses.
    #[test]
    fn the_two_minute_cooldown_table() {
        for age in [0.0, 59.5, 119.5, 119.999_999] {
            let clock = Stepped::new(age);
            let mut cooldown = MapRegenCooldown::with_clock(Stepped::clock(&clock));
            // The last success sat at 0, so the command's reading — the
            // clock's first — is `age` seconds later.
            cooldown.last = 0.0;
            assert_eq!(cooldown.begin(true), RefreshVerdict::Cooldown, "age {age}");
            // The refusal changed no state: the sentinel is not up and
            // the stored timestamp is still the last success's.
            assert_eq!(cooldown.last, 0.0);
        }
        for age in [COOLDOWN_SECONDS, 120.5, 10_000.0] {
            let clock = Stepped::new(age);
            let mut cooldown = MapRegenCooldown::with_clock(Stepped::clock(&clock));
            cooldown.last = 0.0;
            assert_eq!(
                cooldown.begin(true),
                RefreshVerdict::Regenerate { now: age },
                "age {age}"
            );
            // 11312 ran: the sentinel is up behind the verdict.
            assert_eq!(cooldown.last, f64::MAX);
        }
    }

    /// The fixture's `success first` row: the process starts at the pin's
    /// `Double.MinValue` (11015), and the first command regenerates —
    /// `now - Double.MinValue` saturates the way it does on the pin, past
    /// any cooldown.
    #[test]
    fn the_first_command_of_a_process_regenerates() {
        let mut cooldown = MapRegenCooldown::new();
        assert_eq!(cooldown.last, f64::MIN);
        let verdict = cooldown.begin(true);
        let RefreshVerdict::Regenerate { now } = verdict else {
            panic!("the first command regenerates, got {verdict:?}");
        };
        assert!(now.is_finite() && now >= 0.0, "a monotonic reading, {now}");
        cooldown.complete(now);
        assert_eq!(cooldown.last, now);
    }

    /// The shared cooldown across clients: the fixture's `second client`
    /// row. One cooldown serves every command — the pin's static is shared
    /// by every client and region in the process (11015-11016), and
    /// Ferroan's one frame runs every circuit's commands in turn, so the
    /// second client's command inside the first's wait answers the
    /// cooldown and regenerates nothing.
    #[test]
    fn the_cooldown_is_shared_across_clients() {
        let clock = Stepped::new(1_000.0);
        let mut cooldown = MapRegenCooldown::with_clock(Stepped::clock(&clock));
        let first = cooldown.begin(true);
        let RefreshVerdict::Regenerate { now } = first else {
            panic!("the first client regenerates, got {first:?}");
        };
        cooldown.complete(now);
        // A second client, 0.5 s later on the same shared cooldown.
        assert_eq!(cooldown.begin(true), RefreshVerdict::Cooldown);
        // And the wait passing regenerates for the second client too.
        let mut stepped = clock.lock().unwrap_or_else(|poison| poison.into_inner());
        stepped.now = now + COOLDOWN_SECONDS + 1.0;
        stepped.step = 0.0;
        drop(stepped);
        assert!(matches!(
            cooldown.begin(true),
            RefreshVerdict::Regenerate { .. }
        ));
    }

    /// The production clock reads monotonic seconds: two readings differ
    /// by the time between them and never run backwards.
    #[test]
    fn the_production_clock_is_monotonic_seconds() {
        let first = monotonic_seconds();
        let second = monotonic_seconds();
        assert!(first.is_finite() && second.is_finite());
        assert!(second >= first, "{second} ran before {first}");
    }

    /// The shipped region registers the module: the key commented out in
    /// `RegionServerDefaults.ini` 503 resolves to its `"WorldMap"` default
    /// (WorldMapModule.cs 142-144), and the default of this flag is that
    /// registration.
    #[test]
    fn the_shipped_region_registers_the_module() {
        assert!(WorldMapModule::default().enabled());
        assert!(!WorldMapModule::new(false).enabled());
    }

    /// One row of the fixture's decision table: the static and the clock the
    /// row ran over, the module registration, and what the row recorded.
    struct FixtureRow {
        /// The static's value before the row (`min`, `max`, or a finite
        /// second standing in for the previous row's `now`).
        last: f64,
        /// The reading the row's `begin` takes. Refusals never read it
        /// (11293 and 11299 return before 11305), so its value only matters
        /// on the rows that reach the cooldown.
        clock: f64,
        module: bool,
        /// The alert the row recorded, [`None`] for the rows that answer
        /// nothing — a regeneration that threw — and for the rows the gate
        /// and the name decode refuse before the cooldown ever runs.
        alert: Option<&'static str>,
        /// Whether the row's regeneration completed: 11315 ran, so the
        /// static ends finite; a throw leaves the sentinel 11312 set.
        completes: bool,
        regen: u32,
        grid: u32,
        static_after: &'static str,
        ex: &'static str,
    }

    /// The fixture's decision rows, measured row by row against
    /// `fixtures/map-refresh/cases.txt`: the row's `pre` state and module
    /// registration drive [`MapRegenCooldown::begin`], the verdict's alert
    /// has to be the recorded bytes — the constants against the pin's own
    /// `StringToBytes256` output on the wire — and the sentinel the verdict
    /// leaves has to be the recorded `static`. The gate rows
    /// (`gate-stranger`, `gate-nil`) and the name rows (`method-nul-nul`,
    /// `method-case`) are not cooldown decisions: the region crate's gate
    /// mirror and the client crate's name mirror carry them, and this test
    /// asserts only that they are silent and leave the static as it found
    /// it. The `carried` rows' pre state is the previous row's leaving,
    /// spelled out here as the value it carries.
    #[test]
    fn the_fixture_decision_table_matches_the_pin() {
        let recording = include_str!("../../../fixtures/map-refresh/cases.txt");
        let rows: [(&str, FixtureRow); 15] = [
            (
                "module-absent",
                FixtureRow {
                    last: f64::MIN,
                    clock: 0.0,
                    module: false,
                    alert: Some(NOT_AVAILABLE),
                    completes: false,
                    regen: 0,
                    grid: 0,
                    static_after: "min",
                    ex: "none",
                },
            ),
            (
                "module-absent-behind-sentinel",
                FixtureRow {
                    last: f64::MAX,
                    clock: 0.0,
                    module: false,
                    alert: Some(NOT_AVAILABLE),
                    completes: false,
                    regen: 0,
                    grid: 0,
                    static_after: "max",
                    ex: "none",
                },
            ),
            (
                "in-progress",
                FixtureRow {
                    last: f64::MAX,
                    clock: 0.0,
                    module: true,
                    alert: Some(IN_PROGRESS),
                    completes: false,
                    regen: 0,
                    grid: 0,
                    static_after: "max",
                    ex: "none",
                },
            ),
            (
                "cooldown-60",
                FixtureRow {
                    last: 0.0,
                    clock: 60.0,
                    module: true,
                    alert: Some(COOLDOWN),
                    completes: false,
                    regen: 0,
                    grid: 0,
                    static_after: "finite",
                    ex: "none",
                },
            ),
            (
                "cooldown-119",
                FixtureRow {
                    last: 0.0,
                    clock: 119.5,
                    module: true,
                    alert: Some(COOLDOWN),
                    completes: false,
                    regen: 0,
                    grid: 0,
                    static_after: "finite",
                    ex: "none",
                },
            ),
            (
                "success-120",
                FixtureRow {
                    last: 0.0,
                    clock: 120.5,
                    module: true,
                    alert: Some(GENERATED),
                    completes: true,
                    regen: 1,
                    grid: 1,
                    static_after: "finite",
                    ex: "none",
                },
            ),
            (
                "success-first",
                FixtureRow {
                    last: f64::MIN,
                    clock: 0.0,
                    module: true,
                    alert: Some(GENERATED),
                    completes: true,
                    regen: 1,
                    grid: 1,
                    static_after: "finite",
                    ex: "none",
                },
            ),
            (
                "immediate-second",
                FixtureRow {
                    last: 0.0,
                    clock: 0.5,
                    module: true,
                    alert: Some(COOLDOWN),
                    completes: false,
                    regen: 0,
                    grid: 0,
                    static_after: "finite",
                    ex: "none",
                },
            ),
            (
                "second-client",
                FixtureRow {
                    last: 0.0,
                    clock: 0.5,
                    module: true,
                    alert: Some(COOLDOWN),
                    completes: false,
                    regen: 0,
                    grid: 0,
                    static_after: "finite",
                    ex: "none",
                },
            ),
            (
                "regen-throws",
                FixtureRow {
                    last: f64::MIN,
                    clock: 0.0,
                    module: true,
                    alert: None,
                    completes: false,
                    regen: 1,
                    grid: 0,
                    static_after: "max",
                    ex: "InvalidOperationException",
                },
            ),
            (
                "regen-throws-then-in-progress",
                FixtureRow {
                    last: f64::MAX,
                    clock: 0.0,
                    module: true,
                    alert: Some(IN_PROGRESS),
                    completes: false,
                    regen: 0,
                    grid: 0,
                    static_after: "max",
                    ex: "none",
                },
            ),
            (
                "grid-error",
                FixtureRow {
                    last: f64::MIN,
                    clock: 0.0,
                    module: true,
                    alert: None,
                    completes: false,
                    regen: 1,
                    grid: 1,
                    static_after: "max",
                    ex: "Exception",
                },
            ),
            (
                "method-nul",
                FixtureRow {
                    last: f64::MIN,
                    clock: 0.0,
                    module: true,
                    alert: Some(GENERATED),
                    completes: true,
                    regen: 1,
                    grid: 1,
                    static_after: "finite",
                    ex: "none",
                },
            ),
            (
                "no-params",
                FixtureRow {
                    last: f64::MIN,
                    clock: 0.0,
                    module: true,
                    alert: Some(GENERATED),
                    completes: true,
                    regen: 1,
                    grid: 1,
                    static_after: "finite",
                    ex: "none",
                },
            ),
            (
                "extra-params",
                FixtureRow {
                    last: f64::MIN,
                    clock: 0.0,
                    module: true,
                    alert: Some(GENERATED),
                    completes: true,
                    regen: 1,
                    grid: 1,
                    static_after: "finite",
                    ex: "none",
                },
            ),
        ];
        for (name, row) in rows {
            let line = fixture_row(recording, name);
            // The recorded counts and the exception: the regeneration
            // readouts the frame's seam produces and the pin's throw paths
            // leave behind.
            assert_eq!(field(line, "regen="), Some(row.regen.to_string()), "{name}");
            assert_eq!(field(line, "grid="), Some(row.grid.to_string()), "{name}");
            assert_eq!(
                field(line, "static=").as_deref(),
                Some(row.static_after),
                "{name}"
            );
            assert_eq!(field(line, "ex=").as_deref(), Some(row.ex), "{name}");
            // The verdict the cooldown answers, from the row's own pre
            // state and module registration.
            let clock = Stepped::new(row.clock);
            let mut cooldown = MapRegenCooldown::with_clock(Stepped::clock(&clock));
            cooldown.set_last_for_test(row.last);
            let verdict = cooldown.begin(row.module);
            let alert = match verdict {
                RefreshVerdict::NotAvailable => Some(NOT_AVAILABLE),
                RefreshVerdict::InProgress => Some(IN_PROGRESS),
                RefreshVerdict::Cooldown => Some(COOLDOWN),
                RefreshVerdict::Regenerate { now } => {
                    assert_eq!(now, row.clock, "{name}: the verdict carries the reading");
                    if row.completes {
                        // 11313 ran and returned, 11314 alerted, 11315
                        // stored the command's own `now`.
                        cooldown.complete(now);
                        Some(GENERATED)
                    } else {
                        // The regeneration threw: the frame's alert (11314)
                        // and close (11315) never ran, and the sentinel
                        // 11312 set is what the row leaves up.
                        None
                    }
                }
            };
            assert_eq!(alert, row.alert, "{name}: the verdict's alert");
            // The recorded alert bytes are the constant's UTF-8 with the
            // terminator NUL the pin's `StringToBytes256` appends, and a
            // row that answers nothing recorded no datagram.
            let text = field(line, "text=");
            match row.alert {
                Some(expected) => {
                    let mut wire = expected.as_bytes().to_vec();
                    wire.push(0);
                    assert_eq!(
                        text.as_deref().map(unhex).as_deref(),
                        Some(wire.as_slice()),
                        "{name}: the recorded text"
                    );
                    assert_eq!(field(line, "datagrams=").as_deref(), Some("1"), "{name}");
                }
                None => assert_eq!(
                    text, None,
                    "{name}: a row that answers nothing carries no text"
                ),
            }
            // The static the verdict leaves: the row's recorded class.
            let left = if matches!(verdict, RefreshVerdict::Regenerate { .. }) {
                if row.completes { "finite" } else { "max" }
            } else {
                class_of(cooldown.last)
            };
            assert_eq!(Some(left), field(line, "static=").as_deref(), "{name}");
        }
        // The four rows the cooldown does not decide: the gate's silent
        // refusal and the name decode's other method. Each answers nothing
        // and leaves the static as the row found it.
        for (name, pre, static_after) in [
            ("gate-stranger", "min", "min"),
            ("gate-nil", "min", "min"),
            ("method-nul-nul", "min", "min"),
            ("method-case", "min", "min"),
        ] {
            let line = fixture_row(recording, name);
            assert!(
                line.contains(&format!("pre={pre}")),
                "{name}: the row's pre state"
            );
            assert_eq!(field(line, "datagrams=").as_deref(), Some("0"), "{name}");
            assert_eq!(
                field(line, "static=").as_deref(),
                Some(static_after),
                "{name}"
            );
            assert_eq!(field(line, "ex=").as_deref(), Some("none"), "{name}");
            assert_eq!(field(line, "regen=").as_deref(), Some("0"), "{name}");
            assert_eq!(field(line, "grid=").as_deref(), Some("0"), "{name}");
        }
        // Every case line of the fixture is accounted for: the fifteen
        // decision rows above and the four silent rows.
        let cases = recording
            .lines()
            .filter(|line| line.starts_with("case "))
            .count();
        assert_eq!(cases, 19, "the fixture's case rows");
    }

    /// The fixture's line for one case name.
    fn fixture_row<'a>(recording: &'a str, name: &str) -> &'a str {
        recording
            .lines()
            .find(|line| line.starts_with(&format!("case {name} ")))
            .unwrap_or_else(|| panic!("the fixture has no case {name}"))
    }

    /// One `key=value` field of a fixture row, after the `->`. The value
    /// stops at the next space.
    fn field(line: &str, key: &str) -> Option<String> {
        line.split(" -> ")
            .nth(1)?
            .split_whitespace()
            .find_map(|word| word.strip_prefix(key))
            .map(|value| value.to_owned())
    }

    /// Uppercase hex, the fixture's spelling, back to bytes.
    fn unhex(hex: &str) -> Vec<u8> {
        assert!(hex.len().is_multiple_of(2), "{hex} is not byte-aligned");
        (0..hex.len() / 2)
            .map(|index| {
                u8::from_str_radix(&hex[2 * index..2 * index + 2], 16)
                    .unwrap_or_else(|error| panic!("{hex}: {error}"))
            })
            .collect()
    }

    /// The static's class: the pin's two sentinels or a finite second.
    fn class_of(value: f64) -> &'static str {
        if value == f64::MIN {
            "min"
        } else if value == f64::MAX {
            "max"
        } else {
            "finite"
        }
    }
}
