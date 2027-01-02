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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q634's bot navigation: the points a bot walks to, the follow
//! it runs between them, and the stops that end either.
//!
//! Q795c moved this group out of `crate::frame`'s `impl Scene` and edited no
//! body, so a feature that edits one of these methods lands here and not in
//! `frame.rs`, and a merge that changes one lands here too. The banner and the
//! comment under it came with the group. The split command runs only against
//! an unsplit `frame.rs`: once the move has landed, main's `frame.rs` declares
//! this module and the command refuses it, so a later round resolves in the
//! child modules, or restores the `frame.rs` from before the declarations
//! landed and re-runs `banners all`. A method the move took out is
//! `pub(super)`, which is the visibility a private method of `crate::frame`
//! had before the move: the frame module and its descendants, and no one else.
//! The measurement behind the split and the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

impl Scene {
    // ── Q634 (P5.46): bot navigation points and follow ─────────────────────

    /// `BotManager.SetBotNavigationPoints` (`BotManager.cs` 620–647): the
    /// navigation door's body. The gate runs first (623–624), as the remove
    /// door reads it: `GetBot` (267–274), then `CheckPermissions`
    /// (276–282) over `NPCModule.cs` 451–467 and 482–486 — a record the
    /// session does not hold, an NPC the module does not hold (the state
    /// Q628's delete door leaves) and a caller the predicate refuses all
    /// answer here, and the pin's door records nothing for any of them.
    ///
    /// Then the bound Ferroan charges and the pin does not read (628–629 keep
    /// both lists as given): past it the set is refused whole, the record is
    /// left as it was, and `region.bot-nav-points` reports the length that
    /// breached under `bot.navigation`. An admitted set runs `StopAllMovement`
    /// (626), stores the lists and the reset index (628–631), resolves the
    /// options (633–643) and sends the bot at the first node when the list is
    /// not empty (645–646).
    pub(super) fn set_bot_navigation_points(
        &mut self,
        bot: Uuid,
        input: &crate::bot::BotNavigation,
        owner: Uuid,
        map: Option<&Heightmap>,
    ) -> bool {
        let Some(record) = self.bots.record(bot) else {
            return false;
        };
        if !self.npcs.contains_key(&bot) {
            return false;
        }
        if !crate::bot::permits(bot, record.owner, owner) {
            return false;
        }
        if !crate::bot::nav_lists_within_bound(
            input.points.len(),
            input.modes.len(),
            crate::bot::NAV_ROUTE,
        ) {
            return false;
        }
        // 626: `StopAllMovement` — the follow state, the waypoint state and
        // the move in flight all clear before the new list is stored.
        self.stop_all_movement(bot);
        // 628–631: the waypoint list, the parallel modes and the reset index.
        // 633–643: `BOT_MOVEMENT_TYPE` (0) at the integer 1 repeats the path,
        // and `BOT_MOVEMENT_TELEPORT_AFTER` (1) at an integer or float is the
        // seconds times 1000, the 60 s default (636, 166) standing for
        // anything else. The pin keeps the dictionary itself on the record
        // (630) and nothing reads it back; Ferroan keeps the two resolved
        // fields and drops the map (docs/found/Q634.md).
        let (follow_indefinitely, teleport_after_ms) = crate::bot::read_nav_options(&input.options);
        if let Some(record) = self.bots.record_mut(bot) {
            record.nav_points = Some(input.points.clone());
            record.nav_modes = input.modes.clone();
            record.nav_index = 0;
            record.nav_follow_indefinitely = follow_indefinitely;
            record.nav_teleport_after_ms = teleport_after_ms;
        }
        // 645–646: a non-empty list sends the bot at its first node; an empty
        // one stores and waits for the next set, as the pin's does.
        if !input.points.is_empty() {
            self.move_to_next_nav_point(bot, map);
        }
        true
    }

    /// `BotManager.StartFollowingAvatar` (`BotManager.cs` 1082–1105): the
    /// follow door's body. The gate answers `BotNotFound` (1085–1086) as above;
    /// the pin's second refusal (1088–1089) is the record's missing scene,
    /// which Ferroan's one-region frame never answers (Q631), and the target's
    /// missing seat answers `UserNotFound` (1091–1092). An admitted start runs
    /// `StopAllMovement` (1094), marks the record following and resolves the
    /// options (1096–1101, `ReadFollowOptions` 1116–1142), resets the
    /// beside-avatar and jump state (1100–1101) and runs the first
    /// `FollowStep` (1103). The pin keeps the options dictionary on the record
    /// (1098) and nothing reads it back, as with the navigation options;
    /// Ferroan keeps the resolved fields.
    pub(super) fn start_following_avatar(
        &mut self,
        bot: Uuid,
        target: Uuid,
        options: &crate::bot::BotOptions,
        owner: Uuid,
        map: Option<&Heightmap>,
    ) -> crate::bot::BotMovementResult {
        let Some(record) = self.bots.record(bot) else {
            return crate::bot::BotMovementResult::BotNotFound;
        };
        if !self.npcs.contains_key(&bot) || !crate::bot::permits(bot, record.owner, owner) {
            return crate::bot::BotMovementResult::BotNotFound;
        }
        if !self.presences.contains_key(&target) {
            return crate::bot::BotMovementResult::UserNotFound;
        }
        // 1094: `StopAllMovement` — whatever navigation the bot ran, it ends
        // here, and a follow already running restarts from a clear record.
        self.stop_all_movement(bot);
        // 1096–1101: the follow state and the option read. The pin writes
        // `FollowTarget` and the three groups of resolved fields in these
        // statements; the order between them is not observable.
        let settings = crate::bot::follow_settings(options);
        if let Some(record) = self.bots.record_mut(bot) {
            record.is_following = true;
            record.follow_target = target;
            record.follow_allow_running = settings.allow_running;
            record.follow_allow_flying = settings.allow_flying;
            record.follow_allow_jumping = settings.allow_jumping;
            record.follow_needs_sight = settings.needs_sight;
            record.follow_offset = settings.offset;
            record.follow_start_distance = settings.start_distance;
            record.follow_stop_distance = settings.stop_distance;
            record.follow_lost_distance = settings.lost_distance;
            record.follow_at_avatar = false;
            record.follow_jump_attempts = 0;
        }
        // 1103: the first step runs at the door; the poll's follow pass
        // (811–821) runs the rest at each 500 ms tick.
        self.follow_step(bot, map);
        crate::bot::BotMovementResult::Success
    }

    /// `BotManager.StopAllMovement` (`BotManager.cs` 329–343): the clears the
    /// three movement doors run before their own state (626, 1094, 1317) and
    /// the remove door runs before the close (560). The pin's `IsWandering`
    /// clear (339) is here with the rest; its `GetBotScene` null test
    /// (337–342) reads the record's scene, which is this frame and never null
    /// (Q631), so the module's stop runs for every record the frame holds. The
    /// pause flag (75) is not among the clears: a pause survives a new
    /// navigation set, as the pin's does (Q635).
    pub(super) fn stop_all_movement(&mut self, bot: Uuid) {
        if let Some(record) = self.bots.record_mut(bot) {
            record.is_following = false;
            record.follow_target = Uuid::nil();
            record.follow_lost = false;
            record.nav_points = None;
            record.nav_index = 0;
            record.nav_in_flight = false;
            record.nav_waiting = false;
            record.nav_follow_indefinitely = false;
            record.is_wandering = false;
        }
        self.stop_move_to_target(bot);
    }

    /// `NPCModule.StopMoveToTarget` (`NPCModule.cs` 274–292): the module's
    /// dictionary first (278), then the presence (280), then the two writes —
    /// `sp.Velocity = Vector3.Zero` (283), whose setter writes the actor's
    /// target, the tick's velocity and the pose's own
    /// (`ScenePresence.cs` 895–909), and `sp.ResetMoveToTarget()` (284,
    /// 3311–3328), which clears the move, the control flags and settles the
    /// animator for an NPC with no client to reset it. A seated bot is not
    /// refused: the pin stops a seated bot's move the same way. The answer is
    /// whether the module ran it.
    pub(super) fn stop_move_to_target(&mut self, agent: Uuid) -> bool {
        if !self.npcs.contains_key(&agent) {
            return false;
        }
        let Some(avatar) = self.presences.get_mut(&agent) else {
            return false;
        };
        avatar.pose.velocity = [0.0; 3];
        avatar.body.halt_command();
        let now = clock_ms(Instant::now());
        avatar.body.reset_move_to_target(now);
        true
    }

    /// `BotManager.TeleportBot` (`BotManager.cs` 650–659): "Puts the bot at
    /// pos at once, as a BOT_TRAVELMODE_TELEPORT point does." The module's
    /// stop runs first (652), then the seat's two writes (653–658): the
    /// velocity at zero, as `stop_move_to_target` runs it, and
    /// `sp.AbsolutePosition = pos`, whose setter writes the actor's position
    /// and `m_pos` (`ScenePresence.cs` 819–845) — the pose is the read the
    /// arrival test and the packets take. A missing seat leaves the stop above
    /// as all of it, as the pin's null test does. The setter also fires
    /// `TriggerScenePresenceUpdated` (848), which no module subscribes to at
    /// this pin and which Ferroan's teleports do not fire either.
    pub(super) fn teleport_bot(&mut self, bot: Uuid, pos: [f32; 3]) {
        self.stop_move_to_target(bot);
        if let Some(avatar) = self.presences.get_mut(&bot) {
            avatar.pose.velocity = [0.0; 3];
            avatar.body.halt_command();
            avatar.pose.position = pos;
        }
    }

    /// `BotManager.MoveToNextNavPoint` (`BotManager.cs` 672–741): starts the
    /// bot toward node `NavIndex`, or ends the path. The pin's `changingNodes`
    /// argument reports the move on as `BOT_MOVE_UPDATE` (699–700), which is
    /// P5.47b's event and is not posted here; the wait hand-off's
    /// `NavUpdateAfterWait` flag (665, 767) feeds that report alone and is not
    /// kept either. The list's end (675–697) takes the wander branch first
    /// when the record is wandering (677–684, Q635: [`Self::new_wander_path`]
    /// picks a new point and the hold starts it at the next poll), then the
    /// follow-indefinitely loop when the flag is set (685–694: the index
    /// resets, the first point starts at the next poll, so a path of teleports
    /// goes one point at a time), and otherwise reports the move complete
    /// (695) — P5.47b's event, so for a bot with no registered script, as for
    /// every bot here, the path simply ends.
    pub(super) fn move_to_next_nav_point(&mut self, bot: Uuid, map: Option<&Heightmap>) {
        // 674: the pin's null record and null list both answer here, before
        // the end test; the record's `None` list is that null. The end test
        // below cannot stand in for it — a `None` list makes `at_end` false,
        // and only the node read's own `?` would answer, three tests later.
        // 675–697: the list's end.
        let Some(record) = self.bots.record(bot) else {
            return;
        };
        let Some(points) = record.nav_points.as_ref() else {
            return;
        };
        let at_end = record.nav_index >= points.len();
        if at_end {
            // 677–684: the wander branch runs first, as the pin's test order
            // does — a new point is picked instead of reporting the move
            // complete, and the hold makes it start at the next poll, so a
            // wander by teleport goes one point at a time.
            if self
                .bots
                .record(bot)
                .is_some_and(|record| record.is_wandering)
            {
                self.new_wander_path(bot, map);
                // `HoldBot(data, 0, false)` (682): the deadline is the door's
                // own reading, so the next poll's wait pass (763–767) ends the
                // hold and starts the new path's first node.
                if let Some(record) = self.bots.record_mut(bot) {
                    record.nav_waiting = true;
                    record.nav_wait_until = scene_now_ms();
                }
                return;
            }
            // 685–694: the follow-indefinitely loop, when the flag is set and
            // the list is not empty.
            let looping = self.bots.record(bot).is_some_and(|record| {
                record.nav_follow_indefinitely
                    && record
                        .nav_points
                        .as_ref()
                        .is_some_and(|points| !points.is_empty())
            });
            if looping {
                if let Some(record) = self.bots.record_mut(bot) {
                    // 690–692: the loop goes back to the first point and holds
                    // it to the next poll (`HoldBot(data, 0, false)`).
                    record.nav_index = 0;
                    record.nav_waiting = true;
                    record.nav_wait_until = scene_now_ms();
                }
                return;
            }
            // 695–696: `FireMoveComplete` — P5.47b's event.
            return;
        }
        // 702–703: `GetBotScene` — the frame, which is never null here.
        // 705–708: the node and its mode; past the mode list's end the pin
        // falls back to `Walk`.
        let Some((target, mode)) = self.bots.record(bot).and_then(|record| {
            let points = record.nav_points.as_ref()?;
            let target = *points.get(record.nav_index)?;
            let mode = record
                .nav_modes
                .get(record.nav_index)
                .copied()
                .unwrap_or(crate::bot::TravelMode::Walk);
            Some((target, mode))
        }) else {
            return;
        };
        // 710–711: the walk branch's two flags — `noFly` for `Walk` and
        // `Run`, `running` for `Run` alone.
        let no_fly = matches!(
            mode,
            crate::bot::TravelMode::Walk | crate::bot::TravelMode::Run
        );
        let running = mode == crate::bot::TravelMode::Run;
        match mode {
            // 713–720: `Teleport` — the point is written onto the bot at
            // once, the index goes past it (716), the move-on report (718) is
            // P5.47b's, and the next node starts in this call (719), so a
            // path of teleports walks the list in one pass. The recursion is
            // bounded by the waypoint bound, which caps a list at 1024 nodes.
            crate::bot::TravelMode::Teleport => {
                self.teleport_bot(bot, target);
                if let Some(record) = self.bots.record_mut(bot) {
                    record.nav_index += 1;
                }
                self.move_to_next_nav_point(bot, map);
            }
            // 721–729: `Wait` — stand still for the point's X seconds, then
            // go on; the poll's wait pass ends the hold. The seconds ride the
            // point's X (723–727), clamped at zero from below and formed as
            // the pin forms them: `(long)(Math.Max(0f, target.X) * 1000f)`.
            // `Math.Max`'s comparison clamps a NaN X to the zero seconds —
            // the pin's NaN hold is its zero hold, as the `nav-wait-nan`
            // observation records — so the seconds never carry a NaN.
            crate::bot::TravelMode::Wait => {
                self.stop_move_to_target(bot);
                let seconds = if target[0] > 0.0 { target[0] } else { 0.0 };
                // The pin's cast (727's `(long)`) answers what Rust's `as`
                // answers on the observed runtime: a product past the range
                // saturates to the range's end — the `nav-wait-extreme` and
                // `nav-options` cast stages record the pin's whole answers
                // (.NET 10, x64, 2026-12-14, docs/found/Q634.md).
                let milliseconds = (seconds * 1000.0_f32) as i64;
                if let Some(record) = self.bots.record_mut(bot) {
                    // `HoldBot` (662–667): the hold ends at the deadline, and
                    // the pin's sum is unchecked (664). `wrapping_add` is that
                    // sum in a build that would otherwise panic on the
                    // overflow: a saturated maximum plus any nonzero clock
                    // reading wraps the deadline far into the past, and the
                    // hold reads as due at the next poll — as the pin's does.
                    record.nav_waiting = true;
                    record.nav_wait_until = scene_now_ms().wrapping_add(milliseconds);
                    record.nav_index += 1;
                }
            }
            // 730–740: `Walk`, `Run` and `Fly` — the module's move sends the
            // bot, and the record keeps the node the arrival test reads and
            // how the bot was sent, which the pause's resume (1288–1295,
            // Q635) sends again. The pin's elapsed and last-poll stamps
            // (737–738) reset the teleport fallback's clock for the new node:
            // the elapsed at zero and the last poll at this reading, which the
            // poll accumulates from (781–784, Q635).
            _ => {
                self.move_to_target(bot, target, no_fly, true, running, map);
                if let Some(record) = self.bots.record_mut(bot) {
                    record.current_nav_target = target;
                    record.nav_no_fly = no_fly;
                    record.nav_running = running;
                    record.nav_in_flight = true;
                    record.nav_index += 1;
                    // 737–738: the stamps. The pin's sum is unchecked nowhere
                    // here — both are plain assignments — so the zero and the
                    // reading are stored as they are.
                    record.nav_elapsed_ms = 0;
                    record.nav_last_poll = scene_now_ms();
                }
            }
        }
    }

    /// `BotManager.m_navPollTimer`'s fire (`BotManager.cs` 161–162, 190–193,
    /// Q634): the 500 ms arrival poll. The pin runs it on a
    /// `System.Timers.Timer` on a thread-pool thread; the frame's tick stands
    /// in for that clock as it does for every other driver (D6), and each
    /// pass fires at the first tick past its deadline, as `appearance_due`
    /// does for the 500 ms appearance loop.
    pub(super) fn nav_poll_due(&mut self, now: Instant, map: Option<&Heightmap>) {
        if now < self.nav_poll_next {
            return;
        }
        self.nav_poll_next = now + Duration::from_millis(crate::bot::NAV_POLL_INTERVAL_MS);
        self.nav_poll(map);
    }

    /// `BotManager.NavPollTick` (`BotManager.cs` 749–837): the poll. The
    /// in-flight pass (751–809) skips the paused bots (761), ends the waits
    /// that are due, advances the bots that arrived and teleports the bot that
    /// has not reached its node within `NavTeleportAfterMs` (781–802, Q635);
    /// the follow pass (811–821) steps every following bot that is not
    /// paused, and the last statements run Q639's lazy attach
    /// ([`Self::subscribe_collision_bridges`], 823–836). One of the pin's
    /// statements is another row's: the two events the timeout branch raises
    /// (799–800) are the path event's and are not posted. The pin's two
    /// `catch` logs (768–771, 804–808) swallow an advance that failed on a bad
    /// state; nothing in these paths can fail here, and a panic in either pass
    /// stops the region as the timer thread's unhandled exception would.
    pub(super) fn nav_poll(&mut self, map: Option<&Heightmap>) {
        let now = scene_now_ms();
        // 751–757: the in-flight snapshot — every bot walking to a node or
        // held at one. The frame is one thread, so the snapshot and its walk
        // see the state the pin's lock-free pass sees, and a bot another
        // bot's pass changed is answered by its own state when its turn comes.
        let in_flight: Vec<Uuid> = self
            .bots
            .ids()
            .into_iter()
            .filter(|id| {
                self.bots
                    .record(*id)
                    .is_some_and(|record| record.nav_in_flight || record.nav_waiting)
            })
            .collect();
        for bot in in_flight {
            // 761: `MovementPaused` — a paused bot is skipped whole: no wait
            // ends, no arrival is tested, no elapsed time accumulates and no
            // teleport runs. Only `ResumeBotMovement` (1284) clears the flag;
            // `StopAllMovement` (329–343) leaves it, so a pause survives a new
            // navigation set and the skip covers the bot until the resume.
            let paused = self
                .bots
                .record(bot)
                .is_some_and(|record| record.movement_paused);
            if paused {
                continue;
            }
            // 763–773: a due wait ends and the poll moves on; a wait still
            // running is left to a later tick.
            let waiting = self
                .bots
                .record(bot)
                .is_some_and(|record| record.nav_waiting);
            if waiting {
                let due = self
                    .bots
                    .record(bot)
                    .is_some_and(|record| now >= record.nav_wait_until);
                if due {
                    if let Some(record) = self.bots.record_mut(bot) {
                        record.nav_waiting = false;
                    }
                    // 767: `MoveToNextNavPoint(data, data.NavUpdateAfterWait)`
                    // — the flag reports the move-on, P5.47b's event.
                    self.move_to_next_nav_point(bot, map);
                }
                continue;
            }
            // 775–776: a bot whose seat is gone stops being in flight.
            let Some(bot_pos) = self.presences.get(&bot).map(|avatar| avatar.pose.position) else {
                if let Some(record) = self.bots.record_mut(bot) {
                    record.nav_in_flight = false;
                }
                continue;
            };
            // 778–780: the arrival test — the squared horizontal distance to
            // the node against the tolerance's square, `<=` so a bot exactly
            // 1.5 m out has arrived and the vertical offset never counts.
            let target = self
                .bots
                .record(bot)
                .map_or([0.0; 3], |record| record.current_nav_target);
            let arrived =
                crate::bot::arrived_horizontal(bot_pos[0] - target[0], bot_pos[1] - target[1]);
            // 781–783: the elapsed stamps — the time since the last poll joins
            // the node's elapsed count and the last poll moves to this
            // reading. A paused bot never reaches here (761) and a wait ends
            // before it (763–772), so the paused time and the held time stay
            // out of the count; a resume restarts the clock at its own reading
            // (1291), which keeps the paused interval out the same way.
            let timed_out = if let Some(record) = self.bots.record_mut(bot) {
                // The pin's `+=` on a `long` is an unchecked sum (782), as the
                // wait deadline's is (664): `wrapping_add` is that sum in a
                // build that would otherwise panic on the overflow. The
                // difference is a span of one poll's cadence, so the wrap is
                // unreachable; the form matches the deadline's.
                record.nav_elapsed_ms = record
                    .nav_elapsed_ms
                    .wrapping_add(now - record.nav_last_poll);
                record.nav_last_poll = now;
                // 784: the timeout test, `>=` — the elapsed at exactly the
                // teleport-after counts.
                record.nav_elapsed_ms >= record.nav_teleport_after_ms
            } else {
                false
            };
            if arrived {
                // 788–792: arrived — the node is done and the poll moves on,
                // reporting the move-on as P5.47b's event. The stamps above
                // ran first, as the pin's do; a node the advance starts resets
                // them (737–738) and an ended path leaves the bot out of the
                // next poll's list.
                if let Some(record) = self.bots.record_mut(bot) {
                    record.nav_in_flight = false;
                }
                self.move_to_next_nav_point(bot, map);
            } else if timed_out {
                // 793–802: the point the bot has not reached after
                // `NavTeleportAfterMs` is teleported onto — the stop, the
                // velocity at zero and the pose written (798,
                // [`Self::teleport_bot`], 650–659) — and the path moves on
                // from the node after it (801; `NavIndex` is already past the
                // unreached one, 739). The two events the teleport raises
                // (799–800, `BOT_MOVE_FAILED` then `BOT_MOVE_UPDATE`) are
                // P5.47b's and are not posted. The pin's scene test (798) is
                // this frame, never null (Q631).
                if let Some(record) = self.bots.record_mut(bot) {
                    record.nav_in_flight = false;
                }
                let unreached = self
                    .bots
                    .record(bot)
                    .map_or([0.0; 3], |record| record.current_nav_target);
                self.teleport_bot(bot, unreached);
                self.move_to_next_nav_point(bot, map);
            }
        }
        // 811–821: the follow pass — every following bot that is not paused
        // steps once per poll (813's `!d.MovementPaused`, Q635). The pin
        // collects the list under its lock and steps each in turn, an
        // exception logged and the bot left for the next tick; nothing in
        // `follow_step` can fail here.
        let following: Vec<Uuid> = self
            .bots
            .ids()
            .into_iter()
            .filter(|id| {
                self.bots
                    .record(*id)
                    .is_some_and(|record| record.is_following && !record.movement_paused)
            })
            .collect();
        for bot in following {
            self.follow_step(bot, map);
        }
        // 823–836: the collision bridge's lazy attach (Q639) — every record
        // that holds a host and no bridge is collected and then subscribed, a
        // bot the subscription refuses staying in that state for the next tick.
        self.subscribe_collision_bridges();
    }

    /// `BotManager.FollowStep` (`BotManager.cs` 1156–1242): one step of
    /// following, which the poll's follow pass runs at each 500 ms tick
    /// (811–821) and `StartFollowingAvatar` runs once at the door (1103).
    /// Closer than the stop distance — the start distance once the bot has
    /// stopped — it stops beside the avatar (1179–1192); a target with no
    /// seat, or a child agent standing in another region, raises the lost flag
    /// once (1162–1171); sight and lost distance raise it again and sight
    /// ends the step (1195–1207); otherwise the bot is sent toward the avatar
    /// plus the offset (1238–1239), flying when the avatar flies or the climb
    /// decided to fly, running when the avatar runs and running is allowed.
    /// The climb logic (1209–1236) is Halcyon's counters and height rules;
    /// the `BOT_MOVE_AVATAR_LOST` the lost branches raise (1168, 1202) is
    /// P5.47b's event and is not posted, and the jump impulse (1240–1241) has
    /// no actor to raise it on.
    ///
    /// The reads are copies: the pin's `AbsolutePosition` and flag getters
    /// read the same state they hold, and the step's own door calls write the
    /// bot and never what the reads took, so nothing between them can change.
    pub(super) fn follow_step(&mut self, bot: Uuid, map: Option<&Heightmap>) {
        // 1158–1160: the scene and the bot's seat; either missing answers.
        // The scene is the frame (Q631), and the seat's absence is here as
        // the pin's null `GetBotSP` is.
        let Some(record) = self.bots.record(bot).cloned() else {
            return;
        };
        let Some(bot_avatar) = self.presences.get(&bot) else {
            return;
        };
        let bot_pos = bot_avatar.pose.position;
        let bot_colliding = bot_avatar.body.is_colliding();
        // 1219: `bot.Appearance.AvatarHeight`, the clearance the climb's
        // sight test reads — the NPC seat's look height, as the move door
        // reads it (Q629).
        let bot_height = bot_avatar
            .npc
            .as_ref()
            .map_or(CHILD_DEFAULT_HEIGHT, |seat| seat.look.height);
        // 1162–1163: the target's seat. A missing seat and a child agent —
        // which stands in another region — are the pin's one test.
        let target = self.presences.get(&record.follow_target).map(|avatar| {
            (
                avatar.pose.position,
                avatar.body.is_child(),
                avatar.body.flying(),
                avatar.body.always_run(),
            )
        });
        let Some((target_seat, target_child, target_flying, target_running)) = target else {
            self.follow_lost_step(bot, &record);
            return;
        };
        if target_child {
            self.follow_lost_step(bot, &record);
            return;
        }
        // 1173–1177: the offset, the clamp and the distance, as the pin forms
        // them: the target's seat plus `FollowOffset`, X and Y clamped into
        // the region (1175–1176, `RegionSizeX/Y` — the frame's extent, as the
        // move door's clamp reads it), and the 3D distance from the bot.
        let (extent_x, extent_y) = match map {
            Some(map) => (map.width() as f32, map.height() as f32),
            None => (walk::DEFAULT_EXTENT, walk::DEFAULT_EXTENT),
        };
        let mut target_pos = [
            target_seat[0] + record.follow_offset[0],
            target_seat[1] + record.follow_offset[1],
            target_seat[2] + record.follow_offset[2],
        ];
        target_pos[0] = target_pos[0].clamp(0.0, extent_x);
        target_pos[1] = target_pos[1].clamp(0.0, extent_y);
        let distance = distance3(target_pos, bot_pos);
        // 1179–1192: closer than the stop distance — the start distance once
        // the bot has stopped — it stops beside the avatar. The test is `<`,
        // as the pin's is, and a bot that stops lands when it had to fly and
        // the avatar does not fly (1186–1187).
        let mut follow_at_avatar = record.follow_at_avatar;
        let mut jump_attempts = record.follow_jump_attempts;
        let close_enough = if follow_at_avatar {
            record.follow_start_distance
        } else {
            record.follow_stop_distance
        };
        if distance < close_enough {
            if !follow_at_avatar {
                // 1184: the module's stop ends the move in flight.
                self.stop_move_to_target(bot);
                if jump_attempts > 0
                    && !(record.follow_allow_flying && target_flying)
                    && let Some(avatar) = self.presences.get_mut(&bot)
                {
                    avatar.body.set_flying(false);
                }
                jump_attempts = 0;
            }
            follow_at_avatar = true;
            self.store_follow(bot, record.follow_lost, follow_at_avatar, jump_attempts);
            return;
        }
        follow_at_avatar = false;
        // 1195–1207: the lost test. `outOfSight` reads the sight requirement
        // first and the scene second, as the pin's `&&` does; `tooFar` keeps
        // following (the pin's comment at 1150–1152 says Halcyon's did), and
        // only sight ends the step.
        let mut follow_lost = record.follow_lost;
        let out_of_sight =
            record.follow_needs_sight && self.something_between(bot_pos, target_pos, 0.0);
        let too_far = distance > record.follow_lost_distance;
        if out_of_sight || too_far {
            if !follow_lost {
                follow_lost = true;
                // 1168, 1202: `FireAvatarLost` — P5.47b's event.
            }
            if out_of_sight {
                self.store_follow(bot, follow_lost, follow_at_avatar, jump_attempts);
                return;
            }
        } else {
            follow_lost = false;
        }
        // 1209–1236: the flight and climb decision, with Halcyon's counters.
        let mut fly = record.follow_allow_flying && target_flying;
        let mut jump = false;
        let dz = target_pos[2] - bot_pos[2];
        if !fly && (dz > 0.25 || jump_attempts > 5) {
            if jump_attempts > 5 || dz > 3.0 {
                // 1214–1218: a great height, or six failed attempts, flies —
                // when flying is allowed.
                if jump_attempts <= 5 {
                    jump_attempts = 6;
                }
                if record.follow_allow_flying {
                    fly = true;
                }
            } else if !record.follow_allow_jumping
                || !self.something_between(bot_pos, target_pos, bot_height)
            {
                // 1219–1223: jumping is refused or something tall stands in
                // the way, so the bot walks at a point just above its own
                // height and the counter steps down. The pin's decrement is
                // unchecked (1221): `wrapping_sub` is that decrement in a
                // build that would otherwise panic on the overflow, the way
                // the wait deadline's `wrapping_add` is the pin's unchecked
                // sum (664).
                jump_attempts = jump_attempts.wrapping_sub(1);
                target_pos[2] = bot_pos[2] + 0.15;
            } else {
                // 1224–1230: the jump attempt, counted up from zero.
                if jump_attempts < 0 {
                    jump_attempts = 0;
                }
                jump_attempts += 1;
                // 1228–1229: Halcyon's walkTo jumped when the point was
                // within 2 m across and more than 1.5 m up.
                jump = (target_pos[0] - bot_pos[0]).abs() < 2.0
                    && (target_pos[1] - bot_pos[1]).abs() < 2.0
                    && dz > 1.5;
            }
        } else if !fly {
            // 1232–1236: level or below — a deep drop flies when flying is
            // allowed, and the counter steps down either way. The pin's
            // decrement here is unchecked too (1235), as 1221's is.
            if dz < -3.0 && record.follow_allow_flying {
                fly = true;
            }
            jump_attempts = jump_attempts.wrapping_sub(1);
        }
        // 1238–1239: the move sends the bot at the target — flying when it
        // flies or the climb decided to fly (`noFly` and `landAtTarget` both
        // `!fly`, as the pin's one argument pair does), running when the
        // avatar runs and running is allowed.
        let run = record.follow_allow_running && target_running;
        self.move_to_target(bot, target_pos, !fly, !fly, run, map);
        // 1240–1241: `if (jump && bot.IsColliding)
        // bot.PhysicsActor?.AvatarJump(FOLLOW_JUMP_IMPULSE);` — Ferroan's NPC
        // walks on the stand-in, which has no physics actor and whose jump
        // impulse does nothing. Q981 wires the other `Jump(9.4f)`, the
        // viewer's own, which the animator reports off a presence's movement
        // animation; this one is the bot's own call and would need a seat to
        // write a latch onto. The gate runs as the pin's; the impulse it gates
        // is still the one statement of the pin this step leaves without a
        // write, until a characters region gives the NPC an actor, and
        // docs/found/Q634.md records it for the Phase 3 character.
        if jump && bot_colliding {
            let _impulse = crate::bot::FOLLOW_JUMP_IMPULSE;
        }
        self.store_follow(bot, follow_lost, follow_at_avatar, jump_attempts);
    }

    /// The lost branch of `FollowStep` (1162–1171): the flag is raised once —
    /// `FireAvatarLost` with the zero position is P5.47b's event — and the
    /// step ends. The avatar found again re-arms it (1207), which the next
    /// step's else branch runs.
    pub(super) fn follow_lost_step(&mut self, bot: Uuid, record: &crate::bot::BotRecord) {
        if !record.follow_lost {
            self.store_follow(
                bot,
                true,
                record.follow_at_avatar,
                record.follow_jump_attempts,
            );
        }
    }

    /// Writes back the three follow fields `FollowStep` mutates (1167, 1190,
    /// 1201, 1216–1235), which the step's local copy decided. The step's door
    /// calls read no record field, so the write-back after them is the state
    /// the pin's interleaved writes leave.
    pub(super) fn store_follow(
        &mut self,
        bot: Uuid,
        lost: bool,
        at_avatar: bool,
        jump_attempts: i32,
    ) {
        if let Some(record) = self.bots.record_mut(bot) {
            record.follow_lost = lost;
            record.follow_at_avatar = at_avatar;
            record.follow_jump_attempts = jump_attempts;
        }
    }
}
