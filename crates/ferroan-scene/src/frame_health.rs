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
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's frame health: `Scene.GetHealth`'s five stamps and its
//! arithmetic, published by the threads that own the state (Q805).
//!
//! The pin's `Scene.GetHealth` (`Scene.cs` 6038–6115 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) reads five fields and
//! returns an `int` health with `out int flags` and `out string message`.
//! `XmlRpcRegionQueryMethod` (`RemoteAdminPlugin.cs` 1934–1961) is its one
//! caller that answers a remote, and `TimerWatchdog` (`Scene.cs` 6697–6724)
//! the other, which throws the message away and stores the pair in etcd.
//! This module is the five stamps and the arithmetic; the reply's shape is
//! Q690's.
//!
//! # The clock
//!
//! The pin's four stamps are not on one clock. `m_lastFrameTick` is written
//! from `Util.GetTimeStampMS()` (`Scene.cs` 1969–1972), unmasked milliseconds
//! since the performance counter's epoch (`Util.cs` 3685–3688), while
//! `ThreadAlive`'s two (`Scene.cs` 6468–6479) and `m_LastLogin` (`Scene.cs`
//! 3476) are written from `Util.EnvironmentTickCount()`, which is
//! `Environment.TickCount & 0x3fffffff` — a 30-bit value that wraps every
//! 12.4 days (`Util.cs` 3620–3625). `GetHealth` then subtracts all four with
//! `Util.EnvironmentTickCountSubtract` (`Util.cs` 3635–3639), which takes the
//! difference and adds `2^30` to a negative one, so it wraps correctly only
//! against the 30-bit clock. [docs/found/Q805.md](../../../docs/found/Q805.md)
//! records the mismatch; this module puts all five stamps on one monotonic
//! millisecond clock, [`crate::clock_ms`], so the subtraction is the same
//! subtraction over the same epoch and the wrap is the same wrap.
//!
//! # What is not ported
//!
//! `GetHealth` calls `CheckHeartbeat()` (`Scene.cs` 6062, defined
//! 6134–6141) before it reads anything: when the first heartbeat is done and
//! the frame has not ticked for more than [`WATCHDOG_WINDOW_MS`], it calls
//! `Start()`. Nothing is restarted. `Start(bool)` returns at its guard
//! `if (IsRunning) return;` (1651–1652), and `m_isRunning` is written at
//! exactly one place in the whole file — `= true` at 1654, read by the
//! property at 497–501 — so after the first start it is true forever, `Close`
//! never clears it, and every later `Start()` returns at once. The restart
//! block that counts `m_hbRestarts` and calls `Environment.Exit(1)` past ten
//! (1659–1663) is therefore unreachable from `GetHealth` as well as from
//! anywhere else. A stalled frame at the pin stays stalled and answers a low
//! health, and so does here: [`FrameHealth::read`] is pure, the restart
//! itself is left to Q692 (shutdown and restart), which the row puts after
//! this one, and the two read paths agree.
//!
//! The pin's two packet stamps are the LLUDP server's thread aliveness, not
//! traffic: `ThreadAlive(1)` and `ThreadAlive(2)` are the first statement of
//! each iteration of the inbound and outbound packet threads' loops
//! (`LLUDPServer.cs` 1848 and 1894), so they stay fresh within about 4500 ms
//! of each other with no viewer connected. Each region has its own LLUDP
//! server, `AddScene` refusing a second scene (519–524), so its own two
//! threads keep its own stamps and a busy neighbour cannot. Ferroan has no
//! such threads: its datagrams arrive on one read loop that blocks in
//! `recv_from` and leave through the same counting socket, so
//! [`FrameHealth::note_incoming`] and [`FrameHealth::note_outgoing`] are
//! stamped per datagram at the two points that count packets. The circuit
//! server holding the health runs one packet-liveness task while it lives,
//! which writes each direction on that direction's own idle interval — 4500 ms,
//! the pin's inbound take timeout, and 100 ms, the pin's outbound idle sleep —
//! so an idle Ferroan region keeps both bits where the pin's idle region keeps
//! them (Q690).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use crate::motion::clock_ms;

/// `Scene.cs` 6072: the frame tick counts while it is less than this many
/// milliseconds old, and sets [`FLAG_FRAME`].
pub const FRAME_TICK_WINDOW_MS: u64 = 4000;
/// `Scene.cs` 6078 and 6084: an incoming and an outgoing stamp each count
/// while less than this many milliseconds old, setting [`FLAG_INCOMING`] and
/// [`FLAG_OUTGOING`].
pub const PACKET_WINDOW_MS: u64 = 6000;
/// `Scene.cs` 6109: with all three bits set, a login within this many
/// milliseconds adds one to the health and sets no flag.
pub const LOGIN_WINDOW_MS: u64 = 240000;
/// `Scene.cs` 6139: `CheckHeartbeat` calls `Start()` when the frame has not
/// ticked for longer than this, and `Start` returns at its `IsRunning` guard
/// (1651–1652) so nothing is restarted — the module doc says why. Ferroan's
/// frame does not restart either, so nothing reads this; it is named so the
/// number the pin carries is on record beside the one it does not have (Q692
/// owns the restart).
pub const WATCHDOG_WINDOW_MS: u64 = 5000;

/// `Scene.cs` 6057: the health starts at 1, "we're up", before any bit is
/// tested.
pub const HEALTH_UP: i32 = 1;
/// `Scene.cs` 6064–6070: the health the pin answers while the region is still
/// starting — the first heartbeat has not run, or neither packet stamp has
/// ever been written.
pub const HEALTH_STARTING: i32 = 0;
/// `Scene.cs` 6075: the frame ticked inside [`FRAME_TICK_WINDOW_MS`].
pub const FLAG_FRAME: i32 = 1;
/// `Scene.cs` 6081: an incoming stamp inside [`PACKET_WINDOW_MS`].
pub const FLAG_INCOMING: i32 = 2;
/// `Scene.cs` 6087: an outgoing stamp inside [`PACKET_WINDOW_MS`].
pub const FLAG_OUTGOING: i32 = 4;
/// `Scene.cs` 6104: the gate on the login bonus — all three bits at once.
pub const FLAG_ALL: i32 = 7;

/// One health readout: the pin's three answers to `GetHealth`.
///
/// `message` is the pin's `out string message`, which `Scene.cs` 6060 sets to
/// `String.Empty` and never writes again on any path — the four returns at
/// 6069, 6105, 6112 and 6114 are all after that assignment, and the method has
/// no other write to it. It is carried here so a reply compares all three
/// values the pin answers rather than two, and it is always empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealthReadout {
    /// The pin's return value: [`HEALTH_STARTING`], or [`HEALTH_UP`]
    /// (`Scene.cs` 6057) plus one per fresh bit (6072–6088, three of them) plus
    /// one for a login inside [`LOGIN_WINDOW_MS`] (6109–6110), so 0 through 5.
    /// The pin's own doc block at 6040–6056 stops at 5 and says so, which is
    /// what `every_stamp_fresh_reads_the_highest_health` asserts and what
    /// [docs/found/Q805.md](../../../docs/found/Q805.md) records.
    pub health: i32,
    /// The pin's `out int flags`: [`FLAG_FRAME`], [`FLAG_INCOMING`] and
    /// [`FLAG_OUTGOING`], 0 through 7.
    pub flags: i32,
    /// The pin's `out string message`, always empty (`Scene.cs` 6060).
    pub message: &'static str,
}

/// The five stamps `Scene.GetHealth` reads, published by the threads that own
/// them and read by whoever answers a query.
///
/// `m_firstHeartbeat` (`Scene.cs` 504) and `m_lastFrameTick` (407) belong to
/// the frame thread, which writes the first at the tail of its first frame
/// (1964) and the second at the tail of every one (1971–1972). `m_LastLogin`
/// (445) is written at the tail of `AddNewAgent` (3476), which here is the
/// frame's root arrival and the created NPC's seat, the two doors that reach it.
/// `m_lastIncoming` (447) and `m_lastOutgoing` (448)
/// are written by `ThreadAlive` from the LLUDP packet threads (6468–6479), and
/// here by the circuit's counting socket on each datagram in each direction and
/// by the circuit server's packet-liveness task on each direction's idle
/// interval, so a region that moves no packet still keeps both stamps.
///
/// Every stamp is milliseconds on [`clock_ms`]'s monotonic clock, and 0 means
/// never written — the pin's own reading of a zero stamp, which is what makes
/// its "still starting" branch at 6064 possible. A stamp written in the first
/// millisecond of the process reads 0 too, on both sides.
#[derive(Debug, Default)]
pub struct FrameHealth {
    /// `Scene.cs` 504, `private bool m_firstHeartbeat = true`.
    first_heartbeat: AtomicBool,
    /// `Scene.cs` 407, `private int m_lastFrameTick`.
    last_frame_tick: AtomicU64,
    /// `Scene.cs` 447, `private int m_lastIncoming`.
    last_incoming: AtomicU64,
    /// `Scene.cs` 448, `private int m_lastOutgoing`.
    last_outgoing: AtomicU64,
    /// `Scene.cs` 445, `private int m_LastLogin`.
    last_login: AtomicU64,
}

impl FrameHealth {
    /// A region that has not ticked and has seen no packet and no login: the
    /// state every field starts at, `m_firstHeartbeat` true (504) and the four
    /// stamps zero (`m_lastIncoming` and `m_lastOutgoing` explicitly at
    /// `Scene.cs` 877–878, the other two by the field's own default).
    #[must_use]
    pub fn new() -> Self {
        Self {
            first_heartbeat: AtomicBool::new(true),
            last_frame_tick: AtomicU64::new(0),
            last_incoming: AtomicU64::new(0),
            last_outgoing: AtomicU64::new(0),
            last_login: AtomicU64::new(0),
        }
    }

    /// Milliseconds on the scene's monotonic clock, the clock every stamp is
    /// written on.
    pub fn now() -> u64 {
        clock_ms(Instant::now())
    }

    /// `Scene.cs` 1964 and 1971–1972: the tail of one frame. The first frame
    /// clears `m_firstHeartbeat` and every frame writes `m_lastFrameTick`, so
    /// one call carries both.
    pub fn note_frame(&self, now_ms: u64) {
        self.last_frame_tick.store(now_ms, Ordering::Release);
        self.first_heartbeat.store(false, Ordering::Release);
    }

    /// `Scene.cs` 6468–6479, case 1: `ThreadAlive(1)`, the LLUDP inbound
    /// packet thread's stamp. Here it is the counting socket's receive.
    pub fn note_incoming(&self, now_ms: u64) {
        self.last_incoming.store(now_ms, Ordering::Release);
    }

    /// `Scene.cs` 6468–6479, case 2: `ThreadAlive(2)`, the LLUDP outbound
    /// packet thread's stamp. Here it is the counting socket's send.
    pub fn note_outgoing(&self, now_ms: u64) {
        self.last_outgoing.store(now_ms, Ordering::Release);
    }

    /// `Scene.cs` 3476: `m_LastLogin`, stamped at the tail of `AddNewAgent`
    /// when a user has logged into the scene. Here it is the frame's root
    /// arrival, and only for an agent the scene did not already hold, and the
    /// created NPC's seat — `NPCModule.cs` 228 reaches the same `AddNewAgent`,
    /// and the create has already proved its id is held by no presence. The two
    /// sites, and why neither carries the other's guard, are `frame.rs`'s two
    /// comments at the two writes.
    pub fn note_login(&self, now_ms: u64) {
        self.last_login.store(now_ms, Ordering::Release);
    }

    /// Read the health now, on the live clock.
    pub fn read(&self) -> HealthReadout {
        self.read_at(Self::now())
    }

    /// `Scene.GetHealth`'s arithmetic (`Scene.cs` 6057–6114) at `now_ms`, the
    /// five stamps read as they stand.
    ///
    /// The age of a stamp is `now_ms` minus it, wrapping — the pin's
    /// `EnvironmentTickCountSubtract` (`Util.cs` 3635–3639), whose negative
    /// difference becomes a large positive one and so reads as stale, which is
    /// the same answer a future stamp gets here. A stamp never written reads
    /// 0 and is therefore as stale as the clock allows, except in the two-zero
    /// branch below, which tests the value and not the age.
    pub fn read_at(&self, now_ms: u64) -> HealthReadout {
        let mut health = HEALTH_UP;
        let mut flags = 0;
        // `Scene.cs` 6062: `CheckHeartbeat()` is not ported (the module's doc).
        //
        // `Scene.cs` 6064–6070: still starting. The pin's own comment (6067–
        // 6068) says 0 "can't happen another way, since to get here, we must
        // be able to accept http connections".
        let first_heartbeat = self.first_heartbeat.load(Ordering::Acquire);
        let last_incoming = self.last_incoming.load(Ordering::Acquire);
        let last_outgoing = self.last_outgoing.load(Ordering::Acquire);
        if first_heartbeat || (last_incoming == 0 && last_outgoing == 0) {
            return HealthReadout {
                health: HEALTH_STARTING,
                flags,
                message: "",
            };
        }
        // `Scene.cs` 6072–6076.
        if age(now_ms, self.last_frame_tick.load(Ordering::Acquire)) < FRAME_TICK_WINDOW_MS {
            health += 1;
            flags |= FLAG_FRAME;
        }
        // `Scene.cs` 6078–6082.
        if age(now_ms, last_incoming) < PACKET_WINDOW_MS {
            health += 1;
            flags |= FLAG_INCOMING;
        }
        // `Scene.cs` 6084–6088.
        if age(now_ms, last_outgoing) < PACKET_WINDOW_MS {
            health += 1;
            flags |= FLAG_OUTGOING;
        }
        // `Scene.cs` 6104–6105: the login bonus is considered only when all
        // three bits are set.
        if flags != FLAG_ALL {
            return HealthReadout {
                health,
                flags,
                message: "",
            };
        }
        // `Scene.cs` 6109–6114. The pin's `else return health` and its final
        // `return health` are the same value, so the bonus is the only
        // difference and one test carries both arms.
        if age(now_ms, self.last_login.load(Ordering::Acquire)) < LOGIN_WINDOW_MS {
            health += 1;
        }
        HealthReadout {
            health,
            flags,
            message: "",
        }
    }

    /// The five stamps as written, for a readout's own record and for the
    /// tests that pin one. Not the pin's: `GetHealth` answers the three values
    /// above and nothing else.
    #[must_use]
    pub fn stamps(&self) -> HealthStamps {
        HealthStamps {
            first_heartbeat: self.first_heartbeat.load(Ordering::Acquire),
            last_frame_tick: self.last_frame_tick.load(Ordering::Acquire),
            last_incoming: self.last_incoming.load(Ordering::Acquire),
            last_outgoing: self.last_outgoing.load(Ordering::Acquire),
            last_login: self.last_login.load(Ordering::Acquire),
        }
    }

    /// Write all five stamps, for a test that pins a state the pin's own
    /// fields reach through reflection. The frame thread and the circuit are
    /// the only production writers.
    pub fn set_stamps(&self, stamps: HealthStamps) {
        self.first_heartbeat
            .store(stamps.first_heartbeat, Ordering::Release);
        self.last_frame_tick
            .store(stamps.last_frame_tick, Ordering::Release);
        self.last_incoming
            .store(stamps.last_incoming, Ordering::Release);
        self.last_outgoing
            .store(stamps.last_outgoing, Ordering::Release);
        self.last_login.store(stamps.last_login, Ordering::Release);
    }
}

/// The five stamps as a value, beside [`FrameHealth::stamps`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HealthStamps {
    /// `Scene.cs` 504, `m_firstHeartbeat`.
    pub first_heartbeat: bool,
    /// `Scene.cs` 407, `m_lastFrameTick`.
    pub last_frame_tick: u64,
    /// `Scene.cs` 447, `m_lastIncoming`.
    pub last_incoming: u64,
    /// `Scene.cs` 448, `m_lastOutgoing`.
    pub last_outgoing: u64,
    /// `Scene.cs` 445, `m_LastLogin`.
    pub last_login: u64,
}

/// `Util.EnvironmentTickCountSubtract` (`Util.cs` 3635–3639) over one
/// monotonic millisecond clock: the difference, wrapping, so a stamp ahead of
/// `now_ms` reads as a large age and not as a negative one.
fn age(now_ms: u64, stamp: u64) -> u64 {
    now_ms.wrapping_sub(stamp)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read instant far enough past zero for every window to be subtracted
    /// from it: the longest is [`LOGIN_WINDOW_MS`], 240000.
    const NOW: u64 = 1_000_000;

    /// Every stamp fresh: the pin answers 5 with all three flags, the login
    /// bonus included (`Scene.cs` 6057, 6072–6088, 6109–6110). Five is the
    /// highest the arithmetic reaches — 1 to start, one per bit, one for the
    /// bonus — and the doc block at 6040–6056 stops at 5.
    #[test]
    fn every_stamp_fresh_reads_the_highest_health() {
        let health = FrameHealth::new();
        health.set_stamps(HealthStamps {
            first_heartbeat: false,
            last_frame_tick: 1000,
            last_incoming: 1000,
            last_outgoing: 1000,
            last_login: 1000,
        });
        assert_eq!(
            health.read_at(1000),
            HealthReadout {
                health: 5,
                flags: 7,
                message: "",
            }
        );
    }

    /// A region that has not ticked: the pin's "still starting" branch
    /// (`Scene.cs` 6064–6070), which answers 0 with no flags however fresh the
    /// two packet stamps are.
    #[test]
    fn the_first_heartbeat_reads_zero() {
        let health = FrameHealth::new();
        health.set_stamps(HealthStamps {
            first_heartbeat: true,
            last_frame_tick: 5000,
            last_incoming: 5000,
            last_outgoing: 5000,
            last_login: 5000,
        });
        assert_eq!(health.read_at(5000).health, HEALTH_STARTING);
        assert_eq!(health.read_at(5000).flags, 0);
    }

    /// Neither packet stamp ever written: the same branch through its second
    /// term (`Scene.cs` 6064), with the frame fresh. This is the face a region
    /// with no viewer and no circuit traffic shows until the first datagram.
    #[test]
    fn two_unwritten_packet_stamps_read_zero() {
        let health = FrameHealth::new();
        health.set_stamps(HealthStamps {
            first_heartbeat: false,
            last_frame_tick: 900,
            last_incoming: 0,
            last_outgoing: 0,
            last_login: 900,
        });
        assert_eq!(health.read_at(900).health, HEALTH_STARTING);
    }

    /// One packet stamp written is enough to leave the branch: the pin tests
    /// `&&`, not `||` (`Scene.cs` 6064). The unwritten stamp then reads by its
    /// age, which at this clock is older than the packet window, so the bit
    /// stays clear (`Scene.cs` 6084).
    #[test]
    fn one_written_packet_stamp_leaves_the_starting_branch() {
        let health = FrameHealth::new();
        health.set_stamps(HealthStamps {
            first_heartbeat: false,
            last_frame_tick: NOW,
            last_incoming: NOW,
            last_outgoing: 0,
            last_login: 0,
        });
        let readout = health.read_at(NOW);
        assert_eq!(readout.health, 3, "up, frame and incoming");
        assert_eq!(readout.flags, FLAG_FRAME | FLAG_INCOMING);
    }

    /// The three windows are exclusive at their own bound: `<` and not `<=`
    /// (`Scene.cs` 6072, 6078, 6084, 6109). One millisecond past each bound
    /// drops the bit, and a window one millisecond inside keeps it.
    #[test]
    fn each_window_is_exclusive_at_its_bound() {
        let fresh = HealthStamps {
            first_heartbeat: false,
            last_frame_tick: NOW,
            last_incoming: NOW,
            last_outgoing: NOW,
            last_login: NOW,
        };
        // The frame window: 3999 inside, 4000 outside.
        let health = FrameHealth::new();
        health.set_stamps(HealthStamps {
            last_frame_tick: NOW - (FRAME_TICK_WINDOW_MS - 1),
            ..fresh
        });
        assert_eq!(health.read_at(NOW).flags & FLAG_FRAME, FLAG_FRAME);
        health.set_stamps(HealthStamps {
            last_frame_tick: NOW - FRAME_TICK_WINDOW_MS,
            ..fresh
        });
        assert_eq!(health.read_at(NOW).flags & FLAG_FRAME, 0);
        // The two packet windows: 5999 inside, 6000 outside.
        health.set_stamps(HealthStamps {
            last_incoming: NOW - (PACKET_WINDOW_MS - 1),
            ..fresh
        });
        assert_eq!(health.read_at(NOW).flags & FLAG_INCOMING, FLAG_INCOMING);
        health.set_stamps(HealthStamps {
            last_incoming: NOW - PACKET_WINDOW_MS,
            ..fresh
        });
        assert_eq!(health.read_at(NOW).flags & FLAG_INCOMING, 0);
        health.set_stamps(HealthStamps {
            last_outgoing: NOW - (PACKET_WINDOW_MS - 1),
            ..fresh
        });
        assert_eq!(health.read_at(NOW).flags & FLAG_OUTGOING, FLAG_OUTGOING);
        health.set_stamps(HealthStamps {
            last_outgoing: NOW - PACKET_WINDOW_MS,
            ..fresh
        });
        assert_eq!(health.read_at(NOW).flags & FLAG_OUTGOING, 0);
        // The login window: 239999 inside, 240000 outside, and only with all
        // three bits set (`Scene.cs` 6104–6110).
        health.set_stamps(HealthStamps {
            last_login: NOW - (LOGIN_WINDOW_MS - 1),
            ..fresh
        });
        assert_eq!(health.read_at(NOW).health, 5);
        health.set_stamps(HealthStamps {
            last_login: NOW - LOGIN_WINDOW_MS,
            ..fresh
        });
        assert_eq!(health.read_at(NOW).health, 4);
    }

    /// The login bonus needs all three bits (`Scene.cs` 6104–6105): a fresh
    /// login with the frame stale adds nothing, and the health stays at the
    /// one the pin starts at plus the bits it did get.
    #[test]
    fn the_login_bonus_needs_all_three_bits() {
        let health = FrameHealth::new();
        health.set_stamps(HealthStamps {
            first_heartbeat: false,
            last_frame_tick: 0,
            last_incoming: 100_000,
            last_outgoing: 100_000,
            last_login: 100_000,
        });
        let readout = health.read_at(100_000);
        assert_eq!(readout.flags, FLAG_INCOMING | FLAG_OUTGOING);
        assert_eq!(readout.health, HEALTH_UP + 2, "no frame bit, no bonus");
    }

    /// A stamp never written is as stale as the clock allows, and a stamp ahead
    /// of the clock is too: `EnvironmentTickCountSubtract`'s negative
    /// difference becomes a large positive one (`Util.cs` 3635–3639), which is
    /// what [`age`] reproduces by wrapping.
    #[test]
    fn an_unwritten_or_future_stamp_reads_stale() {
        // A zero stamp is stale once the clock has passed the window: the age
        // is the clock itself, which is what makes the pin's `== 0` test and
        // its age test two different questions (`Scene.cs` 6064 against 6078).
        assert!(age(LOGIN_WINDOW_MS + 1, 0) > LOGIN_WINDOW_MS);
        assert!(age(LOGIN_WINDOW_MS + 2, 1) > LOGIN_WINDOW_MS);
        let health = FrameHealth::new();
        health.set_stamps(HealthStamps {
            first_heartbeat: false,
            last_frame_tick: 1000,
            last_incoming: 1000,
            last_outgoing: 1000,
            last_login: 1000,
        });
        // Every stamp in the future of the read: the wrap reads as a large age,
        // so no bit, and the health the pin starts at.
        assert_eq!(health.read_at(0).health, HEALTH_UP);
        assert_eq!(health.read_at(0).flags, 0);
        // The same four stamps read at the clock they were written on are the
        // highest the arithmetic reaches.
        assert_eq!(health.read_at(1000).health, 5);
    }

    /// `note_frame` carries both writes the pin makes at the tail of a frame
    /// (`Scene.cs` 1964 and 1971–1972), so one call moves a region out of the
    /// starting branch and onto the frame bit.
    #[test]
    fn note_frame_clears_the_first_heartbeat_and_stamps_the_tick() {
        let health = FrameHealth::new();
        assert_eq!(health.read().health, HEALTH_STARTING);
        health.note_frame(77);
        let stamps = health.stamps();
        assert!(!stamps.first_heartbeat);
        assert_eq!(stamps.last_frame_tick, 77);
    }

    /// The message is empty on every path, which is the pin's one assignment
    /// to it (`Scene.cs` 6060) and the reason a reply compares it at all.
    #[test]
    fn the_message_is_empty_on_every_path() {
        let health = FrameHealth::new();
        for stamps in [
            HealthStamps::default(),
            HealthStamps {
                first_heartbeat: false,
                last_frame_tick: 5,
                last_incoming: 5,
                last_outgoing: 5,
                last_login: 5,
            },
        ] {
            health.set_stamps(stamps);
            assert_eq!(health.read_at(5).message, "");
        }
    }
}
